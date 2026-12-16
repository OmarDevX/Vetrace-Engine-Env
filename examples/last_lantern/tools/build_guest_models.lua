-- Compact the explicitly attributed KayKit GLBs into assets/characters/guest-N.glb.
--   vetrace-tool run examples/last_lantern tools/build_guest_models.lua /path/to/kaykit-checkout
--
-- Takes a checkout of KayKit-Character-Pack-Adventures-1.0 (see
-- assets/characters/README.md for the commit). Drops the fantasy equipment
-- meshes and unused clips, keeps the rig, and tints each guest.
local checkout = assert(Tool.args[1], "usage: build_guest_models.lua /path/to/kaykit-checkout")
local sources
for _, addon in ipairs(Tool.list(checkout .. "/addons")) do
    local dir = checkout .. "/addons/" .. addon .. "/Characters/gltf"
    if Tool.exists(dir) then sources = dir; break end
end
assert(sources, "no addons/*/Characters/gltf in " .. checkout)

local LOADOUTS = {
    { "Rogue", { 0.78, .93, 1 } }, { "Rogue_Hooded", { 1, .86, .7 } }, { "Mage", { .89, 1, .88 } },
    { "Knight", { .85, .90, 1 } }, { "Barbarian", { 1, .86, .9 } }, { "Rogue", { .82, 1, .86 } },
}
local CLIPS = { Idle = true, Walking_A = true, Sit_Chair_Idle = true, Death_A_Pose = true }

-- Sorted list of the keys of a set, plus a map from old index to new
-- (both 0-based, as glTF indices are).
local function compact(set)
    local keys = {}
    for key in pairs(set) do keys[#keys + 1] = key end
    table.sort(keys)
    local map = {}
    for new, old in ipairs(keys) do map[old] = new - 1 end
    return keys, map
end

local function pick(list, keys)
    local out = Json.array()
    for i, key in ipairs(keys) do out[i] = list[key + 1] end
    return out
end

local function pack(name, tint, index)
    local d, original = Gltf.read_glb(sources .. "/" .. name .. ".glb")

    -- Drop equipment meshes but keep the transforms joints and clips need.
    local kept = {}
    for _, node in ipairs(d.nodes) do
        if node.mesh then
            if node.skin or (node.name or ""):sub(-5) == "_Cape" then kept[node.mesh] = true else node.mesh = nil end
        end
    end
    local meshes, mesh_map = compact(kept)
    d.meshes = pick(d.meshes, meshes)
    for _, node in ipairs(d.nodes) do
        if node.mesh then node.mesh = mesh_map[node.mesh] end
    end
    local animations = Json.array()
    for _, animation in ipairs(d.animations) do
        if CLIPS[animation.name] then animations[#animations + 1] = animation end
    end
    d.animations = animations

    local used = {}
    for _, mesh in ipairs(d.meshes) do
        for _, primitive in ipairs(mesh.primitives) do
            for _, accessor in pairs(primitive.attributes) do used[accessor] = true end
            used[primitive.indices] = true
        end
    end
    for _, animation in ipairs(d.animations) do
        for _, sampler in ipairs(animation.samplers) do used[sampler.input], used[sampler.output] = true, true end
    end
    for _, skin in ipairs(d.skins) do used[skin.inverseBindMatrices] = true end
    local accessors, accessor_map = compact(used)
    d.accessors = pick(d.accessors, accessors)
    for _, mesh in ipairs(d.meshes) do
        for _, primitive in ipairs(mesh.primitives) do
            for semantic, accessor in pairs(primitive.attributes) do primitive.attributes[semantic] = accessor_map[accessor] end
            primitive.indices = accessor_map[primitive.indices]
        end
    end
    for _, skin in ipairs(d.skins) do skin.inverseBindMatrices = accessor_map[skin.inverseBindMatrices] end
    for _, animation in ipairs(d.animations) do
        for _, sampler in ipairs(animation.samplers) do
            sampler.input, sampler.output = accessor_map[sampler.input], accessor_map[sampler.output]
        end
    end
    for _, material in ipairs(d.materials) do
        if material.pbrMetallicRoughness then
            material.pbrMetallicRoughness.baseColorFactor = { tint[1], tint[2], tint[3], 1 }
        end
    end

    -- Copy only the buffer views still referenced, 4-byte aligned.
    local referenced = {}
    for _, accessor in ipairs(d.accessors) do referenced[accessor.bufferView] = true end
    for _, image in ipairs(d.images or {}) do referenced[image.bufferView] = true end
    local views, view_map = compact(referenced)
    local parts, size, chunks = {}, 0, Json.array()
    for _, old in ipairs(views) do
        local view = d.bufferViews[old + 1]
        local padding = (4 - size % 4) % 4
        parts[#parts + 1] = string.rep("\0", padding)
        size = size + padding
        local offset = view.byteOffset or 0
        parts[#parts + 1] = original:sub(offset + 1, offset + view.byteLength)
        local copy = {}
        for key, value in pairs(view) do copy[key] = value end
        copy.byteOffset = size
        chunks[#chunks + 1] = copy
        size = size + view.byteLength
    end
    parts[#parts + 1] = string.rep("\0", (4 - size % 4) % 4)
    local bin = table.concat(parts)
    for _, item in ipairs(d.accessors) do item.bufferView = view_map[item.bufferView] end
    for _, item in ipairs(d.images or {}) do item.bufferView = view_map[item.bufferView] end
    d.bufferViews = chunks
    d.buffers = { { byteLength = #bin } }

    local out = "assets/characters/guest-" .. index .. ".glb"
    Gltf.write_glb(out, d, bin)
    print(name, out, #d.meshes .. " meshes")
end

for index, loadout in ipairs(LOADOUTS) do pack(loadout[1], loadout[2], index) end
