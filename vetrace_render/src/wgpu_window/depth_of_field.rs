use super::*;

pub(super) const DEPTH_OF_FIELD_WGSL: &str = concat!(include_str!("post_process.wgsl"), include_str!("depth_of_field.wgsl"));

/// Pictures at half the size, and tiles of them. See `depth_of_field.wgsl`.
pub(crate) struct DepthOfFieldTargets {
    size: (u32, u32),
    /// With its smaller sizes, and each of them alone.
    setup: wgpu::TextureView,
    setup_sizes: Vec<wgpu::TextureView>,
    tiles: [wgpu::TextureView; 2],
    behind: [wgpu::TextureView; 2],
    in_front: [wgpu::TextureView; 2],
    pipelines: [wgpu::RenderPipeline; 8],
}

impl DepthOfFieldTargets {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, size: (u32, u32)) -> Self {
        let half = ((size.0 / 2).max(1), (size.1 / 2).max(1));
        // `largest_radius` in the shader.
        let tile = (half.1 as f32 * 0.05).ceil().max(1.0) as u32;
        let picture = |(width, height)| {
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            GpuTextureResource::new_render_target(device, "vetrace depth of field", width, height, LIGHT_FORMAT, usage).view
        };
        let setup = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vetrace depth of field setup"),
            size: wgpu::Extent3d { width: half.0, height: half.1, depth_or_array_layers: 1 },
            // Down to the space between the samples of the largest disc.
            mip_level_count: 4.min(half.0.min(half.1).ilog2() + 1),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: LIGHT_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let tiles = (half.0.div_ceil(tile), half.1.div_ceil(tile));
        let pipelines = ["fs_setup", "fs_smaller", "fs_tiles", "fs_spread", "fs_far", "fs_near", "fs_fill_far", "fs_fill_near"].map(|entry| {
            create_custom_post_process_pipeline(device, layout, DEPTH_OF_FIELD_WGSL, entry, "vetrace depth of field pipeline", LIGHT_FORMAT)
        });
        Self {
            size,
            setup: setup.create_view(&Default::default()),
            setup_sizes: (0..setup.mip_level_count()).map(|level| mip_view(&setup, level)).collect(),
            tiles: [picture(tiles), picture(tiles)],
            behind: [picture(half), picture(half)],
            in_front: [picture(half), picture(half)],
            pipelines,
        }
    }
}

impl WgpuRenderer {
    pub(super) fn ensure_depth_of_field_targets(&mut self, needed: bool) {
        let size = (self.core.config.width, self.core.config.height);
        let targets = &mut self.post_process.depth_of_field;
        if !needed {
            *targets = None;
        } else if targets.as_ref().is_none_or(|targets| targets.size != size) {
            *targets = Some(DepthOfFieldTargets::new(&self.core.device, &self.post_process.custom_post_process_layout, size));
        }
    }

    /// Blurs what is out of focus in `light`. Returns what is behind the focus and what
    /// is in front of it, for the pass that puts them together with what is sharp.
    pub(super) fn blur_out_of_focus(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        light: &wgpu::TextureView,
        uniform: &wgpu::Buffer,
    ) -> Option<[&wgpu::TextureView; 2]> {
        let DepthOfFieldTargets { setup, setup_sizes, tiles, behind, in_front, pipelines, .. } = self.post_process.depth_of_field.as_ref()?;
        let nothing = &self.scene.black_linear_texture.view;
        let [make_setup, smaller, make_tiles, spread, far, near, fill_far, fill_near] = pipelines;
        let sizes = setup_sizes.windows(2).map(|sizes| (smaller, &sizes[0], nothing, &sizes[1]));
        let passes = [
            (make_tiles, setup, nothing, &tiles[0]),
            (spread, &tiles[0], nothing, &tiles[1]),
            (far, setup, nothing, &behind[0]),
            (near, setup, &tiles[1], &in_front[0]),
            (fill_far, &behind[0], setup, &behind[1]),
            (fill_near, &in_front[0], &tiles[1], &in_front[1]),
        ];
        for (pipeline, input, other, output) in [(make_setup, light, nothing, &setup_sizes[0])].into_iter().chain(sizes).chain(passes) {
            let bind_group = self.create_post_process_bind_group("vetrace depth of field", input, other, None, uniform);
            self.encode_post_process_pass(encoder, "vetrace depth of field", pipeline, &bind_group, output);
        }
        Some([&behind[1], &in_front[1]])
    }
}
