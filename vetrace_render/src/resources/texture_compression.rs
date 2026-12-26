//! Smaller copies of pictures, and large ones in a quarter of the memory.

use std::borrow::Cow;
use std::sync::LazyLock;

use super::TextureAsset;

/// Size from which pictures of models are compressed. Few smaller ones take much memory.
#[cfg(feature = "gltf_loader")]
const LARGE: u32 = 1024;

static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|value| {
        let value = value as f32 / 255.0;
        if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    })
});

static SRGB: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let encode = |value: u32| {
        let value = value as f32 / 65535.0;
        let encoded = if value <= 0.0031308 { value * 12.92 } else { 1.055 * value.powf(1.0 / 2.4) - 0.055 };
        (encoded * 255.0).round() as u8
    };
    (0..=65535).map(encode).collect()
});

/// The next mip level, averaged in linear light for colours (`srgb`).
pub(crate) fn downsample_rgba8(src: &[u8], width: u32, height: u32, srgb: bool) -> (Vec<u8>, u32, u32) {
    let (dw, dh) = ((width / 2).max(1), (height / 2).max(1));
    let (w, h, tw, th) = (width as usize, height as usize, dw as usize, dh as usize);
    let (linear, encoded) = (&*LINEAR, &*SRGB);
    let mut dst = Vec::with_capacity(tw * th * 4);
    if width % 2 == 0 && height % 2 == 0 {
        for y in 0..th {
            let (upper, lower) = src[2 * y * w * 4..].split_at(w * 4);
            for (a, b) in upper.chunks_exact(8).zip(lower.chunks_exact(8)) {
                for c in 0..4 {
                    let four = [a[c], a[c + 4], b[c], b[c + 4]];
                    dst.push(if srgb && c < 3 {
                        let sum: f32 = four.iter().map(|value| linear[*value as usize]).sum();
                        encoded[(sum * (65535.0 / 4.0) + 0.5) as usize]
                    } else {
                        ((four.iter().map(|value| *value as u32).sum::<u32>() + 2) / 4) as u8
                    });
                }
            }
        }
        return (dst, dw, dh);
    }
    // Area box filter. Rational texel footprints preserve the last row and column for
    // odd sizes, and match the GPU's floor-halved mip extents.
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
                        sum[c] += weight * if srgb && c < 3 { linear[value] } else { value as f32 };
                    }
                }
            }
            for (c, value) in sum.into_iter().enumerate() {
                let average = value / total;
                dst.push(if srgb && c < 3 { encoded[(average * 65535.0 + 0.5) as usize] } else { average.round() as u8 });
            }
        }
    }
    (dst, dw, dh)
}

impl TextureAsset {
    /// Bytes of `bc7` that a mip level of this size takes.
    pub(crate) fn bc7_len(width: u32, height: u32) -> usize { width.div_ceil(4) as usize * height.div_ceil(4) as usize * 16 }

    /// Moves a large picture from `rgba8` to `bc7`, with all its mip levels. `srgb` is for
    /// colours, unlike data such as normals.
    #[cfg(feature = "gltf_loader")]
    pub fn compressed(mut self, srgb: bool) -> Self {
        use pnblock::{bc7::{Encoder, Settings}, Effort, Pixels};

        let (mut width, mut height) = (self.width, self.height);
        // Graphics cards want whole blocks.
        let fits = width % 4 == 0 && height % 4 == 0 && self.rgba8.len() == width as usize * height as usize * 4;
        if !fits || width.max(height) < LARGE { return self; }
        let encoder = Encoder::new(Settings::new(Effort::Faster));
        let mut pixels = std::mem::take(&mut self.rgba8);
        loop {
            let start = self.bc7.len();
            self.bc7.resize(start + Self::bc7_len(width, height), 0);
            let level = Pixels::rgba8(&pixels, width, height, width as usize * 4);
            encoder.encode(level, &mut self.bc7[start..]).expect("both buffers have the size of the level");
            if width.max(height) == 1 { return self; }
            (pixels, width, height) = downsample_rgba8(&pixels, width, height, srgb);
        }
    }

    /// Its largest mip level, for graphics cards that can't read `bc7`.
    pub(crate) fn pixels(&self) -> Cow<'_, [u8]> {
        #[cfg(feature = "gltf_loader")]
        if !self.bc7.is_empty() {
            use pnblock::{Format, PixelFormat, PixelsMut};

            let (width, height, stride) = (self.width, self.height, self.width as usize * 4);
            let mut pixels = vec![255; stride * height as usize];
            let out = PixelsMut::new(&mut pixels, width, height, stride, PixelFormat::Rgba8);
            if let Err(error) = pnblock::decode(Format::Bc7, &self.bc7[..Self::bc7_len(width, height)], out) {
                eprintln!("vetrace_render: could not unpack the texture `{}`: {error}", self.name);
            }
            return Cow::Owned(pixels);
        }
        Cow::Borrowed(&self.rgba8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_rgb_averages_in_linear_light_but_alpha_stays_linear() {
        let src = [0, 0, 0, 64, 255, 255, 255, 192];
        assert_eq!(downsample_rgba8(&src, 2, 1, true), (vec![188, 188, 188, 128], 1, 1));
        assert_eq!(downsample_rgba8(&src, 2, 1, false), (vec![128, 128, 128, 128], 1, 1));
        let twice = [src, src].concat();
        assert_eq!(downsample_rgba8(&twice, 2, 2, true), (vec![188, 188, 188, 128], 1, 1));
        assert_eq!(downsample_rgba8(&twice, 2, 2, false), (vec![128, 128, 128, 128], 1, 1));
    }

    #[test]
    fn colours_survive_being_averaged_with_themselves() {
        for value in 0..=255 {
            let level = downsample_rgba8(&[value; 2 * 2 * 4], 2, 2, true).0;
            assert_eq!(level, vec![value; 4]);
        }
    }

    #[test]
    fn non_power_of_two_does_not_drop_edge_texels() {
        let mut src = [0; 5 * 3 * 4];
        src[14 * 4] = 255;
        let (first, w, h) = downsample_rgba8(&src, 5, 3, false);
        assert_eq!((w, h), (2, 1));
        assert_eq!(first[0], 0);
        assert_eq!(first[4], 34);
        assert_eq!(downsample_rgba8(&first, w, h, false), (vec![17, 0, 0, 0], 1, 1));
    }

    #[cfg(feature = "gltf_loader")]
    #[test]
    fn large_pictures_look_the_same_in_a_quarter_of_the_memory() {
        let picture = |width: u32, height: u32| {
            let pixel = |i: u32| {
                let (x, y) = ((i % width) as f32 / 40.0, (i / width) as f32 / 25.0);
                [x.sin(), y.cos(), (x + y).sin(), (x * 0.3).cos()].map(|value| (value * 100.0 + 128.0) as u8)
            };
            TextureAsset { width, height, rgba8: (0..width * height).flat_map(pixel).collect(), ..TextureAsset::default() }
        };
        let plain = picture(1024, 512);
        let compressed = plain.clone().compressed(false);
        assert!(compressed.rgba8.is_empty());
        assert!(compressed.bc7.len() * 3 - 200 < plain.rgba8.len(), "{}", compressed.bc7.len());
        let worst = plain.rgba8.iter().zip(&*compressed.pixels()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(worst < 8, "{worst}");
        for (width, height) in [(512, 512), (1030, 1024)] {
            let plain = picture(width, height);
            assert_eq!(plain.clone().compressed(true).pixels(), plain.rgba8);
        }
    }
}
