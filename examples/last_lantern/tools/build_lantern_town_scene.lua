-- Regenerate the game actors of the Lantern Town scene from the Watch Room.
--   vetrace-tool run examples/last_lantern tools/build_lantern_town_scene.lua
--
-- The town itself is assets/models/lantern_town/lantern_town.glb, built by
-- tools/build_lantern_town.lua along with assets/maps/lantern_town.json, which
-- gives the seats and lantern posts used here.
local MapScene = Modules.require("tools/lib/map_scene.lua")
local Edit = Modules.require("vetrace/tools/scene.lua")

local NS = "8f0d7c52-5b1f-4c38-9d7e-5b1b0f6a7a11"
local layout = MapScene.read_layout("assets/maps/lantern_town.json")
local seats = {}
for i, seat in ipairs(layout.seats) do seats[i] = { seat.x, seat.z } end
local gallery = {}
for k = 0, 13 do
    local a = (k + .5) / 14 * math.pi * 2
    gallery[#gallery + 1] = { math.floor(math.sin(a) * 9.5 * 100 + .5) / 100, math.floor(math.cos(a) * 9.5 * 100 + .5) / 100 }
end

local lights = {
    MapScene.directional_light(NS, "Room light", { -.35, -.88, -.32 }, { .78, .85, 1 }, 1.5, true),
    MapScene.directional_light(NS, "Town sky fill", { .3, -.45, .84 }, { .70, .78, 1 }, .3),
    MapScene.point_light(NS, "Lantern light", { 0, 4.6, 0 }, { 1, .80, .55 }, 20, 16),
}
for i, post in ipairs(layout.lanterns) do
    lights[#lights + 1] = MapScene.point_light(NS, "Street lantern " .. i, { post.x, 3.6, post.z }, { 1, .72, .42 }, 7, 11)
end

local doc = MapScene.build(Scene.load("assets/scenes/watch_room.vscene"), {
    ns = NS, name = "Last Lantern — Lantern Town", marker = "Map Lantern Town",
    center = { 0, 0 }, seats = seats, gallery_seats = gallery, lights = lights,
})
-- Grass under the paved streets.
table.insert(doc.roots, 2, MapScene.actor(NS, "Town grass", { 0, -.06, 0 }, {
    Edit.component("vetrace.render.primitive", { kind = "cube", size = { 150, .1, 150 }, visible = true }),
    Edit.component("vetrace.render.material", { base_color = { .16, .34, .11 }, roughness = .9, metallic = 0, alpha = 1 }),
}))
for i, slab in ipairs(layout.paving) do
    local w, d = slab.max_x - slab.min_x, slab.max_z - slab.min_z
    table.insert(doc.roots, 2 + i, MapScene.actor(NS, "Paving " .. slab.name,
        { (slab.min_x + slab.max_x) / 2, -.04 + i * .004, (slab.min_z + slab.max_z) / 2 }, {
        Edit.component("vetrace.render.primitive", { kind = "cube", size = { w, .1, d }, visible = true }),
        Edit.component("vetrace.render.material", { base_color = slab.name == "Lantern square" and { .34, .23, .14 } or { .24, .2, .17 },
            roughness = .82, metallic = 0, alpha = 1 }),
    }))
end
Scene.save("assets/scenes/lantern_town.vscene", doc)
print("lantern town scene rebuilt")
