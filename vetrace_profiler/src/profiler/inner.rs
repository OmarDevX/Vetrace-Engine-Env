#[derive(Default)]
struct TimingAccum {
    calls: u32,
    total: Duration,
    max: Duration,
}

impl TimingAccum {
    fn add(&mut self, duration: Duration) {
        self.calls = self.calls.saturating_add(1);
        self.total += duration;
        self.max = self.max.max(duration);
    }
}

struct ProfilerInner {
    config: ProfilerConfig,
    frame_start: Option<Instant>,
    frame_times: VecDeque<Duration>,
    current_timings: HashMap<String, TimingAccum>,
    rolling_totals: HashMap<String, VecDeque<Duration>>,
    counters: HashMap<String, ProfileCounter>,
    /// This frame's spans, their names, and each node's recent frames.
    spans: Vec<Span>,
    names: Vec<String>,
    name_ids: HashMap<String, u32>,
    frame_thread: std::thread::ThreadId,
    node_history: HashMap<Vec<u32>, VecDeque<NodeFrame>>,
    process_sampler: ProcessSampler,
    report: ProfilerReport,
}

impl ProfilerInner {
    fn new(config: ProfilerConfig) -> Self {
        Self {
            config,
            frame_start: None,
            frame_times: VecDeque::new(),
            current_timings: HashMap::new(),
            rolling_totals: HashMap::new(),
            counters: HashMap::new(),
            spans: Vec::new(),
            names: Vec::new(),
            name_ids: HashMap::new(),
            frame_thread: std::thread::current().id(),
            node_history: HashMap::new(),
            process_sampler: ProcessSampler::default(),
            report: ProfilerReport {
                notes: profiler_notes(),
                ..ProfilerReport::default()
            },
        }
    }

    fn begin_frame(&mut self) {
        if !self.config.enabled { return; }
        self.frame_start = Some(Instant::now());
        self.current_timings.clear();
        self.spans.clear();
        self.frame_thread = std::thread::current().id();
    }

    fn end_frame(&mut self) {
        if !self.config.enabled { return; }
        let frame_time = self.frame_start.take().map(|start| start.elapsed()).unwrap_or_default();
        self.frame_times.push_back(frame_time);
        trim_deque(&mut self.frame_times, self.config.history_frames.max(1));

        let mut timings = Vec::with_capacity(self.current_timings.len());
        for (name, accum) in &self.current_timings {
            let rolling = self.rolling_totals.entry(name.clone()).or_default();
            rolling.push_back(accum.total);
            trim_deque(rolling, self.config.history_frames.max(1));
            let rolling_average = average_duration(rolling.iter().copied());
            timings.push(ProfileTiming {
                name: name.clone(),
                calls: accum.calls,
                total_ms: duration_ms(accum.total),
                average_ms: if accum.calls > 0 { duration_ms(accum.total) / accum.calls as f32 } else { 0.0 },
                max_ms: duration_ms(accum.max),
                rolling_average_ms: duration_ms(rolling_average),
                rolling_min_ms: duration_ms(min_duration(rolling.iter().copied())),
                rolling_max_ms: duration_ms(max_duration(rolling.iter().copied())),
            });
        }
        timings.sort_by(|a, b| b.total_ms.partial_cmp(&a.total_ms).unwrap_or(std::cmp::Ordering::Equal));

        let average_frame = average_duration(self.frame_times.iter().copied());
        let mut counters = self.counters.values().cloned().collect::<Vec<_>>();
        counters.sort_by(|a, b| a.name.cmp(&b.name));

        self.report.frame_index = self.report.frame_index.saturating_add(1);
        self.report.latest_frame_ms = duration_ms(frame_time);
        self.report.average_frame_ms = duration_ms(average_frame);
        self.report.fps = if average_frame.as_secs_f32() > 0.0 { 1.0 / average_frame.as_secs_f32() } else { 0.0 };
        self.report.frame_history_ms = self.frame_times.iter().copied().map(duration_ms).collect();
        self.report.timings = timings;
        self.report.tree = self.update_tree();
        self.report.one_percent_low_fps = one_percent_low_fps(self.frame_times.iter().copied());
        self.report.counters = counters;
        self.report.notes = profiler_notes();
    }

    fn record_timing(&mut self, name: &str, duration: Duration) {
        let end = Instant::now();
        self.record_span(name, end.checked_sub(duration).unwrap_or(end), end, std::thread::current().id());
    }

    fn record_span(&mut self, name: &str, start: Instant, end: Instant, thread: std::thread::ThreadId) {
        if !self.config.enabled { return; }
        let duration = end - start;
        let id = match self.name_ids.get(name) {
            Some(&id) => id,
            None => {
                let id = self.names.len() as u32;
                self.names.push(name.to_string());
                self.name_ids.insert(name.to_string(), id);
                id
            }
        };
        self.spans.push(Span { name: id, thread, start, end });
        match self.current_timings.get_mut(name) {
            Some(accum) => accum.add(duration),
            None => self.current_timings.entry(name.to_string()).or_default().add(duration),
        }
    }

    fn update_tree(&mut self) -> Vec<ProfileNode> {
        let window = self.config.history_frames.max(1);
        let mut frame = aggregate(&mut self.spans, &self.names, self.frame_thread);
        // Every known node gets an entry each frame, so that averages are per
        // frame and scopes that stopped running fade out.
        for path in frame.keys() {
            self.node_history.entry(path.clone()).or_default();
        }
        let mut nodes = Vec::new();
        self.node_history.retain(|path, history| {
            history.push_back(frame.remove(path).unwrap_or_default());
            trim_deque(history, window);
            if history.iter().all(|entry| entry.calls == 0) { return false; }
            let count = history.len() as f32;
            let mean = |pick: fn(&NodeFrame) -> Duration| history.iter().map(|e| duration_ms(pick(e))).sum::<f32>() / count;
            let latest = history.back().cloned().unwrap_or_default();
            nodes.push((path.clone(), ProfileNode {
                name: self.names[path[path.len() - 1] as usize].clone(),
                depth: path.len() - 1,
                calls: latest.calls,
                elapsed_ms: mean(|e| e.elapsed),
                self_ms: mean(|e| e.own),
                thread_ms: mean(|e| e.total),
                threads: latest.threads,
            }));
            true
        });
        flatten(nodes)
    }

    fn record_counter(&mut self, name: &str, value: f64, unit: &'static str) {
        if !self.config.enabled { return; }
        self.counters.insert(name.to_string(), ProfileCounter { name: name.to_string(), value, unit });
    }

    fn sample_process(&mut self) {
        let sample = self.process_sampler.sample();
        self.report.process_cpu_percent = sample.cpu_percent;
        self.report.process_memory_bytes = sample.memory_bytes;
        self.report.system_memory_total_bytes = sample.system_memory_total_bytes;
        self.report.system_memory_available_bytes = sample.system_memory_available_bytes;
    }
}

pub struct ScopeTimer {
    name: &'static str,
    start: Instant,
}

impl ScopeTimer {
    pub fn new(name: &'static str) -> Self { Self { name, start: Instant::now() } }
}

impl Drop for ScopeTimer {
    fn drop(&mut self) {
        let (start, end, thread) = (self.start, Instant::now(), std::thread::current().id());
        with_global(|inner| inner.record_span(self.name, start, end, thread));
    }
}

#[macro_export]
macro_rules! profile_scope {
    ($name:expr) => {
        let _vetrace_profile_scope = $crate::ScopeTimer::new($name);
    };
}

pub fn record_timing(name: &str, duration: Duration) {
    with_global(|inner| inner.record_timing(name, duration));
}

pub fn record_counter(name: &str, value: f64, unit: &'static str) {
    with_global(|inner| inner.record_counter(name, value, unit));
}

pub fn record_memory_bytes(name: &str, bytes: u64) {
    record_counter(name, bytes as f64, "bytes");
}

fn with_global(f: impl FnOnce(&mut ProfilerInner)) {
    let Some(lock) = GLOBAL_PROFILER.get() else { return; };
    let Ok(weak) = lock.lock() else { return; };
    let Some(shared) = weak.upgrade() else { return; };
    drop(weak);
    if let Ok(mut inner) = shared.lock() {
        f(&mut inner);
    }
}

fn set_global_profiler(shared: &Arc<Mutex<ProfilerInner>>) {
    let lock = GLOBAL_PROFILER.get_or_init(|| Mutex::new(Weak::new()));
    if let Ok(mut weak) = lock.lock() {
        *weak = Arc::downgrade(shared);
    }
}


