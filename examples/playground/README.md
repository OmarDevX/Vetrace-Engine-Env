# Vetrace playground

Everything the engine can do, in one place: to show it, to try settings, and to see
whether something broke.

```bash
cargo run --release -p vetrace_player -- examples/playground
```

Or open this folder in Studio and press Play. The scene can be looked at and changed
there like any other.

| Key | |
| --- | --- |
| W A S D, mouse, Shift, Space | Walk, look, run, jump |
| E | What the booth offers, such as launching a rocket |
| [ ] | Previous and next booth |
| T | A tour through all of them, by itself. For videos, H hides the texts |
| Tab | A menu with every booth, every setting, and the checks |
| 1 to 9, 0, N | Ray tracing, DLSS quality, caustics, remembered light, bloom, dark corners, screen reflections, cartoon look, colors, quality, time of day |

## The booths

| | | | | |
| --- | --- | --- | --- | --- |
| 1 Materials | 2 Shapes and models | 3 Textures | 4 Mirrors | 5 Glass |
| 6 Things that fall | 7 Forces and joints | 8 Walking | 9 Animation | 10 Many things |
| 11 Ready-made particles | 12 Own particles | 13 Own shaders | 14 Cameras and screens | 15 Cartoon look |
| 16 Fog | 17 2D | 18 Sound | 19 Scripts | 20 Network |
| 21 Lamps | 22 Things that glow | 23 Caustics | 24 Light that bounces | 25 Interface |

The last row is in a dark hall. Booths 4, 5, 23 and 24 are at their best with ray tracing.

## Checks

The playground tests itself while it runs, for example whether the pendulum swings, the
robot gets up the stairs and the network client follows its host. The line at the right
turns red if something is broken, and the menu says what. `cargo test` does the same
without a window:

```bash
cargo test -p vetrace_runtime --all-features --test playground
```

Checks can't see, so walk through or watch the tour after changes to rendering.

## Changing it

- `tools/build_scene.lua` writes the scene, `tools/build_assets.lua` the pictures, models
  and sounds:

  ```bash
  cargo run --release -p vetrace_scripting_lua --bin vetrace-tool -- run examples/playground tools/build_scene.lua
  ```

- `assets/scripts/layout.lua` lists the booths.
- `assets/scripts/booths/<id>.lua` is what happens at one, with its checks.

For a new booth, add it to the list, add a function of that name to `Booths` in
`build_scene.lua`, and a script if something should happen there.

## Not in here

Baked light, pathfinding, mods and the map builder are only for Rust games or need tools
of their own, so projects can't show them.

## Credits

The hero is a character of [KayKit's Adventurers pack](https://github.com/KayKit-Game-Assets/KayKit-Character-Pack-Adventures-1.0)
by Kay Lousberg (CC0, see `assets/models/KayKit-CC0.txt`). Everything else is made by
`tools/build_assets.lua`.
