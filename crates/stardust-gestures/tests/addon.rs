//! Add-on tests without a server: shared-profile reader rules, hot reload with neutral rearm,
//! source compatibility, and observe-only scope detection. Inputs are SYNTHETIC.

use hand_gestures::synthetic::{self, PoseParams};
use hand_gestures::*;
use stardust_gestures::profile::*;
use stardust_gestures::profile::SharedUpdate;
use stardust_gestures::scope::{GlobalAction, Scope, ScopeDetector, UNRANKED};
use stardust_gestures::RecognizerCore;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const T: TrackKey = TrackKey { stream: StreamId(1), epoch: SourceEpoch(1), hand: HandId(1) };

fn tmp(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("stardust-gestures-test-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("revisions")).unwrap();
    d
}

fn fp(declared: &str) -> SourceFingerprint {
    SourceFingerprint {
        source_family: "suis-hand-via-inputqueue".into(),
        declared_source: Metadata::Reported(declared.into()),
        hardware_model: Metadata::Unavailable,
        tracker_runtime: Metadata::Unavailable,
        firmware: Metadata::Unavailable,
        adapter_build: "build-a".into(),
        joint_schema: "j".into(),
        metric_semantics: vec!["m".into()],
        coordinate_convention: "c".into(),
        time_semantics: "t".into(),
        mount_alignment: Metadata::Unavailable,
    }
}

/// Write revision `r` with pinch enter `enter_m`, validated for `source`, and activate it.
fn publish(dir: &Path, r: u64, enter_m: f64, source: SourceFingerprint) -> String {
    let mut values: BTreeMap<String, f64> = Profile::starter().values().iter().map(|(k, v)| (k.0.clone(), *v)).collect();
    values.insert(ids::PINCH_GAP_ENTER.into(), enter_m);
    values.insert(ids::PINCH_GAP_EXIT.into(), enter_m + 0.01);
    let p = rebuild(&values, r).unwrap();
    let rec = RevisionRecord {
        schema: PROFILE_SCHEMA.into(),
        user_key: "local-user".into(),
        revision: r,
        parent: None,
        kind: RevisionKind::Restore { restored_from: 0 },
        created_unix_ms: 0,
        values,
        definition_hash: p.definition_hash().into(),
        feature_version: FEATURE_ALGORITHM_VERSION.into(),
        engine_version: ENGINE_VERSION.into(),
        source_requirements: source,
    };
    std::fs::write(revision_path(dir, r), serde_json::to_string(&rec).unwrap()).unwrap();
    let act = Activation { schema: ACTIVATION_SCHEMA.into(), revision: r, definition_hash: p.definition_hash().into(), activated_unix_ms: 0, scope: "test".into() };
    std::fs::write(dir.join("ACTIVE"), serde_json::to_string(&act).unwrap()).unwrap();
    p.definition_hash().into()
}

fn feed(core: &mut RecognizerCore, t: &mut f64, n: &mut u64, ms: f64, p: PoseParams) -> Vec<GestureEvent> {
    let mut out = vec![];
    let end = *t + ms;
    while *t < end {
        *n += 1;
        for f in core.push(&[EngineInput::Observed(synthetic::sample(T, Side::Right, *n, *t, SpaceEpoch(1), p))]) {
            out.extend(f.gestures);
        }
        *t += 10.0;
    }
    out
}

#[test]
fn missing_active_means_starter() {
    let dir = tmp("missing");
    let mut c = RecognizerCore::new(dir.clone());
    if let Some(u) = c.shared_mut().check() {
        c.apply(u);
    }
    assert!(matches!(c.status(), ProfileStatus::Starter { .. }));
    assert_eq!(c.profile().definition_hash(), Profile::starter().definition_hash());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn hot_reload_cancels_and_awaits_neutral_under_the_new_revision() {
    let dir = tmp("reload");
    let mut c = RecognizerCore::new(dir.clone());
    c.set_observed(fp("sim SYNTHETIC"));
    let (mut t, mut n) = (0.0, 0);
    feed(&mut c, &mut t, &mut n, 200.0, PoseParams::RELAXED);
    let ev = feed(&mut c, &mut t, &mut n, 100.0, PoseParams::PINCH);
    assert_eq!(ev.iter().filter(|e| e.transition == GestureTransition::Completed).count(), 1);
    let hash = publish(&dir, 4, 0.018, fp("sim SYNTHETIC"));
    let u = c.shared_mut().check().expect("ACTIVE changed");
    let cancelled = c.apply(u);
    assert_eq!(cancelled.iter().map(|e| e.transition).collect::<Vec<_>>(), vec![GestureTransition::Cancelled(Cancellation::ProfileChanged)]);
    assert_eq!(c.status(), &ProfileStatus::Active { revision: 4, definition_hash: hash.clone(), note: None });
    assert!(feed(&mut c, &mut t, &mut n, 200.0, PoseParams::PINCH).is_empty(), "still pinched: no new start");
    feed(&mut c, &mut t, &mut n, 200.0, PoseParams::RELAXED);
    let ev = feed(&mut c, &mut t, &mut n, 50.0, PoseParams::PINCH);
    assert_eq!(ev[0].transition, GestureTransition::Started);
    assert_eq!((ev[0].profile_revision, ev[0].definition_hash.as_str()), (4, hash.as_str()));
    assert!(c.shared_mut().check().is_none(), "unchanged file is not re-applied");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn unusable_file_keeps_current_profile_and_reports() {
    let dir = tmp("corrupt");
    let mut c = RecognizerCore::new(dir.clone());
    c.set_observed(fp("sim"));
    let hash = publish(&dir, 2, 0.02, fp("sim"));
    let u = c.shared_mut().check().unwrap();
    c.apply(u);
    std::fs::write(dir.join("ACTIVE"), b"{not json").unwrap();
    let u = c.shared_mut().check().unwrap();
    c.apply(u);
    assert!(matches!(c.status(), ProfileStatus::Error { keeping, .. } if keeping.contains("rev 2")));
    assert_eq!(c.profile().definition_hash(), hash);
    // tampered revision: values no longer match the recorded hash
    let rev: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(revision_path(&dir, 2)).unwrap()).unwrap();
    let mut rev = rev;
    rev["values"][ids::PALM_UP_HOLD_MS] = serde_json::json!(999.0);
    std::fs::write(revision_path(&dir, 2), rev.to_string()).unwrap();
    let act = Activation { schema: ACTIVATION_SCHEMA.into(), revision: 2, definition_hash: hash.clone(), activated_unix_ms: 1, scope: "x".into() };
    std::fs::write(dir.join("ACTIVE"), serde_json::to_string(&act).unwrap()).unwrap();
    let u = c.shared_mut().check().unwrap();
    c.apply(u);
    assert!(matches!(c.status(), ProfileStatus::Error { reason, .. } if reason.contains("hash")), "{:?}", c.status());
    assert_eq!(c.profile().definition_hash(), hash, "kept the last good profile");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn incompatible_source_falls_back_to_starter_and_build_only_diff_is_noted() {
    let dir = tmp("compat");
    let mut c = RecognizerCore::new(dir.clone());
    publish(&dir, 3, 0.02, fp("gesture-sim-hands SYNTHETIC"));
    let u = c.shared_mut().check().unwrap();
    c.apply(u);
    c.set_observed(fp("Quest via WiVRn"));
    assert!(matches!(c.status(), ProfileStatus::Incompatible { revision: 3, reason } if reason.contains("declared_source")));
    assert_eq!(c.profile().definition_hash(), Profile::starter().definition_hash());
    let mut other_build = fp("gesture-sim-hands SYNTHETIC");
    other_build.adapter_build = "build-b".into();
    c.set_observed(other_build);
    assert!(matches!(c.status(), ProfileStatus::Active { revision: 3, note: Some(n), .. } if n.contains("adapter_build")));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn poll_is_rate_limited() {
    let dir = tmp("rate");
    let mut s = SharedProfile::new(dir.clone());
    let t0 = std::time::Instant::now();
    assert!(s.poll(t0).is_some(), "first poll reports the initial state");
    publish(&dir, 1, 0.02, fp("x"));
    assert!(s.poll(t0 + std::time::Duration::from_millis(100)).is_none(), "within interval: no read");
    assert!(matches!(s.poll(t0 + std::time::Duration::from_millis(600)), Some(SharedUpdate::Activated(_))));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn global_field_needs_an_honouring_method_and_dies_on_a_non_honouring_one() {
    let mut d = ScopeDetector::new(true);
    assert!(matches!(d.scope(), Scope::AppLocal { .. }));
    // stock behaviour on the local field: normal order -> stays local
    assert_eq!(d.local_delivery(7, 0), GlobalAction::None);
    assert!(matches!(d.scope(), Scope::AppLocal { reason } if reason.contains("not honoured")));
    // an honouring method (branch server) -> create global
    assert_eq!(d.local_delivery(9, UNRANKED), GlobalAction::Create);
    assert_eq!(d.scope(), Scope::Global { honoured_by: 1 });
    assert_eq!(d.global_delivery(9, UNRANKED), GlobalAction::None);
    // a client-side method that ignores the marker reaches the global field -> tear down
    assert_eq!(d.global_delivery(7, 2), GlobalAction::TearDown);
    assert!(matches!(d.scope(), Scope::AppLocal { reason } if reason.contains("does not honour")));
    // sticky: no flapping back
    assert_eq!(d.local_delivery(9, UNRANKED), GlobalAction::None);
    // not requested -> never global
    let mut off = ScopeDetector::new(false);
    assert_eq!(off.local_delivery(1, UNRANKED), GlobalAction::None);
    assert!(matches!(off.scope(), Scope::AppLocal { .. }));
}

#[test]
fn compatibility_rules() {
    assert_eq!(compatibility(&fp("a"), &fp("a")), Compatibility::Exact);
    assert!(matches!(compatibility(&fp("a"), &fp("b")), Compatibility::Unsupported(d) if d == vec!["declared_source"]));
    let mut x = fp("a");
    x.declared_source = Metadata::Unavailable;
    assert!(matches!(compatibility(&fp("a"), &x), Compatibility::Unsupported(_)));
}

/// SYNTHETIC tilted-lab data: a world palm-up hand observed in a frame tilted 40° about the
/// view axis. With the stage's up (expressed in that frame) the alignment equals the world
/// value; with the assumed frame +Y it is underestimated enough to miss the 0.80 threshold.
#[test]
fn stage_up_restores_palm_up_alignment_in_a_tilted_frame() {
    use hand_gestures::synthetic;
    let world = synthetic::sample(T, Side::Right, 1, 0.0, SpaceEpoch(1), synthetic::PoseParams::PALM_UP_OPEN);
    let world_align = PoseModel::feature(&world, Feature::PalmUpAlignment).value.known().unwrap();
    let tilt = glam::Quat::from_rotation_z(40f32.to_radians());
    let to_frame = tilt.inverse(); // world -> tilted lab frame
    let rotated = |up: Availability<(UnitVector, UpSource)>| {
        let mut b = HandSample::builder(T, Side::Right, ObservationId(1), SampleTime(0), SpaceEpoch(1), synthetic::provenance());
        for (id, j) in world.joints() {
            let j = j.known().unwrap();
            let p = to_frame * glam::Vec3::from(j.position.0);
            let o = to_frame * glam::Quat::from_array(j.orientation.0);
            b = b.joint(id, Availability::Known(Joint { position: Point3(p.to_array()), orientation: Rotation(o.to_array()), radius: j.radius }));
        }
        b.up(up).build().unwrap()
    };
    let stage_up = (to_frame * glam::Vec3::Y).to_array();
    let with_stage = rotated(Availability::Known((UnitVector::new(stage_up).unwrap(), UpSource::StageReference)));
    let assumed = rotated(Availability::Known((UnitVector::new([0.0, 1.0, 0.0]).unwrap(), UpSource::AssumedSpaceConvention)));
    let fs = PoseModel::feature(&with_stage, Feature::PalmUpAlignment);
    let fa = PoseModel::feature(&assumed, Feature::PalmUpAlignment);
    assert!((fs.value.known().unwrap() - world_align).abs() < 1e-4, "stage up restores {world_align}");
    assert!(fa.value.known().unwrap() < 0.80, "assumed up underestimates: {:?}", fa.value);
    assert!(matches!(fs.origin, MetricOrigin::GeometryWithContext { up: UpSource::StageReference, .. }));
    assert!(matches!(fa.origin, MetricOrigin::GeometryWithContext { up: UpSource::AssumedSpaceConvention, .. }));
}
