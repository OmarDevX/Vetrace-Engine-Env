# Effects lab

A small place to look at fog, light shafts, depth of field, motion blur and colors, and at
what they cost.

```bash
cargo run --release -p vetrace_player --features raytracing -- examples/effects_lab
```

For DLSS, use `--features dlss` as in [ray tracing](../../docs/ray-tracing.md).

| Key | |
| --- | --- |
| V | Next view: light shafts, a dark room, towards the sun, lamps far away, a fan, and following a ball |
| W A S D, E Q, mouse, Shift | Fly, up and down, look, faster |
| 1 | Ray tracing: off, denoised, DLSS, reference. In reference mode nothing moves, and the picture gets cleaner while you stand still |
| 2 | Fog: thick, thin, off |
| 3 | Light: day, evening, night with a spot light |
| 4 | Depth of field: off, like a camera, strong |
| 5 | Focus: on what is in the middle, or where it was |
| 6 | Motion blur: off, like film, strong |
| 7 | Things move or stand still |
| 8 | Exposure: auto, fixed, and fixed but 3.5 times as bright, for the dark room with ray tracing |
| 9 | Tone mapping: ACES, neutral, Reinhard, off |
| 0 | Colors: as they are, warm, cold, strong, faded, black and white |
| H, Esc | Hide the texts, quit |

Good combinations with ray tracing: the dark room in the evening, the first view at night,
and the lamps with strong depth of field and no fog.

`tools/build_scene.lua` writes the scene:

```bash
cargo run --release -p vetrace_scripting_lua --bin vetrace-tool -- run examples/effects_lab tools/build_scene.lua
```
