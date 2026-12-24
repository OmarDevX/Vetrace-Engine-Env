//! Renders the example room off screen and saves what each mode shows while
//! something changes, next to a converged reference of the same instant.
//!
//! `cargo run --release -p vetrace_raytracing --example denoise_capture -- DIR`
//!
//! Writes `.ppm` images into DIR and prints each image's difference from its
//! reference. `--size W H` changes the image size.

#[path = "room/scene.rs"]
mod room;

use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;
use std::io::Write;
use std::path::Path;

use glam::{Mat4, Vec3};
use vetrace_core::systems::hierarchy::propagate_global_transforms;
use vetrace_core::{Actor, Engine, Plugin, Transform};
use vetrace_raytracing::{required_features, required_limits, PathTracer, RaytracingMode, RaytracingSettings, SceneResources, TraceTarget};
use vetrace_render::extension::{scene_geometry, wgpu, SceneGeometry, SCENE_DEPTH_FORMAT};
use vetrace_render::{build_render_frame, Camera, Material, RenderAssets, RenderObject, RenderPlugin, TextureHandle};

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const STEP: f32 = 1.0 / 60.0;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// The tracer restarts its image when a texture view changes, so each
    /// texture is uploaded once.
    textures: RefCell<HashMap<(u64, bool), wgpu::TextureView>>,
}

struct Resources<'a> {
    gpu: &'a Gpu,
    encoder: &'a mut wgpu::CommandEncoder,
    assets: Option<&'a RenderAssets>,
}

impl SceneResources for Resources<'_> {
    fn encoder(&mut self) -> &mut wgpu::CommandEncoder { self.encoder }
    fn geometry(&mut self, object: &RenderObject) -> Option<SceneGeometry> { scene_geometry(object, self.assets) }
    fn texture(&mut self, handle: TextureHandle, srgb: bool) -> Option<wgpu::TextureView> {
        if let Some(view) = self.gpu.textures.borrow().get(&(handle.0, srgb)) { return Some(view.clone()); }
        let asset = self.assets?.textures.get(&handle.0)?;
        let size = wgpu::Extent3d { width: asset.width, height: asset.height, depth_or_array_layers: 1 };
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: if srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm },
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(asset.width * 4), rows_per_image: None };
        self.gpu.queue.write_texture(texture.as_image_copy(), &asset.rgba8, layout, size);
        let view = texture.create_view(&Default::default());
        self.gpu.textures.borrow_mut().insert((handle.0, srgb), view.clone());
        Some(view)
    }
}

/// What changes from frame to frame.
#[derive(Clone, Copy, PartialEq)]
enum Script {
    /// Nothing changes.
    Still,
    /// The ball rolls past.
    Ball,
    /// The camera sways while the ball rolls.
    Camera,
    /// The ceiling panel goes dark a few frames before the capture.
    LightOff,
}

struct Shot {
    engine: Engine,
    ball: Actor,
    script: Script,
}

const FRAMES: u32 = 126;
const DARK_FRAMES: u32 = 8;

impl Shot {
    fn new(script: Script) -> Result<Self, Box<dyn Error>> {
        let mut engine = Engine::new();
        RenderPlugin::headless().initialize(&mut engine)?;
        let ball = room::build(&mut engine);
        // Lower than the example's starting view, to keep the whole ball and
        // the floor behind it in frame.
        if let Some(camera) = engine.get_resource_mut::<Camera>() { camera.target.y = 0.8; }
        Ok(Self { engine, ball, script })
    }

    fn pose(&mut self, frame: u32) {
        let time = if self.script == Script::Still { FRAMES } else { frame } as f32 * STEP;
        if let Some(transform) = self.engine.raw_world_mut().get_mut::<Transform>(self.ball.entity()) {
            transform.translation = room::ball_position(time);
        }
        propagate_global_transforms(&mut self.engine);
        if self.script == Script::Camera {
            if let Some(camera) = self.engine.get_resource_mut::<Camera>() {
                camera.position = room::CAMERA_START + Vec3::X * (time * 0.8).sin() * 1.2;
            }
        }
        if self.script == Script::LightOff && frame + DARK_FRAMES > FRAMES {
            let panel = self.engine.find_actor_by_name("Ceiling panel");
            if let Some(material) = panel.and_then(|panel| panel.get_component_mut::<Material>(&mut self.engine)) {
                material.emissive = Vec3::ZERO;
            }
        }
    }
}

struct Target {
    size: (u32, u32),
    color: wgpu::Texture,
    depth: wgpu::Texture,
}

impl Target {
    fn new(gpu: &Gpu, size: (u32, u32)) -> Self {
        let texture = |format, usage| {
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        Self {
            size,
            color: texture(COLOR_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC),
            depth: texture(SCENE_DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT),
        }
    }
}

fn render(gpu: &Gpu, tracer: &mut PathTracer, shot: &Shot, settings: &RaytracingSettings, target: &Target) {
    let frame = build_render_frame(&shot.engine);
    let assets = shot.engine.get_resource::<RenderAssets>();
    let camera = &frame.camera;
    let aspect = target.size.0 as f32 / target.size.1 as f32;
    let view_projection = Mat4::perspective_rh(camera.fov_y_radians, aspect, camera.near, camera.far)
        * Mat4::look_at_rh(camera.position, camera.target, camera.up);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let mut resources = Resources { gpu, encoder: &mut encoder, assets };
    tracer.prepare(&mut resources, &frame, assets, settings, target.size, view_projection, [0.0, 0.0, 0.0, 1.0]);
    tracer.trace(&mut encoder);
    let output = TraceTarget {
        color: target.color.create_view(&Default::default()),
        color_format: COLOR_FORMAT,
        depth: target.depth.create_view(&Default::default()),
    };
    tracer.resolve(&mut encoder, &frame, &output);
    gpu.queue.submit([encoder.finish()]);
}

/// RGB bytes of the finished image.
fn read(gpu: &Gpu, target: &Target) -> Result<Vec<u8>, Box<dyn Error>> {
    let (width, height) = target.size;
    let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let staging = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row) * u64::from(height),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        target.color.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
        },
        target.color.size(),
    );
    gpu.queue.submit([encoder.finish()]);
    staging.slice(..).map_async(wgpu::MapMode::Read, |result| result.expect("map"));
    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    let mapped = staging.slice(..).get_mapped_range()?;
    Ok(mapped
        .chunks_exact(row as usize)
        .flat_map(|line| line[..width as usize * 4].chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]))
        .collect())
}

fn save(path: &Path, size: (u32, u32), rgb: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    write!(file, "P6\n{} {}\n255\n", size.0, size.1)?;
    file.write_all(rgb)
}

fn mean_difference(a: &[u8], b: &[u8]) -> f32 {
    a.iter().zip(b).map(|(a, b)| f32::from(a.abs_diff(*b))).sum::<f32>() / a.len() as f32
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let directory = Path::new(args.get(1).ok_or("usage: denoise_capture DIR [--size W H]")?);
    std::fs::create_dir_all(directory)?;
    let size = args
        .iter()
        .position(|arg| arg == "--size")
        .and_then(|i| Some((args.get(i + 1)?.parse().ok()?, args.get(i + 2)?.parse().ok()?)))
        .unwrap_or((1280, 720));

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::PRIMARY));
    let adapter = adapters
        .into_iter()
        .filter(|adapter| adapter.features().contains(required_features()))
        .min_by_key(|adapter| adapter.get_info().device_type != wgpu::DeviceType::DiscreteGpu)
        .ok_or("no adapter supports hardware ray queries")?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: None,
        required_features: required_features(),
        required_limits: required_limits(&adapter, wgpu::Limits::default(), 16),
        experimental_features: unsafe { wgpu::ExperimentalFeatures::enabled() },
        memory_hints: Default::default(),
        trace: Default::default(),
    }))?;
    let gpu = Gpu { device, queue, textures: RefCell::default() };
    let target = Target::new(&gpu, size);

    for (name, script) in [("still", Script::Still), ("ball", Script::Ball), ("camera", Script::Camera), ("light_off", Script::LightOff)] {
        let mut images = Vec::new();
        // "accumulate" is what reference mode shows while things change.
        for (mode_name, mode) in [
            ("accumulate", RaytracingMode::Reference),
            ("denoised", RaytracingMode::Denoised),
        ] {
            let mut shot = Shot::new(script)?;
            gpu.textures.borrow_mut().clear();
            let mut tracer = PathTracer::new(&gpu.device, &gpu.queue, 16);
            let settings = RaytracingSettings { mode, ..RaytracingSettings::default() };
            for frame in 0..=FRAMES {
                shot.pose(frame);
                render(&gpu, &mut tracer, &shot, &settings, &target);
            }
            images.push((mode_name, read(&gpu, &target)?));
        }
        let mut shot = Shot::new(script)?;
        shot.pose(FRAMES);
        gpu.textures.borrow_mut().clear();
        let mut tracer = PathTracer::new(&gpu.device, &gpu.queue, 16);
        let settings = RaytracingSettings { samples_per_frame: 16, ..RaytracingSettings::default() };
        for _ in 0..192 { render(&gpu, &mut tracer, &shot, &settings, &target); }
        assert_eq!(tracer.stats().accumulated_samples, 3072, "the reference must not restart");
        let reference = read(&gpu, &target)?;
        save(&directory.join(format!("{name}_reference.ppm")), size, &reference)?;
        for (mode_name, image) in images {
            save(&directory.join(format!("{name}_{mode_name}.ppm")), size, &image)?;
            println!("{name} {mode_name}: {:.2} of 255 from the reference", mean_difference(&image, &reference));
        }
    }
    Ok(())
}
