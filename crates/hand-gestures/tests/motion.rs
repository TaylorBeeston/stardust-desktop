//! Motion primitives on SYNTHETIC trajectories (not human data, not accuracy evidence).
//! Clean strokes, slow drift that must not fire, partial and reverse circles, long jitter,
//! and every clutch rule: loss counts as release, poke and grab suppress, re-arm on release.

use hand_gestures::motion::{ClutchState, Experiments, SwipeClutch, angle_about, twist_about};
use hand_gestures::synthetic::{self, PoseParams, SkeletonJoint};
use hand_gestures::*;
use std::f32::consts::{FRAC_PI_2, PI};

const HZ: f64 = 90.0;
const DT: f64 = 1000.0 / HZ;

fn track(hand: u64) -> TrackKey {
    TrackKey {
        stream: StreamId(1),
        epoch: SourceEpoch(1),
        hand: HandId(hand),
    }
}
const RIGHT: u64 = 1;
const LEFT: u64 = 2;

/// Hamilton product a·b, xyzw.
fn qmul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}
fn axis_angle(axis: [f32; 3], a: f32) -> [f32; 4] {
    let s = (a / 2.0).sin();
    [axis[0] * s, axis[1] * s, axis[2] * s, (a / 2.0).cos()]
}

/// One synthetic hand: pose knobs, palm position, an extra twist (rad) about its own
/// fingertip axis, and optionally the three outer fingers curled (pointing).
#[derive(Clone, Copy)]
struct Hand {
    p: PoseParams,
    palm: [f32; 3],
    twist: f32,
    pointing: bool,
}
impl Hand {
    fn relaxed(palm: [f32; 3]) -> Self {
        Hand {
            p: PoseParams::RELAXED,
            palm,
            twist: 0.0,
            pointing: false,
        }
    }
    fn pinched(palm: [f32; 3]) -> Self {
        Hand {
            p: PoseParams::PINCH,
            palm,
            twist: 0.0,
            pointing: false,
        }
    }
    fn joints(&self, side: Side) -> Vec<SkeletonJoint> {
        let mut j = synthetic::skeleton(side, self.p, self.palm);
        let base = synthetic::palm_rotation(self.p.palm_up);
        let axis = base.rotate([0.0, 0.0, -1.0]);
        let q = axis_angle(axis, self.twist);
        let rq = Rotation::new(q).unwrap();
        for k in &mut j {
            if self.pointing
                && matches!(
                    k.id,
                    JointId::Metacarpal(f) | JointId::Proximal(f) | JointId::Intermediate(f)
                        | JointId::Distal(f) | JointId::Tip(f)
                        if matches!(f, Finger::Middle | Finger::Ring | Finger::Little)
                )
            {
                for i in 0..3 {
                    k.position[i] = self.palm[i] + (k.position[i] - self.palm[i]) * 0.5;
                }
            }
            let rel = [
                k.position[0] - self.palm[0],
                k.position[1] - self.palm[1],
                k.position[2] - self.palm[2],
            ];
            let r = rq.rotate(rel);
            k.position = [
                self.palm[0] + r[0],
                self.palm[1] + r[1],
                self.palm[2] + r[2],
            ];
            k.orientation_xyzw = qmul(q, k.orientation_xyzw);
        }
        j
    }
}

struct Rig {
    engine: Engine,
    motion: MotionEngine,
    obs: u64,
    t: f64,
    space: SpaceEpoch,
    events: Vec<MotionEvent>,
}
impl Rig {
    fn new() -> Self {
        Self::with(Experiments::default())
    }
    fn with(x: Experiments) -> Self {
        let p = Profile::starter();
        Rig {
            engine: Engine::new(p.clone()),
            motion: MotionEngine::new(&p).with_experiments(x),
            obs: 0,
            t: 1000.0,
            space: SpaceEpoch(1),
            events: Vec::new(),
        }
    }
    fn input(&mut self, i: EngineInput) {
        let f = self.engine.push(i.clone()).unwrap();
        let e = self.motion.push(&i, &f);
        self.events.extend(e);
    }
    /// Observe one hand at the current time (does not advance time).
    fn see(&mut self, hand: u64, h: Hand) {
        self.obs += 1;
        let side = if hand == LEFT {
            Side::Left
        } else {
            Side::Right
        };
        let s = synthetic::sample_from(
            track(hand),
            side,
            self.obs,
            self.t,
            self.space,
            &h.joints(side),
        );
        self.input(EngineInput::Observed(s));
    }
    fn step(&mut self, hands: &[(u64, Hand)]) {
        for (k, h) in hands {
            self.see(*k, *h);
        }
        self.t += DT;
    }
    /// Hold a hand still for `ms`.
    fn hold(&mut self, hand: u64, h: Hand, ms: f64) {
        for _ in 0..(ms / DT) as usize {
            self.step(&[(hand, h)]);
        }
    }
    /// Move a hand along `f(t in 0..=1)` over `ms`.
    fn path(&mut self, hand: u64, ms: f64, f: impl Fn(f32) -> Hand) {
        let n = (ms / DT).round().max(1.0) as usize;
        for i in 0..=n {
            self.step(&[(hand, f(i as f32 / n as f32))]);
        }
    }
    fn take(&mut self) -> Vec<MotionEvent> {
        std::mem::take(&mut self.events)
    }
}

const PALM: [f32; 3] = [0.0, 1.0, -0.4];
fn at(dx: f32, dy: f32, dz: f32) -> [f32; 3] {
    [PALM[0] + dx, PALM[1] + dy, PALM[2] + dz]
}

fn continuous(ev: &[MotionEvent], kind: MotionKind) -> Vec<&ContinuousMotion> {
    ev.iter()
        .filter_map(|e| match e {
            MotionEvent::Continuous(c) if c.kind == kind => Some(c),
            _ => None,
        })
        .collect()
}
fn discrete(ev: &[MotionEvent], kind: MotionKind) -> Vec<&DiscreteMotion> {
    ev.iter()
        .filter_map(|e| match e {
            MotionEvent::Discrete(d) if d.kind == kind => Some(d),
            _ => None,
        })
        .collect()
}
fn phases(c: &[&ContinuousMotion]) -> Vec<ContinuousPhase> {
    let mut v: Vec<ContinuousPhase> = Vec::new();
    for e in c {
        if v.last() != Some(&e.phase) {
            v.push(e.phase);
        }
    }
    v
}
fn total_angle(c: &ContinuousMotion) -> f32 {
    match c.value {
        MotionValue::Angle { total, .. } => total,
        _ => panic!("not an angle"),
    }
}
fn total_translation(c: &ContinuousMotion) -> [f32; 3] {
    match c.value {
        MotionValue::Translation { total, .. } => total,
        _ => panic!("not a translation"),
    }
}

/// Released, then pinched: the clutch is held.
fn clutch(r: &mut Rig, palm: [f32; 3]) {
    r.hold(RIGHT, Hand::relaxed(palm), 150.0);
    r.hold(RIGHT, Hand::pinched(palm), 100.0);
    assert!(matches!(
        r.motion.clutch(track(RIGHT)),
        Some(ClutchState::Held { .. })
    ));
}

// ------------------------------------------------------------------ pinch drag

#[test]
fn pinch_drag_begins_past_the_deadband_and_ends_on_release_with_the_total() {
    let mut r = Rig::new();
    clutch(&mut r, PALM);
    assert!(
        continuous(&r.take(), MotionKind::PinchDrag).is_empty(),
        "no drag while still"
    );
    r.path(RIGHT, 500.0, |t| Hand::pinched(at(0.10 * t, 0.0, 0.0)));
    r.hold(RIGHT, Hand::pinched(at(0.10, 0.0, 0.0)), 100.0);
    r.hold(RIGHT, Hand::relaxed(at(0.10, 0.0, 0.0)), 100.0);
    let ev = r.take();
    let d = continuous(&ev, MotionKind::PinchDrag);
    assert_eq!(
        phases(&d),
        vec![
            ContinuousPhase::Began,
            ContinuousPhase::Updated,
            ContinuousPhase::Ended(EndReason::Released)
        ]
    );
    let began = total_translation(d[0]);
    assert!(
        began[0] >= 0.010 && began[0] < 0.016,
        "began just past 1 cm: {began:?}"
    );
    let end = total_translation(d.last().unwrap());
    assert!(
        (end[0] - 0.10).abs() < 0.002 && end[1].abs() < 0.002,
        "{end:?}"
    );
    assert!(d.iter().all(|e| e.instance == d[0].instance));
    assert!(
        discrete(&ev, MotionKind::PinchFlick).is_empty(),
        "a still release is not a flick"
    );
}

// ------------------------------------------------------------------ pinch flick

#[test]
fn pinch_flick_fires_once_on_a_fast_release_and_never_on_a_slow_or_depth_one() {
    // fast: 1.5 m/s to the right, released while moving
    let mut r = Rig::new();
    clutch(&mut r, PALM);
    r.path(RIGHT, 100.0, |t| Hand::pinched(at(0.15 * t, 0.0, 0.0)));
    r.path(RIGHT, 30.0, |t| {
        Hand::relaxed(at(0.15 + 0.045 * t, 0.0, 0.0))
    });
    r.hold(RIGHT, Hand::relaxed(at(0.195, 0.0, 0.0)), 200.0);
    let f = discrete(&r.take(), MotionKind::PinchFlick)
        .into_iter()
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].direction, PlanarDirection::Right);
    assert!(f[0].velocity[0] > 1.0);

    // slow: 0.2 m/s drift then release
    let mut r = Rig::new();
    clutch(&mut r, PALM);
    r.path(RIGHT, 500.0, |t| Hand::pinched(at(0.10 * t, 0.0, 0.0)));
    r.path(RIGHT, 30.0, |t| {
        Hand::relaxed(at(0.10 + 0.006 * t, 0.0, 0.0))
    });
    assert!(discrete(&r.take(), MotionKind::PinchFlick).is_empty());

    // fast but toward the body (depth): not a planar page event
    let mut r = Rig::new();
    clutch(&mut r, PALM);
    r.path(RIGHT, 100.0, |t| Hand::pinched(at(0.0, 0.0, 0.15 * t)));
    r.path(RIGHT, 30.0, |t| {
        Hand::relaxed(at(0.0, 0.0, 0.15 + 0.045 * t))
    });
    assert!(discrete(&r.take(), MotionKind::PinchFlick).is_empty());
}

#[test]
fn pinch_flick_has_a_cooldown_and_reports_up_and_left() {
    let mut r = Rig::new();
    clutch(&mut r, PALM);
    r.path(RIGHT, 100.0, |t| Hand::pinched(at(-0.15 * t, 0.0, 0.0)));
    r.path(RIGHT, 30.0, |t| {
        Hand::relaxed(at(-0.15 - 0.045 * t, 0.0, 0.0))
    });
    // re-pinch at once and flick up within the 250 ms cooldown
    r.hold(RIGHT, Hand::pinched(at(-0.2, 0.0, 0.0)), 30.0);
    r.path(RIGHT, 60.0, |t| Hand::pinched(at(-0.2, 0.1 * t, 0.0)));
    r.path(RIGHT, 20.0, |t| {
        Hand::relaxed(at(-0.2, 0.1 + 0.03 * t, 0.0))
    });
    let f: Vec<PlanarDirection> = discrete(&r.take(), MotionKind::PinchFlick)
        .iter()
        .map(|d| d.direction)
        .collect();
    assert_eq!(
        f,
        vec![PlanarDirection::Left],
        "the second release is inside the cooldown"
    );
    r.hold(RIGHT, Hand::relaxed(at(-0.2, 0.13, 0.0)), 300.0);
    r.hold(RIGHT, Hand::pinched(at(-0.2, 0.13, 0.0)), 50.0);
    r.path(RIGHT, 100.0, |t| {
        Hand::pinched(at(-0.2, 0.13 + 0.15 * t, 0.0))
    });
    r.path(RIGHT, 30.0, |t| {
        Hand::relaxed(at(-0.2, 0.28 + 0.045 * t, 0.0))
    });
    let f: Vec<PlanarDirection> = discrete(&r.take(), MotionKind::PinchFlick)
        .iter()
        .map(|d| d.direction)
        .collect();
    assert_eq!(f, vec![PlanarDirection::Up]);
}

// ------------------------------------------------------------------ pinch roll

#[test]
fn pinch_roll_is_a_signed_unwrapped_dial_and_small_turns_never_begin() {
    let run = |to: f32| {
        let mut r = Rig::new();
        clutch(&mut r, PALM);
        r.path(RIGHT, 600.0, |t| Hand {
            twist: to * t,
            ..Hand::pinched(PALM)
        });
        r.hold(
            RIGHT,
            Hand {
                twist: to,
                ..Hand::relaxed(PALM)
            },
            50.0,
        );
        r.take()
    };
    let ev = run(FRAC_PI_2);
    let roll = continuous(&ev, MotionKind::PinchRoll);
    assert_eq!(phases(&roll)[0], ContinuousPhase::Began);
    assert!(
        (total_angle(roll[0]) - 15f32.to_radians()).abs() < 0.05,
        "began at ~15°"
    );
    let end = roll.last().unwrap();
    assert_eq!(end.phase, ContinuousPhase::Ended(EndReason::Released));
    assert!(
        (total_angle(end) - FRAC_PI_2).abs() < 0.02,
        "{}",
        total_angle(end)
    );

    let ev = run(-FRAC_PI_2);
    let end = continuous(&ev, MotionKind::PinchRoll)
        .last()
        .copied()
        .unwrap()
        .clone();
    assert!(
        (total_angle(&end) + FRAC_PI_2).abs() < 0.02,
        "reverse is negative"
    );

    // more than half a turn accumulates past ±π (unwrapped)
    let ev = run(1.5 * PI);
    let end = continuous(&ev, MotionKind::PinchRoll)
        .last()
        .copied()
        .unwrap()
        .clone();
    assert!(
        (total_angle(&end) - 1.5 * PI).abs() < 0.03,
        "{}",
        total_angle(&end)
    );

    let ev = run(10f32.to_radians());
    assert!(
        continuous(&ev, MotionKind::PinchRoll).is_empty(),
        "10° is under the 15° start"
    );
}

#[test]
fn twist_and_angle_helpers_follow_the_right_hand_rule() {
    let id = Rotation::new([0.0, 0.0, 0.0, 1.0]).unwrap();
    let q = Rotation::new(axis_angle([0.0, 1.0, 0.0], 0.5)).unwrap();
    assert!((twist_about(id, q, [0.0, 1.0, 0.0]) - 0.5).abs() < 1e-5);
    assert!((twist_about(id, q, [0.0, -1.0, 0.0]) + 0.5).abs() < 1e-5);
    // +X to −Z is +90° about +Y
    let (a, r, h) = angle_about(
        [0.0; 3],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 0.2, -0.05],
    )
    .unwrap();
    assert!((a - FRAC_PI_2).abs() < 1e-5 && (r - 0.05).abs() < 1e-6 && (h - 0.2).abs() < 1e-6);
}

// ------------------------------------------------------------------ jitter

/// Deterministic pseudo-noise in [−1, 1].
fn noise(i: usize, k: u32) -> f32 {
    let x = (i as u32)
        .wrapping_mul(2654435761)
        .wrapping_add(k.wrapping_mul(40503))
        ^ 0x9e3779b9;
    let x = x ^ (x >> 15);
    (x.wrapping_mul(2246822519) >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
}

#[test]
fn thirty_seconds_of_jitter_fires_nothing_pinched_or_not() {
    let mut r = Rig::with(Experiments {
        swipe: Some(SwipeClutch::None),
        anchored_circle: true,
    });
    let jit = |i: usize, base: Hand| Hand {
        palm: at(
            0.002 * noise(i, 1),
            0.002 * noise(i, 2),
            0.002 * noise(i, 3),
        ),
        twist: 3f32.to_radians() * noise(i, 4),
        ..base
    };
    // 15 s relaxed, then 15 s pinched (after a clean clutch)
    for i in 0..(15.0 * HZ) as usize {
        r.step(&[(RIGHT, jit(i, Hand::relaxed(PALM)))]);
    }
    for i in 0..(15.0 * HZ) as usize {
        r.step(&[(RIGHT, jit(i, Hand::pinched(PALM)))]);
    }
    r.hold(RIGHT, Hand::relaxed(PALM), 100.0);
    let ev = r.take();
    assert!(
        continuous(&ev, MotionKind::PinchDrag).is_empty(),
        "2 mm jitter < 10 mm deadband"
    );
    assert!(
        continuous(&ev, MotionKind::PinchRoll).is_empty(),
        "3° jitter < 15° start"
    );
    assert!(discrete(&ev, MotionKind::PinchFlick).is_empty());
    assert!(discrete(&ev, MotionKind::Swipe).is_empty());

    // the anchored circle: a pointing index jittering 2 mm at 5 cm from an upturned palm
    let mut r = Rig::with(Experiments {
        swipe: None,
        anchored_circle: true,
    });
    let anchor = Hand {
        p: PoseParams::PALM_UP_OPEN,
        ..Hand::relaxed(at(-0.15, 0.0, 0.0))
    };
    for i in 0..(30.0 * HZ) as usize {
        let t = at(-0.15 + 0.05, 0.06, 0.0);
        let actor = actor_with_tip_at(
            [
                t[0] + 0.002 * noise(i, 5),
                t[1] + 0.002 * noise(i, 6),
                t[2] + 0.002 * noise(i, 7),
            ],
            true,
        );
        r.step(&[(LEFT, anchor), (RIGHT, actor)]);
    }
    let ev = r.take();
    assert!(
        r.motion.relation(track(RIGHT)).is_some(),
        "the gate was on throughout"
    );
    assert!(
        continuous(&ev, MotionKind::AnchoredCircle).is_empty(),
        "jitter never begins a circle"
    );
}

// ------------------------------------------------------------------ clutch semantics

#[test]
fn a_hand_that_appears_already_pinched_must_release_before_it_drags() {
    let mut r = Rig::new();
    r.path(RIGHT, 400.0, |t| Hand::pinched(at(0.15 * t, 0.0, 0.0)));
    assert_eq!(
        r.motion.clutch(track(RIGHT)),
        Some(ClutchState::AwaitRelease)
    );
    assert!(
        r.take().is_empty(),
        "nothing from a hand that entered pinched"
    );
    r.hold(RIGHT, Hand::relaxed(at(0.15, 0.0, 0.0)), 100.0);
    r.hold(RIGHT, Hand::pinched(at(0.15, 0.0, 0.0)), 50.0);
    r.path(RIGHT, 300.0, |t| {
        Hand::pinched(at(0.15 - 0.05 * t, 0.0, 0.0))
    });
    assert_eq!(
        phases(&continuous(&r.take(), MotionKind::PinchDrag))[0],
        ContinuousPhase::Began
    );
}

#[test]
fn tracking_loss_counts_as_release_without_a_flick_and_needs_a_fresh_release() {
    for how in ["missing", "gap", "stale"] {
        let mut r = Rig::new();
        clutch(&mut r, PALM);
        r.path(RIGHT, 100.0, |t| Hand::pinched(at(0.15 * t, 0.0, 0.0))); // fast, mid-drag
        match how {
            "missing" => r.input(EngineInput::Missing {
                track: track(RIGHT),
                at: SampleTime((r.t * 1e6) as u64),
                reason: MissingReason::NotTracked,
            }),
            "stale" => {
                r.t += 250.0;
                r.input(EngineInput::Tick(SampleTime((r.t * 1e6) as u64)));
            }
            _ => r.t += 400.0, // the next observation arrives after a gap
        }
        // the hand comes back still pinched, somewhere else
        r.hold(RIGHT, Hand::pinched(at(0.3, 0.0, 0.0)), 200.0);
        let ev = r.take();
        let d = continuous(&ev, MotionKind::PinchDrag);
        assert_eq!(
            d.last().unwrap().phase,
            ContinuousPhase::Ended(EndReason::TrackingLost),
            "{how}"
        );
        assert!(
            discrete(&ev, MotionKind::PinchFlick).is_empty(),
            "{how}: no flick on loss"
        );
        assert_eq!(
            phases(&d)
                .iter()
                .filter(|p| **p == ContinuousPhase::Began)
                .count(),
            1,
            "{how}: no new drag until released"
        );
        assert_eq!(
            r.motion.clutch(track(RIGHT)),
            Some(ClutchState::AwaitRelease),
            "{how}"
        );
        assert!(
            r.motion.trajectory(track(RIGHT)).unwrap().span_ms() < 250.0,
            "{how}: history dropped"
        );
    }
}

#[test]
fn a_fist_closed_from_a_held_pinch_suppresses_even_with_the_index_out() {
    // M10b (Taylor's headset try): closing a held pinch into a fist keeps the thumb on the
    // index, so the pinch stays latched and the index tip stays ~75 mm out (the all-four grab
    // gate never fires). Middle, ring and little curling in is the fist.
    let mut r = Rig::new();
    clutch(&mut r, PALM);
    r.path(RIGHT, 300.0, |t| Hand::pinched(at(0.05 * t, 0.0, 0.0)));
    r.take();
    let loose_fist = Hand {
        pointing: true, // middle, ring, little pulled halfway to the palm (~37 mm)
        ..Hand::pinched(at(0.05, 0.0, 0.0))
    };
    r.hold(RIGHT, loose_fist, 100.0);
    let ev = r.take();
    assert_eq!(
        continuous(&ev, MotionKind::PinchDrag).last().unwrap().phase,
        ContinuousPhase::Cancelled(MotionCancel::Suppressed(Suppressor::Grab))
    );
    assert_eq!(
        r.motion.clutch(track(RIGHT)),
        Some(ClutchState::Suppressed(Suppressor::Grab))
    );
    // the same curled outer fingers with no pinch held are not a grab (pointing stays free)
    let mut r = Rig::new();
    r.hold(
        RIGHT,
        Hand {
            pointing: true,
            ..Hand::relaxed(PALM)
        },
        300.0,
    );
    assert_eq!(r.motion.clutch(track(RIGHT)), Some(ClutchState::Armed));
}

#[test]
fn grab_and_poke_suppress_until_the_pinch_is_released() {
    // grab: the fist cancels a live drag
    let mut r = Rig::new();
    clutch(&mut r, PALM);
    r.path(RIGHT, 300.0, |t| Hand::pinched(at(0.05 * t, 0.0, 0.0)));
    let fist = Hand {
        p: PoseParams {
            pinch_gap_m: 0.03,
            palm_up: -0.2,
            spread_m: 0.04,
        },
        ..Hand::relaxed(at(0.05, 0.0, 0.0))
    };
    r.hold(RIGHT, fist, 100.0);
    let ev = r.take();
    assert_eq!(
        continuous(&ev, MotionKind::PinchDrag).last().unwrap().phase,
        ContinuousPhase::Cancelled(MotionCancel::Suppressed(Suppressor::Grab))
    );
    assert_eq!(
        r.motion.clutch(track(RIGHT)),
        Some(ClutchState::Suppressed(Suppressor::Grab))
    );
    // opening to a pinch straight from the fist does not clutch; a release first does
    r.hold(RIGHT, Hand::pinched(at(0.05, 0.0, 0.0)), 100.0);
    r.path(RIGHT, 200.0, |t| {
        Hand::pinched(at(0.05 + 0.05 * t, 0.0, 0.0))
    });
    assert!(continuous(&r.take(), MotionKind::PinchDrag).is_empty());

    // poke: the application says the fingertip is pressing a surface
    let mut r = Rig::new();
    clutch(&mut r, PALM);
    r.path(RIGHT, 300.0, |t| Hand {
        twist: 0.6 * t,
        ..Hand::pinched(PALM)
    });
    r.take(); // the roll so far
    let now = SampleTime((r.t * 1e6) as u64);
    let ev = r.motion.set_poking(track(RIGHT), true, now);
    assert_eq!(
        continuous(&ev, MotionKind::PinchRoll).last().unwrap().phase,
        ContinuousPhase::Cancelled(MotionCancel::Suppressed(Suppressor::Poke))
    );
    r.path(RIGHT, 300.0, |t| Hand {
        twist: 0.6 - 0.6 * t,
        ..Hand::pinched(PALM)
    });
    let e = r.take();
    assert!(e.is_empty(), "nothing while poking: {e:?}");
    let _ = r
        .motion
        .set_poking(track(RIGHT), false, SampleTime((r.t * 1e6) as u64));
    r.hold(RIGHT, Hand::relaxed(PALM), 50.0);
    assert_eq!(r.motion.clutch(track(RIGHT)), Some(ClutchState::Armed));
}

#[test]
fn recenter_source_and_profile_changes_cancel_not_end() {
    let mut r = Rig::new();
    clutch(&mut r, PALM);
    r.path(RIGHT, 200.0, |t| Hand::pinched(at(0.05 * t, 0.0, 0.0)));
    r.input(EngineInput::Discontinuity {
        at: SampleTime((r.t * 1e6) as u64),
        kind: Discontinuity::Recenter {
            new_space: SpaceEpoch(2),
        },
    });
    let ev = r.take();
    assert_eq!(
        continuous(&ev, MotionKind::PinchDrag).last().unwrap().phase,
        ContinuousPhase::Cancelled(MotionCancel::SpaceChanged)
    );

    let mut r = Rig::new();
    clutch(&mut r, PALM);
    r.path(RIGHT, 200.0, |t| Hand::pinched(at(0.05 * t, 0.0, 0.0)));
    let mut d = Profile::starter().edit();
    d.set(&ParameterId::new(ids::FLICK_MIN_SPEED), 1.0).unwrap();
    let ev = r
        .motion
        .replace_profile(&d.validate().unwrap(), SampleTime((r.t * 1e6) as u64));
    assert_eq!(
        continuous(&ev, MotionKind::PinchDrag).last().unwrap().phase,
        ContinuousPhase::Cancelled(MotionCancel::ProfileChanged)
    );
    assert_eq!(
        r.motion.settings().flick_min_speed_mps,
        1.0,
        "new thresholds hot-reload"
    );
    assert_eq!(
        r.motion.clutch(track(RIGHT)),
        Some(ClutchState::AwaitRelease)
    );

    let mut r = Rig::new();
    clutch(&mut r, PALM);
    r.path(RIGHT, 200.0, |t| Hand::pinched(at(0.05 * t, 0.0, 0.0)));
    r.input(EngineInput::Discontinuity {
        at: SampleTime((r.t * 1e6) as u64),
        kind: Discontinuity::SourceReplaced {
            stream: StreamId(1),
        },
    });
    assert_eq!(
        continuous(&r.take(), MotionKind::PinchDrag)
            .last()
            .unwrap()
            .phase,
        ContinuousPhase::Cancelled(MotionCancel::SourceChanged)
    );
}

// ------------------------------------------------------------------ swipe (experiment)

#[test]
fn swipe_is_off_by_default() {
    let mut r = Rig::new();
    r.hold(RIGHT, Hand::relaxed(PALM), 300.0);
    r.path(RIGHT, 250.0, |t| Hand::relaxed(at(0.25 * t, 0.0, 0.0)));
    assert!(discrete(&r.take(), MotionKind::Swipe).is_empty());
}

#[test]
fn swipe_experiment_fires_on_a_clean_stroke_but_not_drift_or_the_return() {
    let x = Experiments {
        swipe: Some(SwipeClutch::None),
        anchored_circle: false,
    };
    let mut r = Rig::with(x);
    r.hold(RIGHT, Hand::relaxed(PALM), 300.0);
    r.path(RIGHT, 250.0, |t| Hand::relaxed(at(0.25 * t, 0.0, 0.0)));
    // the natural return, just as fast
    r.path(RIGHT, 250.0, |t| {
        Hand::relaxed(at(0.25 - 0.25 * t, 0.0, 0.0))
    });
    let s: Vec<PlanarDirection> = discrete(&r.take(), MotionKind::Swipe)
        .iter()
        .map(|d| d.direction)
        .collect();
    assert_eq!(
        s,
        vec![PlanarDirection::Right],
        "one swipe; the return stroke is not a swipe left"
    );

    let mut r = Rig::with(x);
    r.hold(RIGHT, Hand::relaxed(PALM), 300.0);
    r.path(RIGHT, 2000.0, |t| Hand::relaxed(at(0.30 * t, 0.0, 0.0)));
    assert!(
        discrete(&r.take(), MotionKind::Swipe).is_empty(),
        "0.15 m/s drift"
    );

    // a hand entering view already moving fast does not swipe on its first frames
    let mut r = Rig::with(x);
    r.path(RIGHT, 150.0, |t| Hand::relaxed(at(0.25 * t, 0.0, 0.0)));
    assert!(discrete(&r.take(), MotionKind::Swipe).is_empty());
}

#[test]
fn swipe_palm_leading_clutch_rejects_an_edge_first_stroke() {
    // palm faces down (normal −Y): moving right is edge-first, moving down is palm-leading
    let x = Experiments {
        swipe: Some(SwipeClutch::PalmLeading(0.5)),
        anchored_circle: false,
    };
    let down_palm = Hand {
        p: PoseParams {
            palm_up: -1.0,
            ..PoseParams::RELAXED
        },
        ..Hand::relaxed(PALM)
    };
    let mut r = Rig::with(x);
    r.hold(RIGHT, down_palm, 300.0);
    r.path(RIGHT, 250.0, |t| Hand {
        palm: at(0.25 * t, 0.0, 0.0),
        ..down_palm
    });
    assert!(discrete(&r.take(), MotionKind::Swipe).is_empty());
    r.hold(
        RIGHT,
        Hand {
            palm: at(0.25, 0.0, 0.0),
            ..down_palm
        },
        600.0,
    );
    r.path(RIGHT, 250.0, |t| Hand {
        palm: at(0.25, -0.25 * t, 0.0),
        ..down_palm
    });
    let s: Vec<PlanarDirection> = discrete(&r.take(), MotionKind::Swipe)
        .iter()
        .map(|d| d.direction)
        .collect();
    assert_eq!(s, vec![PlanarDirection::Down]);
}

// ------------------------------------------------------------------ anchored circle (experiment)

/// A relaxed right hand placed so its index tip is at `tip`.
fn actor_with_tip_at(tip: [f32; 3], pointing: bool) -> Hand {
    let h = Hand {
        pointing,
        ..Hand::relaxed([0.0; 3])
    };
    let off = h
        .joints(Side::Right)
        .iter()
        .find(|j| j.id == JointId::Tip(Finger::Index))
        .unwrap()
        .position;
    Hand {
        palm: [tip[0] - off[0], tip[1] - off[1], tip[2] - off[2]],
        ..h
    }
}

/// The right index tip circles the left upturned palm at radius `rad`, 6 cm above it, from
/// angle 0 to `to` (positive = right-hand rule about up: +X toward −Z).
fn circle_run(to: f32, rad: f32, pointing: bool, x: Experiments) -> (Rig, Vec<MotionEvent>) {
    let mut r = Rig::with(x);
    let anchor_palm = at(-0.15, 0.0, 0.0);
    let anchor = Hand {
        p: PoseParams::PALM_UP_OPEN,
        ..Hand::relaxed(anchor_palm)
    };
    let actor_at = |a: f32| {
        let tip = [
            anchor_palm[0] + rad * a.cos(),
            anchor_palm[1] + 0.06,
            anchor_palm[2] - rad * a.sin(),
        ];
        actor_with_tip_at(tip, pointing)
    };
    for _ in 0..30 {
        r.step(&[(LEFT, anchor), (RIGHT, actor_at(0.0))]);
    }
    let n = 120;
    for i in 0..=n {
        let a = to * i as f32 / n as f32;
        r.step(&[(LEFT, anchor), (RIGHT, actor_at(a))]);
    }
    let ev = r.take();
    (r, ev)
}

#[test]
fn anchored_circle_experiment_is_signed_and_needs_the_start_angle() {
    let x = Experiments {
        swipe: None,
        anchored_circle: true,
    };
    let (r, ev) = circle_run(3.0 * PI, 0.06, true, x);
    let c = continuous(&ev, MotionKind::AnchoredCircle);
    assert_eq!(
        phases(&c)[..2],
        [ContinuousPhase::Began, ContinuousPhase::Updated]
    );
    assert_eq!(c[0].anchor, Some(track(LEFT)));
    assert!(
        (total_angle(c.last().unwrap()) - 3.0 * PI).abs() < 0.1,
        "1.5 turns, positive: {}",
        total_angle(c.last().unwrap())
    );
    let rel = r.motion.relation(track(RIGHT)).unwrap();
    // PALM_UP_OPEN is 0.97 up, so the anchor axis tilts 14°: the 6 cm circle reads ~6–7.5 cm
    assert!(rel.radial > 0.055 && rel.radial < 0.08, "{rel:?}");

    let (_, ev) = circle_run(-2.0 * PI, 0.06, true, x);
    let c = continuous(&ev, MotionKind::AnchoredCircle);
    assert!(
        (total_angle(c.last().unwrap()) + 2.0 * PI).abs() < 0.1,
        "reverse is negative"
    );

    let (_, ev) = circle_run(60f32.to_radians(), 0.06, true, x);
    assert!(
        continuous(&ev, MotionKind::AnchoredCircle).is_empty(),
        "a partial 60° never begins"
    );

    let (_, ev) = circle_run(3.0 * PI, 0.06, false, x);
    assert!(
        continuous(&ev, MotionKind::AnchoredCircle).is_empty(),
        "not pointing: gate off"
    );

    let (_, ev) = circle_run(3.0 * PI, 0.06, true, Experiments::default());
    assert!(
        continuous(&ev, MotionKind::AnchoredCircle).is_empty(),
        "off by default"
    );
}

#[test]
fn anchored_circle_ends_when_the_anchor_turns_over_or_is_lost() {
    let x = Experiments {
        swipe: None,
        anchored_circle: true,
    };
    let (mut r, ev) = circle_run(2.0 * PI, 0.06, true, x);
    assert!(!continuous(&ev, MotionKind::AnchoredCircle).is_empty());
    // the anchor palm turns down: the gate releases
    let anchor_down = Hand {
        p: PoseParams {
            palm_up: -0.9,
            ..PoseParams::PALM_UP_OPEN
        },
        ..Hand::relaxed(at(-0.15, 0.0, 0.0))
    };
    let actor = actor_with_tip_at(at(-0.15 + 0.06, 0.06, 0.0), true);
    r.step(&[(LEFT, anchor_down), (RIGHT, actor)]);
    r.step(&[(LEFT, anchor_down), (RIGHT, actor)]);
    let c = continuous(&r.take(), MotionKind::AnchoredCircle)
        .into_iter()
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        c.last().unwrap().phase,
        ContinuousPhase::Ended(EndReason::Released),
        "{c:?}"
    );

    let (mut r, _) = circle_run(2.0 * PI, 0.06, true, x);
    r.input(EngineInput::Missing {
        track: track(LEFT),
        at: SampleTime((r.t * 1e6) as u64),
        reason: MissingReason::Occluded,
    });
    let c = continuous(&r.take(), MotionKind::AnchoredCircle)
        .into_iter()
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        c.last().unwrap().phase,
        ContinuousPhase::Ended(EndReason::TrackingLost)
    );
}

#[test]
fn identical_input_gives_identical_motion_events() {
    let run = || {
        let x = Experiments {
            swipe: Some(SwipeClutch::None),
            anchored_circle: true,
        };
        let (_, ev) = circle_run(2.0 * PI, 0.06, true, x);
        ev
    };
    assert_eq!(run(), run());
}
