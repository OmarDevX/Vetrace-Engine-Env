//! CPU-side scene translation: engine frame data to GPU tables.

mod environment;
mod geometry;
mod gpu_types;
mod lights;
mod motion;
mod objects;
mod textures;

pub(crate) use environment::EnvironmentMaps;
pub(crate) use geometry::{GeometryRequest, GeometryStore};
pub(crate) use gpu_types::{GpuGlobals, GpuInstance, GpuLight, GpuMotion, GpuResolve};
pub(crate) use lights::{collect_lights, fallback_sun, EmissiveList};
pub(crate) use motion::MotionHistory;
pub(crate) use objects::{collect_objects, instance_transform, sprite_on_top, triangle_count, SceneObject};
pub(crate) use textures::TextureTable;

/// FNV-1a over 8-byte words. Only used to notice that a frame changed.
#[derive(Clone, Copy)]
pub(crate) struct Signature(u64);

impl Signature {
    pub(crate) fn new() -> Self { Self(0xcbf29ce484222325) }

    pub(crate) fn mix(&mut self, value: u64) {
        self.0 = (self.0 ^ value).wrapping_mul(0x100000001b3);
        self.0 ^= self.0 >> 29;
    }

    pub(crate) fn mix_bytes(&mut self, bytes: &[u8]) {
        let mut words = bytes.chunks_exact(8);
        for word in &mut words {
            self.mix(u64::from_le_bytes(word.try_into().unwrap_or_default()));
        }
        for byte in words.remainder() {
            self.mix(*byte as u64);
        }
        self.mix(bytes.len() as u64);
    }

    pub(crate) fn finish(self) -> u64 { self.0 }
}
