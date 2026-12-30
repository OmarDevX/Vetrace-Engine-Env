//! Renders the example room off screen and saves what each mode shows while
//! something changes, next to a converged reference of the same instant.
//!
//! `cargo run --release -p vetrace_raytracing --example denoise_capture -- DIR`
//!
//! Writes `.ppm` images into DIR and prints, for each, the mean difference from
//! its reference, the difference between 16x16 block averages (which shows
//! stains that the per-pixel mean hides), the change since the frame before, and
//! the share of pixels around the glass sphere far from the reference.
//! `--size W H` changes the image size, `--reuse` keeps references already in DIR.
//!
//! With `--features dlss` and `--dlss`, it renders the scenes of `room/dlss_scenes.rs`
//! through DLSS instead, at Balanced. Each is captured at several instants, and "changed"
//! is the mean difference only where the reference changed since the instant before:
//! where trails would be.

#[path = "room/dlss_scenes.rs"]
mod dlss_scenes;
#[path = "room/scene.rs"]
mod room;

use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;
use std::io::Write;
use std::path::Path;

use dlss_scenes::Scene;
use glam::{Mat4, Vec3};
use vetrace_core::systems::hierarchy::propagate_global_transforms;
use vetrace_core::{Actor, Engine, Plugin, Transform};
use vetrace_raytracing::{required_features, required_limits, Dlss, DlssQuality, PathTracer, RaytracingMode, RaytracingSettings, SceneResources, TraceTarget};
use vetrace_render::extension::{scene_geometry, wgpu, SceneGeometry, SCENE_DEPTH_FORMAT};
use vetrace_render::{build_render_frame, Camera, Material, PostProcessing, RenderAssets, RenderObject, RenderPlugin, TextureHandle};

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const STEP: f32 = 1.0 / 60.0;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// With `--dlss`.
    dlss: Option<RefCell<Dlss>>,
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
    /// The ball rolls behind the glass sphere.
    Behind,
    /// One of the scenes for `--dlss`.
    Dlss(Scene),
}

impl Script {
    /// Whether photons bring focused light, as in the playground.
    fn caustics(self) -> bool { self == Self::Dlss(Scene::Caustics) }

    fn frames(self) -> u32 { if self == Self::Still { STILL_FRAMES } else { FRAMES } }
}

struct Shot {
    engine: Engine,
    movers: Vec<Actor>,
    script: Script,
}

const FRAMES: u32 = 126;
/// Long enough for a history that nothing disturbs to stop growing.
const STILL_FRAMES: u32 = 300;
const DARK_FRAMES: u32 = 8;

impl Shot {
    fn new(script: Script) -> Result<Self, Box<dyn Error>> {
        let mut engine = Engine::new();
        RenderPlugin::headless().initialize(&mut engine)?;
        if let Script::Dlss(scene) = script {
            let movers = scene.build(&mut engine);
            return Ok(Self { engine, movers, script });
        }
        let ball = room::build(&mut engine).ball;
        // Lower than the example's starting view, to keep the whole ball and
        // the floor behind it in frame. The still shot keeps that view, which
        // shows the ceiling.
        if script != Script::Still {
            if let Some(camera) = engine.get_resource_mut::<Camera>() { camera.target.y = 0.8; }
        }
        Ok(Self { engine, movers: vec![ball], script })
    }

    fn pose(&mut self, frame: u32) {
        let time = if self.script == Script::Still { 0 } else { frame } as f32 * STEP;
        if let Script::Dlss(scene) = self.script {
            scene.pose(&mut self.engine, &self.movers, time);
        } else if let Some(transform) = self.engine.raw_world_mut().get_mut::<Transform>(self.movers[0].entity()) {
            transform.translation = match self.script {
                // Ends straight behind the glass, as the camera sees it.
                Script::Behind => Vec3::new(0.55 + (time - FRAMES as f32 * STEP) * 0.9, 0.3, -0.75),
                _ => room::ball_position(time),
            };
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
    let background = if matches!(shot.script, Script::Dlss(_)) { dlss_scenes::SKY } else { [0.0, 0.0, 0.0, 1.0] };
    let mut dlss = gpu.dlss.as_ref().filter(|_| settings.mode == RaytracingMode::Dlss).map(RefCell::borrow_mut);
    if let Some(dlss) = dlss.as_mut() {
        let size = dlss.render_size(&gpu.device, &gpu.queue, target.size, settings.dlss_quality);
        tracer.set_upscaling(Some(size.expect("DLSS stopped working")));
    }
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let mut resources = Resources { gpu, encoder: &mut encoder, assets };
    tracer.prepare(&mut resources, &frame, assets, settings, target.size, view_projection, background);
    tracer.trace(&mut encoder);
    if let (Some(dlss), Some(upscale)) = (dlss.as_mut(), tracer.upscale_frame()) {
        tracer.time_dlss(&mut encoder, true);
        let commands = dlss.evaluate(&mut encoder, &upscale).expect("DLSS stopped working");
        let next = gpu.device.create_command_encoder(&Default::default());
        gpu.queue.submit([std::mem::replace(&mut encoder, next).finish(), commands]);
        tracer.time_dlss(&mut encoder, false);
    }
    let output = TraceTarget {
        color: target.color.create_view(&Default::default()),
        color_format: COLOR_FORMAT,
        depth: target.depth.create_view(&Default::default()),
        area: [0, 0, target.size.0, target.size.1],
    };
    tracer.resolve(&mut encoder, &frame, &output);
    gpu.queue.submit([encoder.finish()]);
}

/// RGB bytes of the finished image, tone mapped as by default.
fn read(gpu: &Gpu, target: &Target) -> Result<Vec<u8>, Box<dyn Error>> {
    let (width, height) = target.size;
    let row = (width * 16).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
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
    let post = PostProcessing::default();
    Ok(mapped
        .chunks_exact(row as usize)
        .flat_map(|line| line[..width as usize * 16].chunks_exact(16))
        .flat_map(|pixel| {
            let light = bytemuck::pod_read_unaligned::<[f32; 4]>(pixel);
            (post.shown(Vec3::from_slice(&light)) * 255.0).round().to_array().map(|channel| channel as u8)
        })
        .collect())
}

fn save(path: &Path, size: (u32, u32), rgb: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    write!(file, "P6\n{} {}\n255\n", size.0, size.1)?;
    file.write_all(rgb)
}

/// An image [`save`] wrote at this size.
fn load(path: &Path, size: (u32, u32)) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    let header = format!("P6\n{} {}\n255\n", size.0, size.1);
    bytes.strip_prefix(header.as_bytes()).map(<[u8]>::to_vec)
}

fn mean_difference(a: &[u8], b: &[u8]) -> f32 {
    a.iter().zip(b).map(|(a, b)| f32::from(a.abs_diff(*b))).sum::<f32>() / a.len() as f32
}

/// Mean absolute difference between the averages of 16x16 blocks.
fn blotch(a: &[u8], b: &[u8], size: (u32, u32)) -> f32 {
    const BLOCK: usize = 16;
    let (width, height) = (size.0 as usize, size.1 as usize);
    let (mut total, mut count) = (0.0, 0);
    for y in (0..height - BLOCK + 1).step_by(BLOCK) {
        for x in (0..width - BLOCK + 1).step_by(BLOCK) {
            for channel in 0..3 {
                let sum = |image: &[u8]| {
                    (y..y + BLOCK)
                        .flat_map(|row| (x..x + BLOCK).map(move |column| (row * width + column) * 3 + channel))
                        .map(|i| f32::from(image[i]))
                        .sum::<f32>()
                };
                total += (sum(a) - sum(b)).abs() / (BLOCK * BLOCK) as f32;
                count += 1;
            }
        }
    }
    total / count as f32
}

/// Mean absolute difference between `a` and `b` over the pixels where `b` is not what it
/// was `before`.
fn changed_difference(a: &[u8], b: &[u8], before: &[u8]) -> f32 {
    let (mut total, mut count) = (0.0, 0);
    for ((a, b), before) in a.chunks_exact(3).zip(b.chunks_exact(3)).zip(before.chunks_exact(3)) {
        if (0..3).all(|c| b[c].abs_diff(before[c]) <= 12) { continue; }
        total += mean_difference(a, b);
        count += 1;
    }
    total / count.max(1) as f32
}

/// The converged picture of `frame`, or the one that is in `path` already.
fn reference(gpu: &Gpu, target: &Target, script: Script, frame: u32, path: &Path, reuse: bool) -> Result<Vec<u8>, Box<dyn Error>> {
    if let Some(reference) = reuse.then(|| load(path, target.size)).flatten() { return Ok(reference); }
    let mut shot = Shot::new(script)?;
    shot.pose(frame);
    gpu.textures.borrow_mut().clear();
    let mut tracer = PathTracer::new(&gpu.device, &gpu.queue, 16);
    let settings = RaytracingSettings {
        samples_per_frame: 16,
        caustics: script.caustics(),
        photons: 4_000_000,
        ..RaytracingSettings::default()
    };
    for _ in 0..192 { render(gpu, &mut tracer, &shot, &settings, target); }
    assert_eq!(tracer.stats().accumulated_samples, 3072, "the reference must not restart");
    let reference = read(gpu, target)?;
    save(path, target.size, &reference)?;
    Ok(reference)
}

/// Instants to compare, in frames.
const CAPTURES: [u32; 5] = [96, 102, 108, 114, 120];

fn capture_dlss(gpu: &Gpu, target: &Target, directory: &Path, reuse: bool) -> Result<(), Box<dyn Error>> {
    for (name, scene) in Scene::ALL {
        let script = Script::Dlss(scene);
        let settings = RaytracingSettings {
            mode: RaytracingMode::Dlss,
            dlss_quality: DlssQuality::Balanced,
            light_cache: true,
            caustics: script.caustics(),
            ..RaytracingSettings::default()
        };
        let mut shot = Shot::new(script)?;
        gpu.textures.borrow_mut().clear();
        let mut tracer = PathTracer::new(&gpu.device, &gpu.queue, 16);
        let mut images = Vec::new();
        for frame in 0..=CAPTURES[CAPTURES.len() - 1] {
            shot.pose(frame);
            render(gpu, &mut tracer, &shot, &settings, target);
            if CAPTURES.contains(&frame) { images.push((frame, read(gpu, target)?)); }
        }
        let mut before: Option<Vec<u8>> = None;
        let mut errors = Vec::new();
        for (frame, image) in &images {
            let path = directory.join(format!("{name}_{frame}_reference.ppm"));
            let reference = reference(gpu, target, script, *frame, &path, reuse)?;
            save(&directory.join(format!("{name}_{frame}_dlss.ppm")), target.size, image)?;
            if let Some(before) = &before {
                errors.push([
                    mean_difference(image, &reference),
                    blotch(image, &reference, target.size),
                    changed_difference(image, &reference, before),
                ]);
            }
            before = Some(reference);
        }
        let [diff, blotch, changed] = [0, 1, 2].map(|i| errors.iter().map(|error| error[i]).sum::<f32>() / errors.len() as f32);
        println!("{name} dlss: diff {diff:.3}, blotch {blotch:.3}, changed {changed:.3}");
    }
    Ok(())
}

/// Percentage of pixels around the glass sphere more than 24 levels off.
fn sparkle(a: &[u8], b: &[u8], size: (u32, u32), glass: [f32; 4]) -> f32 {
    let at = |fraction: f32, length: u32| (fraction * length as f32) as usize;
    let (mut off, mut count) = (0, 0);
    for y in at(glass[1], size.1)..at(glass[3], size.1) {
        for x in at(glass[0], size.0)..at(glass[2], size.0) {
            let i = (y * size.0 as usize + x) * 3;
            off += usize::from((0..3).any(|c| a[i + c].abs_diff(b[i + c]) > 24));
            count += 1;
        }
    }
    100.0 * off as f32 / count.max(1) as f32
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let directory = Path::new(args.get(1).ok_or("usage: denoise_capture DIR [--size W H]")?);
    std::fs::create_dir_all(directory)?;
    let reuse = args.iter().any(|arg| arg == "--reuse");
    let size = args
        .iter()
        .position(|arg| arg == "--size")
        .and_then(|i| Some((args.get(i + 1)?.parse().ok()?, args.get(i + 2)?.parse().ok()?)))
        .unwrap_or((1280, 720));

    let mut dlss = args.iter().any(|arg| arg == "--dlss").then(Dlss::default);
    let descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    let instance = match dlss.as_mut() {
        Some(dlss) => dlss.create_instance(&descriptor).ok_or("DLSS needs the `dlss` feature and DLSS_SDK")?,
        None => wgpu::Instance::new(descriptor),
    };
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::PRIMARY));
    let adapter = adapters
        .into_iter()
        .filter(|adapter| adapter.features().contains(required_features()))
        .min_by_key(|adapter| adapter.get_info().device_type != wgpu::DeviceType::DiscreteGpu)
        .ok_or("no adapter supports hardware ray queries")?;
    let descriptor = wgpu::DeviceDescriptor {
        label: None,
        // The timestamps are for DLSS, which is timed as in the engine.
        required_features: required_features() | (adapter.features() & wgpu::Features::TIMESTAMP_QUERY),
        required_limits: required_limits(&adapter, wgpu::Limits::default(), 16),
        experimental_features: unsafe { wgpu::ExperimentalFeatures::enabled() },
        memory_hints: Default::default(),
        trace: Default::default(),
    };
    let (device, queue) = match dlss.as_mut() {
        Some(dlss) => dlss.create_device(&adapter, &descriptor).ok_or("DLSS needs an NVIDIA GPU")??,
        None => pollster::block_on(adapter.request_device(&descriptor))?,
    };
    if let Some(dlss) = dlss.as_mut() {
        dlss.attach(&device);
        dlss.start();
    }
    let gpu = Gpu { device, queue, dlss: dlss.map(RefCell::new), textures: RefCell::default() };
    let target = Target::new(&gpu, size);
    if gpu.dlss.is_some() { return capture_dlss(&gpu, &target, directory, reuse); }

    for (name, script) in [("still", Script::Still), ("ball", Script::Ball), ("camera", Script::Camera), ("light_off", Script::LightOff), ("behind", Script::Behind)] {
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
            let mut previous = Vec::new();
            for frame in 0..=script.frames() {
                if frame == script.frames() { previous = read(&gpu, &target)?; }
                shot.pose(frame);
                render(&gpu, &mut tracer, &shot, &settings, &target);
            }
            images.push((mode_name, read(&gpu, &target)?, previous));
        }
        let path = directory.join(format!("{name}_reference.ppm"));
        let reference = reference(&gpu, &target, script, script.frames(), &path, reuse)?;
        // Where the glass sphere is, as fractions of the image.
        let glass = if script == Script::Still { [0.50, 0.55, 0.64, 0.84] } else { [0.49, 0.48, 0.65, 0.78] };
        for (mode_name, image, previous) in images {
            save(&directory.join(format!("{name}_{mode_name}.ppm")), size, &image)?;
            println!(
                "{name} {mode_name}: diff {:.2}, blotch {:.2}, flicker {:.2}, glass sparkle {:.1}%",
                mean_difference(&image, &reference),
                blotch(&image, &reference, size),
                mean_difference(&image, &previous),
                sparkle(&image, &reference, size, glass),
            );
        }
    }
    Ok(())
}
