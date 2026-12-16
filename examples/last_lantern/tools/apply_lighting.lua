-- Apply the Last Lantern scene material and light palette. Safe to re-run.
--   vetrace-tool run examples/last_lantern tools/apply_lighting.lua
local Edit = Modules.require("vetrace/tools/scene.lua")

local SHADER = "shaders/lantern_surfaces.wgsl"
local file = assert(io.open("assets/" .. SHADER, "rb"))
local SOURCE = file:read("a")
file:close()
local CUSTOM = "vetrace.render.custom_shader_material"

-- mode, gain, fallback colour A, fallback colour B
local PALETTES = {
    walnut = { 0, 1, { .33, .134, .059 }, { .104, .035, .018 } },
    brass = { 1, 1, { .64, .38, .14 }, { .28, .124, .042 } },
    relay = { 2, 1, { .20, .36, .42 }, { .06, .115, .145 } },
    station = { 2, 1, { .16, .30, .35 }, { .05, .082, .12 } },
    furnace = { 2, 1, { .20, .26, .30 }, { .07, .095, .13 } },
    lantern = { 3, 1.55, { 1, .56, .23 }, { .65, .24, .055 } },
    beacon = { 3, 1.38, { .23, .95, .99 }, { .075, .42, .53 } },
    flood = { 3, 1.25, { .58, .83, 1 }, { .17, .40, .60 } },
}

local ROOM = { ["Walnut table"] = "walnut", ["Table plinth"] = "walnut", ["Lantern glass"] = "lantern" }
for _, name in ipairs({ "Lantern base", "Lantern cap", "Brass rail", "West pillar gold band",
    "East pillar gold band", "West lantern trim", "East lantern trim" }) do
    ROOM[name] = "brass"
end
local YARD = { ["Relay island"] = "relay", ["West generator"] = "furnace", ["East signal house"] = "station",
    ["Cargo shelter"] = "station", ["Relay lamp -0.82"] = "beacon", ["Relay lamp 0.82"] = "beacon" }
for i = 1, 4 do YARD["Flood lamp " .. i] = "flood" end

local function update_scene(path, materials, yard)
    local doc = Scene.load(path)
    local found = {}
    for _, actor in ipairs(doc.roots) do
        local name = actor.name
        local palette = materials[name] and PALETTES[materials[name]]
        if palette then
            found[name] = true
            -- The native runtime may launch from outside the project, so the
            -- shader source is embedded as well as referenced.
            Edit.set_component(actor, CUSTOM, {
                shader_id = "last_lantern.surfaces", asset_path = "assets/" .. SHADER,
                wgsl_source = SOURCE, params = { palette[1], palette[2] },
                fallback_color_a = palette[3], fallback_color_b = palette[4], vertex_interface = "Legacy",
            })
        end
        for _, c in ipairs(actor.components) do
            if c.type == "vetrace.render.directional_light" and name == "Room light" then
                c.data.color = yard and { .66, .81, 1 } or { .85, .87, 1 }
                c.data.direction = yard and { -.42, -.92, -.24 } or { -.27, -.92, -.32 }
            elseif c.type == "vetrace.render.point_light" then
                if name == "Lantern light" then
                    Edit.assign(c.data, { color = yard and { .38, .86, 1 } or { 1, .66, .36 }, range = yard and 8.8 or 7.0 })
                elseif name:sub(-#"wash light") == "wash light" then
                    Edit.assign(c.data, { color = { .88, .53, .31 }, intensity = 6.2, range = 6.8 })
                elseif yard and name:sub(1, #"Flood light") == "Flood light" then
                    Edit.assign(c.data, { color = { .52, .72, 1 }, intensity = 13, range = 11.8 })
                end
            end
        end
    end
    for name in pairs(materials) do assert(found[name], path .. " has no actor named " .. name) end
    Scene.save(path, doc)
end

update_scene("assets/scenes/watch_room.vscene", ROOM, false)
update_scene("assets/scenes/signal_yard.vscene", YARD, true)
print("lighting applied")
