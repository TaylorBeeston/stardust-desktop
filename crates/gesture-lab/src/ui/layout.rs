//! Where everything is: the guided steps, every control's one home, and the curved surfaces
//! they sit on (client-root metres, eye at the origin looking −Z).

use super::theme::*;
use gesture_lab::session::TakeKind;
use glam::{Quat, Vec3};
use stardust_xr_fusion::spatial::Transform;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Choose,
    Record,
    Test,
    Review,
    Fit,
    Validate,
    Activate,
}
impl Step {
    pub const ALL: [Step; 7] = [
        Step::Choose,
        Step::Record,
        Step::Test,
        Step::Review,
        Step::Fit,
        Step::Validate,
        Step::Activate,
    ];
    pub fn index(self) -> usize {
        Step::ALL.iter().position(|s| *s == self).unwrap()
    }
    pub fn name(self) -> &'static str {
        match self {
            Step::Choose => "Choose",
            Step::Record => "Record",
            Step::Test => "Test",
            Step::Review => "Review",
            Step::Fit => "Fit",
            Step::Validate => "Validate",
            Step::Activate => "Activate",
        }
    }
    /// The step chip's control id (what drives press to reveal this step).
    pub fn chip(self) -> &'static str {
        match self {
            Step::Choose => "Step: Choose",
            Step::Record => "Step: Record",
            Step::Test => "Step: Test",
            Step::Review => "Step: Review",
            Step::Fit => "Step: Fit",
            Step::Validate => "Step: Validate",
            Step::Activate => "Step: Activate",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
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
    SetTarget(&'static str),
    SuggestRanges,
    NextRange,
    DeleteLast,
    Export,
    Goto(Step),
    Inspector,
}

/// What a control looks like (its cap mesh and label treatment).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Look {
    /// amber cap, dark label: the one thing this step wants you to do
    Primary,
    /// slate cap, bone label
    Secondary,
    /// slate cap, rose label and rim: destroys data
    Danger,
    /// rose cap: stop recording
    Stop,
    /// a tall tile (gesture choice); amber rim when selected
    Tile,
    /// a step on the rail (no cap; node + label)
    Rail,
    /// small slate cap (header toggle, inspector actions)
    Small,
}

pub const PRIMARY: [f32; 2] = [0.160, 0.052];
pub const SECONDARY: [f32; 2] = [0.135, 0.052];
pub const TERTIARY: [f32; 2] = [0.125, 0.052];
pub const STOP: [f32; 2] = [0.275, 0.052];
pub const TILE: [f32; 2] = [0.140, 0.096];
pub const RAIL: [f32; 2] = [0.054, 0.060];
pub const SMALL: [f32; 2] = [0.110, 0.042];

/// A flat panel facing the eye: its centre sits `radius` from the eye at azimuth `az`, and it
/// is turned to face the eye. The panels together wrap around you (a faceted curve): text and
/// controls are coplanar with their plate, so nothing recedes behind it the way tangent
/// planes do on a concave cylinder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub radius: f32,
    /// azimuth of the panel centre (radians, + = to the right)
    pub az: f32,
}
pub const MAIN: Surface = Surface {
    radius: TOUCH_R,
    az: 0.0,
};
/// The inspector's two wings, opened on demand and turned to face the eye.
pub const WING_L: Surface = Surface {
    radius: 0.50,
    az: -0.79,
};
pub const WING_R: Surface = Surface {
    radius: 0.50,
    az: 0.79,
};
/// Main plate extent: half-width (arc length on MAIN) and y range.
pub const MAIN_HALF_W: f32 = 0.245;
pub const MAIN_Y: (f32, f32) = (-0.185, 0.215);
pub const WING_HALF_W: f32 = 0.125;
pub const WING_Y: (f32, f32) = (-0.215, 0.215);

impl Surface {
    /// Pose of the point `x`, `y` metres from the panel centre, raised `lift` metres toward
    /// the eye, with the panel's facing.
    pub fn at(&self, x: f32, y: f32, lift: f32) -> Transform {
        let q = Quat::from_rotation_y(-self.az);
        let c = Vec3::new(
            self.az.sin() * self.radius,
            0.0,
            -self.az.cos() * self.radius,
        );
        Transform::from_translation_rotation(c + q * Vec3::new(x, y, lift), q)
    }
    pub fn point(&self, x: f32, y: f32, lift: f32) -> Vec3 {
        Vec3::from(self.at(x, y, lift).translation)
    }
    pub fn yaw_deg(&self, _x: f32) -> f32 {
        -self.az.to_degrees()
    }
    /// Azimuth (degrees) of a point on the panel as seen from the eye.
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "used by the layout comfort tests")
    )]
    pub fn az_deg(&self, x: f32) -> f32 {
        let p = self.point(x, 0.0, 0.0);
        p.x.atan2(-p.z).to_degrees()
    }
}

/// Fixed rows on the main surface.
pub const Y_HEADER: f32 = 0.174;
pub const Y_RAIL: f32 = 0.112;
pub const Y_TITLE: f32 = 0.058;
pub const Y_TEXT: f32 = 0.026;
pub const Y_VISUAL: f32 = -0.050;
pub const Y_ACTIONS: f32 = -0.135;
/// Gesture tiles fill the visual band and the (empty) action row of step 1.
pub const Y_TILES: f32 = -0.072;
/// Action slots (x centre on MAIN): primary, secondary, tertiary; Stop spans B+C.
pub const SLOT_A: f32 = -0.145;
pub const SLOT_B: f32 = 0.020;
pub const SLOT_C: f32 = 0.165;
pub const SLOT_STOP: f32 = 0.095;
pub const RAIL_X0: f32 = -0.207;
pub const RAIL_PITCH: f32 = 0.069;
/// Dials in the visual band.
pub const DIAL_R: f32 = 0.032;
pub const DIAL_TURN_X: f32 = 0.170;
pub const DIAL_RANGE_START_X: f32 = 0.055;
pub const DIAL_RANGE_END_X: f32 = 0.170;

#[derive(Clone, Debug, PartialEq)]
pub struct Ctl {
    pub id: &'static str,
    pub caption: String,
    pub cmd: Cmd,
    pub look: Look,
    pub surface: Surface,
    pub x: f32,
    pub y: f32,
    pub size: [f32; 2],
    /// selected tile / toggle on / current step
    pub on: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DialSpec {
    pub id: &'static str,
    pub surface: Surface,
    pub x: f32,
    pub y: f32,
}

/// Everything that decides which controls exist right now.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub step: Step,
    pub inspector: bool,
    pub target: String,
    pub recording: bool,
    pub ranges_pending: bool,
    pub ghost_on: bool,
    /// a committed revision exists that isn't active yet: Activate becomes the primary
    pub activate_next: bool,
    /// HEAD is committed and active for every app: nothing left to do, no primary
    pub live: bool,
}

pub const TARGETS: [(&str, &str, &str); 3] = [
    ("Target: pinch", "index_pinch", "Pinch"),
    ("Target: palm-up", "palm_up_hold", "Palm up"),
    ("Target: open hand", "open_hand", "Open hand"),
];

fn rec_kind(target: &str, held_out: bool) -> (TakeKind, &'static str) {
    match (target, held_out) {
        ("palm_up_hold", false) => (TakeKind::FitPalmUp, "Rec fit palm-up"),
        ("palm_up_hold", true) => (TakeKind::HeldOutPalmUp, "Rec held-out palm-up"),
        ("open_hand", false) => (TakeKind::FitOpenHand, "Rec fit open hand"),
        ("open_hand", true) => (TakeKind::HeldOutOpenHand, "Rec held-out open hand"),
        (_, false) => (TakeKind::FitPinch, "Rec fit pinch"),
        (_, true) => (TakeKind::HeldOutPinch, "Rec held-out pinch"),
    }
}

pub fn target_noun(target: &str) -> &'static str {
    match target {
        "palm_up_hold" => "palm-up",
        "open_hand" => "open hand",
        _ => "pinch",
    }
}

fn ctl(
    id: &'static str,
    caption: impl Into<String>,
    cmd: Cmd,
    look: Look,
    x: f32,
    y: f32,
    size: [f32; 2],
) -> Ctl {
    Ctl {
        id,
        caption: caption.into(),
        cmd,
        look,
        surface: MAIN,
        x,
        y,
        size,
        on: false,
    }
}

/// The controls that exist in `v`, in drawing order.
pub fn controls(v: &View) -> Vec<Ctl> {
    let mut out = Vec::new();
    // header + rail: always there
    let mut insp = ctl(
        "Inspector",
        if v.inspector {
            "Hide inspector"
        } else {
            "Inspector"
        },
        Cmd::Inspector,
        Look::Small,
        MAIN_HALF_W - 0.024 - SMALL[0] / 2.0,
        Y_HEADER,
        SMALL,
    );
    insp.on = v.inspector;
    out.push(insp);
    for (i, s) in Step::ALL.iter().enumerate() {
        let mut c = ctl(
            s.chip(),
            s.name(),
            Cmd::Goto(*s),
            Look::Rail,
            RAIL_X0 + RAIL_PITCH * i as f32,
            Y_RAIL - 0.010,
            RAIL,
        );
        c.on = *s == v.step;
        out.push(c);
    }
    let noun = target_noun(&v.target);
    if v.recording {
        out.push(ctl(
            "Stop take",
            "Stop take",
            Cmd::Stop,
            Look::Stop,
            SLOT_STOP,
            Y_ACTIONS,
            STOP,
        ));
    } else {
        match v.step {
            Step::Choose => {
                for (i, (id, t, name)) in TARGETS.iter().enumerate() {
                    let mut c = ctl(
                        id,
                        *name,
                        Cmd::SetTarget(t),
                        Look::Tile,
                        -0.155 + 0.155 * i as f32,
                        Y_TILES,
                        TILE,
                    );
                    c.on = v.target == *t;
                    out.push(c);
                }
            }
            Step::Record => {
                let (k, id) = rec_kind(&v.target, false);
                out.push(ctl(
                    id,
                    format!("Record a {noun}"),
                    Cmd::Rec(k),
                    Look::Primary,
                    SLOT_A,
                    Y_ACTIONS,
                    PRIMARY,
                ));
                out.push(ctl(
                    "Rec fit negative",
                    "Record a near-miss",
                    Cmd::Rec(TakeKind::FitNegative),
                    Look::Secondary,
                    SLOT_B,
                    Y_ACTIONS,
                    SECONDARY,
                ));
                let mut g = ctl(
                    "Ghost guidance",
                    "Ghost",
                    Cmd::Guidance,
                    Look::Secondary,
                    SLOT_C,
                    Y_ACTIONS,
                    TERTIARY,
                );
                g.on = v.ghost_on;
                out.push(g);
            }
            Step::Test => {
                let (k, id) = rec_kind(&v.target, true);
                out.push(ctl(
                    id,
                    format!("Test a {noun}"),
                    Cmd::Rec(k),
                    Look::Primary,
                    SLOT_A,
                    Y_ACTIONS,
                    PRIMARY,
                ));
                out.push(ctl(
                    "Rec held-out negative",
                    "Test a near-miss",
                    Cmd::Rec(TakeKind::HeldOutNegative),
                    Look::Secondary,
                    SLOT_B,
                    Y_ACTIONS,
                    SECONDARY,
                ));
            }
            Step::Review => {
                out.push(ctl(
                    "Confirm labels",
                    "Confirm labels",
                    Cmd::Confirm,
                    Look::Primary,
                    SLOT_A,
                    Y_ACTIONS,
                    PRIMARY,
                ));
                out.push(ctl(
                    "Exclude last",
                    "Exclude last",
                    Cmd::Exclude,
                    Look::Secondary,
                    SLOT_B,
                    Y_ACTIONS,
                    SECONDARY,
                ));
                out.push(ctl(
                    "Suggest ranges",
                    "Suggest ranges",
                    Cmd::SuggestRanges,
                    Look::Secondary,
                    SLOT_C,
                    Y_ACTIONS,
                    TERTIARY,
                ));
                if v.ranges_pending {
                    out.push(ctl(
                        "Next range",
                        "Next range",
                        Cmd::NextRange,
                        Look::Small,
                        -0.150,
                        Y_VISUAL - 0.020,
                        SMALL,
                    ));
                }
            }
            Step::Fit => out.push(ctl(
                "Fit",
                "Fit thresholds",
                Cmd::Fit,
                Look::Primary,
                SLOT_A,
                Y_ACTIONS,
                PRIMARY,
            )),
            Step::Validate => out.push(ctl(
                "Validate",
                "Validate",
                Cmd::Validate,
                Look::Primary,
                SLOT_A,
                Y_ACTIONS,
                PRIMARY,
            )),
            Step::Activate => {
                // the primary look follows what is next: commit first, then activate
                let (commit, activate) = if v.activate_next {
                    (Look::Secondary, Look::Primary)
                } else if v.live {
                    (Look::Secondary, Look::Secondary)
                } else {
                    (Look::Primary, Look::Secondary)
                };
                out.push(ctl(
                    "Commit",
                    "Commit",
                    Cmd::Commit,
                    commit,
                    SLOT_A,
                    Y_ACTIONS,
                    PRIMARY,
                ));
                out.push(ctl(
                    "Activate (all apps)",
                    "Activate for all apps",
                    Cmd::Activate,
                    activate,
                    SLOT_B,
                    Y_ACTIONS,
                    SECONDARY,
                ));
                out.push(ctl(
                    "Undo",
                    "Undo",
                    Cmd::Undo,
                    Look::Secondary,
                    SLOT_C,
                    Y_ACTIONS,
                    TERTIARY,
                ));
            }
        }
    }
    if v.inspector {
        let y = WING_Y.0 + 0.050;
        let mut d = ctl(
            "Delete last take",
            "Delete last take",
            Cmd::DeleteLast,
            Look::Danger,
            -0.065,
            y,
            SMALL,
        );
        d.surface = WING_R;
        let mut e = ctl(
            "Export takes",
            "Export takes",
            Cmd::Export,
            Look::Small,
            0.065,
            y,
            SMALL,
        );
        e.surface = WING_R;
        out.extend([d, e]);
    }
    out
}

pub fn dials(v: &View) -> Vec<DialSpec> {
    let d = |id, x| DialSpec {
        id,
        surface: MAIN,
        x,
        y: Y_VISUAL,
    };
    match v.step {
        _ if v.recording => vec![],
        Step::Fit => match v.target.as_str() {
            "index_pinch" => vec![d("Pinch enter", DIAL_TURN_X)],
            "palm_up_hold" => vec![d("Palm-up hold", DIAL_TURN_X)],
            _ => vec![],
        },
        Step::Review if v.ranges_pending => vec![
            d("Range start", DIAL_RANGE_START_X),
            d("Range end", DIAL_RANGE_END_X),
        ],
        _ => vec![],
    }
}

/// Where each control id lives: the chip that reveals it ("" = always visible while it
/// exists). A control that needs a particular target says so; revealing never changes it.
pub fn homes() -> Vec<(&'static str, &'static str, &'static str)> {
    let mut h = vec![
        ("Inspector", "", ""),
        ("Stop take", "", "shown only while recording"),
    ];
    for s in Step::ALL {
        h.push((s.chip(), "", ""));
    }
    for (id, t, _) in TARGETS {
        let _ = t;
        h.push((id, Step::Choose.chip(), ""));
    }
    for (t, _, _) in [
        ("index_pinch", 0, 0),
        ("palm_up_hold", 0, 0),
        ("open_hand", 0, 0),
    ] {
        h.push((rec_kind(t, false).1, Step::Record.chip(), t));
        h.push((rec_kind(t, true).1, Step::Test.chip(), t));
    }
    h.extend([
        ("Rec fit negative", Step::Record.chip(), ""),
        ("Ghost guidance", Step::Record.chip(), ""),
        ("Rec held-out negative", Step::Test.chip(), ""),
        ("Confirm labels", Step::Review.chip(), ""),
        ("Exclude last", Step::Review.chip(), ""),
        ("Suggest ranges", Step::Review.chip(), ""),
        (
            "Next range",
            Step::Review.chip(),
            "shown once ranges are suggested",
        ),
        (
            "Range start",
            Step::Review.chip(),
            "shown once ranges are suggested",
        ),
        (
            "Range end",
            Step::Review.chip(),
            "shown once ranges are suggested",
        ),
        ("Fit", Step::Fit.chip(), ""),
        ("Pinch enter", Step::Fit.chip(), "index_pinch"),
        ("Palm-up hold", Step::Fit.chip(), "palm_up_hold"),
        ("Validate", Step::Validate.chip(), ""),
        ("Commit", Step::Activate.chip(), ""),
        ("Activate (all apps)", Step::Activate.chip(), ""),
        ("Undo", Step::Activate.chip(), ""),
        ("Delete last take", "Inspector", ""),
        ("Export takes", "Inspector", ""),
    ]);
    h
}

/// Flatscreen projection used by verification to click controls: the server's flatscreen
/// window is 1280×720 with a 100° vertical FOV, its camera at `GESTURE_LAB_CAM` ("x,y,z",
/// default the origin; the harness passes the same position to the server).
pub const SCREEN: (f32, f32) = (1280.0, 720.0);
pub fn camera() -> Vec3 {
    std::env::var("GESTURE_LAB_CAM")
        .ok()
        .and_then(|s| {
            let v: Vec<f32> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            (v.len() == 3).then(|| Vec3::new(v[0], v[1], v[2]))
        })
        .unwrap_or(Vec3::ZERO)
}
pub const FOV_Y_DEG: f32 = 100.0;
pub fn screen_of(p: Vec3, cam: Vec3) -> (i32, i32) {
    let screen = SCREEN;
    let p = p - cam;
    let f = (screen.1 / 2.0) / (FOV_Y_DEG.to_radians() / 2.0).tan();
    (
        (screen.0 / 2.0 + p.x / -p.z * f).round() as i32,
        (screen.1 / 2.0 - p.y / -p.z * f).round() as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn views() -> Vec<View> {
        let mut v = Vec::new();
        for step in Step::ALL {
            for target in ["index_pinch", "palm_up_hold", "open_hand"] {
                for (recording, ranges_pending, inspector) in [
                    (false, false, false),
                    (true, false, true),
                    (false, true, true),
                ] {
                    v.push(View {
                        step,
                        inspector,
                        target: target.into(),
                        recording,
                        ranges_pending,
                        ghost_on: false,
                        activate_next: false,
                        live: false,
                    });
                }
            }
        }
        v
    }

    /// Hit areas in world millimetres: ≥ MIN_TARGET on each side and ≥ MIN_GAP apart (Meta:
    /// 22 mm targets, 12 mm spacing; Microsoft 3.2 cm buttons), in every reachable view.
    #[test]
    fn every_control_is_fingertip_sized_and_spaced_in_every_view() {
        for v in views() {
            let cs = controls(&v);
            let mut rects: Vec<(&str, Surface, f32, f32, f32, f32)> = cs
                .iter()
                .map(|c| {
                    (
                        c.id,
                        c.surface,
                        c.x - c.size[0] / 2.0,
                        c.x + c.size[0] / 2.0,
                        c.y - c.size[1] / 2.0,
                        c.y + c.size[1] / 2.0,
                    )
                })
                .collect();
            for d in dials(&v) {
                rects.push((
                    d.id,
                    d.surface,
                    d.x - DIAL_R,
                    d.x + DIAL_R,
                    d.y - DIAL_R,
                    d.y + DIAL_R,
                ));
            }
            for c in &cs {
                assert!(
                    c.size[0] >= MIN_TARGET && c.size[1] >= MIN_TARGET,
                    "{} too small: {:?}",
                    c.id,
                    c.size
                );
            }
            for (i, a) in rects.iter().enumerate() {
                for b in &rects[i + 1..] {
                    if a.1 != b.1 {
                        continue;
                    }
                    let gx = (b.2 - a.3).max(a.2 - b.3);
                    let gy = (b.4 - a.5).max(a.4 - b.5);
                    assert!(
                        gx.max(gy) >= MIN_GAP - 1e-4,
                        "{} and {} are {:.1} mm apart in {v:?}",
                        a.0,
                        b.0,
                        gx.max(gy) * 1e3
                    );
                }
            }
            for c in &cs {
                if c.surface == MAIN {
                    assert!(
                        c.x.abs() + c.size[0] / 2.0 <= MAIN_HALF_W
                            && c.y + c.size[1] / 2.0 <= MAIN_Y.1
                            && c.y - c.size[1] / 2.0 >= MAIN_Y.0,
                        "{} leaves the plate",
                        c.id
                    );
                }
            }
        }
    }

    #[test]
    fn every_control_id_has_one_home_and_ids_are_unique_per_view() {
        let homes = homes();
        let mut ids: Vec<&str> = homes.iter().map(|h| h.0).collect();
        ids.sort();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n, "duplicate homes");
        for v in views() {
            let cs = controls(&v);
            let mut seen = std::collections::HashSet::new();
            for c in &cs {
                assert!(seen.insert(c.id), "{} twice in {v:?}", c.id);
                assert!(ids.contains(&c.id), "{} has no home", c.id);
            }
            for d in dials(&v) {
                assert!(ids.contains(&d.id), "{} has no home", d.id);
            }
        }
    }

    #[test]
    fn primary_content_stays_within_comfortable_azimuth_and_on_screen() {
        // main plate: within ±32° azimuth; wings: within ±60° (flatscreen half-FOV is 64.6°)
        let main_edge = MAIN.az_deg(MAIN_HALF_W);
        assert!(main_edge <= 32.0, "{main_edge}");
        for w in [WING_L, WING_R] {
            let (a, b) = (w.az_deg(-WING_HALF_W).abs(), w.az_deg(WING_HALF_W).abs());
            assert!(a.max(b) <= 60.0, "wing edge at {}", a.max(b));
            assert!(
                a.min(b) >= main_edge,
                "wing overlaps main plate: {} < {main_edge}",
                a.min(b)
            );
        }
        for v in views() {
            for c in controls(&v) {
                let (x, y) = screen_of(c.surface.point(c.x, c.y, 0.0), Vec3::ZERO);
                assert!(
                    (0..1280).contains(&x) && (0..720).contains(&y),
                    "{} off screen at {x},{y}",
                    c.id
                );
            }
        }
    }
}
