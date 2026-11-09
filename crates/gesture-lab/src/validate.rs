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
        AcceptancePolicy { min_positive_takes: 2, min_negative_takes: 1, min_negative_valid_ms: 1500.0, min_recall: 0.9, max_false_events: 0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TakeResult {
    pub take_id: String,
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
    pub positive_takes: usize,
    pub recalled: usize,
    pub missed: usize,
    pub duplicate_completions: u32,
    pub negative_takes: usize,
    pub false_events: u32,
    pub negative_valid_ms: f64,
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
    if take.source_family != current.source_family { diffs.push("source_family"); }
    if take.declared_source != current.declared_source { diffs.push("declared_source"); }
    if take.joint_schema != current.joint_schema { diffs.push("joint_schema"); }
    if take.metric_semantics != current.metric_semantics { diffs.push("metric_semantics"); }
    if take.coordinate_convention != current.coordinate_convention { diffs.push("coordinate_convention"); }
    if take.time_semantics != current.time_semantics { diffs.push("time_semantics"); }
    if take.adapter_build != current.adapter_build { diffs.push("adapter_build"); }
    if take.hardware_model != current.hardware_model || take.tracker_runtime != current.tracker_runtime || take.firmware != current.firmware { diffs.push("hardware/runtime/firmware"); }
    if diffs.iter().any(|d| ["source_family", "declared_source", "joint_schema", "metric_semantics", "coordinate_convention"].contains(d)) {
        format!("unsupported: {}", diffs.join(","))
    } else {
        format!("needs_validation: {}", diffs.join(","))
    }
}

/// `viewed`: take id → definition hash of a DIFFERENT candidate whose validation already
/// looked at that take. Such takes are no longer untouched and are excluded.
pub fn validate(
    candidate: &Profile,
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
        "scope: validates index_pinch only; palm_up_hold and open_hand parameters are NOT covered by held-out data in v1".to_string(),
    ];
    let mut compat = "exact".to_string();
    let (mut pos, mut rec, mut miss, mut dup, mut negs, mut fals, mut neg_ms) = (0, 0, 0, 0u32, 0, 0u32, 0.0);
    for e in dataset.entries(Partition::SealedValidation) {
        if e.prompt.is_assisted() || !matches!(e.prompt, PromptCondition::ValidationNoCue | PromptCondition::NaturalNoCue) {
            excluded.push((e.take_id.clone(), format!("assisted/prompted condition {:?} cannot validate", e.prompt)));
            continue;
        }
        if let Some(other) = viewed.get(&e.take_id) {
            if other != candidate.definition_hash() {
                excluded.push((e.take_id.clone(), format!("already viewed when validating candidate {other}; no longer untouched")));
                continue;
            }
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
        let events = replay::replay(&take, candidate)?;
        let completions = events.iter().filter(|e| e.gesture == "index_pinch" && e.transition == "completed").count() as u32;
        let cancellations = events.iter().filter(|e| e.gesture == "index_pinch" && e.transition.starts_with("cancelled")).count() as u32;
        let (class, expected) = match &e.intended {
            IntendedClass::Gesture { gesture, count } if gesture == "index_pinch" => ("positive", *count),
            IntendedClass::Negative { .. } => ("negative", 0),
            _ => {
                excluded.push((e.take_id.clone(), "label not about index_pinch".into()));
                continue;
            }
        };
        let ok = completions == expected;
        if class == "positive" {
            pos += 1;
            if completions >= expected { rec += 1 } else { miss += 1 }
            dup += completions.saturating_sub(expected);
        } else {
            negs += 1;
            fals += completions;
            neg_ms += take.seal.valid_observation_ms;
        }
        per_take.push(TakeResult { take_id: e.take_id.clone(), class: class.into(), expected, completions, cancellations, valid_observation_ms: take.seal.valid_observation_ms, ok });
    }
    let mut insufficient = Vec::new();
    if pos < policy.min_positive_takes { insufficient.push(format!("need ≥{} held-out pinch takes, have {pos}", policy.min_positive_takes)); }
    if negs < policy.min_negative_takes { insufficient.push(format!("need ≥{} held-out negative takes, have {negs}", policy.min_negative_takes)); }
    if neg_ms < policy.min_negative_valid_ms { insufficient.push(format!("need ≥{:.0} ms tracking-valid negative time, have {neg_ms:.0} ms", policy.min_negative_valid_ms)); }
    let recall = if pos > 0 { rec as f64 / pos as f64 } else { 0.0 };
    let verdict = if !insufficient.is_empty() {
        Verdict::InsufficientEvidence(insufficient)
    } else {
        let mut fails = Vec::new();
        if recall < policy.min_recall { fails.push(format!("recall {:.0}% < {:.0}% ({miss} missed)", recall * 100.0, policy.min_recall * 100.0)); }
        if dup > 0 { fails.push(format!("{dup} duplicate completions")); }
        if fals as u64 > policy.max_false_events { fails.push(format!("{fals} false activations in {neg_ms:.0} ms of negative time")); }
        if fails.is_empty() { Verdict::Passed } else { Verdict::Failed(fails) }
    };
    if neg_ms > 0.0 {
        let hours = neg_ms / 3.6e6;
        notes.push(format!("zero-event 95% upper bound (Poisson) ≈ {:.0}/hour over {:.1} s of negatives", 3.0 / hours, neg_ms / 1e3));
    }
    let report = ValidationReport {
        candidate_definition_hash: candidate.definition_hash().into(),
        candidate_values: candidate.values().iter().map(|(k, v)| (k.0.clone(), *v)).collect(),
        manifest_hash: dataset.manifest().hash.clone(),
        engine_version: ENGINE_VERSION.into(),
        feature_version: FEATURE_ALGORITHM_VERSION.into(),
        compatibility: compat,
        positive_takes: pos,
        recalled: rec,
        missed: miss,
        duplicate_completions: dup,
        negative_takes: negs,
        false_events: fals,
        negative_valid_ms: neg_ms,
        per_take,
        excluded,
        notes,
        verdict,
    };
    let validated = (report.verdict == Verdict::Passed).then(|| ValidatedCandidate { profile: candidate.clone(), report: report.clone() });
    Ok((report, validated))
}
