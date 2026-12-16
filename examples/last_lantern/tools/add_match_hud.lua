-- Install the match HUD widgets on every map:
--   * a phase chip (top left) with the phase and the clock,
--   * a role badge in the faction colour (top right),
--   * a slim hint bar (bottom) while exploring the map,
--   * a meeting console (right) with the seat list and actions at the table.
-- hud.lua shows, fills and hides them at runtime. The blackout screen and
-- feedback tint stay as authored: they fill the whole viewport.
--   vetrace-tool run examples/last_lantern tools/add_match_hud.lua
local Edit = Modules.require("vetrace/tools/scene.lua")
local Ui = Modules.require("vetrace/tools/ui.lua")
local T = dofile("assets/scripts/ui_theme.lua")

local ui = Ui.builder("last-lantern/hud/", { anchor = { 0, 0 }, z = 20, border_color = T.EDGE })
local X, W = 896, 344 -- console content column

local widgets = {
    -- Phase chip.
    ui:panel("Top rail", { 16, 16, 380, 66 }, { background = T.INK, z = 10 }),
    ui:panel("HUD rail edge", { 16, 16, 3, 66 }, { background = T.AMBER, z = 11 }),
    ui:label("HUD phase", { 34, 25, 350, 16 }, { font_size = 12, color = T.AMBER }),
    ui:label("HUD field clock", { 34, 43, 350, 30 }, { font_size = 21, color = T.CREAM }),
    -- Role badge.
    ui:panel("Role badge", { 1040, 16, 224, 44 }, { background = T.INK, z = 10 }),
    ui:panel("Role badge edge", { 1040, 16, 3, 44 }, { background = T.AMBER, z = 11 }),
    ui:label("HUD badge", { 1048, 16, 208, 44 }, { font_size = 17, color = T.CREAM, align = "Center" }),
    -- Hint bar while exploring.
    ui:panel("Field console", { 290, 644, 700, 60 }, { background = T.INK, z = 30 }),
    ui:label("HUD field status", { 306, 651, 668, 22 }, { font_size = 15, color = T.CREAM, align = "Center", z = 35 }),
    ui:label("HUD field target", { 306, 676, 668, 20 }, { font_size = 13, color = T.MINT, align = "Center", z = 35 }),
    ui:label("HUD crosshair", { 621, 342, 38, 36 }, { font_size = 22, color = { 1, .94, .78 }, align = "Center", z = 35 }),
    ui:label("HUD blackout", { 185, 305, 910, 58 }, { font_size = 30, color = T.AMBER, align = "Center", z = 40 }),
    -- Meeting console.
    ui:panel("Round console", { 872, 96, 392, 604 }, { background = T.INK, z = 10 }),
    ui:panel("HUD console edge", { 872, 96, 392, 3 }, { background = T.AMBER, z = 11 }),
    ui:label("HUD role", { X, 114, W, 16 }, { font_size = 12, color = T.AMBER }),
    ui:label("HUD heading", { X, 132, W, 34 }, { font_size = 26, color = T.CREAM }),
    ui:label("HUD status", { X, 170, W, 40 }, { font_size = 14, color = T.CREAM, wrap = true }),
    ui:label("HUD hint", { X, 464, W, 60 }, { font_size = 13, color = T.MUTED, wrap = true }),
    ui:label("HUD evidence", { X, 528, W, 52 }, { font_size = 13, color = T.CLUE, wrap = true }),
    ui:button("Secondary action", { X, 590, 160, 40 }, { font_size = 14, color = T.FILL, z = 30 }),
    ui:button("Primary action", { X + 170, 590, W - 170, 40 }, { font_size = 15, color = T.GOLD, border_color = T.AMBER, z = 30 }),
    ui:label("HUD controls", { X, 644, W, 40 }, { font_size = 12, color = T.DIM, wrap = true }),
}
for i = 1, 6 do
    widgets[#widgets + 1] = ui:button("Seat " .. i, { X, 218 + (i - 1) * 40, W, 34 }, { font_size = 15, color = T.FILL, z = 30 })
end

local KEEP = { ["Blackout screen"] = true, ["Feedback tint"] = true }
local OLD = { ["Top rail"] = true, ["Round console"] = true, ["Field console"] = true,
    ["Primary action"] = true, ["Secondary action"] = true, ["Role badge"] = true, ["Role badge edge"] = true }
local function hud_node(node)
    if KEEP[node.name] then return false end
    return OLD[node.name] or node.name:sub(1, 4) == "HUD " or node.name:match("^Seat %d+$") ~= nil
end

for _, file in ipairs(Tool.list("assets/scenes", ".vscene")) do
    local path = "assets/scenes/" .. file
    local doc = Scene.load(path)
    Edit.replace_roots(doc, hud_node, widgets, "end")
    Scene.save(path, doc)
end
print("match HUD installed")
