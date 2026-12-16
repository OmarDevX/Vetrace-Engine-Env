use super::*;

pub(super) fn install(lua: &Lua, env: &Table) -> mlua::Result<()> {
    let model = lua.create_table()?;
    model.set("available", cfg!(feature = "gltf_models"))?;
    #[cfg(feature = "gltf_models")]
    {
        model.set("load", lua.create_function(|lua, (path, name): (String, String)| {
            if !path.to_ascii_lowercase().ends_with(".glb") {
                return Err(mlua::Error::external("Model.load requires an embedded GLB asset"));
            }
            with_context(|engine, _, _, _, _, _| {
                let context = engine.get_resource::<crate::LuaProjectContext>()
                    .ok_or_else(|| mlua::Error::external("No Lua project context"))?;
                let file = context.resolve_existing(&path).map_err(mlua::Error::external)?;
                let project = context.project().root().canonicalize().map_err(mlua::Error::external)?;
                if !file.starts_with(project.join("assets")) || !file.is_file() {
                    return Err(mlua::Error::external("Model.load requires a regular file under project assets/"));
                }
                verify_embedded_glb(&file)?;
                let options = vetrace_render::GltfLoadOptions {
                    root_name: Some(name), import_collisions: false, import_lights: false,
                    ..vetrace_render::GltfLoadOptions::default()
                };
                let report = vetrace_render::load_gltf_scene_with_options(engine, file, options)
                    .map_err(mlua::Error::external)?;
                lua.create_userdata(EntityProxy::live(report.root))
            })
        })?)?;
        model.set("play", lua.create_function(|_, (proxy, clip): (AnyUserData, String)| {
            let target = proxy.borrow::<EntityProxy>()?.target;
            with_live_actor(target, |engine, actor| {
                let Some(player) = actor.get_component_mut::<vetrace_animation::AnimationPlayer>(engine) else {
                    return Ok(false);
                };
                if player.active_clip().is_some_and(|current| current.name == clip) && player.playing {
                    return Ok(true);
                }
                Ok(player.play_named(&clip))
            })
        })?)?;
        // Model.bone_position(model, name) -> x, y, z of a named node inside
        // the model, relative to the model root (its own transform left out),
        // or nil when there is no such node.
        model.set("bone_position", lua.create_function(|_, (model, name): (AnyUserData, String)| {
            let target = model.borrow::<EntityProxy>()?.target;
            with_live_actor(target, |engine, actor| {
                let p = vetrace_animation::bone_position(engine, actor.entity(), &name);
                Ok((p.map(|p| p.x), p.map(|p| p.y), p.map(|p| p.z)))
            })
        })?)?;
        // Model.retarget(target, source, source_bones, target_bones[, options])
        // copies the source model's clips onto target. *_bones map humanoid
        // roles to node names (see vetrace/humanoid.lua). options: clips (list
        // of clip names), in_place (clip names that keep the hips still),
        // translation_scale (hips movement scale; default the hip-height ratio)
        // and offsets ({role = {x, y, z}} extra rotations in degrees, XYZ order,
        // in the target rig's space, e.g. to lower arms).
        model.set("retarget", lua.create_function(|_, (target, source, source_bones, target_bones, options):
            (AnyUserData, AnyUserData, Table, Table, Option<Table>)| {
            use std::collections::{HashMap, HashSet};
            let target = target.borrow::<EntityProxy>()?.target;
            let source = source.borrow::<EntityProxy>()?.target;
            let roles = |table: Table| table.pairs::<String, String>().collect::<mlua::Result<HashMap<_, _>>>();
            let (source_bones, target_bones) = (roles(source_bones)?, roles(target_bones)?);
            let names = |key: &str| -> mlua::Result<Option<HashSet<String>>> {
                let Some(options) = &options else { return Ok(None) };
                Ok(options.get::<Option<Vec<String>>>(key)?.map(|names| names.into_iter().collect()))
            };
            let clips = names("clips")?;
            let in_place = names("in_place")?.unwrap_or_default();
            let translation_scale = match &options {
                Some(options) => options.get::<Option<f32>>("translation_scale")?,
                None => None,
            };
            let mut offsets = HashMap::new();
            if let Some(table) = options.as_ref().map(|options| options.get::<Option<Table>>("offsets")).transpose()?.flatten() {
                for pair in table.pairs::<String, Vec<f32>>() {
                    let (role, degrees) = pair?;
                    let [x, y, z] = degrees[..] else {
                        return Err(mlua::Error::external(format!("Model.retarget offsets.{role} must be {{x, y, z}} degrees")));
                    };
                    offsets.insert(role, glam::Quat::from_euler(glam::EulerRot::XYZ, x.to_radians(), y.to_radians(), z.to_radians()));
                }
            }
            with_live_actor(source, |engine, source| {
                let target = resolve_entity_target(engine, target)
                    .ok_or_else(|| mlua::Error::external("Model.retarget target is not a live model"))?;
                vetrace_animation::retarget_player_clips(engine, source.entity(), &source_bones, target, &target_bones,
                    clips.as_ref(), &in_place, translation_scale, &offsets)
                    .map_err(mlua::Error::external)
            })
        })?)?;
    }
    env.set("Model", model)
}

#[cfg(feature = "gltf_models")]
fn verify_embedded_glb(path: &std::path::Path) -> mlua::Result<()> {
    use std::io::Read;

    let fail = || mlua::Error::external("Model.load requires an entirely embedded GLB 2.0 asset");
    let mut file = std::fs::File::open(path).map_err(mlua::Error::external)?;
    let mut header = [0; 20];
    file.read_exact(&mut header).map_err(mlua::Error::external)?;
    if &header[..8] != b"glTF\x02\x00\x00\x00" || &header[16..20] != b"JSON" {
        return Err(fail());
    }
    let size = u32::from_le_bytes(header[12..16].try_into().unwrap()) as usize;
    if size > 4 * 1024 * 1024 { return Err(fail()); }
    let mut json = vec![0; size];
    file.read_exact(&mut json).map_err(mlua::Error::external)?;
    let doc: serde_json::Value = serde_json::from_slice(&json).map_err(mlua::Error::external)?;
    for field in ["buffers", "images"] {
        if doc[field].as_array().is_some_and(|items| items.iter().any(|item| item.get("uri").is_some())) {
            return Err(fail());
        }
    }
    Ok(())
}

#[cfg(all(test, feature = "gltf_models"))]
mod tests {
    use super::verify_embedded_glb;

    #[test]
    fn model_loader_rejects_external_buffer_and_image_uris() {
        let dir = std::env::temp_dir().join(format!("vetrace-model-sandbox-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("fixture.glb");
        for (json, expected) in [
            (r#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":1}],"images":[{"bufferView":0}]}"#, true),
            (r#"{"asset":{"version":"2.0"},"buffers":[{"uri":"../../hidden.bin","byteLength":1}]}"#, false),
            (r#"{"asset":{"version":"2.0"},"images":[{"uri":"https://example.com/external.png"}]}"#, false),
        ] {
            let mut fixture = b"glTF\x02\x00\x00\x00".to_vec();
            fixture.extend_from_slice(&(20 + json.len() as u32).to_le_bytes());
            fixture.extend_from_slice(&(json.len() as u32).to_le_bytes());
            fixture.extend_from_slice(b"JSON");
            fixture.extend_from_slice(json.as_bytes());
            std::fs::write(&path, fixture).unwrap();
            assert_eq!(verify_embedded_glb(&path).is_ok(), expected);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
