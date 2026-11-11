//! M12: momentum after a scroll, on the real pinch recordings.
//!
//! Runs only with `GESTURE_LAB_REAL_DATA` = colon-separated COPIES of headset data dirs.
//! 1. **Release flick.** For every real pinch (each hand; all are still holds), the release
//!    velocity the fling would use, as if the pinch had been a scroll: the shoulder → hand-base
//!    ray's travel on a panel 1 m away, over the last 80 ms, (a) ending at the release
//!    (naive) and (b) ending where the thumb–index gap began to open (what hand-ray does). The
//!    gap between the two is the flick that opening a pinch adds.
//! 2. **False flings.** The same pinches through the whole hand-ray pipeline (pose-engine
//!    latch, `PinchOnset`, one-euro, `RayController` with a compact target always under the
//!    ray): how many became scrolls, and how many flung (should be 0).
//!
//! Prints `M12 …` lines. The takes carry no head pose (shoulder fixed, head at the lab root).

use gesture_lab::take;
use glam::{Vec2, Vec3};
use hand_gestures::{Engine, EngineInput, Finger, JointId, PoseLatch, TrajectoryPoint, ids};
use hand_ray::{
    Event, FlingSettings, FrameIn, HandGeom, HeadPose, Hit, PinchOnset, Ray, RayController,
    RayMode, RaySmoother, ReleaseTracker, Settings, ray_for,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy)]
struct Frame {
    t: f64,
    geom: HandGeom,
    gap: f32,
    latched: bool,
}

fn takes() -> Option<Vec<Vec<Frame>>> {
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
                let root = s
                    .joint(JointId::Metacarpal(Finger::Index))
                    .known()
                    .map(|j| Vec3::from(j.position.0));
                let (Some(pinch), Some(palm), Some(n), Some(root), Some(th), Some(ix)) = (
                    p.pinch_point(),
                    p.palm_position(),
                    p.palm_normal(),
                    root,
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
                    gap: Vec3::from(th).distance(Vec3::from(ix)),
                    latched,
                });
            }
            out.extend(by_hand.into_values());
        }
    }
    Some(out)
}

/// Panel-space position (metres right / up) of a ray's hit on a panel 1 m away.
fn panel_pos(r: &Ray) -> Vec2 {
    let yaw = r.dir.x.atan2(-r.dir.z);
    let pitch = r.dir.y.asin();
    Vec2::new(yaw, pitch)
}

#[test]
fn fling_on_real_pinch_recordings() {
    let Some(hands) = takes() else {
        return;
    };
    let head = HeadPose::ASSUMED;
    let s = FlingSettings::default();
    // 1. the release flick, naive vs opening excluded
    let (mut naive, mut excluded, mut opening) = (Vec::new(), Vec::new(), Vec::new());
    for frames in &hands {
        let releases: Vec<usize> = (1..frames.len())
            .filter(|&i| frames[i - 1].latched && !frames[i].latched)
            .collect();
        for i in releases {
            let t_rel = frames[i].t;
            let (mut with_gap, mut without) =
                (ReleaseTracker::default(), ReleaseTracker::default());
            for f in frames[..=i].iter().filter(|f| t_rel - f.t <= 1000.0) {
                let Some(r) = ray_for(RayMode::ShoulderPinch, &f.geom, &head) else {
                    continue;
                };
                with_gap.push(f.t, panel_pos(&r), Some(f.gap));
                without.push(f.t, panel_pos(&r), None);
            }
            if let (Some(a), Some(b)) =
                (without.release_velocity(&s), with_gap.release_velocity(&s))
            {
                naive.push(a.velocity.length());
                excluded.push(b.velocity.length());
                opening.push(b.opening_ms as f32);
            }
        }
    }
    let stat = |mut v: Vec<f32>| {
        v.sort_by(|a, b| a.total_cmp(b));
        let q = |p: f32| {
            v.get(((v.len() as f32 - 1.0) * p).round() as usize)
                .copied()
                .unwrap_or(f32::NAN)
        };
        format!(
            "p50 {:.2} p90 {:.2} max {:.2} (n={})",
            q(0.5),
            q(0.9),
            q(1.0),
            v.len()
        )
    };
    println!(
        "M12 release speed at 1 m, naive (to the release) m/s: {}",
        stat(naive.clone())
    );
    println!(
        "M12 release speed at 1 m, opening excluded m/s:      {}",
        stat(excluded.clone())
    );
    println!("M12 opening excluded ms: {}", stat(opening));
    println!(
        "M12 releases over the fling threshold ({:.2} m/s): naive {}, opening excluded {}",
        s.min_speed_mps,
        naive.iter().filter(|v| **v >= s.min_speed_mps).count(),
        excluded.iter().filter(|v| **v >= s.min_speed_mps).count()
    );
    // 2. the whole pipeline: gestures, taps and flings on the real pinches
    let (mut pinches, mut scrolls, mut drags, mut taps, mut flings, mut skipped) =
        (0, 0, 0, 0, 0, 0);
    for frames in &hands {
        let mut c = RayController::new(Settings::default());
        let mut sm = RaySmoother::default();
        let mut on = PinchOnset::default();
        let mut last: Option<f64> = None;
        for f in frames {
            let ray = ray_for(RayMode::ShoulderPinch, &f.geom, &head).map(|r| {
                let dt = last.map_or(0.0, |l| ((f.t - l) / 1000.0) as f32);
                sm.push(r, dt)
            });
            last = Some(f.t);
            let onset = on.step(f.t, Some(f.gap), f.latched);
            let out = c.step(FrameIn {
                at_ms: f.t,
                tracked: true,
                held: f.latched,
                suppressed: false,
                near: false,
                armed: true,
                onset,
                ray,
                ranked: vec![Hit {
                    target: 1,
                    min_distance: -0.003, // a desktop panel (surface)
                    deepest: 1.0,
                }],
                base: Some(f.geom.aim_root),
                gap: Some(f.gap),
            });
            for e in &out.events {
                match e {
                    Event::Locked { .. } => pinches += 1,
                    Event::Gesture { gesture, .. } => match gesture {
                        hand_ray::Gesture::Scroll => scrolls += 1,
                        hand_ray::Gesture::Drag => drags += 1,
                        hand_ray::Gesture::Undecided => {}
                    },
                    Event::Tapped { .. } => taps += 1,
                    Event::FlingStart { .. } => flings += 1,
                    Event::FlingSkipped { .. } => skipped += 1,
                    _ => {}
                }
            }
        }
    }
    println!(
        "M12 pipeline on the real pinches: {pinches} locks, {scrolls} scrolls, {drags} drags, {taps} clicks/right-clicks, {flings} flings, {skipped} slow scroll releases (no fling)"
    );
    assert_eq!(flings, 0, "no real still pinch may fling");
}
