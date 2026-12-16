use std::path::PathBuf;

use vetrace_project::{ProjectPath, VetraceProject};

/// Project sandbox made available to trusted gameplay scripts.
///
/// Every Lua asset/scene operation must pass through `ProjectPath`, then through
/// canonical project-root checks. Lua never receives an unrestricted filesystem
/// handle or an arbitrary host path.
#[derive(Clone, Debug)]
pub struct LuaProjectContext {
    project: VetraceProject,
    user_root: Option<PathBuf>,
}

impl LuaProjectContext {
    pub fn new(project: VetraceProject) -> Self { Self { project, user_root: None } }

    /// Redirect `Storage` to another folder, e.g. a throwaway one for tests.
    pub fn with_user_root(mut self, root: impl Into<PathBuf>) -> Self {
        self.user_root = Some(root.into());
        self
    }

    pub fn project(&self) -> &VetraceProject { &self.project }

    /// Folder that `Storage` reads and writes: `.vetrace/user` in the project
    /// unless redirected with [`Self::with_user_root`].
    pub fn user_root(&self) -> PathBuf {
        self.user_root.clone().unwrap_or_else(|| self.project.root().join(".vetrace/user"))
    }

    pub fn user_root_override(&self) -> Option<&PathBuf> { self.user_root.as_ref() }

    pub fn resolve_existing(&self, raw: &str) -> Result<PathBuf, String> {
        let path = ProjectPath::new(raw).map_err(|error| error.to_string())?;
        if !path.starts_with("assets") {
            return Err(format!("Lua project access is limited to assets/: {path}"));
        }
        self.project
            .paths()
            .resolve_existing(&path)
            .map_err(|error| error.to_string())
    }

    pub fn exists(&self, raw: &str) -> bool {
        self.resolve_existing(raw).is_ok()
    }
}
