# Ray tracing

Games can trace light with the graphics card's ray tracing hardware: real
reflections, soft shadows, glass, and light that bounces between surfaces. Existing
scenes work without changes. This page is about projects made with Studio. For Rust
games, and for how it works, see [`vetrace_raytracing`](../vetrace_raytracing/README.md).

## Turn it on

In Studio, open **Project → Rendering → Ray tracing**, or write it in
`project.vetrace.toml`:

```toml
[rendering]
ray_tracing = "denoised"
```

| Value | In Studio | Meaning |
| --- | --- | --- |
| `off` | Off | The normal renderer |
| `denoised` | On | Ray traced, with the engine's own denoiser |
| `dlss` | On, with DLSS | Ray traced, denoised and upscaled by NVIDIA DLSS where it is available, and as `denoised` elsewhere |

It needs a graphics card and driver with Vulkan ray queries, such as an NVIDIA RTX
card or an AMD RX 6000 or newer. Other computers show the game with the normal
renderer, so light your scenes in a way that works for both.

**Ray tracing** in Studio's toolbar shows the scene that way while you edit: with DLSS,
or with the engine's own denoiser, as players without DLSS see it. This is only for the
editor. The project's setting decides how the game looks, also when you press Play.

Light that only bounces into a room is much dimmer than sunlight. If a scene is dark, add
**Post Processing** with [auto exposure](post-processing.md#exposure) instead of a
stronger sun.

## DLSS quality

With DLSS, only part of the picture is ray traced, and DLSS makes up the rest. **DLSS
quality** says how much, in a project under **Project → Rendering**, or for Studio's own
view in the **Ray tracing** menu:

| Value | Traced of the width and height | Rays, compared with `quality` |
| --- | --- | --- |
| `quality` | 67% | all |
| `balanced` | 58% | three quarters |
| `performance` | 50% | a little over half |

```toml
[rendering]
ray_tracing = "dlss"
dlss_quality = "balanced"
```

The less is traced, the faster and the softer, most of all in fine details and in motion.
Larger windows can do with less.

## Faster bounced light

Following light from surface to surface takes most of the time in large scenes. With
**Remember bounced light**, surfaces remember how much light falls on them, and light is
only followed until it reaches one that does. That is faster, and rooms get a little
brighter, since light can bounce any number of times. Fog is lit that way too.

- in a project under **Project → Rendering**, or as `light_cache = true` below
  `ray_tracing`,
- for Studio's own view in the **Ray tracing** menu.

In return, bounced light can take about half a second to follow objects that move and
lights that change a little; when most of the light in a scene goes on or off, it
follows at once. It can also spread a few centimetres along the floor under a wall. What
lamps and the sun light directly, and what mirrors show, stays exact.

## Where the time goes

A player that is built with `profiler` can print what each frame takes, every five seconds:

```bash
cargo build --release -p vetrace_player --features dlss,profiler
target/release/vetrace-player --profile my_game
```

First comes the graphics card, with an average for every part of the picture, such as
`paths`, `fog soft light`, `dlss` or `depth of field`. What the processor does follows.
The averages are of the last 180 frames, so wait a few seconds after you change something.

## Glass and caustics

Glass is a material with **Is Glass** ticked. Set its roughness to 0 to make it clear;
`base_color` tints it, `ior` is how strongly it bends light (1.5 for glass, 1.33 for
water), and **Thin Glass** is for windows that are a single sheet. The normal renderer
only draws it see-through, without bending what is behind it.

Light that glass or polished metal focuses, such as the bright spot under a glass ball,
is called a caustic. It is experimental, and off unless you ask for it:

- in a project under **Project → Rendering → Caustics**, or as `caustics = true` below
  `ray_tracing`,
- for Studio's own view in the **Ray tracing** menu.

Glass shadows are only tinted without it. With it, they are dark where light doesn't
arrive and bright where it gathers. It works with the sun, point and spot lights that
cast shadows, and glowing objects. Each frame, 262,144 rays of light are followed from
them, shared by up to 64 glass and metal objects, so it looks best with a few of them.
The more there are, the blurrier it gets.

## Lua

```lua
Rendering.set("ray_tracing", "denoised")  -- or "off", "dlss"
```

| Key | Values |
| --- | --- |
| `ray_tracing` | `off`, `denoised` or `dlss`. `reference` keeps refining a picture in which nothing moves, for a photo mode, and has a real lens for [depth of field](post-processing.md#depth-of-field) |
| `dlss_quality` | `quality`, `balanced` or `performance`, see [above](#dlss-quality) |
| `light_cache` | `true` or `false`, see [above](#faster-bounced-light) |
| `caustics` | `true` or `false`, see [above](#glass-and-caustics) |
| `ray_tracing_support` | The best mode this computer has: `off`, `denoised` or `dlss`. Read-only, and `nil` until the first frame has been drawn |

A settings menu can use the second to offer only what works. A mode the computer
lacks is not an error: it falls back as described above.

## DLSS

DLSS traces fewer than half of the pixels and fills in the rest, which is faster and
leaves less noise. It works on NVIDIA RTX cards and has only been tested on Linux.

NVIDIA's SDK is not part of this repository, so the player and Studio have to be
built with it once. You need [the SDK](https://github.com/NVIDIA/DLSS) (tested with
310.9.1), the Vulkan headers, and clang:

```bash
git clone --depth 1 --branch v310.9.1 https://github.com/NVIDIA/DLSS.git ~/sdk/DLSS
export DLSS_SDK=$HOME/sdk/DLSS VULKAN_SDK=/usr

cargo build --release -p vetrace_player --features dlss
cargo build --release -p vetrace_studio --features dlss
```

Then start `target/release/vetrace-studio`. It plays games with the player beside it.

`VULKAN_SDK` names the directory whose `include` holds the headers. Keep `DLSS_SDK`
set when you start Studio or the player, since that is where they find the library.

### Shipping a game with DLSS

[Export](BUILD_EXPORT.md) with a player that was built as above, and with `DLSS_SDK`
set. The export then puts NVIDIA's two libraries next to the game and the SDK's license into `licenses/`.
`DLSS_SDK` is not needed to play it; to be sure, start the exported game once in a
terminal without it (`env -u DLSS_SDK ./My-Game`). If the library is missing, it says
so there.

NVIDIA's license allows this for games, under conditions. Read
[the license](https://github.com/NVIDIA/DLSS/blob/v310.9.1/LICENSE.txt) yourself before
you publish; among other things it asks you to

- [tell NVIDIA](https://developer.nvidia.com/sw-notification) before a commercial release,
- credit DLSS with NVIDIA's marks on a splash screen and in the game's credits and
  about box, if it has them,
- include the notices from sections 9.5 and 9.6 of `doc/DLSS_Programming_Guide_Release.pdf`,
- ship only the libraries from `rel`, not those from `dev`.

The first time a game uses DLSS, NVIDIA's library looks for newer models on NVIDIA's
servers. Without the libraries the game still runs, with the engine's own denoiser.
