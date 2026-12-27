local NAMES = { "Whirl", "Bouncing cubes", "Star sheet" }

return {
    ready = function(booth) booth.wait = 1 end,
    use = function(booth) booth.wait = 0 end,

    update = function(booth, dt)
        for _, name in ipairs(NAMES) do
            local it = booth.find(name):get_component("vetrace.particles.emitter")
            if it.emitting ~= booth.near then it.emitting = booth.near end
        end
        booth.wait = booth.wait - dt
        if booth.near and booth.wait <= 0 then
            booth.find("Rocket"):get_component("vetrace.particles.emitter").emitting = true
            booth.wait = 4
        end
    end,
}
