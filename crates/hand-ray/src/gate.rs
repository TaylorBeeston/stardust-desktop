//! The intent gate (M10b): the ray exists only when the hand is deliberately up to aim.
//!
//! Taylor's headset try: the ray moved the desktop cursor whenever his hand happened to point
//! somewhere (scratching his head sent the mouse flying). Two changes answer it:
//! * **quiet hover** (in the controller): apps never get the ray while hovering, only while a
//!   pinch holds a lock. Live, today, the unpinched ray was on a target 38 % of the time;
//! * **this gate**: the ray is drawn, and a pinch may lock, only while the hand is *armed*:
//!   in an aim zone in front of the head (not beside or above it, not dropped, not a fist) for
//!   `dwell_ms`. It disarms the moment any of that stops.
//!
//! Measured on the recorded takes (no head pose there, so only the head-independent part):
//! pose rules (palm facing, pre-pinch gap, steadiness) armed 4.7–5.8×/min on non-aim motion
//! yet had only 2–4 of 11 real pinches armed in time; dwell + not-a-fist had all 11 armed
//! (p50 757 ms before the latch). The zone distances are **guesses** (no head data yet); every
//! arm, disarm and lock logs them so the next headset session can fit them.

use crate::ray::HeadPose;
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GateSettings {
    /// The pinch point must be at least this far in front of the head (along its yaw).
    pub front_m: f32,
    /// …and at least this far from the head (a hand at the head is scratching, not aiming).
    pub head_clear_m: f32,
    /// …and no higher than this above the head.
    pub above_head_m: f32,
    /// …and no lower than this below it (a dropped hand).
    pub below_head_m: f32,
    /// All four fingertips within this of the palm = a fist (disarms).
    pub fist_curl_m: f32,
    /// How long the hand must stay in the zone before the ray arms.
    pub dwell_ms: f64,
}

impl Default for GateSettings {
    fn default() -> Self {
        GateSettings {
            front_m: 0.20,
            head_clear_m: 0.25,
            above_head_m: 0.10,
            below_head_m: 0.80,
            fist_curl_m: 0.07,
            dwell_ms: 150.0,
        }
    }
}

/// Why the gate is in its state (logged).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateWhy {
    Armed,
    Settling,
    Untracked,
    NearHead,
    Behind,
    Raised,
    Dropped,
    Fist,
}

impl GateWhy {
    pub fn as_str(self) -> &'static str {
        match self {
            GateWhy::Armed => "armed",
            GateWhy::Settling => "settling",
            GateWhy::Untracked => "untracked",
            GateWhy::NearHead => "near_head",
            GateWhy::Behind => "behind",
            GateWhy::Raised => "raised",
            GateWhy::Dropped => "dropped",
            GateWhy::Fist => "fist",
        }
    }
}

/// Where the pinch point is relative to the head (metres), for the gate and the logs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GateFeatures {
    /// Along the head's yaw-only forward.
    pub forward: f32,
    pub height: f32,
    pub dist_head: f32,
}

pub fn features(pinch: Vec3, head: &HeadPose) -> GateFeatures {
    let f = head.orientation * Vec3::NEG_Z;
    let flat = Vec3::new(f.x, 0.0, f.z);
    let fwd = if flat.length_squared() > 1e-6 {
        flat.normalize()
    } else {
        Vec3::NEG_Z
    };
    let rel = pinch - head.position;
    GateFeatures {
        forward: rel.dot(fwd),
        height: rel.y,
        dist_head: rel.length(),
    }
}

#[derive(Clone, Debug)]
pub struct IntentGate {
    pub settings: GateSettings,
    since: Option<f64>,
    armed: bool,
}

impl IntentGate {
    pub fn new(settings: GateSettings) -> Self {
        IntentGate {
            settings,
            since: None,
            armed: false,
        }
    }
    pub fn armed(&self) -> bool {
        self.armed
    }

    fn zone(&self, f: &GateFeatures, curl: Option<f32>) -> Result<(), GateWhy> {
        let s = &self.settings;
        if f.dist_head < s.head_clear_m {
            Err(GateWhy::NearHead)
        } else if f.forward < s.front_m {
            Err(GateWhy::Behind)
        } else if f.height > s.above_head_m {
            Err(GateWhy::Raised)
        } else if f.height < -s.below_head_m {
            Err(GateWhy::Dropped)
        } else if curl.is_some_and(|c| c < s.fist_curl_m) {
            Err(GateWhy::Fist)
        } else {
            Ok(())
        }
    }

    /// One frame: `hand` is `(pinch point, curl)` while tracked.
    pub fn step(
        &mut self,
        at_ms: f64,
        hand: Option<(Vec3, Option<f32>)>,
        head: &HeadPose,
    ) -> GateWhy {
        let Some((pinch, curl)) = hand else {
            self.since = None;
            self.armed = false;
            return GateWhy::Untracked;
        };
        match self.zone(&features(pinch, head), curl) {
            Err(why) => {
                self.since = None;
                self.armed = false;
                why
            }
            Ok(()) => {
                let since = *self.since.get_or_insert(at_ms);
                self.armed = self.armed || at_ms - since >= self.settings.dwell_ms;
                if self.armed {
                    GateWhy::Armed
                } else {
                    GateWhy::Settling
                }
            }
        }
    }
}
