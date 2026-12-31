-- Paints all pictures:
--   vetrace-tool run examples/winter_cabin tools/build_textures.lua
-- Each surface has its color, its bumps as a normal map, and how rough it is where that
-- differs.
local Files = Modules.require("vetrace/tools/files.lua")
local noise, waves, pi = Files.noise, Files.waves, math.pi

local function smooth(from, to, x)
    local t = math.max(0, math.min((x - from) / (to - from), 1))
    return t * t * (3 - 2 * t)
end

local function mix(a, b, t) return { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t } end

-- Noise with `octaves` finer and finer layers, which repeats. `wide` and `high` are how
-- many waves the coarsest has.
local function rough(u, v, wide, high, octaves, seed)
    local sum, weight, total = 0, 1, 0
    for i = 0, octaves - 1 do
        local a, b = wide * 2 ^ i, high * 2 ^ i
        sum, total = sum + waves(u * a, v * b, seed + i, a, b) * weight, total + weight
        weight = weight * 0.5
    end
    return sum / total
end

local function save(name, paint, size, quality) Files.write("assets/textures/" .. name .. ".jpg", Files.jpeg(size, paint, quality)) end

local function surface(name, size, height, steepness, color, roughness)
    local heights = Files.heights(size, height)
    save(name .. "_normal", Files.bumps(size, heights, steepness), size, 93)
    if color then save(name, function(u, v) return table.unpack(color(u, v, heights(u, v))) end, size) end
    -- glTF keeps roughness in green and metal in blue.
    if roughness then save(name .. "_rough", function(u, v) return 1, roughness(u, v, heights(u, v)), 0 end, size, 85) end
end

-- Grains, clumps and soft waves, for 2 by 2 meters.
surface("snow", 1024, function(u, v)
    local clumps = rough(u, v, 14, 14, 3, 1)
    local grains = rough(u, v, 90, 90, 3, 5)
    return rough(u, v, 3, 3, 2, 9) * 0.5 + clumps * 0.3 + grains * 0.12 + smooth(0.62, 0.9, noise(math.floor(u * 512), math.floor(v * 512), 3)) * 0.02
end, 0.055)

-- Bark of a spruce: scales that are higher than wide.
surface("bark", 512, function(u, v)
    local bend = rough(u, v, 6, 3, 2, 11) * 0.16
    local cracks = math.abs(waves((u + bend) * 14, v * 4, 12, 14, 4) * 2 - 1)
    local across = math.abs(waves((u + bend) * 9, v * 12, 13, 9, 12) * 2 - 1)
    return smooth(0, 0.5, cracks) * 0.6 + smooth(0, 0.35, across) * 0.2 + rough(u, v, 40, 24, 3, 14) * 0.25
end, 0.05, function(u, v, height)
    local tone = 0.75 + 0.5 * rough(u, v, 5, 5, 3, 15)
    local color = mix({ 0.1, 0.07, 0.055 }, { 0.36, 0.29, 0.24 }, smooth(0.15, 0.95, height))
    return { color[1] * tone, color[2] * tone, color[3] * tone }
end)

-- A peeled log. Its grain goes along u.
local function grain(u, v, seed)
    local bend = (rough(u, v, 2, 3, 3, seed) - 0.5) * 0.12
    return rough(u, v + bend, 3, 46, 3, seed + 3) * 0.65 + rough(u, v + bend, 2, 11, 2, seed + 7) * 0.35
end
surface("log", 512, function(u, v)
    local crack = smooth(0.06, 0, math.abs(((v * 3 + rough(u, v, 2, 2, 3, 31) * 0.5) % 1) - 0.5)) * smooth(0.5, 0.62, waves(u * 3, v * 3, 33, 3, 3))
    return grain(u, v, 20) * 0.6 + rough(u, v, 6, 8, 2, 35) * 0.4 - crack * 0.9
end, 0.018, function(u, v, height)
    local color = mix({ 0.27, 0.165, 0.095 }, { 0.66, 0.45, 0.27 }, smooth(0.1, 0.85, grain(u, v, 20) * 0.7 + height * 0.4))
    local tone = 0.8 + 0.4 * rough(u, v, 2, 3, 2, 38)
    return { color[1] * tone, color[2] * tone, color[3] * tone }
end, function(_, _, height) return 0.78 - 0.25 * smooth(0.3, 0.8, height) end)

-- The end of a log, with its rings.
save("rings", function(u, v)
    local x, y = u * 2 - 1, v * 2 - 1
    local r, angle = math.sqrt(x * x + y * y), math.atan(y, x)
    r = r + 0.05 * math.sin(angle * 3 + 1) * r + 0.02 * math.sin(angle * 7)
    local ring = 0.5 + 0.5 * math.sin(r * 62 + 2 * waves(r * 5, 0, 3))
    local crack = smooth(0.035, 0, math.abs(math.sin(angle * 2.5 + 0.7)) * r) * smooth(0.95, 0.2, r)
    local color = mix({ 0.42, 0.25, 0.12 }, { 0.74, 0.52, 0.3 }, ring * 0.6 + 0.4 * waves(u * 60, v * 60, 4))
    if r > 0.93 then color = { 0.17, 0.1, 0.06 } end
    return color[1] * (1 - crack * 0.7), color[2] * (1 - crack * 0.7), color[3] * (1 - crack * 0.7)
end, 256)

-- Four boards beside each other, along u.
local function board(v) return math.floor(v * 4), math.min((v * 4) % 1, 1 - (v * 4) % 1) end
surface("planks", 512, function(u, v)
    local number, edge = board(v)
    local nail = 0
    for _, at in ipairs({ 0.03, 0.97 }) do
        local x, y = (u - at) * 512, (((v * 4) % 1) - 0.5) * 128
        nail = math.max(nail, smooth(5, 3, math.sqrt(x * x + y * y)))
    end
    return smooth(0, 0.05, edge) * 0.9 + grain((u + number * 0.37) % 1, v, 40) * 0.35 - nail * 0.25
end, 0.012, function(u, v, height)
    local number, edge = board(v)
    local color = mix({ 0.23, 0.145, 0.085 }, { 0.55, 0.37, 0.22 }, smooth(0.2, 0.8, grain((u + number * 0.37) % 1, v, 40)))
    local tone = (0.72 + 0.5 * noise(number, 4, 7)) * (0.35 + 0.65 * smooth(0, 0.045, edge))
    return { color[1] * tone, color[2] * tone, color[3] * tone }
end, function(_, _, height) return 0.85 - 0.3 * smooth(0.6, 1.2, height) end)

-- Stones in mortar: the distance to the edge of the nearest one, and its number.
local COLUMNS, ROWS = 5, 7
local function stone(u, v)
    local bend = (rough(u, v, 7, 7, 2, 50) - 0.5) * 0.035
    local x, y = (u + bend) * COLUMNS, (v + bend) * ROWS
    local first, second, number = 9, 9, 0
    for j = math.floor(y) - 1, math.floor(y) + 1 do
        for i = math.floor(x) - 1, math.floor(x) + 1 do
            local a, b = i % COLUMNS, j % ROWS
            local dx, dy = i + 0.2 + 0.6 * noise(a, b, 51) + (j % 2) * 0.5 - 0.25 - x, (j + 0.25 + 0.5 * noise(a, b, 52) - y) * 1.1
            local far = math.max(math.sqrt(dx * dx + dy * dy), 0)
            if far < first then first, second, number = far, first, a + b * COLUMNS elseif far < second then second = far end
        end
    end
    return second - first, number
end
surface("stones", 512, function(u, v)
    local edge, number = stone(u, v)
    return smooth(0.02, 0.3, edge) * (0.75 + 0.25 * noise(number, 1, 53)) + rough(u, v, 24, 24, 3, 54) * 0.2
end, 0.045, function(u, v)
    local edge, number = stone(u, v)
    local tone = 0.6 + 0.6 * noise(number, 2, 55)
    local color = mix({ 0.62, 0.61, 0.6 }, { 0.62, 0.52, 0.42 }, noise(number, 3, 56))
    local grain = 0.7 + 0.6 * rough(u, v, 30, 30, 3, 57)
    color = mix({ 0.4, 0.385, 0.36 }, { color[1] * tone, color[2] * tone, color[3] * tone }, smooth(0.04, 0.14, edge))
    return { color[1] * grain, color[2] * grain, color[3] * grain }
end)

-- Granite, with some moss.
surface("rock", 512, function(u, v)
    local folds = math.abs(rough(u, v, 4, 4, 4, 60) * 2 - 1)
    return smooth(0, 0.35, folds) * 0.5 + rough(u, v, 9, 9, 5, 64) * 0.7
end, 0.07, function(u, v, height)
    local speck = noise(math.floor(u * 256), math.floor(v * 256), 66)
    local tone = 0.55 + 0.5 * height + (speck > 0.93 and 0.2 or speck < 0.08 and -0.18 or 0)
    local color = mix({ 0.5, 0.5, 0.52 }, { 0.56, 0.52, 0.46 }, rough(u, v, 3, 3, 2, 67))
    color = mix({ color[1] * tone, color[2] * tone, color[3] * tone }, { 0.2, 0.25, 0.1 }, smooth(0.6, 0.72, rough(u, v, 5, 5, 4, 68)) * 0.6)
    return color
end)

-- Pebbles and mud, for the banks of the river.
surface("ground", 512, function(u, v)
    local best = 0
    for layer = 1, 2 do
        local cells = layer * 14
        local x, y = u * cells, v * cells
        for j = math.floor(y) - 1, math.floor(y) + 1 do
            for i = math.floor(x) - 1, math.floor(x) + 1 do
                local a, b = i % cells, j % cells
                local size = 0.3 + 0.45 * noise(a, b, 70 + layer)
                local dx, dy = i + noise(a, b, 72 + layer) - x, (j + noise(a, b, 74 + layer) - y) * (0.8 + 0.6 * noise(a, b, 78))
                local inside = 1 - (dx * dx + dy * dy) / (size * size)
                if inside > 0 then best = math.max(best, math.sqrt(inside) * size / layer) end
            end
        end
    end
    return best + rough(u, v, 20, 20, 3, 76) * 0.12
end, 0.05, function(u, v, height)
    local tone = 0.6 + 0.7 * rough(u, v, 40, 40, 2, 77)
    local color = mix({ 0.1, 0.075, 0.05 }, { 0.32, 0.3, 0.27 }, smooth(0.12, 0.3, height))
    return { color[1] * tone, color[2] * tone, color[3] * tone }
end)

-- A knitted rug with rows of small trees and stars.
local PATTERN = { "..x..", ".xxx.", "xxxxx", "..x..", ".....", "x.x.x", ".xxx.", "xx.xx", ".xxx.", "x.x.x", "....." }
surface("knit", 512, function(u, v)
    local x, y = (u * 40) % 1, (v * 44) % 1
    local left = math.abs(x - 0.5) * 2
    return 1 - math.abs(((y + left * 0.5) % 1) * 2 - 1) * 0.6 - smooth(0.75, 1, left) * 0.5
end, 0.012, function(u, v, height)
    local column, row = math.floor(u * 40), math.floor(v * 44)
    local line = PATTERN[row % 11 + 1]
    local on = column % 8 < 5 and line:sub(column % 8 + 1, column % 8 + 1) == "x"
    local color = on and { 0.85, 0.8, 0.7 } or (row // 11 % 2 == 0 and { 0.5, 0.03, 0.03 } or { 0.05, 0.18, 0.08 })
    local tone = 0.55 + 0.45 * height
    return { color[1] * tone, color[2] * tone, color[3] * tone }
end)

-- Ripples of water that flows along u.
surface("water", 512, function(u, v)
    local bend = (rough(u, v, 3, 3, 2, 80) - 0.5) * 0.3
    return rough(u + bend * 0.4, v + bend, 5, 9, 4, 82)
end, 0.03)
