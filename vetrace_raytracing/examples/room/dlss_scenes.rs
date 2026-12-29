//! Scenes that are hard on DLSS, for `denoise_capture --dlss`. Sizes, colors and the sun
//! are those of the playground's booths, on a lighter ground that shows shadows better.

use glam::{Quat, Vec3};
use vetrace_core::{Actor, Engine, Transform};
use vetrace_render::{AlphaMode, Camera, DirectionalLight, Material, PostProcessing, PrimitiveShape, ShadowMode, ToneMapper};

use crate::room::spawn;

const RED: Vec3 = Vec3::new(0.8, 0.12, 0.08);
const YELLOW: Vec3 = Vec3::new(0.9, 0.65, 0.1);
const GREEN: Vec3 = Vec3::new(0.12, 0.6, 0.18);
const BLUE: Vec3 = Vec3::new(0.1, 0.25, 0.8);
const WHITE: Vec3 = Vec3::new(0.7, 0.7, 0.68);
const GOLD: Vec3 = Vec3::new(1.0, 0.76, 0.33);

/// Linear color of the sky.
pub const SKY: [f32; 4] = [0.35, 0.5, 0.8, 1.0];

#[derive(Clone, Copy, PartialEq)]
pub enum Scene {
    /// A slab slides over the floor, and its shadow with it.
    MovingShadow,
    /// Posts and their shadows stand still while the camera sways.
    StillShadow,
    /// The see-through box of the booth "Many things", with boxes falling into it.
    SeeThrough,
    /// The mirrors and some of the glass of their booths, with the ball that moves there.
    Mirrors,
    /// The glass balls and the gold ring of the booth "Caustics", in the sun. One ball
    /// moves, and the light it focuses with it.
    Caustics,
}

impl Scene {
    pub const ALL: [(&str, Self); 5] = [
        ("moving_shadow", Self::MovingShadow),
        ("still_shadow", Self::StillShadow),
        ("see_through", Self::SeeThrough),
        ("mirrors", Self::Mirrors),
        ("caustics", Self::Caustics),
    ];

    /// Spawns the scene. Returns what [`Self::pose`] moves.
    pub fn build(self, engine: &mut Engine) -> Vec<Actor> {
        engine.insert_resource(Camera { fov_y_radians: 60.0_f32.to_radians(), near: 0.05, far: 200.0, ..Camera::default() });
        engine.insert_resource(PostProcessing { exposure: 0.6, tone_mapper: ToneMapper::Aces, ..PostProcessing::default() });
        let sun = DirectionalLight { direction: Vec3::new(-0.45, -0.75, -0.5), intensity: 4.0, shadow_mode: ShadowMode::Soft, ..DirectionalLight::default() };
        engine.spawn_actor("Sun").with(sun).build();
        let cube = |engine: &mut Engine, size: [f32; 3], at: [f32; 3], turn: f32, material: Material| {
            spawn(engine, "Cube", PrimitiveShape::Cube, size.into(), at.into(), Quat::from_rotation_y(turn.to_radians()), material)
        };
        let ball = |engine: &mut Engine, size: f32, at: [f32; 3], material: Material| {
            spawn(engine, "Ball", PrimitiveShape::Sphere, Vec3::splat(size), at.into(), Quat::IDENTITY, material)
        };
        let metal = |roughness| Material { base_color: Vec3::splat(0.95), metallic: 1.0, roughness, ..Material::default() };
        let glass = |color: [f32; 3]| Material { base_color: color.into(), is_glass: true, ior: 1.5, roughness: 0.0, ..Material::default() };
        let ground = Material { base_color: WHITE, roughness: 0.75, ..Material::default() };
        cube(engine, [60.0, 0.2, 60.0], [0.0, -0.1, 0.0], 0.0, ground);
        match self {
            Self::MovingShadow => {
                cube(engine, [1.0, 1.0, 1.0], [2.6, 0.5, -1.5], 25.0, matte(RED));
                vec![cube(engine, [1.6, 0.2, 1.6], [0.0, 2.6, 0.0], 0.0, matte(YELLOW))]
            }
            Self::StillShadow => {
                for (i, color) in [RED, YELLOW, GREEN, BLUE].into_iter().enumerate() {
                    cube(engine, [0.3, 1.0 + 0.5 * i as f32, 0.3], [-3.0 + 2.0 * i as f32, 0.5 + 0.25 * i as f32, -1.0], 30.0, matte(color));
                }
                Vec::new()
            }
            Self::SeeThrough => {
                let pane = Material { base_color: Vec3::new(0.6, 0.8, 0.9), roughness: 0.75, alpha: 0.25, alpha_mode: AlphaMode::Blend, ..Material::default() };
                // Clear of the ground: which of two faces in one place is seen is chance.
                for side in [-1.0, 1.0] {
                    cube(engine, [0.2, 2.0, 6.0], [side * 4.0, 1.005, -0.6], 0.0, pane.clone());
                    cube(engine, [8.2, 2.0, 0.2], [0.0, 1.005, -0.6 + side * 3.0], 0.0, pane.clone());
                }
                let mut falling = Vec::new();
                for i in 0..40 {
                    let size = 0.35 + (i * 7 % 5) as f32 * 0.05;
                    let place = [-3.0 + (i * 37 % 60) as f32 / 10.0, size * 0.5, -2.6 + (i * 53 % 40) as f32 / 10.0];
                    let color = [RED, YELLOW, GREEN, BLUE][i % 4];
                    let actor = cube(engine, [size; 3], place, (i * 31) as f32, matte(color));
                    if i % 5 == 0 { falling.push(actor); }
                }
                falling
            }
            Self::Mirrors => {
                cube(engine, [5.0, 2.8, 0.08], [-2.2, 1.7, -3.2], 0.0, metal(0.0));
                ball(engine, 1.8, [3.4, 1.4, -2.2], metal(0.01));
                cube(engine, [1.3; 3], [1.4, 0.66, 0.4], 30.0, metal(0.28));
                cube(engine, [0.8; 3], [-3.6, 0.4, -0.9], 20.0, matte(RED));
                ball(engine, 1.4, [-0.6, 0.71, 1.4], glass([1.0; 3]));
                cube(engine, [1.4, 1.8, 0.03], [-2.4, 0.91, 1.2], -20.0, Material { thin_glass: true, ..glass([0.75, 0.9, 1.0]) });
                vec![ball(engine, 0.7, [0.0; 3], Material { roughness: 0.4, ..matte(YELLOW) })]
            }
            Self::Caustics => {
                ball(engine, 1.3, [-2.6, 0.9, 0.6], glass([1.0; 3]));
                // A ring of flat pieces, which throws a fan of light.
                for i in 0..24 {
                    let angle = i as f32 * 15.0;
                    let (sin, cos) = angle.to_radians().sin_cos();
                    cube(engine, [0.28, 0.5, 0.03], [2.9 + sin * 0.95, 0.25, 0.6 + cos * 0.95], angle, Material { base_color: GOLD, ..metal(0.03) });
                }
                vec![ball(engine, 0.9, [0.0; 3], glass([1.0, 0.55, 0.15]))]
            }
        }
    }

    /// Moves everything to where it is after `time` seconds.
    pub fn pose(self, engine: &mut Engine, movers: &[Actor], time: f32) {
        for (i, mover) in movers.iter().enumerate() {
            let Some(transform) = engine.raw_world_mut().get_mut::<Transform>(mover.entity()) else { continue };
            match self {
                Self::MovingShadow => transform.translation.x = (time * 1.4).sin() * 2.5,
                Self::StillShadow => {}
                Self::SeeThrough => {
                    // Each falls again and again, turning.
                    let fallen = (time + i as f32 * 0.17) % 1.0;
                    transform.translation.y = 0.3 + 4.0 * (1.0 - fallen * fallen);
                    transform.rotation = Quat::from_rotation_y(i as f32) * Quat::from_rotation_x(time * 2.0);
                }
                Self::Caustics => transform.translation = Vec3::new((time * 1.1).sin() * 0.9, 0.9, 0.4),
                Self::Mirrors => {
                    transform.translation = Vec3::new(-2.2 + (time * 1.1).sin() * 1.8, 0.8 + (time * 2.4).sin().abs() * 0.7, -1.2);
                }
            }
        }
        // The tour's sway, except where only the shadow is to move.
        let sway = if self == Self::MovingShadow { 0.0 } else { (time * 0.7).sin() * 1.2 };
        if let Some(camera) = engine.get_resource_mut::<Camera>() {
            camera.position = Vec3::new(sway, 2.3, 7.4);
            camera.target = Vec3::new(0.0, 1.35, -1.0);
        }
    }
}

fn matte(color: Vec3) -> Material { Material { base_color: color, roughness: 0.6, ..Material::default() } }
