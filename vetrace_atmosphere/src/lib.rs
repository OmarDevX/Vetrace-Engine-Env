//! A sky of real air for Vetrace.
//!
//! Add [`AtmospherePlugin`], then give any entity an [`Atmosphere`]. The brightest
//! `DirectionalLight` is its sun: turn it, and the day goes by.
//!
//! ```
//! use vetrace_atmosphere::{Atmosphere, AtmospherePlugin};
//! use vetrace_core::{AppBuilder, Engine};
//! use vetrace_render::{DirectionalLight, ShadowMode};
//!
//! let app = AppBuilder::new().add_plugin(AtmospherePlugin::default());
//!
//! fn start_the_day(engine: &mut Engine) {
//!     let sun = DirectionalLight { intensity: 4.0, shadow_mode: ShadowMode::Soft, ..Default::default() };
//!     engine.spawn_actor("sky").with(Atmosphere::default()).with(sun).build();
//! }
//! ```
//!
//! The sky is a cubemap that is painted on the CPU whenever the sun or the air
//! changes, and handed over as the renderer's `EnvironmentCubemap`. It is thus
//! seen, reflected, and lights the scene, with ray tracing and without.

mod cubemap;
mod plugin;
mod scattering;
mod table;

use glam::Vec3;
use serde::{Deserialize, Serialize};
use vetrace_core::VetraceComponent;

pub use plugin::AtmospherePlugin;

/// The air around the scene, which makes its sky and colours its sunlight.
///
/// The brightest Directional Light is the sun. The defaults are Earth's air on a
/// clear day.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, VetraceComponent)]
#[serde(default)]
#[vetrace_component(id = "vetrace.atmosphere", display_name = "Atmosphere", category = "Environment")]
pub struct Atmosphere {
    pub enabled: bool,
    /// How much air there is. More makes days paler and sunsets redder; none
    /// leaves the black sky of space.
    #[vetrace(group = "Air", min = 0.0, max = 20.0, step = 0.01)]
    pub air: f32,
    /// The colour that the air scatters: blue on Earth. Light that comes through a
    /// lot of air, as at sunset, loses this colour.
    #[vetrace(kind = "color")]
    pub air_color: Vec3,
    /// How much dust and mist there is. More makes the horizon whiter and the glow
    /// around the sun wider.
    #[vetrace(min = 0.0, max = 100.0, step = 0.02)]
    pub haze: f32,
    /// How closely haze glows around the sun, from 0 for everywhere to nearly 1.
    #[vetrace(min = 0.0, max = 0.95, step = 0.01)]
    pub haze_focus: f32,
    /// How much ozone there is, which keeps the sky blue at dusk.
    #[vetrace(min = 0.0, max = 20.0, step = 0.02)]
    pub ozone: f32,

    /// Width of the sun in the sky, in degrees. The real one has 0.53. Zero hides it.
    #[vetrace(group = "Sky", min = 0.0, max = 30.0, step = 0.01)]
    pub sun_size: f32,
    /// Brightness of the sky compared with the sun's light. 1 is real.
    #[vetrace(min = 0.0, step = 0.01)]
    pub sky_brightness: f32,
    /// How much brighter evenings and mornings are than they really would be, as
    /// eyes and cameras adapt to them. 0 is real.
    #[vetrace(min = 0.0, max = 1.0, step = 0.005)]
    pub adaptation: f32,
    /// Light that the sky has once the sun has set, so that nights aren't black.
    #[vetrace(kind = "color")]
    pub night_color: Vec3,
    /// Colour of the ground beyond the scene, seen below the horizon.
    #[vetrace(kind = "color")]
    pub ground_color: Vec3,
}

impl Default for Atmosphere {
    fn default() -> Self {
        Self {
            enabled: true,
            air: 1.0,
            air_color: Vec3::new(0.175, 0.41, 1.0),
            haze: 1.0,
            haze_focus: 0.8,
            ozone: 1.0,
            sun_size: 1.0,
            sky_brightness: 1.0,
            adaptation: 0.4,
            night_color: Vec3::new(0.008, 0.014, 0.035),
            ground_color: Vec3::new(0.3, 0.28, 0.25),
        }
    }
}
