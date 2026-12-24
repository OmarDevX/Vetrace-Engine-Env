use super::*;

// Uploaded material texture resource and sampler.

pub(super) struct GpuTextureResource {
    pub(super) _texture: wgpu::Texture,
    pub(super) view: wgpu::TextureView,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) format: wgpu::TextureFormat,
}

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
        let expected_len = width as usize * height as usize * 4;
        let mut pixels = vec![255_u8; expected_len];
        let copy_len = rgba8.len().min(expected_len);
        pixels[..copy_len].copy_from_slice(&rgba8[..copy_len]);
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let mip_level_count = if material_mips { width.max(height).ilog2() + 1 } else { 1 };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let srgb = format == wgpu::TextureFormat::Rgba8UnormSrgb;
        let srgb_decode = (srgb && mip_level_count > 1).then(|| std::array::from_fn(decode_srgb));
        let (mut mip_width, mut mip_height) = (width, height);
        for level in 0..mip_level_count {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture, mip_level: level,
                    origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All,
                },
                &pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0, bytes_per_row: Some(4 * mip_width),
                    rows_per_image: Some(mip_height),
                },
                wgpu::Extent3d { width: mip_width, height: mip_height, depth_or_array_layers: 1 },
            );
            if level + 1 < mip_level_count {
                (pixels, mip_width, mip_height) =
                    downsample_rgba8(&pixels, mip_width, mip_height, srgb_decode.as_ref());
            }
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { _texture: texture, view, width, height, format }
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

fn decode_srgb(index: usize) -> f32 {
    let value = index as f32 / 255.0;
    if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

fn encode_srgb(value: f32) -> u8 {
    let encoded = if value <= 0.0031308 { value * 12.92 } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round() as u8
}

/// Area box filter. Rational texel footprints preserve the last row/column
/// for odd dimensions and match the GPU's floor-halved mip extents.
fn downsample_rgba8(src: &[u8], width: u32, height: u32, srgb: Option<&[f32; 256]>) -> (Vec<u8>, u32, u32) {
    let (dw, dh) = ((width / 2).max(1), (height / 2).max(1));
    let (w, h, tw, th) = (width as usize, height as usize, dw as usize, dh as usize);
    let mut dst = Vec::with_capacity(tw * th * 4);
    let total = (w * h) as f32;
    for y in 0..th {
        let (y0, y1) = (y * h, (y + 1) * h);
        for x in 0..tw {
            let (x0, x1) = (x * w, (x + 1) * w);
            let mut sum = [0.0_f32; 4];
            for sy in y0 / th..y1.div_ceil(th) {
                let wy = y1.min((sy + 1) * th) - y0.max(sy * th);
                for sx in x0 / tw..x1.div_ceil(tw) {
                    let wx = x1.min((sx + 1) * tw) - x0.max(sx * tw);
                    let weight = (wx * wy) as f32;
                    let base = (sy * w + sx) * 4;
                    for c in 0..4 {
                        let value = src[base + c] as usize;
                        sum[c] += weight * match srgb {
                            Some(table) if c < 3 => table[value],
                            _ => value as f32,
                        };
                    }
                }
            }
            for (c, value) in sum.into_iter().enumerate() {
                let average = value / total;
                dst.push(if srgb.is_some() && c < 3 { encode_srgb(average) } else { average.round() as u8 });
            }
        }
    }
    (dst, dw, dh)
}

#[cfg(test)]
mod mip_tests {
    use super::*;

    #[test]
    fn srgb_rgb_averages_in_linear_light_but_alpha_stays_linear() {
        let srgb = std::array::from_fn(decode_srgb);
        let src = [0, 0, 0, 64, 255, 255, 255, 192];
        assert_eq!(downsample_rgba8(&src, 2, 1, Some(&srgb)), (vec![188, 188, 188, 128], 1, 1));
        assert_eq!(downsample_rgba8(&src, 2, 1, None), (vec![128, 128, 128, 128], 1, 1));
    }

    #[test]
    fn non_power_of_two_does_not_drop_edge_texels() {
        let mut src = [0; 5 * 3 * 4];
        src[14 * 4] = 255;
        let (first, w, h) = downsample_rgba8(&src, 5, 3, None);
        assert_eq!((w, h), (2, 1));
        assert_eq!(first[0], 0);
        assert_eq!(first[4], 34);
        assert_eq!(downsample_rgba8(&first, w, h, None), (vec![17, 0, 0, 0], 1, 1));
    }
}
