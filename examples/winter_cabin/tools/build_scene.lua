-- Puts the scene together:
--   vetrace-tool run examples/winter_cabin tools/build_scene.lua
local Edit = Modules.require("vetrace/tools/scene.lua")
local Files = Modules.require("vetrace/tools/files.lua")
local Ui = Modules.require("vetrace/tools/ui.lua")
local World = dofile("tools/world.lua")
local C, smooth = Edit.component, World.smooth

local roots = {}
local function add(name, at, components, more)
    local node = Edit.node(Uuid.v5(Uuid.URL, "vetrace/winter_cabin/" .. name), name, Edit.assign({ translation = at, components = components }, more or {}))
    roots[#roots + 1] = node
    return node
end
local function model(name, collision) return C("vetrace.render.model", { path = "assets/models/" .. name .. ".glb", collision = collision or "None" }) end
local function ground(x, z) return World.height(x, z) end

-- ---- Light -----------------------------------------------------------------

add("Sun", nil, {
    C("vetrace.render.directional_light", { color = { 1, 1, 1 }, direction = { 0.75, 0.078, 0.5 }, intensity = 4, shadow_mode = "Soft" }),
    C("vetrace.atmosphere", { enabled = true }),
})
add("Picture", nil, { C("vetrace.render.post_processing", {
    auto_exposure = true, min_exposure = 0.5, max_exposure = 6, exposure = 1, tone_mapper = "Aces",
    bloom = { enabled = true, threshold = 1, intensity = 0.3, radius = 5 },
}) })

-- ---- Ground, snow and water ------------------------------------------------

local land = add("Ground", nil, { model("ground", "Exact") })
land.children = Json.array({ Edit.node(Uuid.v5(Uuid.URL, "vetrace/winter_cabin/Snow"), "Snow", { components = {
    C("vetrace.snow", { depth = World.SNOW, drifts = 0.45, max_slope = 55, lowest = World.WATER + 0.06, refill_minutes = 20 }),
    C("vetrace.render.material", {
        base_color = { 0.9, 0.93, 0.97 }, roughness = 0.85, metallic = 0,
        normal_texture_path = "assets/textures/snow_normal.jpg", normal_scale = 0.8, uv_scale = { 0.5, 0.5 },
    }),
} }) })
-- Wider than the river, below its banks. The script moves it by one picture, over and over.
add("River", { 0, World.WATER, 13.5 }, {
    C("vetrace.render.primitive", { kind = "plane", size = { World.SIZE + 8, 1, 16 }, visible = true }),
    C("vetrace.render.material", {
        base_color = { 0.012, 0.022, 0.028 }, roughness = 0.06, metallic = 0,
        normal_texture_path = "assets/textures/water_normal.jpg", normal_scale = 0.7, uv_scale = { (World.SIZE + 8) / 4, 4 },
    }),
})

add("Ice", nil, { model("ice") })

-- ---- Forest ----------------------------------------------------------------

local function planted(prefix, at, file, scale, turn, collider)
    local components = { model(file) }
    if collider then
        components[#components + 1] = C("vetrace.physics.body", { enabled = true, kind = "static" })
        components[#components + 1] = C("vetrace.physics.collider", collider)
    end
    add(prefix, { at[1], ground(at[1], at[2]) - 0.05, at[2] }, components, { rotation = Edit.yaw(turn), scale = { scale, scale, scale } })
end

local WALKABLE = 32
local function forest(x, z)
    local far = math.sqrt(x * x + (z - 3) ^ 2)
    local house = math.max(math.abs(x) - 5, math.abs(z - 0.5) - 5.5)
    local lawn = math.sqrt((x / 1.35) ^ 2 + (z - 8) ^ 2)
    local river = World.to_river(x, z) - World.river_width(x)
    local path = z > 4 and z < 30 and math.abs(x - World.path(z)) or 9
    if house < 2.5 or lawn < 9.5 or river < 1.6 or path < 3 or (x - 2) ^ 2 + (z - 23) ^ 2 < 14 then return 0 end
    -- A few clearings, and fewer trees where others hide them.
    local open = Files.waves(x / 14 + 3, z / 14, 6)
    return smooth(0.85, 0.55, open) * (0.55 + 0.45 * smooth(8, 20, far)) * (1 - 0.55 * smooth(44, 62, far))
end
local near, far = 0, 0
for _, place in ipairs(World.scatter(1, 3.1, 76, forest)) do
    local x, z, size, turn = table.unpack(place)
    if x * x + (z - 6) ^ 2 < WALKABLE ^ 2 then
        near = near + 1
        local kind = size < 0.3 and 3 or size < 0.62 and 2 or 1
        planted("Spruce " .. near, place, "spruce_" .. kind, 0.8 + 0.45 * Files.noise(x, z, 7), turn, { enabled = true, shape = "capsule", half_extents = { 0.2, 1.4, 0.2 }, })
    else
        far = far + 1
        planted("Far spruce " .. far, place, "far_spruce_" .. (far % 3 + 1), 0.8 + 0.5 * size, turn)
    end
end

local stones = 0
for _, place in ipairs(World.scatter(2, 2.0, 44, function(x, z)
    local river = World.to_river(x, z) - World.river_width(x)
    if math.max(math.abs(x) - 5, math.abs(z - 0.5) - 6) < 1.5 or math.abs(x - World.path(z)) < 2.2 then return 0 end
    if river < 1.2 then return 0.42 * smooth(-1.6, -0.4, river) end
    return 0.05
end)) do
    local x, z, size, turn = table.unpack(place)
    stones = stones + 1
    planted("Rock " .. stones, place, "rock_" .. (stones % 4 + 1), 0.35 + 0.9 * size * size + 0.2, turn)
    roots[#roots].components[1].data.collision = "Convex"
end

-- ---- The cabin and what is around it ----------------------------------------

add("Cabin", nil, { model("cabin", "Exact") })
add("Cabin details", nil, { model("cabin_details") })
-- Its left edge. The script opens it.
add("Door", { -0.5, 0.47, 3.2 }, {
    model("door"),
    C("vetrace.physics.body", { enabled = true, kind = "kinematic" }),
    C("vetrace.physics.collider", { enabled = true, shape = "cube", half_extents = { 0.5, 1.02, 0.03 }, offset = { 0.5, 1.02, 0 } }),
}, { rotation = Edit.yaw(1.9) })
add("Bridge", { World.BRIDGE.x, 0, World.river(World.BRIDGE.x) }, { model("bridge", "Exact") })

local function put(name, file, x, z, turn, scale, collision, up)
    add(name, { x, ground(x, z) + (up or 0), z }, { model(file, collision or "Exact") }, { rotation = Edit.yaw(turn or 0), scale = { scale or 1, scale or 1, scale or 1 } })
    return roots[#roots].transform.translation
end
put("Snowman", "snowman", 4.3, 8.6, -0.25, 1, "Box", World.SNOW - 0.06)
put("Sled", "sled", -2.6, 6.6, 0.7, 1, "Box", World.SNOW - 0.03)
local TREE = { -6.2, 8.2 }
planted("Christmas tree", TREE, "christmas_tree", 1, 0, { enabled = true, shape = "capsule", half_extents = { 0.5, 1.4, 0.5 } })
put("Ornaments", "ornaments", TREE[1], TREE[2], 0, 1, "None", -0.05)
put("Presents", "presents", TREE[1] + 0.75, TREE[2] + 0.9, 0.5, 1, "Box", World.SNOW - 0.05)
for i = 0, 2 do
    put("Fence left " .. i, "fence", -10.4 + i * 2.4, 10.7 - i * 0.12, 0.05, 1, "Box")
    put("Fence right " .. i, "fence", 3.9 + i * 2.4, 10.5 + i * 0.1, -0.04, 1, "Box")
end

-- ---- Lamps, fire and smoke -------------------------------------------------

-- A light for the normal renderer, where only a few things that glow are light sources. Ray
-- tracing doesn't need these.
local function shine(name, at, color, range, more)
    add(name, at, Edit.assign({
        C("vetrace.render.material", { base_color = { 0, 0, 0 }, emissive = color }),
        C("vetrace.render.emissive_light_emitter", { enabled = true, intensity = 1, range = range }),
    }, more or {}))
end
for i, place in ipairs({ { -1.5, 7.7, 0.3 }, { 1.75, 10.2, 2.6 }, { -1.55, 18.4, 0.4 }, { 1.9, 21.2, 2.9 } }) do
    local x, z = World.path(place[2]) + place[1], place[2]
    local at = put("Lantern " .. i, "lantern", x, z, place[3], 1, "Box")
    local flame = { at[1] + math.cos(place[3]) * 0.36, at[2] + 1.33, at[3] - math.sin(place[3]) * 0.36 }
    shine("Flame " .. i, flame, { 9, 4.4, 1.7 }, 9, { [3] = C("vetrace.render.primitive", { kind = "sphere", size = { 0.045, 0.08, 0.045 }, visible = true }) })
    roots[#roots].components[1].data.emissive = { 160, 64, 16 }
    roots[#roots].components[2].data.intensity = 0.05
end
shine("Porch light", { 0, 2.55, 4.9 }, { 8, 4, 1.5 }, 9)
shine("Room light", { 0, 2.3, 0.6 }, { 30, 15, 6 }, 9)
shine("Tree light", { TREE[1] + 1.2, 1.9, TREE[2] + 1.4 }, { 6, 2.6, 1.2 }, 7)

add("Fire", { 4.28, 0.62, 0 }, {
    C("vetrace.render.material", { base_color = { 0, 0, 0 }, emissive = { 3.5, 3.5, 3.5 }, roughness = 1 }),
    C("vetrace.render.emissive_light_emitter", { enabled = true, intensity = 3, range = 7 }),
    C("vetrace.particles.emitter", {
        rate = 90, prewarm = 1, max_particles = 300, shape = "Box", shape_size = { 0.35, 0.02, 0.5 }, direction = { 0, 1, 0 }, spread = 10,
        min_speed = 0.35, max_speed = 0.8, min_lifetime = 0.3, max_lifetime = 0.75, gravity = { 0, 1.0, 0 }, turbulence = 1.6, turbulence_size = 0.4,
        size = 0.2, size_variation = 0.5, size_over_life = { { 0, 1 }, { 1, 0.12 } }, stretch = 0.16, soft_edges = 0.08,
        color_over_life = { { 0, 1, 0.28, 0.045, 0 }, { 0.2, 0.96, 0.234, 0.037, 0.5 }, { 0.6, 0.88, 0.142, 0.021, 0.45 }, { 1, 0.8, 0.05, 0.005, 0 } },
    }),
})
add("Smoke", { 4.62, 7.5, 0 }, {
    C("vetrace.render.material", { base_color = { 1, 1, 1 }, roughness = 1 }),
    C("vetrace.particles.emitter", {
        rate = 7, prewarm = 14, max_particles = 160, shape = "Disc", shape_size = { 0.35, 0, 0.35 }, direction = { 0, 1, 0 }, spread = 8,
        min_speed = 0.6, max_speed = 0.9, min_lifetime = 9, max_lifetime = 14, gravity = { -0.05, 0.03, 0.02 }, drag = 0.1, turbulence = 0.25, turbulence_size = 2.5,
        size = 3.4, size_variation = 0.3, size_over_life = { { 0, 0.14 }, { 1, 1 } }, start_angle = 180, spin = 12, soft_edges = 0.6,
        color_over_life = { { 0, 0.7, 0.7, 0.74, 0 }, { 0.06, 0.75, 0.75, 0.8, 0.3 }, { 0.4, 0.8, 0.8, 0.86, 0.14 }, { 1, 0.85, 0.85, 0.9, 0 } },
        ray_traced = false,
    }),
})
-- The script moves it along with the player.
add("Snowfall", { World.START[1], 9, World.START[2] }, {
    C("vetrace.render.material", { base_color = { 0.95, 0.97, 1 }, roughness = 1 }),
    C("vetrace.particles.emitter", {
        rate = 420, prewarm = 10, max_particles = 6000, shape = "Box", shape_size = { 26, 1, 26 }, direction = { 0.15, -1, 0.1 }, spread = 8,
        min_speed = 0.7, max_speed = 1.2, min_lifetime = 9, max_lifetime = 12, gravity = { 0, 0, 0 }, drag = 0.05, turbulence = 0.5, turbulence_size = 3,
        size = 0.042, size_variation = 0.6, collision = "Die", ray_traced = false,
    }),
})

-- Snow that flies up from feet and snowballs, wherever the script puts them.
for i = 1, 4 do
    add("Puff " .. i, { 0, -5, 0 }, {
        C("vetrace.render.material", { base_color = { 0.95, 0.97, 1 }, roughness = 1 }),
        C("vetrace.particles.emitter", {
            emitting = false, rate = 0, burst = 10, max_particles = 120, shape = "Sphere", shape_size = { 0.12, 0.05, 0.12 }, direction = { 0, 1, 0 }, spread = 70,
            min_speed = 0.3, max_speed = 1.1, min_lifetime = 0.35, max_lifetime = 0.8, gravity = { 0, -5, 0 }, drag = 1.5,
            size = 0.022, size_variation = 0.7, color_over_life = { { 0, 1, 1, 1, 1 }, { 0.6, 1, 1, 1, 0.8 }, { 1, 1, 1, 1, 0 } }, ray_traced = false,
        }),
    })
end

-- ---- Mist, sounds and the player --------------------------------------------

add("Mist", nil, { C("vetrace.render.volumetric_fog", { enabled = false, density = 0.012, color = { 0.8, 0.85, 0.92 }, anisotropy = 0.5 }) })

local function plays(name, at, file, volume, spatial)
    add(name, at, { C("vetrace.audio.source", { path = "assets/audio/" .. file .. ".wav", volume = volume, looping = true, spatial = spatial, play_on_spawn = true, max_distance = 40 }) })
end
plays("Wind", nil, "wind", 0.3, false)
plays("Fire sound", { 3.9, 0.8, 0 }, "fire", 0.9, true)
plays("Music box", { 3.4, 2.0, 0.6 }, "music_box", 0.35, true)
for i, x in ipairs({ -9, 1.6, 12 }) do plays("River sound " .. i, { x, World.WATER, World.river(x) }, "river", 0.5, true) end

for i, place in ipairs({ { -1.9, 9.0 }, { 5.6, 7.2 }, { 3.6, 20.0 } }) do
    local x, z = place[1], place[2]
    add("Big snowball " .. i, { x, ground(x, z) + 0.36, z }, {
        C("vetrace.render.model", { path = "assets/models/snowball.glb", collision = "None" }),
        C("vetrace.physics.body", { enabled = true, kind = "dynamic" }),
        C("vetrace.physics.collider", { enabled = true, shape = "sphere", half_extents = { 0.33, 0.33, 0.33 } }),
    })
end
local x, z = World.START[1], World.START[2]
add("Player", { x, ground(x, z) + 0.9, z }, { C("vetrace.physics.character_body_3d", { radius = 0.28, height = 1.7, step_height = 0.38, jump_speed = 4.2 }) })
-- Nobody gets lost in the woods.
for i = 0, 23 do
    local a = i / 24 * 2 * math.pi
    add("Edge " .. i, { math.sin(a) * 30.5, 8, 6 + math.cos(a) * 30.5 }, {
        C("vetrace.physics.body", { enabled = true, kind = "static" }),
        C("vetrace.physics.collider", { enabled = true, shape = "cube", half_extents = { 4.2, 14, 0.4 } }),
    }, { rotation = Edit.yaw(a) })
end

local left = Ui.builder("winter_cabin/", { anchor = { 0, 0 }, z = 40, color = { 0.95, 0.97, 1 } })
roots[#roots + 1] = left:panel("Hud card", { 16, 16, 300, 196 }, { background = { 0.02, 0.03, 0.06 } })
for i = 1, 8 do roots[#roots + 1] = left:label("Hud line " .. i, { 30, 4 + i * 22, 276, 20 }, { font_size = 14 }) end
local bottom = Ui.builder("winter_cabin/", { anchor = { 0.5, 1 }, z = 40, color = { 0.85, 0.9, 0.95 } })
roots[#roots + 1] = bottom:label("Hud keys", { 140, 690, 1000, 22 }, { font_size = 13, align = "Center" })

print(near .. " spruces near, " .. far .. " far away, " .. stones .. " rocks")

Scene.save("assets/scenes/cabin.vscene", { version = 1, name = "Winter cabin", resources = { source_files = Json.array() }, roots = Json.array(roots) }, { layout = "lines" })
