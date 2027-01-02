//! Room for the light that surfaces remember, for `light_cache.wgsl`.

use vetrace_render::extension::wgpu;

use crate::path_tracer::storage_buffer;

/// About half a million cells of 20 bytes. A large courtyard takes a twentieth of them, a
/// forest most.
const CELLS: u64 = 1 << 19;
/// Share kept from the previous frame: about half a second's worth at 60 fps.
const KEPT: f32 = 0.97;
/// The same while lights change.
const KEPT_IN_CHANGE: f32 = 0.8;
/// Frames until all of [`KEPT`] is kept again.
const SETTLING: f32 = 60.0;

pub(crate) struct LightCache {
    /// Made when they are first wanted.
    cells: Option<wgpu::Buffer>,
    /// Stands in for them.
    none: wgpu::Buffer,
    /// How new the light in the cells is, 0 to 1. What they learn first lacks the light
    /// that bounces more often than paths do, and has to go soon.
    fresh: f32,
}

impl LightCache {
    pub fn new(device: &wgpu::Device) -> Self {
        Self { cells: None, none: storage_buffer(device, "vetrace_raytracing no light cache", 16), fresh: 1.0 }
    }

    pub fn cells(&self) -> &wgpu::Buffer { self.cells.as_ref().unwrap_or(&self.none) }
    pub fn active(&self) -> bool { self.cells.is_some() }
    pub fn groups(&self) -> u32 { CELLS.div_ceil(64) as u32 }

    /// Makes or frees the cells. Returns whether that replaced the buffer.
    pub fn set_active(&mut self, device: &wgpu::Device, active: bool) -> bool {
        if active == self.active() { return false; }
        self.fresh = 1.0;
        self.cells = active.then(|| storage_buffer(device, "vetrace_raytracing light cache", CELLS * 20));
        true
    }

    /// How much to keep in this frame, when `change` of the light in the scene came or
    /// went. After most of it has, next to nothing: what is left would mix with what is
    /// learned anew.
    pub fn kept(&mut self, changed: bool, change: f32) -> f32 {
        let change = change.clamp(0.0, 1.0);
        self.fresh = (self.fresh - 1.0 / SETTLING).max(change);
        if changed { return KEPT_IN_CHANGE * (1.0 - change).powi(3); }
        KEPT + (KEPT_IN_CHANGE - KEPT) * self.fresh
    }
}
