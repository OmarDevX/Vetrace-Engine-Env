use super::*;
use crate::resources::downsample_rgba8;

// Uploaded material texture resource and sampler.

pub(super) struct GpuTextureResource {
    pub(super) _texture: wgpu::Texture,
    pub(super) view: wgpu::TextureView,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) format: wgpu::TextureFormat,
}

#[cfg(feature = "wgpu_window")]
fn ran_out_of_memory(scope: wgpu::ErrorScopeGuard) -> bool { pollster::block_on(scope.pop()).is_some() }

/// Browsers only tell later.
#[cfg(not(feature = "wgpu_window"))]
fn ran_out_of_memory(_: wgpu::ErrorScopeGuard) -> bool { false }

impl GpuTextureResource {
    pub(super) fn new_render_target(
        device: &wgpu::Device,
        label: &str,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { _texture: texture, view, width, height, format }
    }

    pub(super) fn from_rgba8_with_format(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        width: u32,
        height: u32,
        rgba8: &[u8],
        format: wgpu::TextureFormat,
        material_mips: bool,
    ) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let mut pixels = rgba8.to_vec();
        pixels.resize(width as usize * height as usize * 4, 255);
        let mut levels = vec![(pixels, width, height)];
        if material_mips {
            while let Some((pixels, width, height)) = levels.last().filter(|(_, width, height)| width.max(height) > &1) {
                levels.push(downsample_rgba8(pixels, *width, *height, format.is_srgb()));
            }
        }
        let levels: Vec<_> = levels.iter().map(|(pixels, width, height)| (&pixels[..], *width, *height)).collect();
        Self::from_levels(device, queue, label, format, &levels)
    }

    /// From `TextureAsset::bc7`, which has all mip levels.
    pub(super) fn from_bc7(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, texture: &TextureAsset, srgb: bool) -> Self {
        let (mut rest, mut width, mut height) = (&texture.bc7[..], texture.width, texture.height);
        let mut levels = Vec::new();
        while !rest.is_empty() {
            let (level, smaller) = rest.split_at(TextureAsset::bc7_len(width, height).min(rest.len()));
            levels.push((level, width, height));
            (rest, width, height) = (smaller, (width / 2).max(1), (height / 2).max(1));
        }
        let format = if srgb { wgpu::TextureFormat::Bc7RgbaUnormSrgb } else { wgpu::TextureFormat::Bc7RgbaUnorm };
        Self::from_levels(device, queue, label, format, &levels)
    }

    /// Creates a texture with these mip levels, largest first. Without memory for the
    /// largest, it starts with a smaller one.
    fn from_levels(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        format: wgpu::TextureFormat,
        mut levels: &[(&[u8], u32, u32)],
    ) -> Self {
        let (block_width, block_height) = format.block_dimensions();
        let block_bytes = format.block_copy_size(None).unwrap_or(4);
        let texture = loop {
            let (_, width, height) = levels[0];
            let scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: levels.len() as u32,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            if !ran_out_of_memory(scope) { break texture; }
            // The first level needs whole blocks.
            let whole = |(_, width, height): &(&[u8], u32, u32)| width % block_width == 0 && height % block_height == 0;
            match levels[1..].iter().position(whole) {
                Some(skipped) => levels = &levels[1 + skipped..],
                None => break texture,
            }
            eprintln!("vetrace_render: the graphics card is out of memory, so `{label}` has {}x{} pixels only", levels[0].1, levels[0].2);
        };
        for (level, (bytes, width, height)) in levels.iter().enumerate() {
            let (columns, rows) = (width.div_ceil(block_width), height.div_ceil(block_height));
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { mip_level: level as u32, ..texture.as_image_copy() },
                bytes,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(columns * block_bytes), rows_per_image: Some(rows) },
                wgpu::Extent3d { width: columns * block_width, height: rows * block_height, depth_or_array_layers: 1 },
            );
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { _texture: texture, view, width: levels[0].1, height: levels[0].2, format }
    }

    pub(super) fn from_rgba16_float(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        width: u32,
        height: u32,
        rgba16f: &[u16],
    ) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let expected_values = width as usize * height as usize * 4;
        assert_eq!(
            rgba16f.len(),
            expected_values,
            "RGBA16F texture data must contain exactly width * height * 4 values",
        );
        let bytes: &[u8] = bytemuck::cast_slice(rgba16f);
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let format = wgpu::TextureFormat::Rgba16Float;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(8 * width),
                rows_per_image: Some(height),
            },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { _texture: texture, view, width, height, format }
    }

    pub(super) fn from_rgba8_srgb(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, width: u32, height: u32, rgba8: &[u8]) -> Self {
        Self::from_rgba8_with_format(device, queue, label, width, height, rgba8, wgpu::TextureFormat::Rgba8UnormSrgb, false)
    }

    pub(super) fn from_rgba8_linear(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, width: u32, height: u32, rgba8: &[u8]) -> Self {
        Self::from_rgba8_with_format(device, queue, label, width, height, rgba8, wgpu::TextureFormat::Rgba8Unorm, false)
    }
}
