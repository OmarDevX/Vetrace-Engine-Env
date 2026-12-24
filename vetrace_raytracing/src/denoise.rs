//! Buffers and passes of the denoiser; the filtering is in `shaders/denoise.wgsl`.

use bytemuck::{Pod, Zeroable};
use vetrace_render::extension::wgpu;

/// Filter iterations, with a spacing of 1, 2, 4 and 8 pixels.
const ITERATIONS: usize = 4;

/// Passes in the order they run, as reported in
/// [`crate::RaytracingStats::denoise_us`].
pub const DENOISE_PASSES: [&str; FIRST_ITERATION + ITERATIONS + 1] =
    ["light change", "temporal", "variance", "filter 1", "filter 2", "filter 4", "filter 8", "composite"];

const CHANGE: usize = 0;
const TEMPORAL: usize = 1;
const VARIANCE: usize = 2;
const FIRST_ITERATION: usize = 3;
/// Side of the pixel blocks that share one light-change check, as in the shader.
const BLOCK: u32 = 8;

const HISTORY_SIZE: u64 = 64;
const FILTERED_SIZE: u64 = 16;
const IMAGE_SIZE: u64 = 8;

/// `Params` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuDenoise {
    pub view_proj: [[f32; 4]; 4],
    pub previous_view_proj: [[f32; 4]; 4],
    pub size: [u32; 2],
    pub history_valid: u32,
    pub camera_moved: u32,
    pub camera_position: [f32; 4],
    pub forward: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub jitter: [f32; 2],
    pub lights_changed: u32,
    pub light_change: f32,
    pub fog: [f32; 4],
    pub fog_sun_direction: [f32; 4],
    pub fog_sun_color: [f32; 4],
}

pub(crate) struct DenoisePipelines {
    layout: wgpu::BindGroupLayout,
    light_change: wgpu::ComputePipeline,
    temporal: wgpu::ComputePipeline,
    variance: wgpu::ComputePipeline,
    atrous: wgpu::ComputePipeline,
    composite: wgpu::ComputePipeline,
}

/// Buffers the tracer owns that the denoiser reads and writes.
pub(crate) struct DenoiseSources<'a> {
    pub gbuffer: &'a wgpu::Buffer,
    pub signals: &'a wgpu::Buffer,
    pub output: &'a wgpu::Buffer,
}

/// History for one image size. Allocated only once denoising is used.
pub(crate) struct DenoiseState {
    params: wgpu::Buffer,
    /// For even and odd frames, which swap the history buffers: one bind group
    /// per pass in [`DENOISE_PASSES`] order.
    groups: [Vec<wgpu::BindGroup>; 2],
    frame: usize,
}

impl DenoisePipelines {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vetrace_raytracing denoise"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(include_str!("shaders/denoise.wgsl"), include_str!("shaders/fog.wgsl")).into(),
            ),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let uniform = wgpu::BufferBindingType::Uniform;
        let read = wgpu::BufferBindingType::Storage { read_only: true };
        let write = wgpu::BufferBindingType::Storage { read_only: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vetrace_raytracing denoise"),
            entries: &[
                entry(0, uniform),
                entry(1, read),
                entry(2, read),
                entry(3, read),
                entry(4, write),
                entry(5, read),
                entry(6, write),
                entry(7, read),
                entry(8, write),
                entry(9, write),
                entry(10, uniform),
                entry(11, write),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vetrace_raytracing denoise"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |name| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            light_change: pipeline("light_change"),
            temporal: pipeline("temporal"),
            variance: pipeline("variance"),
            atrous: pipeline("atrous"),
            composite: pipeline("composite"),
            layout,
        }
    }

    pub(crate) fn pipeline(&self, pass: usize) -> &wgpu::ComputePipeline {
        match pass {
            CHANGE => &self.light_change,
            TEMPORAL => &self.temporal,
            VARIANCE => &self.variance,
            pass if pass < FIRST_ITERATION + ITERATIONS => &self.atrous,
            _ => &self.composite,
        }
    }
}

/// Workgroups of 8x8 that pass `pass` needs for an image of `size`.
pub(crate) fn workgroups(pass: usize, size: (u32, u32)) -> (u32, u32) {
    let step = if pass == CHANGE { BLOCK } else { 1 };
    (size.0.div_ceil(step).div_ceil(8), size.1.div_ceil(step).div_ceil(8))
}

impl DenoiseState {
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipelines: &DenoisePipelines,
        sources: DenoiseSources<'_>,
        size: (u32, u32),
    ) -> Self {
        let pixels = size.0.max(1) as u64 * size.1.max(1) as u64;
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
        };
        let storage = |label, stride| buffer(label, pixels * stride, wgpu::BufferUsages::STORAGE);
        let uniform = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let params = buffer("vetrace_raytracing denoise", size_of::<GpuDenoise>() as u64, uniform);
        let history = [0; 2].map(|_| storage("vetrace_raytracing history", HISTORY_SIZE));
        let filtered = [0; 2].map(|_| storage("vetrace_raytracing filtered", FILTERED_SIZE));
        let images = [0; 2].map(|_| storage("vetrace_raytracing image history", IMAGE_SIZE));
        let blocks = u64::from(size.0.max(1).div_ceil(BLOCK)) * u64::from(size.1.max(1).div_ceil(BLOCK));
        let changes = buffer("vetrace_raytracing light change", blocks * 8, wgpu::BufferUsages::STORAGE);
        let iterations: [wgpu::Buffer; ITERATIONS] = std::array::from_fn(|i| {
            let iteration = buffer("vetrace_raytracing filter step", 16, uniform);
            queue.write_buffer(&iteration, 0, bytemuck::cast_slice(&[1_u32 << i, u32::from(i == 0), 0, 0]));
            iteration
        });

        let groups = [0, 1].map(|frame: usize| {
            (0..DENOISE_PASSES.len())
                .map(|pass| {
                    // Filtered values bounce between the two buffers: the
                    // variance pass writes 0, each iteration moves it across.
                    let (from, to) = match pass {
                        pass if pass < FIRST_ITERATION => (1, 0),
                        pass => ((pass - FIRST_ITERATION) % 2, 1 - (pass - FIRST_ITERATION) % 2),
                    };
                    let iteration = &iterations[pass.saturating_sub(FIRST_ITERATION).min(ITERATIONS - 1)];
                    let bound = [
                        &params,
                        sources.gbuffer,
                        sources.signals,
                        &history[1 - frame],
                        &history[frame],
                        &filtered[from],
                        &filtered[to],
                        &images[1 - frame],
                        &images[frame],
                        sources.output,
                        iteration,
                        &changes,
                    ];
                    let entries: Vec<_> = (0..)
                        .zip(bound)
                        .map(|(binding, buffer)| wgpu::BindGroupEntry { binding, resource: buffer.as_entire_binding() })
                        .collect();
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("vetrace_raytracing denoise"),
                        layout: &pipelines.layout,
                        entries: &entries,
                    })
                })
                .collect()
        });
        Self { params, groups, frame: 0 }
    }

    /// Starts a frame.
    pub(crate) fn update(&mut self, queue: &wgpu::Queue, params: &GpuDenoise) {
        self.frame ^= 1;
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(params));
    }

    pub(crate) fn group(&self, pass: usize) -> &wgpu::BindGroup { &self.groups[self.frame][pass] }
}
