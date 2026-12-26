//! A small room lit by one ceiling panel, path traced on the GPU's ray tracing
//! hardware.
//!
//! `cargo run --release -p vetrace_raytracing --example path_traced_room`
//!
//! Controls:
//! - Mouse + W/A/S/D: fly; E/Space up, Q/Ctrl down
//! - Shift: movement boost; wheel: change flight speed
//! - R: switch between path tracing and the normal renderer
//! - V: cycle reference (accumulating), denoised, and raw 1 sample
//! - C: caustics, the light that glass and polished metal focus
//! - L: remember bounced light between frames
//! - M: start or stop the moving ball and the tumbling box
//! - Up / Down: more or fewer samples per frame
//! - Escape: quit
//!
//! `--raster` starts with the normal renderer. `--frames N` quits after N frames
//! and ignores input, leaving the cursor free. For repeatable measurements, `--moving` starts the ball and box moving,
//! `--pan` sways the camera, `--denoised`, `--dlss` or `--raw` starts in that
//! view mode, `--caustics` and `--light-cache` start with those, and
//! `--immediate` asks for uncapped presentation.
//! The average frame and pass times are printed on exit.

use std::error::Error;
use std::time::Instant;

use glam::Vec3;
use vetrace_core::{Actor, App, AppBuilder, DebugTextOverlayPanel, Engine, InputState, Transform};
use vetrace_raytracing::{
    DlssSupport, DlssView, RaytracingMode, RaytracingPlugin, RaytracingSettings, RaytracingStats, RaytracingStatus,
    DENOISE_PASSES,
};
use vetrace_render::{
    Camera, FreeFlightCameraController, PresentModePreference, RenderPlugin, RenderSettings,
};


#[path = "room/scene.rs"]
mod room;
use room::{ball_position, box_rotation, CAMERA_START, CAMERA_TARGET};

/// Frames left out of the averages while the window and pipelines settle.
const WARM_UP_FRAMES: u32 = 30;

/// Running averages for the report printed on exit.
#[derive(Default)]
struct Timings {
    frames: u32,
    seconds: f64,
    trace_us: u64,
    resolve_us: u64,
    dlss_us: u64,
    gpu_frames: u32,
    denoise_us: [u64; DENOISE_PASSES.len()],
    denoise_frames: u32,
}

struct PathTracedRoom {
    camera_controller: FreeFlightCameraController,
    ball: Actor,
    tall_box: Actor,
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
            tall_box: Actor::INVALID,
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

    fn move_objects(&mut self, engine: &mut Engine, dt: f32) {
        if !self.moving || !self.ball.is_alive(engine) { return; }
        self.motion_time += dt;
        if let Some(transform) = engine.raw_world_mut().get_mut::<Transform>(self.ball.entity()) {
            transform.translation = ball_position(self.motion_time);
        }
        if let Some(transform) = engine.raw_world_mut().get_mut::<Transform>(self.tall_box.entity()) {
            transform.rotation = box_rotation(self.motion_time);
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
                self.totals.dlss_us += u64::from(stats.dlss_us.unwrap_or(0));
            }
            if let Some(times) = stats.denoise_us {
                self.totals.denoise_frames += 1;
                for (total, us) in self.totals.denoise_us.iter_mut().zip(times) { *total += u64::from(us); }
            }
        }
        self.frame_seconds += (seconds - self.frame_seconds) * if self.frame_seconds == 0.0 { 1.0 } else { 0.05 };

        let settings = engine.get_resource::<RaytracingSettings>().cloned().unwrap_or_default();
        let Some(panel) = engine.get_resource_mut::<DebugTextOverlayPanel>() else { return; };
        panel.enabled = true;
        panel.title = "Path traced room".into();
        panel.subtitle = match stats.status {
            RaytracingStatus::Active if settings.mode == RaytracingMode::Raw => "Raw, 1 sample".into(),
            RaytracingStatus::Active if settings.mode == RaytracingMode::Denoised => "Denoised".into(),
            RaytracingStatus::Active if settings.mode == RaytracingMode::Dlss => match stats.dlss {
                DlssSupport::Supported if settings.dlss_view == DlssView::Output => "DLSS".into(),
                DlssSupport::Supported => format!("DLSS input: {:?}", settings.dlss_view),
                DlssSupport::Unsupported => "DLSS unsupported: denoised".into(),
                DlssSupport::NotBuilt => "Built without DLSS: denoised".into(),
            },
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
            if stats.photons > 0 { panel.lines.push(format!("Caustics: {} photons", stats.photons)); }
            if stats.dlss_us.is_some() {
                panel.lines.push(format!("GPU DLSS: {}", milliseconds(stats.dlss_us)));
            }
            if let Some(times) = stats.denoise_us {
                for (name, us) in DENOISE_PASSES.iter().zip(times) {
                    panel.lines.push(format!("GPU {name}: {}", milliseconds(Some(us))));
                }
            }
        }
        panel.controls = vec![
            "WASD + mouse: fly, Shift: boost".into(),
            "R: path tracing, V: view mode, N: DLSS input".into(),
            "C: caustics, L: light cache, M: moving objects, Up/Down: samples".into(),
            "Esc: quit".into(),
        ];
    }
}


impl App for PathTracedRoom {
    fn setup(&mut self, engine: &mut Engine) {
        let movers = room::build(engine);
        (self.ball, self.tall_box) = (movers.ball, movers.tall_box);
        engine.insert_resource(DebugTextOverlayPanel::default());
        self.last_frame = Instant::now();
    }

    fn update(&mut self, engine: &mut Engine, _dt: f32) {
        // The loop runs uncapped, so motion follows the clock. Timed runs step
        // by a sixtieth of a second instead, so that each frame of one shows
        // the same as that frame of another.
        let now = Instant::now();
        let seconds = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        let dt = if self.interactive { seconds.min(0.1) } else { 1.0 / 60.0 };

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
            if input.was_key_pressed("N") {
                let next = DlssView::ALL.iter().position(|view| *view == settings.dlss_view).map_or(0, |i| i + 1);
                settings.dlss_view = DlssView::ALL[next % DlssView::ALL.len()];
            }
            if input.was_key_pressed("C") { settings.caustics = !settings.caustics; }
            if input.was_key_pressed("L") { settings.light_cache = !settings.light_cache; }
            if input.was_key_pressed("R") { settings.enabled = !settings.enabled; }
            if input.was_key_pressed("V") {
                settings.mode = match settings.mode {
                    RaytracingMode::Reference => RaytracingMode::Denoised,
                    RaytracingMode::Denoised => RaytracingMode::Dlss,
                    RaytracingMode::Dlss => RaytracingMode::Raw,
                    RaytracingMode::Raw => RaytracingMode::Reference,
                };
            }
            if input.was_key_pressed("ArrowUp") { settings.samples_per_frame = (settings.samples_per_frame * 2).min(64); }
            if input.was_key_pressed("ArrowDown") { settings.samples_per_frame = (settings.samples_per_frame / 2).max(1); }
        }
        self.update_camera(engine, &input, dt);
        self.move_objects(engine, dt);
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
        if totals.dlss_us > 0 {
            println!("  DLSS: {:.3} ms", gpu_ms(totals.dlss_us));
        }
        if totals.denoise_frames > 0 {
            let ms = |us: u64| us as f64 / 1000.0 / f64::from(totals.denoise_frames);
            for (name, us) in DENOISE_PASSES.iter().zip(totals.denoise_us) {
                println!("  denoise {name}: {:.3} ms", ms(us));
            }
            println!("  denoise total: {:.3} ms", ms(totals.denoise_us.iter().sum()));
        }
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
            caustics: flag("--caustics"),
            light_cache: flag("--light-cache"),
            mode: if flag("--raw") {
                RaytracingMode::Raw
            } else if flag("--dlss") {
                RaytracingMode::Dlss
            } else if flag("--denoised") {
                RaytracingMode::Denoised
            } else {
                RaytracingMode::Reference
            },
            dlss_view: value("--view").map_or(DlssView::Output, |i| DlssView::ALL[i as usize % DlssView::ALL.len()]),
            ..RaytracingSettings::default()
        }))
        .run_until_stopped(
            PathTracedRoom::new(flag("--moving"), flag("--pan"), interactive),
            value("--frames").map(|frames| frames as usize),
            // No frame cap, so that the frame rate can be measured.
            0.0,
        )
}
