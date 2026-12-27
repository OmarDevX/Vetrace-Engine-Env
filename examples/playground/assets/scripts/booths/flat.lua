local BACK = { "2D back", "2D floor", "2D left", "2D right", "2D slope" }
local FALLING = {}
for i = 1, 8 do FALLING[#FALLING + 1] = "2D crate " .. i end
for i = 1, 3 do FALLING[#FALLING + 1] = "2D ball " .. i end

local function put(booth, i, x, y)
    local thing = Scene.find_by_name(FALLING[i])
    thing:set_translation(x, y, 0)
    local velocity = thing:get_component("vetrace.physics.velocity_2d")
    if velocity then velocity.linear.x, velocity.linear.y, velocity.angular = 0, 0, 0 end
end

return {
    ready = function(booth) booth.next = 1 end,

    use = function(booth)
        put(booth, booth.next, -0.5 + booth.next * 0.35, 1.4)
        booth.next = booth.next % #FALLING + 1
    end,

    update = function(booth)
        local here = booth.here and not booth.game.menu and not booth.game.hidden
        if booth.shown == here then return end
        booth.shown = here
        for _, names in ipairs({ BACK, FALLING }) do
            for _, name in ipairs(names) do Scene.find_by_name(name):get_component("vetrace.render.canvas_item_2d").visible = here end
        end
    end,

    checks = {
        ["2D crates land in their box"] = function(_, time)
            local at = Scene.find_by_name("2D crate 1"):get_component("vetrace.core.transform").translation
            return time > 3 and at.y > -2.9 and at.y < 0.6 and at.x > -1.2 and at.x < 4, ("one is at %.2f, %.2f"):format(at.x, at.y)
        end,
    },
}
