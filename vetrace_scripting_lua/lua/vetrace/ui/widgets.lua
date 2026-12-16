-- Vetrace standard library: runtime handles for authored screen-space widgets.
--
--   local Widgets = Modules.require("vetrace/ui/widgets.lua")
--   local play = Widgets.find("Menu play")          -- button, label or panel
--   play:show(true); play:set_text("Play"); play:set_enabled(true)
--   if play:clicked() then ... end
--
-- A widget is shown or hidden as a whole: a hidden panel is transparent, a
-- hidden label has no text, and a hidden button is transparent, textless and
-- disabled, so it can't be clicked. Text, colours and the enabled flag are
-- remembered while hidden and come back with show(true). Every setter only
-- writes the component when the value changes.
local Widgets = {}
local Widget = {}

local BUTTON, LABEL, PANEL = "vetrace.ui.button", "vetrace.ui.label", "vetrace.ui.panel"
local MATERIAL, STYLE = "vetrace.render.material", "vetrace.ui.visual_style"

local function same3(a, b)
    return a and b and a[1] == b[1] and a[2] == b[2] and a[3] == b[3]
end

local function write3(field, rgb)
    field.x, field.y, field.z = rgb[1], rgb[2], rgb[3]
end

-- opts: alpha (panel alpha when shown, default .92), border_alpha (button,
-- default .5), shadow_alpha (button, default .3).
function Widgets.find(name, opts)
    local actor = assert(Scene.find_by_name(name), "Missing widget: " .. name)
    return Widgets.wrap(actor, opts)
end

function Widgets.wrap(actor, opts)
    opts = opts or {}
    -- Games run without setmetatable, so each handle carries its methods.
    local w = { actor = actor, visible = false, text = "", enabled = true }
    for name, method in pairs(Widget) do w[name] = method end
    if actor:get_component(BUTTON) then
        w.kind = "button"
        w.button, w.material, w.style = actor:get_component(BUTTON), actor:get_component(MATERIAL), actor:get_component(STYLE)
        w.border_alpha, w.shadow_alpha = opts.border_alpha or .5, opts.shadow_alpha or .3
    elseif actor:get_component(LABEL) then
        w.kind, w.label = "label", actor:get_component(LABEL)
    elseif actor:get_component(PANEL) then
        w.kind, w.panel, w.alpha = "panel", actor:get_component(PANEL), opts.alpha or .92
    else
        error("Widget has no button, label or panel: " .. tostring(actor.name))
    end
    w:apply(true)
    return w
end

-- Push the remembered state to the components.
function Widget:apply(force)
    local shown = self.visible
    if self.kind == "panel" then
        local alpha = shown and self.alpha or 0
        if force or self.panel.alpha ~= alpha then self.panel.alpha = alpha end
    elseif self.kind == "label" then
        local text = shown and self.text or ""
        if force or self.label.text ~= text then self.label.text = text end
    else
        local text, enabled = shown and self.text or "", shown and self.enabled
        if force or self.button.text ~= text then self.button.text = text end
        if force or self.button.enabled ~= enabled then self.button.enabled = enabled end
        local alpha = shown and 1 or 0
        if force or self.material.alpha ~= alpha then self.material.alpha = alpha end
        local border = shown and self.border_alpha or 0
        if force or self.style.border_alpha ~= border then self.style.border_alpha = border end
        local shadow = shown and self.shadow_alpha or 0
        if force or self.style.shadow_alpha ~= shadow then self.style.shadow_alpha = shadow end
    end
end

function Widget:show(on)
    on = on == true
    if self.visible ~= on then self.visible = on; self:apply() end
    return self
end

function Widget:set_text(text)
    text = tostring(text or "")
    if self.text ~= text then self.text = text; self:apply() end
    return self
end

function Widget:set_enabled(on)
    on = on == true
    if self.enabled ~= on then self.enabled = on; self:apply() end
    return self
end

-- Button fill or panel background.
function Widget:set_fill(rgb)
    if same3(self.fill, rgb) then return self end
    self.fill = { rgb[1], rgb[2], rgb[3] }
    if self.kind == "button" then write3(self.material.base_color, rgb)
    elseif self.kind == "panel" then write3(self.panel.background, rgb) end
    return self
end

-- Label colour or button text colour.
function Widget:set_ink(rgb)
    if same3(self.ink, rgb) then return self end
    self.ink = { rgb[1], rgb[2], rgb[3] }
    if self.kind == "label" then write3(self.label.color, rgb)
    elseif self.kind == "button" then write3(self.style.text_color, rgb) end
    return self
end

-- Button border colour and the alpha it uses while shown.
function Widget:set_border(rgb, alpha)
    if self.kind ~= "button" then return self end
    if not same3(self.border, rgb) then
        self.border = { rgb[1], rgb[2], rgb[3] }
        write3(self.style.border_color, rgb)
    end
    if alpha and alpha ~= self.border_alpha then self.border_alpha = alpha; self:apply() end
    return self
end

local function pointer(self)
    if self.kind ~= "button" or not self.visible or not self.enabled then return nil end
    return UI.button(self.actor)
end

function Widget:clicked()
    local state = pointer(self)
    return state ~= nil and state.clicked == true
end

function Widget:hovered()
    local state = pointer(self)
    return state ~= nil and state.hovered == true
end

-- Show or hide a list of widgets together.
function Widgets.show_all(list, on)
    for _, widget in ipairs(list) do widget:show(on) end
end

return Widgets
