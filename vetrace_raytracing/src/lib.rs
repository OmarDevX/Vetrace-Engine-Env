//! Hardware ray tracing for Vetrace, as an optional plugin.
//!
//! Nothing in the engine depends on this crate. Add it to your game and load the
//! plugin next to [`vetrace_render::RenderPlugin`]:
//!
//! ```no_run
//! use vetrace_core::AppBuilder;
//! use vetrace_raytracing::RaytracingPlugin;
//! use vetrace_render::RenderPlugin;
//!
//! let app = AppBuilder::new()
//!     .add_plugin(RenderPlugin::new())
//!     .add_plugin(RaytracingPlugin::default());
//! ```
//!
//! Change [`RaytracingSettings`] at runtime to turn it on and off, and read
//! [`RaytracingStats`] to see whether the GPU supports it. Unsupported GPUs and
//! the web build keep the normal renderer.

mod denoise;
mod extension;
mod path_tracer;
mod pipelines;
mod plugin;
mod scene;
mod settings;
mod timing;

pub use denoise::DENOISE_PASSES;
pub use extension::PathTracerExtension;
pub use path_tracer::{required_features, required_limits, PathTracer, SceneResources, TraceTarget};
pub use plugin::RaytracingPlugin;
pub use settings::{RaytracingMode, RaytracingSettings, RaytracingStats, RaytracingStatus};
