use glam::{Vec3, Vec4};
use vetrace_core::{Actor, ActorError, Bundle, Engine};
use vetrace_render::{EmissiveLightEmitter, Material};

use crate::{EmitterShape, ParticleEmitter};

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

impl ParticleBundle {
    /// A campfire about one unit high.
    pub fn fire() -> Self {
        Self {
            emitter: ParticleEmitter {
                rate: 160.0,
                shape: EmitterShape::Disc,
                shape_size: Vec3::new(0.5, 0.0, 0.5),
                spread: 12.0,
                min_speed: 0.6,
                max_speed: 1.3,
                min_lifetime: 0.35,
                max_lifetime: 0.95,
                gravity: Vec3::Y * 1.6,
                turbulence: 2.4,
                start_size: 0.34,
                end_size: 0.04,
                size_variation: 0.5,
                start_color: Vec4::new(1.0, 0.28, 0.045, 0.45),
                end_color: Vec4::new(0.8, 0.05, 0.005, 0.35),
                fade_in: 0.2,
                fade_out: 0.4,
                stretch: 0.22,
                ..ParticleEmitter::default()
            },
            material: glowing(2.7),
            light: Some(EmissiveLightEmitter { intensity: 5.0, range: 9.0, ..EmissiveLightEmitter::default() }),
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
                start_size: 0.4,
                end_size: 1.8,
                size_variation: 0.3,
                start_color: Vec4::new(0.25, 0.25, 0.26, 0.35),
                end_color: Vec4::new(0.6, 0.6, 0.62, 0.2),
                fade_in: 0.2,
                fade_out: 0.6,
                spin: 25.0,
                ..ParticleEmitter::default()
            },
            material: Material { roughness: 1.0, ..Material::default() },
            light: None,
        }
    }

    /// Hot sparks that fly up and fall down again, a shower of them each time
    /// it starts emitting.
    pub fn sparks() -> Self {
        Self {
            emitter: ParticleEmitter {
                rate: 0.0,
                burst: 60,
                spread: 55.0,
                min_speed: 2.0,
                max_speed: 6.0,
                min_lifetime: 0.4,
                max_lifetime: 1.1,
                gravity: Vec3::NEG_Y * 9.8,
                drag: 0.6,
                start_size: 0.035,
                end_size: 0.015,
                start_color: Vec4::new(1.0, 0.36, 0.08, 1.0),
                end_color: Vec4::new(1.0, 0.14, 0.02, 1.0),
                fade_in: 0.0,
                fade_out: 0.4,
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
                start_size: 0.45,
                end_size: 1.1,
                size_variation: 0.6,
                start_color: Vec4::new(1.0, 0.25, 0.04, 0.7),
                end_color: Vec4::new(0.12, 0.004, 0.0, 0.5),
                fade_in: 0.0,
                fade_out: 0.7,
                spin: 90.0,
                ..ParticleEmitter::default()
            },
            material: glowing(5.0),
            light: Some(EmissiveLightEmitter { intensity: 12.0, range: 16.0, ..EmissiveLightEmitter::default() }),
        }
    }
}
