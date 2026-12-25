//! Path traces any glTF models under a sun you can move.
//!
//! `cargo run --release -p vetrace_raytracing --example gltf_viewer -- Sponza.gltf DamagedHelmet.glb@-3,1.5,0`
//!
//! `@x,y,z` places a model. `--from x,y,z` and `--to x,y,z` place the camera.
//! `--sun TURN,HEIGHT` aims the sun in degrees, and `--exposure` brightens the
//! picture. `--denoised`, `--dlss` or `--raster` starts in that view, and
//! `--width` and `--height` set the window size.
//!
//! Controls:
//! - Mouse + W/A/S/D: fly; E/Space up, Q/Ctrl down; Shift: faster
//! - Left / Right: turn the sun, Up / Down: raise or lower it
//! - R: switch between path tracing and the normal renderer
//! - V: cycle reference (accumulating), denoised, and DLSS
//! - Escape: quit

use std::error::Error;
use std::time::Instant;

use glam::{Quat, Vec3};
use vetrace_core::{Actor, App, AppBuilder, DebugTextOverlayPanel, Engine, InputState, Transform};
use vetrace_raytracing::{DlssSupport, RaytracingMode, RaytracingPlugin, RaytracingSettings, RaytracingStats, RaytracingStatus};
use vetrace_render::{
    load_gltf_actor, Camera, DirectionalLight, FreeFlightCameraController, PostProcessing, RenderPlugin, RenderSettings,
    ShadowMode,
};

struct Viewer {
    models: Vec<(String, Vec3)>,
    camera: Camera,
    exposure: f32,
    controller: FreeFlightCameraController,
    sun: Option<Actor>,
    /// Compass direction and height of the sun, in radians.
    sun_angles: (f32, f32),
    last_frame: Instant,
    frame_seconds: f32,
}

impl Viewer {
    fn sun_direction(&self) -> Vec3 {
        let (turn, height) = self.sun_angles;
        Quat::from_rotation_y(turn) * Quat::from_rotation_x(-height) * Vec3::NEG_Z
    }
}

impl App for Viewer {
    fn setup(&mut self, engine: &mut Engine) {
        for (path, position) in &self.models {
            match load_gltf_actor(engine, path) {
                Ok(model) => {
                    if let Some(transform) = engine.raw_world_mut().get_mut::<Transform>(model.entity()) {
                        transform.translation += *position;
                    }
                }
                Err(error) => eprintln!("could not load {path}: {error:#}"),
            }
        }
        engine.insert_resource(self.camera.clone());
        engine.insert_resource(PostProcessing { exposure: self.exposure, ..PostProcessing::default() });
        engine.insert_resource(DebugTextOverlayPanel { enabled: true, title: "glTF viewer".into(), ..Default::default() });
        let sun = DirectionalLight {
            direction: self.sun_direction(),
            color: Vec3::new(1.0, 0.93, 0.82),
            intensity: 8.0,
            shadow_mode: ShadowMode::Soft,
            ..DirectionalLight::default()
        };
        self.sun = Some(engine.spawn_actor("sun").with(Transform::default()).with(sun).build());
        self.last_frame = Instant::now();
    }

    fn update(&mut self, engine: &mut Engine, _dt: f32) {
        // The loop runs uncapped, so movement follows the clock.
        let seconds = self.last_frame.elapsed().as_secs_f32();
        self.last_frame = Instant::now();
        let dt = seconds.min(0.1);
        self.frame_seconds += (seconds - self.frame_seconds) * if self.frame_seconds == 0.0 { 1.0 } else { 0.05 };

        let input = engine.get_resource::<InputState>().cloned().unwrap_or_default();
        if input.was_key_pressed("Escape") || input.quit_requested() { engine.stop(); }
        if let Some(camera) = engine.get_resource_mut::<Camera>() { self.controller.update(&input, camera, dt); }

        let axis = |more: &str, less: &str| {
            f32::from(u8::from(input.is_key_down(more))) - f32::from(u8::from(input.is_key_down(less)))
        };
        let (turn, rise) = (axis("ArrowLeft", "ArrowRight") * dt * 0.6, axis("ArrowUp", "ArrowDown") * dt * 0.4);
        if turn != 0.0 || rise != 0.0 {
            self.sun_angles = (self.sun_angles.0 + turn, (self.sun_angles.1 + rise).clamp(0.05, 1.55));
            let direction = self.sun_direction();
            if let Some(light) = self.sun.and_then(|sun| engine.raw_world_mut().get_mut::<DirectionalLight>(sun.entity())) {
                light.direction = direction;
            }
        }

        let Some(settings) = engine.get_resource_mut::<RaytracingSettings>() else { return; };
        if input.was_key_pressed("R") { settings.enabled = !settings.enabled; }
        if input.was_key_pressed("V") {
            settings.mode = match settings.mode {
                RaytracingMode::Reference => RaytracingMode::Denoised,
                RaytracingMode::Denoised => RaytracingMode::Dlss,
                _ => RaytracingMode::Reference,
            };
        }
        let mode = settings.mode;
        let stats = engine.get_resource::<RaytracingStats>().copied().unwrap_or_default();
        let Some(panel) = engine.get_resource_mut::<DebugTextOverlayPanel>() else { return; };
        panel.subtitle = match (stats.status, mode) {
            (RaytracingStatus::Active, RaytracingMode::Reference) => format!("Reference, {} samples", stats.accumulated_samples),
            (RaytracingStatus::Active, RaytracingMode::Dlss) if stats.dlss != DlssSupport::Supported => "No DLSS: denoised".into(),
            (RaytracingStatus::Active, mode) => format!("{mode:?}"),
            _ => "Normal renderer".into(),
        };
        panel.status = format!("{:.0} fps", 1.0 / self.frame_seconds.max(1.0e-6));
        panel.lines = vec![format!("{} triangles", stats.triangles)];
        panel.controls = vec!["WASD + mouse: fly, arrows: sun".into(), "R: path tracing, V: view mode, Esc: quit".into()];
    }
}

fn numbers<const N: usize>(text: &str) -> Result<[f32; N], String> {
    let parts: Vec<f32> = text.split(',').map_while(|part| part.trim().parse().ok()).collect();
    parts.try_into().map_err(|_| format!("expected {N} numbers with commas between them but got `{text}`"))
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut models = Vec::new();
    let mut camera = Camera { position: Vec3::new(0.0, 1.5, 4.0), target: Vec3::Y, ..Camera::default() };
    let mut settings = RenderSettings {
        title: "Vetrace glTF viewer".into(),
        // The sky, which also lights the scene.
        clear_color: [0.42, 0.62, 1.0, 1.0],
        // Large scenes pass the default limit, and then lose shadows.
        shadow_max_vertices: u32::MAX,
        cursor_grab: true,
        cursor_visible: false,
        ..RenderSettings::default()
    };
    // Brighter than a real sky, so that courtyards and rooms are not black next to sunlight.
    let mut raytracing = RaytracingSettings { sky_light: 4.0, ..RaytracingSettings::default() };
    let mut exposure = 2.0;
    let mut sun_angles = [-60.0, 65.0];
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--from" => camera.position = numbers(&value()?)?.into(),
            "--to" => camera.target = numbers(&value()?)?.into(),
            "--sun" => sun_angles = numbers(&value()?)?,
            "--exposure" => exposure = value()?.parse()?,
            "--width" => settings.width = value()?.parse()?,
            "--height" => settings.height = value()?.parse()?,
            "--denoised" => raytracing.mode = RaytracingMode::Denoised,
            "--dlss" => raytracing.mode = RaytracingMode::Dlss,
            "--raster" => raytracing.enabled = false,
            _ => match arg.rsplit_once('@') {
                Some((path, position)) => models.push((path.to_owned(), numbers(position)?.into())),
                None => models.push((arg, Vec3::ZERO)),
            },
        }
    }
    if models.is_empty() { return Err("name at least one .gltf or .glb file".into()); }

    let viewer = Viewer {
        models,
        camera,
        exposure,
        controller: FreeFlightCameraController::default(),
        sun: None,
        sun_angles: (sun_angles[0].to_radians(), sun_angles[1].to_radians()),
        last_frame: Instant::now(),
        frame_seconds: 0.0,
    };
    AppBuilder::new()
        .insert_resource(settings)
        .add_plugin(RenderPlugin::new())
        .add_plugin(RaytracingPlugin::new(raytracing))
        .run_until_stopped(viewer, None, 0.0)
}
