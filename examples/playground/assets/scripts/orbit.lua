-- Moves its thing around where it started. Also shows what a script can do with
-- properties and events.
return {
    properties = {
        radius = { type = "number", default = 1.0 },
        speed = { type = "number", default = 1.0 },
    },

    ready = function(self)
        local at = self.components.Transform.translation
        self.home = { at.x, at.y, at.z }
        self.angle, self.jump = 0, 0
        self.entity:add_tag("orbiting")
    end,

    update = function(self, dt)
        self.angle = self.angle + self.speed * dt
        self.jump = math.max(0, self.jump - dt * 1.6)
        local at = self.components.Transform.translation
        at.x = self.home[1] + math.sin(self.angle) * self.radius
        at.y = self.home[2] + math.sin(self.jump * math.pi) * 0.6
        at.z = self.home[3] + (math.cos(self.angle) - 1) * self.radius * 0.5
    end,

    on_event = function(self, name)
        if name == "playground.jump" then
            self.jump = 1
            self.entity:add_tag("heard_event")
        end
    end,
}
