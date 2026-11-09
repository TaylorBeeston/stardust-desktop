//! Private on-disk codec: JSON DTOs for kernel types. The kernel has no serde; this is the
//! only place that knows the persisted shape. Missingness is preserved explicitly.

use hand_gestures::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackDto {
    pub stream: u64,
    pub source_epoch: u64,
    pub hand: u64,
}
impl From<TrackKey> for TrackDto {
    fn from(t: TrackKey) -> Self {
        TrackDto {
            stream: t.stream.0,
            source_epoch: t.epoch.0,
            hand: t.hand.0,
        }
    }
}
impl From<&TrackDto> for TrackKey {
    fn from(t: &TrackDto) -> Self {
        TrackKey {
            stream: StreamId(t.stream),
            epoch: SourceEpoch(t.source_epoch),
            hand: HandId(t.hand),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JointDto {
    pub joint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orientation_xyzw: Option<[f32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NativeDto {
    pub metric: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SampleDto {
    pub track: TrackDto,
    pub side: String,
    pub observation: u64,
    pub at_ns: u64,
    pub space: u64,
    pub source_family: String,
    pub adapter_version: String,
    pub metric_semantics: String,
    pub clock: String,
    pub timing_uncertainty_ns: Option<u64>,
    pub joints: Vec<JointDto>,
    pub native: Vec<NativeDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub up: Option<[f32; 3]>,
    pub up_source: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InputDto {
    Observed {
        sample: Box<SampleDto>,
    },
    Missing {
        track: TrackDto,
        at_ns: u64,
        reason: String,
    },
    Tick {
        at_ns: u64,
    },
    Discontinuity {
        at_ns: u64,
        discontinuity: String,
        value: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventDto {
    pub recognition_epoch: u64,
    pub gesture: String,
    pub definition_hash: String,
    pub profile_revision: u64,
    pub track: TrackDtoEq,
    pub observation: Option<u64>,
    pub at_ns: u64,
    pub instance: u64,
    pub transition: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackDtoEq {
    pub stream: u64,
    pub source_epoch: u64,
    pub hand: u64,
}

pub fn joint_name(j: JointId) -> String {
    let f = |f: Finger| match f {
        Finger::Thumb => "thumb",
        Finger::Index => "index",
        Finger::Middle => "middle",
        Finger::Ring => "ring",
        Finger::Little => "little",
    };
    match j {
        JointId::Palm => "palm".into(),
        JointId::Wrist => "wrist".into(),
        JointId::Elbow => "elbow".into(),
        JointId::Metacarpal(x) => format!("{}.metacarpal", f(x)),
        JointId::Proximal(x) => format!("{}.proximal", f(x)),
        JointId::Intermediate(x) => format!("{}.intermediate", f(x)),
        JointId::Distal(x) => format!("{}.distal", f(x)),
        JointId::Tip(x) => format!("{}.tip", f(x)),
    }
}
pub fn parse_joint(s: &str) -> Result<JointId, String> {
    let finger = |s: &str| -> Result<Finger, String> {
        Ok(match s {
            "thumb" => Finger::Thumb,
            "index" => Finger::Index,
            "middle" => Finger::Middle,
            "ring" => Finger::Ring,
            "little" => Finger::Little,
            o => return Err(format!("unknown finger {o}")),
        })
    };
    Ok(match s {
        "palm" => JointId::Palm,
        "wrist" => JointId::Wrist,
        "elbow" => JointId::Elbow,
        _ => {
            let (a, b) = s.split_once('.').ok_or_else(|| format!("bad joint {s}"))?;
            let f = finger(a)?;
            match b {
                "metacarpal" => JointId::Metacarpal(f),
                "proximal" => JointId::Proximal(f),
                "intermediate" => JointId::Intermediate(f),
                "distal" => JointId::Distal(f),
                "tip" => JointId::Tip(f),
                o => return Err(format!("bad joint part {o}")),
            }
        }
    })
}
pub fn reason_name(r: MissingReason) -> &'static str {
    match r {
        MissingReason::NotPublished => "not_published",
        MissingReason::Occluded => "occluded",
        MissingReason::NotTracked => "not_tracked",
        MissingReason::InvalidGeometry => "invalid_geometry",
        MissingReason::NoContext => "no_context",
        MissingReason::UnknownClock => "unknown_clock",
    }
}
pub fn parse_reason(s: &str) -> Result<MissingReason, String> {
    Ok(match s {
        "not_published" => MissingReason::NotPublished,
        "occluded" => MissingReason::Occluded,
        "not_tracked" => MissingReason::NotTracked,
        "invalid_geometry" => MissingReason::InvalidGeometry,
        "no_context" => MissingReason::NoContext,
        "unknown_clock" => MissingReason::UnknownClock,
        o => return Err(format!("unknown reason {o}")),
    })
}
fn metric_name(m: NativeMetric) -> &'static str {
    match m {
        NativeMetric::PinchStrength => "pinch_strength",
        NativeMetric::GrabStrength => "grab_strength",
        NativeMetric::TrackingQuality => "tracking_quality",
    }
}
fn parse_metric(s: &str) -> Result<NativeMetric, String> {
    Ok(match s {
        "pinch_strength" => NativeMetric::PinchStrength,
        "grab_strength" => NativeMetric::GrabStrength,
        "tracking_quality" => NativeMetric::TrackingQuality,
        o => return Err(format!("unknown metric {o}")),
    })
}

pub fn sample_to_dto(s: &HandSample) -> SampleDto {
    let p = s.provenance();
    let (up, up_source) = match s.up() {
        Availability::Known((v, src)) => (
            Some(v.0),
            match src {
                UpSource::Reported => "reported".to_string(),
                UpSource::AssumedSpaceConvention => "assumed_space_convention".to_string(),
                UpSource::StageReference => "stage_reference".to_string(),
            },
        ),
        Availability::Unknown(r) => (None, format!("missing:{}", reason_name(r))),
    };
    SampleDto {
        track: s.track().into(),
        side: match s.side() {
            Side::Left => "left",
            Side::Right => "right",
        }
        .into(),
        observation: s.observation().0,
        at_ns: s.at().0,
        space: s.space().0,
        source_family: p.source.family.clone(),
        adapter_version: p.source.adapter_version.clone(),
        metric_semantics: p.source.metric_semantics.clone(),
        clock: match p.clock {
            ClockBasis::AcquisitionMapped => "acquisition_mapped",
            ClockBasis::SourceDeclared => "source_declared",
            ClockBasis::ReceiptOnly => "receipt_only",
        }
        .into(),
        timing_uncertainty_ns: p.timing_uncertainty_ns.known(),
        joints: s
            .joints()
            .map(|(id, j)| match j {
                Availability::Known(j) => JointDto {
                    joint: joint_name(id),
                    position: Some(j.position.0),
                    orientation_xyzw: Some(j.orientation.0),
                    radius: Some(j.radius),
                    missing: None,
                },
                Availability::Unknown(r) => JointDto {
                    joint: joint_name(id),
                    position: None,
                    orientation_xyzw: None,
                    radius: None,
                    missing: Some(reason_name(r).into()),
                },
            })
            .collect(),
        native: s
            .natives()
            .map(|(m, v)| match v {
                Availability::Known(v) => NativeDto {
                    metric: metric_name(m).into(),
                    value: Some(v),
                    missing: None,
                },
                Availability::Unknown(r) => NativeDto {
                    metric: metric_name(m).into(),
                    value: None,
                    missing: Some(reason_name(r).into()),
                },
            })
            .collect(),
        up,
        up_source,
    }
}

pub fn dto_to_sample(d: &SampleDto) -> Result<HandSample, String> {
    let prov = Provenance {
        source: SourceDescriptor {
            family: d.source_family.clone(),
            adapter_version: d.adapter_version.clone(),
            metric_semantics: d.metric_semantics.clone(),
        },
        clock: match d.clock.as_str() {
            "acquisition_mapped" => ClockBasis::AcquisitionMapped,
            "source_declared" => ClockBasis::SourceDeclared,
            "receipt_only" => ClockBasis::ReceiptOnly,
            o => return Err(format!("unknown clock {o}")),
        },
        timing_uncertainty_ns: match d.timing_uncertainty_ns {
            Some(v) => Availability::Known(v),
            None => Availability::Unknown(MissingReason::UnknownClock),
        },
    };
    let side = match d.side.as_str() {
        "left" => Side::Left,
        "right" => Side::Right,
        o => return Err(format!("bad side {o}")),
    };
    let mut b = HandSample::builder(
        (&d.track).into(),
        side,
        ObservationId(d.observation),
        SampleTime(d.at_ns),
        SpaceEpoch(d.space),
        prov,
    );
    for j in &d.joints {
        let id = parse_joint(&j.joint)?;
        let v = match (&j.missing, j.position, j.orientation_xyzw, j.radius) {
            (None, Some(p), Some(o), Some(r)) => Availability::Known(Joint {
                position: Point3::new(p).map_err(|e| e.to_string())?,
                orientation: Rotation::new(o).map_err(|e| e.to_string())?,
                radius: r,
            }),
            (Some(m), _, _, _) => Availability::Unknown(parse_reason(m)?),
            _ => return Err(format!("joint {} incomplete", j.joint)),
        };
        b = b.joint(id, v);
    }
    for n in &d.native {
        let m = parse_metric(&n.metric)?;
        let v = match (n.value, &n.missing) {
            (Some(v), None) => Availability::Known(v),
            (None, Some(r)) => Availability::Unknown(parse_reason(r)?),
            _ => return Err(format!("native {} inconsistent", n.metric)),
        };
        b = b.native(m, v);
    }
    let up = match (d.up, d.up_source.as_str()) {
        (Some(v), "reported") => Availability::Known((
            UnitVector::new(v).map_err(|e| e.to_string())?,
            UpSource::Reported,
        )),
        (Some(v), "assumed_space_convention") => Availability::Known((
            UnitVector::new(v).map_err(|e| e.to_string())?,
            UpSource::AssumedSpaceConvention,
        )),
        (Some(v), "stage_reference") => Availability::Known((
            UnitVector::new(v).map_err(|e| e.to_string())?,
            UpSource::StageReference,
        )),
        (None, s) if s.starts_with("missing:") => Availability::Unknown(parse_reason(&s[8..])?),
        _ => return Err("bad up".into()),
    };
    b.up(up).build().map_err(|e| e.to_string())
}

pub fn input_to_dto(i: &EngineInput) -> InputDto {
    match i {
        EngineInput::Observed(s) => InputDto::Observed {
            sample: Box::new(sample_to_dto(s)),
        },
        EngineInput::Missing { track, at, reason } => InputDto::Missing {
            track: (*track).into(),
            at_ns: at.0,
            reason: reason_name(*reason).into(),
        },
        EngineInput::Tick(at) => InputDto::Tick { at_ns: at.0 },
        EngineInput::Discontinuity { at, kind } => {
            let (n, v) = match kind {
                Discontinuity::Recenter { new_space } => ("recenter", new_space.0),
                Discontinuity::SourceReplaced { stream } => ("source_replaced", stream.0),
                Discontinuity::ExplicitReset => ("explicit_reset", 0),
            };
            InputDto::Discontinuity {
                at_ns: at.0,
                discontinuity: n.into(),
                value: v,
            }
        }
    }
}

pub fn dto_to_input(d: &InputDto) -> Result<EngineInput, String> {
    Ok(match d {
        InputDto::Observed { sample } => EngineInput::Observed(dto_to_sample(sample)?),
        InputDto::Missing {
            track,
            at_ns,
            reason,
        } => EngineInput::Missing {
            track: track.into(),
            at: SampleTime(*at_ns),
            reason: parse_reason(reason)?,
        },
        InputDto::Tick { at_ns } => EngineInput::Tick(SampleTime(*at_ns)),
        InputDto::Discontinuity {
            at_ns,
            discontinuity,
            value,
        } => EngineInput::Discontinuity {
            at: SampleTime(*at_ns),
            kind: match discontinuity.as_str() {
                "recenter" => Discontinuity::Recenter {
                    new_space: SpaceEpoch(*value),
                },
                "source_replaced" => Discontinuity::SourceReplaced {
                    stream: StreamId(*value),
                },
                "explicit_reset" => Discontinuity::ExplicitReset,
                o => return Err(format!("bad discontinuity {o}")),
            },
        },
    })
}

pub fn transition_name(t: GestureTransition) -> String {
    match t {
        GestureTransition::Started => "started".into(),
        GestureTransition::Completed => "completed".into(),
        GestureTransition::Ended => "ended".into(),
        GestureTransition::Cancelled(c) => format!("cancelled:{c:?}").to_lowercase(),
    }
}

pub fn event_to_dto(e: &GestureEvent) -> EventDto {
    EventDto {
        recognition_epoch: e.recognition_epoch.0,
        gesture: e.gesture_name.clone(),
        definition_hash: e.definition_hash.clone(),
        profile_revision: e.profile_revision,
        track: TrackDtoEq {
            stream: e.track.stream.0,
            source_epoch: e.track.epoch.0,
            hand: e.track.hand.0,
        },
        observation: e.observation.map(|o| o.0),
        at_ns: e.at.0,
        instance: e.instance,
        transition: transition_name(e.transition),
    }
}
