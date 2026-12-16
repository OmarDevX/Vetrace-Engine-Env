-- Add the reusable flashlight spotlight slots to every Last Lantern arena.
--   vetrace-tool run examples/last_lantern tools/add_flashlight_slots.lua
local Edit = Modules.require("vetrace/tools/scene.lua")

local NS = "84932484-8cef-4d5e-b1c6-369566ad5946"
local PREFIX = "Guest flashlight "

for _, file in ipairs(Tool.list("assets/scenes", ".vscene")) do
    local path = "assets/scenes/" .. file
    local doc = Scene.load(path)
    local slots = {}
    for index = 1, 4 do
        local name = PREFIX .. index
        slots[index] = Edit.node(Uuid.v5(NS, doc.name .. name), name, { components = {
            Edit.component("vetrace.render.spot_light", {
                direction = { 0, 0, -1 }, color = { 1, .89, .73 }, intensity = 0, range = 16,
                inner_cone_angle = .15, outer_cone_angle = .34, shadow_mode = "None",
            }),
        } })
    end
    Edit.replace_roots(doc, Edit.named(PREFIX), slots, "end")
    Scene.save(path, doc)
end
print("flashlight slots added")
