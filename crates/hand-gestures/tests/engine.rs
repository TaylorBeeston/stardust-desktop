//! Deterministic behaviour tests. All inputs are SYNTHETIC (see `synthetic.rs`) except
//! `real_static_fixture_*`, which reads real static human captures and only checks feature
//! sanity. None of this establishes human recognition accuracy.

use hand_gestures::synthetic::{self, PoseParams};
use hand_gestures::*;
use std::collections::BTreeMap;

const RIGHT: TrackKey = TrackKey {
    stream: StreamId(1),
    epoch: SourceEpoch(1),
    hand: HandId(1),
};
const SPACE: SpaceEpoch = SpaceEpoch(1);

fn obs(t_ms: f64, n: u64, p: PoseParams) -> EngineInput {
    EngineInput::Observed(synthetic::sample(RIGHT, Side::Right, n, t_ms, SPACE, p))
}

/// Feed a constant pose every 10 ms over [from, to) and collect gesture events.
struct Driver {
    e: Engine,
    n: u64,
    events: Vec<GestureEvent>,
}
impl Driver {
    fn new(p: Profile) -> Self {
        Driver {
            e: Engine::new(p),
            n: 0,
            events: vec![],
        }
    }
    fn hold(&mut self, from: f64, to: f64, p: PoseParams) {
        let mut t = from;
        while t < to {
            self.n += 1;
            let f = self.e.push(obs(t, self.n, p)).unwrap();
            self.events.extend(f.gestures);
            t += 10.0;
        }
    }
    fn push(&mut self, i: EngineInput) -> RecognitionFrame {
        let f = self.e.push(i).unwrap();
        self.events.extend(f.gestures.clone());
        f
    }
    fn transitions(&self, g: GestureId) -> Vec<GestureTransition> {
        self.events
            .iter()
            .filter(|e| e.gesture == g)
            .map(|e| e.transition)
            .collect()
    }
    fn take(&mut self) -> Vec<GestureEvent> {
        std::mem::take(&mut self.events)
    }
}

use GestureTransition::*;

#[test]
fn index_pinch_completes_once_per_fresh_entry_and_needs_release_to_rearm() {
    let mut d = Driver::new(Profile::starter());
    d.hold(0.0, 200.0, PoseParams::RELAXED); // neutral establishes rearm (80 ms)
    assert!(d.take().is_empty(), "nothing fires on a relaxed hand");
    d.hold(200.0, 400.0, PoseParams::PINCH);
    assert_eq!(
        d.transitions(ids::INDEX_PINCH_PRESS),
        vec![Started, Completed]
    );
    d.take();
    d.hold(400.0, 600.0, PoseParams::RELAXED);
    assert_eq!(d.transitions(ids::INDEX_PINCH_PRESS), vec![Ended]);
    d.take();
    d.hold(600.0, 650.0, PoseParams::PINCH);
    let ev = d.take();
    let pinch: Vec<_> = ev
        .iter()
        .filter(|e| e.gesture == ids::INDEX_PINCH_PRESS)
        .collect();
    assert_eq!(
        pinch.len(),
        2,
        "second fresh entry after rearm: Started+Completed"
    );
    assert_eq!(pinch[0].instance, pinch[1].instance);
}

#[test]
fn pinch_hysteresis_holds_between_enter_and_exit() {
    let mut d = Driver::new(Profile::starter());
    d.hold(0.0, 200.0, PoseParams::RELAXED);
    d.hold(
        200.0,
        250.0,
        PoseParams {
            pinch_gap_m: 0.020,
            ..PoseParams::RELAXED
        },
    );
    d.take();
    // 30 mm is between enter (25) and exit (35): stays active, no Ended
    d.hold(
        250.0,
        400.0,
        PoseParams {
            pinch_gap_m: 0.030,
            ..PoseParams::RELAXED
        },
    );
    assert!(d.transitions(ids::INDEX_PINCH_PRESS).is_empty());
    d.hold(
        400.0,
        420.0,
        PoseParams {
            pinch_gap_m: 0.036,
            ..PoseParams::RELAXED
        },
    );
    assert_eq!(d.transitions(ids::INDEX_PINCH_PRESS), vec![Ended]);
}

#[test]
fn palm_up_hold_completes_only_after_300ms_of_fresh_observations() {
    let mut d = Driver::new(Profile::starter());
    d.hold(0.0, 300.0, PoseParams::RELAXED);
    d.take();
    d.hold(300.0, 590.0, PoseParams::PALM_UP_OPEN); // 290 ms
    assert_eq!(d.transitions(ids::PALM_UP_HOLD), vec![Started]);
    d.hold(590.0, 610.0, PoseParams::PALM_UP_OPEN); // crosses 300 ms
    assert_eq!(d.transitions(ids::PALM_UP_HOLD), vec![Started, Completed]);
    d.take();
    d.hold(610.0, 700.0, PoseParams::RELAXED);
    assert_eq!(d.transitions(ids::PALM_UP_HOLD), vec![Ended]);
}

#[test]
fn palm_up_released_early_is_cancelled_not_completed() {
    let mut d = Driver::new(Profile::starter());
    d.hold(0.0, 300.0, PoseParams::RELAXED);
    d.hold(300.0, 450.0, PoseParams::PALM_UP_OPEN);
    d.hold(450.0, 500.0, PoseParams::RELAXED);
    assert_eq!(
        d.transitions(ids::PALM_UP_HOLD),
        vec![Started, Cancelled(Cancellation::PoseReleased)]
    );
}

#[test]
fn already_held_pose_at_start_never_activates_until_valid_release() {
    let mut d = Driver::new(Profile::starter());
    d.hold(0.0, 500.0, PoseParams::PINCH);
    assert!(d.take().is_empty(), "engine starts AwaitNeutral");
    let f = d.push(obs(500.0, 999, PoseParams::PINCH));
    let why = f
        .why
        .iter()
        .find(|w| w.gesture == ids::INDEX_PINCH_PRESS)
        .unwrap();
    assert_eq!(why.phase, TemporalPhase::AwaitNeutral);
    assert!(matches!(
        why.blocker,
        Some(TemporalBlocker::NeedsRelease { .. })
    ));
    d.hold(510.0, 540.0, PoseParams::RELAXED); // 30 ms < 80 ms rearm
    d.hold(540.0, 560.0, PoseParams::PINCH);
    assert!(
        d.take().is_empty(),
        "release shorter than rearm does not arm"
    );
    d.hold(560.0, 700.0, PoseParams::RELAXED);
    d.hold(700.0, 720.0, PoseParams::PINCH);
    assert_eq!(
        d.transitions(ids::INDEX_PINCH_PRESS),
        vec![Started, Completed]
    );
}

#[test]
fn missing_is_not_zero_and_not_release() {
    // native metric: published 0.0 vs not published at all
    let base = || {
        HandSample::builder(
            RIGHT,
            Side::Right,
            ObservationId(1),
            SampleTime(0),
            SPACE,
            synthetic::provenance(),
        )
    };
    let zero = base()
        .native(NativeMetric::PinchStrength, Availability::Known(0.0))
        .build()
        .unwrap();
    let absent = base().build().unwrap();
    assert_eq!(
        PoseModel::feature(&zero, Feature::NativePinch).value,
        Availability::Known(0.0)
    );
    assert_eq!(
        PoseModel::feature(&absent, Feature::NativePinch).value,
        Availability::Unknown(MissingReason::NotPublished)
    );
    // missing thumb tip → gap Unknown, never 0 m (which would read as a perfect pinch)
    let gap = PoseModel::feature(&absent, Feature::IndexThumbGap).value;
    assert!(matches!(gap, Availability::Unknown(_)));

    // Holding a pinch, then the thumb becomes unknown: Cancelled(TrackingLost), never Ended.
    let mut d = Driver::new(Profile::starter());
    d.hold(0.0, 200.0, PoseParams::RELAXED);
    d.hold(200.0, 250.0, PoseParams::PINCH);
    d.take();
    let full = synthetic::sample(RIGHT, Side::Right, 777, 250.0, SPACE, PoseParams::PINCH);
    let mut b = HandSample::builder(
        RIGHT,
        Side::Right,
        ObservationId(777),
        SampleTime(250_000_000),
        SPACE,
        synthetic::provenance(),
    );
    for (id, j) in full.joints() {
        if id != JointId::Tip(Finger::Thumb) {
            b = b.joint(id, j);
        }
    }
    let partial = b
        .joint(
            JointId::Tip(Finger::Thumb),
            Availability::Unknown(MissingReason::Occluded),
        )
        .up(full.up())
        .build()
        .unwrap();
    let f = d.push(EngineInput::Observed(partial));
    assert_eq!(
        d.transitions(ids::INDEX_PINCH_PRESS),
        vec![Cancelled(Cancellation::TrackingLost)]
    );
    let latch = f
        .latches
        .iter()
        .find(|l| l.pose == ids::INDEX_PINCH)
        .unwrap();
    assert_eq!(latch.latch, PoseLatch::Unknown(MissingReason::Occluded));
    let why = f
        .why
        .iter()
        .find(|w| w.gesture == ids::INDEX_PINCH_PRESS)
        .unwrap();
    assert_eq!(
        why.blocker,
        Some(TemporalBlocker::Missing(MissingReason::Occluded))
    );
}

#[test]
fn up_vector_unknown_makes_palm_up_unknown_not_false() {
    let full = synthetic::sample(RIGHT, Side::Right, 1, 0.0, SPACE, PoseParams::PALM_UP_OPEN);
    let mut b = HandSample::builder(
        RIGHT,
        Side::Right,
        ObservationId(1),
        SampleTime(0),
        SPACE,
        synthetic::provenance(),
    );
    for (id, j) in full.joints() {
        b = b.joint(id, j);
    }
    let s = b.build().unwrap(); // no up context
    let f = PoseModel::feature(&s, Feature::PalmUpAlignment);
    assert_eq!(f.value, Availability::Unknown(MissingReason::NoContext));
}

#[test]
fn provenance_distinguishes_native_geometry_and_context() {
    let s = synthetic::sample(RIGHT, Side::Right, 1, 0.0, SPACE, PoseParams::PINCH);
    assert!(matches!(
        PoseModel::feature(&s, Feature::IndexThumbGap).origin,
        MetricOrigin::Geometry { .. }
    ));
    assert!(matches!(
        PoseModel::feature(&s, Feature::NativePinch).origin,
        MetricOrigin::Native {
            metric: NativeMetric::PinchStrength,
            ..
        }
    ));
    assert!(matches!(
        PoseModel::feature(&s, Feature::PalmUpAlignment).origin,
        MetricOrigin::GeometryWithContext {
            up: UpSource::AssumedSpaceConvention,
            ..
        }
    ));
    // the geometric gap is the real 10 mm, never replaced by a native value
    let g = PoseModel::feature(&s, Feature::IndexThumbGap)
        .value
        .known()
        .unwrap();
    assert!((g - 0.010).abs() < 1e-4, "gap {g}");
}

#[test]
fn identity_is_stream_epoch_hand_not_side() {
    let other_epoch = TrackKey {
        epoch: SourceEpoch(2),
        ..RIGHT
    };
    let mut e = Engine::new(Profile::starter());
    e.push(obs(0.0, 1, PoseParams::RELAXED)).unwrap();
    e.push(EngineInput::Observed(synthetic::sample(
        other_epoch,
        Side::Right,
        1,
        0.0,
        SPACE,
        PoseParams::RELAXED,
    )))
    .unwrap();
    assert_eq!(
        e.tracks().len(),
        2,
        "same side, new source epoch = new track"
    );
    let err = e.push(EngineInput::Observed(synthetic::sample(
        RIGHT,
        Side::Left,
        2,
        10.0,
        SPACE,
        PoseParams::RELAXED,
    )));
    assert_eq!(err, Err(Error::IdentityCollision(RIGHT)));
    // capacity is bounded and enforced without mutation
    for h in 10..16 {
        let k = TrackKey {
            hand: HandId(h),
            ..RIGHT
        };
        e.push(EngineInput::Observed(synthetic::sample(
            k,
            Side::Right,
            1,
            0.0,
            SPACE,
            PoseParams::RELAXED,
        )))
        .unwrap();
    }
    let k = TrackKey {
        hand: HandId(99),
        ..RIGHT
    };
    assert!(matches!(
        e.push(EngineInput::Observed(synthetic::sample(
            k,
            Side::Right,
            1,
            0.0,
            SPACE,
            PoseParams::RELAXED
        ))),
        Err(Error::TooManyTracks { .. })
    ));
    assert_eq!(e.tracks().len(), 8);
}

#[test]
fn tracking_loss_cancels_and_reacquired_pinch_needs_release() {
    let mut d = Driver::new(Profile::starter());
    d.hold(0.0, 200.0, PoseParams::RELAXED);
    d.hold(200.0, 300.0, PoseParams::PINCH);
    d.take();
    d.push(EngineInput::Missing {
        track: RIGHT,
        at: SampleTime::from_millis(300),
        reason: MissingReason::NotTracked,
    });
    assert_eq!(
        d.transitions(ids::INDEX_PINCH_PRESS),
        vec![Cancelled(Cancellation::TrackingLost)]
    );
    d.take();
    d.hold(320.0, 500.0, PoseParams::PINCH); // reacquired while still pinched
    assert!(d.take().is_empty());
    d.hold(500.0, 650.0, PoseParams::RELAXED);
    d.hold(650.0, 670.0, PoseParams::PINCH);
    assert_eq!(
        d.transitions(ids::INDEX_PINCH_PRESS),
        vec![Started, Completed]
    );
}

#[test]
fn observation_gap_longer_than_max_gap_cancels() {
    let mut d = Driver::new(Profile::starter());
    d.hold(0.0, 200.0, PoseParams::RELAXED);
    d.hold(200.0, 260.0, PoseParams::PINCH);
    d.take();
    d.hold(600.0, 620.0, PoseParams::PINCH); // 340 ms hole > 150 ms
    assert_eq!(
        d.transitions(ids::INDEX_PINCH_PRESS),
        vec![Cancelled(Cancellation::Gap)]
    );
}

#[test]
fn stale_tick_cancels_and_never_completes_a_hold() {
    let mut d = Driver::new(Profile::starter());
    d.hold(0.0, 300.0, PoseParams::RELAXED);
    d.hold(300.0, 400.0, PoseParams::PALM_UP_OPEN); // 100 ms into a 300 ms hold
    d.take();
    // ticks alone run past 300 ms of wall/data time: must not complete
    d.push(EngineInput::Tick(SampleTime::from_millis(500)));
    assert!(
        d.transitions(ids::PALM_UP_HOLD).is_empty(),
        "within stale window: nothing"
    );
    d.push(EngineInput::Tick(SampleTime::from_millis(700)));
    assert_eq!(
        d.transitions(ids::PALM_UP_HOLD),
        vec![Cancelled(Cancellation::Stale)]
    );
    assert!(!d.events.iter().any(|e| e.transition == Completed));
    d.take();
    d.push(EngineInput::Tick(SampleTime::from_millis(900)));
    assert!(d.take().is_empty(), "stale cancellation emitted once");
    assert!(matches!(
        d.e.push(EngineInput::Tick(SampleTime::from_millis(800))),
        Err(Error::TimeOrder { .. })
    ));
}

#[test]
fn duplicate_is_idempotent_and_backward_time_is_rejected_without_mutation() {
    let seq: Vec<EngineInput> = (0..30)
        .map(|i| {
            obs(
                i as f64 * 10.0,
                i + 1,
                if (12..20).contains(&i) {
                    PoseParams::PINCH
                } else {
                    PoseParams::RELAXED
                },
            )
        })
        .collect();
    let mut clean = Engine::new(Profile::starter());
    let a: Vec<_> = seq
        .iter()
        .map(|i| clean.push(i.clone()).unwrap().gestures)
        .collect();

    let mut noisy = Engine::new(Profile::starter());
    let mut b = vec![];
    for (k, i) in seq.iter().enumerate() {
        b.push(noisy.push(i.clone()).unwrap().gestures);
        let dup = noisy.push(i.clone()).unwrap();
        assert!(dup.duplicate && dup.gestures.is_empty());
        if k > 0 {
            assert!(
                matches!(noisy.push(seq[k - 1].clone()), Err(Error::TimeOrder { .. })),
                "backward accepted"
            );
            let same_time_other_obs = obs(k as f64 * 10.0, 10_000 + k as u64, PoseParams::PINCH);
            assert!(matches!(
                noisy.push(same_time_other_obs),
                Err(Error::TimeOrder { .. })
            ));
        }
    }
    assert_eq!(a, b, "duplicates and rejected inputs changed nothing");
    assert!(a.iter().flatten().any(|e| e.transition == Completed));
}

#[test]
fn recenter_and_space_change_cancel_and_require_neutral() {
    let mut d = Driver::new(Profile::starter());
    d.hold(0.0, 300.0, PoseParams::RELAXED);
    d.hold(300.0, 400.0, PoseParams::PALM_UP_OPEN);
    d.take();
    d.push(EngineInput::Discontinuity {
        at: SampleTime::from_millis(400),
        kind: Discontinuity::Recenter {
            new_space: SpaceEpoch(2),
        },
    });
    assert_eq!(
        d.transitions(ids::PALM_UP_HOLD),
        vec![Cancelled(Cancellation::SpaceChanged)]
    );
    d.take();
    // continue in the new space, still palm up: no restart without release
    for i in 0..60 {
        let t = 410.0 + i as f64 * 10.0;
        d.push(EngineInput::Observed(synthetic::sample(
            RIGHT,
            Side::Right,
            5000 + i,
            t,
            SpaceEpoch(2),
            PoseParams::PALM_UP_OPEN,
        )));
    }
    assert!(d.take().is_empty());
    // a sample-level space change (no explicit event) also cancels
    let mut d2 = Driver::new(Profile::starter());
    d2.hold(0.0, 300.0, PoseParams::RELAXED);
    d2.hold(300.0, 320.0, PoseParams::PINCH);
    d2.take();
    d2.push(EngineInput::Observed(synthetic::sample(
        RIGHT,
        Side::Right,
        9000,
        330.0,
        SpaceEpoch(7),
        PoseParams::PINCH,
    )));
    assert_eq!(
        d2.transitions(ids::INDEX_PINCH_PRESS),
        vec![Cancelled(Cancellation::SpaceChanged)]
    );
}

#[test]
fn source_replacement_cancels_and_drops_tracks() {
    let mut d = Driver::new(Profile::starter());
    d.hold(0.0, 200.0, PoseParams::RELAXED);
    d.hold(200.0, 220.0, PoseParams::PINCH);
    d.take();
    d.push(EngineInput::Discontinuity {
        at: SampleTime::from_millis(230),
        kind: Discontinuity::SourceReplaced {
            stream: StreamId(1),
        },
    });
    assert_eq!(
        d.transitions(ids::INDEX_PINCH_PRESS),
        vec![Cancelled(Cancellation::SourceChanged)]
    );
    assert!(d.e.tracks().is_empty());
}

#[test]
fn profile_swap_during_held_pinch_cancels_bumps_epoch_and_awaits_neutral() {
    let mut d = Driver::new(Profile::starter());
    d.hold(0.0, 200.0, PoseParams::RELAXED);
    d.hold(200.0, 300.0, PoseParams::PINCH);
    let before = d.take();
    let old_hash = before[0].definition_hash.clone();
    assert_eq!(before[0].recognition_epoch, RecognitionEpoch(1));

    let mut draft = Profile::starter().edit();
    draft
        .set(&ParameterId::new(ids::PINCH_GAP_ENTER), 0.015)
        .unwrap();
    draft
        .set(&ParameterId::new(ids::PINCH_GAP_EXIT), 0.022)
        .unwrap();
    let p2 = draft.revision(2).validate().unwrap();
    let f =
        d.e.replace_profile(p2.clone(), SampleTime::from_millis(300))
            .unwrap();
    assert_eq!(
        f.gestures.iter().map(|e| e.transition).collect::<Vec<_>>(),
        vec![Cancelled(Cancellation::ProfileChanged)]
    );
    assert_eq!(d.e.recognition_epoch(), RecognitionEpoch(2));
    d.hold(310.0, 500.0, PoseParams::PINCH); // still pinched: no new activation
    assert!(d.take().is_empty());
    d.hold(500.0, 650.0, PoseParams::RELAXED);
    d.hold(650.0, 670.0, PoseParams::PINCH);
    let ev = d.take();
    assert_eq!(ev[0].transition, Started);
    assert_eq!(ev[0].recognition_epoch, RecognitionEpoch(2));
    assert_eq!(ev[0].profile_revision, 2);
    assert_ne!(ev[0].definition_hash, old_hash);
    // 20 mm no longer counts as a pinch under the tighter profile
    let mut d3 = Driver::new(p2);
    d3.hold(0.0, 200.0, PoseParams::RELAXED);
    d3.hold(
        200.0,
        300.0,
        PoseParams {
            pinch_gap_m: 0.020,
            ..PoseParams::RELAXED
        },
    );
    assert!(d3.transitions(ids::INDEX_PINCH_PRESS).is_empty());
}

#[test]
fn explicit_reset_cancels_and_bumps_epoch() {
    let mut d = Driver::new(Profile::starter());
    d.hold(0.0, 200.0, PoseParams::RELAXED);
    d.hold(200.0, 220.0, PoseParams::PINCH);
    d.take();
    let f = d.e.reset(SampleTime::from_millis(230)).unwrap();
    assert_eq!(
        f.gestures[0].transition,
        Cancelled(Cancellation::ExplicitReset)
    );
    assert_eq!(d.e.recognition_epoch(), RecognitionEpoch(2));
}

#[test]
fn poses_are_nonexclusive_and_open_hand_does_not_imply_pinch_neutral() {
    let model = PoseModel::new(&Profile::starter());
    let s = synthetic::sample(RIGHT, Side::Right, 1, 0.0, SPACE, PoseParams::PALM_UP_OPEN);
    let f = model.evaluate(&s);
    let active: Vec<&str> = f
        .evidence
        .iter()
        .filter(|e| e.enter_satisfied == Availability::Known(true))
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(
        active,
        vec!["palm_up", "open_hand"],
        "two named poses at once"
    );
    // evidence explains each gate in physical units with margins and provenance
    let pu = f.evidence.iter().find(|e| e.name == "palm_up").unwrap();
    assert!(pu.gates[0].margin_to_enter.known().unwrap() > 0.0);
    assert_eq!(
        pu.tracking_quality,
        Availability::Unknown(MissingReason::NotPublished)
    );
    let m = pu.membership.known().unwrap();
    assert!((0.0..=1.0).contains(&m));

    // Open hand is active while the pinch has *never* been validly released for 80 ms
    // (thumb occluded): pinch must stay AwaitNeutral although "open_hand" is a named pose.
    let mut e = Engine::new(Profile::starter());
    for i in 0..30u64 {
        let full = synthetic::sample(
            RIGHT,
            Side::Right,
            i + 1,
            i as f64 * 10.0,
            SPACE,
            PoseParams::PALM_UP_OPEN,
        );
        let mut b = HandSample::builder(
            RIGHT,
            Side::Right,
            ObservationId(i + 1),
            full.at(),
            SPACE,
            synthetic::provenance(),
        );
        for (id, j) in full.joints() {
            if id != JointId::Tip(Finger::Thumb) {
                b = b.joint(id, j);
            }
        }
        let f = e
            .push(EngineInput::Observed(b.up(full.up()).build().unwrap()))
            .unwrap();
        if i == 29 {
            let open = f.latches.iter().find(|l| l.pose == ids::OPEN_HAND).unwrap();
            assert_eq!(open.latch, PoseLatch::Active);
            let pinch = f
                .why
                .iter()
                .find(|w| w.gesture == ids::INDEX_PINCH_PRESS)
                .unwrap();
            assert_eq!(pinch.phase, TemporalPhase::AwaitNeutral);
        }
    }
}

#[test]
fn profile_validation_reports_instead_of_fixing() {
    let mut d = Profile::starter().edit();
    d.set(&ParameterId::new(ids::PINCH_GAP_ENTER), 0.040)
        .unwrap();
    match d.validate() {
        Err(Error::InvalidProfile(v)) => assert!(v[0].contains("pinch release gap"), "{v:?}"),
        other => panic!("expected InvalidProfile, got {other:?}"),
    }
    let mut d = Profile::starter().edit();
    assert!(matches!(
        d.set(&ParameterId::new(ids::PALM_UP_HOLD_MS), 10.0),
        Err(Error::ParameterOutOfRange { .. })
    ));
    assert!(matches!(
        d.set(&ParameterId::new("pose.nope"), 1.0),
        Err(Error::UnknownParameter(_))
    ));
    assert!(matches!(
        d.set(&ParameterId::new(ids::PALM_UP_HOLD_MS), f64::NAN),
        Err(Error::ParameterOutOfRange { .. })
    ));
}

#[test]
fn profile_round_trips_through_values_with_stable_hash() {
    let mut d = Profile::starter().edit();
    d.set(&ParameterId::new(ids::PALM_UP_HOLD_MS), 450.0)
        .unwrap();
    let p = d.revision(3).validate().unwrap();
    let again = Profile::from_values(3, p.values()).unwrap();
    assert_eq!(p.definition_hash(), again.definition_hash());
    assert_eq!(again.value(ids::PALM_UP_HOLD_MS), 450.0);
    let other_rev = Profile::from_values(9, p.values()).unwrap();
    assert_eq!(
        p.definition_hash(),
        other_rev.definition_hash(),
        "revision is not content"
    );
    assert_ne!(p.definition_hash(), Profile::starter().definition_hash());
    // the catalogue drives editors: every parameter has unit, range and dial scaling
    for d in p.parameters() {
        assert!(
            d.min < d.max && d.per_turn > 0.0 && (d.min..=d.max).contains(&d.current),
            "{d:?}"
        );
    }
    let unknown: BTreeMap<ParameterId, f64> = [(ParameterId::new("x"), 1.0)].into();
    assert!(Profile::from_values(1, &unknown).is_err());
}

#[test]
fn replay_is_deterministic() {
    let seq: Vec<EngineInput> = (0..120)
        .map(|i| {
            let p = match i / 20 {
                1 | 4 => PoseParams::PINCH,
                2 => PoseParams::PALM_UP_OPEN,
                _ => PoseParams::RELAXED,
            };
            obs(i as f64 * 10.0, i + 1, p)
        })
        .collect();
    let run = || {
        let mut e = Engine::new(Profile::starter());
        seq.iter()
            .map(|i| e.push(i.clone()).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(run(), run());
}

/// Real static captures (Taylor, Quest via the archived hand-pose-recorder, panel-local
/// space, 8 subsampled frames per label, no timing). Only checks that the geometric gap
/// feature separates labelled pinch frames from relaxed/open frames in this tiny sample.
#[test]
fn real_static_fixture_gap_sanity() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../palm-reach/tests/fixtures/hand_poses"
    );
    let gap = |file: &str| -> Vec<f32> {
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(format!("{dir}/{file}")).unwrap())
                .unwrap();
        v.as_array()
            .unwrap()
            .iter()
            .map(|f| {
                let p = |j: &serde_json::Value| -> [f32; 3] {
                    let a = j["position"].as_array().unwrap();
                    [
                        a[0].as_f64().unwrap() as f32,
                        a[1].as_f64().unwrap() as f32,
                        a[2].as_f64().unwrap() as f32,
                    ]
                };
                Point3(p(&f["thumb_tip"])).distance(&Point3(p(&f["index"]["tip"])))
            })
            .collect()
    };
    for side in ["left", "right"] {
        let pinch = gap(&format!("{side}_pinch.json"));
        let open = gap(&format!("{side}_open_palm_aimed_at_panel.json"));
        let pmax = pinch.iter().cloned().fold(0.0, f32::max);
        let omin = open.iter().cloned().fold(1.0, f32::min);
        assert!(
            pmax < omin,
            "{side}: max pinch gap {pmax} vs min open gap {omin}"
        );
    }
}

/// Hashes recorded at commit 1b48cc5, before the motion parameters existed. Every stored
/// revision, take header and shared profile record depends on these staying byte-identical.
#[test]
fn motion_parameters_leave_existing_definition_hashes_unchanged() {
    assert_eq!(Profile::starter().definition_hash(), "741a8fb2a9be0b78");
    let mut d = Profile::starter().edit();
    d.set(&ParameterId::new(ids::PINCH_GAP_ENTER), 0.0197)
        .unwrap();
    d.set(&ParameterId::new(ids::PINCH_GAP_EXIT), 0.0297)
        .unwrap();
    d.set(&ParameterId::new(ids::PALM_UP_HOLD_MS), 450.0)
        .unwrap();
    let tuned = d.revision(4).validate().unwrap();
    assert_eq!(tuned.definition_hash(), "665c69f451037c8e");
    assert!(
        !tuned
            .values()
            .keys()
            .any(|k| k.as_str().starts_with("motion.")),
        "motion values at their default are not stored"
    );
}

#[test]
fn a_motion_parameter_is_stored_and_hashed_only_away_from_its_default() {
    let starter = Profile::starter();
    let default = starter.value(ids::FLICK_MIN_SPEED);
    assert_eq!(starter.motion().flick_min_speed_mps, default as f32);
    assert!(
        starter.parameter(ids::FLICK_MIN_SPEED).is_some(),
        "catalogued for editors"
    );

    let mut d = starter.edit();
    d.set(&ParameterId::new(ids::FLICK_MIN_SPEED), 1.2).unwrap();
    let tuned = d.validate().unwrap();
    assert_ne!(tuned.definition_hash(), starter.definition_hash());
    assert_eq!(tuned.value(ids::FLICK_MIN_SPEED), 1.2);
    let again = Profile::from_values(0, tuned.values()).unwrap();
    assert_eq!(
        again.definition_hash(),
        tuned.definition_hash(),
        "round trip"
    );

    // back to the default: the key goes away and the hash returns exactly
    let mut d = tuned.edit();
    d.set(&ParameterId::new(ids::FLICK_MIN_SPEED), default)
        .unwrap();
    let back = d.validate().unwrap();
    assert_eq!(back.definition_hash(), starter.definition_hash());
    assert_eq!(back.values(), starter.values());

    // range checks and cross-checks apply to motion values too
    let mut d = starter.edit();
    assert!(
        d.set(&ParameterId::new(ids::ROLL_START_DEG), 500.0)
            .is_err()
    );
    d.set(&ParameterId::new(ids::CIRCLE_MIN_RADIUS_M), 0.09)
        .unwrap();
    d.set(&ParameterId::new(ids::CIRCLE_MAX_RADIUS_M), 0.06)
        .unwrap();
    assert!(d.validate().is_err(), "min radius must stay below max");
    assert!((starter.motion().roll_start_rad - 15f32.to_radians()).abs() < 1e-6);
    assert_eq!(starter.motion().max_gap_ms, 150.0);
}
