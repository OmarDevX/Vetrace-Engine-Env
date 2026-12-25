use glam::Vec3;
use rayon::prelude::*;

/// Precomputed values between 0 and 1 in both directions, with everything
/// between them interpolated.
pub(crate) struct Table<const N: usize> {
    width: usize,
    height: usize,
    values: Vec<[Vec3; N]>,
}

impl<const N: usize> Table<N> {
    pub fn new(width: usize, height: usize, value: impl Fn(f32, f32) -> [Vec3; N] + Sync) -> Self {
        let values = (0..width * height)
            .into_par_iter()
            .with_min_len(64)
            .map(|index| {
                let (x, y) = (index % width, index / width);
                value(x as f32 / (width - 1) as f32, y as f32 / (height - 1) as f32)
            })
            .collect();
        Self { width, height, values }
    }

    pub fn at(&self, x: f32, y: f32) -> [Vec3; N] {
        let x = x.clamp(0.0, 1.0) * (self.width - 1) as f32;
        let y = y.clamp(0.0, 1.0) * (self.height - 1) as f32;
        let left = (x as usize).min(self.width - 2);
        let row = (y as usize).min(self.height - 2) * self.width;
        let (x, y) = (x - left as f32, y - (row / self.width) as f32);
        let corners = [
            (&self.values[row + left], (1.0 - x) * (1.0 - y)),
            (&self.values[row + left + 1], x * (1.0 - y)),
            (&self.values[row + self.width + left], (1.0 - x) * y),
            (&self.values[row + self.width + left + 1], x * y),
        ];
        std::array::from_fn(|n| corners.iter().map(|(values, weight)| values[n] * *weight).sum())
    }
}
