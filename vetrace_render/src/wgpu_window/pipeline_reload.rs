use super::*;

// Split-out implementation details for `wgpu_window.rs`.

/// Goes after every custom object shader, to give it `screen_color`.
pub(super) const SCREEN_COLOR_WGSL: &str = concat!("\n", include_str!("tone_mapping.wgsl"), include_str!("screen_color.wgsl"));

impl WgpuRenderer {
    pub(super) fn ensure_custom_pipeline(&mut self, material: &CustomShaderMaterial, assets: Option<&RenderAssets>) -> String {
        let shader_id = material.shader_id.clone();
        let pipeline_key = custom_pipeline_key(material);
        if !self.pipelines.custom_modules.contains_key(&shader_id) {
            let source = resolve_text_source(
                material.wgsl_source.as_deref(),
                material.asset_path.as_deref(),
                assets,
            )
            .unwrap_or_else(|| DEFAULT_FRAGMENT_WGSL.to_string());
            let module = self.core.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&format!("vetrace custom fragment module: {shader_id}")),
                source: wgpu::ShaderSource::Wgsl(Cow::Owned(source + SCREEN_COLOR_WGSL)),
            });
            self.pipelines.custom_modules.insert(shader_id.clone(), module);
        }
        if !self.pipelines.custom_pipelines.contains_key(&pipeline_key) {
            let Some(module) = self.pipelines.custom_modules.get(&shader_id) else {
                eprintln!("WGPU: custom shader module `{shader_id}` disappeared before pipeline creation");
                return pipeline_key;
            };
            // Choose an exact inter-stage contract. WGPU 0.20 rejects both
            // missing fragment inputs and unused vertex outputs, so Textured
            // emits locations 0..2 while Full emits locations 0..5.
            let vertex = match material.vertex_interface {
                CustomShaderVertexInterface::Legacy => create_legacy_vertex_module(&self.core.device),
                CustomShaderVertexInterface::Textured => create_textured_vertex_module(&self.core.device),
                CustomShaderVertexInterface::Full => create_vertex_module(&self.core.device),
            };
            let pipeline = create_object_pipeline_from_modules(
                &self.core.device,
                GpuSurfaceConfig { format: LIGHT_FORMAT },
                &self.scene.material_layout,
                &self.scene.camera_layout,
                &self.environment.environment_layout,
                &vertex,
                module,
                &format!("vetrace custom object pipeline: {pipeline_key}"),
                material.depth_write,
                custom_depth_compare(material.depth_compare),
                custom_cull_mode(material.cull_mode),
            );
            self.pipelines.custom_pipelines.insert(pipeline_key.clone(), pipeline);
        }
        pipeline_key
    }
    pub(super) fn ensure_custom_capture_pipeline(&mut self, material: &CustomShaderMaterial, assets: Option<&RenderAssets>) -> String {
        let source = resolve_text_source(
            material.reflection_capture_wgsl_source.as_deref(),
            material.reflection_capture_asset_path.as_deref(),
            assets,
        )
        .or_else(|| resolve_text_source(material.wgsl_source.as_deref(), material.asset_path.as_deref(), assets))
        .unwrap_or_else(|| DEFAULT_FRAGMENT_WGSL.to_string());
        let pipeline_key = format!(
            "capture|{}|vertex={:?}|cull={:?}|depth_write={}|depth={:?}|bucket={:?}|shader={:016x}",
            material.shader_id,
            material.vertex_interface,
            material.cull_mode,
            material.depth_write,
            material.depth_compare,
            material.render_bucket,
            stable_hash(source.as_bytes()),
        );
        if !self.pipelines.custom_capture_pipelines.contains_key(&pipeline_key) {
            let fragment = self.core.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&format!("vetrace custom reflection capture fragment: {}", material.shader_id)),
                source: wgpu::ShaderSource::Wgsl(Cow::Owned(source + SCREEN_COLOR_WGSL)),
            });
            let vertex = match material.vertex_interface {
                CustomShaderVertexInterface::Legacy => create_legacy_vertex_module(&self.core.device),
                CustomShaderVertexInterface::Textured => create_textured_vertex_module(&self.core.device),
                CustomShaderVertexInterface::Full => create_vertex_module(&self.core.device),
            };
            let pipeline = create_object_pipeline_from_modules(
                &self.core.device,
                GpuSurfaceConfig { format: LIGHT_FORMAT },
                &self.scene.material_layout,
                &self.scene.camera_layout,
                &self.environment.environment_layout,
                &vertex,
                &fragment,
                &format!("vetrace custom reflection capture pipeline: {pipeline_key}"),
                material.depth_write,
                custom_depth_compare(material.depth_compare),
                custom_cull_mode(material.cull_mode),
            );
            self.pipelines.custom_capture_pipelines.insert(pipeline_key.clone(), pipeline);
        }
        pipeline_key
    }

}


pub(super) fn resolve_text_source(
    inline_source: Option<&str>,
    asset_path: Option<&str>,
    assets: Option<&RenderAssets>,
) -> Option<String> {
    if let Some(source) = inline_source {
        return Some(source.to_string());
    }
    let path = asset_path?;
    if let Some(source) = assets.and_then(|assets| assets.text_asset(path)) {
        return Some(source.to_string());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        return fs::read_to_string(Path::new(path)).ok();
    }
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
}

pub(super) fn custom_pipeline_key(material: &CustomShaderMaterial) -> String {
    format!(
        "{}|vertex={:?}|cull={:?}|depth_write={}|depth={:?}|bucket={:?}",
        material.shader_id.as_str(),
        material.vertex_interface,
        material.cull_mode,
        material.depth_write,
        material.depth_compare,
        material.render_bucket,
    )
}

pub(super) fn custom_cull_mode(cull_mode: CustomShaderCullMode) -> Option<wgpu::Face> {
    match cull_mode {
        CustomShaderCullMode::None => None,
        CustomShaderCullMode::Front => Some(wgpu::Face::Front),
        CustomShaderCullMode::Back => Some(wgpu::Face::Back),
    }
}

pub(super) fn custom_depth_compare(depth_compare: CustomShaderDepthCompare) -> wgpu::CompareFunction {
    match depth_compare {
        CustomShaderDepthCompare::Less => wgpu::CompareFunction::Less,
        CustomShaderDepthCompare::LessEqual => wgpu::CompareFunction::LessEqual,
        CustomShaderDepthCompare::Always => wgpu::CompareFunction::Always,
    }
}
