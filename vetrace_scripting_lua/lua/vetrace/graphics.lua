-- Vetrace standard library: graphics quality presets.
--
--   local Graphics = Modules.require("vetrace/graphics.lua")
--   Graphics.apply("high")                       -- through Rendering.set
--   Graphics.apply("high", { bloom_threshold = .7 })  -- a game's own tuning
--   local name = Graphics.next("high")           -- "ultra"; wraps to "low"
--
-- A preset is a plain table of Rendering.set keys, from "low" (cheapest:
-- one shadow cascade, no anti-aliasing, AO, bloom or reflections) to "ultra"
-- (large contact-hardening shadow maps, more AO samples, longer reflection
-- rays). High and Ultra turn on screen-space reflections: how much a surface
-- reflects comes from its material's roughness and metallic, and Ultra also
-- lets slightly rougher materials reflect. Games can read or copy
-- Graphics.PRESETS to build their own, or pass overrides to apply().
local Graphics = { ORDER = { "low", "medium", "high", "ultra" } }

Graphics.LABELS = { low = "Low", medium = "Medium", high = "High", ultra = "Ultra" }

Graphics.PRESETS = {
    low = {
        shadow_map_size = 1024, shadow_cascade_count = 1, shadow_max_distance = 27, shadow_filter = "pcf",
        shadow_pcf_quality = 1, shadow_max_vertices = 120000, anti_aliasing = "off", ambient_occlusion = "off", bloom = false, ssr = false,
    },
    medium = {
        shadow_map_size = 2048, shadow_cascade_count = 2, shadow_max_distance = 45, shadow_filter = "pcf",
        shadow_pcf_quality = 2, shadow_max_vertices = 300000, anti_aliasing = "fxaa", ambient_occlusion = "off",
        bloom = true, bloom_threshold = .78, bloom_intensity = .35, bloom_radius = 6, ssr = false,
    },
    high = {
        shadow_map_size = 2048, shadow_cascade_count = 3, shadow_max_distance = 60, shadow_filter = "pcf",
        shadow_pcf_quality = 3, shadow_max_vertices = 600000, anti_aliasing = "fxaa", ambient_occlusion = "ssao",
        ssao_intensity = 1.1, ssao_radius = 7, ssao_samples = 8,
        bloom = true, bloom_threshold = .75, bloom_intensity = .45, bloom_radius = 8,
        ssr = true, ssr_intensity = 1.0, ssr_max_distance = 10, ssr_max_steps = 40, ssr_temporal = true,
        ssr_max_roughness = .6,
    },
    ultra = {
        shadow_map_size = 4096, shadow_cascade_count = 3, shadow_max_distance = 80, shadow_filter = "pcss",
        shadow_pcf_quality = 3, shadow_max_vertices = 1200000, anti_aliasing = "fxaa", ambient_occlusion = "ssao",
        ssao_intensity = 1.2, ssao_radius = 8, ssao_samples = 12,
        bloom = true, bloom_threshold = .72, bloom_intensity = .5, bloom_radius = 10,
        ssr = true, ssr_intensity = 1.15, ssr_max_distance = 16, ssr_max_steps = 72, ssr_temporal = true,
        ssr_max_roughness = .72,
    },
}

-- Art styles are independent of quality: the same Rendering.set keys, but
-- for the look rather than the cost. Pass one as apply()'s overrides, alone
-- or merged with a game's own tuning:
--   Graphics.apply("high", Graphics.style("anime", { toon_rim = .5 }))
Graphics.STYLES = {
    -- Physically based shading, no ink lines.
    realistic = { toon_shading = 0, outline = false },
    -- Cel-shaded anime look: two flat light bands with soft edges, a cool
    -- tinted shadow side, rim light, and coloured ink outlines.
    anime = {
        toon_shading = 1, toon_bands = 2, toon_softness = .05, toon_rim = .45,
        toon_shadow_tint = { .80, .76, .96 },
        outline = true, outline_thickness = 1.7, outline_darkness = .7, outline_saturation = .4,
        outline_depth_threshold = .05, outline_normal_threshold = .4,
        outline_fade_start = 22, outline_fade_end = 55,
    },
}

-- A style's settings with `overrides` on top, as a new table.
function Graphics.style(name, overrides)
    local out = {}
    for key, value in pairs(assert(Graphics.STYLES[name], "unknown graphics style: " .. tostring(name))) do
        out[key] = value
    end
    for key, value in pairs(overrides or {}) do out[key] = value end
    return out
end

function Graphics.valid(name) return Graphics.PRESETS[name] ~= nil end

-- The preset after `name`, wrapping from the last back to the first.
function Graphics.next(name)
    for i, preset in ipairs(Graphics.ORDER) do
        if preset == name then return Graphics.ORDER[i % #Graphics.ORDER + 1] end
    end
    return Graphics.ORDER[1]
end

-- The preset's settings with `overrides` on top, as a new table.
function Graphics.settings(name, overrides)
    local out = {}
    for key, value in pairs(assert(Graphics.PRESETS[name], "unknown graphics preset: " .. tostring(name))) do
        out[key] = value
    end
    for key, value in pairs(overrides or {}) do out[key] = value end
    return out
end

-- Apply a preset through `rendering` (default: the engine's Rendering API).
-- Keys this renderer doesn't know are skipped; returns the list of them.
function Graphics.apply(name, overrides, rendering)
    rendering = rendering or Rendering
    local skipped = {}
    local settings = Graphics.settings(name, overrides)
    local keys = {}
    for key in pairs(settings) do keys[#keys + 1] = key end
    table.sort(keys)
    for _, key in ipairs(keys) do
        if not pcall(rendering.set, key, settings[key]) then skipped[#skipped + 1] = key end
    end
    return skipped
end

return Graphics
