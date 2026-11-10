//! CalibrationSession: sole owner of takes-in-progress, labels, splits, draft lifecycle,
//! fit/validation results and the lab preview engine. The UI is a command/view shell.
//!
//! The take engine (fresh per take, draft profile, NO action sink) is session-owned; its events
//! are logged next to the take for replay equality. Live preview is NOT here: the lab UI uses
//! the stardust-gestures add-on recognizer, which reads the shared ACTIVE profile from disk
//! exactly like every other consumer. Activation only writes that shared record.

use crate::dataset::IntervalLabel;
use crate::dataset::{self, AnnotationOrigin, IntendedClass};
use crate::fit::{self, FitOutcome, FitPolicy};
use crate::guidance::{self, CueRecord, Ghost, Guidance, GuidanceMode};
use crate::hash::content_hash;
use crate::ranges;
use crate::replay;
use crate::store::{CommitRequest, ProfileStore};
use crate::take::{
    self, Consent, Partition, PromptCondition, SourceFingerprint, Take, TakeHeader, TakeIntent,
    TakeWriter,
};
use crate::validate::{self, AcceptancePolicy, ValidatedCandidate, ValidationReport, Verdict};
use hand_gestures::{
    ENGINE_VERSION, Engine, EngineInput, FEATURE_ALGORITHM_VERSION, ParameterId, Profile,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeKind {
    FitPinch,
    FitNegative,
    HeldOutPinch,
    HeldOutNegative,
    FitPalmUp,
    HeldOutPalmUp,
    FitOpenHand,
    HeldOutOpenHand,
}
impl TakeKind {
    fn intent(self) -> (TakeIntent, Partition, PromptCondition) {
        let pinch = |d: &str| TakeIntent {
            gesture: "index_pinch".into(),
            expected_count: 1,
            description: d.into(),
        };
        let neg = |d: &str| TakeIntent {
            gesture: "none".into(),
            expected_count: 0,
            description: d.into(),
        };
        let palm = |d: &str| TakeIntent {
            gesture: "palm_up_hold".into(),
            expected_count: 1,
            description: d.into(),
        };
        let open = |d: &str| TakeIntent {
            gesture: fit::OPEN_HAND.into(),
            expected_count: 1,
            description: d.into(),
        };
        match self {
            TakeKind::FitPinch => (
                pinch("one natural index pinch"),
                Partition::Fit,
                PromptCondition::NaturalNoCue,
            ),
            TakeKind::FitNegative => (
                neg("rest / near-miss / ordinary movement, no pinch intended"),
                Partition::Fit,
                PromptCondition::NaturalNoCue,
            ),
            TakeKind::HeldOutPinch => (
                pinch("one natural index pinch (held-out, no cue)"),
                Partition::SealedValidation,
                PromptCondition::ValidationNoCue,
            ),
            TakeKind::HeldOutNegative => (
                neg("no gesture intended (held-out, no cue)"),
                Partition::SealedValidation,
                PromptCondition::ValidationNoCue,
            ),
            TakeKind::FitPalmUp => (
                palm("one natural palm-up hold"),
                Partition::Fit,
                PromptCondition::NaturalNoCue,
            ),
            TakeKind::HeldOutPalmUp => (
                palm("one natural palm-up hold (held-out, no cue)"),
                Partition::SealedValidation,
                PromptCondition::ValidationNoCue,
            ),
            TakeKind::FitOpenHand => (
                open("open the hand once (fingers spread), then relax"),
                Partition::Fit,
                PromptCondition::NaturalNoCue,
            ),
            TakeKind::HeldOutOpenHand => (
                open("open the hand once (held-out, no cue)"),
                Partition::SealedValidation,
                PromptCondition::ValidationNoCue,
            ),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            TakeKind::FitPinch => "fit pinch",
            TakeKind::FitNegative => "fit negative",
            TakeKind::HeldOutPinch => "held-out pinch",
            TakeKind::HeldOutNegative => "held-out negative",
            TakeKind::FitPalmUp => "fit palm-up",
            TakeKind::HeldOutPalmUp => "held-out palm-up",
            TakeKind::FitOpenHand => "fit open hand",
            TakeKind::HeldOutOpenHand => "held-out open hand",
        }
    }
}

/// How a take is labelled right now (latest annotation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelState {
    Unlabelled,
    Unconfirmed,
    Suggested,
    Confirmed,
    Excluded,
}

/// One take as the UI shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeCard {
    /// short id, e.g. `take-0003`
    pub id: String,
    /// intended gesture; `none` for negatives
    pub gesture: String,
    pub held_out: bool,
    pub label: LabelState,
    pub ranges: usize,
    /// the take's evidence for its own gesture: min thumb–index gap (m), sustained palm-up
    /// alignment, or peak fingertip spread (m)
    pub value: Option<f64>,
    pub completions: usize,
    /// full take id (`take-0003-<session>`)
    pub full_id: String,
    /// more than a quarter of the take's samples had no usable hand (a threshold-free reason
    /// a check take may be discarded for)
    pub tracking_dropout: bool,
    /// a check (held-out) take no validation has looked at yet
    pub fresh_check: bool,
    /// in the Fit partition (what fits learn from; retired checks are not)
    pub fit_take: bool,
}
impl TakeCard {
    pub fn negative(&self) -> bool {
        self.gesture == "none"
    }
    pub fn counts(&self) -> bool {
        self.label != LabelState::Excluded
    }
}

/// Suggested ranges awaiting the person's review/trim (applied by `confirm_labels`).
#[derive(Clone, Debug)]
pub struct PendingRanges {
    pub take_id: String,
    pub suggested: Vec<IntervalLabel>,
    /// per-range (start_ms, end_ms) trims
    pub trims: Vec<(f64, f64)>,
    /// the range the Range dials edit
    pub selected: usize,
    span: (u64, u64),
}
impl PendingRanges {
    pub fn trimmed(&self) -> Vec<IntervalLabel> {
        ranges::trim(&self.suggested, &self.trims, self.span)
    }
    pub fn selected_trim(&self) -> (f64, f64) {
        self.trims.get(self.selected).copied().unwrap_or((0.0, 0.0))
    }
    pub fn describe(&self) -> String {
        self.trimmed()
            .iter()
            .enumerate()
            .map(|(k, r)| {
                let txt = format!(
                    "{:.2}-{:.2}s",
                    (r.start_ns - self.span.0) as f64 / 1e9,
                    (r.end_ns - self.span.0) as f64 / 1e9
                );
                if k == self.selected {
                    format!("[{}] {txt}", k + 1)
                } else {
                    format!("{} {txt}", k + 1)
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

struct Recording {
    writer: TakeWriter,
    engine: Engine,
    kind: TakeKind,
    completions: u32,
    assisted: bool,
}

pub struct CalibrationSession {
    data: PathBuf,
    user: String,
    session_id: String,
    source: SourceFingerprint,
    store: ProfileStore,
    draft: BTreeMap<String, f64>,
    draft_problem: Option<String>,
    recording: Option<Recording>,
    take_seq: u32,
    last_fit: Option<FitOutcome>,
    last_validation: Option<(ValidationReport, Option<ValidatedCandidate>)>,
    pub messages: Vec<String>,
    guidance: Guidance,
    personal_ghost: Option<Ghost>,
    live_hand_size: Option<f32>,
    /// gesture the ghost, fit and validation focus on
    target: String,
    pending_ranges: Option<PendingRanges>,
    /// guided flow: a manual nudge pins the target's threshold until Re-fit
    pinned: bool,
    /// guided flow: the outcome of the last Save (None = not tried since the last change)
    save_outcome: Option<SaveOutcome>,
    /// guided flow: an engine on the DRAFT profile, fed the same live inputs, so "Try" shows
    /// what the thresholds being tuned would detect (rebuilt whenever the draft changes)
    draft_engine: Option<(String, Engine)>,
    draft_open_on: bool,
    /// Review rows are derived from disk; rebuilt only after take/label/split changes.
    review_cache: std::cell::RefCell<Option<(Vec<String>, Vec<TakeCard>)>>,
}

fn values_of(p: &Profile) -> BTreeMap<String, f64> {
    p.values().iter().map(|(k, v)| (k.0.clone(), *v)).collect()
}

impl CalibrationSession {
    pub fn open(
        data: &Path,
        user: &str,
        session_id: &str,
        source: SourceFingerprint,
    ) -> Result<Self, String> {
        let store = ProfileStore::open(data, user).map_err(|e| e.to_string())?;
        let (head, head_rev) = store.load_head_profile().map_err(|e| e.to_string())?;
        let draft = store.load_draft().unwrap_or_else(|| values_of(&head));
        let take_seq = take::list_takes(data).len() as u32;
        let mut s = CalibrationSession {
            data: data.into(),
            user: user.into(),
            session_id: session_id.into(),
            source,
            store,
            draft,
            draft_problem: None,
            recording: None,
            take_seq,
            last_fit: None,
            last_validation: None,
            messages: Vec::new(),
            guidance: Guidance::default(),
            personal_ghost: None,
            live_hand_size: None,
            target: "index_pinch".into(),
            pending_ranges: None,
            review_cache: std::cell::RefCell::new(None),
            pinned: false,
            save_outcome: None,
            draft_engine: None,
            draft_open_on: false,
        };
        s.revalidate_draft();
        let draft_hash = s.draft_profile().map(|p| p.definition_hash().to_string());
        let active = s.store.active().map(|a| a.revision);
        s.log("session_open", json!({"head": head_rev, "head_hash": head.definition_hash(), "active": active, "draft_hash": draft_hash, "data_dir": data, "takes": take_seq}));
        Ok(s)
    }

    fn log(&mut self, what: &str, detail: serde_json::Value) {
        tracing::info!(target: "gesture_lab", "LAB_EVENT {}", json!({"event": what, "detail": detail}));
    }
    fn say(&mut self, m: impl Into<String>) {
        let m = m.into();
        self.messages.push(m);
        if self.messages.len() > 6 {
            self.messages.remove(0);
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data
    }
    pub fn store(&self) -> &ProfileStore {
        &self.store
    }
    pub fn draft_values(&self) -> &BTreeMap<String, f64> {
        &self.draft
    }
    pub fn draft_problem(&self) -> Option<&str> {
        self.draft_problem.as_deref()
    }
    pub fn draft_profile(&self) -> Option<Profile> {
        replay::profile_of(&self.draft, 0).ok()
    }
    pub fn recording(&self) -> Option<(TakeKind, u64, u32)> {
        self.recording
            .as_ref()
            .map(|r| (r.kind, r.writer.n_observed(), r.completions))
    }
    pub fn last_fit(&self) -> Option<&FitOutcome> {
        self.last_fit.as_ref()
    }
    pub fn last_validation(&self) -> Option<&ValidationReport> {
        self.last_validation.as_ref().map(|(r, _)| r)
    }

    fn revalidate_draft(&mut self) {
        self.draft_problem = replay::profile_of(&self.draft, 0).err();
    }

    /// Feed one adapter batch to the take being recorded (if any).
    pub fn ingest(&mut self, inputs: &[EngineInput]) {
        let Some(rec) = &mut self.recording else {
            return;
        };
        for i in inputs {
            match rec.engine.push(i.clone()) {
                Ok(f) => {
                    rec.completions += f
                        .gestures
                        .iter()
                        .filter(|e| {
                            e.gesture_name == "index_pinch"
                                && e.transition == hand_gestures::GestureTransition::Completed
                        })
                        .count() as u32;
                    // exact duplicates changed nothing in the engine; don't record them
                    if !f.duplicate
                        && let Err(e) = rec.writer.push(i, &f.gestures)
                    {
                        tracing::warn!("take write failed: {e}");
                    }
                }
                Err(e) => tracing::debug!("take engine rejected input: {e}"),
            }
        }
    }

    pub fn begin_take(&mut self, kind: TakeKind) {
        if self.recording.is_some() {
            self.say("already recording; stop the current take first");
            return;
        }
        let Some(profile) = self.draft_profile() else {
            self.say("draft profile invalid; fix it before recording");
            return;
        };
        self.take_seq += 1;
        let take_id = format!("take-{:04}-{}", self.take_seq, self.session_id);
        let (intent, partition, base_prompt) = kind.intent();
        // held-out takes are ALWAYS cue-free; fit takes carry the current guidance condition
        let heldout = partition == Partition::SealedValidation;
        let (prompt, cue) = if heldout || self.guidance.mode == GuidanceMode::Off {
            (base_prompt, None)
        } else {
            match self.ghost() {
                Some(g) => (
                    self.guidance.prompt(),
                    Some(CueRecord {
                        mode: self.guidance.mode,
                        source: g.source,
                        opacity: self.guidance.opacity(),
                        placement: guidance::PLACEMENT.into(),
                    }),
                ),
                None => (base_prompt, None),
            }
        };
        let assisted = cue.is_some();
        let header = TakeHeader {
            schema: take::TAKE_SCHEMA.into(),
            take_id: take_id.clone(),
            session_id: self.session_id.clone(),
            user_key: self.user.clone(),
            created_unix_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
            intent,
            requested_partition: partition,
            prompt: prompt.clone(),
            consent: Consent {
                purpose: "local gesture calibration".into(),
                retention: "until deleted by the user".into(),
                camera_images: false,
                upload: false,
            },
            source: self.source.clone(),
            profile_values: values_of(&profile),
            profile_definition_hash: profile.definition_hash().into(),
            profile_revision: profile.revision(),
            feature_version: FEATURE_ALGORITHM_VERSION.into(),
            engine_version: ENGINE_VERSION.into(),
            lineage_root: take_id.clone(),
            parent: None,
            cue,
        };
        match TakeWriter::create(&self.data, header) {
            Ok(writer) => {
                self.recording = Some(Recording {
                    writer,
                    engine: Engine::new(profile),
                    kind,
                    completions: 0,
                    assisted,
                });
                self.say(format!(
                    "recording {take_id} ({}{})",
                    kind.label(),
                    if assisted {
                        ", ghost-assisted"
                    } else {
                        ", no cue"
                    }
                ));
                self.log("take_begin", json!({"take": take_id, "kind": kind.label(), "prompt": prompt, "assisted": assisted}));
            }
            Err(e) => self.say(format!("could not start take: {e}")),
        }
    }

    pub fn end_take(&mut self) {
        self.invalidate();
        let Some(rec) = self.recording.take() else {
            self.say("not recording");
            return;
        };
        let header = rec.writer.header().clone();
        let completions = rec.completions;
        if rec.assisted {
            self.guidance.after_assisted_take();
            self.log("guidance", json!({"mode": self.guidance.mode, "opacity": self.guidance.opacity(), "after": "assisted take"}));
        }
        match rec.writer.seal() {
            Ok(seal) => {
                let intended = if header.intent.expected_count > 0 {
                    IntendedClass::Gesture {
                        gesture: header.intent.gesture.clone(),
                        count: header.intent.expected_count,
                    }
                } else {
                    IntendedClass::Negative {
                        description: header.intent.description.clone(),
                    }
                };
                let _ = dataset::add_annotation(
                    &self.data,
                    &header.take_id,
                    intended,
                    AnnotationOrigin::PromptSuggested,
                    header.prompt.clone(),
                    "from the take button the person chose; not yet confirmed",
                );
                let _ = dataset::assign(
                    &self.data,
                    &header.take_id,
                    header.requested_partition.clone(),
                    &header.lineage_root,
                    "requested at capture",
                );
                self.say(format!(
                    "sealed {} ({} obs, {:.1}s valid) — review, then Confirm labels",
                    header.take_id,
                    seal.n_observed,
                    seal.valid_observation_ms / 1e3
                ));
                self.log("take_sealed", json!({"take": header.take_id, "n_inputs": seal.n_inputs, "n_observed": seal.n_observed, "live_completions": completions, "inputs_hash": seal.inputs_hash, "live_events_hash": seal.live_events_hash}));
            }
            Err(e) => self.say(format!("seal failed: {e}")),
        }
    }

    fn sealed_headers(&self) -> Vec<(TakeHeader, String)> {
        take::list_takes(&self.data)
            .into_iter()
            .filter_map(|id| take::load_take(&self.data, &id).ok())
            .map(|t| (t.header, t.seal.inputs_hash))
            .collect()
    }

    /// Per-take review rows: id, kind, latest label state, observed gap minimum.
    pub fn review(&self) -> Vec<String> {
        self.cached_review().0
    }
    /// Every take, newest first, as structured data for the UI (same source as `review`).
    pub fn take_cards(&self) -> Vec<TakeCard> {
        self.cached_review().1
    }
    fn cached_review(&self) -> (Vec<String>, Vec<TakeCard>) {
        if let Some(r) = self.review_cache.borrow().as_ref() {
            return r.clone();
        }
        let r = self.review_uncached();
        *self.review_cache.borrow_mut() = Some(r.clone());
        r
    }
    fn invalidate(&self) {
        *self.review_cache.borrow_mut() = None;
    }
    fn review_uncached(&self) -> (Vec<String>, Vec<TakeCard>) {
        let mut rows = Vec::new();
        let mut cards = Vec::new();
        let viewed = self.viewed_takes();
        for id in take::list_takes(&self.data).iter().rev() {
            let Ok(t) = take::load_take(&self.data, id) else {
                continue;
            };
            let first = t.seal.first_at_ns.unwrap_or(0);
            let ann = dataset::latest_annotation(&self.data, id);
            let label_state = match &ann {
                Some(a) => match (&a.origin, &a.intended) {
                    (_, IntendedClass::Exclude { .. }) => LabelState::Excluded,
                    (AnnotationOrigin::UserConfirmed { .. }, _) => LabelState::Confirmed,
                    (AnnotationOrigin::ModelSuggested { .. }, _) => LabelState::Suggested,
                    _ => LabelState::Unconfirmed,
                },
                None => LabelState::Unlabelled,
            };
            let assignment = dataset::latest_assignment(&self.data, id);
            let g = fit::gap_summary(&t, "");
            let value = if t.header.intent.gesture == "palm_up_hold" {
                let hold = self
                    .draft
                    .get(hand_gestures::ids::PALM_UP_HOLD_MS)
                    .copied()
                    .unwrap_or(300.0);
                fit::sustained_palm_up(&t, hold).0
            } else if t.header.intent.gesture == fit::OPEN_HAND {
                fit::peak_spread_of(&crate::ranges::observed(&t)).0
            } else {
                g.min_gap_m
            };
            let completions = t
                .live_events
                .iter()
                .filter(|e| {
                    e.gesture == t.header.intent.gesture.replace("none", "index_pinch")
                        && e.transition == "completed"
                })
                .count();
            let short_id = id.split('-').take(2).collect::<Vec<_>>().join("-");
            cards.push(TakeCard {
                id: short_id.clone(),
                gesture: t.header.intent.gesture.clone(),
                held_out: assignment
                    .as_ref()
                    .is_some_and(|a| a.partition == Partition::SealedValidation),
                label: label_state,
                ranges: ann.as_ref().map(|a| a.intervals.len()).unwrap_or(0),
                value,
                completions,
                full_id: id.clone(),
                tracking_dropout: {
                    let total = g.known_samples + g.unknown_samples;
                    total == 0 || g.unknown_samples * 4 > total
                },
                fit_take: assignment
                    .as_ref()
                    .is_some_and(|a| a.partition == Partition::Fit),
                fresh_check: assignment
                    .as_ref()
                    .is_some_and(|a| a.partition == Partition::SealedValidation)
                    && !viewed.contains_key(id),
            });
            if rows.len() >= 8 {
                continue;
            }
            let label = match ann {
                Some(a) => {
                    let state = match label_state {
                        LabelState::Excluded => "EXCLUDED",
                        LabelState::Confirmed => "confirmed",
                        LabelState::Suggested => "SUGGESTED",
                        _ => "UNCONFIRMED",
                    }
                    .to_string();
                    if a.intervals.is_empty() {
                        state
                    } else {
                        let r: Vec<String> = a
                            .intervals
                            .iter()
                            .map(|r| {
                                format!(
                                    "{:.2}-{:.2}s",
                                    (r.start_ns.saturating_sub(first)) as f64 / 1e9,
                                    (r.end_ns.saturating_sub(first)) as f64 / 1e9
                                )
                            })
                            .collect();
                        format!("{state} ranges {}", r.join(","))
                    }
                }
                None => "unlabelled".into(),
            };
            let part = assignment
                .map(|a| format!("{:?}", a.partition))
                .unwrap_or_default();
            let feature = if t.header.intent.gesture == "palm_up_hold" {
                value
                    .map(|v| format!("held palm-up {v:.2}"))
                    .unwrap_or_else(|| "palm-up unknown".into())
            } else if t.header.intent.gesture == fit::OPEN_HAND {
                value
                    .map(|v| format!("peak spread {:.1} mm", v * 1e3))
                    .unwrap_or_else(|| "spread unknown".into())
            } else {
                value
                    .map(|m| format!("min gap {:.1} mm", m * 1e3))
                    .unwrap_or_else(|| "min gap unknown".into())
            };
            rows.push(format!(
                "{}  {} [{}] {}  {}  {}",
                short_id,
                t.header
                    .intent
                    .description
                    .split(' ')
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" "),
                part,
                label,
                feature,
                if t.header.intent.gesture == fit::OPEN_HAND {
                    "pose (validated by activations)".to_string()
                } else {
                    format!("live completions {completions}")
                }
            ));
        }
        (rows, cards)
    }

    /// Explicit human confirmation of every prompt-suggested label currently shown.
    pub fn confirm_labels(&mut self) {
        self.invalidate();
        let mut n = 0;
        let pending = self.pending_ranges.take();
        let mut confirmed_ranges = Vec::new();
        for id in take::list_takes(&self.data) {
            if let Some(a) = dataset::latest_annotation(&self.data, &id)
                && matches!(
                    a.origin,
                    AnnotationOrigin::PromptSuggested | AnnotationOrigin::ModelSuggested { .. }
                )
            {
                // ranges: the person's trimmed version of a pending suggestion, else as shown
                let intervals = match &pending {
                    Some(p) if p.take_id == id => p.trimmed(),
                    _ => a.intervals.clone(),
                };
                let intended = match (&a.intended, intervals.is_empty()) {
                    (IntendedClass::Gesture { gesture, .. }, false) => IntendedClass::Gesture {
                        gesture: gesture.clone(),
                        count: intervals.len() as u32,
                    },
                    (i, _) => i.clone(),
                };
                if !intervals.is_empty() {
                    confirmed_ranges.push(json!({"take": id, "ranges": intervals}));
                }
                let _ = dataset::add_annotation_with_intervals(
                    &self.data,
                    &id,
                    intended,
                    AnnotationOrigin::UserConfirmed {
                        annotator: self.user.clone(),
                    },
                    a.prompt.clone(),
                    "confirmed in lab review",
                    intervals,
                );
                n += 1;
            }
        }
        self.say(format!(
            "confirmed {n} label(s){}",
            if confirmed_ranges.is_empty() {
                String::new()
            } else {
                format!(" incl. time ranges for {} take(s)", confirmed_ranges.len())
            }
        ));
        self.log(
            "labels_confirmed",
            json!({"count": n, "ranges": confirmed_ranges}),
        );
    }

    /// Suggest episode time ranges for the newest take (typed ModelSuggested; must be confirmed).
    pub fn suggest_ranges(&mut self) {
        self.invalidate();
        let Some(id) = take::list_takes(&self.data).pop() else {
            self.say("no take to suggest ranges for");
            return;
        };
        let Ok(t) = take::load_take(&self.data, &id) else {
            return;
        };
        let gesture = t.header.intent.gesture.clone();
        if gesture == "none" {
            self.say("negative takes need no ranges (all of their time is negative)");
            return;
        }
        let suggested = ranges::suggest(&t, &gesture);
        if suggested.is_empty() {
            self.say(format!(
                "no {gesture} episode found in {id}; label it by hand-level only or exclude it"
            ));
            return;
        }
        let prompt = dataset::latest_annotation(&self.data, &id)
            .map(|a| a.prompt)
            .unwrap_or(t.header.prompt.clone());
        let _ = dataset::add_annotation_with_intervals(
            &self.data,
            &id,
            IntendedClass::Gesture {
                gesture: gesture.clone(),
                count: suggested.len() as u32,
            },
            AnnotationOrigin::ModelSuggested {
                profile_hash: ranges::SUGGESTER.into(),
            },
            prompt,
            "suggested time ranges (heuristic); review, trim, then confirm",
            suggested.clone(),
        );
        let span = (
            t.seal.first_at_ns.unwrap_or(0),
            t.seal.last_at_ns.unwrap_or(0) + 1,
        );
        let p = PendingRanges {
            take_id: id.clone(),
            trims: vec![(0.0, 0.0); suggested.len()],
            suggested,
            selected: 0,
            span,
        };
        self.say(format!(
            "suggested {} range(s) for {id}: {} — trim with the Range dials, then Confirm labels",
            p.suggested.len(),
            p.describe()
        ));
        self.log(
            "ranges_suggested",
            json!({"take": id, "ranges": p.suggested, "suggester": ranges::SUGGESTER}),
        );
        self.pending_ranges = Some(p);
    }
    pub fn pending_ranges(&self) -> Option<&PendingRanges> {
        self.pending_ranges.as_ref()
    }
    /// Trim the selected pending range: `start` edge or end edge, offset in ms.
    pub fn set_range_trim(&mut self, start: bool, ms: f64) {
        if let Some(p) = &mut self.pending_ranges {
            let k = p.selected;
            if let Some(t) = p.trims.get_mut(k) {
                if start { t.0 = ms } else { t.1 = ms }
            }
        }
    }
    /// Select the next pending range for the Range dials (wraps around).
    pub fn select_next_range(&mut self) {
        if let Some(p) = &mut self.pending_ranges {
            p.selected = (p.selected + 1) % p.suggested.len().max(1);
            let msg = format!(
                "editing range {} of {}: {}",
                p.selected + 1,
                p.suggested.len(),
                p.describe()
            );
            let sel = p.selected;
            self.say(msg);
            self.log("range_selected", json!({"selected": sel}));
        } else {
            self.say("no suggested ranges to edit");
        }
    }

    pub fn exclude_last(&mut self, reason: &str) {
        self.invalidate();
        let Some(id) = take::list_takes(&self.data).pop() else {
            return;
        };
        let prompt = dataset::latest_annotation(&self.data, &id)
            .map(|a| a.prompt)
            .unwrap_or(PromptCondition::NaturalNoCue);
        let _ = dataset::add_annotation(
            &self.data,
            &id,
            IntendedClass::Exclude {
                reason: reason.into(),
            },
            AnnotationOrigin::UserConfirmed {
                annotator: self.user.clone(),
            },
            prompt,
            reason,
        );
        self.say(format!("excluded {id}: {reason}"));
        self.log("take_excluded", json!({"take": id, "reason": reason}));
    }

    /// Delete the newest take for good (raw data, labels, partition). Refused while recording,
    /// and when a fit/validation report already used it (exclude it instead).
    pub fn delete_last(&mut self) {
        self.invalidate();
        if self.recording.is_some() {
            self.say("stop the take before deleting");
            return;
        }
        let Some(id) = take::list_takes(&self.data).pop() else {
            self.say("no takes to delete");
            return;
        };
        match crate::manage::delete_take(&self.data, &id) {
            Ok(()) => {
                if self
                    .pending_ranges
                    .as_ref()
                    .is_some_and(|p| p.take_id == id)
                {
                    self.pending_ranges = None;
                }
                self.say(format!(
                    "deleted {id} (raw data, labels and partition removed)"
                ));
                self.log("take_deleted", json!({"take": id}));
            }
            Err(crate::manage::DeleteError::Referenced(reports)) => {
                self.say(format!(
                    "{id} not deleted: used by {} report(s); press Exclude last to drop it from fitting instead",
                    reports.len()
                ));
                self.log(
                    "take_delete_refused",
                    json!({"take": id, "reports": reports}),
                );
            }
            Err(e) => {
                self.say(format!("{id} not deleted: {e:?}"));
                self.log(
                    "take_delete_refused",
                    json!({"take": id, "error": format!("{e:?}")}),
                );
            }
        }
    }

    /// Copy every take with its labels to `data/exports/<time>/` and verify the copy.
    pub fn export_takes(&mut self) {
        let stamp = format!(
            "{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        );
        let dest = crate::manage::export_dir(&self.data, &stamp);
        match crate::manage::export_takes(&self.data, &dest) {
            Ok(m) => {
                self.say(format!(
                    "exported {} take(s), verified, to {}",
                    m.takes.len(),
                    dest.display()
                ));
                self.log("takes_exported", json!({"dir": dest.display().to_string(), "takes": m.takes.iter().map(|t| &t.take_id).collect::<Vec<_>>()}));
            }
            Err(e) => {
                self.say(format!("export failed: {e}"));
                self.log("takes_export_failed", json!({"error": e}));
            }
        }
    }

    fn loader(&self) -> impl Fn(&str) -> Result<Take, String> + '_ {
        move |id: &str| take::load_take(&self.data, id)
    }

    pub fn fit(&mut self) {
        let Some(baseline) = self.draft_profile() else {
            self.say("draft invalid; cannot fit");
            return;
        };
        let ds = match dataset::freeze(&self.data, &self.sealed_headers()) {
            Ok(d) => d,
            Err(e) => {
                self.say(format!("dataset rejected: {e:?}"));
                return;
            }
        };
        let out = if self.target == "palm_up_hold" {
            fit::fit_palm_up(&ds, &baseline, &FitPolicy::default(), &self.loader())
        } else if self.target == fit::OPEN_HAND {
            fit::fit_open_hand(&ds, &baseline, &FitPolicy::default(), &self.loader())
        } else {
            fit::fit_pinch(&ds, &baseline, &FitPolicy::default(), &self.loader())
        };
        match out {
            Ok(o) => {
                match &o {
                    FitOutcome::Candidate {
                        values, changed, ..
                    } => {
                        self.draft = values.clone();
                        self.revalidate_draft();
                        let _ = self.store.save_draft(&self.draft);
                        self.last_validation = None;
                        let c: Vec<String> = changed
                            .iter()
                            .map(|(k, a, b)| {
                                if k.ends_with("_m") {
                                    format!(
                                        "{} {:.1}→{:.1} mm",
                                        k.rsplit('.').next().unwrap_or(k),
                                        a * 1e3,
                                        b * 1e3
                                    )
                                } else {
                                    format!("{} {a:.2}→{b:.2}", k.trim_start_matches("pose."))
                                }
                            })
                            .collect();
                        self.say(format!("fit candidate → draft: {}", c.join(", ")));
                    }
                    FitOutcome::InsufficientEvidence { reasons, .. } => {
                        self.say(format!("insufficient evidence: {}", reasons.join("; ")))
                    }
                    FitOutcome::Unobservable { takes } => {
                        self.say(format!("gap unobservable in {}", takes.join(", ")))
                    }
                    FitOutcome::ConflictingIntents { detail, .. } => {
                        self.say(format!("conflicting intents: {detail}"))
                    }
                }
                self.log("fit", serde_json::to_value(&o).unwrap_or_default());
                let _ = std::fs::create_dir_all(self.data.join("reports"));
                let _ = std::fs::write(
                    self.data
                        .join("reports")
                        .join(format!("fit-{}.json", ds.manifest().hash.replace(':', "-"))),
                    serde_json::to_string_pretty(&o).unwrap_or_default(),
                );
                self.last_fit = Some(o);
            }
            Err(e) => self.say(format!("fit failed: {e}")),
        }
    }

    pub fn validate(&mut self) {
        self.validate_for(None)
    }
    /// `force`: a gesture that must be validated even when the candidate leaves it at the
    /// head's values (the guided Save always checks the gesture being tuned).
    fn validate_for(&mut self, force: Option<&str>) {
        self.invalidate();
        let Some(candidate) = self.draft_profile() else {
            self.say("draft invalid; cannot validate");
            return;
        };
        let ds = match dataset::freeze(&self.data, &self.sealed_headers()) {
            Ok(d) => d,
            Err(e) => {
                self.say(format!("dataset rejected: {e:?}"));
                return;
            }
        };
        let viewed = self.viewed_takes();
        let (head, head_rev) = self
            .store
            .load_head_profile()
            .unwrap_or_else(|_| (Profile::starter(), 0));
        let (mut required, blocked) = validate::changed_gestures(&candidate, &head);
        if head_rev == 0 && required.is_empty() && blocked.is_empty() {
            // nothing committed yet: the starter itself has never been validated for this person;
            // validate every gesture that has held-out positive takes
            required = validate::VALIDATABLE
                .iter()
                .filter(|g| ds.entries(Partition::SealedValidation).any(|e| matches!(&e.intended, IntendedClass::Gesture { gesture, .. } if gesture == *g)))
                .map(|g| g.to_string())
                .collect();
        }
        if let Some(g) = force
            && !required.iter().any(|r| r == g)
        {
            required.push(g.to_string());
        }
        let res = validate::validate(
            &candidate,
            &required,
            &blocked,
            &ds,
            &self.source,
            &AcceptancePolicy::default(),
            &viewed,
            &self.loader(),
        );
        match res {
            Ok((report, validated)) => {
                let bytes = serde_json::to_vec_pretty(&report).unwrap_or_default();
                let rid = content_hash(&bytes).replace(':', "-");
                let _ = std::fs::create_dir_all(self.data.join("reports"));
                let _ = std::fs::write(
                    self.data
                        .join("reports")
                        .join(format!("validation-{rid}.json")),
                    &bytes,
                );
                match &report.verdict {
                    Verdict::Passed => self.say(format!(
                        "validation PASSED for {}: {}/{} held-out positives, {} false in {:.1}s negatives",
                        report.required_gestures.join(" + "), report.recalled, report.positive_takes, report.false_events, report.negative_valid_ms / 1e3
                    )),
                    Verdict::Failed(r) => {
                        // Viewed failures stop being sealed: move them to Development.
                        for t in &report.per_take {
                            let root = take::load_take(&self.data, &t.take_id).map(|x| x.header.lineage_root).unwrap_or_default();
                            let _ = dataset::assign(&self.data, &t.take_id, Partition::Development, &root, &format!("viewed in failed validation {rid}"));
                        }
                        self.say(format!("validation FAILED: {} — held-out takes moved to Development; record fresh ones", r.join("; ")));
                    }
                    Verdict::InsufficientEvidence(r) => self.say(format!("validation needs more evidence: {}", r.join("; "))),
                }
                self.log("validate", json!({"report_file": format!("validation-{rid}.json"), "verdict": report.verdict, "candidate": report.candidate_definition_hash}));
                self.last_validation = Some((report, validated));
            }
            Err(e) => self.say(format!("validation error: {e}")),
        }
    }

    /// take id → candidate hash of the earliest validation report that looked at it.
    fn viewed_takes(&self) -> BTreeMap<String, String> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(self.data.join("reports"))
            .map(|rd| {
                rd.filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| {
                        p.file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with("validation-"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
        let mut out = BTreeMap::new();
        for f in files {
            let Ok(r) = std::fs::read_to_string(&f)
                .map_err(|e| e.to_string())
                .and_then(|t| {
                    serde_json::from_str::<ValidationReport>(&t).map_err(|e| e.to_string())
                })
            else {
                continue;
            };
            for t in &r.per_take {
                out.entry(t.take_id.clone())
                    .or_insert_with(|| r.candidate_definition_hash.clone());
            }
        }
        out
    }

    /// The adapter learned what the source declares about itself. Takes started from now on
    /// carry it; a change mid-take is noted (that take's header keeps the old value).
    pub fn set_source(&mut self, source: SourceFingerprint) {
        if source == self.source {
            return;
        }
        if self.recording.is_some() {
            self.say("source identity changed during a take; review that take");
        }
        self.log(
            "source",
            json!({"declared_source": source.declared_source, "family": source.source_family}),
        );
        self.source = source;
    }
    pub fn source(&self) -> &SourceFingerprint {
        &self.source
    }

    pub fn guidance(&self) -> &Guidance {
        &self.guidance
    }
    pub fn target(&self) -> &str {
        &self.target
    }
    pub fn set_live_hand_size(&mut self, size: Option<f32>) {
        self.live_hand_size = size;
    }
    /// The ghost to show now (None = off or unavailable). Generic is scaled to the live hand.
    pub fn ghost(&self) -> Option<Ghost> {
        match self.guidance.mode {
            GuidanceMode::Off => None,
            GuidanceMode::Personal => self.personal_ghost.clone(),
            GuidanceMode::Generic => {
                Some(guidance::generic_ghost(&self.target, self.live_hand_size))
            }
        }
    }
    /// Shown only while guidance is on and NOT during a held-out (no-cue) take.
    pub fn ghost_visible(&self) -> bool {
        let heldout = self
            .recording
            .as_ref()
            .is_some_and(|r| matches!(r.kind.intent().1, Partition::SealedValidation));
        !heldout && self.ghost().is_some() && self.guidance.opacity() > 0.0
    }
    /// Switch the gesture that Fit, the ghost and the "most limiting" hint focus on.
    pub fn cycle_target(&mut self) {
        let next = match self.target.as_str() {
            "index_pinch" => "palm_up_hold",
            "palm_up_hold" => fit::OPEN_HAND,
            _ => "index_pinch",
        };
        self.set_target(next);
    }
    /// Choose the target directly. Choosing the current target changes nothing (the ghost
    /// stays); a different one resets guidance exactly like cycling does.
    pub fn set_target(&mut self, target: &str) {
        if self.target == target {
            self.log("target", json!({"target": self.target, "unchanged": true}));
            return;
        }
        self.target = target.into();
        // a fit, a check result and a manual pin belong to the gesture they were made for
        self.last_fit = None;
        self.last_validation = None;
        self.save_outcome = None;
        self.pinned = false;
        self.guidance.off();
        self.personal_ghost = None;
        self.say(format!(
            "target gesture: {} (ghost guidance reset)",
            self.target
        ));
        self.log("target", json!({"target": self.target}));
    }

    /// Off → personal → generic → off. A personal ghost needs a confirmed natural take first.
    pub fn cycle_guidance(&mut self) {
        self.guidance.cycle();
        if self.guidance.mode == GuidanceMode::Personal {
            match guidance::personal_ghost(&self.data, &self.target) {
                Ok(g) => {
                    self.say(format!(
                        "ghost guidance: {} (optional; shown beside your hand, fades over takes)",
                        g.source.describe()
                    ));
                    self.personal_ghost = Some(g);
                }
                Err(e) => {
                    self.personal_ghost = None;
                    self.guidance.cycle(); // skip to generic
                    self.say(format!(
                        "personal ghost unavailable ({e}); showing a GENERIC exemplar instead"
                    ));
                }
            }
        } else if self.guidance.mode == GuidanceMode::Generic {
            self.say("ghost guidance: GENERIC exemplar (not your hand; scaled to it). Natural takes remain the reference.");
        } else {
            self.say("ghost guidance off");
        }
        let src = self.ghost().map(|g| g.source);
        self.log(
            "guidance",
            json!({"mode": self.guidance.mode, "opacity": self.guidance.opacity(), "source": src}),
        );
    }

    /// Commit requires a passing validation of exactly the current draft.
    pub fn commit(&mut self) {
        let draft_hash = self
            .draft_profile()
            .map(|p| p.definition_hash().to_string());
        let Some((_, Some(v))) = &self.last_validation else {
            self.say("nothing to commit: validate the draft first");
            return;
        };
        if Some(v.profile().definition_hash().to_string()) != draft_hash {
            self.say("draft changed since validation; validate again");
            return;
        }
        let v = v.clone();
        let head = self.store.head().unwrap_or(0);
        match self
            .store
            .commit(head, CommitRequest::Candidate(&v), &self.source)
        {
            Ok(r) => {
                self.say(format!(
                    "committed revision {} (parent {:?}); NOT active until you press Activate",
                    r.revision, r.parent
                ));
                self.log("commit", json!({"revision": r.revision, "parent": r.parent, "definition_hash": r.definition_hash}));
            }
            Err(e) => self.say(format!("commit refused: {e}")),
        }
    }

    pub fn undo(&mut self) {
        match self.store.undo(&self.source) {
            Ok(r) => {
                if let Ok((p, _)) = self.store.load_head_profile() {
                    self.draft = values_of(&p);
                    self.revalidate_draft();
                    let _ = self.store.save_draft(&self.draft);
                }
                self.last_validation = None;
                self.say(format!(
                    "undo: revision {} restores {:?}; draft reset to it; activate to use",
                    r.revision, r.kind
                ));
                self.log("undo", json!({"revision": r.revision, "kind": r.kind}));
            }
            Err(e) => self.say(format!("nothing to undo ({e})")),
        }
    }

    /// Separate, deliberate activation: writes the shared ACTIVE record. Every
    /// stardust-gestures consumer on this machine (the lab preview included) hot-reloads it,
    /// cancels in-flight gestures and waits for a valid release before firing again.
    pub fn activate_head(&mut self) {
        let Ok(rev) = self.store.head() else { return };
        if rev == 0 {
            self.say("no committed revision to activate");
            return;
        }
        match self
            .store
            .activate(rev, "machine-wide: every stardust-gestures consumer")
        {
            Ok(a) => {
                self.say(format!("activated revision {rev} for ALL gesture consumers on this machine (they reload and await neutral)"));
                self.log(
                    "activate",
                    json!({"revision": rev, "definition_hash": a.definition_hash}),
                );
            }
            Err(e) => self.say(format!("activation refused: {e}")),
        }
    }

    /// Advanced dial edit of the draft. Range errors are refused; cross-constraints are shown.
    pub fn set_param(&mut self, id: &str, value: f64) {
        let mut d = Profile::starter().edit();
        if let Err(e) = d.set(&ParameterId::new(id), value) {
            self.say(format!("{e}"));
            return;
        }
        if self.draft.get(id).copied() == Some(value) {
            return;
        }
        self.draft.insert(id.into(), value);
        self.revalidate_draft();
        self.last_validation = None;
        let _ = self.store.save_draft(&self.draft);
    }
}

// ------------------------------- guided flow (milestone 7) -------------------------------
//
// The person sees Pick → Teach → Try → Save. Under the hood the old pipeline stays intact:
// takes still get a fit or a check (held-out) partition, labels are still annotations, fits
// are bounded recipes, Save still validates on untouched held-out takes before committing,
// and activation still writes the shared record. What changed is who presses which button.

/// What the person sees about one take in Teach.
#[derive(Clone, Debug, PartialEq)]
pub enum CardVerdict {
    /// a fit example the current thresholds recognise
    Seen,
    /// a fit example the current thresholds would miss
    Missed,
    /// a fit near-miss the current thresholds ignore
    Ignored,
    /// a fit near-miss the current thresholds would fire on
    WouldFire,
    /// a fit example far from the person's other examples (outlier): worth discarding
    Odd,
    /// a check take: no verdict is shown (it must stay untouched until Save checks it)
    Check,
    /// tracking dropped for much of the take (threshold-free; any take may be discarded)
    TrackingDropped,
    /// discarded (excluded)
    Discarded,
    /// not enough data to say
    Unknown,
}

/// Plain-words result of the guided Save.
#[derive(Clone, Debug, PartialEq)]
pub enum SaveOutcome {
    Saved {
        revision: u64,
    },
    /// nothing was saved; `headline` says why in plain words, `fix` is the one action that
    /// helps, `more` lists the fresh takes still needed (examples, near-misses)
    Problem {
        headline: String,
        fix: Option<SaveFix>,
        more: (usize, usize),
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveFix {
    /// make the threshold stricter (fewer false triggers)
    Tighten,
    /// make the threshold more lenient (fewer misses)
    Loosen,
    /// record fresh takes to check against
    RecordChecks,
}

/// "2 pinches", "1 near-miss": counts in words for the guided flow.
pub fn count_of(n: usize, noun: &str) -> String {
    let plural = match noun {
        "pinch" => "pinches",
        "near-miss" => "near-misses",
        "palm-up" => "palm-ups",
        "open hand" => "open hands",
        other => return format!("{n} {other}{}", if n == 1 { "" } else { "s" }),
    };
    format!("{n} {}", if n == 1 { noun } else { plural })
}

/// Takes needed per pool before the guided flow fits and before Save can check.
pub const NEED_FIT: (usize, usize) = (2, 1);
pub const NEED_CHECK: (usize, usize) = (2, 1);

/// Adopted default (milestone 8; Taylor can flip it): a manual nudge (a Try dial or a Save fix)
/// holds until "Re-fit from takes". `false` = new takes always win: the next take unpins and
/// re-fits, silently replacing the nudge.
pub const NUDGE_HOLDS_UNTIL_REFIT: bool = true;

impl CalibrationSession {
    fn noun(&self) -> &'static str {
        match self.target.as_str() {
            "palm_up_hold" => "palm-up",
            t if t == fit::OPEN_HAND => "open hand",
            _ => "pinch",
        }
    }

    /// (fit examples, fit near-misses, fresh check examples, fresh check near-misses) for the
    /// current target, ignoring discarded takes.
    pub fn pool_counts(&self) -> (usize, usize, usize, usize) {
        let cards = self.take_cards();
        let t = self.target.as_str();
        let pos = |c: &&TakeCard| c.counts() && c.gesture == t;
        let neg = |c: &&TakeCard| c.counts() && c.negative();
        let fit = |c: &&TakeCard| c.fit_take;
        (
            cards.iter().filter(|c| pos(c) && fit(c)).count(),
            cards.iter().filter(|c| neg(c) && fit(c)).count(),
            cards.iter().filter(|c| pos(c) && c.fresh_check).count(),
            cards.iter().filter(|c| neg(c) && c.fresh_check).count(),
        )
    }

    /// Start a take in the guided flow. Whether it becomes a fit take or an untouched check
    /// take is decided HERE, from the counts, before any data exists: never reassigned later.
    /// Fit first (it needs examples to propose thresholds), then fresh checks, then alternate.
    pub fn begin_guided_take(&mut self, near_miss: bool) {
        let (fp, fneg, cp, cneg) = self.pool_counts();
        let check = if near_miss {
            fneg >= NEED_FIT.1 && (cneg < NEED_CHECK.1 || fneg > cneg)
        } else {
            fp >= NEED_FIT.0 && (cp < NEED_CHECK.0 || fp > cp)
        };
        let kind = match (self.target.as_str(), near_miss, check) {
            (_, true, false) => TakeKind::FitNegative,
            (_, true, true) => TakeKind::HeldOutNegative,
            ("palm_up_hold", false, false) => TakeKind::FitPalmUp,
            ("palm_up_hold", false, true) => TakeKind::HeldOutPalmUp,
            (t, false, false) if t == fit::OPEN_HAND => TakeKind::FitOpenHand,
            (t, false, true) if t == fit::OPEN_HAND => TakeKind::HeldOutOpenHand,
            (_, false, false) => TakeKind::FitPinch,
            (_, false, true) => TakeKind::HeldOutPinch,
        };
        self.log("guided_take", json!({"near_miss": near_miss, "role": if check { "check" } else { "fit" }, "kind": kind.label()}));
        self.begin_take(kind);
    }

    /// Stop a guided take: seal it, confirm its label by the intent the person chose (and
    /// say so on the annotation), and re-fit automatically unless the threshold is pinned.
    pub fn end_guided_take(&mut self) {
        let id = self
            .recording
            .as_ref()
            .map(|r| r.writer.header().take_id.clone());
        self.end_take();
        let Some(id) = id else { return };
        self.confirm_by_intent(&id);
        self.save_outcome = None;
        self.auto_fit();
    }

    fn confirm_by_intent(&mut self, id: &str) {
        self.invalidate();
        let Some(a) = dataset::latest_annotation(&self.data, id) else {
            return;
        };
        if !matches!(a.origin, AnnotationOrigin::PromptSuggested) {
            return;
        }
        let _ = dataset::add_annotation_with_intervals(
            &self.data,
            id,
            a.intended.clone(),
            AnnotationOrigin::UserConfirmed {
                annotator: self.user.clone(),
            },
            a.prompt.clone(),
            "confirmed by recording intent (guided flow): the person chose this take's button and kept the take; one poke discards it",
            a.intervals.clone(),
        );
        self.log(
            "labels_confirmed",
            json!({"count": 1, "take": id, "by": "record intent"}),
        );
    }

    /// Discard one take (an exclusion: the raw data stays, it never reaches fit or checks).
    /// Check takes may only be discarded for a threshold-free reason (tracking dropped), so
    /// nobody can delete the check takes that would fail a Save. Adopted default (milestone 8):
    /// check takes are visible, verdict-less (see [`Self::card_verdict`]) and not discardable;
    /// revert that commit to reopen the decision.
    pub fn discard_take(&mut self, full_id: &str) -> bool {
        let Some(card) = self.take_cards().into_iter().find(|c| c.full_id == full_id) else {
            return false;
        };
        if card.held_out && !card.tracking_dropout {
            self.say(format!(
                "{}: check takes stay as recorded (only a tracking dropout can be discarded)",
                card.id
            ));
            self.log(
                "take_discard_refused",
                json!({"take": full_id, "reason": "check take"}),
            );
            return false;
        }
        let prompt = dataset::latest_annotation(&self.data, full_id)
            .map(|a| a.prompt)
            .unwrap_or(PromptCondition::NaturalNoCue);
        let reason = if card.tracking_dropout {
            "discarded: tracking dropped"
        } else {
            "discarded in Teach"
        };
        let _ = dataset::add_annotation(
            &self.data,
            full_id,
            IntendedClass::Exclude {
                reason: reason.into(),
            },
            AnnotationOrigin::UserConfirmed {
                annotator: self.user.clone(),
            },
            prompt,
            reason,
        );
        self.invalidate();
        self.say(format!("discarded {}", card.id));
        self.log("take_excluded", json!({"take": full_id, "reason": reason}));
        self.save_outcome = None;
        self.auto_fit();
        true
    }

    /// Fit automatically once there are enough fit takes, unless a manual nudge pinned it
    /// (see [`NUDGE_HOLDS_UNTIL_REFIT`]).
    fn auto_fit(&mut self) {
        let (fp, fneg, _, _) = self.pool_counts();
        if fp < NEED_FIT.0 || fneg < NEED_FIT.1 {
            return;
        }
        if self.pinned {
            if NUDGE_HOLDS_UNTIL_REFIT {
                return;
            }
            self.pinned = false;
            self.log("unpinned", json!({"by": "new take"}));
        }
        self.fit();
    }

    /// Re-fit from the takes, dropping any manual nudge.
    pub fn refit(&mut self) {
        self.pinned = false;
        self.save_outcome = None;
        self.log("refit", json!({"target": self.target}));
        self.fit();
    }

    /// A manual nudge from the Try step: applied to the draft and pinned until Re-fit.
    pub fn nudge(&mut self, id: &str, value: f64) {
        self.set_param(id, value);
        if !self.pinned {
            self.pinned = true;
            self.log("pinned", json!({"param": id}));
        }
        self.save_outcome = None;
    }
    pub fn pinned(&self) -> bool {
        self.pinned
    }
    pub fn save_outcome(&self) -> Option<&SaveOutcome> {
        self.save_outcome.as_ref()
    }

    /// The target's (enter, exit) draft parameter ids and whether passing means "at most".
    pub fn target_params(&self) -> (&'static str, &'static str, bool) {
        use hand_gestures::ids;
        match self.target.as_str() {
            "palm_up_hold" => (ids::PALM_UP_ENTER, ids::PALM_UP_EXIT, false),
            t if t == fit::OPEN_HAND => (ids::OPEN_SPREAD_ENTER, ids::OPEN_SPREAD_EXIT, false),
            _ => (ids::PINCH_GAP_ENTER, ids::PINCH_GAP_EXIT, true),
        }
    }

    /// What Teach shows for a take, judged against the CURRENT draft (fit takes only). A check
    /// take always shows [`CardVerdict::Check`] and no verdict, so tuning against it stays blind
    /// (adopted default, milestone 8).
    pub fn card_verdict(&self, c: &TakeCard) -> CardVerdict {
        if !c.counts() {
            return CardVerdict::Discarded;
        }
        if c.tracking_dropout {
            return CardVerdict::TrackingDropped;
        }
        if !c.fit_take {
            return CardVerdict::Check;
        }
        let (enter_id, _, at_most) = self.target_params();
        let (Some(enter), Some(v)) = (self.draft.get(enter_id).copied(), c.value) else {
            return CardVerdict::Unknown;
        };
        if c.gesture != self.target && !c.negative() {
            return CardVerdict::Unknown;
        }
        let crosses = if at_most { v <= enter } else { v >= enter };
        if c.negative() {
            return if crosses {
                CardVerdict::WouldFire
            } else {
                CardVerdict::Ignored
            };
        }
        // outlier: far from the median of the person's other examples (robust spread)
        let others: Vec<f64> = self
            .take_cards()
            .iter()
            .filter(|o| {
                o.full_id != c.full_id && o.counts() && o.fit_take && o.gesture == self.target
            })
            .filter_map(|o| o.value)
            .collect();
        if others.len() >= 2 {
            let mut s = others.clone();
            s.sort_by(f64::total_cmp);
            let med = s[s.len() / 2];
            let mut dev: Vec<f64> = s.iter().map(|x| (x - med).abs()).collect();
            dev.sort_by(f64::total_cmp);
            let mad = dev[dev.len() / 2];
            let floor = if at_most {
                0.004
            } else if enter < 1.5 {
                0.05
            } else {
                0.008
            };
            if (v - med).abs() > (4.0 * mad).max(floor) && !crosses {
                return CardVerdict::Odd;
            }
        }
        if crosses {
            CardVerdict::Seen
        } else {
            CardVerdict::Missed
        }
    }

    /// One button: check the draft on untouched check takes (the target gesture is always
    /// checked), then commit and activate. Nothing is saved unless the check passes; a
    /// failure comes back in plain words with the one fix that helps.
    pub fn save(&mut self) {
        if self.recording.is_some() {
            self.say("stop the take first");
            return;
        }
        let noun = self.noun();
        let (fp, fneg, cp, cneg) = self.pool_counts();
        let target = self.target.clone();
        let problem = |headline: String, fix, more| SaveOutcome::Problem {
            headline,
            fix,
            more,
        };
        if fp < NEED_FIT.0 || fneg < NEED_FIT.1 {
            self.finish_save(problem(
                format!(
                    "Teach me first: {} more and {} more.",
                    count_of(NEED_FIT.0.saturating_sub(fp), noun),
                    count_of(NEED_FIT.1.saturating_sub(fneg), "near-miss")
                ),
                None,
                (
                    NEED_FIT.0.saturating_sub(fp),
                    NEED_FIT.1.saturating_sub(fneg),
                ),
            ));
            return;
        }
        if !self.pinned && !matches!(self.last_fit, Some(FitOutcome::Candidate { .. })) {
            self.fit();
        }
        match &self.last_fit {
            Some(FitOutcome::ConflictingIntents { .. }) if !self.pinned => {
                self.finish_save(problem(
                    format!("Your {noun} and your other poses look the same to the lab. Try it more clearly, like the demo, or nudge the threshold by hand in Try."),
                    None,
                    (0, 0),
                ));
                return;
            }
            Some(FitOutcome::InsufficientEvidence { reasons, .. }) if !self.pinned => {
                let r = reasons.first().cloned().unwrap_or_default();
                self.finish_save(problem(
                    format!("Not enough to go on yet ({r}). Record a couple more."),
                    None,
                    (1, 1),
                ));
                return;
            }
            _ => {}
        }
        if cp < NEED_CHECK.0 || cneg < NEED_CHECK.1 {
            let more = (
                NEED_CHECK.0.saturating_sub(cp),
                NEED_CHECK.1.saturating_sub(cneg),
            );
            self.finish_save(problem(
                format!("To check it fairly I need fresh takes I haven't tuned on: {} more and {} more.", count_of(more.0, noun), count_of(more.1, "near-miss")),
                Some(SaveFix::RecordChecks),
                more,
            ));
            return;
        }
        self.validate_for(Some(&target));
        let Some((report, validated)) = self.last_validation.clone() else {
            self.finish_save(problem(
                "The check could not run (see the Inspector).".into(),
                None,
                (0, 0),
            ));
            return;
        };
        match (&report.verdict, validated) {
            (Verdict::Passed, Some(_)) => {
                let before = self.store.head().unwrap_or(0);
                self.commit();
                let after = self.store.head().unwrap_or(0);
                if after > before {
                    self.activate_head();
                    self.finish_save(SaveOutcome::Saved { revision: after });
                } else {
                    self.finish_save(problem(
                        "Saving failed (see the Inspector).".into(),
                        None,
                        (0, 0),
                    ));
                }
            }
            (verdict, _) => {
                let g = report.per_gesture.get(target.as_str()).cloned();
                let failed = matches!(verdict, Verdict::Failed(_));
                let retired = if failed {
                    " I set those check takes aside; do 2 fresh ones and a near-miss, then Save."
                } else {
                    ""
                };
                let (headline, fix) = match g {
                    Some(g) if g.false_events > 0 => (
                        format!(
                            "{} counted as a {noun}.{retired}",
                            count_of(g.false_events as usize, "near-miss"),
                        ),
                        Some(SaveFix::Tighten),
                    ),
                    Some(g) if g.missed > 0 => (
                        format!(
                            "{} of {} weren't recognised.{retired}",
                            g.missed,
                            count_of(g.positive_takes, noun)
                        ),
                        Some(SaveFix::Loosen),
                    ),
                    Some(g) if g.duplicate_completions > 0 => (
                        format!("One {noun} counted twice. Do one {noun} per take.{retired}"),
                        Some(SaveFix::RecordChecks),
                    ),
                    _ => {
                        let r = match verdict {
                            Verdict::Failed(r) | Verdict::InsufficientEvidence(r) => r.join("; "),
                            Verdict::Passed => "it changed something no check covers".into(),
                        };
                        (format!("Not saved: {r}"), Some(SaveFix::RecordChecks))
                    }
                };
                let more = if failed { NEED_CHECK } else { (1, 1) };
                self.finish_save(problem(headline, fix, more));
            }
        }
    }

    fn finish_save(&mut self, o: SaveOutcome) {
        match &o {
            SaveOutcome::Saved { revision } => self.say(format!(
                "saved: {} is live for every app (revision {revision})",
                self.noun()
            )),
            SaveOutcome::Problem { headline, .. } => self.say(format!("not saved: {headline}")),
        }
        self.log(
            "save",
            json!({"target": self.target, "outcome": format!("{o:?}")}),
        );
        self.save_outcome = Some(o);
    }

    /// Apply a Save fix that changes the threshold (stricter / more lenient), pinned.
    pub fn apply_fix(&mut self, fix: SaveFix) {
        let (enter_id, exit_id, at_most) = self.target_params();
        let (Some(enter), Some(exit)) = (
            self.draft.get(enter_id).copied(),
            self.draft.get(exit_id).copied(),
        ) else {
            return;
        };
        let width = (exit - enter).abs().max(1e-4);
        // a step of one hysteresis width; the exit keeps its distance from the enter
        let step = match (fix, at_most) {
            (SaveFix::Tighten, true) | (SaveFix::Loosen, false) => -width * 0.5,
            (SaveFix::Loosen, true) | (SaveFix::Tighten, false) => width * 0.5,
            (SaveFix::RecordChecks, _) => return,
        };
        let round = |v: f64| (v * 1e4).round() / 1e4;
        // move exit first when loosening an at-most gate so the pair stays ordered
        if (step > 0.0) == at_most {
            self.set_param(exit_id, round(exit + step));
            self.set_param(enter_id, round(enter + step));
        } else {
            self.set_param(enter_id, round(enter + step));
            self.set_param(exit_id, round(exit + step));
        }
        self.pinned = true;
        self.save_outcome = None;
        self.log(
            "save_fix",
            json!({"fix": format!("{fix:?}"), "enter": enter + step}),
        );
    }

    /// Feed live inputs to an engine running the DRAFT profile; returns the latest frame
    /// with pose evidence. Rebuilt whenever the draft's definition changes.
    pub fn preview_draft(
        &mut self,
        inputs: &[EngineInput],
    ) -> (Option<hand_gestures::RecognitionFrame>, u32) {
        let Some(profile) = self.draft_profile() else {
            return (None, 0);
        };
        let hash = profile.definition_hash().to_string();
        if self.draft_engine.as_ref().is_none_or(|(h, _)| *h != hash) {
            self.draft_engine = Some((hash, Engine::new(profile)));
        }
        let target = self.target.clone();
        let Some((_, engine)) = self.draft_engine.as_mut() else {
            return (None, 0);
        };
        let mut last = None;
        let mut hits = 0;
        for i in inputs {
            if let Ok(f) = engine.push(i.clone()) {
                // a hit: the target gesture completed (pinch, palm-up hold), or for the open
                // hand pose its latch switching on
                hits += f
                    .gestures
                    .iter()
                    .filter(|e| {
                        e.gesture_name == target
                            && e.transition == hand_gestures::GestureTransition::Completed
                    })
                    .count() as u32;
                if target == fit::OPEN_HAND && !f.latches.is_empty() {
                    let on = f.latches.iter().any(|l| {
                        l.pose == hand_gestures::ids::OPEN_HAND
                            && l.latch == hand_gestures::PoseLatch::Active
                    });
                    if on && !self.draft_open_on {
                        hits += 1;
                    }
                    self.draft_open_on = on;
                }
                if !f.poses.is_empty() {
                    last = Some(f);
                }
            }
        }
        (last, hits)
    }
}
