//! Sprites in a 3D scene: trees, rising smoke, a fire that lights the ground,
//! and a sign that doesn't turn, next to a mirror.
//!
//! `cargo run --release -p vetrace_raytracing --example sprites`
//!
//! `--denoised`, `--dlss` or `--raster` starts in that view.
//!
//! Controls: mouse + W/A/S/D to fly, R switches between path tracing and the
//! normal renderer, V cycles the path tracing modes, Escape quits.

use std::error::Error;
use std::time::Instant;

use glam::{Quat, Vec2, Vec3};
use vetrace_core::{Actor, App, AppBuilder, Engine, InputState, Transform};
use vetrace_raytracing::{RaytracingMode, RaytracingPlugin, RaytracingSettings};
use vetrace_render::*;

const SIZE: u32 = 128;
const PUFFS: usize = 6;

#[derive(Default)]
struct Sprites {
    controller: FreeFlightCameraController,
    puffs: Vec<Actor>,
    started: Option<Instant>,
    last_frame: Option<Instant>,
}

/// Paints a picture from a colour and alpha per point; x goes from -1 to 1 and
/// y from 0 at the bottom to 1 at the top.
fn paint(engine: &mut Engine, name: &str, color: impl Fn(f32, f32) -> [f32; 4]) -> Option<TextureHandle> {
    let rgba8 = (0..SIZE * SIZE)
        .flat_map(|i| {
            let x = ((i % SIZE) as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let y = 1.0 - ((i / SIZE) as f32 + 0.5) / SIZE as f32;
            color(x, y).map(|value| (value.clamp(0.0, 1.0) * 255.0) as u8)
        })
        .collect();
    let texture = TextureAsset { name: name.into(), width: SIZE, height: SIZE, rgba8, ..TextureAsset::default() };
    Some(engine.get_resource_mut::<RenderAssets>()?.insert_texture(texture))
}

fn solid(engine: &mut Engine, primitive: PrimitiveShape, size: Vec3, place: Transform, material: Material) {
    let renderable = Renderable { visible: true, ..Renderable::default() };
    engine.spawn_actor("solid").with(place).bundle(RenderBundle { shape: Shape { primitive, size }, material, renderable }).build();
}

fn at(x: f32, y: f32, z: f32) -> Transform { Transform { translation: Vec3::new(x, y, z), ..Transform::default() } }

impl App for Sprites {
    fn setup(&mut self, engine: &mut Engine) {
        engine.insert_resource(Camera { position: Vec3::new(0.4, 1.7, 6.5), target: Vec3::new(0.0, 1.1, 0.0), ..Camera::default() });
        engine
            .spawn_actor("sun")
            .with(Transform::default())
            .with(DirectionalLight { direction: Vec3::new(-0.5, -0.55, -0.6), color: Vec3::new(1.0, 0.8, 0.6), intensity: 2.0, shadow_mode: ShadowMode::Soft, ..DirectionalLight::default() })
            .build();
        solid(engine, PrimitiveShape::Plane, Vec3::splat(30.0), at(0.0, 0.0, 0.0), Material { base_color: Vec3::new(0.35, 0.42, 0.3), roughness: 1.0, ..Material::default() });
        solid(engine, PrimitiveShape::Cube, Vec3::new(3.2, 2.4, 0.1), Transform { rotation: Quat::from_rotation_y(0.35), ..at(-2.2, 1.2, -1.6) }, Material { base_color: Vec3::splat(0.95), metallic: 1.0, roughness: 0.02, ..Material::default() });

        // Hard edges, and shadows in both renderers.
        let tree = paint(engine, "tree", |x, y| {
            let crown = y > 0.2 && x.abs() < (1.0 - y) * 0.9 * (0.65 + 0.35 * ((y * 4.0).fract()));
            let trunk = y <= 0.22 && x.abs() < 0.09;
            let shade = 0.7 + 0.3 * (x * 23.0).sin() * (y * 31.0).cos();
            if trunk { [0.4, 0.27, 0.16, 1.0] } else { [0.2 * shade, 0.5 * shade, 0.22 * shade, f32::from(u8::from(crown))] }
        });
        for (x, z, height) in [(2.6, -1.6, 2.6), (3.6, -0.4, 2.0), (1.5, -3.0, 3.2)] {
            engine
                .spawn_actor("tree")
                .with(at(x, height * 0.5, z))
                .with(Sprite3D { texture: tree, size: Vec2::new(height * 0.75, height), ..Sprite3D::default() })
                .with(Material { alpha_mode: AlphaMode::Mask, roughness: 1.0, ..Material::default() })
                .build();
        }

        // Glows in the shape and colours of its picture.
        let fire = paint(engine, "fire", |x, y| {
            let width = (y * 9.0).sqrt().min(1.0) * (1.0 - y).powf(0.8) * 0.8 + 0.02;
            let inside = (1.0 - (x / width).abs()).clamp(0.0, 1.0);
            [1.0, 0.25 + 0.65 * inside * (1.0 - y), 0.05 + 0.3 * (inside - 0.6).max(0.0), (inside * 2.5).min(1.0)]
        });
        engine
            .spawn_actor("fire")
            .with(at(0.3, 0.55, 0.6))
            .with(Sprite3D { texture: fire, size: Vec2::new(0.8, 1.1), ..Sprite3D::default() })
            .with(Material { base_color: Vec3::ZERO, emissive: Vec3::splat(6.0), ..Material::default() })
            .build();

        let smoke = paint(engine, "smoke", |x, y| {
            let distance = (x * x + (y * 2.0 - 1.0).powi(2)).sqrt();
            [0.75, 0.75, 0.78, (1.0 - distance).max(0.0).powi(2) * 0.8]
        });
        self.puffs = (0..PUFFS)
            .map(|_| {
                engine
                    .spawn_actor("smoke")
                    .with(at(0.3, 1.2, 0.6))
                    .with(Sprite3D { texture: smoke, ..Sprite3D::default() })
                    .with(Material { roughness: 1.0, ..Material::default() })
                    .build()
            })
            .collect();

        let sign = paint(engine, "sign", |x, y| {
            let arrow = (y - 0.5).abs() < 0.08 && x > -0.6 && x < 0.3 || x >= 0.2 && (y - 0.5).abs() < (0.7 - x) * 0.55;
            if arrow { [0.95, 0.9, 0.8, 1.0] } else { [0.5, 0.15, 0.12, 1.0] }
        });
        engine
            .spawn_actor("sign")
            .with(Transform { rotation: Quat::from_rotation_y(-0.5), ..at(-1.9, 0.6, 1.2) })
            .with(Sprite3D { texture: sign, size: Vec2::new(1.2, 0.8), billboard: false, ..Sprite3D::default() })
            .with(Material { alpha_mode: AlphaMode::Mask, ..Material::default() })
            .build();
    }

    fn update(&mut self, engine: &mut Engine, _dt: f32) {
        let now = Instant::now();
        let dt = self.last_frame.replace(now).map_or(0.0, |last| (now - last).as_secs_f32()).min(0.1);
        let seconds = (now - *self.started.get_or_insert(now)).as_secs_f32();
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

        // The smoke stands still in reference mode, which sharpens over time.
        let still = engine.get_resource::<RaytracingSettings>().is_some_and(|s| s.enabled && s.mode == RaytracingMode::Reference);
        let time = if still { 0.0 } else { seconds * 0.25 };
        for (index, puff) in self.puffs.iter().enumerate() {
            let age = (time + index as f32 / PUFFS as f32).fract();
            let world = engine.raw_world_mut();
            if let Some(transform) = world.get_mut::<Transform>(puff.entity()) {
                transform.translation = Vec3::new(0.3 + (age * 5.0 + index as f32).sin() * 0.15, 1.1 + age * 2.0, 0.6);
                transform.scale = Vec3::splat(0.5 + age * 1.1);
            }
            if let Some(material) = world.get_mut::<Material>(puff.entity()) { material.alpha = (1.0 - age) * (age * 8.0).min(1.0); }
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut raytracing = RaytracingSettings { sky_light: 1.5, ..RaytracingSettings::default() };
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--denoised" => raytracing.mode = RaytracingMode::Denoised,
            "--dlss" => raytracing.mode = RaytracingMode::Dlss,
            "--raster" => raytracing.enabled = false,
            other => return Err(format!("unknown option `{other}`").into()),
        }
    }
    let settings = RenderSettings {
        title: "Vetrace sprites".into(),
        clear_color: [0.2, 0.27, 0.42, 1.0],
        cursor_grab: true,
        cursor_visible: false,
        ..RenderSettings::default()
    };
    AppBuilder::new()
        .insert_resource(settings)
        .add_plugin(RenderPlugin::new())
        .add_plugin(RaytracingPlugin::new(raytracing))
        .run_until_stopped(Sprites::default(), None, 0.0)
}
