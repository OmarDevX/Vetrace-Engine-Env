# Sun and sky

An **Atmosphere** gives a scene the sky of a planet: blue at noon, orange at sunset,
dark at night. It is computed from how real air scatters sunlight. The sky is seen,
reflected, and lights the scene, in the normal renderer and with
[ray tracing](ray-tracing.md).

## Add one

In Studio, choose **Add → Light → Sun and Sky**. New projects and new 3D scenes have
one already. It is an entity with two components:

- **Directional Light** is the sun. `direction` is where its light goes, so the lower
  `y` is, the higher the sun stands. `intensity` is around 4 for a sunny day.
  Where it shines into dark places, use [auto exposure](post-processing.md) rather than more.
- **Atmosphere** is the air. It uses the scene's brightest Directional Light, wherever
  that is, and also colours its light: a setting sun turns red by itself. So leave the
  light white.

| Atmosphere | What more of it does |
| --- | --- |
| `air` | Paler days, redder sunsets. 0 is the black sky of space |
| `air_color` | The colour the air scatters. Red and yellow suit other planets |
| `haze` | A whiter horizon and a wider glow around the sun. Around 10 is a misty day |
| `haze_focus` | Keeps the glow closer to the sun |
| `ozone` | Bluer dusks |
| `sun_size` | A larger sun, in degrees. The real one has 0.53 |
| `sky_brightness` | More light from the sky compared with the sun, and so lighter shadows |
| `adaptation` | Brighter mornings and evenings, as eyes adapt to them. 0 is real, and dark |
| `night_color` | The light of the night sky. Add a dim Directional Light for a moon |
| `ground_color` | The ground beyond the scene, below the horizon |

The sky doesn't add mist between things. **Volumetric Fog** does that.

## Day and night from Lua

Put this on the entity with the sun:

```lua
return {
    properties = {
        minutes_per_day = { type = "number", default = 10.0 },
        hour = { type = "number", default = 8.0 },
    },

    update = function(self, dt)
        self.hour = (self.hour + dt * 24 / (self.minutes_per_day * 60)) % 24
        local angle = (self.hour - 6) / 12 * math.pi  -- rises at 6, sets at 18
        local direction = self.components.DirectionalLight.direction
        direction.x = -math.cos(angle)
        direction.y = -math.sin(angle)
        direction.z = -0.4
    end,
}
```

The sky is painted anew on the CPU each time the sun has moved by a fifth of a degree.
That takes a few milliseconds on all cores, and a sky at rest costs nothing.

## From Rust

Add `vetrace_atmosphere::AtmospherePlugin`, unless the game uses `vetrace_runtime`,
which has it. Then give an entity an `Atmosphere` and a `DirectionalLight`. See the
[crate](../vetrace_atmosphere/src/lib.rs) for an example.

The plugin fills the renderer's `EnvironmentCubemap`. Games that set their own sky
images there should not have an enabled `Atmosphere`.
