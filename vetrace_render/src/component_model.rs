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
    /// What things bump into, for physics.
    pub collision: ModelCollision,
}

/// The shape that each part of a `Model` has for physics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, vetrace_core::VetraceEnum)]
pub enum ModelCollision {
    #[default]
    None,
    /// Its triangles. For levels and anything else that dynamic bodies don't carry;
    /// those use `Convex`.
    Exact,
    /// Its outline as if wrapped tightly, without hollows.
    Convex,
    /// A box around it.
    Box,
}

/// Marks what a `Model` made, with the entity that has the `Model`.
#[derive(Clone, Copy, Debug)]
pub struct ModelPart(pub Entity);

/// The folder that the paths of `Model`s start from, or the current one without it.
#[derive(Clone, Debug)]
pub struct AssetRoot(pub PathBuf);
