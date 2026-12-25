use super::*;

// Split-out implementation details for `wgpu_window.rs`.

pub(super) fn create_vertex_module(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("vetrace object vertex shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(OBJECT_VERTEX_WGSL)),
    })
}


pub(super) fn create_textured_vertex_module(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("vetrace textured object vertex shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(TEXTURED_OBJECT_VERTEX_WGSL)),
    })
}

pub(super) fn create_legacy_vertex_module(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("vetrace legacy object vertex shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(LEGACY_OBJECT_VERTEX_WGSL)),
    })
}

pub(super) fn create_object_pipeline(
    device: &wgpu::Device,
    surface: GpuSurfaceConfig,
    material_layout: &wgpu::BindGroupLayout,
    camera_layout: &wgpu::BindGroupLayout,
    environment_layout: &wgpu::BindGroupLayout,
    fragment_wgsl: &str,
    label: &str,
    depth_write: bool,
    depth_compare: wgpu::CompareFunction,
    cull_mode: Option<wgpu::Face>,
) -> wgpu::RenderPipeline {
    let vertex = create_vertex_module(device);
    let fragment = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(&format!("{label} fragment")),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(fragment_wgsl)),
    });
    create_object_pipeline_from_modules(device, surface, material_layout, camera_layout, environment_layout, &vertex, &fragment, label, depth_write, depth_compare, cull_mode)
}

pub(super) fn create_object_pipeline_from_modules(
    device: &wgpu::Device,
    surface: GpuSurfaceConfig,
    material_layout: &wgpu::BindGroupLayout,
    camera_layout: &wgpu::BindGroupLayout,
    environment_layout: &wgpu::BindGroupLayout,
    vertex: &wgpu::ShaderModule,
    fragment: &wgpu::ShaderModule,
    label: &str,
    depth_write: bool,
    depth_compare: wgpu::CompareFunction,
    cull_mode: Option<wgpu::Face>,
) -> wgpu::RenderPipeline {
    ObjectPipeline {
        bind_group_layouts: &[Some(material_layout), Some(camera_layout), Some(environment_layout)],
        vertex,
        fragment,
        entry_point: "fs_main",
        vertices: GpuVertex::layout(),
        topology: wgpu::PrimitiveTopology::TriangleList,
        label,
        depth_write,
        depth_compare,
        cull_mode,
        blend: wgpu::BlendState::ALPHA_BLENDING,
    }
    .create(device, surface)
}

/// What sets the pipelines that draw scene objects apart.
struct ObjectPipeline<'a> {
    bind_group_layouts: &'a [Option<&'a wgpu::BindGroupLayout>],
    vertex: &'a wgpu::ShaderModule,
    fragment: &'a wgpu::ShaderModule,
    entry_point: &'a str,
    vertices: wgpu::VertexBufferLayout<'a>,
    topology: wgpu::PrimitiveTopology,
    label: &'a str,
    depth_write: bool,
    depth_compare: wgpu::CompareFunction,
    cull_mode: Option<wgpu::Face>,
    blend: wgpu::BlendState,
}

impl ObjectPipeline<'_> {
    fn create(self, device: &wgpu::Device, surface: GpuSurfaceConfig) -> wgpu::RenderPipeline {
        let Self { bind_group_layouts, vertex, fragment, entry_point, vertices, topology, label, depth_write, depth_compare, cull_mode, blend } = self;
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(&format!("{label} layout")),
            bind_group_layouts,
            immediate_size: 0,
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: vertex,
                entry_point: Some("vs_main"),
                buffers: &[Some(vertices)],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(depth_write),
                depth_compare: Some(depth_compare),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: fragment,
                entry_point: Some(entry_point),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface.format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

/// Pipelines that only read the scene's depth, which their shader samples too:
/// for surfaces that fade out before they cut into geometry, and for additive
/// ones.
pub(crate) struct SoftPipelines {
    pub(super) depth_layout: wgpu::BindGroupLayout,
    pub(super) soft: wgpu::RenderPipeline,
    pub(super) additive: wgpu::RenderPipeline,
    pub(super) additive_double_sided: wgpu::RenderPipeline,
    pub(super) sprites: wgpu::RenderPipeline,
    pub(super) additive_sprites: wgpu::RenderPipeline,
}

impl SoftPipelines {
    pub(super) fn new(
        device: &wgpu::Device,
        surface: GpuSurfaceConfig,
        material_layout: &wgpu::BindGroupLayout,
        camera_layout: &wgpu::BindGroupLayout,
        environment_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let depth_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vetrace scene depth layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let vertex = create_vertex_module(device);
        let sprite_vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vetrace particle sprite vertex shader"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(PARTICLE_SPRITE_VERTEX_WGSL)),
        });
        let fragment = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vetrace soft object fragment"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(DEFAULT_FRAGMENT_WGSL)),
        });
        let additive = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            // The image stays as opaque as it was.
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let pipeline = |label, cull_mode, blend, sprites: bool| {
            let (vertex, vertices, topology) = match sprites {
                true => (&sprite_vertex, GpuSprite::layout(), wgpu::PrimitiveTopology::TriangleStrip),
                false => (&vertex, GpuVertex::layout(), wgpu::PrimitiveTopology::TriangleList),
            };
            ObjectPipeline {
                bind_group_layouts: &[Some(material_layout), Some(camera_layout), Some(environment_layout), Some(&depth_layout)],
                vertex,
                fragment: &fragment,
                entry_point: "fs_soft",
                vertices,
                topology,
                label,
                depth_write: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                cull_mode,
                blend,
            }
            .create(device, surface)
        };
        Self {
            soft: pipeline("vetrace soft object pipeline", None, wgpu::BlendState::ALPHA_BLENDING, false),
            additive: pipeline("vetrace additive object pipeline", Some(wgpu::Face::Back), additive, false),
            additive_double_sided: pipeline("vetrace additive double-sided object pipeline", None, additive, false),
            sprites: pipeline("vetrace particle sprite pipeline", None, wgpu::BlendState::ALPHA_BLENDING, true),
            additive_sprites: pipeline("vetrace additive particle sprite pipeline", None, additive, true),
            depth_layout,
        }
    }
}
