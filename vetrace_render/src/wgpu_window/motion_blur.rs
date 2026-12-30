use super::*;

pub(super) const MOTION_BLUR_WGSL: &str = concat!(include_str!("post_process.wgsl"), include_str!("motion_blur.wgsl"));

/// Draws how far each point of an object went on screen since the previous frame, and how
/// far away it is.
pub(super) const OBJECT_MOTION_WGSL: &str = r#"
struct Camera { view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;

struct VsIn {
    @location(0) position: vec3<f32>,
    @location(1) model_x: vec4<f32>,
    @location(2) model_y: vec4<f32>,
    @location(3) model_z: vec4<f32>,
    @location(4) model_w: vec4<f32>,
    // From the object to where it was on screen.
    @location(5) before_x: vec4<f32>,
    @location(6) before_y: vec4<f32>,
    @location(7) before_z: vec4<f32>,
    @location(8) before_w: vec4<f32>,
};

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) now: vec4<f32>,
    @location(1) before: vec4<f32>,
};

@vertex
fn vs_main(input: VsIn) -> VsOut {
    let local = vec4<f32>(input.position, 1.0);
    var out: VsOut;
    out.now = camera.view_proj * (mat4x4<f32>(input.model_x, input.model_y, input.model_z, input.model_w) * local);
    out.before = mat4x4<f32>(input.before_x, input.before_y, input.before_z, input.before_w) * local;
    out.position = out.now;
    return out;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let way = input.now.xy / input.now.w - input.before.xy / max(input.before.w, 0.0001);
    return vec4<f32>(way, input.now.w, 1.0);
}
"#;

/// Where the camera was in the previous frame.
pub(crate) struct PreviousView {
    view_proj: Mat4,
    camera: Camera,
    time_seconds: f32,
}

impl PreviousView {
    /// Seconds since then, or 0 after a cut to somewhere else.
    fn seconds_until(&self, frame: &RenderFrame) -> f32 {
        let forward = |camera: &Camera| (camera.target - camera.position).normalize_or_zero();
        let cut = self.camera.position.distance(frame.camera.position) > 2.0 || forward(&self.camera).dot(forward(&frame.camera)) < 0.7;
        if cut { 0.0 } else { frame.settings.time_seconds - self.time_seconds }
    }
}

/// See `motion_blur.wgsl`.
pub(crate) struct MotionBlurTargets {
    size: (u32, u32),
    objects: GpuTextureResource,
    motion: wgpu::TextureView,
    tiles: [wgpu::TextureView; 2],
    object_pipeline: wgpu::RenderPipeline,
    pipelines: [wgpu::RenderPipeline; 3],
    /// Where every object was in the previous frame.
    places: HashMap<u64, Mat4>,
}

/// An object that is elsewhere than in the previous frame.
pub(super) struct MovedDraw {
    buffers: PreparedGeometryBuffers,
    /// Its model matrix, and the one that took it to the screen in the previous frame.
    matrices: [[f32; 16]; 2],
}

impl MotionBlurTargets {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, camera_layout: &wgpu::BindGroupLayout, size: (u32, u32)) -> Self {
        // `tile_width` in the shader.
        let tile = (size.1 as f32 * 0.025).ceil().max(1.0) as u32;
        let picture = |width: u32, height: u32| {
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            GpuTextureResource::new_render_target(device, "vetrace motion blur", width, height, LIGHT_FORMAT, usage)
        };
        let tiles = || picture(size.0.div_ceil(tile), size.1.div_ceil(tile)).view;
        Self {
            size,
            objects: picture(size.0, size.1),
            motion: picture(size.0, size.1).view,
            tiles: [tiles(), tiles()],
            object_pipeline: object_motion_pipeline(device, camera_layout),
            pipelines: ["fs_motion", "fs_tiles", "fs_spread"].map(|entry| {
                create_custom_post_process_pipeline(device, layout, MOTION_BLUR_WGSL, entry, "vetrace motion blur pipeline", LIGHT_FORMAT)
            }),
            places: HashMap::new(),
        }
    }
}

fn object_motion_pipeline(device: &wgpu::Device, camera_layout: &wgpu::BindGroupLayout) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("vetrace object motion"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(OBJECT_MOTION_WGSL)),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("vetrace object motion layout"),
        bind_group_layouts: &[Some(camera_layout)],
        immediate_size: 0,
    });
    let row = |i: u32| wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16 * u64::from(i), shader_location: 1 + i };
    let position = GpuVertex::layout().attributes[0];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("vetrace object motion pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            buffers: &[
                Some(wgpu::VertexBufferLayout { attributes: &[position], ..GpuVertex::layout() }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<[[f32; 16]; 2]>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &std::array::from_fn::<_, 8, _>(|i| row(i as u32)),
                }),
            ],
            compilation_options: Default::default(),
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            // Ray tracing's depth is not exactly that of the same triangles drawn here.
            bias: wgpu::DepthBiasState { constant: -32, slope_scale: -2.0, clamp: 0.0 },
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            targets: &[Some(LIGHT_FORMAT.into())],
            compilation_options: Default::default(),
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl WgpuRenderer {
    pub(super) fn ensure_motion_blur_targets(&mut self, needed: bool) {
        let size = (self.core.config.width, self.core.config.height);
        let targets = &mut self.post_process.motion_blur;
        if !needed {
            *targets = None;
        } else if targets.as_ref().is_none_or(|targets| targets.size != size) {
            let layout = &self.post_process.custom_post_process_layout;
            *targets = Some(MotionBlurTargets::new(&self.core.device, layout, &self.scene.camera_layout, size));
        }
    }

    pub(super) fn remember_view(&mut self, frame: &RenderFrame) {
        self.post_process.previous_view = Some(PreviousView {
            view_proj: camera_matrix_for_surface(frame, self.core.config.width, self.core.config.height),
            camera: frame.camera.clone(),
            time_seconds: frame.settings.time_seconds,
        });
    }

    pub(super) fn previous_view_proj(&self) -> Mat4 {
        self.post_process.previous_view.as_ref().map_or(Mat4::IDENTITY, |view| view.view_proj)
    }

    /// Seconds that this frame's motion took, or 0 if there is nothing to compare it with.
    pub(super) fn seconds_since_previous_view(&self, frame: &RenderFrame) -> f32 {
        self.post_process.previous_view.as_ref().map_or(0.0, |view| view.seconds_until(frame))
    }

    /// Finds what has moved by itself since the previous frame, if motion is blurred.
    /// Characters count as a whole, without what their arms and legs do.
    pub(super) fn moved_draws(&mut self, pending: &[PendingDraw<'_>], scene_frame: u64) -> Vec<MovedDraw> {
        let previous_view_proj = self.previous_view_proj();
        let Some(targets) = self.post_process.motion_blur.as_mut() else { return Vec::new(); };
        let before = std::mem::take(&mut targets.places);
        let solid = |draw: &&PendingDraw<'_>| draw.sprites.is_none() && draw.object.particle_batch.is_none()
            && !is_transparent_pipeline(&draw.pipeline) && !is_overlay_pipeline(&draw.pipeline);
        let mut moved = Vec::new();
        for draw in pending.iter().filter(solid) {
            let place = object_model_matrix(draw.object);
            targets.places.insert(draw.object.cache_id(), place);
            if let Some(before) = before.get(&draw.object.cache_id()).filter(|before| **before != place) {
                moved.push((draw, [place, previous_view_proj * *before].map(|matrix| matrix.to_cols_array())));
            }
        }
        moved
            .into_iter()
            .map(|(draw, matrices)| MovedDraw {
                buffers: self.geometry_buffers_for(draw.geometry_key, draw.geometry_signature, &draw.geometry, scene_frame),
                matrices,
            })
            .collect()
    }

    pub(super) fn draw_object_motion(&self, encoder: &mut wgpu::CommandEncoder, moved: &[MovedDraw]) {
        let Some(targets) = self.post_process.motion_blur.as_ref() else { return; };
        let matrices: Vec<_> = moved.iter().map(|draw| draw.matrices).collect();
        let instances = (!moved.is_empty()).then(|| self.core.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vetrace object motion matrices"),
            contents: bytemuck::cast_slice(&matrices),
            usage: wgpu::BufferUsages::VERTEX,
        }));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("vetrace object motion pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.objects.view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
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
        let Some(instances) = &instances else { return; };
        pass.set_pipeline(&targets.object_pipeline);
        pass.set_bind_group(0, &self.scene.camera_bind_group, &[]);
        pass.set_vertex_buffer(1, instances.slice(..));
        for (index, draw) in (0..).zip(moved) {
            pass.set_vertex_buffer(0, draw.buffers.vertex_buffer.slice(..));
            if let Some(index_buffer) = &draw.buffers.index_buffer {
                pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..draw.buffers.index_count, 0, index..index + 1);
            } else {
                pass.draw(0..draw.buffers.vertex_count, index..index + 1);
            }
        }
    }

    /// Where every pixel goes while the shutter is open, and the longest way around each
    /// place, for the pass that makes the streaks.
    pub(super) fn find_motion(&self, encoder: &mut wgpu::CommandEncoder, uniform: &wgpu::Buffer) -> Option<[&wgpu::TextureView; 2]> {
        let MotionBlurTargets { objects, motion, tiles, pipelines, .. } = self.post_process.motion_blur.as_ref()?;
        let nothing = &self.scene.black_linear_texture.view;
        let [find, make_tiles, spread] = pipelines;
        for (pipeline, input, other, output) in [
            (find, nothing, &objects.view, motion),
            (make_tiles, motion, nothing, &tiles[0]),
            (spread, &tiles[0], nothing, &tiles[1]),
        ] {
            let bind_group = self.create_post_process_bind_group("vetrace motion blur", input, other, None, uniform);
            self.encode_post_process_pass(encoder, "vetrace motion blur", pipeline, &bind_group, output);
        }
        Some([motion, &tiles[1]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_to_another_place_is_not_motion() {
        let engine = Engine::new();
        let mut frame = crate::build_render_frame(&engine);
        let view = PreviousView { view_proj: Mat4::IDENTITY, camera: frame.camera.clone(), time_seconds: 0.0 };
        frame.settings.time_seconds = 0.02;
        frame.camera.position.x += 0.3;
        assert_eq!(view.seconds_until(&frame), 0.02);
        frame.camera.position.x += 5.0;
        assert_eq!(view.seconds_until(&frame), 0.0);
        frame.camera = Camera { target: view.camera.position * 2.0, ..view.camera.clone() };
        assert_eq!(view.seconds_until(&frame), 0.0, "looks the other way");
    }
}
