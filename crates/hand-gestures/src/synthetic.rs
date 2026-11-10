//! SYNTHETIC hand generator. NOT human data and NOT evidence of recognition accuracy.
//!
//! A parametric skeleton (three knobs: thumb–index gap, palm roll, fingertip spread) used by
//! deterministic tests, replay fixtures and the lab's simulated-hand input client. Every
//! sample it produces carries `family = "synthetic-skeleton-v1"` in its provenance.

use crate::hand::{
    Availability, ClockBasis, Finger, HandSample, Joint, JointId, ObservationId, Point3,
    Provenance, Rotation, SampleTime, Side, SourceDescriptor, SpaceEpoch, TrackKey, UnitVector,
    UpSource,
};

pub const FAMILY: &str = "synthetic-skeleton-v1";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoseParams {
    /// Thumb-tip to index-tip centre distance, metres.
    pub pinch_gap_m: f32,
    /// −1 palm faces down, +1 palm faces up (dot of palm normal with +Y).
    pub palm_up: f32,
    /// Palm to each fingertip distance, metres (open ≈ 0.09, curled ≈ 0.05).
    pub spread_m: f32,
}
impl PoseParams {
    pub const RELAXED: PoseParams = PoseParams {
        pinch_gap_m: 0.060,
        palm_up: -0.2,
        spread_m: 0.075,
    };
    pub const PINCH: PoseParams = PoseParams {
        pinch_gap_m: 0.010,
        palm_up: -0.2,
        spread_m: 0.075,
    };
    pub const PALM_UP_OPEN: PoseParams = PoseParams {
        pinch_gap_m: 0.070,
        palm_up: 0.97,
        spread_m: 0.090,
    };
    pub fn lerp(a: PoseParams, b: PoseParams, t: f32) -> PoseParams {
        let l = |x: f32, y: f32| x + (y - x) * t;
        PoseParams {
            pinch_gap_m: l(a.pinch_gap_m, b.pinch_gap_m),
            palm_up: l(a.palm_up, b.palm_up),
            spread_m: l(a.spread_m, b.spread_m),
        }
    }
}

/// One joint of the synthetic skeleton in world (sample) space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkeletonJoint {
    pub id: JointId,
    pub position: [f32; 3],
    pub orientation_xyzw: [f32; 4],
    pub radius: f32,
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn norm(a: [f32; 3]) -> [f32; 3] {
    let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    scale(a, 1.0 / n)
}

/// Palm roll about the distal axis: identity = palm normal (−Y local) facing world −Y.
pub fn palm_rotation(palm_up: f32) -> Rotation {
    let theta = (-palm_up.clamp(-1.0, 1.0)).acos();
    Rotation([0.0, 0.0, (theta / 2.0).sin(), (theta / 2.0).cos()])
}

/// Deterministic skeleton for `p` with the palm joint at `palm_position`.
pub fn skeleton(side: Side, p: PoseParams, palm_position: [f32; 3]) -> Vec<SkeletonJoint> {
    let rot = palm_rotation(p.palm_up);
    let mirror = if side == Side::Left { -1.0 } else { 1.0 };
    // local frame: +X toward thumb side (right hand), −Y out of palm, −Z distal
    let spread = p.spread_m.max(0.03);
    let tip_dir = |x: f32| norm([x * mirror, -0.08, -1.0]);
    let index_tip = scale(tip_dir(0.28), spread);
    let others = [
        (Finger::Middle, 0.08),
        (Finger::Ring, -0.12),
        (Finger::Little, -0.32),
    ];
    let thumb_dir = norm([0.55 * mirror, -0.55, -0.62]);
    let thumb_tip = add(index_tip, scale(thumb_dir, p.pinch_gap_m));
    let world = |local: [f32; 3]| add(palm_position, rot.rotate(local));
    let o = rot.0;
    let mut out = vec![
        SkeletonJoint {
            id: JointId::Palm,
            position: palm_position,
            orientation_xyzw: o,
            radius: 0.02,
        },
        SkeletonJoint {
            id: JointId::Wrist,
            position: world([0.0, 0.0, 0.05]),
            orientation_xyzw: o,
            radius: 0.02,
        },
    ];
    let mut chain = |finger: Finger, tip: [f32; 3], radius: f32| {
        let ids = [
            JointId::Metacarpal(finger),
            JointId::Proximal(finger),
            JointId::Intermediate(finger),
            JointId::Distal(finger),
        ];
        let fr = [0.15, 0.45, 0.68, 0.86];
        let skip = if finger == Finger::Thumb {
            2
        } else {
            usize::MAX
        };
        for (i, (id, f)) in ids.iter().zip(fr).enumerate() {
            if i == skip {
                continue; // thumb has no intermediate joint in SUIS
            }
            out.push(SkeletonJoint {
                id: *id,
                position: world(scale(tip, f)),
                orientation_xyzw: o,
                radius,
            });
        }
        out.push(SkeletonJoint {
            id: JointId::Tip(finger),
            position: world(tip),
            orientation_xyzw: o,
            radius: radius * 0.8,
        });
    };
    chain(Finger::Index, index_tip, 0.0095);
    for (f, x) in others {
        chain(f, scale(tip_dir(x), spread), 0.009);
    }
    chain(Finger::Thumb, thumb_tip, 0.0105);
    out
}

pub fn provenance() -> Provenance {
    Provenance {
        source: SourceDescriptor {
            family: FAMILY.into(),
            adapter_version: env!("CARGO_PKG_VERSION").into(),
            metric_semantics: "geometry only; no native metrics".into(),
        },
        clock: ClockBasis::SourceDeclared,
        timing_uncertainty_ns: Availability::Known(0),
    }
}

/// A complete synthetic [`HandSample`] (world +Y declared up by convention).
pub fn sample(
    track: TrackKey,
    side: Side,
    obs: u64,
    at_ms: f64,
    space: SpaceEpoch,
    p: PoseParams,
) -> HandSample {
    sample_from(
        track,
        side,
        obs,
        at_ms,
        space,
        &skeleton(side, p, [0.0, 1.0, -0.4]),
    )
}

/// A synthetic [`HandSample`] from any skeleton (e.g. [`skeleton`] at another palm position,
/// then moved, twisted or with fingers curled by the caller).
pub fn sample_from(
    track: TrackKey,
    side: Side,
    obs: u64,
    at_ms: f64,
    space: SpaceEpoch,
    joints: &[SkeletonJoint],
) -> HandSample {
    let mut b = HandSample::builder(
        track,
        side,
        ObservationId(obs),
        SampleTime((at_ms * 1e6) as u64),
        space,
        provenance(),
    );
    for j in joints {
        b = b.joint(
            j.id,
            Availability::Known(Joint {
                position: Point3::new(j.position).unwrap(),
                orientation: Rotation::new(j.orientation_xyzw).unwrap(),
                radius: j.radius,
            }),
        );
    }
    b.up(Availability::Known((
        UnitVector::new([0.0, 1.0, 0.0]).unwrap(),
        UpSource::AssumedSpaceConvention,
    )))
    .build()
    .expect("synthetic sample is valid")
}
