use glam::{Mat4, Vec3};
use vetrace_core::Engine;
use vetrace_render::extension::{wgpu, DeviceRequest, FogVolume, SceneContext, SceneGeometry};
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

    fn has_lens(&self) -> bool { self.settings.mode == RaytracingMode::Reference }

    fn fog(&self) -> Option<&FogVolume> { self.tracer.as_ref().map(PathTracer::fog) }

    fn draws_object(&self, object: &RenderObject) -> bool {
        !crate::scene::drawn_on_top(object, self.settings.mode)
    }

    fn render_scene(&mut self, context: &mut SceneContext<'_>) {
        let Some(tracer) = self.tracer.as_mut() else { return; };
        #[cfg(feature = "profiler")]
        report_gpu_times(&tracer.stats());
        let (frame, assets) = (context.frame, context.assets);
        let background = context.background();
        let area = visible_pixels(frame.settings.visible_area, context.size());
        let size = (area[2], area[3]);
        let view_projection = crop(area, context.size()) * context.view_projection();
        let render_size = (self.settings.mode == RaytracingMode::Dlss)
            .then(|| self.dlss.render_size(&context.device(), &context.queue(), size, self.settings.dlss_quality))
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
            area,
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
    if let Some(times) = stats.trace_steps_us {
        for (step, us) in crate::TRACE_STEPS.iter().zip(times) { record(&format!("raytracing.gpu.{step}"), us); }
    }
    if let Some(us) = stats.resolve_us { record("raytracing.gpu.resolve", us); }
    if let Some(us) = stats.dlss_us { record("raytracing.gpu.dlss", us); }
    if let Some(times) = stats.denoise_us {
        for (pass, us) in crate::DENOISE_PASSES.iter().zip(times) {
            record(&format!("raytracing.gpu.denoise {pass}"), us);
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

/// Left and top edge, width and height of the part of the window to trace, for
/// `RenderSettings::visible_area`.
fn visible_pixels(area: [f32; 4], (width, height): (u32, u32)) -> [u32; 4] {
    // A new size needs new buffers, and starts DLSS over. Not for each pixel that
    // the edge of a panel is dragged.
    const STEP: f32 = 32.0;
    // DLSS does not make pictures of any size.
    const SMALLEST: u32 = 256;
    let first = |part: f32, size: u32| ((part * size as f32 / STEP).floor().max(0.0) * STEP) as u32;
    let end = |part: f32, size: u32| (((part * size as f32 / STEP).ceil() * STEP) as u32).min(size);
    let (left, top) = (first(area[0], width), first(area[1], height));
    let (right, bottom) = (end(area[2], width), end(area[3], height));
    if right < left + SMALLEST || bottom < top + SMALLEST { return [0, 0, width, height]; }
    [left, top, right - left, bottom - top]
}

/// Turns a projection to the whole window into one to an area of it.
fn crop([left, top, width, height]: [u32; 4], window: (u32, u32)) -> Mat4 {
    let (window_width, window_height) = (window.0 as f32, window.1 as f32);
    let scale = Vec3::new(window_width / width as f32, window_height / height as f32, 1.0);
    let centre = Vec3::new(
        (2 * left + width) as f32 / window_width - 1.0,
        1.0 - (2 * top + height) as f32 / window_height,
        0.0,
    );
    Mat4::from_scale(scale) * Mat4::from_translation(-centre)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path_tracer::screen_rays;

    #[test]
    fn the_visible_area_keeps_its_place_in_the_window() {
        let window = (1920, 1126);
        let area = visible_pixels([230.0 / 1920.0, 27.0 / 1126.0, 1580.0 / 1920.0, 971.0 / 1126.0], window);
        assert_eq!(area, [224, 0, 1376, 992]);
        assert_eq!(visible_pixels([0.0, 0.0, 1.0, 1.0], window), [0, 0, 1920, 1126]);
        // Too narrow for DLSS.
        assert_eq!(visible_pixels([0.4, 0.0, 0.45, 1.0], window), [0, 0, 1920, 1126]);

        let camera = Vec3::new(1.0, 2.0, 3.0);
        let whole = Mat4::perspective_rh(1.0, 1920.0 / 1126.0, 0.05, 1000.0)
            * Mat4::look_at_rh(camera, Vec3::ZERO, Vec3::Y);
        let part = crop(area, window) * whole;
        let pixel = |projection: Mat4, point: Vec3, size: (u32, u32)| {
            let at = projection.project_point3(point);
            Vec3::new((at.x + 1.0) * 0.5 * size.0 as f32, (1.0 - at.y) * 0.5 * size.1 as f32, at.z)
        };
        for point in [Vec3::ZERO, Vec3::new(0.5, 1.0, -2.0), Vec3::new(-1.0, 0.3, 0.8)] {
            let moved = pixel(part, point, (area[2], area[3])) + Vec3::new(area[0] as f32, area[1] as f32, 0.0);
            assert!(moved.abs_diff_eq(pixel(whole, point, window), 0.01), "{point}: {moved}");
        }

        // The camera does not look through the middle of the part.
        let [forward, right, up] = screen_rays(part, camera);
        let clip = part * (camera + 4.0 * (forward + 0.5 * right - 0.25 * up)).extend(1.0);
        assert!((clip.w - 4.0).abs() < 0.001, "depth {}", clip.w);
        assert!((clip.x / clip.w - 0.5).abs() < 0.001 && (clip.y / clip.w + 0.25).abs() < 0.001);
    }
}
