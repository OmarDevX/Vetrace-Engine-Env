local NAMES = { "fire", "smoke", "sparks", "magic", "rain", "snow", "confetti" }

local function emitter(booth, name) return booth.find(name):get_component("vetrace.particles.emitter") end

return {
    ready = function(booth) booth.wait = 1 end,
    use = function(booth) booth.wait = 0 end,

    update = function(booth, dt)
        -- Nobody sees them from far away.
        for _, name in ipairs(NAMES) do
            local it = emitter(booth, name)
            if it.emitting ~= booth.near then it.emitting = booth.near end
        end
        booth.wait = booth.wait - dt
        if booth.near and booth.wait <= 0 then
            emitter(booth, "explosion").emitting = true
            booth.wait = 5
        end
    end,

    checks = {
        ["every effect is there"] = function(booth)
            for _, name in ipairs(NAMES) do if not emitter(booth, name) then return false, name end end
            return true
        end,
    },
}
