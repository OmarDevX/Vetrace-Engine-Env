//! Hardware ray tracing for Vetrace, as an optional plugin.
//!
//! Projects made with Studio turn it on in their settings. A Rust game loads the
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

/// Times the rest of the enclosing block. Without the `profiler` feature this
/// is no code at all.
macro_rules! profile_scope {
    ($name:literal) => {
        #[cfg(feature = "profiler")]
        let _profile_scope = vetrace_profiler::ScopeTimer::new($name);
    };
}

mod caustics;
mod denoise;
#[cfg(all(feature = "dlss", not(feature = "dlss-stub")))]
mod dlss;
#[cfg(not(all(feature = "dlss", not(feature = "dlss-stub"))))]
#[path = "dlss_off.rs"]
mod dlss;
mod extension;
mod light_cache;
mod path_tracer;
mod pipelines;
mod plugin;
mod scene;
mod settings;
mod timing;
mod upscale;

pub use denoise::DENOISE_PASSES;
pub use timing::TRACE_STEPS;
pub use dlss::Dlss;
pub use extension::PathTracerExtension;
pub use path_tracer::{required_features, required_limits, PathTracer, SceneResources, TraceTarget};
pub use plugin::RaytracingPlugin;
pub use settings::{
    DlssQuality, DlssSupport, DlssView, RaytracingMode, RaytracingSettings, RaytracingStats, RaytracingStatus,
};
pub use upscale::UpscaleFrame;
