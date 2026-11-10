//! Hand pose evidence and temporal gestures, independent of any renderer, transport or clock.
//!
//! * [`HandSample`] is one validated, source-neutral observation of one tracked hand. Missing
//!   joints and metrics are [`Availability::Unknown`], never zero-filled.
//! * [`PoseModel`] is the pure evaluator: named, *non-exclusive* poses with per-gate evidence in
//!   physical units. Membership is a heuristic degree of fit, not a probability.
//! * [`Engine`] is the single owner of all time, latch, history and lifecycle state. Loss, stale
//!   ticks, recenter, source replacement and profile swaps cancel; a fresh activation always
//!   needs the recipe's own valid release first.
//! * [`Profile`] is an immutable, validated set of definitions with a parameter catalogue that
//!   drives both explanations and editors. Persistence lives outside this crate.
//!
//! * [`motion`] adds time-dependent primitives beside the engine (pinch drag, flick and roll;
//!   swipe and an anchored circle as off-by-default experiments) over a short trajectory.
//!
//! Recognition results are facts. Nothing here performs actions, captures input or arbitrates.

mod engine;
mod hand;
pub mod motion;
mod pose;
mod profile;
pub mod synthetic;

pub use engine::{
    Cancellation, Discontinuity, Engine, EngineInput, GestureEvent, GestureTransition, PoseLatch,
    PoseStatus, RecognitionEpoch, RecognitionFrame, TemporalBlocker, TemporalExplanation,
    TemporalPhase,
};
pub use hand::{
    Availability, ClockBasis, Error, Finger, HandId, HandSample, HandSampleBuilder, Joint, JointId,
    MissingReason, NativeMetric, ObservationId, Point3, Provenance, Rotation, SampleTime, Side,
    SourceDescriptor, SourceEpoch, SpaceEpoch, StreamId, TrackKey, UnitVector, UpSource,
};
pub use motion::{
    ContinuousMotion, ContinuousPhase, DiscreteMotion, EndReason, MOTION_ALGORITHM_VERSION,
    MotionCancel, MotionEngine, MotionEvent, MotionKind, MotionSettings, MotionValue,
    PlanarDirection, Suppressor, Trajectory, TrajectoryPoint, TwoHandRelation, ViewBasis,
};
pub use pose::{
    Direction, Feature, FeatureValue, GateEvidence, MetricOrigin, PoseEvidence, PoseFrame,
    PoseModel,
};
pub use profile::{
    ConditionSpec, DEFINITION_SCHEMA, EngineSettings, GestureId, GestureSpec, ParameterDescriptor,
    ParameterId, PoseId, PoseSpec, Profile, ProfileDraft, RearmSpec, RecipeSpec, Unit, ids,
};

/// Version of the feature algorithms. Bump when any derived feature's math changes so that
/// recorded evidence and fitted profiles can be scoped for revalidation.
pub const FEATURE_ALGORITHM_VERSION: &str = "hand-gestures-features-v1";
/// Version of the temporal engine semantics (latching, rearm, cancellation rules).
pub const ENGINE_VERSION: &str = "hand-gestures-engine-v1";
