-- The booths, in the order of the tour. The scene builder and the game read this.
--
-- They stand in rows of five that all face the same way (+z, towards the start). The
-- last row is in a dark hall. `use` is what E does there.
local Layout = { width = 13, depth = 16, columns = 5 }

Layout.stations = {
    { id = "materials", title = "Materials", text = "Plastic below, metal above, from polished to rough" },
    { id = "shapes", title = "Shapes and models", text = "The five built-in shapes, an .obj and a .glb" },
    { id = "textures", title = "Textures", text = "Color, bumps, metal and glow maps, cut-outs, see-through panes and a sprite" },
    { id = "mirrors", title = "Mirrors", text = "The reflections have to follow the moving ball" },
    { id = "glass", title = "Glass", text = "Clear, tinted, water, frosted, a thin pane and a goblet" },

    { id = "pile", title = "Things that fall", text = "Boxes, balls and capsules with different bounce and friction", use = "Drop them again" },
    { id = "forces", title = "Forces", text = "A launch pad, a pusher, a laser that measures distance, a door, a pendulum and a chain", use = "Turn gravity around" },
    { id = "walking", title = "Walking", text = "Stairs, a ramp, a slope that is too steep and a moving platform. The robot walks by itself" },
    { id = "animation", title = "Animation", text = "Skeletons, turning parts and a shape that changes", use = "Next clip" },
    { id = "crowd", title = "Many things", text = "How much can your computer take?", use = "100 more boxes" },

    { id = "effects", title = "Ready-made particles", text = "Fire, smoke, sparks, magic, an explosion, rain, snow and confetti", use = "Explode" },
    { id = "custom_effects", title = "Own particles", text = "Fireworks that trigger each other, trails, bouncing cubes and picture sheets", use = "Launch a rocket" },
    { id = "shaders", title = "Own shaders", text = "Materials written in WGSL. Ray tracing shows them without their effects on light" },
    { id = "screens", title = "Cameras and screens", text = "Two cameras film other booths" },
    { id = "cartoon", title = "Cartoon look", text = "Toon shading and ink lines, while you are here and ray tracing is off" },

    { id = "fog", title = "Fog", text = "Mist over everything, while you are here" },
    { id = "flat", title = "2D", text = "Sprites and 2D physics, drawn over the 3D scene", use = "Another crate" },
    { id = "sound", title = "Sound", text = "Walk over the keys. Sounds come from where they are", use = "Music on or off" },
    { id = "scripts", title = "Scripts", text = "One script on three things, events, timers, prefabs and saved numbers", use = "Send an event" },
    { id = "network", title = "Network", text = "The left ball is the host's. The right one follows it over UDP" },

    { id = "lamps", title = "Lamps", text = "Point lights that mix, and a spot light with shadows", dark = true },
    { id = "glow", title = "Things that glow", text = "Glowing surfaces that light others, and bloom", dark = true },
    { id = "caustics", title = "Caustics", text = "Light that glass and gold focus. Needs ray tracing", dark = true },
    { id = "bounce", title = "Light that bounces", text = "Walls color what is next to them. Needs ray tracing", dark = true },
    { id = "interface", title = "Interface", text = "Buttons, a list, a text field and styles", dark = true },
}

for index, station in ipairs(Layout.stations) do
    local column, row = (index - 1) % Layout.columns, (index - 1) // Layout.columns
    station.index = index
    station.x = (column - (Layout.columns - 1) / 2) * Layout.width
    -- The hall needs room for its front wall.
    station.z = -row * Layout.depth - (station.dark and 3 or 0)
    Layout[station.id] = station
end

-- Where one sees a booth best, and what to look at.
function Layout.view(station)
    return { station.x, 2.3, station.z + 7.4 }, { station.x, 1.35, station.z - 1 }
end

-- The booth that a place belongs to, or nil between them.
function Layout.at(x, z)
    for _, station in ipairs(Layout.stations) do
        if math.abs(x - station.x) < Layout.width / 2 and z > station.z - 5 and z < station.z + 10.5 then return station end
    end
end

return Layout
