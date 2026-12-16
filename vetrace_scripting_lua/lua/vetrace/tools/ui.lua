-- Vetrace standard library: screen-space UI nodes for headless scene tools.
--
--   local Edit = Modules.require("vetrace/tools/scene.lua")
--   local Ui = Modules.require("vetrace/tools/ui.lua")
--   local ui = Ui.builder("menu/", { anchor = { 0, 0 } })
--   local nodes = {
--       ui:panel("Menu card", { 500, 60, 740, 600 }, { background = { .07, .08, .1 } }),
--       ui:label("Menu title", { 530, 100, 680, 40 }, { font_size = 30 }),
--       ui:button("Menu play", { 56, 290, 320, 42 }, { color = { .35, .2, .11 } }),
--   }
--   Edit.replace_roots(doc, Edit.named("Menu "), nodes)
--
-- Rects are { x, y, width, height } in pixels from the anchor's corner of a
-- 1280x720 design viewport (anchor { 0, 0 } = top-left). Node ids are UUID v5
-- of the id prefix plus the name, so re-running a tool keeps them stable.
-- Every widget starts hidden unless opts.visible is true; games show them at
-- runtime with vetrace/ui/widgets.lua.
local Edit = Modules.require("vetrace/tools/scene.lua")
local Ui = {}

local DESIGN = { 1280, 720 }
local Builder = {}

-- prefix: id namespace for this tool's nodes. defaults: anchor, z, font_size,
-- text_color, border_color, corner_radius.
function Ui.builder(prefix, defaults)
    local builder = { prefix = prefix or "", defaults = defaults or {} }
    for name, method in pairs(Builder) do builder[name] = method end
    return builder
end

function Builder:opt(opts, key, fallback)
    if opts and opts[key] ~= nil then return opts[key] end
    if self.defaults[key] ~= nil then return self.defaults[key] end
    return fallback
end

-- The screen-space rect component for a top-left pixel rect.
function Builder:rect(rect, opts)
    local anchor = self:opt(opts, "anchor", { 0, 0 })
    local x, y, w, h = rect[1], rect[2], rect[3], rect[4]
    -- offset_px is the rect's centre measured from the anchor point.
    local ox = x + w / 2 - anchor[1] * DESIGN[1]
    local oy = y + h / 2 - anchor[2] * DESIGN[2]
    return Edit.component("vetrace.render.screen_space_rect", {
        anchor = anchor, offset_px = { ox, oy }, size_px = { w, h }, z_order = self:opt(opts, "z", 50),
    })
end

function Builder:node(name, rect, opts, components)
    local list = { self:rect(rect, opts) }
    for _, component in ipairs(components) do list[#list + 1] = component end
    list[#list + 1] = Edit.component("vetrace.ui.screen_space", nil)
    return Edit.node(Uuid.v5(Uuid.URL, "vetrace/ui/" .. self.prefix .. name), name, { components = list })
end

function Builder:style(opts)
    return Edit.component("vetrace.ui.visual_style", {
        corner_radius = self:opt(opts, "corner_radius", 6),
        border_width = self:opt(opts, "border_width", 1),
        border_color = self:opt(opts, "border_color", { .58, .46, .30 }),
        border_alpha = opts and opts.visible and self:opt(opts, "border_alpha", .5) or 0,
        text_color = self:opt(opts, "text_color", { .94, .89, .79 }),
        text_alpha = 1,
        font_size = self:opt(opts, "font_size", 15),
        hover_brightness = self:opt(opts, "hover_brightness", .18),
        pressed_darkness = self:opt(opts, "pressed_darkness", .22),
        shadow_color = { 0, 0, 0 },
        shadow_alpha = opts and opts.visible and self:opt(opts, "shadow_alpha", .3) or 0,
        shadow_offset = { 0, 3 },
    })
end

-- opts: background, alpha (used when visible), visible, z.
function Builder:panel(name, rect, opts)
    return self:node(name, rect, opts, {
        Edit.component("vetrace.ui.panel", {
            size = { rect[3], rect[4] }, background = self:opt(opts, "background", { .07, .08, .1 }),
            anchor = "TopLeft", alpha = opts and opts.visible and self:opt(opts, "alpha", .9) or 0,
        }),
    })
end

-- opts: text, font_size, color, align ("Left", "Center", "Right"), z, and
-- wrap (wrap the text at the rect width, from the rect's top).
function Builder:label(name, rect, opts)
    local components = {
        Edit.component("vetrace.ui.label", {
            text = opts and opts.text or "", font_size = self:opt(opts, "font_size", 15),
            color = self:opt(opts, "color", { .94, .89, .79 }), anchor = "TopLeft",
            align = self:opt(opts, "align", "Left"),
        }),
    }
    if opts and opts.wrap then components[2] = Edit.component("vetrace.ui.text_wrap", nil) end
    return self:node(name, rect, opts, components)
end

-- opts: text, color (fill), font_size, text_color, border_color, visible, z.
function Builder:button(name, rect, opts)
    local visible = opts and opts.visible
    return self:node(name, rect, opts, {
        Edit.component("vetrace.ui.button", {
            text = visible and opts.text or "", size = { rect[3], rect[4] },
            hovered = false, pressed = false, enabled = visible == true,
        }),
        Edit.component("vetrace.render.material", {
            base_color = self:opt(opts, "color", { .11, .17, .21 }), alpha = visible and 1 or 0,
            roughness = .9, metallic = 0,
        }),
        self:style(opts),
    })
end

return Ui
