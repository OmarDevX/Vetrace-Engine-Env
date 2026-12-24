//! GPU time of the tracer's two passes, read back without stalling.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use vetrace_render::extension::wgpu;

const QUERIES: u32 = 4;
const BYTES: u64 = QUERIES as u64 * wgpu::QUERY_SIZE as u64;

const FREE: u8 = 0;
/// The copy is recorded; it can be mapped once its encoder has been submitted.
const RECORDED: u8 = 1;
const MAPPING: u8 = 2;
const MAPPED: u8 = 3;

struct Readback {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
}

pub(crate) struct GpuTimer {
    queries: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    /// A few, because results arrive some frames late.
    readbacks: [Readback; 3],
    nanoseconds_per_tick: f32,
    pub trace_us: Option<u32>,
    pub resolve_us: Option<u32>,
}

impl GpuTimer {
    /// `None` if `device` was created without timestamp queries.
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) { return None; }
        let buffer = |usage| device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vetrace_raytracing timestamps"),
            size: BYTES,
            usage,
            mapped_at_creation: false,
        });
        Some(Self {
            queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("vetrace_raytracing timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count: QUERIES,
            }),
            resolved: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            readbacks: std::array::from_fn(|_| Readback {
                buffer: buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST),
                state: Arc::new(AtomicU8::new(FREE)),
            }),
            nanoseconds_per_tick: queue.get_timestamp_period(),
            trace_us: None,
            resolve_us: None,
        })
    }

    pub(crate) fn trace_writes(&self) -> wgpu::ComputePassTimestampWrites<'_> {
        wgpu::ComputePassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: Some(0),
            end_of_pass_write_index: Some(1),
        }
    }

    pub(crate) fn resolve_writes(&self) -> wgpu::RenderPassTimestampWrites<'_> {
        wgpu::RenderPassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: Some(2),
            end_of_pass_write_index: Some(3),
        }
    }

    /// Records the copy of this frame's timestamps, if a buffer is free.
    pub(crate) fn read_back(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let Some(readback) = self.readbacks.iter().find(|r| r.state.load(Ordering::Acquire) == FREE) else { return; };
        encoder.resolve_query_set(&self.queries, 0..QUERIES, &self.resolved, 0);
        encoder.copy_buffer_to_buffer(&self.resolved, 0, &readback.buffer, 0, BYTES);
        readback.state.store(RECORDED, Ordering::Release);
    }

    /// Call at the start of a frame, after the previous one was submitted.
    pub(crate) fn collect(&mut self, device: &wgpu::Device) {
        for readback in &self.readbacks {
            if readback.state.load(Ordering::Acquire) == RECORDED {
                readback.state.store(MAPPING, Ordering::Release);
                let state = readback.state.clone();
                readback.buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {
                    state.store(if result.is_ok() { MAPPED } else { FREE }, Ordering::Release);
                });
            }
        }
        // Only runs callbacks that are ready. A failure here is a lost device,
        // which the renderer reports itself.
        let _ = device.poll(wgpu::PollType::Poll);
        for readback in &self.readbacks {
            if readback.state.load(Ordering::Acquire) != MAPPED { continue; }
            if let Ok(mapped) = readback.buffer.slice(..).get_mapped_range() {
                let ticks: &[u64] = bytemuck::cast_slice(&mapped);
                let microseconds = |start: usize| {
                    (ticks[start + 1].saturating_sub(ticks[start]) as f32 * self.nanoseconds_per_tick / 1000.0) as u32
                };
                self.trace_us = Some(microseconds(0));
                self.resolve_us = Some(microseconds(2));
            }
            readback.buffer.unmap();
            readback.state.store(FREE, Ordering::Release);
        }
    }
}
