# vetrace_raytracing

Hardware ray traced path tracing for Vetrace, as an optional plugin. No engine
crate depends on it: a game that does not add it does not compile or ship it.

```toml
[dependencies]
vetrace_raytracing = { path = "../vetrace_raytracing" }
```

```rust
AppBuilder::new()
    .add_plugin(RenderPlugin::new())
    .add_plugin(RaytracingPlugin::default())
```

Projects that use `vetrace_runtime` add it with
`VetraceRuntimeBuilder::add_plugin`. The prebuilt `vetrace_player` does not
include it.

Try it:

```bash
cargo run --release -p vetrace_raytracing --example path_traced_room
```

Fly with WASD and the mouse. R switches between path tracing and the normal
renderer, V between the two view modes, and M starts a moving object. An overlay
shows the frame rate and the GPU time of each pass. The top of
`examples/path_traced_room.rs` lists the remaining keys and flags.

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
| `mode` | `Reference` | `Reference` accumulates until something changes, `Raw` shows one sample with no history |
| `samples_per_frame` | 1 | Paths per pixel each frame |
| `max_samples` | 4096 | Stop refining here, 0 never stops |
| `max_bounces` | 6 | Bounces after the first hit |
| `firefly_clamp` | 10.0 | Limits very bright bounced samples, 0 is unbiased |
| `sky_light` | 1.0 | How much the sky or background lights the scene |
| `sun_angular_radius` | 0.005 | Softness of directional light shadows, in radians |
| `light_radius` | 0.05 | Softness of point and spot light shadows, in world units |
| `force_light_shadows` | `false` | Trace shadows even for lights with `ShadowMode::None` |

`RaytracingStats` reports the traced size and, on GPUs with timestamp queries,
the GPU time of the trace and resolve passes.

## Performance

The example room on an RTX 4050 Laptop GPU (NVIDIA 620.85, Vulkan, release
build), one sample per pixel and six bounces, averaged over 1470 frames:

| Size | Scene | fps | Frame | Path trace | Resolve |
| --- | --- | --- | --- | --- | --- |
| 1280x720 | still | 191 | 5.23 ms | 5.08 ms | 0.05 ms |
| 1280x720 | camera and object moving | 188 | 5.33 ms | 5.13 ms | 0.05 ms |
| 1920x1080 | still | 87 | 11.57 ms | 11.08 ms | 0.32 ms |
| 1920x1080 | camera and object moving | 84 | 11.86 ms | 11.31 ms | 0.33 ms |

To repeat a row, with `--pan --moving` for the moving ones:

```bash
cargo run --release -p vetrace_raytracing --example path_traced_room -- \
    --immediate --width 1920 --height 1080 --frames 1500
```

## What it renders

Existing scenes work without changes: primitives, glTF and skinned meshes, all
material textures, alpha cutout and blending, directional, point, and spot lights,
sky cubemaps, fog, exposure, and tone mapping.

- **Emissive materials light the scene.** `EmissiveLightEmitter` point lights are
  ignored, since the surface itself is traced.
- **Lights follow their `shadow_mode`**, and `ShadowMode::None` is the default. Point
  and spot lights set to `Hard` or `Soft` cast traced shadows here even though the
  normal renderer only shadows directional lights.
- **`Material::is_glass`** refracts using `ior`. A `Plane` or `Quad` is a thin pane.
- **Custom shader objects** are still rasterized on top of the traced image.
  Reflections and shadows see their standard `Material`.
- **Baked lighting, reflection probes, and ambient occlusion** are not used,
  because the path tracer computes those effects.

## Limits

- The image is noisy while anything moves and sharpens once it stops. There is no
  denoiser yet.
- `Sprite3D` billboards are not traced, and the toon shading settings are ignored.
- The flat ambient light of the normal renderer is replaced by light from the sky or
  background colour, so scenes with a dark background come out darker. Raise
  `sky_light` or add lights.
- Skies are only sampled by bounced rays, so a small bright sun painted into an HDR
  cubemap is noisy. Use a `DirectionalLight` for the sun.
- Focused light (caustics) from point and directional lights through glass is
  approximated by tinted shadows.

## Layout

| File | Contents |
| --- | --- |
| `plugin.rs`, `settings.rs` | Plugin, settings, and statistics |
| `extension.rs` | Connects to `vetrace_render::RenderExtension` |
| `path_tracer.rs` | Frame logic, usable without a window |
| `pipelines.rs` | Pipelines and bind groups |
| `timing.rs` | GPU timestamps of the two passes |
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
