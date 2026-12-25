use glam::Vec3;
use half::f16;
use rayon::prelude::*;
use vetrace_render::CubemapAsset;

use crate::scattering::Sky;

/// What the renderer stores a sky as.
const FACE_SIZE: usize = 256;
const LAST_LEVEL: usize = FACE_SIZE.ilog2() as usize;
/// The level from which blurry reflections are computed.
const SHARP_LEVEL: usize = 4;

/// Paints a sky, and smaller versions of it for ever rougher reflections. The last
/// has the light that a matt surface sees in each direction.
pub(crate) fn paint(sky: &Sky<'_>, sunlight: Vec3, night: Vec3) -> CubemapAsset {
    let blur = 2.0 / FACE_SIZE as f32;
    let mut levels = vec![texels(FACE_SIZE, |direction| sky.radiance(direction, blur) * sunlight + night)];
    for level in 1..=LAST_LEVEL {
        let size = FACE_SIZE >> level;
        let next = match level {
            ..=SHARP_LEVEL => halve(&levels[level - 1], size * 2),
            _ => blurred(&levels[SHARP_LEVEL], size, level as f32 / LAST_LEVEL as f32),
        };
        levels.push(next);
    }
    let levels = levels.iter().map(|level| half_floats(level)).collect();
    CubemapAsset::from_prefiltered_rgba16f_mips("atmosphere", FACE_SIZE as u32, levels)
        .expect("levels have the sizes of a cubemap")
}

/// The colours of all six faces, one after the other.
fn texels(size: usize, color: impl Fn(Vec3) -> Vec3 + Sync) -> Vec<Vec3> {
    (0..6 * size * size)
        .into_par_iter()
        .with_min_len(256)
        .map(|index| color(direction(index, size)))
        .collect()
}

fn direction(index: usize, size: usize) -> Vec3 {
    let at = |index: usize| (index as f32 + 0.5) * 2.0 / size as f32 - 1.0;
    let (u, v) = (at(index % size), at(index / size % size));
    match index / (size * size) {
        0 => Vec3::new(1.0, -v, -u),
        1 => Vec3::new(-1.0, -v, u),
        2 => Vec3::new(u, 1.0, v),
        3 => Vec3::new(u, -1.0, -v),
        4 => Vec3::new(u, -v, 1.0),
        _ => Vec3::new(-u, -v, -1.0),
    }
    .normalize()
}

/// The same faces at half of their `size`.
fn halve(level: &[Vec3], size: usize) -> Vec<Vec3> {
    let half = size / 2;
    (0..6 * half * half)
        .map(|index| {
            let (x, y, face) = (index % half * 2, index / half % half * 2, index / (half * half));
            let first = (face * size + y) * size + x;
            (level[first] + level[first + 1] + level[first + size] + level[first + size + 1]) * 0.25
        })
        .collect()
}

/// What a surface of some roughness mirrors when seen from straight ahead.
fn blurred(sharp: &[Vec3], size: usize, roughness: f32) -> Vec<Vec3> {
    let sharp_size = FACE_SIZE >> SHARP_LEVEL;
    let lights: Vec<(Vec3, Vec3)> = sharp
        .iter()
        .enumerate()
        .map(|(index, color)| (direction(index, sharp_size), *color))
        .collect();
    // Texels in the corners of a face cover less of the sky.
    let coverage = |light: Vec3| light.abs().max_element().powi(3);
    let alpha_squared = roughness.powi(4);
    texels(size, |normal| {
        let mut sum = Vec3::ZERO;
        let mut total = 0.0;
        for &(light, color) in &lights {
            let cosine = normal.dot(light);
            if cosine <= 0.0 { continue; }
            // Of the direction halfway between the two: GGX, as in the materials.
            let halfway_squared = (1.0 + cosine) * 0.5;
            let spread = halfway_squared * (alpha_squared - 1.0) + 1.0;
            let weight = cosine * alpha_squared / (spread * spread) * coverage(light);
            sum += color * weight;
            total += weight;
        }
        sum / total.max(1.0e-9)
    })
}

fn half_floats(level: &[Vec3]) -> Vec<u16> {
    let half = |value: f32| f16::from_f32(value.clamp(0.0, 60_000.0)).to_bits();
    level.iter().flat_map(|color| [half(color.x), half(color.y), half(color.z), half(1.0)]).collect()
}
