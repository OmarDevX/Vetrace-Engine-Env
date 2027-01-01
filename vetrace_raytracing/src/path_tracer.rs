use bytemuck::Zeroable;
use glam::{Mat4, Vec3};
use vetrace_render::extension::{wgpu, FogVolume, SceneGeometry, SCENE_DEPTH_FORMAT};
use vetrace_render::{RenderAssets, RenderFrame, RenderObject, TextureHandle, ToneMapper};

use crate::caustics::{CausticView, Caustics, MOST_PHOTONS};
use crate::light_cache::LightCache;
use crate::denoise::{workgroups, DenoisePipelines, DenoiseSources, DenoiseState, GpuDenoise, DENOISE_PASSES};
use crate::pipelines::{FogPipelines, Pipelines, SceneBindings, TraceKind};
use crate::scene::*;
use crate::timing::{GpuTimer, TRACE_STEPS};
use crate::upscale::{GpuInputs, InputSources, UpscaleFrame, UpscalePipelines, UpscaleTargets};
use crate::{DlssView, RaytracingMode, RaytracingSettings, RaytracingStats, RaytracingStatus};

/// GPU features the path tracer cannot work without.
pub fn required_features() -> wgpu::Features {
    wgpu::Features::EXPERIMENTAL_RAY_QUERY
        | wgpu::Features::TEXTURE_BINDING_ARRAY
        // To write DLSS's responsivity mask, which has to be `R16Float`.
        | wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
        | wgpu::Features::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING
}

/// Raises `limits` to what the tracer can make use of on `adapter`.
pub fn required_limits(adapter: &wgpu::Adapter, limits: wgpu::Limits, max_textures: u32) -> wgpu::Limits {
    let available = adapter.limits();
    wgpu::Limits {
        max_buffer_size: available.max_buffer_size.max(limits.max_buffer_size),
        max_storage_buffer_binding_size: available
            .max_storage_buffer_binding_size
            .max(limits.max_storage_buffer_binding_size),
        max_binding_array_elements_per_shader_stage: available
            .max_binding_array_elements_per_shader_stage
            .min(max_textures.max(1))
            .max(limits.max_binding_array_elements_per_shader_stage),
        max_blas_primitive_count: available.max_blas_primitive_count,
        max_blas_geometry_count: available.max_blas_geometry_count,
        max_tlas_instance_count: available.max_tlas_instance_count,
        max_storage_buffers_per_shader_stage: available
            .max_storage_buffers_per_shader_stage
            .min(16)
            .max(limits.max_storage_buffers_per_shader_stage),
        max_acceleration_structures_per_shader_stage: available.max_acceleration_structures_per_shader_stage,
        max_buffers_and_acceleration_structures_per_shader_stage: available
            .max_buffers_and_acceleration_structures_per_shader_stage,
        ..limits
    }
}

/// Where the tracer gets scene data from. The engine implements this on its
/// renderer; tests implement it without a window.
pub trait SceneResources {
    fn encoder(&mut self) -> &mut wgpu::CommandEncoder;
    fn geometry(&mut self, object: &RenderObject) -> Option<SceneGeometry>;
    fn texture(&mut self, handle: TextureHandle, srgb: bool) -> Option<wgpu::TextureView>;
}

/// Colour and depth attachments that receive the finished image.
pub struct TraceTarget {
    pub color: wgpu::TextureView,
    pub color_format: wgpu::TextureFormat,
    pub depth: wgpu::TextureView,
    /// Left and top edge, width and height of where the image goes.
    pub area: [u32; 4],
}

/// Progressive path tracer over the engine's extracted frame.
///
/// Call [`Self::prepare`], [`Self::trace`], and [`Self::resolve`] in order each
/// frame. While nothing changes, samples accumulate and the image sharpens.
pub struct PathTracer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: Pipelines,
    geometry: GeometryStore,
    textures: TextureTable,
    environment: EnvironmentMaps,
    tlas: wgpu::Tlas,
    instances: TableBuffer,
    lights: TableBuffer,
    emissive: EmissiveList,
    emitters: TableBuffer,
    emitter_shares: TableBuffer,
    motion: TableBuffer,
    history: MotionHistory,
    /// The previous frame's view projection, and where its camera was.
    previous_view: Option<(Mat4, Vec3)>,
    globals: wgpu::Buffer,
    resolve_uniform: wgpu::Buffer,
    image: ImageBuffers,
    bindings: Option<SceneBindings>,
    bound_textures: Vec<wgpu::TextureView>,
    scene_signature: u64,
    image_signature: u64,
    sample_index: u32,
    samples_this_frame: u32,
    /// Frames drawn in raw mode, so each one gets different noise.
    raw_frame: u32,
    split_signals: bool,
    fog: FogVolume,
    fog_walls: wgpu::Buffer,
    denoise_pipelines: DenoisePipelines,
    /// Built on first use, and again for a new size.
    denoiser: Option<DenoiseState>,
    denoising: bool,
    /// The render resolution, when the output is larger and DLSS's to make.
    render_size: Option<(u32, u32)>,
    upscale_pipelines: UpscalePipelines,
    upscale: Option<UpscaleTargets>,
    /// This frame's view for the DLSS path, and its inputs' parameters.
    upscaling: Option<(DlssView, GpuInputs)>,
    output_size: (u32, u32),
    /// Whether DLSS has history from the previous frame.
    upscale_history: bool,
    upscale_reset: bool,
    /// Whether the previous frame left history to build on.
    history_valid: bool,
    previous_camera: (Vec3, Vec3),
    frame_number: u32,
    lighting: Lighting,
    caustics: Caustics,
    light_cache: LightCache,
    lab: Lab,
    timer: Option<GpuTimer>,
    stats: RaytracingStats,
}

struct ImageBuffers {
    size: (u32, u32),
    accumulation: wgpu::Buffer,
    depth: wgpu::Buffer,
    gbuffer: wgpu::Buffer,
    signals: wgpu::Buffer,
}

/// Notices changes to what gives light, which the denoiser cannot wait to find
/// out from noisy samples. Emitters that only move are left to motion vectors.
#[derive(Default)]
struct Lighting {
    signature: u64,
    /// Summed brightness of each light, emitter and the sky.
    sources: Vec<f32>,
    /// Emitters already measured, by mesh, revision and scale.
    areas: std::collections::HashMap<(u64, u64, [u32; 3]), f32>,
    changed: bool,
    /// How much of the total brightness appeared or vanished, 0 to 1.
    change: f32,
    /// Position and direction of each light.
    places: Vec<[[f32; 3]; 2]>,
    /// Which of the first 32 lights are elsewhere than in the previous frame, as bits.
    moved: u32,
}

impl Lighting {
    fn advance(&mut self, lights: &[GpuLight], objects: &[SceneObject], frame: &RenderFrame, settings: &RaytracingSettings) {
        let places: Vec<_> = lights.iter().map(|light| [light.position, light.direction]).collect();
        self.moved = 0;
        // Otherwise one came or went, and which is which is anyone's guess.
        if places.len() == self.places.len() {
            for (index, _) in places.iter().zip(&self.places).enumerate().take(32).filter(|(_, (now, before))| now != before) {
                self.moved |= 1 << index;
            }
        }
        self.places = places;
        let mut signature = Signature::new();
        signature.mix_bytes(bytemuck::cast_slice(lights));
        let mut sources: Vec<f32> = lights.iter().map(|light| light.radiance.iter().sum()).collect();
        for object in objects {
            let emissive = object.instance.emissive;
            // Every object has a slot, so that one going dark stays in place.
            let brightness = emissive.iter().sum::<f32>();
            let area = if brightness == 0.0 && object.instance.emissive_texture < 0 {
                1.0
            } else {
                // A new pose hardly changes a mesh's size, and this is only a
                // weight, so posed meshes are measured once.
                let revision = if object.dynamic { 0 } else { object.geometry.revision };
                let scale = object.object_to_world.to_scale_rotation_translation().0;
                let key = (object.geometry.key, revision, scale.to_array().map(f32::to_bits));
                *self.areas.entry(key).or_insert_with(|| triangle_area(object))
            };
            sources.push(brightness * area);
            signature.mix_bytes(bytemuck::cast_slice(&emissive));
            signature.mix(object.instance.emissive_texture as u64);
        }
        // An emitter whose scale animates would leave an entry every frame.
        if self.areas.len() > 4096 { self.areas.clear(); }
        signature.mix(frame.environment.is_some() as u64);
        sources.push(settings.sky_light);
        signature.mix(settings.sky_light.to_bits() as u64);
        let signature = signature.finish();

        self.changed = signature != self.signature;
        self.signature = signature;
        self.change = 0.0;
        // Objects coming and going shift the slots; motion handles those.
        if self.changed && sources.len() == self.sources.len() {
            let pairs = sources.iter().zip(&self.sources);
            let (delta, total) = pairs.fold((0.0, 0.0), |(d, t), (a, b)| (d + (a - b).abs(), t + a.max(*b)));
            if total > 0.0 { self.change = delta / total; }
        }
        self.sources = sources;
    }
}

/// Rough size of an emitter, so that a large panel outweighs a small lamp.
fn triangle_area(object: &SceneObject) -> f32 {
    let vertices = object.geometry.vertices();
    let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
    for vertex in vertices {
        let position = object.object_to_world.transform_point3(Vec3::from(vertex.position));
        low = low.min(position);
        high = high.max(position);
    }
    let size = (high - low).max(Vec3::ZERO);
    (size.x * size.y + size.y * size.z + size.z * size.x).max(1.0e-4)
}

/// For this test branch only: takes the shaders' variants in turn and prints how long each takes.
#[derive(Default)]
struct Lab {
    frame: u32,
    sums: [[f32; 3]; 10],
    counts: [f32; 10],
    started: Option<std::time::Instant>,
}

impl Lab {
    const NAMES: [&'static str; 10] = [
        "as it is now", "groups go on together", "fog rays of a group go the same way", "leaves without holes",
        "no leaves", "no light from glowing things", "no surroundings, no bounces",
        "fog looks half as often", "no path goes on past known light", "one shadow ray where the camera looks",
    ];
    const WARM: u32 = 600;
    const SETTLE: u32 = 80;
    const START: u32 = 30;
    const MEASURE: u32 = 90;
    const PHASE: u32 = Self::SETTLE + Self::START + Self::MEASURE;

    fn place(&self) -> Option<(usize, u32)> {
        let at = self.frame.checked_sub(Self::WARM)? % (10 * Self::PHASE);
        Some(((at / Self::PHASE) as usize, at % Self::PHASE))
    }

    fn variant(&self) -> u32 {
        self.place().filter(|(_, at)| *at >= Self::SETTLE).map_or(1, |(variant, _)| variant as u32)
    }

    fn step(&mut self, steps: Option<[u32; TRACE_STEPS.len()]>) {
        let now = std::time::Instant::now();
        let frame = self.started.replace(now).map_or(0.0, |before| (now - before).as_secs_f32() * 1000.0);
        let ms = |step: &str| {
            let index = TRACE_STEPS.iter().position(|name| *name == step).unwrap();
            steps.map_or(0.0, |steps| steps[index] as f32 / 1000.0)
        };
        // Starts with the mist.
        if self.frame == 1 && ms("fog soft light") < 0.5 { return; }
        self.frame += 1;
        if self.frame == 1 { eprintln!("TEST: turn on thick mist and all effects"); }
        if self.frame == 2 { eprintln!("TEST: starts in 10 seconds. Stand still from then on, for about a minute"); }
        let Some((variant, at)) = self.place() else { return; };
        if variant == 0 && at == 0 { eprintln!("TEST: measuring"); }
        if at >= Self::SETTLE + Self::START {
            for (sum, value) in self.sums[variant].iter_mut().zip([ms("fog soft light"), ms("paths"), frame]) { *sum += value; }
            self.counts[variant] += 1.0;
        }
        if variant == 9 && at == Self::PHASE - 1 {
            eprintln!("TEST RESULTS in ms            fog soft light   paths   frame");
            for (name, (sums, count)) in Self::NAMES.iter().zip(self.sums.iter().zip(self.counts)) {
                eprintln!("  {name:38} {:6.2}  {:6.2}  {:6.2}", sums[0] / count, sums[1] / count, sums[2] / count);
            }
            eprintln!("TEST END: copy the lines above");
        }
    }
}

/// Storage buffer that only grows.
pub(crate) struct TableBuffer {
    pub buffer: wgpu::Buffer,
    label: &'static str,
}

impl TableBuffer {
    pub fn new(device: &wgpu::Device, label: &'static str, size: u64) -> Self {
        Self { buffer: storage_buffer(device, label, size), label }
    }

    /// Returns whether the buffer was replaced.
    pub fn write<T: bytemuck::Pod>(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, items: &[T]) -> bool {
        self.write_from(0, device, queue, items)
    }

    /// The same, if those before `first` are in the buffer already.
    fn write_from<T: bytemuck::Pod>(&mut self, first: usize, device: &wgpu::Device, queue: &wgpu::Queue, items: &[T]) -> bool {
        let size = size_of_val(items) as u64;
        let grow = size > self.buffer.size();
        if grow { self.buffer = storage_buffer(device, self.label, size.next_power_of_two()); }
        let first = if grow { 0 } else { first };
        if first < items.len() {
            queue.write_buffer(&self.buffer, (first * size_of::<T>()) as u64, bytemuck::cast_slice(&items[first..]));
        }
        grow
    }
}

pub(crate) fn storage_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

fn uniform_buffer(device: &wgpu::Device, label: &str, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_tlas(device: &wgpu::Device, capacity: u32) -> wgpu::Tlas {
    device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("vetrace_raytracing scene"),
        max_instances: capacity,
        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    })
}

impl ImageBuffers {
    fn new(device: &wgpu::Device, size: (u32, u32)) -> Self {
        let pixels = size.0.max(1) as u64 * size.1.max(1) as u64;
        Self {
            size,
            accumulation: storage_buffer(device, "vetrace_raytracing accumulation", pixels * 16),
            depth: storage_buffer(device, "vetrace_raytracing depth", pixels * 4),
            gbuffer: storage_buffer(device, "vetrace_raytracing G-buffer", pixels * 40),
            signals: storage_buffer(device, "vetrace_raytracing signals", pixels * 48),
        }
    }
}

impl PathTracer {
    /// `device` must have been created with [`required_features`].
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, max_textures: u32) -> Self {
        let max_textures = max_textures
            .min(device.limits().max_binding_array_elements_per_shader_stage)
            .max(1);
        let fog = FogVolume::new(device, false);
        Self {
            pipelines: Pipelines::new(device, max_textures, &fog),
            geometry: GeometryStore::new(device),
            textures: TextureTable::new(max_textures),
            environment: EnvironmentMaps::new(device, queue),
            tlas: create_tlas(device, 64),
            instances: TableBuffer::new(device, "vetrace_raytracing instances", 64 * size_of::<GpuInstance>() as u64),
            lights: TableBuffer::new(device, "vetrace_raytracing lights", 16 * size_of::<GpuLight>() as u64),
            emissive: EmissiveList::default(),
            emitters: TableBuffer::new(device, "vetrace_raytracing emitters", 16 * size_of::<GpuEmitter>() as u64),
            emitter_shares: TableBuffer::new(device, "vetrace_raytracing emitter shares", 4096),
            motion: TableBuffer::new(device, "vetrace_raytracing motion", 64 * size_of::<GpuMotion>() as u64),
            history: MotionHistory::default(),
            previous_view: None,
            globals: uniform_buffer(device, "vetrace_raytracing globals", size_of::<GpuGlobals>()),
            resolve_uniform: uniform_buffer(device, "vetrace_raytracing resolve", size_of::<GpuResolve>()),
            image: ImageBuffers::new(device, (1, 1)),
            bindings: None,
            bound_textures: Vec::new(),
            scene_signature: 0,
            image_signature: 0,
            sample_index: 0,
            samples_this_frame: 0,
            raw_frame: 0,
            split_signals: false,
            denoise_pipelines: DenoisePipelines::new(device, &fog),
            fog,
            // Six numbers for each column of cells.
            fog_walls: storage_buffer(device, "vetrace_raytracing fog walls", FogVolume::light_groups([1, 1, 64]).map(u64::from).iter().product::<u64>() * 24),
            denoiser: None,
            denoising: false,
            render_size: None,
            upscale_pipelines: UpscalePipelines::new(device),
            upscale: None,
            upscaling: None,
            output_size: (1, 1),
            upscale_history: false,
            upscale_reset: true,
            history_valid: false,
            previous_camera: (Vec3::ZERO, Vec3::ZERO),
            frame_number: 0,
            lighting: Lighting::default(),
            caustics: Caustics::new(device),
            light_cache: LightCache::new(device),
            lab: Lab::default(),
            timer: GpuTimer::new(device, queue),
            stats: RaytracingStats::default(),
            device: device.clone(),
            queue: queue.clone(),
        }
    }

    pub fn stats(&self) -> RaytracingStats { self.stats }
    pub fn fog(&self) -> &FogVolume { &self.fog }

    /// Sum of all samples in RGB and their count in A, one `vec4<f32>` per pixel.
    pub fn accumulation_buffer(&self) -> &wgpu::Buffer { &self.image.accumulation }

    /// The surface behind each pixel centre, 40 bytes per pixel; see `GBuffer`
    /// in `path_trace.wgsl`. Written whenever a new image starts, which in
    /// [`RaytracingMode::Raw`] is every frame.
    pub fn gbuffer_buffer(&self) -> &wgpu::Buffer { &self.image.gbuffer }

    /// This frame's diffuse, specular, and emitted light as three `vec4<f32>`
    /// per pixel; see `Signals` in `path_trace.wgsl`. Written in
    /// [`RaytracingMode::Raw`].
    pub fn signal_buffer(&self) -> &wgpu::Buffer { &self.image.signals }

    /// Forgets the previous camera and object positions, so that the next frame
    /// reports no motion. Call after skipping frames.
    pub fn reset_history(&mut self) {
        self.history.clear();
        self.previous_view = None;
        self.history_valid = false;
        self.upscale_history = false;
    }

    /// Traces [`RaytracingMode::Dlss`] frames at `render_size` and prepares
    /// DLSS's inputs from them. With `None` that mode draws as
    /// [`RaytracingMode::Denoised`].
    pub fn set_upscaling(&mut self, render_size: Option<(u32, u32)>) {
        self.render_size = render_size;
    }

    /// Uploads whatever changed since the last frame and decides how many
    /// samples to take.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        resources: &mut impl SceneResources,
        frame: &RenderFrame,
        assets: Option<&RenderAssets>,
        settings: &RaytracingSettings,
        size: (u32, u32),
        view_projection: Mat4,
        background: [f32; 4],
    ) {
        if let Some(timer) = self.timer.as_mut() {
            timer.collect(&self.device);
            (self.stats.trace_us, self.stats.resolve_us) = (timer.trace_us, timer.resolve_us);
            self.stats.trace_steps_us = timer.trace_steps_us;
            self.stats.denoise_us = timer.denoise_us;
            self.stats.dlss_us = timer.dlss_us;
        }
        self.lab.step(self.stats.trace_steps_us);
        self.output_size = size;
        let upscaled = self.render_size.filter(|_| settings.mode == RaytracingMode::Dlss);
        let size = upscaled.unwrap_or(size);
        self.upscaling = upscaled.map(|_| (settings.dlss_view, GpuInputs::zeroed()));
        self.stats.size = size;
        self.textures.begin_frame();
        let mut objects = {
            profile_scope!("raytracing.collect_objects");
            collect_objects(resources, frame, settings.mode, &mut self.textures)
        };
        objects.truncate(self.device.limits().max_tlas_instance_count as usize);
        let scene_changed = self.sync_scene(resources.encoder(), &mut objects, frame, settings);
        let environment_changed = self.environment.sync(&self.device, &self.queue, frame, assets);
        if environment_changed { self.bindings = None; }
        if self.image.size != size {
            self.image = ImageBuffers::new(&self.device, size);
            self.previous_view = None;
            self.history_valid = false;
            self.denoiser = None;
            self.upscale = None;
            self.upscale_history = false;
            self.bindings = None;
        }
        if self.bound_textures != self.textures.views() {
            self.bound_textures = self.textures.views().to_vec();
            self.bindings = None;
        }
        // Reference mode averages whole pictures.
        let kept = if settings.mode == RaytracingMode::Reference { 0.0 } else { FogVolume::KEPT };
        self.fog.prepare(&self.device, &self.queue, frame, view_projection, Some(kept));
        self.schedule_samples(frame, settings, size, view_projection, background, scene_changed || environment_changed);
        if self.bindings.is_none() {
            profile_scope!("raytracing.bind_scene");
            self.bindings = Some(self.pipelines.bind_scene(&self.device, SceneBindingSources {
                globals: &self.globals,
                tlas: &self.tlas,
                instances: &self.instances.buffer,
                vertices: self.geometry.vertex_buffer(),
                indices: self.geometry.index_buffer(),
                lights: &self.lights.buffer,
                emitters: &self.emitters.buffer,
                emitter_shares: &self.emitter_shares.buffer,
                fog_walls: &self.fog_walls,
                accumulation: &self.image.accumulation,
                depth: &self.image.depth,
                motion: &self.motion.buffer,
                gbuffer: &self.image.gbuffer,
                signals: &self.image.signals,
                caustic_cells: self.caustics.cells(),
                beams: self.caustics.beams(),
                guides: self.caustics.guides(),
                light_cells: self.light_cache.cells(),
                environment: self.environment.views(),
                environment_sampler: &self.environment.sampler,
                textures: &self.bound_textures,
                resolve: &self.resolve_uniform,
            }));
        }
    }

    /// Uploads instances, lights, and meshes. Returns whether anything visible
    /// to rays is different from the previous frame.
    fn sync_scene(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        objects: &mut Vec<SceneObject>,
        frame: &RenderFrame,
        settings: &RaytracingSettings,
    ) -> bool {
        let requests: Vec<GeometryRequest<'_>> = objects
            .iter()
            .map(|object| GeometryRequest {
                geometry: &object.geometry,
                non_opaque: object.non_opaque,
                dynamic: object.dynamic,
            })
            .collect();
        {
            profile_scope!("raytracing.upload_meshes");
            if self.geometry.sync(&self.device, &self.queue, encoder, &requests) { self.bindings = None; }
        }
        objects.retain_mut(|object| {
            let Some(mesh) = self.geometry.lookup(&object.geometry, object.non_opaque) else { return false; };
            object.instance.first_vertex = mesh.first_vertex;
            object.instance.first_index = mesh.first_index;
            true
        });
        self.caustics.find_casters(objects, settings.caustics);
        // Before the early return: an object that stops must stop reporting motion.
        {
            profile_scope!("raytracing.motion");
            self.sync_motion(objects);
        }

        let mut lights = collect_lights(frame, settings.force_light_shadows);
        {
            profile_scope!("raytracing.lighting_changes");
            self.lighting.advance(&lights, objects, frame, settings);
        }
        let mut signature = Signature::new();
        for object in objects.iter() {
            signature.mix(object.geometry.key);
            signature.mix(object.geometry.revision);
            signature.mix(object.mask as u64);
            signature.mix_bytes(bytemuck::bytes_of(&object.object_to_world.to_cols_array()));
            signature.mix_bytes(bytemuck::bytes_of(&object.instance));
        }
        signature.mix_bytes(bytemuck::cast_slice(&lights));
        // A sky made for that light expects it too.
        let has_sky = frame.environment.as_ref().is_some_and(|environment| environment.sun.is_none());
        signature.mix(has_sky as u64);
        let signature = signature.finish();
        let textures_changed = self.bound_textures != self.textures.views();
        if signature == self.scene_signature { return textures_changed; }
        self.scene_signature = signature;

        {
            profile_scope!("raytracing.emissive_list");
            if let Some(first) = self.emissive.update(objects)
                && self.emitter_shares.write_from(first, &self.device, &self.queue, &self.emissive.shares)
            {
                self.bindings = None;
            }
        }
        let unlit = frame.directional_lights.is_empty() && frame.point_lights.is_empty() && frame.spot_lights.is_empty();
        if unlit && self.emissive.emitters.is_empty() && !has_sky { lights.push(fallback_sun()); }
        {
            profile_scope!("raytracing.write_tables");
            self.write_tables(objects, &lights);
            self.stats.lights = lights.len() as u32;
            self.caustics.set_lights(lights, &self.emissive.emitters);
        }
        {
            profile_scope!("raytracing.write_instances");
            self.write_instances(objects);
        }
        {
            profile_scope!("raytracing.encode_builds");
            self.geometry.build(encoder, &self.tlas);
        }

        self.stats.instances = objects.len() as u32;
        self.stats.triangles = objects.iter().map(|object| triangle_count(&object.geometry) as u64).sum();
        self.stats.emissive_triangles = self.emissive.table.iter().map(|emitter| emitter.triangles).sum();
        true
    }

    fn sync_motion(&mut self, objects: &[SceneObject]) {
        let geometry = &self.geometry;
        let changed = self.history.advance(objects, |object| {
            geometry
                .lookup(&object.geometry, object.non_opaque)
                .map_or(object.instance.first_vertex, |mesh| mesh.previous_first_vertex)
        });
        if changed && self.motion.write(&self.device, &self.queue, self.history.table()) {
            self.bindings = None;
        }
    }

    fn write_tables(&mut self, objects: &[SceneObject], lights: &[GpuLight]) {
        let instances: Vec<GpuInstance> = objects.iter().map(|object| object.instance).collect();
        let replaced = self.instances.write(&self.device, &self.queue, &instances)
            | self.lights.write(&self.device, &self.queue, lights)
            | self.emitters.write(&self.device, &self.queue, &self.emissive.table);
        if replaced { self.bindings = None; }
    }

    fn write_instances(&mut self, objects: &[SceneObject]) {
        let capacity = self.tlas.get().len();
        if objects.len() > capacity {
            let limit = self.device.limits().max_tlas_instance_count;
            let grown = (objects.len() as u32).next_power_of_two().min(limit);
            self.tlas = create_tlas(&self.device, grown);
            self.bindings = None;
        }
        for (index, slot) in (0..self.tlas.get().len()).zip(0_u32..) {
            let instance = objects.get(index).and_then(|object| {
                let mesh = self.geometry.lookup(&object.geometry, object.non_opaque)?;
                Some(wgpu::TlasInstance::new(mesh.blas, instance_transform(&object.object_to_world), slot, object.mask))
            });
            if instance.is_none() && self.tlas.get()[index].is_none() { continue; }
            self.tlas[index] = instance;
        }
    }

    fn schedule_samples(
        &mut self,
        frame: &RenderFrame,
        settings: &RaytracingSettings,
        size: (u32, u32),
        view_projection: Mat4,
        background: [f32; 4],
        scene_changed: bool,
    ) {
        let environment = frame.environment.as_ref();
        let sun = environment.and_then(|environment| environment.sun).filter(|_| environment.is_some_and(|e| e.draw_sky));
        let [_, right, up] = screen_rays(view_projection, frame.camera.position);
        let screen_angle = 2.0 * up.length();
        let [lens_right, lens_up] = lens_terms(frame, right, up);
        let mut globals = GpuGlobals {
            inverse_view_proj: view_projection.inverse().to_cols_array_2d(),
            view_proj: view_projection.to_cols_array_2d(),
            camera_position: frame.camera.position.extend(1.0).to_array(),
            background: [background[0], background[1], background[2], settings.sky_light.max(0.0)],
            environment: environment.map_or([0.0; 4], |e| [e.transition, e.intensity, e.rotation_radians, 1.0]),
            sun_direction: sun.map_or([0.0; 4], |sun| sun.direction.extend(sun.angular_radius).to_array()),
            sun_radiance: sun.map_or([0.0; 4], |sun| sun.radiance.extend(0.0).to_array()),
            size: [size.0, size.1],
            sample_index: 0,
            samples_per_frame: settings.samples_per_frame.clamp(1, 64),
            max_bounces: settings.max_bounces.min(32),
            light_count: self.stats.lights,
            emitter_count: self.emissive.emitters.len() as u32,
            seed: 0,
            sun_radius: settings.sun_angular_radius.clamp(0.0, 1.0),
            light_radius: settings.light_radius.max(0.0),
            clamp_indirect: firefly_clamp(settings, frame),
            environment_draw_sky: environment.is_some_and(|e| e.draw_sky) as u32,
            previous_view_proj: [[0.0; 4]; 4],
            previous_camera: [0.0; 3],
            moved_lights: 0,
            jitter: [0.0; 2],
            fixed_jitter: 0,
            beam_count: 0,
            caustic_cell_angle: 0.0,
            caustic_cell_size: 0.0,
            caustic_kept: 0.0,
            caustic_scale: 0.0,
            pixel_angle: 0.0,
            // Small pictures have too few rays to fill small cells.
            light_cell_angle: screen_angle / (size.1 as f32 / 8.0).clamp(8.0, 64.0),
            light_kept: 0.0,
            photons_per_cell: 0.0,
            lens_right,
            lens_up,
        };
        self.plan_caustics(settings, screen_angle / size.1.max(1) as f32, &mut globals);
        // Everything else in the uniform changes the image, so it doubles as
        // the "did the view change" check.
        let mut signature = Signature::new();
        signature.mix_bytes(bytemuck::bytes_of(&globals));
        signature.mix_bytes(bytemuck::bytes_of(&self.fog.look()));
        let signature = signature.finish();
        if scene_changed || signature != self.image_signature {
            self.image_signature = signature;
            self.sample_index = 0;
        }

        // Without DLSS, its mode is the denoiser's.
        self.denoising = matches!(settings.mode, RaytracingMode::Denoised | RaytracingMode::Dlss)
            && self.upscaling.is_none();
        // Raw and denoised frames stand alone as far as the trace is concerned.
        if settings.mode != RaytracingMode::Reference {
            self.raw_frame = self.raw_frame.wrapping_add(1);
            self.sample_index = 0;
            if settings.mode == RaytracingMode::Raw { globals.samples_per_frame = 1; }
            globals.seed = self.raw_frame;
            // Of the picture that DLSS makes, for its details. Half, since averaging the
            // frames, whose rays are jittered, blurs over the other half.
            globals.pixel_angle = 0.5 * screen_angle / if self.upscaling.is_some() { self.output_size.1 } else { size.1 }.max(1) as f32;
            // Returning to reference mode must not average onto this frame.
            self.image_signature = !signature;
        }

        // Set after the signature: these are not a change of view by themselves.
        globals.light_kept = self.light_cache.kept(self.lighting.changed, self.lighting.change);
        let view = (view_projection, frame.camera.position);
        let (previous_view_proj, previous_camera) = self.previous_view.unwrap_or(view);
        globals.previous_view_proj = previous_view_proj.to_cols_array_2d();
        globals.previous_camera = previous_camera.to_array();
        globals.moved_lights = self.lighting.moved;
        self.split_signals = settings.mode != RaytracingMode::Reference;
        if self.denoising {
            self.prepare_denoiser(&mut globals, view_projection);
        } else if self.upscaling.is_some() {
            self.prepare_upscaling(&mut globals, view_projection);
        } else {
            self.history_valid = false;
        }
        if self.upscaling.is_none() { self.upscale_history = false; }
        let cached = settings.light_cache && (self.denoising || self.upscaling.is_some());
        if self.light_cache.set_active(&self.device, cached) { self.bindings = None; }
        self.previous_view = Some(view);

        let limit = if settings.max_samples == 0 { u32::MAX / 2 } else { settings.max_samples };
        self.samples_this_frame = globals.samples_per_frame.min(limit.saturating_sub(self.sample_index));
        globals.samples_per_frame = self.samples_this_frame;
        globals.sample_index = self.sample_index;
        if self.samples_this_frame > 0 {
            self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        }
    }

    /// Decides where to send photons, if they are wanted and anything focuses light.
    fn plan_caustics(&mut self, settings: &RaytracingSettings, pixel_angle: f32, globals: &mut GpuGlobals) {
        if !settings.caustics {
            if self.caustics.stop() { self.bindings = None; }
            return;
        }
        let view = CausticView {
            camera: Vec3::from_slice(&globals.camera_position),
            pixel_angle,
            refines: settings.mode == RaytracingMode::Reference,
            photons: settings.photons.clamp(1024, MOST_PHOTONS),
        };
        if self.caustics.plan(&self.device, &self.queue, &view, globals) { self.bindings = None; }
    }

    fn prepare_denoiser(&mut self, globals: &mut GpuGlobals, view_projection: Mat4) {
        self.frame_number = self.frame_number.wrapping_add(1);
        let step = self.frame_number % 16 + 1;
        globals.jitter = [halton(step, 2) - 0.5, halton(step, 3) - 0.5];
        globals.fixed_jitter = 1;

        let camera = Vec3::from_slice(&globals.camera_position);
        let [forward, right, up] = screen_rays(view_projection, camera);

        let cut = self.camera_cut(camera, forward);

        let image = &self.image;
        let denoiser = self.denoiser.get_or_insert_with(|| {
            let sources = DenoiseSources { gbuffer: &image.gbuffer, signals: &image.signals, output: &image.accumulation };
            DenoiseState::new(&self.device, &self.queue, &self.denoise_pipelines, sources, image.size)
        });
        denoiser.update(&self.queue, &GpuDenoise {
            size: globals.size,
            history_valid: u32::from(self.history_valid && !cut),
            camera_moved: u32::from(globals.previous_view_proj != globals.view_proj),
            camera_position: globals.camera_position,
            forward: forward.extend(0.0).to_array(),
            right: right.extend(0.0).to_array(),
            up: up.extend(0.0).to_array(),
            view_proj: globals.view_proj,
            previous_view_proj: globals.previous_view_proj,
            jitter: globals.jitter,
            lights_changed: u32::from(self.lighting.changed),
            light_change: self.lighting.change,
        });
        self.history_valid = true;
    }

    /// Whether the camera jumped to somewhere else since the previous call,
    /// after which nothing from before is worth keeping.
    fn camera_cut(&mut self, camera: Vec3, forward: Vec3) -> bool {
        let (position_before, forward_before) = self.previous_camera;
        self.previous_camera = (camera, forward);
        camera.distance(position_before) > 2.0 || forward.dot(forward_before) < 0.7
    }

    fn prepare_upscaling(&mut self, globals: &mut GpuGlobals, view_projection: Mat4) {
        self.frame_number = self.frame_number.wrapping_add(1);
        // At least 32 jitter positions, as the integration guide asks.
        let step = self.frame_number % 32 + 1;
        globals.jitter = [halton(step, 2) - 0.5, halton(step, 3) - 0.5];
        globals.fixed_jitter = 2;
        self.history_valid = false;

        let camera = Vec3::from_slice(&globals.camera_position);
        let [forward, right, up] = screen_rays(view_projection, camera);
        let cut = self.camera_cut(camera, forward);
        self.upscale_reset = cut || !self.upscale_history;
        self.upscale_history = true;
        let Some((_, params)) = self.upscaling.as_mut() else { return; };
        *params = GpuInputs {
            view_proj: globals.view_proj,
            previous_view_proj: globals.previous_view_proj,
            camera_position: globals.camera_position,
            forward: forward.extend(0.0).to_array(),
            right: right.extend(0.0).to_array(),
            up: up.extend(0.0).to_array(),
            size: globals.size,
            jitter: globals.jitter,
            frame: self.frame_number,
            reset: u32::from(self.upscale_reset),
            _pad: [0; 2],
        };
    }

    /// Adds this frame's samples to the image.
    pub fn trace(&mut self, encoder: &mut wgpu::CommandEncoder) {
        // DLSS reads the same guides as the denoiser.
        let guided = self.split_signals && (self.denoising || self.upscaling.is_some());
        let kind = TraceKind { split: self.split_signals, denoising: guided, caustics: self.caustics.active(), light_cache: self.light_cache.active(), variant: self.lab.variant() };
        self.pipelines.build(&self.device, kind, self.fog.light_group().is_some());
        let Some(bindings) = self.bindings.as_ref() else { return; };
        let sampling = self.samples_this_frame > 0;
        let photons = self.pipelines.photons().filter(|_| kind.caustics && sampling);
        let fade = self.pipelines.fade_light().filter(|_| kind.light_cache && sampling);
        let fog = self.fog.light_group().zip(self.pipelines.light_fog(kind));
        let trace = self.pipelines.trace(kind).filter(|_| sampling);
        let light_fog = |pass: &mut wgpu::ComputePass<'_>, pipeline: fn(&FogPipelines) -> &wgpu::ComputePipeline, size| {
            let Some((group, pipelines)) = fog else { return; };
            pass.set_pipeline(pipeline(pipelines));
            pass.set_bind_group(2, group, &[]);
            let [x, y, z] = FogVolume::light_groups(size);
            pass.dispatch_workgroups(x, y, z);
        };
        let steps: [&dyn Fn(&mut wgpu::ComputePass<'_>); TRACE_STEPS.len()] = [
            &|pass| if let Some(photons) = photons {
                pass.set_pipeline(&photons.fade);
                pass.dispatch_workgroups(self.caustics.cell_groups(), 1, 1);
                pass.set_pipeline(&photons.trace);
                pass.dispatch_workgroups(self.caustics.photon_groups(), 1, 1);
            },
            // Before fog, which looks there too: light that is out of date has to go.
            &|pass| if let Some(fade) = fade {
                pass.set_pipeline(fade);
                pass.dispatch_workgroups(self.light_cache.groups(), 1, 1);
            },
            &|pass| light_fog(pass, |fog| &fog.walls, [8, 8, 64]),
            &|pass| light_fog(pass, |fog| &fog.light, [4, 2, 8]),
            &|pass| light_fog(pass, |fog| &fog.soft, [4, 2, 8]),
            &|pass| self.fog.gather(pass),
            &|pass| if let Some(trace) = trace {
                pass.set_pipeline(trace);
                pass.dispatch_workgroups(self.image.size.0.div_ceil(8), self.image.size.1.div_ceil(8), 1);
            },
        ];
        // All of them run, if only to write their timestamps.
        for (index, step) in steps.into_iter().enumerate() {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(TRACE_STEPS[index]),
                timestamp_writes: self.timer.as_ref().map(|timer| timer.compute_writes(index)),
            });
            pass.set_bind_group(0, &bindings.scene, &[]);
            pass.set_bind_group(1, &bindings.textures, &[]);
            pass.set_bind_group(2, self.fog.look_group(), &[]);
            step(&mut pass);
        }
        self.denoise(encoder);
        self.prepare_inputs(encoder);
        if let (Some(timer), None) = (&self.timer, &self.upscaling) { timer.mark_dlss(encoder, true, true); }
        self.sample_index += self.samples_this_frame;
        self.samples_this_frame = 0;
        self.stats.accumulated_samples = self.sample_index;
        self.stats.textures = self.bound_textures.len() as u32;
        self.stats.photons = self.caustics.photons();
        self.stats.status = RaytracingStatus::Active;
    }

    fn prepare_inputs(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let Some((_, params)) = self.upscaling.as_ref() else { return; };
        let image = &self.image;
        if self.upscale.as_ref().is_some_and(|targets| targets.output_size != self.output_size) {
            self.upscale = None;
        }
        let targets = self.upscale.get_or_insert_with(|| {
            let sources = InputSources {
                gbuffer: &image.gbuffer,
                accumulation: &image.accumulation,
            };
            self.upscale_pipelines.targets(&self.device, sources, image.size, self.output_size)
        });
        if self.samples_this_frame > 0 {
            self.upscale_pipelines.encode(&self.queue, encoder, targets, params);
        }
    }

    /// What to give DLSS after [`Self::trace`], if this frame is for it.
    pub fn upscale_frame(&self) -> Option<UpscaleFrame<'_>> {
        let (view, params) = self.upscaling.as_ref()?;
        let targets = self.upscale.as_ref()?;
        // The views of the inputs do without it.
        (*view == DlssView::Output).then(|| UpscaleFrame {
            inputs: &targets.inputs,
            output: &targets.output,
            jitter: params.jitter,
            reset: self.upscale_reset,
        })
    }

    /// Times DLSS's commands: call before them with `start`, and after without.
    pub fn time_dlss(&self, encoder: &mut wgpu::CommandEncoder, start: bool) {
        if let Some(timer) = self.timer.as_ref() { timer.mark_dlss(encoder, start, !start); }
    }

    /// Views of the inputs do not run DLSS, but their frames still write every
    /// query.
    pub(crate) fn skip_dlss(&self, encoder: &mut wgpu::CommandEncoder) {
        if let (Some(timer), Some(_)) = (&self.timer, &self.upscaling) { timer.mark_dlss(encoder, true, true); }
    }

    fn denoise(&self, encoder: &mut wgpu::CommandEncoder) {
        let denoiser = self.denoiser.as_ref().filter(|_| self.denoising && self.samples_this_frame > 0);
        for pass_index in 0..DENOISE_PASSES.len() {
            // Without timestamps to write there is no need for an empty pass.
            if denoiser.is_none() && self.timer.is_none() { return; }
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(DENOISE_PASSES[pass_index]),
                timestamp_writes: self.timer.as_ref().map(|timer| timer.compute_writes(TRACE_STEPS.len() + pass_index)),
            });
            if let Some(denoiser) = denoiser {
                pass.set_pipeline(self.denoise_pipelines.pipeline(pass_index));
                pass.set_bind_group(0, denoiser.group(pass_index), &[]);
                pass.set_bind_group(2, self.fog.look_group(), &[]);
                let (x, y) = workgroups(pass_index, self.image.size);
                pass.dispatch_workgroups(x, y, 1);
            }
        }
    }

    /// Writes the current image into `target`, as light times the exposure, and scene depth.
    pub fn resolve(&mut self, encoder: &mut wgpu::CommandEncoder, frame: &RenderFrame, target: &TraceTarget) {
        let Some(bindings) = self.bindings.as_ref() else { return; };
        let post = &frame.post_processing;
        let upscaling = self.upscaling.as_ref().map(|(view, _)| *view);
        let size = if upscaling.is_some() { self.output_size } else { self.image.size };
        self.queue.write_buffer(&self.resolve_uniform, 0, bytemuck::bytes_of(&GpuResolve {
            size: [size.0, size.1],
            tone_mapper: match post.tone_mapper {
                ToneMapper::Off => 0,
                ToneMapper::Aces => 1,
                ToneMapper::Neutral => 2,
                ToneMapper::Reinhard => 3,
            },
            exposure: post.exposure,
            gamma: post.gamma,
            view: upscaling.map_or(0, DlssView::shown_as),
            render_size: [self.image.size.0, self.image.size.1],
            origin: [target.area[0], target.area[1]],
        }));
        let upscaled = self.upscale_frame().is_some();
        let (pipeline, group) = match (upscaling, self.upscale.as_ref()) {
            (Some(view), Some(targets)) => self.upscale_pipelines.show(
                &self.device,
                target.color_format,
                &self.resolve_uniform,
                &self.image.depth,
                targets,
                view,
                upscaled,
            ),
            _ => (self.pipelines.resolve_for(&self.device, target.color_format), bindings.resolve.clone()),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("vetrace_raytracing resolve"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.color,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: SCENE_DEPTH_FORMAT
                    .has_stencil_aspect()
                    .then_some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Store }),
            }),
            timestamp_writes: self.timer.as_ref().map(GpuTimer::resolve_writes),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        let [left, top, width, height] = target.area;
        pass.set_viewport(left as f32, top as f32, width as f32, height as f32, 0.0, 1.0);
        pass.set_scissor_rect(left, top, width, height);
        pass.draw(0..3, 0..1);
        drop(pass);
        if let Some(timer) = self.timer.as_mut() { timer.read_back(encoder, self.denoising); }
    }
}

/// Everything the bind groups point at.
pub(crate) struct SceneBindingSources<'a> {
    pub globals: &'a wgpu::Buffer,
    pub tlas: &'a wgpu::Tlas,
    pub instances: &'a wgpu::Buffer,
    pub vertices: &'a wgpu::Buffer,
    pub indices: &'a wgpu::Buffer,
    pub lights: &'a wgpu::Buffer,
    pub emitters: &'a wgpu::Buffer,
    pub emitter_shares: &'a wgpu::Buffer,
    pub fog_walls: &'a wgpu::Buffer,
    pub accumulation: &'a wgpu::Buffer,
    pub depth: &'a wgpu::Buffer,
    pub motion: &'a wgpu::Buffer,
    pub gbuffer: &'a wgpu::Buffer,
    pub signals: &'a wgpu::Buffer,
    pub caustic_cells: &'a wgpu::Buffer,
    pub beams: &'a wgpu::Buffer,
    pub guides: &'a wgpu::Buffer,
    pub light_cells: &'a wgpu::Buffer,
    pub environment: [&'a wgpu::TextureView; 2],
    pub environment_sampler: &'a wgpu::Sampler,
    pub textures: &'a [wgpu::TextureView],
    pub resolve: &'a wgpu::Buffer,
}

/// Low-discrepancy sequence in [0, 1).
fn halton(mut index: u32, base: u32) -> f32 {
    let (mut fraction, mut result) = (1.0, 0.0);
    while index > 0 {
        fraction /= base as f32;
        result += fraction * (index % base) as f32;
        index /= base;
    }
    result
}

/// `RaytracingSettings::firefly_clamp`, but never less than what a sunlit surface
/// reflects, or a strong sun would lose light at every bounce.
fn firefly_clamp(settings: &RaytracingSettings, frame: &RenderFrame) -> f32 {
    if settings.firefly_clamp <= 0.0 { return 0.0; }
    let sun = frame.directional_lights.iter().map(|light| light.color.max_element() * light.intensity).fold(0.0, f32::max);
    settings.firefly_clamp.max(sun * 0.5)
}

/// The lens, from its middle to the right and upper edge, with the depth that is sharp in
/// the first's `w`. All 0 without one.
fn lens_terms(frame: &RenderFrame, right: Vec3, up: Vec3) -> [[f32; 4]; 2] {
    let lens = &frame.post_processing.depth_of_field;
    if !lens.enabled || lens.lens_width <= 0.0 { return [[0.0; 4]; 2]; }
    let edge = |direction: Vec3| direction.normalize() * 0.5 * lens.lens_width;
    [edge(right).extend(lens.focus_distance.max(0.01)).to_array(), edge(up).extend(0.0).to_array()]
}

/// Rays through the screen, scaled to unit view depth: forward through the
/// centre, and how it changes to the right and up edges. The centre need not be
/// where the camera looks.
pub(crate) fn screen_rays(view_projection: Mat4, camera: Vec3) -> [Vec3; 3] {
    let inverse = view_projection.inverse();
    let ray = |x, y| inverse.project_point3(Vec3::new(x, y, 1.0)) - camera;
    let forward = ray(0.0, 0.0);
    let depth = (view_projection * (camera + forward).extend(1.0)).w.max(1.0e-6);
    let (right, up) = ((ray(1.0, 0.0) - forward) / depth, (ray(0.0, 1.0) - forward) / depth);
    [forward / depth, right, up]
}
