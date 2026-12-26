//! Keeps where Studio's camera was in each scene, for the next time it is opened.

use std::collections::BTreeMap;
use std::path::PathBuf;

use glam::Vec3;
use serde::{Deserialize, Serialize};
use vetrace_core::{Engine, InputState};
use vetrace_project::VetraceProject;
use vetrace_render::Camera;

use crate::recovery::write_atomic;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct View {
    position: Vec3,
    target: Vec3,
}

pub struct SceneViews {
    file: PathBuf,
    by_scene: BTreeMap<String, View>,
    scene: Option<String>,
}

impl SceneViews {
    pub fn new(project: &VetraceProject) -> Self {
        let file = project.paths().editor().join("views.json");
        let by_scene = std::fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        Self { file, by_scene, scene: None }
    }

    /// Call each frame with the scene that is open.
    pub fn update(&mut self, engine: &mut Engine, scene: String) -> Result<(), String> {
        let moving = engine.get_resource::<InputState>().is_some_and(|input| input.is_mouse_button_down("Right"));
        let Some(camera) = engine.get_resource_mut::<Camera>() else { return Ok(()); };
        if self.scene.as_ref() != Some(&scene) {
            if let Some(view) = self.by_scene.get(&scene) { (camera.position, camera.target) = (view.position, view.target); }
            self.scene = Some(scene);
            return Ok(());
        }
        let view = View { position: camera.position, target: camera.target };
        if moving || self.by_scene.get(&scene) == Some(&view) { return Ok(()); }
        self.by_scene.insert(scene, view);
        let bytes = serde_json::to_vec_pretty(&self.by_scene).map_err(|error| error.to_string())?;
        write_atomic(&self.file, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_scene_keeps_its_view() {
        let root = std::env::temp_dir().join(format!("vetrace-views-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("editor/views.json");
        let views = || SceneViews {
            by_scene: std::fs::read(&file).ok().map(|bytes| serde_json::from_slice(&bytes).unwrap()).unwrap_or_default(),
            file: file.clone(),
            scene: None,
        };
        let mut engine = Engine::new();
        engine.insert_resource(Camera::default());
        let mut open = views();
        open.update(&mut engine, "hall".into()).unwrap();
        engine.get_resource_mut::<Camera>().unwrap().position = Vec3::splat(9.0);
        open.update(&mut engine, "hall".into()).unwrap();
        open.update(&mut engine, "garden".into()).unwrap();
        engine.get_resource_mut::<Camera>().unwrap().position = Vec3::ZERO;
        open.update(&mut engine, "garden".into()).unwrap();

        let mut later = views();
        for (scene, position) in [("hall", 9.0), ("garden", 0.0), ("hall", 9.0)] {
            later.update(&mut engine, scene.into()).unwrap();
            assert_eq!(engine.get_resource::<Camera>().unwrap().position, Vec3::splat(position));
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
