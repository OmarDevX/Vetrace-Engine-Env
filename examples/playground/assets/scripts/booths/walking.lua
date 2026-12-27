-- Up the stairs, along the balcony, down the ramp and back.
local PATH = { { -4, 2.6 }, { -4, -1.8 }, { 4, -1.8 }, { 4, 3.4 }, { -4, 3.4 } }

return {
    ready = function(booth) booth.goal, booth.stuck, booth.rounds, booth.highest = 1, 0, 0, 0 end,

    update = function(booth, dt)
        booth.at("Moving platform").x = -1 + math.sin(booth.time * 0.8) * 1.4

        local at = booth.at("Robot")
        booth.highest = math.max(booth.highest, at.y)
        local goal = PATH[booth.goal]
        local dx, dz = goal[1] - at.x, goal[2] - at.z
        local away = math.sqrt(dx * dx + dz * dz)
        booth.stuck = booth.stuck + dt
        if away < 0.25 then
            booth.goal, booth.stuck = booth.goal % #PATH + 1, 0
            if booth.goal == 1 then booth.rounds = booth.rounds + 1 end
        elseif booth.stuck > 12 or at.y < -2 then
            booth.find("Robot"):set_translation(-4, 0.7, 2.6)
            booth.goal, booth.stuck = 1, 0
        end
        local body = booth.find("Robot"):get_component("vetrace.physics.character_body_3d")
        body.desired_velocity.x, body.desired_velocity.z = dx / math.max(away, 0.1) * 2, dz / math.max(away, 0.1) * 2
        local name = booth.at("Robot name")
        name.x, name.y, name.z = at.x, at.y + 0.8, at.z
        booth.say("Robot name", booth.rounds == 0 and "Robot" or ("Robot, round %d"):format(booth.rounds + 1))
    end,

    checks = {
        ["the robot climbs the stairs"] = function(booth) return booth.highest > 1.7, ("it got to %.2f"):format(booth.highest) end,
        ["the robot gets around"] = function(booth) return booth.rounds > 0, ("it is on its way to %d"):format(booth.goal) end,
    },
}
