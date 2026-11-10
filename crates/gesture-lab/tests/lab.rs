//! Lab lifecycle tests over SYNTHETIC scripted takes (no renderer). They prove data-path
//! invariants (labels, lineage, fit/validate/commit/undo, replay equality, activation), not
//! human recognition quality.

use gesture_lab::dataset::{self, AnnotationOrigin, IntendedClass};
use gesture_lab::fit::FitOutcome;
use gesture_lab::script;
use gesture_lab::session::{CalibrationSession, TakeKind};
use gesture_lab::store::{CommitRequest, ProfileStore, RevisionKind, StoreError};
use gesture_lab::take::{self, Metadata, Partition, SourceFingerprint};
use gesture_lab::validate::Verdict;
use gesture_lab::{codec, replay};
use hand_gestures::synthetic;
use hand_gestures::*;
use std::path::PathBuf;

const TRACK: TrackKey = TrackKey {
    stream: StreamId(1),
    epoch: SourceEpoch(1),
    hand: HandId(1),
};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("gesture-lab-test-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn fingerprint() -> SourceFingerprint {
    SourceFingerprint {
        source_family: synthetic::FAMILY.into(),
        declared_source: Metadata::Reported("lab test SYNTHETIC".into()),
        hardware_model: Metadata::NotApplicable,
        tracker_runtime: Metadata::NotApplicable,
        firmware: Metadata::NotApplicable,
        adapter_build: "test".into(),
        joint_schema: "suis-26".into(),
        metric_semantics: vec![],
        coordinate_convention: "metres,+Y up assumed".into(),
        time_semantics: "synthetic data time".into(),
        mount_alignment: Metadata::NotApplicable,
    }
}

struct Feeder {
    t: f64,
    obs: u64,
}
impl Feeder {
    fn play(&mut self, s: &mut CalibrationSession, name: &str) {
        let keys = script::script(name).unwrap();
        let start = self.t;
        let mut visible = true;
        while self.t - start <= script::duration_ms(&keys) {
            let mut batch = vec![];
            match script::at(&keys, self.t - start) {
                Some(p) => {
                    self.obs += 1;
                    batch.push(EngineInput::Observed(synthetic::sample(
                        TRACK,
                        Side::Right,
                        self.obs,
                        self.t,
                        SpaceEpoch(1),
                        p,
                    )));
                    visible = true;
                }
                None if visible => {
                    batch.push(EngineInput::Missing {
                        track: TRACK,
                        at: SampleTime((self.t * 1e6) as u64),
                        reason: MissingReason::NotTracked,
                    });
                    visible = false;
                }
                None => {}
            }
            batch.push(EngineInput::Tick(SampleTime((self.t * 1e6) as u64)));
            s.ingest(&batch);
            self.t += 11.0;
        }
    }
    fn take(&mut self, s: &mut CalibrationSession, kind: TakeKind, name: &str) {
        s.begin_take(kind);
        self.play(s, name);
        s.end_take();
    }
}

fn session(dir: &std::path::Path) -> CalibrationSession {
    CalibrationSession::open(dir, "taylor-local", "s1", fingerprint()).unwrap()
}

fn record_standard(s: &mut CalibrationSession, f: &mut Feeder) {
    f.take(s, TakeKind::FitPinch, "pinch");
    f.take(s, TakeKind::FitPinch, "pinch");
    f.take(s, TakeKind::FitNegative, "near-miss");
    f.take(s, TakeKind::HeldOutPinch, "pinch");
    f.take(s, TakeKind::HeldOutPinch, "pinch");
    f.take(s, TakeKind::HeldOutNegative, "near-miss");
}

#[test]
fn full_lifecycle_capture_confirm_fit_validate_commit_undo_reload() {
    let dir = tmp("lifecycle");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    record_standard(&mut s, &mut f);
    assert_eq!(take::list_takes(&dir).len(), 6);

    // Prompt-suggested labels are not truth: fitting without confirmation is refused.
    s.fit();
    assert!(
        matches!(s.last_fit(), Some(FitOutcome::InsufficientEvidence { .. })),
        "{:?}",
        s.last_fit()
    );

    s.confirm_labels();
    s.fit();
    let Some(FitOutcome::Candidate { changed, .. }) = s.last_fit() else {
        panic!("{:?}", s.last_fit())
    };
    let enter = changed[0].2;
    assert!((0.0095..0.031).contains(&enter), "fitted enter {enter}");
    assert_eq!(s.draft_values()[ids::PINCH_GAP_ENTER], enter);

    // Commit before validation is refused.
    s.commit();
    assert_eq!(s.store().head().unwrap(), 0);

    s.validate();
    let r = s.last_validation().unwrap().clone();
    assert_eq!(r.verdict, Verdict::Passed, "{r:#?}");
    assert_eq!((r.positive_takes, r.recalled, r.false_events), (2, 2, 0));

    // Changing the draft after validation invalidates commit.
    s.set_param(ids::PALM_UP_HOLD_MS, 350.0);
    s.commit();
    assert_eq!(
        s.store().head().unwrap(),
        0,
        "draft changed since validation"
    );
    s.set_param(ids::PALM_UP_HOLD_MS, 300.0);
    s.validate();
    s.commit();
    assert_eq!(s.store().head().unwrap(), 1);
    assert!(s.store().active().is_none(), "commit is not activation");

    // Reload from disk in a new session: HEAD and values persist.
    drop(s);
    let mut s2 = session(&dir);
    let (p, h) = s2.store().load_head_profile().unwrap();
    assert_eq!(h, 1);
    assert_eq!(p.value(ids::PINCH_GAP_ENTER), enter);

    // Second accepted revision via advanced dial. The sealed takes were already viewed when
    // validating revision 1's candidate, so they no longer count: fresh held-out takes needed.
    s2.set_param(ids::PINCH_GAP_ENTER, ((enter + 0.002) * 1e4).round() / 1e4);
    s2.validate();
    let r = s2.last_validation().unwrap();
    assert!(
        matches!(r.verdict, Verdict::InsufficientEvidence(_)),
        "{r:#?}"
    );
    assert!(
        r.excluded
            .iter()
            .all(|(_, why)| why.contains("already viewed"))
            && r.excluded.len() == 3,
        "{:?}",
        r.excluded
    );
    s2.commit();
    assert_eq!(
        s2.store().head().unwrap(),
        1,
        "no commit without untouched held-out data"
    );
    let mut f2 = Feeder { t: 0.0, obs: 0 };
    f2.take(&mut s2, TakeKind::HeldOutPinch, "pinch");
    f2.take(&mut s2, TakeKind::HeldOutPinch, "pinch");
    f2.take(&mut s2, TakeKind::HeldOutNegative, "near-miss");
    s2.confirm_labels();
    s2.validate();
    assert_eq!(s2.last_validation().unwrap().verdict, Verdict::Passed);
    s2.commit();
    assert_eq!(s2.store().head().unwrap(), 2);
    s2.undo();
    let st = s2.store();
    assert_eq!(st.head().unwrap(), 3);
    let r3 = st.revision(3).unwrap();
    assert_eq!(r3.kind, RevisionKind::Restore { restored_from: 1 });
    assert_eq!(r3.values, st.revision(1).unwrap().values);
    assert_eq!(st.history().unwrap().len(), 3, "history is append-only");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn every_take_replays_to_exactly_the_live_event_log() {
    let dir = tmp("replay");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    record_standard(&mut s, &mut f);
    f.take(&mut s, TakeKind::FitPinch, "pinch-dropout");
    f.take(&mut s, TakeKind::FitNegative, "palm-up-hold");
    let mut total = 0;
    for id in take::list_takes(&dir) {
        let t = take::load_take(&dir, &id).unwrap();
        let c = replay::compare_with_live(&t).unwrap();
        assert!(c.equal, "{c:?}");
        total += c.live_events;
    }
    assert!(total > 0);
    // pinch-dropout: the live log shows a TrackingLost cancellation, never an Ended
    let last_pinch = take::list_takes(&dir).into_iter().rev().nth(1).unwrap();
    let t = take::load_take(&dir, &last_pinch).unwrap();
    let tr: Vec<&str> = t
        .live_events
        .iter()
        .filter(|e| e.gesture == "index_pinch")
        .map(|e| e.transition.as_str())
        .collect();
    assert_eq!(
        tr,
        vec!["started", "completed", "cancelled:trackinglost"],
        "{tr:?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn tampered_raw_take_is_detected() {
    let dir = tmp("tamper");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitPinch, "pinch");
    let id = take::list_takes(&dir).pop().unwrap();
    let p = dir.join("takes").join(&id).join("inputs.jsonl");
    let mut text = std::fs::read_to_string(&p).unwrap();
    let last = text.lines().last().unwrap().to_owned();
    text.push_str(&last);
    text.push('\n');
    std::fs::write(&p, text).unwrap();
    assert!(
        take::load_take(&dir, &id)
            .unwrap_err()
            .contains("hash mismatch")
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn lineage_leak_across_partitions_is_rejected() {
    let dir = tmp("lineage");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitPinch, "pinch");
    f.take(&mut s, TakeKind::HeldOutPinch, "pinch");
    let ids_: Vec<String> = take::list_takes(&dir);
    let headers: Vec<_> = ids_
        .iter()
        .map(|i| take::load_take(&dir, i).unwrap())
        .map(|t| (t.header, t.seal.inputs_hash))
        .collect();
    // Pretend the held-out take was derived from the fit take (same lineage root).
    let mut forged = headers.clone();
    forged[1].0.lineage_root = forged[0].0.lineage_root.clone();
    match dataset::freeze(&dir, &forged) {
        Err(dataset::DatasetError::LineageLeak { partitions, .. }) => {
            assert_eq!(partitions.len(), 2)
        }
        other => panic!("expected leak, got {other:?}"),
    }
    assert!(dataset::freeze(&dir, &headers).is_ok());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn inseparable_examples_report_conflict_instead_of_a_threshold() {
    let dir = tmp("conflict");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitPinch, "pinch");
    f.take(&mut s, TakeKind::FitPinch, "deep-near-miss"); // labelled pinch, only reaches 22 mm
    f.take(&mut s, TakeKind::FitNegative, "deep-near-miss"); // the same motion labelled negative
    s.confirm_labels();
    s.fit();
    assert!(
        matches!(s.last_fit(), Some(FitOutcome::ConflictingIntents { .. })),
        "{:?}",
        s.last_fit()
    );
    assert_eq!(
        s.draft_values()[ids::PINCH_GAP_ENTER],
        0.025,
        "draft untouched"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn failed_validation_retires_viewed_takes_and_requires_fresh_ones() {
    let dir = tmp("retire");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::HeldOutPinch, "pinch");
    f.take(&mut s, TakeKind::HeldOutPinch, "pinch");
    f.take(&mut s, TakeKind::HeldOutNegative, "deep-near-miss"); // starter 25 mm admits 22 mm
    s.confirm_labels();
    s.validate();
    let r = s.last_validation().unwrap();
    assert!(matches!(r.verdict, Verdict::Failed(_)), "{r:#?}");
    assert_eq!(r.false_events, 1);
    for id in take::list_takes(&dir) {
        assert_eq!(
            dataset::latest_assignment(&dir, &id).unwrap().partition,
            Partition::Development
        );
    }
    s.validate();
    assert!(matches!(
        s.last_validation().unwrap().verdict,
        Verdict::InsufficientEvidence(_)
    ));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn excluded_and_unconfirmed_takes_never_enter_the_dataset() {
    let dir = tmp("exclude");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitPinch, "pinch");
    s.confirm_labels();
    f.take(&mut s, TakeKind::FitPinch, "pinch");
    s.exclude_last("tracking glitch");
    f.take(&mut s, TakeKind::FitNegative, "rest"); // left unconfirmed
    let headers: Vec<_> = take::list_takes(&dir)
        .iter()
        .map(|i| take::load_take(&dir, i).unwrap())
        .map(|t| (t.header, t.seal.inputs_hash))
        .collect();
    let ds = dataset::freeze(&dir, &headers).unwrap();
    assert_eq!(ds.manifest().entries.len(), 1);
    let reasons: Vec<&str> = ds
        .manifest()
        .left_out
        .iter()
        .map(|(_, r)| r.as_str())
        .collect();
    assert!(reasons.iter().any(|r| r.starts_with("excluded")));
    assert!(reasons.iter().any(|r| r.contains("not confirmed")));
    // the exclusion is a new label revision; the prompt label is still in the log
    let id = &take::list_takes(&dir)[1];
    let log = dataset::annotations(&dir, id);
    assert_eq!(log.len(), 2);
    assert!(matches!(log[1].intended, IntendedClass::Exclude { .. }));
    assert_eq!(log[0].origin, AnnotationOrigin::PromptSuggested);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn store_compare_and_swap_rejects_stale_writer() {
    let dir = tmp("cas");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    record_standard(&mut s, &mut f);
    s.confirm_labels();
    s.validate();
    s.commit();
    assert_eq!(s.store().head().unwrap(), 1);
    let mut other = ProfileStore::open(&dir, "taylor-local").unwrap();
    let err = other
        .commit(0, CommitRequest::RestoreAccepted(1), &fingerprint())
        .unwrap_err();
    assert_eq!(
        err,
        StoreError::RevisionConflict {
            expected: 0,
            actual: 1
        }
    );
    assert_eq!(other.head().unwrap(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn activation_writes_the_shared_record_every_consumer_hot_reloads() {
    let dir = tmp("activate");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    record_standard(&mut s, &mut f);
    s.confirm_labels();
    s.validate();
    s.commit();
    // an independent consumer (the add-on core, as any app uses it) holding a pinch
    let pdir = stardust_gestures::profile::profile_dir_in(&dir, "taylor-local");
    let mut c = stardust_gestures::RecognizerCore::new(pdir);
    c.set_observed(fingerprint());
    let hold = synthetic::PoseParams {
        pinch_gap_m: 0.009,
        ..synthetic::PoseParams::RELAXED
    };
    let (mut t, mut n) = (0.0, 0u64);
    let mut run = |c: &mut stardust_gestures::RecognizerCore, ms: f64, p| {
        let mut ev = vec![];
        let end = t + ms;
        while t < end {
            n += 1;
            for fr in c.push(&[EngineInput::Observed(synthetic::sample(
                TRACK,
                Side::Right,
                n,
                t,
                SpaceEpoch(1),
                p,
            ))]) {
                ev.extend(fr.gestures);
            }
            t += 10.0;
        }
        ev
    };
    run(&mut c, 200.0, synthetic::PoseParams::RELAXED);
    assert_eq!(
        run(&mut c, 100.0, hold)
            .iter()
            .filter(|e| e.transition == GestureTransition::Completed)
            .count(),
        1
    );
    assert!(
        c.shared_mut()
            .check()
            .map(|u| c.apply(u))
            .unwrap_or_default()
            .is_empty(),
        "commit alone activates nothing"
    );
    s.activate_head();
    assert_eq!(s.store().active().unwrap().revision, 1);
    let u = c.shared_mut().check().expect("ACTIVE changed");
    let cancelled = c.apply(u);
    assert_eq!(
        cancelled.iter().map(|e| e.transition).collect::<Vec<_>>(),
        vec![GestureTransition::Cancelled(Cancellation::ProfileChanged)]
    );
    assert!(
        matches!(
            c.status(),
            stardust_gestures::ProfileStatus::Active {
                revision: 1,
                note: None,
                ..
            }
        ),
        "{:?}",
        c.status()
    );
    assert!(
        run(&mut c, 300.0, hold).is_empty(),
        "still held: no Started under the new profile"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn codec_preserves_missing_versus_zero() {
    let base = || {
        HandSample::builder(
            TRACK,
            Side::Left,
            ObservationId(3),
            SampleTime(5),
            SpaceEpoch(2),
            synthetic::provenance(),
        )
    };
    let s = base()
        .joint(
            JointId::Tip(Finger::Thumb),
            Availability::Unknown(MissingReason::Occluded),
        )
        .native(NativeMetric::PinchStrength, Availability::Known(0.0))
        .native(
            NativeMetric::GrabStrength,
            Availability::Unknown(MissingReason::NotPublished),
        )
        .build()
        .unwrap();
    let back = codec::dto_to_sample(&codec::sample_to_dto(&s)).unwrap();
    assert_eq!(back, s);
    assert_eq!(
        back.native(NativeMetric::PinchStrength),
        Availability::Known(0.0)
    );
    assert_eq!(
        back.native(NativeMetric::GrabStrength),
        Availability::Unknown(MissingReason::NotPublished)
    );
    assert_eq!(back.up(), Availability::Unknown(MissingReason::NoContext));
}

#[test]
fn synthetic_declared_source_is_never_compatible_with_another_source() {
    let dir = tmp("declared");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::HeldOutPinch, "pinch");
    f.take(&mut s, TakeKind::HeldOutPinch, "pinch");
    f.take(&mut s, TakeKind::HeldOutNegative, "near-miss");
    s.confirm_labels();
    drop(s);
    let mut real = fingerprint();
    real.declared_source = Metadata::Unavailable; // e.g. a real hand that declares nothing
    let mut s2 = CalibrationSession::open(&dir, "taylor-local", "s2", real).unwrap();
    s2.validate();
    let r = s2.last_validation().unwrap();
    assert!(
        matches!(r.verdict, Verdict::InsufficientEvidence(_)),
        "{r:#?}"
    );
    assert_eq!(r.excluded.len(), 3);
    assert!(
        r.excluded
            .iter()
            .all(|(_, why)| why.starts_with("unsupported") && why.contains("declared_source")),
        "{:?}",
        r.excluded
    );
    std::fs::remove_dir_all(&dir).ok();
}

// ---------------- ghost guidance ----------------
use gesture_lab::guidance::{self, GhostSource, Guidance, GuidanceMode};
use gesture_lab::take::PromptCondition;

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[test]
fn guidance_fades_and_switches_itself_off() {
    let mut g = Guidance::default();
    assert_eq!(
        (g.mode, g.prompt()),
        (GuidanceMode::Off, PromptCondition::NaturalNoCue)
    );
    g.cycle();
    assert_eq!(
        (g.prompt(), g.opacity()),
        (PromptCondition::PersonalGhost, 1.0)
    );
    g.after_assisted_take();
    assert_eq!(
        (g.prompt(), g.opacity()),
        (PromptCondition::FadedGhost, 0.6)
    );
    g.after_assisted_take();
    assert_eq!(g.opacity(), 0.3);
    g.after_assisted_take();
    assert_eq!(
        (g.mode, g.prompt()),
        (GuidanceMode::Off, PromptCondition::NaturalNoCue)
    );
    g.cycle();
    g.cycle();
    assert_eq!(
        (g.mode, g.prompt()),
        (GuidanceMode::Generic, PromptCondition::GenericGhost)
    );
}

#[test]
fn personal_ghost_needs_a_confirmed_natural_take_and_is_the_persons_own_unwarped_hand() {
    let dir = tmp("ghost");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    assert!(
        guidance::personal_ghost(&dir, "index_pinch").is_err(),
        "nothing recorded yet"
    );
    f.take(&mut s, TakeKind::FitPinch, "pinch");
    assert!(
        guidance::personal_ghost(&dir, "index_pinch").is_err(),
        "unconfirmed labels are not enough"
    );
    s.confirm_labels();
    let g = guidance::personal_ghost(&dir, "index_pinch").unwrap();
    let GhostSource::Personal {
        take_id,
        observation,
        value,
        ..
    } = &g.source
    else {
        panic!()
    };
    assert!(*value < 0.0101, "apex is the tightest pinch: {value}");
    // joints equal the recorded sample's joints relative to its palm (no warping)
    let t = take::load_take(&dir, take_id).unwrap();
    let sample = t
        .inputs
        .iter()
        .find_map(|i| match i {
            EngineInput::Observed(s) if s.observation().0 == *observation => Some(s.clone()),
            _ => None,
        })
        .unwrap();
    let palm = sample.joint(JointId::Palm).known().unwrap().position.0;
    for (k, id) in guidance::DRAW_ORDER.iter().enumerate() {
        let j = sample.joint(*id).known().unwrap().position.0;
        assert_eq!(
            g.joints_rel_palm[k],
            [j[0] - palm[0], j[1] - palm[1], j[2] - palm[2]]
        );
    }
    // placement pins the ghost's palm on the stage anchor (so a live hand can line up with
    // it) and is a rigid translation: all pairwise distances kept
    let anchor = gesture_lab::STAGE_PALM;
    let placed = guidance::place(&g, anchor);
    assert!(dist(placed[1], anchor) < 1e-6, "palm on the stage anchor");
    for a in 0..26 {
        for b in 0..26 {
            let r = dist(g.joints_rel_palm[a], g.joints_rel_palm[b]);
            assert!((dist(placed[a], placed[b]) - r).abs() < 1e-5);
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn generic_ghost_is_labelled_and_scaled_to_the_live_hand() {
    let g = guidance::generic_ghost("index_pinch", None);
    let base = guidance::hand_size(&g.joints_rel_palm);
    assert!(
        matches!(&g.source, GhostSource::Generic { exemplar, scale } if exemplar.contains("synthetic") && *scale == 1.0)
    );
    let g2 = guidance::generic_ghost("index_pinch", Some(base * 1.2));
    assert!((guidance::hand_size(&g2.joints_rel_palm) / base - 1.2).abs() < 1e-3);
    assert!(g2.source.describe().contains("GENERIC"));
}

#[test]
fn assisted_takes_record_their_cue_and_heldout_takes_never_show_one() {
    let dir = tmp("cue");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitPinch, "pinch");
    s.confirm_labels();
    s.cycle_guidance();
    assert_eq!(s.guidance().mode, GuidanceMode::Personal);
    f.take(&mut s, TakeKind::FitPinch, "pinch");
    // held-out while guidance is on: cue-free, ghost hidden during the take
    s.begin_take(TakeKind::HeldOutPinch);
    assert!(!s.ghost_visible(), "no ghost during a held-out take");
    f.play(&mut s, "pinch");
    s.end_take();
    f.take(&mut s, TakeKind::FitPinch, "pinch");
    f.take(&mut s, TakeKind::FitPinch, "pinch");
    let ids_: Vec<String> = take::list_takes(&dir);
    let h: Vec<_> = ids_
        .iter()
        .map(|i| take::load_take(&dir, i).unwrap().header)
        .collect();
    let prompts: Vec<_> = h.iter().map(|x| x.prompt.clone()).collect();
    assert_eq!(
        prompts,
        vec![
            PromptCondition::NaturalNoCue,
            PromptCondition::PersonalGhost,
            PromptCondition::ValidationNoCue,
            PromptCondition::FadedGhost,
            PromptCondition::FadedGhost,
        ]
    );
    assert!(h[2].cue.is_none());
    let c = h[1].cue.as_ref().unwrap();
    assert!(matches!(&c.source, GhostSource::Personal { take_id, .. } if *take_id == ids_[0]));
    assert_eq!(
        (
            h[1].cue.as_ref().unwrap().opacity,
            h[3].cue.as_ref().unwrap().opacity,
            h[4].cue.as_ref().unwrap().opacity
        ),
        (1.0, 0.6, 0.3)
    );
    assert_eq!(
        s.guidance().mode,
        GuidanceMode::Off,
        "faded out after three assisted takes"
    );
    // the assisted label keeps its condition; fit reports natural vs assisted positives
    s.confirm_labels();
    f.take(&mut s, TakeKind::FitNegative, "near-miss");
    s.confirm_labels();
    s.fit();
    let Some(FitOutcome::Candidate { explanation, .. }) = s.last_fit() else {
        panic!("{:?}", s.last_fit())
    };
    assert!(
        explanation[0].contains("1 natural, 3 ghost-assisted"),
        "{}",
        explanation[0]
    );
    std::fs::remove_dir_all(&dir).ok();
}

// ---------------- palm-up fitting + per-gesture validation ----------------

#[test]
fn sustained_palm_up_is_the_level_held_for_the_whole_hold_window() {
    let dir = tmp("sustained");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitPalmUp, "palm-up-hold");
    f.take(&mut s, TakeKind::FitNegative, "palm-up-brief");
    f.take(&mut s, TakeKind::FitNegative, "palm-tilt");
    let ids_ = take::list_takes(&dir);
    let v = |i: usize| {
        gesture_lab::fit::sustained_palm_up(&take::load_take(&dir, &ids_[i]).unwrap(), 300.0)
            .0
            .unwrap()
    };
    assert!(v(0) > 0.95, "held palm-up {}", v(0));
    assert!(
        v(1) < 0.9,
        "a 150 ms flash is not held for 300 ms: {}",
        v(1)
    );
    assert!((v(2) - 0.55).abs() < 0.03, "tilt held at ~0.55: {}", v(2));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn palm_up_fit_then_validation_requires_held_out_palm_up_data() {
    let dir = tmp("palmfit");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitPalmUp, "palm-up-hold");
    f.take(&mut s, TakeKind::FitPalmUp, "palm-up-hold");
    f.take(&mut s, TakeKind::FitNegative, "palm-tilt");
    f.take(&mut s, TakeKind::FitNegative, "palm-up-brief");
    f.take(&mut s, TakeKind::FitPinch, "pinch"); // another gesture = negative for palm-up
    s.confirm_labels();
    s.cycle_target();
    assert_eq!(s.target(), "palm_up_hold");
    s.fit();
    let Some(FitOutcome::Candidate {
        changed,
        explanation,
        ..
    }) = s.last_fit()
    else {
        panic!("{:?}", s.last_fit())
    };
    assert_eq!(changed[0].0, ids::PALM_UP_ENTER);
    let enter = changed[0].2;
    assert!(
        (0.6..0.95).contains(&enter),
        "fitted palm-up enter {enter}; {explanation:?}"
    );
    assert!(s.draft_values()[ids::PALM_UP_EXIT] <= enter - 0.02);
    // only palm-up changed vs HEAD: palm-up held-out data is required, pinch data is not enough
    f.take(&mut s, TakeKind::HeldOutPinch, "pinch");
    f.take(&mut s, TakeKind::HeldOutNegative, "near-miss");
    s.confirm_labels();
    s.validate();
    let r = s.last_validation().unwrap().clone();
    assert_eq!(r.required_gestures, vec!["palm_up_hold".to_string()]);
    assert!(
        matches!(&r.verdict, Verdict::InsufficientEvidence(v) if v.iter().any(|x| x.contains("held-out palm_up_hold"))),
        "{:?}",
        r.verdict
    );
    f.take(&mut s, TakeKind::HeldOutPalmUp, "palm-up-hold");
    f.take(&mut s, TakeKind::HeldOutPalmUp, "palm-up-hold");
    f.take(&mut s, TakeKind::HeldOutNegative, "palm-tilt");
    s.confirm_labels();
    s.validate();
    let r = s.last_validation().unwrap().clone();
    // the earlier held-out takes were viewed by this same candidate: still usable
    assert_eq!(r.verdict, Verdict::Passed, "{r:#?}");
    let g = &r.per_gesture["palm_up_hold"];
    assert_eq!((g.positive_takes, g.recalled, g.false_events), (2, 2, 0));
    assert!(
        g.negative_takes >= 3,
        "pinch, near-miss and tilt takes are palm-up negatives"
    );
    s.commit();
    assert_eq!(s.store().head().unwrap(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn conflicting_palm_up_examples_are_reported_not_fitted() {
    let dir = tmp("palmconflict");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitPalmUp, "palm-up-hold");
    f.take(&mut s, TakeKind::FitPalmUp, "palm-tilt"); // "intended" palm-up held only at 0.55
    f.take(&mut s, TakeKind::FitNegative, "palm-tilt");
    s.confirm_labels();
    s.cycle_target();
    s.fit();
    assert!(
        matches!(s.last_fit(), Some(FitOutcome::ConflictingIntents { .. })),
        "{:?}",
        s.last_fit()
    );
    assert_eq!(
        s.draft_values()[ids::PALM_UP_ENTER],
        0.80,
        "draft untouched"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn changed_parameters_without_a_recipe_block_validation() {
    let head = Profile::starter();
    let mut d = head.edit();
    d.set(&ParameterId::new(ids::OPEN_SPREAD_ENTER), 0.09)
        .unwrap();
    d.set(&ParameterId::new(ids::MAX_GAP_MS), 200.0).unwrap();
    let cand = d.validate().unwrap();
    let (g, blocked) = gesture_lab::validate::changed_gestures(&cand, &head);
    // open hand has a (pose-level) recipe since milestone 5; engine settings still have none
    assert_eq!(g, vec!["open_hand".to_string()]);
    assert_eq!(blocked, vec![ids::MAX_GAP_MS.to_string()]);

    // motion thresholds have no lab recipe yet: changing one blocks, in either direction
    let mut d = head.edit();
    d.set(&ParameterId::new(ids::FLICK_MIN_SPEED), 1.5).unwrap();
    let flick = d.validate().unwrap();
    let (g, blocked) = gesture_lab::validate::changed_gestures(&flick, &head);
    assert!(g.is_empty());
    assert_eq!(blocked, vec![ids::FLICK_MIN_SPEED.to_string()]);
    let (_, blocked) = gesture_lab::validate::changed_gestures(&head, &flick);
    assert_eq!(
        blocked,
        vec![ids::FLICK_MIN_SPEED.to_string()],
        "reset to default"
    );
}

// ---------------- time-range labels ----------------
use gesture_lab::ranges;

#[test]
fn suggested_ranges_are_typed_suggestions_until_a_person_confirms_and_trims_them() {
    let dir = tmp("ranges");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitPinch, "pinch-x3");
    s.suggest_ranges();
    let p = s.pending_ranges().unwrap().clone();
    assert_eq!(p.suggested.len(), 3, "{}", p.describe());
    assert!(
        p.suggested.windows(2).all(|w| w[0].end_ns <= w[1].start_ns),
        "non-overlapping"
    );
    let id = take::list_takes(&dir).pop().unwrap();
    let t = take::load_take(&dir, &id).unwrap();
    // each range contains its pinch apex (gap ~9 mm)
    for r in &p.suggested {
        let min = ranges::observed(&t)
            .into_iter()
            .filter(|x| r.contains(x.at().0))
            .filter_map(|x| PoseModel::feature(x, Feature::IndexThumbGap).value.known())
            .fold(1.0f32, f32::min);
        assert!(min < 0.011, "range without a pinch: {min}");
    }
    let a = dataset::latest_annotation(&dir, &id).unwrap();
    assert!(matches!(a.origin, AnnotationOrigin::ModelSuggested { .. }));
    let headers: Vec<_> = take::list_takes(&dir)
        .iter()
        .map(|i| take::load_take(&dir, i).unwrap())
        .map(|t| (t.header, t.seal.inputs_hash))
        .collect();
    assert!(
        dataset::freeze(&dir, &headers)
            .unwrap()
            .manifest()
            .entries
            .is_empty(),
        "suggestions never count"
    );
    // trim the first range start by +100 ms, then confirm
    s.set_range_trim(true, 100.0);
    s.confirm_labels();
    let log = dataset::annotations(&dir, &id);
    let last = log.last().unwrap();
    assert!(matches!(
        last.origin,
        AnnotationOrigin::UserConfirmed { .. }
    ));
    assert_eq!(
        last.intervals[0].start_ns,
        p.suggested[0].start_ns + 100_000_000
    );
    assert_eq!(last.intervals[1], p.suggested[1]);
    assert_eq!(
        last.intended,
        IntendedClass::Gesture {
            gesture: "index_pinch".into(),
            count: 3
        }
    );
    assert!(
        log.iter()
            .any(|a| matches!(a.origin, AnnotationOrigin::ModelSuggested { .. })),
        "suggestion kept in history"
    );
    let total = t.seal.valid_observation_ms;
    let outside = ranges::valid_ms_outside(&t, &last.intervals.iter().collect::<Vec<_>>());
    assert!(outside > 0.0 && outside < total);
    std::fs::remove_dir_all(&dir).ok();
}

fn heldout_basics(s: &mut CalibrationSession, f: &mut Feeder) {
    f.take(s, TakeKind::HeldOutPinch, "pinch");
    f.take(s, TakeKind::HeldOutNegative, "near-miss");
}

#[test]
fn a_multi_episode_take_validates_by_ranges_with_latency() {
    let dir = tmp("rangeval");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    heldout_basics(&mut s, &mut f);
    s.confirm_labels();
    f.take(&mut s, TakeKind::HeldOutPinch, "pinch-x3");
    s.suggest_ranges();
    s.confirm_labels();
    s.validate();
    let r = s.last_validation().unwrap().clone();
    assert_eq!(r.verdict, Verdict::Passed, "{r:#?}");
    let g = &r.per_gesture["index_pinch"];
    assert_eq!(
        (
            g.positive_takes,
            g.recalled,
            g.duplicate_completions,
            g.range_episodes
        ),
        (4, 4, 0, 3)
    );
    assert_eq!(g.latency_ms.len(), 3);
    assert!(
        g.latency_ms.iter().all(|l| (0.0..800.0).contains(l)),
        "{:?}",
        g.latency_ms
    );
    assert!(r.notes.iter().any(|n| n.contains("onset latency")));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn without_ranges_the_same_take_counts_duplicates() {
    let dir = tmp("noranges");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    heldout_basics(&mut s, &mut f);
    f.take(&mut s, TakeKind::HeldOutPinch, "pinch-x3"); // take-level label says ONE pinch
    s.confirm_labels();
    s.validate();
    let r = s.last_validation().unwrap();
    assert!(
        matches!(&r.verdict, Verdict::Failed(v) if v.iter().any(|x| x.contains("duplicate"))),
        "{:?}",
        r.verdict
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn fit_uses_range_segments_and_time_outside_them() {
    let dir = tmp("rangefit");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitPinch, "pinch-x3");
    s.suggest_ranges();
    s.confirm_labels();
    f.take(&mut s, TakeKind::FitNegative, "near-miss");
    s.confirm_labels();
    s.fit();
    let Some(FitOutcome::Candidate { per_take, .. }) = s.last_fit() else {
        panic!("{:?}", s.last_fit())
    };
    assert_eq!(
        per_take
            .iter()
            .filter(|p| p.take_id.contains("#range"))
            .count(),
        3
    );
    assert!(
        per_take
            .iter()
            .any(|p| p.take_id.contains("#outside") && p.class == "negative")
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn every_suggested_range_can_be_trimmed_and_ranges_never_overlap() {
    let dir = tmp("trimall");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitPinch, "pinch-x3");
    s.suggest_ranges();
    let sug = s.pending_ranges().unwrap().suggested.clone();
    s.set_range_trim(true, 50.0); // range 1 start +50
    s.select_next_range();
    s.set_range_trim(false, -120.0); // range 2 end -120
    s.select_next_range();
    s.set_range_trim(true, 80.0); // range 3 start +80
    s.set_range_trim(false, -40.0); // range 3 end -40
    s.select_next_range();
    assert_eq!(s.pending_ranges().unwrap().selected, 0, "wraps around");
    s.confirm_labels();
    let id = take::list_takes(&dir).pop().unwrap();
    let got = dataset::latest_annotation(&dir, &id).unwrap().intervals;
    let ms = 1_000_000u64;
    assert_eq!(got[0].start_ns, sug[0].start_ns + 50 * ms);
    assert_eq!(got[0].end_ns, sug[0].end_ns);
    assert_eq!(got[1].end_ns, sug[1].end_ns - 120 * ms);
    assert_eq!(
        (got[2].start_ns, got[2].end_ns),
        (sug[2].start_ns + 80 * ms, sug[2].end_ns - 40 * ms)
    );
    // a trim that would overlap the previous range is clamped to its end
    let span = (sug[0].start_ns, sug[2].end_ns);
    let clamped = ranges::trim(&sug, &[(0.0, 0.0), (-5000.0, 0.0)], span);
    assert_eq!(clamped[1].start_ns, clamped[0].end_ns);
    assert!(clamped.windows(2).all(|w| w[0].end_ns <= w[1].start_ns));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn concurrent_commits_have_exactly_one_winner_and_head_survives_an_interrupted_writer() {
    let dir = tmp("concurrent-commit");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    record_standard(&mut s, &mut f);
    s.confirm_labels();
    s.validate();
    s.commit();
    assert_eq!(s.store().head().unwrap(), 1);
    // 8 independent writers (separate store handles) race to restore rev 1 on top of HEAD 1
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
    let results: Vec<_> = (0..8)
        .map(|_| {
            let (dir, barrier) = (dir.clone(), barrier.clone());
            std::thread::spawn(move || {
                let mut st = ProfileStore::open(&dir, "taylor-local").unwrap();
                barrier.wait();
                st.commit(1, CommitRequest::RestoreAccepted(1), &fingerprint())
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|h| h.join().unwrap())
        .collect();
    assert_eq!(
        results.iter().filter(|r| r.is_ok()).count(),
        1,
        "{results:?}"
    );
    assert!(
        results
            .iter()
            .filter_map(|r| r.as_ref().err())
            .all(|e| matches!(e, StoreError::RevisionConflict { expected: 1, .. }))
    );
    let store = ProfileStore::open(&dir, "taylor-local").unwrap();
    assert_eq!(store.head().unwrap(), 2);
    assert_eq!(
        store.history().unwrap().len(),
        2,
        "no partial or duplicate revisions"
    );
    // a writer that created revision 2 but stopped before HEAD: HEAD rolls forward, commits continue
    let root = store.root().to_path_buf();
    std::fs::write(root.join("HEAD"), r#"{"revision":1}"#).unwrap();
    assert_eq!(store.head().unwrap(), 2);
    let mut st = ProfileStore::open(&dir, "taylor-local").unwrap();
    assert_eq!(
        st.commit(2, CommitRequest::RestoreAccepted(1), &fingerprint())
            .unwrap()
            .revision,
        3
    );
    let leftovers: Vec<_> = walk(&root)
        .into_iter()
        .filter(|p| p.to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    std::fs::remove_dir_all(&dir).ok();
}

fn walk(d: &std::path::Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(d).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p))
        } else {
            out.push(p)
        }
    }
    out
}

#[test]
fn open_hand_fit_separates_a_half_open_hand_and_validates_on_pose_activations() {
    let dir = tmp("openfit");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitOpenHand, "open-hand");
    f.take(&mut s, TakeKind::FitOpenHand, "open-hand");
    f.take(&mut s, TakeKind::FitNegative, "half-open");
    f.take(&mut s, TakeKind::FitNegative, "rest");
    f.take(&mut s, TakeKind::FitPinch, "pinch"); // another gesture = negative for open hand
    s.confirm_labels();
    s.cycle_target();
    s.cycle_target();
    assert_eq!(s.target(), "open_hand");
    // held-out data first, so the STARTER can be validated against it (first-commit rule)
    f.take(&mut s, TakeKind::HeldOutOpenHand, "open-hand");
    f.take(&mut s, TakeKind::HeldOutOpenHand, "open-hand");
    f.take(&mut s, TakeKind::HeldOutNegative, "half-open");
    s.confirm_labels();
    s.validate();
    let starter = s.last_validation().unwrap().clone();
    assert!(
        starter.required_gestures.contains(&"open_hand".to_string()),
        "{:?}",
        starter.required_gestures
    );
    let g = &starter.per_gesture["open_hand"];
    assert!(
        g.false_events >= 1 && !g.passed,
        "the starter's 80 mm enter opens on a half-open hand: {g:?}"
    );
    // fit: enter between the widest negative (84 mm) and the narrowest open hand (98 mm)
    s.fit();
    let Some(FitOutcome::Candidate {
        changed,
        explanation,
        per_take,
        ..
    }) = s.last_fit()
    else {
        panic!("{:?}", s.last_fit())
    };
    assert_eq!(changed[0].0, ids::OPEN_SPREAD_ENTER);
    let enter = changed[0].2;
    assert!(
        (0.086..0.096).contains(&enter),
        "fitted open-hand enter {enter}; {explanation:?}"
    );
    assert!(s.draft_values()[ids::OPEN_SPREAD_EXIT] <= enter - 0.002);
    assert!(per_take.iter().all(|t| t.peak_spread_m.is_some()));
    // fresh held-out takes (the first ones were viewed by the starter's validation)
    f.take(&mut s, TakeKind::HeldOutOpenHand, "open-hand");
    f.take(&mut s, TakeKind::HeldOutOpenHand, "open-hand");
    f.take(&mut s, TakeKind::HeldOutNegative, "half-open");
    f.take(&mut s, TakeKind::HeldOutNegative, "rest");
    s.confirm_labels();
    s.validate();
    let r = s.last_validation().unwrap().clone();
    assert_eq!(r.required_gestures, vec!["open_hand".to_string()]);
    let g = &r.per_gesture["open_hand"];
    assert!(
        matches!(r.verdict, Verdict::Passed),
        "{:?} {g:?}",
        r.verdict
    );
    assert_eq!(
        (
            g.recalled,
            g.missed,
            g.false_events,
            g.duplicate_completions
        ),
        (2, 0, 0, 0),
        "{g:?}"
    );
    s.commit();
    assert_eq!(s.store().head().unwrap(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn takes_can_be_excluded_deleted_when_unused_and_exported_verified() {
    use gesture_lab::manage;
    let dir = tmp("manage");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitPinch, "pinch");
    f.take(&mut s, TakeKind::FitPinch, "pinch");
    f.take(&mut s, TakeKind::FitNegative, "near-miss");
    f.take(&mut s, TakeKind::FitPinch, "near-miss"); // mislabelled: exclude it
    s.exclude_last("mislabelled");
    s.confirm_labels();
    s.fit();
    let Some(FitOutcome::Candidate { per_take, .. }) = s.last_fit() else {
        panic!("{:?}", s.last_fit())
    };
    let ids = take::list_takes(&dir);
    assert_eq!(ids.len(), 4);
    assert!(
        per_take.iter().all(|t| t.take_id != ids[3]),
        "the excluded take never reaches the fit"
    );
    // a take the fit used cannot be deleted
    f.take(&mut s, TakeKind::FitNegative, "rest");
    s.confirm_labels();
    s.fit();
    let used = take::list_takes(&dir).pop().unwrap();
    assert!(!manage::references(&dir, &used).is_empty());
    s.delete_last();
    assert!(
        take::list_takes(&dir).contains(&used),
        "refused: a report names it"
    );
    // an unused take is really gone: raw data, labels and partition
    f.take(&mut s, TakeKind::FitNegative, "rest");
    let unused = take::list_takes(&dir).pop().unwrap();
    s.delete_last();
    assert!(!take::list_takes(&dir).contains(&unused));
    for sub in ["takes", "annotations", "assignments"] {
        assert!(
            !dir.join(sub).join(&unused).exists(),
            "{sub}/{unused} left behind"
        );
    }
    // the remaining dataset is still consistent: fit and replay still work
    s.fit();
    assert!(matches!(s.last_fit(), Some(FitOutcome::Candidate { .. })));
    // export: every remaining take, labels included, re-verified from the copy
    let dest = manage::export_dir(&dir, "test");
    let m = manage::export_takes(&dir, &dest).unwrap();
    assert_eq!(
        m.takes
            .iter()
            .map(|t| t.take_id.clone())
            .collect::<Vec<_>>(),
        take::list_takes(&dir)
    );
    assert!(m.takes.iter().any(|t| {
        t.latest_label
            .as_deref()
            .is_some_and(|l| l.contains("Exclude"))
    }));
    for t in &m.takes {
        let orig = take::load_take(&dir, &t.take_id).unwrap();
        let copy = take::load_take(&dest, &t.take_id).unwrap();
        assert_eq!(orig.seal.inputs_hash, copy.seal.inputs_hash);
    }
    assert!(
        manage::export_takes(&dir, &dest).is_err(),
        "never overwrites an export"
    );
    // a tampered export is caught by the verification step
    let dest2 = manage::export_dir(&dir, "tampered-source");
    let first = take::list_takes(&dir)[0].clone();
    let inputs = dir.join("takes").join(&first).join("inputs.jsonl");
    let orig = std::fs::read_to_string(&inputs).unwrap();
    std::fs::write(&inputs, orig.replacen("0.", "1.", 1)).unwrap();
    assert!(
        manage::export_takes(&dir, &dest2)
            .unwrap_err()
            .contains("does not verify")
    );
    std::fs::write(&inputs, orig).unwrap();
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn take_cards_mirror_the_review_rows_and_set_target_is_idempotent() {
    use gesture_lab::session::LabelState;
    let dir = tmp("cards");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.take(&mut s, TakeKind::FitPinch, "pinch");
    f.take(&mut s, TakeKind::FitNegative, "near-miss");
    f.take(&mut s, TakeKind::HeldOutPinch, "pinch");
    let cards = s.take_cards();
    let rows = s.review();
    assert_eq!(cards.len(), 3);
    assert_eq!(rows.len(), 3);
    // newest first, same ids as the text rows
    for (c, r) in cards.iter().zip(&rows) {
        assert!(r.starts_with(&c.id), "{r} vs {}", c.id);
    }
    assert!(cards[0].held_out && !cards[0].negative() && cards[0].gesture == "index_pinch");
    assert!(!cards[1].held_out && cards[1].negative());
    assert!(cards.iter().all(|c| c.label == LabelState::Unconfirmed));
    let gap = cards[2].value.expect("the natural pinch has a min gap");
    assert!(gap < 0.02, "pinch min gap {gap}");
    s.confirm_labels();
    assert!(
        s.take_cards()
            .iter()
            .all(|c| c.label == LabelState::Confirmed)
    );
    s.exclude_last("fumbled");
    assert_eq!(s.take_cards()[0].label, LabelState::Excluded);
    assert!(!s.take_cards()[0].counts());
    // choosing a target directly; choosing it again changes nothing (the ghost stays)
    s.cycle_guidance();
    let mode = s.guidance().mode;
    assert_ne!(mode, gesture_lab::guidance::GuidanceMode::Off);
    s.set_target("index_pinch");
    assert_eq!(s.guidance().mode, mode, "same target keeps guidance");
    s.set_target("palm_up_hold");
    assert_eq!(s.target(), "palm_up_hold");
    assert_eq!(
        s.guidance().mode,
        gesture_lab::guidance::GuidanceMode::Off,
        "a new target resets guidance like cycling did"
    );
    std::fs::remove_dir_all(&dir).ok();
}

// ------------------------------- guided flow (milestone 7) -------------------------------

impl Feeder {
    fn guided(&mut self, s: &mut CalibrationSession, near_miss: bool, script_name: &str) {
        s.begin_guided_take(near_miss);
        self.play(s, script_name);
        s.end_guided_take();
    }
}

#[test]
fn guided_flow_splits_at_record_time_fits_itself_and_saves_in_one_step() {
    use gesture_lab::session::{CardVerdict, SaveOutcome};
    let dir = tmp("guided");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    // Save before teaching says what's missing, in words, and saves nothing
    s.save();
    assert!(
        matches!(
            s.save_outcome(),
            Some(SaveOutcome::Problem { more: (2, 1), .. })
        ),
        "{:?}",
        s.save_outcome()
    );
    f.guided(&mut s, false, "pinch");
    f.guided(&mut s, false, "pinch");
    assert!(s.last_fit().is_none(), "no fit before a near-miss exists");
    f.guided(&mut s, true, "near-miss");
    // labels confirmed by intent, fit ran by itself, all three were fit takes
    assert!(
        matches!(s.last_fit(), Some(FitOutcome::Candidate { .. })),
        "{:?}",
        s.last_fit()
    );
    assert_eq!(s.pool_counts(), (2, 1, 0, 0));
    let cards = s.take_cards();
    assert!(
        cards
            .iter()
            .all(|c| c.label == gesture_lab::session::LabelState::Confirmed)
    );
    let ann = dataset::latest_annotation(&dir, &cards[0].full_id).unwrap();
    assert!(ann.reason.contains("recording intent"), "{}", ann.reason);
    assert_eq!(
        s.card_verdict(&cards[0]),
        CardVerdict::Ignored,
        "the near-miss is ignored"
    );
    assert_eq!(s.card_verdict(&cards[1]), CardVerdict::Seen);
    // the next takes become untouched checks (decided before recording) and show no verdict
    s.save();
    assert!(matches!(
        s.save_outcome(),
        Some(SaveOutcome::Problem { more: (2, 1), .. })
    ));
    f.guided(&mut s, false, "pinch");
    f.guided(&mut s, false, "pinch");
    f.guided(&mut s, true, "near-miss");
    assert_eq!(s.pool_counts(), (2, 1, 2, 1));
    assert_eq!(s.card_verdict(&s.take_cards()[0]), CardVerdict::Check);
    // one Save: validated on the checks, committed and activated
    s.save();
    assert_eq!(
        s.save_outcome(),
        Some(&SaveOutcome::Saved { revision: 1 }),
        "{:?}",
        s.messages.last()
    );
    assert_eq!(s.store().active().map(|a| a.revision), Some(1));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_failed_save_retires_its_checks_and_check_takes_cannot_be_discarded_to_rig_it() {
    use gesture_lab::session::{SaveFix, SaveOutcome};
    let dir = tmp("guided-fail");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.guided(&mut s, false, "pinch");
    f.guided(&mut s, false, "pinch");
    f.guided(&mut s, true, "near-miss");
    f.guided(&mut s, false, "pinch");
    f.guided(&mut s, false, "pinch");
    // a "near-miss" check take that is really a pinch: the check must fail on it
    f.guided(&mut s, true, "pinch");
    let bad = s.take_cards()[0].full_id.clone();
    // discarding that check take to dodge the failure is refused
    assert!(!s.discard_take(&bad), "check takes are not discardable");
    s.save();
    let Some(SaveOutcome::Problem {
        headline,
        fix,
        more,
    }) = s.save_outcome().cloned()
    else {
        panic!("{:?}", s.save_outcome())
    };
    assert_eq!(fix, Some(SaveFix::Tighten), "{headline}");
    assert!(
        headline.contains("near-miss") && headline.contains("pinch"),
        "{headline}"
    );
    assert_eq!(more, (2, 1));
    assert_eq!(s.store().head().unwrap_or(0), 0, "nothing saved");
    // its checks were viewed: they are no longer fresh, so new takes become checks again
    assert_eq!(s.pool_counts().2 + s.pool_counts().3, 0);
    f.guided(&mut s, false, "pinch");
    f.guided(&mut s, false, "pinch");
    f.guided(&mut s, true, "near-miss");
    assert_eq!(s.pool_counts(), (2, 1, 2, 1));
    s.save();
    assert!(
        matches!(s.save_outcome(), Some(SaveOutcome::Saved { .. })),
        "{:?}",
        s.save_outcome()
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_manual_nudge_survives_new_takes_until_refit() {
    let dir = tmp("guided-pin");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    f.guided(&mut s, false, "pinch");
    f.guided(&mut s, false, "pinch");
    f.guided(&mut s, true, "near-miss");
    let fitted = s.draft_values()[ids::PINCH_GAP_ENTER];
    s.nudge(ids::PINCH_GAP_ENTER, 0.012);
    assert!(s.pinned());
    f.guided(&mut s, false, "pinch");
    assert_eq!(
        s.draft_values()[ids::PINCH_GAP_ENTER],
        0.012,
        "a new take does not undo the nudge"
    );
    s.refit();
    assert!(!s.pinned());
    assert!((s.draft_values()[ids::PINCH_GAP_ENTER] - fitted).abs() < 0.003);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_draft_preview_engine_follows_the_draft_immediately() {
    let dir = tmp("guided-preview");
    let mut s = session(&dir);
    let mut f = Feeder { t: 0.0, obs: 0 };
    // a held pinch is recognised with the starter draft…
    let pose = synthetic::PoseParams {
        pinch_gap_m: 0.020,
        ..synthetic::PoseParams::RELAXED
    };
    let frame = |s: &mut CalibrationSession, f: &mut Feeder| {
        f.obs += 1;
        f.t += 11.0;
        let i = EngineInput::Observed(synthetic::sample(
            TRACK,
            Side::Right,
            f.obs,
            f.t,
            SpaceEpoch(1),
            pose,
        ));
        s.preview_draft(&[i]).0.unwrap()
    };
    let active = |fr: &RecognitionFrame| {
        fr.latches
            .iter()
            .any(|l| l.pose == ids::INDEX_PINCH && l.latch == PoseLatch::Active)
    };
    let mut last = frame(&mut s, &mut f);
    for _ in 0..5 {
        last = frame(&mut s, &mut f);
    }
    assert!(
        active(&last),
        "20 mm gap pinches under the 25 mm starter enter"
    );
    // …and a nudge to 15 mm turns the same hand off at once
    s.nudge(ids::PINCH_GAP_ENTER, 0.015);
    for _ in 0..5 {
        last = frame(&mut s, &mut f);
    }
    assert!(!active(&last), "the preview uses the nudged draft");
    std::fs::remove_dir_all(&dir).ok();
}
