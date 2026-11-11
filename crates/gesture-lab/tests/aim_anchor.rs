//! M13: how much the hand ray moves while a pinch closes and opens, per aim anchor.
//!
//! Runs only with `GESTURE_LAB_REAL_DATA` = colon-separated COPIES of headset data dirs. For
//! every real pinch (each hand; all are still holds) the ray from the shoulder through an
//! anchor, *starting at* that anchor, is evaluated on a panel 1 m along it. Reported per
//! anchor: how far the hit point wanders (mm) during the **close** (from where the closure
//! began to 150 ms after the latch) and the **open** (from where the opening began to 150 ms
//! after the release), relative to its position at the window start, and the largest
//! frame-to-frame **jump** (snap). A still 300 ms mid-hold window is the noise floor. Also the
//! M10c published ray (origin at the pinch point, aim through the index base, onset freeze)
//! through the real controller, for before/after. The takes carry no head pose (shoulder
//! fixed, head at the lab root). Prints `M13 …` lines (p50 / p90 / max over the pinches).

use gesture_lab::take;
use glam::Vec3;
use hand_gestures::{Engine, EngineInput, Finger, JointId, PoseLatch, TrajectoryPoint, ids};
use hand_ray::{
    AimAnchor, FrameIn, HandGeom, HeadPose, Hit, PinchOnset, Ray, RayController, RayMode,
    RaySmoother, Settings, ray_for, shoulder,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone)]
struct Frame {
    t: f64,
    /// The palm joint's pose: the hand's rigid frame (fingers excluded).
    palm_pose: (Vec3, glam::Quat),
    geom: HandGeom,
    joints: BTreeMap<&'static str, Vec3>,
    gap: f32,
    latched: bool,
}

fn hands() -> Option<Vec<Vec<Frame>>> {
    let dirs = std::env::var_os("GESTURE_LAB_REAL_DATA")?;
    let mut out = Vec::new();
    for dir in dirs.to_string_lossy().split(':') {
        let dir = PathBuf::from(dir);
        for id in take::list_takes(&dir) {
            let t = take::load_take(&dir, &id).unwrap();
            let profile = gesture_lab::replay::profile_of(
                &t.header.profile_values,
                t.header.profile_revision,
            )
            .unwrap();
            let mut e = Engine::new(profile);
            let mut by_hand: BTreeMap<u64, Vec<Frame>> = BTreeMap::new();
            for input in &t.inputs {
                let f = e.push(input.clone()).unwrap();
                let EngineInput::Observed(s) = input else {
                    continue;
                };
                let latched = f
                    .latches
                    .iter()
                    .find(|l| l.track == s.track() && l.pose == ids::INDEX_PINCH)
                    .is_some_and(|l| l.latch == PoseLatch::Active);
                let p = TrajectoryPoint::from_sample(s);
                let pos = |j: JointId| s.joint(j).known().map(|j| Vec3::from(j.position.0));
                let mut joints = BTreeMap::new();
                for (k, j) in [
                    ("wrist", JointId::Wrist),
                    ("palm", JointId::Palm),
                    ("index_meta", JointId::Metacarpal(Finger::Index)),
                    ("middle_meta", JointId::Metacarpal(Finger::Middle)),
                    ("index_knuckle", JointId::Proximal(Finger::Index)),
                    ("middle_knuckle", JointId::Proximal(Finger::Middle)),
                    ("ring_knuckle", JointId::Proximal(Finger::Ring)),
                    ("little_knuckle", JointId::Proximal(Finger::Little)),
                ] {
                    if let Some(v) = pos(j) {
                        joints.insert(k, v);
                    }
                }
                let (Some(pinch), Some(palm), Some(n), Some(th), Some(ix)) = (
                    p.pinch_point(),
                    p.palm_position(),
                    p.palm_normal(),
                    p.thumb_tip,
                    p.index_tip,
                ) else {
                    continue;
                };
                if joints.len() < 8 {
                    continue;
                }
                let Some(pp) = p.palm else { continue };
                let palm_pose = (
                    Vec3::from(pp.position),
                    glam::Quat::from_array(pp.orientation.0),
                );
                let geom = HandGeom {
                    right: s.side() == hand_gestures::Side::Right,
                    pinch: Vec3::from(pinch),
                    aim_root: joints["index_meta"],
                    palm: Vec3::from(palm),
                    palm_normal: Vec3::from(n),
                    anchor: AimAnchor::from_joints(
                        joints["wrist"],
                        joints["index_knuckle"],
                        joints["middle_knuckle"],
                        joints["ring_knuckle"],
                        joints["little_knuckle"],
                    ),
                };
                by_hand.entry(s.side() as u64).or_default().push(Frame {
                    t: s.at().0 as f64 / 1e6,
                    palm_pose,
                    geom,
                    joints,
                    gap: Vec3::from(th).distance(Vec3::from(ix)),
                    latched,
                });
            }
            out.extend(by_hand.into_values());
        }
    }
    Some(out)
}

/// The latest frame within 1 mm of the extreme gap on a walk back from `i` while the gap keeps
/// moving the same way (`closing`: it was larger before; else smaller before).
fn change_start(f: &[Frame], i: usize, closing: bool) -> usize {
    let mut k = i;
    let before = |a: f32, b: f32| {
        if closing {
            a + 0.001 >= b
        } else {
            a <= b + 0.001
        }
    };
    while k > 0 && before(f[k - 1].gap, f[k].gap) {
        k -= 1;
    }
    let ext =
        f[k..=i]
            .iter()
            .map(|x| x.gap)
            .fold(if closing { f32::MIN } else { f32::MAX }, |m, g| {
                if closing { m.max(g) } else { m.min(g) }
            });
    (k..=i)
        .rev()
        .find(|&j| (f[j].gap - ext).abs() <= 0.001)
        .unwrap_or(k)
}

fn hit(r: &Ray) -> Vec3 {
    r.at(1.0)
}

#[test]
fn aim_anchor_jitter_through_pinch_close_and_open() {
    let Some(all) = hands() else { return };
    let hands = &all;
    let head = HeadPose::ASSUMED;
    // windows: (close start, close end, open start, open end, still start) as frame indices
    struct W {
        hand: usize,
        close: (usize, usize),
        open: Option<(usize, usize)>,
        /// The release frame (the snap metric stops there: after it a click pulse holds the
        /// release ray on purpose).
        release: Option<usize>,
        still: Option<(usize, usize)>,
    }
    let mut wins = Vec::new();
    for (h, f) in hands.iter().enumerate() {
        for i in 1..f.len() {
            if !(f[i].latched && !f[i - 1].latched) {
                continue;
            }
            let c0 = change_start(f, i - 1, true);
            let c1 = f.iter().rposition(|x| x.t <= f[i].t + 150.0).unwrap();
            let rel = (i..f.len()).find(|&k| !f[k].latched);
            let open = rel.map(|r| {
                let o0 = change_start(f, r - 1, false);
                let o1 = f.iter().rposition(|x| x.t <= f[r].t + 150.0).unwrap();
                (o0, o1)
            });
            // a still 300 ms in the middle of the hold
            let still = rel.and_then(|r| {
                let mid = (f[i].t + f[r - 1].t) / 2.0;
                let a = f.iter().position(|x| x.t >= mid - 150.0)?;
                let b = f.iter().rposition(|x| x.t <= mid + 150.0)?;
                (b > a + 2).then_some((a, b))
            });
            wins.push(W {
                hand: h,
                close: (c0, c1),
                open,
                release: rel,
                still,
            });
        }
    }
    println!("M13 pinches: {}", wins.len());
    let stat = |mut v: Vec<f32>| {
        v.retain(|x| x.is_finite());
        v.sort_by(|a, b| a.total_cmp(b));
        let q = |p: f32| {
            v.get(((v.len() as f32 - 1.0) * p).round() as usize)
                .copied()
                .unwrap_or(f32::NAN)
        };
        format!("{:.1}/{:.1}/{:.1}", q(0.5), q(0.9), q(1.0))
    };
    let windows = |w: &W| {
        let mut v = vec![("close", w.close)];
        if let Some(o) = w.open {
            v.push(("open", o));
        }
        if let Some(st) = w.still {
            v.push(("still", st));
        }
        v
    };
    // 1. finger-induced shift: the anchor in the palm's own frame (the hand's rigid motion
    // removed), its largest displacement from the window start, and the hit shift that gives
    // on a panel 1 m away (origin shift plus the angle from the shoulder)
    let local = |f: &Frame, a: Vec3| f.palm_pose.1.inverse() * (a - f.palm_pose.0);
    let shift = |name: &str, pick: &dyn Fn(&Frame) -> Vec3| {
        let mut cols: BTreeMap<&str, Vec<f32>> = BTreeMap::new();
        for w in &wins {
            let f = &hands[w.hand];
            for (k, (a, b)) in windows(w) {
                let l0 = local(&f[a], pick(&f[a]));
                let reach = (pick(&f[a]) - shoulder(&head, f[a].geom.right)).length();
                let m = f[a..=b]
                    .iter()
                    .map(|x| local(x, pick(x)).distance(l0))
                    .fold(0f32, f32::max);
                cols.entry(k)
                    .or_default()
                    .push(m * (1.0 + 1.0 / reach) * 1000.0);
            }
        }
        println!(
            "M13 SHIFT {name}: finger-induced hit shift at 1 m, mm p50/p90/max — close {} | open {} | still {}",
            stat(cols.remove("close").unwrap_or_default()),
            stat(cols.remove("open").unwrap_or_default()),
            stat(cols.remove("still").unwrap_or_default())
        );
    };
    shift("pinch point", &|f| f.geom.pinch);
    shift("index base (metacarpal)", &|f| f.joints["index_meta"]);
    shift("middle base (metacarpal)", &|f| f.joints["middle_meta"]);
    shift("index knuckle", &|f| f.joints["index_knuckle"]);
    shift("knuckle centroid (4)", &|f| f.geom.anchor.unwrap());
    shift("wrist", &|f| f.joints["wrist"]);
    // 2. snap: how far the published ray is pulled from where the hand points (its own
    // smoothed ray), and its largest frame-to-frame jump, on a panel 1 m away
    let own_ray = |pick: &dyn Fn(&Frame) -> (Vec3, Vec3), h: usize| {
        let mut sm = RaySmoother::default();
        let mut last: Option<f64> = None;
        hands[h]
            .iter()
            .map(|f| {
                let dt = last.map_or(0.0, |l| ((f.t - l) / 1000.0) as f32);
                last = Some(f.t);
                let (origin, through) = pick(f);
                let s = shoulder(&head, f.geom.right);
                sm.push(
                    Ray {
                        origin,
                        dir: (through - s).normalize(),
                    },
                    dt,
                )
            })
            .collect::<Vec<_>>()
    };
    let published = |pick: &dyn Fn(&Frame) -> (Vec3, Vec3), freeze: bool, h: usize| {
        let mut c = RayController::new(Settings {
            freeze_on_onset: freeze,
            ..Settings::default()
        });
        let mut on = PinchOnset::default();
        let own = own_ray(pick, h);
        hands[h]
            .iter()
            .zip(own)
            .map(|(f, r)| {
                c.step(FrameIn {
                    at_ms: f.t,
                    tracked: true,
                    held: f.latched,
                    suppressed: false,
                    near: false,
                    armed: true,
                    onset: on.step(f.t, Some(f.gap), f.latched),
                    ray: Some(r),
                    ranked: vec![Hit {
                        target: 1,
                        min_distance: -0.003,
                        deepest: 1.0,
                    }],
                    base: Some(f.geom.aim_root),
                    gap: Some(f.gap),
                })
                .ray
            })
            .collect::<Vec<_>>()
    };
    let snap = |name: &str, pick: &dyn Fn(&Frame) -> (Vec3, Vec3), freeze: bool| {
        let (mut pull, mut jump) = (Vec::new(), Vec::new());
        for w in &wins {
            let own = own_ray(pick, w.hand);
            let pubd = published(pick, freeze, w.hand);
            for (k, (a, b)) in windows(w).into_iter().filter(|x| x.0 != "still") {
                // the open window only up to the release (see W::release)
                let b = if k == "open" {
                    w.release.map_or(b, |r| r.min(b))
                } else {
                    b
                };
                let d: Vec<Vec3> = (a..=b)
                    .filter_map(|i| pubd[i].map(|p| hit(&p) - hit(&own[i])))
                    .collect();
                pull.push(d.iter().map(|v| v.length()).fold(0f32, f32::max) * 1000.0);
                jump.push(
                    d.windows(2)
                        .map(|x| x[0].distance(x[1]))
                        .fold(0f32, f32::max)
                        * 1000.0,
                );
            }
        }
        println!(
            "M13 SNAP {name}: published vs the hand's own ray at 1 m while pinched (close..release), mm p50/p90/max — pull {} | snap jump {}",
            stat(pull),
            stat(jump)
        );
    };
    snap(
        "BEFORE (M10c: pinch-point origin, index-base aim, onset freeze)",
        &|f| (f.geom.pinch, f.geom.aim_root),
        true,
    );
    snap(
        "AFTER (M13: knuckle-centroid anchor, no freeze)",
        &|f| {
            let a = f.geom.anchor.unwrap();
            (a, a)
        },
        false,
    );
    let _ = (ray_for, RayMode::ShoulderPinch);
}
