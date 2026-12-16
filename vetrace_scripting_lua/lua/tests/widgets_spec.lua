-- Widget handles over fake actors: the module only needs Scene.find_by_name,
-- actor:get_component and UI.button.
local function vec3(r, g, b) return { x = r, y = g, z = b } end
local writes = 0
local function component(data)
    -- Count writes so the spec can check that unchanged values aren't written.
    local store = data
    local proxy = {}
    return setmetatable(proxy, {
        __index = store,
        __newindex = function(_, key, value) writes = writes + 1; store[key] = value end,
    }), store
end
local actors, pointer = {}, {}
local function actor(name, parts)
    local a = { name = name, parts = parts }
    function a:get_component(id) return self.parts[id] end
    actors[name] = a
    return a
end
actor("Play", {
    ["vetrace.ui.button"] = component({ text = "", enabled = false }),
    ["vetrace.render.material"] = component({ alpha = 0, base_color = vec3(0, 0, 0) }),
    ["vetrace.ui.visual_style"] = component({ border_alpha = 0, shadow_alpha = 0, text_color = vec3(1, 1, 1), border_color = vec3(0, 0, 0) }),
})
actor("Title", { ["vetrace.ui.label"] = component({ text = "", color = vec3(1, 1, 1) }) })
actor("Card", { ["vetrace.ui.panel"] = component({ alpha = 0, background = vec3(0, 0, 0) }) })
Scene = { find_by_name = function(name) return actors[name] end }
UI = { button = function(a) return pointer[a.name] or { hovered = false, clicked = false } end }

local Widgets = Modules.require("vetrace/ui/widgets.lua")
local play, title, card = Widgets.find("Play"), Widgets.find("Title"), Widgets.find("Card", { alpha = .8 })
local button = actors.Play.parts["vetrace.ui.button"]
local material = actors.Play.parts["vetrace.render.material"]
local style = actors.Play.parts["vetrace.ui.visual_style"]

-- Hidden by default: no text, transparent, can't be clicked.
play:set_text("Play"):set_enabled(true)
pointer.Play = { hovered = true, clicked = true }
assert(button.text == "" and not button.enabled and material.alpha == 0 and not play:clicked() and not play:hovered())
play:show(true)
assert(button.text == "Play" and button.enabled and material.alpha == 1 and style.border_alpha == .5 and play:clicked())
play:set_enabled(false)
assert(not button.enabled and not play:clicked())
play:set_enabled(true):set_fill({ .1, .2, .3 }):set_ink({ .9, .8, .7 }):set_border({ 1, .5, 0 }, 1)
assert(material.base_color.y == .2 and style.text_color.x == .9 and style.border_color.y == .5 and style.border_alpha == 1)
play:show(false)
assert(button.text == "" and style.border_alpha == 0 and not play:clicked())
play:show(true)
assert(button.text == "Play" and style.border_alpha == 1, "state comes back with show")

-- Labels and panels.
title:set_text("LAST LANTERN")
assert(actors.Title.parts["vetrace.ui.label"].text == "")
title:show(true):set_ink({ .5, .5, .5 })
assert(actors.Title.parts["vetrace.ui.label"].text == "LAST LANTERN" and actors.Title.parts["vetrace.ui.label"].color.x == .5)
card:show(true):set_fill({ .2, .2, .2 })
assert(actors.Card.parts["vetrace.ui.panel"].alpha == .8 and actors.Card.parts["vetrace.ui.panel"].background.z == .2)

-- Setters skip unchanged values.
local before = writes
play:set_text("Play"):set_enabled(true):show(true)
title:set_text("LAST LANTERN"):show(true)
card:show(true)
assert(writes == before, "unchanged state writes nothing")

Widgets.show_all({ play, title, card }, false)
assert(button.text == "" and actors.Title.parts["vetrace.ui.label"].text == "" and actors.Card.parts["vetrace.ui.panel"].alpha == 0)
assert(not pcall(Widgets.find, "Missing"))
print("widget visibility, state memory, colours, clicks and write skipping passed")
