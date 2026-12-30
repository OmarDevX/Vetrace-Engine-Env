//! The DLSS path: the textures Ray Reconstruction reads, made from a frame
//! traced below the output resolution, and putting one of them on screen.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use vetrace_render::extension::{wgpu, SCENE_DEPTH_FORMAT};

use crate::path_tracer::storage_buffer;
use crate::pipelines::resolve_source;
use crate::DlssView;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct GpuInputs {
    pub view_proj: [[f32; 4]; 4],
    pub previous_view_proj: [[f32; 4]; 4],
    pub camera_position: [f32; 4],
    pub forward: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub size: [u32; 2],
    pub jitter: [f32; 2],
    pub frame: u32,
    pub reset: u32,
    pub _pad: [u32; 2],
}

/// What DLSS needs for one frame, see [`crate::PathTracer::upscale_frame`].
#[cfg_attr(not(all(feature = "dlss", not(feature = "dlss-stub"))), allow(dead_code))]
pub struct UpscaleFrame<'a> {
    /// Colour, diffuse albedo, specular albedo, normals with roughness, depth,
    /// motion, specular motion and responsivity.
    pub(crate) inputs: &'a [wgpu::TextureView; 8],
    pub(crate) output: &'a wgpu::TextureView,
    /// Where in its pixel each sample went, from the centre.
    pub(crate) jitter: [f32; 2],
    /// Nothing from earlier frames applies.
    pub(crate) reset: bool,
}

/// The tracer's buffers, at the render resolution.
pub(crate) struct InputSources<'a> {
    pub gbuffer: &'a wgpu::Buffer,
    pub accumulation: &'a wgpu::Buffer,
}

const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const ALBEDO: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;
const MOTION: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Float;
const RESPONSIVITY: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
/// In the order of the shader's bindings: group 1, then group 2.
const INPUTS: [(&str, wgpu::TextureFormat); 8] = [
    ("colour", COLOR),
    ("diffuse albedo", ALBEDO),
    ("specular albedo", ALBEDO),
    ("normals and roughness", COLOR),
    ("depth", DEPTH),
    ("motion", MOTION),
    ("specular motion", MOTION),
    ("responsivity", RESPONSIVITY),
];
const MATERIALS: usize = 4;

pub(crate) struct UpscalePipelines {
    uniform: wgpu::Buffer,
    sources_layout: wgpu::BindGroupLayout,
    output_layouts: [wgpu::BindGroupLayout; 2],
    inputs: [wgpu::ComputePipeline; 2],
    show_layout: wgpu::BindGroupLayout,
    shader: wgpu::ShaderModule,
    show: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
}

/// What depends on the resolutions.
pub(crate) struct UpscaleTargets {
    size: (u32, u32),
    pub output_size: (u32, u32),
    /// DLSS's picture, at the output resolution.
    pub output: wgpu::TextureView,
    pub inputs: [wgpu::TextureView; 8],
    sources: wgpu::BindGroup,
    outputs: [wgpu::BindGroup; 2],
}

impl UpscalePipelines {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vetrace_raytracing DLSS inputs"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/dlss_inputs.wgsl").into()),
        });
        let compute = wgpu::ShaderStages::COMPUTE;
        let buffer = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: compute,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let read = wgpu::BufferBindingType::Storage { read_only: true };
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("vetrace_raytracing DLSS inputs"),
                entries,
            })
        };
        let sources_layout = layout(&[
            buffer(0, wgpu::BufferBindingType::Uniform),
            buffer(1, read),
            buffer(2, read),
            buffer(3, wgpu::BufferBindingType::Storage { read_only: false }),
        ]);
        let storage = |formats: &[(&str, wgpu::TextureFormat)]| {
            let entries: Vec<_> = formats
                .iter()
                .zip(0..)
                .map(|((_, format), binding)| wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: compute,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: *format,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                })
                .collect();
            layout(&entries)
        };
        let output_layouts = [storage(&INPUTS[..MATERIALS]), storage(&INPUTS[MATERIALS..])];
        let pipeline = |entry: &str, groups: &[Option<&wgpu::BindGroupLayout>]| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("vetrace_raytracing DLSS inputs"),
                bind_group_layouts: groups,
                immediate_size: 0,
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("vetrace_raytracing DLSS inputs"),
                layout: Some(&layout),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let inputs = [
            pipeline("materials", &[Some(&sources_layout), Some(&output_layouts[0])]),
            pipeline("geometry", &[Some(&sources_layout), None, Some(&output_layouts[1])]),
        ];

        let fragment = wgpu::ShaderStages::FRAGMENT;
        let show_entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: fragment, ty, count: None };
        let show_buffer = |ty| wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let show_layout = layout(&[
            show_entry(0, show_buffer(wgpu::BufferBindingType::Uniform)),
            show_entry(2, show_buffer(read)),
            show_entry(3, wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            }),
        ]);
        Self {
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vetrace_raytracing DLSS inputs"),
                size: size_of::<GpuInputs>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            sources_layout,
            output_layouts,
            inputs,
            show_layout,
            shader: device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("vetrace_raytracing resolve"),
                source: wgpu::ShaderSource::Wgsl(resolve_source().into()),
            }),
            show: HashMap::new(),
        }
    }

    pub fn targets(
        &self,
        device: &wgpu::Device,
        sources: InputSources<'_>,
        size: (u32, u32),
        output_size: (u32, u32),
    ) -> UpscaleTargets {
        let texture = |name, format, size: (u32, u32)| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(name),
                    size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let inputs = INPUTS.map(|(name, format)| texture(name, format, size));
        let output = texture("DLSS output", COLOR, output_size);
        let group = |layout, entries: &[wgpu::BindGroupEntry<'_>]| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vetrace_raytracing DLSS inputs"),
                layout,
                entries,
            })
        };
        let shadows = storage_buffer(device, "vetrace_raytracing moving shadows", 2 * 8 * size.0 as u64 * size.1 as u64);
        let buffers = [&self.uniform, sources.gbuffer, sources.accumulation, &shadows];
        let entries: Vec<_> = buffers
            .iter()
            .zip(0..)
            .map(|(buffer, binding)| wgpu::BindGroupEntry { binding, resource: buffer.as_entire_binding() })
            .collect();
        let outputs = [
            group(&self.output_layouts[0], &texture_entries(&inputs[..MATERIALS])),
            group(&self.output_layouts[1], &texture_entries(&inputs[MATERIALS..])),
        ];
        UpscaleTargets { size, output_size, output, sources: group(&self.sources_layout, &entries), outputs, inputs }
    }

    /// Fills the input textures from this frame's trace.
    pub fn encode(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        targets: &UpscaleTargets,
        params: &GpuInputs,
    ) {
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(params));
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("vetrace_raytracing DLSS inputs"),
            timestamp_writes: None,
        });
        pass.set_bind_group(0, &targets.sources, &[]);
        for (index, pipeline) in self.inputs.iter().enumerate() {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(index as u32 + 1, &targets.outputs[index], &[]);
            pass.dispatch_workgroups(targets.size.0.div_ceil(8), targets.size.1.div_ceil(8), 1);
        }
    }

    /// The pipeline drawing a texture into a target of `format`, and the group
    /// to draw `view` with. `resolve` is the tracer's resolve uniform.
    pub fn show(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        resolve: &wgpu::Buffer,
        depth: &wgpu::Buffer,
        targets: &UpscaleTargets,
        view: DlssView,
        upscaled: bool,
    ) -> (&wgpu::RenderPipeline, wgpu::BindGroup) {
        // Without DLSS's picture, its input stands in.
        let source = if view == DlssView::Output && upscaled { &targets.output } else { &targets.inputs[view.input()] };
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vetrace_raytracing show texture"),
            layout: &self.show_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: resolve.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: depth.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(source),
                },
            ],
        });
        let (layout, shader) = (&self.show_layout, &self.shader);
        let pipeline = self.show.entry(format).or_insert_with(|| show_pipeline(device, layout, shader, format));
        (pipeline, group)
    }
}

fn show_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("vetrace_raytracing show texture"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("vetrace_raytracing show texture"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: SCENE_DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_texture"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// One binding for each view, numbered from zero.
fn texture_entries(views: &[wgpu::TextureView]) -> Vec<wgpu::BindGroupEntry<'_>> {
    views
        .iter()
        .zip(0..)
        .map(|(view, binding)| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) })
        .collect()
}
