use vetrace_core::Engine;
use vetrace_render::extension::{wgpu, DeviceRequest, SceneContext, SceneGeometry};
use vetrace_render::{RenderExtension, RenderFrame, RenderObject, TextureHandle};

use crate::dlss::Dlss;
use crate::path_tracer::{required_features, required_limits, SceneResources, TraceTarget};
use crate::{PathTracer, RaytracingMode, RaytracingSettings, RaytracingStats, RaytracingStatus};

/// Connects [`PathTracer`] to the engine's renderer.
pub struct PathTracerExtension {
    settings: RaytracingSettings,
    max_textures: u32,
    /// Where to create the tracer, on GPUs that support it.
    gpu: Option<(wgpu::Device, wgpu::Queue)>,
    /// Created when it is first enabled: building its shaders takes a while.
    tracer: Option<PathTracer>,
    /// Whether the renderer has a device, and with it an answer.
    attached: bool,
    complained: bool,
    dlss: Dlss,
}

impl PathTracerExtension {
    pub fn new(max_textures: u32) -> Self {
        Self {
            settings: RaytracingSettings::default(),
            max_textures,
            gpu: None,
            tracer: None,
            attached: false,
            complained: false,
            dlss: Dlss::default(),
        }
    }
}

impl RenderExtension for PathTracerExtension {
    fn name(&self) -> &'static str { "raytracing" }

    fn create_instance(&mut self, descriptor: &wgpu::InstanceDescriptor) -> Option<wgpu::Instance> {
        self.dlss.create_instance(descriptor)
    }

    fn create_device(
        &mut self,
        adapter: &wgpu::Adapter,
        descriptor: &wgpu::DeviceDescriptor<'_>,
    ) -> Option<Result<(wgpu::Device, wgpu::Queue), String>> {
        self.dlss.create_device(adapter, descriptor)
    }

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
        self.dlss.attach(device);
        self.attached = true;
        self.tracer = None;
        self.gpu = device.features().contains(required_features()).then(|| (device.clone(), queue.clone()));
    }

    fn sync(&mut self, engine: &mut Engine) {
        if let Some(settings) = engine.get_resource::<RaytracingSettings>() {
            self.settings.clone_from(settings);
        }
        if self.settings.enabled {
            match &self.gpu {
                Some((device, queue)) if self.tracer.is_none() => {
                    self.tracer = Some(PathTracer::new(device, queue, self.max_textures));
                }
                None if self.attached && !std::mem::replace(&mut self.complained, true) => {
                    eprintln!("vetrace_raytracing: this GPU or driver has no hardware ray queries; using the normal renderer");
                }
                _ => {}
            }
        } else if let Some(tracer) = self.tracer.as_mut() {
            // Positions from before the normal renderer took over are stale.
            tracer.reset_history();
        }
        let mut stats = match &self.tracer {
            Some(tracer) if self.settings.enabled => tracer.stats(),
            _ => RaytracingStats::default(),
        };
        stats.status = match (self.attached, self.gpu.is_some(), self.settings.enabled) {
            (false, ..) => RaytracingStatus::Waiting,
            (true, false, _) => RaytracingStatus::Unsupported,
            (true, true, false) => RaytracingStatus::Disabled,
            (true, true, true) => RaytracingStatus::Active,
        };
        if self.settings.enabled && self.settings.mode == RaytracingMode::Dlss {
            self.dlss.start();
        }
        stats.dlss = self.dlss.support();
        engine.insert_resource(stats);
    }

    fn replaces_scene(&self, _frame: &RenderFrame) -> bool {
        self.settings.enabled && self.tracer.is_some()
    }

    fn draws_object(&self, object: &RenderObject) -> bool {
        !crate::scene::drawn_on_top(object, self.settings.mode)
    }

    fn render_scene(&mut self, context: &mut SceneContext<'_>) {
        let Some(tracer) = self.tracer.as_mut() else { return; };
        #[cfg(feature = "profiler")]
        report_gpu_times(&tracer.stats());
        let (frame, assets) = (context.frame, context.assets);
        let background = context.background();
        let size = context.size();
        let view_projection = context.view_projection();
        let render_size = (self.settings.mode == RaytracingMode::Dlss)
            .then(|| self.dlss.render_size(&context.device(), &context.queue(), size))
            .flatten();
        tracer.set_upscaling(render_size);
        {
            #[cfg(feature = "profiler")]
            let _scope = vetrace_profiler::ScopeTimer::new("raytracing.prepare_scene");
            tracer.prepare(&mut ContextResources(context), frame, assets, &self.settings, size, view_projection, background);
        }
        #[cfg(feature = "profiler")]
        let _scope = vetrace_profiler::ScopeTimer::new("raytracing.encode");
        tracer.trace(context.encoder);
        if let Some(upscale) = tracer.upscale_frame() {
            tracer.time_dlss(context.encoder, true);
            if let Some(commands) = self.dlss.evaluate(context.encoder, &upscale) {
                context.submit_with(commands);
            }
            tracer.time_dlss(context.encoder, false);
        } else {
            tracer.skip_dlss(context.encoder);
        }
        let target = TraceTarget {
            color: context.color_view().clone(),
            color_format: context.color_format(),
            depth: context.depth_view().clone(),
        };
        tracer.resolve(context.encoder, frame, &target);
    }
}

/// The passes' GPU times, which arrive a few frames after they ran.
#[cfg(feature = "profiler")]
fn report_gpu_times(stats: &RaytracingStats) {
    let record = |name: &str, us: u32| {
        vetrace_profiler::record_timing(name, std::time::Duration::from_micros(us.into()));
    };
    if let Some(us) = stats.trace_us { record("raytracing.gpu.path_trace", us); }
    if let Some(us) = stats.resolve_us { record("raytracing.gpu.resolve", us); }
    if let Some(us) = stats.dlss_us { record("raytracing.gpu.dlss", us); }
    if let Some(times) = stats.denoise_us {
        for (pass, us) in crate::DENOISE_PASSES.iter().zip(times) {
            record(&format!("raytracing.gpu.denoise.{}", pass.replace(' ', "_")), us);
        }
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
