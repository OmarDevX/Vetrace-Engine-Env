use glam::Vec3;
use serde::{Deserialize, Serialize};
use vetrace_core::{VetraceComponent, VetraceEnum};

use crate::{Curve, Gradient};

/// What makes an emitter release particles.
///
/// All but `Timed` react to the particles of the parent entity's emitter, such
/// as sparks that a rocket leaves behind and the burst that it ends in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, VetraceEnum)]
pub enum EmitterTrigger {
    /// Time: `rate` particles per second, and `burst` when it starts.
    #[default]
    Timed,
    /// `burst` particles wherever a parent's particle appears.
    ParentBirth,
    /// `burst` particles wherever a parent's particle disappears.
    ParentDeath,
    /// `burst` particles wherever a parent's particle hits something. They
    /// leave as if the surface were the ground.
    ParentCollision,
    /// `rate` particles per second along the way of each parent's particle.
    ParentFlight,
}

/// Where new particles appear. `ParticleEmitter::shape_size` gives the width,
/// height and depth of the shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, VetraceEnum)]
pub enum EmitterShape {
    /// The entity's position.
    #[default]
    Point,
    /// Anywhere inside a sphere, or an ellipsoid if its sides differ.
    Sphere,
    /// Anywhere on the outside of that sphere.
    SphereSurface,
    /// Anywhere inside a box.
    Box,
    /// Anywhere on a flat disc, which ignores the height.
    Disc,
    /// Anywhere on the edge of that disc.
    Ring,
}

/// What particles do when they hit a physics collider.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, VetraceEnum)]
pub enum ParticleCollision {
    /// Fly through everything, which costs nothing.
    #[default]
    Ignore,
    Bounce,
    /// Stay where they hit until they disappear.
    Stick,
    /// Disappear.
    Die,
}

/// What a particle looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, VetraceEnum)]
pub enum ParticleForm {
    /// The material's picture, facing the camera.
    #[default]
    Sprite,
    /// A copy of the entity's own mesh or shape, which is then not drawn itself.
    Mesh,
}

/// Releases particles from an entity.
///
/// Set `emitting` to start. An emitter that ends on its own, because it has a
/// `duration` or only a `burst`, turns `emitting` off again; turning it back on
/// repeats the effect.
///
/// The entity's rotation turns the shape and the direction, and its scale makes
/// the whole effect larger.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, VetraceComponent)]
#[serde(default)]
#[vetrace_component(id = "vetrace.particles.emitter", display_name = "Particle Emitter", category = "Rendering")]
pub struct ParticleEmitter {
    /// Whether new particles appear. Those already out live on.
    #[vetrace(group = "Emission")]
    pub emitting: bool,
    /// What makes particles appear: time, or the parent emitter's particles.
    #[vetrace(enum_options)]
    pub trigger: EmitterTrigger,
    /// Particles per second.
    #[vetrace(min = 0.0, step = 1.0)]
    pub rate: f32,
    /// Particles released at once whenever it starts emitting, or whenever it
    /// is triggered.
    pub burst: u32,
    /// Seconds until it stops by itself. Zero keeps going, if it has a `rate`.
    #[vetrace(min = 0.0, step = 0.05)]
    pub duration: f32,
    /// Starts as if it had already been running for this many seconds.
    #[vetrace(min = 0.0, step = 0.05)]
    pub prewarm: f32,
    /// How fast time passes for the effect.
    #[vetrace(min = 0.0, step = 0.01)]
    pub time_scale: f32,
    /// Most particles alive at once.
    pub max_particles: u32,
    /// Remove the entity once it has stopped and its last particle is gone, for
    /// effects that are spawned where something happens. Waits for emitters
    /// among its children.
    pub despawn_when_done: bool,

    #[vetrace(group = "Shape", enum_options)]
    pub shape: EmitterShape,
    /// Full width, height and depth of the shape.
    pub shape_size: Vec3,
    /// Direction the particles leave in.
    pub direction: Vec3,
    /// Largest angle from `direction`, in degrees. 180 means every direction.
    #[vetrace(min = 0.0, max = 180.0, step = 0.5)]
    pub spread: f32,

    /// Each particle picks a lifetime between these, in seconds.
    #[vetrace(group = "Movement", min = 0.0, step = 0.01)]
    pub min_lifetime: f32,
    #[vetrace(min = 0.0, step = 0.01)]
    pub max_lifetime: f32,
    /// Each particle picks a speed between these, in units per second.
    #[vetrace(step = 0.02)]
    pub min_speed: f32,
    #[vetrace(step = 0.02)]
    pub max_speed: f32,
    /// Share of the emitter's own velocity, or of the particle's that triggered
    /// it, that new particles start with.
    #[vetrace(step = 0.01)]
    pub inherit_velocity: f32,
    /// Particles move along with the entity instead of staying behind.
    pub local_space: bool,

    /// Acceleration in world space: down for sparks, up for smoke.
    #[vetrace(group = "Forces")]
    pub gravity: Vec3,
    /// Acceleration away from the entity, or towards it if negative.
    #[vetrace(step = 0.02)]
    pub radial_force: f32,
    /// Acceleration around the entity, with `direction` as the axis.
    #[vetrace(step = 0.02)]
    pub orbit_force: f32,
    /// Share of its speed a particle loses per second, roughly.
    #[vetrace(min = 0.0, step = 0.01)]
    pub drag: f32,
    /// Strength of the swirling air that pushes particles around.
    #[vetrace(min = 0.0, step = 0.02)]
    pub turbulence: f32,
    /// Size of the swirls, about a unit across at 1.
    #[vetrace(min = 0.01, step = 0.01)]
    pub turbulence_size: f32,

    /// What happens when particles hit a physics collider.
    #[vetrace(group = "Collision", enum_options)]
    pub collision: ParticleCollision,
    /// Share of its speed a bouncing particle keeps.
    #[vetrace(min = 0.0, max = 1.0, step = 0.01)]
    pub bounce: f32,
    /// How much surfaces slow particles that slide along them.
    #[vetrace(min = 0.0, step = 0.01)]
    pub friction: f32,

    #[vetrace(group = "Look", enum_options)]
    pub form: ParticleForm,
    /// Width of a sprite, or scale of a mesh.
    #[vetrace(min = 0.0, step = 0.005)]
    pub size: f32,
    /// How much sizes differ between particles, from 0 to 1.
    #[vetrace(min = 0.0, max = 1.0, step = 0.01)]
    pub size_variation: f32,
    /// Multiplies the size over a particle's life.
    #[vetrace(kind = "curve")]
    pub size_over_life: Curve,
    /// Each particle picks one of these colors. They tint the material's
    /// picture and its emission.
    #[vetrace(kind = "gradient")]
    pub start_color: Gradient,
    /// Multiplies the color and the alpha over a particle's life.
    #[vetrace(kind = "gradient")]
    pub color_over_life: Gradient,
    /// Draws sprites as streaks as long as the way they go in this many
    /// seconds.
    #[vetrace(min = 0.0, step = 0.002)]
    pub stretch: f32,
    /// Draws sprites as ribbons along the way they took in this many seconds.
    #[vetrace(min = 0.0, step = 0.01)]
    pub trail: f32,
    /// Sprites fade out over this distance before they cut into geometry or the
    /// camera, instead of ending in a hard line.
    #[vetrace(min = 0.0, step = 0.01)]
    pub soft_edges: f32,
    /// With ray tracing on, particles give light, cast shadows and show up in
    /// mirrors. Turn this off for rain, snow and dust, which gain little from
    /// that and are much faster without it.
    pub ray_traced: bool,

    /// Largest angle particles start out at either way, in degrees. Sprites
    /// turn around the view direction and meshes around an axis of their own.
    #[vetrace(group = "Rotation", min = 0.0, max = 180.0, step = 0.5)]
    pub start_angle: f32,
    /// Fastest turn either way, in degrees per second.
    #[vetrace(min = 0.0, step = 0.5)]
    pub spin: f32,

    /// Pictures next to each other in the material's texture.
    #[vetrace(group = "Sprite sheet")]
    pub sheet_columns: u32,
    /// Pictures above each other in the texture.
    pub sheet_rows: u32,
    /// How often a particle plays all pictures during its life. At zero it
    /// keeps its first one.
    #[vetrace(min = 0.0, step = 0.02)]
    pub sheet_cycles: f32,
    /// Particles begin at any picture instead of the top left one.
    pub sheet_random_start: bool,
}

impl Default for ParticleEmitter {
    fn default() -> Self {
        Self {
            emitting: true,
            trigger: EmitterTrigger::Timed,
            rate: 20.0,
            burst: 0,
            duration: 0.0,
            prewarm: 0.0,
            time_scale: 1.0,
            max_particles: 1000,
            despawn_when_done: false,
            shape: EmitterShape::Point,
            shape_size: Vec3::ONE,
            direction: Vec3::Y,
            spread: 15.0,
            min_lifetime: 1.5,
            max_lifetime: 2.0,
            min_speed: 0.8,
            max_speed: 1.2,
            inherit_velocity: 0.0,
            local_space: false,
            gravity: Vec3::ZERO,
            radial_force: 0.0,
            orbit_force: 0.0,
            drag: 0.0,
            turbulence: 0.0,
            turbulence_size: 1.0,
            collision: ParticleCollision::Ignore,
            bounce: 0.4,
            friction: 0.3,
            form: ParticleForm::Sprite,
            size: 0.2,
            size_variation: 0.0,
            size_over_life: Curve::constant(1.0),
            start_color: Gradient::constant(glam::Vec4::ONE),
            color_over_life: Gradient::new([
                [0.0, 1.0, 1.0, 1.0, 0.0],
                [0.1, 1.0, 1.0, 1.0, 1.0],
                [0.7, 1.0, 1.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 1.0, 0.0],
            ]),
            stretch: 0.0,
            trail: 0.0,
            soft_edges: 0.0,
            ray_traced: true,
            start_angle: 0.0,
            spin: 0.0,
            sheet_columns: 1,
            sheet_rows: 1,
            sheet_cycles: 1.0,
            sheet_random_start: false,
        }
    }
}
