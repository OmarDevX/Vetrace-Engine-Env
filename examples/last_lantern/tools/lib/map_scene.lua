-- Shared builder for map scenes that reuse the Watch Room's game actors (HUD,
-- seats, evidence, detention, chat, ...) around a separately loaded level model.
local Edit = Modules.require("vetrace/tools/scene.lua")

local MapScene = {}

local KEEP_PREFIXES = Edit.named("HUD ", "Seat ", "Trail mark ", "Veil ", "Evidence marker ", "Detention ",
    "Guest flashlight ", "Chat ", "World ", "Banana peel ")
local KEEP_NAMES = { ["Top rail"] = true, ["Round console"] = true, ["Primary action"] = true, ["Secondary action"] = true,
    ["Blackout screen"] = true, ["Field console"] = true, ["Feedback tint"] = true }

function MapScene.actor(ns, name, pos, components)
    return Edit.node(Uuid.v5(ns, name), name, { translation = pos, components = components })
end

function MapScene.point_light(ns, name, pos, color, intensity, reach)
    return MapScene.actor(ns, name, pos, { Edit.component("vetrace.render.point_light", {
        color = color, intensity = intensity, range = reach, shadow_mode = "None" }) })
end

function MapScene.directional_light(ns, name, direction, color, intensity, shadows)
    return MapScene.actor(ns, name, { 0, 12, 0 }, { Edit.component("vetrace.render.directional_light", {
        direction = direction, color = color, intensity = intensity, shadow_mode = shadows and "Soft" or "None" }) })
end

-- spec: ns (uuid namespace), name, marker, center {x, z} the seats face,
-- seats and gallery_seats ({x, z} lists), lights (scene nodes).
function MapScene.build(watch_room, spec)
    local roots = { MapScene.actor(spec.ns, spec.marker, { 0, -70, 0 }) }
    for _, light in ipairs(spec.lights) do roots[#roots + 1] = light end
    local seats, gallery_seats = spec.seats, spec.gallery_seats
    for _, old in ipairs(watch_room.roots) do
        local name = old.name
        if KEEP_PREFIXES(old) or KEEP_NAMES[name] then
            roots[#roots + 1] = old
        elseif Edit.named("Guest ", "Chair ")(old) then
            local index = tonumber(name:match("(%d+)$")) - 1
            local gallery = index >= #seats
            local seat = gallery and gallery_seats[index - #seats + 1] or seats[index + 1]
            local x, z = seat[1], seat[2]
            local node = Edit.copy(old)
            local angle = math.atan(x - spec.center[1], z - spec.center[2])
            node.transform.translation = { x, gallery and -45 or 0, z }
            node.transform.rotation = { 0, math.sin(angle / 2), 0, math.cos(angle / 2) }
            roots[#roots + 1] = node
        end
    end
    return { version = 1, name = spec.name, roots = roots, resources = { source_files = Json.array() } }
end

-- Reads a map layout JSON written by the map tools.
function MapScene.read_layout(path)
    local file = assert(io.open(path, "rb"))
    local layout = Json.decode(file:read("a"))
    file:close()
    return layout
end

return MapScene
