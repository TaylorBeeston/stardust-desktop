//! M10c: does the hand-ray aim stay where it was before the fingers started closing?
//!
//! Runs only with `GESTURE_LAB_REAL_DATA` = colon-separated COPIES of headset data dirs.
//! Every real pinch (each hand separately: the 2026-11-10 takes track both hands) is replayed
//! through the real hand-ray pieces: the pose engine's pinch latch, `PinchOnset`, the one-euro
//! smoother and `RayController`. The reference aim is the raw ray at the thumb–index gap's
//! last peak before the latch (the fingers still open); the error is the angle between the ray
//! the target gets and that aim, at the press and 100 / 200 / 300 ms into the hold. The takes
//! carry no head pose, so the shoulder is a fixed point (head assumed at the lab root).
//! Prints `M10C …` lines (p50 / p90 / max over the pinches).

use gesture_lab::take;
use glam::Vec3;
use hand_gestures::{Engine, EngineInput, Finger, JointId, PoseLatch, TrajectoryPoint, ids};
use hand_ray::{
    FrameIn, HandGeom, HeadPose, Hit, PinchOnset, Ray, RayController, RayMode, RaySmoother,
    Settings, lookback_ms_for, ray_for, shoulder,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

struct Frame {
    t: f64,
    geom: HandGeom,
    wrist: Vec3,
    gap: f32,
    latched: bool,
}

/// The frame where the final closure began: from the latch, walk back while the gap was
/// larger (or within 1 mm) the frame before; the latest frame on that walk within 1 mm of
/// its widest gap.
fn closure_start(p: &[Frame]) -> Option<&Frame> {
    let i0 = p.iter().rposition(|f| f.t <= 0.0)?;
    let mut i = i0;
    while i > 0 && p[i - 1].gap + 0.001 >= p[i].gap {
        i -= 1;
    }
    let widest = p[i..=i0].iter().map(|f| f.gap).fold(f32::MIN, f32::max);
    p[i..=i0].iter().rev().find(|f| f.gap >= widest - 0.001)
}

#[test]
fn ray_aim_freeze_at_real_pinch_onsets() {
    let Some(dirs) = std::env::var_os("GESTURE_LAB_REAL_DATA") else {
        return;
    };
    let head = HeadPose::ASSUMED;
    let mut pinches: Vec<Vec<Frame>> = Vec::new();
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
                let (Some(pinch), Some(palm), Some(n), Some(root), Some(wrist), Some(th), Some(ix)) = (
                    p.pinch_point(),
                    p.palm_position(),
                    p.palm_normal(),
                    pos(JointId::Metacarpal(Finger::Index)),
                    pos(JointId::Wrist),
                    p.thumb_tip,
                    p.index_tip,
                ) else {
                    continue;
                };
                by_hand.entry(s.side() as u64).or_default().push(Frame {
                    t: s.at().0 as f64 / 1e6,
                    geom: HandGeom {
                        right: s.side() == hand_gestures::Side::Right,
                        pinch: Vec3::from(pinch),
                        aim_root: root,
                        palm: Vec3::from(palm),
                        palm_normal: Vec3::from(n),
                        anchor: None,
                    },
                    wrist,
                    gap: Vec3::from(th).distance(Vec3::from(ix)),
                    latched,
                });
            }
            for frames in by_hand.into_values() {
                let latches: Vec<f64> = frames
                    .windows(2)
                    .filter(|w| w[1].latched && !w[0].latched)
                    .map(|w| w[1].t)
                    .collect();
                for t0 in latches {
                    pinches.push(
                        frames
                            .iter()
                            .filter(|f| f.t >= t0 - 800.0 && f.t <= t0 + 400.0)
                            .map(|f| Frame {
                                t: f.t - t0,
                                geom: f.geom,
                                wrist: f.wrist,
                                gap: f.gap,
                                latched: f.latched,
                            })
                            .collect(),
                    );
                }
            }
        }
    }
    println!("M10C pinches: {}", pinches.len());
    type RawRay<'a> = &'a dyn Fn(&Frame) -> Option<Ray>;
    let deg = |a: &Ray, b: &Ray| a.angle_to(b).to_degrees();
    let stat = |mut v: Vec<f32>| {
        v.retain(|x| x.is_finite());
        v.sort_by(|a, b| a.total_cmp(b));
        let q = |p: f32| {
            v.get(((v.len() as f32 - 1.0) * p).round() as usize)
                .copied()
        };
        (q(0.5), q(0.9), v.last().copied(), v.len())
    };
    // published ray per frame from the real controller (one compact target always under the
    // ray, gate armed, so every press locks)
    let published = |p: &[Frame], raw: RawRay, lookback: f64, freeze: bool, smooth: bool| {
        let mut c = RayController::new(Settings {
            lookback_ms: lookback,
            // these rows measure the M10b/M10c behaviour (the freeze is off since M13)
            freeze_on_onset: true,
            ..Settings::default()
        });
        let mut sm = RaySmoother::default();
        let mut on = PinchOnset::default();
        let mut last: Option<f64> = None;
        p.iter()
            .map(|f| {
                let r = raw(f).map(|r| {
                    let dt = last.map_or(0.0, |l| ((f.t - l) / 1000.0) as f32);
                    if smooth { sm.push(r, dt) } else { r }
                });
                last = Some(f.t);
                let onset = if freeze {
                    on.step(f.t, Some(f.gap), f.latched)
                } else {
                    None
                };
                let out = c.step(FrameIn {
                    at_ms: f.t,
                    tracked: true,
                    held: f.latched,
                    suppressed: false,
                    near: false,
                    armed: true,
                    onset,
                    ray: r,
                    ranked: vec![Hit {
                        target: 1,
                        min_distance: -0.05,
                        deepest: 1.5,
                    }],
                    base: None,
                    gap: None,
                });
                (f.t, out.ray)
            })
            .collect::<Vec<_>>()
    };
    let at = |v: &[(f64, Option<Ray>)], t: f64| v.iter().rev().find(|x| x.0 <= t).and_then(|x| x.1);
    let report = |name: &str, raw: RawRay, lookback: f64, freeze: bool, smooth: bool| {
        let mut cols: [Vec<f32>; 4] = Default::default();
        for p in &pinches {
            let pubs = published(p, raw, lookback, freeze, smooth);
            // the reference: the raw ray where the closure began, walking back from the latch
            // while the gap keeps growing (1 mm noise allowed)
            let Some(peak) = closure_start(p) else {
                continue;
            };
            let Some(aim) = raw(peak) else { continue };
            for (k, t) in [0.0, 100.0, 200.0, 300.0].into_iter().enumerate() {
                cols[k].push(at(&pubs, t).map(|r| deg(&r, &aim)).unwrap_or(f32::NAN));
            }
        }
        let s = cols.map(stat);
        let f = |x: Option<f32>| x.map_or("-".into(), |v| format!("{v:.1}"));
        println!(
            "M10C {name}: aim error vs the pre-closure aim (deg p50/p90/max, n={}): press {}/{}/{}, +100 {}/{}/{}, +200 {}/{}/{}, +300 {}/{}/{}",
            s[0].3,
            f(s[0].0),
            f(s[0].1),
            f(s[0].2),
            f(s[1].0),
            f(s[1].1),
            f(s[1].2),
            f(s[2].0),
            f(s[2].1),
            f(s[2].2),
            f(s[3].0),
            f(s[3].1),
            f(s[3].2),
        );
    };
    let old: RawRay = &|f: &Frame| {
        let v = f.geom.pinch - shoulder(&head, f.geom.right);
        Some(Ray {
            origin: f.geom.pinch,
            dir: v.normalize(),
        })
    };
    let base: RawRay = &|f: &Frame| ray_for(RayMode::ShoulderPinch, &f.geom, &head);
    let wrist: RawRay = &|f: &Frame| {
        let g = HandGeom {
            aim_root: f.wrist,
            ..f.geom
        };
        ray_for(RayMode::ShoulderPinch, &g, &head)
    };
    let palm: RawRay = &|f: &Frame| ray_for(RayMode::Palm, &f.geom, &head);
    let lb = lookback_ms_for(RayMode::ShoulderPinch);
    // per pinch: when the closure began, when PinchOnset saw it, from what gap
    for p in &pinches {
        let mut on = PinchOnset::default();
        let first = p
            .iter()
            .find_map(|f| on.step(f.t, Some(f.gap), f.latched).map(|s| (f.t, s)));
        let cs = closure_start(p);
        println!(
            "M10C pinch: closure began {:?} ms (gap {:.0} mm), onset seen at {:?} ms with start {:?} ms",
            cs.map(|f| f.t.round()),
            cs.map_or(f32::NAN, |f| f.gap * 1000.0),
            first.map(|x| x.0.round()),
            first.map(|x| x.1.round())
        );
    }
    report(
        "shoulder M10 (pinch point, no correction)",
        old,
        0.0,
        false,
        false,
    );
    report(
        "shoulder M10b (hand base, 200 ms look-back, one-euro)",
        base,
        lb,
        false,
        true,
    );
    report(
        "shoulder M10c (hand base, onset freeze, one-euro)",
        base,
        lb,
        true,
        true,
    );
    report(
        "shoulder M10c without one-euro (onset freeze)",
        base,
        lb,
        true,
        false,
    );
    report(
        "shoulder M10c via wrist (onset freeze, one-euro)",
        wrist,
        lb,
        true,
        true,
    );
    report(
        "palm M10b (200 ms look-back, one-euro)",
        palm,
        lb,
        false,
        true,
    );
    report("palm M10c (onset freeze, one-euro)", palm, lb, true, true);
}
