//! Pure pose evaluation: features, gates and explainable evidence. No time, no latches.

use crate::hand::{
    Availability, Finger, HandSample, JointId, MissingReason, NativeMetric, ObservationId,
    SampleTime, TrackKey, UnitVector, UpSource,
};
use crate::profile::{ParameterId, PoseId, Profile, Unit};

/// Observable features. Geometric and native features are distinct and never substituted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Feature {
    /// Distance between thumb tip and index tip centres (metres).
    IndexThumbGap,
    /// dot(palm normal, gravity up): +1 palm faces up, −1 palm faces down (ratio).
    PalmUpAlignment,
    /// Mean distance from palm joint to the four fingertips (metres): larger = more open.
    FingertipSpread,
    /// Source-published pinch strength (ratio), if the source publishes one.
    NativePinch,
}
impl Feature {
    pub fn unit(self) -> Unit {
        match self {
            Feature::IndexThumbGap | Feature::FingertipSpread => Unit::Metres,
            Feature::PalmUpAlignment | Feature::NativePinch => Unit::Ratio,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Feature::IndexThumbGap => "thumb-index gap",
            Feature::PalmUpAlignment => "palm-up alignment",
            Feature::FingertipSpread => "fingertip spread",
            Feature::NativePinch => "native pinch strength",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Passes when the observed value is at most the threshold (e.g. a small gap).
    AtMost,
    /// Passes when the observed value is at least the threshold.
    AtLeast,
}

/// Where a feature value came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetricOrigin {
    Geometry {
        algorithm: &'static str,
    },
    Native {
        metric: NativeMetric,
        semantics: String,
    },
    /// Geometry combined with a context vector whose provenance is recorded.
    GeometryWithContext {
        algorithm: &'static str,
        up: UpSource,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct FeatureValue {
    pub value: Availability<f32>,
    pub origin: MetricOrigin,
}

/// One condition of one pose, evaluated on one sample.
#[derive(Clone, Debug, PartialEq)]
pub struct GateEvidence {
    pub feature: Feature,
    pub direction: Direction,
    pub observed: FeatureValue,
    pub enter: f32,
    pub exit: f32,
    pub enter_parameter: ParameterId,
    pub exit_parameter: ParameterId,
    /// Signed distance (feature units) past the enter threshold; positive = passing.
    pub margin_to_enter: Availability<f32>,
    /// Signed distance past the (looser) exit threshold; positive = still holding.
    pub margin_to_exit: Availability<f32>,
    pub passes_enter: Availability<bool>,
    pub passes_exit: Availability<bool>,
}

/// Evidence for one named pose. Poses are not exclusive: several can pass at once.
#[derive(Clone, Debug, PartialEq)]
pub struct PoseEvidence {
    pub pose: PoseId,
    pub name: String,
    /// Heuristic degree of fit in 0..1 (1 at/inside every enter threshold, 0 at/outside any
    /// exit threshold). NOT a probability and not calibrated.
    pub membership: Availability<f32>,
    /// Every gate passes its enter threshold.
    pub enter_satisfied: Availability<bool>,
    /// Every gate passes its exit threshold (looser; keeps an active latch).
    pub exit_satisfied: Availability<bool>,
    /// Separate from membership; Unknown when the source publishes no quality.
    pub tracking_quality: Availability<f32>,
    pub gates: Vec<GateEvidence>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PoseFrame {
    pub track: TrackKey,
    pub observation: ObservationId,
    pub at: SampleTime,
    pub evidence: Vec<PoseEvidence>,
}

/// The pure evaluator. Owns no state beyond the profile definitions.
#[derive(Clone, Debug)]
pub struct PoseModel {
    profile: Profile,
}

const TIP_GAP_ALGO: &str = "thumb-index-tip-centre-distance-v1";
const PALM_UP_ALGO: &str = "palm-normal(-Y)-dot-up-v1";
const SPREAD_ALGO: &str = "mean-palm-to-4-fingertips-v1";

impl PoseModel {
    pub fn new(profile: &Profile) -> Self {
        PoseModel {
            profile: profile.clone(),
        }
    }
    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    pub fn feature(sample: &HandSample, feature: Feature) -> FeatureValue {
        match feature {
            Feature::IndexThumbGap => FeatureValue {
                value: match (
                    sample.joint(JointId::Tip(Finger::Thumb)),
                    sample.joint(JointId::Tip(Finger::Index)),
                ) {
                    (Availability::Known(t), Availability::Known(i)) => {
                        Availability::Known(t.position.distance(&i.position))
                    }
                    (Availability::Unknown(r), _) | (_, Availability::Unknown(r)) => {
                        Availability::Unknown(r)
                    }
                },
                origin: MetricOrigin::Geometry {
                    algorithm: TIP_GAP_ALGO,
                },
            },
            Feature::PalmUpAlignment => {
                let (value, up_src) = match (sample.joint(JointId::Palm), sample.up()) {
                    (Availability::Known(p), Availability::Known((up, src))) => {
                        let n = p.orientation.rotate([0.0, -1.0, 0.0]);
                        match UnitVector::new(n) {
                            Ok(n) => (Availability::Known(n.dot(&up)), src),
                            Err(_) => (Availability::Unknown(MissingReason::InvalidGeometry), src),
                        }
                    }
                    (Availability::Unknown(r), Availability::Known((_, src))) => {
                        (Availability::Unknown(r), src)
                    }
                    (_, Availability::Unknown(r)) => {
                        (Availability::Unknown(r), UpSource::AssumedSpaceConvention)
                    }
                };
                FeatureValue {
                    value,
                    origin: MetricOrigin::GeometryWithContext {
                        algorithm: PALM_UP_ALGO,
                        up: up_src,
                    },
                }
            }
            Feature::FingertipSpread => {
                let palm = sample.joint(JointId::Palm);
                let tips = [Finger::Index, Finger::Middle, Finger::Ring, Finger::Little]
                    .map(|f| sample.joint(JointId::Tip(f)));
                let value = match palm {
                    Availability::Unknown(r) => Availability::Unknown(r),
                    Availability::Known(p) => {
                        let mut sum = 0.0;
                        let mut missing = None;
                        for t in tips {
                            match t {
                                Availability::Known(t) => sum += p.position.distance(&t.position),
                                Availability::Unknown(r) => missing = Some(r),
                            }
                        }
                        match missing {
                            Some(r) => Availability::Unknown(r),
                            None => Availability::Known(sum / 4.0),
                        }
                    }
                };
                FeatureValue {
                    value,
                    origin: MetricOrigin::Geometry {
                        algorithm: SPREAD_ALGO,
                    },
                }
            }
            Feature::NativePinch => FeatureValue {
                value: sample.native(NativeMetric::PinchStrength),
                origin: MetricOrigin::Native {
                    metric: NativeMetric::PinchStrength,
                    semantics: sample.provenance().source.metric_semantics.clone(),
                },
            },
        }
    }

    /// Pure: same sample + same profile → same evidence. No latch, clock or fallback.
    pub fn evaluate(&self, sample: &HandSample) -> PoseFrame {
        let quality = sample.native(NativeMetric::TrackingQuality);
        let evidence = self
            .profile
            .poses()
            .iter()
            .map(|(id, spec)| {
                let gates: Vec<GateEvidence> = spec
                    .conditions
                    .iter()
                    .map(|c| {
                        let observed = Self::feature(sample, c.feature);
                        let (m_enter, m_exit) = match observed.value {
                            Availability::Known(v) => {
                                let (a, b) = match c.direction {
                                    Direction::AtMost => (c.enter - v, c.exit - v),
                                    Direction::AtLeast => (v - c.enter, v - c.exit),
                                };
                                (Availability::Known(a), Availability::Known(b))
                            }
                            Availability::Unknown(r) => {
                                (Availability::Unknown(r), Availability::Unknown(r))
                            }
                        };
                        let pass = |m: Availability<f32>| match m {
                            Availability::Known(m) => Availability::Known(m >= 0.0),
                            Availability::Unknown(r) => Availability::Unknown(r),
                        };
                        GateEvidence {
                            feature: c.feature,
                            direction: c.direction,
                            enter: c.enter,
                            exit: c.exit,
                            enter_parameter: c.enter_parameter.clone(),
                            exit_parameter: c.exit_parameter.clone(),
                            margin_to_enter: m_enter,
                            margin_to_exit: m_exit,
                            passes_enter: pass(m_enter),
                            passes_exit: pass(m_exit),
                            observed,
                        }
                    })
                    .collect();
                let all = |f: &dyn Fn(&GateEvidence) -> Availability<bool>| -> Availability<bool> {
                    let mut out = Availability::Known(true);
                    for g in &gates {
                        match f(g) {
                            Availability::Known(false) => return Availability::Known(false),
                            Availability::Unknown(r) => out = Availability::Unknown(r),
                            Availability::Known(true) => {}
                        }
                    }
                    out
                };
                let enter_satisfied = all(&|g| g.passes_enter);
                let exit_satisfied = all(&|g| g.passes_exit);
                let membership = {
                    let mut m = Availability::Known(1.0f32);
                    for g in &gates {
                        match (g.observed.value, m) {
                            (Availability::Unknown(r), _) => {
                                m = Availability::Unknown(r);
                                break;
                            }
                            (Availability::Known(v), Availability::Known(cur)) => {
                                let span = (g.exit - g.enter).abs().max(1e-6);
                                let inside = match g.direction {
                                    Direction::AtMost => (g.exit - v) / span,
                                    Direction::AtLeast => (v - g.exit) / span,
                                };
                                m = Availability::Known(cur.min(inside.clamp(0.0, 1.0)));
                            }
                            _ => {}
                        }
                    }
                    m
                };
                PoseEvidence {
                    pose: *id,
                    name: spec.name.clone(),
                    membership,
                    enter_satisfied,
                    exit_satisfied,
                    tracking_quality: quality,
                    gates,
                }
            })
            .collect();
        PoseFrame {
            track: sample.track(),
            observation: sample.observation(),
            at: sample.at(),
            evidence,
        }
    }
}
