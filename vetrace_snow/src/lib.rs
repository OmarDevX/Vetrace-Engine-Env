//! Snow for Vetrace that lies on the ground and that things press down.
//!
//! Add [`SnowPlugin`], then give a [`Snow`] and a `Material` to a child of whatever is the
//! ground: a `Model`, or any entity with a mesh. Bodies that roll and fall leave tracks by
//! themselves with the `physics` feature. Feet are for the game to say, with [`press`]:
//!
//! ```
//! use glam::{Vec2, Vec3};
//! use vetrace_core::Engine;
//! use vetrace_snow::{Print, press};
//!
//! fn step(engine: &mut Engine, foot: Vec3, yaw: f32) {
//!     press(engine, &Print { position: foot, size: Vec2::new(0.11, 0.3), yaw, ..Print::default() });
//! }
//! ```
//!
//! Untouched snow has large triangles. Only the pieces that something presses are finer, so
//! that landscapes can be large.

mod field;
mod plugin;

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use vetrace_core::VetraceComponent;

pub use plugin::{SnowPlugin, press, surface};

/// Snow on the ground that is this entity's parent. Its `Material` is that of the snow.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, VetraceComponent)]
#[serde(default)]
#[vetrace_component(id = "vetrace.snow", display_name = "Snow", category = "Environment")]
pub struct Snow {
    /// How deep it is, in meters.
    #[vetrace(min = 0.0, max = 5.0, step = 0.01)]
    pub depth: f32,
    /// How much deeper and thinner the wind has made it in places, from 0 to 1.
    #[vetrace(min = 0.0, max = 1.0, step = 0.01)]
    pub drifts: f32,
    /// Slopes that are steeper than this, in degrees, are bare.
    #[vetrace(min = 0.0, max = 90.0, step = 1.0)]
    pub max_slope: f32,
    /// There is none on ground below this height, such as that of a river.
    #[vetrace(step = 0.05)]
    pub lowest: f32,
    /// How long falling snow takes to fill what was pressed down. 0 keeps it forever.
    #[vetrace(min = 0.0, step = 0.5)]
    pub refill_minutes: f32,
    /// Other numbers put the drifts elsewhere.
    pub seed: u32,
}

impl Default for Snow {
    fn default() -> Self {
        Self { depth: 0.25, drifts: 0.4, max_slope: 50.0, lowest: -10_000.0, refill_minutes: 10.0, seed: 0 }
    }
}

/// Something flat with round corners, such as the sole of a shoe, that presses into snow
/// from above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Print {
    /// Its height doesn't matter.
    pub position: Vec3,
    /// Width and length, in meters.
    pub size: Vec2,
    /// Turns it to the left, in radians. At 0 its length is along Z.
    pub yaw: f32,
    /// How much of the snow it presses down, where 1 is as good as all.
    pub depth: f32,
}

impl Default for Print {
    fn default() -> Self { Self { position: Vec3::ZERO, size: Vec2::splat(0.3), yaw: 0.0, depth: 0.8 } }
}

/// The snow at some place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub height: f32,
    /// How much snow is below, which is less where something pressed it down.
    pub depth: f32,
}
