//! Gameplay timers. The same model as the Lua `vetrace/timers.lua` module:
//!
//! * [`Countdown`], [`Interval`] and [`Cooldown`] are plain data (`Clone`,
//!   `serde`), so they can live inside components, saves or replicated
//!   state. Advance them yourself; nothing runs behind your back.
//! * [`Scheduler`] runs callbacks after a delay or on a period.
//!
//! Times are seconds. Negative or non-finite `dt` counts as 0, and float
//! noise never leaves a timer stuck a hair above zero.
//!
//! The core [`Timer`](crate::components::builtins::Timer) component is a
//! separate, engine-ticked timer for ECS use.

use serde::{Deserialize, Serialize};

const EPSILON: f64 = 1e-9;

fn step(dt: f64) -> f64 {
    if dt.is_finite() && dt > 0.0 { dt } else { 0.0 }
}

fn seconds(value: f64, name: &str) -> f64 {
    assert!(value.is_finite() && value >= 0.0, "{name} must be a finite number >= 0");
    value
}

/// A one-shot countdown.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Countdown {
    pub duration: f64,
    pub remaining: f64,
}

impl Countdown {
    pub fn new(duration: f64) -> Self {
        let duration = seconds(duration, "duration");
        Self { duration, remaining: duration }
    }

    /// Advance; returns `true` on the call that reaches zero, once.
    pub fn tick(&mut self, dt: f64) -> bool {
        if self.remaining <= 0.0 {
            return false;
        }
        self.remaining -= step(dt);
        if self.remaining <= EPSILON {
            self.remaining = 0.0;
        }
        self.remaining <= 0.0
    }

    pub fn done(&self) -> bool { self.remaining <= 0.0 }

    /// Restart, optionally with a new duration.
    pub fn reset(&mut self, duration: Option<f64>) {
        if let Some(duration) = duration {
            self.duration = seconds(duration, "duration");
        }
        self.remaining = self.duration;
    }

    /// 0 at the start, 1 when finished.
    pub fn progress(&self) -> f64 {
        if self.duration <= 0.0 { 1.0 } else { 1.0 - self.remaining / self.duration }
    }

    /// Whole seconds left, rounded up, for countdown displays.
    pub fn display(&self) -> u64 {
        (self.remaining.max(0.0) - EPSILON).ceil().max(0.0) as u64
    }

    /// Scale the time left and the duration together.
    pub fn scale(&mut self, factor: f64) {
        let factor = seconds(factor, "factor");
        self.duration *= factor;
        self.remaining *= factor;
    }
}

/// Fires every `period` seconds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Interval {
    pub period: f64,
    pub wait: f64,
}

impl Interval {
    /// First fire after one full period.
    pub fn new(period: f64) -> Self { Self::with_first(period, period) }

    /// First fire after `first` seconds (0 fires on the first update).
    pub fn with_first(period: f64, first: f64) -> Self {
        let period = seconds(period, "period");
        assert!(period > 0.0, "period must be > 0");
        Self { period, wait: seconds(first, "first") }
    }

    /// Advance; returns how many times it fired. At most `max_catch_up`
    /// fires are reported (1 drops missed fires: right for resends).
    pub fn due(&mut self, dt: f64, max_catch_up: u32) -> u32 {
        self.wait -= step(dt);
        if self.wait > EPSILON {
            return 0;
        }
        let fired = 1 + ((-self.wait) / self.period + EPSILON).floor() as u32;
        let cap = max_catch_up.max(1);
        if fired > cap {
            self.wait = self.period;
            cap
        } else {
            self.wait += f64::from(fired) * self.period;
            fired
        }
    }

    /// Shorthand for `due(dt, 1) > 0`.
    pub fn ready(&mut self, dt: f64) -> bool { self.due(dt, 1) > 0 }

    /// Fire on the next update, then resume the period.
    pub fn trigger(&mut self) { self.wait = 0.0; }

    /// Start a full period from now, optionally with a new period.
    pub fn restart(&mut self, period: Option<f64>) {
        if let Some(period) = period {
            let period = seconds(period, "period");
            assert!(period > 0.0, "period must be > 0");
            self.period = period;
        }
        self.wait = self.period;
    }
}

/// Usable once every `duration` seconds; ready at the start.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cooldown(pub Countdown);

impl Cooldown {
    pub fn new(duration: f64) -> Self {
        Self(Countdown { duration: seconds(duration, "duration"), remaining: 0.0 })
    }

    /// If ready, start the cooldown and return `true`.
    pub fn use_now(&mut self) -> bool {
        if self.0.remaining > 0.0 {
            return false;
        }
        self.0.remaining = self.0.duration;
        true
    }

    pub fn ready(&self) -> bool { self.0.done() }

    pub fn tick(&mut self, dt: f64) -> bool { self.0.tick(dt) }
}

/// Handle to a scheduled callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ScheduleId(u64);

struct Entry<C> {
    id: ScheduleId,
    at: f64,
    period: Option<f64>,
    callback: Box<dyn FnMut(&mut C, ScheduleId) -> ScheduleControl>,
}

/// What a scheduled callback wants next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleControl {
    Continue,
    Cancel,
}

/// Runs callbacks after a delay or on a period. `C` is whatever the
/// callbacks need (for example `Engine` or your game state); pass it to
/// [`Scheduler::update`] once a frame.
///
/// Due callbacks run in time order (ties in creation order). A repeating
/// callback runs at most once per update and keeps its original schedule
/// after a long frame.
pub struct Scheduler<C> {
    entries: Vec<Entry<C>>,
    cancelled: Vec<ScheduleId>,
    next_id: u64,
    now: f64,
    paused: bool,
}

impl<C> Default for Scheduler<C> {
    fn default() -> Self {
        Self { entries: Vec::new(), cancelled: Vec::new(), next_id: 0, now: 0.0, paused: false }
    }
}

impl<C> Scheduler<C> {
    pub fn new() -> Self { Self::default() }

    fn add(&mut self, delay: f64, period: Option<f64>, callback: Box<dyn FnMut(&mut C, ScheduleId) -> ScheduleControl>) -> ScheduleId {
        self.next_id += 1;
        let id = ScheduleId(self.next_id);
        self.entries.push(Entry { id, at: self.now + delay, period, callback });
        id
    }

    pub fn after(&mut self, delay: f64, mut callback: impl FnMut(&mut C) + 'static) -> ScheduleId {
        let delay = seconds(delay, "delay");
        self.add(delay, None, Box::new(move |context, _| {
            callback(context);
            ScheduleControl::Cancel
        }))
    }

    /// Repeats every `period`; the first run is after `first` (default: one period).
    /// Return [`ScheduleControl::Cancel`] from the callback to stop.
    pub fn every(
        &mut self,
        period: f64,
        first: Option<f64>,
        callback: impl FnMut(&mut C, ScheduleId) -> ScheduleControl + 'static,
    ) -> ScheduleId {
        let period = seconds(period, "period");
        assert!(period > 0.0, "period must be > 0");
        let first = first.map(|value| seconds(value, "first")).unwrap_or(period);
        self.add(first, Some(period), Box::new(callback))
    }

    pub fn cancel(&mut self, id: ScheduleId) {
        self.entries.retain(|entry| entry.id != id);
        self.cancelled.push(id);
    }

    pub fn pause(&mut self, paused: bool) { self.paused = paused; }

    pub fn is_paused(&self) -> bool { self.paused }

    pub fn clear(&mut self) { self.entries.clear(); }

    pub fn pending(&self) -> usize { self.entries.len() }

    pub fn update(&mut self, context: &mut C, dt: f64) {
        if self.paused {
            return;
        }
        self.now += step(dt);
        self.cancelled.clear();
        let now = self.now;
        let mut due: Vec<Entry<C>> = Vec::new();
        let mut index = 0;
        while index < self.entries.len() {
            if self.entries[index].at <= now + EPSILON {
                due.push(self.entries.remove(index));
            } else {
                index += 1;
            }
        }
        due.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.id.cmp(&b.id)));
        for mut entry in due {
            if self.cancelled.contains(&entry.id) {
                continue;
            }
            let control = (entry.callback)(context, entry.id);
            if self.cancelled.contains(&entry.id) || control == ScheduleControl::Cancel {
                continue;
            }
            if let Some(period) = entry.period {
                entry.at += period;
                if entry.at <= now + EPSILON {
                    let missed = ((now - entry.at) / period + EPSILON).floor() + 1.0;
                    entry.at += missed * period;
                }
                self.entries.push(entry);
            }
        }
    }
}

/// Wall-clock seconds since the Unix epoch (UTC). Same as Lua `Time.unix()`.
pub fn unix_seconds() -> f64 {
    #[cfg(not(target_arch = "wasm32"))]
    use std::time::{SystemTime, UNIX_EPOCH};
    #[cfg(target_arch = "wasm32")]
    use web_time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool { (a - b).abs() < 1e-6 }

    #[test]
    fn countdown_matches_the_lua_module() {
        let mut t = Countdown::new(1.0);
        assert!(!t.tick(0.4) && near(t.remaining, 0.6));
        assert!(!t.tick(-5.0) && !t.tick(f64::NAN) && !t.tick(f64::INFINITY) && near(t.remaining, 0.6));
        assert!(t.display() == 1 && near(t.progress(), 0.4));
        assert!(t.tick(1.0) && t.done() && !t.tick(1.0));
        t.reset(Some(3.0));
        assert_eq!(t.display(), 3);
        t.tick(1.0);
        t.scale(1.5);
        assert!(near(t.duration, 4.5) && near(t.remaining, 3.0));
        assert_eq!(Countdown { duration: 3.0, remaining: 3.0 - 0.1 * 10.0 }.display(), 2);
        assert_eq!(Countdown::new(2.001).display(), 3);
        let json = serde_json::to_string(&t).unwrap();
        assert_eq!(serde_json::from_str::<Countdown>(&json).unwrap(), t);
    }

    #[test]
    fn interval_and_cooldown_match_the_lua_module() {
        let mut i = Interval::new(0.5);
        assert!(i.due(0.3, 1) == 0 && i.due(0.2, 1) == 1 && i.due(0.49, 1) == 0 && i.due(0.01, 1) == 1);
        assert_eq!(i.due(2.0, 1), 1);
        assert!(near(i.wait, 0.5));
        assert_eq!(i.due(2.0, 10), 4);
        let mut now = Interval::with_first(2.0, 0.0);
        assert!(now.due(0.0, 1) == 1 && now.due(1.9, 1) == 0 && now.due(0.1, 1) == 1);
        now.trigger();
        assert!(now.ready(0.0));
        now.restart(Some(0.25));
        assert!(!now.ready(0.2) && now.ready(0.05));
        let mut frames = Interval::new(1.0);
        assert_eq!((0..60).map(|_| frames.due(1.0 / 60.0, 1)).sum::<u32>(), 1);
        let mut c = Cooldown::new(4.0);
        assert!(c.ready() && c.use_now() && !c.use_now());
        c.tick(3.9);
        assert!(!c.ready());
        c.tick(0.1);
        assert!(c.use_now());
    }

    #[test]
    fn scheduler_matches_the_lua_module() {
        let mut s: Scheduler<Vec<&'static str>> = Scheduler::new();
        let mut log = Vec::new();
        s.after(1.0, |log| log.push("b"));
        s.after(0.5, |log| log.push("a"));
        let tick = s.every(0.4, None, |log, _| { log.push("t"); ScheduleControl::Continue });
        let doomed = s.after(0.2, |log| log.push("never"));
        s.cancel(doomed);
        s.update(&mut log, 1.0);
        assert_eq!(log.concat(), "tab");
        s.update(&mut log, 0.2);
        assert_eq!(log.concat(), "tabt");
        s.cancel(tick);
        s.update(&mut log, 5.0);
        assert!(log.concat() == "tabt" && s.pending() == 0);
        s.pause(true);
        s.after(0.0, |log| log.push("p"));
        s.update(&mut log, 1.0);
        assert_eq!(log.concat(), "tabt");
        s.pause(false);
        s.update(&mut log, 0.0);
        assert_eq!(log.concat(), "tabtp");
        let mut count = 0;
        let mut counter: Scheduler<i32> = Scheduler::new();
        counter.every(1.0, Some(0.0), |n, _| {
            *n += 1;
            if *n == 2 { ScheduleControl::Cancel } else { ScheduleControl::Continue }
        });
        counter.update(&mut count, 0.0);
        counter.update(&mut count, 10.0);
        counter.update(&mut count, 1.0);
        assert!(count == 2 && counter.pending() == 0, "once per update, and can stop itself");
    }

    #[test]
    fn unix_seconds_is_after_2024() {
        assert!(unix_seconds() > 1_700_000_000.0);
    }
}
