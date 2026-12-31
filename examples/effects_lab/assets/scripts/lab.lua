-- A place to look at fog, light shafts, depth of field and motion blur.
local Widgets = Modules.require("vetrace/ui/widgets.lua")
local VMath = Modules.require("vetrace/math.lua")

local Lab = {}

local set = Rendering.set

local function part(name, kind) return Scene.find_by_name(name):get_component(kind) end

local function light(direction, spot)
    return function()
        local to = part("Sun", "vetrace.render.directional_light").direction
        to.x, to.y, to.z = direction[1], direction[2], direction[3]
        part("Spot", "vetrace.render.spot_light").intensity = spot
    end
end

local function fog(density)
    return function()
        local mist = part("Mist", "vetrace.render.volumetric_fog")
        mist.enabled = density > 0
        if density > 0 then mist.density = density end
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

local function trace(mode)
    return function()
        set("ray_tracing", mode)
        -- Rooms are really dark then, and eyes get used to that.
        set("max_exposure", mode == "off" and 1.1 or 3.5)
    end
end

-- With a fixed exposure, dark places stay as dark as they are.
local function expose(auto, exposure)
    return function()
        set("auto_exposure", auto)
        set("exposure", exposure)
    end
end

local function curve(name) return function() set("tone_mapper", name) end end

local function grade(temperature, tint, saturation, contrast)
    return function()
        set("temperature", temperature)
        set("tint", tint)
        set("saturation", saturation)
        set("contrast", contrast)
    end
end

local function nothing() end

-- A number key takes the next choice, 0 that of the tenth. The first one is there at the start.
local SETTINGS = {
    { title = "Ray tracing", { "off", trace("off") }, { "denoised", trace("denoised") }, { "DLSS", trace("dlss") }, { "reference, nothing moves", trace("reference") } },
    { title = "Fog", { "thick", fog(0.08) }, { "thin", fog(0.025) }, { "off", fog(0) } },
    { title = "Light", { "day", light({ 0.45, -0.8, 0.12 }, 0) }, { "evening", light({ 0.85, -0.28, 0.2 }, 0) }, { "night", light({ -0.3, 0.5, -0.4 }, 60) } },
    { title = "Depth of field", { "off", lens(0) }, { "like a camera", lens(0.04) }, { "strong", lens(0.15) } },
    { title = "Focus", { "what is in the middle", nothing }, { "stays", nothing } },
    { title = "Motion blur", { "off", shutter(0) }, { "like film, 1/48 s", shutter(1 / 48) }, { "strong, 1/15 s", shutter(1 / 15) } },
    { title = "Things", { "move", nothing }, { "stand still", nothing } },
    { title = "Exposure", { "auto", expose(true, 0.8) }, { "fixed", expose(false, 0.8) }, { "fixed, 3.5 times as bright", expose(false, 2.8) } },
    { title = "Tone mapping", { "ACES", curve("aces") }, { "neutral", curve("neutral") }, { "Reinhard", curve("reinhard") }, { "off", curve("off") } },
    { title = "Colors", { "as they are", grade(0, 0, 1, 1) }, { "warm", grade(0.5, 0, 1.1, 1.05) }, { "cold", grade(-0.5, 0, 0.9, 1.1) },
        { "strong", grade(0, 0, 1.35, 1.2) }, { "faded", grade(0.15, 0, 0.6, 0.85) }, { "black and white", grade(0, 0, 0, 1.15) } },
}
local TRACING, FOCUS, THINGS = 1, 5, 7

-- Where to look from, and at what. V goes through them.
local VIEWS = {
    { "Light shafts", { 0, 1.2, 4 }, { 0, 0.9, 0 } },
    { "Dark room, best in the evening", { 14.6, 1.6, -0.9 }, { 8.6, 1.5, -5.2 } },
    { "Towards the sun", { 3, 1.1, -1.5 }, { -2.5, 3.1, -3.2 } },
    { "Lamps far away", { 0.1, 0.75, 2.6 }, { 0.65, 0.62, 1 } },
    { "Fan", { -5.2, 1.7, 2 }, { -6, 1.9, -1 } },
    { "Follow the ball" },
}

function Lab:ready()
    self.time, self.fps, self.focus, self.hidden = 0, 0, 4, false
    self.ball, self.fan = Scene.find_by_name("Rolling ball"), Scene.find_by_name("Fan")
    self.card, self.cross, self.keys, self.lines = Widgets.find("Hud card", { alpha = 0.6 }), Widgets.find("Hud cross"), Widgets.find("Hud keys"), {}
    for i = 1, #SETTINGS + 2 do self.lines[i] = Widgets.find("Hud line " .. i) end
    for _, setting in ipairs(SETTINGS) do setting.now = 1; setting[1][2]() end
    self:look_at_view(1)
end

function Lab:look_at_view(index)
    self.view = index
    local eye, aim = VIEWS[index][2], VIEWS[index][3]
    if not eye then
        local ball = self.ball:get_component("vetrace.core.transform").translation
        eye, aim = { ball.x, 1.5, ball.z + 3.6 }, { ball.x, 0.45, ball.z }
    end
    local x, y, z = aim[1] - eye[1], aim[2] - eye[2], aim[3] - eye[3]
    self.eye, self.turn, self.tilt = { eye[1], eye[2], eye[3] }, math.atan(-x, -z), math.atan(y, math.sqrt(x * x + z * z))
end

function Lab:fly(dt)
    local function axis(plus, minus) return (Input.key_down(plus) and 1 or 0) - (Input.key_down(minus) and 1 or 0) end
    local dx, dy = Input.mouse_delta()
    local ahead, side, up = axis("W", "S"), axis("D", "A"), axis("E", "Q")
    if ahead ~= 0 or side ~= 0 or up ~= 0 or dx ~= 0 or dy ~= 0 then self.view = nil end
    self.turn, self.tilt = self.turn - dx * 0.0025, VMath.clamp(self.tilt - dy * 0.0025, -1.5, 1.5)
    local sin, cos, speed = math.sin(self.turn), math.cos(self.turn), (Input.key_down("Shift") and 8 or 2.5) * dt
    self.eye[1] = self.eye[1] + (side * cos - ahead * sin) * speed
    self.eye[2] = math.max(self.eye[2] + (up + ahead * math.sin(self.tilt)) * speed, 0.15)
    self.eye[3] = self.eye[3] - (side * sin + ahead * cos) * speed
end

function Lab:move_things(dt)
    if SETTINGS[THINGS].now ~= 1 or SETTINGS[TRACING].now == 4 then return end
    self.time = self.time + dt
    self.ball:set_translation(math.sin(self.time * 0.9) * 5, 0.4, 4.6)
    self.fan:set_rotation_euler_degrees(0, 0, self.time * 500 % 360)
end

function Lab:update(dt)
    self.fps = self.fps + ((dt > 0 and 1 / dt or 0) - self.fps) * math.min(1, dt * 3)
    for i, setting in ipairs(SETTINGS) do
        if Input.key_pressed("Digit" .. i % 10) then
            setting.now = setting.now % #setting + 1
            setting[setting.now][2]()
        end
    end
    if Input.key_pressed("H") then self.hidden = not self.hidden end
    if Input.key_pressed("Escape") then Application.quit() end

    self:move_things(dt)
    self:fly(dt)
    if Input.key_pressed("V") then self:look_at_view((self.last_view or 1) % #VIEWS + 1) end
    if self.view then self.last_view = self.view; self:look_at_view(self.view) end

    local flat = math.cos(self.tilt)
    local way = { -math.sin(self.turn) * flat, math.sin(self.tilt), -math.cos(self.turn) * flat }
    Camera.set_position(self.eye[1], self.eye[2], self.eye[3])
    Camera.set_target(self.eye[1] + way[1], self.eye[2] + way[2], self.eye[3] + way[3])

    if SETTINGS[FOCUS].now == 1 then
        local hit = Physics.raycast(self.eye, way, 100)
        local want = hit and math.max(hit.distance, 0.2) or 100
        -- Takes a moment, like an eye, and then rests, so that reference mode can.
        local focus = math.abs(want - self.focus) < 0.01 and want or self.focus + (want - self.focus) * math.min(1, dt * 8)
        if focus ~= self.focus then self.focus = focus; set("focus_distance", focus) end
    end
    self:draw_hud()
end

function Lab:draw_hud()
    local shown = not self.hidden
    local lines = { ("%.0f fps"):format(self.fps) }
    for i, setting in ipairs(SETTINGS) do lines[#lines + 1] = ("%d   %s: %s"):format(i % 10, setting.title, setting[setting.now][1]) end
    lines[#lines + 1] = "V   View: " .. (self.view and VIEWS[self.view][1] or "your own")
    for i, line in ipairs(self.lines) do line:show(shown):set_text(lines[i]) end
    self.card:show(shown)
    self.cross:show(shown):set_text("+")
    self.keys:show(shown):set_text("WASD fly    E Q up and down    Shift fast    Mouse look    V next view    H hide    Esc quit")
end

return Lab
