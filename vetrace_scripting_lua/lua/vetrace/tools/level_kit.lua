-- Assemble a level from a modular kit (one GLB per piece) into a single GLB.
-- Placed pieces are baked into one mesh per material per square chunk, so a
-- town of thousands of pieces draws in a handful of calls, culls by chunk,
-- and casts shadows near the camera within the renderer's shadow budget.
--
--   local LevelKit = Modules.require("vetrace/tools/level_kit.lua")
--   local kit = LevelKit.new({ folder = "/path/to/kit/glb", scale = 2.5 })
--   local box = kit:place("wall-door", { x = 4, z = 2, yaw = 90 })
--   kit:write("assets/models/town/town.glb", { chunk = 24 })
--
-- Pieces are found as <folder>/<name>.glb; images with a relative uri are read
-- next to the piece and embedded. place() returns the placed piece's world
-- bounds {min_x, min_y, min_z, max_x, max_y, max_z}, handy for collision.
local LevelKit = {}
LevelKit.__index = LevelKit

local function array(t)
    if Json then return Json.array(t) end
    return t or {}
end

local function read_file(path)
    local file = assert(io.open(path, "rb"), "cannot read " .. path)
    local bytes = file:read("a")
    file:close()
    return bytes
end

-- Quaternion (x, y, z, w) rotate.
local function rotate(q, x, y, z)
    local qx, qy, qz, qw = q[1], q[2], q[3], q[4]
    local ux, uy, uz = 2 * (qy * z - qz * y), 2 * (qz * x - qx * z), 2 * (qx * y - qy * x)
    return x + qw * ux + qy * uz - qz * uy, y + qw * uy + qz * ux - qx * uz, z + qw * uz + qx * uy - qy * ux
end

local function mul_q(a, b)
    return {
        a[4] * b[1] + a[1] * b[4] + a[2] * b[3] - a[3] * b[2],
        a[4] * b[2] - a[1] * b[3] + a[2] * b[4] + a[3] * b[1],
        a[4] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[4],
        a[4] * b[4] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
    }
end

-- A transform {t = {x,y,z}, r = quat, s = {x,y,z}} applied to a point.
local function apply(tf, x, y, z)
    x, y, z = rotate(tf.r, x * tf.s[1], y * tf.s[2], z * tf.s[3])
    return x + tf.t[1], y + tf.t[2], z + tf.t[3]
end

local function combine(parent, child)
    local tx, ty, tz = apply(parent, child.t[1], child.t[2], child.t[3])
    return { t = { tx, ty, tz }, r = mul_q(parent.r, child.r),
        s = { parent.s[1] * child.s[1], parent.s[2] * child.s[2], parent.s[3] * child.s[3] } }
end

local function node_transform(node)
    return { t = node.translation or { 0, 0, 0 }, r = node.rotation or { 0, 0, 0, 1 }, s = node.scale or { 1, 1, 1 } }
end

local IDENTITY = { t = { 0, 0, 0 }, r = { 0, 0, 0, 1 }, s = { 1, 1, 1 } }

local COMPONENTS = { SCALAR = 1, VEC2 = 2, VEC3 = 3, VEC4 = 4 }
local FORMATS = { [5126] = { "f", 4 }, [5125] = { "I4", 4 }, [5123] = { "I2", 2 }, [5121] = { "B", 1 } }

local function read_accessor(d, bin, index)
    local accessor = d.accessors[index + 1]
    local view = d.bufferViews[accessor.bufferView + 1]
    local format = assert(FORMATS[accessor.componentType], "unsupported accessor component type")
    local width = COMPONENTS[accessor.type]
    local stride = view.byteStride or format[2] * width
    local base = (view.byteOffset or 0) + (accessor.byteOffset or 0)
    local pattern = "<" .. string.rep(format[1], width)
    local out = {}
    for k = 0, accessor.count - 1 do
        out[k + 1] = { string.unpack(pattern, bin, base + k * stride + 1) }
    end
    return out
end

function LevelKit.new(options)
    local self = setmetatable({}, LevelKit)
    self.folder = assert(options.folder, "LevelKit.new needs a folder")
    self.scale = options.scale or 1
    self.pieces = {}
    self.materials = {} -- key -> { json, image (bytes or nil), index }
    self.material_list = {}
    self.placed = {}
    return self
end

-- Loads a piece's primitives with their node transforms baked in.
function LevelKit:piece(name)
    local piece = self.pieces[name]
    if piece then return piece end
    local path = self.folder .. "/" .. name .. ".glb"
    local d, bin = Gltf.read_glb(path)
    piece = { primitives = {}, min = { math.huge, math.huge, math.huge }, max = { -math.huge, -math.huge, -math.huge } }
    local function material_key(index)
        local material = index and d.materials[index + 1] or { name = "default" }
        local pbr = material.pbrMetallicRoughness or {}
        local image_bytes, image_name
        if pbr.baseColorTexture then
            local texture = d.textures[pbr.baseColorTexture.index + 1]
            local image = d.images[texture.source + 1]
            if image.uri then
                image_name = image.uri
                image_bytes = read_file(self.folder .. "/" .. image.uri)
            else
                local view = d.bufferViews[image.bufferView + 1]
                image_bytes = bin:sub((view.byteOffset or 0) + 1, (view.byteOffset or 0) + view.byteLength)
                image_name = name .. "#" .. texture.source
            end
        end
        local key = (material.name or "material") .. "|" .. (image_name or "")
        if not self.materials[key] then
            local copy = Json and Json.decode(Json.encode(material)) or material
            self.materials[key] = { json = copy, image = image_bytes, index = #self.material_list }
            self.material_list[#self.material_list + 1] = key
        end
        return key
    end
    local function visit(node_index, parent)
        local node = d.nodes[node_index + 1]
        local tf = combine(parent, node_transform(node))
        if node.mesh then
            for _, primitive in ipairs(d.meshes[node.mesh + 1].primitives) do
                if (primitive.mode or 4) == 4 then
                    local positions = read_accessor(d, bin, primitive.attributes.POSITION)
                    local normals = primitive.attributes.NORMAL and read_accessor(d, bin, primitive.attributes.NORMAL)
                    local uvs = primitive.attributes.TEXCOORD_0 and read_accessor(d, bin, primitive.attributes.TEXCOORD_0)
                    local indices
                    if primitive.indices then
                        indices = {}
                        for i, value in ipairs(read_accessor(d, bin, primitive.indices)) do indices[i] = value[1] end
                    else
                        indices = {}
                        for i = 1, #positions do indices[i] = i - 1 end
                    end
                    local vertices = {}
                    for i, p in ipairs(positions) do
                        local x, y, z = apply(tf, p[1], p[2], p[3])
                        local n = normals and normals[i] or { 0, 1, 0 }
                        local nx, ny, nz = rotate(tf.r, n[1] / tf.s[1], n[2] / tf.s[2], n[3] / tf.s[3])
                        local len = math.sqrt(nx * nx + ny * ny + nz * nz)
                        if len > 0 then nx, ny, nz = nx / len, ny / len, nz / len end
                        local uv = uvs and uvs[i] or { 0, 0 }
                        vertices[i] = { x, y, z, nx, ny, nz, uv[1], uv[2] }
                        piece.min = { math.min(piece.min[1], x), math.min(piece.min[2], y), math.min(piece.min[3], z) }
                        piece.max = { math.max(piece.max[1], x), math.max(piece.max[2], y), math.max(piece.max[3], z) }
                    end
                    piece.primitives[#piece.primitives + 1] = {
                        material = material_key(primitive.material), vertices = vertices, indices = indices,
                    }
                end
            end
        end
        for _, child in ipairs(node.children or {}) do visit(child, tf) end
    end
    local scene = d.scenes[(d.scene or 0) + 1]
    for _, root in ipairs(scene.nodes) do visit(root, IDENTITY) end
    self.pieces[name] = piece
    return piece
end

-- Places a piece. at = { x, y, z, yaw (degrees about +Y), scale }; the kit's
-- scale multiplies everything. Returns the world bounds of the piece.
function LevelKit:place(name, at)
    local piece = self:piece(name)
    local yaw = math.rad(at.yaw or 0)
    local s = (at.scale or 1) * self.scale
    local tf = { t = { at.x or 0, at.y or 0, at.z or 0 }, r = { 0, math.sin(yaw / 2), 0, math.cos(yaw / 2) }, s = { s, s, s } }
    self.placed[#self.placed + 1] = { piece = piece, tf = tf }
    local box = { math.huge, math.huge, math.huge, -math.huge, -math.huge, -math.huge }
    for _, cx in ipairs({ piece.min[1], piece.max[1] }) do
        for _, cy in ipairs({ piece.min[2], piece.max[2] }) do
            for _, cz in ipairs({ piece.min[3], piece.max[3] }) do
                local x, y, z = apply(tf, cx, cy, cz)
                box = { math.min(box[1], x), math.min(box[2], y), math.min(box[3], z),
                    math.max(box[4], x), math.max(box[5], y), math.max(box[6], z) }
            end
        end
    end
    return box
end

-- Writes the placed pieces as one GLB: a node per chunk (options.chunk
-- metres square, default 32) holding a mesh with a primitive per material.
-- options.name names the root node. Returns the number of chunks.
function LevelKit:write(path, options)
    options = options or {}
    local chunk = options.chunk or 32
    local groups, order = {}, {}
    for _, item in ipairs(self.placed) do
        local tf = item.tf
        local key = math.floor(tf.t[1] / chunk) .. ":" .. math.floor(tf.t[3] / chunk)
        local group = groups[key]
        if not group then
            group = { name = key, by_material = {} }
            groups[key] = group
            order[#order + 1] = key
        end
        for _, primitive in ipairs(item.piece.primitives) do
            local out = group.by_material[primitive.material]
            if not out then
                out = { vertices = {}, indices = {} }
                group.by_material[primitive.material] = out
            end
            local base = #out.vertices
            for _, v in ipairs(primitive.vertices) do
                local x, y, z = apply(tf, v[1], v[2], v[3])
                local nx, ny, nz = rotate(tf.r, v[4], v[5], v[6])
                out.vertices[#out.vertices + 1] = { x, y, z, nx, ny, nz, v[7], v[8] }
            end
            for _, index in ipairs(primitive.indices) do out.indices[#out.indices + 1] = base + index end
        end
    end
    table.sort(order)

    local parts, size = {}, 0
    local d = {
        asset = { version = "2.0", generator = "vetrace/tools/level_kit.lua" },
        scene = 0, scenes = { { nodes = { 0 } } },
        nodes = { { name = options.name or "Level", children = array() } },
        meshes = array(), accessors = array(), bufferViews = array(), materials = array(),
        textures = array(), images = array(), samplers = { { magFilter = 9728, minFilter = 9984 } },
    }
    local function view(bytes, target)
        local padding = (4 - size % 4) % 4
        parts[#parts + 1] = string.rep("\0", padding)
        size = size + padding
        parts[#parts + 1] = bytes
        d.bufferViews[#d.bufferViews + 1] = { buffer = 0, byteOffset = size, byteLength = #bytes, target = target }
        size = size + #bytes
        return #d.bufferViews - 1
    end
    local image_index = {}
    for _, key in ipairs(self.material_list) do
        local material = self.materials[key]
        local json = material.json
        if material.image then
            local image = image_index[material.image]
            if not image then
                d.images[#d.images + 1] = { mimeType = "image/png", bufferView = view(material.image) }
                d.textures[#d.textures + 1] = { source = #d.images - 1, sampler = 0 }
                image = #d.textures - 1
                image_index[material.image] = image
            end
            json.pbrMetallicRoughness = json.pbrMetallicRoughness or {}
            json.pbrMetallicRoughness.baseColorTexture = { index = image }
        end
        d.materials[#d.materials + 1] = json
    end
    for _, key in ipairs(order) do
        local group = groups[key]
        local mesh = { name = "Chunk " .. key, primitives = array() }
        for _, material in ipairs(self.material_list) do
            local out = group.by_material[material]
            if out then
                local mins, maxs = { math.huge, math.huge, math.huge }, { -math.huge, -math.huge, -math.huge }
                local position, normal, uv = {}, {}, {}
                for i, v in ipairs(out.vertices) do
                    position[i] = string.pack("<fff", v[1], v[2], v[3])
                    normal[i] = string.pack("<fff", v[4], v[5], v[6])
                    uv[i] = string.pack("<ff", v[7], v[8])
                    for c = 1, 3 do mins[c] = math.min(mins[c], v[c]); maxs[c] = math.max(maxs[c], v[c]) end
                end
                local indices = {}
                for i, index in ipairs(out.indices) do indices[i] = string.pack("<I4", index) end
                local function accessor(bytes, type_, count, component, extra)
                    local a = { bufferView = view(bytes, extra and extra.target), componentType = component, count = count, type = type_ }
                    if extra and extra.min then a.min, a.max = extra.min, extra.max end
                    d.accessors[#d.accessors + 1] = a
                    return #d.accessors - 1
                end
                local count = #out.vertices
                mesh.primitives[#mesh.primitives + 1] = {
                    attributes = {
                        POSITION = accessor(table.concat(position), "VEC3", count, 5126, { target = 34962, min = mins, max = maxs }),
                        NORMAL = accessor(table.concat(normal), "VEC3", count, 5126, { target = 34962 }),
                        TEXCOORD_0 = accessor(table.concat(uv), "VEC2", count, 5126, { target = 34962 }),
                    },
                    indices = accessor(table.concat(indices), "SCALAR", #out.indices, 5125, { target = 34963 }),
                    material = self.materials[material].index,
                }
            end
        end
        d.meshes[#d.meshes + 1] = mesh
        d.nodes[#d.nodes + 1] = { name = "Chunk " .. key, mesh = #d.meshes - 1 }
        d.nodes[1].children[#d.nodes[1].children + 1] = #d.nodes - 1
    end
    parts[#parts + 1] = string.rep("\0", (4 - size % 4) % 4)
    local bin = table.concat(parts)
    d.buffers = { { byteLength = #bin } }
    Gltf.write_glb(path, d, bin)
    return #order
end

return LevelKit
