use super::*;

// Per-pixel material buffer (world normal, roughness, metallic) for
// screen-space effects. The forward renderer keeps a single colour target, so
// visible opaque surfaces are drawn a second time into this buffer, depth
// tested against the finished scene depth. It is only allocated and drawn
// while a pass that reads it (screen-space reflections) is enabled.

pub(super) const SURFACE_BUFFER_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub(super) const SURFACE_BUFFER_WGSL: &str = concat!(
    include_str!("default_material_bindings.wgsl"),
    include_str!("surface_buffer.wgsl"),
);

pub(in crate::wgpu_window) struct SurfaceBufferPipelines {
    pub(super) single_sided: wgpu::RenderPipeline,
    pub(super) double_sided: wgpu::RenderPipeline,
    pub(super) matte: wgpu::RenderPipeline,
}

pub(super) fn create_surface_buffer_pipelines(
    device: &wgpu::Device,
    material_layout: &wgpu::BindGroupLayout,
    camera_layout: &wgpu::BindGroupLayout,
) -> SurfaceBufferPipelines {
    let vertex = create_vertex_module(device);
    let fragment = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("vetrace surface buffer fragment"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SURFACE_BUFFER_WGSL)),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("vetrace surface buffer layout"),
        bind_group_layouts: &[Some(material_layout), Some(camera_layout)],
        immediate_size: 0,
    });
    let build = |label: &str, entry_point: &str, cull_mode: Option<wgpu::Face>| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &vertex,
                entry_point: Some("vs_main"),
                buffers: &[Some(GpuVertex::layout())],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode,
                ..Default::default()
            },
            // Same vertex transform as the scene pass, so the visible surface
            // passes LessEqual against the depth it wrote.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &fragment,
                entry_point: Some(entry_point),
                targets: &[Some(wgpu::ColorTargetState {
                    format: SURFACE_BUFFER_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    SurfaceBufferPipelines {
        single_sided: build("vetrace surface buffer pipeline", "fs_main", Some(wgpu::Face::Back)),
        double_sided: build("vetrace double-sided surface buffer pipeline", "fs_main", None),
        matte: build("vetrace custom-material surface buffer pipeline", "fs_matte", None),
    }
}

impl WgpuRenderer {
    pub(super) fn ensure_surface_buffer_size(&mut self, width: u32, height: u32) {
        let recreate = self
            .post_process
            .surface_buffer
            .as_ref()
            .map_or(true, |target| target.width != width.max(1) || target.height != height.max(1));
        if recreate {
            self.post_process.surface_buffer = Some(GpuTextureResource::new_render_target(
                &self.core.device,
                "vetrace surface buffer",
                width,
                height,
                SURFACE_BUFFER_FORMAT,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            ));
        }
    }

    pub(super) fn release_surface_buffer_if_unused(&mut self) {
        self.post_process.surface_buffer = None;
        self.post_process.surface_buffer_valid = false;
    }

    /// Redraw the frame's opaque draws into the surface buffer. Transparent
    /// and overlay draws are skipped: screen-space effects treat the opaque
    /// surface behind them as the one to reflect from.
    pub(super) fn render_surface_buffer(&mut self, encoder: &mut wgpu::CommandEncoder, opaque_draws: &[PreparedDraw]) {
        self.post_process.surface_buffer_valid = false;
        let Some(target) = self.post_process.surface_buffer.as_ref() else {
            return;
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vetrace surface buffer pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.0, g: 0.0, b: 1.0, a: 0.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.core.depth.view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let pipelines = &self.pipelines.surface_buffer_pipelines;
            for draw in opaque_draws {
                let pipeline = match &draw.pipeline {
                    PipelineKind::Default => &pipelines.single_sided,
                    PipelineKind::DefaultDoubleSided => &pipelines.double_sided,
                    PipelineKind::Custom { .. } => &pipelines.matte,
                    _ => continue,
                };
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, draw.material_bind_group.as_ref(), &[]);
                pass.set_bind_group(1, &self.scene.camera_bind_group, &[]);
                pass.set_vertex_buffer(0, draw.vertex_buffer.slice(..));
                if let Some(index_buffer) = &draw.index_buffer {
                    pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..draw.index_count, 0, 0..1);
                } else {
                    pass.draw(0..draw.vertex_count, 0..1);
                }
            }
        }
        self.post_process.surface_buffer_valid = true;
    }

    /// The surface buffer view for post-process bind groups, or a stand-in
    /// when it was not drawn this frame (`info.w` tells shaders which).
    pub(super) fn surface_buffer_view(&self) -> &wgpu::TextureView {
        self.post_process
            .surface_buffer
            .as_ref()
            .filter(|_| self.post_process.surface_buffer_valid)
            .map(|target| &target.view)
            .unwrap_or(&self.scene.black_linear_texture.view)
    }
}
