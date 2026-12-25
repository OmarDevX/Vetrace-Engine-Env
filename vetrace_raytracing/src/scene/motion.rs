//! Where each object was in the previous frame, for motion vectors.

use std::collections::HashMap;

use vetrace_core::Entity;

use super::gpu_types::GpuMotion;
use super::objects::{instance_transform, SceneObject};

/// An entity and which of its objects this is, in case it has several. TLAS
/// slots are no use as a key, because they shift when objects come and go.
type Key = (Entity, u32);

#[derive(Default)]
pub(crate) struct MotionHistory {
    transforms: HashMap<Key, [f32; 12]>,
    /// Kept to reuse its allocation.
    next: HashMap<Key, [f32; 12]>,
    table: Vec<GpuMotion>,
    scratch: Vec<GpuMotion>,
}

impl MotionHistory {
    /// One entry per object, in TLAS slot order.
    pub(crate) fn table(&self) -> &[GpuMotion] { &self.table }

    pub(crate) fn clear(&mut self) {
        self.transforms.clear();
        self.table.clear();
    }

    /// Records this frame's objects. Returns whether the table changed.
    pub(crate) fn advance(
        &mut self,
        objects: &[SceneObject],
        previous_first_vertex: impl Fn(&SceneObject) -> u32,
    ) -> bool {
        self.next.clear();
        self.scratch.clear();
        for object in objects {
            let current = instance_transform(&object.object_to_world);
            let mut key = (object.entity, 0);
            while self.next.contains_key(&key) { key.1 += 1; }
            self.next.insert(key, current);
            let previous = self.transforms.get(&key).copied().unwrap_or(current);
            let previous_first_vertex = previous_first_vertex(object);
            self.scratch.push(GpuMotion {
                previous_object_to_world: previous,
                previous_first_vertex,
                object_id: object_id(object.entity),
                moved: u32::from(
                    !object.flickers
                        && (previous != current || previous_first_vertex != object.instance.first_vertex),
                ),
                _pad: 0,
            });
        }
        std::mem::swap(&mut self.transforms, &mut self.next);
        let changed = self.scratch != self.table;
        std::mem::swap(&mut self.table, &mut self.scratch);
        changed
    }
}

/// A non-zero 31-bit name for an entity; the G-buffer uses the top bit.
fn object_id(entity: Entity) -> u32 {
    let id = (entity.0 as u32) ^ ((entity.0 >> 32) as u32).wrapping_mul(0x9e37_79b1);
    (id & 0x7fff_ffff).max(1)
}
