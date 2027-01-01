use super::*;

/// Passes that fit in one frame.
#[cfg(feature = "profiler")]
const MOST_PASSES: u32 = 128;

#[cfg(feature = "profiler")]
pub(super) struct GpuTimestampProfiler {
    query_set: wgpu::QuerySet,
    resolve_buffer: wgpu::Buffer,
    readback_buffer: wgpu::Buffer,
    timestamp_period_ns: f32,
    active: bool,
    /// Of this frame's passes, with two timestamps each.
    names: std::cell::RefCell<Vec<String>>,
    submitted: Option<Vec<String>>,
    pending: Option<GpuTimestampPending>,
    /// What each pass took when last measured, since results only come every few frames.
    latest: Vec<(String, Duration)>,
}

#[cfg(feature = "profiler")]
struct GpuTimestampPending {
    names: Vec<String>,
    receiver: std::sync::mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>,
}

#[cfg(feature = "profiler")]
fn timestamp_bytes(names: &[String]) -> u64 { names.len() as u64 * 2 * wgpu::QUERY_SIZE as u64 }

#[cfg(feature = "profiler")]
impl GpuTimestampProfiler {
    pub(super) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("vetrace profiler gpu timestamp queries"),
            ty: wgpu::QueryType::Timestamp,
            count: 2 * MOST_PASSES,
        });
        let buffer = |label, usage| device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: 2 * MOST_PASSES as u64 * wgpu::QUERY_SIZE as u64,
            usage,
            mapped_at_creation: false,
        });
        Self {
            query_set,
            resolve_buffer: buffer("vetrace profiler gpu timestamp resolve buffer", wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            readback_buffer: buffer("vetrace profiler gpu timestamp readback buffer", wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST),
            timestamp_period_ns: queue.get_timestamp_period(),
            active: false,
            names: Default::default(),
            submitted: None,
            pending: None,
            latest: Vec::new(),
        }
    }

    pub(super) fn begin_frame(&mut self, device: &wgpu::Device) {
        self.poll_results(device);
        for (name, duration) in &self.latest { vetrace_profiler::record_timing(name, *duration); }
        self.names.get_mut().clear();
        self.active = self.pending.is_none() && self.submitted.is_none();
        vetrace_profiler::record_counter("wgpu.gpu.timestamp_queries_enabled", 1.0, "");
        vetrace_profiler::record_counter("wgpu.gpu.timestamp_period_ns", self.timestamp_period_ns as f64, "ns");
    }

    fn time_pass(&self, label: &str) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let mut names = self.names.borrow_mut();
        let start = 2 * names.len() as u32;
        if !self.active || start >= 2 * MOST_PASSES { return None; }
        // One name for all passes of an effect.
        let name = label.trim_start_matches("vetrace ").trim_start_matches("post-process pass: ").trim_start_matches("vetrace_").replace('_', " ");
        names.push(format!("wgpu.gpu.{name}"));
        Some(wgpu::RenderPassTimestampWrites {
            query_set: &self.query_set,
            beginning_of_pass_write_index: Some(start),
            end_of_pass_write_index: Some(start + 1),
        })
    }

    pub(super) fn finish_encoder(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let names = std::mem::take(self.names.get_mut());
        if names.is_empty() { return; }
        encoder.resolve_query_set(&self.query_set, 0..2 * names.len() as u32, &self.resolve_buffer, 0);
        encoder.copy_buffer_to_buffer(&self.resolve_buffer, 0, &self.readback_buffer, 0, timestamp_bytes(&names));
        self.submitted = Some(names);
    }

    pub(super) fn after_submit(&mut self) {
        let Some(names) = self.submitted.take() else { return; };
        let (sender, receiver) = std::sync::mpsc::channel();
        self.readback_buffer
            .slice(0..timestamp_bytes(&names))
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.pending = Some(GpuTimestampPending { names, receiver });
    }

    fn poll_results(&mut self, device: &wgpu::Device) {
        let Some(pending) = self.pending.as_ref() else { return; };
        let _ = device.poll(wgpu::PollType::Poll);
        let result = pending.receiver.try_recv();
        if matches!(result, Err(std::sync::mpsc::TryRecvError::Empty)) { return; }
        let Some(pending) = self.pending.take() else { return; };
        if !matches!(result, Ok(Ok(()))) {
            vetrace_profiler::record_counter("wgpu.gpu.timestamp_readback_failed", 1.0, "");
            return;
        }
        if let Ok(mapped) = self.readback_buffer.slice(0..timestamp_bytes(&pending.names)).get_mapped_range() {
            let ticks: &[u64] = bytemuck::cast_slice(&mapped);
            self.latest = pending
                .names
                .into_iter()
                .zip(ticks.chunks_exact(2))
                .map(|(name, pass)| {
                    let elapsed = pass[1].saturating_sub(pass[0]) as f64 * self.timestamp_period_ns as f64;
                    (name, Duration::from_nanos(elapsed as u64))
                })
                .collect();
        }
        self.readback_buffer.unmap();
    }
}

impl WgpuRenderer {
    /// For a pass that the profiler should time. It shows the label.
    pub(super) fn gpu_timer(&self, label: &str) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        #[cfg(feature = "profiler")]
        return self.optional.gpu_timestamp_profiler.as_ref()?.time_pass(label);
        #[cfg(not(feature = "profiler"))]
        {
            let _ = label;
            None
        }
    }
}

/// A real WGPU/GPU render target. It uses winit for window/events and WGPU for
/// presentation/rasterization. There is no SDL software drawing in this path.
#[cfg(not(all(feature = "egui_render", feature = "profiler", feature = "wgpu_window")))]
pub(super) struct DetachedProfilerWindow;

