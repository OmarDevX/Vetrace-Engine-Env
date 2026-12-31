-- Shapes that the models are put together from. Points are { x, y, z } in meters.
local Files = Modules.require("vetrace/tools/files.lua")
local pi = math.pi

local Shapes = {}

function Shapes.sum(a, b, t) return { a[1] + b[1] * (t or 1), a[2] + b[2] * (t or 1), a[3] + b[3] * (t or 1) } end
function Shapes.mix(a, b, t) return { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t } end
function Shapes.cross(a, b) return { a[2] * b[3] - a[3] * b[2], a[3] * b[1] - a[1] * b[3], a[1] * b[2] - a[2] * b[1] } end
function Shapes.unit(a)
    local length = math.sqrt(a[1] ^ 2 + a[2] ^ 2 + a[3] ^ 2)
    return { a[1] / length, a[2] / length, a[3] / length }, length
end
local sum, mix, cross, unit = Shapes.sum, Shapes.mix, Shapes.cross, Shapes.unit

-- Axes for `Mesh:add`: turned to the left by `yaw`, leaning to the right by `lean`.
function Shapes.axes(yaw, scale, lean)
    local s, c, l, k = math.sin(yaw or 0), math.cos(yaw or 0), math.sin(lean or 0), math.cos(lean or 0)
    local size = type(scale) == "table" and scale or { scale or 1, scale or 1, scale or 1 }
    return { { c * k * size[1], -l * size[1], -s * k * size[1] }, { c * l * size[2], k * size[2], -s * l * size[2] }, { s * size[3], 0, c * size[3] } }
end

-- Two directions across a third one, the second as much upwards as can be.
local function across(way, up)
    local side = cross(way, up or { 0, 1, 0 })
    if side[1] ^ 2 + side[2] ^ 2 + side[3] ^ 2 < 1e-6 then side = cross(way, { 0, 0, 1 }) end
    side = unit(side)
    return side, cross(side, way)
end

-- A board from `a` to `b`, `wide` across and `high` upwards. Its picture has four boards, of
-- which it shows one, unless `picture` says how large the picture is.
function Shapes.bar(mesh, a, b, wide, high, up, picture)
    local way, length = unit(sum(b, a, -1))
    local side, top = across(way, up)
    local place = Files.noise(a[1] * 3 + b[2], a[3] * 5 + a[2] * 7 + b[1], 5)
    local row = math.floor(place * 4) / 4 + 0.02
    local face = function(from, u_way, u_length, v_way, v_length, flat)
        local normal = cross(u_way, v_way)
        local first
        for i, corner in ipairs({ { 0, 0 }, { 1, 0 }, { 1, 1 }, { 0, 1 } }) do
            local p = sum(sum(from, u_way, corner[1] * u_length), v_way, corner[2] * v_length)
            local u, v
            if picture then u, v = corner[1] * u_length / picture[1], corner[2] * v_length / picture[2]
            else u, v = place + corner[1] * u_length / 2.2, row + (flat and corner[2] * math.min(v_length, 0.21) or corner[2] * 0.21) end
            local n = mesh:point(p, normal, { u, v })
            first = first or n
        end
        mesh:triangle(first, first + 1, first + 2)
        mesh:triangle(first, first + 2, first + 3)
    end
    local back = function(v) return { -v[1], -v[2], -v[3] } end
    local corner = function(from, s, t) return sum(sum(from, side, s * wide / 2), top, t * high / 2) end
    face(corner(a, 1, 1), way, length, back(side), wide)
    face(corner(a, -1, -1), way, length, side, wide)
    face(corner(a, 1, -1), way, length, top, high, true)
    face(corner(a, -1, 1), way, length, back(top), high, true)
    -- `across` gives a side that is right of the way, with the top up.
    face(corner(b, 1, -1), back(side), wide, top, high, true)
    face(corner(a, -1, -1), side, wide, top, high, true)
    return mesh
end

-- A box around `at`, whose picture is as large as it says.
function Shapes.block(mesh, at, size, picture)
    return Shapes.bar(mesh, { at[1] - size[1] / 2, at[2], at[3] }, { at[1] + size[1] / 2, at[2], at[3] }, size[3], size[2], nil, picture or { 1, 1 })
end

-- A round thing along points. `radius(t)` goes from the first to the last of them.
function Shapes.tube(mesh, points, radius, sides, picture, color)
    local rings = #points
    local first = #mesh.positions
    local side, along = nil, 0
    for i, p in ipairs(points) do
        local way = unit(sum(points[math.min(i + 1, rings)], points[math.max(i - 1, 1)], -1))
        local top
        if side then
            top = cross(side, way)
            side = unit(cross(way, top))
            top = cross(side, way)
        else side, top = across(way) end
        if i > 1 then along = along + select(2, unit(sum(p, points[i - 1], -1))) end
        local r = type(radius) == "number" and radius or radius((i - 1) / (rings - 1))
        for k = 0, sides do
            local angle = k / sides * 2 * pi
            local normal = sum({ side[1] * math.cos(angle), side[2] * math.cos(angle), side[3] * math.cos(angle) }, top, math.sin(angle))
            local uv = picture and { along / picture[1], k / sides * picture[2] } or { k / sides, along }
            mesh:point(sum(p, normal, r), normal, uv, color)
        end
    end
    for i = 0, rings - 2 do
        for k = 0, sides - 1 do
            local a = first + i * (sides + 1) + k
            local b = a + sides + 1
            mesh:triangle(a, b + 1, a + 1)
            mesh:triangle(a, b, b + 1)
        end
    end
    return mesh
end

-- A flat round piece with a picture on all of it.
function Shapes.disc(mesh, at, way, radius, sides)
    way = unit(way)
    local side, top = across(way)
    local middle = mesh:point(at, way, { 0.5, 0.5 })
    for k = 0, sides do
        local c, s = math.cos(k / sides * 2 * pi), math.sin(k / sides * 2 * pi)
        mesh:point(sum(sum(at, side, c * radius), top, s * radius), way, { 0.5 + c * 0.46, 0.5 + s * 0.46 })
    end
    for k = 1, sides do mesh:triangle(middle, middle + k + 1, middle + k) end
    return mesh
end

-- A ball, whose radius `bend(way)` can change.
function Shapes.ball(mesh, at, radius, columns, rows, bend, picture)
    local part = Files.mesh():surface(columns, rows, function(u, v)
        local a, b = u * 2 * pi, (v - 0.5) * pi
        local way = { math.sin(a) * math.cos(b), math.sin(b), math.cos(a) * math.cos(b) }
        local r = radius * (bend and bend(way) or 1)
        return { way[1] * r, way[2] * r, way[3] * r }
    end)
    if picture then for _, uv in ipairs(part.uvs) do uv[1], uv[2] = uv[1] * picture, uv[2] * picture / 2 end end
    return mesh:add(part, at)
end

return Shapes
