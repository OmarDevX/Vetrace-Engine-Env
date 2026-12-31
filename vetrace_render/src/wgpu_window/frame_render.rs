use super::exposure_meter::ExposureMeter;
use super::focus_meter::FocusMeter;
use super::*;
use crate::components::{AutoExposure, AutoFocus, PostProcessing};

// Main frame orchestration for WgpuRenderTarget.

impl WgpuRenderer {
    pub fn render_frame(&mut self, frame: &RenderFrame, assets: Option<&RenderAssets>) -> bool {
        #[cfg(feature = "profiler")]
        let wgpu_frame_started = Instant::now();
        self.begin_gpu_frame_profiling();
        let Some(surface_texture) = self.acquire_surface_texture() else { return false; };
        let view = surface_texture.texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("vetrace surface render view"),
            // Use the surface texture's configured format. Requesting an
            // alternate view format here is unnecessary now that pipelines
            // target `surface_view_format == config.format`, and avoiding it
            // keeps current Chrome and Firefox WebGPU implementations on the
            // well-tested canvas path.
            format: None,
            ..Default::default()
        });
        let background = frame.settings.clear_color;
        let clear = light_for_background(frame, background);
        // An extension may draw every object that has no custom shader. The
        // remaining raster work is only needed for what it leaves to the engine.
        let scene_extension = self.scene_extension_for(frame);
        let scene_replaced = scene_extension.is_some();
        let has_lens = scene_extension.is_some_and(|index| self.extensions[index].has_lens());
        let effects: Vec<&CustomPostProcessPass> = frame
            .effects
            .iter()
            .filter(|pass| !(has_lens && pass.pass_id == crate::resources::DEPTH_OF_FIELD_PASS_ID))
            .collect();
        let raster_needed = !scene_replaced
            || frame.objects.iter().any(|object| !self.drawn_by_extension(scene_extension, object));
        let shadow_light = primary_shadow_light(frame).filter(|_| raster_needed);
        let (ssao_enabled, mut encoder) =
            self.prepare_transient_frame_targets(frame, &effects, shadow_light.is_some(), scene_replaced);
        let scene_frame = self.sync_frame_gpu_resources(frame, assets);
        let shadow_vertex_limit = frame.settings.shadow_max_vertices as usize;

        #[cfg(feature = "profiler")]
        let started = Instant::now();
        let pending_draws = self.prepare_pending_draws_for_frame(frame, assets);
        #[cfg(feature = "profiler")]
        vetrace_profiler::record_timing("wgpu.game.prepare_pending_draws", started.elapsed());
        #[cfg(feature = "profiler")]
        let pending_draw_count = pending_draws.len();

        #[cfg(feature = "profiler")]
        let started = Instant::now();
        let shadow_candidates = build_directional_shadow_candidates(
            &pending_draws,
            shadow_light.is_some(),
            shadow_vertex_limit,
            frame.camera.position,
            frame.settings.shadow_max_distance,
        );
        #[cfg(feature = "profiler")]
        vetrace_profiler::record_timing("wgpu.game.select_shadow_candidates", started.elapsed());

        let shadow_info = shadow_info_for_frame(frame, shadow_light, &shadow_candidates);
        // Reflection captures may render their own camera-relative shadow maps.
        // Encode them first, then restore the main-camera shadow target before
        // render textures and the visible scene sample it.
        if raster_needed {
            self.render_reflection_probe_capture_work(
                &mut encoder,
                frame,
                assets,
                scene_frame,
            );
        }
        self.render_directional_shadow_passes(&mut encoder, frame, assets, &pending_draws, &shadow_info, &shadow_candidates);
        self.light_fog(&mut encoder, frame, &shadow_info, !scene_replaced);
        self.render_texture_views_for_frame(
            &mut encoder,
            frame,
            assets,
            &shadow_info,
            scene_frame,
        );

        #[cfg(feature = "profiler")]
        let started = Instant::now();
        let view_proj = camera_matrix_for_surface(frame, self.core.config.width, self.core.config.height);
        let moved = self.moved_draws(&pending_draws, scene_frame);
        let PreparedSceneDraws { opaque_draws, mut transparent_draws, mut overlay_draws, outline_draws } =
            self.prepare_scene_draws_for_frame(frame, assets, view_proj, pending_draws, &shadow_info, scene_frame, scene_extension);
        #[cfg(feature = "profiler")]
        vetrace_profiler::record_timing("wgpu.game.prepare_scene_draws", started.elapsed());

        let scene_output = if ssao_enabled { SceneOutputTarget::SsaoSceneColor } else { SceneOutputTarget::LightPicture };

        if let Some(index) = scene_extension {
            self.render_scene_extension(index, &mut encoder, frame, assets, scene_output, background);
        }
        self.show_fog(scene_extension);
        if !scene_replaced || !(opaque_draws.is_empty() && transparent_draws.is_empty() && overlay_draws.is_empty()) {
            let start = if scene_replaced { SceneStart::Continue } else { SceneStart::Clear(clear) };
            self.render_scene_draws(&mut encoder, scene_output, start, &opaque_draws, &mut transparent_draws, &mut overlay_draws);
        }
        // Before outlines, whose colours say nothing about the scene.
        if let Some(mut meter) = self.post_process.exposure_meter.take() {
            let has_sky = scene_replaced || self.environment.environment_sky_enabled;
            if let Some(picture) = self.scene_output_view(scene_output) {
                meter.measure(&self.core.device, &mut encoder, picture, frame.settings.visible_area, (!has_sky).then_some(clear), &frame.post_processing);
            }
            self.post_process.exposure_meter = Some(meter);
        }
        if let Some(meter) = &mut self.post_process.focus_meter {
            meter.measure(&self.core.device, &mut encoder, &self.core.depth.sample_view, &frame.camera, frame.settings.visible_area);
        }
        self.render_outline_draws(&mut encoder, scene_output, &outline_draws);
        if Self::surface_buffer_needed_for_frame(frame) {
            self.render_surface_buffer(&mut encoder, &opaque_draws);
        } else {
            self.post_process.surface_buffer_valid = false;
        }

        self.draw_object_motion(&mut encoder, &moved);

        self.evict_frame_caches(scene_frame, assets);

        if ssao_enabled {
            #[cfg(feature = "profiler")]
            let ssao_started = Instant::now();
            self.run_ssao_and_composite(&mut encoder, frame);
            #[cfg(feature = "profiler")]
            vetrace_profiler::record_timing("wgpu.game.ssao_cpu_encode", ssao_started.elapsed());
        }

        #[cfg(feature = "profiler")]
        let post_process_started = Instant::now();
        self.run_post_process_chain(&mut encoder, frame, &effects, assets, &view);
        #[cfg(feature = "profiler")]
        vetrace_profiler::record_timing("wgpu.game.post_process_cpu_encode", post_process_started.elapsed());

        #[cfg(feature = "render_2d")]
        self.render_canvas_2d(frame, assets, &mut encoder, &view);

        self.render_screen_overlays_and_egui(frame, &mut encoder, &view);

        #[cfg(feature = "profiler")]
        self.record_profiler_counters(
            frame,
            pending_draw_count,
            shadow_candidates.len(),
            opaque_draws.len(),
            transparent_draws.len() + overlay_draws.len(),
            outline_draws.len(),
        );

        #[cfg(feature = "profiler")]
        if let Some(gpu_profiler) = self.optional.gpu_timestamp_profiler.as_mut() {
            gpu_profiler.finish_encoder(&mut encoder);
        }

        #[cfg(feature = "profiler")]
        let started = Instant::now();
        self.scene.object_uniforms.upload(&self.core.queue);
        self.core.queue.submit(Some(encoder.finish()));
        #[cfg(feature = "profiler")]
        {
            if let Some(gpu_profiler) = self.optional.gpu_timestamp_profiler.as_mut() {
                gpu_profiler.after_submit();
            }
            vetrace_profiler::record_timing("wgpu.game.queue_submit", started.elapsed());
        }

        #[cfg(feature = "profiler")]
        let started = Instant::now();
        self.core.queue.present(surface_texture);
        #[cfg(feature = "profiler")]
        {
            vetrace_profiler::record_timing("wgpu.game.present", started.elapsed());
            vetrace_profiler::record_timing("wgpu.game.frame_cpu_total", wgpu_frame_started.elapsed());
        }

        #[cfg(all(feature = "egui_render", feature = "profiler", feature = "wgpu_window"))]
        self.render_detached_profiler_window(frame);
        true
    }

    /// Call before building a frame, to let auto exposure and auto focus follow what the
    /// ones before it showed.
    pub fn adapt_to_scene(&mut self, engine: &mut Engine) {
        let post = PostProcessing::current(engine);
        if post.auto_exposure {
            let meter = self.post_process.exposure_meter.get_or_insert_with(|| ExposureMeter::new(&self.core.device));
            engine.insert_resource(AutoExposure(meter.update(&self.core.device, &post)));
        } else {
            self.post_process.exposure_meter = None;
            engine.remove_resource::<AutoExposure>();
        }
        if post.depth_of_field.enabled && post.depth_of_field.auto_focus {
            let meter = self.post_process.focus_meter.get_or_insert_with(|| FocusMeter::new(&self.core.device));
            if let Some(distance) = meter.update(&self.core.device) { engine.insert_resource(AutoFocus(distance)); }
        } else {
            self.post_process.focus_meter = None;
            engine.remove_resource::<AutoFocus>();
        }
    }

    pub(super) fn update_camera_uniform_for_frame(&self, frame: &RenderFrame) {
        #[cfg(feature = "profiler")]
        let started = Instant::now();
        let camera_uniform = camera_uniform_for(&frame.camera, self.core.config.width, self.core.config.height);
        self.core.queue.write_buffer(&self.scene.camera_buffer, 0, bytemuck::bytes_of(&camera_uniform));
        #[cfg(feature = "profiler")]
        vetrace_profiler::record_timing("wgpu.game.update_camera_uniform", started.elapsed());
    }
}
