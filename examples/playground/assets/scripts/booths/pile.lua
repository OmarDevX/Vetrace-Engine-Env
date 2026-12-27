local NAMES = { "Slippery", "Grippy", "Capsule" }
for i = 1, 15 do NAMES[#NAMES + 1] = "Box " .. i end
for i = 0, 3 do NAMES[#NAMES + 1] = "Ball " .. i end

local function drop(booth)
    booth.highest = {}
    for name, start in pairs(booth.starts) do
        local thing = booth.find(name)
        thing:set_translation(start[1], start[2], start[3])
        thing:set_rotation_euler_degrees(0, 0, start[4])
        Physics.set_velocity(thing, 0, 0, 0)
    end
end

return {
    ready = function(booth)
        booth.starts = {}
        for _, name in ipairs(NAMES) do
            local at = booth.at(name)
            booth.starts[name] = { at.x, at.y, at.z, (name == "Slippery" or name == "Grippy") and 24 or name == "Capsule" and 40 or 0 }
        end
        booth.highest, booth.low = {}, {}
    end,

    update = function(booth)
        for i = 0, 3 do
            local name = "Ball " .. i
            local y = booth.at(name).y
            if y < 0.6 then booth.low[name] = true end
            if booth.low[name] then booth.highest[name] = math.max(booth.highest[name] or 0, y) end
        end
    end,

    use = drop,

    checks = {
        ["a ball falls and lands on the floor"] = function(booth, time)
            local y = booth.at("Ball 0").y
            return time > 3 and y > 0.2 and y < 0.6, ("it is at %.2f"):format(y)
        end,
        ["bouncy balls bounce higher"] = function(booth, time)
            local dull, bouncy = booth.highest["Ball 0"] or 0, booth.highest["Ball 3"] or 0
            return time > 3 and bouncy > dull + 0.3, ("%.2f and %.2f"):format(dull, bouncy)
        end,
        ["boxes stay stacked"] = function(booth, time)
            local y = booth.at("Box 15").y
            return time > 6 and y > 3, ("the top one is at %.2f"):format(y)
        end,
        ["only the slippery box slides down"] = function(booth, time)
            return time > 4 and booth.at("Slippery").x < 1.5 and booth.at("Grippy").x > 2.5,
                ("they are at %.2f and %.2f"):format(booth.at("Slippery").x, booth.at("Grippy").x)
        end,
    },
}
