use std::f32::consts::TAU;

use glam::{Quat, Vec3};

/// Small, fast generator (SplitMix64). An emitter seeds its own, so an effect
/// looks the same every time it is replayed from the start.
#[derive(Clone, Debug)]
pub(crate) struct Random(u64);

impl Random {
    pub(crate) fn new(seed: u64) -> Self { Self(seed) }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    /// From 0 up to but not including 1.
    pub(crate) fn unit(&mut self) -> f32 { (self.next() >> 40) as f32 / (1_u64 << 24) as f32 }

    pub(crate) fn between(&mut self, low: f32, high: f32) -> f32 { low + (high - low) * self.unit() }

    /// From -1 to 1.
    pub(crate) fn signed(&mut self) -> f32 { self.between(-1.0, 1.0) }

    /// Evenly spread over the directions within `angle` radians of `axis`.
    pub(crate) fn direction(&mut self, axis: Vec3, angle: f32) -> Vec3 {
        let cos = self.between(angle.cos(), 1.0);
        let sin = (1.0 - cos * cos).max(0.0).sqrt();
        let (y, x) = self.between(0.0, TAU).sin_cos();
        Quat::from_rotation_arc(Vec3::Z, axis) * Vec3::new(x * sin, y * sin, cos)
    }

    /// Evenly spread inside a ball of radius 1.
    pub(crate) fn in_ball(&mut self) -> Vec3 {
        self.direction(Vec3::Z, std::f32::consts::PI) * self.unit().cbrt()
    }

    /// Evenly spread over a disc of radius 1 that faces +Y.
    pub(crate) fn on_disc(&mut self) -> Vec3 {
        let radius = self.unit().sqrt();
        let (z, x) = self.between(0.0, TAU).sin_cos();
        Vec3::new(x * radius, 0.0, z * radius)
    }
}
