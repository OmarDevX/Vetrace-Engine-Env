//! Run a project's plain-Lua spec files (`tests/*_spec.lua`) from Rust tests.
//!
//! Specs are ordinary Lua scripts that `assert` their expectations and load
//! game modules with `dofile("assets/scripts/x.lua")`. They run without the
//! engine: each spec gets a fresh Lua state with the standard libraries, where
//! relative paths in `dofile`, `loadfile` and `io.open` resolve against the
//! project root, and `Modules.require` serves both project files and the
//! engine's built-in `vetrace/` modules. That lets game rules be tested in CI
//! with `cargo test`, the same way the engine's own Lua modules are.
//!
//! ```no_run
//! let results = vetrace_scripting_lua::spec::run_dir("examples/my_game", "tests");
//! vetrace_scripting_lua::spec::assert_all_passed(&results);
//! ```

use std::path::{Path, PathBuf};

use mlua::{Function, Lua, MultiValue, Table, Value};

/// Outcome of one spec file: its printed output, or the error that stopped it.
#[derive(Debug)]
pub struct SpecResult {
    pub file: PathBuf,
    pub output: String,
    pub error: Option<String>,
}

impl SpecResult {
    pub fn passed(&self) -> bool { self.error.is_none() }
}

/// Project environment shared by specs and tools: relative `dofile`,
/// `loadfile` and `io.open` paths resolve against `root`, and
/// `Modules.require` serves project files and the built-in `vetrace/` modules.
pub(crate) fn install(lua: &Lua, root: &Path) -> mlua::Result<()> {
    let globals = lua.globals();
    let base = root.to_path_buf();
    let resolve = move |path: &str| -> String {
        let candidate = Path::new(path);
        if candidate.is_absolute() { path.to_owned() } else { base.join(candidate).to_string_lossy().into_owned() }
    };

    let plain_loadfile: Function = globals.get("loadfile")?;
    let plain_open: Function = globals.get::<Table>("io")?.get("open")?;

    let resolve_load = resolve.clone();
    let loadfile_inner = plain_loadfile.clone();
    let loadfile = lua.create_function(move |_, (path, rest): (String, MultiValue)| {
        loadfile_inner.call::<MultiValue>((resolve_load(&path), rest))
    })?;
    globals.set("loadfile", loadfile.clone())?;

    let resolve_do = resolve.clone();
    let dofile = lua.create_function(move |_, path: String| {
        let (chunk, error): (Option<Function>, Option<String>) =
            plain_loadfile.call(resolve_do(&path))?;
        let chunk = chunk.ok_or_else(|| mlua::Error::external(error.unwrap_or_else(|| format!("cannot load {path}"))))?;
        chunk.call::<MultiValue>(())
    })?;
    globals.set("dofile", dofile.clone())?;

    let resolve_open = resolve;
    let open = lua.create_function(move |_, (path, rest): (String, MultiValue)| {
        plain_open.call::<MultiValue>((resolve_open(&path), rest))
    })?;
    globals.get::<Table>("io")?.set("open", open)?;

    // Modules.require: built-in vetrace/ modules, else a project file. Cached.
    let modules = lua.create_table()?;
    let cache = lua.create_table()?;
    let require = lua.create_function(move |lua, path: String| {
        if let Some(value) = cache.get::<Option<Value>>(path.as_str())? {
            return Ok(value);
        }
        let value = if let Some(source) = crate::stdlib::source(&path) {
            lua.load(source).set_name(format!("@{path}")).eval::<Value>()?
        } else if path.starts_with(crate::stdlib::PREFIX) {
            return Err(mlua::Error::external(format!("no built-in Lua module '{path}'")));
        } else {
            dofile.call::<Value>(path.as_str())?
        };
        let value = if value.is_nil() { Value::Boolean(true) } else { value };
        cache.set(path.as_str(), value.clone())?;
        Ok(value)
    })?;
    modules.set("require", require)?;
    globals.set("Modules", modules)?;
    Ok(())
}

/// Run one spec file with `root` as the project folder.
pub fn run_file(root: &Path, spec: &Path) -> SpecResult {
    let lua = Lua::new();
    let output = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let captured = output.clone();
    let run = (|| -> mlua::Result<()> {
        install(&lua, root)?;
        lua.globals().set("print", lua.create_function(move |_, values: MultiValue| {
            let line: Vec<String> = values.iter().map(|value| value.to_string().unwrap_or_default()).collect();
            let mut out = captured.borrow_mut();
            out.push_str(&line.join("\t"));
            out.push('\n');
            Ok(())
        })?)?;
        let path = if spec.is_absolute() { spec.to_path_buf() } else { root.join(spec) };
        let source = std::fs::read_to_string(&path).map_err(mlua::Error::external)?;
        let name = spec.to_string_lossy();
        lua.load(&source).set_name(format!("@{name}")).exec()
    })();
    let output = output.borrow().clone();
    SpecResult { file: spec.to_path_buf(), output, error: run.err().map(|error| error.to_string()) }
}

/// Run every `*_spec.lua` in `root/dir`, sorted by name.
pub fn run_dir(root: impl AsRef<Path>, dir: &str) -> Vec<SpecResult> {
    let root = root.as_ref();
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join(dir))
        .map(|entries| entries.filter_map(Result::ok).map(|entry| entry.path()).collect())
        .unwrap_or_default();
    files.retain(|path| path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with("_spec.lua")));
    files.sort();
    files
        .iter()
        .map(|path| run_file(root, path.strip_prefix(root).unwrap_or(path)))
        .collect()
}

/// Panic with every failure listed if any spec failed (or none were found).
pub fn assert_all_passed(results: &[SpecResult]) {
    assert!(!results.is_empty(), "no *_spec.lua files found");
    let failures: Vec<String> = results
        .iter()
        .filter_map(|result| result.error.as_ref().map(|error| format!("{}:\n{error}", result.file.display())))
        .collect();
    assert!(failures.is_empty(), "{} of {} Lua specs failed:\n\n{}", failures.len(), results.len(), failures.join("\n\n"));
}
