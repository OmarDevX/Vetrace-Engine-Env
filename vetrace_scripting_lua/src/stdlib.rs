//! Lua modules that ship with the engine.
//!
//! Scripts load them with `Modules.require("vetrace/<name>.lua")`, the same
//! way they load project modules. They are compiled into the binary, so every
//! game gets them without copying files. Sources live under `lua/vetrace/`.

/// `(require path, source)` for every built-in module.
pub const MODULES: &[(&str, &str)] = &[
    ("vetrace/check.lua", include_str!("../lua/vetrace/check.lua")),
    ("vetrace/math.lua", include_str!("../lua/vetrace/math.lua")),
    ("vetrace/timers.lua", include_str!("../lua/vetrace/timers.lua")),
    ("vetrace/net/session.lua", include_str!("../lua/vetrace/net/session.lua")),
    ("vetrace/net/link.lua", include_str!("../lua/vetrace/net/link.lua")),
    ("vetrace/graphics.lua", include_str!("../lua/vetrace/graphics.lua")),
    ("vetrace/humanoid.lua", include_str!("../lua/vetrace/humanoid.lua")),
    ("vetrace/ui/widgets.lua", include_str!("../lua/vetrace/ui/widgets.lua")),
    ("vetrace/tools/scene.lua", include_str!("../lua/vetrace/tools/scene.lua")),
    ("vetrace/tools/ui.lua", include_str!("../lua/vetrace/tools/ui.lua")),
    ("vetrace/tools/gltf.lua", include_str!("../lua/vetrace/tools/gltf.lua")),
    ("vetrace/tools/files.lua", include_str!("../lua/vetrace/tools/files.lua")),
    ("vetrace/tools/level_kit.lua", include_str!("../lua/vetrace/tools/level_kit.lua")),
];

/// Paths under this prefix are resolved here instead of in the project.
pub const PREFIX: &str = "vetrace/";

/// Source of a built-in module, if `path` names one.
pub fn source(path: &str) -> Option<&'static str> {
    MODULES.iter().find(|(name, _)| *name == path).map(|(_, source)| *source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_module_has_a_unique_prefixed_path() {
        for (index, (name, source)) in MODULES.iter().enumerate() {
            assert!(name.starts_with(PREFIX) && name.ends_with(".lua"), "{name}");
            assert!(!source.is_empty());
            assert!(MODULES[index + 1..].iter().all(|(other, _)| other != name), "{name}");
        }
        assert!(source("vetrace/timers.lua").is_some());
        assert!(source("vetrace/missing.lua").is_none());
    }
}
