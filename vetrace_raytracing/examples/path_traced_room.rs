//! A small room lit by one ceiling panel, path traced on the GPU's ray tracing
//! hardware.
//!
//! `cargo run --release -p vetrace_raytracing --example path_traced_room`
//!
//! Controls:
//! - Mouse + W/A/S/D: fly; E/Space up, Q/Ctrl down
//! - Shift: movement boost; wheel: change flight speed
//! - R: switch between path tracing and the normal renderer
//! - V: cycle reference (accumulating) and raw 1 sample
//! - M: start or stop the moving object
//! - Up / Down: more or fewer samples per frame
//! - Escape: quit
//!
//! `--raster` starts with the normal renderer. `--frames N` quits after N frames
//! and ignores input, leaving the cursor free. For repeatable measurements, `--moving` starts the object moving,
//! `--pan` sways the camera, `--raw` starts in the raw view mode, and
//! `--immediate` asks for uncapped presentation.
//! The average frame and pass times are printed on exit.

use std::error::Error;
use std::f32::consts::{FRAC_PI_2, PI};
use std::time::Instant;

use glam::{Quat, Vec3};
use vetrace_core::{Actor, App, AppBuilder, DebugTextOverlayPanel, Engine, InputState, Transform};
use vetrace_raytracing::{RaytracingMode, RaytracingPlugin, RaytracingSettings, RaytracingStats, RaytracingStatus};
use vetrace_render::{
    Camera, FreeFlightCameraController, Material, PostProcessing, PresentModePreference, PrimitiveShape, RenderAssets,
    RenderBundle, RenderPlugin, RenderSettings, Renderable, Shape, TextureAsset, ToneMapper,
};

const ROOM: Vec3 = Vec3::new(6.0, 3.6, 6.0);

const CAMERA_START: Vec3 = Vec3::new(0.0, 1.8, 2.8);
const CAMERA_TARGET: Vec3 = Vec3::new(0.0, 1.45, -0.6);
/// Frames left out of the averages while the window and pipelines settle.
const WARM_UP_FRAMES: u32 = 30;

/// Running averages for the report printed on exit.
#[derive(Default)]
struct Timings {
    frames: u32,
    seconds: f64,
    trace_us: u64,
    resolve_us: u64,
    gpu_frames: u32,
}

struct PathTracedRoom {
    camera_controller: FreeFlightCameraController,
    ball: Actor,
    moving: bool,
    panning: bool,
    /// Off for timed runs, so that touching the mouse cannot change the view.
    interactive: bool,
    motion_time: f32,
    pan_time: f32,
    last_frame: Instant,
    frame: u32,
    /// Smoothed frame time for the overlay.
    frame_seconds: f32,
    totals: Timings,
}

impl PathTracedRoom {
    fn new(moving: bool, panning: bool, interactive: bool) -> Self {
        Self {
            camera_controller: FreeFlightCameraController::default().with_movement_speed(2.5),
            ball: Actor::INVALID,
            moving,
            panning,
            interactive,
            motion_time: 0.0,
            pan_time: 0.0,
            last_frame: Instant::now(),
            frame: 0,
            frame_seconds: 0.0,
            totals: Timings::default(),
        }
    }

    fn update_camera(&mut self, engine: &mut Engine, input: &InputState, dt: f32) {
        let Some(camera) = engine.get_resource_mut::<Camera>() else { return; };
        if self.panning {
            self.pan_time += dt;
            camera.position = CAMERA_START + Vec3::X * (self.pan_time * 0.8).sin() * 1.2;
            camera.target = CAMERA_TARGET;
        } else {
            self.camera_controller.update(input, camera, dt);
        }
    }

    fn move_ball(&mut self, engine: &mut Engine, dt: f32) {
        if !self.moving || !self.ball.is_alive(engine) { return; }
        self.motion_time += dt;
        if let Some(transform) = engine.raw_world_mut().get_mut::<Transform>(self.ball.entity()) {
            transform.translation = ball_position(self.motion_time);
        }
    }

    fn report(&mut self, engine: &mut Engine, seconds: f32) {
        let Some(stats) = engine.get_resource::<RaytracingStats>().copied() else { return; };
        self.frame += 1;
        if self.frame > WARM_UP_FRAMES {
            self.totals.frames += 1;
            self.totals.seconds += f64::from(seconds);
            if let (Some(trace), Some(resolve)) = (stats.trace_us, stats.resolve_us) {
                self.totals.gpu_frames += 1;
                self.totals.trace_us += u64::from(trace);
                self.totals.resolve_us += u64::from(resolve);
            }
        }
        self.frame_seconds += (seconds - self.frame_seconds) * if self.frame_seconds == 0.0 { 1.0 } else { 0.05 };

        let settings = engine.get_resource::<RaytracingSettings>().cloned().unwrap_or_default();
        let Some(panel) = engine.get_resource_mut::<DebugTextOverlayPanel>() else { return; };
        panel.enabled = true;
        panel.title = "Path traced room".into();
        panel.subtitle = match stats.status {
            RaytracingStatus::Active if settings.mode == RaytracingMode::Raw => "Raw, 1 sample".into(),
            RaytracingStatus::Active => format!("Reference, {} samples", stats.accumulated_samples),
            RaytracingStatus::Unsupported => "No ray queries: normal renderer".into(),
            _ => "Normal renderer".into(),
        };
        let fps = 1.0 / self.frame_seconds.max(1.0e-6);
        panel.status = format!("{fps:.0} fps, {:.2} ms", self.frame_seconds * 1000.0);
        panel.lines.clear();
        if stats.status == RaytracingStatus::Active {
            let milliseconds = |us: Option<u32>| us.map_or("n/a".into(), |us| format!("{:.2} ms", us as f32 / 1000.0));
            panel.lines = vec![
                format!("{}x{}, {} spp", stats.size.0, stats.size.1, settings.samples_per_frame),
                format!("GPU path trace: {}", milliseconds(stats.trace_us)),
                format!("GPU resolve: {}", milliseconds(stats.resolve_us)),
            ];
        }
        panel.controls = vec![
            "WASD + mouse: fly, Shift: boost".into(),
            "R: path tracing, V: view mode".into(),
            "M: moving object, Up/Down: samples".into(),
            "Esc: quit".into(),
        ];
    }
}

fn ball_position(time: f32) -> Vec3 {
    Vec3::new(-0.75 + (time * 1.5).sin() * 1.1, 0.3, 0.9)
}

fn spawn(engine: &mut Engine, name: &str, primitive: PrimitiveShape, size: Vec3, at: Vec3, turn: Quat, material: Material) {
    engine
        .spawn_actor(name)
        .with(Transform { translation: at, rotation: turn, scale: Vec3::ONE })
        .bundle(RenderBundle {
            shape: Shape { primitive, size },
            material,
            renderable: Renderable { visible: true, ..Renderable::default() },
        })
        .build();
}

fn paint(color: [f32; 3], roughness: f32) -> Material {
    // One-sided walls let the camera look into the room from outside.
    Material { base_color: Vec3::from(color), roughness, double_sided: false, ..Material::default() }
}

fn checker_texture(engine: &mut Engine) -> Option<vetrace_render::TextureHandle> {
    let size = 64_u32;
    let rgba8 = (0..size * size)
        .flat_map(|i| if (i % size < size / 2) ^ (i / size < size / 2) { [205, 196, 182, 255] } else { [112, 100, 90, 255] })
        .collect();
    let assets = engine.get_resource_mut::<RenderAssets>()?;
    Some(assets.insert_texture(TextureAsset { name: "checker".into(), width: size, height: size, rgba8, revision: 0 }))
}

impl App for PathTracedRoom {
    fn setup(&mut self, engine: &mut Engine) {
        engine.insert_resource(Camera {
            position: CAMERA_START,
            target: CAMERA_TARGET,
            fov_y_radians: 66.0_f32.to_radians(),
            near: 0.05,
            far: 50.0,
            ..Camera::default()
        });
        engine.insert_resource(DebugTextOverlayPanel::default());
        engine.insert_resource(PostProcessing { exposure: 1.1, tone_mapper: ToneMapper::Aces, ..PostProcessing::default() });
        let floor = Material { base_color_texture: checker_texture(engine), roughness: 0.35, ..paint([1.0; 3], 0.35) };
        let white = paint([0.78, 0.76, 0.72], 0.9);
        let half = ROOM * 0.5;
        use PrimitiveShape::*;
        spawn(engine, "Floor", Plane, Vec3::new(ROOM.x, 0.0, ROOM.z), Vec3::ZERO, Quat::IDENTITY, floor);
        spawn(engine, "Ceiling", Plane, Vec3::new(ROOM.x, 0.0, ROOM.z), Vec3::Y * ROOM.y, Quat::from_rotation_x(PI), white.clone());
        spawn(engine, "Back wall", Plane, Vec3::new(ROOM.x, 0.0, ROOM.y), Vec3::new(0.0, half.y, -half.z), Quat::from_rotation_x(FRAC_PI_2), white.clone());
        spawn(engine, "Front wall", Plane, Vec3::new(ROOM.x, 0.0, ROOM.y), Vec3::new(0.0, half.y, half.z), Quat::from_rotation_x(-FRAC_PI_2), white.clone());
        spawn(engine, "Left wall", Plane, Vec3::new(ROOM.y, 0.0, ROOM.z), Vec3::new(-half.x, half.y, 0.0), Quat::from_rotation_z(-FRAC_PI_2), paint([0.75, 0.12, 0.08], 0.9));
        spawn(engine, "Right wall", Plane, Vec3::new(ROOM.y, 0.0, ROOM.z), Vec3::new(half.x, half.y, 0.0), Quat::from_rotation_z(FRAC_PI_2), paint([0.10, 0.32, 0.62], 0.9));

        let panel = Material { emissive: Vec3::new(13.0, 11.6, 9.6), base_color: Vec3::ONE, double_sided: false, ..Material::default() };
        spawn(engine, "Ceiling panel", Plane, Vec3::new(1.8, 0.0, 1.2), Vec3::new(0.0, ROOM.y - 0.02, -0.9), Quat::from_rotation_x(PI), panel);
        let glow = Material { emissive: Vec3::new(0.4, 2.6, 1.3), ..Material::default() };
        spawn(engine, "Glow capsule", Capsule, Vec3::new(0.16, 1.1, 0.16), Vec3::new(2.3, 0.55, -2.3), Quat::IDENTITY, glow);

        let gold = Material { base_color: Vec3::new(1.0, 0.78, 0.34), metallic: 1.0, roughness: 0.12, ..Material::default() };
        spawn(engine, "Gold sphere", Sphere, Vec3::splat(1.3), Vec3::new(-1.35, 0.65, -1.0), Quat::IDENTITY, gold);
        let glass = Material { base_color: Vec3::new(0.97, 1.0, 0.98), is_glass: true, roughness: 0.0, alpha: 0.35, ..Material::default() };
        spawn(engine, "Glass sphere", Sphere, Vec3::splat(1.0), Vec3::new(0.45, 0.5, 0.1), Quat::IDENTITY, glass);
        spawn(engine, "Tall box", Cube, Vec3::new(0.9, 1.9, 0.9), Vec3::new(1.25, 0.95, -1.35), Quat::from_rotation_y(0.4), white);
        self.ball = engine
            .spawn_actor("Clay ball")
            .with(Transform { translation: Vec3::new(-0.75, 0.3, 0.35), ..Transform::default() })
            .bundle(RenderBundle {
                shape: Shape { primitive: Sphere, size: Vec3::splat(0.6) },
                material: paint([0.72, 0.36, 0.22], 0.55),
                renderable: Renderable { visible: true, ..Renderable::default() },
            })
            .build();
        self.last_frame = Instant::now();
    }

    fn update(&mut self, engine: &mut Engine, _dt: f32) {
        // The loop runs uncapped, so motion follows the clock.
        let now = Instant::now();
        let seconds = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        let dt = seconds.min(0.1);

        let input = if self.interactive {
            engine.get_resource::<InputState>().cloned().unwrap_or_default()
        } else {
            InputState::default()
        };
        if input.was_key_pressed("Escape") || input.quit_requested() {
            engine.stop();
        }
        if input.was_key_pressed("M") { self.moving = !self.moving; }
        if let Some(settings) = engine.get_resource_mut::<RaytracingSettings>() {
            if input.was_key_pressed("R") { settings.enabled = !settings.enabled; }
            if input.was_key_pressed("V") {
                settings.mode = match settings.mode {
                    RaytracingMode::Reference => RaytracingMode::Raw,
                    RaytracingMode::Raw => RaytracingMode::Reference,
                };
            }
            if input.was_key_pressed("ArrowUp") { settings.samples_per_frame = (settings.samples_per_frame * 2).min(64); }
            if input.was_key_pressed("ArrowDown") { settings.samples_per_frame = (settings.samples_per_frame / 2).max(1); }
        }
        self.update_camera(engine, &input, dt);
        self.move_ball(engine, dt);
        self.report(engine, seconds);
    }

    fn shutdown(&mut self, engine: &mut Engine) {
        let totals = &self.totals;
        if totals.frames == 0 { return; }
        let size = engine.get_resource::<RaytracingStats>().map_or((0, 0), |stats| stats.size);
        let frame_ms = totals.seconds * 1000.0 / f64::from(totals.frames);
        let gpu_ms = |sum: u64| sum as f64 / 1000.0 / f64::from(totals.gpu_frames.max(1));
        println!(
            "traced {}x{}: {} frames, {:.1} fps, {frame_ms:.2} ms, GPU path trace {:.2} ms, resolve {:.2} ms",
            size.0, size.1, totals.frames, 1000.0 / frame_ms, gpu_ms(totals.trace_us), gpu_ms(totals.resolve_us),
        );
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| args.iter().any(|arg| arg == name);
    let value = |name: &str| args.iter().position(|arg| arg == name).and_then(|i| args.get(i + 1)?.parse::<u32>().ok());
    let interactive = value("--frames").is_none();
    AppBuilder::new()
        .insert_resource(RenderSettings {
            title: "Vetrace path traced room".into(),
            width: value("--width").unwrap_or(1280),
            height: value("--height").unwrap_or(720),
            clear_color: [0.0, 0.0, 0.0, 1.0],
            cursor_grab: interactive,
            cursor_visible: !interactive,
            present_mode: if flag("--immediate") { PresentModePreference::Immediate } else { PresentModePreference::default() },
            ..RenderSettings::default()
        })
        .add_plugin(RenderPlugin::new())
        .add_plugin(RaytracingPlugin::new(RaytracingSettings {
            enabled: !flag("--raster"),
            samples_per_frame: value("--samples").unwrap_or(1),
            mode: if flag("--raw") { RaytracingMode::Raw } else { RaytracingMode::Reference },
            ..RaytracingSettings::default()
        }))
        .run_until_stopped(
            PathTracedRoom::new(flag("--moving"), flag("--pan"), interactive),
            value("--frames").map(|frames| frames as usize),
            // No frame cap, so that the frame rate can be measured.
            0.0,
        )
}
