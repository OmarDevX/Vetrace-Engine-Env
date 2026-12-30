use glam::BVec3;

use super::*;

// Scene draw preparation for the WGPU frame path.

pub(super) struct PreparedSceneDraws {
    pub(super) opaque_draws: Vec<PreparedDraw>,
    pub(super) transparent_draws: Vec<PreparedDraw>,
    pub(super) overlay_draws: Vec<PreparedDraw>,
    pub(super) outline_draws: Vec<PreparedOutlineDraw>,
}

/// Whether a box is on the far side of one of the edges of the screen.
fn out_of_view(view_proj: Mat4, min: Vec3, max: Vec3) -> bool {
    let corner = |i: usize| Vec3::select(BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0), min, max);
    let corners: [Vec4; 8] = std::array::from_fn(|i| view_proj * corner(i).extend(1.0));
    let outside = |edge: fn(&Vec4) -> bool| corners.iter().all(edge);
    outside(|c| c.x < -c.w) || outside(|c| c.x > c.w) || outside(|c| c.y < -c.w) || outside(|c| c.y > c.w)
        || outside(|c| c.z < 0.0) || outside(|c| c.z > c.w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_boxes_beside_or_behind_the_camera_are_out_of_view() {
        let view = Mat4::perspective_rh(1.0, 1.5, 0.1, 100.0) * Mat4::look_at_rh(Vec3::Z * 5.0, Vec3::ZERO, Vec3::Y);
        let hidden = |center: Vec3, size: f32| out_of_view(view, center - size, center + size);
        assert!(!hidden(Vec3::ZERO, 1.0));
        // Around the camera, or with all corners off the screen.
        assert!(!hidden(Vec3::Z * 5.0, 1.0));
        assert!(!hidden(Vec3::ZERO, 50.0));
        for center in [Vec3::X * 20.0, Vec3::X * -20.0, Vec3::Y * 20.0, Vec3::Y * -20.0, Vec3::Z * 8.0, Vec3::Z * -200.0] {
            assert!(hidden(center, 1.0), "{center}");
        }
    }
}

impl WgpuRenderer {
    pub(super) fn prepare_scene_draws_for_frame(
        &mut self,
        frame: &RenderFrame,
        assets: Option<&RenderAssets>,
        view_proj: Mat4,
        pending_draws: Vec<PendingDraw<'_>>,
        shadow_info: &ShadowInfo,
        scene_frame: u64,
        scene_extension: Option<usize>,
    ) -> PreparedSceneDraws {
        let mut opaque_draws = Vec::new();
        let mut transparent_draws = Vec::new();
        let mut overlay_draws = Vec::new();
        let mut outline_draws = Vec::new();
        for pending in pending_draws {
            // Custom shaders may draw outside of the bounds.
            if !pending.use_custom_material && out_of_view(view_proj, pending.bounds_min, pending.bounds_max) {
                // Turning the camera must not upload it again.
                if let Some(buffers) = self.scene.geometry_buffer_cache.get_mut(&pending.geometry_key) {
                    buffers.last_used_frame = scene_frame;
                }
                continue;
            }
            // Already drawn by a scene extension; only its outline is left.
            let drawn_by_extension = self.drawn_by_extension(scene_extension, pending.object);
            if drawn_by_extension && !pending.object.outline.as_ref().is_some_and(|outline| outline.enabled) {
                continue;
            }
            let custom_material = if pending.use_custom_material { pending.object.custom_shader.as_ref() } else { None };
            let mut uniform = material_uniform_from_material(&pending.object.material, custom_material, frame);
            uniform.set_shadow_cascades(
                shadow_info.view_proj,
                shadow_info.cascade_splits,
                shadow_info.cascade_count,
                shadow_info.enabled,
                self.shadows.shadow_target.size as f32,
                shadow_info.bias,
                shadow_info.soft_radius,
                shadow_info.pcf_quality,
                shadow_info.filter_mode.shader_value(),
                shadow_info.pcss_light_radius,
                shadow_info.slope_bias,
                shadow_info.normal_bias,
                shadow_info.evsm_blur_radius,
                shadow_info.evsm_exponent,
            );
            uniform.set_model(object_model_matrix(pending.object));
            if let Some(batch) = pending.object.particle_batch.as_ref().filter(|_| custom_material.is_none()) {
                uniform.tint_emission();
                uniform.set_particles(batch);
            }

            let indirect_enabled = !matches!(
                frame.post_processing.gi_mode,
                crate::components::GlobalIlluminationMode::Off
            );
            let baked_lightmap = if indirect_enabled {
                pending.object.baked_lightmap.as_ref()
            } else {
                None
            };
            let lightmap_transform = baked_lightmap.map(|lightmap| lightmap.region.uv_scale_offset);
            let lightmap_intensity = baked_lightmap
                .map(|lightmap| lightmap.region.intensity)
                .unwrap_or(0.0);
            let baked_probes = if indirect_enabled {
                pending.object.baked_probes
            } else {
                None
            };
            let probes = baked_probes.map(|probes| (probes.sample, probes.intensity));
            let debug_mode = baked_lightmap
                .map(|lightmap| lightmap.debug_mode)
                .or_else(|| baked_probes.map(|probes| probes.debug_mode))
                .unwrap_or_default();
            let runtime_mode = baked_lightmap
                .map(|lightmap| lightmap.runtime_mode)
                .unwrap_or_default();
            let static_lighting_only = baked_lightmap
                .map(|lightmap| lightmap.region.static_lighting_only)
                .unwrap_or(false);
            let preserve_local_lights = baked_lightmap
                .map(|lightmap| lightmap.region.preserve_local_lights)
                .unwrap_or(true);
            uniform.set_baked_lighting(
                lightmap_transform,
                lightmap_intensity,
                probes,
                debug_mode,
                runtime_mode,
                static_lighting_only,
                preserve_local_lights,
            );
            uniform.baked_gi_extra[2] = frame.settings.baked_shadow_strength.clamp(0.0, 1.0);
            let (reflection_probe_indices, reflection_probe_count) =
                self.selected_reflection_probe_indices(frame, &pending, scene_frame);
            uniform.set_reflection_probes(reflection_probe_indices, reflection_probe_count);
            profile_scope!("scene.prepare_draw");
            let buffers = match &pending.sprites {
                Some(sprites) => sprites.clone(),
                None => self.geometry_buffers_for(pending.geometry_key, pending.geometry_signature, &pending.geometry, scene_frame),
            };
            let signature = scene_draw_signature(&pending, 0);
            let draw = self.prepare_draw(
                scene_cache_key(pending.object.cache_id(), 0),
                signature,
                buffers,
                uniform,
                &pending.object.material,
                custom_material,
                baked_lightmap.map(|lightmap| lightmap.atlas.id),
                assets,
                pending.pipeline.clone(),
                pending.sort_depth,
                scene_frame,
            );
            if drawn_by_extension {
                // Outline passes below still need this object's geometry.
            } else if is_overlay_pipeline(&draw.pipeline) {
                overlay_draws.push(draw);
            } else if is_transparent_pipeline(&draw.pipeline) {
                transparent_draws.push(draw);
            } else {
                opaque_draws.push(draw);
            }

            // Stylized through-depth outline.  The old ground-clamp fix deformed
            // the expanded hull and made the silhouette uneven.  Instead render
            // outlines as an overlay that ignores scene depth, but first mark the
            // object's own projected interior in stencil so the outline cannot
            // become a filled dark shell over the custom material/gradient.
            if let Some(outline) = &pending.object.outline {
                if outline.enabled {
                    if let Some(mask_geometry) = object_geometry(pending.object, assets, None) {
                        if let Some(outline_geometry) = object_geometry(pending.object, assets, Some(outline.thickness.max(0.02))) {
                            let mask_material = Material { base_color: Vec3::ZERO, emissive: Vec3::ZERO, alpha: 0.0, ..Material::default() };
                            let outline_material = Material { base_color: outline.color, emissive: Vec3::ZERO, alpha: 1.0, ..Material::default() };
                            let mut mask_uniform = material_uniform_from_material(&mask_material, None, frame);
                            mask_uniform.set_shadow(Mat4::IDENTITY, false, self.shadows.shadow_target.size as f32, shadow_info.bias, 0.0);
                            let mut outline_uniform = material_uniform_from_material(&outline_material, None, frame);
                            outline_uniform.color_a = frame.post_processing.light_for(outline.color).extend(1.0).to_array();
                            outline_uniform.set_shadow(Mat4::IDENTITY, false, self.shadows.shadow_target.size as f32, shadow_info.bias, 0.0);
                            mask_uniform.set_model(object_model_matrix(pending.object));
                            outline_uniform.set_model(object_model_matrix(pending.object));
                            let mask_buffers = self.geometry_buffers_for(geometry_cache_key(pending.object, None), geometry_buffer_signature(pending.object, &mask_geometry, None), &mask_geometry, scene_frame);
                            let outline_extra = outline.thickness.max(0.02);
                            let outline_buffers = self.geometry_buffers_for(geometry_cache_key(pending.object, Some(outline_extra)), geometry_buffer_signature(pending.object, &outline_geometry, Some(outline_extra)), &outline_geometry, scene_frame);
                            let mask_signature = outline_scene_draw_signature(
                                pending.object,
                                &mask_material,
                                &PipelineKind::OutlineMask,
                                mask_geometry.vertices.len(),
                                mask_geometry.indices.as_ref().map(|indices| indices.len()).unwrap_or(0),
                                None,
                                0,
                            );
                            let outline_signature = outline_scene_draw_signature(
                                pending.object,
                                &outline_material,
                                &PipelineKind::OutlineOverlay,
                                outline_geometry.vertices.len(),
                                outline_geometry.indices.as_ref().map(|indices| indices.len()).unwrap_or(0),
                                None,
                                outline_extra.to_bits(),
                            );
                            outline_draws.push(PreparedOutlineDraw {
                                mask: self.prepare_draw(
                                    scene_cache_key(pending.object.cache_id(), 1),
                                    mask_signature,
                                    mask_buffers,
                                    mask_uniform,
                                    &mask_material,
                                    None,
                                    None,
                                    assets,
                                    PipelineKind::OutlineMask,
                                    pending.sort_depth,
                                    scene_frame,
                                ),
                                outline: self.prepare_draw(
                                    scene_cache_key(pending.object.cache_id(), 2),
                                    outline_signature,
                                    outline_buffers,
                                    outline_uniform,
                                    &outline_material,
                                    None,
                                    None,
                                    assets,
                                    PipelineKind::OutlineOverlay,
                                    pending.sort_depth,
                                    scene_frame,
                                ),
                            });
                        }
                    }
                }
            }
        }

        self.prune_reflection_probe_selection_cache(scene_frame);
        PreparedSceneDraws { opaque_draws, transparent_draws, overlay_draws, outline_draws }
    }
}
