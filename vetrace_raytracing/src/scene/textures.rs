use std::collections::HashMap;

use vetrace_render::extension::wgpu;
use vetrace_render::TextureHandle;

use crate::path_tracer::SceneResources;

/// Assigns material textures to slots in one bindless array.
pub(crate) struct TextureTable {
    slots: HashMap<(u64, bool), i32>,
    views: Vec<wgpu::TextureView>,
    capacity: usize,
    warned: bool,
}

impl TextureTable {
    pub(crate) fn new(capacity: u32) -> Self {
        Self { slots: HashMap::new(), views: Vec::new(), capacity: capacity as usize, warned: false }
    }

    pub(crate) fn begin_frame(&mut self) {
        self.slots.clear();
        self.views.clear();
    }

    /// Slot for a texture, or -1 to use the material's plain factors.
    pub(crate) fn slot(
        &mut self,
        resources: &mut impl SceneResources,
        handle: Option<TextureHandle>,
        srgb: bool,
    ) -> i32 {
        let Some(handle) = handle else { return -1; };
        if let Some(slot) = self.slots.get(&(handle.0, srgb)) { return *slot; }
        if self.views.len() >= self.capacity {
            if !std::mem::replace(&mut self.warned, true) {
                eprintln!(
                    "vetrace_raytracing: more than {} material textures; the rest are ignored. Raise it with RaytracingPlugin::with_max_textures",
                    self.capacity
                );
            }
            return -1;
        }
        let slot = match resources.texture(handle, srgb) {
            Some(view) => {
                self.views.push(view);
                self.views.len() as i32 - 1
            }
            None => -1,
        };
        self.slots.insert((handle.0, srgb), slot);
        slot
    }

    pub(crate) fn views(&self) -> &[wgpu::TextureView] { &self.views }
}
