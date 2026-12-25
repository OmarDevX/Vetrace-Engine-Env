use super::*;
use std::sync::Arc;

// Pending-draw collection for the WGPU frame path.

impl WgpuRenderer {
    pub(super) fn prepare_pending_draws_for_frame<'a>(
        &mut self,
        frame: &'a RenderFrame,
        assets: Option<&'a RenderAssets>,
    ) -> Vec<PendingDraw<'a>> {
        let traced = self.scene_extension_for(frame).is_some();
        self.pose_skinned_geometry(&frame.objects, assets, traced);
        self.prepare_pending_draws_for_view(
            frame,
            assets,
            frame.camera.position,
            crate::components::ALL_RENDER_LAYERS,
            None,
        )
    }

    pub(super) fn prepare_pending_draws_for_view<'a>(
        &mut self,
        frame: &'a RenderFrame,
        assets: Option<&'a RenderAssets>,
        camera_position: Vec3,
        layer_mask: u32,
        output_target_name: Option<&str>,
    ) -> Vec<PendingDraw<'a>> {
        let mut pending_draws = Vec::new();
        for object in &frame.objects {
            if object.render_layers & layer_mask == 0 {
                continue;
            }
            // A surface sampling the texture currently being rendered would
            // create an illegal read/write feedback loop. Excluding it also
            // gives mirrors and portals the expected behavior without any
            // mirror-specific component or renderer branch.
            if output_target_name.is_some_and(|target_name| {
                object
                    .custom_shader
                    .as_ref()
                    .is_some_and(|shader| shader.render_textures.iter().take(4).any(|name| name == target_name))
            }) {
                continue;
            }
            let sort_depth = object_sort_depth(object, camera_position);
            if draws_as_sprites(object) {
                let Some((sprites, (bounds_min, bounds_max))) = self.prepare_sprites(object) else { continue; };
                let additive = object.material.alpha_mode == AlphaMode::Additive;
                let geometry = IndexedGeometry { vertices: Vec::new(), indices: None };
                pending_draws.push(PendingDraw {
                    object, geometry_key: geometry_cache_key(object, None),
                    geometry_signature: geometry_buffer_signature(object, &geometry, None),
                    geometry: Arc::new(geometry), sprites: Some(sprites),
                    pipeline: if additive { PipelineKind::AdditiveSprites } else { PipelineKind::Sprites },
                    use_custom_material: false, sort_depth, bounds_min, bounds_max,
                });
                continue;
            }
            let Some(prepared) = self.prepare_cpu_geometry(object, assets) else { continue; };
            let pipeline = if let Some(custom) = &object.custom_shader {
                PipelineKind::Custom { key: self.ensure_custom_pipeline(custom, assets), bucket: custom.render_bucket }
            } else {
                object_pipeline_kind(object)
            };
            let (bounds_min, bounds_max) = world_bounds_from_local(object, prepared.local_bounds);
            if !bounds_min.x.is_finite() || !bounds_max.x.is_finite() {
                continue;
            }
            pending_draws.push(PendingDraw {
                object, geometry: prepared.geometry, geometry_key: prepared.key,
                geometry_signature: prepared.signature, sprites: None, pipeline, use_custom_material: object.custom_shader.is_some(),
                sort_depth, bounds_min, bounds_max,
            });
        }
        pending_draws
    }
}

impl WgpuRenderer {
    pub(super) fn prepare_pending_draws_for_reflection_capture<'a>(
        &mut self,
        frame: &'a RenderFrame,
        assets: Option<&'a RenderAssets>,
        camera_position: Vec3,
        probe: &RenderReflectionProbe,
    ) -> Vec<PendingDraw<'a>> {
        let layer_mask = probe.capture_include_layers & !probe.capture_exclude_layers;
        let mut pending_draws = Vec::new();
        for object in &frame.objects {
            if object.entity.0 == probe.entity.0 || object.render_layers & layer_mask == 0 {
                continue;
            }
            if object.material.alpha_mode.blends() && !probe.capture_transparent {
                continue;
            }

            let mut use_custom_material = false;
            let pipeline = if let Some(custom) = object.custom_shader.as_ref() {
                let effective_mode = match (probe.capture_custom_materials, custom.reflection_capture_mode) {
                    (crate::components::ReflectionProbeCustomMaterialCaptureMode::Exclude, _)
                    | (_, CustomShaderReflectionCaptureMode::Exclude) => {
                        continue;
                    }
                    (crate::components::ReflectionProbeCustomMaterialCaptureMode::Shader, CustomShaderReflectionCaptureMode::Shader) => {
                        use_custom_material = true;
                        PipelineKind::Custom {
                            key: self.ensure_custom_capture_pipeline(custom, assets),
                            bucket: custom.render_bucket,
                        }
                    }
                    _ => object_pipeline_kind(object),
                };
                effective_mode
            } else {
                object_pipeline_kind(object)
            };

            if matches!(
                &pipeline,
                PipelineKind::Custom { bucket: CustomShaderRenderBucket::Transparent, .. }
            ) && !probe.capture_transparent
            {
                continue;
            }
            if matches!(
                &pipeline,
                PipelineKind::Custom { bucket: CustomShaderRenderBucket::Overlay, .. }
            ) {
                continue;
            }

            let Some(prepared) = self.prepare_cpu_geometry(object, assets) else { continue; };
            let sort_depth = object_sort_depth(object, camera_position);
            let (bounds_min, bounds_max) = world_bounds_from_local(object, prepared.local_bounds);
            if !bounds_min.x.is_finite() || !bounds_max.x.is_finite() {
                continue;
            }
            pending_draws.push(PendingDraw {
                object,
                geometry: prepared.geometry,
                geometry_key: prepared.key,
                geometry_signature: prepared.signature,
                sprites: None,
                pipeline,
                use_custom_material,
                sort_depth,
                bounds_min,
                bounds_max,
            });
        }
        pending_draws
    }
}

