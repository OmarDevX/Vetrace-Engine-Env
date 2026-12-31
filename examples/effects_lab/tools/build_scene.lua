-- Puts the lab's scene together:
--   vetrace-tool run examples/effects_lab tools/build_scene.lua
local Edit = Modules.require("vetrace/tools/scene.lua")
local Ui = Modules.require("vetrace/tools/ui.lua")
local C = Edit.component

local roots = {}
local function add(name, at, components)
    roots[#roots + 1] = Edit.node(Uuid.v5(Uuid.URL, "vetrace/effects_lab/" .. name), name, { translation = at, components = components })
end

-- Whatever can be seen can be focused on, so it needs a collider.
local function shape(name, kind, size, at, color, more, body)
    add(name, at, {
        C("vetrace.render.primitive", { kind = kind, size = size, visible = true }),
        C("vetrace.render.material", Edit.assign({ base_color = color, roughness = 0.7, metallic = 0 }, more or {})),
        C("vetrace.physics.body", { enabled = true, kind = body or "static" }),
        C("vetrace.physics.collider", { enabled = true, shape = kind, half_extents = { size[1] / 2, size[2] / 2, size[3] / 2 } }),
    })
end
local function cube(name, size, at, color, more) shape(name, "cube", size, at, color, more) end
local function ball(name, size, at, color, more, body) shape(name, "sphere", { size, size, size }, at, color, more, body) end

local WOOD, WALL, GREY = { 0.3, 0.25, 0.2 }, { 0.42, 0.4, 0.38 }, { 0.45, 0.45, 0.42 }

add("Sun", nil, {
    C("vetrace.render.directional_light", { color = { 1, 0.95, 0.85 }, direction = { 0.45, -0.8, 0.12 }, intensity = 4, shadow_mode = "Soft" }),
    C("vetrace.atmosphere", { enabled = true }),
})
add("Spot", { 2.6, 3.2, 1.2 }, { C("vetrace.render.spot_light", {
    color = { 0.6, 0.8, 1 }, direction = { -0.45, -1, -0.6 }, intensity = 0, range = 12,
    inner_cone_angle = 0.25, outer_cone_angle = 0.4, shadow_mode = "Soft",
}) })
add("Mist", nil, { C("vetrace.render.volumetric_fog", { enabled = true, density = 0.08, color = { 0.6, 0.65, 0.7 }, anisotropy = 0.4 }) })
add("Picture", nil, { C("vetrace.render.post_processing", {
    auto_exposure = true, min_exposure = 0.3, max_exposure = 1.1, exposure = 0.8, tone_mapper = "Aces",
    bloom = { enabled = true, threshold = 1, intensity = 0.25, radius = 4 },
}) })
cube("Ground", { 120, 1, 120 }, { 0, -0.5, -20 }, GREY)

-- Below the slats, which cut the sun into shafts.
for i = 0, 5 do cube("Slat " .. i, { 0.7, 0.1, 6 }, { -3.4 + i * 1.35, 3.6, -3 }, WOOD) end
for _, z in ipairs({ -5.8, -0.2 }) do
    cube("Beam " .. z, { 7.7, 0.2, 0.2 }, { 0, 3.45, z }, WOOD)
    for _, x in ipairs({ -3.6, 3.6 }) do cube(("Post %s %s"):format(x, z), { 0.2, 3.35, 0.2 }, { x, 1.675, z }, WOOD) end
end
ball("Red ball", 0.9, { -0.75, 0.45, 0.8 }, { 0.8, 0.2, 0.12 }, { roughness = 0.5 })
cube("White box", { 0.7, 0.7, 0.7 }, { 0.7, 0.35, 1 }, { 0.8, 0.8, 0.8 })
cube("Blue box", { 1, 1.6, 1 }, { 0.2, 0.8, -4.2 }, { 0.15, 0.35, 0.75 })
ball("Green ball", 1.2, { -1.9, 0.6, -3.6 }, { 0.2, 0.6, 0.25 })

-- Things that move, for motion blur.
ball("Rolling ball", 0.8, { 0, 0.4, 4.6 }, { 0.9, 0.7, 0.1 }, { roughness = 0.4 }, "kinematic")
cube("Fan post", { 0.12, 2, 0.12 }, { -6, 1, -1.1 }, GREY)
add("Fan", { -6, 2, -1 }, {
    C("vetrace.render.primitive", { kind = "cube", size = { 2.4, 0.3, 0.06 }, visible = true }),
    C("vetrace.render.material", { base_color = { 0.75, 0.1, 0.08 }, roughness = 0.5, metallic = 0 }),
})

-- Small lamps, which turn into discs out of focus, in rows that go far away.
for row = 0, 3 do
    for i = 0, 6 do
        ball(("Lamp %d %d"):format(row, i), 0.12, { -3.2 + i * 1.1 + row * 0.4, 1.6 + (i * 37 + row * 23) % 17 * 0.08, -6.5 - row * 5 }, { 0, 0, 0 },
            { emissive = (i + row) % 2 == 0 and { 14, 4, 12 } or { 14, 9, 3 } })
    end
end
for i = 0, 5 do cube("Pillar " .. i, { 0.6, 3, 0.6 }, { -5.5, 1.5, -5 - i * 4 }, { 0.7, 0.68, 0.64 }) end

-- A room that only has light from its windows and the door.
local x, z, wide, deep, high = 11, -4, 9, 8, 4.4
cube("Room roof", { wide + 0.3, 0.3, deep + 0.3 }, { x, high + 0.15, z }, WALL)
cube("Room back", { wide, high, 0.3 }, { x, high / 2, z - deep / 2 }, WALL)
cube("Room side", { 0.3, high, deep }, { x + wide / 2, high / 2, z }, WALL)
cube("Room front", { wide - 1.6, high, 0.3 }, { x - 0.8, high / 2, z + deep / 2 }, WALL)
cube("Room lintel", { 1.6, high - 2.4, 0.3 }, { x + wide / 2 - 0.8, (high + 2.4) / 2, z + deep / 2 }, WALL)
cube("Window sill", { 0.3, 1, deep }, { x - wide / 2, 0.5, z }, WALL)
cube("Window top", { 0.3, high - 3.6, deep }, { x - wide / 2, (high + 3.6) / 2, z }, WALL)
for i = 0, 4 do cube("Window wall " .. i, { 0.3, 2.6, 1.0 }, { x - wide / 2, 2.3, z - 3.5 + i * 1.75 }, WALL) end
cube("Plinth", { 0.8, 0.9, 0.8 }, { x - 1.2, 0.45, z - 0.6 }, { 0.6, 0.6, 0.58 })
ball("Gold ball", 0.9, { x - 1.2, 1.35, z - 0.6 }, { 1, 0.76, 0.33 }, { metallic = 1, roughness = 0.25 })
cube("Crate", { 1, 1, 1 }, { x + 1.8, 0.5, z - 2 }, WOOD)

local left = Ui.builder("effects_lab/", { anchor = { 0, 0 }, z = 40, color = { 0.95, 0.97, 1 } })
roots[#roots + 1] = left:panel("Hud card", { 16, 16, 330, 288 }, { background = { 0.02, 0.03, 0.05 } })
for i = 1, 12 do roots[#roots + 1] = left:label("Hud line " .. i, { 30, 2 + i * 22, 306, 20 }, { font_size = 14 }) end
local middle = Ui.builder("effects_lab/", { anchor = { 0.5, 0.5 }, z = 40, color = { 1, 1, 1 } })
roots[#roots + 1] = middle:label("Hud cross", { 625, 345, 30, 30 }, { font_size = 18, align = "Center" })
local bottom = Ui.builder("effects_lab/", { anchor = { 0.5, 1 }, z = 40, color = { 0.85, 0.9, 0.95 } })
roots[#roots + 1] = bottom:label("Hud keys", { 140, 690, 1000, 22 }, { font_size = 13, align = "Center" })

Scene.save("assets/scenes/lab.vscene", { version = 1, name = "Effects lab", resources = { source_files = Json.array() }, roots = Json.array(roots) }, { layout = "lines" })
