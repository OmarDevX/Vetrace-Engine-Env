use vetrace_core::{AppBuilder, FixedTime, Plugin};
use vetrace_project::VetraceProject;

use crate::{
    app::RuntimeApp,
    plugins::install_standard_plugins,
    settings::install_project_resources,
    RuntimeCapabilities, RuntimeConfig, RuntimeMode, RuntimeProject,
    RuntimeResult, RuntimeStatus, VetraceRuntime,
};

pub struct VetraceRuntimeBuilder {
    project: VetraceProject,
    config: RuntimeConfig,
    extra_plugins: Vec<Box<dyn Plugin>>,
}

impl VetraceRuntimeBuilder {
    pub fn new(project: VetraceProject) -> Self {
        Self { project, config: RuntimeConfig::default(), extra_plugins: Vec::new() }
    }

    pub fn mode(mut self, mode: RuntimeMode) -> Self {
        self.config.mode = mode;
        self
    }

    pub fn config(mut self, config: RuntimeConfig) -> Self {
        self.config = config;
        self
    }

    pub fn validate_project_files(mut self, validate: bool) -> Self {
        self.config.validate_project_files = validate;
        self
    }

    pub fn load_scene_assets(mut self, load: bool) -> Self {
        self.config.load_scene_assets = load;
        self
    }

    pub fn start_paused(mut self, paused: bool) -> Self {
        self.config.start_paused = paused;
        self
    }

    pub fn stop_on_window_close(mut self, stop: bool) -> Self {
        self.config.stop_on_window_close = stop;
        self
    }

    pub fn run_project_scripts(mut self, run: bool) -> Self {
        self.config.run_project_scripts = run;
        self
    }

    pub fn user_data_dir(mut self, dir: impl Into<std::path::PathBuf>) -> Self {
        self.config.user_data_dir = Some(dir.into());
        self
    }

    pub fn add_plugin<P: Plugin + 'static>(mut self, plugin: P) -> Self {
        self.extra_plugins.push(Box::new(plugin));
        self
    }

    pub fn add_boxed_plugin(mut self, plugin: Box<dyn Plugin>) -> Self {
        self.extra_plugins.push(plugin);
        self
    }

    pub fn build(self) -> RuntimeResult<VetraceRuntime> {
        self.project.validate_manifest().into_result()?;
        if self.config.validate_project_files {
            self.project.validate_files().into_result()?;
        }

        let mut engine = vetrace_core::Engine::new();
        install_project_resources(&mut engine, &self.project, &self.config);
        engine.insert_resource(RuntimeProject(self.project.clone()));
        engine.insert_resource(vetrace_render::AssetRoot(self.project.root().to_path_buf()));
        let mut lua_context = vetrace_scripting_lua::LuaProjectContext::new(self.project.clone());
        if let Some(dir) = user_data_dir(&self.config) {
            if self.config.user_data_dir.is_none() {
                // A folder we made up for a test: delete it with the engine.
                engine.insert_resource(TemporaryUserData(dir.clone()));
            }
            lua_context = lua_context.with_user_root(dir);
        }
        engine.insert_resource(vetrace_core::storage::UserStorage::new(lua_context.user_root()));
        engine.insert_resource(lua_context);
        engine.insert_resource(RuntimeCapabilities::compiled());
        engine.insert_resource(RuntimeStatus::new(self.config.mode));
        if !engine.contains_resource::<FixedTime>() {
            engine.insert_resource(FixedTime::default());
        }

        let app_builder = AppBuilder::with_engine(engine);
        let app_builder = install_standard_plugins(
            app_builder,
            &self.project,
            &self.config,
            self.extra_plugins,
        )?;
        let app = RuntimeApp::new(self.project.clone(), self.config.clone());
        Ok(VetraceRuntime::from_runner(
            self.project,
            self.config,
            app_builder.build(app),
        ))
    }
}

/// Owns a Test-mode save folder and removes it when the engine is dropped.
struct TemporaryUserData(std::path::PathBuf);

impl Drop for TemporaryUserData {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Test runtimes never touch the project's saves: each gets its own empty folder.
fn user_data_dir(config: &RuntimeConfig) -> Option<std::path::PathBuf> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    if let Some(dir) = &config.user_data_dir {
        return Some(dir.clone());
    }
    if config.mode != RuntimeMode::Test {
        return None;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some(std::env::temp_dir().join(format!(
        "vetrace-test-storage-{}-{nanos}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )))
}

pub trait VetraceProjectRuntimeExt {
    fn runtime_builder(self) -> VetraceRuntimeBuilder;
}

impl VetraceProjectRuntimeExt for VetraceProject {
    fn runtime_builder(self) -> VetraceRuntimeBuilder {
        VetraceRuntimeBuilder::new(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_save_folders_are_unique_and_removed_with_their_owner() {
        let config = RuntimeConfig { mode: RuntimeMode::Test, ..RuntimeConfig::default() };
        let a = user_data_dir(&config).unwrap();
        let b = user_data_dir(&config).unwrap();
        assert_ne!(a, b);
        std::fs::create_dir_all(a.join("game")).unwrap();
        std::fs::write(a.join("game/save.json"), "{}").unwrap();
        drop(TemporaryUserData(a.clone()));
        assert!(!a.exists());
        let chosen = RuntimeConfig { user_data_dir: Some("/tmp/chosen".into()), ..config };
        assert_eq!(user_data_dir(&chosen).unwrap(), std::path::PathBuf::from("/tmp/chosen"));
        assert!(user_data_dir(&RuntimeConfig::default()).is_none());
    }
}
