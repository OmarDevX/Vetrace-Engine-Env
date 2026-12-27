use super::*;

// Split-out implementation details for `wgpu_window.rs`.

pub(super) fn create_shadow_pipeline(
    device: &wgpu::Device,
    shadow_material_layout: &wgpu::BindGroupLayout,
    camera_layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("vetrace directional shadow shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SHADOW_WGSL)),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("vetrace directional shadow pipeline layout"),
        bind_group_layouts: &[Some(shadow_material_layout), Some(camera_layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("vetrace directional shadow pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[Some(GpuVertex::layout())],
            compilation_options: Default::default(),
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: SHADOW_DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: wgpu::DepthBiasState {
                constant: 1,
                slope_scale: 1.0,
                clamp: 0.0,
            },
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[],
            compilation_options: Default::default(),
        }),
        multiview_mask: None,
        cache: None,
    })
}

pub(super) fn create_overlay_pipeline(device: &wgpu::Device, surface: GpuSurfaceConfig) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("vetrace overlay shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(OVERLAY_WGSL)),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("vetrace overlay pipeline layout"),
        bind_group_layouts: &[],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("vetrace overlay pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[Some(OverlayVertex::layout())],
            compilation_options: Default::default(),
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: surface.format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        multiview_mask: None,
        cache: None,
    })
}

pub(super) fn is_transparent_pipeline(pipeline: &PipelineKind) -> bool {
    matches!(
        pipeline,
        PipelineKind::Transparent
            | PipelineKind::TransparentDoubleSided
            | PipelineKind::Soft
            | PipelineKind::Additive
            | PipelineKind::AdditiveDoubleSided
            | PipelineKind::Sprites
            | PipelineKind::AdditiveSprites
            | PipelineKind::Custom { bucket: CustomShaderRenderBucket::Transparent, .. }
            | PipelineKind::Custom { bucket: CustomShaderRenderBucket::Overlay, .. }
    )
}

/// Whether the pipeline samples the scene's depth, and so cannot write it.
pub(super) fn reads_scene_depth(pipeline: &PipelineKind) -> bool {
    matches!(
        pipeline,
        PipelineKind::Soft
            | PipelineKind::Additive
            | PipelineKind::AdditiveDoubleSided
            | PipelineKind::Sprites
            | PipelineKind::AdditiveSprites
    )
}

pub(super) fn is_overlay_pipeline(pipeline: &PipelineKind) -> bool {
    matches!(pipeline, PipelineKind::Custom { bucket: CustomShaderRenderBucket::Overlay, .. })
}

/// The pipeline for an object without a custom shader.
pub(super) fn object_pipeline_kind(object: &RenderObject) -> PipelineKind {
    let material = &object.material;
    if material.alpha_mode == AlphaMode::Additive {
        return if material.double_sided { PipelineKind::AdditiveDoubleSided } else { PipelineKind::Additive };
    }
    if material.alpha_mode == AlphaMode::Blend && object.particle_batch.as_ref().is_some_and(|batch| batch.soft_edges > 0.0) {
        return PipelineKind::Soft;
    }
    let transparent = material.alpha_mode == AlphaMode::Blend
        || (material.alpha_mode == AlphaMode::Opaque && (material.alpha < 0.999 || material.is_glass));
    match (transparent, material.double_sided) {
        (true, true) => PipelineKind::TransparentDoubleSided,
        (true, false) => PipelineKind::Transparent,
        (false, true) => PipelineKind::DefaultDoubleSided,
        (false, false) => PipelineKind::Default,
    }
}

pub(super) fn alpha_mode_code(alpha_mode: AlphaMode) -> f32 {
    match alpha_mode {
        AlphaMode::Opaque => 0.0,
        AlphaMode::Mask => 1.0,
        AlphaMode::Blend | AlphaMode::Additive => 2.0,
    }
}
