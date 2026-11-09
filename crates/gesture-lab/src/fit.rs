//! Bounded, deterministic, explainable fitting. v1 fits ONE pair of understandable
//! parameters — the index-pinch enter/exit gap — from whole Fit-partition takes. It reports
//! "insufficient evidence", "unobservable" or "conflicting intents" instead of inventing a
//! threshold.

use crate::dataset::{FrozenDataset, IntendedClass};
use crate::take::{Partition, Take};
use hand_gestures::{Availability, Feature, HandSample, ParameterId, PoseModel, Profile, ids};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FitPolicy {
    pub min_positive_takes: usize,
    pub min_negative_takes: usize,
    /// Required clearance between the worst positive and the closest negative (metres).
    pub min_separation_m: f64,
    /// Grid size of the bounded search.
    pub budget: usize,
    /// Max change of the enter threshold from the baseline (metres).
    pub max_change_m: f64,
}
impl Default for FitPolicy {
    fn default() -> Self {
        FitPolicy {
            min_positive_takes: 2,
            min_negative_takes: 1,
            min_separation_m: 0.004,
            budget: 64,
            max_change_m: 0.015,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TakeGapSummary {
    pub take_id: String,
    pub class: String,
    pub known_samples: usize,
    pub unknown_samples: usize,
    pub min_gap_m: Option<f64>,
    /// largest gap after the minimum (did the take show a release?)
    pub max_gap_after_min_m: Option<f64>,
    /// palm-up fits: the best alignment held for the whole hold window
    #[serde(default)]
    pub sustained_palm_up: Option<f64>,
    /// open-hand fits: the widest fingertip spread reached (metres)
    #[serde(default)]
    pub peak_spread_m: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum FitOutcome {
    Candidate {
        values: BTreeMap<String, f64>,
        changed: Vec<(String, f64, f64)>,
        explanation: Vec<String>,
        per_take: Vec<TakeGapSummary>,
        manifest_hash: String,
    },
    InsufficientEvidence {
        reasons: Vec<String>,
        per_take: Vec<TakeGapSummary>,
    },
    Unobservable {
        takes: Vec<String>,
    },
    ConflictingIntents {
        positives: Vec<String>,
        negatives: Vec<String>,
        detail: String,
        per_take: Vec<TakeGapSummary>,
    },
}

pub fn gap_summary(take: &Take, class: &str) -> TakeGapSummary {
    gap_summary_of(&take.header.take_id, class, &crate::ranges::observed(take))
}

pub fn gap_summary_of(id: &str, class: &str, samples: &[&HandSample]) -> TakeGapSummary {
    let mut known = Vec::new();
    let mut unknown = 0;
    for s in samples {
        match PoseModel::feature(s, Feature::IndexThumbGap).value {
            Availability::Known(g) => known.push(g as f64),
            Availability::Unknown(_) => unknown += 1,
        }
    }
    let (min_gap, after) = match known
        .iter()
        .cloned()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(&b.1))
    {
        Some((i, m)) => (Some(m), known[i..].iter().cloned().reduce(f64::max)),
        None => (None, None),
    };
    TakeGapSummary {
        take_id: id.into(),
        class: class.into(),
        known_samples: known.len(),
        unknown_samples: unknown,
        min_gap_m: min_gap,
        max_gap_after_min_m: after,
        sustained_palm_up: None,
        peak_spread_m: None,
    }
}

/// Fit segments of one manifest entry for `gesture`: (is_positive, segment id, samples).
/// Confirmed ranges for `gesture` → one positive per range + negative runs outside them;
/// otherwise the whole take is positive (labelled `gesture`) or negative (anything else).
pub fn segments<'a>(
    e: &crate::dataset::ManifestEntry,
    take: &'a Take,
    gesture: &str,
) -> Vec<(bool, String, Vec<&'a HandSample>)> {
    let ranges: Vec<&crate::dataset::IntervalLabel> = e
        .intervals
        .iter()
        .filter(|r| r.gesture == gesture)
        .collect();
    if !ranges.is_empty() {
        let (inside, outside) = crate::ranges::split(take, &ranges);
        let mut out: Vec<(bool, String, Vec<&HandSample>)> = inside
            .into_iter()
            .enumerate()
            .map(|(k, v)| (true, format!("{}#range{}", e.take_id, k + 1), v))
            .collect();
        out.extend(
            outside
                .into_iter()
                .enumerate()
                .map(|(k, v)| (false, format!("{}#outside{}", e.take_id, k + 1), v)),
        );
        return out;
    }
    match &e.intended {
        IntendedClass::Exclude { .. } => vec![],
        IntendedClass::Gesture { gesture: g, count } if g == gesture && *count >= 1 => {
            vec![(true, e.take_id.clone(), crate::ranges::observed(take))]
        }
        _ => vec![(false, e.take_id.clone(), crate::ranges::observed(take))],
    }
}

/// The highest palm-up alignment that was held continuously for `hold_ms` (the minimum
/// within the best window). Windows must be covered by observations; unknown samples break
/// a window (unknown is not "held").
pub fn sustained_palm_up(take: &Take, hold_ms: f64) -> (Option<f64>, usize, usize) {
    sustained_palm_up_of(&crate::ranges::observed(take), hold_ms)
}

pub fn sustained_palm_up_of(samples: &[&HandSample], hold_ms: f64) -> (Option<f64>, usize, usize) {
    let mut seq: Vec<(f64, Option<f64>)> = Vec::new();
    for s in samples {
        let v = match PoseModel::feature(s, Feature::PalmUpAlignment).value {
            Availability::Known(v) => Some(v as f64),
            Availability::Unknown(_) => None,
        };
        seq.push((s.at().millis_f64(), v));
    }
    let known = seq.iter().filter(|x| x.1.is_some()).count();
    let mut best: Option<f64> = None;
    for i in 0..seq.len() {
        let start = seq[i].0;
        let mut lo = f64::MAX;
        let mut covered = false;
        for &(t, v) in &seq[i..] {
            let Some(v) = v else { break };
            lo = lo.min(v);
            if t - start >= hold_ms {
                covered = true;
                break;
            }
        }
        if covered {
            best = Some(best.map_or(lo, |b: f64| b.max(lo)));
        }
    }
    (best, known, seq.len() - known)
}

/// Fit the palm-up enter/exit alignment from whole Fit-partition takes. Positives: takes
/// labelled `palm_up_hold`; negatives: takes labelled negative OR intended for another
/// gesture (they must not complete a hold). The hold time itself is not fitted in v1.
pub fn fit_palm_up(
    dataset: &FrozenDataset,
    baseline: &Profile,
    policy: &FitPolicy,
    load: &dyn Fn(&str) -> Result<Take, String>,
) -> Result<FitOutcome, String> {
    const MIN_SEPARATION: f64 = 0.05;
    const MAX_CHANGE: f64 = 0.25;
    let hold = baseline.value(ids::PALM_UP_HOLD_MS);
    let (mut pos, mut neg, mut unobservable) = (Vec::new(), Vec::new(), Vec::new());
    let mut assisted_pos = 0usize;
    for e in dataset.entries(Partition::Fit) {
        let take = load(&e.take_id)?;
        for (is_pos, id, samples) in segments(e, &take, "palm_up_hold") {
            let (v, known, unknown) = sustained_palm_up_of(&samples, hold);
            let s = TakeGapSummary {
                take_id: id.clone(),
                class: if is_pos { "positive" } else { "negative" }.into(),
                known_samples: known,
                unknown_samples: unknown,
                min_gap_m: None,
                max_gap_after_min_m: None,
                sustained_palm_up: v,
                peak_spread_m: None,
            };
            if v.is_none() {
                // a too-short negative run cannot hold a palm-up at all: nothing to learn from it
                if is_pos {
                    unobservable.push(id)
                }
                continue;
            }
            if is_pos && e.prompt.is_assisted() {
                assisted_pos += 1;
            }
            if is_pos { pos.push(s) } else { neg.push(s) }
        }
    }
    let mut per_take: Vec<TakeGapSummary> = pos.iter().chain(neg.iter()).cloned().collect();
    per_take.sort_by(|a, b| a.take_id.cmp(&b.take_id));
    if pos.is_empty() && neg.is_empty() && !unobservable.is_empty() {
        return Ok(FitOutcome::Unobservable {
            takes: unobservable,
        });
    }
    let mut reasons = Vec::new();
    if pos.len() < policy.min_positive_takes {
        reasons.push(format!(
            "need ≥{} confirmed palm-up takes in Fit, have {}",
            policy.min_positive_takes,
            pos.len()
        ));
    }
    if neg.len() < policy.min_negative_takes {
        reasons.push(format!(
            "need ≥{} confirmed negative/other-gesture takes in Fit, have {}",
            policy.min_negative_takes,
            neg.len()
        ));
    }
    if !reasons.is_empty() {
        return Ok(FitOutcome::InsufficientEvidence { reasons, per_take });
    }
    let p_weakest = pos
        .iter()
        .filter_map(|s| s.sustained_palm_up)
        .fold(f64::MAX, f64::min);
    let n_strongest = neg
        .iter()
        .filter_map(|s| s.sustained_palm_up)
        .fold(f64::MIN, f64::max);
    if n_strongest + MIN_SEPARATION > p_weakest {
        return Ok(FitOutcome::ConflictingIntents {
            positives: pos
                .iter()
                .filter(|s| s.sustained_palm_up.unwrap() < n_strongest + MIN_SEPARATION)
                .map(|s| s.take_id.clone())
                .collect(),
            negatives: neg
                .iter()
                .filter(|s| s.sustained_palm_up.unwrap() + MIN_SEPARATION > p_weakest)
                .map(|s| s.take_id.clone())
                .collect(),
            detail: format!(
                "the weakest held palm-up reached {p_weakest:.2} for {hold:.0} ms but a negative held {n_strongest:.2} (need {MIN_SEPARATION:.2} clearance): orientation alone cannot separate these; record clearer examples or change the recipe/context"
            ),
            per_take,
        });
    }
    let enter_d = baseline.parameter(ids::PALM_UP_ENTER).unwrap().clone();
    let exit_d = baseline.parameter(ids::PALM_UP_EXIT).unwrap().clone();
    let base = enter_d.current;
    let lo = n_strongest.max(enter_d.min).max(base - MAX_CHANGE);
    let hi = p_weakest.min(enter_d.max).min(base + MAX_CHANGE);
    if lo >= hi {
        return Ok(FitOutcome::InsufficientEvidence {
            reasons: vec![format!(
                "bounded range empty: separating band [{n_strongest:.2}, {p_weakest:.2}] lies outside ±{MAX_CHANGE:.2} of baseline {base:.2}"
            )],
            per_take,
        });
    }
    let mut best = (f64::MIN, f64::MAX, lo);
    for k in 0..=policy.budget {
        let x = lo + (hi - lo) * k as f64 / policy.budget as f64;
        let clearance = (p_weakest - x).min(x - n_strongest);
        let dist = (x - base).abs();
        if clearance > best.0 + 1e-12 || ((clearance - best.0).abs() <= 1e-12 && dist < best.1) {
            best = (clearance, dist, x);
        }
    }
    let enter = (best.2 * 1000.0).round() / 1000.0;
    let width = (base - exit_d.current).max(0.02);
    let exit = (enter - width).clamp(exit_d.min, enter - 0.02);
    let mut values: BTreeMap<String, f64> = baseline
        .values()
        .iter()
        .map(|(k, v)| (k.0.clone(), *v))
        .collect();
    values.insert(ids::PALM_UP_ENTER.into(), enter);
    values.insert(ids::PALM_UP_EXIT.into(), exit);
    let typed: BTreeMap<ParameterId, f64> = values
        .iter()
        .map(|(k, v)| (ParameterId(k.clone()), *v))
        .collect();
    Profile::from_values(0, &typed).map_err(|e| e.to_string())?;
    let mut explanation = vec![
        format!(
            "{} palm-up takes ({} natural, {} ghost-assisted): weakest held alignment {p_weakest:.2} over {hold:.0} ms",
            pos.len(),
            pos.len() - assisted_pos,
            assisted_pos
        ),
        format!(
            "{} negative/other-gesture takes: strongest held alignment {n_strongest:.2}",
            neg.len()
        ),
        format!(
            "enter {enter:.2} leaves {:.2} clearance to both; exit keeps the baseline width {width:.2}; hold time not fitted (use the dial)",
            best.0
        ),
    ];
    if !unobservable.is_empty() {
        explanation.push(format!(
            "ignored (alignment never observable for the hold time): {}",
            unobservable.join(", ")
        ));
    }
    Ok(FitOutcome::Candidate {
        changed: vec![
            (ids::PALM_UP_ENTER.into(), base, enter),
            (ids::PALM_UP_EXIT.into(), exit_d.current, exit),
        ],
        values,
        explanation,
        per_take,
        manifest_hash: dataset.manifest().hash.clone(),
    })
}

/// `load` returns the raw take for a manifest entry. Only Fit-partition takes are read.
pub fn fit_pinch(
    dataset: &FrozenDataset,
    baseline: &Profile,
    policy: &FitPolicy,
    load: &dyn Fn(&str) -> Result<Take, String>,
) -> Result<FitOutcome, String> {
    let mut pos = Vec::new();
    let mut neg = Vec::new();
    let mut assisted_pos = 0usize;
    let mut unobservable = Vec::new();
    for e in dataset.entries(Partition::Fit) {
        let take = load(&e.take_id)?;
        // takes intended for another gesture (and time outside confirmed ranges) are negatives
        for (is_pos, id, samples) in segments(e, &take, "index_pinch") {
            let s = gap_summary_of(&id, if is_pos { "positive" } else { "negative" }, &samples);
            if s.min_gap_m.is_none() {
                unobservable.push(id);
                continue;
            }
            if is_pos && e.prompt.is_assisted() {
                assisted_pos += 1;
            }
            if is_pos { pos.push(s) } else { neg.push(s) }
        }
    }
    let mut per_take: Vec<TakeGapSummary> = pos.iter().chain(neg.iter()).cloned().collect();
    per_take.sort_by(|a, b| a.take_id.cmp(&b.take_id));
    if !unobservable.is_empty() && pos.is_empty() && neg.is_empty() {
        return Ok(FitOutcome::Unobservable {
            takes: unobservable,
        });
    }
    let mut reasons = Vec::new();
    if pos.len() < policy.min_positive_takes {
        reasons.push(format!(
            "need ≥{} confirmed pinch takes in Fit, have {}",
            policy.min_positive_takes,
            pos.len()
        ));
    }
    if neg.len() < policy.min_negative_takes {
        reasons.push(format!(
            "need ≥{} confirmed negative takes in Fit, have {}",
            policy.min_negative_takes,
            neg.len()
        ));
    }
    if !reasons.is_empty() {
        return Ok(FitOutcome::InsufficientEvidence { reasons, per_take });
    }
    let p_worst = pos
        .iter()
        .filter_map(|s| s.min_gap_m)
        .fold(f64::MIN, f64::max);
    let n_closest = neg
        .iter()
        .filter_map(|s| s.min_gap_m)
        .fold(f64::MAX, f64::min);
    if p_worst + policy.min_separation_m > n_closest {
        return Ok(FitOutcome::ConflictingIntents {
            positives: pos
                .iter()
                .filter(|s| s.min_gap_m.unwrap() + policy.min_separation_m > n_closest)
                .map(|s| s.take_id.clone())
                .collect(),
            negatives: neg
                .iter()
                .filter(|s| s.min_gap_m.unwrap() < p_worst + policy.min_separation_m)
                .map(|s| s.take_id.clone())
                .collect(),
            detail: format!(
                "worst pinch reached {:.1} mm but a negative reached {:.1} mm (need {:.1} mm clearance): the gap alone cannot separate these intents; record clearer examples or use a different recipe/context",
                p_worst * 1e3,
                n_closest * 1e3,
                policy.min_separation_m * 1e3
            ),
            per_take,
        });
    }
    let enter_d = baseline.parameter(ids::PINCH_GAP_ENTER).unwrap().clone();
    let exit_d = baseline.parameter(ids::PINCH_GAP_EXIT).unwrap().clone();
    let base_enter = enter_d.current;
    let lo = (p_worst)
        .max(enter_d.min)
        .max(base_enter - policy.max_change_m);
    let hi = (n_closest)
        .min(enter_d.max)
        .min(base_enter + policy.max_change_m);
    if lo >= hi {
        return Ok(FitOutcome::InsufficientEvidence {
            reasons: vec![format!(
                "bounded range empty: separating band [{:.1}, {:.1}] mm lies outside ±{:.0} mm of baseline {:.1} mm",
                p_worst * 1e3,
                n_closest * 1e3,
                policy.max_change_m * 1e3,
                base_enter * 1e3
            )],
            per_take,
        });
    }
    // Deterministic fixed-budget grid: maximise the smaller clearance; tie → closer to baseline.
    let mut best = (f64::MIN, f64::MAX, lo);
    for k in 0..=policy.budget {
        let x = lo + (hi - lo) * k as f64 / policy.budget as f64;
        let clearance = (x - p_worst).min(n_closest - x);
        let dist = (x - base_enter).abs();
        if clearance > best.0 + 1e-12 || ((clearance - best.0).abs() <= 1e-12 && dist < best.1) {
            best = (clearance, dist, x);
        }
    }
    let enter = (best.2 * 10_000.0).round() / 10_000.0; // 0.1 mm resolution
    let width = (exit_d.current - base_enter).max(0.002);
    let exit = (enter + width).clamp(enter + 0.002, exit_d.max);
    let mut explanation = vec![
        format!(
            "{} pinch takes ({} natural, {} ghost-assisted): worst (largest) minimum gap {:.1} mm",
            pos.len(),
            pos.len() - assisted_pos,
            assisted_pos,
            p_worst * 1e3
        ),
        format!(
            "{} negative takes: closest approach {:.1} mm",
            neg.len(),
            n_closest * 1e3
        ),
        format!(
            "enter {:.1} mm leaves {:.1} mm clearance to both; exit keeps the baseline hysteresis width {:.1} mm",
            enter * 1e3,
            best.0 * 1e3,
            width * 1e3
        ),
    ];
    for s in &pos {
        if s.max_gap_after_min_m.unwrap_or(0.0) < exit {
            explanation.push(format!(
                "WARNING {}: no release above exit {:.1} mm observed after the pinch",
                s.take_id,
                exit * 1e3
            ));
        }
    }
    if !unobservable.is_empty() {
        explanation.push(format!(
            "ignored (gap never observable): {}",
            unobservable.join(", ")
        ));
    }
    let mut values: BTreeMap<String, f64> = baseline
        .values()
        .iter()
        .map(|(k, v)| (k.0.clone(), *v))
        .collect();
    values.insert(ids::PINCH_GAP_ENTER.into(), enter);
    values.insert(ids::PINCH_GAP_EXIT.into(), exit);
    // validate through the kernel (ranges + cross-constraints)
    let typed: BTreeMap<ParameterId, f64> = values
        .iter()
        .map(|(k, v)| (ParameterId(k.clone()), *v))
        .collect();
    Profile::from_values(0, &typed).map_err(|e| e.to_string())?;
    Ok(FitOutcome::Candidate {
        changed: vec![
            (ids::PINCH_GAP_ENTER.into(), base_enter, enter),
            (ids::PINCH_GAP_EXIT.into(), exit_d.current, exit),
        ],
        values,
        explanation,
        per_take,
        manifest_hash: dataset.manifest().hash.clone(),
    })
}

/// The widest fingertip spread in `samples`, with known/unknown counts.
pub fn peak_spread_of(samples: &[&HandSample]) -> (Option<f64>, usize, usize) {
    let mut best: Option<f64> = None;
    let mut unknown = 0;
    for s in samples {
        match PoseModel::feature(s, Feature::FingertipSpread).value {
            Availability::Known(v) => best = Some(best.map_or(v as f64, |b| b.max(v as f64))),
            Availability::Unknown(_) => unknown += 1,
        }
    }
    (best, samples.len() - unknown, unknown)
}

/// Fit the open-hand POSE thresholds (fingertip spread enter/exit) from whole Fit-partition
/// takes, the same bounded way as the pinch recipe. Open hand is a pose without a temporal
/// gesture, so positives are takes intended `open_hand` and the evidence is the widest
/// spread reached; negatives are every other take (they must never open the hand that far).
pub fn fit_open_hand(
    dataset: &FrozenDataset,
    baseline: &Profile,
    policy: &FitPolicy,
    load: &dyn Fn(&str) -> Result<Take, String>,
) -> Result<FitOutcome, String> {
    let (mut pos, mut neg, mut unobservable) = (Vec::new(), Vec::new(), Vec::new());
    let mut assisted_pos = 0usize;
    for e in dataset.entries(Partition::Fit) {
        let take = load(&e.take_id)?;
        for (is_pos, id, samples) in segments(e, &take, OPEN_HAND) {
            let (v, known, unknown) = peak_spread_of(&samples);
            let s = TakeGapSummary {
                take_id: id.clone(),
                class: if is_pos { "positive" } else { "negative" }.into(),
                known_samples: known,
                unknown_samples: unknown,
                min_gap_m: None,
                max_gap_after_min_m: None,
                sustained_palm_up: None,
                peak_spread_m: v,
            };
            if v.is_none() {
                unobservable.push(id);
                continue;
            }
            if is_pos && e.prompt.is_assisted() {
                assisted_pos += 1;
            }
            if is_pos { pos.push(s) } else { neg.push(s) }
        }
    }
    let mut per_take: Vec<TakeGapSummary> = pos.iter().chain(neg.iter()).cloned().collect();
    per_take.sort_by(|a, b| a.take_id.cmp(&b.take_id));
    if pos.is_empty() && neg.is_empty() && !unobservable.is_empty() {
        return Ok(FitOutcome::Unobservable {
            takes: unobservable,
        });
    }
    let mut reasons = Vec::new();
    if pos.len() < policy.min_positive_takes {
        reasons.push(format!(
            "need ≥{} confirmed open-hand takes in Fit, have {}",
            policy.min_positive_takes,
            pos.len()
        ));
    }
    if neg.len() < policy.min_negative_takes {
        reasons.push(format!(
            "need ≥{} confirmed negative/other-gesture takes in Fit, have {}",
            policy.min_negative_takes,
            neg.len()
        ));
    }
    if !reasons.is_empty() {
        return Ok(FitOutcome::InsufficientEvidence { reasons, per_take });
    }
    // open = spread AT LEAST enter: the narrowest positive peak must clear the widest negative
    let p_weakest = pos
        .iter()
        .filter_map(|s| s.peak_spread_m)
        .fold(f64::MAX, f64::min);
    let n_widest = neg
        .iter()
        .filter_map(|s| s.peak_spread_m)
        .fold(f64::MIN, f64::max);
    if n_widest + policy.min_separation_m > p_weakest {
        return Ok(FitOutcome::ConflictingIntents {
            positives: pos
                .iter()
                .filter(|s| s.peak_spread_m.unwrap() < n_widest + policy.min_separation_m)
                .map(|s| s.take_id.clone())
                .collect(),
            negatives: neg
                .iter()
                .filter(|s| s.peak_spread_m.unwrap() + policy.min_separation_m > p_weakest)
                .map(|s| s.take_id.clone())
                .collect(),
            detail: format!(
                "the narrowest open hand spread {:.1} mm but a negative reached {:.1} mm (need {:.1} mm clearance): spread alone cannot separate these; record clearer examples",
                p_weakest * 1e3,
                n_widest * 1e3,
                policy.min_separation_m * 1e3
            ),
            per_take,
        });
    }
    let enter_d = baseline.parameter(ids::OPEN_SPREAD_ENTER).unwrap().clone();
    let exit_d = baseline.parameter(ids::OPEN_SPREAD_EXIT).unwrap().clone();
    let base = enter_d.current;
    let lo = n_widest.max(enter_d.min).max(base - policy.max_change_m);
    let hi = p_weakest.min(enter_d.max).min(base + policy.max_change_m);
    if lo >= hi {
        return Ok(FitOutcome::InsufficientEvidence {
            reasons: vec![format!(
                "bounded range empty: separating band [{:.1}, {:.1}] mm lies outside ±{:.1} mm of baseline {:.1} mm",
                n_widest * 1e3,
                p_weakest * 1e3,
                policy.max_change_m * 1e3,
                base * 1e3
            )],
            per_take,
        });
    }
    let mut best = (f64::MIN, f64::MAX, lo);
    for k in 0..=policy.budget {
        let x = lo + (hi - lo) * k as f64 / policy.budget as f64;
        let clearance = (p_weakest - x).min(x - n_widest);
        let dist = (x - base).abs();
        if clearance > best.0 + 1e-12 || ((clearance - best.0).abs() <= 1e-12 && dist < best.1) {
            best = (clearance, dist, x);
        }
    }
    let enter = (best.2 * 10_000.0).round() / 10_000.0;
    let width = (base - exit_d.current).max(0.002);
    let exit = (enter - width).clamp(exit_d.min, enter - 0.002);
    let mut explanation = vec![
        format!(
            "{} open-hand takes ({} natural, {} ghost-assisted): narrowest peak spread {:.1} mm",
            pos.len(),
            pos.len() - assisted_pos,
            assisted_pos,
            p_weakest * 1e3
        ),
        format!(
            "{} negative/other-gesture takes: widest spread {:.1} mm",
            neg.len(),
            n_widest * 1e3
        ),
        format!(
            "enter {:.1} mm leaves {:.1} mm clearance to both; exit keeps the baseline hysteresis width {:.1} mm",
            enter * 1e3,
            best.0 * 1e3,
            width * 1e3
        ),
        "open hand is a pose (no hold/rearm recipe): validation counts pose activations".into(),
    ];
    if !unobservable.is_empty() {
        explanation.push(format!(
            "ignored (spread never observable): {}",
            unobservable.join(", ")
        ));
    }
    let mut values: BTreeMap<String, f64> = baseline
        .values()
        .iter()
        .map(|(k, v)| (k.0.clone(), *v))
        .collect();
    values.insert(ids::OPEN_SPREAD_ENTER.into(), enter);
    values.insert(ids::OPEN_SPREAD_EXIT.into(), exit);
    let typed: BTreeMap<ParameterId, f64> = values
        .iter()
        .map(|(k, v)| (ParameterId(k.clone()), *v))
        .collect();
    Profile::from_values(0, &typed).map_err(|e| e.to_string())?;
    Ok(FitOutcome::Candidate {
        changed: vec![
            (ids::OPEN_SPREAD_ENTER.into(), base, enter),
            (ids::OPEN_SPREAD_EXIT.into(), exit_d.current, exit),
        ],
        values,
        explanation,
        per_take,
        manifest_hash: dataset.manifest().hash.clone(),
    })
}

/// Name used for open-hand takes, targets and validation (the kernel's pose name).
pub const OPEN_HAND: &str = "open_hand";
