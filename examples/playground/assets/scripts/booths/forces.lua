return {
    ready = function(booth)
        booth.flights, booth.rest, booth.flipped = 0, 0, 0
        booth.normal = { Physics.gravity() }
        for i = 1, 5 do
            booth.find("Link " .. i):add_component("vetrace.physics.ball_joint", { anchor = { 0, 0.18, 0 }, target = i > 1 and booth.find("Link " .. i - 1) or nil })
        end
        booth.nudge = 0.5
    end,

    use = function(booth) booth.flipped = 2 end,

    update = function(booth, dt)
        -- The pad pushes up whatever lies on it.
        local ball = booth.at("Launched ball")
        booth.top = math.max(booth.top or 0, ball.y)
        booth.rest = ball.y < 0.6 and booth.rest + dt or 0
        if booth.rest > 0.7 then
            Physics.apply_impulse(booth.find("Launched ball"), 0, 7, 0)
            booth.flights, booth.rest = booth.flights + 1, 0
        end
        if math.abs(ball.x + 3.6) > 1.2 or math.abs(ball.z + 1.5) > 1.2 then
            booth.find("Launched ball"):set_translation(-3.6, 1, -1.5)
            Physics.set_velocity(booth.find("Launched ball"), 0, 0, 0)
        end

        booth.at("Pusher").x = -1.4 + 0.9 * (1 - math.cos(booth.time * 1.2))

        -- The laser turns, and is as long as its ray gets.
        local angle = booth.time * 0.8
        local dx, dz = math.sin(angle), math.cos(angle)
        local x, y, z = booth.world(3.6, 1.2, -1)
        local hit = Physics.raycast(x + dx * 0.25, y, z + dz * 0.25, dx, 0, dz, 5)
        local distance = (hit and hit.distance or 5) + 0.25
        if hit and hit.entity then booth.seen = hit.entity:get_name() end
        booth.shortest = math.min(booth.shortest or 9, distance)
        local beam = booth.find("Laser beam")
        beam:set_translation(3.6 + dx * distance / 2, 1.2, -1 + dz * distance / 2)
        beam:set_rotation_euler_degrees(0, math.deg(angle), 0)
        beam:set_scale(1, 1, distance)
        booth.find("Laser dot"):set_translation(3.6 + dx * distance, 1.2, -1 + dz * distance)
        booth.say("Laser text", ("%.1f m"):format(distance))

        -- Friction and air would stop them after a while.
        booth.nudge = booth.nudge - dt
        if booth.nudge <= 0 then
            booth.nudge = 7
            Physics.apply_impulse(booth.find("Pendulum"), 0.6, 0, 2.6)
            Physics.apply_impulse(booth.find("Link 5"), 2.5, 0, 1)
            Physics.apply_impulse(booth.find("Door"), 0, 0, booth.at("Door").z > 2.2 and -2.5 or 2.5)
        end
        booth.swing = math.max(booth.swing or 0, math.abs(booth.at("Pendulum").z - 2.2))
        booth.opened = math.max(booth.opened or 0, math.abs(booth.at("Door").z - 2.2))

        if booth.flipped > 0 then
            booth.flipped = booth.flipped - dt
            Physics.set_gravity(0, 5, 0)
            if booth.flipped <= 0 then Physics.set_gravity(table.unpack(booth.normal)) end
        end
        booth.say("Gravity text", ("Gravity %.1f"):format(select(2, Physics.gravity())))
    end,

    checks = {
        ["the pad launches the ball"] = function(booth) return booth.flights > 0 and booth.top > 2, ("it reached %.2f"):format(booth.top or 0) end,
        ["the pusher moves boxes"] = function(booth) return booth.at("Pushed 1").x > 0.5, ("one is at %.2f"):format(booth.at("Pushed 1").x) end,
        ["the door opens and stays on its hinge"] = function(booth)
            local at = booth.at("Door")
            local away = math.sqrt((at.x + 4.52) ^ 2 + (at.z - 2.2) ^ 2)
            return booth.opened > 0.2 and math.abs(away - 0.6) < 0.05 and math.abs(at.y - 1) < 0.1, ("it is %.2f from it"):format(away)
        end,
        ["the pendulum swings"] = function(booth) return booth.swing > 0.3 and booth.at("Pendulum").y < 2.6, ("by %.2f"):format(booth.swing) end,
        ["the chain holds"] = function(booth, time) return time > 4 and booth.at("Link 5").y > 0.6, ("its end is at %.2f"):format(booth.at("Link 5").y) end,
        ["rays hit things"] = function(booth) return booth.shortest ~= nil and booth.shortest < 3 and booth.seen ~= nil, ("%.2f"):format(booth.shortest or -1) end,
    },
}
