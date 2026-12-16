-- Install the night fog actor on every map. It starts disabled; the game
-- turns it on at night with the map's colour and density (assets/scripts/maps.lua).
--   vetrace-tool run examples/last_lantern tools/add_atmosphere.lua
local Edit = Modules.require("vetrace/tools/scene.lua")

local fog = Edit.node(Uuid.v5(Uuid.URL, "vetrace/last-lantern/Night fog"), "Night fog", {
    components = {
        Edit.component("vetrace.render.volumetric_fog", {
            enabled = false, color = { .05, .07, .11 }, density = 0, anisotropy = .2,
        }),
    },
})

for _, file in ipairs(Tool.list("assets/scenes", ".vscene")) do
    local path = "assets/scenes/" .. file
    local doc = Scene.load(path)
    Edit.replace_roots(doc, function(node) return node.name == "Night fog" end, { fog }, "end")
    Scene.save(path, doc)
end
print("night fog installed")
