-- Compact VRoid Studio sample characters (VRM 0.x) into
-- assets/characters/anime-N.glb.
--   vetrace-tool run examples/last_lantern tools/build_anime_guests.lua /path/to/vrm-folder
--
-- The folder holds the .vrm files listed in SOURCES (see
-- assets/characters/README.md for where they come from). Each file keeps its
-- meshes, skeleton and materials; the VRM-only data (spring bones, blend
-- shapes, the MToon and unlit material extensions) is dropped so the engine's
-- own toon shading lights them, and textures are scaled to 1024 pixels.
local GltfTools = Modules.require("vetrace/tools/gltf.lua")
local Humanoid = Modules.require("vetrace/humanoid.lua")

local folder = assert(Tool.args[1], "usage: build_anime_guests.lua /path/to/vrm-folder")
local SOURCES = {
    "AvatarSample_E.vrm", "AvatarSample_F.vrm", "AvatarSample_G.vrm",
    "Sendagaya Shino.vrm", "Sakurada Fumiriya.vrm", "AvatarSample_D.vrm",
}

for index, file in ipairs(SOURCES) do
    local d, bin = Gltf.read_glb(folder .. "/" .. file)
    local bones = Humanoid.from_vrm(d)
    for role, node in pairs(Humanoid.VROID) do
        assert(bones[role] == nil or bones[role] == node, file .. ": " .. role .. " is " .. tostring(bones[role]))
    end
    local meta = d.extensions.VRM.meta or {}
    GltfTools.strip_extension(d, "VRM")
    GltfTools.strip_extension(d, "KHR_materials_unlit")
    GltfTools.drop_morph_targets(d)
    for _, material in ipairs(d.materials) do
        -- VRoid's glTF fallbacks are unlit and fully rough; give the cloth a
        -- soft sheen so the toon highlight and reflections can pick it up.
        local pbr = material.pbrMetallicRoughness or {}
        pbr.metallicFactor, pbr.roughnessFactor = 0, .72
        material.pbrMetallicRoughness = pbr
    end
    bin = GltfTools.shrink_textures(d, bin, { max_size = 1024, jpeg_quality = 86 })
    d.asset = { version = "2.0", generator = "Last Lantern build_anime_guests.lua",
        copyright = (meta.title or file) .. " by " .. (meta.author or "VRoid Project") }
    local out = "assets/characters/anime-" .. index .. ".glb"
    Gltf.write_glb(out, d, bin)
    print(file, "->", out, math.floor(#bin / 1024) .. " KiB")
end
