local Files = Modules.require("vetrace/tools/files.lua")

local function near(a, b) return math.abs(a - b) < 1e-6 end

-- Noise is smooth, and repeats if asked to.
assert(near(Files.waves(2, 3, 5), Files.noise(2, 3, 5)))
assert(near(Files.waves(0.3, 1.6, 5, 4, 7), Files.waves(4.3, 8.6, 5, 4, 7)))

-- Bumps of a slope up to the right lean to the left.
local heights = Files.heights(8, function(u) return u end)
local x, y, z = Files.bumps(8, heights, 0.5)(0.5, 0.5)
assert(near(x, 0.5 - 0.5 / math.sqrt(5)) and near(y, 0.5) and z > 0.9)

-- A copy that is moved, turned and stretched keeps normals that stand on its surface.
local side = Files.mesh():face({ { 0, 0, 0 }, { 1, 0, 0 }, { 1, 1, 0 }, { 0, 1, 0 } })
local copy = Files.mesh():add(side, { 5, 0, 0 }, { { 0, 0, -2 }, { 0, 1, 0 }, { 1, 0, 0 } })
assert(near(copy.positions[2][1], 5) and near(copy.positions[2][3], -2))
assert(near(copy.normals[1][1], 1) and near(copy.normals[1][3], 0))
assert(copy.indices[2] == 1 and copy.indices[3] == 2)
-- A mirrored one still faces the way its normals say.
local mirrored = Files.mesh():add(side, { 0, 0, 0 }, { { -1, 0, 0 }, { 0, 1, 0 }, { 0, 0, 1 } })
assert(mirrored.indices[2] == 2 and mirrored.indices[3] == 1)

-- Colors get into the file for all points, also those without one.
local mesh = Files.mesh()
mesh:point({ 0, 0, 0 }, { 0, 1, 0 }, { 0, 0 }, { 1, 0, 0 })
mesh:point({ 0, 0, 1 }, { 0, 1, 0 }, { 0, 0 })
mesh:point({ 1, 0, 0 }, { 0, 1, 0 }, { 0, 0 })
mesh:triangle(0, 1, 2)
local written
local saved, json = Gltf, Json
Gltf = { write_glb = function(path, doc, bytes) written = { path = path, doc = doc, bytes = bytes } end }
Json = Json or { array = function(list) return list or {} end }
local glb = Files.glb()
glb:write("out.glb", { glb:node({ mesh = glb:mesh("Colored", mesh, glb:material({ name = "Paint" })) }) })
Gltf, Json = saved, json
local colors = written.doc.accessors[written.doc.meshes[1].primitives[1].attributes.COLOR_0 + 1]
assert(colors.count == 3 and colors.normalized)
local at = written.doc.bufferViews[colors.bufferView + 1].byteOffset
assert(written.bytes:sub(at + 1, at + 8) == "\255\0\0\255\255\255\255\255")
