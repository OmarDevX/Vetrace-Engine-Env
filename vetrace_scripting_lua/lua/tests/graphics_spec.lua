local Graphics = Modules.require("vetrace/graphics.lua")

-- A fake Rendering API that records what it was given and refuses one key.
local seen = {}
local fake = { set = function(key, value)
    if key == "shadow_pcf_quality" then error("unknown render setting") end
    seen[key] = value
end }

assert(Graphics.next("low") == "medium" and Graphics.next("ultra") == "low" and Graphics.next("nope") == "low")
assert(Graphics.valid("high") and not Graphics.valid("extreme"))
for _, name in ipairs(Graphics.ORDER) do
    assert(Graphics.PRESETS[name] and Graphics.LABELS[name], name)
end

local skipped = Graphics.apply("high", { bloom_threshold = .6 }, fake)
assert(#skipped == 1 and skipped[1] == "shadow_pcf_quality", "unknown keys are skipped, not fatal")
assert(seen.ambient_occlusion == "ssao" and seen.bloom == true and seen.bloom_threshold == .6)
assert(seen.ssr == true and seen.ssr_max_roughness == .6, "high reflects polished materials")
assert(Graphics.PRESETS.ultra.ssr_max_roughness > Graphics.PRESETS.high.ssr_max_roughness)
assert(Graphics.PRESETS.ultra.ssr_max_steps > Graphics.PRESETS.high.ssr_max_steps)
assert(Graphics.PRESETS.high.bloom_threshold == .75, "overrides don't change the preset")

Graphics.apply("low", nil, fake)
assert(seen.bloom == false and seen.anti_aliasing == "off" and seen.shadow_cascade_count == 1 and seen.ssr == false)
assert(Graphics.PRESETS.medium.ssr == false)
for i = 2, #Graphics.ORDER do
    local lower, higher = Graphics.PRESETS[Graphics.ORDER[i - 1]], Graphics.PRESETS[Graphics.ORDER[i]]
    assert(higher.shadow_max_vertices > lower.shadow_max_vertices, "longer shadow ranges get a bigger caster budget")
end
assert(not pcall(Graphics.settings, "extreme"))
local anime = Graphics.style("anime", { toon_rim = .9 })
assert(anime.toon_shading == 1 and anime.outline == true and anime.toon_rim == .9)
assert(Graphics.STYLES.anime.toon_rim == .45, "style overrides don't change the style")
assert(Graphics.style("realistic").toon_shading == 0 and not pcall(Graphics.style, "noir"))
seen = {}
Graphics.apply("medium", Graphics.style("anime"), fake)
assert(seen.toon_shading == 1 and seen.outline == true and seen.bloom == true, "a style layers over a preset")
print("graphics ok")
