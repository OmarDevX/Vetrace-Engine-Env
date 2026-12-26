use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use vetrace_core::Entity;

/// Shows a `.glb`, `.gltf` or `.obj` file, as children of its entity.
///
/// The children follow the file and `path`: scenes save only this component.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Model {
    /// Starts from `AssetRoot`, as in `assets/models/chair.glb`.
    pub path: String,
}

/// Marks what a `Model` made, with the entity that has the `Model`.
#[derive(Clone, Copy, Debug)]
pub struct ModelPart(pub Entity);

/// The folder that the paths of `Model`s start from, or the current one without it.
#[derive(Clone, Debug)]
pub struct AssetRoot(pub PathBuf);
