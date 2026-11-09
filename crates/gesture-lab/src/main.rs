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
use gesture_lab::session::{CalibrationSession, TakeKind};
use gesture_lab::take::{self, Metadata};
use gesture_lab::validate::Verdict;
use gesture_lab::{APP_ID, replay};
use glam::Quat;
use hand_gestures::*;
use serde::{Deserialize, Serialize};
use stardust_gestures::{GestureObserver, GestureRecognizer, ProfileStatus, UpTracker};
use stardust_xr_asteroids::{
    ClientState, Component, ComponentCreateInfo, Context, CustomElement as _, Element, Entity,
    Inners, Migrate, Reify, Tasker, Transformable as _,
    elements::{Button, Dial, Lines as LinesEl, Spatial as SpatialEl, Text},
};
use stardust_xr_fusion::{
    client::FrameInfo,
    drawable::{Line, LinePoint},
    fields::Shape,
    types::{Color, rgba_linear},
};
use std::sync::Mutex;

const GIT_REV: &str = match option_env!("GESTURE_LAB_GIT_REV") {
    Some(v) => v,
    None => "unknown",
};

// ---------- layout (client-root metres; flatscreen camera at origin looking −Z) ----------
const PANEL_Z: f32 = -0.45;
const OBSERVE_CENTER: [f32; 3] = [0.66, 0.05, -0.42];
const OBSERVE_RADIUS: f32 = 0.15;
const BTN_W: f32 = 0.150;
const BTN_H: f32 = 0.048;
/// Wrap widths (characters) measured from screenshots: the left column ends where the right
/// one starts; the right column ends before the observation zone. Line budgets keep both
/// columns above the button grid (≈10 px per line at 1280×720).
const EVIDENCE_WRAP: usize = 110;
const SESSION_WRAP: usize = 72;
const SESSION_MAX_LINES: usize = 31;
const FOV_Y_DEG: f32 = 100.0;
const SCREEN: (f32, f32) = (1280.0, 720.0);

fn screen_of(p: [f32; 3]) -> (i32, i32) {
    let f = (SCREEN.1 / 2.0) / (FOV_Y_DEG.to_radians() / 2.0).tan();
    (
        (SCREEN.0 / 2.0 + p[0] / -p[2] * f).round() as i32,
        (SCREEN.1 / 2.0 - p[1] / -p[2] * f).round() as i32,
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cmd {
    Rec(TakeKind),
    Stop,
    Confirm,
    Exclude,
    Fit,
    Validate,
    Commit,
    Undo,
    Activate,
    Guidance,
    Target,
    SuggestRanges,
    NextRange,
    DeleteLast,
    Export,
}

/// Button grid: one row per step of the workflow, left to right in the order they're used.
const COL: [f32; 7] = [-0.64, -0.48, -0.32, -0.16, 0.0, 0.16, 0.32];
const ROW_FIT: f32 = -0.150;
const ROW_HELDOUT: f32 = -0.205;
const ROW_REVIEW: f32 = -0.260;
const ROW_GUIDE: f32 = -0.315;
const CAPTURE_TINT: Color = rgba_linear!(1.0, 0.55, 0.35, 1.0);
const ROWS: [(&str, f32, Color); 4] = [
    ("CAPTURE: FIT", ROW_FIT, CAPTURE_TINT),
    ("CAPTURE: HELD-OUT", ROW_HELDOUT, CAPTURE_TINT),
    (
        "REVIEW + PROFILE",
        ROW_REVIEW,
        rgba_linear!(0.4, 0.75, 1.0, 1.0),
    ),
    // not magenta: reserved for the ghost
    (
        "GUIDE · RANGES · TAKES",
        ROW_GUIDE,
        rgba_linear!(0.3, 0.85, 0.75, 1.0),
    ),
];
/// Columns line up by gesture across the two capture rows: pinch, palm-up, open hand, negative.
const BUTTONS: &[(&str, Cmd, f32, f32)] = &[
    (
        "Rec fit pinch",
        Cmd::Rec(TakeKind::FitPinch),
        COL[0],
        ROW_FIT,
    ),
    (
        "Rec fit palm-up",
        Cmd::Rec(TakeKind::FitPalmUp),
        COL[1],
        ROW_FIT,
    ),
    (
        "Rec fit open hand",
        Cmd::Rec(TakeKind::FitOpenHand),
        COL[2],
        ROW_FIT,
    ),
    (
        "Rec fit negative",
        Cmd::Rec(TakeKind::FitNegative),
        COL[3],
        ROW_FIT,
    ),
    ("Stop take", Cmd::Stop, COL[6], ROW_FIT),
    (
        "Rec held-out pinch",
        Cmd::Rec(TakeKind::HeldOutPinch),
        COL[0],
        ROW_HELDOUT,
    ),
    (
        "Rec held-out palm-up",
        Cmd::Rec(TakeKind::HeldOutPalmUp),
        COL[1],
        ROW_HELDOUT,
    ),
    (
        "Rec held-out open hand",
        Cmd::Rec(TakeKind::HeldOutOpenHand),
        COL[2],
        ROW_HELDOUT,
    ),
    (
        "Rec held-out negative",
        Cmd::Rec(TakeKind::HeldOutNegative),
        COL[3],
        ROW_HELDOUT,
    ),
    ("Confirm labels", Cmd::Confirm, COL[0], ROW_REVIEW),
    ("Exclude last", Cmd::Exclude, COL[1], ROW_REVIEW),
    ("Fit", Cmd::Fit, COL[2], ROW_REVIEW),
    ("Validate", Cmd::Validate, COL[3], ROW_REVIEW),
    ("Commit", Cmd::Commit, COL[4], ROW_REVIEW),
    ("Undo", Cmd::Undo, COL[5], ROW_REVIEW),
    ("Activate (all apps)", Cmd::Activate, COL[6], ROW_REVIEW),
    ("Target gesture", Cmd::Target, COL[0], ROW_GUIDE),
    ("Ghost guidance", Cmd::Guidance, COL[1], ROW_GUIDE),
    ("Suggest ranges", Cmd::SuggestRanges, COL[2], ROW_GUIDE),
    ("Next range", Cmd::NextRange, COL[3], ROW_GUIDE),
    ("Delete last take", Cmd::DeleteLast, COL[5], ROW_GUIDE),
    ("Export takes", Cmd::Export, COL[6], ROW_GUIDE),
];
/// Dials share one row under the buttons; each label sits to its right.
const DIAL_Y: f32 = -0.405;
const DIAL_PINCH: (f32, f32) = (-0.64, DIAL_Y);
const DIAL_HOLD: (f32, f32) = (-0.36, DIAL_Y);
const DIAL_RANGE_START: (f32, f32) = (-0.08, DIAL_Y);
const DIAL_RANGE_END: (f32, f32) = (0.20, DIAL_Y);
const DIAL_RADIUS: f32 = 0.035;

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
    let note = format!(
        "… {} more line(s) — run `gesture-lab inspect` for everything",
        n - (max - 1)
    );
    out.push(&note);
    out.join("\n")
}

fn rect_lines(cx: f32, cy: f32, w: f32, h: f32, z: f32, color: Color) -> Line {
    let p = |x: f32, y: f32| LinePoint {
        point: [cx + x, cy + y, z].into(),
        thickness: 0.0012,
        color,
    };
    Line {
        points: vec![
            p(-w / 2.0, -h / 2.0),
            p(w / 2.0, -h / 2.0),
            p(w / 2.0, h / 2.0),
            p(-w / 2.0, h / 2.0),
        ],
        cyclic: true,
    }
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
}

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

#[derive(Default, Serialize, Deserialize)]
struct Lab {
    #[serde(skip)]
    rt: Option<Mutex<Runtime>>,
}
impl Migrate for Lab {
    type Old = Self;
}

impl Lab {
    fn with<R>(&self, f: impl FnOnce(&Runtime) -> R) -> Option<R> {
        self.rt.as_ref().map(|m| f(&m.lock().unwrap()))
    }
    fn with_mut<R>(&mut self, f: impl FnOnce(&mut Runtime) -> R) -> Option<R> {
        self.rt.as_mut().map(|m| f(m.get_mut().unwrap()))
    }
    fn run(&mut self, cmd: Cmd) {
        tracing::info!(target: "gesture_lab", "UI_PRESSED {:?}", cmd);
        self.with_mut(|rt| {
            let s = &mut rt.session;
            match cmd {
                Cmd::Rec(k) => s.begin_take(k),
                Cmd::Stop => s.end_take(),
                Cmd::Confirm => s.confirm_labels(),
                Cmd::Exclude => s.exclude_last("excluded in review"),
                Cmd::Fit => s.fit(),
                Cmd::Validate => s.validate(),
                Cmd::Commit => s.commit(),
                Cmd::Undo => s.undo(),
                Cmd::Activate => s.activate_head(),
                Cmd::Guidance => s.cycle_guidance(),
                Cmd::Target => s.cycle_target(),
                Cmd::SuggestRanges => s.suggest_ranges(),
                Cmd::NextRange => s.select_next_range(),
                Cmd::DeleteLast => s.delete_last(),
                Cmd::Export => s.export_takes(),
            }
            rt.session_shown = clip_lines(wrap(&session_text(rt), SESSION_WRAP), SESSION_MAX_LINES);
            rt.evidence_shown = wrap(&evidence_text(rt), EVIDENCE_WRAP);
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
            if rt.frames % 20 == 1 {
                rt.evidence_shown = wrap(&evidence_text(rt), EVIDENCE_WRAP);
                rt.session_shown = clip_lines(wrap(&session_text(rt), SESSION_WRAP), SESSION_MAX_LINES);
            }
        });
    }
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

fn hand_lines(hands: &[Vec<[f32; 3]>], color: Color) -> Vec<Line> {
    let mut lines = Vec::new();
    let lp = |p: [f32; 3]| LinePoint {
        point: p.into(),
        thickness: 0.003,
        color,
    };
    for pts in hands {
        // wrist→palm, then each chain from the palm
        lines.push(Line {
            points: vec![lp(pts[0]), lp(pts[1])],
            cyclic: false,
        });
        let mut chains: Vec<Vec<[f32; 3]>> = vec![
            std::iter::once(pts[1])
                .chain(pts[2..6].iter().copied())
                .collect(),
        ];
        for k in 0..4 {
            let s = 6 + k * 5;
            chains.push(
                std::iter::once(pts[1])
                    .chain(pts[s..s + 5].iter().copied())
                    .collect(),
            );
        }
        for c in chains {
            lines.push(Line {
                points: c.into_iter().map(lp).collect(),
                cyclic: false,
            });
        }
    }
    lines
}

fn zone_lines() -> Vec<Line> {
    let c = rgba_linear!(0.3, 0.5, 0.8, 0.6);
    let n = 48;
    let ring = (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            LinePoint {
                point: [
                    OBSERVE_CENTER[0] + OBSERVE_RADIUS * a.cos(),
                    OBSERVE_CENTER[1] + OBSERVE_RADIUS * a.sin(),
                    OBSERVE_CENTER[2],
                ]
                .into(),
                thickness: 0.0015,
                color: c,
            }
        })
        .collect();
    vec![Line {
        points: ring,
        cyclic: true,
    }]
}

impl Reify for Lab {
    fn reify(
        &self,
        _context: &Context,
        _tasks: impl Tasker<Self>,
        _props: (),
    ) -> impl Element<Self> {
        let (evidence, session, hands, pinch_latched, draft, ghost) = self
            .with(|rt| {
                let latched = rt.last.as_ref().is_some_and(|f| {
                    f.latches
                        .iter()
                        .any(|l| l.pose == ids::INDEX_PINCH && l.latch == PoseLatch::Active)
                });
                let ghost = match (
                    rt.session.ghost_visible(),
                    rt.session.ghost(),
                    rt.hands.first(),
                ) {
                    (true, Some(g), Some(h)) => Some((
                        gesture_lab::guidance::place(&g, h[1]),
                        g.source.describe(),
                        rt.session.guidance().opacity(),
                    )),
                    _ => None,
                };
                (
                    rt.evidence_shown.clone(),
                    rt.session_shown.clone(),
                    rt.hands.clone(),
                    latched,
                    rt.session.draft_values().clone(),
                    ghost,
                )
            })
            .unwrap_or_default();
        let (ghost_lines, ghost_label, ghost_pos) = match &ghost {
            Some((pts, label, opacity)) => (
                hand_lines(
                    std::slice::from_ref(pts),
                    rgba_linear!(0.85, 0.35, 1.0, *opacity),
                ),
                format!(
                    "GHOST — guidance only, not a target\n{}\nopacity {opacity:.1}",
                    wrap(label, 40)
                ),
                // below-left of the ghost: clear of the zone ring and of the live hand
                [pts[1][0] - 0.26, pts[1][1] - 0.035, pts[1][2]],
            ),
            None => (vec![], String::new(), [0.0, 0.0, -1.0]),
        };
        let white = rgba_linear!(0.92, 0.95, 1.0, 1.0);
        let hand_color = if pinch_latched {
            rgba_linear!(0.2, 1.0, 0.5, 1.0)
        } else {
            rgba_linear!(1.0, 0.85, 0.3, 1.0)
        };
        let title = format!(
            "Gesture Lab — {APP_ID}   local calibration/tuning lab: NO actions, NO capture, NO upload   build {}",
            &GIT_REV[..GIT_REV.len().min(10)]
        );
        let root = SpatialEl::default()
            .build()
            .child(
                Text::new(title)
                    .character_height(0.018)
                    .color(white)
                    .pos([-0.85, 0.43, PANEL_Z])
                    .build(),
            )
            .child(
                Text::new(evidence)
                    .character_height(0.0125)
                    .color(white)
                    .pos([-0.85, 0.385, PANEL_Z])
                    .build(),
            )
            .child(
                Text::new(session)
                    .character_height(0.0125)
                    .color(white)
                    .pos([0.0, 0.385, PANEL_Z])
                    .build(),
            )
            .child(
                Text::new("observation zone (field-routed hands only)")
                    .character_height(0.011)
                    .color(white)
                    .pos([
                        OBSERVE_CENTER[0] - 0.13,
                        OBSERVE_CENTER[1] - OBSERVE_RADIUS - 0.025,
                        OBSERVE_CENTER[2],
                    ])
                    .build(),
            )
            .child(LinesEl::new(zone_lines()).build())
            .child({
                // the observation frame (optionally tilted for verification): observer, hand and
                // ghost all live in it, so drawings stay faithful; the sphere stays put in the world
                let tilt = Quat::from_rotation_z(lab_tilt_deg().to_radians());
                let center = tilt.inverse() * glam::Vec3::from(OBSERVE_CENTER);
                SpatialEl(stardust_xr_fusion::spatial::Transform::from_rotation(tilt))
                    .build()
                    .child(LinesEl::new(hand_lines(&hands, hand_color)).build())
                    .child(LinesEl::new(ghost_lines).build())
                    .child(
                        Text::new(ghost_label)
                            .character_height(0.011)
                            .color(rgba_linear!(0.9, 0.6, 1.0, 1.0))
                            .pos(ghost_pos)
                            .build(),
                    )
                    .child(
                        Entity::new(Shape::Sphere {
                            radius: OBSERVE_RADIUS,
                        })
                        .pos(center.to_array())
                        .component(HandObserver)
                        .build(),
                    )
            });
        // a visible face for every button (asteroids buttons only outline on hover), tinted by
        // workflow row, plus a row heading in the same tint
        let faces = BUTTONS
            .iter()
            .map(|(_, _, x, y)| {
                rect_lines(
                    x + BTN_W / 2.0,
                    *y,
                    BTN_W - 0.006,
                    BTN_H - 0.006,
                    PANEL_Z,
                    ROWS.iter()
                        .find(|r| r.1 == *y)
                        .map(|r| r.2)
                        .unwrap_or(white),
                )
            })
            .collect::<Vec<_>>();
        let root = root
            .child(LinesEl::new(faces).build())
            .children(ROWS.iter().map(|(name, y, color)| {
                Text::new(*name)
                    .character_height(0.0105)
                    .color(*color)
                    .pos([COL[0] - 0.205, y + 0.006, PANEL_Z])
                    .build()
            }));
        let root = root.children(BUTTONS.iter().copied().map(|(label, cmd, x, y)| {
            Button::new(move |s: &mut Lab| s.run(cmd))
                .size([BTN_W, BTN_H])
                .pos([x + BTN_W / 2.0, y, PANEL_Z])
                .build()
                .child(
                    Text::new(label)
                        .character_height(0.0125)
                        .color(white)
                        .pos([-BTN_W / 2.0 + 0.012, 0.008, 0.004])
                        .build(),
                )
        }));
        let (trim_start, trim_end, which) = self
            .with(|rt| {
                rt.session.pending_ranges().map(|p| {
                    (
                        p.selected_trim().0,
                        p.selected_trim().1,
                        format!("range {} of {}", p.selected + 1, p.suggested.len()),
                    )
                })
            })
            .flatten()
            .unwrap_or((0.0, 0.0, "no ranges".into()));
        let enter_mm = draft.get(ids::PINCH_GAP_ENTER).copied().unwrap_or(0.025) * 1e3;
        let hold_ms = draft.get(ids::PALM_UP_HOLD_MS).copied().unwrap_or(300.0);
        let dial_now = self
            .with(|rt| {
                (
                    rt.dials.current("pinch", enter_mm as f32, STEP_PINCH_MM),
                    rt.dials.current("hold", hold_ms as f32, STEP_MS),
                    rt.dials.current("range.start", trim_start as f32, STEP_MS),
                    rt.dials.current("range.end", trim_end as f32, STEP_MS),
                )
            })
            .unwrap_or((
                enter_mm as f32,
                hold_ms as f32,
                trim_start as f32,
                trim_end as f32,
            ));
        root.child(
            Dial::create(dial_now.0, |s: &mut Lab, v: f32| {
                s.with_mut(|rt| {
                    rt.dials.set("pinch", v);
                    rt.session.set_param(ids::PINCH_GAP_ENTER, (quantize(v, STEP_PINCH_MM) as f64 / 1e3 * 1e4).round() / 1e4)
                });
                tracing::info!(target: "gesture_lab", "LAB_EVENT {{\"event\":\"dial\",\"id\":\"{}\",\"display_mm\":{v:.2}}}", ids::PINCH_GAP_ENTER);
            })
            .radius(DIAL_RADIUS)
            .thickness(0.01)
            .turn_unit_amount(10.0)
            .range(5.0..80.0)
            .rot(Quat::IDENTITY)
            .pos([DIAL_PINCH.0, DIAL_PINCH.1, PANEL_Z])
            .build(),
        )
        .child(Text::new(format!("Pinch enter (dial)\n{enter_mm:.1} mm  — 10 mm/turn")).character_height(0.0125).color(white).pos([DIAL_PINCH.0 + DIAL_RADIUS + 0.01, DIAL_PINCH.1 + 0.015, PANEL_Z]).build())
        .child(
            Dial::create(dial_now.1, |s: &mut Lab, v: f32| {
                s.with_mut(|rt| {
                    rt.dials.set("hold", v);
                    rt.session.set_param(ids::PALM_UP_HOLD_MS, v.round() as f64)
                });
                tracing::info!(target: "gesture_lab", "LAB_EVENT {{\"event\":\"dial\",\"id\":\"{}\",\"display_ms\":{v:.1}}}", ids::PALM_UP_HOLD_MS);
            })
            .radius(DIAL_RADIUS)
            .thickness(0.01)
            .turn_unit_amount(500.0)
            .range(50.0..3000.0)
            .pos([DIAL_HOLD.0, DIAL_HOLD.1, PANEL_Z])
            .build(),
        )
        .child(
            Dial::create(dial_now.2, |s: &mut Lab, v: f32| {
                s.with_mut(|rt| {
                    rt.dials.set("range.start", v);
                    rt.session.set_range_trim(true, v.round() as f64)
                });
                tracing::info!(target: "gesture_lab", "LAB_EVENT {{\"event\":\"dial\",\"id\":\"range.start_ms\",\"display_ms\":{v:.1}}}");
            })
            .radius(DIAL_RADIUS)
            .thickness(0.01)
            .turn_unit_amount(500.0)
            .range(-1000.0..1000.0)
            .pos([DIAL_RANGE_START.0, DIAL_RANGE_START.1, PANEL_Z])
            .build(),
        )
        .child(Text::new(format!("Range start (trim)\n{trim_start:+.0} ms  — {which}")).character_height(0.0125).color(white).pos([DIAL_RANGE_START.0 + DIAL_RADIUS + 0.01, DIAL_RANGE_START.1 + 0.015, PANEL_Z]).build())
        .child(
            Dial::create(dial_now.3, |s: &mut Lab, v: f32| {
                s.with_mut(|rt| {
                    rt.dials.set("range.end", v);
                    rt.session.set_range_trim(false, v.round() as f64)
                });
                tracing::info!(target: "gesture_lab", "LAB_EVENT {{\"event\":\"dial\",\"id\":\"range.end_ms\",\"display_ms\":{v:.1}}}");
            })
            .radius(DIAL_RADIUS)
            .thickness(0.01)
            .turn_unit_amount(500.0)
            .range(-1000.0..1000.0)
            .pos([DIAL_RANGE_END.0, DIAL_RANGE_END.1, PANEL_Z])
            .build(),
        )
        .child(Text::new(format!("Range end (trim)\n{trim_end:+.0} ms  — {which}")).character_height(0.0125).color(white).pos([DIAL_RANGE_END.0 + DIAL_RADIUS + 0.01, DIAL_RANGE_END.1 + 0.015, PANEL_Z]).build())
        .child(Text::new(format!("Palm-up hold (dial)\n{hold_ms:.0} ms  — 500 ms/turn")).character_height(0.0125).color(white).pos([DIAL_HOLD.0 + DIAL_RADIUS + 0.01, DIAL_HOLD.1 + 0.015, PANEL_Z]).build())
    }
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
        for (label, _, x, y) in BUTTONS {
            let (sx, sy) = screen_of([x + BTN_W / 2.0, *y, PANEL_Z]);
            tracing::info!(target: "gesture_lab", "UI_TARGET button \"{label}\" {sx} {sy}");
            // client-root metres, for driving with the simulated hand (pokes)
            tracing::info!(target: "gesture_lab", "WORLD_TARGET button \"{label}\" {} {} {}", x + BTN_W / 2.0, y, PANEL_Z);
        }
        for (name, (x, y)) in [
            ("Pinch enter", DIAL_PINCH),
            ("Palm-up hold", DIAL_HOLD),
            ("Range start", DIAL_RANGE_START),
            ("Range end", DIAL_RANGE_END),
        ] {
            let (sx, sy) = screen_of([x, y, PANEL_Z]);
            let (ex, _) = screen_of([x + DIAL_RADIUS, y, PANEL_Z]);
            tracing::info!(target: "gesture_lab", "UI_TARGET dial \"{name}\" {sx} {sy} r={}", ex - sx);
            tracing::info!(target: "gesture_lab", "WORLD_TARGET dial \"{name}\" {x} {y} {PANEL_Z} r={DIAL_RADIUS}");
        }
        self.rt = Some(Mutex::new(Runtime {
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
        }));
    }
    fn on_frame(&mut self, _context: &Context, _info: &FrameInfo) {
        if let Some(n) = self.with(|rt| rt.frames)
            && n == 30
        {
            tracing::info!(target: "gesture_lab", "GESTURE_LAB_READY frames={n}");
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

    #[test]
    fn buttons_and_dials_do_not_overlap_on_screen() {
        let rect = |x: f32, y: f32| {
            (
                screen_of([x, y + BTN_H / 2.0, PANEL_Z]),
                screen_of([x + BTN_W, y - BTN_H / 2.0, PANEL_Z]),
            )
        };
        let rects: Vec<_> = BUTTONS
            .iter()
            .map(|(l, _, x, y)| (*l, rect(*x, *y)))
            .collect();
        for (i, (a, ((ax0, ay0), (ax1, ay1)))) in rects.iter().enumerate() {
            assert!(
                *ax0 >= 0 && *ax1 <= SCREEN.0 as i32 && *ay0 >= 0 && *ay1 <= SCREEN.1 as i32,
                "{a} off screen"
            );
            for (b, ((bx0, by0), (bx1, by1))) in &rects[i + 1..] {
                assert!(
                    ax1 <= bx0 || bx1 <= ax0 || ay1 <= by0 || by1 <= ay0,
                    "{a} overlaps {b}"
                );
            }
        }
        for (_, (x, y)) in [
            ("p", DIAL_PINCH),
            ("h", DIAL_HOLD),
            ("s", DIAL_RANGE_START),
            ("e", DIAL_RANGE_END),
        ] {
            let (_, bottom) = screen_of([x, y - DIAL_RADIUS, PANEL_Z]);
            let (_, top) = screen_of([x, y + DIAL_RADIUS, PANEL_Z]);
            assert!(bottom <= SCREEN.1 as i32, "dial clipped at the bottom");
            assert!(
                rects.iter().all(|(_, ((_, _), (_, by1)))| *by1 <= top),
                "dial overlaps a button row"
            );
        }
    }
}
