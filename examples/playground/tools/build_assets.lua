-- Makes the playground's pictures, models and sounds:
--   vetrace-tool run examples/playground tools/build_assets.lua
local Files = Modules.require("vetrace/tools/files.lua")
local noise, pi = Files.noise, math.pi

local function mix(a, b, t) return { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t } end
local function smooth(from, to, x)
    local t = math.max(0, math.min((x - from) / (to - from), 1))
    return t * t * (3 - 2 * t)
end

-- ---- Pictures --------------------------------------------------------------

-- Rows of bricks: the brick's number, and how far inside it a point is.
local function brick(u, v)
    local y = v * 8
    local row = math.floor(y)
    local x = u * 4 + (row % 2) * 0.5
    local column = math.floor(x) % 4
    local edge = math.min((x % 1) / 2, (1 - x % 1) / 2, (y % 1) / 4, (1 - y % 1) / 4) * 4
    return column + row * 4, smooth(0.08, 0.2, edge)
end

local function brick_color(u, v)
    local id, inside = brick(u, v)
    local shade = 0.75 + 0.25 * noise(id, 1) + 0.08 * (noise(math.floor(u * 256), math.floor(v * 256), 2) - 0.5)
    local color = mix({ 0.55, 0.53, 0.5 }, { 0.62 * shade, 0.25 * shade, 0.17 * shade }, inside)
    return color[1], color[2], color[3]
end

Files.write("assets/textures/bricks.png", Files.png(256, brick_color))

Files.write("assets/textures/checker.png", Files.png(128, function(u, v)
    local light = (math.floor(u * 8) + math.floor(v * 8)) % 2 == 0
    if light then return 0.9, 0.9, 0.92 end
    return 0.16, 0.2, 0.3
end))

-- Leaves with holes between them.
Files.write("assets/textures/leaves.png", Files.png(256, function(u, v)
    local best, shade = 0, 0
    for i = 0, 25 do
        local x, y = noise(i, 3) * 0.8 + 0.1, noise(i, 4) * 0.8 + 0.1
        local angle, length = noise(i, 5) * 2 * pi, 0.1 + 0.05 * noise(i, 6)
        local dx, dy = u - x, v - y
        local along = (dx * math.cos(angle) + dy * math.sin(angle)) / length
        local across = (dy * math.cos(angle) - dx * math.sin(angle)) / (length * 0.42)
        local inside = 1 - along * along - math.abs(across) * 1.0
        if inside > 0 then best, shade = 1, 0.6 + 0.4 * noise(i, 7) - (math.abs(across) < 0.07 and 0.25 or 0) end
    end
    return 0.16 * shade, 0.55 * shade, 0.12 * shade, best
end))

-- Sixteen pictures of a star that opens and turns.
Files.write("assets/textures/star_sheet.png", Files.png(256, function(u, v)
    local frame = math.floor(u * 4) + math.floor(v * 4) * 4
    local x, y = (u * 4) % 1 * 2 - 1, (v * 4) % 1 * 2 - 1
    local r, angle = math.sqrt(x * x + y * y), math.atan(y, x) + frame / 16 * pi
    local size = 0.3 + 0.6 * math.sin(frame / 15 * pi)
    local edge = size * (0.62 + 0.38 * math.cos(angle * 5))
    local inside = smooth(edge + 0.04, edge - 0.04, r)
    return 1, 0.65 + 0.35 * (1 - r), 0.35 * (1 - r), inside
end))

Files.write("assets/textures/crate_2d.png", Files.png(64, function(u, v)
    local edge = math.min(u, v, 1 - u, 1 - v)
    local cross = math.min(math.abs(u - v), math.abs(u + v - 1))
    if edge < 0.03 then return 0.2, 0.12, 0.06 end
    if edge < 0.14 or cross < 0.06 then return 0.78, 0.5, 0.24 end
    return 0.6, 0.36, 0.16
end))

Files.write("assets/textures/ball_2d.png", Files.png(64, function(u, v)
    local x, y = u * 2 - 1, v * 2 - 1
    local r, angle = math.sqrt(x * x + y * y), math.atan(y, x)
    local color = math.floor(angle / pi * 3 + 6) % 2 == 0 and { 0.95, 0.3, 0.25 } or { 0.97, 0.95, 0.9 }
    if r < 0.18 then color = { 0.2, 0.45, 0.85 } end
    return color[1], color[2], color[3], smooth(0.98, 0.92, r)
end))

-- ---- Models ----------------------------------------------------------------

-- Two gears that turn, and a ball that grows bumps.
do
    local glb = Files.glb()
    local brass = glb:material({ name = "Brass", pbrMetallicRoughness = { baseColorFactor = { 0.85, 0.6, 0.25, 1 }, metallicFactor = 1, roughnessFactor = 0.3 } })
    local steel = glb:material({ name = "Steel", pbrMetallicRoughness = { baseColorFactor = { 0.6, 0.65, 0.7, 1 }, metallicFactor = 1, roughnessFactor = 0.35 } })
    local rubber = glb:material({ name = "Rubber", pbrMetallicRoughness = { baseColorFactor = { 0.75, 0.2, 0.5, 1 }, metallicFactor = 0, roughnessFactor = 0.35 } })
    local large = glb:node({ name = "Large gear", mesh = glb:mesh("Large gear", Files.mesh():gear(0.6, 12, 0.2), brass), translation = { -0.5, 0.75, 0 } })
    local small = glb:node({ name = "Small gear", mesh = glb:mesh("Small gear", Files.mesh():gear(0.35, 7, 0.2), steel), translation = { 0.42, 0.75, 0 } })

    local ball = Files.mesh():surface(48, 24, function(u, v)
        local a, b = u * 2 * pi, (v - 0.5) * pi
        return { math.sin(a) * math.cos(b) * 0.5, math.sin(b) * 0.5, math.cos(a) * math.cos(b) * 0.5 }
    end)
    local bumps = {}
    for i, p in ipairs(ball.positions) do
        local amount = 0.45 * math.sin(p[1] * 9) * math.sin(p[2] * 9) * math.sin(p[3] * 9)
        bumps[i] = { p[1] * amount * 2.5, p[2] * amount * 2.5, p[3] * amount * 2.5 }
    end
    local blob = glb:node({ name = "Blob", mesh = glb:mesh("Blob", ball, rubber, bumps), translation = { 1.6, 0.75, 0 } })

    local turn = function(from, direction)
        local times, values = {}, {}
        for i = 0, 8 do
            local angle = from + direction * i / 8 * 2 * pi
            times[#times + 1] = i / 2
            values[#values + 1] = { 0, 0, math.sin(angle / 2), math.cos(angle / 2) }
        end
        return times, values
    end
    local large_times, large_values = turn(0, 1)
    -- Teeth: 12 to 7, so the small one turns 12 times while the large one does 7.
    local small_times, small_values = {}, {}
    for i = 0, 24 do
        local angle = -i / 24 * 2 * pi * 2
        small_times[#small_times + 1] = i / 6
        small_values[#small_values + 1] = { 0, 0, math.sin(angle / 2), math.cos(angle / 2) }
    end
    glb:animation("Run", {
        { node = large, path = "rotation", times = large_times, values = large_values, kind = "VEC4" },
        { node = small, path = "rotation", times = small_times, values = small_values, kind = "VEC4" },
        { node = blob, path = "weights", times = { 0, 2, 4 }, values = { 0, 1, 0 }, kind = "SCALAR" },
    })
    glb:write("assets/models/machine.glb", { large, small, blob })
end

-- A stone block with every kind of texture: color, bumps, metal and roughness, glow.
do
    local glb = Files.glb()
    local size = 256
    local height = function(u, v)
        local _, inside = brick(u % 1, v % 1)
        return inside * 0.6 + 0.15 * noise(math.floor(u % 1 * 64), math.floor(v % 1 * 64), 8)
    end
    local is_metal = function(u, v) return brick(u, v) % 5 == 0 end
    local color = Files.png(size, function(u, v)
        if is_metal(u, v) and select(2, brick(u, v)) > 0.5 then return 0.95, 0.75, 0.4 end
        local r, g, b = brick_color(u, v)
        return r * 0.6 + 0.2, g * 0.6 + 0.25, b * 0.6 + 0.3
    end)
    local normal = Files.png(size, function(u, v)
        local step = 1 / size
        local x = (height(u - step, v) - height(u + step, v)) * 1.6
        local y = (height(u, v + step) - height(u, v - step)) * 1.6
        local length = math.sqrt(x * x + y * y + 1)
        return x / length / 2 + 0.5, y / length / 2 + 0.5, 1 / length / 2 + 0.5
    end)
    local rough = Files.png(size, function(u, v)
        local id, inside = brick(u, v)
        local metal = is_metal(u, v) and inside > 0.5
        return 0, metal and 0.18 or 0.6 + 0.35 * noise(id, 9), metal and 1 or 0
    end)
    local glow = Files.png(size, function(u, v)
        local id, inside = brick(u, v)
        if id % 7 == 3 and inside > 0.9 then return 0.1, 0.7, 1 end
        return 0, 0, 0
    end)
    local stone = glb:material({
        name = "Stone",
        pbrMetallicRoughness = {
            baseColorTexture = { index = glb:texture(color) },
            metallicRoughnessTexture = { index = glb:texture(rough) },
        },
        normalTexture = { index = glb:texture(normal) },
        emissiveTexture = { index = glb:texture(glow) }, emissiveFactor = { 1, 1, 1 },
    })
    local block = glb:node({ name = "Block", mesh = glb:mesh("Block", Files.mesh():box(1.6, 1.6, 1.6), stone), translation = { 0, 0.8, 0 } })
    glb:write("assets/models/block.glb", { block })
end

-- A goblet of solid glass.
do
    local glb = Files.glb()
    local glass = glb:material({
        name = "Glass", pbrMetallicRoughness = { baseColorFactor = { 0.97, 0.99, 1, 1 }, metallicFactor = 0, roughnessFactor = 0 },
        extensions = { KHR_materials_transmission = { transmissionFactor = 1 }, KHR_materials_ior = { ior = 1.5 } },
    })
    glb.doc.extensionsUsed = Json.array({ "KHR_materials_transmission", "KHR_materials_ior" })
    -- From the middle of the foot up the outside, and down the inside.
    local outline = {
        { 0, 0 }, { 0.34, 0 }, { 0.36, 0.03 }, { 0.2, 0.07 }, { 0.06, 0.13 }, { 0.05, 0.3 }, { 0.06, 0.46 },
        { 0.2, 0.56 }, { 0.33, 0.72 }, { 0.38, 0.92 }, { 0.36, 1.18 }, { 0.34, 1.2 }, { 0.325, 1.18 },
        { 0.345, 0.92 }, { 0.3, 0.74 }, { 0.16, 0.6 }, { 0, 0.55 },
    }
    local at = function(v)
        local x = math.max(0, math.min(v, 1)) * (#outline - 1)
        local i = math.min(math.floor(x), #outline - 2)
        local t = x - i
        local p = function(k) return outline[math.max(1, math.min(i + k, #outline))] end
        local spline = function(axis)
            local a, b, c, d = p(0)[axis], p(1)[axis], p(2)[axis], p(3)[axis]
            return b + 0.5 * t * (c - a + t * (2 * a - 5 * b + 4 * c - d + t * (3 * (b - c) + d - a)))
        end
        return math.max(spline(1), 0), spline(2)
    end
    local goblet = Files.mesh():surface(64, 96, function(u, v)
        local r, y = at(v)
        return { math.sin(u * 2 * pi) * r, y, math.cos(u * 2 * pi) * r }
    end)
    glb:write("assets/models/goblet.glb", { glb:node({ name = "Goblet", mesh = glb:mesh("Goblet", goblet, glass) }) })
end

-- A knot, as an .obj with its .mtl.
do
    local center = function(t)
        local r = 0.5 * (2 + math.cos(3 * t)) * 0.5
        return { r * math.cos(2 * t), 0.5 * math.sin(3 * t) * 0.6, r * math.sin(2 * t) }
    end
    local knot = Files.mesh():surface(160, 14, function(u, v)
        local t, a = u * 2 * pi, v * 2 * pi
        local p, q = center(t), center(t + 0.01)
        local d = { q[1] - p[1], q[2] - p[2], q[3] - p[3] }
        local n = { p[1] + q[1], p[2] + q[2], p[3] + q[3] }
        local b = { d[2] * n[3] - d[3] * n[2], d[3] * n[1] - d[1] * n[3], d[1] * n[2] - d[2] * n[1] }
        n = { b[2] * d[3] - b[3] * d[2], b[3] * d[1] - b[1] * d[3], b[1] * d[2] - b[2] * d[1] }
        local lb, ln = math.sqrt(b[1] ^ 2 + b[2] ^ 2 + b[3] ^ 2), math.sqrt(n[1] ^ 2 + n[2] ^ 2 + n[3] ^ 2)
        local x, y = -0.14 * math.cos(a), 0.14 * math.sin(a)
        return { p[1] + x * n[1] / ln + y * b[1] / lb, p[2] + x * n[2] / ln + y * b[2] / lb, p[3] + x * n[3] / ln + y * b[3] / lb }
    end)
    local out = { "mtllib knot.mtl", "o Knot", "usemtl Copper" }
    for _, p in ipairs(knot.positions) do out[#out + 1] = ("v %.5f %.5f %.5f"):format(p[1], p[2], p[3]) end
    for _, uv in ipairs(knot.uvs) do out[#out + 1] = ("vt %.4f %.4f"):format(uv[1], uv[2]) end
    for _, n in ipairs(knot.normals) do out[#out + 1] = ("vn %.4f %.4f %.4f"):format(n[1], n[2], n[3]) end
    for i = 1, #knot.indices, 3 do
        local a, b, c = knot.indices[i] + 1, knot.indices[i + 1] + 1, knot.indices[i + 2] + 1
        out[#out + 1] = ("f %d/%d/%d %d/%d/%d %d/%d/%d"):format(a, a, a, b, b, b, c, c, c)
    end
    Files.write("assets/models/knot.obj", table.concat(out, "\n") .. "\n")
    Files.write("assets/models/knot.mtl", "newmtl Copper\nKd 0.90 0.48 0.32\nPm 1.0\nPr 0.25\n")
end

-- ---- Sounds ----------------------------------------------------------------

local RATE = 22050

local function sound(name, seconds, wave)
    local samples = {}
    for i = 1, math.floor(seconds * RATE) do samples[i] = math.max(-1, math.min(wave((i - 1) / RATE), 1)) end
    Wav.write("assets/audio/" .. name .. ".wav", samples, { rate = RATE })
end

local function bell(frequency, t)
    if t < 0 then return 0 end
    local body = math.sin(2 * pi * frequency * t) + 0.5 * math.sin(4 * pi * frequency * t) * math.exp(-3 * t) + 0.25 * math.sin(6 * pi * frequency * t) * math.exp(-6 * t)
    return body * math.exp(-3.5 * t) * math.min(t * 400, 1) * 0.35
end

-- One octave of C major.
for i, note in ipairs({ 0, 2, 4, 5, 7, 9, 11, 12 }) do
    local frequency = 261.63 * 2 ^ (note / 12)
    sound("note_" .. i, 0.9, function(t) return bell(frequency, t) end)
end
sound("click", 0.08, function(t) return math.sin(2 * pi * 900 * t) * math.exp(-60 * t) * 0.5 end)
sound("thud", 0.3, function(t) return math.sin(2 * pi * (90 - 120 * t) * t) * math.exp(-14 * t) * 0.8 end)
sound("bang", 0.9, function(t) return (noise(math.floor(t * 9000), 11) * 2 - 1) * math.exp(-6 * t) * 0.6 end)

-- Four bars that repeat without a gap.
local chords = { { 0, 4, 7, 11 }, { -3, 0, 4, 7 }, { 5, 9, 12, 16 }, { 7, 11, 14, 17 } }
sound("loop", 6.4, function(t)
    local sum = 0
    for ago = 0, 7 do
        local step = math.floor(t / 0.2) - ago
        local bar = chords[math.floor(step / 8) % 4 + 1]
        sum = sum + bell(220 * 2 ^ (bar[step % 4 + 1] / 12), t - step * 0.2) * 0.35
    end
    return sum
end)
