//! GPU time of the tracer's passes, read back without stalling.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use vetrace_render::extension::wgpu;

use crate::denoise::DENOISE_PASSES;

/// What path tracing does in turn, for [`crate::RaytracingStats::trace_steps_us`].
pub const TRACE_STEPS: [&str; 8] = [
    "glowing things", "photons", "remembered light", "fog walls", "fog light", "fog soft light", "fog gathering", "paths",
];

/// The steps of path tracing, the denoiser's passes, DLSS, and resolve.
const PASSES: usize = TRACE_STEPS.len() + DENOISE_PASSES.len() + 2;
/// DLSS records its own commands, so it is timed from outside them.
const DLSS: usize = PASSES - 2;
const QUERIES: u32 = 2 * PASSES as u32;
const BYTES: u64 = QUERIES as u64 * wgpu::QUERY_SIZE as u64;

const FREE: u8 = 0;
/// The copy is recorded; it can be mapped once its encoder has been submitted.
const RECORDED: u8 = 1;
const MAPPING: u8 = 2;
const MAPPED: u8 = 3;

struct Readback {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
    denoised: bool,
}

pub(crate) struct GpuTimer {
    queries: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    /// A few, because results arrive some frames late.
    readbacks: [Readback; 3],
    nanoseconds_per_tick: f32,
    pub trace_us: Option<u32>,
    pub trace_steps_us: Option<[u32; TRACE_STEPS.len()]>,
    pub resolve_us: Option<u32>,
    pub denoise_us: Option<[u32; DENOISE_PASSES.len()]>,
    pub dlss_us: Option<u32>,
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
                denoised: false,
            }),
            nanoseconds_per_tick: queue.get_timestamp_period(),
            trace_us: None,
            trace_steps_us: None,
            resolve_us: None,
            denoise_us: None,
            dlss_us: None,
        })
    }

    /// Timestamps for a step of path tracing, or after those for a pass of the denoiser.
    pub(crate) fn compute_writes(&self, pass: usize) -> wgpu::ComputePassTimestampWrites<'_> {
        wgpu::ComputePassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: Some(2 * pass as u32),
            end_of_pass_write_index: Some(2 * pass as u32 + 1),
        }
    }

    /// Writes the timestamp before DLSS's commands, the one after them, or
    /// both when there are none, since all queries must be written.
    pub(crate) fn mark_dlss(&self, encoder: &mut wgpu::CommandEncoder, start: bool, end: bool) {
        encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("vetrace_raytracing DLSS timestamps"),
            timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                query_set: &self.queries,
                beginning_of_pass_write_index: start.then_some(2 * DLSS as u32),
                end_of_pass_write_index: end.then_some(2 * DLSS as u32 + 1),
            }),
        });
    }

    pub(crate) fn resolve_writes(&self) -> wgpu::RenderPassTimestampWrites<'_> {
        wgpu::RenderPassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: Some(QUERIES - 2),
            end_of_pass_write_index: Some(QUERIES - 1),
        }
    }

    /// Records the copy of this frame's timestamps, if a buffer is free.
    pub(crate) fn read_back(&mut self, encoder: &mut wgpu::CommandEncoder, denoised: bool) {
        let Some(readback) = self.readbacks.iter_mut().find(|r| r.state.load(Ordering::Acquire) == FREE) else { return; };
        encoder.resolve_query_set(&self.queries, 0..QUERIES, &self.resolved, 0);
        encoder.copy_buffer_to_buffer(&self.resolved, 0, &readback.buffer, 0, BYTES);
        readback.denoised = denoised;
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
                let between = |first: usize, last: usize| {
                    let elapsed = ticks[2 * last + 1].saturating_sub(ticks[2 * first]);
                    (elapsed as f32 * self.nanoseconds_per_tick / 1000.0) as u32
                };
                let microseconds = |pass: usize| between(pass, pass);
                self.trace_us = Some(between(0, TRACE_STEPS.len() - 1));
                self.trace_steps_us = Some(std::array::from_fn(microseconds));
                self.resolve_us = Some(microseconds(PASSES - 1));
                self.denoise_us = readback.denoised.then(|| std::array::from_fn(|i| microseconds(TRACE_STEPS.len() + i)));
                self.dlss_us = Some(microseconds(DLSS)).filter(|us| *us > 0);
            }
            readback.buffer.unmap();
            readback.state.store(FREE, Ordering::Release);
        }
    }
}
