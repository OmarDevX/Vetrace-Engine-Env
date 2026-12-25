use glam::{Vec3, Vec4};
use serde::{Deserialize, Serialize};
use vetrace_core::VetraceEnum;

/// Where new particles appear. `ParticleEmitter::shape_size` gives the width,
/// height and depth of the shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, VetraceEnum)]
pub enum EmitterShape {
    /// The entity's position.
    #[default]
    Point,
    /// Anywhere inside a sphere, or an ellipsoid if its sides differ.
    Sphere,
    /// Anywhere inside a box.
    Box,
    /// Anywhere on a flat disc, which ignores the height.
    Disc,
}

/// Releases particles from an entity.
///
/// Set `emitting` to start. An emitter that ends on its own, because it has a
/// `duration` or only a `burst`, turns `emitting` off again; turning it back on
/// repeats the effect.
///
/// The entity's rotation turns the shape and the direction, and its scale makes
/// the whole effect larger.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParticleEmitter {
    /// Whether new particles appear. Those already out live on.
    pub emitting: bool,
    /// Particles per second.
    pub rate: f32,
    /// Particles released at once whenever it starts emitting.
    pub burst: u32,
    /// Seconds until it stops by itself. Zero keeps going, if it has a `rate`.
    pub duration: f32,
    /// Most particles alive at once.
    pub max_particles: u32,
    /// Remove the entity once it has stopped and its last particle is gone, for
    /// effects that are spawned where something happens.
    pub despawn_when_done: bool,

    pub shape: EmitterShape,
    /// Full width, height and depth of the shape.
    pub shape_size: Vec3,
    /// Direction the particles leave in.
    pub direction: Vec3,
    /// Largest angle from `direction`, in degrees. 180 means every direction.
    pub spread: f32,

    /// Each particle picks a speed between these, in units per second.
    pub min_speed: f32,
    pub max_speed: f32,
    /// Each particle picks a lifetime between these, in seconds.
    pub min_lifetime: f32,
    pub max_lifetime: f32,
    /// Acceleration in world space: down for sparks, up for smoke.
    pub gravity: Vec3,
    /// Share of its speed a particle loses per second, roughly.
    pub drag: f32,
    /// Strength of the swirling air that pushes particles around.
    pub turbulence: f32,
    /// Particles move along with the entity instead of staying behind.
    pub local_space: bool,

    /// Width when a particle appears and when it disappears.
    pub start_size: f32,
    pub end_size: f32,
    /// How much sizes differ between particles, from 0 to 1.
    pub size_variation: f32,
    /// Red, green, blue and alpha when a particle appears and when it
    /// disappears. They tint the material's picture and its emission.
    pub start_color: Vec4,
    pub end_color: Vec4,
    /// Share of its life a particle takes to appear and to disappear.
    pub fade_in: f32,
    pub fade_out: f32,
    /// Fastest turn either way, in degrees per second. Particles start out at
    /// any angle unless this is zero.
    pub spin: f32,
    /// Draws particles as streaks as long as the way they go in this many
    /// seconds.
    pub stretch: f32,
}

impl Default for ParticleEmitter {
    fn default() -> Self {
        Self {
            emitting: true,
            rate: 20.0,
            burst: 0,
            duration: 0.0,
            max_particles: 1000,
            despawn_when_done: false,
            shape: EmitterShape::Point,
            shape_size: Vec3::ONE,
            direction: Vec3::Y,
            spread: 15.0,
            min_speed: 0.8,
            max_speed: 1.2,
            min_lifetime: 1.5,
            max_lifetime: 2.0,
            gravity: Vec3::ZERO,
            drag: 0.0,
            turbulence: 0.0,
            local_space: false,
            start_size: 0.2,
            end_size: 0.2,
            size_variation: 0.0,
            start_color: Vec4::ONE,
            end_color: Vec4::ONE,
            fade_in: 0.1,
            fade_out: 0.3,
            spin: 0.0,
            stretch: 0.0,
        }
    }
}
