-- Build the Lantern Town map from Kenney's Fantasy Town Kit (CC0).
--   vetrace-tool run examples/last_lantern tools/build_lantern_town.lua /path/to/kit/"GLB format"
--
-- Writes assets/models/lantern_town/lantern_town.glb (the merged level) and
-- assets/maps/lantern_town.json (bounds, obstacles, seats, patrol, zones).
-- Run tools/build_lantern_town_scene.lua (or rebuild_scenes.lua) after it.
--
-- The town sits on a grid of 2.5 m cells (one kit unit). Houses are built
-- from wall and hip-roof pieces; streets cross at a central lantern plaza.
local LevelKit = Modules.require("vetrace/tools/level_kit.lua")

local folder = assert(Tool.args[1], "usage: build_lantern_town.lua /path/to/kit/GLB-format")
local C = 2.5
local kit = LevelKit.new({ folder = folder, scale = C })
local LIMIT = 16 -- cells; the walkable town spans -LIMIT..LIMIT-1
local WALK = LIMIT * C - .8

local seed = 20261216
local function random(n)
    seed = (seed * 1103515245 + 12345) % 2147483648
    return seed % n + 1
end
local function pick(list) return list[random(#list)] end

local obstacles = {}
local function obstacle(name, box, sight, pad)
    pad = pad or 0
    obstacles[#obstacles + 1] = {
        name = name, sight = sight,
        min_x = box[1] - pad, min_z = box[3] - pad, max_x = box[4] + pad, max_z = box[6] + pad,
    }
end
local function center(i) return (i + .5) * C end

-- Directions: wall yaw puts the kit's +X wall edge on that side.
local DIRS = {
    { name = "E", di = 1, dj = 0, wall = 0, eave = 180 },
    { name = "N", di = 0, dj = -1, wall = 90, eave = 270 },
    { name = "W", di = -1, dj = 0, wall = 180, eave = 0 },
    { name = "S", di = 0, dj = 1, wall = 270, eave = 90 },
}
-- Hip corner pieces slope down on two sides: yaw -> {dir, dir}.
local CORNERS = { [0] = { "W", "S" }, [90] = { "S", "E" }, [180] = { "E", "N" }, [270] = { "N", "W" } }

local STONE_WINDOWS = { "wall-window-shutters", "wall-window-glass", "wall-window-round", "wall-window-small", "wall", "wall-detail-cross" }
local WOOD_WINDOWS = { "wall-wood-window-shutters", "wall-wood-window-glass", "wall-wood-window-small", "wall-wood",
    "wall-wood-detail-cross", "wall-wood-detail-diagonal" }

local houses = 0
-- A house on cells i0..i1, j0..j1 (one side two cells deep) with its door
-- on side `front` ("N", "S", "E" or "W").
local function house(i0, i1, j0, j1, front, floors)
    houses = houses + 1
    local function inside(i, j) return i >= i0 and i <= i1 and j >= j0 and j <= j1 end
    local door_i = front == "N" or front == "S"
    local door_cell = door_i and (i0 + (i1 - i0 + 1) // 2) or (j0 + (j1 - j0 + 1) // 2)
    for i = i0, i1 do
        for j = j0, j1 do
            local exterior = {}
            for _, dir in ipairs(DIRS) do
                if not inside(i + dir.di, j + dir.dj) then
                    exterior[dir.name] = true
                    for floor = 0, floors - 1 do
                        local piece
                        if floor == 0 then
                            local is_door = dir.name == front and (door_i and i or j) == door_cell
                            piece = is_door and "wall-door" or pick(STONE_WINDOWS)
                        else
                            piece = pick(WOOD_WINDOWS)
                        end
                        kit:place(piece, { x = center(i), y = floor * C, z = center(j), yaw = dir.wall })
                    end
                end
            end
            -- Hip roof: corners where two perpendicular sides are open.
            local roof_y = floors * C
            local placed = false
            for yaw, sides in pairs(CORNERS) do
                if exterior[sides[1]] and exterior[sides[2]] then
                    kit:place("roof-corner", { x = center(i), y = roof_y, z = center(j), yaw = yaw })
                    placed = true
                    break
                end
            end
            if not placed then
                for _, dir in ipairs(DIRS) do
                    if exterior[dir.name] then
                        kit:place("roof", { x = center(i), y = roof_y, z = center(j), yaw = dir.eave })
                        placed = true
                        break
                    end
                end
            end
        end
    end
    local box = { i0 * C, 0, j0 * C, (i1 + 1) * C, floors * C, (j1 + 1) * C }
    obstacle("House " .. houses, box, true, .15)
    -- A chimney on some roofs.
    if random(3) == 1 then
        kit:place("chimney", { x = center(i0), y = floors * C + .3, z = center(j0) + .8 })
    end
end

-- Mirror a quadrant layout: (sx, sz) = (1, 1) is south-east.
local function mirror(i, sx) return sx > 0 and i or -1 - i end
local FLIP = { E = "W", W = "E", N = "S", S = "N" }
local function mirrored_house(sx, sz, i0, i1, j0, j1, front, floors)
    local a, b = mirror(i0, sx), mirror(i1, sx)
    local c, d = mirror(j0, sz), mirror(j1, sz)
    if (front == "E" or front == "W") and sx < 0 then front = FLIP[front] end
    if (front == "N" or front == "S") and sz < 0 then front = FLIP[front] end
    house(math.min(a, b), math.max(a, b), math.min(c, d), math.max(c, d), front, floors)
end

-- Quadrant blocks, written for the south-east and mirrored.
local BLOCK = {
    { 6, 7, 2, 5, "W" }, { 2, 5, 6, 7, "N" }, { 8, 11, 2, 3, "N" }, { 2, 3, 8, 11, "W" },
    { 12, 13, 4, 7, "E" }, { 4, 7, 12, 13, "S" }, { 9, 11, 12, 13, "S" }, { 12, 13, 9, 11, "E" },
}
for _, q in ipairs({ { 1, 1 }, { -1, 1 }, { 1, -1 }, { -1, -1 } }) do
    for _, h in ipairs(BLOCK) do
        mirrored_house(q[1], q[2], h[1], h[2], h[3], h[4], h[5], random(3) == 1 and 1 or 2)
    end
end

-- Paving: plaza, cross streets and the perimeter lane, as flat slabs the
-- scene draws (kit road tiles bevel at every seam, which outlines would ink).
local E = LIMIT * C
local paving = {
    { name = "Lantern square", min_x = -15, max_x = 15, min_z = -15, max_z = 15 },
    { name = "North-south street", min_x = -5, max_x = 5, min_z = -E, max_z = E },
    { name = "East-west street", min_x = -E, max_x = E, min_z = -5, max_z = 5 },
}
for _, s in ipairs({ -1, 1 }) do
    local inner, outer = s > 0 and 35 or -40, s > 0 and 40 or -35
    paving[#paving + 1] = { name = "Lane x" .. s, min_x = inner, max_x = outer, min_z = -E, max_z = E }
    paving[#paving + 1] = { name = "Lane z" .. s, min_x = -E, max_x = E, min_z = inner, max_z = outer }
end

-- Plaza: fountain the seats ring, market stalls, benches and lanterns.
local fountain = kit:place("fountain-round-detail", { x = 0, z = 0, scale = 1.3 })
kit:place("fountain-center", { x = 0, z = 0, scale = 1.3 })
obstacle("Fountain", fountain, false, .1)
for _, s in ipairs({ { 1, 1 }, { -1, 1 }, { 1, -1 }, { -1, -1 } }) do
    local x, z = s[1] * 11.2, s[2] * 11.2
    obstacle("Market stall", kit:place(pick({ "stall-red", "stall-green", "stall" }), { x = x, z = z, yaw = s[1] > 0 and 270 or 90 }), false)
    kit:place("stall-stool", { x = x - s[1] * 2.2, z = z + s[2] * .3 })
    kit:place("banner-red", { x = s[1] * 14.4, z = s[2] * 6.5, yaw = s[1] > 0 and 180 or 0 })
end
local lanterns = {}
local function lantern(x, z)
    obstacle("Lantern post", kit:place("lantern", { x = x, z = z }), false, .05)
    lanterns[#lanterns + 1] = { x = x, z = z }
end
for _, p in ipairs({ { 7.5, 7.5 }, { -7.5, 7.5 }, { 7.5, -7.5 }, { -7.5, -7.5 } }) do lantern(p[1], p[2]) end
for k = 1, 3 do
    local d = 15 + k * 7.5
    lantern(4.4, d); lantern(-4.4, -d); lantern(d, -4.4); lantern(-d, 4.4)
end

-- Courtyards: trees, a cart and crates of planks.
for _, q in ipairs({ { 1, 1 }, { -1, 1 }, { 1, -1 }, { -1, -1 } }) do
    for _, t in ipairs({ { 9.3, 7.2 }, { 10.6, 9.8 }, { 8.5, 10.6 } }) do
        local box = kit:place(pick({ "tree-high-round", "tree-high", "tree", "tree-crooked" }),
            { x = q[1] * t[1] * C, z = q[2] * t[2] * C, yaw = random(4) * 90 })
        obstacle("Tree", { box[1] + 1, 0, box[3] + 1, box[4] - 1, 0, box[6] - 1 }, false)
    end
    obstacle("Cart", kit:place("cart", { x = q[1] * 25.5, z = q[2] * 16, yaw = q[1] > 0 and 90 or 270 }), false)
end

-- Border: hedges and trees outside the perimeter lane.
for k = -LIMIT, LIMIT - 1 do
    for _, side in ipairs({ { k, -LIMIT - 1, 90 }, { k, LIMIT, 270 }, { -LIMIT - 1, k, 180 }, { LIMIT, k, 0 } }) do
        kit:place("hedge-large", { x = center(side[1]), z = center(side[2]), yaw = side[3] })
    end
end
for k = 1, 40 do
    local a = k / 40 * math.pi * 2
    local r = (LIMIT + 2.5 + random(4)) * C
    kit:place(pick({ "tree-high-round", "tree-high", "tree-high-crooked" }), { x = math.cos(a) * r, z = math.sin(a) * r, yaw = random(4) * 90 })
end
kit:place("windmill", { x = -33, z = -48, yaw = 180 })

local chunks = kit:write("assets/models/lantern_town/lantern_town.glb", { chunk = 25, name = "Lantern Town" })

-- Map layout for the game's field, AI and seats.
local seats = {}
for k = 0, 5 do
    local a = k / 6 * math.pi * 2
    seats[#seats + 1] = { x = math.floor(math.sin(a) * 4.6 * 100 + .5) / 100, z = math.floor(math.cos(a) * 4.6 * 100 + .5) / 100 }
end
local patrol = {}
for _, p in ipairs({ { 0, 30 }, { 0, 37.5 }, { 30, 37.5 }, { 37.5, 30 }, { 37.5, 0 }, { 30, 0 }, { 12, 0 },
    { 0, -12 }, { 0, -30 }, { 0, -37.5 }, { -30, -37.5 }, { -37.5, -30 }, { -37.5, 0 }, { -30, 0 }, { -12, 0 },
    { 0, 12 }, { 10, 5 }, { 30, -37.5 }, { 37.5, -30 }, { -37.5, 30 }, { -30, 37.5 }, { -10, -5 } }) do
    patrol[#patrol + 1] = { x = p[1], z = p[2] }
end
local layout = {
    id = "lantern_town", face_outward = true,
    bounds = { min_x = -WALK, max_x = WALK, min_z = -WALK, max_z = WALK },
    seat_focus = { x = 0, z = 0 }, seats = seats, paving = paving, patrol = patrol, obstacles = obstacles, lanterns = lanterns,
    zones = {
        { name = "Lantern square", min_x = -15, max_x = 15, min_z = -15, max_z = 15 },
        { name = "North lane", min_x = -15, max_x = 15, min_z = -WALK, max_z = -15 },
        { name = "South lane", min_x = -15, max_x = 15, min_z = 15, max_z = WALK },
        { name = "West lane", min_x = -WALK, max_x = -15, min_z = -15, max_z = 15 },
        { name = "East lane", min_x = 15, max_x = WALK, min_z = -15, max_z = 15 },
        { name = "Mill quarter", min_x = -WALK, max_x = -15, min_z = -WALK, max_z = -15 },
        { name = "Bakers' row", min_x = 15, max_x = WALK, min_z = -WALK, max_z = -15 },
        { name = "Weavers' yard", min_x = -WALK, max_x = -15, min_z = 15, max_z = WALK },
        { name = "Market corner", min_x = 15, max_x = WALK, min_z = 15, max_z = WALK },
    },
}
local file = assert(io.open("assets/maps/lantern_town.json", "wb"))
file:write(Json.encode(layout, { pretty = true }))
file:close()
print(("lantern town: %d houses, %d obstacles, %d chunks"):format(houses, #obstacles, chunks))
