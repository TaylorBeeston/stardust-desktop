//! gesture-lab — io.github.TaylorBeeston.GestureLab
//!
//!   gesture-lab ui                 Stardust calibration/tuning lab (asteroids client)
//!   gesture-lab inspect            read-only dump of takes, labels, splits, profiles (JSON)
//!   gesture-lab replay [--take ID] replay takes with the same Engine; compare to live logs
//!   gesture-lab version
//!
//! The lab has no action sink, never captures input and never changes other clients.

#![allow(
    clippy::mutable_key_type,
    reason = "InputMethod (a gluon Ref proxy) hashes by its stable ref identity; molecules keys its InputQueue map the same way"
)]

use gesture_lab::dataset::{self, AnnotationOrigin, IntendedClass};
use gesture_lab::fit::FitOutcome;
use gesture_lab::session::CalibrationSession;
use gesture_lab::take::{self, Metadata};
use gesture_lab::validate::Verdict;
use gesture_lab::{APP_ID, replay};
use glam::{Quat, Vec3};
use hand_gestures::*;
use serde::{Deserialize, Serialize};
use stardust_gestures::{GestureObserver, GestureRecognizer, ProfileStatus, UpTracker};
use stardust_xr_asteroids::{
    ClientState, Component, ComponentCreateInfo, Context, CustomElement as _, Element, Entity,
    Inners, Migrate, Reify, Tasker, Transformable as _,
    elements::{Lines as LinesEl, Model, Spatial as SpatialEl, Text},
};
use stardust_xr_fusion::{client::FrameInfo, fields::Shape, spatial::Transform};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

mod ui;
use ui::elements::{Feel, LabDial, PokeButton, follow};
use ui::layout::{self, Cmd, Step, View};
use ui::theme::*;
use ui::views;

const GIT_REV: &str = match option_env!("GESTURE_LAB_GIT_REV") {
    Some(v) => v,
    None => "unknown",
};

/// Inspector wrap widths (characters) and line budgets for the two wings.
const WING_WRAP: usize = 46;
const WING_LINES_L: usize = 22;
const WING_LINES_R: usize = 11;

/// Break lines longer than `width` characters at spaces; continuations are indented.
fn wrap(text: &str, width: usize) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    for line in text.lines() {
        let mut rest = line;
        let mut first = true;
        loop {
            let limit = if first { width } else { width - 4 };
            let prefix = if first { "" } else { "    " };
            if rest.chars().count() <= limit {
                out.push_str(prefix);
                out.push_str(rest);
                out.push('\n');
                break;
            }
            let cut_byte = rest
                .char_indices()
                .nth(limit)
                .map(|(i, _)| i)
                .unwrap_or(rest.len());
            let at = rest[..cut_byte]
                .rfind(' ')
                .filter(|&i| i > limit / 3)
                .unwrap_or(cut_byte);
            out.push_str(prefix);
            out.push_str(rest[..at].trim_end());
            out.push('\n');
            rest = rest[at..].trim_start();
            first = false;
        }
    }
    out.pop();
    out
}

/// Keep a text column above the buttons: at most `max` lines, then say what was cut.
fn clip_lines(text: String, max: usize) -> String {
    let n = text.lines().count();
    if n <= max {
        return text;
    }
    let mut out: Vec<&str> = text.lines().take(max - 1).collect();
    let note = format!("… {} more line(s): `gesture-lab inspect`", n - (max - 1));
    out.push(&note);
    out.join("\n")
}

/// Unrounded dial values. A dial integrates small per-frame angle deltas onto the value it
/// is given; handing it back the *rounded* stored parameter swallows any turn slower than one
/// rounding step per frame (a smooth hand turn: ~0.04 mm/frame vs 0.1 mm steps). So each dial
/// keeps its own unrounded value while that still rounds to what is stored.
#[derive(Default)]
struct DialMemory(std::collections::BTreeMap<&'static str, f32>);
impl DialMemory {
    fn current(&self, id: &'static str, stored: f32, step: f32) -> f32 {
        match self.0.get(id) {
            Some(&raw) if (quantize(raw, step) - stored).abs() < step * 0.5 => raw,
            _ => stored,
        }
    }
    fn set(&mut self, id: &'static str, raw: f32) {
        self.0.insert(id, raw);
    }
}
fn quantize(v: f32, step: f32) -> f32 {
    (v / step).round() * step
}
const STEP_PINCH_MM: f32 = 0.1;
const STEP_MS: f32 = 1.0;

/// Wall time of `GestureRecognizer::update` per frame, split by whether hands were routed.
#[derive(Default)]
struct Perf {
    with_hands: Vec<u64>,
    without: Vec<u64>,
}
impl Perf {
    const WINDOW: usize = 600;
    fn record(&mut self, dt: std::time::Duration, methods: usize) {
        let v = if methods > 0 {
            &mut self.with_hands
        } else {
            &mut self.without
        };
        v.push(dt.as_nanos() as u64);
        if self.with_hands.len() + self.without.len() >= Self::WINDOW {
            let stats = |v: &mut Vec<u64>| {
                v.sort_unstable();
                let p = |q: f64| {
                    v.get(((v.len().max(1) - 1) as f64 * q) as usize)
                        .copied()
                        .unwrap_or(0) as f64
                        / 1e3
                };
                serde_json::json!({"frames": v.len(), "p50_us": p(0.5), "p99_us": p(0.99), "max_us": p(1.0)})
            };
            tracing::info!(target: "gesture_lab", "LAB_EVENT {}", serde_json::json!({"event": "perf", "detail": {"what": "GestureRecognizer::update (adapter + core)", "with_hands": stats(&mut self.with_hands), "no_hands": stats(&mut self.without)}}));
            self.with_hands.clear();
            self.without.clear();
        }
    }
}

/// UI-only state: navigation, how controls are being touched, eased animation values.
struct UiState {
    step: Step,
    inspector: bool,
    feel: HashMap<&'static str, Feel>,
    hover: HashMap<&'static str, f32>,
    push: HashMap<&'static str, f32>,
    gate: Option<views::Gate>,
    needle: f32,
    start: Instant,
    now: f32,
    last_frame: Option<Instant>,
    celebrate: Option<(f32, bool)>,
    layout_sig: String,
    layout_last: Option<(View, Vec<layout::Ctl>)>,
    layout_seq: u64,
    meshes: HashMap<String, PathBuf>,
    cam: Vec3,
    /// lab-side cost per frame: scene build in reify (ns)
    reify_ns: Vec<u64>,
    cpu_mark: Option<(u64, u64)>,
    /// frames seen from the server; meshes are placed only after a few (see reify)
    server_frames: u64,
    /// the take being recorded was started from Teach (Stop finishes it the guided way)
    guided_rec: bool,
    /// the Done card is open
    done_open: bool,
    /// Try: when the draft last recognised the target (for a short flash)
    try_flash: Option<f32>,
}

struct Runtime {
    dials: DialMemory,
    session: CalibrationSession,
    /// Dogfood: the same add-on recognizer every client uses, reading the shared profile.
    recognizer: GestureRecognizer,
    profile_status: ProfileStatus,
    preview_events: Vec<GestureEvent>,
    last: Option<RecognitionFrame>,
    hands: Vec<Vec<[f32; 3]>>,
    frames: u64,
    /// Throttled copy of the evidence text (the server re-meshes text on every change).
    evidence_shown: String,
    session_shown: String,
    up: Option<[f32; 3]>,
    /// Recognizer cost in the real renderer (adapter + core), logged as LAB_EVENT perf.
    perf: Perf,
    source_generation: Option<u64>,
    ui: UiState,
    /// latest frame of the session's DRAFT engine (what Try shows)
    draft_last: Option<RecognitionFrame>,
    /// Try: how many times the draft recognised the target since entering Try
    try_hits: u32,
    /// the demo ghost being played (its gesture) and since when, for the log and the loop
    demo: Option<(String, f32)>,
    play: ui::play::Playground,
}

#[derive(Default, Serialize, Deserialize)]
struct Lab {
    #[serde(skip)]
    rt: Option<Mutex<Runtime>>,
}
impl Migrate for Lab {
    type Old = Self;
}

fn target_pose(target: &str) -> &'static str {
    match target {
        "palm_up_hold" => "palm_up",
        "open_hand" => "open_hand",
        _ => "index_pinch",
    }
}

impl Runtime {
    fn view(&self) -> View {
        View {
            step: self.ui.step,
            inspector: self.ui.inspector,
            target: self.session.target().to_string(),
            recording: self.session.recording().is_some(),
            ranges_pending: self.session.pending_ranges().is_some(),
            ghost_on: self.session.guidance().mode != gesture_lab::guidance::GuidanceMode::Off,
            chips: self
                .chip_cards()
                .iter()
                .map(|c| self.discardable(c))
                .collect(),
            pinned: self.session.pinned(),
            save: match self.session.save_outcome() {
                None => layout::SaveState::NotTried,
                Some(gesture_lab::session::SaveOutcome::Saved { .. }) => layout::SaveState::Saved,
                Some(gesture_lab::session::SaveOutcome::Problem { fix, .. }) => {
                    layout::SaveState::Problem(*fix)
                }
            },
            done_open: self.ui.done_open,
        }
    }
    /// The takes Teach shows as chips: the newest six for the current target (its examples
    /// and every near-miss), newest first.
    fn chip_cards(&self) -> Vec<gesture_lab::session::TakeCard> {
        let t = self.session.target().to_string();
        self.session
            .take_cards()
            .into_iter()
            .filter(|c| c.gesture == t || c.negative())
            .take(6)
            .collect()
    }
    fn discardable(&self, c: &gesture_lab::session::TakeCard) -> bool {
        c.counts() && (c.fit_take || c.tracking_dropout)
    }
    /// Which steps are done, and the first one that isn't.
    fn progress(&self) -> ([bool; 5], Option<Step>) {
        use gesture_lab::session::{NEED_CHECK, NEED_FIT, SaveOutcome};
        let s = &self.session;
        let (fp, fneg, cp, cneg) = s.pool_counts();
        let saved = matches!(s.save_outcome(), Some(SaveOutcome::Saved { .. }));
        let done = [
            fp + fneg + cp + cneg > 0 || self.ui.step != Step::Pick,
            saved
                || (fp >= NEED_FIT.0
                    && fneg >= NEED_FIT.1
                    && cp >= NEED_CHECK.0
                    && cneg >= NEED_CHECK.1),
            saved || s.pinned() || matches!(s.last_fit(), Some(FitOutcome::Candidate { .. })),
            saved,
            self.play.all_done(),
        ];
        let next = Step::ALL
            .iter()
            .zip(done)
            .find(|(_, d)| !d)
            .map(|(s, _)| *s);
        (done, next)
    }
    fn refresh_text(&mut self) {
        self.evidence_shown = clip_lines(wrap(&evidence_text(self), WING_WRAP), WING_LINES_L);
        self.session_shown = clip_lines(wrap(&session_text(self), WING_WRAP), WING_LINES_R);
    }
}

impl Lab {
    fn with<R>(&self, f: impl FnOnce(&mut Runtime) -> R) -> Option<R> {
        self.rt.as_ref().map(|m| f(&mut m.lock().unwrap()))
    }
    fn with_mut<R>(&mut self, f: impl FnOnce(&mut Runtime) -> R) -> Option<R> {
        self.rt.as_mut().map(|m| f(m.get_mut().unwrap()))
    }
    fn feel(&mut self, id: &'static str, f: Feel) {
        self.with_mut(|rt| {
            // verification hook: drives press only once the control itself reports a hover,
            // which is what molecules needs before it accepts a press (at any frame rate)
            if f.hover && !rt.ui.feel.get(id).is_some_and(|p| p.hover) {
                tracing::info!(target: "gesture_lab", "UI_HOVER \"{id}\"");
            }
            rt.ui.feel.insert(id, f);
        });
    }
    fn run(&mut self, cmd: Cmd) {
        tracing::info!(target: "gesture_lab", "UI_PRESSED {:?}", cmd);
        self.with_mut(|rt| {
            let before_active = rt.session.store().active().map(|a| a.revision);
            let s = &mut rt.session;
            match cmd {
                Cmd::Rec(k) => {
                    rt.ui.guided_rec = false;
                    s.begin_take(k)
                }
                Cmd::GuidedRec { near_miss } => {
                    rt.ui.guided_rec = true;
                    s.begin_guided_take(near_miss)
                }
                Cmd::Stop if rt.ui.guided_rec => {
                    rt.ui.guided_rec = false;
                    s.end_guided_take()
                }
                Cmd::Stop => s.end_take(),
                Cmd::Discard(slot) => {
                    let id = rt.chip_cards().get(slot).map(|c| c.full_id.clone());
                    if let Some(id) = id {
                        rt.session.discard_take(&id);
                    }
                }
                Cmd::Refit => s.refit(),
                Cmd::Save => s.save(),
                Cmd::Fix(f) => {
                    s.apply_fix(f);
                    // a failed Save always set its check takes aside, so the next thing to do
                    // is record fresh ones: go where they are recorded
                    rt.ui.step = Step::Teach;
                }
                Cmd::PlayReset => rt.play.reset(),
                Cmd::Done => rt.ui.done_open = true,
                Cmd::DoneBack => rt.ui.done_open = false,
                Cmd::Close => {
                    if s.recording().is_some() {
                        s.end_take();
                    }
                    tracing::info!(target: "gesture_lab", "LAB_EVENT {}", serde_json::json!({"event": "closed", "detail": {"by": "Close lab"}}));
                    std::process::exit(0);
                }
                Cmd::Confirm => s.confirm_labels(),
                Cmd::Exclude => s.exclude_last("excluded in review"),
                Cmd::Fit => s.fit(),
                Cmd::Validate => s.validate(),
                Cmd::Commit => s.commit(),
                Cmd::Undo => s.undo(),
                Cmd::Activate => s.activate_head(),
                Cmd::Guidance => s.cycle_guidance(),
                Cmd::SetTarget(t) => s.set_target(t),
                Cmd::SuggestRanges => s.suggest_ranges(),
                Cmd::NextRange => s.select_next_range(),
                Cmd::DeleteLast => s.delete_last(),
                Cmd::Export => s.export_takes(),
                Cmd::Goto(step) => {
                    if step == Step::Try && rt.ui.step != Step::Try {
                        rt.try_hits = 0;
                    }
                    rt.ui.step = step
                }
                Cmd::Inspector => rt.ui.inspector = !rt.ui.inspector,
            }
            // a light celebration, once, when a fit validates or a profile goes live
            let now = rt.ui.now;
            match cmd {
                Cmd::Validate if rt.session.last_validation().is_some_and(|r| r.verdict == Verdict::Passed) => rt.ui.celebrate = Some((now, false)),
                Cmd::Save if matches!(rt.session.save_outcome(), Some(gesture_lab::session::SaveOutcome::Saved { .. })) => rt.ui.celebrate = Some((now, true)),
                Cmd::Activate => {
                    let a = rt.session.store().active().map(|a| a.revision);
                    if a.is_some() && a != before_active || a.is_some() && a == rt.session.store().head().ok() {
                        rt.ui.celebrate = Some((now, true));
                    }
                }
                _ => {}
            }
            if let Cmd::Goto(step) = cmd {
                tracing::info!(target: "gesture_lab", "LAB_EVENT {}", serde_json::json!({"event": "ui_step", "detail": {"step": step.name()}}));
            }
            rt.refresh_text();
        });
    }
    fn observe(
        &mut self,
        snaps: &std::collections::HashMap<
            stardust_xr_fusion::suis::InputMethod,
            std::sync::Arc<stardust_xr_molecules::input_action::InputSnapshot>,
        >,
        info: &FrameInfo,
        up: Option<[f32; 3]>,
    ) {
        self.with_mut(|rt| {
            rt.recognizer.set_up(up);
            rt.up = up;
            rt.hands = snaps
                .values()
                .filter_map(|s| match s.input() {
                    stardust_xr_fusion::suis::InputDataType::Hand { data: h } => {
                        let p = |j: &stardust_xr_fusion::suis::Joint| [j.pose.position.x, j.pose.position.y, j.pose.position.z];
                        let mut pts = vec![p(&h.wrist), p(&h.palm)];
                        pts.extend([p(&h.thumb.metacarpal), p(&h.thumb.proximal), p(&h.thumb.distal), p(&h.thumb.tip)]);
                        for f in [&h.index, &h.middle, &h.ring, &h.little] {
                            pts.extend([p(&f.metacarpal), p(&f.proximal), p(&f.intermediate), p(&f.distal), p(&f.tip)]);
                        }
                        Some(pts)
                    }
                    _ => None,
                })
                .collect();
            let size = rt.hands.first().map(|h| {
                let d = [h[15][0] - h[1][0], h[15][1] - h[1][1], h[15][2] - h[1][2]];
                (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
            });
            rt.session.set_live_hand_size(size);
            let t0 = std::time::Instant::now();
            let upd = rt.recognizer.update(snaps.iter().map(|(m, s)| (m, s.as_ref())), info.predicted_display_time);
            rt.perf.record(t0.elapsed(), snaps.len());
            let generation = rt.recognizer.adapter().fingerprint_generation();
            if rt.source_generation != Some(generation) {
                rt.source_generation = Some(generation);
                rt.session.set_source(rt.recognizer.adapter().observed_fingerprint());
            }
            rt.session.ingest(&upd.inputs);
            let (f, hits) = rt.session.preview_draft(&upd.inputs);
            if let Some(f) = f {
                rt.draft_last = Some(f);
            } else if rt.hands.is_empty() {
                rt.draft_last = None;
            }
            if hits > 0 && rt.ui.step == Step::Try {
                rt.try_hits += hits;
                rt.ui.try_flash = Some(rt.ui.now);
                tracing::info!(target: "gesture_lab", "LAB_EVENT {}", serde_json::json!({"event": "try_hit", "detail": {"target": rt.session.target(), "total": rt.try_hits}}));
            }
            for e in &upd.events {
                tracing::info!(target: "gesture_lab", "LAB_EVENT {}", serde_json::json!({"event": "preview_gesture", "detail": {"gesture": e.gesture_name, "transition": gesture_lab::codec::transition_name(e.transition), "epoch": e.recognition_epoch.0, "profile_revision": e.profile_revision, "definition_hash": e.definition_hash, "instance": e.instance}}));
            }
            rt.preview_events.extend(upd.events);
            if rt.preview_events.len() > 64 {
                let n = rt.preview_events.len() - 64;
                rt.preview_events.drain(0..n);
            }
            if let Some(st) = upd.status {
                let (rev, hash) = match &st {
                    ProfileStatus::Active { revision, definition_hash, .. } => (Some(*revision), Some(definition_hash.clone())),
                    _ => (None, None),
                };
                tracing::info!(target: "gesture_lab", "LAB_EVENT {}", serde_json::json!({"event": "profile_status", "detail": {"status": st.short(), "revision": rev, "definition_hash": hash, "engine_hash": rt.recognizer.core().profile().definition_hash()}}));
                rt.profile_status = st;
            }
            if let Some(f) = upd.frames.into_iter().rev().find(|f| !f.poses.is_empty()) {
                rt.last = Some(f);
            } else if rt.hands.is_empty() {
                rt.last = None;
            }
            rt.frames += 1;
            // numbers shown as text change at most ~10×/s (text re-meshes on every change);
            // the needle eases every frame between updates
            if rt.frames % 6 == 1 {
                rt.ui.gate = live_gate(rt);
            }
            if rt.frames % 20 == 1 {
                rt.refresh_text();
            }
        });
    }
}

/// The target pose's most limiting gate in the latest frame, for the live meter.
fn live_gate(rt: &Runtime) -> Option<views::Gate> {
    // Try shows what the DRAFT being tuned detects; elsewhere the active profile
    let f = if rt.ui.step == Step::Try {
        rt.draft_last.as_ref()?
    } else {
        rt.last.as_ref()?
    };
    let pose = target_pose(rt.session.target());
    let pf = f.poses.first()?;
    let ev = pf.evidence.iter().find(|e| e.name == pose)?;
    let g = ev.gates.iter().min_by(|a, b| {
        let k = |g: &&GateEvidence| g.margin_to_enter.known().unwrap_or(f32::MAX);
        k(a).total_cmp(&k(b))
    })?;
    let active = f
        .latches
        .iter()
        .any(|l| l.track == pf.track && l.pose == ev.pose && l.latch == PoseLatch::Active);
    Some(views::Gate {
        label: g.feature.label(),
        value: g.observed.value.known(),
        enter: g.enter,
        exit: g.exit,
        at_most: g.direction == Direction::AtMost,
        metres: g.feature.unit() == Unit::Metres,
        active,
    })
}

/// Observer from the stardust-gestures add-on on the observation field: never captures,
/// advertises the observe-only marker; sees only hands routed to this field.
#[derive(Debug, Clone, Copy)]
struct HandObserver;
impl Component<Lab> for HandObserver {
    type Inner = (GestureObserver, UpTracker);
    type Error = stardust_xr_fusion::Error;
    async fn create_inner(
        &self,
        context: &Context,
        info: ComponentCreateInfo<'_>,
    ) -> Result<Self::Inner, Self::Error> {
        let observer = GestureObserver::new(
            &context.stardust_client,
            info.spatial.clone(),
            info.field.clone(),
            info.parent_space.clone(),
        )
        .await?;
        // gravity-aware up: the stage's +Y expressed in the observer's reference space
        let up = UpTracker::new(info.parent_space.clone()).await;
        tracing::info!(target: "gesture_lab", "LAB_EVENT {}", serde_json::json!({"event": "up_reference", "detail": {"stage_available": up.has_stage(), "tilt_deg": lab_tilt_deg()}}));
        Ok((observer, up))
    }
    fn diff(
        &self,
        _: &Self,
        _: &Context,
        _: ComponentCreateInfo<'_>,
        _: &mut Inners<'_, Lab, Self>,
    ) {
    }
    fn frame(
        &self,
        context: &Context,
        info: &FrameInfo,
        state: &mut Lab,
        inners: &mut Inners<'_, Lab, Self>,
    ) {
        let (observer, up) = inners.self_inner();
        let snaps = observer.input();
        let up = up.poll(&context.stardust_client);
        state.observe(&snaps, info, up);
    }
}

/// Verification-only: tilt the lab's observation frame about the view axis (degrees) to
/// simulate a lab space that is not gravity-aligned. 0 = untilted (default).
fn lab_tilt_deg() -> f32 {
    std::env::var("GESTURE_LAB_TILT_DEG")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0)
}

fn mm(v: f64) -> String {
    format!("{:.1} mm", v * 1e3)
}
fn avail(a: &Availability<f32>, f: impl Fn(f32) -> String) -> String {
    match a {
        Availability::Known(v) => f(*v),
        Availability::Unknown(r) => format!("unknown({})", gesture_lab::codec::reason_name(*r)),
    }
}

fn evidence_text(rt: &Runtime) -> String {
    let mut out = String::new();
    let profile = rt.recognizer.core().profile();
    out.push_str(&format!(
        "PREVIEW (stardust-gestures recognizer, shared profile): {}  epoch {}\n",
        rt.profile_status.short(),
        rt.recognizer.core().engine().recognition_epoch().0
    ));
    let declared = match &rt.session.source().declared_source {
        Metadata::Reported(d) => d.clone(),
        _ => "unavailable".into(),
    };
    let up = match rt.up {
        Some(u) => format!(
            "stage reference ({:+.2},{:+.2},{:+.2} in lab frame)",
            u[0], u[1], u[2]
        ),
        None => "+Y assumed (no stage reference)".into(),
    };
    out.push_str(&format!("source {} | declared: {declared}\nclock: method-declared | up: {up} | hands routed here: {}\n", stardust_gestures::adapter::FAMILY, rt.hands.len()));
    let Some(f) = &rt.last else {
        out.push_str("\nNo hand routed to the observation zone.\n");
        return out;
    };
    for pf in &f.poses {
        out.push_str(&format!(
            "\ntrack s{}/e{}/h{}  t={:.0} ms\n",
            pf.track.stream.0,
            pf.track.epoch.0,
            pf.track.hand.0,
            pf.at.millis_f64()
        ));
        for ev in &pf.evidence {
            let latch = f
                .latches
                .iter()
                .find(|l| l.track == pf.track && l.pose == ev.pose)
                .map(|l| format!("{:?}", l.latch))
                .unwrap_or("-".into());
            for g in &ev.gates {
                let unit = g.feature.unit();
                let show = |v: f32| unit.display(v as f64);
                let cmp = match g.direction {
                    Direction::AtMost => "<=",
                    Direction::AtLeast => ">=",
                };
                out.push_str(&format!(
                    "{:<11} {} = {}  enter {}{} / exit {}  margin {}  fit {} [{}]\n",
                    ev.name,
                    g.feature.label(),
                    avail(&g.observed.value, show),
                    cmp,
                    show(g.enter),
                    show(g.exit),
                    avail(&g.margin_to_enter, |m| format!(
                        "{:+.1}",
                        if unit == Unit::Metres { m * 1e3 } else { m }
                    )),
                    avail(&ev.membership, |m| format!("{m:.2}")),
                    latch
                ));
            }
        }
        let target_pose = if rt.session.target() == "palm_up_hold" {
            "palm_up"
        } else {
            "index_pinch"
        };
        if let Some(ev) = pf.evidence.iter().find(|e| e.name == target_pose)
            && let Some(g) = ev
                .gates
                .iter()
                .filter(|g| g.margin_to_enter.known().is_some())
                .min_by(|a, b| {
                    a.margin_to_enter
                        .known()
                        .unwrap()
                        .total_cmp(&b.margin_to_enter.known().unwrap())
                })
        {
            let unit = g.feature.unit();
            let cmp = match g.direction {
                Direction::AtMost => "<=",
                Direction::AtLeast => ">=",
            };
            out.push_str(&format!(
                "most limiting for {target_pose}: {} = {}, needs {cmp} {}\n",
                g.feature.label(),
                avail(&g.observed.value, |v| unit.display(v as f64)),
                unit.display(g.enter as f64)
            ));
        }
        for w in f.why.iter().filter(|w| w.track == pf.track) {
            let name = profile.gesture_name(w.gesture);
            let detail = match w.blocker {
                Some(TemporalBlocker::NeedsRelease {
                    released_ms,
                    required_ms,
                }) => format!("await neutral: released {released_ms:.0}/{required_ms:.0} ms"),
                Some(TemporalBlocker::Missing(r)) => format!(
                    "blocked: {} (unknown is not neutral)",
                    gesture_lab::codec::reason_name(r)
                ),
                Some(TemporalBlocker::PoseNotPresent) => "armed".into(),
                Some(TemporalBlocker::HoldIncomplete {
                    held_ms,
                    required_ms,
                }) => format!("holding {held_ms:.0}/{required_ms:.0} ms"),
                None => "held (completed)".into(),
            };
            out.push_str(&format!("gesture {name:<13} {detail}\n"));
        }
    }
    let counts = |g: &str, t: &str| {
        rt.preview_events
            .iter()
            .filter(|e| {
                e.gesture_name == g && gesture_lab::codec::transition_name(e.transition) == t
            })
            .count()
    };
    out.push_str(&format!(
        "\npreview events: pinch completed {} | palm-up completed {}\n",
        counts("index_pinch", "completed"),
        counts("palm_up_hold", "completed")
    ));
    out
}

fn session_text(rt: &Runtime) -> String {
    let s = &rt.session;
    let mut out = String::new();
    match s.recording() {
        Some((k, n, c)) => out.push_str(&format!(
            "● RECORDING {} — {n} obs, {c} live pinch completions\n",
            k.label()
        )),
        None => out.push_str("○ not recording (explicit local takes only; no camera, no upload)\n"),
    }
    let g = s.guidance();
    out.push_str(&format!(
        "GUIDANCE {:?}{} | target {}\n",
        g.mode,
        if g.mode == gesture_lab::guidance::GuidanceMode::Off {
            String::new()
        } else {
            format!(
                " opacity {:.1} (fades per assisted take; held-out takes never show it)",
                g.opacity()
            )
        },
        s.target()
    ));
    if let Some(p) = s.pending_ranges() {
        let (ts, te) = p.selected_trim();
        out.push_str(&format!("RANGES SUGGESTED for {}: {} (editing range {}: start {ts:+.0} ms, end {te:+.0} ms) - Confirm labels to accept\n", p.take_id, p.describe(), p.selected + 1));
    }
    out.push_str("\nTAKES (newest first)\n");
    let review = s.review();
    for r in review.iter().take(6) {
        out.push_str(&format!("{r}\n"));
    }
    if review.len() > 6 {
        out.push_str(&format!(
            "  … {} older take(s) (gesture-lab inspect)\n",
            review.len() - 6
        ));
    }
    let head = s.store().head().unwrap_or(0);
    let active = s
        .store()
        .active()
        .map(|a| format!("rev {}", a.revision))
        .unwrap_or("none".into());
    let d = s.draft_values();
    out.push_str(&format!(
        "\nPROFILE  HEAD rev {head}  | ACTIVE (machine-wide): {active}\nDRAFT pinch enter {} exit {} | palm-up enter {:.2} exit {:.2} hold {:.0} ms {}\n",
        mm(d[ids::PINCH_GAP_ENTER]),
        mm(d[ids::PINCH_GAP_EXIT]),
        d[ids::PALM_UP_ENTER],
        d[ids::PALM_UP_EXIT],
        d[ids::PALM_UP_HOLD_MS],
        s.draft_problem().map(|p| format!("INVALID: {p}")).unwrap_or_else(|| "valid".into())
    ));
    match s.last_fit() {
        Some(FitOutcome::Candidate { explanation, .. }) => {
            out.push_str("FIT candidate:\n");
            for e in explanation.iter().take(3) {
                out.push_str(&format!("  {e}\n"));
            }
        }
        Some(FitOutcome::InsufficientEvidence { reasons, .. }) => out.push_str(&format!(
            "FIT insufficient evidence: {}\n",
            reasons.join("; ")
        )),
        Some(FitOutcome::ConflictingIntents { detail, .. }) => {
            out.push_str(&format!("FIT conflicting intents: {detail}\n"))
        }
        Some(FitOutcome::Unobservable { takes }) => {
            out.push_str(&format!("FIT unobservable: {}\n", takes.join(",")))
        }
        None => {}
    }
    if let Some(r) = s.last_validation() {
        let v = match &r.verdict {
            Verdict::Passed => "PASSED".to_string(),
            Verdict::Failed(x) => format!("FAILED: {}", x.join("; ")),
            Verdict::InsufficientEvidence(x) => format!("INSUFFICIENT: {}", x.join("; ")),
        };
        out.push_str(&format!("VALIDATION {v}\n"));
        for (g, x) in &r.per_gesture {
            out.push_str(&format!(
                "  {g}: held-out {}/{} recalled | false {} in {:.1}s negatives | dup {}\n",
                x.recalled,
                x.positive_takes,
                x.false_events,
                x.negative_valid_ms / 1e3,
                x.duplicate_completions
            ));
        }
    }
    out.push('\n');
    for m in s.messages.iter().rev().take(3) {
        out.push_str(&format!("» {m}\n"));
    }
    out
}

/// What reify needs from the runtime, built under one lock.
struct Frame {
    scene: views::Scene,
    controls: Vec<layout::Ctl>,
    dials: Vec<(layout::DialSpec, f32)>,
    hands: Vec<stardust_xr_fusion::drawable::Line>,
}

fn build_frame(rt: &mut Runtime) -> Frame {
    let view = rt.view();
    let controls = layout::controls(&view);
    let dial_specs = layout::dials(&view);
    let (done, suggested) = rt.progress();
    let draft = rt.session.draft_values().clone();
    let enter_mm = draft.get(ids::PINCH_GAP_ENTER).copied().unwrap_or(0.025) * 1e3;
    let hold_ms = draft.get(ids::PALM_UP_HOLD_MS).copied().unwrap_or(300.0);
    let ranges = rt.session.pending_ranges().map(|p| {
        (
            p.selected,
            p.suggested.len(),
            p.selected_trim().0,
            p.selected_trim().1,
        )
    });
    let (trim_start, trim_end) = ranges.map(|r| (r.2, r.3)).unwrap_or((0.0, 0.0));
    let dial_values: HashMap<&'static str, f32> = [
        (
            "Pinch enter",
            rt.dials.current("pinch", enter_mm as f32, STEP_PINCH_MM),
        ),
        (
            "Palm-up hold",
            rt.dials.current("hold", hold_ms as f32, STEP_MS),
        ),
        (
            "Palm-up enter",
            rt.dials.current(
                "palm.enter",
                draft.get(ids::PALM_UP_ENTER).copied().unwrap_or(0.8) as f32,
                0.01,
            ),
        ),
        (
            "Open-hand enter",
            rt.dials.current(
                "open.enter",
                (draft.get(ids::OPEN_SPREAD_ENTER).copied().unwrap_or(0.08) * 1e3) as f32,
                STEP_PINCH_MM,
            ),
        ),
        (
            "Range start",
            rt.dials.current("range.start", trim_start as f32, STEP_MS),
        ),
        (
            "Range end",
            rt.dials.current("range.end", trim_end as f32, STEP_MS),
        ),
    ]
    .into_iter()
    .collect();
    let recording = rt
        .session
        .recording()
        .map(|(k, n, _)| (k.label().to_string(), n));
    let ghost_mode = match rt.session.guidance().mode {
        gesture_lab::guidance::GuidanceMode::Off => "off",
        gesture_lab::guidance::GuidanceMode::Personal => "yours",
        gesture_lab::guidance::GuidanceMode::Generic => "generic",
    };
    let build = &GIT_REV[..GIT_REV.len().min(10)];
    let scene = views::build(&views::Model {
        view: &view,
        controls: &controls,
        dials: &dial_specs,
        feel: &rt.ui.feel,
        hover: &rt.ui.hover,
        push: &rt.ui.push,
        now: rt.ui.now,
        gate: rt.ui.gate.clone(),
        needle: rt.ui.needle,
        fit: rt.session.last_fit(),
        ranges,
        done,
        suggested,
        chips: chip_views(rt),
        pools: rt.session.pool_counts(),
        save: rt.session.save_outcome().cloned(),
        pinned: rt.session.pinned(),
        statuses: statuses(rt),
        marks: marks(rt),
        play: (rt.ui.step == Step::Play).then(|| rt.play.view()),
        try_hits: rt.try_hits,
        try_flash: rt.ui.try_flash,
        dial_values: dial_values.clone(),
        recording,
        ghost_mode,
        celebrate: rt.ui.celebrate,
        inspector_text: rt
            .ui
            .inspector
            .then_some((rt.evidence_shown.as_str(), rt.session_shown.as_str())),
        build,
    });
    // hands and ghost live in the (optionally tilted) observation frame
    let pinch = rt.last.as_ref().is_some_and(|f| {
        f.latches
            .iter()
            .any(|l| l.pose == ids::INDEX_PINCH && l.latch == PoseLatch::Active)
    });
    let tip_glow = rt.ui.feel.values().map(|f| f.near).fold(0.0f32, f32::max);
    let mut hands: Vec<_> = rt
        .hands
        .iter()
        .flat_map(|h| views::live_hand(h, tip_glow, pinch))
        .collect();
    let tilt = Quat::from_rotation_z(lab_tilt_deg().to_radians());
    let mut scene = scene;
    if let Some(h) = rt.hands.first()
        && let Some((_, t)) = views::shadow(tilt * Vec3::from(h[1]))
    {
        scene.model("stage.shadow", "stage.shadow", [0.0; 2], t);
    }
    if rt.session.ghost_visible()
        && let Some(g) = rt.session.ghost()
    {
        let anchor = (Quat::from_rotation_z(lab_tilt_deg().to_radians()).inverse()
            * Vec3::from(gesture_lab::STAGE_PALM))
        .to_array();
        let placed = gesture_lab::guidance::place(&g, anchor);
        let (lines, score) = views::ghost(
            &placed,
            rt.hands.first().map(|h| h.as_slice()),
            rt.session.guidance().opacity(),
            rt.ui.now,
        );
        hands.extend(lines);
        // how well you line up, in 5 % steps (text re-meshes on every change)
        let label = match score {
            Some(s) => format!("line up with the ghost · {:.0}%", (s * 20.0).round() * 5.0),
            None => "put your hand in the ghost".to_string(),
        };
        // beside the dome, facing the eye (never in front of the panel's buttons)
        let at = Vec3::from(gesture_lab::STAGE_PALM) + Vec3::new(views::STAGE_R + 0.03, -0.03, 0.0);
        let face = Quat::from_rotation_y(-(at.x).atan2(-at.z));
        scene.text(
            "ghost.score",
            label,
            CAPTION,
            ICE,
            1.0,
            Transform::from_translation_rotation(at.to_array(), face),
            stardust_xr_fusion::drawable::XAlign::Left,
            stardust_xr_fusion::drawable::YAlign::Center,
        );
    }
    // the demo ghost: a real recorded hand doing the target gesture, looping on the stage
    // while you choose and teach (never while recording, and not on top of the line-up ghost)
    let want_demo = matches!(rt.ui.step, Step::Pick | Step::Teach)
        && rt.session.recording().is_none()
        && !rt.ui.done_open
        && !rt.session.ghost_visible();
    let target = rt.session.target().to_string();
    match (
        &rt.demo,
        want_demo
            .then(|| gesture_lab::demo::clip(&target))
            .flatten(),
    ) {
        (Some((g, _)), Some(_)) if *g == target => {}
        (_, Some(_)) => {
            tracing::info!(target: "gesture_lab", "UI_DEMO \"{target}\" on");
            rt.demo = Some((target.clone(), rt.ui.now));
        }
        (Some((g, _)), None) => {
            tracing::info!(target: "gesture_lab", "UI_DEMO \"{g}\" off");
            rt.demo = None;
        }
        (None, None) => {}
    }
    if let Some((g, since)) = &rt.demo
        && let Some(clip) = gesture_lab::demo::clip(g)
    {
        let tilt = Quat::from_rotation_z(lab_tilt_deg().to_radians()).inverse();
        // on the left half of the stage, so your own hand (at its centre) stays clear of it
        let anchor =
            tilt * (Vec3::from(gesture_lab::STAGE_PALM) + Vec3::new(views::DEMO_DX, 0.0, 0.0));
        let placed: Vec<[f32; 3]> = clip
            .at(rt.ui.now - since)
            .into_iter()
            .map(|p| (anchor + tilt * Vec3::from(p)).to_array())
            .collect();
        hands.extend(views::demo_hand(&placed, rt.ui.now));
        let at = Vec3::from(gesture_lab::STAGE_PALM) + Vec3::new(views::STAGE_R + 0.03, -0.03, 0.0);
        let face = Quat::from_rotation_y(-(at.x).atan2(-at.z));
        scene.text(
            format!("demo.label.{g}"),
            format!("watch: {}\n(a real recorded hand)", layout::target_noun(g)),
            CAPTION,
            ICE,
            1.0,
            Transform::from_translation_rotation(at.to_array(), face),
            stardust_xr_fusion::drawable::XAlign::Left,
            stardust_xr_fusion::drawable::YAlign::Center,
        );
    }
    // the playground: physics on the stage, driven by the ACTIVE profile's pose latches
    if rt.ui.step == Step::Play && !rt.ui.done_open {
        let tilt = Quat::from_rotation_z(lab_tilt_deg().to_radians());
        let on = |pose| {
            rt.last.as_ref().is_some_and(|f| {
                f.latches
                    .iter()
                    .any(|l| l.pose == pose && l.latch == PoseLatch::Active)
            })
        };
        let hand = rt
            .hands
            .first()
            .filter(|h| h.len() >= 26)
            .map(|h| ui::play::HandIn {
                palm: tilt * Vec3::from(h[1]),
                grab: tilt * (Vec3::from(h[5]) + Vec3::from(h[10])) * 0.5,
                pinch: on(ids::INDEX_PINCH),
                palm_up: on(ids::PALM_UP),
                open: on(ids::OPEN_HAND),
            });
        rt.play.step(rt.ui.now, hand);
        let (lines, models) = views::playground(&rt.play, rt.ui.now);
        let back = tilt.inverse();
        hands.extend(lines.into_iter().map(|mut l| {
            for p in &mut l.points {
                let v = back * Vec3::new(p.point.x, p.point.y, p.point.z);
                p.point = [v.x, v.y, v.z].into();
            }
            l
        }));
        for (key, mesh, size, t) in models {
            scene.model(key, mesh, size, t);
        }
    }
    let dials = dial_specs
        .into_iter()
        .map(|d| {
            let v = dial_values.get(d.id).copied().unwrap_or(0.0);
            (d, v)
        })
        .collect();
    log_layout(rt, &view, &controls);
    check_finite(&scene, &hands);
    Frame {
        scene,
        controls,
        dials,
        hands,
    }
}

/// Diagnostic: every number handed to the server must be finite. The server drops
/// non-finite line *positions* but not a non-finite radius, colour, text size or transform.
/// Logs `UI_NONFINITE` once per kind of offender.
fn check_finite(scene: &views::Scene, hands: &[stardust_xr_fusion::drawable::Line]) {
    use std::sync::atomic::{AtomicU8, Ordering};
    static SEEN: AtomicU8 = AtomicU8::new(0);
    let report = |bit: u8, what: String| {
        if SEEN.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
            tracing::warn!(target: "gesture_lab", "UI_NONFINITE {what}");
        }
    };
    let t_ok = |t: &Transform| {
        let v = |x: Option<mint::Vector3<f32>>| {
            x.is_none_or(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite())
        };
        v(Some(t.translation))
            && v(Some(t.scale))
            && [t.rotation.v.x, t.rotation.v.y, t.rotation.v.z, t.rotation.s]
                .iter()
                .all(|f| f.is_finite())
    };
    for (which, lines) in [("static", &scene.lines), ("live", &scene.live)]
        .into_iter()
        .chain([("hands", &hands.to_vec())])
    {
        for l in lines.iter() {
            for p in &l.points {
                let c = p.color;
                let finite = p.point.x.is_finite()
                    && p.point.y.is_finite()
                    && p.point.z.is_finite()
                    && p.thickness.is_finite()
                    && p.thickness >= 0.0
                    && [c.c.r, c.c.g, c.c.b, c.a].iter().all(|f| f.is_finite());
                if !finite {
                    report(1, format!("{which} line point {:?}", p));
                }
            }
        }
    }
    for (k, t) in &scene.texts {
        if !t.size.is_finite() || !t_ok(&t.transform) {
            report(2, format!("text {k} size {} {:?}", t.size, t.transform));
        }
    }
    for (k, _, _, t) in &scene.models {
        if !t_ok(t) {
            report(4, format!("model {k} {:?}", t));
        }
    }
}

/// A dial nudge on an "at least" gate keeps the hysteresis width: the exit moves with the
/// enter (so the pair never crosses), and the value is pinned until Re-fit.
fn nudge_band(rt: &mut Runtime, enter_id: &str, exit_id: &str, enter: f64) {
    let d = rt.session.draft_values();
    let (old_enter, old_exit) = (
        d.get(enter_id).copied().unwrap_or(enter),
        d.get(exit_id).copied().unwrap_or(enter),
    );
    let exit = ((enter - (old_enter - old_exit)) * 1e4).round() / 1e4;
    // move the leading edge first so enter and exit never cross (works for "at least" gates,
    // enter above exit, and "at most" gates like the pinch gap, enter below exit)
    if (enter >= old_enter) == (old_enter >= old_exit) {
        rt.session.nudge(enter_id, enter);
        rt.session.nudge(exit_id, exit);
    } else {
        rt.session.nudge(exit_id, exit);
        rt.session.nudge(enter_id, enter);
    }
}

fn chip_views(rt: &Runtime) -> Vec<views::ChipView> {
    use gesture_lab::session::CardVerdict as V;
    let noun = layout::target_noun(rt.session.target());
    rt.chip_cards()
        .iter()
        .map(|c| {
            let verdict = rt.session.card_verdict(c);
            let kind = if c.negative() { "near-miss" } else { noun };
            let value = c
                .value
                .map(|v| {
                    if rt.session.target() == "palm_up_hold" {
                        format!(" · {v:.2}")
                    } else {
                        format!(" · {:.0} mm", v * 1e3)
                    }
                })
                .unwrap_or_default();
            let discard = rt.discardable(c);
            let sub = match verdict {
                V::Seen => "recognised".to_string(),
                V::Missed => "missed · poke to discard".to_string(),
                V::Ignored => "ignored, good".to_string(),
                V::WouldFire => "would trigger · poke to discard".to_string(),
                V::Odd => "odd one out · poke to discard".to_string(),
                V::TrackingDropped => "tracking dropped · poke to discard".to_string(),
                V::Check => "kept for the Save check".to_string(),
                V::Discarded => "discarded".to_string(),
                V::Unknown => {
                    if discard {
                        "poke to discard".to_string()
                    } else {
                        String::new()
                    }
                }
            };
            views::ChipView {
                title: format!("{kind}{value}"),
                sub,
                verdict,
                discardable: discard,
            }
        })
        .collect()
}

/// "tuned · rev N" when the ACTIVE profile differs from the starter for that gesture.
fn statuses(rt: &Runtime) -> Vec<(&'static str, String)> {
    let p = rt.recognizer.core().profile();
    let starter = Profile::starter();
    let rev = rt.session.store().active().map(|a| a.revision);
    [
        ("index_pinch", ids::PINCH_GAP_ENTER),
        ("palm_up_hold", ids::PALM_UP_ENTER),
        ("open_hand", ids::OPEN_SPREAD_ENTER),
    ]
    .into_iter()
    .map(|(g, id)| {
        let tuned = (p.value(id) - starter.value(id)).abs() > 1e-9;
        (
            g,
            if tuned {
                format!("tuned · rev {}", rev.unwrap_or(0))
            } else {
                "default".to_string()
            },
        )
    })
    .collect()
}

/// Fit takes of the current target as (value, positive) marks for the Try track.
fn marks(rt: &Runtime) -> Vec<(f32, bool)> {
    let t = rt.session.target().to_string();
    rt.session
        .take_cards()
        .iter()
        .filter(|c| c.counts() && c.fit_take && (c.gesture == t || c.negative()))
        .filter_map(|c| c.value.map(|v| (v as f32, !c.negative())))
        .collect()
}

/// One line per layout change: which controls exist and where (screen pixels for pointer
/// drives, client-root metres + yaw for the simulated hand). Drives read the latest one.
fn log_layout(rt: &mut Runtime, view: &View, controls: &[layout::Ctl]) {
    // cheap change test first: only serialize when the shown controls actually changed
    if rt
        .ui
        .layout_last
        .as_ref()
        .is_some_and(|(v, c)| v == view && c.as_slice() == controls)
    {
        return;
    }
    rt.ui.layout_last = Some((view.clone(), controls.to_vec()));
    let screen = rt.ui.cam;
    let mut items = Vec::new();
    for c in controls {
        let p = c.surface.point(c.x, c.y, 0.0);
        let (sx, sy) = layout::screen_of(p, screen);
        items.push(serde_json::json!({"id": c.id, "kind": "button", "screen": [sx, sy], "world": [p.x, p.y, p.z], "yaw": c.surface.yaw_deg(c.x), "size": c.size}));
    }
    for d in layout::dials(view) {
        let p = d.surface.point(d.x, d.y, 0.0);
        let (sx, sy) = layout::screen_of(p, screen);
        let (ex, _) = layout::screen_of(d.surface.point(d.x + layout::DIAL_R, d.y, 0.0), screen);
        items.push(serde_json::json!({"id": d.id, "kind": "dial", "screen": [sx, sy], "r_px": (ex - sx).abs(), "world": [p.x, p.y, p.z], "yaw": d.surface.yaw_deg(d.x), "r": layout::DIAL_R}));
    }
    let sig = serde_json::to_string(&items).unwrap_or_default();
    if sig != rt.ui.layout_sig {
        rt.ui.layout_seq += 1;
        tracing::info!(target: "gesture_lab", "UI_LAYOUT {}", serde_json::json!({"seq": rt.ui.layout_seq, "step": view.step.name(), "inspector": view.inspector, "target": view.target, "recording": view.recording, "controls": items}));
        rt.ui.layout_sig = sig;
    }
}

impl Reify for Lab {
    fn reify(
        &self,
        _context: &Context,
        _tasks: impl Tasker<Self>,
        _props: (),
    ) -> impl Element<Self> {
        let t0 = Instant::now();
        let (frame, meshes) = self
            .with(|rt| {
                // Meshes wait for a few server frames: creating ~50 models in the client's
                // first moments crashed the test server once (`Option::unwrap()` on `None` in
                // its model.rs, Measured 2026-11-09; Inferred: its model loader was not ready).
                let meshes = if rt.ui.server_frames > 10 {
                    rt.ui.meshes.clone()
                } else {
                    HashMap::new()
                };
                (build_frame(rt), meshes)
            })
            .unwrap_or_else(|| {
                (
                    Frame {
                        scene: views::Scene::default(),
                        controls: vec![],
                        dials: vec![],
                        hands: vec![],
                    },
                    HashMap::new(),
                )
            });
        let views::Scene {
            lines,
            live,
            texts,
            models,
        } = frame.scene;
        // static and animated lines in separate elements, so a hover glow or needle never
        // re-meshes the rail, tracks and glyphs
        let line_els = ui::geom::chunks(lines)
            .into_iter()
            .enumerate()
            .map(|(i, c)| ((0u8, i), LinesEl::new(c).build()))
            .chain(
                ui::geom::chunks(live)
                    .into_iter()
                    .enumerate()
                    .map(|(i, c)| ((1u8, i), LinesEl::new(c).build())),
            );
        let model_els = models.into_iter().filter_map(|(key, mesh, size, t)| {
            let path = meshes.get(&ui::mesh_key(mesh, size))?;
            Some((key, Model::direct(path).ok()?.transform(t).build()))
        });
        let text_els = texts.into_iter().map(|(key, t)| {
            (
                key,
                Text::new(t.text)
                    .character_height(t.size)
                    .color(t.color)
                    .align_x(t.ax)
                    .align_y(t.ay)
                    .transform(t.transform)
                    .build(),
            )
        });
        let buttons = frame.controls.into_iter().map(|c| {
            let cmd = c.cmd;
            (
                c.id,
                PokeButton::new(
                    c.id,
                    c.size,
                    move |s: &mut Lab| s.run(cmd),
                    |s: &mut Lab, id, f| s.feel(id, f),
                )
                .transform(c.surface.at(c.x, c.y, 0.0))
                .build(),
            )
        });
        let dials = frame.dials.into_iter().map(|(d, v)| {
            let el = match d.id {
                "Pinch enter" => LabDial::new(d.id, v, layout::DIAL_R, 10.0, 5.0..80.0, |s: &mut Lab, v: f32| {
                    s.with_mut(|rt| {
                        rt.dials.set("pinch", v);
                        nudge_band(rt, ids::PINCH_GAP_ENTER, ids::PINCH_GAP_EXIT, (quantize(v, STEP_PINCH_MM) as f64 / 1e3 * 1e4).round() / 1e4)
                    });
                    tracing::info!(target: "gesture_lab", "LAB_EVENT {{\"event\":\"dial\",\"id\":\"{}\",\"display_mm\":{v:.2}}}", ids::PINCH_GAP_ENTER);
                }, |s: &mut Lab, id, f| s.feel(id, f)),
                "Palm-up enter" => LabDial::new(d.id, v, layout::DIAL_R, 0.2, 0.3..0.99, |s: &mut Lab, v: f32| {
                    s.with_mut(|rt| {
                        rt.dials.set("palm.enter", v);
                        nudge_band(rt, ids::PALM_UP_ENTER, ids::PALM_UP_EXIT, (quantize(v, 0.01) as f64 * 100.0).round() / 100.0);
                    });
                    tracing::info!(target: "gesture_lab", "LAB_EVENT {{\"event\":\"dial\",\"id\":\"{}\",\"display\":{v:.3}}}", ids::PALM_UP_ENTER);
                }, |s: &mut Lab, id, f| s.feel(id, f)),
                "Open-hand enter" => LabDial::new(d.id, v, layout::DIAL_R, 20.0, 40.0..160.0, |s: &mut Lab, v: f32| {
                    s.with_mut(|rt| {
                        rt.dials.set("open.enter", v);
                        nudge_band(rt, ids::OPEN_SPREAD_ENTER, ids::OPEN_SPREAD_EXIT, (quantize(v, STEP_PINCH_MM) as f64 / 1e3 * 1e4).round() / 1e4);
                    });
                    tracing::info!(target: "gesture_lab", "LAB_EVENT {{\"event\":\"dial\",\"id\":\"{}\",\"display_mm\":{v:.2}}}", ids::OPEN_SPREAD_ENTER);
                }, |s: &mut Lab, id, f| s.feel(id, f)),
                "Palm-up hold" => LabDial::new(d.id, v, layout::DIAL_R, 500.0, 50.0..3000.0, |s: &mut Lab, v: f32| {
                    s.with_mut(|rt| {
                        rt.dials.set("hold", v);
                        rt.session.set_param(ids::PALM_UP_HOLD_MS, v.round() as f64)
                    });
                    tracing::info!(target: "gesture_lab", "LAB_EVENT {{\"event\":\"dial\",\"id\":\"{}\",\"display_ms\":{v:.1}}}", ids::PALM_UP_HOLD_MS);
                }, |s: &mut Lab, id, f| s.feel(id, f)),
                "Range start" => LabDial::new(d.id, v, layout::DIAL_R, 500.0, -1000.0..1000.0, |s: &mut Lab, v: f32| {
                    s.with_mut(|rt| {
                        rt.dials.set("range.start", v);
                        rt.session.set_range_trim(true, v.round() as f64)
                    });
                    tracing::info!(target: "gesture_lab", "LAB_EVENT {{\"event\":\"dial\",\"id\":\"range.start_ms\",\"display_ms\":{v:.1}}}");
                }, |s: &mut Lab, id, f| s.feel(id, f)),
                _ => LabDial::new(d.id, v, layout::DIAL_R, 500.0, -1000.0..1000.0, |s: &mut Lab, v: f32| {
                    s.with_mut(|rt| {
                        rt.dials.set("range.end", v);
                        rt.session.set_range_trim(false, v.round() as f64)
                    });
                    tracing::info!(target: "gesture_lab", "LAB_EVENT {{\"event\":\"dial\",\"id\":\"range.end_ms\",\"display_ms\":{v:.1}}}");
                }, |s: &mut Lab, id, f| s.feel(id, f)),
            };
            (d.id, el.transform(d.surface.at(d.x, d.y, 0.0)).build())
        });
        // the observation frame (optionally tilted for verification): observer, hand and
        // ghost all live in it, so drawings stay faithful; the field stays put in the world
        let tilt = Quat::from_rotation_z(lab_tilt_deg().to_radians());
        let center = tilt.inverse() * Vec3::from(gesture_lab::STAGE_PALM);
        let observation = SpatialEl(Transform::from_rotation(tilt))
            .build()
            .stable_children(
                ui::geom::chunks(frame.hands)
                    .into_iter()
                    .enumerate()
                    .map(|(i, c)| (i, LinesEl::new(c).build())),
            )
            .child(
                Entity::new(Shape::Sphere {
                    radius: OBSERVE_RADIUS,
                })
                .pos(center.to_array())
                .component(HandObserver)
                .build(),
            );
        // sky + stage decor: built once, sent once (chunked under the IPC limit)
        static DECOR: std::sync::OnceLock<
            Vec<std::sync::Arc<Vec<stardust_xr_fusion::drawable::Line>>>,
        > = std::sync::OnceLock::new();
        let decor = DECOR.get_or_init(|| {
            ui::geom::chunks(views::decor())
                .into_iter()
                .map(std::sync::Arc::new)
                .collect()
        });
        let decor_els = decor.iter().enumerate().map(|(i, c)| {
            (
                i,
                ui::elements::CachedLines {
                    version: 1,
                    lines: c.clone(),
                }
                .build(),
            )
        });
        let root = SpatialEl::default()
            .build()
            .stable_children(decor_els)
            .stable_children(model_els)
            .stable_children(line_els)
            .stable_children(text_els)
            .stable_children(buttons)
            .stable_children(dials)
            .child(observation);
        if let Some(m) = &self.rt {
            let mut rt = m.lock().unwrap();
            rt.ui.reify_ns.push(t0.elapsed().as_nanos() as u64);
        }
        root
    }
}

const OBSERVE_RADIUS: f32 = 0.15;

/// Process CPU time (user + system) in clock ticks, for the per-frame budget report.
fn cpu_ticks() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/stat").ok()?;
    let f: Vec<&str> = s.rsplit_once(')')?.1.split_whitespace().collect();
    Some(f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?)
}

impl ClientState for Lab {
    const APP_ID: &'static str = APP_ID;
    fn initial_state_update(&mut self) {
        let data = gesture_lab::data_dir();
        std::fs::create_dir_all(&data).expect("create data dir");
        let session_id = format!(
            "{:x}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
        );
        let recognizer =
            GestureRecognizer::with_profile_dir(stardust_gestures::profile::profile_dir_in(
                &data,
                stardust_gestures::profile::DEFAULT_USER,
            ));
        let session = CalibrationSession::open(
            &data,
            stardust_gestures::profile::DEFAULT_USER,
            &session_id,
            recognizer.adapter().observed_fingerprint(),
        )
        .expect("open calibration session");
        tracing::info!(target: "gesture_lab", "data_dir={}", data.display());
        tracing::info!(target: "gesture_lab", "gesture_lab_build version={} git={GIT_REV} feature={FEATURE_ALGORITHM_VERSION} engine={ENGINE_VERSION}", env!("CARGO_PKG_VERSION"));
        let t_mesh = Instant::now();
        let meshes = ui::generate_meshes().unwrap_or_else(|e| {
            tracing::warn!(target: "gesture_lab", "could not write UI meshes ({e}); the lab still works, without solid surfaces");
            HashMap::new()
        });
        tracing::info!(target: "gesture_lab", "LAB_EVENT {}", serde_json::json!({"event": "ui_meshes", "detail": {"count": meshes.len(), "dir": ui::model_dir(), "ms": t_mesh.elapsed().as_secs_f64() * 1e3}}));
        let s = gesture_lab::STAGE_PALM;
        tracing::info!(target: "gesture_lab", "STAGE_PALM {} {} {}", s[0], s[1], s[2]);
        {
            // the stage volume's screen box (pixels), for checks that look at the stage only
            let (mut lo, mut hi) = ((i32::MAX, i32::MAX), (i32::MIN, i32::MIN));
            for dx in [-0.14f32, 0.14] {
                for dy in [-views::STAGE_DROP, 0.12] {
                    for dz in [-0.14f32, 0.14] {
                        let (x, y) = layout::screen_of(
                            Vec3::from(s) + Vec3::new(dx, dy, dz),
                            layout::camera(),
                        );
                        lo = (lo.0.min(x), lo.1.min(y));
                        hi = (hi.0.max(x), hi.1.max(y));
                    }
                }
            }
            let c = |v: i32, m: f32| v.clamp(0, m as i32 - 1);
            tracing::info!(target: "gesture_lab", "UI_STAGE_BOX {} {} {} {}", c(lo.0, layout::SCREEN.0), c(lo.1, layout::SCREEN.1), c(hi.0, layout::SCREEN.0), c(hi.1, layout::SCREEN.1));
        }
        for (id, chip, needs) in layout::homes() {
            tracing::info!(target: "gesture_lab", "UI_HOME \"{id}\" \"{chip}\" \"{needs}\"");
        }
        let mut rt = Runtime {
            dials: DialMemory::default(),
            session,
            recognizer,
            profile_status: ProfileStatus::Starter {
                reason: "not yet read".into(),
            },
            preview_events: vec![],
            last: None,
            hands: vec![],
            frames: 0,
            evidence_shown: String::new(),
            session_shown: String::new(),
            up: None,
            perf: Perf::default(),
            source_generation: None,
            draft_last: None,
            try_hits: 0,
            demo: None,
            play: ui::play::Playground::default(),
            ui: UiState {
                step: Step::Pick,
                inspector: false,
                feel: HashMap::new(),
                hover: HashMap::new(),
                push: HashMap::new(),
                gate: None,
                needle: 0.0,
                start: Instant::now(),
                now: 0.0,
                last_frame: None,
                celebrate: None,
                layout_sig: String::new(),
                layout_last: None,
                layout_seq: 0,
                meshes,
                cam: layout::camera(),
                reify_ns: Vec::with_capacity(600),
                cpu_mark: None,
                server_frames: 0,
                guided_rec: false,
                done_open: false,
                try_flash: None,
            },
        };
        // resume where the person left off: the first step that isn't done yet
        if let (_, Some(next)) = rt.progress() {
            rt.ui.step = next;
        }
        rt.refresh_text();
        self.rt = Some(Mutex::new(rt));
    }
    fn on_frame(&mut self, _context: &Context, _info: &FrameInfo) {
        let ready = self.with_mut(|rt| {
            rt.ui.server_frames += 1;
            let now = Instant::now();
            let dt = rt.ui.last_frame.map(|l| (now - l).as_secs_f32()).unwrap_or(0.0);
            rt.ui.last_frame = Some(now);
            rt.ui.now = (now - rt.ui.start).as_secs_f32();
            // ease every touch toward what the input says (no overshoot, so no jitter)
            let ids: Vec<&'static str> = rt.ui.feel.keys().chain(rt.ui.hover.keys()).copied().collect();
            for id in ids {
                let f = rt.ui.feel.get(id).copied().unwrap_or_default();
                let h = rt.ui.hover.entry(id).or_insert(0.0);
                *h = follow(*h, if f.hover { 1.0 } else { 0.0 }, EASE_FAST, dt);
                let tip_z = (1.0 - f.near) * 0.06;
                let want = if f.pressing { 1.0 } else { ((views::CAP_LIFT - tip_z) / (views::CAP_LIFT - 0.0015)).clamp(0.0, 1.0) };
                let p = rt.ui.push.entry(id).or_insert(0.0);
                *p = follow(*p, want, EASE_FAST * 1.5, dt);
            }
            let target = rt.ui.gate.as_ref().map(views::needle_target).unwrap_or(0.0);
            rt.ui.needle = follow(rt.ui.needle, target, EASE_CALM, dt);
            if rt.ui.celebrate.is_some_and(|(t, _)| rt.ui.now - t > 2.0) {
                rt.ui.celebrate = None;
            }
            // lab-side cost: scene build per frame, plus whole-process CPU per frame
            if rt.ui.reify_ns.len() >= 600 {
                let mut v = std::mem::take(&mut rt.ui.reify_ns);
                v.sort_unstable();
                let q = |p: f64| v[((v.len() - 1) as f64 * p) as usize] as f64 / 1e3;
                let ticks = cpu_ticks();
                let per_frame_ms = match (rt.ui.cpu_mark, ticks) {
                    (Some((t0, f0)), Some(t1)) if rt.frames > f0 => Some((t1 - t0) as f64 * 10.0 / (rt.frames - f0) as f64),
                    _ => None,
                };
                rt.ui.cpu_mark = ticks.map(|t| (t, rt.frames));
                tracing::info!(target: "gesture_lab", "LAB_EVENT {}", serde_json::json!({"event": "ui_perf", "detail": {"what": "scene build in reify (layout + views + hands + ghost)", "step": rt.ui.step.name(), "frames": v.len(), "p50_us": q(0.5), "p99_us": q(0.99), "max_us": q(1.0), "process_cpu_ms_per_frame": per_frame_ms, "hands": rt.hands.len()}}));
            }
            rt.frames
        });
        if ready == Some(30) {
            tracing::info!(target: "gesture_lab", "GESTURE_LAB_READY frames=30");
        }
    }
}

// ------------------------------- CLI (read-only) -------------------------------

fn inspect() -> i32 {
    let data = gesture_lab::data_dir();
    let mut takes = Vec::new();
    for id in take::list_takes(&data) {
        match take::load_take(&data, &id) {
            Ok(t) => {
                let ann = dataset::latest_annotation(&data, &id);
                takes.push(serde_json::json!({
                    "take": id,
                    "intent": t.header.intent,
                    "prompt": t.header.prompt,
                    "cue": t.header.cue,
                    "partition": dataset::latest_assignment(&data, &id).map(|a| a.partition),
                    "label": ann.as_ref().map(|a| &a.intended),
                    "label_origin": ann.as_ref().map(|a| match &a.origin { AnnotationOrigin::UserConfirmed { .. } => "user_confirmed", AnnotationOrigin::PromptSuggested => "prompt_suggested", AnnotationOrigin::ModelSuggested { .. } => "model_suggested" }),
                    "label_revisions": dataset::annotations(&data, &id).len(),
                    "seal": t.seal,
                    "live_events": t.live_events.len(),
                    "profile_definition_hash": t.header.profile_definition_hash,
                    "source_family": t.header.source.source_family,
                    "declared_source": t.header.source.declared_source,
                }));
            }
            Err(e) => takes.push(serde_json::json!({"take": id, "error": e})),
        }
    }
    let store = gesture_lab::store::ProfileStore::open(&data, "local-user").expect("store");
    let starter = Profile::starter();
    let history: Vec<_> = store
        .history()
        .unwrap_or_default()
        .into_iter()
        .map(|r| {
            let changed: serde_json::Map<String, serde_json::Value> = r.values.iter().filter(|(k, v)| (starter.value(k) - **v).abs() > 1e-12).map(|(k, v)| (k.clone(), serde_json::json!(v))).collect();
            serde_json::json!({"revision": r.revision, "parent": r.parent, "kind": r.kind, "definition_hash": r.definition_hash, "declared_source": r.source_requirements.declared_source, "changed_from_starter": changed, "feature_version": r.feature_version, "engine_version": r.engine_version})
        })
        .collect();
    let excluded: Vec<_> = take::list_takes(&data)
        .iter()
        .filter(|id| {
            matches!(
                dataset::latest_annotation(&data, id).map(|a| a.intended),
                Some(IntendedClass::Exclude { .. })
            )
        })
        .cloned()
        .collect();
    let doc = serde_json::json!({
        "app_id": APP_ID,
        "data_dir": data,
        "takes": takes,
        "excluded": excluded,
        "profile": {"head": store.head().ok(), "history": history, "draft": store.load_draft(), "active": store.active()},
    });
    println!("{}", serde_json::to_string_pretty(&doc).unwrap());
    0
}

fn replay_cmd(args: &[String]) -> i32 {
    let data = gesture_lab::data_dir();
    let ids: Vec<String> = match args.iter().position(|a| a == "--take") {
        Some(i) => vec![args.get(i + 1).cloned().unwrap_or_default()],
        None => take::list_takes(&data),
    };
    let mut rc = 0;
    for id in ids {
        match take::load_take(&data, &id).and_then(|t| replay::compare_with_live(&t)) {
            Ok(c) => {
                if !c.equal {
                    rc = 1;
                }
                println!("{}", serde_json::to_string(&c).unwrap());
            }
            Err(e) => {
                rc = 1;
                println!("{}", serde_json::json!({"take": id, "error": e}));
            }
        }
    }
    rc
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("inspect") => std::process::exit(inspect()),
        Some("replay") => std::process::exit(replay_cmd(&args[1..])),
        Some("version") => {
            println!(
                "gesture-lab {} git={GIT_REV} {FEATURE_ALGORITHM_VERSION} {ENGINE_VERSION}",
                env!("CARGO_PKG_VERSION")
            );
        }
        Some("ui") => {
            tracing_subscriber::fmt()
                .compact()
                .with_env_filter(
                    tracing_subscriber::EnvFilter::from_default_env()
                        .add_directive("gesture_lab=info".parse().unwrap()),
                )
                .init();
            if std::env::var_os("STARDUST_INSTANCE").is_none() {
                eprintln!("refusing to guess a Stardust server: set STARDUST_INSTANCE");
                std::process::exit(2);
            }
            stardust_xr_asteroids::client::run::<Lab>(&[])
                .await
                .expect("gesture lab client");
        }
        _ => {
            eprintln!("usage: gesture-lab ui | inspect | replay [--take ID] | version");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn wrap_keeps_every_word_and_respects_the_width() {
        let long = "» validation PASSED for index_pinch: 2/2 held-out positives, 0 false in 3.1s negatives — and a very-long-unbroken-token-that-exceeds-the-width-on-its-own-by-quite-a-lot";
        let text = format!("short line\n{long}\n\nafter blank");
        let w = wrap(&text, 40);
        assert!(w.lines().all(|l| l.chars().count() <= 40), "{w}");
        let words = |s: &str| s.split_whitespace().collect::<String>();
        assert_eq!(words(&w), words(&text), "no text lost or reordered");
        assert_eq!(
            w.lines().filter(|l| l.is_empty()).count(),
            1,
            "blank lines kept"
        );
        let lines: Vec<&str> = w.lines().collect();
        let blank = lines.iter().position(|l| l.is_empty()).unwrap();
        assert!(
            lines[2..blank].iter().all(|l| l.starts_with("    ")),
            "continuations of the long line are indented: {w}"
        );
    }

    #[test]
    fn slow_dial_turns_accumulate_instead_of_rounding_away() {
        // 90° at 10 mm/turn spread over 66 frames: 0.038 mm per frame, below the 0.1 mm step
        let (mut mem, mut stored) = (DialMemory::default(), 25.0f32);
        for _ in 0..66 {
            let v = mem.current("pinch", stored, STEP_PINCH_MM) + 2.5 / 66.0;
            mem.set("pinch", v);
            stored = quantize(v, STEP_PINCH_MM);
        }
        assert!((stored - 27.5).abs() < 0.051, "{stored}");
        // without the memory (the old behaviour) the value never moves
        let mut old = 25.0f32;
        for _ in 0..66 {
            old = quantize(old + 2.5 / 66.0, STEP_PINCH_MM);
        }
        assert_eq!(old, 25.0);
        // a value changed elsewhere (fit, commit, another range) wins over a stale memory
        assert_eq!(mem.current("pinch", 19.4, STEP_PINCH_MM), 19.4);
    }

    #[test]
    fn clip_lines_says_what_it_cut() {
        let t = (0..50)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let c = clip_lines(t.clone(), 34);
        assert_eq!(c.lines().count(), 34);
        assert!(c.lines().last().unwrap().contains("17 more line(s)"), "{c}");
        assert_eq!(clip_lines("a\nb".into(), 34), "a\nb");
    }
}
