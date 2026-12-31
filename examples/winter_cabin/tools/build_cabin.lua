-- Makes the cabin and the things around it:
--   vetrace-tool run examples/winter_cabin tools/build_cabin.lua
local Files = Modules.require("vetrace/tools/files.lua")
local Shapes = dofile("tools/shapes.lua")
local World = dofile("tools/world.lua")
local noise, waves, pi = Files.noise, Files.waves, math.pi
local sum, mix, cross, unit, smooth = Shapes.sum, Shapes.mix, Shapes.cross, Shapes.unit, World.smooth
local bar, block, tube, disc, ball, axes = Shapes.bar, Shapes.block, Shapes.tube, Shapes.disc, Shapes.ball, Shapes.axes

-- ---- Materials -------------------------------------------------------------

local function textured(name, more)
    return function(glb)
        local file = function(kind) return { index = glb:texture_file("../textures/" .. name .. kind .. ".jpg") } end
        local surface = { baseColorTexture = file(""), metallicFactor = 0, roughnessFactor = (more or {}).roughness or 0.9 }
        if (more or {}).rough_map then surface.metallicRoughnessTexture, surface.roughnessFactor = file("_rough"), 1 end
        if (more or {}).color then surface.baseColorFactor = more.color end
        local material = { name = name, pbrMetallicRoughness = surface }
        if not (more or {}).no_bumps then material.normalTexture = file("_normal") end
        return material
    end
end

local function plain(color, more)
    more = more or {}
    return function(glb)
        local material = { doubleSided = more.double_sided, pbrMetallicRoughness = { baseColorFactor = { color[1], color[2], color[3], 1 }, metallicFactor = more.metallic or 0, roughnessFactor = more.roughness or 0.6 } }
        if more.glow then
            material.emissiveFactor = { color[1], color[2], color[3] }
            material.extensions = { KHR_materials_emissive_strength = { emissiveStrength = more.glow } }
        end
        if more.bumps then material.normalTexture = { index = glb:texture_file("../textures/" .. more.bumps .. "_normal.jpg"), scale = more.bump_scale or 1 } end
        return material
    end
end

local MATERIALS = {
    log = textured("log", { rough_map = true }),
    rings = textured("rings", { no_bumps = true }),
    planks = textured("planks", { rough_map = true }),
    stones = textured("stones"),
    knit = textured("knit", { roughness = 1 }),
    red_planks = textured("planks", { roughness = 0.55, color = { 1, 0.16, 0.12, 1 } }),
    bark = textured("bark"),
    snow = plain({ 0.9, 0.93, 0.97 }, { roughness = 0.85, bumps = "snow", bump_scale = 0.8 }),
    ice = plain({ 0.62, 0.78, 0.88 }, { roughness = 0.08 }),
    iron = plain({ 0.035, 0.035, 0.04 }, { roughness = 0.45, metallic = 0.6 }),
    brass = plain({ 0.75, 0.5, 0.18 }, { roughness = 0.3, metallic = 1 }),
    red = plain({ 0.55, 0.025, 0.02 }, { roughness = 0.8 }),
    red_wool = plain({ 0.5, 0.02, 0.02 }, { roughness = 1, bumps = "knit" }),
    white_wool = plain({ 0.8, 0.76, 0.68 }, { roughness = 1, bumps = "knit" }),
    green_wool = plain({ 0.035, 0.12, 0.05 }, { roughness = 1, bumps = "knit" }),
    leaves = plain({ 0.045, 0.13, 0.045 }, { roughness = 0.7, double_sided = true }),
    coal = plain({ 0.015, 0.015, 0.017 }, { roughness = 0.6 }),
    carrot = plain({ 0.85, 0.24, 0.03 }, { roughness = 0.6 }),
    blue = plain({ 0.03, 0.09, 0.3 }, { roughness = 0.6 }),
    gold = plain({ 1, 0.7, 0.25 }, { roughness = 0.25, metallic = 1 }),
    shiny_red = plain({ 0.75, 0.03, 0.03 }, { roughness = 0.15, metallic = 0.5 }),
    wax = plain({ 0.85, 0.8, 0.65 }, { roughness = 0.5 }),
    shade = plain({ 1, 0.62, 0.3 }, { glow = 22 }),
    flame = plain({ 1, 0.45, 0.12 }, { glow = 26 }),
    lamp = plain({ 1, 0.6, 0.28 }, { glow = 1500 }),
    embers = plain({ 1, 0.22, 0.03 }, { glow = 60 }),
    bulb_1 = plain({ 1, 0.55, 0.2 }, { glow = 30 }),
    bulb_2 = plain({ 1, 0.06, 0.03 }, { glow = 24 }),
    bulb_3 = plain({ 0.08, 1, 0.15 }, { glow = 14 }),
    bulb_4 = plain({ 0.08, 0.25, 1 }, { glow = 26 }),
}

-- A model has one mesh for each material, which appears when something needs it.
local function model()
    return setmetatable({}, { __index = function(parts, name)
        assert(MATERIALS[name], name)
        parts[name] = Files.mesh()
        return rawget(parts, name)
    end })
end

local function save(name, parts, at)
    local glb, nodes, names, triangles = Files.glb(), {}, {}, 0
    for material in pairs(parts) do names[#names + 1] = material end
    table.sort(names)
    for _, material in ipairs(names) do
        local mesh = parts[material]
        nodes[#nodes + 1] = glb:node({ name = material, mesh = glb:mesh(material, mesh, glb:material(MATERIALS[material](glb))) })
        triangles = triangles + #mesh.indices // 3
    end
    glb.doc.extensionsUsed = Json.array({ "KHR_materials_emissive_strength" })
    glb:write("assets/models/" .. name .. ".glb", nodes)
    print(name, triangles .. " triangles, " .. #names .. " materials")
end

-- ---- Parts that come up often ----------------------------------------------

-- A log with cut ends.
local function log(parts, a, b, radius)
    local way, length = unit(sum(b, a, -1))
    local steps = math.max(1, math.floor(length / 0.7))
    local points, seed = {}, noise(a[1] + b[3], a[2] * 3 + a[3], 8)
    for i = 0, steps do
        local wobble = 0.012 * (noise(i, seed * 90, 9) - 0.5)
        points[#points + 1] = sum(sum(a, way, length * i / steps), { wobble, wobble, -wobble })
    end
    tube(parts.log, points, function(t) return radius * (0.97 + 0.06 * noise(math.floor(t * steps), seed * 70, 10)) end, 14, { 1.3, 1 })
    disc(parts.rings, sum(a, way, -0.001), { -way[1], -way[2], -way[3] }, radius * 0.99, 14)
    disc(parts.rings, sum(b, way, 0.001), way, radius * 0.99, 14)
end

-- A layer of snow whose edges are round. `place(u, v)` gives a point below it and `wide`
-- and `long` are its size, so that edges are as round everywhere.
local function blanket(mesh, place, wide, long, thick, columns, rows, seed)
    local edge = thick * 0.8
    local part = Files.mesh():surface(columns, rows, function(u, v)
        -- More points at the edges.
        local spread = function(t) return t - math.sin(t * 2 * pi) * 0.1 end
        u, v = spread(math.max(0, math.min(u, 1))), spread(math.max(0, math.min(v, 1)))
        local p = place(u, v)
        local from_side = math.min(u, 1 - u) * wide
        local from_end = math.min(v, 1 - v) * long
        local round = function(d)
            local t = math.min(d / edge, 1)
            return math.max(0, 1 - (1 - t) ^ 3) ^ (1 / 3)
        end
        local height = thick * round(from_side) * round(from_end)
        local lumps = 0.72 + 0.56 * waves(p[1] * 1.6 + seed, p[3] * 1.6, 21) + 0.18 * (waves(p[1] * 5, p[3] * 5 + seed, 22) - 0.5)
        return { p[1], p[2] + height * lumps, p[3] }
    end)
    for i, p in ipairs(part.positions) do part.uvs[i] = { p[1] / 2, p[3] / 2 } end
    -- `surface` may have wound it so that it faces down.
    if part.normals[(rows // 2) * (columns + 1) + columns // 2 + 1][2] < 0 then
        for i = 1, #part.indices, 3 do part.indices[i + 1], part.indices[i + 2] = part.indices[i + 2], part.indices[i + 1] end
        for _, n in ipairs(part.normals) do n[1], n[2], n[3] = -n[1], -n[2], -n[3] end
    end
    return mesh:add(part, { 0, 0, 0 })
end

local function snow_on(parts, at, wide, long, thick, seed)
    return blanket(parts.snow, function(u, v) return { at[1] + (u - 0.5) * wide, at[2], at[3] + (v - 0.5) * long } end, wide, long, thick, math.max(6, math.floor(wide * 9)), math.max(6, math.floor(long * 9)), seed or 0)
end

-- Bulbs that hang from a wire through `points`, `gap` apart.
local function lights(parts, points, gap, sag, colors)
    colors = colors or { 1, 2, 1, 3, 1, 4 }
    local wire = {}
    for i = 1, #points - 1 do
        local a, b = points[i], points[i + 1]
        local _, length = unit(sum(b, a, -1))
        local steps = math.max(2, math.floor(length / 0.12))
        for k = (i == 1 and 0 or 1), steps do
            local t = k / steps
            local p = mix(a, b, t)
            p[2] = p[2] - sag * 4 * t * (1 - t) * math.min(1, length)
            wire[#wire + 1] = p
        end
    end
    tube(parts.iron, wire, 0.004, 4)
    local along, next_at, number = 0, gap / 2, 0
    for i = 2, #wire do
        local _, length = unit(sum(wire[i], wire[i - 1], -1))
        while along + length >= next_at do
            local p = mix(wire[i - 1], wire[i], (next_at - along) / length)
            number = number + 1
            tube(parts.iron, { p, sum(p, { 0, -0.022, 0 }) }, 0.007, 5)
            ball(parts["bulb_" .. colors[(number - 1) % #colors + 1]], sum(p, { 0, -0.04, 0 }), 0.015, 8, 5, function(way) return way[2] < 0 and 1 + 0.6 * way[2] ^ 2 or 1 end)
            next_at = next_at + gap
        end
        along = along + length
    end
end

-- A garland of leaves along points.
local function garland(parts, points, radius, seed)
    local count = 0
    local random = function() count = count + 1; return noise(count * 0.71, seed, 23) end
    for i = 1, #points - 1 do
        local a, b = points[i], points[i + 1]
        local way, length = unit(sum(b, a, -1))
        local side = unit(cross(way, math.abs(way[2]) > 0.9 and { 1, 0, 0 } or { 0, 1, 0 }))
        local top = cross(side, way)
        for _ = 1, math.floor(length * 230) do
            local at = mix(a, b, random())
            local angle = random() * 2 * pi
            local out = sum({ side[1] * math.cos(angle), side[2] * math.cos(angle), side[3] * math.cos(angle) }, top, math.sin(angle))
            local tip = sum(sum(at, out, radius * (0.6 + 0.5 * random())), way, (random() - 0.5) * radius * 1.6)
            local wide = cross(out, sum(tip, at, -1))
            local size = math.sqrt(wide[1] ^ 2 + wide[2] ^ 2 + wide[3] ^ 2) + 1e-6
            wide = { wide[1] / size, wide[2] / size, wide[3] / size }
            local mesh, tone = parts.leaves, 0.5 + 0.6 * random()
            local color = { tone, tone, tone }
            local first = mesh:point(sum(at, wide, 0.012), out, { 0, 0 }, color)
            mesh:point(sum(at, wide, -0.012), out, { 0, 0 }, color)
            mesh:point(tip, unit(sum(out, { 0, 0.5, 0 })), { 0, 0 }, color)
            mesh:triangle(first, first + 1, first + 2)
        end
    end
end

local function circle(at, radius, count, facing)
    local points = {}
    for i = 0, count do
        local a = i / count * 2 * pi
        points[#points + 1] = facing == "up" and { at[1] + math.cos(a) * radius, at[2], at[3] + math.sin(a) * radius } or { at[1] + math.cos(a) * radius, at[2] + math.sin(a) * radius, at[3] }
    end
    return points
end

local function bow(parts, at, size)
    for sign = -1, 1, 2 do
        ball(parts.red, sum(at, { sign * size * 0.6, size * 0.12, 0 }), size * 0.5, 10, 6, function(way) return 1 - 0.55 * math.abs(way[2]) - 0.3 * math.abs(way[3]) end)
        bar(parts.red, at, sum(at, { sign * size * 0.55, -size * 1.4, 0 }), size * 0.05, size * 0.35, { 0, 0, 1 })
    end
    ball(parts.red, at, size * 0.24, 8, 6)
end

-- ---- The cabin -------------------------------------------------------------

local W, D, FLOOR = 4, 3.2, 0.46          -- Half its width and depth, and the floor's height
local TOP, SLOPE = 2.98, 0.9              -- Where the roof meets the walls, and how steep it is
local BACK, FRONT, SIDE = -3.75, 5.45, 4.75 -- How far the roof goes
local function roof(x) return TOP + (W - math.abs(x)) * SLOPE end

local cabin = model()
do
    local parts = cabin
    -- Windows and the door: from, to, below, above.
    local DOOR = { -0.52, 0.52, FLOOR, FLOOR + 2.08 }
    local low, high = FLOOR + 0.82, FLOOR + 1.92
    local walls = {
        { axis = 1, at = D, openings = { DOOR, { -2.95, -1.65, low, high }, { 1.65, 2.95, low, high } }, out = 1 },
        { axis = 1, at = -D, openings = { { -0.75, 0.75, low, high } }, out = -1 },
        { axis = 3, at = -W, openings = { { -0.75, 0.75, low, high } }, out = -1 },
        { axis = 3, at = W, openings = { { -0.5, 0.5, FLOOR, FLOOR + 0.95 }, { -2.75, -1.65, low, high } }, out = 1 },
    }
    local RADIUS, PITCH = 0.128, 0.225
    for _, wall in ipairs(walls) do
        local half = wall.axis == 1 and W or D
        local point = function(along, y, off) return wall.axis == 1 and { along, y, wall.at + (off or 0) } or { wall.at + (off or 0), y, along } end
        for i = 0, 11 do
            local y = FLOOR - 0.03 + i * PITCH + (wall.axis == 3 and PITCH / 2 or 0)
            if y < TOP + 0.05 then
                local from = -half - 0.3
                local cuts = {}
                for _, gap in ipairs(wall.openings) do
                    if y > gap[3] - 0.02 and y < gap[4] + 0.02 then cuts[#cuts + 1] = gap end
                end
                table.sort(cuts, function(a, b) return a[1] < b[1] end)
                for _, gap in ipairs(cuts) do
                    log(parts, point(from, y), point(gap[1], y), RADIUS)
                    from = gap[2]
                end
                log(parts, point(from, y), point(half + 0.3, y), RADIUS)
            end
        end
        -- Frames, and in windows a cross, a sill with snow and painted shutters.
        for number, gap in ipairs(wall.openings) do
            local fireplace = wall.axis == 3 and wall.at > 0 and number == 1
            local door = wall.axis == 1 and wall.at > 0 and number == 1
            if not fireplace then
                local up = wall.axis == 1 and { 0, 0, 1 } or { 1, 0, 0 }
                local deep = RADIUS * 2 + 0.07
                bar(parts.planks, point(gap[1] - 0.02, gap[3] - 0.04), point(gap[1] - 0.02, gap[4] + 0.05), 0.09, deep, up)
                bar(parts.planks, point(gap[2] + 0.02, gap[3] - 0.04), point(gap[2] + 0.02, gap[4] + 0.05), 0.09, deep, up)
                bar(parts.planks, point(gap[1] - 0.12, gap[4] + 0.03), point(gap[2] + 0.12, gap[4] + 0.03), deep + 0.04, 0.1)
                if not door then
                    bar(parts.planks, point(gap[1] - 0.1, gap[3] - 0.02, wall.out * 0.03), point(gap[2] + 0.1, gap[3] - 0.02, wall.out * 0.03), deep + 0.12, 0.07)
                    local middle, half_way = (gap[1] + gap[2]) / 2, (gap[3] + gap[4]) / 2
                    bar(parts.planks, point(middle, gap[3]), point(middle, gap[4]), 0.035, 0.045, up)
                    bar(parts.planks, point(gap[1], half_way), point(gap[2], half_way), 0.045, 0.035)
                    local size = gap[2] - gap[1] - 0.06
                    local sill = point(middle, gap[3] + 0.012, wall.out * (RADIUS + 0.045))
                    snow_on(parts, sill, wall.axis == 1 and size or 0.13, wall.axis == 1 and 0.13 or size, 0.07, number)
                    for _, side in ipairs({ gap[1] - 0.36, gap[2] + 0.36 }) do
                        for k = -1, 1 do
                            bar(parts.red_planks, point(side + k * 0.142, gap[3] - 0.02, wall.out * (RADIUS + 0.035)), point(side + k * 0.142, gap[4] + 0.02, wall.out * (RADIUS + 0.035)), wall.axis == 1 and 0.138 or 0.028, wall.axis == 1 and 0.028 or 0.138, { 0, 0, 1 })
                        end
                        for _, y in ipairs({ gap[3] + 0.16, gap[4] - 0.16 }) do
                            bar(parts.red_planks, point(side - 0.2, y, wall.out * (RADIUS + 0.06)), point(side + 0.2, y, wall.out * (RADIUS + 0.06)), 0.025, 0.08)
                        end
                    end
                    -- Curtains.
                    for _, side in ipairs({ -1, 1 }) do
                        local from = middle + side * (size / 2 + 0.12)
                        local cloth = Files.mesh():surface(28, 8, function(u, v)
                            local x = from - side * u * (0.3 + 0.08 * v ^ 3)
                            return point(x, gap[4] + 0.12 - v * 1.42, -wall.out * (RADIUS + 0.075 + 0.022 * math.sin(u * 26)))
                        end)
                        for i, uv in ipairs(cloth.uvs) do cloth.uvs[i] = { uv[1] * 0.7, uv[2] * 2 } end
                        parts.red_wool:add(cloth, { 0, 0, 0 })
                    end
                    log(parts, point(gap[1] - 0.25, gap[4] + 0.13, -wall.out * (RADIUS + 0.075)), point(gap[2] + 0.25, gap[4] + 0.13, -wall.out * (RADIUS + 0.075)), 0.016)
                end
            end
        end
    end

    -- Gables: boards up to the roof, on both sides of the walls' logs.
    for _, z in ipairs({ -D, D }) do
        for x = -W + 0.05, W - 0.05, 0.2 do
            for _, off in ipairs({ -0.03, 0.03 }) do
                bar(parts.planks, { x + 0.05, TOP - 0.1, z + off }, { x + 0.05, roof(x + 0.05) - 0.02, z + off }, 0.202, 0.04, { 0, 0, 1 })
            end
        end
        bar(parts.planks, { -W - 0.2, TOP + 0.06, z + (z > 0 and 0.1 or -0.1) }, { W + 0.2, TOP + 0.06, z + (z > 0 and 0.1 or -0.1) }, 0.14, 0.2)
    end

    -- The roof: boards seen from below, beams, and thick snow.
    for sign = -1, 1, 2 do
        local eave, ridge = { sign * SIDE, roof(SIDE) + 0.05 }, { 0, roof(0) + 0.05 }
        local steps = 24
        for i = 0, steps - 1 do
            local a, b = i / steps, (i + 1) / steps
            local x, y = eave[1] + (ridge[1] - eave[1]) * (a + b) / 2, eave[2] + (ridge[2] - eave[2]) * (a + b) / 2
            bar(parts.planks, { x, y, BACK }, { x, y, FRONT }, math.sqrt(SIDE ^ 2 + (ridge[2] - eave[2]) ^ 2) / steps + 0.004, 0.05, (unit({ sign * SLOPE, 1, 0 })))
        end
        for _, z in ipairs({ BACK - 0.03, FRONT + 0.03 }) do
            bar(parts.planks, { sign * (SIDE + 0.05), roof(SIDE + 0.05) - 0.04, z }, { 0, roof(0) - 0.04, z }, 0.055, 0.26, { 0, 1, 0 })
        end
        for x = 0.9, W - 0.6, 1.2 do log(parts, { sign * x, roof(x) - 0.12, BACK + 0.12 }, { sign * x, roof(x) - 0.12, FRONT - 0.12 }, 0.075) end
        log(parts, { sign * W, TOP + 0.02, BACK + 0.12 }, { sign * W, TOP + 0.02, FRONT - 0.12 }, 0.12)
    end
    log(parts, { 0, roof(0) - 0.16, BACK + 0.05 }, { 0, roof(0) - 0.16, FRONT - 0.05 }, 0.1)
    local over = 0.1
    blanket(parts.snow, function(u, v)
        local x = (u - 0.5) * 2 * (SIDE + over)
        -- Round at the ridge, and it sags over the eaves.
        local soft = math.sqrt(x * x + 0.012)
        local sag = 0.07 * smooth(SIDE - 0.35, SIDE + over, math.abs(x))
        return { x, TOP + (W - soft) * SLOPE + 0.07 - sag, BACK - over + (FRONT - BACK + 2 * over) * v }
    end, 2 * (SIDE + over) * 1.35, FRONT - BACK, 0.5, 72, 72, 3)
    -- Icicles.
    for sign = -1, 1, 2 do
        for i = 0, 46 do
            local z = BACK + 0.1 + (FRONT - BACK - 0.2) * (i + 0.7 * noise(i, sign, 24)) / 47
            local size = 0.05 + 0.4 * noise(i, sign, 25) ^ 2.5
            local at = { sign * (SIDE + 0.03), roof(SIDE) + 0.05, z }
            tube(parts.ice, { at, sum(at, { 0, -size * 0.4, 0 }), sum(at, { 0, -size, 0 }) }, function(t) return (0.012 + size * 0.045) * (1 - t) ^ 0.8 + 0.0008 end, 7)
        end
    end

    -- Floor and foundation.
    for x = -W + 0.1, W - 0.1, 0.2 do bar(parts.planks, { x + 0.05, FLOOR - 0.03, -D }, { x + 0.05, FLOOR - 0.03, D }, 0.202, 0.06) end
    block(parts.stones, { 0, -0.12, 0 }, { 2 * W + 0.42, 0.94, 2 * D + 0.42 }, { 1.6, 1.6 })

    -- The porch, with a step in the snow.
    for z = D + 0.2, D + 2.02, 0.145 do bar(parts.planks, { -W - 0.1, FLOOR - 0.05, z }, { W + 0.1, FLOOR - 0.05, z }, 0.147, 0.05) end
    for _, x in ipairs({ -W + 0.1, -1.4, 1.4, W - 0.1 }) do
        log(parts, { x, -0.4, D + 1.92 }, { x, TOP - 0.12, D + 1.92 }, 0.1)
        bar(parts.planks, { x, TOP - 0.75, D + 1.92 }, { x + (x < 0 and 0.55 or -0.55), TOP - 0.2, D + 1.92 }, 0.07, 0.09)
        log(parts, { x, -0.4, D + 0.3 }, { x, FLOOR - 0.08, D + 0.3 }, 0.1)
    end
    log(parts, { -W - 0.35, TOP - 0.02, D + 1.92 }, { W + 0.35, TOP - 0.02, D + 1.92 }, 0.115)
    bar(parts.planks, { -W - 0.12, FLOOR - 0.13, D + 2.13 }, { W + 0.12, FLOOR - 0.13, D + 2.13 }, 0.05, 0.22)
    -- The open gable: a post and two braces.
    log(parts, { 0, TOP, FRONT - 0.25 }, { 0, roof(0) - 0.2, FRONT - 0.25 }, 0.09)
    log(parts, { -SIDE + 0.5, TOP + 0.12, FRONT - 0.25 }, { SIDE - 0.5, TOP + 0.12, FRONT - 0.25 }, 0.1)
    for sign = -1, 1, 2 do log(parts, { 0, TOP + 0.4, FRONT - 0.25 }, { sign * 1.75, roof(1.75) - 0.14, FRONT - 0.25 }, 0.07) end
    for i, z in ipairs({ D + 2.28, D + 2.6 }) do
        bar(parts.planks, { -0.95, FLOOR - 0.02 - i * 0.16, z }, { 0.95, FLOOR - 0.02 - i * 0.16, z }, 0.33, 0.055)
        for sign = -1, 1, 2 do bar(parts.planks, { sign * 0.85, -0.3, z }, { sign * 0.85, FLOOR - 0.05 - i * 0.16, z }, 0.28, 0.06, { 1, 0, 0 }) end
    end
    -- Rails beside the steps.
    for sign = -1, 1, 2 do
        local from, to = sign * 1.42, sign * (W - 0.1)
        for _, y in ipairs({ 0.25, 0.85 }) do bar(parts.planks, { from, FLOOR + y, D + 1.92 }, { to, FLOOR + y, D + 1.92 }, 0.06, 0.09) end
        for i = 1, 9 do
            local x = from + (to - from) * i / 10
            bar(parts.planks, { x, FLOOR + 0.25, D + 1.92 }, { x, FLOOR + 0.85, D + 1.92 }, 0.05, 0.05, { 0, 0, 1 })
        end
        snow_on(parts, { (from + to) / 2, FLOOR + 0.89, D + 1.92 }, math.abs(to - from) - 0.16, 0.1, 0.075, sign)
        -- Snow that blew onto the porch.
        snow_on(parts, { sign * 2.9, FLOOR - 0.03, D + 1.72 }, 1.9, 0.5, 0.06, sign + 4)
    end

    -- The chimney, with a fireplace that is open towards the room.
    local CX = W + 0.62
    local picture = { 1.5, 1.5 }
    block(parts.stones, { CX, 0.2, 0 }, { 0.98, 1.6 - 0.36, 1.9 }, picture)
    block(parts.stones, { CX + 0.24, 1.3, 0 }, { 0.5, 1.2, 1.9 }, picture)
    for sign = -1, 1, 2 do block(parts.stones, { CX, 1.3, sign * 0.74 }, { 0.98, 1.2, 0.44 }, picture) end
    block(parts.stones, { CX, 2.35, 0 }, { 0.98, 1.0, 1.9 }, picture)
    block(parts.stones, { CX, 5.1, 0 }, { 0.86, 4.6, 1.15 }, picture)
    block(parts.stones, { CX, 7.42, 0 }, { 1.04, 0.14, 1.33 }, picture)
    for sign = -1, 1, 2 do snow_on(parts, { CX, 7.49, sign * 0.5 }, 1.0, 0.3, 0.16, sign + 9) end
    snow_on(parts, { CX, 2.85, 0.78 }, 0.9, 0.34, 0.2, 12)
    snow_on(parts, { CX, 2.85, -0.78 }, 0.9, 0.34, 0.2, 13)
    -- Around it, in the room.
    for sign = -1, 1, 2 do block(parts.stones, { W - 0.3, FLOOR + 0.62, sign * 0.78 }, { 0.42, 1.24, 0.5 }, picture) end
    block(parts.stones, { W - 0.3, FLOOR + 1.12, 0 }, { 0.42, 0.28, 1.1 }, picture)
    block(parts.stones, { W - 0.22, FLOOR + 2.4, 0 }, { 0.28, 2.3, 1.5 }, picture)
    block(parts.stones, { W - 0.55, FLOOR + 0.03, 0 }, { 0.95, 0.09, 2.3 }, picture)
    bar(parts.planks, { W - 0.4, FLOOR + 1.31, -1.2 }, { W - 0.4, FLOOR + 1.31, 1.2 }, 0.44, 0.1)
    for i, z in ipairs({ -0.2, 0.02, 0.22 }) do
        log(parts, { W - 0.05, FLOOR + 0.17 + (i == 2 and 0.12 or 0), z - 0.12 }, { W + 0.5, FLOOR + 0.17 + (i == 2 and 0.12 or 0), z + 0.12 }, 0.07)
    end
    for i = 1, 26 do
        ball(parts.embers, { W + 0.02 + 0.5 * noise(i, 1, 26), FLOOR + 0.1, (noise(i, 2, 26) - 0.5) * 0.6 }, 0.022 + 0.02 * noise(i, 3, 26), 6, 4)
    end

    -- Lights along the front of the roof and the porch, and garlands.
    local z = FRONT + 0.09
    lights(parts, { { -SIDE, roof(SIDE) - 0.1, z }, { -SIDE / 2, roof(SIDE / 2) - 0.1, z }, { 0, roof(0) - 0.1, z }, { SIDE / 2, roof(SIDE / 2) - 0.1, z }, { SIDE, roof(SIDE) - 0.1, z } }, 0.24, 0.05)
    lights(parts, { { -W + 0.1, TOP - 0.1, D + 2.05 }, { -1.4, TOP - 0.1, D + 2.05 }, { 1.4, TOP - 0.1, D + 2.05 }, { W - 0.1, TOP - 0.1, D + 2.05 } }, 0.24, 0.2, { 1 })
    local wreath = { 0, TOP + 1.28, D + 0.12 }
    garland(parts, circle(wreath, 0.36, 24), 0.14, 5)
    bow(parts, sum(wreath, { 0, -0.36, 0.12 }), 0.16)
    for i = 0, 11 do
        local a = i / 12 * 2 * pi
        ball(parts[i % 2 == 0 and "shiny_red" or "gold"], sum(wreath, { math.cos(a) * 0.36, math.sin(a) * 0.36, 0.11 }), 0.035, 10, 7)
    end
    garland(parts, { { -0.75, FLOOR, D + 0.2 }, { -0.75, FLOOR + 2.25, D + 0.2 }, { 0.75, FLOOR + 2.25, D + 0.2 }, { 0.75, FLOOR, D + 0.2 } }, 0.1, 6)
    lights(parts, { { -0.75, FLOOR + 0.1, D + 0.27 }, { -0.75, FLOOR + 2.25, D + 0.27 }, { 0.75, FLOOR + 2.25, D + 0.27 }, { 0.75, FLOOR + 0.1, D + 0.27 } }, 0.21, 0.02, { 1 })

    -- ---- The room
    local table_top = FLOOR + 0.62
    -- A rug.
    block(parts.knit, { 1.3, FLOOR + 0.012, 0 }, { 2.6, 0.024, 1.9 }, { 1.3, 1.3 })
    -- An armchair that looks at the fire.
    local chair = model()
    local cushion = function(name, at, size) ball(chair[name], at, 1, 20, 14, function(way)
        -- A box with round edges.
        local n = 5
        return ((math.abs(way[1] / size[1])) ^ n + (math.abs(way[2] / size[2])) ^ n + (math.abs(way[3] / size[3])) ^ n) ^ (-1 / n)
    end, 2) end
    cushion("green_wool", { 0, 0.3, 0 }, { 0.4, 0.13, 0.36 })
    cushion("green_wool", { -0.38, 0.62, 0 }, { 0.11, 0.42, 0.4 })
    for sign = -1, 1, 2 do
        cushion("green_wool", { 0.02, 0.42, sign * 0.4 }, { 0.42, 0.16, 0.09 })
        for _, x in ipairs({ -0.32, 0.32 }) do tube(chair.planks, { { x, 0, sign * 0.32 }, { x, 0.2, sign * 0.32 } }, 0.025, 8) end
    end
    cushion("knit", { -0.22, 0.6, 0.02 }, { 0.07, 0.18, 0.19 })
    for material, mesh in pairs(chair) do parts[material]:add(mesh, { 0.7, FLOOR, 1.15 }, axes(-0.45)) end
    -- A small table with a candle, a mug and a plate of cookies.
    local tx, tz = 1.6, 1.75
    disc(parts.planks, { tx, table_top, tz }, { 0, 1, 0 }, 0.36, 28)
    tube(parts.planks, { { tx, table_top, tz }, { tx, table_top - 0.035, tz } }, 0.36, 28, { 1, 2 })
    tube(parts.planks, { { tx, table_top, tz }, { tx, FLOOR + 0.03, tz } }, function(t) return 0.035 + 0.12 * smooth(0.75, 1, t) end, 12, { 1, 1 })
    tube(parts.wax, { { tx - 0.1, table_top, tz - 0.08 }, { tx - 0.1, table_top + 0.13, tz - 0.08 } }, 0.03, 14)
    disc(parts.wax, { tx - 0.1, table_top + 0.13, tz - 0.08 }, { 0, 1, 0 }, 0.03, 14)
    ball(parts.flame, { tx - 0.1, table_top + 0.165, tz - 0.08 }, 0.011, 8, 8, function(way) return 1 + 1.4 * math.max(0, way[2]) ^ 3 end)
    tube(parts.shiny_red, { { tx + 0.12, table_top + 0.1, tz + 0.06 }, { tx + 0.12, table_top + 0.005, tz + 0.06 } }, 0.042, 16)
    disc(parts.coal, { tx + 0.12, table_top + 0.092, tz + 0.06 }, { 0, 1, 0 }, 0.041, 16)
    disc(parts.wax, { tx - 0.05, table_top + 0.008, tz + 0.18 }, { 0, 1, 0 }, 0.1, 20)
    for i = 0, 4 do
        local a = i * 1.3
        local at = { tx - 0.05 + math.cos(a) * 0.045, table_top + 0.017 + i * 0.004, tz + 0.18 + math.sin(a) * 0.045 }
        tube(parts.carrot, { at, sum(at, { 0, -0.01, 0 }) }, 0.028, 10)
        disc(parts.carrot, at, { 0, 1, 0 }, 0.028, 10)
    end
    -- Stockings, a garland and candles at the fireplace.
    for i, at_z in ipairs({ -0.75, 0, 0.75 }) do
        local wool = i == 2 and "green_wool" or "red_wool"
        local x, y = W - 0.64, FLOOR + 1.2
        tube(parts[wool], { { x, y, at_z }, { x, y - 0.2, at_z }, { x - 0.01, y - 0.28, at_z + 0.03 }, { x - 0.01, y - 0.31, at_z + 0.12 }, { x - 0.01, y - 0.3, at_z + 0.16 } }, function(t) return 0.055 * (t > 0.95 and 0.4 or 1) end, 12, { 0.3, 1 })
        tube(parts.white_wool, { { x, y + 0.03, at_z }, { x, y - 0.04, at_z } }, 0.064, 12, { 0.3, 1 })
    end
    local mantel = FLOOR + 1.37
    garland(parts, { { W - 0.42, mantel + 0.02, -1.15 }, { W - 0.42, mantel + 0.02, 1.15 } }, 0.09, 7)
    lights(parts, { { W - 0.52, mantel + 0.1, -1.1 }, { W - 0.52, mantel + 0.1, 1.1 } }, 0.15, 0.03, { 1, 2, 1, 3 })
    -- A shelf with books at the back, and a bed under it.
    for i, y in ipairs({ 1.55, 2.0 }) do
        bar(parts.planks, { -3.7, FLOOR + y, -D + 0.28 }, { -1.3, FLOOR + y, -D + 0.28 }, 0.26, 0.035)
        local x = -3.6
        local number = i * 40
        while x < -1.45 do
            number = number + 1
            local wide, tall = 0.025 + 0.03 * noise(number, 1, 27), 0.2 + 0.1 * noise(number, 2, 27)
            if noise(number, 3, 27) > 0.14 then
                local colors = { "red", "blue", "green_wool", "carrot", "wax", "red_wool" }
                block(parts[colors[math.floor(noise(number, 4, 27) * #colors) + 1]], { x + wide / 2, FLOOR + y + 0.018 + tall / 2, -D + 0.28 }, { wide * 0.94, tall, 0.17 })
            end
            x = x + wide
        end
    end
    block(parts.planks, { -2.6, FLOOR + 0.2, -2.35 }, { 2.3, 0.22, 1.2 }, { 1.2, 0.6 })
    block(parts.planks, { -3.72, FLOOR + 0.5, -2.35 }, { 0.08, 0.9, 1.25 }, { 1.2, 0.6 })
    blanket(parts.knit, function(u, v) return { -3.0 + u * 1.55, FLOOR + 0.3, -2.98 + v * 1.26 } end, 1.55, 1.26, 0.24, 24, 20, 2)
    blanket(parts.white_wool, function(u, v) return { -3.66 + u * 0.8, FLOOR + 0.3, -2.95 + v * 1.2 } end, 0.8, 1.2, 0.2, 14, 18, 6)
    ball(parts.white_wool, { -3.35, FLOOR + 0.52, -2.35 }, 1, 22, 14, function(way) return ((math.abs(way[1] / 0.2)) ^ 3 + (math.abs(way[2] / 0.1)) ^ 3 + (math.abs(way[3] / 0.34)) ^ 3) ^ (-1 / 3) end)
    -- A lamp that hangs from the ridge.
    tube(parts.iron, { { 0, roof(0) - 0.25, 0 }, { 0, FLOOR + 2.32, 0 } }, 0.008, 6)
    tube(parts.shade, { { 0, FLOOR + 2.34, 0 }, { 0, FLOOR + 2.05, 0 } }, function(t) return 0.09 + 0.14 * t end, 22)
    ball(parts.lamp, { 0, FLOOR + 2.12, 0 }, 0.04, 10, 8)

    -- Outside: a pile of firewood by the wall, and a wreath's worth of snow on it.
    for row = 0, 4 do
        for i = 0, 11 - row % 2 do
            local at = -2.6 + i * 0.185 + (row % 2) * 0.09 + 0.02 * noise(i, row, 28)
            log(parts, { -W - 0.24 - 0.04 * noise(i, row, 29), 0.12 + row * 0.158, at }, { -W - 0.78 - 0.08 * noise(i, row, 30), 0.12 + row * 0.158, at }, 0.075 + 0.012 * noise(i, row, 31))
        end
    end
    snow_on(parts, { -W - 0.52, 0.86, -1.58 }, 0.62, 2.2, 0.17, 8)
end
-- One only bumps into what is large. The rest is a model of its own.
local solid, small = {}, {}
for material, mesh in pairs(cabin) do
    local large = ({ log = true, planks = true, stones = true, green_wool = true })[material]
    ;(large and solid or small)[material] = mesh
end
save("cabin", solid)
save("cabin_details", small)

-- The door, which turns around its left edge.
do
    local parts = model()
    for i = 0, 5 do bar(parts.red_planks, { 0.09 + i * 0.166, 0, 0 }, { 0.09 + i * 0.166, 2.04, 0 }, 0.163, 0.05, { 0, 0, 1 }) end
    for _, y in ipairs({ 0.3, 1.74 }) do for sign = -1, 1, 2 do bar(parts.red_planks, { 0.03, y, sign * 0.035 }, { 0.98, y, sign * 0.035 }, 0.025, 0.14) end end
    for sign = -1, 1, 2 do
        bar(parts.iron, { 0, 0.3, sign * 0.05 }, { 0.5, 0.3, sign * 0.05 }, 0.01, 0.045)
        bar(parts.iron, { 0, 1.74, sign * 0.05 }, { 0.5, 1.74, sign * 0.05 }, 0.01, 0.045)
        tube(parts.brass, { { 0.9, 0.98, 0.03 * sign }, { 0.9, 0.98, 0.07 * sign } }, 0.012, 8)
        ball(parts.brass, { 0.9, 0.98, 0.08 * sign }, 0.03, 12, 8)
    end
    garland(parts, circle({ 0.5, 1.42, 0.06 }, 0.2, 18), 0.075, 8)
    bow(parts, { 0.5, 1.22, 0.13 }, 0.1)
    for i = 0, 6 do ball(parts.shiny_red, { 0.5 + math.cos(i * 0.9) * 0.2, 1.42 + math.sin(i * 0.9) * 0.2, 0.125 }, 0.018, 8, 6) end
    save("door", parts)
end

-- ---- Around it -------------------------------------------------------------

-- A bridge along z, bent up in the middle.
do
    local parts, half, wide = model(), World.BRIDGE.length / 2, World.BRIDGE.width
    local height = function(z) return 0.1 + 0.42 * (1 - (z / half) ^ 2) end
    for i = 0, 41 do
        local z = -half + (i + 0.5) * World.BRIDGE.length / 42
        bar(parts.planks, { -wide / 2, height(z), z }, { wide / 2, height(z), z }, 0.142, 0.05, { 0, 1, 0.84 * z / half ^ 2 })
    end
    for sign = -1, 1, 2 do
        local arch, rail = {}, {}
        for i = 0, 12 do
            local z = -half + i / 12 * 2 * half
            arch[#arch + 1] = { sign * (wide / 2 - 0.15), height(z) - 0.13, z }
            rail[#rail + 1] = { sign * (wide / 2 + 0.02), height(z) + 0.92, z }
        end
        tube(parts.log, arch, 0.1, 12, { 1.3, 1 })
        tube(parts.log, rail, 0.045, 10, { 1.3, 1 })
        blanket(parts.snow, function(u, v)
            local z = -half + 0.05 + v * (2 * half - 0.1)
            return { sign * (wide / 2 + 0.02) + (u - 0.5) * 0.1, height(z) + 0.945, z }
        end, 0.1, 2 * half, 0.075, 6, 60, sign + 20)
        local tops = {}
        for i = 0, 4 do
            local z = -half + 0.12 + i / 4 * (2 * half - 0.24)
            log(parts, { sign * (wide / 2 + 0.02), height(z) - 0.45, z }, { sign * (wide / 2 + 0.02), height(z) + 1.0, z }, 0.06)
            snow_on(parts, { sign * (wide / 2 + 0.02), height(z) + 1.0, z }, 0.13, 0.13, 0.08, i)
            tops[#tops + 1] = { sign * (wide / 2 + 0.09), height(z) + 0.86, z }
        end
        lights(parts, tops, 0.24, 0.2, { 1 })
        -- Snow that nobody has trodden down yet.
        blanket(parts.snow, function(u, v)
            local z = -half + 0.1 + v * (2 * half - 0.2)
            return { sign * (wide / 2 - 0.2) + (u - 0.5) * 0.36, height(z) + 0.02, z }
        end, 0.36, 2 * half, 0.13, 10, 50, sign + 30)
    end
    save("bridge", parts)
end

-- A lantern on a post. Its flame is a thing of its own in the scene.
do
    local parts = model()
    log(parts, { 0, -0.4, 0 }, { 0, 1.75, 0 }, 0.05)
    bar(parts.planks, { -0.05, 1.62, 0 }, { 0.42, 1.62, 0 }, 0.05, 0.06)
    bar(parts.planks, { 0.02, 1.34, 0 }, { 0.26, 1.6, 0 }, 0.035, 0.04)
    snow_on(parts, { 0, 1.75, 0 }, 0.13, 0.13, 0.1, 1)
    snow_on(parts, { 0.24, 1.65, 0 }, 0.32, 0.06, 0.05, 2)
    local x = 0.36
    tube(parts.iron, { { x, 1.59, 0 }, { x, 1.5, 0 } }, 0.006, 6)
    tube(parts.iron, { { x, 1.52, 0 }, { x, 1.44, 0 } }, function(t) return 0.02 + 0.08 * t end, 6)
    tube(parts.iron, { { x, 1.22, 0 }, { x, 1.18, 0 } }, 0.085, 6)
    disc(parts.iron, { x, 1.22, 0 }, { 0, 1, 0 }, 0.085, 6)
    for i = 0, 5 do
        local a = i / 6 * 2 * pi
        tube(parts.iron, { { x + math.cos(a) * 0.075, 1.2, math.sin(a) * 0.075 }, { x + math.cos(a) * 0.09, 1.45, math.sin(a) * 0.09 } }, 0.006, 5)
    end
    tube(parts.wax, { { x, 1.22, 0 }, { x, 1.29, 0 } }, 0.022, 10)
    blanket(parts.snow, function(u, v)
        local a, b = (u - 0.5) * 0.2, (v - 0.5) * 0.2
        return { x + a, 1.515 - 0.75 * math.max(math.abs(a), math.abs(b)), b }
    end, 0.2, 0.2, 0.05, 8, 8, 3)
    save("lantern", parts)
end

do
    local parts = model()
    local lumpy = function(seed) return function(way) return 1 + 0.05 * (waves(way[1] * 3 + seed, way[2] * 3 + way[3] * 2, 32) - 0.5) + 0.02 * (waves(way[1] * 9, way[3] * 9 + way[2] * 7 + seed, 33) - 0.5) end end
    ball(parts.snow, { 0, 0.36, 0 }, 0.45, 36, 24, lumpy(1), 2)
    ball(parts.snow, { 0, 0.95, 0 }, 0.32, 32, 20, lumpy(2), 1.5)
    ball(parts.snow, { 0, 1.4, 0 }, 0.22, 30, 20, lumpy(3), 1)
    for sign = -1, 1, 2 do ball(parts.coal, { sign * 0.075, 1.46, 0.195 }, 0.024, 8, 6) end
    for i = -3, 3 do ball(parts.coal, { i * 0.03, 1.335 + 0.0035 * i * i, 0.205 - 0.002 * i * i }, 0.012, 7, 5) end
    for i = 0, 2 do ball(parts.coal, { 0, 0.82 + i * 0.12, 0.312 - 0.02 * math.abs(i - 1) }, 0.022, 8, 6) end
    tube(parts.carrot, { { 0, 1.41, 0.2 }, { 0.005, 1.405, 0.3 }, { 0.015, 1.395, 0.42 } }, function(t) return 0.03 * (1 - t) + 0.003 end, 10)
    -- Hat, scarf and arms.
    tube(parts.coal, { { 0.02, 1.86, -0.03 }, { 0, 1.56, 0 } }, 0.135, 22)
    disc(parts.coal, { 0.02, 1.86, -0.03 }, { 0, 1, -0.1 }, 0.135, 22)
    tube(parts.coal, { { 0, 1.585, 0 }, { 0, 1.56, 0 } }, 0.23, 26)
    disc(parts.coal, { 0, 1.585, 0 }, { 0, 1, 0 }, 0.23, 26)
    disc(parts.coal, { 0, 1.56, 0 }, { 0, -1, 0 }, 0.23, 26)
    tube(parts.red, { { 0.004, 1.64, -0.005 }, { 0, 1.59, 0 } }, 0.139, 22)
    blanket(parts.snow, function(u, v) return { 0.02 + (u - 0.5) * 0.24, 1.86, -0.03 + (v - 0.5) * 0.24 } end, 0.24, 0.24, 0.07, 10, 10, 2)
    local neck = {}
    for i = 0, 21 do
        local a = i / 20 * 2 * pi
        neck[#neck + 1] = { math.sin(a) * 0.2, 1.215 + 0.02 * math.sin(a * 2), math.cos(a) * 0.2 }
    end
    tube(parts.red_wool, neck, 0.055, 12, { 0.4, 1 })
    tube(parts.red_wool, { { 0.1, 1.2, 0.2 }, { 0.13, 1.05, 0.3 }, { 0.14, 0.86, 0.33 }, { 0.14, 0.72, 0.36 } }, function(t) return 0.05 + 0.012 * t end, 10, { 0.4, 1 })
    for sign = -1, 1, 2 do
        local hand = { sign * 0.85, 1.32, 0.12 }
        tube(parts.bark, { { sign * 0.25, 1.0, 0.03 }, { sign * 0.55, 1.12, 0.09 }, hand }, function(t) return 0.018 - 0.009 * t end, 7, { 0.5, 0.3 })
        for i = -1, 1 do tube(parts.bark, { hand, sum(hand, { sign * 0.1, 0.05 + i * 0.07, i * 0.05 }) }, function(t) return 0.008 - 0.005 * t end, 5, { 0.5, 0.3 }) end
    end
    save("snowman", parts)
end

-- To roll around.
do
    local parts = model()
    ball(parts.snow, { 0, 0, 0 }, 0.33, 36, 24, function(way)
        return 1 + 0.07 * (waves(way[1] * 3 + 5, way[2] * 3 + way[3] * 2, 35) - 0.5) + 0.03 * (waves(way[1] * 9, way[3] * 9 + way[2] * 7, 36) - 0.5)
    end, 1.5)
    save("snowball", parts)
end

-- A sled with presents.
local function present(parts, at, size, paper, ribbon, turn)
    local box = model()
    block(box[paper], { 0, size[2] / 2, 0 }, size)
    block(box[ribbon], { 0, size[2] / 2, 0 }, { size[1] * 0.16, size[2] * 1.012, size[3] * 1.012 })
    block(box[ribbon], { 0, size[2] / 2, 0 }, { size[1] * 1.012, size[2] * 1.012, size[3] * 0.16 })
    for i = 0, 3 do
        local a = i / 4 * 2 * pi + 0.4
        ball(box[ribbon], { math.cos(a) * size[1] * 0.14, size[2] * 1.06, math.sin(a) * size[1] * 0.14 }, size[1] * 0.14, 10, 6, function(way) return 1 - 0.5 * math.abs(way[2]) end)
    end
    for material, mesh in pairs(box) do parts[material]:add(mesh, at, axes(turn)) end
end
do
    local parts = model()
    for sign = -1, 1, 2 do
        local x = sign * 0.24
        tube(parts.planks, { { x, 0.05, -0.55 }, { x, 0.03, 0 }, { x, 0.03, 0.45 }, { x, 0.08, 0.62 }, { x, 0.22, 0.72 }, { x, 0.34, 0.68 }, { x, 0.36, 0.6 } }, 0.02, 8, { 1, 0.2 })
        for _, z in ipairs({ -0.4, 0.35 }) do tube(parts.planks, { { x, 0.03, z }, { x * 0.85, 0.24, z } }, 0.018, 8, { 1, 0.2 }) end
    end
    for i = -2, 2 do bar(parts.red_planks, { i * 0.105, 0.26, -0.6 }, { i * 0.105, 0.26, 0.5 }, 0.095, 0.022) end
    for _, z in ipairs({ -0.4, 0.35 }) do bar(parts.planks, { -0.27, 0.238, z }, { 0.27, 0.238, z }, 0.05, 0.025) end
    present(parts, { -0.06, 0.27, -0.3 }, { 0.34, 0.26, 0.34 }, "red", "gold", 0.2)
    present(parts, { 0.08, 0.27, 0.12 }, { 0.26, 0.2, 0.3 }, "blue", "wax", -0.3)
    present(parts, { -0.04, 0.53, -0.27 }, { 0.2, 0.15, 0.2 }, "green_wool", "red", 0.7)
    save("sled", parts)
end

do
    local parts = model()
    present(parts, { 0, 0, 0 }, { 0.42, 0.34, 0.42 }, "green_wool", "gold", 0.3)
    present(parts, { 0.5, 0, 0.16 }, { 0.3, 0.22, 0.36 }, "red", "wax", -0.4)
    present(parts, { 0.14, 0, 0.5 }, { 0.26, 0.26, 0.26 }, "blue", "gold", 0.8)
    present(parts, { 0.02, 0.34, 0.02 }, { 0.24, 0.17, 0.24 }, "wax", "red", 0.9)
    save("presents", parts)
end

-- Two rails between posts, for 2.4 meters along x.
do
    local parts = model()
    log(parts, { 0, -0.4, 0 }, { 0, 1.0, 0 }, 0.06)
    for i, y in ipairs({ 0.45, 0.8 }) do
        log(parts, { -0.1, y + 0.02 * i, 0.03 }, { 2.5, y - 0.03 * i, 0.03 }, 0.042)
        blanket(parts.snow, function(u, v) return { 0.08 + u * 2.24, y + 0.02 * i - 0.05 * u * i + 0.03, 0.03 + (v - 0.5) * 0.08 } end, 2.24, 0.08, 0.06, 40, 6, i + 40)
    end
    snow_on(parts, { 0, 1.0, 0 }, 0.13, 0.13, 0.1, 5)
    save("fence", parts)
end

-- What hangs on the Christmas tree: `christmas_tree.glb` is 3.7 meters high.
do
    local parts = model()
    local reach = function(y) return 1.35 * ((1 - (y - 0.3) / 3.4) ^ 0.9 * 0.8 + 0.05) end
    local spiral = {}
    for i = 0, 260 do
        local t = i / 260
        local y = 0.35 + 3.15 * t
        local a = t * 2 * pi * 9
        spiral[#spiral + 1] = { math.cos(a) * reach(y), y - 0.12 * (1 - t), math.sin(a) * reach(y) }
    end
    lights(parts, spiral, 0.15, 0, { 1, 2, 1, 4, 1, 3 })
    for i = 0, 54 do
        local t = (i + 0.5) / 55
        local y = 0.4 + 2.9 * t ^ 1.15
        local a = i * 2.4
        local r = reach(y) * (0.92 + 0.12 * noise(i, 1, 34))
        ball(parts[({ "shiny_red", "gold", "shiny_red", "blue" })[i % 4 + 1]], { math.cos(a) * r, y - 0.2 * (1 - t) - 0.04, math.sin(a) * r }, 0.05 - 0.015 * t, 14, 10)
    end
    -- A star on top.
    local star, middle = parts.bulb_1, { 0.05, 3.86, 0.02 }
    for face = -1, 1, 2 do
        for i = 0, 4 do
            local a = i / 5 * 2 * pi + pi / 2
            local tip = { middle[1] + math.cos(a) * 0.17, middle[2] + math.sin(a) * 0.17, middle[3] }
            for sign = -1, 1, 2 do
                local b = a + sign * pi / 5
                local corner = { middle[1] + math.cos(b) * 0.07, middle[2] + math.sin(b) * 0.07, middle[3] }
                local top = sum(middle, { 0, 0, face * 0.045 })
                star:face(sign * face > 0 and { top, tip, corner } or { top, corner, tip })
            end
        end
    end
    save("ornaments", parts)
end
