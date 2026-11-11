//! The pure ray: geometry, ranking and the lock state machine, frame by frame.

use glam::{Quat, Vec3};
use hand_ray::{
    Event, FrameIn, HandGeom, HeadPose, Hit, IgnoreReason, Ray, RayController, RayMode,
    RaySmoother, ReleaseReason, Settings, rank_hits, ray_for, shoulder,
};

const DT: f64 = 1000.0 / 90.0;

fn ray() -> Ray {
    Ray {
        origin: Vec3::new(0.1, -0.2, -0.4),
        dir: Vec3::NEG_Z,
    }
}
/// A hit on a desktop panel (a thin surface: the ray enters 3 mm, like the live panels).
fn hit(target: u64, deepest: f32) -> Hit {
    Hit {
        target,
        min_distance: -0.003,
        deepest,
    }
}

/// Drives one controller at 90 Hz.
struct Rig {
    c: RayController,
    t: f64,
}
impl Rig {
    fn new() -> Self {
        Rig {
            c: RayController::new(Settings::default()),
            t: 0.0,
        }
    }
    fn frame(&mut self, tracked: bool, held: bool, near: bool, ranked: Vec<Hit>) -> hand_ray::Out {
        self.t += DT;
        self.c.step(FrameIn {
            at_ms: self.t,
            tracked,
            held,
            suppressed: false,
            near,
            armed: true,
            onset: None,
            ray: tracked.then(ray),
            ranked,
            base: None,
            gap: None,
        })
    }
    fn frames(
        &mut self,
        n: usize,
        tracked: bool,
        held: bool,
        near: bool,
        ranked: Vec<Hit>,
    ) -> Vec<Event> {
        (0..n)
            .flat_map(|_| self.frame(tracked, held, near, ranked.clone()).events)
            .collect()
    }
}

fn locked(ev: &[Event]) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| {
            if let Event::Locked { target, .. } = e {
                Some(*target)
            } else {
                None
            }
        })
        .collect()
}
fn releases(ev: &[Event]) -> Vec<(u64, ReleaseReason)> {
    ev.iter()
        .filter_map(|e| {
            if let Event::Released { target, reason, .. } = e {
                Some((*target, *reason))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn shoulder_estimate_follows_head_yaw_not_pitch() {
    let head = HeadPose {
        position: Vec3::new(0.0, 1.6, 0.0),
        orientation: Quat::IDENTITY,
    };
    let r = shoulder(&head, true);
    assert!((r - Vec3::new(0.17, 1.4, 0.05)).length() < 1e-5, "{r}");
    let l = shoulder(&head, false);
    assert!((l.x + 0.17).abs() < 1e-5);
    // looking down 40° moves nothing
    let pitched = HeadPose {
        orientation: Quat::from_rotation_x(-0.7),
        ..head
    };
    assert!((shoulder(&pitched, true) - r).length() < 1e-5);
    // turned 90° left: forward is −X, so the right shoulder is toward −Z (and "back" is +X)
    let yawed = HeadPose {
        orientation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
        ..head
    };
    let ry = shoulder(&yawed, true);
    assert!((ry - Vec3::new(0.05, 1.4, -0.17)).length() < 1e-4, "{ry}");
}

#[test]
fn both_ray_modes_point_where_they_should() {
    let head = HeadPose {
        position: Vec3::new(0.0, 1.6, 0.0),
        orientation: Quat::IDENTITY,
    };
    let hand = HandGeom {
        right: true,
        pinch: Vec3::new(0.17, 1.4, -0.5),
        aim_root: Vec3::new(0.17, 1.4, -0.4),
        palm: Vec3::new(0.17, 1.38, -0.45),
        palm_normal: Vec3::new(0.0, 0.0, -2.0),
        anchor: None,
    };
    let s = ray_for(RayMode::ShoulderPinch, &hand, &head).unwrap();
    assert!(s.origin == hand.pinch);
    assert!(
        (s.dir - Vec3::NEG_Z).length() < 1e-5,
        "straight out from the shoulder: {}",
        s.dir
    );
    let p = ray_for(RayMode::Palm, &hand, &head).unwrap();
    assert!(p.origin == hand.palm && (p.dir - Vec3::NEG_Z).length() < 1e-6);
    // a pinch at the shoulder has no direction
    let at_shoulder = HandGeom {
        aim_root: shoulder(&head, true),
        ..hand
    };
    // the shoulder ray aims through the base of the hand: closing the pinch (the pinch point
    // moves 3 cm) does not move it
    let closed = HandGeom {
        pinch: hand.pinch + Vec3::new(0.0, -0.03, 0.01),
        ..hand
    };
    let c = ray_for(RayMode::ShoulderPinch, &closed, &head).unwrap();
    assert!(c.dir == s.dir && c.origin == closed.pinch);
    assert!(ray_for(RayMode::ShoulderPinch, &at_shoulder, &head).is_none());
    // the pointer orientation's −Z is the ray
    assert!((s.orientation() * Vec3::NEG_Z - s.dir).length() < 1e-5);
}

#[test]
fn one_euro_smoothing_steadies_a_still_hand_follows_a_moving_one_and_snaps_after_reset() {
    let still = |i: usize| Ray {
        origin: Vec3::ZERO,
        // ±1° of alternating jitter around −Z
        dir: (Quat::from_rotation_y(if i.is_multiple_of(2) { 0.0175 } else { -0.0175 })
            * Vec3::NEG_Z),
    };
    let mut s = RaySmoother::default();
    let mut out = Vec::new();
    for i in 0..90 {
        out.push(s.push(still(i), 1.0 / 90.0));
    }
    let wobble = out[60..]
        .windows(2)
        .map(|w| w[0].angle_to(&w[1]).to_degrees())
        .fold(0f32, f32::max);
    // light smoothing: at least 75 % of an extreme 2° frame-to-frame jitter removed
    assert!(wobble < 0.5, "2° frame-to-frame jitter left at {wobble}°");
    // a 60°/s sweep is followed within a few degrees
    let mut s = RaySmoother::default();
    let mut lag = 0.0;
    for i in 0..90 {
        let raw = Ray {
            origin: Vec3::ZERO,
            dir: Quat::from_rotation_y((i as f32 / 90.0) * 60f32.to_radians()) * Vec3::NEG_Z,
        };
        lag = s.push(raw, 1.0 / 90.0).angle_to(&raw).to_degrees();
    }
    assert!(lag < 6.0, "lag {lag}° at 60°/s");
    // the same 100 ms step at 90 and 30 Hz lands close
    let a = Ray {
        origin: Vec3::ZERO,
        dir: Vec3::NEG_Z,
    };
    let b = Ray {
        origin: Vec3::X * 0.1,
        dir: (Quat::from_rotation_y(0.3) * Vec3::NEG_Z),
    };
    let run = |hz: f32| {
        let mut s = RaySmoother::default();
        s.push(a, 0.0);
        let mut r = a;
        for _ in 0..(hz as usize / 10) {
            r = s.push(b, 1.0 / hz);
        }
        r
    };
    let d = run(90.0).angle_to(&run(30.0)).to_degrees();
    assert!(d < 3.0, "100 ms at 90 vs 30 Hz differ by {d}°");
    let mut s = RaySmoother::default();
    s.push(a, 0.0);
    s.reset();
    assert_eq!(s.push(b, 0.011), b);
}

#[test]
fn ranking_drops_misses_and_our_own_field_and_puts_catch_alls_last() {
    let s = Settings::default();
    let hits = vec![
        Hit {
            target: 1,
            min_distance: 0.01,
            deepest: 1.0,
        }, // a miss
        Hit {
            target: 2,
            min_distance: -24.0,
            deepest: 0.0,
        }, // our own 25 m sphere
        Hit {
            target: 3,
            min_distance: -5.5,
            deepest: 0.3,
        }, // a 6 m catch-all (the bead)
        Hit {
            target: 4,
            min_distance: -0.04,
            deepest: 2.0,
        }, // far compact target
        Hit {
            target: 5,
            min_distance: -0.04,
            deepest: 1.0,
        }, // nearer compact target
        Hit {
            target: 6,
            min_distance: -0.04,
            deepest: 9.0,
        }, // past the beam
    ];
    let order: Vec<u64> = rank_hits(hits, &s).iter().map(|h| h.target).collect();
    assert_eq!(order, vec![5, 4, 3]);
}

#[test]
fn hover_is_quiet_and_a_pinch_locks_the_target_under_the_ray() {
    let mut r = Rig::new();
    let out = r.frame(true, false, false, vec![hit(7, 1.5), hit(8, 2.0)]);
    assert!(out.visible && !out.pressed);
    // quiet hover (M10b): drawn with a marker on the top hit, but nothing is sent
    assert!(out.send_to.is_empty() && out.hit_point.is_some());
    r.frames(10, true, false, false, vec![hit(7, 1.5)]);
    let out = r.frame(true, true, false, vec![hit(7, 1.5)]);
    assert_eq!(locked(&out.events), vec![7]);
    // the lock frame primes the target unpressed (it has not heard the quiet hover)…
    assert!(!out.pressed && out.send_to == vec![7] && out.locked == Some(7));
    // …for 60 ms, then presses
    let out = r.frame(true, true, false, vec![hit(7, 1.5)]);
    assert!(!out.pressed && out.send_to == vec![7]);
    for _ in 0..5 {
        r.frame(true, true, false, vec![hit(7, 1.5)]);
    }
    let out = r.frame(true, true, false, vec![hit(7, 1.5)]);
    assert!(out.pressed && out.send_to == vec![7]);
    assert!((out.hit_point.unwrap() - ray().at(1.5)).length() < 1e-5);
    // the ray drifts off the target and onto another: still locked to the first
    for _ in 0..30 {
        let o = r.frame(true, true, false, vec![hit(9, 1.0)]);
        assert_eq!((o.send_to.clone(), o.pressed), (vec![7], true));
    }
    let out = r.frame(true, false, false, vec![hit(9, 1.0)]);
    assert_eq!(releases(&out.events), vec![(7, ReleaseReason::Released)]);
    assert_eq!(
        (out.send_to, out.pressed),
        (vec![7], false),
        "one unpressed frame to the target"
    );
    let out = r.frame(true, false, false, vec![hit(9, 1.0)]);
    assert!(
        out.send_to.is_empty() && out.visible,
        "then back to quiet hovering"
    );
}

#[test]
fn the_lock_uses_the_ray_from_before_the_press() {
    let mut r = Rig::new();
    // aimed at 7 for 200 ms, then the closing fingers swing the ray onto 8 for 30 ms
    r.frames(18, true, false, false, vec![hit(7, 1.5)]);
    r.frames(3, true, false, false, vec![hit(8, 1.5)]);
    let out = r.frame(true, true, false, vec![hit(8, 1.5)]);
    assert_eq!(locked(&out.events), vec![7]);
}

#[test]
fn near_reach_hides_the_ray_and_a_near_pinch_never_locks() {
    let mut r = Rig::new();
    r.frames(10, true, false, false, vec![hit(7, 1.5)]);
    let out = r.frame(true, false, true, vec![hit(7, 1.5)]);
    assert!(!out.visible && out.send_to.is_empty());
    assert!(out.events.contains(&Event::Visibility {
        visible: false,
        why: "near"
    }));
    let out = r.frame(true, true, true, vec![hit(7, 1.5)]);
    assert!(out.events.contains(&Event::PressIgnored {
        reason: IgnoreReason::NearReach
    }));
    // moving out of near reach while still pinched does not lock either
    let ev = r.frames(20, true, true, false, vec![hit(7, 1.5)]);
    assert!(locked(&ev).is_empty());
    for _ in 0..5 {
        assert!(
            r.frame(true, true, false, vec![hit(7, 1.5)])
                .send_to
                .is_empty()
        );
    }
    // release, then a fresh pinch far away locks
    r.frames(10, true, false, false, vec![hit(7, 1.5)]);
    assert_eq!(
        locked(&r.frames(1, true, true, false, vec![hit(7, 1.5)])),
        vec![7]
    );
}

#[test]
fn a_locked_drag_keeps_its_target_when_the_hand_comes_near_something() {
    let mut r = Rig::new();
    r.frames(10, true, false, false, vec![hit(7, 1.5)]);
    assert_eq!(
        locked(&r.frames(1, true, true, false, vec![hit(7, 1.5)])),
        vec![7]
    );
    r.frames(10, true, true, false, vec![hit(7, 1.5)]); // past the 60 ms prime
    let out = r.frame(true, true, true, vec![]);
    assert_eq!((out.send_to, out.pressed), (vec![7], true));
}

#[test]
fn tracking_loss_counts_as_release_with_one_unpressed_frame_at_the_last_ray() {
    let mut r = Rig::new();
    r.frames(10, true, false, false, vec![hit(7, 1.5)]);
    r.frames(1, true, true, false, vec![hit(7, 1.5)]);
    r.frames(20, true, true, false, vec![hit(7, 1.5)]);
    let out = r.frame(false, false, false, vec![]);
    assert_eq!(
        releases(&out.events),
        vec![(7, ReleaseReason::TrackingLost)]
    );
    assert_eq!(
        (out.send_to.clone(), out.pressed, out.visible),
        (vec![7], false, false)
    );
    assert_eq!(
        out.ray,
        Some(ray()),
        "the last ray, so the target can finish where it was"
    );
    let out = r.frame(false, false, false, vec![]);
    assert!(out.send_to.is_empty() && !out.visible);
    // back in view: the clutch (M8) reports a hand that appears pinched as AwaitRelease, i.e.
    // not held, so nothing locks until a fresh press
    let ev = r.frames(10, true, false, false, vec![hit(7, 1.5)]);
    assert!(locked(&ev).is_empty());
}

#[test]
fn a_suppression_ends_the_lock() {
    let mut r = Rig::new();
    r.frames(10, true, false, false, vec![hit(7, 1.5)]);
    r.frames(1, true, true, false, vec![hit(7, 1.5)]);
    r.t += DT;
    let out = r.c.step(FrameIn {
        at_ms: r.t,
        tracked: true,
        held: false,
        suppressed: true,
        near: false,
        armed: true,
        onset: None,
        ray: Some(ray()),
        ranked: vec![hit(7, 1.5)],
        base: None,
        gap: None,
    });
    assert_eq!(releases(&out.events), vec![(7, ReleaseReason::Suppressed)]);
}

#[test]
fn a_pinch_on_nothing_locks_nothing_until_released() {
    let mut r = Rig::new();
    r.frames(10, true, false, false, vec![]);
    let out = r.frame(true, true, false, vec![]);
    assert!(out.events.contains(&Event::PressIgnored {
        reason: IgnoreReason::NoTarget
    }));
    // sweeping onto a target while still pinched does not grab it
    let ev = r.frames(20, true, true, false, vec![hit(7, 1.5)]);
    assert!(locked(&ev).is_empty());
}

#[test]
fn untracked_hides_and_identical_input_gives_identical_output() {
    let run = || {
        let mut r = Rig::new();
        let mut all = Vec::new();
        for i in 0..200 {
            let tracked = i % 50 < 45;
            let held = (i / 20) % 2 == 1;
            let near = i % 70 > 60;
            let o = r.frame(tracked, held, near, vec![hit(7 + (i as u64 / 30) % 2, 1.5)]);
            all.push(format!("{o:?}"));
        }
        all
    };
    assert_eq!(run(), run());
    let mut r = Rig::new();
    assert!(!r.frame(false, false, false, vec![hit(7, 1.0)]).visible);
}

#[test]
fn the_aim_from_before_the_press_is_kept_for_the_whole_drag() {
    // aimed straight ahead for 300 ms; the closing fingers swing the live ray 6° right in the
    // last 100 ms; the lock keeps the aimed direction, and later hand turns still move it
    let turned = |deg: f32| Ray {
        origin: ray().origin,
        dir: Quat::from_rotation_y(-deg.to_radians()) * Vec3::NEG_Z,
    };
    let mut c = RayController::new(Settings {
        freeze_on_onset: true, // the M10b/M10c behaviour, off since M13
        ..Settings::default()
    });
    let mut t = 0.0;
    let mut step = |c: &mut RayController, held: bool, r: Ray| {
        t += DT;
        c.step(FrameIn {
            at_ms: t,
            tracked: true,
            held,
            suppressed: false,
            near: false,
            armed: true,
            onset: None,
            ray: Some(r),
            ranked: vec![hit(7, 1.5)],
            base: None,
            gap: None,
        })
    };
    for _ in 0..27 {
        step(&mut c, false, turned(0.0));
    }
    for i in 0..9 {
        step(&mut c, false, turned(6.0 * (i + 1) as f32 / 9.0));
    }
    let out = step(&mut c, true, turned(6.0));
    let corr = out.events.iter().find_map(|e| match e {
        Event::Locked { correction_deg, .. } => Some(*correction_deg),
        _ => None,
    });
    assert!((corr.unwrap() - 6.0).abs() < 0.2, "correction {corr:?}");
    assert!(
        out.ray.unwrap().angle_to(&turned(0.0)).to_degrees() < 0.1,
        "locks at the aimed ray"
    );
    // the hand then turns 10° more: the published ray turns 10° from the aimed one
    let out = step(&mut c, true, turned(16.0));
    let a = out.ray.unwrap().angle_to(&turned(10.0)).to_degrees();
    assert!(a < 0.1, "drag follows the hand from the aimed ray ({a}°)");
}

#[test]
fn a_large_swing_is_a_deliberate_move_not_corrected_and_lookback_is_per_mode() {
    use hand_ray::lookback_ms_for;
    assert_eq!(lookback_ms_for(RayMode::ShoulderPinch), 200.0);
    assert_eq!(lookback_ms_for(RayMode::Palm), 200.0);
    let mut c = RayController::new(Settings::default());
    let mut t = 0.0;
    let turned = |deg: f32| Ray {
        origin: ray().origin,
        dir: Quat::from_rotation_y(-deg.to_radians()) * Vec3::NEG_Z,
    };
    for i in 0..30 {
        t += DT;
        let d = if i < 20 { 0.0 } else { 40.0 };
        c.step(FrameIn {
            at_ms: t,
            tracked: true,
            held: false,
            suppressed: false,
            near: false,
            armed: true,
            onset: None,
            ray: Some(turned(d)),
            ranked: vec![hit(7, 1.5)],
            base: None,
            gap: None,
        });
    }
    t += DT;
    let out = c.step(FrameIn {
        at_ms: t,
        tracked: true,
        held: true,
        suppressed: false,
        near: false,
        armed: true,
        onset: None,
        ray: Some(turned(40.0)),
        ranked: vec![hit(7, 1.5)],
        base: None,
        gap: None,
    });
    assert!(
        out.ray.unwrap().angle_to(&turned(40.0)).to_degrees() < 0.1,
        "40° is not corrected"
    );
}

#[test]
fn a_disarmed_hand_draws_nothing_sends_nothing_and_cannot_lock() {
    let mut c = RayController::new(Settings::default());
    let mut t = 0.0;
    let mut step = |c: &mut RayController, held: bool, armed: bool| {
        t += DT;
        c.step(FrameIn {
            at_ms: t,
            tracked: true,
            held,
            suppressed: false,
            near: false,
            armed,
            onset: None,
            ray: Some(ray()),
            ranked: vec![hit(7, 1.5)],
            base: None,
            gap: None,
        })
    };
    for _ in 0..30 {
        let o = step(&mut c, false, false);
        assert!(!o.visible && o.send_to.is_empty());
    }
    let o = step(&mut c, true, false);
    assert!(o.events.contains(&Event::PressIgnored {
        reason: IgnoreReason::NotArmed
    }));
    assert!(o.send_to.is_empty() && !o.visible);
    // arming while still pinched does not grab: release first
    for _ in 0..30 {
        assert!(step(&mut c, true, true).send_to.is_empty());
    }
    for _ in 0..30 {
        step(&mut c, false, true);
    }
    let o = step(&mut c, true, true);
    assert_eq!(o.locked, Some(7));
    for _ in 0..10 {
        step(&mut c, true, true); // past the 60 ms prime
    }
    // a lock in progress is not dropped when the gate disarms (only release/fist/loss end it)
    let o = step(&mut c, true, false);
    assert_eq!((o.locked, o.pressed), (Some(7), true));
}

#[test]
fn the_intent_gate_arms_after_a_dwell_in_front_and_disarms_near_the_head_or_on_a_fist() {
    use hand_ray::{GateSettings, GateWhy, HeadPose, IntentGate};
    let head = HeadPose {
        position: Vec3::new(0.0, 1.6, 0.0),
        orientation: Quat::IDENTITY,
    };
    let mut g = IntentGate::new(GateSettings::default());
    let aim = Vec3::new(0.15, 1.35, -0.45); // in front, chest-high, 0.5 m from the head
    let mut t = 0.0;
    let mut go = |g: &mut IntentGate, p: Option<(Vec3, Option<f32>)>, ms: f64| {
        let mut why = GateWhy::Untracked;
        let end = t + ms;
        while t < end {
            t += DT;
            why = g.step(t, p, &head);
        }
        why
    };
    assert_eq!(
        go(&mut g, Some((aim, Some(0.12))), 100.0),
        GateWhy::Settling
    );
    assert_eq!(go(&mut g, Some((aim, Some(0.12))), 100.0), GateWhy::Armed);
    // scratching the head: the hand right beside the head
    assert_eq!(
        go(
            &mut g,
            Some((Vec3::new(0.12, 1.7, -0.05), Some(0.12))),
            20.0
        ),
        GateWhy::NearHead
    );
    assert!(!g.armed());
    // back in front, then a fist
    go(&mut g, Some((aim, Some(0.12))), 200.0);
    assert!(g.armed());
    assert_eq!(go(&mut g, Some((aim, Some(0.05))), 20.0), GateWhy::Fist);
    // a dropped hand (by the hip) and a hand behind the face plane
    assert_eq!(
        go(&mut g, Some((Vec3::new(0.2, 0.7, -0.3), Some(0.12))), 20.0),
        GateWhy::Dropped
    );
    assert_eq!(
        go(&mut g, Some((Vec3::new(0.4, 1.4, 0.0), Some(0.12))), 20.0),
        GateWhy::Behind
    );
    assert_eq!(go(&mut g, None, 20.0), GateWhy::Untracked);
}

#[test]
fn pinch_onset_traces_a_closure_back_to_where_it_began_and_cancels_a_near_miss() {
    use hand_ray::PinchOnset;
    let mut o = PinchOnset::default();
    let mut t = 0.0;
    let mut feed = |o: &mut PinchOnset, gap: f32, held: bool| {
        t += DT;
        (t, o.step(t, Some(gap), held))
    };
    // open and still for 300 ms
    let mut t_start = 0.0;
    for _ in 0..27 {
        let (now, s) = feed(&mut o, 0.070, false);
        assert_eq!(s, None);
        t_start = now;
    }
    // the closure begins after the last open frame (t_start), 70 -> 10 mm over 300 ms
    let mut seen = None;
    for i in 1..=27 {
        let g = 0.070 - 0.060 * i as f32 / 27.0;
        let (now, s) = feed(&mut o, g, false);
        if let Some(s) = s {
            seen.get_or_insert((now, s));
        }
    }
    let (detected, start) = seen.expect("onset detected before the latch");
    assert!(
        detected > t_start + 50.0,
        "detected when the gap is under the approach"
    );
    assert!(
        (start - t_start).abs() <= DT + 1e-6,
        "start {start} vs {t_start}"
    );
    // latched, then settles: the closure ends
    let mut ended = false;
    for _ in 0..40 {
        if feed(&mut o, 0.010, true).1.is_none() {
            ended = true;
            break;
        }
    }
    assert!(ended, "settled after the latch");
    // a near-miss: closes to 35 mm, reopens without a pinch -> cancelled
    let mut o = PinchOnset::default();
    for _ in 0..20 {
        feed(&mut o, 0.070, false);
    }
    let mut any = false;
    for i in 1..=20 {
        any |= feed(&mut o, 0.070 - 0.035 * i as f32 / 20.0, false)
            .1
            .is_some();
    }
    assert!(any);
    let mut cancelled = false;
    for i in 1..=20 {
        cancelled |= feed(&mut o, 0.035 + 0.030 * i as f32 / 20.0, false)
            .1
            .is_none();
    }
    assert!(cancelled, "reopening cancels it");
}

#[test]
fn the_aim_is_frozen_at_the_onset_and_the_lock_is_exactly_that_ray() {
    // aimed straight ahead; the closure starts at frame 30 and swings the ray 8° by the
    // latch at frame 50; the lock (and the drag while settling) is exactly the pre-onset ray
    let turned = |deg: f32| Ray {
        origin: ray().origin + Vec3::X * deg * 0.001,
        dir: Quat::from_rotation_y(-deg.to_radians()) * Vec3::NEG_Z,
    };
    let mut c = RayController::new(Settings {
        freeze_on_onset: true, // the M10b/M10c behaviour, off since M13
        ..Settings::default()
    });
    let mut t = 0.0;
    let mut onset_start = None;
    let mut last = hand_ray::Out::default();
    for i in 0..80 {
        t += DT;
        let closing = i >= 30;
        if i == 30 {
            onset_start = Some(t);
        }
        let swing = if closing {
            (8.0 * (i - 30) as f32 / 20.0).min(8.0)
        } else {
            0.0
        };
        let held = i >= 50;
        last = c.step(FrameIn {
            at_ms: t,
            tracked: true,
            held,
            suppressed: false,
            near: false,
            armed: true,
            // the detector reports the start while closing / settling (until frame 65)
            onset: if (32..65).contains(&i) {
                onset_start
            } else {
                None
            },
            ray: Some(turned(swing)),
            ranked: vec![hit(7, 1.5)],
            base: None,
            gap: None,
        });
        if (32..65).contains(&i) {
            let r = last.ray.unwrap();
            assert!(
                r.angle_to(&turned(0.0)).to_degrees() < 1e-3,
                "frame {i}: frozen"
            );
            assert!(
                (r.origin - turned(0.0).origin).length() < 1e-5,
                "frame {i}: origin frozen"
            );
        }
        if i == 50 {
            let from = last.events.iter().find_map(|e| match e {
                Event::Locked {
                    from_onset,
                    correction_deg,
                    ..
                } => Some((*from_onset, *correction_deg)),
                _ => None,
            });
            assert_eq!(from.map(|f| f.0), Some(true));
            assert!((from.unwrap().1 - 8.0).abs() < 0.1);
        }
    }
    // settled: the hand turning further moves the ray from the frozen aim by the same amount
    t += DT;
    let out = c.step(FrameIn {
        at_ms: t,
        tracked: true,
        held: true,
        suppressed: false,
        near: false,
        armed: true,
        onset: None,
        ray: Some(turned(18.0)),
        ranked: vec![hit(7, 1.5)],
        base: None,
        gap: None,
    });
    let a = out.ray.unwrap().angle_to(&turned(10.0)).to_degrees();
    assert!(
        a < 0.05,
        "after settling the drag follows the hand from the frozen aim ({a}°)"
    );
    let _ = last;
}

#[test]
fn an_armed_ray_is_drawn_into_open_space_and_a_catch_all_target_is_hovered_not_hit() {
    let mut r = Rig::new();
    // nothing under the ray: still drawn, no marker, nothing sent
    let out = r.frame(true, false, false, vec![]);
    assert!(out.visible && out.hit_point.is_none() && out.send_to.is_empty());
    // only the bead's 6 m catch-all sphere under the ray: no hit point at the ray origin
    // (it used to draw the ray zero-length), and the bead hears the hover so it can show it
    let bead = Hit {
        target: 24,
        min_distance: -5.4,
        deepest: 0.001,
    };
    let out = r.frame(true, false, false, vec![bead]);
    assert!(out.visible && out.hit_point.is_none());
    assert_eq!((out.send_to.clone(), out.pressed), (vec![24], false));
    // a compact panel in front of it: the marker is on the panel, and the panel hears nothing
    let out = r.frame(true, false, false, vec![hit(7, 1.5), bead]);
    assert!((out.hit_point.unwrap() - ray().at(1.5)).length() < 1e-5);
    assert_eq!(out.send_to, vec![24]);
    // pinching on the bead alone locks it (target 24) with no hit point
    r.frames(20, true, false, false, vec![bead]);
    let out = r.frame(true, true, false, vec![bead]);
    assert_eq!(out.locked, Some(24));
    assert!(out.hit_point.is_none());
}

/// M11: one pinch on a compact panel at 1.5 m. `path(ms since press) -> (base offset, ray
/// pitch-up degrees)`; returns every frame's output.
fn pinch_on_panel(hold_ms: f64, path: impl Fn(f64) -> (Vec3, f32)) -> Vec<hand_ray::Out> {
    let mut c = RayController::new(Settings::default());
    let base0 = Vec3::new(0.2, -0.2, -0.3);
    let mut outs = Vec::new();
    let frame = |c: &mut RayController, t: f64, held: bool, since: Option<f64>| {
        let (db, pitch) = since.map_or((Vec3::ZERO, 0.0), &path);
        let r = Ray {
            origin: ray().origin,
            dir: Quat::from_rotation_x(pitch.to_radians()) * Vec3::NEG_Z,
        };
        c.step(FrameIn {
            at_ms: t,
            tracked: true,
            held,
            suppressed: false,
            near: false,
            armed: true,
            onset: None,
            ray: Some(r),
            ranked: vec![hit(7, 1.5)],
            base: Some(base0 + db),
            gap: None,
        })
    };
    let mut t = 0.0;
    for _ in 0..20 {
        t += DT;
        frame(&mut c, t, false, None);
    }
    let start = t;
    while t - start < hold_ms {
        t += DT;
        outs.push(frame(&mut c, t, true, Some(t - start)));
    }
    for _ in 0..10 {
        t += DT;
        outs.push(frame(&mut c, t, false, None));
    }
    outs
}
fn taps(o: &[hand_ray::Out]) -> Vec<hand_ray::Tap> {
    o.iter()
        .flat_map(|o| o.events.iter())
        .filter_map(|e| {
            if let Event::Tapped { tap, .. } = e {
                Some(*tap)
            } else {
                None
            }
        })
        .collect()
}
fn gestures(o: &[hand_ray::Out]) -> Vec<hand_ray::Gesture> {
    o.iter()
        .flat_map(|o| o.events.iter())
        .filter_map(|e| {
            if let Event::Gesture { gesture, .. } = e {
                Some(*gesture)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn a_quick_still_pinch_is_a_click_sent_after_the_release() {
    let o = pinch_on_panel(150.0, |_| (Vec3::ZERO, 0.0));
    assert_eq!(taps(&o), vec![hand_ray::Tap::Click]);
    assert!(gestures(&o).is_empty());
    // select only after the release, held ~80 ms, then released; grab only while pinched
    let first_select = o.iter().position(|x| x.select).unwrap();
    let release = o.iter().position(|x| x.locked.is_none()).unwrap();
    assert!(first_select >= release, "the click is sent at the release");
    assert!(o.iter().filter(|x| x.select).count() >= 4);
    // the panel may hold the capture through the pulse (molecules only counts a captured press)
    assert!(o.iter().filter(|x| x.select).all(|x| x.capture == Some(7)));
    assert!(!o.last().unwrap().select && o.iter().all(|x| x.scroll == [0.0, 0.0] && !x.context));
}

#[test]
fn pinch_and_move_scrolls_in_natural_direction_without_a_button() {
    // the hand base rises 8 cm over 300 ms from 120 ms (0.27 m/s) while the ray pitches up 6°
    let o = pinch_on_panel(700.0, |t| {
        let u = ((t - 120.0) / 300.0).clamp(0.0, 1.0) as f32;
        (Vec3::Y * 0.08 * u, 6.0 * u)
    });
    assert_eq!(gestures(&o), vec![hand_ray::Gesture::Scroll]);
    assert!(taps(&o).is_empty(), "a scroll is not a click");
    assert!(
        o.iter().all(|x| !x.select && !x.context),
        "no button while scrolling"
    );
    let ny: f32 = o.iter().map(|x| x.scroll[1]).sum();
    let nx: f32 = o.iter().map(|x| x.scroll[0]).sum();
    // 6° at 1.5 m ≈ 15.7 cm of ray travel ≈ 7 notches (2 cm each); up = positive (natural)
    assert!((6.0..=8.0).contains(&ny), "notches {ny}");
    assert_eq!(nx, 0.0);
    assert!(
        o.iter().all(|x| x.scroll.iter().all(|v| v.fract() == 0.0)),
        "whole notches"
    );
}

#[test]
fn hold_still_then_move_is_a_drag_with_the_button_held_and_a_long_still_pinch_right_clicks() {
    let o = pinch_on_panel(900.0, |t| {
        let u = ((t - 450.0) / 200.0).clamp(0.0, 1.0) as f32;
        (Vec3::X * 0.06 * u, 0.0)
    });
    assert_eq!(gestures(&o), vec![hand_ray::Gesture::Drag]);
    let held = o.iter().filter(|x| x.locked.is_some() && x.select).count();
    assert!(held > 10, "left held through the drag ({held} frames)");
    assert!(taps(&o).is_empty());
    assert!(o.iter().all(|x| x.scroll == [0.0, 0.0]));
    // still for 900 ms, released: a right-click
    let o = pinch_on_panel(900.0, |_| (Vec3::ZERO, 0.0));
    assert_eq!(taps(&o), vec![hand_ray::Tap::RightClick]);
    assert!(o.iter().any(|x| x.context) && o.iter().all(|x| !x.select));
    // slow drift (3 cm over 2 s, 0.015 m/s) during a long hold: still a right-click
    let o = pinch_on_panel(2000.0, |t| (Vec3::X * 0.03 * (t / 2000.0) as f32, 0.0));
    assert!(gestures(&o).is_empty());
    assert_eq!(taps(&o), vec![hand_ray::Tap::RightClick]);
}

// ---- M12: momentum after a scroll -------------------------------------------------------

#[test]
fn a_fling_decays_exponentially_and_travels_v0_tau_at_any_frame_rate() {
    use glam::Vec2;
    use hand_ray::{Fling, FlingSettings};
    let s = FlingSettings::default();
    let travel = |hz: f64| {
        let mut f = Fling::start(0.0, Vec2::new(0.0, 1.0), &s).unwrap();
        let mut t = 0.0;
        let mut d = Vec2::ZERO;
        while let Some(step) = f.step(t, &s) {
            d += step;
            t += 1000.0 / hz;
        }
        (d.y, t)
    };
    let (d90, t90) = travel(90.0);
    let (d30, _) = travel(30.0);
    // v0·τ = 1 m/s × 0.325 s, minus the tail below the stop speed (0.03 m/s × 0.325 s)
    assert!((d90 - (0.325 - 0.03 * 0.325)).abs() < 0.01, "travel {d90}");
    assert!((d90 - d30).abs() < 0.01, "90 vs 30 Hz: {d90} vs {d30}");
    assert!(
        (1000.0..1200.0).contains(&t90),
        "stops when it slows below 3 cm/s ({t90} ms)"
    );
    // too slow: no fling; too fast: capped
    assert!(Fling::start(0.0, Vec2::new(0.0, 0.2), &s).is_none());
    let f = Fling::start(0.0, Vec2::new(0.0, 9.0), &s).unwrap();
    assert!((f.v0.length() - s.max_speed_mps).abs() < 1e-4);
}

#[test]
fn the_release_velocity_stops_where_the_pinch_began_to_open() {
    use glam::Vec2;
    use hand_ray::{FlingSettings, ReleaseTracker};
    let s = FlingSettings::default();
    let mut tr = ReleaseTracker::default();
    let mut t = 0.0;
    // the hand still for 300 ms, pinched (gap 10 mm)
    for _ in 0..27 {
        t += DT;
        tr.push(t, Vec2::ZERO, Some(0.010));
    }
    // the pinch opens over 70 ms while the hand jerks up 3 cm (an opening flick)
    for i in 1..=6 {
        t += DT;
        tr.push(
            t,
            Vec2::new(0.0, 0.005 * i as f32),
            Some(0.010 + 0.004 * i as f32),
        );
    }
    let v = tr.release_velocity(&s).unwrap();
    assert!(
        v.velocity.length() < 0.05,
        "the opening flick is excluded ({:?})",
        v.velocity
    );
    assert!((v.opening_ms - 6.0 * DT).abs() < 1.0);
    // the same jerk with no gap information (a naive tracker) looks like a fling
    let mut naive = ReleaseTracker::default();
    let mut t = 0.0;
    for _ in 0..27 {
        t += DT;
        naive.push(t, Vec2::ZERO, None);
    }
    for i in 1..=6 {
        t += DT;
        naive.push(t, Vec2::new(0.0, 0.005 * i as f32), None);
    }
    assert!(naive.release_velocity(&s).unwrap().velocity.length() > s.min_speed_mps);
}

/// A scroll on a compact panel at 1.5 m; the ray pitches up at `deg_per_s` from 120 ms, and is
/// released at `release_ms` (moving, or after `stop_ms` stopped). Then `after` frames with the
/// given (held, armed, ranked) are fed. Returns all outputs.
fn scroll_then(
    deg_per_s: f32,
    stop_ms: f64,
    release_ms: f64,
    after: &[(bool, bool, bool)],
) -> Vec<hand_ray::Out> {
    let mut c = RayController::new(Settings::default());
    let base0 = Vec3::new(0.2, -0.2, -0.3);
    let mut outs = Vec::new();
    let mut t = 0.0;
    let pose = |since: f64| {
        let m = (since - 120.0).clamp(0.0, stop_ms - 120.0) / 1000.0;
        let pitch = deg_per_s * m as f32;
        // the hand base moves with the ray (0.5 m from the shoulder)
        (Vec3::Y * 0.5 * pitch.to_radians(), pitch)
    };
    let step =
        |c: &mut RayController, t: f64, held: bool, armed: bool, on: bool, since: f64, gap: f32| {
            let (db, pitch) = pose(since);
            c.step(FrameIn {
                at_ms: t,
                tracked: true,
                held,
                suppressed: false,
                near: false,
                armed,
                onset: None,
                ray: Some(Ray {
                    origin: ray().origin,
                    dir: Quat::from_rotation_x(pitch.to_radians()) * Vec3::NEG_Z,
                }),
                ranked: if on { vec![hit(7, 1.5)] } else { vec![] },
                base: Some(base0 + db),
                gap: Some(gap),
            })
        };
    for _ in 0..20 {
        t += DT;
        step(&mut c, t, false, true, true, 0.0, 0.06);
    }
    let start = t;
    while t - start < release_ms {
        t += DT;
        outs.push(step(&mut c, t, true, true, true, t - start, 0.01));
    }
    let rel = t - start;
    for &(held, armed, on) in after {
        t += DT;
        outs.push(step(&mut c, t, held, armed, on, rel, 0.06));
    }
    outs
}
fn fling_events(o: &[hand_ray::Out]) -> Vec<Event> {
    o.iter()
        .flat_map(|x| x.events.iter())
        .filter(|e| {
            matches!(
                e,
                Event::FlingStart { .. } | Event::FlingStop { .. } | Event::FlingSkipped { .. }
            )
        })
        .copied()
        .collect()
}

#[test]
fn a_scroll_released_while_moving_flings_on_and_decays() {
    // 40°/s at 1.5 m ≈ 1 m/s of panel travel, released while still moving
    let o = scroll_then(40.0, 1e9, 500.0, &[(false, true, true); 150]);
    let ev = fling_events(&o);
    let Some(Event::FlingStart { velocity, .. }) = ev.first() else {
        panic!("no fling: {ev:?}")
    };
    assert!(
        velocity[1] > 0.6 && velocity[0].abs() < 0.05,
        "upward fling {velocity:?}"
    );
    assert!(matches!(
        ev.last(),
        Some(Event::FlingStop {
            end: hand_ray::FlingEnd::Decayed,
            ..
        })
    ));
    // notches keep coming after the release, all upward (natural), then stop
    let release = o.iter().position(|x| x.locked.is_none()).unwrap();
    let after: f32 = o[release..].iter().map(|x| x.scroll[1]).sum();
    assert!(after >= 8.0, "momentum notches {after}");
    assert!(
        o[release..]
            .iter()
            .all(|x| x.scroll[1] >= 0.0 && !x.select && !x.context)
    );
    assert!(o.last().unwrap().scroll == [0.0, 0.0]);
}

#[test]
fn a_scroll_stopped_before_the_release_does_not_fling() {
    let o = scroll_then(40.0, 400.0, 700.0, &[(false, true, true); 40]);
    let ev = fling_events(&o);
    assert!(
        matches!(ev.as_slice(), [Event::FlingSkipped { .. }]),
        "{ev:?}"
    );
    let release = o.iter().position(|x| x.locked.is_none()).unwrap();
    assert!(o[release..].iter().all(|x| x.scroll == [0.0, 0.0]));
}

#[test]
fn a_fling_belongs_to_its_panel_only_a_new_pinch_or_the_panel_going_away_ends_it() {
    use hand_ray::FlingEnd;
    // a new pinch catches it at once; the panel vanishing ends it
    for (frame, end) in [
        ((true, true, true), FlingEnd::Caught),
        ((false, true, false), FlingEnd::TargetGone),
    ] {
        let mut after = vec![(false, true, true); 5];
        after.extend([frame; 3]);
        after.extend([(false, true, true); 10]);
        let o = scroll_then(40.0, 1e9, 500.0, &after);
        let ev = fling_events(&o);
        assert!(matches!(ev.first(), Some(Event::FlingStart { .. })));
        let stop = ev.iter().find_map(|e| match e {
            Event::FlingStop { end, ms, .. } => Some((*end, *ms)),
            _ => None,
        });
        assert_eq!(stop.map(|s| s.0), Some(end));
        assert!(stop.unwrap().1 < 100.0, "stopped at once");
        let release = o.iter().position(|x| x.locked.is_none()).unwrap();
        assert!(
            o[release + 6..].iter().all(|x| x.scroll == [0.0, 0.0]),
            "{end:?}"
        );
    }
    // the gate disarming (the hand dropping after the flick) does NOT end it: it decays
    let mut after = vec![(false, true, true); 3];
    after.extend([(false, false, true); 150]);
    let o = scroll_then(40.0, 1e9, 500.0, &after);
    let ev = fling_events(&o);
    assert!(
        matches!(
            ev.last(),
            Some(Event::FlingStop {
                end: FlingEnd::Decayed,
                ..
            })
        ),
        "{ev:?}"
    );
    let release = o.iter().position(|x| x.locked.is_none()).unwrap();
    let after_disarm: f32 = o[release + 4..].iter().map(|x| x.scroll[1]).sum();
    assert!(
        after_disarm >= 5.0,
        "kept scrolling while disarmed ({after_disarm})"
    );
}

// ---- M13: stable anchor, no snap, panel-owned scroll ------------------------------------

/// A pinch whose ray pitches up at `deg_per_s` from 120 ms (base moving with it), on a target
/// hit `min_distance` deep; `on_panel(ms)` says whether the target is still under the live ray.
fn drift(min_distance: f32, on_panel: impl Fn(f64) -> bool) -> Vec<hand_ray::Out> {
    let mut c = RayController::new(Settings::default());
    let base0 = Vec3::new(0.2, -0.2, -0.3);
    let mut outs = Vec::new();
    let mut t = 0.0;
    let target = Hit {
        target: 7,
        min_distance,
        deepest: 1.5,
    };
    let at = |since: f64| {
        let pitch = 30.0 * ((since - 120.0).max(0.0) / 1000.0) as f32;
        (
            Vec3::Y * 0.5 * pitch.to_radians(),
            Ray {
                origin: ray().origin,
                dir: Quat::from_rotation_x(pitch.to_radians()) * Vec3::NEG_Z,
            },
        )
    };
    for i in 0..80 {
        t += DT;
        let since = (i as f64 - 20.0) * DT;
        let held = (20..70).contains(&i);
        let (db, r) = at(since.max(0.0));
        outs.push(c.step(FrameIn {
            at_ms: t,
            tracked: true,
            held,
            suppressed: false,
            near: false,
            armed: true,
            onset: None,
            ray: Some(r),
            ranked: if on_panel(since) {
                vec![target]
            } else {
                vec![]
            },
            base: Some(base0 + db),
            gap: Some(if held { 0.01 } else { 0.06 }),
        }));
    }
    outs
}

#[test]
fn a_lock_publishes_the_live_ray_no_snap() {
    // without the M10c freeze, the published ray at the lock and during the hold is the live
    // one (here a still hand): nothing is pulled back to an older aim
    let o = drift(-0.003, |_| true);
    let lock = o.iter().position(|x| x.locked.is_some()).unwrap();
    assert!(o[lock].ray.unwrap().angle_to(&ray()) < 1e-5);
    assert!(
        o[lock]
            .events
            .iter()
            .any(|e| matches!(e, Event::Locked { .. }))
    );
}

#[test]
fn a_surface_scroll_pins_the_pointer_and_keeps_scrolling_past_the_panel_edge() {
    // the live ray leaves the panel 250 ms into the hold; the scroll carries on (its pointer
    // stays pinned where the scroll was decided, the drawn ray follows the hand)
    let o = drift(-0.003, |since| since < 250.0);
    assert!(gestures(&o).contains(&hand_ray::Gesture::Scroll));
    let held: Vec<&hand_ray::Out> = o.iter().filter(|x| x.locked.is_some()).collect();
    let pins: Vec<Ray> = held
        .iter()
        .filter(|x| x.gesture == Some(hand_ray::Gesture::Scroll))
        .filter_map(|x| x.ray)
        .collect();
    assert!(
        pins.windows(2).all(|w| w[0] == w[1]),
        "pointer pinned during the scroll"
    );
    let last = held.last().unwrap();
    assert!(
        last.draw.unwrap().angle_to(&last.ray.unwrap()) > 0.05,
        "drawn ray follows the hand"
    );
    // notches keep coming after the live ray left the panel (from ~250 ms after the latch)
    let late: f32 = o[20 + 25..70].iter().map(|x| x.scroll[1]).sum();
    assert!(late >= 3.0, "scrolled past the edge ({late})");
}

#[test]
fn the_same_motion_on_an_object_is_a_live_drag_not_a_pinned_scroll() {
    // a widget the ray enters 5 cm deep: no pin, no notches; the pointer follows the hand so a
    // Grabbable keeps moving with it
    let o = drift(-0.05, |_| true);
    assert!(o.iter().all(|x| x.scroll == [0.0, 0.0]));
    assert!(o.iter().all(|x| x.draw.is_none()));
    assert!(
        !fling_events(&o)
            .iter()
            .any(|e| matches!(e, Event::FlingStart { .. }))
    );
    let held: Vec<Ray> = o
        .iter()
        .filter(|x| x.locked.is_some())
        .filter_map(|x| x.ray)
        .collect();
    assert!(
        held.first().unwrap().angle_to(held.last().unwrap()) > 0.05,
        "pointer moved"
    );
}
