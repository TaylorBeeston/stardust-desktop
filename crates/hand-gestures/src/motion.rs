//! Time-dependent gesture primitives over a short per-hand trajectory.
//!
//! The pose [`Engine`](crate::Engine) answers "which poses hold right now". This layer sits
//! beside it, consumes the *same* inputs plus the engine's pose latches, and answers "what did
//! the hand just do over time". It never changes the engine's semantics or version.
//!
//! * [`Trajectory`]: a fixed-capacity, fixed-window ring of one hand's recent poses
//!   ([`TrajectoryPoint`]), reset on any gap, space change or loss, so velocity is never computed
//!   across a discontinuity.
//! * [`MotionEvent`]: either [`Discrete`](MotionEvent::Discrete) (fired once: a flick or a
//!   swipe) or [`Continuous`](MotionEvent::Continuous) (Began → Updated… → Ended/Cancelled,
//!   carrying a value: a drag translation or an accumulated signed angle).
//! * [`TwoHandRelation`]: an anchor hand's palm frame plus an actor point measured in it.
//!
//! Default primitives are pinch-anchored (a pinch is the commit, per the cross-platform
//! convention): **pinch drag**, **pinch flick**, **pinch roll**. They share one clutch per hand
//! ([`ClutchState`]): tracking loss counts as release, a poke or grab suppresses them, and a hand
//! that appears already pinched must release once before it can clutch.
//!
//! **Experiments, off by default** ([`Experiments`]): a clutched swipe and a two-hand anchored
//! circle. They exist so the lab can measure them (false-fire numbers), not as bindings.
//!
//! Recognition results are facts. Nothing here performs actions or arbitrates between
//! primitives; a binding chooses which ones it listens to.

use crate::hand::{Rotation, SampleTime, TrackKey};

/// Version of the motion algorithms (trajectory, clutch, detectors). Carried on every
/// [`MotionEvent`]. Motion parameters at their defaults are not part of a profile's
/// definition hash (so existing profiles keep their hashes); bump this when a default or an
/// algorithm changes.
pub const MOTION_ALGORITHM_VERSION: &str = "hand-gestures-motion-v1";

/// Most points one [`Trajectory`] keeps (≈1.4 s at 90 Hz).
pub const TRAJECTORY_CAPACITY: usize = 128;
/// Oldest point a [`Trajectory`] keeps, relative to its newest.
pub const TRAJECTORY_WINDOW_MS: u64 = 1000;

/// A position with an orientation, in sample space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose3 {
    pub position: [f32; 3],
    pub orientation: Rotation,
}

/// The joints the motion layer reads from one observation. Unknown joints stay `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrajectoryPoint {
    pub at: SampleTime,
    pub palm: Option<Pose3>,
    pub thumb_tip: Option<[f32; 3]>,
    pub index_tip: Option<[f32; 3]>,
    pub middle_tip: Option<[f32; 3]>,
    pub ring_tip: Option<[f32; 3]>,
    pub little_tip: Option<[f32; 3]>,
}

/// Why a [`Trajectory`] dropped its history before taking a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrajectoryReset {
    /// Observations further apart than the engine's `max_gap_ms`.
    Gap,
    /// The sample's space epoch changed (recenter).
    Space,
}

/// One hand's recent history: fixed capacity, fixed time window, continuous by construction.
#[derive(Clone, Debug)]
#[allow(dead_code)] // read by the detectors (next commit)
pub struct Trajectory {
    pub(crate) points: std::collections::VecDeque<TrajectoryPoint>,
    pub(crate) space: Option<crate::hand::SpaceEpoch>,
}

/// Which primitive an event belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MotionKind {
    /// Continuous: the pinch point's translation while pinched (move, scroll).
    PinchDrag,
    /// Discrete: the hand's velocity at an observed pinch release (page next/previous).
    PinchFlick,
    /// Continuous: the hand's twist about its own fingertip axis while pinched (a dial).
    PinchRoll,
    /// Experiment, off by default: a fast straight hand stroke under a clutch.
    Swipe,
    /// Experiment, off by default: an actor point circling an anchor hand's palm.
    AnchoredCircle,
}

/// Direction in the caller's view plane ([`ViewBasis`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlanarDirection {
    Left,
    Right,
    Up,
    Down,
}

/// The caller's view plane: which sample-space directions read as right and up. The default
/// is the OpenXR stage convention (+X right, +Y up, −Z forward).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewBasis {
    pub right: [f32; 3],
    pub up: [f32; 3],
}

/// What poked or grabbed: a suppressor stops every motion primitive of that hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Suppressor {
    /// The application reports the hand is pressing a surface ([`MotionEngine::set_poking`]).
    Poke,
    /// The hand is a fist (all four fingertips curled to the palm), detected here.
    Grab,
}

/// How a continuous primitive stopped normally. Tracking loss counts as a release: the
/// interaction ends where it was, it is not rolled back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EndReason {
    /// The pinch (or the experiment's gate) was observed released.
    Released,
    /// The hand was lost (missing, gap, stale). Ends like a release, but never flicks.
    TrackingLost,
}

/// Why a continuous primitive was abandoned. The application should roll it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MotionCancel {
    Suppressed(Suppressor),
    SpaceChanged,
    SourceChanged,
    ProfileChanged,
    ExplicitReset,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ContinuousPhase {
    Began,
    Updated,
    Ended(EndReason),
    Cancelled(MotionCancel),
}

/// The value a continuous primitive carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MotionValue {
    /// Metres in sample space: `total` since the clutch engaged, `step` since the last event.
    Translation { total: [f32; 3], step: [f32; 3] },
    /// Radians, signed by the right-hand rule about the primitive's axis: `total` since the
    /// clutch engaged (unwrapped, may exceed ±π), `step` since the last event.
    Angle { total: f32, step: f32 },
}

/// A fired-once primitive.
#[derive(Clone, Debug, PartialEq)]
pub struct DiscreteMotion {
    pub kind: MotionKind,
    pub track: TrackKey,
    pub at: SampleTime,
    pub instance: u64,
    pub direction: PlanarDirection,
    /// Raw velocity (m/s, sample space) the direction was classified from.
    pub velocity: [f32; 3],
    pub algorithm: &'static str,
}

/// One lifecycle step of a continuous primitive.
#[derive(Clone, Debug, PartialEq)]
pub struct ContinuousMotion {
    pub kind: MotionKind,
    pub track: TrackKey,
    /// The other hand, for two-hand primitives.
    pub anchor: Option<TrackKey>,
    pub at: SampleTime,
    pub instance: u64,
    pub phase: ContinuousPhase,
    pub value: MotionValue,
    pub algorithm: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MotionEvent {
    Discrete(DiscreteMotion),
    Continuous(ContinuousMotion),
}

/// An anchor hand's palm frame and an actor point measured in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TwoHandRelation {
    pub anchor: TrackKey,
    pub actor: TrackKey,
    /// Anchor palm centre (sample space).
    pub origin: [f32; 3],
    /// Unit vector out of the anchor's palm (up when the palm faces up).
    pub axis: [f32; 3],
    /// The actor point (index fingertip), sample space.
    pub point: [f32; 3],
    /// Distance from the axis line (m).
    pub radial: f32,
    /// Height above the palm along the axis (m).
    pub height: f32,
    /// Angle about the axis (rad, right-hand rule), from a reference fixed in the palm.
    pub angle: f32,
}

/// One hand's shared pinch clutch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ClutchState {
    /// Seen pinched without a release first (new track, after loss or suppression): must
    /// release before it can clutch.
    AwaitRelease,
    /// Released and ready.
    Armed,
    /// Pinched: the pinch primitives are live.
    Held { since: SampleTime },
    /// A poke or grab: everything is off until the pinch is released.
    Suppressed(Suppressor),
}

/// Off-by-default experiments, chosen in code (typed), not in the profile.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Experiments {
    pub swipe: Option<SwipeClutch>,
    pub anchored_circle: bool,
}

/// What must hold for an experimental swipe to count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SwipeClutch {
    /// No clutch: any fast straight stroke (a baseline for measurement only).
    None,
    /// The palm faces the direction of travel: dot(palm normal, motion) ≥ the value.
    PalmLeading(f32),
    /// The hand holds a pinch for the whole stroke.
    Pinch,
}

/// Every motion threshold, read from the profile's `motion.*` parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionSettings {
    pub drag_start_m: f32,
    pub flick_min_speed_mps: f32,
    pub flick_window_ms: f32,
    pub flick_cooldown_ms: f32,
    pub roll_start_rad: f32,
    pub grab_curl_m: f32,
    pub swipe_min_distance_m: f32,
    pub swipe_min_speed_mps: f32,
    pub swipe_max_duration_ms: f32,
    pub swipe_cooldown_ms: f32,
    pub circle_start_rad: f32,
    pub circle_start_window_ms: f32,
    pub circle_min_radius_m: f32,
    pub circle_max_radius_m: f32,
    pub point_lead_m: f32,
    /// From the engine settings: a longer gap between observations is tracking loss.
    pub max_gap_ms: f32,
    /// From the engine settings: a tick this long after the last observation is loss.
    pub stale_after_ms: f32,
}

/// Owns every hand's trajectory and clutch. One per consumer; deterministic for identical
/// input sequences (data time only).
#[derive(Clone, Debug)]
#[allow(dead_code)] // read by the detectors (next commit)
pub struct MotionEngine {
    pub(crate) settings: MotionSettings,
    pub(crate) basis: ViewBasis,
    pub(crate) experiments: Experiments,
}
