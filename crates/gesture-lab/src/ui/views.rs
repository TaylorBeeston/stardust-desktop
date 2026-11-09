//! Everything the lab draws, as plain data (`Scene`): text, mesh placements and tube lines.
//! `main.rs` turns a `Scene` into asteroids elements. Pure functions of a `Model` snapshot,
//! so the look can be unit-tested and timed without a server.

use super::elements::Feel;
use super::geom::{self, lp};
use super::layout::*;
use super::theme::*;
use gesture_lab::fit::FitOutcome;
use glam::{Quat, Vec3};
use stardust_xr_fusion::{
    drawable::{Line, XAlign, YAlign},
    spatial::Transform,
    types::Color,
};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct TextSpec {
    pub text: String,
    pub size: f32,
    pub color: Color,
    pub transform: Transform,
    pub ax: XAlign,
    pub ay: YAlign,
}

#[derive(Default)]
pub struct Scene {
    /// lines that only change when state changes
    pub lines: Vec<Line>,
    /// lines that animate every frame (hover glows, needles, breathing)
    pub live: Vec<Line>,
    /// keyed text (the key includes the colour: text colour can't change after creation)
    pub texts: Vec<(String, TextSpec)>,
    /// keyed mesh placements: (key, mesh name, transform)
    pub models: Vec<(String, &'static str, [f32; 2], Transform)>,
}
impl Scene {
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        key: impl Into<String>,
        s: impl Into<String>,
        size: f32,
        tone: Tone,
        alpha: f32,
        t: Transform,
        ax: XAlign,
        ay: YAlign,
    ) {
        let key = format!("{}|{:?}{:.2}", key.into(), tone.0, alpha);
        self.texts.push((
            key,
            TextSpec {
                text: s.into(),
                size,
                color: tone.a(alpha),
                transform: t,
                ax,
                ay,
            },
        ));
    }
    pub fn model(
        &mut self,
        key: impl Into<String>,
        mesh: &'static str,
        size: [f32; 2],
        t: Transform,
    ) {
        self.models.push((key.into(), mesh, size, t));
    }
}

/// The live value of the target's most limiting gate, for meters.
#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    pub label: &'static str,
    pub value: Option<f32>,
    pub enter: f32,
    pub exit: f32,
    pub at_most: bool,
    pub metres: bool,
    pub active: bool,
}

/// One take chip in Teach.
#[derive(Clone, Debug, PartialEq)]
pub struct ChipView {
    pub title: String,
    pub sub: String,
    pub verdict: gesture_lab::session::CardVerdict,
    /// pokeable (one poke discards)
    pub discardable: bool,
}

/// What the Play step shows (filled by the playground).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PlayView {
    /// (gesture name, count recognised, challenge text, done)
    pub rows: Vec<(&'static str, u32, String, bool)>,
    pub score: u32,
}

/// Everything the scene depends on (a snapshot; no locks held while drawing).
pub struct Model<'a> {
    pub view: &'a View,
    pub controls: &'a [Ctl],
    pub dials: &'a [DialSpec],
    pub feel: &'a HashMap<&'static str, Feel>,
    /// eased 0..1 hover and fingertip push per control id
    pub hover: &'a HashMap<&'static str, f32>,
    pub push: &'a HashMap<&'static str, f32>,
    pub now: f32,
    pub gate: Option<Gate>,
    /// eased needle position, 0..1 along the meter axis
    pub needle: f32,
    pub fit: Option<&'a FitOutcome>,
    pub ranges: Option<(usize, usize, f64, f64)>,
    pub done: [bool; 5],
    /// Teach: the newest take chips (≤ 6), drawn in CHIP slots
    pub chips: Vec<ChipView>,
    /// (fit examples, fit near-misses, fresh check examples, fresh check near-misses)
    pub pools: (usize, usize, usize, usize),
    pub save: Option<gesture_lab::session::SaveOutcome>,
    pub pinned: bool,
    /// per gesture (target id, "tuned · rev 2" / "default")
    pub statuses: Vec<(&'static str, String)>,
    /// marks for the Try track: (value, positive) from fit takes
    pub marks: Vec<(f32, bool)>,
    /// playground summary lines (Play step)
    pub play: Option<PlayView>,
    /// Try: recognitions under the draft since entering Try, and when the last one was
    pub try_hits: u32,
    pub try_flash: Option<f32>,
    pub suggested: Option<Step>,
    pub dial_values: HashMap<&'static str, f32>,
    pub recording: Option<(String, u64)>,
    pub ghost_mode: &'a str,
    pub celebrate: Option<(f32, bool)>,
    pub inspector_text: Option<(&'a str, &'a str)>,
    pub build: &'a str,
}

fn world(t: &Transform, p: Vec3) -> Vec3 {
    let tr = Vec3::from(t.translation);
    let r = Quat::from(t.rotation);
    tr + r * p
}
fn on(s: Surface, x: f32, y: f32, lift: f32) -> Transform {
    s.at(x, y, lift)
}
fn rounded_rect(t: &Transform, w: f32, h: f32, r: f32, z: f32) -> Vec<Vec3> {
    let (cx, cy) = (w / 2.0 - r, h / 2.0 - r);
    let mut pts = Vec::new();
    for (k, c) in [
        (0.0, (cx, cy)),
        (1.0, (-cx, cy)),
        (2.0, (-cx, -cy)),
        (3.0, (cx, -cy)),
    ] {
        for i in 0..=5 {
            let a = (k + i as f32 / 5.0) * std::f32::consts::FRAC_PI_2;
            pts.push(world(t, Vec3::new(c.0 + a.cos() * r, c.1 + a.sin() * r, z)));
        }
    }
    pts
}
fn ring(pts: Vec<Vec3>, thick: f32, color: Color) -> Line {
    Line {
        points: pts.into_iter().map(|p| lp(p, thick, color)).collect(),
        cyclic: true,
    }
}
fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn breath(now: f32, hz: f32) -> f32 {
    0.5 - 0.5 * (now * hz * std::f32::consts::TAU).cos()
}

pub const CAP_LIFT: f32 = 0.008;
pub const PILL: [f32; 2] = [0.150, 0.036];

/// Mesh name for a control's cap.
pub fn cap_mesh(look: Look) -> &'static str {
    match look {
        Look::Primary => "cap.primary",
        Look::Stop => "cap.stop",
        Look::Tile => "cap.tile",
        _ => "cap.slate",
    }
}

pub fn build(m: &Model) -> Scene {
    let mut s = Scene::default();
    plates(&mut s, m);
    header(&mut s, m);
    rail(&mut s, m);
    card(&mut s, m);
    for c in m.controls {
        button(&mut s, m, c);
    }
    for d in m.dials {
        dial(&mut s, m, d);
    }
    stage(&mut s, m.gate.is_some());
    if let Some((t0, big)) = m.celebrate {
        celebration(&mut s, m.now - t0, big);
    }
    if let Some((evidence, session)) = m.inspector_text {
        wings(&mut s, m, evidence, session);
    }
    s
}

/// A sparse, dim planetarium sky behind the lab (2.2–2.8 m away, never in front of a panel):
/// depth and mood without detail to read. Deterministic, so it never shimmers.
/// Geometry that never changes (the sky and the stage's ticks, rings and dome): built once
/// and sent once (`main.rs` keeps it in a versioned element instead of rebuilding and
/// diffing it every frame).
pub fn decor() -> Vec<Line> {
    let mut out = Vec::new();
    stars(&mut out);
    let palm = Vec3::from(gesture_lab::STAGE_PALM);
    let floor = palm - Vec3::Y * STAGE_DROP;
    for i in 0..72 {
        let a = i as f32 / 72.0 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let major = i % 9 == 0;
        let (r0, r1) = if major {
            (STAGE_R - 0.016, STAGE_R + 0.004)
        } else {
            (STAGE_R - 0.007, STAGE_R)
        };
        let c = if major { ICE.a(0.6) } else { MIST.a(0.35) };
        out.push(geom::tube(
            floor + d * r0 + Vec3::Y * 0.001,
            floor + d * r1 + Vec3::Y * 0.001,
            0.0007,
            0.0007,
            c,
            c,
        ));
    }
    out.push(geom::arc(
        floor + Vec3::Y * 0.001,
        Vec3::X,
        Vec3::Z,
        STAGE_R + 0.010,
        0.0,
        std::f32::consts::TAU,
        0.0008,
        ICE.a(0.35),
        96,
    ));
    out.push(geom::arc(
        floor + Vec3::Y * 0.001,
        Vec3::X,
        Vec3::Z,
        STAGE_R * 0.45,
        0.0,
        std::f32::consts::TAU,
        0.0006,
        ICE.a(0.22),
        64,
    ));
    // the dome: two faint latitude rings say "this volume", without walls
    for (h, k) in [(0.055, 0.86), (0.105, 0.55)] {
        out.push(geom::arc(
            floor + Vec3::Y * h,
            Vec3::X,
            Vec3::Z,
            STAGE_R * k,
            0.0,
            std::f32::consts::TAU,
            0.0005,
            ICE.a(0.16),
            96,
        ));
    }
    out
}

fn stars(out: &mut Vec<Line>) {
    let mut seed = 0x9e37_79b9u32;
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed as f32) / (u32::MAX as f32)
    };
    for i in 0..140 {
        let az = (rnd() * 2.0 - 1.0) * 1.25;
        let el = -0.30 + rnd() * 1.0;
        let r = 2.2 + rnd() * 0.6;
        let d = Vec3::new(az.sin() * el.cos(), el.sin(), -az.cos() * el.cos());
        let size = 0.0035 + rnd().powi(3) * 0.006;
        let tone = if i % 7 == 0 {
            AMBER.mix(BONE, 0.6)
        } else if i % 3 == 0 {
            ICE.mix(BONE, 0.4)
        } else {
            BONE
        };
        let a = 0.25 + rnd() * 0.45;
        out.push(geom::dot(d * r, size, -d, 0.001, tone.a(a)));
    }
}

fn plates(s: &mut Scene, m: &Model) {
    let mid = |y: (f32, f32)| (y.0 + y.1) / 2.0;
    s.model(
        "plate.main",
        "plate.main",
        [0.0; 2],
        MAIN.at(0.0, mid(MAIN_Y), -0.002),
    );
    if m.view.inspector {
        s.model(
            "plate.wing.l",
            "plate.wing.l",
            [0.0; 2],
            WING_L.at(0.0, mid(WING_Y), -0.002),
        );
        s.model(
            "plate.wing.r",
            "plate.wing.r",
            [0.0; 2],
            WING_R.at(0.0, mid(WING_Y), -0.002),
        );
    }
}

fn header(s: &mut Scene, m: &Model) {
    let x0 = -MAIN_HALF_W + 0.018;
    // the mark: thumb (ice) meets index (amber), a pinch in two dots and an arc
    let mt = MAIN.at(x0 + 0.008, Y_HEADER, 0.003);
    let mp = |x: f32, y: f32| world(&mt, Vec3::new(x, y, 0.0));
    s.lines
        .push(geom::sphere(mp(-0.0028, -0.002), 0.0030, ICE.c(), Vec3::Z));
    s.lines
        .push(geom::sphere(mp(0.0030, -0.002), 0.0030, AMBER.c(), Vec3::Z));
    s.lines.push(geom::poly(
        &(0..=8)
            .map(|i| {
                let a = std::f32::consts::PI * i as f32 / 8.0;
                mp(-0.0058 * a.cos(), -0.002 + 0.0085 * a.sin())
            })
            .collect::<Vec<_>>(),
        0.0007,
        MIST.a(0.8),
    ));
    let x0 = x0 + 0.020;
    s.text(
        "wordmark",
        "Gesture Lab",
        TITLE,
        BONE,
        1.0,
        on(MAIN, x0, Y_HEADER + 0.001, 0.001),
        XAlign::Left,
        YAlign::Center,
    );
    // the safety promise as a calm chip, not a headline
    let chip_x = -0.022;
    let chip_w = PILL[0];
    s.model(
        "chip.status",
        "pill",
        PILL,
        on(MAIN, chip_x, Y_HEADER, 0.001),
    );
    let dot = world(
        &on(MAIN, chip_x - chip_w / 2.0 + 0.012, Y_HEADER, 0.004),
        Vec3::ZERO,
    );
    s.lines.push(geom::sphere(dot, 0.0028, ICE.c(), Vec3::Z));
    s.text(
        "status",
        "local only · no actions\nno capture · no upload",
        CAPTION,
        MIST,
        1.0,
        on(MAIN, chip_x - chip_w / 2.0 + 0.020, Y_HEADER, 0.004),
        XAlign::Left,
        YAlign::Center,
    );
    let _ = m;
}

fn rail(s: &mut Scene, m: &Model) {
    let cur = m.view.step.index();
    let n = Step::ALL.len();
    let pts: Vec<Vec3> = (0..n)
        .map(|i| MAIN.point(RAIL_X0 + RAIL_PITCH * i as f32, Y_RAIL, 0.002))
        .collect();
    let name = TARGETS
        .iter()
        .find(|t| t.1 == m.view.target)
        .map(|t| t.2)
        .unwrap_or("?");
    s.text(
        format!("rail.tuning.{name}"),
        format!("tuning: {name}"),
        CAPTION,
        ICE,
        1.0,
        on(
            MAIN,
            RAIL_X0 + RAIL_PITCH * (n as f32 - 0.5) + 0.010,
            Y_RAIL - 0.004,
            0.001,
        ),
        XAlign::Left,
        YAlign::Center,
    );
    for i in 0..n - 1 {
        // a segment lights once the step it leaves is done and the next is done or current
        let done = m.done[i] && (m.done[i + 1] || i + 1 == cur);
        let c = if done { ICE.a(0.55) } else { MIST.a(0.30) };
        s.lines
            .push(geom::tube(pts[i], pts[i + 1], 0.0011, 0.0011, c, c));
    }
    for (i, step) in Step::ALL.iter().enumerate() {
        let p = pts[i];
        let is_cur = i == cur;
        let done = m.done[i];
        let n = Quat::from(
            MAIN.at(RAIL_X0 + RAIL_PITCH * i as f32, Y_RAIL, 0.0)
                .rotation,
        ) * Vec3::Z;
        let t = MAIN.at(RAIL_X0 + RAIL_PITCH * i as f32, Y_RAIL, 0.003);
        if is_cur {
            s.lines.push(geom::dot(p, 0.0085, n, 0.003, AMBER.c()));
            s.lines.push(ring(
                rounded_rect(&t, 0.026, 0.026, 0.013, 0.0),
                0.0009,
                AMBER.a(0.55),
            ));
        } else if done {
            s.lines
                .push(geom::dot(p, 0.0085, n, 0.003, ICE.k(0.85).c()));
            s.lines.push(geom::check(
                world(&t, Vec3::new(0.0, 0.0, 0.0025)),
                0.010,
                0.0011,
                VOID.c(),
            ));
        } else {
            s.lines
                .push(geom::dot(p, 0.0085, n, 0.003, SLATE.k(1.6).c()));
            s.lines.push(ring(
                rounded_rect(&t, 0.017, 0.017, 0.0085, 0.0),
                0.0007,
                MIST.a(0.6),
            ));
        }
        if m.suggested == Some(*step) && !is_cur {
            let b = breath(m.now, PULSE_HZ);
            s.live.push(ring(
                rounded_rect(&t, 0.030, 0.030, 0.015, 0.0),
                0.0012,
                AMBER.a(0.18 + 0.30 * b),
            ));
        }
        let (tone, a) = if is_cur {
            (BONE, 1.0)
        } else if done {
            (ICE, 1.0)
        } else {
            (MIST, 1.0)
        };
        s.text(
            format!("rail.{i}"),
            step.name(),
            CAPTION,
            tone,
            a,
            on(MAIN, RAIL_X0 + RAIL_PITCH * i as f32, Y_RAIL - 0.022, 0.001),
            XAlign::Center,
            YAlign::Center,
        );
    }
}

fn recording_badge(s: &mut Scene, m: &Model, what: &str, obs: u64) {
    let b = breath(m.now, BREATH_HZ * 2.0);
    let c = MAIN.point(-0.205, Y_VISUAL, 0.003);
    let n = Quat::from(MAIN.at(-0.205, Y_VISUAL, 0.0).rotation) * Vec3::Z;
    s.live
        .push(geom::dot(c, 0.010 + 0.002 * b, n, 0.003, ROSE.c()));
    s.live.push(ring(
        rounded_rect(&MAIN.at(-0.205, Y_VISUAL, 0.003), 0.034, 0.034, 0.017, 0.0),
        0.0010,
        ROSE.a(0.25 + 0.3 * b),
    ));
    s.text(
        "rec.what",
        format!("Recording {what}"),
        TITLE,
        BONE,
        1.0,
        on(MAIN, -0.180, Y_VISUAL + 0.010, 0.001),
        XAlign::Left,
        YAlign::Center,
    );
    s.text(
        "rec.obs",
        format!("{}+ samples · press Stop take when done", obs / 50 * 50),
        CAPTION,
        MIST,
        1.0,
        on(MAIN, -0.180, Y_VISUAL - 0.014, 0.001),
        XAlign::Left,
        YAlign::Center,
    );
    meter(s, m, 0.040, 0.205, &[]);
}

/// Glyph sketches for the three gestures (tile-local, metres).
fn glyph(target: &str, t: &Transform, c: Color, s: &mut Vec<Line>) {
    let w = |x: f32, y: f32| world(t, Vec3::new(x, y, 0.0015));
    match target {
        "index_pinch" => {
            s.push(geom::poly(
                &[w(-0.012, -0.010), w(-0.004, 0.006), w(0.002, 0.011)],
                0.0012,
                c,
            ));
            s.push(geom::poly(
                &[w(-0.012, -0.010), w(0.004, -0.004), w(0.006, 0.008)],
                0.0012,
                c,
            ));
            s.push(geom::sphere(w(0.004, 0.010), 0.0022, c, Vec3::Z));
        }
        "palm_up_hold" => {
            let pts: Vec<Vec3> = (0..=10)
                .map(|i| {
                    let a = std::f32::consts::PI * (1.0 - i as f32 / 10.0);
                    w(a.cos() * 0.013, -0.004 - a.sin() * 0.006)
                })
                .collect();
            s.push(geom::poly(&pts, 0.0012, c));
            s.push(geom::poly(&[w(0.0, -0.002), w(0.0, 0.012)], 0.0010, c));
            s.push(geom::poly(
                &[w(-0.004, 0.008), w(0.0, 0.013), w(0.004, 0.008)],
                0.0010,
                c,
            ));
        }
        _ => {
            for k in 0..5 {
                let a = (60.0 + 15.0 * k as f32).to_radians() + if k == 0 { -0.5 } else { 0.0 };
                s.push(geom::poly(
                    &[
                        w(0.0, -0.008),
                        w(a.cos() * -0.014, -0.008 + a.sin() * 0.020),
                    ],
                    0.0010,
                    c,
                ));
            }
            s.push(geom::sphere(w(0.0, -0.008), 0.0030, c, Vec3::Z));
        }
    }
}

fn tile_face(s: &mut Scene, c: &Ctl, target: &str, status: &str) {
    let lift = CAP_LIFT + 0.0012;
    let t = c.surface.at(c.x, c.y, lift);
    let tone = if c.on { AMBER } else { MIST };
    glyph(
        target,
        &c.surface.at(c.x, c.y + 0.022, lift),
        tone.c(),
        &mut s.lines,
    );
    let blurb = match target {
        "index_pinch" => "thumb meets index",
        "palm_up_hold" => "palm to the sky, hold",
        _ => "all five fingers wide apart",
    };
    s.text(
        format!("tile.blurb.{target}"),
        blurb,
        CAPTION,
        MIST,
        1.0,
        c.surface.at(c.x, c.y - 0.026, lift),
        XAlign::Center,
        YAlign::Center,
    );
    let tuned = status.starts_with("tuned");
    s.text(
        format!("tile.status.{target}.{tuned}"),
        status,
        CAPTION,
        if tuned { ICE } else { MIST },
        if tuned { 1.0 } else { 0.7 },
        c.surface.at(c.x, c.y - 0.039, lift),
        XAlign::Center,
        YAlign::Center,
    );
    if c.on {
        s.lines.push(ring(
            rounded_rect(
                &c.surface.at(c.x, c.y, CAP_LIFT + 0.0008),
                c.size[0] - 0.002,
                c.size[1] - 0.002,
                0.012,
                0.0,
            ),
            0.0012,
            AMBER.a(0.9),
        ));
        s.lines.push(geom::check(
            world(
                &t,
                Vec3::new(c.size[0] / 2.0 - 0.014, c.size[1] / 2.0 - 0.013, 0.0),
            ),
            0.011,
            0.0010,
            AMBER.c(),
        ));
    }
    let _ = t;
}

/// Axis range for a gate (display units: mm for metres).
fn axis(g: &Gate) -> (f32, f32, f32) {
    let k = if g.metres { 1000.0 } else { 1.0 };
    let top = g.enter.max(g.exit) * k;
    let (lo, hi) = if !g.metres {
        (0.0, 1.0)
    } else if g.at_most {
        (0.0, (top * 2.2).max(10.0))
    } else {
        ((g.enter.min(g.exit) * k * 0.5).max(0.0), top * 1.45)
    };
    (lo, hi, k)
}

pub fn needle_target(g: &Gate) -> f32 {
    let (lo, hi, k) = axis(g);
    g.value
        .map(|v| ((v * k - lo) / (hi - lo)).clamp(0.0, 1.0))
        .unwrap_or(0.0)
}

/// A horizontal track from `x0` to `x1` at `y`: the pass band (amber), the hysteresis band
/// (hatched), tick labels, and evidence marks. Returns the axis mapping.
#[allow(clippy::too_many_arguments)]
fn track(
    s: &mut Scene,
    key: &str,
    g: &Gate,
    x0: f32,
    x1: f32,
    y: f32,
    live: Option<f32>,
    marks: &[(f32, bool)],
) {
    let (lo, hi, k) = axis(g);
    let px = |v: f32| x0 + (x1 - x0) * ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    let p = |x: f32, dy: f32| MAIN.point(x, y + dy, 0.002);
    // base rail
    s.lines.push(geom::tube(
        p(x0, 0.0),
        p(x1, 0.0),
        0.0016,
        0.0016,
        SLATE.k(2.0).c(),
        SLATE.k(2.0).c(),
    ));
    let (e, x) = (g.enter * k, g.exit * k);
    let (band0, band1) = if g.at_most { (lo, e) } else { (e, hi) };
    s.lines.push(geom::tube(
        p(px(band0), 0.0),
        p(px(band1), 0.0),
        0.0034,
        0.0034,
        AMBER.a(0.75),
        AMBER.a(0.75),
    ));
    // hysteresis: hatched between enter and exit
    let (h0, h1) = (px(e.min(x)), px(e.max(x)));
    let n = (((h1 - h0) / 0.004) as usize).max(1);
    for i in 0..=n {
        let xx = h0 + (h1 - h0) * i as f32 / n as f32;
        s.lines.push(geom::tube(
            p(xx - 0.0015, -0.004),
            p(xx + 0.0015, 0.004),
            0.0005,
            0.0005,
            MIST.a(0.55),
            MIST.a(0.55),
        ));
    }
    // threshold ticks + labels
    let fmt = |v: f32| {
        if g.metres {
            format!("{v:.1} mm")
        } else {
            format!("{v:.2}")
        }
    };
    let cmp = if g.at_most { "≤" } else { "≥" };
    s.lines.push(geom::tube(
        p(px(e), -0.009),
        p(px(e), 0.009),
        0.0009,
        0.0009,
        AMBER.c(),
        AMBER.c(),
    ));
    s.lines.push(geom::tube(
        p(px(x), -0.007),
        p(px(x), 0.007),
        0.0007,
        0.0007,
        MIST.c(),
        MIST.c(),
    ));
    s.text(
        format!("{key}.enter"),
        format!("enter {cmp} {}", fmt(e)),
        CAPTION,
        AMBER,
        1.0,
        on(MAIN, px(e), y + 0.018, 0.001),
        XAlign::Center,
        YAlign::Center,
    );
    s.text(
        format!("{key}.exit"),
        format!("exit {}", fmt(x)),
        CAPTION,
        MIST,
        1.0,
        on(MAIN, px(x), y - 0.018, 0.001),
        XAlign::Center,
        YAlign::Center,
    );
    for &(v, positive) in marks {
        let c = p(px(v * k), 0.0);
        let nrm = Quat::from(MAIN.at(px(v * k), y, 0.0).rotation) * Vec3::Z;
        if positive {
            s.lines.push(geom::dot(
                c + nrm * 0.002,
                0.0042,
                nrm,
                0.002,
                AMBER.mix(BONE, 0.35).c(),
            ));
        } else {
            s.lines.push(ring(
                rounded_rect(&MAIN.at(px(v * k), y, 0.003), 0.009, 0.009, 0.0045, 0.0),
                0.0009,
                ROSE.c(),
            ));
        }
    }
    if let Some(t) = live {
        let xx = x0 + (x1 - x0) * t;
        let c = if g.active { AMBER } else { BONE };
        s.live.push(geom::tube(
            p(xx, -0.011),
            p(xx, 0.011),
            0.0013,
            0.0013,
            c.c(),
            c.c(),
        ));
        s.live
            .push(geom::sphere(p(xx, 0.012), 0.0024, c.c(), Vec3::Y));
    }
}

fn meter(s: &mut Scene, m: &Model, x0: f32, x1: f32, marks: &[(f32, bool)]) {
    let Some(g) = &m.gate else {
        s.text(
            "meter.none",
            "Hold your hand over the stage below",
            BODY,
            MIST,
            1.0,
            on(MAIN, (x0 + x1) / 2.0, Y_VISUAL, 0.001),
            XAlign::Center,
            YAlign::Center,
        );
        return;
    };
    s.text(
        "meter.label",
        g.label,
        CAPTION,
        MIST,
        1.0,
        on(MAIN, x0, Y_VISUAL + 0.030, 0.001),
        XAlign::Left,
        YAlign::Center,
    );
    let v = g
        .value
        .map(|v| {
            if g.metres {
                format!("{:.0} mm", v * 1e3)
            } else {
                format!("{v:.2}")
            }
        })
        .unwrap_or_else(|| "—".into());
    let (tone, word) = if g.active {
        (AMBER, "  ● on")
    } else {
        (BONE, "")
    };
    s.text(
        "meter.value",
        format!("{v}{word}"),
        BODY,
        tone,
        1.0,
        on(MAIN, x1, Y_VISUAL + 0.030, 0.001),
        XAlign::Right,
        YAlign::Center,
    );
    track(
        s,
        "meter",
        g,
        x0,
        x1,
        Y_VISUAL - 0.004,
        Some(m.needle),
        marks,
    );
}

fn ranges(s: &mut Scene, (sel, n, start, end): (usize, usize, f64, f64)) {
    s.text(
        "ranges.title",
        format!("Range {} of {n}", sel + 1),
        BODY,
        BONE,
        1.0,
        on(MAIN, -0.205, Y_VISUAL + 0.025, 0.001),
        XAlign::Left,
        YAlign::Center,
    );
    s.text(
        "ranges.trim",
        format!("start {start:+.0} ms · end {end:+.0} ms"),
        CAPTION,
        MIST,
        1.0,
        on(MAIN, -0.205, Y_VISUAL + 0.006, 0.001),
        XAlign::Left,
        YAlign::Center,
    );
}

fn step_copy(step: Step, noun: &str) -> (String, String) {
    match step {
        Step::Pick => ("Pick a gesture".into(), "The hand on the stage shows how it's done.\nPoke a card; you can switch any time.".into()),
        Step::Teach => ("Teach it".into(), format!("Do a {noun} a few times, then a near-miss (close, not a {noun}).")),
        Step::Try => ("Try it live".into(), format!("Do a {noun} and watch your hand cross the amber band.\nTurn the dial to make it stricter or looser.")),
        Step::Save => ("Save".into(), format!("One poke checks your {noun} on takes I didn't tune on,\nthen turns it on for every app.")),
        Step::Play => ("Playground".into(), "Use each gesture: pinch to grab and toss, palm up\nto hold the light, open hand to push.".into()),
    }
}

fn card(s: &mut Scene, m: &Model) {
    let step = m.view.step;
    let noun = target_noun(&m.view.target);
    let x0 = -MAIN_HALF_W + 0.018;
    if m.view.done_open {
        done_card(s, m);
        return;
    }
    let (title, mut text) = step_copy(step, noun);
    if step == Step::Teach {
        use gesture_lab::session::{NEED_CHECK, NEED_FIT, count_of};
        let (fp, fneg, cp, cneg) = m.pools;
        text = format!(
            "{text}\nLearn from: {}/{} · {}/{}     Save check: {}/{}",
            fp.min(NEED_FIT.0),
            count_of(NEED_FIT.0, noun),
            fneg.min(NEED_FIT.1),
            count_of(NEED_FIT.1, "near-miss"),
            (cp + cneg).min(NEED_CHECK.0 + NEED_CHECK.1),
            NEED_CHECK.0 + NEED_CHECK.1
        );
    }
    s.text(
        "title",
        format!("{}  {title}", step.index() + 1),
        DISPLAY,
        BONE,
        1.0,
        on(MAIN, x0, Y_TITLE, 0.001),
        XAlign::Left,
        YAlign::Center,
    );
    s.text(
        format!("copy.{:?}.{noun}", step),
        text,
        BODY,
        MIST,
        1.0,
        on(MAIN, x0, Y_TEXT, 0.001),
        XAlign::Left,
        YAlign::Top,
    );
    if step != Step::Teach || m.recording.is_some() {
        let a = MAIN.point(-MAIN_HALF_W + 0.018, Y_VISUAL + 0.040, 0.001);
        let b = MAIN.point(MAIN_HALF_W - 0.018, Y_VISUAL + 0.040, 0.001);
        s.lines
            .push(geom::tube(a, b, 0.0004, 0.0004, MIST.a(0.18), MIST.a(0.18)));
    }
    if let Some((what, obs)) = &m.recording {
        recording_badge(s, m, what, *obs);
        return;
    }
    if let Some(r) = m.ranges {
        ranges(s, r);
        return;
    }
    match step {
        Step::Pick => {
            for (id, t, _) in TARGETS {
                if let Some(c) = m.controls.iter().find(|c| c.id == id) {
                    let st = m
                        .statuses
                        .iter()
                        .find(|(g, _)| *g == t)
                        .map(|(_, s)| s.as_str())
                        .unwrap_or("default");
                    tile_face(s, c, t, st);
                }
            }
            s.text(
                format!("demo.caption.{noun}"),
                demo_caption(&m.view.target),
                BODY,
                ICE,
                1.0,
                on(MAIN, 0.0, Y_ACTIONS - 0.004, 0.001),
                XAlign::Center,
                YAlign::Center,
            );
        }
        Step::Teach => teach_chips(s, m),
        Step::Try => try_view(s, m),
        Step::Save => save_card(s, m),
        Step::Play => play_card(s, m),
    }
}

/// What the demo ghost is showing, in words (open hand especially: Taylor found it unclear).
pub fn demo_caption(target: &str) -> &'static str {
    match target {
        "palm_up_hold" => "Turn your palm to face the sky and hold it still for a moment.",
        "open_hand" => "Open hand: spread all five fingers as wide apart as they go.",
        _ => "Touch the tips of your thumb and index finger, then let go.",
    }
}

fn verdict_glyph(s: &mut Scene, t: &Transform, v: &gesture_lab::session::CardVerdict) {
    use gesture_lab::session::CardVerdict as V;
    let c = world(t, Vec3::ZERO);
    match v {
        V::Seen | V::Ignored => s.lines.push(geom::check(c, 0.011, 0.0010, ICE.c())),
        V::Missed | V::WouldFire => s.lines.extend(geom::cross(c, 0.011, 0.0011, ROSE.c())),
        V::Odd | V::TrackingDropped => {
            s.lines.push(geom::poly(
                &[
                    world(t, Vec3::new(0.0, 0.0045, 0.0)),
                    world(t, Vec3::new(0.0, -0.0010, 0.0)),
                ],
                0.0011,
                AMBER.c(),
            ));
            s.lines.push(geom::sphere(
                world(t, Vec3::new(0.0, -0.0045, 0.0)),
                0.0011,
                AMBER.c(),
                Vec3::Z,
            ));
        }
        V::Check => s.lines.push(ring(
            rounded_rect(t, 0.009, 0.009, 0.0045, 0.0),
            0.0008,
            MIST.a(0.8),
        )),
        V::Discarded => s.lines.push(geom::poly(
            &[
                world(t, Vec3::new(-0.005, 0.0, 0.0)),
                world(t, Vec3::new(0.005, 0.0, 0.0)),
            ],
            0.0008,
            MIST.c(),
        )),
        V::Unknown => s.lines.push(ring(
            rounded_rect(t, 0.009, 0.009, 0.0045, 0.0),
            0.0006,
            MIST.a(0.5),
        )),
    }
}

fn teach_chips(s: &mut Scene, m: &Model) {
    if m.chips.is_empty() {
        s.text(
            "teach.none",
            "No takes yet. Press Record and do it once.",
            BODY,
            MIST,
            1.0,
            on(MAIN, 0.0, Y_VISUAL - 0.020, 0.001),
            XAlign::Center,
            YAlign::Center,
        );
        return;
    }
    for (i, c) in m.chips.iter().enumerate().take(6) {
        let (x, y) = (CHIP_COLS[i % 3], CHIP_ROWS[i / 3]);
        let lift = if c.discardable {
            let push = m.push.get(DISCARD_IDS[i]).copied().unwrap_or(0.0);
            CAP_LIFT - (CAP_LIFT - 0.0015) * push + 0.0012
        } else {
            s.model(format!("takechip.{i}"), "chip", CHIP, on(MAIN, x, y, 0.001));
            0.0035
        };
        let gx = x - CHIP[0] / 2.0 + 0.012;
        verdict_glyph(s, &MAIN.at(gx, y, lift), &c.verdict);
        s.text(
            format!("chip.{i}.a.{}", c.title),
            &c.title,
            CAPTION,
            BONE,
            1.0,
            on(MAIN, gx + 0.011, y + 0.007, lift),
            XAlign::Left,
            YAlign::Center,
        );
        let tone = match c.verdict {
            gesture_lab::session::CardVerdict::Seen
            | gesture_lab::session::CardVerdict::Ignored => ICE,
            gesture_lab::session::CardVerdict::Missed
            | gesture_lab::session::CardVerdict::WouldFire => ROSE,
            gesture_lab::session::CardVerdict::Odd
            | gesture_lab::session::CardVerdict::TrackingDropped => AMBER,
            _ => MIST,
        };
        s.text(
            format!("chip.{i}.b.{}.{:?}", c.sub, c.verdict),
            &c.sub,
            CAPTION,
            tone,
            0.95,
            on(MAIN, gx + 0.011, y - 0.008, lift),
            XAlign::Left,
            YAlign::Center,
        );
    }
}

fn try_view(s: &mut Scene, m: &Model) {
    let x1 = if m.dials.len() > 1 { 0.030 } else { 0.125 };
    meter(s, m, -MAIN_HALF_W + 0.020, x1, &m.marks);
    let state = if m.pinned {
        "manual: your nudge is kept until Re-fit".to_string()
    } else {
        match m.fit {
            Some(FitOutcome::Candidate { .. }) => format!(
                "fitted from {} + {}",
                gesture_lab::session::count_of(m.pools.0, target_noun(&m.view.target)),
                gesture_lab::session::count_of(m.pools.1, "near-miss")
            ),
            Some(FitOutcome::ConflictingIntents { .. }) => {
                "your takes overlap: the band can't separate them".into()
            }
            Some(_) => "not enough takes to fit yet".into(),
            None => "starter thresholds (teach it to fit them)".into(),
        }
    };
    // the live verdict, big: every recognition counts up and flashes once
    let noun = target_noun(&m.view.target);
    let caught = if m.try_hits == 0 {
        format!("Do a {noun}…")
    } else {
        format!(
            "caught {}",
            gesture_lab::session::count_of(m.try_hits as usize, noun)
        )
    };
    let cx = 0.115;
    s.text(
        format!("try.caught.{caught}"),
        &caught,
        TITLE,
        if m.try_hits > 0 { AMBER } else { MIST },
        1.0,
        on(MAIN, cx, Y_ACTIONS, 0.001),
        XAlign::Center,
        YAlign::Center,
    );
    let flash = m
        .try_flash
        .map(|t| (1.0 - (m.now - t) / 0.8).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    if flash > 0.01 {
        let t = MAIN.at(cx, Y_ACTIONS, 0.002);
        let grow = 1.0 - flash;
        s.live.push(ring(
            rounded_rect(&t, 0.20 + 0.03 * grow, 0.040 + 0.016 * grow, 0.020, 0.0),
            0.0012,
            AMBER.a(0.8 * flash),
        ));
    }
    let tone = if m.pinned { AMBER } else { MIST };
    s.text(
        format!("try.state.{state}"),
        state,
        CAPTION,
        tone,
        1.0,
        on(MAIN, -MAIN_HALF_W + 0.020, Y_VISUAL - 0.034, 0.001),
        XAlign::Left,
        YAlign::Center,
    );
}

fn save_card(s: &mut Scene, m: &Model) {
    use gesture_lab::session::SaveOutcome;
    let cx = -0.195;
    let t = MAIN.at(cx, Y_VISUAL, 0.003);
    let noun = target_noun(&m.view.target);
    match &m.save {
        Some(SaveOutcome::Saved { revision }) => {
            s.lines.push(ring(
                rounded_rect(&t, 0.046, 0.046, 0.023, 0.0),
                0.0016,
                ICE.c(),
            ));
            s.lines
                .push(geom::check(world(&t, Vec3::ZERO), 0.026, 0.0022, ICE.c()));
            s.text(
                "save.word",
                "Saved",
                DISPLAY,
                ICE,
                1.0,
                on(MAIN, cx + 0.036, Y_VISUAL + 0.012, 0.001),
                XAlign::Left,
                YAlign::Center,
            );
            s.text(
                format!("save.sub.{revision}"),
                format!("Your {noun} is live in every app (revision {revision})."),
                BODY,
                BONE,
                1.0,
                on(MAIN, cx + 0.036, Y_VISUAL - 0.016, 0.001),
                XAlign::Left,
                YAlign::Center,
            );
        }
        Some(SaveOutcome::Problem { headline, .. }) => {
            s.lines.push(ring(
                rounded_rect(&t, 0.046, 0.046, 0.023, 0.0),
                0.0016,
                AMBER.c(),
            ));
            s.lines.push(geom::poly(
                &[
                    world(&t, Vec3::new(0.0, 0.009, 0.0)),
                    world(&t, Vec3::new(0.0, -0.002, 0.0)),
                ],
                0.0020,
                AMBER.c(),
            ));
            s.lines.push(geom::sphere(
                world(&t, Vec3::new(0.0, -0.009, 0.0)),
                0.0020,
                AMBER.c(),
                Vec3::Z,
            ));
            s.text(
                "save.word",
                "Not saved yet",
                TITLE,
                AMBER,
                1.0,
                on(MAIN, cx + 0.036, Y_VISUAL + 0.018, 0.001),
                XAlign::Left,
                YAlign::Center,
            );
            s.text(
                format!("save.why.{headline}"),
                wrap_words(headline, 62),
                CAPTION,
                BONE,
                1.0,
                on(MAIN, cx + 0.036, Y_VISUAL + 0.002, 0.001),
                XAlign::Left,
                YAlign::Top,
            );
        }
        None => {
            let (fp, fneg, cp, cneg) = m.pools;
            let ready = fp >= gesture_lab::session::NEED_FIT.0
                && fneg >= gesture_lab::session::NEED_FIT.1
                && cp >= gesture_lab::session::NEED_CHECK.0
                && cneg >= gesture_lab::session::NEED_CHECK.1;
            let line = if ready {
                format!(
                    "Ready: {} to learn from, {} to check with.",
                    fp + fneg,
                    cp + cneg
                )
            } else {
                "I'll tell you what's missing, if anything.".to_string()
            };
            s.text(
                format!("save.ready.{line}"),
                line,
                BODY,
                BONE,
                1.0,
                on(MAIN, -MAIN_HALF_W + 0.020, Y_VISUAL + 0.010, 0.001),
                XAlign::Left,
                YAlign::Center,
            );
            s.text(
                "save.safety",
                "Nothing changes for your apps unless the check passes.",
                CAPTION,
                MIST,
                1.0,
                on(MAIN, -MAIN_HALF_W + 0.020, Y_VISUAL - 0.014, 0.001),
                XAlign::Left,
                YAlign::Center,
            );
        }
    }
}

fn play_card(s: &mut Scene, m: &Model) {
    let Some(p) = &m.play else { return };
    for (i, (name, n, challenge, done)) in p.rows.iter().enumerate() {
        let y = Y_VISUAL + 0.026 - 0.024 * i as f32;
        let t = MAIN.at(-0.215, y, 0.003);
        if *done {
            s.lines
                .push(geom::check(world(&t, Vec3::ZERO), 0.011, 0.0011, ICE.c()));
        } else {
            s.lines.push(ring(
                rounded_rect(&t, 0.010, 0.010, 0.005, 0.0),
                0.0008,
                MIST.a(0.8),
            ));
        }
        let tone = if *done { ICE } else { BONE };
        s.text(
            format!("play.row.{i}.{done}.{challenge}"),
            format!("{name}: {challenge}"),
            CAPTION,
            tone,
            1.0,
            on(MAIN, -0.200, y, 0.001),
            XAlign::Left,
            YAlign::Center,
        );
        s.text(
            format!("play.n.{i}.{n}"),
            format!("× {n}"),
            BODY,
            AMBER,
            1.0,
            on(MAIN, 0.215, y, 0.001),
            XAlign::Right,
            YAlign::Center,
        );
    }
    s.text(
        format!("play.score.{}", p.score),
        format!("score {}", p.score),
        TITLE,
        AMBER,
        1.0,
        on(MAIN, MAIN_HALF_W - 0.020, Y_TITLE, 0.001),
        XAlign::Right,
        YAlign::Center,
    );
}

fn done_card(s: &mut Scene, m: &Model) {
    let x0 = -MAIN_HALF_W + 0.018;
    s.text(
        "title",
        "All done?",
        DISPLAY,
        BONE,
        1.0,
        on(MAIN, x0, Y_TITLE, 0.001),
        XAlign::Left,
        YAlign::Center,
    );
    s.text("done.copy", "Saved gestures work in every app that uses stardust-gestures.\nClose the lab, then open one: the stardust-gestures demo counts them.", BODY, MIST, 1.0, on(MAIN, x0, Y_TEXT, 0.001), XAlign::Left, YAlign::Top);
    for (i, (t, st)) in m.statuses.iter().enumerate() {
        let y = Y_VISUAL + 0.020 - 0.022 * i as f32;
        let tuned = st.starts_with("tuned");
        let name = TARGETS
            .iter()
            .find(|x| x.1 == *t)
            .map(|x| x.2)
            .unwrap_or("?");
        s.text(
            format!("done.st.{i}.{st}"),
            format!("{name}: {st}"),
            BODY,
            if tuned { ICE } else { MIST },
            1.0,
            on(MAIN, x0 + 0.010, y, 0.001),
            XAlign::Left,
            YAlign::Center,
        );
    }
}

/// Break `s` into lines of at most `n` characters at spaces.
fn wrap_words(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut line = 0;
    for w in s.split_whitespace() {
        if line > 0 && line + 1 + w.chars().count() > n {
            out.push('\n');
            line = 0;
        } else if line > 0 {
            out.push(' ');
            line += 1;
        }
        out.push_str(w);
        line += w.chars().count();
    }
    out
}

fn button(s: &mut Scene, m: &Model, c: &Ctl) {
    let h = m.hover.get(c.id).copied().unwrap_or(0.0);
    let push = m.push.get(c.id).copied().unwrap_or(0.0);
    if c.look == Look::Rail {
        if h > 0.02 {
            let t = c.surface.at(c.x, Y_RAIL, 0.003);
            s.live.push(ring(
                rounded_rect(&t, 0.034, 0.034, 0.017, 0.0),
                0.0011,
                BONE.a(0.55 * h),
            ));
        }
        return;
    }
    let lift = CAP_LIFT - (CAP_LIFT - 0.0015) * push;
    if c.look == Look::Chip {
        s.model(
            format!("cap.{}.{:?}", c.id, c.look),
            "chip",
            CHIP,
            c.surface.at(c.x, c.y, lift),
        );
        if h > 0.02 {
            let t = c.surface.at(c.x, c.y, lift + 0.0004);
            s.live.push(ring(
                rounded_rect(&t, c.size[0] + 0.004, c.size[1] + 0.004, 0.010, 0.0),
                0.0010 + 0.0008 * h,
                ROSE.a(0.25 + 0.6 * h),
            ));
        }
        return;
    }
    s.model(
        format!("well.{}", c.id),
        "well",
        [c.size[0] + 0.006, c.size[1] + 0.006],
        c.surface.at(c.x, c.y, 0.0012),
    );
    s.model(
        format!("cap.{}.{:?}", c.id, c.look),
        cap_mesh(c.look),
        c.size,
        c.surface.at(c.x, c.y, lift),
    );
    let (tone, size) = match c.look {
        Look::Primary | Look::Stop => (
            VOID,
            if c.caption.chars().count() > 16 {
                BODY
            } else {
                TITLE
            },
        ),
        Look::Danger => (
            ROSE,
            if c.caption.chars().count() > 12 {
                CAPTION
            } else {
                BODY
            },
        ),
        Look::Tile => (if c.on { BONE } else { BONE.k(0.85) }, TITLE),
        Look::Small if c.caption.chars().count() > 12 => (BONE, CAPTION),
        _ => (BONE, BODY),
    };
    let label_y = if c.look == Look::Tile {
        c.y - 0.006
    } else {
        c.y
    };
    let mut caption = c.caption.clone();
    if c.id == "Ghost guidance" {
        caption = format!("Ghost: {}", m.ghost_mode);
    }
    // label rides on the cap; keyed by id so steps never morph one label into another
    s.text(
        format!("label.{}", c.id),
        caption,
        size,
        tone,
        1.0,
        c.surface.at(c.x, label_y, lift + 0.0012),
        XAlign::Center,
        YAlign::Center,
    );
    if c.look == Look::Stop {
        let t = c.surface.at(c.x - 0.075, c.y, lift + 0.0012);
        s.live.push(geom::dot(
            world(&t, Vec3::ZERO),
            0.0055,
            world(&t, Vec3::Z) - world(&t, Vec3::ZERO),
            0.001,
            VOID.c(),
        ));
    }
    // hover: a rim of light around the cap, stronger as a fingertip approaches
    if h > 0.02 {
        let tone = if c.look == Look::Primary { BONE } else { AMBER };
        let t = c.surface.at(c.x, c.y, lift + 0.0004);
        s.live.push(ring(
            rounded_rect(&t, c.size[0] + 0.004, c.size[1] + 0.004, 0.014, 0.0),
            0.0010 + 0.0008 * h,
            tone.a(0.25 + 0.6 * h),
        ));
    }
    if c.on && c.look != Look::Tile {
        let t = c
            .surface
            .at(c.x + c.size[0] / 2.0 - 0.012, c.y, lift + 0.0012);
        s.lines.push(geom::sphere(
            world(&t, Vec3::ZERO),
            0.0030,
            ICE.c(),
            Vec3::Z,
        ));
    }
}

fn dial(s: &mut Scene, m: &Model, d: &DialSpec) {
    let feel = m.feel.get(d.id).copied().unwrap_or_default();
    let h = m.hover.get(d.id).copied().unwrap_or(0.0);
    let v = m.dial_values.get(d.id).copied().unwrap_or(0.0);
    let (unit, turn, lo, hi, label) = match d.id {
        "Pinch enter" => ("mm", 10.0, 5.0, 80.0, "pinch enter"),
        "Palm-up enter" => ("", 0.2, 0.3, 0.99, "palm-up enter"),
        "Open-hand enter" => ("mm", 20.0, 40.0, 160.0, "open-hand enter"),
        "Palm-up hold" => ("ms", 500.0, 50.0, 3000.0, "palm-up hold"),
        "Range start" => ("ms", 500.0, -1000.0, 1000.0, "range start"),
        _ => ("ms", 500.0, -1000.0, 1000.0, "range end"),
    };
    // the knob turns with the value (clockwise increases), so the knurls move under the hand
    let angle = -(v / turn) * std::f32::consts::TAU;
    let base = d.surface.at(d.x, d.y, 0.0);
    let rot = Quat::from(base.rotation) * Quat::from_rotation_z(angle);
    s.model(
        format!("dialwell.{}", d.id),
        "dialwell",
        [0.0; 2],
        d.surface.at(d.x, d.y, 0.0012),
    );
    s.model(
        format!("knob.{}", d.id),
        "knob",
        [0.0; 2],
        Transform::from_translation_rotation(d.surface.point(d.x, d.y, 0.010), rot),
    );
    // value arc: 270° track, amber fill proportional to the value in its range
    let t = d.surface.at(d.x, d.y, 0.003);
    let (u, w) = (
        world(&t, Vec3::X) - world(&t, Vec3::ZERO),
        world(&t, Vec3::Y) - world(&t, Vec3::ZERO),
    );
    let c0 = world(&t, Vec3::ZERO);
    let start = 1.25 * std::f32::consts::PI;
    let span = -1.5 * std::f32::consts::PI;
    let frac = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    s.lines.push(geom::arc(
        c0,
        u,
        w,
        DIAL_R + 0.006,
        start,
        start + span,
        0.0009,
        MIST.a(0.45),
        48,
    ));
    let glow = if feel.pressing { 1.0 } else { 0.55 + 0.35 * h };
    s.live.push(geom::arc(
        c0,
        u,
        w,
        DIAL_R + 0.006,
        start,
        start + span * frac.max(0.01),
        0.0016 + 0.0008 * h,
        AMBER.a(glow),
        48,
    ));
    // index notch on the knob face
    let notch = Quat::from_rotation_z(angle) * Vec3::Y;
    let nt = d.surface.at(d.x, d.y, 0.0115);
    s.live.push(geom::tube(
        world(&nt, notch * (DIAL_R * 0.55)),
        world(&nt, notch * (DIAL_R * 0.78)),
        0.0011,
        0.0011,
        AMBER.c(),
        AMBER.c(),
    ));
    let val = if unit == "mm" {
        format!("{v:.1}")
    } else if unit.is_empty() {
        format!("{v:.2}")
    } else {
        format!("{v:+.0}").replace('+', if d.id == "Palm-up hold" { "" } else { "+" })
    };
    s.text(
        format!("dial.v.{}", d.id),
        val,
        BODY,
        BONE,
        1.0,
        d.surface.at(d.x, d.y + 0.002, 0.0125),
        XAlign::Center,
        YAlign::Center,
    );
    s.text(
        format!("dial.u.{}", d.id),
        unit,
        CAPTION,
        MIST,
        1.0,
        d.surface.at(d.x, d.y - 0.011, 0.0125),
        XAlign::Center,
        YAlign::Center,
    );
    s.text(
        format!("dial.l.{}", d.id),
        label,
        CAPTION,
        MIST,
        1.0,
        d.surface.at(d.x, d.y - DIAL_R - 0.013, 0.001),
        XAlign::Center,
        YAlign::Center,
    );
    if let Some(p) = feel.point {
        let pp = world(&d.surface.at(d.x, d.y, 0.012), Vec3::new(p[0], p[1], 0.0));
        s.live.push(geom::tube(
            c0,
            pp,
            0.0005,
            0.0005,
            AMBER.a(0.0),
            AMBER.a(0.6),
        ));
    }
}

/// The capture stage below the panel: a floor disc with a tick ring, a faint glass dome (two
/// latitude rings over a soft light pool) and, when no hand is there, a label on the far rim.
/// Static geometry: the hand, its shadow and the ghost are drawn separately, every frame.
fn stage(s: &mut Scene, hand: bool) {
    let palm = Vec3::from(gesture_lab::STAGE_PALM);
    let floor = palm - Vec3::Y * STAGE_DROP;
    s.model(
        "stage.disc",
        "stage.disc",
        [0.0; 2],
        Transform::from_translation(floor.to_array()),
    );
    s.model(
        "stage.column",
        "stage.column",
        [0.0; 2],
        Transform::from_translation((floor + Vec3::Y * 0.002).to_array()),
    );
    if !hand {
        let far = floor + Vec3::new(0.0, 0.004, -(STAGE_R + 0.022));
        s.text(
            "stage.label",
            "HAND HERE",
            CAPTION,
            ICE,
            0.9,
            Transform::from_translation_rotation(far.to_array(), Quat::from_rotation_x(-0.55)),
            XAlign::Center,
            YAlign::Center,
        );
    }
}
/// A soft shadow on the stage floor under the palm: smaller and darker as the hand nears it.
pub fn shadow(palm: Vec3) -> Option<(f32, Transform)> {
    let floor_y = gesture_lab::STAGE_PALM[1] - STAGE_DROP;
    let flat = Vec3::new(palm.x, floor_y, palm.z)
        - (Vec3::from(gesture_lab::STAGE_PALM) - Vec3::Y * STAGE_DROP);
    let h = palm.y - floor_y;
    (flat.length() < STAGE_R && (0.0..0.35).contains(&h)).then(|| {
        let k = (0.8 + h * 4.0).clamp(0.8, 2.0);
        (
            k,
            Transform::from_translation_rotation_scale(
                [palm.x, floor_y + 0.0015, palm.z],
                Quat::IDENTITY,
                [k, 1.0, k * 0.8],
            ),
        )
    })
}
pub const STAGE_R: f32 = 0.115;
pub const STAGE_DROP: f32 = 0.09;

fn celebration(s: &mut Scene, t: f32, big: bool) {
    let dur = 1.6;
    if !(0.0..dur).contains(&t) {
        return;
    }
    let k = t / dur;
    // eases out as it grows; holds its light for most of its life, then lets go
    let ease = 1.0 - (1.0 - k).powi(3);
    let fade = 1.0 - k.powi(3);
    // validation: around the verdict badge; activation: around the button that did it
    let (c, r) = if big {
        (MAIN.at(SLOT_A, Y_ACTIONS, CAP_LIFT), 0.0)
    } else {
        (MAIN.at(-0.195, Y_VISUAL, 0.004), 0.026 + 0.022 * ease)
    };
    if big {
        let (w, h) = (PRIMARY[0] + 0.03 * ease, PRIMARY[1] + 0.03 * ease);
        s.live.push(ring(
            rounded_rect(&c, w, h, h / 2.0, 0.0),
            0.0012,
            AMBER.a(0.8 * fade),
        ));
    } else {
        s.live.push(ring(
            rounded_rect(&c, r * 2.0, r * 2.0, r, 0.0),
            0.0012,
            ICE.a(0.7 * fade),
        ));
    }
    if big {
        // and a ripple across the stage floor: the profile now reaches every app
        let floor = Vec3::from(gesture_lab::STAGE_PALM) - Vec3::Y * (STAGE_DROP - 0.002);
        s.live.push(geom::arc(
            floor,
            Vec3::X,
            Vec3::Z,
            STAGE_R * (0.2 + 0.9 * ease),
            0.0,
            std::f32::consts::TAU,
            0.0012,
            AMBER.a(0.8 * fade),
            96,
        ));
    }
    for i in 0..(if big { 0 } else { 10 }) {
        let a = i as f32 / 10.0 * std::f32::consts::TAU + 0.3;
        let p0 = world(
            &c,
            Vec3::new(
                a.cos() * (0.03 + 0.016 * ease),
                a.sin() * (0.03 + 0.016 * ease) + 0.006 * ease,
                0.0,
            ),
        );
        let p1 = world(
            &c,
            Vec3::new(
                a.cos() * (0.036 + 0.016 * ease),
                a.sin() * (0.036 + 0.016 * ease) + 0.006 * ease,
                0.0,
            ),
        );
        let tone = if i % 2 == 0 { ICE } else { AMBER };
        s.live.push(geom::tube(
            p0,
            p1,
            0.0012 * fade,
            0.0,
            tone.a(fade),
            tone.a(0.0),
        ));
    }
}

fn wings(s: &mut Scene, m: &Model, evidence: &str, session: &str) {
    let x0 = -WING_HALF_W + 0.014;
    let top = WING_Y.1 - 0.020;
    s.text(
        "wing.l.h",
        "INSPECTOR · LIVE EVIDENCE",
        CAPTION,
        ICE,
        1.0,
        on(WING_L, x0, top, 0.001),
        XAlign::Left,
        YAlign::Center,
    );
    s.text(
        "wing.l.t",
        evidence,
        CAPTION,
        BONE,
        0.92,
        on(WING_L, x0, top - 0.016, 0.001),
        XAlign::Left,
        YAlign::Top,
    );
    s.text(
        "wing.r.h",
        format!("SESSION · TAKES · PROFILE   build {}", m.build),
        CAPTION,
        ICE,
        1.0,
        on(WING_R, x0, top, 0.001),
        XAlign::Left,
        YAlign::Center,
    );
    s.text(
        "wing.r.t",
        session,
        CAPTION,
        BONE,
        0.92,
        on(WING_R, x0, top - 0.016, 0.001),
        XAlign::Left,
        YAlign::Top,
    );
}

// ------------------------------------ hands ------------------------------------

/// Joint chains of the 26-point hand layout used by the lab: wrist, palm, thumb ×4, then
/// index/middle/ring/little ×5 (metacarpal, proximal, intermediate, distal, tip).
pub fn chains() -> [Vec<usize>; 5] {
    let f = |s: usize| vec![s, s + 1, s + 2, s + 3, s + 4];
    [vec![2, 3, 4, 5], f(6), f(11), f(16), f(21)]
}
pub const TIPS: [usize; 5] = [5, 10, 15, 20, 25];

/// The live hand: tapered bones, rounded joints, a soft palm, warm fingertips that glow as
/// they near a control (`tip_glow`) or while a pinch is latched.
pub fn live_hand(pts: &[[f32; 3]], tip_glow: f32, pinch: bool) -> Vec<Line> {
    let p = |i: usize| Vec3::from(pts[i]);
    let mut out = Vec::new();
    if pts.len() < 26 {
        return out;
    }
    let bone = BONE.mix(AMBER, 0.22);
    let knuckle = BONE.mix(AMBER, 0.55);
    // palm: wrist to each knuckle and across the knuckles, softer than the fingers
    for &k in &[2usize, 6, 11, 16, 21] {
        out.push(geom::tube(
            p(0),
            p(k),
            0.0050,
            0.0046,
            bone.a(0.45),
            bone.a(0.6),
        ));
    }
    out.push(geom::poly(
        &[p(2), p(6), p(11), p(16), p(21)],
        0.0044,
        bone.a(0.6),
    ));
    out.push(geom::sphere(p(0), 0.0062, knuckle.a(0.8), Vec3::Y));
    // fingers: continuous tapered bones with rounded joints in the same warm material
    for chain in chains() {
        let n = chain.len();
        let r = |j: usize| 0.0056 - 0.0018 * j as f32 / (n - 1) as f32;
        for (j, w) in chain.windows(2).enumerate() {
            out.push(geom::tube(
                p(w[0]),
                p(w[1]),
                r(j),
                r(j + 1),
                bone.a(0.96),
                bone.a(0.96),
            ));
        }
        for (j, &k) in chain[..n - 1].iter().enumerate() {
            out.push(geom::sphere(p(k), r(j) + 0.0007, knuckle.c(), Vec3::Y));
        }
    }
    for (i, &t) in TIPS.iter().enumerate() {
        let lit = if (i == 0 || i == 1) && pinch {
            1.0
        } else if i == 1 {
            tip_glow
        } else {
            0.0
        };
        out.push(geom::sphere(
            p(t),
            0.0046,
            BONE.mix(AMBER, 0.3 + 0.6 * lit).c(),
            Vec3::Y,
        ));
        if lit > 0.02 {
            out.push(geom::sphere(
                p(t),
                0.010 + 0.004 * lit,
                AMBER.a(0.22 * lit),
                Vec3::Y,
            ));
        }
    }
    if pinch {
        let mid = (p(5) + p(10)) * 0.5;
        out.push(geom::sphere(mid, 0.015, AMBER.a(0.14), Vec3::Y));
    }
    out
}

/// The playground on the stage: lines (ring, held glow, the light, effects) and the block
/// placements (`play.block` meshes, keyed per block so they move rather than respawn).
/// A keyed mesh placement: (key, mesh name, size, transform), as in [`Scene::model`].
pub type Placement = (String, &'static str, [f32; 2], Transform);

pub fn playground(p: &super::play::Playground, now: f32) -> (Vec<Line>, Vec<Placement>) {
    use super::play::{BLOCK, Flash, RING_R, ring_centre};
    let mut lines = Vec::new();
    let circle = |c: Vec3, r: f32, n: usize| -> Vec<Vec3> {
        (0..=n)
            .map(|k| {
                let a = k as f32 / n as f32 * std::f32::consts::TAU;
                c + Vec3::new(r * a.cos(), 0.0, r * a.sin())
            })
            .collect()
    };
    // the target ring on the floor, breathing gently
    let ring = ring_centre() + Vec3::Y * 0.001;
    let b = breath(now, BREATH_HZ);
    lines.push(geom::poly(
        &circle(ring, RING_R, 48),
        0.0016,
        AMBER.a(0.75 + 0.2 * b),
    ));
    lines.push(geom::poly(
        &circle(ring, RING_R * 0.55, 32),
        0.0007,
        AMBER.a(0.35),
    ));
    let mut models = Vec::new();
    for (i, bl) in p.blocks.iter().enumerate() {
        if bl.gone_at.is_some() {
            continue;
        }
        // the slab mesh's front face is at z = 0: centre it on the block position
        let t = Transform::from_translation((bl.pos + Vec3::Z * (BLOCK / 2.0)).to_array());
        models.push((format!("play.block.{i}"), "play.block", [0.0; 2], t));
        if p.held == Some(i) {
            lines.push(geom::sphere(bl.pos, BLOCK * 0.95, AMBER.a(0.22), Vec3::Y));
        }
    }
    if let Some(o) = p.orb {
        let k = (p.hold_ms / super::play::HOLD_GOAL_MS).min(1.0);
        lines.push(geom::sphere(
            o,
            0.012 + 0.004 * k,
            BONE.mix(AMBER, 0.35).c(),
            Vec3::Y,
        ));
        lines.push(geom::sphere(
            o,
            0.022 + 0.012 * k,
            AMBER.a(0.10 + 0.18 * k),
            Vec3::Y,
        ));
        // progress: an arc around the light filling toward the 2 s goal (in the vertical
        // plane facing the viewer)
        let n = (48.0 * k) as usize;
        if n >= 2 {
            let arc: Vec<Vec3> = (0..=n)
                .map(|j| {
                    let a = std::f32::consts::FRAC_PI_2 - j as f32 / 48.0 * std::f32::consts::TAU;
                    o + Vec3::new(0.034 * a.cos(), 0.034 * a.sin(), 0.0)
                })
                .collect();
            lines.push(geom::poly(&arc, 0.0012, AMBER.a(0.85)));
        }
    }
    for (t, at, what) in &p.flashes {
        let f = ((now - t) / 0.9).clamp(0.0, 1.0);
        let fade = 1.0 - f;
        if fade <= 0.01 {
            continue;
        }
        match what {
            Flash::Toss | Flash::Light => {
                lines.push(geom::poly(
                    &circle(*at + Vec3::Y * 0.002, RING_R * (1.0 + 1.6 * f), 48),
                    0.0014,
                    AMBER.a(0.8 * fade),
                ));
            }
            Flash::Push => {
                lines.push(geom::poly(
                    &circle(*at, 0.04 + 0.13 * f, 48),
                    0.0012,
                    ICE.a(0.6 * fade),
                ));
            }
            Flash::Grab => lines.push(geom::sphere(
                *at,
                0.02 + 0.01 * f,
                AMBER.a(0.3 * fade),
                Vec3::Y,
            )),
        }
    }
    (lines, models)
}

/// The demo hand: the same ice silhouette as the line-up ghost but brighter, since it is a
/// recording to watch rather than a shape to fill.
pub fn demo_hand(g: &[[f32; 3]], now: f32) -> Vec<Line> {
    ghost(g, None, 1.35, now).0
}
/// The demo hand's palm sits this far left of the stage centre (inside the 11.5 cm dome).
pub const DEMO_DX: f32 = -0.075;

/// The ghost: a soft, breathing ice silhouette pinned in the stage. Each ghost joint warms
/// from ice to amber as the matching live joint comes within ~1.5 cm; pull lines run from the
/// live fingertips to the ghost's. Returns the lines and the alignment score (0..1).
pub fn ghost(
    g: &[[f32; 3]],
    live: Option<&[[f32; 3]]>,
    opacity: f32,
    now: f32,
) -> (Vec<Line>, Option<f32>) {
    let mut out = Vec::new();
    if g.len() < 26 {
        return (out, None);
    }
    let gp = |i: usize| Vec3::from(g[i]);
    let b = breath(now, BREATH_HZ);
    let a = opacity * (0.30 + 0.12 * b);
    let align: Vec<f32> = (0..26)
        .map(|i| match live {
            Some(l) if l.len() == 26 => {
                1.0 - smooth(0.006, 0.022, (Vec3::from(l[i]) - gp(i)).length())
            }
            _ => 0.0,
        })
        .collect();
    let tone = |i: usize| ICE.mix(AMBER, align[i]);
    for &k in &[6usize, 11, 16, 21, 2] {
        out.push(geom::tube(
            gp(0),
            gp(k),
            0.0075,
            0.0070,
            ICE.a(a * 0.45),
            ICE.a(a * 0.55),
        ));
    }
    for chain in chains() {
        for w in chain.windows(2) {
            out.push(geom::tube(
                gp(w[0]),
                gp(w[1]),
                0.0072,
                0.0060,
                tone(w[0]).a(a),
                tone(w[1]).a(a),
            ));
        }
    }
    for i in 0..26 {
        // joints barely wider than the bones: one soft silhouette, not a string of beads
        let r = if TIPS.contains(&i) { 0.0064 } else { 0.0054 };
        out.push(geom::sphere(
            gp(i),
            r,
            tone(i).a((a * 1.3).min(0.85)),
            Vec3::Y,
        ));
    }
    let score = live.filter(|l| l.len() == 26).map(|l| {
        // pull cue: from each live fingertip toward its ghost fingertip while still apart
        for &t in &TIPS {
            let (from, to) = (Vec3::from(l[t]), gp(t));
            let d = (to - from).length();
            if d > 0.012 {
                let segs = ((d / 0.008) as usize).clamp(2, 24);
                for k in (0..segs).step_by(2) {
                    let s0 = from.lerp(to, k as f32 / segs as f32);
                    let s1 = from.lerp(to, (k + 1) as f32 / segs as f32);
                    out.push(geom::tube(
                        s0,
                        s1,
                        0.0007,
                        0.0007,
                        ICE.a(0.55 * opacity),
                        ICE.a(0.55 * opacity),
                    ));
                }
            }
        }
        let keys = [1usize, 5, 10, 15, 20, 25];
        keys.iter().map(|&i| align[i]).sum::<f32>() / keys.len() as f32
    });
    (out, score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghost_warms_as_the_live_hand_lines_up() {
        let g: Vec<[f32; 3]> = (0..26).map(|i| [i as f32 * 0.01, 0.0, 0.0]).collect();
        let far: Vec<[f32; 3]> = g.iter().map(|p| [p[0], p[1] + 0.05, p[2]]).collect();
        let near: Vec<[f32; 3]> = g.iter().map(|p| [p[0], p[1] + 0.004, p[2]]).collect();
        let (_, s_far) = ghost(&g, Some(&far), 1.0, 0.0);
        let (_, s_near) = ghost(&g, Some(&near), 1.0, 0.0);
        let (lines_alone, s_none) = ghost(&g, None, 1.0, 0.0);
        assert_eq!(s_far, Some(0.0));
        assert!(s_near.unwrap() > 0.95, "{s_near:?}");
        assert!(s_none.is_none() && !lines_alone.is_empty());
    }

    #[test]
    fn meter_needle_maps_value_into_the_axis() {
        let g = Gate {
            label: "x",
            value: Some(0.025),
            enter: 0.025,
            exit: 0.035,
            at_most: true,
            metres: true,
            active: false,
        };
        let t = needle_target(&g);
        assert!((t - 25.0 / 77.0).abs() < 1e-3, "{t}");
        let none = Gate { value: None, ..g };
        assert_eq!(needle_target(&none), 0.0);
    }
}
