use super::*;
use vetrace_core::storage::UserStorage;

/// Lua `Storage` is a thin wrapper over the engine's `UserStorage` resource,
/// so Lua and Rust read and write the same files with the same path rules.
fn with_storage<R>(operation: impl FnOnce(&UserStorage) -> mlua::Result<R>) -> mlua::Result<R> {
    with_context(|engine, _, _, _, _, _| {
        if let Some(storage) = engine.get_resource::<UserStorage>() {
            return operation(storage);
        }
        // Hosts that only installed the Lua project context.
        let context = engine.get_resource::<crate::LuaProjectContext>()
            .ok_or_else(|| mlua::Error::external("Lua project context is unavailable"))?;
        operation(&UserStorage::new(context.user_root()))
    })
}

pub(super) fn install_storage_api(lua: &Lua, env: &Table) -> mlua::Result<()> {
    let storage = lua.create_table()?;
    storage.set("exists", lua.create_function(|_, path: String| {
        with_storage(|s| s.exists(&path).map_err(mlua::Error::external))
    })?)?;
    storage.set("read_text", lua.create_function(|_, path: String| {
        with_storage(|s| s.read_text(&path).map_err(mlua::Error::external))
    })?)?;
    storage.set("write_text", lua.create_function(|_, (path, contents): (String, String)| {
        with_storage(|s| s.write_text(&path, &contents).map_err(mlua::Error::external))
    })?)?;
    storage.set("read_json", lua.create_function(|lua, path: String| {
        let value = with_storage(|s| s.read_json_value(&path).map_err(mlua::Error::external))?;
        match value {
            Some(value) => json_to_lua(lua, &value, 0),
            None => Ok(Value::Nil),
        }
    })?)?;
    storage.set("write_json", lua.create_function(|_, (path, value): (String, Value)| {
        let value = lua_to_json(value, 0)?;
        with_storage(|s| s.write_json(&path, &value).map_err(mlua::Error::external))
    })?)?;
    storage.set("remove", lua.create_function(|_, path: String| {
        with_storage(|s| s.remove(&path).map_err(mlua::Error::external))
    })?)?;
    env.set("Storage", storage)
}
