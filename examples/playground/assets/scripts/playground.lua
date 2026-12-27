-- The playground: walking around, the tour, the menu, and running every booth.
--
-- A booth's own part is in `booths/<id>.lua`, if it has one: a table with any of
--   ready(booth), update(booth, dt), use(booth), enter(booth), leave(booth)
--   checks = { ["what has to come true"] = function(booth, time) ... end }
local Widgets = Modules.require("vetrace/ui/widgets.lua")
local VMath = Modules.require("vetrace/math.lua")
-- Files of the project can be loaded once the game runs.
local Layout, Checks, Settings

local SECONDS_PER_BOOTH = 7

local WITH_SCRIPT = {
    "mirrors", "pile", "forces", "walking", "animation", "crowd", "effects", "custom_effects", "cartoon",
    "interface", "flat", "sound", "scripts", "network", "lamps", "fog",
}

local function make_booth(game, station)
    local booth = { station = station, id = station.id, game = game, near = false, here = false, time = 0 }
    function booth.find(name) return assert(Scene.find_by_name(("%s (%s)"):format(name, station.id)), "No " .. name .. " at " .. station.id) end
    function booth.at(name) return booth.find(name):get_component("vetrace.core.transform").translation end
    function booth.say(name, text)
        local label = booth.find(name):get_component("vetrace.ui.label")
        if label.text ~= text then label.text = text end
    end
    -- From the booth's own coordinates to the world's.
    function booth.world(x, y, z) return x + station.x, y, z + station.z end
    return booth
end

local Game = {}

function Game:ready()
    Layout = Modules.require("assets/scripts/layout.lua")
    Checks = Modules.require("assets/scripts/checks.lua")
    Settings = Modules.require("assets/scripts/settings.lua")
    self.time, self.turn, self.tilt, self.fps, self.frames = 0, 0, 0.22, 0, 0
    self.menu, self.tour, self.hidden = false, nil, false
    self.player = Scene.find_by_name("Player")
    self.model = Scene.find_by_name("Player model")
    -- The model looks towards +z.
    self.model:set_rotation_euler_degrees(0, 180, 0)
    self.booths = {}
    for _, station in ipairs(Layout.stations) do self.booths[station.id] = make_booth(self, station) end
    for _, id in ipairs(WITH_SCRIPT) do
        local booth = self.booths[id]
        booth.script = Modules.require("assets/scripts/booths/" .. id .. ".lua")
        if booth.script.ready then booth.script.ready(booth) end
        local names = {}
        for name in pairs(booth.script.checks or {}) do names[#names + 1] = name end
        table.sort(names)
        for _, name in ipairs(names) do
            Checks.add(booth.station.title, name, function(time) return booth.script.checks[name](booth, time) end)
        end
    end
    Settings.start()
    self:make_widgets()
end

-- ---- On the screen ---------------------------------------------------------

function Game:make_widgets()
    self.hud = { cards = { Widgets.find("Hud card", { alpha = 0.6 }), Widgets.find("Hud side", { alpha = 0.6 }) }, lines = {} }
    for _, name in ipairs({ "title", "text", "use", "keys" }) do self.hud[name] = Widgets.find("Hud " .. name) end
    for i = 1, 13 do self.hud.lines[i] = Widgets.find("Hud line " .. i) end
    self.hud.keys:set_text("WASD walk    Mouse look    Shift run    Space jump    E use    [ ] booths    T tour    Tab menu    H hide    Alt+F4 quit")

    self.buttons = { go = {}, set = {} }
    self.menu_parts = { Widgets.find("Menu card", { alpha = 0.95 }), Widgets.find("Menu title"):set_text("Vetrace playground"), Widgets.find("Menu checks") }
    for i, station in ipairs(Layout.stations) do
        self.buttons.go[i] = Widgets.find("Menu go " .. i):set_text(i .. "  " .. station.title)
        table.insert(self.menu_parts, self.buttons.go[i])
    end
    for i = 1, 15 do self.buttons.set[i] = Widgets.find("Menu set " .. i) end
end

function Game:draw_hud(here)
    local shown = not self.hidden
    for _, card in ipairs(self.hud.cards) do card:show(shown) end
    self.hud.title:show(shown):set_text(here and here.index .. "   " .. here.title or "Vetrace playground")
    self.hud.text:show(shown):set_text(here and here.text or "Walk between the booths, or press T for a tour")
    self.hud.use:show(shown):set_text(here and here.use and "E   " .. here.use or "")
    self.hud.keys:show(shown)
    local lines = { ("%.0f fps"):format(self.fps) }
    for _, setting in ipairs(Settings.list) do
        lines[#lines + 1] = ("%s   %s: %s"):format(setting.key:gsub("Digit", ""), setting.title, setting.value())
    end
    lines[#lines + 1] = ("%d / %d checks"):format(Checks.count("passed"), #Checks.list) .. (Checks.count("failed") > 0 and ", some BROKEN" or "")
    for i, line in ipairs(self.hud.lines) do line:show(shown):set_text(lines[i]) end
    self.hud.lines[13]:set_ink(Checks.count("failed") > 0 and { 1, 0.35, 0.3 } or { 0.5, 1, 0.6 })
end

function Game:set_menu(on)
    self.menu = on
    Application.set_cursor_mode(not on, on)
    Widgets.show_all(self.menu_parts, on)
    for i, button in ipairs(self.buttons.set) do button:show(on and i <= #Settings.list + 2) end
end

function Game:update_menu()
    self.menu_parts[3]:set_text(Checks.summary())
    for i, button in ipairs(self.buttons.go) do
        if button:clicked() then self:go(Layout.stations[i]); self:set_menu(false); return end
    end
    for i, setting in ipairs(Settings.list) do
        self.buttons.set[i]:set_text(setting.title .. ": " .. setting.value())
        if self.buttons.set[i]:clicked() then setting.change() end
    end
    local tour, quit = self.buttons.set[#Settings.list + 1], self.buttons.set[#Settings.list + 2]
    if tour:set_text("Start the tour"):clicked() then self:set_menu(false); self:start_tour() end
    if quit:set_text("Quit"):clicked() then Application.quit() end
end

-- ---- Getting around --------------------------------------------------------

function Game:go(station)
    self.tour = nil
    self.player:set_translation(station.x, 0.95, station.z + 5.5)
    Physics.set_velocity(self.player, 0, 0, 0)
    self.turn, self.tilt, self.facing = 0, 0.22, math.pi
    self.model:set_rotation_euler_degrees(0, 180, 0)
    self.last_visited = station.index
end

function Game:next_booth(step)
    local at = self.tour and self.tour.index or self.here and self.here.index or self.last_visited or 0
    local index = (at + step - 1) % #Layout.stations + 1
    if self.tour then self:start_tour(index) else self:go(Layout.stations[index]) end
end

function Game:start_tour(index)
    local at, target = Layout.view(Layout.stations[index or 1])
    self.tour = { index = index or 1, time = 0, at = self.camera or at, target = self.target or target }
end

function Game:look_from(at, target)
    self.camera, self.target = at, target
    Camera.set_position(at[1], at[2], at[3])
    Camera.set_target(target[1], target[2], target[3])
end

function Game:update_tour(dt)
    local tour = self.tour
    tour.time = tour.time + dt
    if tour.time > SECONDS_PER_BOOTH then
        tour.index, tour.time = tour.index % #Layout.stations + 1, 0
        tour.at, tour.target = self.camera, self.target
    end
    local at, target = Layout.view(Layout.stations[tour.index])
    -- A slow sway shows whether pictures hold up in motion.
    at[1] = at[1] + math.sin(tour.time * 0.7) * 1.2
    local blend = VMath.smoothstep(math.min(tour.time / 1.6, 1))
    local eye, aim = {}, {}
    for i = 1, 3 do
        eye[i] = tour.at[i] + (at[i] - tour.at[i]) * blend
        aim[i] = tour.target[i] + (target[i] - tour.target[i]) * blend
    end
    self:look_from(eye, aim)
    return Layout.stations[tour.index]
end

function Game:walk(dt)
    local body = self.player:get_component("vetrace.physics.character_body_3d")
    local at = self.player:get_component("vetrace.core.transform").translation
    local ahead, side = 0, 0
    if not self.menu and not self.booths.interface.typing then
        local dx, dy = Input.mouse_delta()
        if self.free_mouse then dx, dy = 0, 0 end
        self.turn = self.turn - dx * 0.003
        self.tilt = VMath.clamp(self.tilt + dy * 0.003, -0.35, 1.2)
        if Input.key_down("W") then ahead = ahead + 1 end
        if Input.key_down("S") then ahead = ahead - 1 end
        if Input.key_down("D") then side = side + 1 end
        if Input.key_down("A") then side = side - 1 end
        if Input.key_pressed("Space") then body.jump_requested = true end
    end
    local sin, cos = math.sin(self.turn), math.cos(self.turn)
    local length = math.sqrt(ahead * ahead + side * side)
    local speed = (Input.key_down("Shift") and 9 or 4.5) / math.max(1, length)
    body.desired_velocity.x = (side * cos - ahead * sin) * speed
    body.desired_velocity.z = (-side * sin - ahead * cos) * speed
    if at.y < -5 then self.player:set_translation(0, 1, 14) end

    if length > 0 then
        local want = math.atan(body.desired_velocity.x, body.desired_velocity.z)
        self.facing = VMath.lerp_angle(self.facing or want, want, math.min(1, dt * 12))
        self.model:set_rotation_euler_degrees(0, math.deg(self.facing), 0)
    end
    Model.play(self.model, length > 0 and "Walking_A" or "Idle")

    local back, up = 5.6 * math.cos(self.tilt), 5.6 * math.sin(self.tilt)
    -- Over the shoulder, so that the player isn't in the way.
    local x, y, z = at.x + cos * 1.1, at.y + 0.9, at.z - sin * 1.1
    self:look_from({ x + sin * back, math.max(y + up, 0.25), z + cos * back }, { x, y, z })
    return Layout.at(at.x, at.z)
end

-- ---- Every frame -----------------------------------------------------------

function Game:update(dt)
    self.time = self.time + dt
    self.frames = self.frames + 1
    self.fps = self.fps + ((dt > 0 and 1 / dt or 0) - self.fps) * math.min(1, dt * 3)

    if Input.key_pressed("Tab") or (self.menu and Input.key_pressed("Escape")) then self:set_menu(not self.menu) end
    local typing = self.booths.interface.typing
    if not self.menu and not typing then
        if Input.key_pressed("BracketRight") then self:next_booth(1) end
        if Input.key_pressed("BracketLeft") then self:next_booth(-1) end
        if Input.key_pressed("T") then
            if self.tour then self:go(Layout.stations[self.tour.index]) else self:start_tour(self.here and self.here.index) end
        end
        if Input.key_pressed("H") then self.hidden = not self.hidden end
        for _, setting in ipairs(Settings.list) do
            if Input.key_pressed(setting.key) then setting.change() end
        end
    end

    local here
    if self.tour then here = self:update_tour(dt) else here = self:walk(dt) end
    if here ~= self.here then
        local leaving, entering = self.here and self.booths[self.here.id], here and self.booths[here.id]
        if leaving then
            leaving.here = false
            if leaving.script and leaving.script.leave then leaving.script.leave(leaving) end
        end
        if entering then
            entering.here = true
            if entering.script and entering.script.enter then entering.script.enter(entering) end
        end
        self.here = here
    end
    Settings.in_the_dark(here ~= nil and here.dark == true)
    if here and Input.key_pressed("E") and not typing and self.booths[here.id].script and self.booths[here.id].script.use then
        self.booths[here.id].script.use(self.booths[here.id])
    end

    for _, id in ipairs(WITH_SCRIPT) do
        local booth = self.booths[id]
        booth.time = self.time
        local dx, dz = self.camera[1] - booth.station.x, self.camera[3] - booth.station.z
        booth.near = dx * dx + dz * dz < 26 * 26
        if booth.script.update then booth.script.update(booth, dt) end
    end
    -- Physics falls behind when frames take too long, and the checks wait for it.
    self.checked = (self.checked or 0) + math.min(dt, 0.12)
    Checks.update(self.checked)
    self:draw_hud(here)
    if self.menu then self:update_menu() end
end

function Game:on_event(name, payload)
    for _, id in ipairs(WITH_SCRIPT) do
        local script = self.booths[id].script
        if script.event then script.event(self.booths[id], name, payload) end
    end
end

return Game
