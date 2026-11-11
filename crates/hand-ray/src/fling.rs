//! Momentum ("fling") after a scroll (M12): when a scrolling pinch is released while the hand
//! is still moving, the scroll carries on and slows down like a touchscreen.
//!
//! * **Release velocity:** a least-squares slope of the scroll's panel-space position over
//!   `window_ms`, ending where the thumb–index gap *started to open* (the latest frame within
//!   `open_noise_m` of its smallest recent gap), not at the release itself. Opening a pinch
//!   moves the hand, and that must not add a flick: the same idea as the M10c onset freeze,
//!   mirrored.
//! * **Decay:** `v(t) = v0 · e^(−t/τ)`, the exponential friction of libinput's kinetic scroll
//!   and Android's `OverScroller`. The distance per frame is the exact integral, so the total
//!   (`v0 · τ`) does not depend on the frame rate.
//! * A release slower than `min_speed_mps` does not fling; `v0` is capped at `max_speed_mps`;
//!   a fling ends below `stop_speed_mps` or after `max_ms`.

use glam::Vec2;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlingSettings {
    pub tau_ms: f64,
    pub window_ms: f64,
    pub min_speed_mps: f32,
    pub stop_speed_mps: f32,
    pub max_speed_mps: f32,
    pub max_ms: f64,
    pub open_noise_m: f32,
    pub open_lookback_ms: f64,
}

impl Default for FlingSettings {
    fn default() -> Self {
        FlingSettings {
            tau_ms: 325.0,
            window_ms: 80.0,
            min_speed_mps: 0.30,
            stop_speed_mps: 0.03,
            max_speed_mps: 2.5,
            max_ms: 2500.0,
            open_noise_m: 0.001,
            open_lookback_ms: 300.0,
        }
    }
}

/// The scroll's recent panel-space positions (metres right / up) and thumb–index gaps.
#[derive(Clone, Debug, Default)]
pub struct ReleaseTracker {
    hist: VecDeque<(f64, Vec2, Option<f32>)>,
}

/// What the tracker made of a release.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReleaseVelocity {
    /// Metres per second on the panel (right, up).
    pub velocity: Vec2,
    /// How long before the last sample the pinch started to open (excluded).
    pub opening_ms: f64,
}

impl ReleaseTracker {
    pub fn clear(&mut self) {
        self.hist.clear();
    }
    pub fn push(&mut self, at: f64, pos: Vec2, gap: Option<f32>) {
        self.hist.push_back((at, pos, gap));
        while self.hist.front().is_some_and(|(t, ..)| at - t > 1000.0) {
            self.hist.pop_front();
        }
    }

    /// The velocity over `window_ms` up to where the pinch started to open.
    pub fn release_velocity(&self, s: &FlingSettings) -> Option<ReleaseVelocity> {
        let &(last, ..) = self.hist.back()?;
        // where the opening began: the latest frame within noise of the smallest recent gap
        let recent = || {
            self.hist
                .iter()
                .filter(move |(t, ..)| last - t <= s.open_lookback_ms)
        };
        let min_gap = recent().filter_map(|x| x.2).fold(f32::INFINITY, f32::min);
        let end = if min_gap.is_finite() {
            recent()
                .filter(|x| x.2.is_some_and(|g| g <= min_gap + s.open_noise_m))
                .map(|x| x.0)
                .fold(f64::MIN, f64::max)
        } else {
            last
        };
        let pts: Vec<(f64, Vec2)> = self
            .hist
            .iter()
            .filter(|(t, ..)| *t <= end && end - t <= s.window_ms)
            .map(|(t, p, _)| (*t, *p))
            .collect();
        if pts.len() < 3 || pts.last()?.0 - pts.first()?.0 < s.window_ms * 0.4 {
            return None;
        }
        // least squares, per axis
        let n = pts.len() as f64;
        let mt = pts.iter().map(|p| p.0).sum::<f64>() / n;
        let mp = pts.iter().fold(Vec2::ZERO, |a, p| a + p.1) / n as f32;
        let var = pts.iter().map(|p| (p.0 - mt).powi(2)).sum::<f64>();
        if var <= 0.0 {
            return None;
        }
        let cov = pts
            .iter()
            .fold(Vec2::ZERO, |a, p| a + (p.1 - mp) * (p.0 - mt) as f32);
        Some(ReleaseVelocity {
            velocity: cov / var as f32 * 1000.0,
            opening_ms: last - end,
        })
    }
}

/// A running fling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fling {
    pub v0: Vec2,
    pub start: f64,
    last: f64,
    tau_ms: f64,
}

impl Fling {
    /// Start one from a release velocity, or None if it is too slow (capped if too fast).
    pub fn start(at: f64, v: Vec2, s: &FlingSettings) -> Option<Fling> {
        let speed = v.length();
        (speed >= s.min_speed_mps).then(|| Fling {
            v0: if speed > s.max_speed_mps {
                v * (s.max_speed_mps / speed)
            } else {
                v
            },
            start: at,
            last: at,
            tau_ms: s.tau_ms,
        })
    }
    pub fn velocity(&self, at: f64) -> Vec2 {
        self.v0 * (-(at - self.start) / self.tau_ms).exp() as f32
    }
    /// Distance travelled since the last step (exact integral), or None once it has decayed
    /// below the stop speed or run for `max_ms`.
    pub fn step(&mut self, at: f64, s: &FlingSettings) -> Option<Vec2> {
        if self.velocity(at).length() < s.stop_speed_mps || at - self.start > s.max_ms {
            return None;
        }
        let tau_s = (self.tau_ms / 1000.0) as f32;
        let e = |t: f64| (-(t - self.start) / self.tau_ms).exp() as f32;
        let d = self.v0 * tau_s * (e(self.last) - e(at));
        self.last = at;
        Some(d)
    }
}
