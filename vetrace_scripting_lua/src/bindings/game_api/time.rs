use super::*;

pub(super) fn install(lua: &Lua, env: &Table) -> mlua::Result<()> {
    let time = lua.create_table()?;
    time.set("delta", lua.create_function(|_, ()| {
        with_context(|_, _, _, _, dt, _| Ok(dt))
    })?)?;
    time.set("is_fixed_update", lua.create_function(|_, ()| {
        with_context(|_, _, _, _, _, fixed| Ok(fixed))
    })?)?;
    // Wall-clock seconds since the Unix epoch (UTC), for saves and daily resets.
    time.set("unix", lua.create_function(|_, ()| {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(mlua::Error::external)?;
        Ok(now.as_secs_f64())
    })?)?;
    env.set("Time", time)?;
    Ok(())
}
