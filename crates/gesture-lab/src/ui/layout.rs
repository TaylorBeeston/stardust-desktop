//! Where everything is: the guided steps, every control's one home, and the curved surfaces
//! they sit on (client-root metres, eye at the origin looking −Z).

use super::theme::*;
use gesture_lab::session::{SaveFix, TakeKind};
use glam::{Quat, Vec3};
use stardust_xr_fusion::spatial::Transform;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Pick,
    Teach,
    Try,
    Save,
    Play,
}
impl Step {
    pub const ALL: [Step; 5] = [Step::Pick, Step::Teach, Step::Try, Step::Save, Step::Play];
    pub fn index(self) -> usize {
        Step::ALL.iter().position(|s| *s == self).unwrap()
    }
    pub fn name(self) -> &'static str {
        match self {
            Step::Pick => "Pick",
            Step::Teach => "Teach",
            Step::Try => "Try",
            Step::Save => "Save",
            Step::Play => "Play",
        }
    }
    /// The step chip's control id (what drives press to reveal this step).
    pub fn chip(self) -> &'static str {
        match self {
            Step::Pick => "Step: Pick",
            Step::Teach => "Step: Teach",
            Step::Try => "Step: Try",
            Step::Save => "Step: Save",
            Step::Play => "Step: Play",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    // guided flow
    SetTarget(&'static str),
    GuidedRec { near_miss: bool },
    Stop,
    Discard(usize),
    Refit,
    Save,
    Fix(SaveFix),
    PlayReset,
    Done,
    DoneBack,
    Close,
    Goto(Step),
    Inspector,
    // expert controls (Inspector): the full pipeline, one button per stage
    Rec(TakeKind),
    Confirm,
    Exclude,
    Fit,
    Validate,
    Commit,
    Undo,
    Activate,
    Guidance,
    SuggestRanges,
    NextRange,
    DeleteLast,
    Export,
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
    /// a take chip in Teach (poke to discard)
    Chip,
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
pub const Y_ACTIONS: f32 = -0.139;
/// Gesture tiles in step 1 (no action row there).
pub const Y_TILES: f32 = -0.058;
/// Action slots (x centre on MAIN): primary, secondary, tertiary; Stop spans B+C.
pub const SLOT_A: f32 = -0.145;
pub const SLOT_B: f32 = 0.020;
pub const SLOT_STOP: f32 = 0.095;
pub const RAIL_X0: f32 = -0.205;
pub const RAIL_PITCH: f32 = 0.075;
/// Header buttons.
pub const HDR_INSPECT: [f32; 2] = [0.085, 0.042];
pub const HDR_DONE: [f32; 2] = [0.070, 0.042];
pub const HDR_INSPECT_X: f32 = MAIN_HALF_W - 0.007 - HDR_DONE[0] - 0.014 - HDR_INSPECT[0] / 2.0;
pub const HDR_DONE_X: f32 = MAIN_HALF_W - 0.007 - HDR_DONE[0] / 2.0;
/// Teach: take chips (newest first), each pokeable to discard when it may be discarded.
pub const CHIP: [f32; 2] = [0.145, 0.040];
pub const CHIP_ROWS: [f32; 2] = [-0.024, -0.078];
pub const CHIP_COLS: [f32; 3] = [-0.160, 0.0, 0.160];
pub const DISCARD_IDS: [&str; 6] = [
    "Discard 1",
    "Discard 2",
    "Discard 3",
    "Discard 4",
    "Discard 5",
    "Discard 6",
];
/// Dials in the visual band.
pub const DIAL_R: f32 = 0.032;
pub const DIAL_TURN_X: f32 = 0.185;
pub const DIAL_TURN2_X: f32 = 0.085;
pub const DIAL_RANGE_START_X: f32 = 0.055;
pub const DIAL_RANGE_END_X: f32 = 0.170;
/// Inspector expert grid: two columns, rows from the bottom of each wing.
pub const EXPERT_COLS: [f32; 2] = [-0.062, 0.062];
pub const EXPERT_ROW0: f32 = WING_Y.0 + 0.040;
pub const EXPERT_PITCH: f32 = 0.056;
pub const EXPERT_ROWS_L: usize = 3;
pub const EXPERT_ROWS_R: usize = 5;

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

/// Where the guided Save stands (decides the Save step's buttons).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SaveState {
    NotTried,
    Saved,
    Problem(Option<SaveFix>),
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
    /// Teach: for each shown take chip (newest first, ≤ 6), whether one poke may discard it
    pub chips: Vec<bool>,
    /// Try: a manual nudge pins the threshold (Re-fit is offered)
    pub pinned: bool,
    pub save: SaveState,
    /// the Done card is open (Close / Back)
    pub done_open: bool,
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

/// The expert controls (the old one-button-per-stage pipeline), in Inspector order.
fn expert(v: &View) -> Vec<(&'static str, String, Cmd, Look)> {
    let (kf, idf) = rec_kind(&v.target, false);
    let (kh, idh) = rec_kind(&v.target, true);
    let noun = target_noun(&v.target);
    vec![
        // left wing
        (idf, format!("Rec fit {noun}"), Cmd::Rec(kf), Look::Small),
        (
            "Rec fit negative",
            "Rec fit near-miss".into(),
            Cmd::Rec(TakeKind::FitNegative),
            Look::Small,
        ),
        (idh, format!("Rec check {noun}"), Cmd::Rec(kh), Look::Small),
        (
            "Rec held-out negative",
            "Rec check near-miss".into(),
            Cmd::Rec(TakeKind::HeldOutNegative),
            Look::Small,
        ),
        (
            "Confirm labels",
            "Confirm labels".into(),
            Cmd::Confirm,
            Look::Small,
        ),
        (
            "Exclude last",
            "Exclude last".into(),
            Cmd::Exclude,
            Look::Small,
        ),
        // right wing
        ("Fit", "Fit".into(), Cmd::Fit, Look::Small),
        ("Validate", "Validate".into(), Cmd::Validate, Look::Small),
        ("Commit", "Commit".into(), Cmd::Commit, Look::Small),
        (
            "Activate (all apps)",
            "Activate".into(),
            Cmd::Activate,
            Look::Small,
        ),
        ("Undo", "Undo".into(), Cmd::Undo, Look::Small),
        ("Ghost guidance", "Ghost".into(), Cmd::Guidance, Look::Small),
        (
            "Suggest ranges",
            "Suggest ranges".into(),
            Cmd::SuggestRanges,
            Look::Small,
        ),
        (
            "Export takes",
            "Export takes".into(),
            Cmd::Export,
            Look::Small,
        ),
        (
            "Delete last take",
            "Delete last take".into(),
            Cmd::DeleteLast,
            Look::Danger,
        ),
    ]
}

/// The controls that exist in `v`, in drawing order.
pub fn controls(v: &View) -> Vec<Ctl> {
    let mut out = Vec::new();
    // header: Inspector + Done (Done hides while its own card is open)
    let mut insp = ctl(
        "Inspector",
        if v.inspector { "Hide" } else { "Inspector" },
        Cmd::Inspector,
        Look::Small,
        HDR_INSPECT_X,
        Y_HEADER,
        HDR_INSPECT,
    );
    insp.on = v.inspector;
    out.push(insp);
    if !v.done_open {
        out.push(ctl(
            "Done",
            "Done",
            Cmd::Done,
            Look::Small,
            HDR_DONE_X,
            Y_HEADER,
            HDR_DONE,
        ));
    }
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
    if v.done_open {
        out.push(ctl(
            "Close lab",
            "Close the lab",
            Cmd::Close,
            Look::Primary,
            SLOT_A,
            Y_ACTIONS,
            PRIMARY,
        ));
        out.push(ctl(
            "Done: back",
            "Back",
            Cmd::DoneBack,
            Look::Secondary,
            SLOT_B,
            Y_ACTIONS,
            SECONDARY,
        ));
    } else if v.recording {
        out.push(ctl(
            "Stop take",
            "Stop take",
            Cmd::Stop,
            Look::Stop,
            SLOT_STOP,
            Y_ACTIONS,
            STOP,
        ));
    } else if v.ranges_pending {
        out.push(ctl(
            "Next range",
            "Next range",
            Cmd::NextRange,
            Look::Small,
            -0.150,
            Y_VISUAL - 0.020,
            SMALL,
        ));
    } else {
        match v.step {
            Step::Pick => {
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
            Step::Teach => {
                for (i, may) in v.chips.iter().enumerate().take(6) {
                    if *may {
                        out.push(ctl(
                            DISCARD_IDS[i],
                            "",
                            Cmd::Discard(i),
                            Look::Chip,
                            CHIP_COLS[i % 3],
                            CHIP_ROWS[i / 3],
                            CHIP,
                        ));
                    }
                }
                out.push(ctl(
                    "Teach: example",
                    format!("Record a {noun}"),
                    Cmd::GuidedRec { near_miss: false },
                    Look::Primary,
                    SLOT_A,
                    Y_ACTIONS,
                    PRIMARY,
                ));
                out.push(ctl(
                    "Teach: near-miss",
                    "Record a near-miss",
                    Cmd::GuidedRec { near_miss: true },
                    Look::Secondary,
                    SLOT_B,
                    Y_ACTIONS,
                    SECONDARY,
                ));
            }
            Step::Try => {
                if v.pinned {
                    out.push(ctl(
                        "Try: re-fit",
                        "Re-fit from takes",
                        Cmd::Refit,
                        Look::Secondary,
                        SLOT_A,
                        Y_ACTIONS,
                        PRIMARY,
                    ));
                }
            }
            Step::Save => match v.save {
                SaveState::Saved => out.push(ctl(
                    "Save: play",
                    "Go play",
                    Cmd::Goto(Step::Play),
                    Look::Primary,
                    SLOT_A,
                    Y_ACTIONS,
                    PRIMARY,
                )),
                SaveState::Problem(fix) => {
                    out.push(ctl(
                        "Save",
                        "Save again",
                        Cmd::Save,
                        Look::Secondary,
                        SLOT_A,
                        Y_ACTIONS,
                        PRIMARY,
                    ));
                    match fix {
                        Some(SaveFix::Tighten) => out.push(ctl(
                            "Fix: tighten",
                            "Make it stricter",
                            Cmd::Fix(SaveFix::Tighten),
                            Look::Primary,
                            SLOT_B + 0.0125,
                            Y_ACTIONS,
                            PRIMARY,
                        )),
                        Some(SaveFix::Loosen) => out.push(ctl(
                            "Fix: loosen",
                            "Make it looser",
                            Cmd::Fix(SaveFix::Loosen),
                            Look::Primary,
                            SLOT_B + 0.0125,
                            Y_ACTIONS,
                            PRIMARY,
                        )),
                        Some(SaveFix::RecordChecks) => out.push(ctl(
                            "Fix: record",
                            "Record check takes",
                            Cmd::Goto(Step::Teach),
                            Look::Primary,
                            SLOT_B + 0.0125,
                            Y_ACTIONS,
                            PRIMARY,
                        )),
                        None => {}
                    }
                }
                SaveState::NotTried => out.push(ctl(
                    "Save",
                    format!("Save my {noun}"),
                    Cmd::Save,
                    Look::Primary,
                    SLOT_A,
                    Y_ACTIONS,
                    PRIMARY,
                )),
            },
            Step::Play => out.push(ctl(
                "Play: reset",
                "Reset the blocks",
                Cmd::PlayReset,
                Look::Secondary,
                SLOT_A,
                Y_ACTIONS,
                PRIMARY,
            )),
        }
    }
    if v.inspector {
        for (i, (id, caption, cmd, look)) in expert(v).into_iter().enumerate() {
            let (surface, j) = if i < 2 * EXPERT_ROWS_L {
                (WING_L, i)
            } else {
                (WING_R, i - 2 * EXPERT_ROWS_L)
            };
            let rows = if surface == WING_L {
                EXPERT_ROWS_L
            } else {
                EXPERT_ROWS_R
            };
            let row = rows - 1 - j / 2;
            let mut c = ctl(
                id,
                caption,
                cmd,
                look,
                EXPERT_COLS[j % 2],
                EXPERT_ROW0 + EXPERT_PITCH * row as f32,
                SMALL,
            );
            c.surface = surface;
            c.on = cmd == Cmd::Guidance && v.ghost_on;
            out.push(c);
        }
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
    if v.recording || v.done_open {
        return vec![];
    }
    if v.ranges_pending {
        return vec![
            d("Range start", DIAL_RANGE_START_X),
            d("Range end", DIAL_RANGE_END_X),
        ];
    }
    match v.step {
        Step::Try => match v.target.as_str() {
            "index_pinch" => vec![d("Pinch enter", DIAL_TURN_X)],
            "palm_up_hold" => vec![
                d("Palm-up enter", DIAL_TURN2_X),
                d("Palm-up hold", DIAL_TURN_X),
            ],
            _ => vec![d("Open-hand enter", DIAL_TURN_X)],
        },
        _ => vec![],
    }
}

/// Where each control id lives: the chip that reveals it ("" = always visible while it
/// exists). A control that needs a particular target says so; revealing never changes it.
pub fn homes() -> Vec<(&'static str, &'static str, &'static str)> {
    let mut h = vec![
        ("Inspector", "", ""),
        ("Done", "", ""),
        ("Close lab", "Done", ""),
        ("Done: back", "Done", ""),
        ("Stop take", "", "shown only while recording"),
    ];
    for s in Step::ALL {
        h.push((s.chip(), "", ""));
    }
    for (id, _, _) in TARGETS {
        h.push((id, Step::Pick.chip(), ""));
    }
    for id in DISCARD_IDS {
        h.push((
            id,
            Step::Teach.chip(),
            "a take in that slot that may be discarded",
        ));
    }
    for t in ["index_pinch", "palm_up_hold", "open_hand"] {
        h.push((rec_kind(t, false).1, "Inspector", t));
        h.push((rec_kind(t, true).1, "Inspector", t));
    }
    h.extend([
        ("Teach: example", Step::Teach.chip(), ""),
        ("Teach: near-miss", Step::Teach.chip(), ""),
        (
            "Try: re-fit",
            Step::Try.chip(),
            "shown after a manual nudge",
        ),
        ("Save", Step::Save.chip(), ""),
        (
            "Save: play",
            Step::Save.chip(),
            "shown after a successful Save",
        ),
        (
            "Fix: tighten",
            Step::Save.chip(),
            "shown when Save found false triggers",
        ),
        (
            "Fix: loosen",
            Step::Save.chip(),
            "shown when Save found misses",
        ),
        (
            "Fix: record",
            Step::Save.chip(),
            "shown when Save needs fresh check takes",
        ),
        ("Play: reset", Step::Play.chip(), ""),
        ("Pinch enter", Step::Try.chip(), "index_pinch"),
        ("Palm-up enter", Step::Try.chip(), "palm_up_hold"),
        ("Palm-up hold", Step::Try.chip(), "palm_up_hold"),
        ("Open-hand enter", Step::Try.chip(), "open_hand"),
        ("Next range", "", "shown once ranges are suggested"),
        ("Range start", "", "shown once ranges are suggested"),
        ("Range end", "", "shown once ranges are suggested"),
        ("Rec fit negative", "Inspector", ""),
        ("Rec held-out negative", "Inspector", ""),
        ("Confirm labels", "Inspector", ""),
        ("Exclude last", "Inspector", ""),
        ("Fit", "Inspector", ""),
        ("Validate", "Inspector", ""),
        ("Commit", "Inspector", ""),
        ("Activate (all apps)", "Inspector", ""),
        ("Undo", "Inspector", ""),
        ("Ghost guidance", "Inspector", ""),
        ("Suggest ranges", "Inspector", ""),
        ("Export takes", "Inspector", ""),
        ("Delete last take", "Inspector", ""),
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
                for (recording, ranges_pending, inspector, done_open) in [
                    (false, false, false, false),
                    (true, false, true, false),
                    (false, true, true, false),
                    (false, false, true, true),
                ] {
                    for save in [
                        SaveState::NotTried,
                        SaveState::Saved,
                        SaveState::Problem(Some(SaveFix::Tighten)),
                        SaveState::Problem(Some(SaveFix::RecordChecks)),
                        SaveState::Problem(None),
                    ] {
                        v.push(View {
                            step,
                            inspector,
                            target: target.into(),
                            recording,
                            ranges_pending,
                            ghost_on: false,
                            chips: vec![true; 6],
                            pinned: true,
                            save,
                            done_open,
                        });
                    }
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
