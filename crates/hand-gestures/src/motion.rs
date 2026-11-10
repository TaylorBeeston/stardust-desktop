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

use crate::engine::{Discontinuity, EngineInput, PoseLatch, RecognitionFrame};
use crate::hand::{Finger, HandSample, JointId, Rotation, SampleTime, SpaceEpoch, TrackKey};
use crate::profile::{Profile, ids};
use std::collections::{BTreeMap, VecDeque};

/// Version of the motion algorithms (trajectory, clutch, detectors). Carried on every
/// [`MotionEvent`]. Motion parameters at their defaults are not part of a profile's
/// definition hash (so existing profiles keep their hashes); bump this when a default or an
/// algorithm changes.
pub const MOTION_ALGORITHM_VERSION: &str = "hand-gestures-motion-v2";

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
#[derive(Clone, Debug, Default)]
pub struct Trajectory {
    points: VecDeque<TrajectoryPoint>,
    space: Option<SpaceEpoch>,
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
    /// While the clutch is held: middle, ring and little fingertips all within this of the
    /// palm = a fist (the index may stay out, as it does when a pinch closes into a fist).
    pub grab_held_curl_m: f32,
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
pub struct MotionEngine {
    settings: MotionSettings,
    basis: ViewBasis,
    experiments: Experiments,
    hands: BTreeMap<TrackKey, HandState>,
    next_instance: u64,
}

// ---------------------------------------------------------------------------------------------
// small vector helpers (no dependencies)

type V3 = [f32; 3];
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
fn unit(a: V3) -> Option<V3> {
    let l = len(a);
    (l > 1e-6).then(|| scale(a, 1.0 / l))
}
fn dist(a: V3, b: V3) -> f32 {
    len(sub(a, b))
}
/// Wrap an angle into (−π, π].
fn wrap(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let mut a = a % tau;
    if a > std::f32::consts::PI {
        a -= tau;
    } else if a <= -std::f32::consts::PI {
        a += tau;
    }
    a
}
fn ms(from: SampleTime, to: SampleTime) -> f32 {
    to.0.saturating_sub(from.0) as f32 / 1e6
}
fn after(t: SampleTime, ms: f32) -> SampleTime {
    SampleTime(t.0 + (ms.max(0.0) * 1e6) as u64)
}

/// Signed twist (rad, right-hand rule about `axis`) of the rotation taking `from` to `to`
/// (swing–twist decomposition of `to · from⁻¹`).
pub fn twist_about(from: Rotation, to: Rotation, axis: V3) -> f32 {
    let [ax, ay, az, aw] = from.0;
    let inv = [-ax, -ay, -az, aw];
    let [bx, by, bz, bw] = to.0;
    // q = to * from⁻¹
    let q = [
        bw * inv[0] + bx * inv[3] + by * inv[2] - bz * inv[1],
        bw * inv[1] - bx * inv[2] + by * inv[3] + bz * inv[0],
        bw * inv[2] + bx * inv[1] - by * inv[0] + bz * inv[3],
        bw * inv[3] - bx * inv[0] - by * inv[1] - bz * inv[2],
    ];
    let proj = dot([q[0], q[1], q[2]], axis);
    wrap(2.0 * proj.atan2(q[3]))
}

/// Angle of `point` about the line through `origin` along unit `axis`, measured from
/// `reference` (projected into the plane), right-hand rule. Returns (angle, radial, height).
pub fn angle_about(origin: V3, axis: V3, reference: V3, point: V3) -> Option<(f32, f32, f32)> {
    let rel = sub(point, origin);
    let height = dot(rel, axis);
    let planar = sub(rel, scale(axis, height));
    let refp = unit(sub(reference, scale(axis, dot(reference, axis))))?;
    let radial = len(planar);
    let angle = dot(cross(refp, planar), axis).atan2(dot(refp, planar));
    Some((angle, radial, height))
}

// ---------------------------------------------------------------------------------------------
// trajectory

impl TrajectoryPoint {
    pub fn from_sample(s: &HandSample) -> Self {
        let pos = |j: JointId| s.joint(j).known().map(|j| j.position.0);
        TrajectoryPoint {
            at: s.at(),
            palm: s.joint(JointId::Palm).known().map(|j| Pose3 {
                position: j.position.0,
                orientation: j.orientation,
            }),
            thumb_tip: pos(JointId::Tip(Finger::Thumb)),
            index_tip: pos(JointId::Tip(Finger::Index)),
            middle_tip: pos(JointId::Tip(Finger::Middle)),
            ring_tip: pos(JointId::Tip(Finger::Ring)),
            little_tip: pos(JointId::Tip(Finger::Little)),
        }
    }
    pub fn palm_position(&self) -> Option<V3> {
        self.palm.map(|p| p.position)
    }
    /// Midpoint of the thumb and index tips: where a pinch holds things.
    pub fn pinch_point(&self) -> Option<V3> {
        Some(scale(add(self.thumb_tip?, self.index_tip?), 0.5))
    }
    /// Unit vector out of the palm (palm-local −Y).
    pub fn palm_normal(&self) -> Option<V3> {
        self.palm.map(|p| p.orientation.rotate([0.0, -1.0, 0.0]))
    }
    /// Unit vector toward the fingertips (palm-local −Z): the roll axis.
    pub fn distal_axis(&self) -> Option<V3> {
        self.palm.map(|p| p.orientation.rotate([0.0, 0.0, -1.0]))
    }
    /// Farthest of the four fingertips from the palm (m): small = a fist.
    pub fn curl(&self) -> Option<f32> {
        let palm = self.palm_position()?;
        [
            self.index_tip,
            self.middle_tip,
            self.ring_tip,
            self.little_tip,
        ]
        .into_iter()
        .map(|t| t.map(|t| dist(t, palm)))
        .try_fold(0f32, |m, d| d.map(|d| m.max(d)))
    }
    /// Farthest of the middle, ring and little fingertips from the palm (m): small with the
    /// index still out = a fist closed from a pinch.
    pub fn curl3(&self) -> Option<f32> {
        let palm = self.palm_position()?;
        [self.middle_tip, self.ring_tip, self.little_tip]
            .into_iter()
            .map(|t| t.map(|t| dist(t, palm)))
            .try_fold(0f32, |m, d| d.map(|d| m.max(d)))
    }
    /// How far the index tip reaches past the mean of the other three (m): large = pointing.
    pub fn index_lead(&self) -> Option<f32> {
        let palm = self.palm_position()?;
        let others = [self.middle_tip?, self.ring_tip?, self.little_tip?];
        let mean = others.iter().map(|t| dist(*t, palm)).sum::<f32>() / 3.0;
        Some(dist(self.index_tip?, palm) - mean)
    }
}

impl Trajectory {
    pub fn new() -> Self {
        Self::default()
    }
    /// Append a point; first drop the history if it would not be continuous with it.
    pub fn push(
        &mut self,
        p: TrajectoryPoint,
        space: SpaceEpoch,
        max_gap_ms: f32,
    ) -> Option<TrajectoryReset> {
        let mut reset = None;
        if self.space.is_some_and(|s| s != space) {
            reset = Some(TrajectoryReset::Space);
        } else if let Some(last) = self.points.back()
            && ms(last.at, p.at) > max_gap_ms
        {
            reset = Some(TrajectoryReset::Gap);
        }
        if reset.is_some() {
            self.points.clear();
        }
        self.space = Some(space);
        self.points.push_back(p);
        while self.points.len() > TRAJECTORY_CAPACITY
            || self
                .points
                .front()
                .is_some_and(|f| ms(f.at, p.at) > TRAJECTORY_WINDOW_MS as f32)
        {
            self.points.pop_front();
        }
        reset
    }
    pub fn clear(&mut self) {
        self.points.clear();
    }
    pub fn points(&self) -> impl DoubleEndedIterator<Item = &TrajectoryPoint> {
        self.points.iter()
    }
    pub fn latest(&self) -> Option<&TrajectoryPoint> {
        self.points.back()
    }
    pub fn len(&self) -> usize {
        self.points.len()
    }
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
    /// Continuous history, newest minus oldest (ms).
    pub fn span_ms(&self) -> f32 {
        match (self.points.front(), self.points.back()) {
            (Some(a), Some(b)) => ms(a.at, b.at),
            _ => 0.0,
        }
    }
    /// Mean velocity (m/s) of `f` over about the last `over_ms`: from the newest point back to
    /// the oldest point not older than that. `None` with under half the window of history.
    pub fn velocity(&self, over_ms: f32, f: impl Fn(&TrajectoryPoint) -> Option<V3>) -> Option<V3> {
        let newest = self.points.back()?;
        let now = f(newest)?;
        let old = self
            .points
            .iter()
            .find(|p| ms(p.at, newest.at) <= over_ms && f(p).is_some())?;
        let dt = ms(old.at, newest.at);
        if dt < over_ms * 0.5 || dt <= 0.0 {
            return None;
        }
        Some(scale(sub(now, f(old)?), 1000.0 / dt))
    }
}

impl Default for ViewBasis {
    fn default() -> Self {
        ViewBasis {
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
        }
    }
}
impl ViewBasis {
    /// The dominant in-plane direction of `v` and its size along it, or `None` when the
    /// depth component (toward/away) is the largest.
    pub fn classify(&self, v: V3) -> Option<(PlanarDirection, f32)> {
        let r = dot(v, self.right);
        let u = dot(v, self.up);
        let depth = len(sub(v, add(scale(self.right, r), scale(self.up, u))));
        let (dir, mag) = if r.abs() >= u.abs() {
            (
                if r >= 0.0 {
                    PlanarDirection::Right
                } else {
                    PlanarDirection::Left
                },
                r.abs(),
            )
        } else {
            (
                if u >= 0.0 {
                    PlanarDirection::Up
                } else {
                    PlanarDirection::Down
                },
                u.abs(),
            )
        };
        (mag >= depth).then_some((dir, mag))
    }
    /// The off-axis part of `v` within the view plane, for direction `d`.
    fn off_axis(&self, v: V3, d: PlanarDirection) -> f32 {
        match d {
            PlanarDirection::Left | PlanarDirection::Right => dot(v, self.up).abs(),
            PlanarDirection::Up | PlanarDirection::Down => dot(v, self.right).abs(),
        }
    }
}
impl PlanarDirection {
    pub fn opposite(self) -> Self {
        match self {
            PlanarDirection::Left => PlanarDirection::Right,
            PlanarDirection::Right => PlanarDirection::Left,
            PlanarDirection::Up => PlanarDirection::Down,
            PlanarDirection::Down => PlanarDirection::Up,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// the anchored-circle accumulator (also usable on its own, e.g. around a virtual anchor)

/// Accumulates an unwrapped angle and decides when a circling motion has *begun*: the net
/// angle must change by `start_rad` within `window_ms`. Position jitter about a fixed point
/// telescopes (the sum of differences of a bounded angle stays bounded), so it never begins.
#[derive(Clone, Debug)]
pub struct CircleAccumulator {
    start_rad: f32,
    window_ms: f32,
    last: Option<f32>,
    total: f32,
    history: VecDeque<(SampleTime, f32)>,
    began: bool,
}
/// One accumulator step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CircleStep {
    pub total: f32,
    pub step: f32,
    /// True on the sample where the circle began.
    pub began_now: bool,
    pub began: bool,
}
impl CircleAccumulator {
    pub fn new(start_rad: f32, window_ms: f32) -> Self {
        CircleAccumulator {
            start_rad,
            window_ms,
            last: None,
            total: 0.0,
            history: VecDeque::new(),
            began: false,
        }
    }
    pub fn push(&mut self, at: SampleTime, angle: f32) -> CircleStep {
        let step = self.last.map(|l| wrap(angle - l)).unwrap_or(0.0);
        self.last = Some(angle);
        self.total += step;
        self.history.push_back((at, self.total));
        while self
            .history
            .front()
            .is_some_and(|(t, _)| ms(*t, at) > self.window_ms)
        {
            self.history.pop_front();
        }
        let mut began_now = false;
        if !self.began
            && self
                .history
                .iter()
                .any(|(_, t)| (self.total - t).abs() >= self.start_rad)
        {
            self.began = true;
            began_now = true;
        }
        CircleStep {
            total: self.total,
            step,
            began_now,
            began: self.began,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// the engine

#[derive(Clone, Debug)]
struct Held {
    start_point: V3,
    last_point: V3,
    last_rotation: Option<Rotation>,
    drag: Option<u64>,
    roll_total: f32,
    roll_reported: f32,
    roll: Option<u64>,
}

#[derive(Clone, Debug)]
struct Circling {
    anchor: TrackKey,
    acc: CircleAccumulator,
    instance: Option<u64>,
    reported: f32,
}

#[derive(Clone, Debug)]
struct HandState {
    traj: Trajectory,
    last_at: SampleTime,
    lost: bool,
    clutch: ClutchState,
    pinch: PoseLatch,
    palm_up: PoseLatch,
    grab: bool,
    held_fist: bool,
    poking: bool,
    pointing: bool,
    held: Option<Held>,
    flick_ready: SampleTime,
    swipe_ready: SampleTime,
    swipe_floor: SampleTime,
    last_swipe: Option<(PlanarDirection, SampleTime)>,
    circling: Option<Circling>,
    relation: Option<TwoHandRelation>,
}
impl HandState {
    fn new(at: SampleTime) -> Self {
        HandState {
            traj: Trajectory::new(),
            last_at: at,
            lost: false,
            clutch: ClutchState::AwaitRelease,
            pinch: PoseLatch::Unknown(crate::hand::MissingReason::NotTracked),
            palm_up: PoseLatch::Unknown(crate::hand::MissingReason::NotTracked),
            grab: false,
            held_fist: false,
            poking: false,
            pointing: false,
            held: None,
            flick_ready: SampleTime(0),
            swipe_ready: SampleTime(0),
            swipe_floor: SampleTime(0),
            last_swipe: None,
            circling: None,
            relation: None,
        }
    }
    fn suppressor(&self) -> Option<Suppressor> {
        if self.poking {
            Some(Suppressor::Poke)
        } else if self.grab || (self.held_fist && matches!(self.clutch, ClutchState::Held { .. })) {
            Some(Suppressor::Grab)
        } else {
            None
        }
    }
}

/// A newly seen hand must be tracked this long before a swipe may start (so a hand that
/// enters view already moving does not swipe).
const MIN_HISTORY_MS: f32 = 100.0;
/// The grab gate releases this far (m) past its enter threshold.
const GRAB_HYSTERESIS_M: f32 = 0.008;
/// The point gate releases at this fraction of its enter lead.
const POINT_EXIT_FRACTION: f32 = 0.7;
/// A swipe's in-plane off-axis part may be at most this fraction of its main axis.
const SWIPE_MAX_OFF_AXIS: f32 = 0.5;
/// An anchored circle's actor may be this far below the anchor palm (m)…
const CIRCLE_MIN_HEIGHT_M: f32 = -0.03;
/// …and at most this far above it.
const CIRCLE_MAX_HEIGHT_M: f32 = 0.30;

impl MotionEngine {
    pub fn new(profile: &Profile) -> Self {
        MotionEngine {
            settings: profile.motion(),
            basis: ViewBasis::default(),
            experiments: Experiments::default(),
            hands: BTreeMap::new(),
            next_instance: 1,
        }
    }
    pub fn with_basis(mut self, basis: ViewBasis) -> Self {
        self.basis = basis;
        self
    }
    /// Turn on lab-only experiments (off by default; never a default binding).
    pub fn with_experiments(mut self, experiments: Experiments) -> Self {
        self.experiments = experiments;
        self
    }
    pub fn settings(&self) -> &MotionSettings {
        &self.settings
    }
    pub fn clutch(&self, track: TrackKey) -> Option<ClutchState> {
        self.hands.get(&track).map(|h| h.clutch)
    }
    pub fn trajectory(&self, track: TrackKey) -> Option<&Trajectory> {
        self.hands.get(&track).map(|h| &h.traj)
    }
    /// The live two-hand relation with `actor` as the actor (experiment only).
    pub fn relation(&self, actor: TrackKey) -> Option<TwoHandRelation> {
        self.hands.get(&actor).and_then(|h| h.relation)
    }

    /// Feed the same input the pose [`Engine`](crate::Engine) just took, with the frame it
    /// returned (its latches are the pinch and palm-up clutches). Call after the engine, in
    /// input order.
    pub fn push(&mut self, input: &EngineInput, frame: &RecognitionFrame) -> Vec<MotionEvent> {
        let mut out = Vec::new();
        match input {
            EngineInput::Observed(s) => self.observe(s, frame, &mut out),
            EngineInput::Missing { track, at, .. } => self.lose(*track, *at, &mut out),
            EngineInput::Tick(at) => {
                let stale: Vec<TrackKey> = self
                    .hands
                    .iter()
                    .filter(|(_, h)| !h.lost && ms(h.last_at, *at) > self.settings.stale_after_ms)
                    .map(|(k, _)| *k)
                    .collect();
                for k in stale {
                    self.lose(k, *at, &mut out);
                }
            }
            EngineInput::Discontinuity { at, kind } => {
                let (why, keys): (MotionCancel, Vec<TrackKey>) = match kind {
                    Discontinuity::Recenter { .. } => (
                        MotionCancel::SpaceChanged,
                        self.hands.keys().copied().collect(),
                    ),
                    Discontinuity::SourceReplaced { stream } => (
                        MotionCancel::SourceChanged,
                        self.hands
                            .keys()
                            .filter(|k| k.stream == *stream)
                            .copied()
                            .collect(),
                    ),
                    Discontinuity::ExplicitReset => (
                        MotionCancel::ExplicitReset,
                        self.hands.keys().copied().collect(),
                    ),
                };
                for k in &keys {
                    self.cancel(*k, *at, why, &mut out);
                }
                if matches!(kind, Discontinuity::Recenter { .. }) {
                    for k in keys {
                        let h = self.hands.get_mut(&k).unwrap();
                        h.traj.clear();
                        h.clutch = ClutchState::AwaitRelease;
                    }
                } else {
                    for k in keys {
                        self.hands.remove(&k);
                    }
                }
            }
        }
        out
    }

    /// New thresholds: cancels everything live (like the engine's profile swap) and requires
    /// a fresh release before anything clutches again.
    pub fn replace_profile(&mut self, profile: &Profile, at: SampleTime) -> Vec<MotionEvent> {
        let mut out = Vec::new();
        let keys: Vec<TrackKey> = self.hands.keys().copied().collect();
        for k in keys {
            self.cancel(k, at, MotionCancel::ProfileChanged, &mut out);
            let h = self.hands.get_mut(&k).unwrap();
            h.traj.clear();
            h.clutch = ClutchState::AwaitRelease;
        }
        self.settings = profile.motion();
        out
    }

    /// The application reports that `track`'s fingertip is pressing a surface (a poke).
    /// While poking, every primitive of that hand is suppressed.
    pub fn set_poking(
        &mut self,
        track: TrackKey,
        poking: bool,
        at: SampleTime,
    ) -> Vec<MotionEvent> {
        let mut out = Vec::new();
        let Some(h) = self.hands.get_mut(&track) else {
            return out;
        };
        h.poking = poking;
        if poking {
            self.suppress(track, at, Suppressor::Poke, &mut out);
        }
        out
    }

    fn instance(&mut self) -> u64 {
        let i = self.next_instance;
        self.next_instance += 1;
        i
    }

    #[allow(clippy::too_many_arguments)] // one flat constructor for every lifecycle step
    fn continuous(
        out: &mut Vec<MotionEvent>,
        kind: MotionKind,
        track: TrackKey,
        anchor: Option<TrackKey>,
        at: SampleTime,
        instance: u64,
        phase: ContinuousPhase,
        value: MotionValue,
    ) {
        out.push(MotionEvent::Continuous(ContinuousMotion {
            kind,
            track,
            anchor,
            at,
            instance,
            phase,
            value,
            algorithm: MOTION_ALGORITHM_VERSION,
        }));
    }

    /// End (normally) everything live on `track`: pinch primitives and any circle it is the
    /// actor or the anchor of.
    fn end_all(
        &mut self,
        track: TrackKey,
        at: SampleTime,
        reason: EndReason,
        out: &mut Vec<MotionEvent>,
    ) {
        self.finish(track, at, ContinuousPhase::Ended(reason), out);
    }
    fn cancel(
        &mut self,
        track: TrackKey,
        at: SampleTime,
        why: MotionCancel,
        out: &mut Vec<MotionEvent>,
    ) {
        self.finish(track, at, ContinuousPhase::Cancelled(why), out);
    }
    fn finish(
        &mut self,
        track: TrackKey,
        at: SampleTime,
        phase: ContinuousPhase,
        out: &mut Vec<MotionEvent>,
    ) {
        self.finish_pinch(track, at, phase, out);
        // circles where this hand is the actor, or the anchor
        let actors: Vec<TrackKey> = self
            .hands
            .iter()
            .filter(|(k, h)| **k == track || h.circling.as_ref().is_some_and(|c| c.anchor == track))
            .map(|(k, _)| *k)
            .collect();
        for a in actors {
            let h = self.hands.get_mut(&a).unwrap();
            h.relation = None;
            if let Some(c) = h.circling.take()
                && let Some(i) = c.instance
            {
                Self::continuous(
                    out,
                    MotionKind::AnchoredCircle,
                    a,
                    Some(c.anchor),
                    at,
                    i,
                    phase,
                    MotionValue::Angle {
                        total: c.acc.total,
                        step: 0.0,
                    },
                );
            }
        }
    }

    fn suppress(
        &mut self,
        track: TrackKey,
        at: SampleTime,
        by: Suppressor,
        out: &mut Vec<MotionEvent>,
    ) {
        let live = self
            .hands
            .get(&track)
            .is_some_and(|h| h.held.is_some() || h.circling.is_some());
        if live {
            self.cancel(track, at, MotionCancel::Suppressed(by), out);
        }
        if let Some(h) = self.hands.get_mut(&track)
            && !matches!(h.clutch, ClutchState::Suppressed(_))
        {
            h.clutch = ClutchState::Suppressed(by);
        }
    }

    /// Tracking loss counts as release: live primitives end where they were (no flick), the
    /// history is dropped, and the hand must release before it clutches again.
    fn lose(&mut self, track: TrackKey, at: SampleTime, out: &mut Vec<MotionEvent>) {
        if !self.hands.contains_key(&track) {
            return;
        }
        self.end_all(track, at, EndReason::TrackingLost, out);
        let h = self.hands.get_mut(&track).unwrap();
        h.traj.clear();
        h.lost = true;
        h.last_at = at;
        h.clutch = ClutchState::AwaitRelease;
        h.pinch = PoseLatch::Unknown(crate::hand::MissingReason::NotTracked);
        h.palm_up = PoseLatch::Unknown(crate::hand::MissingReason::NotTracked);
    }

    fn observe(&mut self, s: &HandSample, frame: &RecognitionFrame, out: &mut Vec<MotionEvent>) {
        let key = s.track();
        let at = s.at();
        let st = self.settings;
        self.hands.entry(key).or_insert_with(|| HandState::new(at));
        // a gap is a loss first (the engine also cancels its own gestures on it)
        let (gap, space_changed) = {
            let h = &self.hands[&key];
            (
                !h.lost && !h.traj.is_empty() && ms(h.last_at, at) > st.max_gap_ms,
                h.traj.latest().is_some() && h.traj.space.is_some_and(|sp| sp != s.space()),
            )
        };
        if space_changed {
            self.cancel(key, at, MotionCancel::SpaceChanged, out);
            let h = self.hands.get_mut(&key).unwrap();
            h.traj.clear();
            h.clutch = ClutchState::AwaitRelease;
        } else if gap {
            self.lose(key, at, out);
        }
        let point = TrajectoryPoint::from_sample(s);
        {
            let h = self.hands.get_mut(&key).unwrap();
            h.lost = false;
            h.last_at = at;
            for l in frame.latches.iter().filter(|l| l.track == key) {
                if l.pose == ids::INDEX_PINCH {
                    h.pinch = l.latch;
                } else if l.pose == ids::PALM_UP {
                    h.palm_up = l.latch;
                }
            }
            h.traj.push(point, s.space(), st.max_gap_ms);
            if let Some(c) = point.curl() {
                h.grab = if h.grab {
                    c <= st.grab_curl_m + GRAB_HYSTERESIS_M
                } else {
                    c <= st.grab_curl_m
                };
            }
            if let Some(c) = point.curl3() {
                h.held_fist = if h.held_fist {
                    c <= st.grab_held_curl_m + GRAB_HYSTERESIS_M
                } else {
                    c <= st.grab_held_curl_m
                };
            }
            if let Some(l) = point.index_lead() {
                h.pointing = if h.pointing {
                    l >= st.point_lead_m * POINT_EXIT_FRACTION
                } else {
                    l >= st.point_lead_m
                };
            }
        }
        // ---- the shared pinch clutch ----
        let suppressor = self.hands[&key].suppressor();
        if let Some(by) = suppressor {
            self.suppress(key, at, by, out);
        } else {
            let (clutch, pinch) = {
                let h = &self.hands[&key];
                (h.clutch, h.pinch)
            };
            match (clutch, pinch) {
                (ClutchState::Suppressed(_) | ClutchState::AwaitRelease, PoseLatch::Inactive) => {
                    self.hands.get_mut(&key).unwrap().clutch = ClutchState::Armed;
                }
                (ClutchState::Armed, PoseLatch::Active) => {
                    let h = self.hands.get_mut(&key).unwrap();
                    let start = point.pinch_point().or(point.palm_position());
                    if let Some(start) = start {
                        h.clutch = ClutchState::Held { since: at };
                        h.held = Some(Held {
                            start_point: start,
                            last_point: start,
                            last_rotation: point.palm.map(|p| p.orientation),
                            drag: None,
                            roll_total: 0.0,
                            roll_reported: 0.0,
                            roll: None,
                        });
                    }
                }
                (ClutchState::Held { .. }, PoseLatch::Active) => self.update_held(key, &point, out),
                (ClutchState::Held { .. }, PoseLatch::Inactive) => {
                    self.finish_pinch(key, at, ContinuousPhase::Ended(EndReason::Released), out);
                    self.flick(key, at, out);
                    self.hands.get_mut(&key).unwrap().clutch = ClutchState::Armed;
                }
                (ClutchState::Held { .. }, PoseLatch::Unknown(_)) => {
                    // the pinch can't be seen: a release by loss (no flick)
                    self.finish_pinch(
                        key,
                        at,
                        ContinuousPhase::Ended(EndReason::TrackingLost),
                        out,
                    );
                    self.hands.get_mut(&key).unwrap().clutch = ClutchState::AwaitRelease;
                }
                _ => {}
            }
        }
        if suppressor.is_none() {
            if let Some(clutch) = self.experiments.swipe {
                self.swipe(key, at, clutch, out);
            }
            if self.experiments.anchored_circle {
                self.circle(key, at, out);
            }
        }
    }

    /// End or cancel the live pinch primitives (drag, roll) of `key`, with their totals.
    fn finish_pinch(
        &mut self,
        key: TrackKey,
        at: SampleTime,
        phase: ContinuousPhase,
        out: &mut Vec<MotionEvent>,
    ) {
        let Some(held) = self.hands.get_mut(&key).and_then(|h| h.held.take()) else {
            return;
        };
        if let Some(i) = held.drag {
            Self::continuous(
                out,
                MotionKind::PinchDrag,
                key,
                None,
                at,
                i,
                phase,
                MotionValue::Translation {
                    total: sub(held.last_point, held.start_point),
                    step: [0.0; 3],
                },
            );
        }
        if let Some(i) = held.roll {
            Self::continuous(
                out,
                MotionKind::PinchRoll,
                key,
                None,
                at,
                i,
                phase,
                MotionValue::Angle {
                    total: held.roll_total,
                    step: 0.0,
                },
            );
        }
    }

    fn update_held(&mut self, key: TrackKey, point: &TrajectoryPoint, out: &mut Vec<MotionEvent>) {
        let st = self.settings;
        let at = point.at;
        let mut held = self.hands.get_mut(&key).unwrap().held.take().expect("held");
        // drag: the pinch point's translation since the clutch engaged
        if let Some(p) = point.pinch_point().or(point.palm_position()) {
            let total = sub(p, held.start_point);
            let step = sub(p, held.last_point);
            held.last_point = p;
            match held.drag {
                Some(i) => Self::continuous(
                    out,
                    MotionKind::PinchDrag,
                    key,
                    None,
                    at,
                    i,
                    ContinuousPhase::Updated,
                    MotionValue::Translation { total, step },
                ),
                None if len(total) >= st.drag_start_m => {
                    let i = self.instance();
                    held.drag = Some(i);
                    Self::continuous(
                        out,
                        MotionKind::PinchDrag,
                        key,
                        None,
                        at,
                        i,
                        ContinuousPhase::Began,
                        MotionValue::Translation { total, step: total },
                    );
                }
                None => {}
            }
        }
        // roll: twist about the hand's own fingertip axis, accumulated sample to sample
        if let (Some(palm), Some(axis)) = (point.palm, point.distal_axis()) {
            if let Some(prev) = held.last_rotation {
                held.roll_total += twist_about(prev, palm.orientation, axis);
            }
            held.last_rotation = Some(palm.orientation);
            let total = held.roll_total;
            match held.roll {
                Some(i) => {
                    let step = total - held.roll_reported;
                    held.roll_reported = total;
                    Self::continuous(
                        out,
                        MotionKind::PinchRoll,
                        key,
                        None,
                        at,
                        i,
                        ContinuousPhase::Updated,
                        MotionValue::Angle { total, step },
                    );
                }
                None if total.abs() >= st.roll_start_rad => {
                    let i = self.instance();
                    held.roll = Some(i);
                    held.roll_reported = total;
                    Self::continuous(
                        out,
                        MotionKind::PinchRoll,
                        key,
                        None,
                        at,
                        i,
                        ContinuousPhase::Began,
                        MotionValue::Angle { total, step: total },
                    );
                }
                None => {}
            }
        }
        self.hands.get_mut(&key).unwrap().held = Some(held);
    }

    /// At an *observed* release: the palm's velocity over the window ending at the release.
    fn flick(&mut self, key: TrackKey, at: SampleTime, out: &mut Vec<MotionEvent>) {
        let st = self.settings;
        let basis = self.basis;
        let h = &self.hands[&key];
        if at < h.flick_ready {
            return;
        }
        let Some(v) = h.traj.velocity(st.flick_window_ms, |p| p.palm_position()) else {
            return;
        };
        let Some((direction, speed)) = basis.classify(v) else {
            return;
        };
        if speed < st.flick_min_speed_mps {
            return;
        }
        let instance = self.instance();
        self.hands.get_mut(&key).unwrap().flick_ready = after(at, st.flick_cooldown_ms);
        out.push(MotionEvent::Discrete(DiscreteMotion {
            kind: MotionKind::PinchFlick,
            track: key,
            at,
            instance,
            direction,
            velocity: v,
            algorithm: MOTION_ALGORITHM_VERSION,
        }));
    }

    /// Experiment: a fast, straight, in-plane palm stroke under the chosen clutch.
    fn swipe(
        &mut self,
        key: TrackKey,
        at: SampleTime,
        clutch: SwipeClutch,
        out: &mut Vec<MotionEvent>,
    ) {
        let st = self.settings;
        let basis = self.basis;
        let h = &self.hands[&key];
        if at < h.swipe_ready {
            return;
        }
        let Some(now) = h.traj.latest().and_then(|p| p.palm.map(|q| (p, q))) else {
            return;
        };
        let first = h.traj.points().next().map(|p| p.at).unwrap_or(at);
        let mut found = None;
        for p0 in h.traj.points() {
            if p0.at < h.swipe_floor || ms(p0.at, at) > st.swipe_max_duration_ms || p0.at >= at {
                continue;
            }
            if ms(first, p0.at) < MIN_HISTORY_MS {
                continue;
            }
            let Some(start) = p0.palm_position() else {
                continue;
            };
            let d = sub(now.1.position, start);
            let Some((dir, along)) = basis.classify(d) else {
                continue;
            };
            let dt = ms(p0.at, at);
            if along < st.swipe_min_distance_m
                || along / dt * 1000.0 < st.swipe_min_speed_mps
                || basis.off_axis(d, dir) > SWIPE_MAX_OFF_AXIS * along
            {
                continue;
            }
            let ok = match clutch {
                SwipeClutch::None => true,
                SwipeClutch::PalmLeading(min) => match (now.0.palm_normal(), unit(d)) {
                    (Some(n), Some(u)) => dot(n, u) >= min,
                    _ => false,
                },
                SwipeClutch::Pinch => {
                    matches!(h.clutch, ClutchState::Held { since } if since <= p0.at)
                }
            };
            if ok {
                found = Some((dir, scale(d, 1000.0 / dt)));
                break;
            }
        }
        let Some((direction, velocity)) = found else {
            return;
        };
        // the natural return stroke right after a swipe is not a swipe the other way
        if let Some((last, t)) = h.last_swipe
            && last == direction.opposite()
            && ms(t, at) < 2.0 * st.swipe_cooldown_ms.max(250.0)
        {
            return;
        }
        let instance = self.instance();
        let h = self.hands.get_mut(&key).unwrap();
        h.swipe_ready = after(at, st.swipe_cooldown_ms);
        h.swipe_floor = at;
        h.last_swipe = Some((direction, at));
        out.push(MotionEvent::Discrete(DiscreteMotion {
            kind: MotionKind::Swipe,
            track: key,
            at,
            instance,
            direction,
            velocity,
            algorithm: MOTION_ALGORITHM_VERSION,
        }));
    }

    /// Experiment: this hand's index tip circling another hand's upturned palm, while this
    /// hand points. Gate off = Ended(Released); either hand lost = Ended(TrackingLost).
    fn circle(&mut self, key: TrackKey, at: SampleTime, out: &mut Vec<MotionEvent>) {
        let st = self.settings;
        let anchor = self
            .hands
            .iter()
            .filter(|(k, h)| {
                **k != key
                    && !h.lost
                    && h.palm_up == PoseLatch::Active
                    && h.suppressor().is_none()
                    && ms(h.last_at, at) <= st.max_gap_ms
            })
            .find_map(|(k, h)| h.traj.latest().and_then(|p| p.palm.map(|_| (*k, *p))));
        let actor = &self.hands[&key];
        let tip = actor.traj.latest().and_then(|p| p.index_tip);
        let relation = match (anchor, tip, actor.pointing) {
            (Some((ak, ap)), Some(tip), true) => {
                let (Some(axis), Some(reference), Some(origin)) =
                    (ap.palm_normal(), ap.distal_axis(), ap.palm_position())
                else {
                    return;
                };
                angle_about(origin, axis, reference, tip).and_then(|(angle, radial, height)| {
                    (radial >= st.circle_min_radius_m
                        && radial <= st.circle_max_radius_m
                        && (CIRCLE_MIN_HEIGHT_M..=CIRCLE_MAX_HEIGHT_M).contains(&height))
                    .then_some(TwoHandRelation {
                        anchor: ak,
                        actor: key,
                        origin,
                        axis,
                        point: tip,
                        radial,
                        height,
                        angle,
                    })
                })
            }
            _ => None,
        };
        let Some(rel) = relation else {
            // the gate is off: a live circle ends as a release
            let h = self.hands.get_mut(&key).unwrap();
            h.relation = None;
            if let Some(c) = h.circling.take()
                && let Some(i) = c.instance
            {
                Self::continuous(
                    out,
                    MotionKind::AnchoredCircle,
                    key,
                    Some(c.anchor),
                    at,
                    i,
                    ContinuousPhase::Ended(EndReason::Released),
                    MotionValue::Angle {
                        total: c.acc.total,
                        step: 0.0,
                    },
                );
            }
            return;
        };
        let new_instance = {
            let h = &self.hands[&key];
            h.circling.as_ref().is_none_or(|c| c.anchor != rel.anchor)
        };
        if new_instance {
            // a different anchor: end the old one first
            let h = self.hands.get_mut(&key).unwrap();
            if let Some(c) = h.circling.take()
                && let Some(i) = c.instance
            {
                Self::continuous(
                    out,
                    MotionKind::AnchoredCircle,
                    key,
                    Some(c.anchor),
                    at,
                    i,
                    ContinuousPhase::Ended(EndReason::Released),
                    MotionValue::Angle {
                        total: c.acc.total,
                        step: 0.0,
                    },
                );
            }
            h.circling = Some(Circling {
                anchor: rel.anchor,
                acc: CircleAccumulator::new(st.circle_start_rad, st.circle_start_window_ms),
                instance: None,
                reported: 0.0,
            });
        }
        let step = {
            let h = self.hands.get_mut(&key).unwrap();
            h.relation = Some(rel);
            h.circling.as_mut().unwrap().acc.push(at, rel.angle)
        };
        if step.began_now {
            let i = self.instance();
            let c = self.hands.get_mut(&key).unwrap().circling.as_mut().unwrap();
            c.instance = Some(i);
            c.reported = step.total;
            Self::continuous(
                out,
                MotionKind::AnchoredCircle,
                key,
                Some(rel.anchor),
                at,
                i,
                ContinuousPhase::Began,
                MotionValue::Angle {
                    total: step.total,
                    step: step.total,
                },
            );
        } else if step.began {
            let c = self.hands.get_mut(&key).unwrap().circling.as_mut().unwrap();
            let i = c.instance.unwrap();
            let d = step.total - c.reported;
            c.reported = step.total;
            Self::continuous(
                out,
                MotionKind::AnchoredCircle,
                key,
                Some(rel.anchor),
                at,
                i,
                ContinuousPhase::Updated,
                MotionValue::Angle {
                    total: step.total,
                    step: d,
                },
            );
        }
    }
}
