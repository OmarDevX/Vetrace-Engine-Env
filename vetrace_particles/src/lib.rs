//! Particle effects for Vetrace.
//!
//! Add [`ParticlesPlugin`], then give an entity a [`ParticleEmitter`]:
//!
//! ```
//! use vetrace_core::{AppBuilder, Engine, Transform};
//! use vetrace_particles::{ParticleBundle, ParticlesPlugin};
//!
//! let app = AppBuilder::new().add_plugin(ParticlesPlugin::new());
//!
//! fn light_campfire(engine: &mut Engine) {
//!     engine.spawn_actor("campfire").with(Transform::default()).bundle(ParticleBundle::fire()).build();
//! }
//! ```
//!
//! The entity's `Material` styles the particles: its texture, tint, roughness
//! and emission. An emissive material makes them glow, and the path tracer
//! lights the scene with them. Every emitter is drawn as one object, however
//! many particles it has.
//!
//! With the `physics` feature, particles collide with `vetrace_physics`
//! colliders.

mod curve;
mod emitter;
mod plugin;
mod presets;
mod random;
mod simulation;

pub use curve::{Curve, Gradient};
pub use emitter::{EmitterShape, EmitterTrigger, ParticleCollision, ParticleEmitter, ParticleForm};
pub use plugin::{ParticlePreview, ParticlesPlugin};
pub use presets::ParticleBundle;
pub use simulation::Particles;
