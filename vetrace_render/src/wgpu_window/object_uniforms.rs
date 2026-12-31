use std::ops::Range;

use super::*;

/// Objects in one buffer.
const ROOMS: usize = 256;

/// What the shaders know of each object. Hundreds of objects share a buffer, because an
/// upload for each of them would take longer than everything else that is done for it.
pub(in crate::wgpu_window) struct ObjectUniforms {
    /// Bytes from one object to the next.
    stride: usize,
    buffers: Vec<SharedBuffer>,
    free: Vec<usize>,
    /// Free after the next upload, since what is drawn before that may still use them.
    leaving: Vec<usize>,
}

struct SharedBuffer {
    buffer: wgpu::Buffer,
    bytes: Vec<u8>,
    changed: Range<usize>,
}

impl ObjectUniforms {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let stride = size_of::<CustomShaderUniform>().next_multiple_of(device.limits().min_uniform_buffer_offset_alignment as usize);
        Self { stride, buffers: Vec::new(), free: Vec::new(), leaving: Vec::new() }
    }

    /// Finds room for one more object.
    pub(super) fn add(&mut self, device: &wgpu::Device, uniform: &CustomShaderUniform) -> usize {
        if self.free.is_empty() {
            let first = self.buffers.len() * ROOMS;
            self.free.extend((first..first + ROOMS).rev());
            let size = self.stride * ROOMS;
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vetrace object uniforms"),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.buffers.push(SharedBuffer { buffer, bytes: vec![0; size], changed: 0..0 });
        }
        let room = self.free.pop().expect("rooms were just added");
        self.set(room, uniform);
        room
    }

    pub(super) fn set(&mut self, room: usize, uniform: &CustomShaderUniform) {
        let shared = &mut self.buffers[room / ROOMS];
        let first = room % ROOMS * self.stride;
        let place = first..first + size_of::<CustomShaderUniform>();
        let bytes = &mut shared.bytes[place.clone()];
        if bytes == bytemuck::bytes_of(uniform) { return; }
        bytes.copy_from_slice(bytemuck::bytes_of(uniform));
        let changed = &shared.changed;
        shared.changed = if changed.is_empty() { place } else { changed.start.min(place.start)..changed.end.max(place.end) };
    }

    pub(super) fn remove(&mut self, room: usize) { self.leaving.push(room); }

    pub(super) fn binding(&self, room: usize) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: &self.buffers[room / ROOMS].buffer,
            offset: (room % ROOMS * self.stride) as u64,
            size: wgpu::BufferSize::new(size_of::<CustomShaderUniform>() as u64),
        })
    }

    /// Sends what has changed, before the frame that draws with it is submitted.
    pub(super) fn upload(&mut self, queue: &wgpu::Queue) {
        for shared in self.buffers.iter_mut().filter(|shared| !shared.changed.is_empty()) {
            let changed = std::mem::take(&mut shared.changed);
            queue.write_buffer(&shared.buffer, changed.start as u64, &shared.bytes[changed]);
        }
        self.free.append(&mut self.leaving);
    }

    pub(super) fn size(&self) -> u64 { self.buffers.iter().map(|shared| shared.bytes.len() as u64).sum() }
}
