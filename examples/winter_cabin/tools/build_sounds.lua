-- Makes all sounds:
--   vetrace-tool run examples/winter_cabin tools/build_sounds.lua
local pi = math.pi
local RATE = 22050
math.randomseed(24, 12)

local function save(name, samples, loudest)
    local most = 0
    for _, sample in ipairs(samples) do most = math.max(most, math.abs(sample)) end
    for i, sample in ipairs(samples) do samples[i] = sample / most * loudest end
    Wav.write("assets/audio/" .. name .. ".wav", samples, { rate = RATE })
end

-- Noise in a band around `frequency`, which may change over time, as may its strength.
local function hiss(seconds, frequency, wide, strength)
    local out, low, band = {}, 0, 0
    for i = 1, math.floor(seconds * RATE) do
        local t = i / RATE
        local f = 2 * math.sin(pi * math.min(type(frequency) == "number" and frequency or frequency(t), RATE / 6) / RATE)
        low = low + f * band
        local high = (math.random() * 2 - 1) - low - wide * band
        band = band + f * high
        out[i] = band * strength(t)
    end
    return out
end

local function mix(into, from, at, volume)
    local first = math.floor(at * RATE)
    for i, sample in ipairs(from) do into[first + i] = (into[first + i] or 0) + sample * (volume or 1) end
    return into
end

local function silence(seconds)
    local out = {}
    for i = 1, math.floor(seconds * RATE) do out[i] = 0 end
    return out
end

-- Its end runs into its start, so that it can repeat.
local function loop(samples, blend)
    local over = math.floor(blend * RATE)
    local length = #samples - over
    local out = {}
    for i = 1, length do
        local t = i <= over and i / over or 1
        out[i] = i <= over and samples[i] * math.sqrt(t) + samples[length + i] * math.sqrt(1 - t) or samples[i]
    end
    return out
end

-- Snow under a shoe: many small grains that break, first under the heel and then the sole.
for number = 1, 4 do
    local out = silence(0.42)
    for _ = 1, 130 do
        local at = math.random() ^ 1.4 * 0.3
        local push = math.exp(-((at - 0.05) / 0.045) ^ 2) + 0.75 * math.exp(-((at - 0.19) / 0.06) ^ 2)
        local pitch = 1100 + 2600 * math.random()
        mix(out, hiss(0.012 + 0.02 * math.random(), pitch, 0.5, function(t) return math.exp(-t * 190) end), at, push * (0.4 + math.random()))
    end
    mix(out, hiss(0.34, 520 + number * 40, 0.9, function(t) return math.sin(math.min(t / 0.34, 1) * pi) ^ 2 end), 0, 0.5)
    save("step_snow_" .. number, out, 0.7)
end

for number = 1, 2 do
    local out = {}
    for i = 1, math.floor(0.25 * RATE) do
        local t = i / RATE
        out[i] = math.sin(2 * pi * (105 + number * 14) * t) * math.exp(-t * 32) + 0.4 * math.sin(2 * pi * (236 + number * 31) * t) * math.exp(-t * 48)
    end
    mix(out, hiss(0.05, 1500, 0.8, function(t) return math.exp(-t * 90) end), 0, 0.5)
    save("step_wood_" .. number, out, 0.7)
end

save("step_water", hiss(0.45, function(t) return 500 + 1400 * math.exp(-t * 9) end, 0.5, function(t) return math.min(t * 60, 1) * math.exp(-t * 9) end), 0.6)
save("throw", hiss(0.26, function(t) return 500 + 3800 * t end, 0.6, function(t) return math.sin(math.min(t / 0.26, 1) * pi) ^ 2 end), 0.5)
do
    local out = hiss(0.3, function(t) return 350 + 1500 * math.exp(-t * 30) end, 0.8, function(t) return math.exp(-t * 26) end)
    for _ = 1, 40 do mix(out, hiss(0.015, 2000 + 2000 * math.random(), 0.5, function(t) return math.exp(-t * 200) end), 0.02 + 0.2 * math.random() ^ 2, 0.3) end
    save("splat", out, 0.8)
end

-- A hinge that sticks and slips.
do
    local out, phase = {}, 0
    for i = 1, math.floor(0.9 * RATE) do
        local t = i / RATE
        phase = phase + (30 + 38 * math.sin(t * 3.2) + 6 * math.sin(t * 41)) / RATE
        local tick = math.exp(-(phase % 1) * 16)
        out[i] = tick * (math.sin(2 * pi * 610 * t) + 0.6 * math.sin(2 * pi * 1130 * t)) * math.sin(t / 0.9 * pi) ^ 1.5
    end
    save("door", out, 0.35)
end

-- Fire: a low rumble and wood that cracks.
do
    local out = hiss(8.6, 190, 1.2, function(t) return 0.7 + 0.3 * math.sin(t * 5.1) * math.sin(t * 3.3) end)
    for _ = 1, 95 do
        local loud = math.random() ^ 3
        mix(out, hiss(0.03, 900 + 3200 * math.random(), 0.4, function(t) return math.exp(-t * 170) end), math.random() * 8.4, 0.35 + 3 * loud)
    end
    save("fire", loop(out, 0.5), 0.7)
end

-- The river: bubbles over a quiet rush.
do
    local out = hiss(8.6, 900, 1.3, function(t) return 0.32 + 0.06 * math.sin(t * 2.2) end)
    for _ = 1, 420 do
        local low, long = 280 + 900 * math.random() ^ 1.5, 0.03 + 0.07 * math.random()
        local bubble = {}
        for i = 1, math.floor(long * RATE) do
            local t = i / RATE
            bubble[i] = math.sin(2 * pi * low * (1 + 1.6 * t / long * 0.4) * t) * math.sin(t / long * pi)
        end
        mix(out, bubble, math.random() * 8.4, 0.1 + 0.16 * math.random())
    end
    save("river", loop(out, 0.5), 0.6)
end

-- Wind in the trees.
save("wind", loop(hiss(13.5, function(t) return 330 + 150 * math.sin(t * 0.48) + 90 * math.sin(t * 1.24 + 1) end, 0.55,
    function(t) return 0.5 + 0.28 * math.sin(t * 0.48 - 0.4) + 0.14 * math.sin(t * 0.97 + 2) end), 1.4), 0.5)

-- A music box with "Jingle Bells" (J. L. Pierpont, 1857).
do
    local BEAT = 0.34
    -- Half steps above C, and beats.
    local tune = {
        { 4, 1 }, { 4, 1 }, { 4, 2 }, { 4, 1 }, { 4, 1 }, { 4, 2 }, { 4, 1 }, { 7, 1 }, { 0, 1.5 }, { 2, 0.5 }, { 4, 4 },
        { 5, 1 }, { 5, 1 }, { 5, 1.5 }, { 5, 0.5 }, { 5, 1 }, { 4, 1 }, { 4, 1 }, { 4, 0.5 }, { 4, 0.5 }, { 4, 1 }, { 2, 1 }, { 2, 1 }, { 4, 1 }, { 2, 2 }, { 7, 2 },
        { 4, 1 }, { 4, 1 }, { 4, 2 }, { 4, 1 }, { 4, 1 }, { 4, 2 }, { 4, 1 }, { 7, 1 }, { 0, 1.5 }, { 2, 0.5 }, { 4, 4 },
        { 5, 1 }, { 5, 1 }, { 5, 1.5 }, { 5, 0.5 }, { 5, 1 }, { 4, 1 }, { 4, 1 }, { 4, 0.5 }, { 4, 0.5 }, { 7, 1 }, { 7, 1 }, { 5, 1 }, { 2, 1 }, { 0, 4 },
    }
    local bass = { 0, 0, 0, 0, 5, 0, 2, 7, 0, 0, 0, 0, 5, 0, 7, 0 }
    local tine = function(half_steps, seconds)
        local out, f = {}, 1046.5 * 2 ^ (half_steps / 12)
        for i = 1, math.floor(seconds * RATE) do
            local t = i / RATE
            out[i] = (math.sin(2 * pi * f * t) + 0.35 * math.sin(2 * pi * f * 2.76 * t) * math.exp(-9 * t) + 0.12 * math.sin(2 * pi * f * 5.4 * t) * math.exp(-22 * t)) * math.exp(-3.4 * t) * math.min(t * 900, 1)
        end
        return out
    end
    local out = silence(66 * BEAT)
    local at = 0
    for _, note in ipairs(tune) do
        mix(out, tine(note[1], 1.6), at * BEAT + 0.008 * math.random(), 0.9 + 0.2 * math.random())
        at = at + note[2]
    end
    for bar, root in ipairs(bass) do
        for i, step in ipairs({ 0, 7, 4, 7 }) do mix(out, tine(root + step - 24, 1.2), (bar - 1) * 4 * BEAT + (i - 1) * BEAT, 0.28) end
    end
    -- A few seconds of quiet before it starts again.
    for _ = 1, math.floor(4 * RATE) do out[#out + 1] = 0 end
    save("music_box", out, 0.5)
end
