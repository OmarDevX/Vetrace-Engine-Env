-- Add the runtime door/locker actor subtrees to each Last Lantern arena.
--   vetrace-tool run examples/last_lantern tools/add_world_furniture.lua
local Edit = Modules.require("vetrace/tools/scene.lua")

-- trim, panel, brass, locker
local PALETTES = {
    watch_room = { { .22, .102, .047 }, { .39, .20, .081 }, { .53, .33, .13 }, { .15, .25, .23 } },
    signal_yard = { { .14, .215, .245 }, { .20, .35, .38 }, { .60, .53, .28 }, { .20, .31, .35 } },
    midnight_mall = { { .27, .25, .226 }, { .41, .32, .24 }, { .59, .44, .27 }, { .22, .34, .36 } },
}
local HIDE = -10000

local function group(scope, name, xyz, children, components)
    return Edit.node(Uuid.v5(Uuid.URL, "last-lantern/world-furniture/" .. scope .. "/" .. name), name, {
        translation = xyz or { 0, 0, 0 }, children = children, components = components,
    })
end

local function cube(scope, name, xyz, size, color, metal, glow, tag)
    local material = { base_color = color, roughness = .62, metallic = metal, alpha = 1 }
    if glow then material.emissive = glow end
    return group(scope, name, xyz, nil, {
        Edit.component("vetrace.render.primitive", { kind = "cube", size = size, visible = false }),
        Edit.component("vetrace.render.material", material),
        Edit.component("vetrace.scene.tags", Json.array({ tag })),
    })
end

local function make(scope, index, palette)
    local trim, panel, brass, locker = palette[1], palette[2], palette[3], palette[4]
    local dark, amber, glow = { .062, .073, .077 }, { .19, .76, .51 }, { .021, .115, .055 }
    local prefix = "World node " .. index
    local door, lock = prefix .. " door", prefix .. " locker"
    local function d(label, xyz, size, rgb, metal, g) return cube(scope, door .. " " .. label, xyz, size, rgb, metal or 0, g, door) end
    local function l(label, xyz, size, rgb, metal, g) return cube(scope, lock .. " " .. label, xyz, size, rgb, metal or 0, g, lock) end
    local frame = {
        d("lintel", { 0, 2.09, 0 }, { 1.50, .12, .20 }, trim),
        d("jamb A", { -.66, 1.04, 0 }, { .10, 2.07, .18 }, trim),
        d("jamb B", { .66, 1.04, 0 }, { .10, 2.07, .18 }, trim),
    }
    for _, wing in ipairs({ { "A", -1.30 }, { "B", 1.30 } }) do
        local side, x = wing[1], wing[2]
        frame[#frame + 1] = d("wing " .. side, { x, 1.06, 0 }, { 1.20, 2.12, .14 }, trim)
        frame[#frame + 1] = d("wing plinth " .. side, { x, .18, 0 }, { 1.18, .30, .17 }, panel)
        frame[#frame + 1] = d("wing fascia " .. side, { x, 1.79, 0 }, { 1.18, .33, .165 }, panel)
        frame[#frame + 1] = d("wing belt " .. side, { x, 1.52, 0 }, { 1.18, .04, .176 }, brass, .24)
    end
    local leaves = {
        d("blade", { .60, 1.035, 0 }, { 1.20, 2.015, .106 }, panel),
        d("raised rail", { .60, 1.30, 0 }, { 1.16, .085, .116 }, trim),
        d("kickplate", { .60, .19, 0 }, { 1.08, .30, .119 }, trim),
        d("handle", { 1.035, .99, 0 }, { .17, .046, .205 }, brass, .34),
        d("indicator", { 1.075, 1.18, 0 }, { .105, .038, .127 }, amber, .1, glow),
    }
    frame[#frame + 1] = group(scope, door .. " hinge", { -.60, 0, 0 }, leaves)
    local cabinet = {
        l("left", { -.375, .975, 0 }, { .05, 1.95, .64 }, locker, .14),
        l("right", { .375, .975, 0 }, { .05, 1.95, .64 }, locker, .14),
        l("back", { 0, .975, .295 }, { .70, 1.95, .05 }, dark),
        l("roof", { 0, 1.915, 0 }, { .70, .07, .62 }, locker, .14),
        l("plinth", { 0, .068, 0 }, { .70, .136, .62 }, trim),
        l("shelf", { 0, 1.61, .025 }, { .69, .034, .53 }, dark),
    }
    local leaf = {
        l("blade", { .35, 1.015, .014 }, { .70, 1.77, .043 }, locker, .18),
        l("handle", { .59, .99, -.02 }, { .055, .16, .048 }, brass, .30),
        l("indicator", { .59, 1.19, -.014 }, { .066, .033, .026 }, amber, .1, glow),
    }
    for i = 0, 2 do
        leaf[#leaf + 1] = l("vent " .. (i + 1), { .35, 1.64 + i * .048, -.011 }, { .36, .020, .013 }, dark)
    end
    cabinet[#cabinet + 1] = group(scope, lock .. " hinge", { -.35, 0, -.295 }, leaf)
    return group(scope, prefix, { HIDE, HIDE, HIDE }, {
        group(scope, door, { HIDE, 0, 0 }, frame),
        group(scope, lock, { HIDE, 0, 0 }, cabinet),
    })
end

for _, scope in ipairs({ "watch_room", "signal_yard", "midnight_mall" }) do
    local path = "assets/scenes/" .. scope .. ".vscene"
    local doc = Scene.load(path)
    local nodes = {}
    for i = 1, 4 do nodes[i] = make(scope, i, PALETTES[scope]) end
    local match = function(node) return node.name:match("^World node %d+$") ~= nil end
    Edit.replace_roots(doc, match, nodes, "end")
    Scene.save(path, doc)
end
print("world furniture added")
