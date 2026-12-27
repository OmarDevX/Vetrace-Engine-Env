-- Puts the playground's scene together:
--   vetrace-tool run examples/playground tools/build_scene.lua
-- Change a booth here rather than in the scene, which is written anew each time.
local Edit = Modules.require("vetrace/tools/scene.lua")
local Ui = Modules.require("vetrace/tools/ui.lua")
local Layout = dofile("assets/scripts/layout.lua")
local C = Edit.component

local WHITE, GREY = { 0.7, 0.7, 0.68 }, { 0.22, 0.23, 0.25 }
local RED, GREEN, BLUE = { 0.8, 0.12, 0.08 }, { 0.12, 0.6, 0.18 }, { 0.1, 0.25, 0.8 }
local YELLOW, GOLD = { 0.9, 0.65, 0.1 }, { 1.0, 0.76, 0.33 }

-- ---- Helpers ---------------------------------------------------------------

local function id(name) return Uuid.v5(Uuid.URL, "vetrace/playground/" .. name) end

-- Degrees around x, then y, then z.
local function turned(x, y, z)
    local a, b, c = math.rad(x or 0) / 2, math.rad(y or 0) / 2, math.rad(z or 0) / 2
    local sx, cx, sy, cy, sz, cz = math.sin(a), math.cos(a), math.sin(b), math.cos(b), math.sin(c), math.cos(c)
    return {
        sx * cy * cz - cx * sy * sz, cx * sy * cz + sx * cy * sz,
        cx * cy * sz - sx * sy * cz, cx * cy * cz + sx * sy * sz,
    }
end

local function material(color, more)
    return Edit.assign({ base_color = color, roughness = 0.75, metallic = 0 }, more or {})
end

local COLLIDERS = {
    cube = function(size) return "cube", { size[1] / 2, size[2] / 2, size[3] / 2 } end,
    sphere = function(size) return "sphere", { size[1] / 2, size[1] / 2, size[1] / 2 } end,
    capsule = function(size) return "capsule", { size[1] / 2, size[2] / 2, size[3] / 2 } end,
}

local Booth = {}
Booth.__index = Booth

-- `tag` is put behind each name, so that scripts find the right "Ball".
local function booth(name, tag) return setmetatable({ name = name, tag = tag, nodes = {} }, Booth) end

-- Anything with components. `opts` has `at`, `turn` and `scale`.
function Booth:add(name, components, opts)
    opts = opts or {}
    local node = Edit.node(id(self.name .. "/" .. name), self.tag and ("%s (%s)"):format(name, self.tag) or name, {
        translation = opts.at, rotation = opts.turn and turned(table.unpack(opts.turn)), scale = opts.scale,
        components = components, children = opts.children,
    })
    self.nodes[#self.nodes + 1] = node
    return node
end

-- A shape. With `body` (static, dynamic or kinematic) things can touch it.
function Booth:shape(name, kind, size, at, look, opts)
    opts = Edit.assign({ at = at }, opts or {})
    local components = {
        C("vetrace.render.primitive", { kind = kind, size = size, visible = true }),
        C("vetrace.render.material", look),
    }
    if opts.body then
        local shape, half = COLLIDERS[kind](size)
        components[#components + 1] = C("vetrace.physics.body", { enabled = true, kind = opts.body })
        components[#components + 1] = C("vetrace.physics.collider", {
            enabled = true, shape = shape, half_extents = half, friction = opts.friction, restitution = opts.bounce,
        })
    end
    for _, component in ipairs(opts.with or {}) do components[#components + 1] = component end
    return self:add(name, components, opts)
end

function Booth:cube(name, size, at, look, opts) return self:shape(name, "cube", size, at, look, opts) end

function Booth:ball(name, size, at, look, opts) return self:shape(name, "sphere", { size, size, size }, at, look, opts) end

-- Stands on the floor, with its top at `height`.
function Booth:plinth(name, x, z, height, size)
    return self:cube(name, { size or 1.2, height, size or 1.2 }, { x, height / 2, z }, material(WHITE), { body = "static" })
end

function Booth:model(name, path, at, opts)
    return self:add(name, { C("vetrace.render.model", { path = path, collision = opts and opts.collision or "None" }) },
        Edit.assign({ at = at }, opts or {}))
end

function Booth:label(name, text, at, size, more)
    more = more or {}
    return self:add(name, {
        C("vetrace.ui.label", { text = text, font_size = size, color = more.color or { 1, 1, 1 }, align = "Center", anchor = "TopLeft" }),
        C("vetrace.ui.world_space", {
            anchor = "BottomCenter", background = { 0.02, 0.03, 0.05 }, background_alpha = more.alpha or 0.6,
            max_distance = more.far or 34, padding_px = { 9, 4 }, screen_offset_px = { 0, 0 }, size_px = { 0, 0 },
            visible = true, z_order = 0,
        }),
    }, { at = at })
end

local function shadowed(kind, data)
    return C("vetrace.render." .. kind .. "_light", Edit.assign({ color = { 1, 1, 1 }, shadow_mode = "Soft" }, data))
end

local presets = Json.decode(assert(io.open("tools/particle_presets.json")):read("a"))

local function preset(name, changes)
    local components = {}
    for kind, data in pairs(presets[name]) do
        data = Edit.copy(data)
        if kind == "vetrace.particles.emitter" then Edit.assign(data, changes or {}) end
        components[#components + 1] = C(kind, data)
    end
    table.sort(components, function(a, b) return a.type < b.type end)
    return components
end

local function emitter(data, look)
    return {
        C("vetrace.particles.emitter", Edit.assign(Edit.copy(presets.sparks["vetrace.particles.emitter"]), data)),
        C("vetrace.render.material", look),
    }
end

local function shader(path, params, a, b, more)
    local file = assert(io.open(path))
    local source = file:read("a")
    file:close()
    return C("vetrace.render.custom_shader_material", Edit.assign({
        asset_path = path, shader_id = "playground." .. path:match("([%w_]+)%.wgsl$"), wgsl_source = source,
        params = Json.array(params), fallback_color_a = a, fallback_color_b = b, vertex_interface = "Legacy",
    }, more or {}))
end

-- ---- The booths ------------------------------------------------------------

local Booths = {}

function Booths.materials(b)
    b:cube("Step", { 10.4, 1.1, 1.6 }, { 0, 0.55, -2.6 }, material(GREY), { body = "static" })
    for i = 0, 5 do
        local x, roughness = -4 + i * 1.6, i / 5
        b:ball("Metal " .. i, 1.2, { x, 1.7, -2.6 }, material(({ GOLD, { 0.95, 0.64, 0.54 }, { 0.9, 0.9, 0.92 } })[i % 3 + 1], { metallic = 1, roughness = roughness }))
        b:ball("Plastic " .. i, 1.2, { x, 0.6, 0 }, material(({ RED, BLUE, GREEN })[i % 3 + 1], { roughness = roughness }))
    end
end

function Booths.shapes(b)
    local shapes = {
        { "Cube", "cube", { 1, 1, 1 }, RED }, { "Sphere", "sphere", { 1.1, 1.1, 1.1 }, YELLOW },
        { "Capsule", "capsule", { 0.7, 1.5, 0.7 }, GREEN }, { "Plane", "plane", { 1.2, 0, 1.2 }, BLUE },
        { "Quad", "quad", { 1.2, 1, 1.2 }, { 0.6, 0.2, 0.7 } },
    }
    for i, shape in ipairs(shapes) do
        local x = -4.4 + (i - 1) * 2.2
        b:plinth(shape[1] .. " plinth", x, -2.4, 0.8)
        b:shape(shape[1], shape[2], shape[3], { x, 1.75, -2.4 }, material(shape[4], { roughness = 0.45 }), { turn = i > 3 and { 60, 0, 0 } or { 0, 25, 0 } })
        b:label(shape[1] .. " name", shape[1], { x, 0.55, -1.7 }, 13, { far = 16 })
    end
    b:plinth("Knot plinth", -2.2, 0.8, 0.5, 1.8)
    b:model("Knot", "assets/models/knot.obj", { -2.2, 1.25, 0.8 }, { turn = { 70, 0, 0 } })
    b:label("Knot name", "knot.obj", { -2.2, 0.3, 1.8 }, 13, { far = 16 })
    b:plinth("Block plinth", 2.2, 0.8, 0.5, 1.8)
    b:model("Block", "assets/models/block.glb", { 2.2, 0.5, 0.8 }, { turn = { 0, 30, 0 }, scale = { 0.8, 0.8, 0.8 }, collision = "Convex" })
    b:label("Block name", "block.glb", { 2.2, 0.3, 1.8 }, 13, { far = 16 })
end

function Booths.textures(b)
    local bricks = "assets/textures/bricks.png"
    b:cube("One picture", { 1.6, 1.6, 1.6 }, { -4.2, 0.8, -2 }, material({ 1, 1, 1 }, { base_color_texture_path = bricks }), { turn = { 0, 25, 0 } })
    b:cube("Three by three", { 1.6, 1.6, 1.6 }, { -4.2, 2.4, -2 }, material({ 1, 1, 1 }, { base_color_texture_path = bricks, uv_scale = { 3, 3 } }), { turn = { 0, 40, 0 } })
    b:model("Every map", "assets/models/block.glb", { -1.6, 0, -2 }, { turn = { 0, 30, 0 }, scale = { 1.4, 1.4, 1.4 } })
    for i = 0, 2 do
        b:shape("Leaves " .. i, "quad", { 2.4, 1, 2.4 }, { 1.6, 1.3, -2 }, material({ 1, 1, 1 }, {
            base_color_texture_path = "assets/textures/leaves.png", alpha_mode = "Mask", alpha_cutoff = 0.5,
        }), { turn = { 90, 0, i * 60 } })
    end
    for i, color in ipairs({ RED, GREEN, BLUE }) do
        b:cube("Pane " .. i, { 1.2, 1.6, 0.05 }, { 3.3 + i * 0.45, 0.5 + i * 0.35, -2.2 + i * 0.5 }, material(color, { alpha = 0.45, alpha_mode = "Blend", roughness = 0.2 }))
    end
    b:add("Sprite", {
        C("vetrace.render.sprite_3d", { billboard = true, size = { 1.2, 1.2 }, texture_path = "assets/textures/ball_2d.png" }),
        C("vetrace.render.material", material({ 1, 1, 1 }, { alpha_mode = "Mask", alpha_cutoff = 0.4 })),
    }, { at = { 0, 0.7, 1 } })
end

function Booths.mirrors(b)
    b:cube("Mirror", { 5, 2.8, 0.08 }, { -2.2, 1.7, -3.2 }, material({ 0.95, 0.95, 0.95 }, { metallic = 1, roughness = 0 }))
    b:cube("Mirror frame", { 5.3, 3.1, 0.06 }, { -2.2, 1.7, -3.26 }, material({ 0.25, 0.14, 0.07 }))
    b:plinth("Ball plinth", 3.4, -2.2, 0.5, 1.6)
    b:ball("Polished ball", 1.8, { 3.4, 1.4, -2.2 }, material({ 0.95, 0.95, 0.95 }, { metallic = 1, roughness = 0.01 }))
    b:cube("Brushed steel", { 1.3, 1.3, 1.3 }, { 1.4, 0.66, 0.4 }, material({ 0.75, 0.77, 0.8 }, { metallic = 1, roughness = 0.28 }), { turn = { 0, 30, 0 } })
    b:cube("Red box", { 0.8, 0.8, 0.8 }, { -3.6, 0.4, -0.9 }, material(RED), { turn = { 0, 20, 0 } })
    b:ball("Moving ball", 0.7, { -1.2, 0.8, -1.2 }, material(YELLOW, { roughness = 0.4 }))
    -- For the normal renderer, which has no rays to follow.
    b:add("Reflection probe", { C("vetrace.render.reflection_probe", {
        capture_mode = "Realtime", capture_resolution = 256, half_extents = { 6, 3, 5 }, update_interval_seconds = 0.5, blend_distance = 1,
    }) }, { at = { 0, 1.6, 0 } })
end

function Booths.glass(b)
    local glass = function(color, more) return material(color, Edit.assign({ is_glass = true, ior = 1.5, roughness = 0 }, more or {})) end
    for i = 0, 7 do
        b:cube("Stripe " .. i, { 0.6, 2.8, 0.1 }, { -4.9 + i * 1.4, 1.4, -3.8 }, material(({ RED, YELLOW, BLUE, GREEN })[i % 4 + 1]))
    end
    b:cube("Table", { 10.4, 0.7, 2.2 }, { 0, 0.35, -1.6 }, material(WHITE), { body = "static" })
    b:ball("Clear ball", 1.4, { -4.2, 1.41, -1.6 }, glass({ 1, 1, 1 }))
    b:cube("Tinted cube", { 1.1, 1.1, 1.1 }, { -2.2, 1.26, -1.6 }, glass({ 0.4, 0.85, 0.6 }), { turn = { 0, 30, 0 } })
    b:ball("Water drop", 1.3, { -0.3, 1.36, -1.6 }, glass({ 0.92, 0.97, 1 }, { ior = 1.33 }))
    b:ball("Frosted ball", 1.3, { 1.5, 1.36, -1.6 }, glass({ 1, 1, 1 }, { roughness = 0.35 }))
    b:cube("Thin pane", { 1.4, 1.8, 0.03 }, { 3, 1.62, -1.5 }, glass({ 0.75, 0.9, 1 }, { thin_glass = true }), { turn = { 0, -20, 0 } })
    b:model("Goblet", "assets/models/goblet.glb", { 4.4, 0.71, -1.5 }, { scale = { 1.3, 1.3, 1.3 } })
end

function Booths.pile(b)
    for _, side in ipairs({ -1, 1 }) do
        b:cube("Side " .. side, { 0.2, 0.5, 6 }, { side * 5, 0.25, -0.6 }, material(GREY), { body = "static" })
        b:cube("Edge " .. side, { 10.2, 0.5, 0.2 }, { 0, 0.25, -0.6 + side * 3 }, material(GREY), { body = "static" })
    end
    local number = 0
    for row = 0, 4 do
        for i = 0, 4 - row do
            number = number + 1
            b:cube("Box " .. number, { 0.8, 0.8, 0.8 }, { -3.4 + i * 0.86 + row * 0.43, 0.42 + row * 0.82, -2 },
                material(({ RED, YELLOW, BLUE })[(row + i) % 3 + 1]), { body = "dynamic" })
        end
    end
    for i = 0, 3 do
        b:ball("Ball " .. i, 0.7, { 1.2 + i * 1, 4, -2 }, material({ 0.2 + i * 0.25, 0.5, 0.9 - i * 0.25 }, { roughness = 0.3 }), { body = "dynamic", bounce = i * 0.3 })
        b:label("Bounce " .. i, ("%d%%"):format(i * 30), { 1.2 + i * 1, 0.1, -0.9 }, 12, { far = 14 })
    end
    b:cube("Slide", { 3.4, 0.15, 1.8 }, { 2.7, 1, 1 }, material(WHITE), { body = "static", turn = { 0, 0, 24 }, friction = 0.3 })
    b:cube("Slippery", { 0.5, 0.5, 0.5 }, { 3.7, 2, 0.6 }, material({ 0.6, 0.85, 1 }, { roughness = 0.05 }), { body = "dynamic", friction = 0, turn = { 0, 0, 24 } })
    b:cube("Grippy", { 0.5, 0.5, 0.5 }, { 3.7, 2, 1.4 }, material({ 0.15, 0.15, 0.15 }), { body = "dynamic", friction = 2, turn = { 0, 0, 24 } })
    b:shape("Capsule", "capsule", { 0.6, 1.4, 0.6 }, { -1.6, 3, 1 }, material(GREEN), { body = "dynamic", turn = { 0, 0, 40 } })
end

function Booths.forces(b)
    b:cube("Launch pad", { 1.6, 0.12, 1.6 }, { -3.6, 0.06, -1.5 }, material({ 0.1, 0.1, 0.1 }, { emissive = { 0.1, 1.2, 0.5 } }), { body = "static" })
    b:ball("Launched ball", 0.8, { -3.6, 0.6, -1.5 }, material(YELLOW), { body = "dynamic" })
    b:cube("Pusher", { 0.3, 0.8, 2 }, { -1.4, 0.42, -1.5 }, material(BLUE), { body = "kinematic" })
    for i = 0, 2 do
        b:cube("Pushed " .. i, { 0.5, 0.5, 0.5 }, { 0.2, 0.3, -2.2 + i * 0.7 }, material(RED), { body = "dynamic" })
    end
    b:shape("Laser stand", "capsule", { 0.4, 1.4, 0.4 }, { 3.6, 0.7, -1 }, material(GREY))
    b:cube("Laser beam", { 0.03, 0.03, 1 }, { 3.6, 1.2, -1 }, material({ 0, 0, 0 }, { emissive = { 6, 0.3, 0.2 } }))
    b:ball("Laser dot", 0.14, { 3.6, 1.2, -2 }, material({ 0, 0, 0 }, { emissive = { 10, 0.6, 0.4 } }))
    b:cube("Laser target", { 0.6, 1.8, 0.6 }, { 4.9, 0.9, -2.6 }, material(WHITE), { body = "static" })
    b:cube("Laser target 2", { 0.6, 1.8, 0.6 }, { 2.2, 0.9, 0.8 }, material(WHITE), { body = "static" })
    b:label("Laser text", "0.0 m", { 3.6, 1.9, -1 }, 14, { far = 18 })

    -- Hinges and ball joints.
    local wood, steel = material({ 0.35, 0.2, 0.1 }), material({ 0.6, 0.62, 0.65 }, { metallic = 1, roughness = 0.3 })
    b:cube("Door frame", { 0.14, 2.1, 0.14 }, { -4.6, 1.05, 2.2 }, material(GREY), { body = "static" })
    b:cube("Door", { 1.1, 1.9, 0.08 }, { -3.92, 1, 2.2 }, wood, { body = "dynamic", with = {
        C("vetrace.physics.revolute_joint", { anchor = { -0.6, 0, 0 }, axis = { 0, 1, 0 }, limits = { -1.9, 1.9 }, target = Json.null }),
    } })
    for _, x in ipairs({ -1.8, 2.2 }) do b:cube("Gallows " .. x, { 0.14, 2.7, 0.14 }, { x, 1.35, 2.2 }, material(GREY), { body = "static" }) end
    b:cube("Gallows beam", { 4.2, 0.14, 0.14 }, { 0.2, 2.75, 2.2 }, material(GREY), { body = "static" })
    b:ball("Pendulum", 0.6, { -0.6, 1, 2.2 }, steel, { body = "dynamic", with = { C("vetrace.physics.ball_joint", { anchor = { 0, 1.65, 0 }, target = Json.null }) }, children = {
        Edit.node(id("forces/Pendulum rod"), "Pendulum rod", { translation = { 0, 0.85, 0 }, components = {
            C("vetrace.render.primitive", { kind = "cube", size = { 0.03, 1.6, 0.03 }, visible = true }), C("vetrace.render.material", steel),
        } }),
    } })
    -- The script hangs each link on the one above.
    for i = 1, 5 do
        b:shape("Link " .. i, "capsule", { 0.12, 0.34, 0.12 }, { 1.1, 2.85 - i * 0.36, 2.2 }, material(i % 2 == 0 and GOLD or { 0.6, 0.62, 0.65 }, { metallic = 1, roughness = 0.25 }), { body = "dynamic" })
    end
    b:label("Gravity text", "", { 0, 3, 0 }, 14, { far = 18 })
end

function Booths.walking(b)
    for i = 1, 5 do
        b:cube("Stair " .. i, { 1.8, 0.28 * i, 0.5 }, { -4, 0.14 * i, 1.8 - i * 0.5 }, material(WHITE), { body = "static" })
    end
    b:cube("Balcony", { 9.8, 0.2, 1.6 }, { 0, 1.3, -1.8 }, material(GREY), { body = "static" })
    b:cube("Ramp", { 1.8, 0.2, 3.6 }, { 4, 0.6, 0.65 }, material(YELLOW), { body = "static", turn = { 23, 0, 0 } })
    b:cube("Too steep", { 1.4, 0.2, 2.2 }, { 1.8, 0.62, 0 }, material(RED), { body = "static", turn = { 64, 0, 0 } })
    b:cube("Moving platform", { 1.6, 0.2, 1.4 }, { -1, 0.5, 1 }, material(BLUE), { body = "kinematic" })
    b:shape("Robot", "capsule", { 0.6, 1.2, 0.6 }, { -4, 0.7, 2.6 }, material({ 0.9, 0.5, 0.1 }, { metallic = 0.6, roughness = 0.3 }), {
        with = { C("vetrace.physics.character_body_3d", { radius = 0.3, height = 1.2, step_height = 0.35, jump_speed = 5 }) },
    })
    b:label("Robot name", "", { -4, 2, 2.6 }, 13, { far = 16 })
end

function Booths.animation(b)
    local poses = { "Idle", "Walking_A", "Sit_Chair_Idle", "Death_A_Pose" }
    for i, clip in ipairs(poses) do
        local x = -4.4 + (i - 1) * 1.7
        b:model("Hero " .. i, "assets/models/hero.glb", { x, 0.03, -1.8 })
        b:label("Clip " .. i, clip, { x, 0.1, -0.6 }, 12, { far = 16 })
    end
    b:cube("Chair", { 0.7, 0.45, 0.6 }, { -1, 0.25, -2.1 }, material({ 0.4, 0.25, 0.12 }))
    b:plinth("Machine plinth", 3.4, -1.8, 0.5, 1)
    b:cube("Machine table", { 4, 0.1, 1.4 }, { 3.5, 0.5, -1.8 }, material(WHITE), { body = "static" })
    b:model("Machine", "assets/models/machine.glb", { 2.9, 0.55, -1.8 })
end

function Booths.crowd(b)
    for _, side in ipairs({ -1, 1 }) do
        b:cube("Side " .. side, { 0.2, 2, 6 }, { side * 4, 1, -0.6 }, material({ 0.6, 0.8, 0.9 }, { alpha = 0.25, alpha_mode = "Blend" }), { body = "static" })
        b:cube("Edge " .. side, { 8.2, 2, 0.2 }, { 0, 1, -0.6 + side * 3 }, material({ 0.6, 0.8, 0.9 }, { alpha = 0.25, alpha_mode = "Blend" }), { body = "static" })
    end
    b:label("Count", "0 boxes", { 0, 2.6, 0 }, 16, { far = 24 })
end

function Booths.effects(b)
    local list = { "fire", "smoke", "sparks", "magic", "explosion", "rain", "snow", "confetti" }
    for i, name in ipairs(list) do
        local column, row = (i - 1) % 4, (i - 1) // 4
        local x, z = -4.2 + column * 2.8, row == 0 and -2.8 or 1
        local above = name == "rain" or name == "snow"
        b:plinth(name .. " plinth", x, z, 0.3, 1.4)
        local changes = { despawn_when_done = false }
        if above then changes = Edit.assign(changes, { shape_size = { 1.6, 0.1, 1.6 }, rate = 60, max_lifetime = 1.6, min_lifetime = 1.2 }) end
        if name == "explosion" then changes.emitting = false end
        b:add(name, preset(name, changes), { at = { x, above and 3.2 or 0.35, z }, scale = above and { 1, 1, 1 } or { 0.6, 0.6, 0.6 } })
        b:label(name .. " name", name, { x, 0.05, z + 0.8 }, 13, { far = 18 })
    end
end

function Booths.custom_effects(b)
    local dark = { 0, 0, 0 }
    -- A rocket that leaves sparks and bursts into stars, which crackle as they go out.
    local rocket = b:add("Rocket", emitter({
        emitting = false, rate = 0, burst = 1, spread = 4, min_speed = 9, max_speed = 9, gravity = { 0, -5, 0 },
        min_lifetime = 1.3, max_lifetime = 1.3, size = 0.12, stretch = 0.03, collision = "Ignore",
    }, material(dark, { emissive = { 9, 7, 4 } })), { at = { -3.6, 0.3, -2 } })
    rocket.children = Json.array({
        Edit.node(id("custom_effects/Rocket tail"), "Rocket tail", { components = emitter({
            emitting = true, trigger = "ParentFlight", rate = 90, burst = 0, spread = 180, min_speed = 0.1, max_speed = 0.6,
            min_lifetime = 0.3, max_lifetime = 0.7, size = 0.05, gravity = { 0, -2, 0 }, collision = "Ignore",
        }, material(dark, { emissive = { 6, 3, 1 } })) }),
        Edit.node(id("custom_effects/Stars"), "Stars", {
            components = emitter({
                emitting = true, trigger = "ParentDeath", rate = 0, burst = 90, spread = 180, min_speed = 3, max_speed = 3.6,
                min_lifetime = 1.2, max_lifetime = 1.6, size = 0.09, drag = 1.2, gravity = { 0, -1.5, 0 }, trail = 0.25, collision = "Ignore",
                start_color = { { 0, 1, 0.3, 0.2, 1 }, { 0.5, 0.3, 0.6, 1, 1 }, { 1, 0.4, 1, 0.4, 1 } },
            }, material(dark, { emissive = { 7, 7, 7 } })),
            children = { Edit.node(id("custom_effects/Crackle"), "Crackle", { components = emitter({
                emitting = true, trigger = "ParentDeath", rate = 0, burst = 4, spread = 180, min_speed = 0.5, max_speed = 1.5,
                min_lifetime = 0.1, max_lifetime = 0.3, size = 0.04, collision = "Ignore",
            }, material(dark, { emissive = { 9, 9, 7 } })) }) },
        }),
    })
    b:cube("Rocket stand", { 0.5, 0.3, 0.5 }, { -3.6, 0.15, -2 }, material(GREY))

    b:add("Whirl", emitter({
        rate = 14, burst = 0, shape = "Ring", shape_size = { 1.6, 1, 1.6 }, min_speed = 0.1, max_speed = 0.4, spread = 30, orbit_force = 3, radial_force = -2.5,
        turbulence = 0.6, min_lifetime = 2, max_lifetime = 3, size = 0.07, trail = 0.5, gravity = { 0, 0.4, 0 }, collision = "Ignore",
        start_color = { { 0, 0.2, 0.8, 1, 1 }, { 1, 0.8, 0.3, 1, 1 } }, color_over_life = { { 0, 1, 1, 1, 0 }, { 0.2, 1, 1, 1, 1 }, { 1, 1, 1, 1, 0 } },
    }, material(dark, { emissive = { 5, 5, 5 }, alpha_mode = "Additive" })), { at = { -0.8, 1.4, -2 } })

    local cubes = emitter({
        rate = 12, burst = 0, form = "Mesh", spread = 35, min_speed = 3, max_speed = 4.5, min_lifetime = 2.5, max_lifetime = 3.5, size = 0.18, size_variation = 0.5,
        gravity = { 0, -9.8, 0 }, collision = "Bounce", bounce = 0.55, spin = 300, start_angle = 180, stretch = 0,
        start_color = { { 0, 0.9, 0.3, 0.2, 1 }, { 0.5, 0.95, 0.75, 0.2, 1 }, { 1, 0.2, 0.5, 0.9, 1 } },
        color_over_life = { { 0, 1, 1, 1, 1 } }, size_over_life = { { 0, 1 }, { 0.85, 1 }, { 1, 0 } },
    }, material({ 1, 1, 1 }, { roughness = 0.5 }))
    cubes[#cubes + 1] = C("vetrace.render.primitive", { kind = "cube", size = { 1, 1, 1 }, visible = true })
    b:add("Bouncing cubes", cubes, { at = { 1.7, 0.4, -1.6 } })

    b:add("Star sheet", emitter({
        rate = 8, burst = 0, shape = "Box", shape_size = { 1.2, 0.2, 0.6 }, spread = 10, min_speed = 0.5, max_speed = 0.9, min_lifetime = 1.6, max_lifetime = 2.2,
        size = 0.55, sheet_columns = 4, sheet_rows = 4, gravity = { 0, 0, 0 }, collision = "Ignore", stretch = 0, size_over_life = { { 0, 1 } },
        start_color = { { 0, 1, 1, 1, 1 } }, color_over_life = { { 0, 1, 1, 1, 1 } }, soft_edges = 0.3,
    }, material({ 1, 1, 1 }, { base_color_texture_path = "assets/textures/star_sheet.png", emissive = { 0.6, 0.6, 0.6 } })), { at = { 4.2, 0.4, -2 } })
    for i, name in ipairs({ "One sets off the next", "Trails and swirls", "Bouncing cubes", "Picture sheet" }) do
        b:label("Name " .. i, name, { ({ -3.6, -0.8, 1.7, 4.2 })[i], 0.05, -0.6 }, 12, { far = 16 })
    end
end

function Booths.shaders(b)
    local path = "assets/shaders/effects.wgsl"
    local list = { { "Lava", { 0 }, { 1, 0.35, 0.05 }, { 0.15, 0.02, 0.02 } }, { "Hologram", { 1 }, { 0.2, 0.9, 1 }, { 0.02, 0.1, 0.25 } }, { "Marble", { 2 }, { 0.92, 0.9, 0.86 }, { 0.25, 0.22, 0.28 } } }
    for i, item in ipairs(list) do
        local x = -3.8 + (i - 1) * 2.6
        b:plinth(item[1] .. " plinth", x, -2, 0.7, 1.4)
        local more = item[1] == "Hologram" and { render_bucket = "Transparent", depth_write = false } or nil
        b:ball(item[1], 1.5, { x, 1.5, -2 }, material(item[3]), { with = { shader(path, item[2], item[3], item[4], more) } })
        b:label(item[1] .. " name", item[1], { x, 0.4, -1.1 }, 13, { far = 16 })
    end
    b:cube("Pool", { 2.4, 0.3, 4 }, { 4.1, 0.15, -1 }, material(GREY), { body = "static" })
    b:shape("Water", "plane", { 2.1, 0, 3.7 }, { 4.1, 0.32, -1 }, material({ 0.05, 0.3, 0.45 }, { roughness = 0.1 }), { with = { shader(path, { 3 }, { 0.55, 0.85, 0.95 }, { 0.02, 0.16, 0.28 }) } })
end

function Booths.screens(b)
    local film = function(name, target, at, turn, fov)
        b:cube(name, { 0.3, 0.3, 0.5 }, at, material({ 0.1, 0.1, 0.1 }), { turn = turn, with = { C("vetrace.render.render_texture_camera", {
            enabled = true, target_name = target, width = 640, height = 400, fov_y_radians = math.rad(fov), near = 0.35, far = 200,
            clear_color = { 0.4, 0.55, 0.75, 1 },
        }) } })
    end
    local screen = function(name, target, at)
        b:cube(name .. " case", { 4.4, 2.9, 0.2 }, { at[1], at[2], at[3] - 0.13 }, material({ 0.05, 0.05, 0.06 }))
        b:shape(name, "plane", { 4, 0, 2.5 }, at, material({ 0.1, 0.1, 0.1 }), { turn = { 90, 0, 0 }, with = {
            shader("assets/shaders/screen.wgsl", { 4, 2.5 }, { 1, 1, 1 }, { 0, 0, 0 }, { vertex_interface = "Textured", render_textures = Json.array({ target }) }),
        } })
    end
    screen("Left screen", "falling", { -2.5, 1.9, -3.2 })
    screen("Right screen", "above", { 2.5, 1.9, -3.2 })
    -- Looks at the booth where things fall, and down on this one.
    local pile, here = Layout.pile, Layout.screens
    film("Camera on the pile", "falling", { pile.x - here.x + 3.5, 3.6, pile.z - here.z + 5.6 }, { -22, 30, 0 }, 55)
    film("Camera above", "above", { 0, 6.5, 1.5 }, { -80, 0, 0 }, 60)
    b:ball("Spinner", 0.8, { 0, 0.6, 1 }, material(YELLOW), { with = { C("vetrace.scripting.lua_script", { script = "assets/scripts/orbit.lua", properties = { radius = 1.6, speed = 1.2 } }) } })
end

function Booths.cartoon(b)
    b:model("Hero", "assets/models/hero.glb", { -2.6, 0.03, -1.4 })
    b:ball("Ball", 1.6, { 0, 0.82, -1.6 }, material(RED, { roughness = 0.4 }))
    b:cube("Box", { 1.4, 1.4, 1.4 }, { 2.4, 0.72, -1.6 }, material(BLUE), { turn = { 0, 35, 0 }, with = { C("vetrace.render.outline", { enabled = true, color = { 1, 0.8, 0.1 }, thickness = 0.06 }) } })
    b:label("Box name", "Outline of its own", { 2.4, 0.05, -0.4 }, 12, { far = 16 })
    b:shape("Pill", "capsule", { 0.8, 1.8, 0.8 }, { 4.4, 0.92, -1.6 }, material(YELLOW))
    b:model("Knot", "assets/models/knot.obj", { -4.6, 1, -1.8 }, { turn = { 70, 0, 0 } })
end

function Booths.interface(b)
    b:add("Lamp", { shadowed("spot", { direction = { 0, -1, -0.5 }, intensity = 40, range = 12, inner_cone_angle = 0.5, outer_cone_angle = 0.8, color = { 0.6, 0.85, 1 } }) }, { at = { 0, 4.6, 1 } })
    b:cube("Terminal", { 1.6, 1.1, 0.6 }, { 0, 0.55, -1.6 }, material(GREY), { body = "static" })
    b:cube("Terminal screen", { 1.4, 0.9, 0.05 }, { 0, 1.5, -1.7 }, material({ 0.02, 0.05, 0.08 }, { emissive = { 0.05, 0.3, 0.5 } }), { turn = { -15, 0, 0 } })
    b:label("World label", "Labels can hang in the world", { -3, 2, -1.6 }, 16, { far = 24, color = { 0.6, 1, 0.8 } })
    b:label("Clear label", "with or without a background", { 3, 2, -1.6 }, 16, { far = 24, alpha = 0 })
end

function Booths.flat(b)
    b:cube("Arcade", { 2.2, 2.6, 1 }, { -3.6, 1.3, -2.4 }, material({ 0.12, 0.05, 0.2 }))
    b:cube("Arcade screen", { 1.7, 1.2, 0.05 }, { -3.6, 1.75, -1.88 }, material({ 0, 0, 0 }, { emissive = { 0.6, 0.2, 0.9 } }))
end

-- What the booth "2D" shows on the screen. 100 pixels are 1 wide.
local function flat_things()
    local b = booth("2d")
    local sprite = function(name, picture, size, at, layer, body, more)
        local components = {
            C("vetrace.render.canvas_item_2d", { blend_mode = "Alpha", canvas_layer = layer, visible = false, z_index = 0 }),
            C("vetrace.render.sprite_2d", { size = size, texture_path = picture, tint = more and more.tint or { 1, 1, 1, 1 }, pivot = { 0.5, 0.5 }, filter = "Nearest" }),
        }
        if body then
            local round = picture and picture:find("ball")
            components[3] = C("vetrace.physics.rigid_body_2d", { body_type = body, enabled = true, mass = 1, gravity_scale = 1 })
            components[4] = C("vetrace.physics.collider_2d", {
                enabled = true, shape = round and "Circle" or "Box", radius = size[1] / 2, half_extents = { size[1] / 2, size[2] / 2 },
                friction = 0.4, restitution = round and 0.75 or 0.1,
            })
        end
        b:add(name, components, { at = { at[1], at[2], 0 }, turn = more and more.turn and { 0, 0, more.turn } })
    end
    local x, y = 1.4, -0.6
    sprite("2D back", nil, { 5, 4.4 }, { x, y }, 1, nil, { tint = { 0.05, 0.06, 0.12, 0.85 } })
    local frame = { tint = { 0.45, 0.4, 0.75, 1 } }
    sprite("2D floor", nil, { 5, 0.16 }, { x, y - 2.2 }, 2, "Static", frame)
    sprite("2D left", nil, { 0.16, 4.4 }, { x - 2.5, y }, 2, "Static", frame)
    sprite("2D right", nil, { 0.16, 4.4 }, { x + 2.5, y }, 2, "Static", frame)
    sprite("2D slope", nil, { 2.2, 0.14 }, { x - 1.1, y - 0.2 }, 2, "Static", { tint = frame.tint, turn = -16 })
    for i = 1, 8 do sprite("2D crate " .. i, "assets/textures/crate_2d.png", { 0.5, 0.5 }, { x - 1.8 + i * 0.4, y + 1.2 + i % 2 * 0.6 }, 3, "Dynamic") end
    for i = 1, 3 do sprite("2D ball " .. i, "assets/textures/ball_2d.png", { 0.5, 0.5 }, { x - 2 + i * 0.6, y + 2.6 }, 3, "Dynamic") end
    return { Edit.node(id("2d"), "2D things", { children = b.nodes }) }
end

function Booths.sound(b)
    for i = 1, 8 do
        b:cube("Key " .. i, { 1.15, 0.1, 2.6 }, { -4.55 + (i - 1) * 1.3, 0.08, 0.6 }, material({ 0.95, 0.95, 0.95 }))
    end
    b:plinth("Speaker plinth", 0, -2.8, 0.4, 1.4)
    b:cube("Speaker", { 1, 1.8, 0.8 }, { 0, 1.3, -2.8 }, material({ 0.08, 0.08, 0.09 }))
    b:ball("Speaker cone", 0.7, { 0, 1.1, -2.42 }, material({ 0.3, 0.3, 0.32 }, { roughness = 0.4 }))
    b:ball("Flying radio", 0.4, { 3, 2.4, -1.5 }, material(RED, { emissive = { 1.5, 0.1, 0.1 } }))
end

function Booths.scripts(b)
    for i, item in ipairs({ { 1.2, 0.8, RED }, { 0.8, 1.6, GREEN }, { 0.4, 3, BLUE } }) do
        b:cube("Mover " .. i, { 0.7, 0.7, 0.7 }, { -3.4, 0.5 + (i - 1) * 1, -2.4 }, material(item[3]), {
            with = { C("vetrace.scripting.lua_script", { script = "assets/scripts/orbit.lua", properties = { radius = item[1], speed = item[2] } }) },
        })
    end
    b:plinth("Prefab plinth", 1, -2.2, 0.4, 1.8)
    b:label("Prefab name", "A prefab, taken away and put back", { 1, 0.1, -1.1 }, 12, { far = 16 })
    b:label("Script text", "", { 3.8, 1.6, -2 }, 14, { far = 18 })
end

function Booths.network(b)
    for i, item in ipairs({ { "Host", RED }, { "Client", BLUE } }) do
        local x = i == 1 and -2.7 or 2.7
        b:cube(item[1] .. " floor", { 4.4, 0.1, 4 }, { x, 0.08, -1.6 }, material({ 0.15, 0.16, 0.2 }))
        b:ball(item[1] .. " ball", 0.8, { x, 0.55, -1.6 }, material(item[2], { roughness = 0.3 }))
        b:label(item[1] .. " name", item[1], { x, 0.2, 0.7 }, 14, { far = 18 })
    end
    b:cube("Wire", { 0.1, 0.1, 0.1 }, { 0, 0.1, -1.6 }, material(YELLOW, { emissive = { 1, 0.7, 0.1 } }))
    b:label("Network text", "", { 0, 2.4, -1.6 }, 14, { far = 18 })
end

function Booths.lamps(b)
    b:cube("Screen", { 5, 3, 0.1 }, { -2.6, 1.6, -3.6 }, material(WHITE))
    for i, color in ipairs({ { 1, 0.05, 0.05 }, { 0.05, 1, 0.05 }, { 0.08, 0.1, 1 } }) do
        local angle = i / 3 * 2 * math.pi
        local x, y = -2.6 + math.cos(angle) * 0.7, 1.8 + math.sin(angle) * 0.6
        b:ball("Bulb " .. i, 0.12, { x, y, -2.2 }, material({ 0, 0, 0 }, { emissive = { color[1] * 6, color[2] * 6, color[3] * 6 } }))
        b:add("Point light " .. i, { shadowed("point", { color = color, intensity = 5, range = 6 }) }, { at = { x, y, -2.1 } })
    end
    b:shape("Post", "capsule", { 0.3, 1.8, 0.3 }, { -2.6, 0.9, -2.9 }, material(WHITE))
    b:add("Spot light", { shadowed("spot", { direction = { -0.15, -1, -0.35 }, intensity = 45, range = 12, inner_cone_angle = 0.28, outer_cone_angle = 0.42, color = { 1, 0.85, 0.6 } }) }, { at = { 3.4, 4.4, 0 } })
    b:cube("Spot housing", { 0.3, 0.4, 0.3 }, { 3.4, 4.65, 0.05 }, material({ 0.05, 0.05, 0.05 }))
    b:shape("Spinning post", "cube", { 0.25, 1.6, 0.9 }, { 2.9, 0.82, -1.4 }, material(YELLOW))
    b:ball("Lit ball", 0.8, { 3.9, 0.42, -1 }, material(WHITE))
end

function Booths.glow(b)
    local colors = { { 5, 0.12, 0.7 }, { 0.15, 3.5, 0.5 }, { 0.15, 0.6, 6 }, { 4, 1.6, 0.08 } }
    for i, color in ipairs(colors) do
        local x = -4.2 + (i - 1) * 2.8
        b:shape("Tube " .. i, "capsule", { 0.24, 2.4, 0.24 }, { x, 1.4, -2.4 }, material({ 0, 0, 0 }, { emissive = color }), { turn = { 0, 0, i % 2 == 0 and 20 or -20 }, with = {
            C("vetrace.render.emissive_light_emitter", { enabled = true, intensity = 0.8, length = 2, local_axis = { 0, 1, 0 }, range = 4.5, samples = 2 }),
        } })
        b:ball("Grey ball " .. i, 0.8, { x + 0.7, 0.42, -1.6 }, material(WHITE))
    end
end

function Booths.caustics(b)
    b:cube("Table", { 9, 0.6, 4 }, { 0, 0.3, -1.4 }, material({ 0.85, 0.85, 0.83 }), { body = "static" })
    local glass = function(color) return material(color, { is_glass = true, ior = 1.5, roughness = 0 }) end
    b:ball("Glass ball", 1.3, { -3, 1.26, -1.6 }, glass({ 1, 1, 1 }))
    b:model("Goblet", "assets/models/goblet.glb", { -0.6, 0.61, -1.4 }, { scale = { 1.2, 1.2, 1.2 } })
    b:ball("Amber ball", 0.9, { 0.9, 1.06, -2.1 }, glass({ 1, 0.55, 0.15 }))
    -- A ring of flat pieces, which draws a heart-shaped line inside.
    for i = 0, 23 do
        local angle = i / 24 * 2 * math.pi
        b:cube("Ring " .. i, { 0.28, 0.5, 0.03 }, { 3 + math.sin(angle) * 0.95, 0.85, -1.4 + math.cos(angle) * 0.95 },
            material(GOLD, { metallic = 1, roughness = 0.03 }), { turn = { 0, math.deg(angle), 0 } })
    end
    b:add("Left lamp", { shadowed("spot", { direction = { 0.35, -1, -0.4 }, intensity = 40, range = 14, inner_cone_angle = 0.4, outer_cone_angle = 0.55 }) }, { at = { -3.8, 4.5, 0.2 } })
    b:add("Right lamp", { shadowed("spot", { direction = { -0.45, -1, -0.45 }, intensity = 40, range = 14, inner_cone_angle = 0.3, outer_cone_angle = 0.45 }) }, { at = { 4.4, 4.5, 0.2 } })
end

function Booths.bounce(b)
    local room = material(WHITE, { roughness = 1 })
    b:cube("Room floor", { 5, 0.1, 5 }, { 0, 0.08, -1.6 }, room)
    b:cube("Room top", { 5, 0.1, 5 }, { 0, 4.4, -1.6 }, room)
    b:cube("Room back", { 5, 4.4, 0.1 }, { 0, 2.2, -4 }, room)
    b:cube("Red wall", { 0.1, 4.4, 5 }, { -2.5, 2.2, -1.6 }, material(RED, { roughness = 1 }))
    b:cube("Green wall", { 0.1, 4.4, 5 }, { 2.5, 2.2, -1.6 }, material(GREEN, { roughness = 1 }))
    b:cube("Room lamp", { 1.4, 0.04, 1.4 }, { 0, 4.32, -1.6 }, material({ 0, 0, 0 }, { emissive = { 14, 12, 9 } }), { with = {
        C("vetrace.render.emissive_light_emitter", { enabled = true, intensity = 0.7, range = 7, samples = 1 }),
    } })
    b:cube("Tall box", { 1.3, 2.6, 1.3 }, { -0.8, 1.42, -2.4 }, room, { turn = { 0, 18, 0 } })
    b:cube("Low box", { 1.3, 1.3, 1.3 }, { 0.9, 0.77, -1 }, room, { turn = { 0, -17, 0 } })
end

function Booths.fog(b)
    -- Some near, some far.
    for i = 0, 4 do
        b:shape("Column " .. i, "capsule", { 0.5, 3, 0.5 }, { -4 + i * 2, 1.5, 3 - i * 1.6 }, material(({ RED, YELLOW, GREEN, BLUE, WHITE })[i + 1]))
    end
end

-- ---- Putting it together ---------------------------------------------------

local KIND_COLORS = { { 0.25, 0.55, 0.95 }, { 0.95, 0.55, 0.15 }, { 0.85, 0.3, 0.75 }, { 0.3, 0.75, 0.45 }, { 0.95, 0.8, 0.3 } }

local function surroundings()
    local b = booth("world")
    b:add("Sun and sky", {
        C("vetrace.render.directional_light", { color = { 1, 1, 1 }, direction = { -0.45, -0.75, -0.5 }, intensity = 4, shadow_mode = "Soft" }),
        C("vetrace.atmosphere", { enabled = true }),
    })
    b:add("Picture", { C("vetrace.render.post_processing", {
        auto_exposure = true, max_exposure = 1.1, min_exposure = 0.3, exposure = 0.8, tone_mapper = "Aces",
        bloom = { enabled = true, threshold = 1, intensity = 0.25, radius = 4 },
    }) })
    b:add("Mist", { C("vetrace.render.volumetric_fog", { enabled = false, density = 0.035, color = { 0.4, 0.45, 0.55 }, anisotropy = 0.4 }) })
    b:cube("Ground", { 110, 1, 130 }, { 0, -0.5, -32 }, material({ 0.1, 0.11, 0.12 }, { roughness = 0.95 }), { body = "static" })

    -- The hall, with two doors.
    local hall = Layout.lamps.z
    local wide, front, back = Layout.width * Layout.columns + 1, hall + 11, hall - 5
    local dark, middle = material({ 0.16, 0.16, 0.18 }, { roughness = 0.95 }), (front + back) / 2
    b:cube("Hall roof", { wide + 0.6, 0.3, front - back + 0.6 }, { 0, 5.3, middle }, dark, { body = "static" })
    b:cube("Hall back", { wide + 0.6, 5.2, 0.3 }, { 0, 2.6, back }, dark, { body = "static" })
    for _, side in ipairs({ -1, 1 }) do
        b:cube("Hall side " .. side, { 0.3, 5.2, front - back }, { side * wide / 2, 2.6, middle }, dark, { body = "static" })
        b:cube("Hall front " .. side, { (wide - 19 - 4.4) / 2, 5.2, 0.3 }, { side * (wide + 19 + 4.4) / 4, 2.6, front }, dark, { body = "static" })
        b:cube("Hall door " .. side, { 2.2, 2.2, 0.3 }, { side * 10.6, 4.1, front }, dark, { body = "static" })
    end
    b:cube("Hall front", { 19, 5.2, 0.3 }, { 0, 2.6, front }, dark, { body = "static" })
    for i = 1, 4 do
        b:cube("Hall divider " .. i, { 0.2, 5.2, 8 }, { (i - 2.5) * Layout.width, 2.6, back + 4 }, dark, { body = "static" })
    end
    return b.nodes
end

local function player()
    local b = booth("player")
    b:add("Player", {
        C("vetrace.physics.character_body_3d", { radius = 0.35, height = 1.7, step_height = 0.35, jump_speed = 5.5 }),
        C("vetrace.scene.tags", Json.array({ "player" })),
    }, { at = { 0, 0.9, 14 }, children = {
        Edit.node(id("player/Player model"), "Player model", { translation = { 0, -0.85, 0 }, components = { C("vetrace.render.model", { path = "assets/models/hero.glb", collision = "None" }) } }),
    } })
    return b.nodes
end

local function screen()
    local nodes = {}
    local add = function(node) nodes[#nodes + 1] = node end
    local left = Ui.builder("playground/", { anchor = { 0, 0 }, z = 40, color = { 0.95, 0.97, 1 } })
    add(left:panel("Hud card", { 16, 16, 520, 92 }, { background = { 0.02, 0.03, 0.05 } }))
    add(left:label("Hud title", { 32, 24, 488, 28 }, { font_size = 22 }))
    add(left:label("Hud text", { 32, 52, 488, 22 }, { font_size = 14, color = { 0.72, 0.78, 0.85 } }))
    add(left:label("Hud use", { 32, 78, 488, 22 }, { font_size = 14, color = { 1, 0.82, 0.4 } }))
    local right = Ui.builder("playground/", { anchor = { 1, 0 }, z = 40, color = { 0.95, 0.97, 1 } })
    add(right:panel("Hud side", { 1040, 16, 224, 290 }, { background = { 0.02, 0.03, 0.05 } }))
    for i = 1, 13 do add(right:label("Hud line " .. i, { 1052, 4 + i * 21, 200, 20 }, { font_size = 13 })) end
    local bottom = Ui.builder("playground/", { anchor = { 0.5, 1 }, z = 40, color = { 0.85, 0.9, 0.95 } })
    add(bottom:label("Hud keys", { 140, 690, 1000, 22 }, { font_size = 13, align = "Center" }))

    local menu = Ui.builder("playground/", { anchor = { 0.5, 0.5 }, z = 70, font_size = 14, text_color = { 0.92, 0.95, 1 }, border_color = { 0.4, 0.55, 0.75 }, color = { 0.1, 0.14, 0.2 } })
    add(menu:panel("Menu card", { 90, 40, 1100, 640 }, { background = { 0.03, 0.04, 0.07 }, z = 69 }))
    add(menu:label("Menu title", { 120, 56, 700, 30 }, { font_size = 24, color = { 1, 1, 1 } }))
    for _, station in ipairs(Layout.stations) do
        local column, row = (station.index - 1) % 5, (station.index - 1) // 5
        add(menu:button("Menu go " .. station.index, { 120 + column * 210, 100 + row * 52, 200, 42 }))
    end
    for i = 1, 15 do
        local column, row = (i - 1) % 5, (i - 1) // 5
        add(menu:button("Menu set " .. i, { 120 + column * 210, 382 + row * 46, 200, 38 }))
    end
    add(menu:label("Menu checks", { 120, 530, 1040, 130 }, { font_size = 14, color = { 0.75, 0.85, 0.8 }, wrap = true }))

    -- Shown at the booth for them.
    local widget = Ui.builder("playground/", { anchor = { 1, 0.5 }, z = 50, font_size = 15, text_color = { 1, 1, 1 }, border_color = { 0.3, 0.8, 0.6 } })
    add(widget:panel("Ui card", { 860, 320, 400, 320 }, { background = { 0.05, 0.09, 0.1 } }))
    add(widget:label("Ui title", { 884, 334, 350, 26 }, { font_size = 18, color = { 0.6, 1, 0.8 } }))
    add(widget:button("Ui button", { 884, 372, 170, 40 }, { color = { 0.1, 0.45, 0.35 }, corner_radius = 20 }))
    add(widget:button("Ui off", { 1066, 372, 170, 40 }, { color = { 0.2, 0.2, 0.22 }, corner_radius = 2 }))
    add(widget:label("Ui wrap", { 884, 560, 350, 66 }, { font_size = 13, color = { 0.8, 0.85, 0.85 }, wrap = true }))
    -- The script puts a list and a text field here, which would show in Studio too.
    add(widget:label("Ui list", { 884, 424, 160, 120 }, {}))
    add(widget:label("Ui field", { 1074, 424, 160, 36 }, {}))
    local swatch = widget:label("Ui swatch", { 1074, 474, 160, 60 }, {})
    swatch.components[2] = C("vetrace.ui.color_rect", { alpha = 0, color = { 0.2, 0.8, 0.6 }, size = { 160, 60 } })
    add(swatch)
    return nodes
end

local doc = { version = 1, name = "Playground", resources = { source_files = Json.array() }, roots = Json.array() }
for _, list in ipairs({ surroundings(), player(), flat_things() }) do
    for _, node in ipairs(list) do doc.roots[#doc.roots + 1] = node end
end
for _, station in ipairs(Layout.stations) do
    local b = booth(station.id, station.id)
    local row = (station.index - 1) // Layout.columns + 1
    b:cube("Floor", { 11.6, 0.06, 9.4 }, { 0, 0, 0 }, material(station.dark and { 0.3, 0.3, 0.32 } or { 0.2, 0.21, 0.24 }, { roughness = 0.7 }))
    if not station.dark then b:cube("Wall", { 11.6, 3.4, 0.2 }, { 0, 1.7, -4.4 }, material({ 0.1, 0.14, 0.22 }, { roughness = 0.9 }), { body = "static" }) end
    b:cube("Stripe", { 11.6, 0.16, 0.28 }, { 0, station.dark and 4.5 or 3.45, -4.4 }, material(KIND_COLORS[row], { emissive = { KIND_COLORS[row][1] * 0.3, KIND_COLORS[row][2] * 0.3, KIND_COLORS[row][3] * 0.3 } }))
    b:label("Sign", station.index .. "   " .. station.title, { 0, station.dark and 4.0 or 3.75, -4.1 }, 20, { far = 24 })
    assert(Booths[station.id], "Nothing to show at " .. station.id)(b)
    doc.roots[#doc.roots + 1] = Edit.node(id("station/" .. station.id), station.title, { translation = { station.x, 0, station.z }, children = b.nodes })
end
for _, node in ipairs(screen()) do doc.roots[#doc.roots + 1] = node end
Scene.save("assets/scenes/playground.vscene", doc, { layout = "lines" })

local prefab = booth("prefab")
prefab:cube("Prefab base", { 1, 0.2, 1 }, { 0, 0.1, 0 }, material(GREY))
prefab:ball("Prefab ball", 0.8, { 0, 0.6, 0 }, material(GOLD, { metallic = 1, roughness = 0.2 }))
local tower = Edit.node(id("prefab"), "Prefab tower", { children = prefab.nodes })
Scene.save("assets/scenes/tower.vscene", { version = 1, name = "Tower", resources = { source_files = Json.array() }, roots = Json.array({ tower }) }, { layout = "lines" })
