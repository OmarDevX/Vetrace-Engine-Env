use super::*;
use std::sync::Arc;

use crate::extension::{SceneContext, SceneGeometry};

// Renderer side of `crate::extension`: picks the extension that draws the scene
// and gives it access to shared geometry, textures, and render targets.

impl WgpuRenderer {
    pub(crate) fn device(&self) -> &wgpu::Device { &self.core.device }
    pub(crate) fn queue(&self) -> &wgpu::Queue { &self.core.queue }
    pub(crate) fn scene_color_format(&self) -> wgpu::TextureFormat { self.core.surface_view_format }

    pub(super) fn scene_extension_for(&self, frame: &RenderFrame) -> Option<usize> {
        self.extensions.iter().position(|extension| extension.replaces_scene(frame))
    }

    /// Whether `extension`, which replaces the raster scene pass, draws `object`.
    pub(super) fn drawn_by_extension(&self, extension: Option<usize>, object: &RenderObject) -> bool {
        object.custom_shader.is_none() && extension.is_some_and(|index| self.extensions[index].draws_object(object))
    }

    pub(super) fn render_scene_extension(
        &mut self,
        index: usize,
        encoder: &mut wgpu::CommandEncoder,
        frame: &RenderFrame,
        assets: Option<&RenderAssets>,
        output: SceneOutputTarget<'_>,
        background: [f32; 4],
    ) {
        #[cfg(feature = "profiler")]
        let started = Instant::now();
        let Some(color_view) = self.scene_output_view(output).cloned() else { return; };
        let depth_view = self.scene_depth(output).view.clone();
        // The extension borrows the renderer through its context, so it is
        // moved out for the duration of the call.
        let mut extensions = std::mem::take(&mut self.extensions);
        if let Some(extension) = extensions.get_mut(index) {
            extension.render_scene(&mut SceneContext {
                encoder,
                frame,
                assets,
                renderer: self,
                color_view,
                depth_view,
                background,
            });
        }
        self.extensions = extensions;
        #[cfg(feature = "profiler")]
        vetrace_profiler::record_timing("wgpu.game.scene_extension_cpu_encode", started.elapsed());
    }

    pub(crate) fn scene_geometry(
        &mut self,
        object: &RenderObject,
        assets: Option<&RenderAssets>,
    ) -> Option<SceneGeometry> {
        self.prepare_cpu_geometry(object, assets).map(scene_geometry_from)
    }

    pub(crate) fn scene_material_texture(
        &mut self,
        handle: crate::components::TextureHandle,
        srgb: bool,
        assets: Option<&RenderAssets>,
    ) -> Option<wgpu::TextureView> {
        assets?.textures.get(&handle.0)?;
        self.ensure_material_texture(handle, assets, srgb);
        Some(self.material_texture_view(Some(handle), srgb, MaterialTextureFallback::White).clone())
    }
}

pub(crate) fn camera_view_projection(camera: &Camera, width: u32, height: u32) -> Mat4 {
    camera_matrix(camera, width, height)
}

pub(crate) fn uncached_scene_geometry(object: &RenderObject, assets: Option<&RenderAssets>) -> Option<SceneGeometry> {
    let geometry = object_geometry(object, assets, None)?;
    Some(scene_geometry_from(PreparedCpuGeometry {
        key: geometry_cache_key(object, None),
        signature: geometry_buffer_signature(object, &geometry, None),
        local_bounds: (Vec3::ZERO, Vec3::ZERO),
        geometry: Arc::new(geometry),
    }))
}

fn scene_geometry_from(prepared: PreparedCpuGeometry) -> SceneGeometry {
    let signature = prepared.signature;
    let mut revision = 0xcbf29ce484222325_u64;
    for value in [
        signature.mesh_id,
        signature.shape_kind,
        signature.vertex_count as u64,
        signature.index_count as u64,
        signature.outline_scale[0] as u64,
        signature.outline_scale[1] as u64,
        signature.outline_scale[2] as u64,
        signature.geometry_revision,
    ] {
        revision = (revision ^ value).wrapping_mul(0x100000001b3);
    }
    SceneGeometry { key: prepared.key, revision, geometry: prepared.geometry }
}
