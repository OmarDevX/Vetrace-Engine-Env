-- Regenerate the *game* actors of the Midnight Mall scene from the Watch Room.
--   vetrace-tool run examples/last_lantern tools/build_midnight_mall_scene.lua
--
-- The mall geometry is not generated here: it is the credited, unchanged
-- stock GLB. Seats come from assets/maps/midnight_mall.json when present.
local Edit = Modules.require("vetrace/tools/scene.lua")

local NS = "2b59535d-c4b0-4598-b7e8-cdaff207f3cf"
local MALL_CENTER = -8.0
local GALLERY_SEATS = { { -12.5, 5.5 }, { -10.2, 5.5 }, { -5.8, 5.5 }, { -3.5, 5.5 }, { -13.8, 2.7 }, { -2.2, 2.7 },
    { -13.8, -2.7 }, { -2.2, -2.7 }, { -12.5, -5.5 }, { -10.2, -5.5 }, { -5.8, -5.5 }, { -3.5, -5.5 }, { -14.8, 0 }, { -1.2, 0 } }
local DEFAULT_SEATS = { { -8, 4.15 }, { -11.7, 2.2 }, { -11.7, -2.2 }, { -8, -4.15 }, { -4.3, -2.2 }, { -4.3, 2.2 } }
local KEEP_PREFIXES = Edit.named("HUD ", "Seat ", "Trail mark ", "Veil ", "Evidence marker ", "Detention ",
    "Guest flashlight ", "Chat ", "World ", "Banana peel ")
local KEEP_NAMES = { ["Top rail"] = true, ["Round console"] = true, ["Primary action"] = true, ["Secondary action"] = true,
    ["Blackout screen"] = true, ["Field console"] = true, ["Feedback tint"] = true }

local function actor(name, pos, components)
    return Edit.node(Uuid.v5(NS, name), name, { translation = pos, components = components })
end

local function light(name, pos, color, intensity, reach)
    return actor(name, pos, { Edit.component("vetrace.render.point_light", {
        color = color, intensity = intensity, range = reach, shadow_mode = "None" }) })
end

local function build(watch_room, seats)
    local roots = { actor("Map Midnight Mall", { 0, -70, 0 }) }
    roots[#roots + 1] = actor("Room light", { 0, 12, 0 }, { Edit.component("vetrace.render.directional_light", {
        direction = { -.25, -.96, -.12 }, color = { .80, .87, 1 }, intensity = 1.45, shadow_mode = "Soft" }) })
    for _, bounce in ipairs({ { 1, { .73, .84, 1 } }, { -1, { 1, .81, .66 } } }) do
        local side, color = bounce[1], bounce[2]
        roots[#roots + 1] = actor("Mall facade bounce " .. side, { 0, 12, 0 }, { Edit.component("vetrace.render.directional_light", {
            direction = { .06, -.24, side * .97 }, color = color, intensity = .72, shadow_mode = "None" }) })
    end
    roots[#roots + 1] = light("Lantern light", { -6.6, 4.3, 0 }, { 1, .83, .62 }, 18, 23)
    for _, fill in ipairs({ { "Entrance", { -34, 4, 0 }, { .79, .90, 1 } }, { "West passage", { -22, 3.8, 0 }, { 1, .76, .51 } },
        { "East passage", { 13, 4.4, 0 }, { .83, .92, 1 } }, { "Anchor aisle", { 31, 4.6, 0 }, { 1, .78, .54 } },
        { "Far atrium", { 43, 4.3, 0 }, { .77, .90, 1 } } }) do
        roots[#roots + 1] = light("Mall fill " .. fill[1], fill[2], fill[3], 11, 20)
    end
    for _, old in ipairs(watch_room.roots) do
        local name = old.name
        if KEEP_PREFIXES(old) or KEEP_NAMES[name] then
            roots[#roots + 1] = old
        elseif Edit.named("Guest ", "Chair ")(old) then
            local index = tonumber(name:match("(%d+)$")) - 1
            local gallery = index >= #seats
            local seat = gallery and GALLERY_SEATS[index - #seats + 1] or seats[index + 1]
            local x, z = seat[1], seat[2]
            local node = Edit.copy(old)
            local angle = math.atan(x - MALL_CENTER, z)
            node.transform.translation = { x, gallery and -45 or 0, z }
            node.transform.rotation = { 0, math.sin(angle / 2), 0, math.cos(angle / 2) }
            roots[#roots + 1] = node
        end
    end
    return { version = 1, name = "Last Lantern — Midnight Mall", roots = roots,
        resources = { source_files = Json.array() } }
end

local seats = DEFAULT_SEATS
if Tool.exists("assets/maps/midnight_mall.json") then
    local file = assert(io.open("assets/maps/midnight_mall.json", "rb"))
    local layout = Json.decode(file:read("a"))
    file:close()
    seats = {}
    for i, seat in ipairs(layout.seats) do seats[i] = { seat.x, seat.z } end
end
Scene.save("assets/scenes/midnight_mall.vscene", build(Scene.load("assets/scenes/watch_room.vscene"), seats))
print("midnight mall scene rebuilt")
