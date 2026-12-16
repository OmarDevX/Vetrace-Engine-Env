-- Synthesize the original Last Lantern sound cues as 22.05 kHz mono WAV.
--   vetrace-tool run examples/last_lantern tools/generate_audio.lua [out_dir] [cue...]
--
-- Default out_dir: assets/audio. Every cue is procedural (no recordings), and
-- each run is deterministic: the noise comes from a fixed per-cue seed.
local RATE = 22050
local TAU = 2 * math.pi
local out_dir = Tool.args[1] or "assets/audio"
local only = {}
for i = 2, #Tool.args do only[Tool.args[i]] = true end

local function frames(seconds) return math.floor(seconds * RATE + .5) end
local function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end

-- Deterministic noise in [-1, 1) per cue (seeded from the cue's name).
local function noise_source(seed)
    if type(seed) == "string" then
        local hash = 2166136261
        for i = 1, #seed do hash = ((hash ~ seed:byte(i)) * 16777619) & 0xffffffff end
        seed = hash
    end
    math.randomseed(seed)
    return function() return math.random() * 2 - 1 end
end

-- Interface cues: layered chirps with an envelope, plus filtered noise texture.
-- Each layer: start, duration, starting Hz, ending Hz, amplitude, overtone.
local CUES = {
    dusk = { .86, { { 0, .58, 145, 132, .27, .23 }, { .14, .68, 98, 91, .25, .16 } }, .018 },
    emp_on = { .59, { { 0, .47, 420, 72, .40, .39 }, { .06, .39, 185, 80, .24, .3 } }, .12 },
    emp_off = { .42, { { 0, .34, 110, 295, .17, .20 }, { .11, .29, 275, 333, .24, .10 } }, .018 },
    strike = { .24, { { 0, .22, 125, 62, .4, .1 }, { .02, .13, 380, 190, .11, .25 } }, .17 },
    shield = { .50, { { 0, .29, 320, 485, .24, .42 }, { .075, .41, 510, 535, .23, .22 } }, .025 },
    dawn = { .84, { { 0, .54, 261, 261, .22, .1 }, { .17, .57, 329, 329, .22, .08 }, { .32, .49, 392, 395, .18, .08 } }, 0 },
    vote = { .20, { { 0, .105, 490, 410, .20, .24 }, { .065, .12, 390, 320, .18, .12 } }, .035 },
    step = { .14, { { 0, .12, 103, 59, .15, .1 } }, .11 },
}

local function chirps(name, length, layers, texture)
    local random = noise_source(name)
    local noise, out = 0.0, {}
    for i = 0, frames(length) - 1 do
        local t = i / RATE
        local value = 0.0
        for _, layer in ipairs(layers) do
            local start, duration, f0, f1, amplitude, over = table.unpack(layer)
            local x = t - start
            if x >= 0 and x < duration then
                local env = math.min(x / .011, 1) * (1 - x / duration) ^ 1.8
                local a = TAU * (f0 * x + (f1 - f0) * x * x / (duration * 2))
                value = value + amplitude * env * (math.sin(a) + over * math.sin(2.018 * a))
            end
        end
        noise = .58 * noise + .42 * random()
        value = value + texture * noise * math.min(1, t / .006) * math.max(0, 1 - t / length) ^ 4
        value = value * math.min(1, (length - t) / .012)
        out[i + 1] = clamp(value, -.95, .95)
    end
    return out
end

-- Gunshot: sharp noise crack, a falling low thump and a low-passed room tail.
local function gunshot()
    local random = noise_source(1408)
    local samples, lp, lp2, peak = {}, 0.0, 0.0, 0.0
    for i = 0, math.floor(RATE * 0.9) - 1 do
        local t = i / RATE
        local noise = random()
        local crack = noise * math.exp(-t * 90)
        local thump = math.sin(2 * math.pi * (95 - 40 * t) * t) * math.exp(-t * 18) * 0.9
        lp = lp + 0.18 * (noise - lp)
        lp2 = lp2 + 0.05 * (lp - lp2)
        local tail = lp2 * math.exp(-t * 5.5) * 5.0
        local attack = math.min(1.0, t / 0.0015)
        local v = clamp(attack * (crack * 0.85 + thump + tail) * 0.8, -1, 1)
        samples[i + 1] = v
        peak = math.max(peak, math.abs(v))
    end
    for i, v in ipairs(samples) do samples[i] = v / peak * 0.92 end
    return samples
end

-- Mirage breath: two bands of shaped air for an inhale and an exhale.
local function mirage_breath()
    local random = noise_source(872406)
    local function swell(t, start, duration)
        local x = (t - start) / duration
        return (x > 0 and x < 1) and math.sin(math.pi * x) ^ 1.45 or 0
    end
    local broad, body, rolloff, drift, out = 0.0, 0.0, 0.0, 0.0, {}
    for i = 0, frames(1.34) - 1 do
        local t = i / RATE
        local noise = random()
        broad = broad + .34 * (noise - broad)
        body = body + .13 * (broad - body)
        rolloff = rolloff + .022 * (body - rolloff)
        drift = drift + .008 * (noise - drift)
        local air, chest = broad - body, body - rolloff
        local inhale, exhale = swell(t, .025, .53), swell(t, .64, .66)
        local flutter = .87 + .09 * math.sin(2 * math.pi * (16 * t + 3 * t * t)) + .24 * drift
        out[i + 1] = flutter * (inhale * (.18 * air + .30 * chest) + exhale * (.10 * air + .42 * chest))
    end
    return out
end

local renders = { gunshot = gunshot, mirage_breath = mirage_breath }
for name, cue in pairs(CUES) do
    renders[name] = function() return chirps(name, cue[1], cue[2], cue[3]) end
end
local names = {}
for name in pairs(renders) do
    if next(only) == nil or only[name] then names[#names + 1] = name end
end
table.sort(names)
for _, name in ipairs(names) do
    Wav.write(out_dir .. "/" .. name .. ".wav", renders[name](), { rate = RATE })
end
print(#names .. " cues written to " .. out_dir)
