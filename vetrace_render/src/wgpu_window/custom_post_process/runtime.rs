use super::*;
use crate::components::PostProcessing;

// Split-out implementation details for `wgpu_window.rs`.

/// A picture between two full-screen passes.
#[derive(Clone, Copy)]
enum Picture {
    /// Before tone mapping.
    Light(usize),
    /// After it.
    Screen(usize),
}

fn engine_pass(pass_id: &str, wgsl: &str, params: Vec<f32>) -> CustomPostProcessPass {
    CustomPostProcessPass { pass_id: pass_id.to_string(), wgsl_source: Some(wgsl.to_string()), params, ..CustomPostProcessPass::default() }
}

fn tone_mapping_pass(post: &PostProcessing) -> CustomPostProcessPass {
    let white = post.white_balance();
    engine_pass("vetrace_tone_mapping", TONE_MAP_PASS_WGSL, vec![
        post.tone_mapper.shader_value(),
        post.gamma,
        post.saturation.clamp(0.0, 2.0),
        post.contrast.clamp(0.5, 2.0),
        white.x,
        white.y,
        white.z,
    ])
}

fn fxaa_pass() -> CustomPostProcessPass {
    engine_pass("vetrace_fxaa", FXAA_WGSL, Vec::new())
}

impl WgpuRenderer {
    fn fxaa_enabled_for_frame(frame: &RenderFrame) -> bool {
        frame.settings.anti_aliasing_mode == AntiAliasingMode::Fxaa
    }

    pub(super) fn ssr_enabled_for_frame(frame: &RenderFrame) -> bool {
        frame.effects.iter().any(|pass| pass.pass_id == crate::resources::SCREEN_SPACE_REFLECTIONS_PASS_ID)
    }

    /// Any pass that reads the surface buffer (normals, roughness).
    pub(super) fn surface_buffer_needed_for_frame(frame: &RenderFrame) -> bool {
        frame.effects.iter().chain(&frame.custom_post_process_passes).any(|pass| pass.input.needs_surface_buffer())
    }

    /// Makes the pictures that this frame's passes need, and lets go of the others.
    pub(super) fn ensure_pictures(&mut self, frame: &RenderFrame, effects: &[&CustomPostProcessPass]) {
        let after_tone_mapping = frame.custom_post_process_passes.len() + usize::from(Self::fxaa_enabled_for_frame(frame));
        let (width, height) = (self.core.config.width.max(1), self.core.config.height.max(1));
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC;
        let device = &self.core.device;
        let ensure = |picture: &mut Option<GpuTextureResource>, needed: bool, label: &str, format| {
            if !needed {
                *picture = None;
            } else if picture.as_ref().is_none_or(|picture| (picture.width, picture.height) != (width, height)) {
                *picture = Some(GpuTextureResource::new_render_target(device, label, width, height, format, usage));
            }
        };
        let [scene, other] = &mut self.post_process.light_pictures;
        ensure(scene, true, "vetrace light picture", LIGHT_FORMAT);
        ensure(other, !effects.is_empty(), "vetrace second light picture", LIGHT_FORMAT);
        let [first, second] = &mut self.post_process.screen_pictures;
        ensure(first, after_tone_mapping > 0, "vetrace screen picture", self.core.surface_view_format);
        ensure(second, after_tone_mapping > 1, "vetrace second screen picture", self.core.surface_view_format);
        let has = |id: &str| effects.iter().any(|pass| pass.pass_id == id);
        self.ensure_depth_of_field_targets(has(crate::resources::DEPTH_OF_FIELD_PASS_ID));
        self.ensure_motion_blur_targets(has(crate::resources::MOTION_BLUR_PASS_ID));
        self.ensure_bloom_targets(has(crate::resources::BLOOM_PASS_ID));
    }

    pub(super) fn ensure_ssr_history_size(&mut self, width: u32, height: u32) {
        let recreate = self.post_process.ssr_history.as_ref().is_none_or(|target| {
            target.width != width.max(1) || target.height != height.max(1)
        });
        if recreate {
            self.post_process.ssr_history = Some(GpuTextureResource::new_render_target(
                &self.core.device,
                "vetrace SSR temporal history",
                width,
                height,
                LIGHT_FORMAT,
                wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            ));
            self.post_process.ssr_history_valid = false;
        }
    }

    pub(super) fn release_ssr_history_if_unused(&mut self) {
        self.post_process.ssr_history = None;
        self.post_process.ssr_history_valid = false;
    }

    fn picture(&self, picture: Picture) -> Option<&GpuTextureResource> {
        match picture {
            Picture::Light(index) => self.post_process.light_pictures[index].as_ref(),
            Picture::Screen(index) => self.post_process.screen_pictures[index].as_ref(),
        }
    }

    /// Turns the scene's light into what the window shows: the engine's effects, tone
    /// mapping, the game's own passes, and FXAA.
    pub(super) fn run_post_process_chain(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &RenderFrame,
        effects: &[&CustomPostProcessPass],
        assets: Option<&RenderAssets>,
        window: &wgpu::TextureView,
    ) {
        let (tone_mapping, fxaa) = (tone_mapping_pass(&frame.post_processing), fxaa_pass());
        let passes: Vec<&CustomPostProcessPass> = effects
            .iter()
            .copied()
            .chain([&tone_mapping])
            .chain(&frame.custom_post_process_passes)
            .chain(Self::fxaa_enabled_for_frame(frame).then_some(&fxaa))
            .collect();
        self.ensure_custom_post_process_uniform_buffers(passes.len());
        let history_valid_at_frame_start = self.post_process.ssr_history_valid;
        let mut input = Picture::Light(0);
        for (pass_index, pass) in passes.iter().enumerate() {
            let output = match input {
                Picture::Light(index) if pass_index < effects.len() => Picture::Light(1 - index),
                Picture::Light(_) => Picture::Screen(0),
                Picture::Screen(index) => Picture::Screen(1 - index),
            };
            let format = if matches!(output, Picture::Light(_)) { LIGHT_FORMAT } else { self.core.surface_view_format };
            let pipeline_key = self.ensure_custom_post_process_pipeline(pass, assets, format);
            let pipeline = &self.post_process.custom_post_process_pipelines[&pipeline_key];

            let mut uniform = custom_post_process_uniform_for_pass(
                pass,
                frame,
                pass_index,
                self.core.config.width,
                self.core.config.height,
                self.previous_view_proj(),
                history_valid_at_frame_start,
                self.post_process.surface_buffer_valid,
            );
            let blurs_motion = pass.pass_id == crate::resources::MOTION_BLUR_PASS_ID;
            if blurs_motion { uniform.params[0][3] = self.seconds_since_previous_view(frame); }
            let uniform_buffer = &self.post_process.custom_post_process_uniform_buffers[pass_index];
            self.core.queue.write_buffer(uniform_buffer, 0, bytemuck::bytes_of(&uniform));

            let Some(input_picture) = self.picture(input) else { return; };
            let target = if pass_index + 1 == passes.len() { Some(window) } else { self.picture(output).map(|picture| &picture.view) };
            let Some(target) = target else { return; };
            let light = &input_picture.view;
            let (mut history, mut surface) = (None, None);
            match pass.pass_id.as_str() {
                crate::resources::SCREEN_SPACE_REFLECTIONS_PASS_ID if history_valid_at_frame_start => {
                    history = self.post_process.ssr_history.as_ref().map(|history| &history.view);
                }
                crate::resources::DEPTH_OF_FIELD_PASS_ID => {
                    let Some([behind, in_front]) = self.blur_out_of_focus(encoder, light, uniform_buffer) else { return; };
                    (history, surface) = (Some(behind), Some(in_front));
                }
                _ if blurs_motion => {
                    let Some([motion, longest]) = self.find_motion(encoder, uniform_buffer) else { return; };
                    (history, surface) = (Some(motion), Some(longest));
                }
                crate::resources::BLOOM_PASS_ID => history = self.spread_glow(encoder, light, uniform_buffer),
                _ => {}
            }
            let bind_group = self.create_post_process_bind_group(
                &format!("vetrace post-process bind group: {}", pass.pass_id),
                light,
                history.unwrap_or(&self.scene.black_linear_texture.view),
                surface,
                uniform_buffer,
            );
            self.encode_post_process_pass(encoder, &format!("vetrace post-process pass: {}", pass.pass_id), pipeline, &bind_group, target);

            if pass_index < frame.effects.len() && pass.pass_id == crate::resources::SCREEN_SPACE_REFLECTIONS_PASS_ID {
                if let (Some(source), Some(history)) = (self.picture(output), self.post_process.ssr_history.as_ref()) {
                    encoder.copy_texture_to_texture(source._texture.as_image_copy(), history._texture.as_image_copy(), source._texture.size());
                    self.post_process.ssr_history_valid = true;
                }
            }
            input = output;
        }
        self.remember_view(frame);
    }

    pub(super) fn ensure_custom_post_process_uniform_buffers(&mut self, count: usize) {
        while self.post_process.custom_post_process_uniform_buffers.len() < count {
            let index = self.post_process.custom_post_process_uniform_buffers.len();
            self.post_process.custom_post_process_uniform_buffers.push(self.core.device.create_buffer(
                &wgpu::BufferDescriptor {
                    label: Some(&format!("vetrace custom post-process uniform slot {index}")),
                    size: std::mem::size_of::<CustomPostProcessUniform>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                },
            ));
        }
    }

    pub(super) fn create_post_process_bind_group(
        &self,
        label: &str,
        input_view: &wgpu::TextureView,
        history_view: &wgpu::TextureView,
        surface_view: Option<&wgpu::TextureView>,
        uniform_buffer: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        self.core.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.post_process.custom_post_process_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(input_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.scene.screen_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.core.depth.sample_view) },
                wgpu::BindGroupEntry { binding: 3, resource: uniform_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(history_view) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(surface_view.unwrap_or(self.surface_buffer_view())) },
            ],
        })
    }

    pub(super) fn encode_post_process_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        label: &str,
        pipeline: &wgpu::RenderPipeline,
        bind_group: &wgpu::BindGroup,
        target_view: &wgpu::TextureView,
    ) {
        // Keep this helper borrow-only so pipelines and ping-pong texture views can
        // be borrowed from `self` without cloning handles. CPU timings still cover
        // the complete post chain; a dedicated timestamp slot can be added later
        // if per-pass GPU profiling becomes necessary.
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        render_pass.set_pipeline(pipeline);
        render_pass.set_bind_group(0, bind_group, &[]);
        render_pass.draw(0..3, 0..1);
    }

    pub(super) fn ensure_custom_post_process_pipeline(&mut self, pass: &CustomPostProcessPass, assets: Option<&RenderAssets>, format: wgpu::TextureFormat) -> String {
        let source = resolve_text_source(pass.wgsl_source.as_deref(), pass.asset_path.as_deref(), assets)
            .unwrap_or_else(|| DEFAULT_CUSTOM_POST_PROCESS_WGSL.to_string());
        let key = format!(
            "{}|fmt={:?}|shader={:016x}",
            pass.pass_id,
            format,
            stable_hash(source.as_bytes())
        );
        if !self.post_process.custom_post_process_pipelines.contains_key(&key) {
            let pipeline = create_custom_post_process_pipeline(
                &self.core.device,
                &self.post_process.custom_post_process_layout,
                &source,
                "fs_main",
                &format!("vetrace custom post-process pipeline: {}", pass.pass_id),
                format,
            );
            self.post_process.custom_post_process_pipelines.insert(key.clone(), pipeline);
        }
        key
    }
}
