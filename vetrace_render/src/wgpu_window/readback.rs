use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

const FREE: u8 = 0;
const RECORDED: u8 = 1;
const MAPPING: u8 = 2;
const MAPPED: u8 = 3;

/// Brings small textures of `R32Float` from the graphics card a few frames after they were
/// drawn, without waiting for it. Each has a `Note` of when it was drawn.
pub(crate) struct Readbacks<Note>([Readback<Note>; 3]);

struct Readback<Note> {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
    note: Note,
}

impl<Note: Copy + Default> Readbacks<Note> {
    /// Rows have to have a multiple of 64 pixels, as copies to buffers need.
    pub fn new(device: &wgpu::Device, texture: &wgpu::Texture) -> Self {
        Self(std::array::from_fn(|_| Readback {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vetrace readback"),
                size: (texture.width() * texture.height() * 4) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
            state: Arc::new(AtomicU8::new(FREE)),
            note: Note::default(),
        }))
    }

    /// Whether there is room for another one.
    pub fn has_room(&self) -> bool { self.0.iter().any(|readback| readback.state.load(Ordering::Acquire) == FREE) }

    pub fn record(&mut self, encoder: &mut wgpu::CommandEncoder, texture: &wgpu::Texture, note: Note) {
        let Some(readback) = self.0.iter_mut().find(|readback| readback.state.load(Ordering::Acquire) == FREE) else { return; };
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback.buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(texture.width() * 4), rows_per_image: None },
            },
            texture.size(),
        );
        readback.note = note;
        readback.state.store(RECORDED, Ordering::Release);
    }

    /// What has arrived.
    pub fn take(&mut self, device: &wgpu::Device) -> Vec<(Vec<f32>, Note)> {
        for readback in &self.0 {
            if readback.state.load(Ordering::Acquire) != RECORDED { continue; }
            readback.state.store(MAPPING, Ordering::Release);
            let state = readback.state.clone();
            readback.buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {
                state.store(if result.is_ok() { MAPPED } else { FREE }, Ordering::Release);
            });
        }
        // Only runs callbacks that are ready.
        let _ = device.poll(wgpu::PollType::Poll);
        let mut arrived = Vec::new();
        for readback in &self.0 {
            if readback.state.load(Ordering::Acquire) != MAPPED { continue; }
            if let Ok(mapped) = readback.buffer.slice(..).get_mapped_range() {
                arrived.push((bytemuck::cast_slice(&mapped).to_vec(), readback.note));
            }
            readback.buffer.unmap();
            readback.state.store(FREE, Ordering::Release);
        }
        arrived
    }
}
