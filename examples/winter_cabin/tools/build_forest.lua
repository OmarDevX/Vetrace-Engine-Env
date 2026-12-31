-- Makes the ground, the spruces and the rocks:
--   vetrace-tool run examples/winter_cabin tools/build_forest.lua
local Files = Modules.require("vetrace/tools/files.lua")
local Shapes = dofile("tools/shapes.lua")
local World = dofile("tools/world.lua")
local noise, waves, pi = Files.noise, Files.waves, math.pi
local sum, mix, cross, unit, smooth = Shapes.sum, Shapes.mix, Shapes.cross, Shapes.unit, World.smooth

local function textured(glb, name, repeats, more)
    local material = {
        name = name,
        pbrMetallicRoughness = { baseColorTexture = { index = glb:texture_file("../textures/" .. name .. ".jpg") }, metallicFactor = 0, roughnessFactor = 0.9 },
        normalTexture = { index = glb:texture_file("../textures/" .. name .. "_normal.jpg"), scale = 1 },
    }
    for key, value in pairs(more or {}) do material[key] = value end
    return glb:material(material)
end

local function snow(glb)
    return glb:material({
        name = "Snow", pbrMetallicRoughness = { baseColorFactor = { 0.9, 0.93, 0.97, 1 }, metallicFactor = 0, roughnessFactor = 0.85 },
        normalTexture = { index = glb:texture_file("../textures/snow_normal.jpg"), scale = 0.8 },
    })
end

-- One file, with one mesh for each material.
local function save(name, glb, parts)
    local nodes = {}
    for _, part in ipairs(parts) do
        if #part[2].positions > 0 then nodes[#nodes + 1] = glb:node({ name = part[1], mesh = glb:mesh(part[1], part[2], part[3]) }) end
    end
    glb:write("assets/models/" .. name .. ".glb", nodes)
    local triangles = 0
    for _, part in ipairs(parts) do triangles = triangles + #part[2].indices // 3 end
    print(name, triangles .. " triangles")
end

-- ---- Ground ----------------------------------------------------------------

do
    -- Finer in the middle, where one can walk.
    local lines, at = {}, -World.SIZE / 2
    while at < World.SIZE / 2 - 0.01 do
        lines[#lines + 1] = at
        at = at + 0.4 + 1.8 * smooth(30, 50, math.abs(at + 0.2))
    end
    lines[#lines + 1] = World.SIZE / 2
    local mesh, side = Files.mesh(), #lines
    for _, z in ipairs(lines) do
        for _, x in ipairs(lines) do
            local slope = { World.height(x - 0.2, z) - World.height(x + 0.2, z), 0.4, World.height(x, z - 0.2) - World.height(x, z + 0.2) }
            mesh:point({ x, World.height(x, z), z }, unit(slope), { x / 1.6, z / 1.6 })
        end
    end
    for j = 0, side - 2 do
        for i = 0, side - 2 do
            local a = j * side + i
            mesh:triangle(a, a + side, a + 1)
            mesh:triangle(a + 1, a + side, a + side + 1)
        end
    end
    local glb = Files.glb()
    save("ground", glb, { { "Ground", mesh, textured(glb, "ground") } })
end

-- ---- Spruces ---------------------------------------------------------------

local GREEN = { { 0.05, 0.105, 0.05 }, { 0.1, 0.18, 0.075 }, { 0.04, 0.1, 0.065 } }

-- A twig with needles on both sides. `flat` is the way up of the branch it is on.
local function twig(mesh, from, to, flat, needle, step, random)
    local way, length = unit(sum(to, from, -1))
    local side = unit(cross(way, flat))
    local steps = math.max(2, math.floor(length / step + 0.5))
    local before = nil
    for i = 0, steps do
        local t = i / steps
        local at = sum(sum(from, way, length * t), { 0, -0.12 * length * t * t, 0 })
        local color = mix(GREEN[1], GREEN[2], random())
        local here = mesh:point(at, flat, { 0, 0 }, mix(color, { 0.02, 0.03, 0.015 }, 0.5))
        if before then
            local size = needle * (1.05 - 0.45 * t) * (0.8 + 0.4 * random())
            for k = -1, 1, 2 do
                local lift = (random() - 0.4) * 1.1
                local out = sum(sum({ way[1] * 0.75, way[2] * 0.75, way[3] * 0.75 }, side, k), flat, lift)
                local tip = mesh:point(sum(at, unit(out), size), unit(sum(flat, side, k * 0.7)), { 0, 0 }, mix(color, GREEN[3], random() * 0.6))
                if k > 0 then mesh:triangle(here, before, tip) else mesh:triangle(before, here, tip) end
            end
        end
        before = here
    end
end

-- Snow on a spray of twigs: thick in the middle, with fingers at its edge.
local function clump(mesh, at, side_way, length, from, to, wide, thick, columns, rows, seed, color)
    local first = #mesh.positions
    local top = {}
    local place = function(u, v)
        local t = from + (to - from) * u
        local middle = at(t)
        local fingers = 0.6 + 0.75 * waves(t * length * 10, (v < 0.5 and 0 or 7) + seed, 3)
        local round = math.sqrt(math.max(0, 1 - (u * 2 - 1) ^ 4))
        local half = wide(t) * fingers * (0.12 + 0.88 * round)
        local c = v * 2 - 1
        local height = thick * (1 - c * c) ^ 0.6 * (0.55 + 0.9 * waves(t * length * 7 + 20, v * 3 + seed, 4)) * (0.1 + 0.9 * round)
        local p = sum(middle, side_way, c * half)
        -- Its edges hang down a little.
        p[2] = p[2] + 0.006 + height - 0.25 * half * c * c
        return p
    end
    for j = 0, columns do
        for i = 0, rows do top[#top + 1] = place(j / columns, i / rows) end
    end
    local get = function(j, i) return top[math.max(0, math.min(j, columns)) * (rows + 1) + math.max(0, math.min(i, rows)) + 1] end
    for j = 0, columns do
        for i = 0, rows do
            local normal = cross(sum(get(j, i + 1), get(j, i - 1), -1), sum(get(j + 1, i), get(j - 1, i), -1))
            if normal[2] < 0 then normal = { -normal[1], -normal[2], -normal[3] } end
            local length_now = math.sqrt(normal[1] ^ 2 + normal[2] ^ 2 + normal[3] ^ 2)
            normal = length_now < 1e-9 and { 0, 1, 0 } or { normal[1] / length_now, normal[2] / length_now, normal[3] / length_now }
            local p = get(j, i)
            mesh:point(p, normal, { p[1] / 2, (p[3] + p[2]) / 2 }, color)
        end
    end
    for j = 0, columns - 1 do
        for i = 0, rows - 1 do
            local a = first + j * (rows + 1) + i
            local b = a + rows + 1
            mesh:triangle(a, b + 1, a + 1)
            mesh:triangle(a, b, b + 1)
        end
    end
end

-- `near` ones have needles. The others are only seen from far away.
local function spruce(name, seed, height, reach, near, options)
    options = options or {}
    local count = 0
    local random = function()
        count = count + 1
        return noise(count * 0.7131, seed * 3.17, 9)
    end
    local bark, needles, white = Files.mesh(), Files.mesh(), Files.mesh()
    local bend = function(y) return { 0.05 * math.sin(y * 0.7 + seed), y, 0.05 * math.cos(y * 0.6 + seed * 2) } end
    local trunk = {}
    for i = 0, near and 10 or 3 do trunk[#trunk + 1] = bend(-0.35 + (height + 0.25) * i / (near and 10 or 3)) end
    local thick = height * 0.017 + 0.02
    Shapes.tube(bark, trunk, function(t) return thick * (1 - t) ^ 0.8 * (1 + 0.6 * smooth(0.06, 0, t)) + 0.008 end, near and 12 or 5, { 0.9, 2 }, not near and { 0.1, 0.07, 0.05 } or nil)

    local lowest = options.lowest or height * 0.09
    local y = lowest
    local turn = random() * 6
    while y < height - 0.12 do
        local t = (y - lowest) / (height - lowest)
        local gap = (near and 0.17 or 0.24) * (1 - 0.35 * t) * (height / 9) ^ 0.5
        local around = math.floor((near and 7 or 6) * (1 - t * 0.45) + 0.5)
        for k = 1, around do
            local angle = turn + (k + (random() - 0.5) * 0.5) / around * 2 * pi
            local length = reach * ((1 - t) ^ 0.9 * (0.62 + 0.5 * random()) + 0.05) * (0.8 + 0.2 * smooth(0, 0.12, t))
            local out = { math.sin(angle), 0, math.cos(angle) }
            local root = bend(y + random() * gap)
            -- The weight of the snow bends them down, and their tips come up again.
            local rise, drop = 0.05 + 0.8 * t * t, (0.95 - 0.6 * t) * (0.7 + 0.6 * random())
            local sway = (random() - 0.5) * 0.35
            local at = function(s)
                local p = sum(sum(root, out, length * s), { out[3], 0, -out[1] }, sway * length * s * s)
                p[2] = p[2] + length * (rise * s - drop * s * s + 0.42 * drop * s ^ 4)
                return p
            end
            local side = { out[3], 0, -out[1] }
            local wide = function(s) return length * 0.3 * (s + 0.12) ^ 0.5 * (1.12 - s) ^ 0.7 + 0.02 end
            local load = (options.snow or 1) * (0.75 + 0.6 * random())
            if near then
                local steps = math.max(3, math.floor(length / 0.18))
                for i = 1, steps do
                    local a, b = at((i - 1) / steps), at(i / steps)
                    local flat = unit(cross(side, sum(b, a, -1)))
                    if flat[2] < 0 then flat = { -flat[1], -flat[2], -flat[3] } end
                    twig(needles, a, b, flat, 0.085, 0.052, random)
                    local s = i / steps
                    local reach_here = wide(s) * 1.25
                    if i < steps and reach_here > 0.05 then
                        for sign = -1, 1, 2 do
                            local lean = 0.75 + 0.3 * random()
                            local tip = sum(sum(b, side, sign * reach_here * (0.85 + 0.3 * random())), out, reach_here * lean * 0.75)
                            tip[2] = tip[2] - reach_here * (0.15 + 0.4 * random()) + (at(math.min(1, s + 0.2))[2] - b[2]) * 0.5
                            twig(needles, b, tip, flat, 0.08, 0.052, random)
                        end
                    end
                end
                -- Some of the snow has fallen off.
                local from = 0.1 + 0.2 * random()
                while from < 0.9 and load > 0.15 do
                    local to = math.min(1.02, from + 0.25 + 0.6 * random())
                    clump(white, at, side, length, from, to, wide, 0.03 + 0.06 * load * math.min(1, length), math.max(4, math.floor(length * (to - from) * 9)), 4, random() * 90)
                    from = to + 0.05 + 0.2 * random()
                end
            else
                -- A dark leaf with teeth, and a white one on it.
                local dark = mix(GREEN[3], GREEN[2], random() * 0.6)
                local first = nil
                local steps = 5
                for i = 0, steps do
                    local s = i / steps
                    local p, half = at(s), wide(s) * (i == steps and 0 or 1.35 * (0.8 + 0.4 * random()))
                    local a = needles:point(sum(p, side, -half), unit(sum({ 0, 1, 0 }, side, -0.6)), { 0, 0 }, dark)
                    needles:point(p, { 0, 1, 0 }, { 0, 0 }, mix(dark, { 0, 0, 0 }, 0.4))
                    needles:point(sum(p, side, half), unit(sum({ 0, 1, 0 }, side, 0.6)), { 0, 0 }, dark)
                    for _, edge in ipairs({ 0, 2 }) do needles.positions[a + edge + 1][2] = needles.positions[a + edge + 1][2] - half * 0.35 end
                    if first then
                        for _, c in ipairs({ { 0, 1 }, { 1, 2 } }) do
                            needles:triangle(first + c[1], a + c[2], first + c[2])
                            needles:triangle(first + c[1], a + c[1], a + c[2])
                        end
                    end
                    first = a
                end
                clump(white, at, side, length, 0.15 + 0.3 * random(), 1, wide, 0.1 * load, 4, 2, random() * 90, { 0.9, 0.93, 0.97 })
            end
        end
        turn = turn + 1.1
        y = y + gap
    end
    -- Inside it is too dark to see through.
    Shapes.tube(needles, { bend(lowest + 0.1), bend(height * 0.5), bend(height * 0.93) }, function(t) return reach * 0.2 * (1 - t) + 0.02 end, 7, nil, { 0.012, 0.022, 0.014 })
    -- The tip.
    local top = bend(height - 0.12)
    if near then twig(needles, top, sum(top, { 0, 0.4, 0 }), { 1, 0, 0 }, 0.05, 0.03, random) end

    local glb = Files.glb()
    if not near then
        -- One mesh, whose colors are its only material.
        for _, part in ipairs({ needles, white }) do bark:add(part, { 0, 0, 0 }) end
        save(name, glb, { { "Spruce", bark, glb:material({ name = "Spruce", doubleSided = true, pbrMetallicRoughness = { metallicFactor = 0, roughnessFactor = 0.9 } }) } })
        return
    end
    save(name, glb, {
        { "Trunk", bark, textured(glb, "bark") },
        { "Needles", needles, glb:material({ name = "Needles", doubleSided = true, pbrMetallicRoughness = { metallicFactor = 0, roughnessFactor = 0.7 } }) },
        { "Snow", white, snow(glb) },
    })
end

spruce("spruce_1", 1, 9.5, 2.3, true)
spruce("spruce_2", 2, 7.5, 2.0, true)
spruce("spruce_3", 3, 4.6, 1.45, true, { lowest = 0.25 })
spruce("christmas_tree", 5, 3.7, 1.35, true, { lowest = 0.3, snow = 0.45 })
for i = 1, 3 do spruce("far_spruce_" .. i, 10 + i, 7.5 + i, 1.9 + i * 0.18, false) end

-- ---- Ice --------------------------------------------------------------------

-- Along both banks of the river, with snow on it.
do
    local mesh, REACH, STEP, ACROSS = Files.mesh(), 60, 0.2, 6
    for sign = -1, 1, 2 do
        local first = #mesh.positions
        for i = 0, 2 * REACH / STEP do
            local x = -REACH + i * STEP
            local slope = (World.river(x + 0.5) - World.river(x - 0.5))
            local stretch = math.sqrt(1 + slope * slope)
            local out = 0.12 + 0.95 * smooth(0.35, 0.8, waves(x / 3.1, sign * 5, 95)) + 0.16 * waves(x * 1.7, sign, 96) + 0.05 * waves(x * 6, sign, 97)
            for k = 0, ACROSS do
                local t = k / ACROSS
                local far = World.river_width(x) + 0.95 - (0.95 + out) * t
                local drop = 0.05 * smooth(0.8, 1, t)
                local height = World.WATER + 0.035 + 0.05 * waves(x * 1.3, far * 1.3 + sign * 9, 98) * (1 - t) - drop
                local z = World.river(x) + sign * far * stretch
                mesh:point({ x, height, z }, unit({ 0, 1, -sign * 0.8 * smooth(0.75, 1, t) }), { x / 2, z / 2 })
            end
        end
        for i = 0, 2 * REACH / STEP - 1 do
            for k = 0, ACROSS - 1 do
                local a = first + math.tointeger(i) * (ACROSS + 1) + k
                local b = a + ACROSS + 1
                if sign > 0 then a, b = b, a end
                mesh:triangle(a, a + 1, b + 1)
                mesh:triangle(a, b + 1, b)
            end
        end
    end
    local glb = Files.glb()
    local ice = glb:material({
        name = "Ice", pbrMetallicRoughness = { baseColorFactor = { 0.72, 0.82, 0.9, 1 }, metallicFactor = 0, roughnessFactor = 0.45 },
        normalTexture = { index = glb:texture_file("../textures/snow_normal.jpg"), scale = 0.5 },
    })
    save("ice", glb, { { "Ice", mesh, ice } })
end

-- ---- Rocks -----------------------------------------------------------------

for number = 1, 4 do
    local seed = number * 13
    local flat = 0.55 + 0.3 * noise(number, 1, 90)
    local shape = function(way)
        local x, y, z = way[1], way[2], way[3]
        -- Cut flat in some directions, like broken stone.
        local r = 1.05
        for i = 1, 11 do
            local a, b = noise(i, seed, 92) * 2 * pi, math.asin(noise(i, seed, 93) * 1.7 - 0.7)
            local facing = x * math.sin(a) * math.cos(b) + y * math.sin(b) + z * math.cos(a) * math.cos(b)
            local cut = 0.55 + 0.35 * noise(i, seed, 94)
            if facing > 0.05 then r = math.min(r, cut / facing) end
        end
        r = r * (0.94 + 0.1 * waves(x * 2.5 + seed, y * 2.5 + z * 2, seed) + 0.05 * waves(x * 7 + z * 3, y * 7 - z * 5, seed + 3))
        return { x * r, y * r * flat, z * r }
    end
    local mesh = Files.mesh():surface(48, 28, function(u, v)
        local a, b = u * 2 * pi, (v - 0.5) * pi
        return shape({ math.sin(a) * math.cos(b), math.sin(b), math.cos(a) * math.cos(b) })
    end)
    local white = Files.mesh()
    for i, p in ipairs(mesh.positions) do
        local n = mesh.normals[i]
        local load = smooth(0.62, 0.92, n[2] + 0.2 * (waves(p[1] * 5 + seed, p[3] * 5, 91) - 0.5))
        local lifted = sum(p, sum(n, { 0, 1, 0 }), load * 0.07 - 0.02)
        white:point(lifted, unit(sum(n, { 0, 1, 0 }, load)), { lifted[1] / 2, lifted[3] / 2 })
        mesh.uvs[i] = { mesh.uvs[i][1] * 3, mesh.uvs[i][2] * 1.5 }
        white.loads = white.loads or {}
        white.loads[i - 1] = load
    end
    for i = 1, #mesh.indices, 3 do
        local a, b, c = mesh.indices[i], mesh.indices[i + 1], mesh.indices[i + 2]
        if white.loads[a] + white.loads[b] + white.loads[c] > 0 then white:triangle(a, b, c) end
    end
    local glb = Files.glb()
    save("rock_" .. number, glb, { { "Rock", mesh, textured(glb, "rock") }, { "Snow", white, snow(glb) } })
end
