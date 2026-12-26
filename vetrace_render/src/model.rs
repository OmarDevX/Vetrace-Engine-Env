//! Shows the files that `Model` components name.

use vetrace_core::Engine;

/// Loads new and changed `Model`s. `RenderPlugin` does so each frame; call it to have
/// them at once. Does nothing without the `gltf_loader` feature.
#[cfg(not(feature = "gltf_loader"))]
pub fn load_models(_engine: &mut Engine) {}

/// Loads models again whose file has changed, for editors.
#[cfg(not(feature = "gltf_loader"))]
pub fn reload_changed_models(_engine: &mut Engine) {}

#[cfg(feature = "gltf_loader")]
pub use loading::{load_models, reload_changed_models};

#[cfg(feature = "gltf_loader")]
mod loading {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::time::SystemTime;

    use anyhow::{ensure, Result};
    use vetrace_core::{Actor, Entity};

    use super::Engine;
    use crate::components::{AssetRoot, Model, ModelPart};
    use crate::gltf_loader::{GltfFile, GltfLoadOptions};
    use crate::obj_loader::ObjFile;

    /// Files that were read, with their time of change. Models share their meshes and
    /// textures.
    #[derive(Default)]
    struct ModelFiles(HashMap<PathBuf, (Option<SystemTime>, ModelFile)>);

    enum ModelFile {
        Gltf(GltfFile),
        Obj(ObjFile),
    }

    /// The `Model` that an entity shows.
    struct Shown {
        path: String,
        modified: Option<SystemTime>,
    }

    pub fn load_models(engine: &mut Engine) {
        let world = engine.raw_world();
        let shows = |entity: Entity, path: &str| world.get::<Shown>(entity).is_some_and(|shown| shown.path == path);
        let mut changed: Vec<(Entity, Option<String>)> = world
            .query::<Model>()
            .into_iter()
            .filter(|(entity, model)| !shows(*entity, &model.path))
            .map(|(entity, model)| (entity, Some(model.path.clone())))
            .collect();
        changed.extend(world.query::<Shown>().into_iter().filter(|(entity, _)| !world.has::<Model>(*entity)).map(|(entity, _)| (entity, None)));

        for (entity, path) in changed {
            let Some(actor) = engine.actor(entity) else { continue; };
            clear(engine, actor);
            let Some(path) = path else {
                engine.raw_world_mut().remove::<Shown>(entity);
                continue;
            };
            let file = file_of(engine, &path);
            let modified = modified(&file);
            // Also if it fails, which would only fail again in the next frame.
            engine.raw_world_mut().insert(entity, Shown { path: path.clone(), modified });
            if path.is_empty() { continue; }
            if let Err(error) = show(engine, actor, file, modified) {
                eprintln!("vetrace_render: could not load the model `{path}`: {error:#}");
            }
        }
    }

    /// Loads models again whose file has changed, for editors.
    pub fn reload_changed_models(engine: &mut Engine) {
        let shown = engine.raw_world().query::<Shown>().into_iter();
        let changed = shown.filter(|(_, shown)| modified(&file_of(engine, &shown.path)) != shown.modified);
        let changed: Vec<Entity> = changed.map(|(entity, _)| entity).collect();
        for entity in changed {
            if let Some(shown) = engine.raw_world_mut().get_mut::<Shown>(entity) { shown.path.clear(); }
        }
        load_models(engine);
    }

    fn file_of(engine: &Engine, path: &str) -> PathBuf {
        engine.get_resource::<AssetRoot>().map_or_else(|| path.into(), |root| root.0.join(path))
    }

    fn modified(file: &Path) -> Option<SystemTime> { std::fs::metadata(file).ok()?.modified().ok() }

    fn clear(engine: &mut Engine, actor: Actor) {
        for child in actor.children(engine) {
            if engine.raw_world().has::<ModelPart>(child.entity()) { child.despawn(engine); }
        }
        #[cfg(feature = "gltf_animation")]
        if engine.raw_world().has::<Shown>(actor.entity()) {
            engine.raw_world_mut().remove::<vetrace_animation::AnimationPlayer>(actor.entity());
        }
    }

    fn show(engine: &mut Engine, actor: Actor, path: PathBuf, modified: Option<SystemTime>) -> Result<()> {
        ensure!(path.is_file(), "no such file");
        if !engine.contains_resource::<ModelFiles>() { engine.insert_resource(ModelFiles::default()); }

        let options = GltfLoadOptions { import_lights: false, ..GltfLoadOptions::default() };
        let known = engine.get_resource_mut::<ModelFiles>().and_then(|files| files.0.remove(&path));
        let mut file = match known {
            Some((time, file)) if time == modified => file,
            _ if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("obj")) => {
                ModelFile::Obj(ObjFile::read(engine, &path)?)
            }
            _ => ModelFile::Gltf(GltfFile::read(engine, &path, &options)?),
        };

        let before = actor.children(engine);
        let shown = match &mut file {
            ModelFile::Gltf(file) => file.spawn(engine, actor.entity(), &options).map(drop),
            ModelFile::Obj(file) => {
                file.spawn(engine, actor);
                Ok(())
            }
        };
        let mut parts = actor.children(engine);
        parts.retain(|child| !before.contains(child));
        while let Some(part) = parts.pop() {
            engine.raw_world_mut().insert(part.entity(), ModelPart(actor.entity()));
            parts.extend(part.children(engine));
        }
        if let Some(files) = engine.get_resource_mut::<ModelFiles>() { files.0.insert(path, (modified, file)); }
        shown
    }
}

#[cfg(all(test, feature = "gltf_loader"))]
mod tests {
    use glam::Vec3;
    use vetrace_core::{Actor, Transform};

    use super::*;
    use crate::{AssetRoot, Model, ModelPart, RenderAssets, Renderable};

    fn parts(engine: &Engine, model: Actor) -> Vec<Renderable> {
        let world = engine.raw_world();
        let own = world.query::<ModelPart>().into_iter().filter(|(_, part)| part.0 == model.entity());
        own.filter_map(|(entity, _)| world.get::<Renderable>(entity).cloned()).collect()
    }

    #[test]
    fn models_follow_their_path_and_share_their_file() {
        let folder = std::env::temp_dir().join(format!("vetrace-models-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        image::RgbaImage::new(3, 2).save(folder.join("wood.png")).unwrap();
        std::fs::write(folder.join("table.mtl"), "newmtl wood\nKd 0 0 0\nmap_Kd wood.png\nnewmtl lamp\nKd 0.5 0.25 1\nKe 3 2 1\n").unwrap();
        std::fs::write(folder.join("table.obj"), "mtllib table.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\no top\nusemtl wood\nf 1/1 2/2 3/3\no light\nusemtl lamp\nf 1/1 3/3 2/2\n").unwrap();

        let mut engine = Engine::new();
        engine.insert_resource(AssetRoot(folder.clone()));
        let mut place = || engine.spawn_actor("table").with(Transform::default()).with(Model { path: "table.obj".into(), ..Model::default() }).build();
        let (first, second) = (place(), place());
        let authored = engine.spawn_actor("vase").with(Transform::default()).build();
        authored.set_parent(&mut engine, first).unwrap();
        load_models(&mut engine);

        let shown = parts(&engine, first);
        assert_eq!(shown.len(), 2);
        let meshes = |parts: &[Renderable]| parts.iter().map(|part| part.mesh.unwrap().0).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(meshes(&shown), meshes(&parts(&engine, second)));
        let assets = engine.get_resource::<RenderAssets>().unwrap();
        assert_eq!(assets.meshes.len(), 2);
        let materials: Vec<_> = shown.iter().map(|part| &assets.materials[&part.material.unwrap().0]).collect();
        let wood = materials.iter().find(|material| material.base_color_texture.is_some()).unwrap();
        assert_eq!(wood.base_color, Vec3::ONE);
        let lamp = materials.iter().find(|material| material.base_color_texture.is_none()).unwrap();
        assert_eq!((lamp.base_color, lamp.emissive), (Vec3::new(0.5, 0.25, 1.0), Vec3::new(3.0, 2.0, 1.0)));

        // Exported again, with less in it.
        std::fs::write(folder.join("table.obj"), "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options().write(true).open(folder.join("table.obj")).unwrap().set_modified(later).unwrap();
        load_models(&mut engine);
        assert_eq!(parts(&engine, first).len(), 2);
        reload_changed_models(&mut engine);
        assert_eq!((parts(&engine, first).len(), parts(&engine, second).len()), (1, 1));

        first.get_component_mut::<Model>(&mut engine).unwrap().path = "missing.glb".into();
        second.remove::<Model>(&mut engine);
        load_models(&mut engine);
        assert_eq!((parts(&engine, first).len(), parts(&engine, second).len()), (0, 0));
        assert!(authored.is_alive(&engine));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
