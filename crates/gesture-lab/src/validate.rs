//! Held-out validation with the exact runtime Engine over whole, untouched, no-cue takes.
//! A `ValidatedCandidate` can only be produced here, from a passing report bound to the
//! exact profile hash and manifest it was checked against.

use crate::dataset::{FrozenDataset, IntendedClass};
use crate::replay;
use crate::take::{Partition, PromptCondition, SourceFingerprint, Take};
use hand_gestures::{ENGINE_VERSION, FEATURE_ALGORITHM_VERSION, Profile};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AcceptancePolicy {
    pub min_positive_takes: usize,
    pub min_negative_takes: usize,
    pub min_negative_valid_ms: f64,
    pub min_recall: f64,
    pub max_false_events: u64,
}
impl Default for AcceptancePolicy {
    /// Provisional pilot gates. Passing them is NOT an always-on reliability claim.
    fn default() -> Self {
        AcceptancePolicy {
            min_positive_takes: 2,
            min_negative_takes: 1,
            min_negative_valid_ms: 1500.0,
            min_recall: 0.9,
            max_false_events: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TakeResult {
    pub take_id: String,
    #[serde(default)]
    pub gesture: String,
    pub class: String,
    pub expected: u32,
    pub completions: u32,
    pub cancellations: u32,
    pub valid_observation_ms: f64,
    pub ok: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "reasons", rename_all = "snake_case")]
pub enum Verdict {
    Passed,
    Failed(Vec<String>),
    InsufficientEvidence(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub candidate_definition_hash: String,
    pub candidate_values: std::collections::BTreeMap<String, f64>,
    pub manifest_hash: String,
    pub engine_version: String,
    pub feature_version: String,
    pub compatibility: String,
    #[serde(default)]
    pub required_gestures: Vec<String>,
    /// aggregate over required gestures; see `per_gesture` for each
    pub positive_takes: usize,
    pub recalled: usize,
    pub missed: usize,
    pub duplicate_completions: u32,
    pub negative_takes: usize,
    pub false_events: u32,
    pub negative_valid_ms: f64,
    #[serde(default)]
    pub per_gesture: std::collections::BTreeMap<String, GestureResult>,
    pub per_take: Vec<TakeResult>,
    pub excluded: Vec<(String, String)>,
    pub notes: Vec<String>,
    pub verdict: Verdict,
}

/// Proof-carrying: private fields, only built by [`validate`] on a pass.
#[derive(Clone, Debug)]
pub struct ValidatedCandidate {
    profile: Profile,
    report: ValidationReport,
}
impl ValidatedCandidate {
    pub fn profile(&self) -> &Profile {
        &self.profile
    }
    pub fn report(&self) -> &ValidationReport {
        &self.report
    }
}

pub fn compatibility(take: &SourceFingerprint, current: &SourceFingerprint) -> String {
    if take == current {
        return "exact".into();
    }
    let mut diffs = Vec::new();
    if take.source_family != current.source_family {
        diffs.push("source_family");
    }
    if take.declared_source != current.declared_source {
        diffs.push("declared_source");
    }
    if take.joint_schema != current.joint_schema {
        diffs.push("joint_schema");
    }
    if take.metric_semantics != current.metric_semantics {
        diffs.push("metric_semantics");
    }
    if take.coordinate_convention != current.coordinate_convention {
        diffs.push("coordinate_convention");
    }
    if take.time_semantics != current.time_semantics {
        diffs.push("time_semantics");
    }
    if take.adapter_build != current.adapter_build {
        diffs.push("adapter_build");
    }
    if take.hardware_model != current.hardware_model
        || take.tracker_runtime != current.tracker_runtime
        || take.firmware != current.firmware
    {
        diffs.push("hardware/runtime/firmware");
    }
    if diffs.iter().any(|d| {
        [
            "source_family",
            "declared_source",
            "joint_schema",
            "metric_semantics",
            "coordinate_convention",
        ]
        .contains(d)
    }) {
        format!("unsupported: {}", diffs.join(","))
    } else {
        format!("needs_validation: {}", diffs.join(","))
    }
}

/// Gestures the lab has held-out recipes for.
pub const VALIDATABLE: &[&str] = &["index_pinch", "palm_up_hold", crate::fit::OPEN_HAND];

/// Which validatable gestures a candidate changes relative to `baseline`, and which changed
/// parameters no held-out recipe covers (those block a pass rather than slipping through).
pub fn changed_gestures(candidate: &Profile, baseline: &Profile) -> (Vec<String>, Vec<String>) {
    let mut gestures = std::collections::BTreeSet::new();
    let mut blocked = Vec::new();
    // the union of both maps: a motion value reset to its default is absent from one of them
    let keys: std::collections::BTreeSet<&str> = candidate
        .values()
        .keys()
        .chain(baseline.values().keys())
        .map(|k| k.as_str())
        .collect();
    for id in keys {
        if (baseline.value(id) - candidate.value(id)).abs() < 1e-12 {
            continue;
        }
        if id.starts_with("pose.index_pinch.") || id.starts_with("gesture.index_pinch.") {
            gestures.insert("index_pinch".to_string());
        } else if id.starts_with("pose.palm_up.") || id.starts_with("gesture.palm_up_hold.") {
            gestures.insert("palm_up_hold".to_string());
        } else if id.starts_with("pose.open_hand.") {
            gestures.insert(crate::fit::OPEN_HAND.to_string());
        } else {
            blocked.push(id.to_string());
        }
    }
    (gestures.into_iter().collect(), blocked)
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct GestureResult {
    pub positive_takes: usize,
    pub recalled: usize,
    pub missed: usize,
    pub duplicate_completions: u32,
    pub negative_takes: usize,
    pub false_events: u32,
    pub negative_valid_ms: f64,
    pub reasons: Vec<String>,
    pub passed: bool,
    /// completion time minus range start, for episodes labelled with time ranges (ms)
    #[serde(default)]
    pub latency_ms: Vec<f64>,
    /// how many positives were time-range episodes rather than whole takes
    #[serde(default)]
    pub range_episodes: usize,
}

/// `required`: gestures whose parameters changed (must each pass on held-out data).
/// `blocked`: changed parameters no recipe validates. `viewed`: take id → definition hash of
/// a DIFFERENT candidate whose validation already looked at it (no longer untouched).
#[allow(clippy::too_many_arguments)]
pub fn validate(
    candidate: &Profile,
    required: &[String],
    blocked: &[String],
    dataset: &FrozenDataset,
    current_source: &SourceFingerprint,
    policy: &AcceptancePolicy,
    viewed: &std::collections::BTreeMap<String, String>,
    load: &dyn Fn(&str) -> Result<Take, String>,
) -> Result<(ValidationReport, Option<ValidatedCandidate>), String> {
    let mut per_take = Vec::new();
    let mut excluded = Vec::new();
    let mut notes = vec![
        "pilot acceptance gates only; not an always-on false-activation guarantee".to_string(),
        format!(
            "scope: validated gestures {:?} (parameters changed vs HEAD); takes intended for another gesture count as negatives for each gesture",
            required
        ),
    ];
    let mut compat = "exact".to_string();
    let mut results: std::collections::BTreeMap<String, GestureResult> = required
        .iter()
        .map(|g| (g.clone(), GestureResult::default()))
        .collect();
    for e in dataset.entries(Partition::SealedValidation) {
        if e.prompt.is_assisted()
            || !matches!(
                e.prompt,
                PromptCondition::ValidationNoCue | PromptCondition::NaturalNoCue
            )
        {
            excluded.push((
                e.take_id.clone(),
                format!("assisted/prompted condition {:?} cannot validate", e.prompt),
            ));
            continue;
        }
        if let Some(other) = viewed.get(&e.take_id)
            && other != candidate.definition_hash()
        {
            excluded.push((
                e.take_id.clone(),
                format!("already viewed when validating candidate {other}; no longer untouched"),
            ));
            continue;
        }
        if matches!(e.intended, IntendedClass::Exclude { .. }) {
            continue;
        }
        let take = load(&e.take_id)?;
        let c = compatibility(&take.header.source, current_source);
        if c.starts_with("unsupported") {
            excluded.push((e.take_id.clone(), c.clone()));
            continue;
        }
        if c != "exact" {
            compat = c;
        }
        let mut events = replay::replay(&take, candidate)?;
        if required.iter().any(|g| g == crate::fit::OPEN_HAND) {
            // a pose-level recipe: each rising edge of the open-hand latch counts as a completion
            for at_ns in replay::pose_activations(&take, candidate, hand_gestures::ids::OPEN_HAND)?
            {
                events.push(crate::codec::EventDto {
                    recognition_epoch: 0,
                    gesture: crate::fit::OPEN_HAND.into(),
                    definition_hash: candidate.definition_hash().into(),
                    profile_revision: candidate.revision(),
                    track: crate::codec::TrackDtoEq {
                        stream: 0,
                        source_epoch: 0,
                        hand: 0,
                    },
                    observation: None,
                    at_ns,
                    instance: 0,
                    transition: "completed".into(),
                });
            }
        }
        for g in required {
            let ranges: Vec<&crate::dataset::IntervalLabel> =
                e.intervals.iter().filter(|r| &r.gesture == g).collect();
            if !ranges.is_empty() {
                // episodes = confirmed ranges; completions outside every range are false activations
                let comps: Vec<u64> = events
                    .iter()
                    .filter(|ev| &ev.gesture == g && ev.transition == "completed")
                    .map(|ev| ev.at_ns)
                    .collect();
                let r = results.get_mut(g).unwrap();
                let mut ok = true;
                for range in &ranges {
                    let inside: Vec<u64> = comps
                        .iter()
                        .copied()
                        .filter(|t| range.contains(*t))
                        .collect();
                    r.positive_takes += 1;
                    r.range_episodes += 1;
                    match inside.first() {
                        Some(first) => {
                            r.recalled += 1;
                            r.latency_ms.push((first - range.start_ns) as f64 / 1e6);
                        }
                        None => {
                            r.missed += 1;
                            ok = false;
                        }
                    }
                    let d = (inside.len() as u32).saturating_sub(1);
                    r.duplicate_completions += d;
                    ok &= d == 0;
                }
                let outside = comps
                    .iter()
                    .filter(|t| !ranges.iter().any(|x| x.contains(**t)))
                    .count() as u32;
                let neg_ms = crate::ranges::valid_ms_outside(&take, &ranges);
                if neg_ms > 0.0 {
                    r.negative_takes += 1;
                }
                r.false_events += outside;
                r.negative_valid_ms += neg_ms;
                ok &= outside == 0;
                let cancellations = events
                    .iter()
                    .filter(|ev| &ev.gesture == g && ev.transition.starts_with("cancelled"))
                    .count() as u32;
                per_take.push(TakeResult {
                    take_id: e.take_id.clone(),
                    gesture: g.clone(),
                    class: format!("ranges x{}", ranges.len()),
                    expected: ranges.len() as u32,
                    completions: comps.len() as u32,
                    cancellations,
                    valid_observation_ms: take.seal.valid_observation_ms,
                    ok,
                });
                continue;
            }
            let completions = events
                .iter()
                .filter(|ev| &ev.gesture == g && ev.transition == "completed")
                .count() as u32;
            let cancellations = events
                .iter()
                .filter(|ev| &ev.gesture == g && ev.transition.starts_with("cancelled"))
                .count() as u32;
            let (class, expected) = match &e.intended {
                IntendedClass::Gesture { gesture, count } if gesture == g => ("positive", *count),
                _ => ("negative", 0),
            };
            let r = results.get_mut(g).unwrap();
            if class == "positive" {
                r.positive_takes += 1;
                if completions >= expected {
                    r.recalled += 1
                } else {
                    r.missed += 1
                }
                r.duplicate_completions += completions.saturating_sub(expected);
            } else {
                r.negative_takes += 1;
                r.false_events += completions;
                r.negative_valid_ms += take.seal.valid_observation_ms;
            }
            per_take.push(TakeResult {
                take_id: e.take_id.clone(),
                gesture: g.clone(),
                class: class.into(),
                expected,
                completions,
                cancellations,
                valid_observation_ms: take.seal.valid_observation_ms,
                ok: completions == expected,
            });
        }
    }
    let mut insufficient = Vec::new();
    let mut fails = Vec::new();
    if required.is_empty() && blocked.is_empty() {
        insufficient
            .push("no validatable parameter differs from HEAD; nothing to validate".to_string());
    }
    if !blocked.is_empty() {
        insufficient.push(format!(
            "changed parameters no held-out recipe validates: {}",
            blocked.join(", ")
        ));
    }
    for (g, r) in results.iter_mut() {
        let mut ins = Vec::new();
        if r.positive_takes < policy.min_positive_takes {
            ins.push(format!(
                "{g}: need ≥{} held-out {g} takes, have {}",
                policy.min_positive_takes, r.positive_takes
            ));
        }
        if r.negative_takes < policy.min_negative_takes {
            ins.push(format!(
                "{g}: need ≥{} held-out negative takes, have {}",
                policy.min_negative_takes, r.negative_takes
            ));
        }
        if r.negative_valid_ms < policy.min_negative_valid_ms {
            ins.push(format!(
                "{g}: need ≥{:.0} ms tracking-valid negative time, have {:.0} ms",
                policy.min_negative_valid_ms, r.negative_valid_ms
            ));
        }
        let mut f = Vec::new();
        if ins.is_empty() {
            let recall = r.recalled as f64 / r.positive_takes.max(1) as f64;
            if recall < policy.min_recall {
                f.push(format!(
                    "{g}: recall {:.0}% < {:.0}% ({} missed)",
                    recall * 100.0,
                    policy.min_recall * 100.0,
                    r.missed
                ));
            }
            if r.duplicate_completions > 0 {
                f.push(format!(
                    "{g}: {} duplicate completions",
                    r.duplicate_completions
                ));
            }
            if r.false_events as u64 > policy.max_false_events {
                f.push(format!(
                    "{g}: {} false activations in {:.0} ms of negative time",
                    r.false_events, r.negative_valid_ms
                ));
            }
        }
        r.passed = ins.is_empty() && f.is_empty();
        r.reasons = ins.iter().chain(f.iter()).cloned().collect();
        insufficient.extend(ins);
        fails.extend(f);
        if !r.latency_ms.is_empty() {
            let mut l = r.latency_ms.clone();
            l.sort_by(|a, b| a.total_cmp(b));
            let q = |p: f64| l[((l.len() - 1) as f64 * p).round() as usize];
            notes.push(format!("{g}: onset latency from range start (human-trimmed, uncertain labels) median {:.0} ms, p95 {:.0} ms over {} episodes", q(0.5), q(0.95), l.len()));
        }
        if r.negative_valid_ms > 0.0 {
            notes.push(format!(
                "{g}: zero-event 95% upper bound (Poisson) ≈ {:.0}/hour over {:.1} s of negatives",
                3.0 / (r.negative_valid_ms / 3.6e6),
                r.negative_valid_ms / 1e3
            ));
        }
    }
    let verdict = if !insufficient.is_empty() {
        Verdict::InsufficientEvidence(insufficient)
    } else if !fails.is_empty() {
        Verdict::Failed(fails)
    } else {
        Verdict::Passed
    };
    let sum = |f: &dyn Fn(&GestureResult) -> f64| results.values().map(f).sum::<f64>();
    let report = ValidationReport {
        candidate_definition_hash: candidate.definition_hash().into(),
        candidate_values: candidate
            .values()
            .iter()
            .map(|(k, v)| (k.0.clone(), *v))
            .collect(),
        manifest_hash: dataset.manifest().hash.clone(),
        engine_version: ENGINE_VERSION.into(),
        feature_version: FEATURE_ALGORITHM_VERSION.into(),
        compatibility: compat,
        required_gestures: required.to_vec(),
        positive_takes: sum(&|r| r.positive_takes as f64) as usize,
        recalled: sum(&|r| r.recalled as f64) as usize,
        missed: sum(&|r| r.missed as f64) as usize,
        duplicate_completions: sum(&|r| r.duplicate_completions as f64) as u32,
        negative_takes: sum(&|r| r.negative_takes as f64) as usize,
        false_events: sum(&|r| r.false_events as f64) as u32,
        negative_valid_ms: sum(&|r| r.negative_valid_ms),
        per_gesture: results,
        per_take,
        excluded,
        notes,
        verdict,
    };
    let validated = (report.verdict == Verdict::Passed).then(|| ValidatedCandidate {
        profile: candidate.clone(),
        report: report.clone(),
    });
    Ok((report, validated))
}
