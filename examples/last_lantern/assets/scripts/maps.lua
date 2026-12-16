-- Vetrace scene entry points and map-specific presentation.
return {
    midnight_mall = {
        label = "Midnight Mall", scene = "assets/scenes/midnight_mall.vscene",
        marker = "Map Midnight Mall", layout = "assets/maps/midnight_mall.json",
        camera_position = {-18, 4.3, 10.3}, camera_target = {-3, 1.35, -2.4},
        night_light = .42, night_lantern = 6, day_light = 1.6, day_lantern = 16,
        night_fog = { color = { .06, .07, .10 }, density = .028 },
    },
    lantern_town = {
        label = "Lantern Town", scene = "assets/scenes/lantern_town.vscene",
        marker = "Map Lantern Town", layout = "assets/maps/lantern_town.json",
        model = "assets/models/lantern_town/lantern_town.glb",
        camera_position = {-13, 9.5, 15.5}, camera_target = {0, 1.1, 0},
        night_light = .38, night_lantern = 7, day_light = 1.0, day_lantern = 12,
        day_ambient = .48, night_ambient = .26,
        night_fog = { color = { .05, .07, .12 }, density = .022 },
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
