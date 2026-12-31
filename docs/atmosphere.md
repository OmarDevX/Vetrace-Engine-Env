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

The sky doesn't add mist between things. Fog does that.

## Fog and light shafts

The component **Volumetric Fog**, on anything in the scene, fills the air of all of it.
Lights shine into it: the sun leaves shafts below windows and between trees, and lamps have
a glow around them or a beam.

| | |
| --- | --- |
| `enabled` | Off is clear air |
| `density` | How much there is. With 0.01, two thirds of the light of things 100 meters away are lost, and with 0.1 at 10 meters |
| `color` | The color, and how much light it turns towards the camera |
| `anisotropy` | How much brighter it is when looking towards the light, from 0 to 1. Real mist has about 0.7 |

The sky counts as 100 meters away, so thick fog hides it.

The normal renderer only has shadows of the sun, so lamps shine through walls into fog as
they do onto things. Sunny fog behind a thin wall also shows through a bit, as faint
stripes. It also gives fog a glow of its own, even in the dark, in place of
light from the sky and the surroundings. With [ray tracing](ray-tracing.md), everything has
shadows, and fog is only as bright as the light that reaches it, also from glowing
materials, the sky and bright walls. So dark places are darker than without.

Fog is lit in 160 by 90 by 64 cells up to 100 meters from the camera, so shafts are soft,
and those of thin things such as wires don't show. It takes a few frames to follow lights
that change suddenly. What other cameras film has fog without shafts, and so has what is
further away.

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
