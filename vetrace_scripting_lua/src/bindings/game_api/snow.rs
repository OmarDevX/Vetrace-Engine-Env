use super::*;

pub(super) fn install(lua: &Lua, env: &Table) -> mlua::Result<()> {
    let snow = lua.create_table()?;
    // Snow.press(position[, { width, length, yaw, depth }]) presses something flat with
    // round corners into the snow, such as the sole of a shoe. `yaw` is in radians, and
    // `depth` how much of the snow it presses down, up to 1.
    snow.set("press", lua.create_function(|_, (position, options): (Value, Option<Table>)| {
        let normal = vetrace_snow::Print::default();
        let option = |key: &str| options.as_ref().map_or(Ok(None), |options| options.get::<Option<f32>>(key));
        let width = option("width")?.unwrap_or(normal.size.x);
        let print = vetrace_snow::Print {
            position: parse_vec3_argument(position, None, None, "Snow.press")?,
            size: glam::Vec2::new(width, option("length")?.unwrap_or(width)),
            yaw: option("yaw")?.unwrap_or(normal.yaw),
            depth: option("depth")?.unwrap_or(normal.depth),
        };
        with_context(|engine, _, _, _, _, _| {
            vetrace_snow::press(engine, &print);
            Ok(())
        })
    })?)?;
    // Snow.surface(position) -> how high the snow is there and how deep, or nil without any.
    snow.set("surface", lua.create_function(|_, position: Value| {
        let position = parse_vec3_argument(position, None, None, "Snow.surface")?;
        with_context(|engine, _, _, _, _, _| {
            let surface = vetrace_snow::surface(engine, position);
            Ok((surface.map(|snow| snow.height), surface.map(|snow| snow.depth)))
        })
    })?)?;
    env.set("Snow", snow)
}
