-- Writes the playground's own pictures, meshes and sounds, so that nothing in it
-- needs a license.
local Files = {}

function Files.write(path, bytes)
    local file = assert(io.open(path, "wb"))
    file:write(bytes)
    file:close()
end

-- ---- Pictures --------------------------------------------------------------

local crc_table = {}
for i = 0, 255 do
    local c = i
    for _ = 1, 8 do c = (c & 1 == 1) and (0xEDB88320 ~ (c >> 1)) or (c >> 1) end
    crc_table[i] = c
end

local function crc32(text)
    local c = 0xFFFFFFFF
    for i = 1, #text do c = crc_table[(c ~ text:byte(i)) & 255] ~ (c >> 8) end
    return c ~ 0xFFFFFFFF
end

local function adler32(text)
    local a, b = 1, 0
    for i = 1, #text do
        a = (a + text:byte(i)) % 65521
        b = (b + a) % 65521
    end
    return b << 16 | a
end

-- A PNG of `size` by `size` pixels. `paint(u, v)` gives red, green, blue and maybe
-- alpha from 0 to 1.
function Files.png(size, paint)
    local rows = {}
    for y = 0, size - 1 do
        local row = { "\0" }
        for x = 0, size - 1 do
            local r, g, b, a = paint((x + 0.5) / size, (y + 0.5) / size)
            local byte = function(value) return math.floor(math.max(0, math.min(value, 1)) * 255 + 0.5) end
            row[#row + 1] = string.char(byte(r), byte(g), byte(b), byte(a or 1))
        end
        rows[#rows + 1] = table.concat(row)
    end
    local raw = table.concat(rows)
    -- Stored without compression, which `Image.resize` then adds.
    local blocks = {}
    for at = 1, #raw, 65535 do
        local block = raw:sub(at, at + 65534)
        local last = at + 65535 > #raw and 1 or 0
        blocks[#blocks + 1] = string.pack("<BI2I2", last, #block, ~#block & 0xFFFF) .. block
    end
    local chunk = function(kind, data)
        return string.pack(">I4", #data) .. kind .. data .. string.pack(">I4", crc32(kind .. data))
    end
    local png = "\x89PNG\r\n\x1a\n"
        .. chunk("IHDR", string.pack(">I4I4BBBBB", size, size, 8, 6, 0, 0, 0))
        .. chunk("IDAT", "\x78\x01" .. table.concat(blocks) .. string.pack(">I4", adler32(raw)))
        .. chunk("IEND", "")
    return (Image.resize(png, size, { format = "png" }))
end

-- Repeatable noise from 0 to 1.
function Files.noise(x, y, seed)
    local n = math.sin(x * 127.1 + y * 311.7 + (seed or 0) * 74.7) * 43758.5453
    return n - math.floor(n)
end

-- ---- Meshes ----------------------------------------------------------------

local Mesh = {}
Mesh.__index = Mesh

function Files.mesh() return setmetatable({ positions = {}, normals = {}, uvs = {}, indices = {} }, Mesh) end

-- A grid of `columns` by `rows`. `surface(u, v)` gives a point; normals follow.
function Mesh:surface(columns, rows, surface)
    local first = #self.positions
    local step = 1e-3
    for j = 0, rows do
        for i = 0, columns do
            local u, v = i / columns, j / rows
            local p = surface(u, v)
            local pu, qu = surface(u + step, v), surface(u - step, v)
            local pv, qv = surface(u, v + step), surface(u, v - step)
            local a = { pu[1] - qu[1], pu[2] - qu[2], pu[3] - qu[3] }
            local b = { pv[1] - qv[1], pv[2] - qv[2], pv[3] - qv[3] }
            local n = { a[2] * b[3] - a[3] * b[2], a[3] * b[1] - a[1] * b[3], a[1] * b[2] - a[2] * b[1] }
            local length = math.sqrt(n[1] ^ 2 + n[2] ^ 2 + n[3] ^ 2)
            if length < 1e-12 then n, length = { 0, v < 0.5 and -1 or 1, 0 }, 1 end
            self.positions[#self.positions + 1] = p
            self.normals[#self.normals + 1] = { n[1] / length, n[2] / length, n[3] / length }
            self.uvs[#self.uvs + 1] = { u, v }
        end
    end
    for j = 0, rows - 1 do
        for i = 0, columns - 1 do
            local a = first + j * (columns + 1) + i
            local b = a + columns + 1
            for _, index in ipairs({ a, a + 1, b + 1, a, b + 1, b }) do self.indices[#self.indices + 1] = index end
        end
    end
    return self
end

-- A flat piece of `corners`, in counterclockwise order.
function Mesh:face(corners)
    local a, b, c = corners[1], corners[2], corners[3]
    local u = { b[1] - a[1], b[2] - a[2], b[3] - a[3] }
    local v = { c[1] - a[1], c[2] - a[2], c[3] - a[3] }
    local n = { u[2] * v[3] - u[3] * v[2], u[3] * v[1] - u[1] * v[3], u[1] * v[2] - u[2] * v[1] }
    local length = math.sqrt(n[1] ^ 2 + n[2] ^ 2 + n[3] ^ 2)
    local first = #self.positions
    local uv = { { 0, 1 }, { 1, 1 }, { 1, 0 }, { 0, 0 } }
    for i, corner in ipairs(corners) do
        self.positions[#self.positions + 1] = corner
        self.normals[#self.normals + 1] = { n[1] / length, n[2] / length, n[3] / length }
        self.uvs[#self.uvs + 1] = uv[(i - 1) % 4 + 1]
    end
    for i = 2, #corners - 1 do
        for _, offset in ipairs({ 0, i - 1, i }) do self.indices[#self.indices + 1] = first + offset end
    end
    return self
end

function Mesh:box(x, y, z)
    local corner = function(a, b, c) return { a * x / 2, b * y / 2, c * z / 2 } end
    self:face({ corner(-1, -1, 1), corner(1, -1, 1), corner(1, 1, 1), corner(-1, 1, 1) })
    self:face({ corner(1, -1, -1), corner(-1, -1, -1), corner(-1, 1, -1), corner(1, 1, -1) })
    self:face({ corner(1, -1, 1), corner(1, -1, -1), corner(1, 1, -1), corner(1, 1, 1) })
    self:face({ corner(-1, -1, -1), corner(-1, -1, 1), corner(-1, 1, 1), corner(-1, 1, -1) })
    self:face({ corner(-1, 1, 1), corner(1, 1, 1), corner(1, 1, -1), corner(-1, 1, -1) })
    return self:face({ corner(-1, -1, -1), corner(1, -1, -1), corner(1, -1, 1), corner(-1, -1, 1) })
end

-- A gear around the z axis.
function Mesh:gear(radius, teeth, depth)
    local outline = {}
    for i = 0, teeth * 4 - 1 do
        local angle = i / (teeth * 4) * 2 * math.pi
        local r = (i % 4 < 2) and radius or radius * 0.78
        outline[#outline + 1] = { math.cos(angle) * r, math.sin(angle) * r }
    end
    for i, a in ipairs(outline) do
        local b, d = outline[i % #outline + 1], depth / 2
        self:face({ { a[1], a[2], -d }, { b[1], b[2], -d }, { b[1], b[2], d }, { a[1], a[2], d } })
        self:face({ { 0, 0, d }, { a[1], a[2], d }, { b[1], b[2], d } })
        self:face({ { 0, 0, -d }, { b[1], b[2], -d }, { a[1], a[2], -d } })
    end
    return self
end

-- ---- glTF ------------------------------------------------------------------

local Glb = {}
Glb.__index = Glb

function Files.glb()
    return setmetatable({ parts = {}, length = 0, doc = {
        asset = { version = "2.0", generator = "Vetrace playground" },
        scene = 0, scenes = { { nodes = Json.array() } },
        nodes = Json.array(), meshes = Json.array(), materials = Json.array(),
        accessors = Json.array(), bufferViews = Json.array(),
    } }, Glb)
end

local function add(list, item)
    list[#list + 1] = item
    return #list - 1
end

function Glb:bytes(data)
    local view = add(self.doc.bufferViews, { buffer = 0, byteOffset = self.length, byteLength = #data })
    local padded = data .. string.rep("\0", -#data % 4)
    self.parts[#self.parts + 1], self.length = padded, self.length + #padded
    return view
end

-- Lists of numbers, or of points.
function Glb:numbers(values, kind)
    local out, low, high = {}, {}, {}
    local width = kind == "SCALAR" and 1 or #values[1]
    for _, value in ipairs(values) do
        for i = 1, width do
            local number = width == 1 and value or value[i]
            low[i], high[i] = math.min(low[i] or number, number), math.max(high[i] or number, number)
            out[#out + 1] = string.pack("<f", number)
        end
    end
    local round = function(list)
        for i, number in ipairs(list) do list[i] = string.unpack("<f", string.pack("<f", number)) end
        return Json.array(list)
    end
    return add(self.doc.accessors, {
        bufferView = self:bytes(table.concat(out)), componentType = 5126, count = #values, type = kind,
        min = round(low), max = round(high),
    })
end

function Glb:indices(values)
    local out = {}
    for i, value in ipairs(values) do out[i] = string.pack("<I4", value) end
    return add(self.doc.accessors, {
        bufferView = self:bytes(table.concat(out)), componentType = 5125, count = #values, type = "SCALAR",
    })
end

function Glb:texture(png)
    self.doc.images = self.doc.images or Json.array()
    self.doc.textures = self.doc.textures or Json.array()
    local image = add(self.doc.images, { bufferView = self:bytes(png), mimeType = "image/png" })
    return add(self.doc.textures, { source = image })
end

function Glb:material(material) return add(self.doc.materials, material) end

-- `target` is a list of offsets that a morph weight of 1 adds.
function Glb:mesh(name, mesh, material, target)
    local primitive = {
        attributes = {
            POSITION = self:numbers(mesh.positions, "VEC3"),
            NORMAL = self:numbers(mesh.normals, "VEC3"),
            TEXCOORD_0 = self:numbers(mesh.uvs, "VEC2"),
        },
        indices = self:indices(mesh.indices), material = material,
    }
    local out = { name = name, primitives = { primitive } }
    if target then
        primitive.targets = { { POSITION = self:numbers(target, "VEC3") } }
        out.weights = { 0 }
    end
    return add(self.doc.meshes, out)
end

function Glb:node(node) return add(self.doc.nodes, node) end

-- `channels` are lists of a node, what moves, times, values and their type.
function Glb:animation(name, channels)
    self.doc.animations = self.doc.animations or Json.array()
    local animation = { name = name, samplers = Json.array(), channels = Json.array() }
    for _, channel in ipairs(channels) do
        local sampler = add(animation.samplers, {
            input = self:numbers(channel.times, "SCALAR"), output = self:numbers(channel.values, channel.kind),
            interpolation = "LINEAR",
        })
        add(animation.channels, { sampler = sampler, target = { node = channel.node, path = channel.path } })
    end
    return add(self.doc.animations, animation)
end

function Glb:write(path, roots)
    self.doc.scenes[1].nodes = Json.array(roots)
    self.doc.buffers = { { byteLength = self.length } }
    Gltf.write_glb(path, self.doc, table.concat(self.parts))
end

return Files
