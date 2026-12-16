-- Derive the playable concourse's collision envelopes from Vinish.Dev's GLB.
--   vetrace-tool run examples/last_lantern tools/build_midnight_mall_collision.lua [source.glb]
--
-- Default source: assets/models/midnight_mall/shopping-mall-interior.glb.
-- Only the author mall's ground-floor mesh nodes are projected. Upper-level
-- and outside scenery remain visible but aren't player-accessible.
local source = Tool.args[1] or "assets/models/midnight_mall/shopping-mall-interior.glb"
local gltf, bin = Gltf.read_glb(source)

local root
for _, node in ipairs(gltf.nodes) do
    if node.name == "Shopping_Mall_Interior" then root = node; break end
end
assert(root, "no Shopping_Mall_Interior node")
local t0 = root.translation
assert(t0 and t0[1] == 0 and t0[2] == 2 and t0[3] == 0, "expected original author root transform")

-- glTF indices are 0-based.
local function at(list, index) return list[index + 1] end

local function each_vertex(accessor_index, fn)
    local accessor = at(gltf.accessors, accessor_index)
    local view = at(gltf.bufferViews, accessor.bufferView)
    assert(accessor.type == "VEC3" and accessor.componentType == 5126, "positions must be float VEC3")
    local stride = view.byteStride or 12
    local start = (view.byteOffset or 0) + (accessor.byteOffset or 0)
    for k = 0, accessor.count - 1 do
        fn(string.unpack("<fff", bin, start + k * stride + 1))
    end
end

local function transform(x, y, z, q, t, s)
    x, y, z = x * s[1], y * s[2], z * s[3]
    local a, c, e, w = q[1], q[2], q[3], q[4]
    local u, v, k = 2 * (c * z - e * y), 2 * (e * x - a * z), 2 * (a * y - c * x)
    return x + w * u + c * k - e * v + t[1], y + w * v + e * u - a * k + t[2] - .15, z + w * k + a * v - c * u + t[3]
end

local function round3(value)
    return math.floor(value * 1000 + .5) / 1000
end

local GROUND = { "Escalator_", "Fountain_", "Glass_Lift_", "Tree_Tub_", "Info_Kiosk_", "Bench_", "Bin_" }
local function grounded(name)
    for _, prefix in ipairs(GROUND) do
        if name:sub(1, #prefix) == prefix then return true end
    end
    return false
end

local bounds = { min_x = -49.8, max_x = 29.85, min_z = -13.85, max_z = 13.85 }
local obstacles = Json.array()
for _, node_id in ipairs(root.children) do
    local node = at(gltf.nodes, node_id)
    if node.mesh and grounded(node.name) then
        assert(node.matrix == nil, node.name .. " uses a matrix transform")
        local t, q, s = node.translation or { 0, 0, 0 }, node.rotation or { 0, 0, 0, 1 }, node.scale or { 1, 1, 1 }
        local lo, hi = { math.huge, math.huge, math.huge }, { -math.huge, -math.huge, -math.huge }
        for _, primitive in ipairs(at(gltf.meshes, node.mesh).primitives) do
            each_vertex(primitive.attributes.POSITION, function(px, py, pz)
                local p = { transform(px, py, pz, q, t, s) }
                for i = 1, 3 do
                    if p[i] < lo[i] then lo[i] = p[i] end
                    if p[i] > hi[i] then hi[i] = p[i] end
                end
            end)
        end
        local x1, y1, z1, x2, y2, z2 = lo[1], lo[2], lo[3], hi[1], hi[2], hi[3]
        if not (y1 >= 1.4 or y2 <= .2 or x2 < bounds.min_x or x1 > bounds.max_x
            or z2 < bounds.min_z or z1 > bounds.max_z) then
            obstacles[#obstacles + 1] = { name = node.name, min_x = round3(x1), max_x = round3(x2),
                min_z = round3(z1), max_z = round3(z2), sight = y2 >= 1.4 }
        end
    end
end

local function points(pairs)
    local out = {}
    for i, p in ipairs(pairs) do out[i] = { x = p[1], z = p[2] } end
    return out
end

local patrol = points({
    { -47, 0 }, { -43, -9 }, { -35, -9 }, { -26, -9 }, { -18, -9 }, { -10, -8 }, { -1, -9 },
    { 7, -9 }, { 14, -10 }, { 21, -9 }, { 28, -9 }, { 28, 0 }, { 28, 9 }, { 22, 10 }, { 14, 9 },
    { 6, 9 }, { -2, 9 }, { -10, 9 }, { -18, 10 }, { -26, 9 }, { -35, 9 }, { -43, 9 },
    { -41, 0 }, { -35, 1 }, { -26, -1 }, { -18, 0 }, { -12, -4 }, { -4, -4 }, { -4, 4 },
    { 2, 0 }, { 12, 0 }, { 21, 0 },
})
local zones = {}
for _, zone in ipairs({ { -50, -36, "West entrance" }, { -36, -25, "Information atrium" }, { -25, -18, "West escalators" },
    { -18, -3, "Fountain court" }, { -3, 14, "Central gallery" }, { 14, 20, "East escalators" },
    { 20, 30, "Anchor promenade" } }) do
    zones[#zones + 1] = { name = zone[3], min_x = zone[1], max_x = zone[2], min_z = -14, max_z = 14 }
end
local layout = { id = "midnight_mall", bounds = bounds, obstacles = obstacles, patrol = patrol,
    zones = zones, seat_focus = { x = -8, z = 0 }, face_outward = true,
    seats = points({ { -8, 4.15 }, { -11.7, 2.2 }, { -11.7, -2.2 }, { -8, -4.15 }, { -4.3, -2.2 }, { -4.3, 2.2 } }) }

local out = assert(io.open("assets/maps/midnight_mall.json", "wb"))
out:write(Json.encode(layout, { pretty = true }), "\n")
out:close()
print(#obstacles .. " grounded authored objects in assets/maps/midnight_mall.json")
