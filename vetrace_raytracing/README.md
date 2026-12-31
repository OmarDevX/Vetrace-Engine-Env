# vetrace_raytracing

Hardware ray traced path tracing for Vetrace, as an optional plugin. A Rust game
that does not add it does not compile or ship it.

```toml
[dependencies]
vetrace_raytracing = { path = "../vetrace_raytracing" }
```

```rust
AppBuilder::new()
    .add_plugin(RenderPlugin::new())
    .add_plugin(RaytracingPlugin::default())
```

Projects made with Studio turn it on in their settings; see
[docs/ray-tracing.md](../docs/ray-tracing.md). `vetrace_runtime` adds the plugin with
its `raytracing` feature, which the player and Studio have by default.

Try it:

```bash
cargo run --release -p vetrace_raytracing --example path_traced_room
```

Fly with WASD and the mouse. R switches between path tracing and the normal
renderer, V between the view modes, and M starts and stops the
rolling ball and the tumbling box. An overlay
shows the frame rate and the GPU time of each pass. The top of
`examples/path_traced_room.rs` lists the remaining keys and flags.

To fly around your own glTF models, name them, each with an optional position:

```bash
cargo run --release -p vetrace_raytracing --example gltf_viewer -- \
    Sponza.gltf DamagedHelmet.glb@-1.6,1.45,-0.2 --denoised
```

The arrow keys move the sun. The top of `examples/gltf_viewer.rs` lists the rest.

`--example sprites` shows trees, smoke and a fire made of `Sprite3D`s, and
`--example particles` a campfire, sparks and explosions.

## Requirements

- A GPU and driver with Vulkan ray queries (`VK_KHR_ray_query`), such as an RTX
  card or an AMD RX 6000 or newer. Integrated RDNA 2 and newer also work, but slowly.
- On a laptop with two GPUs, `RenderSettings::adapter_preference` picks which one
  is used. The default asks for the faster one.

Without support, including in the browser, the plugin prints one line and the
normal renderer keeps running. `RaytracingStats::status` reports which case applies.

## Settings

Change the `RaytracingSettings` resource at any time.

| Field | Default | Meaning |
| --- | --- | --- |
| `enabled` | `true` | Off returns to the normal renderer |
| `mode` | `Reference` | `Reference` accumulates until something changes, `Denoised` filters one sample a frame and stays usable in motion, `Raw` shows one sample with no history, `Dlss` is described [below](#dlss-ray-reconstruction) |
| `dlss_quality` | `Quality` | In `Dlss` mode, how much is traced: two thirds of the output's width and height, 58 percent (`Balanced`) or half (`Performance`) |
| `dlss_view` | `Output` | In `Dlss` mode, shows one of DLSS's input textures instead |
| `samples_per_frame` | 1 | Paths per pixel each frame |
| `max_samples` | 4096 | Stop refining here, 0 never stops |
| `max_bounces` | 6 | Bounces after the first hit |
| `firefly_clamp` | 10.0 | Limits very bright bounced samples, 0 is unbiased |
| `sky_light` | 1.0 | How much the sky or background lights the scene |
| `sun_angular_radius` | 0.005 | Softness of directional light shadows, in radians |
| `light_radius` | 0.05 | Softness of point and spot light shadows, in world units |
| `force_light_shadows` | `false` | Trace shadows even for lights with `ShadowMode::None` |
| `light_cache` | `false` | [Remember bounced light](#light-cache) between frames |
| `caustics` | `false` | Experimental: follow light [through glass and off polished metal](#caustics) |
| `photons` | 262144 | Rays of light for that each frame |

`RaytracingStats` reports the traced size and, on GPUs with timestamp queries,
the GPU time of the trace, resolve, denoiser and DLSS passes. With the `profiler`
feature the plugin also reports its CPU work and those passes to
`vetrace_profiler`.

## Light cache

With `light_cache`, a hash grid in world space remembers how much light falls on
surfaces. Paths that rough surfaces have scattered look the next surface up in it and
end there. Up to a quarter of them go on, to keep the cells up to date, and tell them
what they found. That includes what they looked up in other cells, so light bounces on
from frame to frame, beyond `max_bounces`.

- Cells are about a 64th of the screen's height wide at any distance, and are only read
  by rays that have spread wider than about a quarter of that. Mirrors, polished
  surfaces and the first bounce's contact shadows are traced as before.
- A cell needs 8 samples before it is read, and keeps 97% of them from one frame to the
  next, less while lights change.
- Cells hold the light on a white surface, so textures keep their detail.
- Metal is never looked up, even when it is rough: what it reflects depends on where the
  light comes from. Paths go on from it as before.
- `Reference` and `Raw` never use it.

## Caustics

Paths start at the camera and practically never find a small lamp through curved glass.
With `caustics`, light is also followed the other way (photon mapping): from the lights
at each object that focuses it, which is solid glass, or metal with a roughness below
0.2, and through or off that to the first other surface. There a hash grid in world
space collects it, in cells two pixels wide or, where few photons arrive, larger.
Diffuse surfaces look their light up in it, also when seen in mirrors and through glass,
and that glass then stops ordinary shadow rays.

- Photons learn which part of an object sends light to something near the camera, and
  most go there. Otherwise a mirror floor would send nearly all of them into the sky.
- In motion, the grid keeps half of the previous frame's light, to have less noise.
  `Reference` averages separate frames instead, and shows finer detail.
- `caustics.rs` shares `photons` among the lights and objects, up to 256 pairs of
  them. Light through glass that is left out is missing.
- Photons stop at the first surface that is not glass or polished metal. From there,
  paths take over.
- Only diffuse surfaces show caustics, not highlights on glossy ones.

`path_traced_room` shows them with the C key or `--caustics`.

## Data for denoising

`PathTracer::gbuffer_buffer` holds the surface behind each pixel centre: normal,
view depth, roughness, albedo, an object ID that stays with the entity, and the
motion since the previous frame, from the camera, the object, and skinning. It
is written when a new image starts, so every frame in raw and denoised mode.

`PathTracer::signal_buffer`, written in raw and denoised mode, splits the frame's light into
diffuse (divided by albedo), specular with its travel distance, and directly
seen emission and sky. `diffuse * albedo + specular + emission` is the pixel
before fog.

For glass in raw mode, the G-buffer describes the pane itself and marks its object
ID, and all light through it counts as specular. A blended surface is in the
G-buffer and depth output when it is more than half opaque there.

In denoised mode the first hit on glass or a near-perfect mirror is followed to
the first rough surface, and the G-buffer describes that one, with virtual depth
and motion (primary surface replacement). Ray differentials tell where it was seen in
the previous frame, also when the glass or mirror is curved or moves itself. The same
goes for what shiny surfaces and glass reflect, which takes one more ray there. Glass traces its reflection and its
refraction separately: the reflection is in the specular signal and the light
through the pane in the diffuse one. The depth given to the engine stays that of
the glass itself.

Of blended surfaces that the camera looks through, the first four each get a path of
their own, added up by how much they cover, and their colors are blended into the
G-buffer's. Picking one at random, as in the other modes and beyond the fourth, is noise
that blurs their edges in motion. Particles are always picked at random.

## Denoiser

`RaytracingMode::Denoised` follows SVGF: reproject the previous frames' light,
filter it with an edge-aware a-trous wavelet guided by the noise left, then
multiply the albedo back and apply temporal anti-aliasing. History is dropped on
a resize, a camera jump, or `PathTracer::reset_history`.

- **History length.** It grows to 96 frames where nothing changes, and stays near
  8 where new samples drift away from it, under moving objects' shadows, or when
  lights change. A first pass checks for that once per 8x8 block of pixels.
- **Reflections** are reprojected to where the reflected surface appeared, also in
  curved mirrors. On glossy surfaces the filter widens with
  roughness and distance, and lone bright samples are clamped.

What still differs from the reference:

- Soft shadows of moving objects arrive a few frames late.
- Glossy reflections are softer, especially while the camera moves.
- Faint low-frequency blotches show on dimly lit surfaces.

`cargo run --release -p vetrace_raytracing --example denoise_capture -- DIR`
renders what reference and denoised mode show while nothing moves, during motion
and camera movement, as a light switches off, and as the ball passes behind the
glass, each next to a converged reference. It prints the mean difference, the
difference between block averages (stains), the flicker and the glass sparkle.

## DLSS Ray Reconstruction

`RaytracingMode::Dlss` traces at two thirds of the output size and lets NVIDIA's
DLSS Ray Reconstruction denoise and upscale the result (its "quality" ratio,
1280x720 for 1920x1080; `dlss_quality` has others). It is optional, behind the `dlss` feature, which is off
by default.

To build it you need the [DLSS SDK](https://github.com/NVIDIA/DLSS) (tested with
310.9.1), the Vulkan headers, and clang for the bindings. `DLSS_SDK` points at the
SDK and `VULKAN_SDK` at the directory whose `include` holds the headers:

```bash
DLSS_SDK=$HOME/sdk/DLSS VULKAN_SDK=/usr cargo run --release \
    -p vetrace_raytracing --features dlss --example path_traced_room -- --dlss
```

`DLSS_SDK` is also read **when the program runs**: NVIDIA's library is loaded from
`$DLSS_SDK/lib/Linux_x86_64/rel` (`Windows_x86_64` on Windows), or from beside the
program. Shipping it with a game is subject to the SDK's license; see
[Shipping a game with DLSS](../docs/ray-tracing.md#shipping-a-game-with-dlss). Only Linux has been tested.

Without a supported GPU and driver (an NVIDIA RTX card on Vulkan), or without the
library, the mode draws as `Denoised` and prints why. `RaytracingStats::dlss`
says which case applies.

**Update check.** The first time the mode is used in a run, the `dlss_wgpu` crate
starts a background thread that asks NVIDIA's library to look for newer DLSS
models for Super Resolution and Ray Reconstruction (`NVSDK_NGX_UpdateFeature`),
which contacts NVIDIA's servers. The crate has no switch for it. A program that
never selects the mode does not start it.

The `dlss-stub` feature builds with `dlss` on and no SDK, leaving DLSS out, for
checks that turn every feature on (`cargo check --all-features`).

`--view N` in the example, or the N key, shows the inputs: noisy colour, diffuse
and specular albedo, normals, roughness, depth, motion, specular motion and
responsivity. Glass and mirrors give DLSS the denoiser's guides, which describe what is
seen in them. Metal with a roughness below 0.2 gives it the depth and motion of what it
reflects, because DLSS hardly minds the specular motion there, and things that move in a
still reflection would leave a trail.

Responsivity is where a shadow has just come or gone. Nothing on the surface moved, so
without it DLSS would keep the old light for a while, as a trail. The border itself is
left out, because it needs the earlier frames to be smooth. The mask only works
with preset F, which current versions of DLSS use by default.

Measured at 1920x1080 output on the machine below, against a converged reference
(higher PSNR and SSIM are closer to it):

| Scene | | Denoised | DLSS |
| --- | --- | --- | --- |
| Room, still | PSNR / SSIM | 39.3 / 0.972 | 41.7 / 0.974 |
| Room, moving | PSNR / SSIM | 35.0 / 0.967 | 38.5 / 0.972 |
| Town, still | PSNR / SSIM | 40.4 / 0.982 | 41.7 / 0.984 |
| Town, moving | PSNR / SSIM | 38.5 / 0.978 | 40.0 / 0.982 |
| Room, moving | fps | 33 | 68 |
| Room, moving | GPU: trace + denoise or DLSS | 17.3 + 12.6 ms | 8.2 + 5.4 ms |
| Town, moving | fps (1% low) | 27 (8) | 53 (43) |
| Town, moving | GPU: trace + denoise or DLSS | 23.7 + 10.7 ms | 10.2 + 5.2 ms |

The room's quality was measured on 2026-12-29 and its speed on 2026-12-30, with references of 4096 samples and the ball, the
tall box and the camera moving. The town, Last Lantern's menu scene, was measured on
2026-12-25 and has not been since. Outlines drawn by custom shaders are
rasterized at the output resolution over depth traced below it, so they are a
little more stair-stepped at object edges than in `Denoised` mode.

## Performance

The example room on an RTX 4050 Laptop GPU (NVIDIA 620.85, Vulkan, release
build), one sample per pixel and six bounces, 1470 frames a run, on 2026-12-30. Runs
vary by about 1% with the driver's shader cache off (`__GL_SHADER_DISK_CACHE=0`). With
it on, the same program can be a quarter faster or slower, depending on what is cached.

| Size | Scene | Mode | fps | Path trace | Resolve |
| --- | --- | --- | --- | --- | --- |
| 1280x720 | still | reference | 183 | 5.28 ms | 0.05 ms |
| 1280x720 | camera and object moving | reference | 164 | 5.77 ms | 0.13 ms |
| 1280x720 | still | raw | 156 | 6.13 ms | 0.14 ms |
| 1280x720 | camera and object moving | raw | 154 | 6.10 ms | 0.14 ms |
| 1920x1080 | still | reference | 81 | 11.76 ms | 0.31 ms |
| 1920x1080 | camera and object moving | reference | 74 | 12.83 ms | 0.34 ms |
| 1920x1080 | still | raw | 71 | 13.59 ms | 0.33 ms |
| 1920x1080 | camera and object moving | raw | 70 | 13.57 ms | 0.33 ms |

Denoised mode at 1920x1080 with the camera and an object moving runs at about 33
fps: 17.3 ms of path tracing and 12.6 ms of denoising. At 1280x720 it runs at 72
fps. Add `--denoised` to measure.

Raw mode does what a denoised frame will need before filtering: it rewrites the
G-buffer and splits the lighting every frame. Before motion data existed,
reference mode ran at 191 and 188 fps (720p, still and moving) and 87 and 84 fps
(1080p).

To repeat a row, with `--pan --moving` for the moving ones and `--raw` for raw:

```bash
__GL_SHADER_DISK_CACHE=0 cargo run --release -p vetrace_raytracing --example path_traced_room -- \
    --immediate --width 1920 --height 1080 --frames 1500
```

## What it renders

Existing scenes work without changes: primitives, glTF and skinned meshes, all
material textures, alpha cutout and blending, directional, point, and spot lights,
sky cubemaps, fog, exposure, and tone mapping.

- **Emissive materials light the scene.** `EmissiveLightEmitter` point lights are
  ignored, since the surface itself is traced. Rays aim at up to 262,144 glowing
  triangles, brightest first, and objects with the same mesh count only once. Anything
  past that leaves dots, since rays only find it by chance.
- **Lights follow their `shadow_mode`**, and `ShadowMode::None` is the default. Point
  and spot lights set to `Hard` or `Soft` cast traced shadows here even though the
  normal renderer only shadows directional lights.
- **`Material::is_glass`** refracts using `ior`. A `Plane`, a `Quad`, or a mesh whose
  material sets `thin_glass` is a thin pane, which does not bend what is behind it.
- **glTF glass and lamps** are imported: transmission, index of refraction, emissive
  strength, and texture transforms. A model counts as solid glass when its material
  has a volume thickness or its shape is closed, and as a thin pane otherwise.
- **`Sprite3D`** and particles are traced as textured quads that light, shadow and
  reflect like anything else, except that soft glowing ones cast no shadow. Outside reference mode, soft (`Blend`) sprites such as smoke are
  drawn over the traced image by the normal renderer instead, because tracing them
  leaves grain. Shadows, reflections and the light they give off stay traced.
- **Custom shader objects** are still rasterized on top of the traced image.
  Reflections and shadows see their standard `Material`.
- **Depth of field** (`PostProcessing::depth_of_field`) starts each path from a random
  point on a lens, in reference mode only. The denoiser and DLSS are guided by a sharp
  picture, so the engine blurs theirs afterwards. In reference mode, custom shader
  objects, which are drawn on top, stay sharp.
- **Fog** (`VolumetricFog`) is lit in the engine's `FogVolume`, a grid of cells in front of
  the camera. Each cell gets shadow rays to the directional lights, to one lamp and one
  glowing surface picked at random, and a ray that looks for light from the surroundings.
  It keeps most of its light from frame to frame, and cells that have just come into view
  look four times. Light from glowing surfaces and the surroundings is shared with the
  cells beside, which hides noise, while that of lamps and the sun keeps its shape.
  Reference mode does none of that and averages the pictures instead. Cells that a wall
  cuts only look in front of it, so that light on its other side doesn't shine through.
  The time all that takes doesn't depend on the size of the picture.
- **Baked lighting, reflection probes, and ambient occlusion** are not used,
  because the path tracer computes those effects.

## Limits

- In reference mode the image is noisy while anything moves and sharpens once it
  stops. Denoised mode trades that noise for some blur and lag; see below.
- Billboards and particles turn towards the main camera, so a mirror can show one
  from the side. The light they give off does not depend on where the camera is.
- The toon shading settings are ignored.
- The flat ambient light of the normal renderer is replaced by light from the sky or
  background colour, so scenes with a dark background come out darker. Raise
  `sky_light` or add lights.
- Skies are only sampled by bounced rays, so a small bright sun painted into an HDR
  cubemap is noisy. Use a `DirectionalLight` for the sun.
- Without `caustics`, light through glass is approximated by tinted shadows. Paths do
  find the light that glowing objects send off metal.

- glTF transmission textures are not read, and a material is either glass or not:
  from a `transmissionFactor` of 0.5 it is. Clearcoat, sheen, iridescence and the
  colour that thick glass absorbs (`attenuationColor`) are ignored.
- All textures of a glTF material share the placement of its first texture. The
  loader prints a warning when its colour, roughness and emission textures disagree.

## Layout

| File | Contents |
| --- | --- |
| `plugin.rs`, `settings.rs` | Plugin, settings, and statistics |
| `extension.rs` | Connects to `vetrace_render::RenderExtension` |
| `path_tracer.rs` | Frame logic, usable without a window |
| `pipelines.rs` | Pipelines and bind groups |
| `light_cache.rs`, `shaders/light_cache.wgsl` | Remembered light: the cells, reading and teaching them |
| `caustics.rs`, `shaders/caustics.wgsl` | Which photons to send, and following them |
| `denoise.rs`, `shaders/denoise.wgsl` | Denoiser buffers and passes |
| `timing.rs` | GPU timestamps of every pass |
| `upscale.rs`, `shaders/dlss_inputs.wgsl` | The textures DLSS reads |
| `dlss.rs` | DLSS device setup and evaluation (`dlss_off.rs` without it) |
| `scene/motion.rs` | Previous transforms and poses for motion vectors |
| `scene/` | Meshes, materials, lights, and sky as GPU tables |
| `shaders/path_trace.wgsl` | The integrator |
| `shaders/resolve.wgsl` | Tone mapping and depth output |

## Tests

`cargo test -p vetrace_raytracing` compares renders with results worked out
separately: reflectance formulas, numeric integration of an area light, and energy
conservation. They need ray queries and skip themselves otherwise. Mesa's CPU
driver is enough:

```bash
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
VETRACE_REQUIRE_RAY_QUERY=1 cargo test -p vetrace_raytracing
```
