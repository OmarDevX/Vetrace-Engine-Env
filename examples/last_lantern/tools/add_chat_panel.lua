-- Install the original Last Lantern chat widgets on every map.
--   vetrace-tool run examples/last_lantern tools/add_chat_panel.lua
local Edit = Modules.require("vetrace/tools/scene.lua")

local function node(name, x, y, w, h, z, components)
    name = "Chat " .. name
    local list = { Edit.component("vetrace.render.screen_space_rect", {
        anchor = { 0, 0 }, offset_px = { x + w / 2, y + h / 2 }, size_px = { w, h }, z_order = z }) }
    for _, component in ipairs(components) do list[#list + 1] = component end
    list[#list + 1] = Edit.component("vetrace.ui.screen_space", nil)
    return Edit.node(Uuid.v5(Uuid.URL, "vetrace/last-lantern/" .. name), name, { components = list })
end

local function label(name, x, y, width, color)
    return node(name, x, y, width or 505, 18, 51, {
        Edit.component("vetrace.ui.label", { text = "", font_size = 13, color = color or { .89, .93, .94 },
            anchor = "TopLeft", align = "Left" }),
    })
end

local function panel(name, x, y, w, h, color, z)
    return node(name, x, y, w, h, z, {
        Edit.component("vetrace.ui.panel", { size = { w, h }, background = color, anchor = "TopLeft", alpha = 0 }),
    })
end

local function button(name, x, y, w, h)
    h = h or 28
    return node(name, x, y, w, h, 54, {
        Edit.component("vetrace.ui.button", { text = "", size = { w, h }, hovered = false, pressed = false, enabled = false }),
        Edit.component("vetrace.render.material", { base_color = { .11, .17, .21 }, alpha = 0, roughness = .9, metallic = 0 }),
        Edit.component("vetrace.ui.visual_style", { corner_radius = 5, border_width = 1, border_color = { .24, .48, .53 },
            border_alpha = 0, text_alpha = 1, text_color = { .9, .95, .96 }, font_size = 13,
            hover_brightness = .22, pressed_darkness = .22, shadow_alpha = 0 }),
    })
end

local muted = { .57, .74, .77 }
local widgets = {
    button("Toggle", 16, 92, 116),
    panel("Panel", 16, 126, 526, 307, { .037, .061, .079 }, 45),
    panel("Compose background", 27, 369, 504, 40, { .084, .128, .155 }, 46),
    label("Info", 28, 164, nil, muted),
    label("Compose 1", 34, 372, 419),
    label("Compose 2", 34, 389, 419, { .64, .81, .83 }),
    label("Help", 28, 412, nil, muted),
    button("Older", 340, 132, 54), button("Newer", 398, 132, 55),
    button("Latest", 457, 132, 71),
    button("Send", 465, 375, 60),
}
for i, channel in ipairs({ "here", "mafia", "veil", "realm" }) do
    widgets[#widgets + 1] = button(channel, 27 + 77 * (i - 1), 132, 73)
end
for i = 0, 11 do
    widgets[#widgets + 1] = label("Row " .. (i + 1), i % 2 == 0 and 28 or 40, 183 + 15 * i)
end

for _, file in ipairs(Tool.list("assets/scenes", ".vscene")) do
    local path = "assets/scenes/" .. file
    local doc = Scene.load(path)
    Edit.replace_roots(doc, Edit.named("Chat "), widgets, "start")
    Scene.save(path, doc)
end
print("chat panel installed")
