local LevelKit = Modules.require("vetrace/tools/level_kit.lua")

-- A one-triangle piece, as piece() would cache it after loading a GLB.
local kit = LevelKit.new({ folder = "unused", scale = 2 })
kit.pieces.tri = {
    primitives = { { material = "stone|", vertices = {
        { 0, 0, 0, 0, 1, 0, 0, 0 }, { 1, 0, 0, 0, 1, 0, 1, 0 }, { 0, 1, 0, 0, 1, 0, 0, 1 } },
        indices = { 0, 1, 2 } } },
    min = { 0, 0, 0 }, max = { 1, 1, 0 },
}
kit.materials["stone|"] = { json = { name = "stone" }, index = 0 }
kit.material_list = { "stone|" }

local function near(a, b) return math.abs(a - b) < 1e-5 end

-- Yaw 90 about +Y turns +X into -Z; the kit's scale doubles the piece.
local box = kit:place("tri", { x = 10, z = 0, yaw = 90 })
assert(near(box[1], 10) and near(box[4], 10), "x stays on the pivot")
assert(near(box[3], -2) and near(box[6], 0), "+X swings to -Z, scaled by 2")
assert(near(box[2], 0) and near(box[5], 2))

-- Two more in the same chunk and one far away: two chunks, one primitive each.
kit:place("tri", { x = 11 })
kit:place("tri", { x = 12, scale = .5 })
kit:place("tri", { x = 100 })

local written
local saved = Gltf
Gltf = { write_glb = function(path, d, bin) written = { path = path, d = d, bin = bin } end }
local ok, chunks = pcall(kit.write, kit, "out.glb", { chunk = 32, name = "Town" })
Gltf = saved
assert(ok, chunks)
assert(chunks == 2 and written.path == "out.glb")
local d = written.d
assert(d.nodes[1].name == "Town" and #d.nodes[1].children == 2 and #d.meshes == 2)
assert(#d.materials == 1 and d.materials[1].name == "stone")
local first = d.meshes[1].primitives
assert(#first == 1 and first[1].material == 0)
local position = d.accessors[first[1].attributes.POSITION + 1]
local indices = d.accessors[first[1].indices + 1]
assert(position.count == 9 and indices.count == 9, "three placed triangles merge into one primitive")
assert(near(position.min[1], 10) and near(position.max[1], 13), "the half-scale copy ends at 12 + 1")
-- Indices of later copies are offset past earlier vertices.
local view = d.bufferViews[indices.bufferView + 1]
local last = string.unpack("<I4", written.bin, view.byteOffset + 8 * 4 + 1)
assert(last == 8)
assert(d.buffers[1].byteLength == #written.bin and #written.bin % 4 == 0)
