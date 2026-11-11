//! Distance pinch: aim with a hand ray, pinch to commit (M9-SCOPE.md, item 1, slice 1a).
//!
//! The pure half lives here and is unit-tested without a server:
//! * [`ray`]: where each hand's ray comes from ([`RayMode`]: shoulder through the pinch, or
//!   along the palm normal), plus smoothing;
//! * [`controller`]: per hand, which targets get the ray, when a target locks (at the clutch's
//!   pinch-down, using the ray from just *before* the press), when near reach wins, and how a
//!   release, a tracking loss or a suppression ends the lock;
//! * [`mode`]: the live mode switch (a small file plus a CLI, bindable to a key).
//!
//! The client (`src/main.rs`) feeds it routed hands through the M8 pinch clutch and publishes
//! one molecules beam input method per hand, so existing `Grabbable`s and panels react to it
//! without changes.

pub mod controller;
pub mod fling;
pub mod gate;
pub mod intent;
pub mod mode;
pub mod onset;
pub mod ray;

pub use controller::{
    Event, FlingEnd, FrameIn, Hit, IgnoreReason, Out, Phase, RayController, ReleaseReason,
    Settings, TargetId, lookback_ms_for, rank_hits,
};
pub use fling::{Fling, FlingSettings, ReleaseTracker, ReleaseVelocity};
pub use gate::{GateFeatures, GateSettings, GateWhy, IntentGate};
pub use intent::{Gesture, IntentSettings, PinchIntent, Tap};
pub use mode::RayMode;
pub use onset::{OnsetSettings, PinchOnset};
pub use ray::{AimAnchor, HandGeom, HeadPose, Ray, RaySmoother, ray_for, shoulder};
