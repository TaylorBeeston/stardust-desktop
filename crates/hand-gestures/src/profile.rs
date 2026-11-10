//! Validated, immutable profiles. One parameter catalogue generates the pose/gesture specs,
//! the editor metadata (labels, units, ranges, dial scaling) and the explanation links, so
//! nothing is hand-synced. Persistence is the caller's job: a profile is reproduced from
//! `(definition schema, parameter values)` via [`Profile::from_values`].

use crate::hand::Error;
use crate::pose::{Direction, Feature};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PoseId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GestureId(pub u32);

/// Stable, human-readable parameter id (persisted; never renumbered).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ParameterId(pub String);
impl ParameterId {
    pub fn new(s: &str) -> Self {
        ParameterId(s.to_string())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl fmt::Display for ParameterId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit {
    Metres,
    Ratio,
    Millis,
    MetresPerSecond,
    Degrees,
}
impl Unit {
    /// Display scale and suffix (metres shown in millimetres).
    pub fn display(self, v: f64) -> String {
        match self {
            Unit::Metres => format!("{:.1} mm", v * 1000.0),
            Unit::Ratio => format!("{v:.2}"),
            Unit::Millis => format!("{v:.0} ms"),
            Unit::MetresPerSecond => format!("{v:.2} m/s"),
            Unit::Degrees => format!("{v:.0}°"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConditionSpec {
    pub feature: Feature,
    pub direction: Direction,
    /// Threshold to become active (feature units).
    pub enter: f32,
    /// Looser threshold to stay active (hysteresis).
    pub exit: f32,
    pub enter_parameter: ParameterId,
    pub exit_parameter: ParameterId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PoseSpec {
    pub name: String,
    pub conditions: Vec<ConditionSpec>,
}

/// Closed, typed recipe set (no DSL). Add variants only when a real gesture needs one.
#[derive(Clone, Debug, PartialEq)]
pub enum RecipeSpec {
    /// Started when the pose latches; Completed once held `min_duration_ms` on fresh data;
    /// Ended on valid release after completion; released earlier = Cancelled(PoseReleased).
    /// `min_duration_ms == 0` completes at entry (a press such as a pinch).
    Hold { pose: PoseId, min_duration_ms: u32 },
}

/// Neutral is recipe-specific: the named pose must be observed validly released (features
/// known, exit condition failing) for the interval. Never "every named pose inactive".
#[derive(Clone, Debug, PartialEq)]
pub struct RearmSpec {
    pub released_pose: PoseId,
    pub minimum_valid_release_ms: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GestureSpec {
    pub name: String,
    pub recipe: RecipeSpec,
    pub rearm: RearmSpec,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParameterDescriptor {
    pub id: ParameterId,
    pub label: String,
    pub unit: Unit,
    pub current: f64,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    /// Suggested change per full dial turn.
    pub per_turn: f64,
    /// Human-readable cross-parameter constraint, if any.
    pub constraint: Option<String>,
    pub related: Vec<ParameterId>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineSettings {
    /// A gap between observations of one track longer than this is tracking loss.
    pub max_gap_ms: u32,
    /// A Tick this long after a track's last observation cancels it as stale.
    pub stale_after_ms: u32,
    pub max_tracks: usize,
}

/// Immutable validated profile.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    revision: u64,
    values: BTreeMap<ParameterId, f64>,
    catalogue: Vec<ParameterDescriptor>,
    poses: Vec<(PoseId, PoseSpec)>,
    gestures: Vec<(GestureId, GestureSpec)>,
    engine: EngineSettings,
    definition_hash: String,
}

/// Editable copy; nothing changes until [`ProfileDraft::validate`] succeeds.
#[derive(Clone, Debug)]
pub struct ProfileDraft {
    revision: u64,
    values: BTreeMap<ParameterId, f64>,
}

pub const DEFINITION_SCHEMA: &str = "starter-definitions-v1";

pub mod ids {
    pub const INDEX_PINCH: super::PoseId = super::PoseId(1);
    pub const PALM_UP: super::PoseId = super::PoseId(2);
    pub const OPEN_HAND: super::PoseId = super::PoseId(3);
    pub const INDEX_PINCH_PRESS: super::GestureId = super::GestureId(1);
    pub const PALM_UP_HOLD: super::GestureId = super::GestureId(2);

    pub const PINCH_GAP_ENTER: &str = "pose.index_pinch.gap.enter_m";
    pub const PINCH_GAP_EXIT: &str = "pose.index_pinch.gap.exit_m";
    pub const PALM_UP_ENTER: &str = "pose.palm_up.alignment.enter";
    pub const PALM_UP_EXIT: &str = "pose.palm_up.alignment.exit";
    pub const OPEN_SPREAD_ENTER: &str = "pose.open_hand.spread.enter_m";
    pub const OPEN_SPREAD_EXIT: &str = "pose.open_hand.spread.exit_m";
    pub const PALM_UP_HOLD_MS: &str = "gesture.palm_up_hold.hold_ms";
    pub const PALM_UP_REARM_MS: &str = "gesture.palm_up_hold.rearm_ms";
    pub const PINCH_REARM_MS: &str = "gesture.index_pinch.rearm_ms";
    pub const MAX_GAP_MS: &str = "engine.max_gap_ms";
    pub const STALE_AFTER_MS: &str = "engine.stale_after_ms";

    // Motion primitives (`crate::motion`). Stored and hashed only when not at their default.
    pub const DRAG_START_M: &str = "motion.drag.start_m";
    pub const FLICK_MIN_SPEED: &str = "motion.flick.min_speed_mps";
    pub const FLICK_WINDOW_MS: &str = "motion.flick.window_ms";
    pub const FLICK_COOLDOWN_MS: &str = "motion.flick.cooldown_ms";
    pub const ROLL_START_DEG: &str = "motion.roll.start_deg";
    pub const GRAB_CURL_M: &str = "motion.grab.curl_m";
    pub const GRAB_HELD_CURL_M: &str = "motion.grab.held_curl_m";
    pub const SWIPE_MIN_DISTANCE_M: &str = "motion.swipe.min_distance_m";
    pub const SWIPE_MIN_SPEED: &str = "motion.swipe.min_speed_mps";
    pub const SWIPE_MAX_DURATION_MS: &str = "motion.swipe.max_duration_ms";
    pub const SWIPE_COOLDOWN_MS: &str = "motion.swipe.cooldown_ms";
    pub const CIRCLE_START_DEG: &str = "motion.circle.start_deg";
    pub const CIRCLE_START_WINDOW_MS: &str = "motion.circle.start_window_ms";
    pub const CIRCLE_MIN_RADIUS_M: &str = "motion.circle.min_radius_m";
    pub const CIRCLE_MAX_RADIUS_M: &str = "motion.circle.max_radius_m";
    pub const POINT_LEAD_M: &str = "motion.point.lead_m";
}

struct Def {
    id: &'static str,
    label: &'static str,
    unit: Unit,
    default: f64,
    min: f64,
    max: f64,
    per_turn: f64,
    constraint: Option<&'static str>,
    related: &'static [&'static str],
}

/// Starter values are provisional presets, not learned or validated truth.
const DEFS: &[Def] = &[
    Def {
        id: ids::PINCH_GAP_ENTER,
        label: "Pinch: enter when gap ≤",
        unit: Unit::Metres,
        default: 0.025,
        min: 0.005,
        max: 0.080,
        per_turn: 0.010,
        constraint: Some("enter + 2 mm ≤ exit"),
        related: &[ids::PINCH_GAP_EXIT],
    },
    Def {
        id: ids::PINCH_GAP_EXIT,
        label: "Pinch: release when gap ≥",
        unit: Unit::Metres,
        default: 0.035,
        min: 0.008,
        max: 0.100,
        per_turn: 0.010,
        constraint: Some("exit ≥ enter + 2 mm"),
        related: &[ids::PINCH_GAP_ENTER],
    },
    Def {
        id: ids::PALM_UP_ENTER,
        label: "Palm up: enter when alignment ≥",
        unit: Unit::Ratio,
        default: 0.80,
        min: 0.0,
        max: 1.0,
        per_turn: 0.20,
        constraint: Some("enter ≥ exit + 0.02"),
        related: &[ids::PALM_UP_EXIT],
    },
    Def {
        id: ids::PALM_UP_EXIT,
        label: "Palm up: release when alignment <",
        unit: Unit::Ratio,
        default: 0.65,
        min: -0.2,
        max: 1.0,
        per_turn: 0.20,
        constraint: Some("exit ≤ enter − 0.02"),
        related: &[ids::PALM_UP_ENTER],
    },
    Def {
        id: ids::OPEN_SPREAD_ENTER,
        label: "Open hand: enter when spread ≥",
        unit: Unit::Metres,
        default: 0.080,
        min: 0.030,
        max: 0.150,
        per_turn: 0.020,
        constraint: Some("enter ≥ exit + 2 mm"),
        related: &[ids::OPEN_SPREAD_EXIT],
    },
    Def {
        id: ids::OPEN_SPREAD_EXIT,
        label: "Open hand: release when spread <",
        unit: Unit::Metres,
        default: 0.070,
        min: 0.020,
        max: 0.150,
        per_turn: 0.020,
        constraint: Some("exit ≤ enter − 2 mm"),
        related: &[ids::OPEN_SPREAD_ENTER],
    },
    Def {
        id: ids::PALM_UP_HOLD_MS,
        label: "Palm-up hold time",
        unit: Unit::Millis,
        default: 300.0,
        min: 50.0,
        max: 3000.0,
        per_turn: 500.0,
        constraint: None,
        related: &[],
    },
    Def {
        id: ids::PALM_UP_REARM_MS,
        label: "Palm-up rearm release",
        unit: Unit::Millis,
        default: 150.0,
        min: 0.0,
        max: 2000.0,
        per_turn: 250.0,
        constraint: None,
        related: &[],
    },
    Def {
        id: ids::PINCH_REARM_MS,
        label: "Pinch rearm release",
        unit: Unit::Millis,
        default: 80.0,
        min: 0.0,
        max: 2000.0,
        per_turn: 250.0,
        constraint: None,
        related: &[],
    },
    Def {
        id: ids::MAX_GAP_MS,
        label: "Max gap before loss",
        unit: Unit::Millis,
        default: 150.0,
        min: 20.0,
        max: 2000.0,
        per_turn: 250.0,
        constraint: None,
        related: &[],
    },
    Def {
        id: ids::STALE_AFTER_MS,
        label: "Stale after (tick)",
        unit: Unit::Millis,
        default: 200.0,
        min: 20.0,
        max: 5000.0,
        per_turn: 250.0,
        constraint: None,
        related: &[],
    },
];

const fn mdef(
    id: &'static str,
    label: &'static str,
    unit: Unit,
    default: f64,
    min: f64,
    max: f64,
    per_turn: f64,
) -> Def {
    Def {
        id,
        label,
        unit,
        default,
        min,
        max,
        per_turn,
        constraint: None,
        related: &[],
    }
}

/// Motion thresholds (`crate::motion`). Provisional starter guesses, not fitted. A value equal
/// to its default is not stored, so it never enters the definition hash: profiles written
/// before these existed keep their exact hashes.
const MOTION_DEFS: &[Def] = &[
    mdef(
        ids::DRAG_START_M,
        "Pinch drag: begins after moving",
        Unit::Metres,
        0.010,
        0.0,
        0.10,
        0.010,
    ),
    mdef(
        ids::FLICK_MIN_SPEED,
        "Pinch flick: release speed ≥",
        Unit::MetresPerSecond,
        0.70,
        0.10,
        5.0,
        0.50,
    ),
    mdef(
        ids::FLICK_WINDOW_MS,
        "Pinch flick: velocity window",
        Unit::Millis,
        80.0,
        20.0,
        300.0,
        50.0,
    ),
    mdef(
        ids::FLICK_COOLDOWN_MS,
        "Pinch flick: cooldown",
        Unit::Millis,
        250.0,
        0.0,
        2000.0,
        250.0,
    ),
    mdef(
        ids::ROLL_START_DEG,
        "Pinch roll: begins after turning",
        Unit::Degrees,
        15.0,
        1.0,
        90.0,
        10.0,
    ),
    mdef(
        ids::GRAB_CURL_M,
        "Grab: all fingertips within",
        Unit::Metres,
        0.050,
        0.020,
        0.090,
        0.010,
    ),
    // A fist closed from a held pinch keeps the index out (Taylor's loose fist: index 68–82,
    // middle/ring/little 41–65 mm; his pinch: middle/ring/little 115–128 mm).
    mdef(
        ids::GRAB_HELD_CURL_M,
        "Grab while pinched: middle, ring, little within",
        Unit::Metres,
        0.068,
        0.030,
        0.100,
        0.010,
    ),
    mdef(
        ids::SWIPE_MIN_DISTANCE_M,
        "Swipe (experiment): distance ≥",
        Unit::Metres,
        0.15,
        0.03,
        0.60,
        0.05,
    ),
    mdef(
        ids::SWIPE_MIN_SPEED,
        "Swipe (experiment): speed ≥",
        Unit::MetresPerSecond,
        0.80,
        0.10,
        5.0,
        0.50,
    ),
    mdef(
        ids::SWIPE_MAX_DURATION_MS,
        "Swipe (experiment): within",
        Unit::Millis,
        450.0,
        100.0,
        2000.0,
        250.0,
    ),
    mdef(
        ids::SWIPE_COOLDOWN_MS,
        "Swipe (experiment): cooldown",
        Unit::Millis,
        400.0,
        0.0,
        3000.0,
        250.0,
    ),
    mdef(
        ids::CIRCLE_START_DEG,
        "Circle (experiment): begins after",
        Unit::Degrees,
        90.0,
        10.0,
        360.0,
        30.0,
    ),
    mdef(
        ids::CIRCLE_START_WINDOW_MS,
        "Circle (experiment): …within",
        Unit::Millis,
        1500.0,
        200.0,
        5000.0,
        500.0,
    ),
    mdef(
        ids::CIRCLE_MIN_RADIUS_M,
        "Circle (experiment): radius ≥",
        Unit::Metres,
        0.020,
        0.005,
        0.10,
        0.010,
    ),
    mdef(
        ids::CIRCLE_MAX_RADIUS_M,
        "Circle (experiment): radius ≤",
        Unit::Metres,
        0.20,
        0.05,
        0.50,
        0.05,
    ),
    mdef(
        ids::POINT_LEAD_M,
        "Point (experiment): index leads by",
        Unit::Metres,
        0.025,
        0.005,
        0.080,
        0.010,
    ),
];

fn def_of(id: &str) -> Option<(&'static Def, bool)> {
    DEFS.iter()
        .find(|d| d.id == id)
        .map(|d| (d, false))
        .or_else(|| MOTION_DEFS.iter().find(|d| d.id == id).map(|d| (d, true)))
}

fn value_or_default(values: &BTreeMap<ParameterId, f64>, id: &str) -> Option<f64> {
    values
        .get(&ParameterId::new(id))
        .copied()
        .or_else(|| def_of(id).map(|(d, _)| d.default))
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

impl Profile {
    /// Starter definitions with provisional default values. Revision 0 = never committed.
    pub fn starter() -> Profile {
        Profile::from_values(0, &BTreeMap::new()).expect("starter defaults are valid")
    }

    /// Rebuild a profile from persisted parameter values. Missing ids take their defaults;
    /// unknown ids and out-of-range/inconsistent values are rejected.
    pub fn from_values(
        revision: u64,
        values: &BTreeMap<ParameterId, f64>,
    ) -> Result<Profile, Error> {
        let mut draft = ProfileDraft {
            revision,
            values: Self::defaults(),
        };
        for (k, v) in values {
            draft.set(k, *v)?;
        }
        draft.validate()
    }

    fn defaults() -> BTreeMap<ParameterId, f64> {
        DEFS.iter()
            .map(|d| (ParameterId::new(d.id), d.default))
            .collect()
    }

    pub fn edit(&self) -> ProfileDraft {
        ProfileDraft {
            revision: self.revision,
            values: self.values.clone(),
        }
    }
    /// Store-assigned committed revision (0 = starter/uncommitted).
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// Content identity of definitions + values + algorithm versions (FNV-1a 64; identity,
    /// not a security hash). Independent of `revision`.
    pub fn definition_hash(&self) -> &str {
        &self.definition_hash
    }
    pub fn values(&self) -> &BTreeMap<ParameterId, f64> {
        &self.values
    }
    /// A parameter's value (a motion parameter not stored is at its default). Panics on an id
    /// that is not in the catalogue.
    pub fn value(&self, id: &str) -> f64 {
        value_or_default(&self.values, id).unwrap_or_else(|| panic!("unknown parameter {id}"))
    }
    /// Thresholds for [`crate::motion`], with the engine's gap and staleness limits.
    pub fn motion(&self) -> crate::motion::MotionSettings {
        let v = |id: &str| self.value(id) as f32;
        crate::motion::MotionSettings {
            drag_start_m: v(ids::DRAG_START_M),
            flick_min_speed_mps: v(ids::FLICK_MIN_SPEED),
            flick_window_ms: v(ids::FLICK_WINDOW_MS),
            flick_cooldown_ms: v(ids::FLICK_COOLDOWN_MS),
            roll_start_rad: v(ids::ROLL_START_DEG).to_radians(),
            grab_curl_m: v(ids::GRAB_CURL_M),
            grab_held_curl_m: v(ids::GRAB_HELD_CURL_M),
            swipe_min_distance_m: v(ids::SWIPE_MIN_DISTANCE_M),
            swipe_min_speed_mps: v(ids::SWIPE_MIN_SPEED),
            swipe_max_duration_ms: v(ids::SWIPE_MAX_DURATION_MS),
            swipe_cooldown_ms: v(ids::SWIPE_COOLDOWN_MS),
            circle_start_rad: v(ids::CIRCLE_START_DEG).to_radians(),
            circle_start_window_ms: v(ids::CIRCLE_START_WINDOW_MS),
            circle_min_radius_m: v(ids::CIRCLE_MIN_RADIUS_M),
            circle_max_radius_m: v(ids::CIRCLE_MAX_RADIUS_M),
            point_lead_m: v(ids::POINT_LEAD_M),
            max_gap_ms: self.engine.max_gap_ms as f32,
            stale_after_ms: self.engine.stale_after_ms as f32,
        }
    }
    pub fn parameters(&self) -> &[ParameterDescriptor] {
        &self.catalogue
    }
    pub fn parameter(&self, id: &str) -> Option<&ParameterDescriptor> {
        self.catalogue.iter().find(|p| p.id.as_str() == id)
    }
    pub fn poses(&self) -> &[(PoseId, PoseSpec)] {
        &self.poses
    }
    pub fn pose_name(&self, id: PoseId) -> &str {
        self.poses
            .iter()
            .find(|(p, _)| *p == id)
            .map(|(_, s)| s.name.as_str())
            .unwrap_or("?")
    }
    pub fn gestures(&self) -> &[(GestureId, GestureSpec)] {
        &self.gestures
    }
    pub fn gesture_name(&self, id: GestureId) -> &str {
        self.gestures
            .iter()
            .find(|(g, _)| *g == id)
            .map(|(_, s)| s.name.as_str())
            .unwrap_or("?")
    }
    pub fn engine(&self) -> EngineSettings {
        self.engine
    }
}

impl ProfileDraft {
    pub fn get(&self, id: &str) -> Option<f64> {
        value_or_default(&self.values, id)
    }
    /// Range-checked set. Cross-parameter constraints are checked in [`Self::validate`], and are
    /// reported, never silently "fixed".
    pub fn set(&mut self, id: &ParameterId, value: f64) -> Result<(), Error> {
        let (def, motion) =
            def_of(id.as_str()).ok_or_else(|| Error::UnknownParameter(id.0.clone()))?;
        if !value.is_finite() || value < def.min || value > def.max {
            return Err(Error::ParameterOutOfRange {
                id: id.0.clone(),
                value,
                min: def.min,
                max: def.max,
            });
        }
        if motion && value == def.default {
            // at its default a motion value is not stored, so it cannot change the hash
            self.values.remove(id);
        } else {
            self.values.insert(id.clone(), value);
        }
        Ok(())
    }
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    pub fn validate(self) -> Result<Profile, Error> {
        let v = |id: &str| value_or_default(&self.values, id).expect("catalogued id");
        let mut problems = Vec::new();
        if v(ids::CIRCLE_MIN_RADIUS_M) >= v(ids::CIRCLE_MAX_RADIUS_M) {
            problems.push("circle min radius must be < max radius".to_string());
        }
        if v(ids::PINCH_GAP_EXIT) < v(ids::PINCH_GAP_ENTER) + 0.002 - 1e-9 {
            problems.push(format!(
                "pinch release gap {} must be ≥ enter {} + 2 mm",
                Unit::Metres.display(v(ids::PINCH_GAP_EXIT)),
                Unit::Metres.display(v(ids::PINCH_GAP_ENTER))
            ));
        }
        if v(ids::PALM_UP_EXIT) > v(ids::PALM_UP_ENTER) - 0.02 + 1e-9 {
            problems.push(format!(
                "palm-up exit {:.2} must be ≤ enter {:.2} − 0.02",
                v(ids::PALM_UP_EXIT),
                v(ids::PALM_UP_ENTER)
            ));
        }
        if v(ids::OPEN_SPREAD_EXIT) > v(ids::OPEN_SPREAD_ENTER) - 0.002 + 1e-9 {
            problems.push("open-hand exit spread must be ≤ enter − 2 mm".to_string());
        }
        if !problems.is_empty() {
            return Err(Error::InvalidProfile(problems));
        }
        let cond = |feature, direction, enter: &str, exit: &str| ConditionSpec {
            feature,
            direction,
            enter: v(enter) as f32,
            exit: v(exit) as f32,
            enter_parameter: ParameterId::new(enter),
            exit_parameter: ParameterId::new(exit),
        };
        let poses = vec![
            (
                ids::INDEX_PINCH,
                PoseSpec {
                    name: "index_pinch".into(),
                    conditions: vec![cond(
                        Feature::IndexThumbGap,
                        Direction::AtMost,
                        ids::PINCH_GAP_ENTER,
                        ids::PINCH_GAP_EXIT,
                    )],
                },
            ),
            (
                ids::PALM_UP,
                PoseSpec {
                    name: "palm_up".into(),
                    conditions: vec![cond(
                        Feature::PalmUpAlignment,
                        Direction::AtLeast,
                        ids::PALM_UP_ENTER,
                        ids::PALM_UP_EXIT,
                    )],
                },
            ),
            (
                ids::OPEN_HAND,
                PoseSpec {
                    name: "open_hand".into(),
                    conditions: vec![cond(
                        Feature::FingertipSpread,
                        Direction::AtLeast,
                        ids::OPEN_SPREAD_ENTER,
                        ids::OPEN_SPREAD_EXIT,
                    )],
                },
            ),
        ];
        let gestures = vec![
            (
                ids::INDEX_PINCH_PRESS,
                GestureSpec {
                    name: "index_pinch".into(),
                    recipe: RecipeSpec::Hold {
                        pose: ids::INDEX_PINCH,
                        min_duration_ms: 0,
                    },
                    rearm: RearmSpec {
                        released_pose: ids::INDEX_PINCH,
                        minimum_valid_release_ms: v(ids::PINCH_REARM_MS) as u32,
                    },
                },
            ),
            (
                ids::PALM_UP_HOLD,
                GestureSpec {
                    name: "palm_up_hold".into(),
                    recipe: RecipeSpec::Hold {
                        pose: ids::PALM_UP,
                        min_duration_ms: v(ids::PALM_UP_HOLD_MS) as u32,
                    },
                    rearm: RearmSpec {
                        released_pose: ids::PALM_UP,
                        minimum_valid_release_ms: v(ids::PALM_UP_REARM_MS) as u32,
                    },
                },
            ),
        ];
        let engine = EngineSettings {
            max_gap_ms: v(ids::MAX_GAP_MS) as u32,
            stale_after_ms: v(ids::STALE_AFTER_MS) as u32,
            max_tracks: 8,
        };
        let catalogue = DEFS
            .iter()
            .chain(MOTION_DEFS)
            .map(|d| ParameterDescriptor {
                id: ParameterId::new(d.id),
                label: d.label.into(),
                unit: d.unit,
                current: v(d.id),
                default: d.default,
                min: d.min,
                max: d.max,
                per_turn: d.per_turn,
                constraint: d.constraint.map(String::from),
                related: d.related.iter().map(|r| ParameterId::new(r)).collect(),
            })
            .collect();
        let mut canon = format!(
            "{DEFINITION_SCHEMA}\n{}\n{}\n",
            crate::FEATURE_ALGORITHM_VERSION,
            crate::ENGINE_VERSION
        );
        for (k, val) in &self.values {
            canon.push_str(&format!("{}={:.9}\n", k.0, val));
        }
        Ok(Profile {
            revision: self.revision,
            definition_hash: format!("{:016x}", fnv1a64(canon.as_bytes())),
            values: self.values,
            catalogue,
            poses,
            gestures,
            engine,
        })
    }
}
