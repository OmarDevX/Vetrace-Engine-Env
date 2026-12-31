# Winter cabin

A log cabin in the snow on Christmas Eve, to walk around in. The snow is real: feet leave
prints, snowballs leave holes, and large ones grow while you roll them. See
[Snow](../../docs/snow.md) for how to get that into your own scenes.

```bash
cargo run --release -p vetrace_player --features raytracing -- examples/winter_cabin
```

For DLSS, use `--features dlss` as in [ray tracing](../../docs/ray-tracing.md). It starts with
the best of them that the computer has.

| Key | |
| --- | --- |
| W A S D, mouse, Shift, Space | Walk, look, run, jump |
| Click | Throw a snowball |
| E | Open and close the door |
| 1 | Ray tracing: off, denoised, DLSS |
| 2 | Time: evening, night, morning, day |
| 3 | Snowfall: light, heavy, none |
| 4 | Mist: off, thin, thick |
| 5 | Depth of field: off, like a camera, strong. It focuses on what is in the middle |
| 6 | Motion blur: off, like film |
| H, Esc | Hide the texts, quit |

Walk into the three large snowballs to roll them.

## Changing it

Everything is made by small Lua tools, so nothing needs a license: every picture, every
branch of the trees and every sound.

| Tool | Makes |
| --- | --- |
| `tools/world.lua` | The heights of the ground, the river, and where trees may grow. The others use it |
| `tools/build_textures.lua` | Pictures of wood, stone, bark, wool, snow and so on, with their bumps |
| `tools/build_forest.lua` | The ground, the ice, the spruces and the rocks |
| `tools/build_cabin.lua` | The cabin with its furniture, the bridge, the snowman and all other things |
| `tools/build_sounds.lua` | The sounds, and a music box |
| `tools/build_scene.lua` | The scene, with its lights and particles |

```bash
cargo run --release -p vetrace_scripting_lua --bin vetrace-tool -- run examples/winter_cabin tools/build_scene.lua
```

All of them together take less than a minute. `assets/scripts/cabin.lua` is the game itself.

Spruces in the distance are simple ones with about 7,000 triangles. The detailed ones, with
up to 90,000, only stand where you can get close.
