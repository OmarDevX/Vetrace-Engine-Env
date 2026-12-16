local GltfTools = Modules.require("vetrace/tools/gltf.lua")


-- Three views: positions (used), morph target deltas (dropped), stale data.
local bin = string.rep("P", 12) .. string.rep("M", 12) .. string.rep("S", 8)
local d = {
    meshes = { { weights = { 0 }, primitives = { { attributes = { POSITION = 0 }, targets = { { POSITION = 1 } } } } } },
    accessors = { { bufferView = 0, count = 1 }, { bufferView = 1, count = 1 }, { bufferView = 2, count = 1 } },
    bufferViews = { { buffer = 0, byteOffset = 0, byteLength = 12 }, { buffer = 0, byteOffset = 12, byteLength = 12 },
        { buffer = 0, byteOffset = 24, byteLength = 8 } },
    buffers = { { byteLength = #bin } },
    extensionsUsed = { "VRM", "KHR_materials_unlit" },
    extensions = { VRM = {} },
    materials = { { extensions = { KHR_materials_unlit = {} } } },
}
GltfTools.drop_morph_targets(d)
assert(d.meshes[1].primitives[1].targets == nil and d.meshes[1].weights == nil)
local out = GltfTools.compact(d, bin)
assert(out == string.rep("P", 12) and #d.accessors == 1 and #d.bufferViews == 1 and d.buffers[1].byteLength == 12)

GltfTools.strip_extension(d, "VRM")
GltfTools.strip_extension(d, "KHR_materials_unlit")
assert(d.extensions == nil and d.extensionsUsed == nil and d.materials[1].extensions == nil)

-- Textures no material uses go, and the images and samplers only they used.
local t = {
    materials = { { pbrMetallicRoughness = { baseColorTexture = { index = 2 } }, normalTexture = { index = 0 } } },
    textures = { { source = 1, sampler = 0 }, { source = 0, sampler = 1 }, { source = 2, sampler = 0 } },
    images = { { name = "a" }, { name = "b" }, { name = "c" } },
    samplers = { { name = "s0" }, { name = "s1" } },
}
GltfTools.prune_textures(t)
assert(#t.textures == 2 and #t.images == 2 and #t.samplers == 1)
assert(t.materials[1].normalTexture.index == 0 and t.materials[1].pbrMetallicRoughness.baseColorTexture.index == 1)
assert(t.images[t.textures[1].source + 1].name == "b" and t.images[t.textures[2].source + 1].name == "c")
