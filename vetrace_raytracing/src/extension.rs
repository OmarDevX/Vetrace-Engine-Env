use vetrace_core::Engine;
use vetrace_render::extension::{wgpu, DeviceRequest, SceneContext, SceneGeometry};
use vetrace_render::{RenderExtension, RenderFrame, RenderObject, TextureHandle};

use crate::path_tracer::{required_features, required_limits, SceneResources, TraceTarget};
use crate::{PathTracer, RaytracingSettings, RaytracingStats, RaytracingStatus};

/// Connects [`PathTracer`] to the engine's renderer.
pub struct PathTracerExtension {
    settings: RaytracingSettings,
    max_textures: u32,
    tracer: Option<PathTracer>,
    status: RaytracingStatus,
}

impl PathTracerExtension {
    pub fn new(max_textures: u32) -> Self {
        Self {
            settings: RaytracingSettings::default(),
            max_textures,
            tracer: None,
            status: RaytracingStatus::Waiting,
        }
    }
}

impl RenderExtension for PathTracerExtension {
    fn name(&self) -> &'static str { "raytracing" }

    fn configure_device(&mut self, adapter: &wgpu::Adapter, request: &mut DeviceRequest) {
        if !adapter.features().contains(required_features()) {
            return;
        }
        request.features |= required_features();
        // Optional: only the timing statistics need it.
        request.features |= adapter.features() & wgpu::Features::TIMESTAMP_QUERY;
        request.limits = required_limits(adapter, request.limits.clone(), self.max_textures);
        // SAFETY: opts in to wgpu's ray query API, which is marked experimental
        // because validation may be incomplete. The shaders only use the ray
        // query and binding-array operations covered by its documentation.
        request.experimental_features = unsafe { wgpu::ExperimentalFeatures::enabled() };
    }

    fn attach(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if device.features().contains(required_features()) {
            self.tracer = Some(PathTracer::new(device, queue, self.max_textures));
        } else {
            self.status = RaytracingStatus::Unsupported;
            eprintln!("vetrace_raytracing: this GPU or driver has no hardware ray queries; using the normal renderer");
        }
    }

    fn sync(&mut self, engine: &mut Engine) {
        if let Some(settings) = engine.get_resource::<RaytracingSettings>() {
            self.settings.clone_from(settings);
        }
        // Positions from before the normal renderer took over are stale.
        if !self.settings.enabled {
            if let Some(tracer) = self.tracer.as_mut() { tracer.reset_history(); }
        }
        if self.tracer.is_some() {
            self.status = if self.settings.enabled { RaytracingStatus::Active } else { RaytracingStatus::Disabled };
        }
        let mut stats = match &self.tracer {
            Some(tracer) if self.settings.enabled => tracer.stats(),
            _ => RaytracingStats::default(),
        };
        stats.status = self.status;
        engine.insert_resource(stats);
    }

    fn replaces_scene(&self, _frame: &RenderFrame) -> bool {
        self.settings.enabled && self.tracer.is_some()
    }

    fn render_scene(&mut self, context: &mut SceneContext<'_>) {
        let Some(tracer) = self.tracer.as_mut() else { return; };
        let (frame, assets) = (context.frame, context.assets);
        let background = context.background();
        let size = context.size();
        let view_projection = context.view_projection();
        tracer.prepare(&mut ContextResources(context), frame, assets, &self.settings, size, view_projection, background);
        tracer.trace(context.encoder);
        let target = TraceTarget {
            color: context.color_view().clone(),
            color_format: context.color_format(),
            depth: context.depth_view().clone(),
        };
        tracer.resolve(context.encoder, frame, &target);
    }
}

struct ContextResources<'a, 'b>(&'a mut SceneContext<'b>);

impl SceneResources for ContextResources<'_, '_> {
    fn encoder(&mut self) -> &mut wgpu::CommandEncoder { self.0.encoder }
    fn geometry(&mut self, object: &RenderObject) -> Option<SceneGeometry> { self.0.geometry(object) }
    fn texture(&mut self, handle: TextureHandle, srgb: bool) -> Option<wgpu::TextureView> {
        self.0.material_texture(handle, srgb)
    }
}
