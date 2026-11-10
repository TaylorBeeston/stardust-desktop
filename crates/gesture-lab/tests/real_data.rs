//! Real-hand evidence: runs only when `GESTURE_LAB_REAL_DATA` points at a COPY of a headset
//! session's data dir (never committed; personal hand data). Skips otherwise.

use gesture_lab::{dataset, fit, ranges, take};
use std::path::PathBuf;

fn data() -> Option<PathBuf> {
    std::env::var_os("GESTURE_LAB_REAL_DATA").map(PathBuf::from)
}

#[test]
fn print_real_take_features() {
    let Some(dir) = data() else { return };
    for id in take::list_takes(&dir) {
        let t = take::load_take(&dir, &id).unwrap();
        let g = fit::gap_summary(&t, "");
        let palm = fit::sustained_palm_up(&t, 300.0).0;
        let spread = fit::peak_spread_of(&ranges::observed(&t)).0;
        let part = dataset::latest_assignment(&dir, &id).map(|a| a.partition);
        println!(
            "{id} {:<12} {:?} min_gap={:?} palm_up={:?} peak_spread={:?} live={}",
            t.header.intent.gesture,
            part,
            g.min_gap_m.map(|v| (v * 1e4).round() / 10.0),
            palm.map(|v| (v * 100.0).round() / 100.0),
            spread.map(|v| (v * 1e4).round() / 10.0),
            t.live_events.len()
        );
    }
}

/// Candidate open-hand measures that don't scale with finger length: index–little tip span
/// and the summed angle between adjacent finger directions (from the proximal joint).
#[test]
fn print_open_hand_candidates() {
    use hand_gestures::{Finger, JointId};
    let Some(dir) = data() else { return };
    let p = |s: &hand_gestures::HandSample, j: JointId| {
        s.joint(j).known().map(|j| glam::Vec3::from(j.position.0))
    };
    for id in take::list_takes(&dir) {
        let t = take::load_take(&dir, &id).unwrap();
        let obs = ranges::observed(&t);
        let (mut span, mut fan) = (0f32, 0f32);
        for s in &obs {
            if let (Some(a), Some(b)) = (
                p(s, JointId::Tip(Finger::Index)),
                p(s, JointId::Tip(Finger::Little)),
            ) {
                span = span.max(a.distance(b));
            }
            let dirs: Option<Vec<glam::Vec3>> =
                [Finger::Index, Finger::Middle, Finger::Ring, Finger::Little]
                    .iter()
                    .map(|f| {
                        Some((p(s, JointId::Tip(*f))? - p(s, JointId::Proximal(*f))?).normalize())
                    })
                    .collect();
            if let Some(d) = dirs {
                let a: f32 = d
                    .windows(2)
                    .map(|w| w[0].angle_between(w[1]).to_degrees())
                    .sum();
                fan = fan.max(a);
            }
        }
        println!(
            "{id} {:<12} index-little span max {:.1} mm, finger fan max {:.0} deg",
            t.header.intent.gesture,
            span * 1e3,
            fan
        );
    }
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let p = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &p);
        } else {
            std::fs::copy(e.path(), p).unwrap();
        }
    }
}

/// The guided flow's logic on the real session: what Save would say for each gesture.
#[test]
fn guided_save_on_the_real_session_refuses_in_plain_words_where_the_old_flow_passed_silently() {
    use gesture_lab::session::{CalibrationSession, SaveOutcome};
    let Some(src) = data() else { return };
    let dir = std::env::temp_dir().join(format!("gesture-lab-real-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&src, &dir);
    let first = take::list_takes(&dir)[0].clone();
    let source = take::load_take(&dir, &first).unwrap().header.source;
    let mut s = CalibrationSession::open(&dir, "local-user", "real-data-test", source).unwrap();
    let mut said = vec![];
    for target in ["index_pinch", "palm_up_hold", "open_hand"] {
        s.set_target(target);
        let counts = s.pool_counts();
        s.save();
        let o = s.save_outcome().cloned();
        println!(
            "{target}: pools (fit pos, fit neg, fresh check pos, fresh check neg) = {counts:?}; save = {o:?}"
        );
        said.push((target, counts, o));
    }
    // nothing new was saved: the session's checks were all used by its own validations
    assert!(
        said.iter()
            .all(|(_, _, o)| matches!(o, Some(SaveOutcome::Problem { .. })))
    );
    // open hand: the old flow "passed" without ever fitting it (Measured in lab.log 19:44:18);
    // the guided Save names the actual problem instead
    let (_, _, open) = &said[2];
    let Some(SaveOutcome::Problem { headline, .. }) = open else {
        unreachable!()
    };
    assert!(headline.contains("look the same"), "{headline}");
    assert_eq!(s.store().head().unwrap(), 2, "head unchanged");
    std::fs::remove_dir_all(&dir).ok();
}

/// Milestone 8 added `motion.*` parameters. Every stored revision and every recorded take of
/// the real session must still rebuild to its recorded definition hash, and every take must
/// still replay to exactly its live event log.
#[test]
fn real_revisions_and_takes_keep_their_hashes_after_motion_parameters() {
    let Some(dir) = data() else { return };
    let store = gesture_lab::store::ProfileStore::open(&dir, "local-user").unwrap();
    let history = store.history().unwrap();
    assert!(!history.is_empty(), "the real session committed revisions");
    for r in &history {
        let p = gesture_lab::replay::profile_of(&r.values, r.revision).unwrap();
        assert_eq!(p.definition_hash(), r.definition_hash, "revision {}", r.revision);
    }
    store.load_head_profile().unwrap();
    let mut n = 0;
    for id in take::list_takes(&dir) {
        let t = take::load_take(&dir, &id).unwrap();
        let c = gesture_lab::replay::compare_with_live(&t).unwrap();
        assert!(c.equal, "{id}: {:?}", c.first_difference);
        n += 1;
    }
    println!("M8 HASHES: {} revisions and {n} takes unchanged", history.len());
}
