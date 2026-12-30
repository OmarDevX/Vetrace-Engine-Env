use super::*;

pub(super) fn custom_post_process_uniform_for_pass(
    pass: &CustomPostProcessPass,
    frame: &RenderFrame,
    pass_index: usize,
    width: u32,
    height: u32,
    previous_view_proj: Mat4,
    history_valid: bool,
    surface_valid: bool,
) -> CustomPostProcessUniform {
    let mut params = [[0.0_f32; 4]; 8];
    for (index, value) in pass.params.iter().take(32).enumerate() {
        params[index / 4][index % 4] = *value;
    }
    let input_mode = match pass.input {
        PostProcessInput::SceneColor => 0.0,
        PostProcessInput::SceneColorDepth => 1.0,
        PostProcessInput::SceneColorDepthSurface => 2.0,
    };
    let camera = camera_uniform_for(&frame.camera, width, height);
    CustomPostProcessUniform {
        params,
        screen_time: [width.max(1) as f32, height.max(1) as f32, frame.settings.time_seconds, pass_index as f32],
        info: [pass.params.len().min(32) as f32, input_mode, if history_valid { 1.0 } else { 0.0 }, if surface_valid { 1.0 } else { 0.0 }],
        view_proj: camera.view_proj,
        inverse_view_proj: camera.inverse_view_proj,
        camera_position: camera.camera_position,
        camera_forward: camera.camera_forward,
        previous_view_proj: previous_view_proj.to_cols_array_2d(),
    }
}

pub(super) fn create_custom_post_process_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("vetrace custom post-process layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            // Surface buffer (normal, roughness, metallic) for screen-space
            // effects; a black stand-in when it was not drawn (info.w = 0).
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    })
}

pub(super) fn create_custom_post_process_pipeline(
    device: &wgpu::Device,
    bind_group_layout: &wgpu::BindGroupLayout,
    wgsl: &str,
    fragment_entry: &str,
    label: &str,
    target_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(Cow::Owned(wgsl.to_string())),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(&format!("{label} layout")),
        bind_group_layouts: &[Some(bind_group_layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(fragment_entry),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// One size of a texture, to draw into it or to read it alone.
pub(super) fn mip_view(texture: &wgpu::Texture, level: u32) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor { base_mip_level: level, mip_level_count: Some(1), ..Default::default() })
}

pub(super) fn stable_hash(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

pub(super) const TONE_MAP_PASS_WGSL: &str =
    concat!(include_str!("../post_process.wgsl"), include_str!("../tone_mapping.wgsl"), include_str!("../tone_map_pass.wgsl"));
pub(super) const FXAA_WGSL: &str = concat!(include_str!("../post_process.wgsl"), include_str!("../fxaa.wgsl"));

/// For passes whose shader can't be found: leaves the picture as it is.
pub(super) const DEFAULT_CUSTOM_POST_PROCESS_WGSL: &str = concat!(
    include_str!("../post_process.wgsl"),
    "@fragment fn fs_main(input: VsOut) -> @location(0) vec4<f32> { return textureSample(scene_color, scene_sampler, input.uv); }",
);
