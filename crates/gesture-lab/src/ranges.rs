//! Time-range labels: suggestion and segmentation.
//!
//! Suggestions come from a deliberately simple, generous feature-trace heuristic (NOT the
//! recognizer) and are stored as `ModelSuggested`: they never count until a person confirms
//! (optionally after trimming). Ranges are `[start, end)` in the take's own data time.

use crate::dataset::IntervalLabel;
use crate::take::Take;
use hand_gestures::{Availability, EngineInput, Feature, HandSample, PoseModel};

pub const SUGGESTER: &str = "feature-trace-suggester-v1 (pinch: gap<=40 mm, palm-up: alignment>=0.5, open hand: spread>=85 mm; merge<150 ms; pad 200 ms)";
const MERGE_NS: u64 = 150_000_000;
const PAD_NS: u64 = 200_000_000;
const MIN_SPAN_NS: u64 = 30_000_000;
const VALID_GAP_NS: u64 = 150_000_000;

fn candidate(gesture: &str, s: &HandSample) -> Option<bool> {
    match gesture {
        "palm_up_hold" => match PoseModel::feature(s, Feature::PalmUpAlignment).value {
            Availability::Known(v) => Some(v >= 0.5),
            Availability::Unknown(_) => None,
        },
        "open_hand" => match PoseModel::feature(s, Feature::FingertipSpread).value {
            Availability::Known(v) => Some(v >= 0.085),
            Availability::Unknown(_) => None,
        },
        _ => match PoseModel::feature(s, Feature::IndexThumbGap).value {
            Availability::Known(v) => Some(v <= 0.040),
            Availability::Unknown(_) => None,
        },
    }
}

/// Observed samples in order.
pub fn observed(take: &Take) -> Vec<&HandSample> {
    take.inputs
        .iter()
        .filter_map(|i| {
            if let EngineInput::Observed(s) = i {
                Some(s)
            } else {
                None
            }
        })
        .collect()
}

/// Suggested episodes of `gesture` (unknown samples break a span).
pub fn suggest(take: &Take, gesture: &str) -> Vec<IntervalLabel> {
    let obs = observed(take);
    let (Some(first), Some(last)) = (obs.first().map(|s| s.at().0), obs.last().map(|s| s.at().0))
    else {
        return vec![];
    };
    let mut spans: Vec<(u64, u64)> = Vec::new();
    let mut cur: Option<(u64, u64)> = None;
    for s in &obs {
        let t = s.at().0;
        match candidate(gesture, s) {
            Some(true) => cur = Some(cur.map_or((t, t), |(a, _)| (a, t))),
            _ => {
                if let Some(c) = cur.take() {
                    spans.push(c);
                }
            }
        }
    }
    if let Some(c) = cur {
        spans.push(c);
    }
    let mut merged: Vec<(u64, u64)> = Vec::new();
    for (a, b) in spans.into_iter().filter(|(a, b)| b - a >= MIN_SPAN_NS) {
        let (a, b) = (
            a.saturating_sub(PAD_NS).max(first),
            (b + PAD_NS).min(last + 1),
        );
        match merged.last_mut() {
            Some(m) if a <= m.1 + MERGE_NS => m.1 = m.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    merged
        .into_iter()
        .map(|(a, b)| IntervalLabel {
            start_ns: a,
            end_ns: b,
            gesture: gesture.into(),
        })
        .collect()
}

/// Apply a person's per-range trims (`(start_ms, end_ms)` offsets, one per range; missing =
/// no trim). Each result stays inside the take, ranges stay in order and never overlap (a
/// start is clamped to the previous end), and a trim that would empty a range is ignored.
pub fn trim(
    ranges: &[IntervalLabel],
    trims: &[(f64, f64)],
    take_span: (u64, u64),
) -> Vec<IntervalLabel> {
    let mut out: Vec<IntervalLabel> = Vec::with_capacity(ranges.len());
    for (k, r) in ranges.iter().enumerate() {
        let (ds, de) = trims.get(k).copied().unwrap_or((0.0, 0.0));
        let floor = out
            .last()
            .map_or(take_span.0, |p| p.end_ns)
            .max(take_span.0) as i64;
        let s = (r.start_ns as i64 + (ds * 1e6) as i64).max(floor) as u64;
        let e = (r.end_ns as i64 + (de * 1e6) as i64).min(take_span.1 as i64) as u64;
        let mut t = r.clone();
        if e > s {
            t.start_ns = s;
            t.end_ns = e;
        } else {
            t.start_ns = r.start_ns.max(floor as u64);
        }
        if t.end_ns > t.start_ns {
            out.push(t);
        }
    }
    out
}

/// Tracking-valid time (consecutive observations ≤150 ms apart, no loss in between) whose
/// midpoint lies outside every range in `ranges` (ms).
pub fn valid_ms_outside(take: &Take, ranges: &[&IntervalLabel]) -> f64 {
    let mut last: Option<u64> = None;
    let mut ns = 0u64;
    for i in &take.inputs {
        match i {
            EngineInput::Observed(s) => {
                let t = s.at().0;
                if let Some(p) = last {
                    let d = t.saturating_sub(p);
                    let mid = p + d / 2;
                    if d <= VALID_GAP_NS && !ranges.iter().any(|r| r.contains(mid)) {
                        ns += d;
                    }
                }
                last = Some(t);
            }
            EngineInput::Missing { .. } => last = None,
            _ => {}
        }
    }
    ns as f64 / 1e6
}

/// Samples inside each range, and contiguous runs of samples outside all ranges.
pub fn split<'a>(
    take: &'a Take,
    ranges: &[&IntervalLabel],
) -> (Vec<Vec<&'a HandSample>>, Vec<Vec<&'a HandSample>>) {
    let mut inside: Vec<Vec<&HandSample>> = vec![Vec::new(); ranges.len()];
    let mut outside: Vec<Vec<&HandSample>> = vec![Vec::new()];
    for s in observed(take) {
        match ranges.iter().position(|r| r.contains(s.at().0)) {
            Some(k) => {
                inside[k].push(s);
                if !outside.last().unwrap().is_empty() {
                    outside.push(Vec::new());
                }
            }
            None => outside.last_mut().unwrap().push(s),
        }
    }
    outside.retain(|r| !r.is_empty());
    (inside, outside)
}
