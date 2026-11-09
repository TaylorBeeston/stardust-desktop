//! Optional ghost-hand guidance (tutorial aid, never the calibration objective).
//!
//! Rules (tuning.md §3, research C1/R9/R11):
//! * Natural demonstrations come first: a *personal* ghost needs a confirmed natural take.
//! * The tracked self-hand is never moved, snapped or warped. The ghost is a separate,
//!   visibly different skeleton placed BESIDE the live hand (no occlusion), by rigid
//!   translation only.
//! * Personal ghost = the person's own recorded joints at the pose apex, unwarped.
//!   Generic ghost = a SYNTHETIC exemplar, uniformly scaled to the live hand and labelled so.
//! * Guidance fades over successive assisted takes and switches itself off.
//! * Every take records the cue condition and the ghost's provenance, so assisted and
//!   unassisted data never mix silently; held-out takes are always recorded without a cue.

use crate::dataset::{self, AnnotationOrigin, IntendedClass};
use crate::take::{self, PromptCondition};
use hand_gestures::synthetic::{self, PoseParams};
use hand_gestures::{Availability, EngineInput, Feature, Finger, JointId, PoseModel, Side};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuidanceMode {
    Off,
    Personal,
    Generic,
}

/// Where the ghost came from. Stored in every assisted take's header.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GhostSource {
    /// The person's own confirmed take, at the observation where the pose was strongest.
    Personal {
        take_id: String,
        observation: u64,
        feature: String,
        value: f64,
    },
    /// SYNTHETIC exemplar, uniformly scaled to the live hand (`scale` = 1 if no hand seen).
    Generic { exemplar: String, scale: f64 },
}
impl GhostSource {
    pub fn describe(&self) -> String {
        match self {
            GhostSource::Personal {
                take_id,
                feature,
                value,
                ..
            } => format!("personal: your {take_id} ({feature} {value:.3})"),
            GhostSource::Generic { exemplar, scale } => {
                format!("GENERIC exemplar {exemplar}, scaled x{scale:.2} to your hand")
            }
        }
    }
}

/// Cue provenance recorded in a take header.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CueRecord {
    pub mode: GuidanceMode,
    pub source: GhostSource,
    pub opacity: f32,
    pub placement: String,
}

/// A ghost: joint positions RELATIVE to its palm, in the display order of [`DRAW_ORDER`].
#[derive(Clone, Debug, PartialEq)]
pub struct Ghost {
    pub source: GhostSource,
    pub joints_rel_palm: Vec<[f32; 3]>,
}

/// wrist, palm, thumb (4), then index/middle/ring/little (5 each): 26 points.
pub const DRAW_ORDER: [JointId; 26] = {
    use Finger::*;
    use JointId::*;
    [
        Wrist,
        Palm,
        Metacarpal(Thumb),
        Proximal(Thumb),
        Distal(Thumb),
        Tip(Thumb),
        Metacarpal(Index),
        Proximal(Index),
        Intermediate(Index),
        Distal(Index),
        Tip(Index),
        Metacarpal(Middle),
        Proximal(Middle),
        Intermediate(Middle),
        Distal(Middle),
        Tip(Middle),
        Metacarpal(Ring),
        Proximal(Ring),
        Intermediate(Ring),
        Distal(Ring),
        Tip(Ring),
        Metacarpal(Little),
        Proximal(Little),
        Intermediate(Little),
        Distal(Little),
        Tip(Little),
    ]
};

/// Ghost placement: pinned with its palm on the capture stage's palm point, so it reads as
/// "put your hand here, shaped like this" and you can actually line up with it. It does not
/// follow the live hand (milestone 6; before that it floated 16 cm beside the moving hand).
pub const PLACEMENT: &str =
    "pinned at the capture stage (palm on the stage palm point), translation only, no snapping";

/// Fade schedule: opacity after each completed assisted take; 0 = guidance switches off.
pub const FADE: [f32; 4] = [1.0, 0.6, 0.3, 0.0];

#[derive(Clone, Debug, PartialEq)]
pub struct Guidance {
    pub mode: GuidanceMode,
    step: usize,
}
impl Default for Guidance {
    fn default() -> Self {
        Guidance {
            mode: GuidanceMode::Off,
            step: 0,
        }
    }
}
impl Guidance {
    pub fn opacity(&self) -> f32 {
        if self.mode == GuidanceMode::Off {
            0.0
        } else {
            FADE[self.step.min(FADE.len() - 1)]
        }
    }
    /// Off → Personal → Generic → Off; each change restarts the fade.
    pub fn cycle(&mut self) {
        self.mode = match self.mode {
            GuidanceMode::Off => GuidanceMode::Personal,
            GuidanceMode::Personal => GuidanceMode::Generic,
            GuidanceMode::Generic => GuidanceMode::Off,
        };
        self.step = 0;
    }
    pub fn off(&mut self) {
        self.mode = GuidanceMode::Off;
        self.step = 0;
    }
    /// The cue condition a FIT take recorded now carries.
    pub fn prompt(&self) -> PromptCondition {
        match (self.mode, self.step) {
            (GuidanceMode::Off, _) => PromptCondition::NaturalNoCue,
            (_, s) if s > 0 => PromptCondition::FadedGhost,
            (GuidanceMode::Personal, _) => PromptCondition::PersonalGhost,
            (GuidanceMode::Generic, _) => PromptCondition::GenericGhost,
        }
    }
    /// After an assisted take: fade one step; at zero, guidance switches itself off.
    pub fn after_assisted_take(&mut self) {
        if self.mode == GuidanceMode::Off {
            return;
        }
        self.step += 1;
        if self.opacity() <= 0.0 {
            self.off();
        }
    }
}

fn sample_rel(s: &hand_gestures::HandSample) -> Option<Vec<[f32; 3]>> {
    let Availability::Known(palm) = s.joint(JointId::Palm) else {
        return None;
    };
    DRAW_ORDER
        .iter()
        .map(|id| match s.joint(*id) {
            Availability::Known(j) => Some([
                j.position.0[0] - palm.position.0[0],
                j.position.0[1] - palm.position.0[1],
                j.position.0[2] - palm.position.0[2],
            ]),
            Availability::Unknown(_) => None,
        })
        .collect()
}

/// The pose apex of `gesture` in a take: smallest gap (pinch) or largest palm-up alignment.
fn apex(take: &take::Take, gesture: &str) -> Option<(hand_gestures::HandSample, f64)> {
    let (feature, better): (Feature, fn(f64, f64) -> bool) = match gesture {
        "palm_up_hold" => (Feature::PalmUpAlignment, |a, b| a > b),
        "open_hand" => (Feature::FingertipSpread, |a, b| a > b),
        _ => (Feature::IndexThumbGap, |a, b| a < b),
    };
    let mut best: Option<(hand_gestures::HandSample, f64)> = None;
    for i in &take.inputs {
        if let EngineInput::Observed(s) = i
            && let Availability::Known(v) = PoseModel::feature(s, feature).value
            && best.as_ref().is_none_or(|(_, b)| better(v as f64, *b))
        {
            best = Some((s.clone(), v as f64));
        }
    }
    best
}

/// Personal ghost from the newest human-confirmed, NATURAL (unassisted) take of `gesture`.
pub fn personal_ghost(data: &Path, gesture: &str) -> Result<Ghost, String> {
    for id in take::list_takes(data).into_iter().rev() {
        let Some(a) = dataset::latest_annotation(data, &id) else {
            continue;
        };
        let confirmed = matches!(a.origin, AnnotationOrigin::UserConfirmed { .. });
        let wanted =
            matches!(&a.intended, IntendedClass::Gesture { gesture: g, .. } if g == gesture);
        if !(confirmed && wanted && a.prompt == PromptCondition::NaturalNoCue) {
            continue;
        }
        let t = take::load_take(data, &id)?;
        let Some((s, v)) = apex(&t, gesture) else {
            continue;
        };
        let Some(joints) = sample_rel(&s) else {
            continue;
        };
        let feature = match gesture {
            "palm_up_hold" => "palm-up alignment",
            "open_hand" => "fingertip spread m",
            _ => "thumb-index gap m",
        };
        return Ok(Ghost {
            source: GhostSource::Personal {
                take_id: id,
                observation: s.observation().0,
                feature: feature.into(),
                value: v,
            },
            joints_rel_palm: joints,
        });
    }
    Err(format!(
        "no confirmed natural {gesture} take yet: record and confirm a natural one first"
    ))
}

/// Palm → middle fingertip distance of a sample-relative skeleton (hand-size proxy).
pub fn hand_size(rel: &[[f32; 3]]) -> f32 {
    let t = rel[15];
    (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt()
}

/// SYNTHETIC generic exemplar for `gesture`, uniformly scaled to `live_size` (palm→middle tip).
pub fn generic_ghost(gesture: &str, live_size: Option<f32>) -> Ghost {
    let (params, name) = match gesture {
        "palm_up_hold" => (
            PoseParams::PALM_UP_OPEN,
            "synthetic-skeleton-v1 PALM_UP_OPEN",
        ),
        "open_hand" => (
            PoseParams {
                pinch_gap_m: 0.075,
                palm_up: -0.2,
                spread_m: 0.098,
            },
            "synthetic-skeleton-v1 OPEN_HAND (spread 98 mm)",
        ),
        _ => (PoseParams::PINCH, "synthetic-skeleton-v1 PINCH"),
    };
    let sk = synthetic::skeleton(Side::Right, params, [0.0; 3]);
    let rel: Vec<[f32; 3]> = DRAW_ORDER
        .iter()
        .map(|id| {
            sk.iter()
                .find(|j| j.id == *id)
                .map(|j| j.position)
                .unwrap_or([0.0; 3])
        })
        .collect();
    let scale = live_size
        .map(|l| (l / hand_size(&rel)).clamp(0.7, 1.3))
        .unwrap_or(1.0);
    Ghost {
        source: GhostSource::Generic {
            exemplar: name.into(),
            scale: scale as f64,
        },
        joints_rel_palm: rel
            .iter()
            .map(|p| [p[0] * scale, p[1] * scale, p[2] * scale])
            .collect(),
    }
}

/// World positions of the ghost with its palm at `anchor`: rigid translation, nothing else.
pub fn place(ghost: &Ghost, anchor: [f32; 3]) -> Vec<[f32; 3]> {
    ghost
        .joints_rel_palm
        .iter()
        .map(|p| [anchor[0] + p[0], anchor[1] + p[1], anchor[2] + p[2]])
        .collect()
}
