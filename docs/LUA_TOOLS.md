# Lua authoring tools

Games often need scripts that *make* content rather than run in the game:
placing generated actors in scenes, deriving collision from a model,
synthesizing sounds. Vetrace runs these as headless Lua tools, so a project
needs nothing beyond the engine and Lua.

```sh
cargo build --release -p vetrace_scripting_lua --bin vetrace-tool
vetrace-tool run <project> <script.lua> [args...]   # run a tool
vetrace-tool test <project> [dir]                   # run <dir>/*_spec.lua (default: tests)
```

A tool is a plain Lua 5.4 script. It gets the same project environment as
specs: relative paths in `io.open`, `dofile` and `loadfile` resolve against
the project root, and `Modules.require` serves project files and the
built-in `vetrace/` modules. It also gets these globals:

| Global | Calls |
|---|---|
| `Tool` | `args` (command-line arguments), `root`, `path(rel)`, `exists(path)`, `list(dir[, suffix])` (sorted names), `mkdir(path)` |
| `Scene` | `load(path)` and `save(path, doc[, { layout = "pretty" \| "lines" }])` through the engine's scene model. `save` validates the scene, writes atomically, and keeps the file's current layout unless asked. `normalize(doc)` returns a document as the engine would save it. |
| `Json` | `decode(text)`, `encode(value[, { pretty = true }])`, `null`, `object([t])`, `array([t])` |
| `Uuid` | `v4()`, `v5(namespace, name)` (deterministic ids), `URL`, `DNS` |
| `Wav` | `write(path, samples[, { rate =, channels = }])` with samples in -1..1 written as 16-bit PCM; `read(path)` returns samples and `{ rate, channels }` |
| `Gltf` | `read_glb(path)` returns the glTF JSON and the binary chunk (a Lua string, read with `string.unpack`); `write_glb(path, json, bin)` |
| `Image` | `info(bytes)` returns width, height and whether the image has an alpha channel; `resize(bytes, max_size[, { format = "png" \| "jpeg", quality = 88 }])` scales the longest side down to `max_size` and returns the new bytes, width and height |

`Modules.require("vetrace/tools/gltf.lua")` builds on `Gltf` and `Image` to
slim down models: `compact(doc, bin[, replacements])` drops unreferenced
accessors, buffer views, textures, images and samplers and repacks the
binary chunk; `prune_textures(doc)`, `drop_morph_targets(doc)`,
`strip_extension(doc, name)` and `shrink_textures(doc, bin[, { max_size,
jpeg_quality }])` (images only opaque materials use become JPEG) do one job
each. Pair it with `vetrace/humanoid.lua`'s `Humanoid.from_vrm(doc)` to read a
VRM file's bone names.

`Modules.require("vetrace/tools/level_kit.lua")` assembles a level from a
modular kit with one GLB per piece. `LevelKit.new({ folder, scale })` reads
`<folder>/<name>.glb` on demand, bakes node transforms and embeds
external textures. `kit:place(name, { x, y, z, yaw, scale })` returns the
placed piece's world bounds `{min_x, min_y, min_z, max_x, max_y, max_z}`,
ready for collision layouts. `kit:write(path, { chunk, name })` merges every
placed piece into one mesh per material per square chunk (default 32 m), so
thousands of pieces draw in a handful of calls and still cull and shadow by
chunk.

`Modules.require("vetrace/tools/files.lua")` makes pictures and models out of nothing.
`Files.png(size, paint)` and `Files.jpeg(size, paint[, quality])` ask `paint(u, v)` for the
color of each pixel, `Files.waves` is noise that can repeat, and `Files.heights` and
`Files.bumps` turn heights into a normal map. `Files.mesh()` is put together from
`:surface`, `:face`, `:box`, `:point`, `:triangle` and copies of other meshes with `:add`,
and `Files.glb()` writes meshes with their materials to a `.glb`. The
[winter cabin](../examples/winter_cabin/README.md) is made with it.

JSON keeps the difference between `{}` and `[]`, and keeps `null`. Decoded
objects and arrays remember their kind, `Json.null` stands for `null`, and
`Json.object()` / `Json.array()` mark tables a tool builds. An unmarked table
is an array when its keys are exactly `1..n` (so `{}` is an array) and an
object otherwise. Objects are written with sorted keys, so output is
deterministic.

## Editing scenes

`vetrace/tools/scene.lua` has the helpers most scene tools need:

```lua
local Edit = Modules.require("vetrace/tools/scene.lua")
local doc = Scene.load("assets/scenes/arena.vscene")
local lamps = {}
for i = 1, 4 do
    lamps[i] = Edit.node(Uuid.v5(Uuid.URL, "my-game/lamp/" .. i), "Lamp " .. i, {
        translation = { i * 2, 3, 0 },
        components = { Edit.component("vetrace.render.point_light", { intensity = 4, range = 6 }) },
    })
end
Edit.replace_roots(doc, Edit.named("Lamp "), lamps, "end")
Scene.save("assets/scenes/arena.vscene", doc)
```

| Helper | Does |
|---|---|
| `node(id, name, { translation, rotation, scale, components, children })` | A scene node |
| `component(type, data)` | A component (`nil` data is written as `null`) |
| `replace_roots(doc, match, nodes[, "start" \| "end"])` | Swap the matching roots for `nodes`, where the first match was, or at the start or end if none matched |
| `set_component(node, type, data)` | Replace that component's data in place, or append it |
| `named(prefix, ...)`, `find(doc, name)`, `walk(doc, fn)`, `get_component(node, type)` | Find nodes and components |
| `yaw(radians)`, `assign(t, values)`, `copy(value)` | Small utilities (`copy` keeps JSON markers) |

Use `Uuid.v5` with a fixed namespace for ids, and edit in place, so running a
tool twice leaves the scene unchanged. A project can then keep a test that
runs its tools on a copy and compares the result with the committed assets;
Last Lantern does this in `vetrace_runtime/tests/last_lantern.rs`.

## Screen-space UI

`vetrace/tools/ui.lua` builds UI nodes from pixel rects on a 1280x720 design
viewport, measured from the anchor's corner (`{ 0, 0 }` is top-left):

```lua
local Ui = Modules.require("vetrace/tools/ui.lua")
local ui = Ui.builder("my-game/menu/", { anchor = { 0, 0 }, z = 60 })
local nodes = {
    ui:panel("Menu card", { 500, 60, 740, 600 }, { background = { .05, .06, .07 } }),
    ui:label("Menu title", { 530, 96, 680, 40 }, { font_size = 30 }),
    ui:button("Menu play", { 56, 290, 320, 42 }, { color = { .35, .2, .11 } }),
}
Edit.replace_roots(doc, Edit.named("Menu "), nodes, "end")
```

`builder(prefix, defaults)` sets the id namespace and default options
(`anchor`, `z`, `font_size`, `text_color`, `border_color`, `corner_radius`).
`panel`, `label` and `button` take a name, a `{ x, y, width, height }` rect
and options. Widgets start hidden unless `visible = true`; show them at
runtime with `vetrace/ui/widgets.lua`. A label with `wrap = true` gets the
`vetrace.ui.text_wrap` marker, so its text wraps at the rect width from the
rect's top instead of staying on one centred line. Last Lantern's main menu
and match HUD are built with `tools/add_main_menu.lua` and
`tools/add_match_hud.lua`.

## From Rust

`vetrace_scripting_lua::tool::run(root, script, args)` runs a tool and
returns the error that stopped it, if any. The WAV and GLB encoders are also
public (`encode_wav`, `decode_wav`, `split_glb`, `join_glb`).

Scene files can be saved in two layouts that load the same way:
`SceneLayout::Pretty` (indented, the editor's default) and
`SceneLayout::RootPerLine` (compact, one root actor per line). Use
`vetrace_scene::save_scene_file_with_layout` to pick one and
`SceneLayout::detect` to keep a file's current layout.
