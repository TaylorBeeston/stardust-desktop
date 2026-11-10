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
fn hit(target: u64, deepest: f32) -> Hit {
    Hit {
        target,
        min_distance: -0.05,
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
            ray: tracked.then(ray),
            ranked,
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
        palm: Vec3::new(0.17, 1.38, -0.45),
        palm_normal: Vec3::new(0.0, 0.0, -2.0),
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
        pinch: shoulder(&head, true),
        ..hand
    };
    assert!(ray_for(RayMode::ShoulderPinch, &at_shoulder, &head).is_none());
    // the pointer orientation's −Z is the ray
    assert!((s.orientation() * Vec3::NEG_Z - s.dir).length() < 1e-5);
}

#[test]
fn smoothing_is_frame_rate_independent_and_snaps_after_reset() {
    let a = Ray {
        origin: Vec3::ZERO,
        dir: Vec3::NEG_Z,
    };
    let b = Ray {
        origin: Vec3::X,
        dir: Vec3::X,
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
    let (r90, r45) = (run(90.0), run(30.0));
    assert!(
        r90.angle_to(&r45) < 0.01,
        "100 ms at 90 vs 30 Hz differ by {}",
        r90.angle_to(&r45)
    );
    assert!((r90.origin - r45.origin).length() < 0.01);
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
fn hover_sends_to_every_hit_and_a_pinch_locks_the_target_under_the_ray() {
    let mut r = Rig::new();
    let out = r.frame(true, false, false, vec![hit(7, 1.5), hit(8, 2.0)]);
    assert!(out.visible && !out.pressed);
    assert_eq!(out.send_to, vec![7, 8]);
    r.frames(10, true, false, false, vec![hit(7, 1.5)]);
    let out = r.frame(true, true, false, vec![hit(7, 1.5)]);
    assert_eq!(locked(&out.events), vec![7]);
    assert!(out.pressed && out.send_to == vec![7] && out.locked == Some(7));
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
    assert_eq!(out.send_to, vec![9], "then back to hovering");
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
        ray: Some(ray()),
        ranked: vec![hit(7, 1.5)],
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
