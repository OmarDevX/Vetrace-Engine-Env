//! Room for the light that surfaces remember, for `light_cache.wgsl`.

use vetrace_render::extension::wgpu;

use crate::path_tracer::storage_buffer;

/// About half a million cells of 20 bytes. Twenty times what a large courtyard takes.
const CELLS: u64 = 1 << 19;
/// Share kept from the previous frame: about half a second's worth at 60 fps.
const KEPT: f32 = 0.97;
/// The same while lights change.
const KEPT_IN_CHANGE: f32 = 0.8;

pub(crate) struct LightCache {
    /// Made when they are first wanted.
    cells: Option<wgpu::Buffer>,
    /// Stands in for them.
    none: wgpu::Buffer,
}

impl LightCache {
    pub fn new(device: &wgpu::Device) -> Self {
        Self { cells: None, none: storage_buffer(device, "vetrace_raytracing no light cache", 16) }
    }

    pub fn cells(&self) -> &wgpu::Buffer { self.cells.as_ref().unwrap_or(&self.none) }
    pub fn active(&self) -> bool { self.cells.is_some() }
    pub fn groups(&self) -> u32 { CELLS.div_ceil(64) as u32 }

    /// Makes or frees the cells. Returns whether that replaced the buffer.
    pub fn set_active(&mut self, device: &wgpu::Device, active: bool) -> bool {
        if active == self.active() { return false; }
        self.cells = active.then(|| storage_buffer(device, "vetrace_raytracing light cache", CELLS * 20));
        true
    }
}

/// How much to keep when `change` of the light in the scene came or went. After most of
/// it has, next to nothing: what is left would mix with what is learned anew.
pub(crate) fn kept(changed: bool, change: f32) -> f32 {
    if changed { KEPT_IN_CHANGE * (1.0 - change.clamp(0.0, 1.0)).powi(3) } else { KEPT }
}
