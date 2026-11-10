//! What a ray-locked pinch means for a panel (M11, M9-SCOPE item 3).
//!
//! * a quick pinch, released without moving → **click** (left);
//! * pinch and move straight away → **scroll** (no button);
//! * pinch, hold still for `hold_ms`, then move → **click-drag** (left held);
//! * a long still pinch (≥ `long_ms`), released without moving → **right-click**.
//!
//! Movement is measured on the **hand base** (the index metacarpal joint), not the pinch point:
//! the fingers keep closing after the latch and shift the pinch point 6–48 mm (M9), while the
//! base barely moves. A move needs both distance (`dead_zone_m` from where the pinch latched)
//! and speed (`min_speed_mps` over `speed_window_ms`), so slow drift during a long hold is
//! neither a scroll nor a drag. Nothing is decided in the first `settle_ms`.
//! Objects (Grabbables, the bead) don't use this: they follow `grab` as before.

use glam::Vec3;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntentSettings {
    pub dead_zone_m: f32,
    pub min_speed_mps: f32,
    pub speed_window_ms: f64,
    pub settle_ms: f64,
    pub hold_ms: f64,
    pub long_ms: f64,
}

impl Default for IntentSettings {
    fn default() -> Self {
        IntentSettings {
            // from the sweep on his 11 real still pinches (tests/pinch_intent.rs): 0/11 false
            // scrolls, 1/11 false drags; a 10 cm / 400 ms stroke scrolls after 153 ms
            dead_zone_m: 0.025,
            min_speed_mps: 0.20,
            speed_window_ms: 60.0,
            settle_ms: 100.0,
            hold_ms: 300.0,
            long_ms: 700.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Undecided,
    Scroll,
    Drag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    Click,
    RightClick,
}

#[derive(Clone, Debug)]
pub struct PinchIntent {
    pub settings: IntentSettings,
    start: f64,
    origin: Vec3,
    hold_origin: Option<Vec3>,
    hist: VecDeque<(f64, Vec3)>,
    gesture: Gesture,
    /// When the gesture was decided (ms since the latch).
    decided_ms: Option<f64>,
}

impl PinchIntent {
    /// A pinch latched at `at` with the hand base at `base`.
    pub fn new(settings: IntentSettings, at: f64, base: Vec3) -> Self {
        PinchIntent {
            settings,
            start: at,
            origin: base,
            hold_origin: None,
            hist: VecDeque::from([(at, base)]),
            gesture: Gesture::Undecided,
            decided_ms: None,
        }
    }
    pub fn gesture(&self) -> Gesture {
        self.gesture
    }
    pub fn decided_ms(&self) -> Option<f64> {
        self.decided_ms
    }

    fn speed(&self) -> f32 {
        let Some(&(t1, b1)) = self.hist.back() else {
            return 0.0;
        };
        let Some(&(t0, b0)) = self
            .hist
            .iter()
            .rev()
            .find(|(t, _)| t1 - t >= self.settings.speed_window_ms)
        else {
            return 0.0;
        };
        b1.distance(b0) / ((t1 - t0) / 1000.0) as f32
    }

    /// One frame while the pinch is held.
    pub fn step(&mut self, at: f64, base: Vec3) -> Gesture {
        let s = self.settings;
        self.hist.push_back((at, base));
        while self
            .hist
            .front()
            .is_some_and(|(t, _)| at - t > s.speed_window_ms * 3.0)
        {
            self.hist.pop_front();
        }
        if self.gesture != Gesture::Undecided {
            return self.gesture;
        }
        let age = at - self.start;
        if age < s.settle_ms {
            return self.gesture;
        }
        let moving = self.speed() > s.min_speed_mps;
        if age < s.hold_ms {
            if moving && base.distance(self.origin) > s.dead_zone_m {
                self.gesture = Gesture::Scroll;
                self.decided_ms = Some(age);
            }
        } else {
            let hold = *self.hold_origin.get_or_insert(base);
            if moving && base.distance(hold) > s.dead_zone_m {
                self.gesture = Gesture::Drag;
                self.decided_ms = Some(age);
            }
        }
        self.gesture
    }

    /// The pinch was released at `at`: a click, a right-click, or nothing (it scrolled or
    /// dragged).
    pub fn release(&self, at: f64) -> Option<Tap> {
        let tap = if at - self.start >= self.settings.long_ms {
            Tap::RightClick
        } else {
            Tap::Click
        };
        (self.gesture == Gesture::Undecided).then_some(tap)
    }
}
