-- Vetrace scene entry points and map-specific presentation.
return {
    midnight_mall = {
        label = "Midnight Mall", scene = "assets/scenes/midnight_mall.vscene",
        marker = "Map Midnight Mall",
        camera_position = {-18, 4.3, 10.3}, camera_target = {-3, 1.35, -2.4},
        night_light = .42, night_lantern = 6, day_light = 1.6, day_lantern = 16,
        night_fog = { color = { .06, .07, .10 }, density = .028 },
        -- Polished mall tiles: stronger floor reflections on presets that use them.
        graphics = { ssr_intensity = .85 },
    },
    watch_room = {
        label = "Watch Room", scene = "assets/scenes/watch_room.vscene",
        camera_position = {0, 6.9, 8.9}, camera_target = {0, -.35, .15},
        night_light = .26, night_lantern = 4, day_light = 1.3, day_lantern = 15,
        night_fog = { color = { .03, .04, .07 }, density = .02 },
    },
    signal_yard = {
        label = "Signal Yard", scene = "assets/scenes/signal_yard.vscene",
        marker = "Map Signal Yard",
        camera_position = {1.8, 7.5, 8.9}, camera_target = {0, -.3, -.2},
        night_light = .42, night_lantern = 7, day_light = 1.8, day_lantern = 19,
        night_fog = { color = { .03, .05, .09 }, density = .02 },
    },
}
