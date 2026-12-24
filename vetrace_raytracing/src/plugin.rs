use std::any::Any;
use std::error::Error;

use vetrace_core::app::Plugin;
use vetrace_core::Engine;
use vetrace_render::RenderExtensions;

use crate::{PathTracerExtension, RaytracingSettings, RaytracingStats};

/// Adds a hardware ray traced path tracer to the renderer.
///
/// Load it together with `RenderPlugin`; the order does not matter.
#[derive(Clone, Debug)]
pub struct RaytracingPlugin {
    settings: RaytracingSettings,
    max_textures: u32,
}

impl RaytracingPlugin {
    pub fn new(settings: RaytracingSettings) -> Self { Self { settings, ..Self::default() } }

    /// Upper bound on material textures visible to rays. Colour and data uses
    /// of one image count separately. Materials past the limit lose textures.
    pub fn with_max_textures(mut self, max_textures: u32) -> Self {
        self.max_textures = max_textures.max(1);
        self
    }
}

impl Default for RaytracingPlugin {
    fn default() -> Self { Self { settings: RaytracingSettings::default(), max_textures: 1024 } }
}

impl Plugin for RaytracingPlugin {
    fn name(&self) -> &'static str { "raytracing" }

    fn dependencies(&self) -> Vec<&'static str> { vec!["render"] }

    fn configure(&mut self, engine: &mut Engine) -> Result<(), Box<dyn Error>> {
        if !engine.contains_resource::<RaytracingSettings>() {
            engine.insert_resource(self.settings.clone());
        }
        engine.insert_resource(RaytracingStats::default());
        RenderExtensions::register(engine, PathTracerExtension::new(self.max_textures));
        Ok(())
    }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}
