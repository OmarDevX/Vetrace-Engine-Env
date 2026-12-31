-- A walk in the snow: footprints, snowballs, and keys that change how it looks.
local Widgets = Modules.require("vetrace/ui/widgets.lua")
local VMath = Modules.require("vetrace/math.lua")

local Game = {}
local set, sin, cos = Rendering.set, math.sin, math.cos

local EYES = 0.85         -- Above the middle of the player, who is 1.7 meters high
local FEET = -0.85
local THROW, SNOWBALLS = 13, 24
local FLOW, PICTURE = 0.4, 4 -- Speed of the river, and how long its picture is

local function part(name, kind) return Scene.find_by_name(name):get_component(kind) end
local function sound(name, volume) Audio.play("assets/audio/" .. name .. ".wav", volume) end
local function sound_at(name, x, y, z, volume) Audio.play_3d("assets/audio/" .. name .. ".wav", x, y, z, volume) end

-- ---- What the number keys change --------------------------------------------

local function trace(mode) return function() set("ray_tracing", mode) end end

local function sky(direction, brightness)
    return function()
        local sun = part("Sun", "vetrace.render.directional_light")
        sun.direction.x, sun.direction.y, sun.direction.z = direction[1], direction[2], direction[3]
        sun.intensity = brightness
    end
end

local function snowfall(rate, speed, wind)
    return function()
        local snow = part("Snowfall", "vetrace.particles.emitter")
        snow.emitting = rate > 0
        if rate > 0 then
            snow.rate, snow.min_speed, snow.max_speed = rate, speed, speed * 1.6
            snow.direction.x, snow.direction.z = wind, wind * 0.6
        end
    end
end

local function mist(density)
    return function()
        local fog = part("Mist", "vetrace.render.volumetric_fog")
        fog.enabled = density > 0
        if density > 0 then fog.density = density end
    end
end

local function lens(width)
    return function()
        set("depth_of_field", width > 0)
        set("lens_width", width)
    end
end

local function shutter(time)
    return function()
        set("motion_blur", time > 0)
        set("shutter_time", time)
    end
end

-- A number key takes the next choice. The first one is there at the start.
local SETTINGS = {
    { title = "Ray tracing", { "off", trace("off") }, { "denoised", trace("denoised") }, { "DLSS", trace("dlss") } },
    { title = "Time", { "evening", sky({ 0.75, 0.078, 0.5 }, 4) }, { "night", sky({ 0.75, 0.5, 0.5 }, 4) }, { "morning", sky({ -0.8, -0.2, -0.45 }, 4) }, { "day", sky({ 0.6, -0.55, -0.35 }, 4) } },
    { title = "Snowfall", { "light", snowfall(420, 0.7, 0.15) }, { "heavy", snowfall(1500, 1.3, 0.6) }, { "none", snowfall(0) } },
    { title = "Mist", { "off", mist(0) }, { "thin", mist(0.012) }, { "thick", mist(0.05) } },
    { title = "Depth of field", { "off", lens(0) }, { "like a camera", lens(0.03) }, { "strong", lens(0.1) } },
    { title = "Motion blur", { "off", shutter(0) }, { "like film", shutter(1 / 48) } },
}
local TRACING, LENS = 1, 5

local function choose(setting, number)
    setting.now = number
    setting[number][2]()
end

-- ---- Start -----------------------------------------------------------------

function Game:ready()
    self.player = Scene.find_by_name("Player")
    self.body = self.player:get_component("vetrace.physics.character_body_3d")
    self.at = self.player:get_component("vetrace.core.transform").translation
    self.turn, self.tilt, self.walked, self.left, self.bob = 0.09, 0, 0, false, 0
    self.time, self.fps, self.focus, self.flowed, self.hidden = 0, 60, 6, 0, false
    self.balls, self.splash = {}, 0
    self.door = { thing = Scene.find_by_name("Door"), open = 1, now = 1 }
    self.rollers = {}
    for i = 1, 3 do
        local ball = Scene.find_by_name("Big snowball " .. i)
        self.rollers[i] = { ball = ball, at = ball:get_component("vetrace.core.transform").translation, size = 1 }
        -- Speeds are only known of what has had one.
        Physics.set_velocity(ball, 0, 0, 0)
    end
    self.card, self.lines = Widgets.find("Hud card", { alpha = 0.5 }), {}
    for i = 1, #SETTINGS + 2 do self.lines[i] = Widgets.find("Hud line " .. i) end
    self.keys = Widgets.find("Hud keys")
    for _, setting in ipairs(SETTINGS) do choose(setting, 1) end
end

-- Whoever lives here has been outside, and so has a rabbit.
local function old_tracks()
    local side = 0.1
    for z = 11.0, 6.5, -0.66 do
        side = -side
        Snow.press({ side + 1.6 * VMath.smoothstep(VMath.clamp((z - 4.5) / 5, 0, 1)), 0, z }, { width = 0.12, length = 0.3, yaw = 0.1, depth = 0.7 })
    end
    local x, z, turn = -15, 5.5, 1.4
    for i = 1, 26 do
        turn = turn + 0.14 * sin(i * 0.7)
        local ahead_x, ahead_z = sin(turn), cos(turn)
        for k = -1, 1, 2 do
            Snow.press({ x + ahead_x * (0.2 + 0.02 * k) + ahead_z * k * 0.055, 0, z + ahead_z * (0.2 + 0.02 * k) - ahead_x * k * 0.055 }, { width = 0.04, length = 0.13, yaw = turn, depth = 0.45 })
            Snow.press({ x + ahead_x * k * 0.06, 0, z + ahead_z * k * 0.06 }, { width = 0.045, length = 0.055, yaw = turn, depth = 0.4 })
        end
        x, z = x + ahead_x * 0.62, z + ahead_z * 0.62
    end
end

-- ---- Walking ----------------------------------------------------------------

-- How much snow the feet are in, and how high it reaches. None on boards and in the water.
function Game:snow_at_feet()
    local height, depth = Snow.surface({ self.at.x, 0, self.at.z })
    if height and depth > 0.03 and self.at.y + FEET < height - depth + 0.12 then return depth, height end
    return 0
end

function Game:step(running)
    self.left = not self.left
    local side = self.left and -0.1 or 0.1
    -- Feet point where one walks, and a bit outwards.
    local x, z = self.at.x + cos(self.way) * side, self.at.z - sin(self.way) * side
    local depth, height = self:snow_at_feet()
    if depth > 0 then
        local yaw = self.way - side * 1.2
        local press = 0.8 + 0.1 * math.random()
        Snow.press({ x - sin(yaw) * 0.07, 0, z - cos(yaw) * 0.07 }, { width = 0.115, length = 0.19, yaw = yaw, depth = press })
        Snow.press({ x + sin(yaw) * 0.09, 0, z + cos(yaw) * 0.09 }, { width = 0.09, length = 0.12, yaw = yaw, depth = press + 0.05 })
        self:puff(x, height, z, running and 24 or 9)
        sound("step_snow_" .. math.random(4), (running and 0.5 or 0.35) * (0.9 + 0.2 * math.random()))
    elseif self.at.y + FEET < -0.55 then sound("step_water", 0.4)
    else sound("step_wood_" .. math.random(2), 0.4) end
end

-- Snow that flies up. There are a few emitters, so that puffs can overlap.
function Game:puff(x, y, z, count, speed)
    self.splash = self.splash % 4 + 1
    local thing = Scene.find_by_name("Puff " .. self.splash)
    thing:set_translation(x, y, z)
    local puff = thing:get_component("vetrace.particles.emitter")
    puff.burst, puff.max_speed, puff.emitting = count, speed or 1.1, true
end

function Game:walk(dt)
    local function axis(plus, minus) return (Input.key_down(plus) and 1 or 0) - (Input.key_down(minus) and 1 or 0) end
    local dx, dy = Input.mouse_delta()
    self.turn, self.tilt = self.turn - dx * 0.0022, VMath.clamp(self.tilt - dy * 0.0022, -1.5, 1.5)
    local ahead, side = axis("W", "S"), axis("D", "A")
    local length = math.sqrt(ahead * ahead + side * side)
    local running = Input.key_down("Shift") and ahead > 0
    -- Deep snow is hard to walk through.
    local depth = self:snow_at_feet()
    local speed = (running and 4.2 or 2.3) * (1 - 0.35 * math.min(depth / 0.35, 1)) / math.max(1, length)
    local s, c = sin(self.turn), cos(self.turn)
    local x, z = (side * c - ahead * s) * speed, (-side * s - ahead * c) * speed
    local ease = math.min(1, dt * 9)
    self.speed_x, self.speed_z = VMath.lerp(self.speed_x or 0, x, ease), VMath.lerp(self.speed_z or 0, z, ease)
    self.body.desired_velocity.x, self.body.desired_velocity.z = self.speed_x, self.speed_z
    if Input.key_pressed("Space") then self.body.jump_requested = true end
    if self.at.y < -8 then self.player:set_translation(2.2, 2, 22) end

    -- Steps follow from the way that one has really come.
    local moved = self.last and math.sqrt((self.at.x - self.last[1]) ^ 2 + (self.at.z - self.last[2]) ^ 2) or 0
    self.last = { self.at.x, self.at.z }
    if length > 0 then self.way = math.atan(x, z) end
    if moved < 1 then self.walked = self.walked + moved end
    local stride = running and 0.95 or 0.62
    if self.walked > stride then
        self.walked = self.walked - stride
        self:step(running)
    end
    local grounded = math.abs(self.at.y - (self.last_y or self.at.y)) < 0.08
    self.bob = VMath.lerp(self.bob, length > 0 and grounded and 1 or 0, math.min(1, dt * 6))
    -- Slopes and steps are felt less with the knees.
    self.eye_y = VMath.lerp(self.eye_y or self.at.y, self.at.y, math.min(1, dt * 12))
    self.last_y = self.at.y

    local swing = self.walked / stride * math.pi
    local sway = self.bob * 0.018 * cos(swing) * (self.left and 1 or -1)
    self.eye = { self.at.x + c * sway, self.eye_y + EYES - self.bob * 0.035 * sin(swing), self.at.z - s * sway }
    local flat = cos(self.tilt)
    self.look = { -s * flat, sin(self.tilt), -c * flat }
end

-- ---- Snowballs --------------------------------------------------------------

function Game:throw()
    local ball = Scene.spawn("Snowball")
    local eye, look = self.eye, self.look
    local s, c = sin(self.turn), cos(self.turn)
    ball:set_translation(eye[1] + look[1] * 0.5 + c * 0.16, eye[2] + look[2] * 0.5 - 0.1, eye[3] + look[3] * 0.5 - s * 0.16)
    ball:add_component("vetrace.render.shape", { primitive = "Sphere", size = { 0.11, 0.11, 0.11 } })
    ball:add_component("vetrace.render.material", { base_color = { 0.9, 0.93, 0.97 }, roughness = 0.85 })
    ball:add_component("vetrace.render.renderable", { visible = true })
    ball:add_component("vetrace.physics.rigid_body_3d", { dynamic = true })
    ball:add_component("vetrace.physics.collider", { shape = "Sphere", half_extents = { 0.055, 0.055, 0.055 } })
    local velocity = { look[1] * THROW + self.speed_x, look[2] * THROW + 2, look[3] * THROW + self.speed_z }
    ball:add_component("vetrace.physics.velocity", { linear = velocity })
    self.balls[#self.balls + 1] = { ball = ball, velocity = velocity, age = 0 }
    if #self.balls > SNOWBALLS then self:burst(table.remove(self.balls, 1)) end
    sound("throw", 0.4)
end

function Game:burst(thrown, x, y, z)
    if x then
        self:puff(x, y, z, 90, 2.4)
        sound_at("splat", x, y, z, 0.9)
    end
    if thrown.ball:is_spawned() then Scene.destroy(thrown.ball) end
end

function Game:fly_snowballs(dt)
    for i = #self.balls, 1, -1 do
        local thrown = self.balls[i]
        thrown.age = thrown.age + dt
        if thrown.ball:is_spawned() and thrown.age > 0.03 then
            local x, y, z = thrown.ball:translation()
            local vx, vy, vz = Physics.velocity(thrown.ball)
            local before = thrown.velocity
            -- Whatever it hits stops it at once.
            local jolt = (vx - before[1]) ^ 2 + (vy - before[2] + 9.8 * dt) ^ 2 + (vz - before[3]) ^ 2
            thrown.velocity = { vx, vy, vz }
            local height, depth = Snow.surface({ x, 0, z })
            local in_snow = height and y < height and y > height - depth - 0.1
            if in_snow then Snow.press({ x, 0, z }, { width = 0.17, length = 0.17, depth = 0.55 }) end
            if in_snow or jolt > 9 or thrown.age > 6 then
                table.remove(self.balls, i)
                self:burst(thrown, x, y, z)
            end
        end
    end
end

-- Large ones to push around. They grow with the snow that they roll over.
function Game:roll_snowballs(dt)
    for _, roller in ipairs(self.rollers) do
        local vx, vy, vz = Physics.velocity(roller.ball)
        local speed = math.sqrt(vx * vx + vz * vz)
        if speed > 0.05 then
            local slower = math.exp(-1.6 * dt)
            Physics.set_velocity(roller.ball, vx * slower, vy, vz * slower)
            local ahead = 0.4 * roller.size
            local _, depth = Snow.surface({ roller.at.x + vx / speed * ahead, 0, roller.at.z + vz / speed * ahead })
            if depth and depth > 0.12 and roller.size < 2.4 then
                roller.size = roller.size + speed * dt * 0.09
                roller.ball:set_scale(roller.size, roller.size, roller.size)
            end
        end
    end
end

-- ---- The rest ----------------------------------------------------------------

function Game:swing_door(dt)
    local door = self.door
    local near = (self.at.x + 0.1) ^ 2 + (self.at.z - 3.2) ^ 2 < 6
    if near and Input.key_pressed("E") then
        door.open = 1 - door.open
        sound_at("door", 0, 1.5, 3.2, 0.7)
    end
    door.now = door.now + VMath.clamp(door.open - door.now, -dt * 1.4, dt * 1.4)
    local angle = 1.9 * VMath.smoothstep(door.now)
    door.thing:set_rotation_quat(0, sin(angle / 2), 0, cos(angle / 2))
    return near
end

function Game:move_nature(dt)
    self.flowed = (self.flowed + dt * FLOW) % PICTURE
    local river = Scene.find_by_name("River"):get_component("vetrace.core.transform").translation
    river.x = self.flowed
    Scene.find_by_name("Snowfall"):set_translation(self.eye[1], self.eye[2] + 7.5, self.eye[3])
    local flicker = 0.8 + 0.2 * sin(self.time * 11) * sin(self.time * 7.3) + 0.12 * sin(self.time * 23)
    part("Fire", "vetrace.render.emissive_light_emitter").intensity = 3 * flicker
end

function Game:focus_eyes(dt)
    if SETTINGS[LENS].now == 1 then return end
    local hit = Physics.raycast({ self.eye[1] + self.look[1] * 0.45, self.eye[2] + self.look[2] * 0.45, self.eye[3] + self.look[3] * 0.45 }, self.look, 60)
    local want = hit and hit.distance + 0.45 or 60
    self.focus = math.abs(want - self.focus) < 0.01 and want or self.focus + (want - self.focus) * math.min(1, dt * 7)
    set("focus_distance", self.focus)
end

function Game:draw_hud(at_door)
    local shown = not self.hidden
    local lines = { ("%.0f fps"):format(self.fps) }
    for i, setting in ipairs(SETTINGS) do lines[#lines + 1] = ("%d   %s: %s"):format(i, setting.title, setting[setting.now][1]) end
    lines[#lines + 1] = at_door and "E   Door" or "Click   Throw a snowball"
    for i, line in ipairs(self.lines) do line:show(shown):set_text(lines[i]) end
    self.card:show(shown)
    self.keys:show(shown):set_text("WASD walk    Shift run    Space jump    Mouse look    H hide    Esc quit")
end

function Game:update(dt)
    self.time = self.time + dt
    self.fps = self.fps + ((dt > 0 and 1 / dt or 0) - self.fps) * math.min(1, dt * 3)
    if not self.tracks and self.time > 0 and Snow.surface({ 0, 0, 9 }) then
        self.tracks = true
        old_tracks()
    end
    -- What the computer can do is known once something has been drawn.
    if not self.traced and Rendering.get("ray_tracing_support") then
        self.traced = true
        local best = Rendering.get("ray_tracing_support")
        choose(SETTINGS[TRACING], best == "dlss" and 3 or best == "denoised" and 2 or 1)
    end
    for i, setting in ipairs(SETTINGS) do
        if Input.key_pressed("Digit" .. i) then choose(setting, setting.now % #setting + 1) end
    end
    if Input.key_pressed("H") then self.hidden = not self.hidden end
    if Input.key_pressed("Escape") then Application.quit() end

    self:walk(dt)
    if Input.mouse_button_pressed("Left") then self:throw() end
    self:fly_snowballs(dt)
    self:roll_snowballs(dt)
    local at_door = self:swing_door(dt)
    self:move_nature(dt)
    self:focus_eyes(dt)
    Camera.set_position(self.eye[1], self.eye[2], self.eye[3])
    Camera.set_target(self.eye[1] + self.look[1], self.eye[2] + self.look[2], self.eye[3] + self.look[3])
    self:draw_hud(at_door)
end

return Game
