//! Pinch onset (M10c): notice the thumb and index starting to close *before* the pinch
//! latches, and say when they started, so the aim can be frozen at the pose before any finger
//! moved.
//!
//! Per hand, from the thumb–index gap alone:
//! * **onset** — the gap is under `approach_m` and closing faster than `close_speed_mps`.
//!   The reported start is traced back from there: the widest gap on the walk back while the
//!   gap was larger (within `noise_m`), at most `max_lead_ms` — i.e. when the closure began,
//!   not when it was detected.
//! * while active and **not** pinched: the gap reopening by `reopen_m` past its minimum, or
//!   `max_open_ms` without a pinch, cancels it (a near-miss);
//! * while pinched: the closure has **settled** once the gap stops moving (`settle_speed_mps`
//!   for `settle_ms`), or after `max_settle_ms`; then it ends.

use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnsetSettings {
    pub approach_m: f32,
    pub close_speed_mps: f32,
    pub reopen_m: f32,
    pub max_open_ms: f64,
    pub settle_speed_mps: f32,
    pub settle_ms: f64,
    pub max_settle_ms: f64,
    /// Window for the gap speed.
    pub speed_window_ms: f64,
    /// How far back a closure's start may be traced.
    pub max_lead_ms: f64,
    /// Gap noise tolerated while tracing a closure back to its start.
    pub noise_m: f32,
}

impl Default for OnsetSettings {
    fn default() -> Self {
        OnsetSettings {
            approach_m: 0.050,
            close_speed_mps: 0.08,
            reopen_m: 0.012,
            max_open_ms: 600.0,
            settle_speed_mps: 0.05,
            settle_ms: 60.0,
            max_settle_ms: 300.0,
            speed_window_ms: 40.0,
            max_lead_ms: 500.0,
            noise_m: 0.001,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PinchOnset {
    pub settings: OnsetSettings,
    hist: VecDeque<(f64, f32)>,
    /// Active closure: (started at = the peak before it, min gap, held since, still since).
    active: Option<Active>,
}

#[derive(Clone, Copy, Debug)]
struct Active {
    start: f64,
    min_gap: f32,
    detected: f64,
    held_since: Option<f64>,
    still_since: Option<f64>,
}

impl Default for PinchOnset {
    fn default() -> Self {
        Self::new(OnsetSettings::default())
    }
}

impl PinchOnset {
    pub fn new(settings: OnsetSettings) -> Self {
        PinchOnset {
            settings,
            hist: VecDeque::new(),
            active: None,
        }
    }

    /// Where the current closure began: walk back from now while the gap was larger (within
    /// `noise_m`), at most `max_lead_ms`; the latest frame on that walk within `noise_m` of its
    /// widest gap (the moment the decline began, not the start of an open plateau).
    fn closure_start(&self, at: f64) -> f64 {
        let s = self.settings;
        let mut walk: Vec<(f64, f32)> = Vec::new();
        let mut next: Option<f32> = None;
        for &(t, g) in self.hist.iter().rev() {
            if at - t > s.max_lead_ms {
                break;
            }
            if let Some(n) = next
                && g + s.noise_m < n
            {
                break;
            }
            walk.push((t, g));
            next = Some(g);
        }
        let widest = walk.iter().map(|w| w.1).fold(f32::MIN, f32::max);
        walk.iter()
            .find(|w| w.1 >= widest - s.noise_m)
            .map_or(at, |w| w.0)
    }

    fn speed(&self) -> Option<f32> {
        let (t1, g1) = *self.hist.back()?;
        let (t0, g0) = *self
            .hist
            .iter()
            .find(|(t, _)| t1 - t <= self.settings.speed_window_ms)?;
        (t1 - t0 > 1.0).then(|| (g1 - g0) / ((t1 - t0) / 1000.0) as f32)
    }

    /// One frame. `gap` is the thumb–index tip distance (None = untracked), `held` the pinch
    /// clutch. Returns the closure's start time while a closure is active.
    pub fn step(&mut self, at: f64, gap: Option<f32>, held: bool) -> Option<f64> {
        let Some(gap) = gap else {
            self.hist.clear();
            self.active = None;
            return None;
        };
        let s = self.settings;
        self.hist.push_back((at, gap));
        while self
            .hist
            .front()
            .is_some_and(|(t, _)| at - t > s.max_lead_ms + 100.0)
        {
            self.hist.pop_front();
        }
        let v = self.speed().unwrap_or(0.0);
        match self.active.as_mut() {
            None => {
                if held {
                    // latched before an onset was seen (a fast pinch): the closure started
                    // at the gap's last peak all the same
                    self.active = Some(Active {
                        start: self.closure_start(at),
                        min_gap: gap,
                        detected: at,
                        held_since: Some(at),
                        still_since: None,
                    });
                } else if gap < s.approach_m && v < -s.close_speed_mps {
                    self.active = Some(Active {
                        start: self.closure_start(at),
                        min_gap: gap,
                        detected: at,
                        held_since: None,
                        still_since: None,
                    });
                }
            }
            Some(a) => {
                a.min_gap = a.min_gap.min(gap);
                if held {
                    let hs = *a.held_since.get_or_insert(at);
                    if v.abs() < s.settle_speed_mps {
                        let st = *a.still_since.get_or_insert(at);
                        if at - st >= s.settle_ms {
                            self.active = None;
                        }
                    } else {
                        a.still_since = None;
                    }
                    if self.active.is_some() && at - hs >= s.max_settle_ms {
                        self.active = None;
                    }
                } else if a.held_since.is_some()
                    || gap > a.min_gap + s.reopen_m
                    || at - a.detected > s.max_open_ms
                {
                    // released, reopened (a near-miss) or never latched
                    self.active = None;
                }
            }
        }
        self.active.map(|a| a.start)
    }
}
