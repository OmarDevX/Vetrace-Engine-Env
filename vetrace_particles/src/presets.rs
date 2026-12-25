use glam::{Vec3, Vec4};
use vetrace_core::{Actor, ActorError, Bundle, Engine};
use vetrace_render::{AlphaMode, EmissiveLightEmitter, Material};

use crate::{Curve, EmitterShape, Gradient, ParticleCollision, ParticleEmitter};

/// An emitter and the look of its particles, ready to add to an entity.
///
/// Every part can be changed first. Scale the entity to scale an effect.
#[derive(Clone, Debug, Default)]
pub struct ParticleBundle {
    pub emitter: ParticleEmitter,
    pub material: Material,
    /// Stands in for the glow in the normal renderer, which only lights the
    /// scene with lights. The path tracer uses the particles themselves.
    pub light: Option<EmissiveLightEmitter>,
}

impl Bundle for ParticleBundle {
    fn insert(self, actor: Actor, engine: &mut Engine) -> Result<(), ActorError> {
        actor.insert(engine, self.emitter)?;
        actor.insert(engine, self.material)?;
        if let Some(light) = self.light { actor.insert(engine, light)?; }
        Ok(())
    }
}

/// Gives light, and reflects none.
fn glowing(strength: f32) -> Material {
    Material { base_color: Vec3::ZERO, emissive: Vec3::splat(strength), roughness: 1.0, ..Material::default() }
}

fn light(intensity: f32, range: f32) -> Option<EmissiveLightEmitter> {
    Some(EmissiveLightEmitter { intensity, range, ..EmissiveLightEmitter::default() })
}

impl ParticleBundle {
    /// All of them by name, for menus.
    pub const PRESETS: [(&str, fn() -> Self); 8] = [
        ("Fire", Self::fire),
        ("Smoke", Self::smoke),
        ("Sparks", Self::sparks),
        ("Explosion", Self::explosion),
        ("Rain", Self::rain),
        ("Snow", Self::snow),
        ("Confetti", Self::confetti),
        ("Magic", Self::magic),
    ];

    /// A campfire about one unit high.
    pub fn fire() -> Self {
        Self {
            emitter: ParticleEmitter {
                rate: 160.0,
                prewarm: 1.0,
                shape: EmitterShape::Disc,
                shape_size: Vec3::new(0.5, 0.0, 0.5),
                spread: 12.0,
                min_speed: 0.6,
                max_speed: 1.3,
                min_lifetime: 0.35,
                max_lifetime: 0.95,
                gravity: Vec3::Y * 1.6,
                turbulence: 2.4,
                size: 0.34,
                size_variation: 0.5,
                size_over_life: Curve::new([[0.0, 1.0], [1.0, 0.12]]),
                color_over_life: Gradient::new([
                    [0.0, 1.0, 0.28, 0.045, 0.0],
                    [0.2, 0.96, 0.234, 0.037, 0.43],
                    [0.6, 0.88, 0.142, 0.021, 0.39],
                    [1.0, 0.8, 0.05, 0.005, 0.0],
                ]),
                stretch: 0.22,
                soft_edges: 0.12,
                ..ParticleEmitter::default()
            },
            material: glowing(2.7),
            light: light(5.0, 9.0),
        }
    }

    /// A column of grey smoke that widens as it rises.
    pub fn smoke() -> Self {
        Self {
            emitter: ParticleEmitter {
                rate: 14.0,
                shape: EmitterShape::Disc,
                shape_size: Vec3::new(0.3, 0.0, 0.3),
                spread: 10.0,
                min_speed: 0.7,
                max_speed: 1.0,
                min_lifetime: 3.0,
                max_lifetime: 4.5,
                drag: 0.15,
                turbulence: 0.5,
                size: 1.8,
                size_variation: 0.3,
                size_over_life: Curve::new([[0.0, 0.22], [1.0, 1.0]]),
                color_over_life: Gradient::new([
                    [0.0, 0.25, 0.25, 0.26, 0.0],
                    [0.2, 0.32, 0.32, 0.33, 0.32],
                    [0.4, 0.39, 0.39, 0.4, 0.29],
                    [1.0, 0.6, 0.6, 0.62, 0.0],
                ]),
                start_angle: 180.0,
                spin: 25.0,
                soft_edges: 0.5,
                ..ParticleEmitter::default()
            },
            material: Material { roughness: 1.0, ..Material::default() },
            light: None,
        }
    }

    /// Hot sparks that fly up, fall down again and bounce, a shower of them each
    /// time it starts emitting.
    pub fn sparks() -> Self {
        Self {
            emitter: ParticleEmitter {
                rate: 0.0,
                burst: 60,
                spread: 55.0,
                min_speed: 2.0,
                max_speed: 6.0,
                min_lifetime: 0.4,
                max_lifetime: 1.3,
                gravity: Vec3::NEG_Y * 9.8,
                drag: 0.6,
                collision: ParticleCollision::Bounce,
                size: 0.035,
                size_over_life: Curve::new([[0.0, 1.0], [1.0, 0.45]]),
                color_over_life: Gradient::new([
                    [0.0, 1.0, 0.36, 0.08, 1.0],
                    [0.6, 1.0, 0.22, 0.04, 1.0],
                    [1.0, 1.0, 0.14, 0.02, 0.0],
                ]),
                stretch: 0.035,
                ..ParticleEmitter::default()
            },
            material: glowing(7.0),
            light: None,
        }
    }

    /// A fireball about three units across that removes its entity when it is
    /// over. Spawn [`Self::sparks`] and [`Self::smoke`] with it for more.
    pub fn explosion() -> Self {
        Self {
            emitter: ParticleEmitter {
                rate: 0.0,
                burst: 110,
                despawn_when_done: true,
                shape: EmitterShape::Sphere,
                shape_size: Vec3::splat(0.4),
                spread: 180.0,
                min_speed: 0.5,
                max_speed: 7.0,
                min_lifetime: 0.35,
                max_lifetime: 0.9,
                gravity: Vec3::Y * 1.5,
                drag: 4.5,
                turbulence: 3.0,
                size: 1.1,
                size_variation: 0.6,
                size_over_life: Curve::new([[0.0, 0.4], [1.0, 1.0]]),
                color_over_life: Gradient::new([
                    [0.0, 1.0, 0.25, 0.04, 0.7],
                    [0.3, 0.74, 0.18, 0.028, 0.64],
                    [1.0, 0.12, 0.004, 0.0, 0.0],
                ]),
                start_angle: 180.0,
                spin: 90.0,
                soft_edges: 0.3,
                ..ParticleEmitter::default()
            },
            material: glowing(5.0),
            light: light(12.0, 16.0),
        }
    }

    /// Rain over twenty units each way, that ends at the first collider it hits.
    /// Keep it about ten units above the camera.
    pub fn rain() -> Self {
        Self {
            emitter: ParticleEmitter {
                rate: 1500.0,
                prewarm: 1.0,
                max_particles: 4000,
                shape: EmitterShape::Box,
                shape_size: Vec3::new(20.0, 1.0, 20.0),
                direction: Vec3::NEG_Y,
                spread: 2.0,
                min_speed: 13.0,
                max_speed: 16.0,
                min_lifetime: 1.5,
                max_lifetime: 1.5,
                collision: ParticleCollision::Die,
                size: 0.012,
                color_over_life: Gradient::constant(Vec4::new(0.75, 0.82, 0.9, 0.45)),
                stretch: 0.028,
                ray_traced: false,
                ..ParticleEmitter::default()
            },
            material: Material { roughness: 0.3, ..Material::default() },
            light: None,
        }
    }

    /// Snow over twenty units each way, that stays for a while where it lands.
    /// Keep it about six units above the ground.
    pub fn snow() -> Self {
        Self {
            emitter: ParticleEmitter {
                rate: 260.0,
                prewarm: 9.0,
                max_particles: 4000,
                shape: EmitterShape::Box,
                shape_size: Vec3::new(20.0, 1.0, 20.0),
                direction: Vec3::NEG_Y,
                min_speed: 0.7,
                max_speed: 1.2,
                min_lifetime: 9.0,
                max_lifetime: 12.0,
                turbulence: 0.5,
                turbulence_size: 3.0,
                drag: 0.05,
                collision: ParticleCollision::Stick,
                size: 0.055,
                ray_traced: false,
                size_variation: 0.5,
                ..ParticleEmitter::default()
            },
            material: Material { roughness: 1.0, ..Material::default() },
            light: None,
        }
    }

    /// Bright scraps of paper, thrown up each time it starts emitting. With
    /// `ParticleForm::Mesh` and a flat shape on the entity they tumble.
    pub fn confetti() -> Self {
        Self {
            emitter: ParticleEmitter {
                rate: 0.0,
                burst: 180,
                spread: 28.0,
                min_speed: 3.0,
                max_speed: 9.0,
                min_lifetime: 3.0,
                max_lifetime: 5.0,
                gravity: Vec3::NEG_Y * 4.0,
                drag: 1.8,
                turbulence: 3.0,
                collision: ParticleCollision::Bounce,
                bounce: 0.05,
                friction: 0.8,
                size: 0.09,
                size_variation: 0.4,
                size_over_life: Curve::new([[0.0, 1.0], [0.85, 1.0], [1.0, 0.0]]),
                start_color: Gradient::new([
                    [0.0, 0.95, 0.1, 0.12, 1.0],
                    [0.25, 1.0, 0.65, 0.05, 1.0],
                    [0.5, 0.1, 0.75, 0.25, 1.0],
                    [0.75, 0.1, 0.35, 0.95, 1.0],
                    [1.0, 0.8, 0.15, 0.8, 1.0],
                ]),
                color_over_life: Gradient::constant(Vec4::ONE),
                start_angle: 180.0,
                spin: 500.0,
                ..ParticleEmitter::default()
            },
            material: Material { roughness: 0.8, ..Material::default() },
            light: None,
        }
    }

    /// Glowing motes that circle the entity and leave trails.
    pub fn magic() -> Self {
        Self {
            emitter: ParticleEmitter {
                rate: 16.0,
                prewarm: 2.0,
                shape: EmitterShape::Ring,
                shape_size: Vec3::new(1.3, 0.0, 1.3),
                spread: 70.0,
                min_speed: 0.6,
                max_speed: 1.5,
                min_lifetime: 1.6,
                max_lifetime: 2.6,
                local_space: true,
                radial_force: -5.0,
                orbit_force: 3.2,
                drag: 0.9,
                turbulence: 0.6,
                size: 0.11,
                size_variation: 0.4,
                size_over_life: Curve::new([[0.0, 0.0], [0.2, 1.0], [1.0, 0.2]]),
                start_color: Gradient::new([[0.0, 0.25, 0.35, 1.0, 1.0], [1.0, 0.75, 0.2, 1.0, 1.0]]),
                trail: 0.5,
                ..ParticleEmitter::default()
            },
            material: Material { alpha_mode: AlphaMode::Additive, ..glowing(1.6) },
            light: light(3.0, 6.0),
        }
    }
}
