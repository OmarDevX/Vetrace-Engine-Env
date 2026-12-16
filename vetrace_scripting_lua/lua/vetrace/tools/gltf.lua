-- glTF clean-up helpers for authoring tools: drop what a game does not use and
-- repack the binary chunk. Works on the (document, bin) pair Gltf.read_glb
-- returns; pass the result to Gltf.write_glb.
--
--   local GltfTools = Modules.require("vetrace/tools/gltf.lua")
--   local d, bin = Gltf.read_glb(path)
--   GltfTools.drop_morph_targets(d)
--   bin = GltfTools.shrink_textures(d, bin, { max_size = 1024 })
--   Gltf.write_glb(out, d, bin)
local GltfTools = {}

-- Json.array keeps empty lists encoded as []; specs run without the tool APIs.
local function new_array() return Json and Json.array() or {} end

local function copy(value)
    local out = {}
    for key, item in pairs(value) do out[key] = item end
    return out
end

-- Sorted keys of a set plus a map from old (0-based) index to new.
local function compact_set(set)
    local keys = {}
    for key in pairs(set) do keys[#keys + 1] = key end
    table.sort(keys)
    local map = {}
    for new, old in ipairs(keys) do map[old] = new - 1 end
    return keys, map
end

local function pick(list, keys)
    local out = new_array()
    for i, key in ipairs(keys) do out[i] = list[key + 1] end
    return out
end

-- Calls visit(holder, field) for every accessor reference in the document.
local function each_accessor_ref(d, visit)
    for _, mesh in ipairs(d.meshes or {}) do
        for _, primitive in ipairs(mesh.primitives) do
            for semantic in pairs(primitive.attributes) do visit(primitive.attributes, semantic) end
            if primitive.indices then visit(primitive, "indices") end
            for _, target in ipairs(primitive.targets or {}) do
                for semantic in pairs(target) do visit(target, semantic) end
            end
        end
    end
    for _, skin in ipairs(d.skins or {}) do
        if skin.inverseBindMatrices then visit(skin, "inverseBindMatrices") end
    end
    for _, animation in ipairs(d.animations or {}) do
        for _, sampler in ipairs(animation.samplers) do visit(sampler, "input"); visit(sampler, "output") end
    end
end

-- Removes accessors and buffer views nothing references and repacks the
-- binary chunk 4-byte aligned. replacements maps an old buffer view index to
-- new bytes for it. Returns the new bin.
-- Calls visit(info) for every texture reference ({index = n, ...}) of the
-- materials, including extension and nested texture infos.
local function each_texture_ref(d, visit)
    local function walk(value)
        if type(value) ~= "table" then return end
        for key, item in pairs(value) do
            if type(key) == "string" and key:match("Texture$") and type(item) == "table" and item.index then
                visit(item)
            end
            walk(item)
        end
    end
    for _, material in ipairs(d.materials or {}) do walk(material) end
end

-- Removes textures no material uses, then images and samplers no texture uses.
function GltfTools.prune_textures(d)
    if not d.textures then return end
    local used = {}
    each_texture_ref(d, function(info) used[info.index] = true end)
    local textures, texture_map = compact_set(used)
    d.textures = pick(d.textures, textures)
    each_texture_ref(d, function(info) info.index = texture_map[info.index] end)
    local images, samplers = {}, {}
    for _, texture in ipairs(d.textures) do
        if texture.source then images[texture.source] = true end
        if texture.sampler then samplers[texture.sampler] = true end
    end
    local image_keys, image_map = compact_set(images)
    local sampler_keys, sampler_map = compact_set(samplers)
    d.images = pick(d.images or {}, image_keys)
    d.samplers = pick(d.samplers or {}, sampler_keys)
    for _, texture in ipairs(d.textures) do
        texture.source = texture.source and image_map[texture.source]
        texture.sampler = texture.sampler and sampler_map[texture.sampler]
    end
end

function GltfTools.compact(d, bin, replacements)
    replacements = replacements or {}
    GltfTools.prune_textures(d)
    local used = {}
    each_accessor_ref(d, function(holder, field) used[holder[field]] = true end)
    local accessors, accessor_map = compact_set(used)
    d.accessors = pick(d.accessors or {}, accessors)
    each_accessor_ref(d, function(holder, field) holder[field] = accessor_map[holder[field]] end)

    local referenced = {}
    local function view_refs(visit)
        for _, accessor in ipairs(d.accessors) do
            if accessor.bufferView then visit(accessor, "bufferView") end
            if accessor.sparse then visit(accessor.sparse.indices, "bufferView"); visit(accessor.sparse.values, "bufferView") end
        end
        for _, image in ipairs(d.images or {}) do
            if image.bufferView then visit(image, "bufferView") end
        end
    end
    view_refs(function(holder, field) referenced[holder[field]] = true end)
    local views, view_map = compact_set(referenced)
    local parts, size, chunks = {}, 0, new_array()
    for _, old in ipairs(views) do
        local view = copy(d.bufferViews[old + 1])
        local bytes = replacements[old]
        if not bytes then
            local offset = view.byteOffset or 0
            bytes = bin:sub(offset + 1, offset + view.byteLength)
        end
        local padding = (4 - size % 4) % 4
        parts[#parts + 1] = string.rep("\0", padding)
        size = size + padding
        parts[#parts + 1] = bytes
        view.byteOffset, view.byteLength, view.buffer = size, #bytes, 0
        chunks[#chunks + 1] = view
        size = size + #bytes
    end
    parts[#parts + 1] = string.rep("\0", (4 - size % 4) % 4)
    local out = table.concat(parts)
    view_refs(function(holder, field) holder[field] = view_map[holder[field]] end)
    d.bufferViews = chunks
    d.buffers = { { byteLength = #out } }
    return out
end

-- Drops morph targets (blend shapes) from every mesh.
function GltfTools.drop_morph_targets(d)
    for _, mesh in ipairs(d.meshes or {}) do
        mesh.weights = nil
        if mesh.extras then mesh.extras.targetNames = nil end
        for _, primitive in ipairs(mesh.primitives) do
            primitive.targets = nil
            if primitive.extras then primitive.extras.targetNames = nil end
        end
    end
end

-- Removes an extension from the document, its materials, nodes and meshes.
function GltfTools.strip_extension(d, name)
    local function strip(item)
        if item.extensions then
            item.extensions[name] = nil
            if next(item.extensions) == nil then item.extensions = nil end
        end
    end
    strip(d)
    for _, list in ipairs({ d.materials, d.nodes, d.meshes, d.textures, d.images }) do
        for _, item in ipairs(list or {}) do strip(item) end
    end
    for _, field in ipairs({ "extensionsUsed", "extensionsRequired" }) do
        if d[field] then
            local kept = new_array()
            for _, used in ipairs(d[field]) do if used ~= name then kept[#kept + 1] = used end end
            d[field] = #kept > 0 and kept or nil
        end
    end
end

-- Scales embedded images down to options.max_size (default 1024) pixels on
-- their longest side. Images that only opaque materials use become JPEG
-- (options.jpeg_quality, default 88); others stay PNG. Returns the new bin.
function GltfTools.shrink_textures(d, bin, options)
    options = options or {}
    local max_size = options.max_size or 1024
    GltfTools.prune_textures(d)
    local blended = {}
    local function texture_image(info)
        local texture = info and d.textures[info.index + 1]
        return texture and texture.source
    end
    for _, material in ipairs(d.materials or {}) do
        if (material.alphaMode or "OPAQUE") ~= "OPAQUE" then
            local pbr = material.pbrMetallicRoughness or {}
            local image = texture_image(pbr.baseColorTexture)
            if image then blended[image] = true end
        end
    end
    local replacements = {}
    for index, image in ipairs(d.images or {}) do
        if image.bufferView then
            local view = d.bufferViews[image.bufferView + 1]
            local offset = view.byteOffset or 0
            local bytes = bin:sub(offset + 1, offset + view.byteLength)
            local _, _, has_alpha = Image.info(bytes)
            local jpeg = not (blended[index - 1] and has_alpha)
            local out = Image.resize(bytes, max_size, {
                format = jpeg and "jpeg" or "png", quality = options.jpeg_quality or 88,
            })
            if #out < #bytes then
                replacements[image.bufferView] = out
                image.mimeType = jpeg and "image/jpeg" or "image/png"
            end
        end
    end
    return GltfTools.compact(d, bin, replacements)
end

return GltfTools
