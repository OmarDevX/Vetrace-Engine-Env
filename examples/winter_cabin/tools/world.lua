-- Where things are, for the tools that make the models and the scene. Meters, with the
-- cabin in the middle and its door towards +z.
local Files = Modules.require("vetrace/tools/files.lua")
local waves = Files.waves

local World = {
    SIZE = 176,
    WATER = -0.5,
    SNOW = 0.26,
    BRIDGE = { x = 1.6, width = 1.9, length = 6.4 },
    START = { 2.2, 22.5 },
}

function World.smooth(from, to, x)
    local t = math.max(0, math.min((x - from) / (to - from), 1))
    return t * t * (3 - 2 * t)
end
local smooth = World.smooth

-- The z of the river's middle.
function World.river(x) return 13.2 + 2.4 * math.sin(x * 0.052 + 0.2) + 0.9 * math.sin(x * 0.13 + 2.4) end

function World.river_width(x) return 1.75 + 0.35 * math.sin(x * 0.21) + 0.2 * math.sin(x * 0.47 + 1) end

-- How far the middle of the river is, about.
local function to_river(x, z)
    local slope = (World.river(x + 0.5) - World.river(x - 0.5))
    return math.abs(z - World.river(x)) / math.sqrt(1 + slope * slope)
end
World.to_river = to_river

-- The way from the start over the bridge to the door.
function World.path(z) return World.BRIDGE.x * smooth(4.5, 9.5, z) + 0.6 * smooth(17, 23, z) end

-- The height of the ground, without snow.
function World.height(x, z)
    local far = math.sqrt(x * x + (z - 3) ^ 2)
    local river = to_river(x, z)
    local hills = smooth(24, 80, far) * (6 + 9 * waves(x / 31, z / 31, 1) + 3 * waves(x / 12, z / 12, 2))
    -- The river has a valley through them.
    hills = hills * smooth(3, 34, river)
    local bumps = (waves(x / 9, z / 9, 3) - 0.25) * 1.1 + (waves(x / 3.5, z / 3.5, 4) - 0.5) * 0.28
    local house = math.max(math.abs(x) - 5, math.abs(z - 1) - 5.5)
    local path = z > 4 and z < 26 and math.abs(x - World.path(z)) or 9
    local height = hills + bumps * smooth(0, 6, house) * smooth(0.6, 3.5, path)
    -- Its banks are at about 0 and its bed below that.
    local width = World.river_width(x)
    height = height * smooth(width, width + 5, river)
    local bed = -1.05 + 0.22 * waves(x / 1.1, z / 1.1, 5)
    return bed + (height - bed) * smooth(width * 0.62, width + 1.0, river)
end

-- Places for trees and rocks: a list of { x, z, size, turn }, where `free(x, z)` gives how
-- likely one is there. They are at least `gap` apart.
function World.scatter(seed, gap, reach, free)
    local places, grid = {}, {}
    local cells = math.floor(reach / gap)
    for j = -cells, cells do
        for i = -cells, cells do
            local random = function(what) return Files.noise(i * 3.1 + what * 17.7, j * 5.3 + what * 7.1, seed) end
            local x, z = (i + random(1) * 0.9 - 0.45) * gap * 1.12, (j + random(2) * 0.9 - 0.45) * gap * 1.12
            if random(3) < free(x, z) then
                local alone = true
                for a = i - 1, i do
                    for b = j - 1, j + 1 do
                        local other = grid[a .. " " .. b]
                        if other and (other[1] - x) ^ 2 + (other[2] - z) ^ 2 < gap * gap * 0.6 then alone = false end
                    end
                end
                if alone then
                    local place = { x, z, random(4), random(5) * 2 * math.pi }
                    grid[i .. " " .. j] = place
                    places[#places + 1] = place
                end
            end
        end
    end
    return places
end

return World
