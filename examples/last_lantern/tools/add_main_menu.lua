-- Install the main menu widgets on every map: a title rail with the
-- navigation on the left and a content card for the sub-screens on the right.
-- main_menu.lua shows, fills and hides them at runtime.
--   vetrace-tool run examples/last_lantern tools/add_main_menu.lua
local Edit = Modules.require("vetrace/tools/scene.lua")
local Ui = Modules.require("vetrace/tools/ui.lua")

local T = dofile("assets/scripts/ui_theme.lua")
local ui = Ui.builder("last-lantern/menu/", { anchor = { 0, 0 }, z = 62, border_color = T.EDGE })
local CREAM, AMBER, MUTED, INK, FILL, GOLD = T.CREAM, T.AMBER, T.MUTED, T.INK, T.FILL, T.GOLD
local DIM = { .45, .50, .53 } -- a touch brighter than T.DIM: the menu footer sits on the dark rail

local widgets = {
    -- Left rail.
    ui:panel("Menu rail", { 0, 0, 440, 720 }, { background = INK, z = 60 }),
    ui:panel("Menu rail edge", { 440, 0, 3, 720 }, { background = AMBER, z = 61 }),
    ui:label("Menu kicker", { 56, 70, 340, 18 }, { font_size = 13, color = AMBER }),
    ui:label("Menu title 1", { 52, 92, 370, 64 }, { font_size = 58, color = CREAM }),
    ui:label("Menu title 2", { 52, 150, 380, 64 }, { font_size = 58, color = AMBER }),
    ui:label("Menu tagline", { 56, 224, 350, 20 }, { font_size = 15, color = MUTED }),
    ui:button("Menu sound", { 56, 646, 156, 32 }, { font_size = 13, color = FILL }),
    ui:button("Menu graphics", { 222, 646, 162, 32 }, { font_size = 13, color = FILL }),
    ui:label("Menu status", { 56, 604, 340, 16 }, { font_size = 12, color = MUTED }),
    ui:label("Menu profile", { 56, 622, 340, 16 }, { font_size = 12, color = AMBER }),
    ui:label("Menu version", { 56, 690, 340, 16 }, { font_size = 12, color = DIM }),
    -- Content card.
    ui:panel("Menu card", { 488, 48, 760, 588 }, { background = { .045, .055, .07 }, z = 60 }),
    ui:panel("Menu card edge", { 488, 48, 760, 3 }, { background = AMBER, z = 61 }),
    ui:label("Menu card kicker", { 520, 74, 700, 18 }, { font_size = 13, color = AMBER }),
    ui:label("Menu card title", { 520, 96, 700, 40 }, { font_size = 30, color = CREAM }),
    ui:label("Menu card body 1", { 520, 142, 700, 20 }, { font_size = 15, color = MUTED }),
    ui:label("Menu card body 2", { 520, 164, 700, 20 }, { font_size = 15, color = MUTED }),
    ui:label("Menu field label", { 520, 290, 460, 18 }, { font_size = 13, color = AMBER }),
    ui:panel("Menu field", { 520, 312, 460, 46 }, { background = { .015, .02, .03 }, z = 61 }),
    ui:label("Menu field text", { 538, 323, 430, 26 }, { font_size = 20, color = CREAM }),
    ui:button("Menu back", { 520, 572, 150, 44 }, { font_size = 15, color = FILL }),
    ui:button("Menu alt", { 868, 572, 180, 44 }, { font_size = 15, color = FILL }),
    ui:button("Menu confirm", { 1060, 572, 170, 44 }, { font_size = 15, color = GOLD, border_color = AMBER }),
}
-- Navigation.
for i = 1, 7 do
    widgets[#widgets + 1] = ui:button("Menu nav " .. i, { 56, 262 + (i - 1) * 48, 328, 40 }, { font_size = 17, color = FILL })
end
-- A 5 x 4 grid of option cells.
for i = 1, 20 do
    local column, row = (i - 1) % 5, (i - 1) // 5
    widgets[#widgets + 1] = ui:button("Menu cell " .. i, { 520 + column * 140, 204 + row * 52, 132, 44 },
        { font_size = 14, color = FILL })
end
for i = 1, 3 do
    widgets[#widgets + 1] = ui:label("Menu detail " .. i, { 520, 414 + (i - 1) * 24, 700, 20 },
        { font_size = i == 1 and 17 or 15, color = i == 1 and CREAM or MUTED })
end

for _, file in ipairs(Tool.list("assets/scenes", ".vscene")) do
    local path = "assets/scenes/" .. file
    local doc = Scene.load(path)
    Edit.replace_roots(doc, Edit.named("Menu "), widgets, "end")
    Scene.save(path, doc)
end
print("main menu installed")
