use std::collections::HashMap;
use std::num::NonZeroU32;

use vetrace_render::extension::{wgpu, FogVolume, FOG_LIGHT_WGSL, FOG_WGSL, SCENE_DEPTH_FORMAT, TONE_MAPPING_WGSL};

use crate::path_tracer::SceneBindingSources;

pub(crate) fn resolve_source() -> String { [include_str!("shaders/resolve.wgsl"), TONE_MAPPING_WGSL].concat() }

/// Compute and resolve pipelines with their layouts.
pub(crate) struct Pipelines {
    trace_shader: wgpu::ShaderModule,
    trace_layout: wgpu::PipelineLayout,
    /// Built on first use.
    trace: HashMap<TraceKind, wgpu::ComputePipeline>,
    find_glows: Option<wgpu::ComputePipeline>,
    photons: Option<PhotonPipelines>,
    fade_light: Option<wgpu::ComputePipeline>,
    fog_layout: wgpu::PipelineLayout,
    light_fog: HashMap<TraceKind, FogPipelines>,
    scene_layout: wgpu::BindGroupLayout,
    texture_layout: wgpu::BindGroupLayout,
    resolve_layout: wgpu::BindGroupLayout,
    resolve_shader: wgpu::ShaderModule,
    resolve: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    material_sampler: wgpu::Sampler,
    empty: wgpu::TextureView,
    max_textures: u32,
}

/// What a path tracing pipeline does besides making a picture.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TraceKind {
    /// Writes the split signals.
    pub split: bool,
    /// Does what only a denoiser needs.
    pub denoising: bool,
    /// Looks up the light that photons brought.
    pub caustics: bool,
    /// Looks up and remembers bounced light.
    pub light_cache: bool,
}

pub(crate) struct PhotonPipelines {
    pub fade: wgpu::ComputePipeline,
    pub trace: wgpu::ComputePipeline,
}

/// In the order in which they run.
pub(crate) struct FogPipelines {
    pub walls: wgpu::ComputePipeline,
    pub light: wgpu::ComputePipeline,
    pub soft: wgpu::ComputePipeline,
}

pub(crate) struct SceneBindings {
    pub scene: wgpu::BindGroup,
    pub textures: wgpu::BindGroup,
    pub resolve: wgpu::BindGroup,
}

impl Pipelines {
    pub(crate) fn new(device: &wgpu::Device, max_textures: u32, fog: &FogVolume) -> Self {
        let scene_layout = scene_layout(device);
        let texture_layout = texture_layout(device, max_textures);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vetrace_raytracing path trace"),
            source: wgpu::ShaderSource::Wgsl(
                [
                    include_str!("shaders/path_trace.wgsl"),
                    include_str!("shaders/caustics.wgsl"),
                    include_str!("shaders/light_cache.wgsl"),
                    FOG_WGSL,
                    FOG_LIGHT_WGSL,
                    include_str!("shaders/fog_light.wgsl"),
                ]
                .concat()
                .into(),
            ),
        });
        let layout = |fog_layout| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("vetrace_raytracing path trace"),
                bind_group_layouts: &[Some(&scene_layout), Some(&texture_layout), Some(fog_layout)],
                immediate_size: 0,
            })
        };
        Self {
            trace_shader: shader,
            trace_layout: layout(fog.look_layout()),
            fog_layout: layout(fog.light_layout()),
            light_fog: HashMap::new(),
            trace: HashMap::new(),
            find_glows: None,
            photons: None,
            fade_light: None,
            scene_layout,
            texture_layout,
            resolve_layout: resolve_layout(device),
            resolve_shader: device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("vetrace_raytracing resolve"),
                source: wgpu::ShaderSource::Wgsl(resolve_source().into()),
            }),
            resolve: HashMap::new(),
            material_sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("vetrace_raytracing material sampler"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            empty: placeholder_texture(device),
            max_textures,
        }
    }

    /// Builds what a frame needs, before it borrows anything.
    pub(crate) fn build(&mut self, device: &wgpu::Device, kind: TraceKind, foggy: bool) {
        let shader = &self.trace_shader;
        let make = |layout: &wgpu::PipelineLayout, entry_point: &str, constants: &[(&str, f64)]| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("vetrace_raytracing path trace"),
                layout: Some(layout),
                module: shader,
                entry_point: Some(entry_point),
                compilation_options: wgpu::PipelineCompilationOptions { constants, ..Default::default() },
                cache: None,
            })
        };
        let trace_layout = &self.trace_layout;
        let pipeline = |entry_point: &str, constants: &[(&str, f64)]| make(trace_layout, entry_point, constants);
        let light = [("CAUSTICS", f64::from(u8::from(kind.caustics))), ("LIGHT_CACHE", f64::from(u8::from(kind.light_cache)))];
        if foggy {
            self.light_fog.entry(kind).or_insert_with(|| {
                let pipeline = |entry_point: &str| make(&self.fog_layout, entry_point, &light);
                FogPipelines { walls: pipeline("find_fog_walls"), light: pipeline("light_fog"), soft: pipeline("soften_fog") }
            });
        }
        self.trace.entry(kind).or_insert_with(|| {
            pipeline("trace_main", &[
                ("SPLIT_SIGNALS", f64::from(u8::from(kind.split))),
                ("DENOISING", f64::from(u8::from(kind.denoising))),
                light[0],
                light[1],
            ])
        });
        self.find_glows.get_or_insert_with(|| pipeline("find_glows", &[]));
        if kind.caustics {
            self.photons.get_or_insert_with(|| PhotonPipelines {
                fade: pipeline("fade_cells", &[]),
                trace: pipeline("trace_photons", &[]),
            });
        }
        if kind.light_cache { self.fade_light.get_or_insert_with(|| pipeline("fade_light", &[])); }
    }

    pub(crate) fn trace(&self, kind: TraceKind) -> Option<&wgpu::ComputePipeline> { self.trace.get(&kind) }
    pub(crate) fn find_glows(&self) -> Option<&wgpu::ComputePipeline> { self.find_glows.as_ref() }
    pub(crate) fn photons(&self) -> Option<&PhotonPipelines> { self.photons.as_ref() }
    pub(crate) fn light_fog(&self, kind: TraceKind) -> Option<&FogPipelines> { self.light_fog.get(&kind) }
    pub(crate) fn fade_light(&self) -> Option<&wgpu::ComputePipeline> { self.fade_light.as_ref() }

    pub(crate) fn bind_scene(&self, device: &wgpu::Device, sources: SceneBindingSources<'_>) -> SceneBindings {
        let [primary, secondary] = sources.environment;
        let mut entries: Vec<wgpu::BindGroupEntry<'_>> = [
            (0, sources.globals),
            (2, sources.instances),
            (3, sources.vertices),
            (4, sources.indices),
            (5, sources.lights),
            (6, sources.emitters),
            (7, sources.accumulation),
            (8, sources.depth),
            (12, sources.motion),
            (13, sources.gbuffer),
            (14, sources.signals),
            (15, sources.caustic_cells),
            (16, sources.beams),
            (17, sources.light_cells),
            (18, sources.guides),
            (19, sources.emitter_shares),
            (20, sources.prepared),
        ]
        .into_iter()
        .map(|(binding, buffer)| wgpu::BindGroupEntry { binding, resource: buffer.as_entire_binding() })
        .collect();
        entries.extend([
            wgpu::BindGroupEntry { binding: 1, resource: sources.tlas.as_binding() },
            wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(primary) },
            wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(secondary) },
            wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::Sampler(sources.environment_sampler) },
        ]);
        let scene = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vetrace_raytracing scene"),
            layout: &self.scene_layout,
            entries: &entries,
        });

        // Unused array slots still need something bound.
        let mut views: Vec<&wgpu::TextureView> = sources.textures.iter().collect();
        views.resize(self.max_textures as usize, &self.empty);
        let textures = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vetrace_raytracing material textures"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureViewArray(&views) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.material_sampler) },
            ],
        });
        let resolve = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vetrace_raytracing resolve"),
            layout: &self.resolve_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: sources.resolve.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: sources.accumulation.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: sources.depth.as_entire_binding() },
            ],
        });
        SceneBindings { scene, textures, resolve }
    }

    /// The resolve pipeline for a colour format, built on first use.
    pub(crate) fn resolve_for(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) -> &wgpu::RenderPipeline {
        self.resolve
            .entry(format)
            .or_insert_with(|| resolve_pipeline(device, &self.resolve_layout, &self.resolve_shader, format))
    }
}

fn buffer_entry(binding: u32, visibility: wgpu::ShaderStages, ty: wgpu::BufferBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

fn scene_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let stage = wgpu::ShaderStages::COMPUTE;
    let read = wgpu::BufferBindingType::Storage { read_only: true };
    let write = wgpu::BufferBindingType::Storage { read_only: false };
    let cube = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: stage,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::Cube,
            multisampled: false,
        },
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("vetrace_raytracing scene"),
        entries: &[
            buffer_entry(0, stage, wgpu::BufferBindingType::Uniform),
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: stage,
                ty: wgpu::BindingType::AccelerationStructure { vertex_return: false },
                count: None,
            },
            buffer_entry(2, stage, read),
            buffer_entry(3, stage, read),
            buffer_entry(4, stage, read),
            buffer_entry(5, stage, read),
            buffer_entry(6, stage, read),
            buffer_entry(7, stage, write),
            buffer_entry(8, stage, write),
            buffer_entry(12, stage, read),
            buffer_entry(13, stage, write),
            buffer_entry(14, stage, write),
            buffer_entry(15, stage, write),
            buffer_entry(16, stage, read),
            buffer_entry(17, stage, write),
            buffer_entry(18, stage, write),
            buffer_entry(19, stage, read),
            buffer_entry(20, stage, write),
            cube(9),
            cube(10),
            wgpu::BindGroupLayoutEntry {
                binding: 11,
                visibility: stage,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

fn texture_layout(device: &wgpu::Device, max_textures: u32) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("vetrace_raytracing material textures"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: NonZeroU32::new(max_textures),
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

fn resolve_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let stage = wgpu::ShaderStages::FRAGMENT;
    let read = wgpu::BufferBindingType::Storage { read_only: true };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("vetrace_raytracing resolve"),
        entries: &[
            buffer_entry(0, stage, wgpu::BufferBindingType::Uniform),
            buffer_entry(1, stage, read),
            buffer_entry(2, stage, read),
        ],
    })
}

fn resolve_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("vetrace_raytracing resolve"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("vetrace_raytracing resolve"),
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
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn placeholder_texture(device: &wgpu::Device) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("vetrace_raytracing empty texture slot"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}
