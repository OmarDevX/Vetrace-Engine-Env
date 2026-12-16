-- Regenerate every tool-made actor in the Last Lantern scenes, in order.
--   vetrace-tool run examples/last_lantern tools/rebuild_scenes.lua
--
-- The mall and town scenes are rebuilt from the Watch Room first; the per-scene tools
-- then give it its own flashlight slots and world nodes. Each tool edits in
-- place, so running this on up-to-date scenes changes nothing.
for _, tool in ipairs({
    "build_midnight_mall_scene", "build_lantern_town_scene", "apply_lighting", "add_flashlight_slots",
    "add_banana_peels", "add_chat_panel", "add_world_furniture", "add_atmosphere", "add_main_menu",
    "add_match_hud",
}) do
    dofile("tools/" .. tool .. ".lua")
end
