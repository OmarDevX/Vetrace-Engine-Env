/// One scope in the last frames' call tree.
///
/// Nesting follows from time: a span belongs to the innermost span that was
/// open around it, on its own thread or, for work handed to other threads, on
/// the thread that runs the frame. All times are rolling averages per frame.
#[derive(Clone, Debug, Default)]
pub struct ProfileNode {
    pub name: String,
    /// 0 for a root. Nodes are listed parent first, each followed by its children.
    pub depth: usize,
    pub calls: u32,
    /// Real time during which the scope was open, overlapping calls counted once.
    pub elapsed_ms: f32,
    /// `elapsed_ms` not covered by any child.
    pub self_ms: f32,
    /// Time of all calls added up, across threads. Above `elapsed_ms` when the
    /// calls ran in parallel.
    pub thread_ms: f32,
    /// Threads the scope ran on in the latest frame.
    pub threads: u32,
}

struct Span {
    name: u32,
    thread: std::thread::ThreadId,
    start: Instant,
    end: Instant,
}

/// What one node did in one frame.
#[derive(Clone, Default)]
struct NodeFrame {
    calls: u32,
    elapsed: Duration,
    own: Duration,
    total: Duration,
    threads: u32,
}

/// GPU rows are durations measured elsewhere, so they have no place in time.
fn is_gpu_name(name: &str) -> bool { name.contains(".gpu.") }

fn union_length(intervals: &mut [(Instant, Instant)]) -> Duration {
    intervals.sort_by_key(|interval| interval.0);
    let mut total = Duration::ZERO;
    let mut open: Option<(Instant, Instant)> = None;
    for &(start, end) in intervals.iter() {
        match &mut open {
            Some((_, until)) if start <= *until => *until = (*until).max(end),
            _ => {
                if let Some((from, until)) = open { total += until - from; }
                open = Some((start, end));
            }
        }
    }
    if let Some((from, until)) = open { total += until - from; }
    total
}

/// The index of each span's parent.
fn find_parents(spans: &mut [Span], main: std::thread::ThreadId) -> Vec<Option<usize>> {
    // Spans recorded after the fact start a hair late, so a span counts as
    // inside another when its middle is and it is not the longer one.
    let middle = |span: &Span| span.start + (span.end - span.start) / 2;
    let contains = |outer: &Span, inner: &Span| {
        let at = middle(inner);
        outer.start <= at && at <= outer.end && outer.end - outer.start >= inner.end - inner.start
    };
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|&a, &b| spans[a].start.cmp(&spans[b].start).then(spans[b].end.cmp(&spans[a].end)));
    let mut parents = vec![None; spans.len()];
    let mut open: HashMap<std::thread::ThreadId, Vec<usize>> = HashMap::new();
    for &index in &order {
        let stack = open.entry(spans[index].thread).or_default();
        // Late as it starts, a span can follow the first one opened inside it.
        let mut inside = Vec::new();
        while let Some(&top) = stack.last() {
            if contains(&spans[top], &spans[index]) { break; }
            stack.pop();
            if contains(&spans[index], &spans[top]) { inside.push(top); }
        }
        parents[index] = stack.last().copied();
        stack.push(index);
        for &child in inside.iter().rev() {
            parents[child] = Some(index);
            spans[index].start = spans[index].start.min(spans[child].start);
            stack.push(child);
        }
    }
    // The starts just moved back put parents before their children again.
    order.sort_by(|&a, &b| spans[a].start.cmp(&spans[b].start).then(spans[b].end.cmp(&spans[a].end)));
    // Work on other threads belongs to what the frame thread was waiting in.
    let frame_spans: Vec<usize> = order.iter().copied().filter(|&i| spans[i].thread == main).collect();
    for index in 0..spans.len() {
        if spans[index].thread == main || parents[index].is_some() { continue; }
        // The innermost one is the last to have started by then, or one of
        // those around it: no need to look at the rest.
        let at = middle(&spans[index]);
        let started = frame_spans.partition_point(|&outer| spans[outer].start <= at);
        let mut candidate = started.checked_sub(1).map(|last| frame_spans[last]);
        while candidate.is_some_and(|outer| !contains(&spans[outer], &spans[index])) {
            candidate = candidate.and_then(|outer| parents[outer]);
        }
        parents[index] = candidate;
    }
    parents
}

/// Adds one frame's spans up by their path of names from a root.
fn aggregate(spans: &mut Vec<Span>, names: &[String], main: std::thread::ThreadId) -> HashMap<Vec<u32>, NodeFrame> {
    // Before nesting, or one of them could take CPU scopes as its children.
    spans.retain(|span| !is_gpu_name(&names[span.name as usize]));
    let parents = find_parents(spans, main);
    let spans = &*spans;
    let path_of = |mut index: usize| {
        let mut path = vec![spans[index].name];
        while let Some(parent) = parents[index] {
            path.push(spans[parent].name);
            index = parent;
        }
        path.reverse();
        path
    };

    #[derive(Default)]
    struct Gathered {
        calls: u32,
        total: Duration,
        intervals: Vec<(Instant, Instant)>,
        children: Vec<(Instant, Instant)>,
        threads: std::collections::HashSet<std::thread::ThreadId>,
    }
    let mut gathered: HashMap<Vec<u32>, Gathered> = HashMap::new();
    for (index, span) in spans.iter().enumerate() {
        let node = gathered.entry(path_of(index)).or_default();
        node.calls += 1;
        node.total += span.end - span.start;
        node.intervals.push((span.start, span.end));
        node.threads.insert(span.thread);
        if let Some(parent) = parents[index] {
            let outer = &spans[parent];
            let inside = (span.start.max(outer.start), span.end.min(outer.end));
            if inside.0 < inside.1 {
                gathered.entry(path_of(parent)).or_default().children.push(inside);
            }
        }
    }
    gathered.into_iter().map(|(path, mut node)| {
        let elapsed = union_length(&mut node.intervals);
        let covered = union_length(&mut node.children);
        let frame = NodeFrame {
            calls: node.calls,
            elapsed,
            own: elapsed.saturating_sub(covered),
            total: node.total,
            threads: node.threads.len() as u32,
        };
        (path, frame)
    }).collect()
}

/// Parent first, children under it, the slowest first.
fn flatten(nodes: Vec<(Vec<u32>, ProfileNode)>) -> Vec<ProfileNode> {
    let mut children: HashMap<Vec<u32>, Vec<(Vec<u32>, ProfileNode)>> = HashMap::new();
    for (path, node) in nodes {
        children.entry(path[..path.len() - 1].to_vec()).or_default().push((path, node));
    }
    fn visit(
        parent: &[u32],
        children: &mut HashMap<Vec<u32>, Vec<(Vec<u32>, ProfileNode)>>,
        out: &mut Vec<ProfileNode>,
    ) {
        let Some(mut list) = children.remove(parent) else { return; };
        list.sort_by(|a, b| b.1.elapsed_ms.total_cmp(&a.1.elapsed_ms).then_with(|| a.1.name.cmp(&b.1.name)));
        for (path, node) in list {
            out.push(node);
            visit(&path, children, out);
        }
    }
    let mut out = Vec::new();
    visit(&[], &mut children, &mut out);
    out
}

/// Frame rate of the slowest hundredth of the frames, at least one.
fn one_percent_low_fps(frames: impl Iterator<Item = Duration>) -> f32 {
    let mut times: Vec<Duration> = frames.collect();
    if times.is_empty() { return 0.0; }
    times.sort_by(|a, b| b.cmp(a));
    let count = times.len().div_ceil(100);
    let average = average_duration(times.into_iter().take(count)).as_secs_f32();
    if average > 0.0 { 1.0 / average } else { 0.0 }
}

/// The tree as text: elapsed, self and across-thread milliseconds, and calls.
pub fn format_profile_tree(tree: &[ProfileNode], lowest_ms: f32) -> Vec<String> {
    let mut lines = vec![format!("{:56} {:>9} {:>9} {:>9} {:>7}", "scope", "elapsed", "self", "threads", "calls")];
    for node in tree.iter().filter(|node| node.thread_ms >= lowest_ms) {
        let name = format!("{}{}", "  ".repeat(node.depth), node.name);
        let parallel = if node.threads > 1 { format!(" on {}", node.threads) } else { String::new() };
        lines.push(format!(
            "{name:56} {:>9.3} {:>9.3} {:>9.3} {:>7}{parallel}",
            node.elapsed_ms, node.self_ms, node.thread_ms, node.calls,
        ));
    }
    lines
}

#[cfg(test)]
mod tree_tests {
    use super::*;

    fn span(name: u32, thread: std::thread::ThreadId, base: Instant, from: u64, to: u64) -> Span {
        Span { name, thread, start: base + Duration::from_millis(from), end: base + Duration::from_millis(to) }
    }

    #[test]
    fn nesting_self_time_and_parallel_work() {
        let main = std::thread::current().id();
        let worker = |_| std::thread::spawn(|| std::thread::current().id()).join().unwrap();
        let (a, b) = (worker(0), worker(1));
        let base = Instant::now();
        let names: Vec<String> = ["frame", "draws", "pose"].map(String::from).to_vec();
        let mut spans = vec![
            span(2, a, base, 12, 18),
            span(2, b, base, 12, 20),
            span(1, main, base, 10, 22),
            span(0, main, base, 0, 30),
        ];
        let nodes = aggregate(&mut spans, &names, main);
        let ms = |path: &[u32]| {
            let node = &nodes[path];
            (node.elapsed.as_millis(), node.own.as_millis(), node.total.as_millis(), node.threads)
        };
        assert_eq!(ms(&[0]), (30, 18, 30, 1));
        assert_eq!(ms(&[0, 1]), (12, 4, 12, 1));
        // Two threads at once: 8 ms passed, 14 ms of work was done.
        assert_eq!(ms(&[0, 1, 2]), (8, 8, 14, 2));
    }

    #[test]
    fn a_parent_stamped_later_than_its_first_child_still_holds_it() {
        let main = std::thread::current().id();
        let worker = std::thread::spawn(|| std::thread::current().id()).join().unwrap();
        let base = Instant::now();
        let names: Vec<String> = ["draws", "pose", "build", "x.gpu.pass"].map(String::from).to_vec();
        let mut spans = vec![
            span(2, worker, base, 4, 8),
            span(1, main, base, 0, 9),
            span(0, main, base, 1, 20),
            span(3, main, base, 0, 40),
        ];
        let nodes = aggregate(&mut spans, &names, main);
        assert!(nodes.contains_key(&vec![0, 1, 2]), "{:?}", nodes.keys());
    }

    #[test]
    fn one_percent_low_is_the_slowest_hundredth() {
        let frames = (0..200).map(|i| Duration::from_millis(if i < 2 { 50 } else { 10 }));
        assert!((one_percent_low_fps(frames) - 20.0).abs() < 0.01);
    }
}
