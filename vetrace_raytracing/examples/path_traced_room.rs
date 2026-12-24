//! A small room lit by one ceiling panel, path traced on the GPU's ray tracing
//! hardware.
//!
//! `cargo run --release -p vetrace_raytracing --example path_traced_room`
//!
//! Controls:
//! - R: switch between path tracing and the normal renderer
//! - Space: pause/resume the camera orbit (the image sharpens while paused)
//! - Up / Down: more or fewer samples per frame
//! - Escape: quit
//!
//! `--raster` starts with the normal renderer, `--orbit` starts moving, and
//! `--frames N` quits after N frames.

use std::error::Error;
use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Quat, Vec3};
use vetrace_core::{App, AppBuilder, Engine, InputState, Transform};
use vetrace_raytracing::{RaytracingPlugin, RaytracingSettings, RaytracingStats};
use vetrace_render::{
    Camera, Material, PostProcessing, PrimitiveShape, RenderAssets, RenderBundle, RenderPlugin, RenderSettings,
    Renderable, Shape, TextureAsset, ToneMapper,
};

const ROOM: Vec3 = Vec3::new(6.0, 3.6, 6.0);

struct PathTracedRoom {
    orbiting: bool,
    angle: f32,
    last_report: u32,
}

impl PathTracedRoom {
    fn place_camera(&self, engine: &mut Engine) {
        let target = Vec3::new(0.0, 1.45, -0.6);
        let offset = Vec3::new(self.angle.sin() * 2.0, 0.35, 2.9 + self.angle.cos() * 0.55);
        engine.insert_resource(Camera {
            position: target + offset,
            target,
            fov_y_radians: 66.0_f32.to_radians(),
            near: 0.05,
            far: 50.0,
            ..Camera::default()
        });
    }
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
        self.place_camera(engine);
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
        spawn(engine, "Clay ball", Sphere, Vec3::splat(0.6), Vec3::new(-0.75, 0.3, 0.35), Quat::IDENTITY, paint([0.72, 0.36, 0.22], 0.55));
    }

    fn update(&mut self, engine: &mut Engine, dt: f32) {
        let pressed = |engine: &Engine, key: &str| {
            engine.get_resource::<InputState>().is_some_and(|input| input.was_key_pressed(key))
        };
        if pressed(engine, "Escape") || engine.get_resource::<InputState>().is_some_and(InputState::quit_requested) {
            engine.stop();
        }
        if pressed(engine, "Space") { self.orbiting = !self.orbiting; }
        let (toggle, more, fewer) = (pressed(engine, "R"), pressed(engine, "ArrowUp"), pressed(engine, "ArrowDown"));
        if let Some(settings) = engine.get_resource_mut::<RaytracingSettings>() {
            if toggle { settings.enabled = !settings.enabled; }
            if more { settings.samples_per_frame = (settings.samples_per_frame * 2).min(64); }
            if fewer { settings.samples_per_frame = (settings.samples_per_frame / 2).max(1); }
        }
        if self.orbiting {
            self.angle += dt * 0.35;
            self.place_camera(engine);
        }
        if let Some(stats) = engine.get_resource::<RaytracingStats>().copied() {
            if stats.accumulated_samples / 64 != self.last_report {
                self.last_report = stats.accumulated_samples / 64;
                println!("{stats:?}");
            }
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| args.iter().any(|arg| arg == name);
    let value = |name: &str| args.iter().position(|arg| arg == name).and_then(|i| args.get(i + 1)?.parse::<u32>().ok());
    AppBuilder::new()
        .insert_resource(RenderSettings {
            title: "Vetrace path traced room".into(),
            width: value("--width").unwrap_or(1280),
            height: value("--height").unwrap_or(720),
            clear_color: [0.0, 0.0, 0.0, 1.0],
            cursor_grab: false,
            cursor_visible: true,
            ..RenderSettings::default()
        })
        .add_plugin(RenderPlugin::new())
        .add_plugin(RaytracingPlugin::new(RaytracingSettings {
            enabled: !flag("--raster"),
            samples_per_frame: value("--samples").unwrap_or(1),
            ..RaytracingSettings::default()
        }))
        .run_until_stopped(
            PathTracedRoom { orbiting: flag("--orbit"), angle: 0.0, last_report: 0 },
            value("--frames").map(|frames| frames as usize),
            1.0 / 60.0,
        )
}
