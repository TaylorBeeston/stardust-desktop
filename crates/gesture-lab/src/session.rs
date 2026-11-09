//! CalibrationSession: sole owner of takes-in-progress, labels, splits, draft lifecycle,
//! fit/validation results and the lab preview engine. The UI is a command/view shell.
//!
//! Two engines, both lab-local and with NO action sink:
//! * the take engine: fresh per take with the draft profile; its events are logged next to
//!   the take for replay equality;
//! * the preview engine: continuous display of the explicitly *activated* profile.

use crate::dataset::{self, AnnotationOrigin, IntendedClass};
use crate::fit::{self, FitOutcome, FitPolicy};
use crate::hash::content_hash;
use crate::replay;
use crate::store::{CommitRequest, ProfileStore};
use crate::take::{self, Consent, Partition, PromptCondition, SourceFingerprint, Take, TakeHeader, TakeIntent, TakeWriter};
use crate::validate::{self, AcceptancePolicy, ValidatedCandidate, ValidationReport, Verdict};
use hand_gestures::{Engine, EngineInput, ENGINE_VERSION, FEATURE_ALGORITHM_VERSION, GestureEvent, ParameterId, Profile, RecognitionFrame, SampleTime};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeKind {
    FitPinch,
    FitNegative,
    HeldOutPinch,
    HeldOutNegative,
}
impl TakeKind {
    fn intent(self) -> (TakeIntent, Partition, PromptCondition) {
        let pinch = |d: &str| TakeIntent { gesture: "index_pinch".into(), expected_count: 1, description: d.into() };
        let neg = |d: &str| TakeIntent { gesture: "none".into(), expected_count: 0, description: d.into() };
        match self {
            TakeKind::FitPinch => (pinch("one natural index pinch"), Partition::Fit, PromptCondition::NaturalNoCue),
            TakeKind::FitNegative => (neg("rest / near-miss / ordinary movement, no pinch intended"), Partition::Fit, PromptCondition::NaturalNoCue),
            TakeKind::HeldOutPinch => (pinch("one natural index pinch (held-out, no cue)"), Partition::SealedValidation, PromptCondition::ValidationNoCue),
            TakeKind::HeldOutNegative => (neg("no pinch intended (held-out, no cue)"), Partition::SealedValidation, PromptCondition::ValidationNoCue),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            TakeKind::FitPinch => "fit pinch",
            TakeKind::FitNegative => "fit negative",
            TakeKind::HeldOutPinch => "held-out pinch",
            TakeKind::HeldOutNegative => "held-out negative",
        }
    }
}

struct Recording {
    writer: TakeWriter,
    engine: Engine,
    kind: TakeKind,
    completions: u32,
}

pub struct CalibrationSession {
    data: PathBuf,
    user: String,
    session_id: String,
    source: SourceFingerprint,
    store: ProfileStore,
    draft: BTreeMap<String, f64>,
    draft_problem: Option<String>,
    preview: Engine,
    recording: Option<Recording>,
    take_seq: u32,
    last_fit: Option<FitOutcome>,
    last_validation: Option<(ValidationReport, Option<ValidatedCandidate>)>,
    pub messages: Vec<String>,
    preview_events: Vec<GestureEvent>,
    /// Review rows are derived from disk; rebuilt only after take/label/split changes.
    review_cache: std::cell::RefCell<Option<Vec<String>>>,
}

fn values_of(p: &Profile) -> BTreeMap<String, f64> {
    p.values().iter().map(|(k, v)| (k.0.clone(), *v)).collect()
}

impl CalibrationSession {
    pub fn open(data: &Path, user: &str, session_id: &str, source: SourceFingerprint) -> Result<Self, String> {
        let store = ProfileStore::open(data, user).map_err(|e| e.to_string())?;
        let (head, head_rev) = store.load_head_profile().map_err(|e| e.to_string())?;
        let active = match store.active() {
            Some(a) => store.revision(a.revision).ok().and_then(|r| replay::profile_of(&r.values, a.revision).ok()).unwrap_or_else(|| head.clone()),
            None => Profile::starter(),
        };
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
            preview: Engine::new(active),
            recording: None,
            take_seq,
            last_fit: None,
            last_validation: None,
            messages: Vec::new(),
            preview_events: Vec::new(),
            review_cache: std::cell::RefCell::new(None),
        };
        s.revalidate_draft();
        let preview = (s.preview.profile().revision(), s.preview.profile().definition_hash().to_string());
        let draft_hash = s.draft_profile().map(|p| p.definition_hash().to_string());
        let active = s.store.active().map(|a| a.revision);
        s.log("session_open", json!({"head": head_rev, "head_hash": head.definition_hash(), "active": active, "preview_revision": preview.0, "preview_hash": preview.1, "draft_hash": draft_hash, "data_dir": data, "takes": take_seq}));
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
    pub fn preview_profile(&self) -> &Profile {
        self.preview.profile()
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
        self.recording.as_ref().map(|r| (r.kind, r.writer.n_observed(), r.completions))
    }
    pub fn last_fit(&self) -> Option<&FitOutcome> {
        self.last_fit.as_ref()
    }
    pub fn last_validation(&self) -> Option<&ValidationReport> {
        self.last_validation.as_ref().map(|(r, _)| r)
    }
    pub fn preview_events(&self) -> &[GestureEvent] {
        &self.preview_events
    }

    fn revalidate_draft(&mut self) {
        self.draft_problem = replay::profile_of(&self.draft, 0).err();
    }

    /// Feed one adapter batch. Invalid inputs are rejected by the engines and counted.
    pub fn ingest(&mut self, inputs: &[EngineInput]) -> Vec<RecognitionFrame> {
        let mut frames = Vec::new();
        for i in inputs {
            if let Some(rec) = &mut self.recording {
                match rec.engine.push(i.clone()) {
                    Ok(f) => {
                        rec.completions += f.gestures.iter().filter(|e| e.gesture_name == "index_pinch" && e.transition == hand_gestures::GestureTransition::Completed).count() as u32;
                        // exact duplicates changed nothing in the engine; don't record them
                        if !f.duplicate {
                            if let Err(e) = rec.writer.push(i, &f.gestures) {
                                tracing::warn!("take write failed: {e}");
                            }
                        }
                    }
                    Err(e) => tracing::debug!("take engine rejected input: {e}"),
                }
            }
            match self.preview.push(i.clone()) {
                Ok(f) => {
                    for e in &f.gestures {
                        tracing::info!(target: "gesture_lab", "LAB_EVENT {}", json!({"event": "preview_gesture", "detail": {"gesture": e.gesture_name, "transition": crate::codec::transition_name(e.transition), "epoch": e.recognition_epoch.0, "profile_revision": e.profile_revision, "definition_hash": e.definition_hash, "instance": e.instance}}));
                    }
                    self.preview_events.extend(f.gestures.iter().cloned());
                    if self.preview_events.len() > 64 {
                        let n = self.preview_events.len() - 64;
                        self.preview_events.drain(0..n);
                    }
                    frames.push(f);
                }
                Err(e) => tracing::debug!("preview rejected input: {e}"),
            }
        }
        frames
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
        let (intent, partition, prompt) = kind.intent();
        let header = TakeHeader {
            schema: take::TAKE_SCHEMA.into(),
            take_id: take_id.clone(),
            session_id: self.session_id.clone(),
            user_key: self.user.clone(),
            created_unix_ms: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0),
            intent,
            requested_partition: partition,
            prompt,
            consent: Consent { purpose: "local gesture calibration".into(), retention: "until deleted by the user".into(), camera_images: false, upload: false },
            source: self.source.clone(),
            profile_values: values_of(&profile),
            profile_definition_hash: profile.definition_hash().into(),
            profile_revision: profile.revision(),
            feature_version: FEATURE_ALGORITHM_VERSION.into(),
            engine_version: ENGINE_VERSION.into(),
            lineage_root: take_id.clone(),
            parent: None,
        };
        match TakeWriter::create(&self.data, header) {
            Ok(writer) => {
                self.recording = Some(Recording { writer, engine: Engine::new(profile), kind, completions: 0 });
                self.say(format!("recording {take_id} ({})", kind.label()));
                self.log("take_begin", json!({"take": take_id, "kind": kind.label()}));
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
        match rec.writer.seal() {
            Ok(seal) => {
                let intended = if header.intent.expected_count > 0 {
                    IntendedClass::Gesture { gesture: header.intent.gesture.clone(), count: header.intent.expected_count }
                } else {
                    IntendedClass::Negative { description: header.intent.description.clone() }
                };
                let _ = dataset::add_annotation(&self.data, &header.take_id, intended, AnnotationOrigin::PromptSuggested, header.prompt.clone(), "from the take button the person chose; not yet confirmed");
                let _ = dataset::assign(&self.data, &header.take_id, header.requested_partition.clone(), &header.lineage_root, "requested at capture");
                self.say(format!("sealed {} ({} obs, {:.1}s valid) — review, then Confirm labels", header.take_id, seal.n_observed, seal.valid_observation_ms / 1e3));
                self.log("take_sealed", json!({"take": header.take_id, "n_inputs": seal.n_inputs, "n_observed": seal.n_observed, "live_completions": completions, "inputs_hash": seal.inputs_hash, "live_events_hash": seal.live_events_hash}));
            }
            Err(e) => self.say(format!("seal failed: {e}")),
        }
    }

    fn sealed_headers(&self) -> Vec<(TakeHeader, String)> {
        take::list_takes(&self.data).into_iter().filter_map(|id| take::load_take(&self.data, &id).ok()).map(|t| (t.header, t.seal.inputs_hash)).collect()
    }

    /// Per-take review rows: id, kind, latest label state, observed gap minimum.
    pub fn review(&self) -> Vec<String> {
        if let Some(r) = self.review_cache.borrow().as_ref() {
            return r.clone();
        }
        let rows = self.review_uncached();
        *self.review_cache.borrow_mut() = Some(rows.clone());
        rows
    }
    fn invalidate(&self) {
        *self.review_cache.borrow_mut() = None;
    }
    fn review_uncached(&self) -> Vec<String> {
        let mut rows = Vec::new();
        for id in take::list_takes(&self.data).iter().rev().take(8) {
            let Ok(t) = take::load_take(&self.data, id) else { continue };
            let label = match dataset::latest_annotation(&self.data, id) {
                Some(a) => match (&a.origin, &a.intended) {
                    (_, IntendedClass::Exclude { .. }) => "EXCLUDED".to_string(),
                    (AnnotationOrigin::UserConfirmed { .. }, _) => "confirmed".to_string(),
                    _ => "UNCONFIRMED".to_string(),
                },
                None => "unlabelled".into(),
            };
            let part = dataset::latest_assignment(&self.data, id).map(|a| format!("{:?}", a.partition)).unwrap_or_default();
            let g = fit::gap_summary(&t, "");
            let completions = t.live_events.iter().filter(|e| e.gesture == "index_pinch" && e.transition == "completed").count();
            rows.push(format!(
                "{}  {} [{}] {}  min gap {}  live pinch completions {}",
                id.split('-').take(2).collect::<Vec<_>>().join("-"),
                t.header.intent.description.split(' ').take(3).collect::<Vec<_>>().join(" "),
                part,
                label,
                g.min_gap_m.map(|m| format!("{:.1} mm", m * 1e3)).unwrap_or_else(|| "unknown".into()),
                completions
            ));
        }
        rows
    }

    /// Explicit human confirmation of every prompt-suggested label currently shown.
    pub fn confirm_labels(&mut self) {
        self.invalidate();
        let mut n = 0;
        for id in take::list_takes(&self.data) {
            if let Some(a) = dataset::latest_annotation(&self.data, &id) {
                if a.origin == AnnotationOrigin::PromptSuggested {
                    let _ = dataset::add_annotation(&self.data, &id, a.intended.clone(), AnnotationOrigin::UserConfirmed { annotator: self.user.clone() }, a.prompt.clone(), "confirmed in lab review");
                    n += 1;
                }
            }
        }
        self.say(format!("confirmed {n} label(s)"));
        self.log("labels_confirmed", json!({"count": n}));
    }

    pub fn exclude_last(&mut self, reason: &str) {
        self.invalidate();
        let Some(id) = take::list_takes(&self.data).pop() else { return };
        let prompt = dataset::latest_annotation(&self.data, &id).map(|a| a.prompt).unwrap_or(PromptCondition::NaturalNoCue);
        let _ = dataset::add_annotation(&self.data, &id, IntendedClass::Exclude { reason: reason.into() }, AnnotationOrigin::UserConfirmed { annotator: self.user.clone() }, prompt, reason);
        self.say(format!("excluded {id}: {reason}"));
        self.log("take_excluded", json!({"take": id, "reason": reason}));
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
        let out = fit::fit_pinch(&ds, &baseline, &FitPolicy::default(), &self.loader());
        match out {
            Ok(o) => {
                match &o {
                    FitOutcome::Candidate { values, changed, .. } => {
                        self.draft = values.clone();
                        self.revalidate_draft();
                        let _ = self.store.save_draft(&self.draft);
                        self.last_validation = None;
                        let c: Vec<String> = changed.iter().map(|(k, a, b)| format!("{} {:.1}→{:.1} mm", k.rsplit('.').next().unwrap_or(k), a * 1e3, b * 1e3)).collect();
                        self.say(format!("fit candidate → draft: {}", c.join(", ")));
                    }
                    FitOutcome::InsufficientEvidence { reasons, .. } => self.say(format!("insufficient evidence: {}", reasons.join("; "))),
                    FitOutcome::Unobservable { takes } => self.say(format!("gap unobservable in {}", takes.join(", "))),
                    FitOutcome::ConflictingIntents { detail, .. } => self.say(format!("conflicting intents: {detail}")),
                }
                self.log("fit", serde_json::to_value(&o).unwrap_or_default());
                let _ = std::fs::create_dir_all(self.data.join("reports"));
                let _ = std::fs::write(self.data.join("reports").join(format!("fit-{}.json", ds.manifest().hash.replace(':', "-"))), serde_json::to_string_pretty(&o).unwrap_or_default());
                self.last_fit = Some(o);
            }
            Err(e) => self.say(format!("fit failed: {e}")),
        }
    }

    pub fn validate(&mut self) {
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
        let res = validate::validate(&candidate, &ds, &self.source, &AcceptancePolicy::default(), &viewed, &self.loader());
        match res {
            Ok((report, validated)) => {
                let bytes = serde_json::to_vec_pretty(&report).unwrap_or_default();
                let rid = content_hash(&bytes).replace(':', "-");
                let _ = std::fs::create_dir_all(self.data.join("reports"));
                let _ = std::fs::write(self.data.join("reports").join(format!("validation-{rid}.json")), &bytes);
                match &report.verdict {
                    Verdict::Passed => self.say(format!(
                        "validation PASSED: {}/{} held-out pinches, {} false in {:.1}s negatives",
                        report.recalled, report.positive_takes, report.false_events, report.negative_valid_ms / 1e3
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
            .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("validation-"))).collect())
            .unwrap_or_default();
        files.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
        let mut out = BTreeMap::new();
        for f in files {
            let Ok(r) = std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<ValidationReport>(&t).map_err(|e| e.to_string())) else { continue };
            for t in &r.per_take {
                out.entry(t.take_id.clone()).or_insert_with(|| r.candidate_definition_hash.clone());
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
        self.log("source", json!({"declared_source": source.declared_source, "family": source.source_family}));
        self.source = source;
    }
    pub fn source(&self) -> &SourceFingerprint {
        &self.source
    }

    /// Commit requires a passing validation of exactly the current draft.
    pub fn commit(&mut self) {
        let draft_hash = self.draft_profile().map(|p| p.definition_hash().to_string());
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
        match self.store.commit(head, CommitRequest::Candidate(&v), &self.source) {
            Ok(r) => {
                self.say(format!("committed revision {} (parent {:?}); NOT active until you press Activate", r.revision, r.parent));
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
                self.say(format!("undo: revision {} restores {:?}; draft reset to it; activate to use", r.revision, r.kind));
                self.log("undo", json!({"revision": r.revision, "kind": r.kind}));
            }
            Err(e) => self.say(format!("nothing to undo ({e})")),
        }
    }

    /// Separate, deliberate activation in the lab preview only. Cancels, bumps the epoch and
    /// waits for valid neutral; already-held poses do not fire.
    pub fn activate_head(&mut self, at: SampleTime) {
        let Ok((p, rev)) = self.store.load_head_profile() else { return };
        if rev == 0 {
            self.say("no committed revision to activate");
            return;
        }
        match self.preview.replace_profile(p, at) {
            Ok(f) => {
                self.preview_events.extend(f.gestures);
                let _ = self.store.activate(rev, "gesture-lab-preview");
                self.say(format!("activated revision {rev} in lab preview (awaiting neutral)"));
                self.log("activate", json!({"revision": rev, "epoch": self.preview.recognition_epoch().0}));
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
    pub fn dial_released(&mut self, id: &str) {
        let v = self.draft.get(id).copied().unwrap_or_default();
        self.log("draft_param", json!({"id": id, "value": v, "valid": self.draft_problem.is_none(), "problem": self.draft_problem}));
    }

    /// A/B on Development + Fit takes (never sealed ones): pinch completions per take.
    pub fn audition(&self) -> Vec<(String, usize, usize)> {
        let (Some(draft), Ok((head, _))) = (self.draft_profile(), self.store.load_head_profile()) else { return vec![] };
        let mut out = Vec::new();
        for id in take::list_takes(&self.data) {
            let part = dataset::latest_assignment(&self.data, &id).map(|a| a.partition);
            if part == Some(Partition::SealedValidation) {
                continue;
            }
            let Ok(t) = take::load_take(&self.data, &id) else { continue };
            let count = |p: &Profile| replay::replay(&t, p).map(|ev| ev.iter().filter(|e| e.gesture == "index_pinch" && e.transition == "completed").count()).unwrap_or(0);
            out.push((id, count(&head), count(&draft)));
        }
        out
    }
}
