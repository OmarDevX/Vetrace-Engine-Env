-- What the number keys and the menu change.
local Graphics = Modules.require("vetrace/graphics.lua")
local Settings = {}

-- The sun's direction and strength.
local TIMES = {
    { "Noon", { -0.45, -0.75, -0.5 }, 4 },
    { "Evening", { -0.85, -0.16, -0.5 }, 4 },
    { "Night", { -0.3, 0.5, -0.4 }, 4 },
    { "Morning", { 0.8, -0.3, -0.55 }, 4 },
}

local function get(key)
    local ok, value = pcall(Rendering.get, key)
    if ok then return value end
end

local function set(key, value) return (pcall(Rendering.set, key, value)) end

local function switch(key, label, title)
    return { key = key, title = title, value = function() return get(label) and "on" or "off" end, change = function() set(label, not get(label)) end }
end

local function choice(key, label, title, values)
    return {
        key = key, title = title, value = function() return tostring(get(label)) end,
        change = function()
            local now = get(label)
            for i, value in ipairs(values) do
                if value == now then return set(label, values[i % #values + 1]) end
            end
            set(label, values[1])
        end,
    }
end

local function toon(on)
    for key, value in pairs(Graphics.STYLES[on and "anime" or "realistic"]) do set(key, value) end
end

local time, preset = 1, "high"

Settings.list = {
    choice("Digit1", "ray_tracing", "Ray tracing", { "off", "denoised", "dlss" }),
    choice("Digit2", "dlss_quality", "DLSS quality", { "quality", "balanced", "performance" }),
    switch("Digit3", "caustics", "Caustics"),
    switch("Digit4", "light_cache", "Remember light"),
    switch("Digit5", "bloom", "Bloom"),
    choice("Digit6", "ambient_occlusion", "Dark corners", { "off", "ssao" }),
    switch("Digit7", "ssr", "Screen reflections"),
    { key = "Digit8", title = "Cartoon look", value = function() return (get("toon_shading") or 0) > 0 and "on" or "off" end,
        change = function() toon((get("toon_shading") or 0) == 0) end },
    choice("Digit9", "tone_mapper", "Colors", { "aces", "neutral", "reinhard", "off" }),
    { key = "Digit0", title = "Quality", value = function() return Graphics.LABELS[preset] end,
        change = function() preset = Graphics.next(preset); Graphics.apply(preset, { shadow_max_distance = 60 }) end },
    { key = "N", title = "Time of day", value = function() return TIMES[time][1] end,
        change = function() time = time % #TIMES + 1; Settings.sun(TIMES[time]) end },
}

Settings.toon, Settings.get, Settings.set = toon, get, set

function Settings.sun(to)
    local light = Scene.find_by_name("Sun and sky"):get_component("vetrace.render.directional_light")
    light.direction.x, light.direction.y, light.direction.z = to[2][1], to[2][2], to[2][3]
    light.intensity = to[3]
end

-- The normal renderer lights halls as if they had no roof, so its sky goes out there.
function Settings.in_the_dark(dark)
    local sky = Scene.find_by_name("Sun and sky"):get_component("vetrace.atmosphere")
    local want = dark and get("ray_tracing") == "off" and 0.06 or 1
    if math.abs(sky.sky_brightness - want) > 0.01 then sky.sky_brightness = want end
    -- Eyes that got used to the dark see more.
    local exposure = (dark or time == 3) and 3.5 or 1.1
    if Settings.exposure ~= exposure then
        Settings.exposure = exposure
        set("max_exposure", exposure)
    end
end

function Settings.start() Graphics.apply(preset, { shadow_max_distance = 60, bloom = true, bloom_threshold = 1, bloom_intensity = 0.25, bloom_radius = 4 }) end

return Settings
