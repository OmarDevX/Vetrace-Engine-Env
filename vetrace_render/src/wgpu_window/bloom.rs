use super::*;

pub(super) const BLOOM_WGSL: &str = concat!(include_str!("post_process.wgsl"), include_str!("bloom.wgsl"));
const SIZES: u32 = 6;

/// The glow at half the size of the picture and smaller.
pub(crate) struct BloomTargets {
    size: (u32, u32),
    /// On the way down, and what is added up on the way back.
    smaller: Vec<wgpu::TextureView>,
    sums: Vec<wgpu::TextureView>,
    /// `fs_first`, `fs_smaller` and `fs_add` of `bloom.wgsl`.
    pipelines: [wgpu::RenderPipeline; 3],
}

impl BloomTargets {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, size: (u32, u32)) -> Self {
        let views = |label| {
            let half = wgpu::Extent3d { width: (size.0 / 2).max(1), height: (size.1 / 2).max(1), depth_or_array_layers: 1 };
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: half,
                mip_level_count: SIZES.min(half.max_mips(wgpu::TextureDimension::D2)),
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: LIGHT_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            (0..texture.mip_level_count())
                .map(|level| texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                }))
                .collect()
        };
        let pipelines = ["fs_first", "fs_smaller", "fs_add"]
            .map(|entry| create_custom_post_process_pipeline(device, layout, BLOOM_WGSL, entry, "vetrace bloom pipeline", LIGHT_FORMAT));
        Self { size, smaller: views("vetrace bloom"), sums: views("vetrace bloom sums"), pipelines }
    }
}

impl WgpuRenderer {
    pub(super) fn ensure_bloom_targets(&mut self, frame: &RenderFrame) {
        let size = (self.core.config.width, self.core.config.height);
        let targets = &mut self.post_process.bloom;
        if !frame.post_processing.bloom.enabled {
            *targets = None;
        } else if targets.as_ref().is_none_or(|targets| targets.size != size) {
            *targets = Some(BloomTargets::new(&self.core.device, &self.post_process.custom_post_process_layout, size));
        }
    }

    /// Spreads what is bright in `light`, and returns the result, for the pass that adds it.
    pub(super) fn spread_glow(&self, encoder: &mut wgpu::CommandEncoder, light: &wgpu::TextureView, uniform: &wgpu::Buffer) -> Option<&wgpu::TextureView> {
        let targets = self.post_process.bloom.as_ref()?;
        let [first, smaller, add] = &targets.pipelines;
        let nothing = &self.scene.black_linear_texture.view;
        let mut draw = |pipeline, input, rest, output| {
            let bind_group = self.create_post_process_bind_group("vetrace bloom", input, rest, uniform);
            self.encode_post_process_pass(encoder, "vetrace bloom", pipeline, &bind_group, output);
        };
        for (level, output) in targets.smaller.iter().enumerate() {
            match level {
                0 => draw(first, light, nothing, output),
                _ => draw(smaller, &targets.smaller[level - 1], nothing, output),
            }
        }
        for (level, output) in targets.sums.iter().enumerate().rev() {
            draw(add, &targets.smaller[level], targets.sums.get(level + 1).unwrap_or(nothing), output);
        }
        targets.sums.first()
    }
}
