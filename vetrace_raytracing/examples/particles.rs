//! A campfire with smoke, a fountain of sparks, and explosions.
//!
//! `cargo run --release -p vetrace_raytracing --example particles`
//!
//! `--denoised`, `--dlss` or `--raster` starts in that view. `--many N` adds an
//! emitter with N particles, and `--step 0.016` advances every frame by that
//! many seconds, however long it took.
//!
//! Controls: mouse + W/A/S/D to fly, E sets off an explosion, R switches
//! between path tracing and the normal renderer, V cycles the path tracing
//! modes, Escape quits.

use std::error::Error;
use std::time::Instant;

use glam::{Quat, Vec3};
use vetrace_core::{Actor, App, AppBuilder, DebugTextOverlayPanel, Engine, InputState, Transform};
use vetrace_particles::{EmitterShape, ParticleBundle, ParticleEmitter, Particles, ParticlesPlugin};
use vetrace_raytracing::{RaytracingMode, RaytracingPlugin, RaytracingSettings};
use vetrace_render::*;

#[derive(Default)]
struct Demo {
    controller: FreeFlightCameraController,
    sparks: Option<Actor>,
    /// Seconds until the next shower of sparks and the next explosion.
    next_sparks: f32,
    next_explosion: f32,
    explosions: u32,
    many: u32,
    frame_seconds: f32,
}

fn at(x: f32, y: f32, z: f32) -> Transform { Transform { translation: Vec3::new(x, y, z), ..Transform::default() } }

fn solid(engine: &mut Engine, primitive: PrimitiveShape, size: Vec3, place: Transform, color: Vec3) {
    let material = Material { base_color: color, roughness: 0.85, ..Material::default() };
    let renderable = Renderable { visible: true, ..Renderable::default() };
    engine.spawn_actor("solid").with(place).bundle(RenderBundle { shape: Shape { primitive, size }, material, renderable }).build();
}

/// A fireball with sparks and smoke, all of which clean up after themselves.
fn explode(engine: &mut Engine, place: Transform) {
    engine.spawn_actor("fireball").with(place.clone()).bundle(ParticleBundle::explosion()).build();

    let mut sparks = ParticleBundle::sparks();
    sparks.emitter = ParticleEmitter { burst: 120, spread: 100.0, max_speed: 11.0, despawn_when_done: true, ..sparks.emitter };
    engine.spawn_actor("explosion sparks").with(place.clone()).bundle(sparks).build();

    let mut smoke = ParticleBundle::smoke();
    smoke.emitter = ParticleEmitter {
        rate: 0.0,
        burst: 18,
        shape: EmitterShape::Sphere,
        shape_size: Vec3::splat(1.6),
        max_lifetime: 3.5,
        fade_in: 0.35,
        despawn_when_done: true,
        ..smoke.emitter
    };
    engine.spawn_actor("explosion smoke").with(place).bundle(smoke).build();
}

impl App for Demo {
    fn setup(&mut self, engine: &mut Engine) {
        engine.insert_resource(Camera { position: Vec3::new(0.3, 1.9, 6.8), target: Vec3::new(0.2, 1.1, 0.0), ..Camera::default() });
        engine.insert_resource(DebugTextOverlayPanel { enabled: true, title: "Particles".into(), ..Default::default() });
        let moon = DirectionalLight {
            direction: Vec3::new(0.5, -0.7, -0.45),
            color: Vec3::new(0.55, 0.68, 1.0),
            intensity: 0.35,
            shadow_mode: ShadowMode::Soft,
            ..DirectionalLight::default()
        };
        engine.spawn_actor("moon").with(Transform::default()).with(moon).build();

        solid(engine, PrimitiveShape::Plane, Vec3::splat(40.0), at(0.0, 0.0, 0.0), Vec3::new(0.3, 0.29, 0.27));
        solid(engine, PrimitiveShape::Cube, Vec3::new(9.0, 3.0, 0.4), at(0.0, 1.5, -3.2), Vec3::new(0.5, 0.42, 0.36));
        for (x, z, height) in [(-2.9, -0.9, 1.5), (1.2, -1.5, 0.9), (3.4, 0.3, 1.2), (-0.7, 1.5, 0.35)] {
            solid(engine, PrimitiveShape::Cube, Vec3::new(0.45, height, 0.45), at(x, height * 0.5, z), Vec3::new(0.55, 0.52, 0.48));
        }
        for turn in 0..5 {
            let rotation = Quat::from_rotation_y(turn as f32 * 1.257) * Quat::from_rotation_z(1.2);
            let place = Transform { rotation, ..at(-1.0, 0.1, 0.2) };
            solid(engine, PrimitiveShape::Cube, Vec3::new(0.1, 0.75, 0.1), place, Vec3::new(0.16, 0.1, 0.06));
        }

        engine.spawn_actor("fire").with(at(-1.0, 0.25, 0.2)).bundle(ParticleBundle::fire()).build();
        engine.spawn_actor("smoke").with(at(-1.0, 1.2, 0.2)).bundle(ParticleBundle::smoke()).build();
        self.sparks = Some(engine.spawn_actor("sparks").with(at(1.2, 0.95, -1.5)).bundle(ParticleBundle::sparks()).build());

        if self.many > 0 {
            let emitter = ParticleEmitter {
                rate: self.many as f32 / 2.0,
                max_particles: self.many,
                shape: EmitterShape::Box,
                shape_size: Vec3::new(8.0, 0.1, 5.0),
                min_lifetime: 2.0,
                start_size: 0.03,
                end_size: 0.03,
                turbulence: 1.0,
                ..ParticleEmitter::default()
            };
            engine.spawn_actor("many").with(at(0.0, 0.0, 0.0)).bundle(ParticleBundle { emitter, ..ParticleBundle::default() }).build();
        }
        (self.next_sparks, self.next_explosion) = (2.0, 3.0);
    }

    fn update(&mut self, engine: &mut Engine, dt: f32) {
        self.frame_seconds += (dt - self.frame_seconds) * if self.frame_seconds == 0.0 { 1.0 } else { 0.05 };
        let input = engine.get_resource::<InputState>().cloned().unwrap_or_default();
        if input.was_key_pressed("Escape") || input.quit_requested() { engine.stop(); }
        if let Some(camera) = engine.get_resource_mut::<Camera>() { self.controller.update(&input, camera, dt); }
        if let Some(settings) = engine.get_resource_mut::<RaytracingSettings>() {
            if input.was_key_pressed("R") { settings.enabled = !settings.enabled; }
            if input.was_key_pressed("V") {
                settings.mode = match settings.mode {
                    RaytracingMode::Reference => RaytracingMode::Denoised,
                    RaytracingMode::Denoised => RaytracingMode::Dlss,
                    _ => RaytracingMode::Reference,
                };
            }
        }

        self.next_sparks -= dt;
        if self.next_sparks <= 0.0 {
            self.next_sparks = 2.0;
            // Emitting again repeats the burst.
            if let Some(emitter) = self.sparks.and_then(|sparks| sparks.get_component_mut::<ParticleEmitter>(engine)) {
                emitter.emitting = true;
            }
        }
        self.next_explosion -= dt;
        if self.next_explosion <= 0.0 || input.was_key_pressed("E") {
            self.next_explosion = 5.0;
            self.explosions += 1;
            explode(engine, at(2.3 + (self.explosions as f32 * 2.4).sin() * 1.2, 1.1, -0.6));
        }

        let count: usize = engine.raw_world().query::<Particles>().iter().map(|(_, particles)| particles.count()).sum();
        if let Some(panel) = engine.get_resource_mut::<DebugTextOverlayPanel>() {
            panel.subtitle = format!("{count} particles");
            panel.status = format!("{:.0} fps", 1.0 / self.frame_seconds.max(1.0e-6));
            panel.controls = vec!["WASD + mouse: fly, E: explosion".into(), "R: path tracing, V: view mode, Esc: quit".into()];
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut demo = Demo::default();
    let mut raytracing = RaytracingSettings { mode: RaytracingMode::Denoised, ..RaytracingSettings::default() };
    let mut step = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--denoised" => raytracing.mode = RaytracingMode::Denoised,
            "--dlss" => raytracing.mode = RaytracingMode::Dlss,
            "--raster" => raytracing.enabled = false,
            "--many" => demo.many = args.next().ok_or("--many needs a number")?.parse()?,
            "--step" => step = Some(args.next().ok_or("--step needs a number of seconds")?.parse()?),
            other => return Err(format!("unknown option `{other}`").into()),
        }
    }
    let settings = RenderSettings {
        title: "Vetrace particles".into(),
        clear_color: [0.012, 0.018, 0.04, 1.0],
        // It is night: only the moon and the fire give light.
        ambient_fallback_scale: 0.08,
        cursor_grab: true,
        cursor_visible: false,
        ..RenderSettings::default()
    };
    let mut app = AppBuilder::new()
        .insert_resource(settings)
        .add_plugin(RenderPlugin::new())
        .add_plugin(ParticlesPlugin::new())
        .add_plugin(RaytracingPlugin::new(raytracing))
        .build(demo);
    app.initialize()?;
    let mut last = Instant::now();
    while app.engine().is_running() {
        let now = Instant::now();
        let elapsed = (now - std::mem::replace(&mut last, now)).as_secs_f32().min(0.25);
        app.run_frame(step.unwrap_or(elapsed))?;
    }
    app.shutdown();
    Ok(())
}
