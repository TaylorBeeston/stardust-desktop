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
        assert_eq!(
            p.definition_hash(),
            r.definition_hash,
            "revision {}",
            r.revision
        );
    }
    store.load_head_profile().unwrap();
    let mut n = 0;
    for id in take::list_takes(&dir) {
        let t = take::load_take(&dir, &id).unwrap();
        let c = gesture_lab::replay::compare_with_live(&t).unwrap();
        assert!(c.equal, "{id}: {:?}", c.first_difference);
        n += 1;
    }
    println!(
        "M8 HASHES: {} revisions and {n} takes unchanged",
        history.len()
    );
}

/// Milestone 8: run the motion primitives over every real take (with the profile each take was
/// recorded under) and count what fires during ordinary use. None of these takes was meant
/// to contain a flick, a roll, a swipe or a circle, so every such event is a false fire. Prints
/// one `M8 …` line per measure; the numbers go into STATUS.md and report.md.
#[test]
fn motion_false_fires_on_real_takes() {
    use hand_gestures::motion::{
        CircleAccumulator, Experiments, SwipeClutch, Trajectory, TrajectoryPoint, angle_about,
        twist_about,
    };
    use hand_gestures::{
        ContinuousPhase, Engine, EngineInput, MotionEngine, MotionEvent, MotionKind, PoseLatch, ids,
    };
    let Some(dir) = data() else { return };
    let variants: [(&str, Option<SwipeClutch>); 4] = [
        ("default (no experiments)", None),
        ("swipe, no clutch", Some(SwipeClutch::None)),
        (
            "swipe, palm-leading 0.5",
            Some(SwipeClutch::PalmLeading(0.5)),
        ),
        ("swipe, pinch", Some(SwipeClutch::Pinch)),
    ];
    let mut minutes = 0.0f64;
    let mut pinch_minutes = 0.0f64;
    // per variant: [drag began, flick, roll began, swipe, circle began], all takes / pinch takes
    let mut counts = vec![([0usize; 5], [0usize; 5]); variants.len()];
    let mut release_speeds: Vec<f32> = Vec::new();
    let mut peak_rolls: Vec<f32> = Vec::new();
    let (mut grab_ms, mut point_ms, mut pinch_ms) = (0.0f64, 0.0f64, 0.0f64);
    let mut grab_cancels = 0usize;
    let (mut virt_begins_gated, mut virt_begins_any) = (0usize, 0usize);
    let mut releases = 0usize;
    for id in take::list_takes(&dir) {
        let t = take::load_take(&dir, &id).unwrap();
        let profile =
            gesture_lab::replay::profile_of(&t.header.profile_values, t.header.profile_revision)
                .unwrap();
        let is_pinch = t.header.intent.gesture == "index_pinch";
        let obs: Vec<&hand_gestures::HandSample> = t
            .inputs
            .iter()
            .filter_map(|i| match i {
                EngineInput::Observed(s) => Some(s),
                _ => None,
            })
            .collect();
        let span = match (obs.first(), obs.last()) {
            (Some(a), Some(b)) => (b.at().0 - a.at().0) as f64 / 6e10,
            _ => 0.0,
        };
        minutes += span;
        if is_pinch {
            pinch_minutes += span;
        }
        for (vi, (_, swipe)) in variants.iter().enumerate() {
            let mut e = Engine::new(profile.clone());
            let mut m = MotionEngine::new(&profile).with_experiments(Experiments {
                swipe: *swipe,
                anchored_circle: true,
            });
            let mut held_since = None;
            let mut roll_peak = 0f32;
            let mut roll_total = 0f32;
            let mut last_rot = None;
            let mut traj = Trajectory::new();
            let mut prev_pinch = PoseLatch::Inactive;
            let mut last_at = None;
            // the virtual anchor: this take's mean palm position, axis up, reference +X
            let palms: Vec<[f32; 3]> = obs
                .iter()
                .filter_map(|s| TrajectoryPoint::from_sample(s).palm_position())
                .collect();
            let n = palms.len().max(1) as f32;
            let mean = [0, 1, 2].map(|k| palms.iter().map(|p| p[k]).sum::<f32>() / n);
            let st = profile.motion();
            let mut acc_gated =
                CircleAccumulator::new(st.circle_start_rad, st.circle_start_window_ms);
            let mut acc_any =
                CircleAccumulator::new(st.circle_start_rad, st.circle_start_window_ms);
            let mut pointing = false;
            for input in &t.inputs {
                let f = e.push(input.clone()).unwrap();
                for ev in m.push(input, &f) {
                    let k = match &ev {
                        MotionEvent::Continuous(c) if c.phase == ContinuousPhase::Began => {
                            match c.kind {
                                MotionKind::PinchDrag => Some(0),
                                MotionKind::PinchRoll => Some(2),
                                MotionKind::AnchoredCircle => Some(4),
                                _ => None,
                            }
                        }
                        MotionEvent::Continuous(c)
                            if vi == 0
                                && matches!(
                                    c.phase,
                                    ContinuousPhase::Cancelled(
                                        hand_gestures::MotionCancel::Suppressed(_)
                                    )
                                ) =>
                        {
                            grab_cancels += 1;
                            None
                        }
                        MotionEvent::Discrete(d) => match d.kind {
                            MotionKind::PinchFlick => Some(1),
                            MotionKind::Swipe => Some(3),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some(k) = k {
                        counts[vi].0[k] += 1;
                        if is_pinch {
                            counts[vi].1[k] += 1;
                        }
                    }
                }
                // ---- the raw measures, once (default variant) ----
                let EngineInput::Observed(s) = input else {
                    continue;
                };
                if vi != 0 {
                    continue;
                }
                let p = TrajectoryPoint::from_sample(s);
                traj.push(p, s.space(), st.max_gap_ms);
                let dt = last_at
                    .map(|l: hand_gestures::SampleTime| (s.at().0 - l.0) as f64 / 1e6)
                    .unwrap_or(0.0);
                last_at = Some(s.at());
                let pinch = f
                    .latches
                    .iter()
                    .find(|l| l.track == s.track() && l.pose == ids::INDEX_PINCH)
                    .map(|l| l.latch)
                    .unwrap_or(PoseLatch::Inactive);
                if pinch == PoseLatch::Active {
                    pinch_ms += dt;
                }
                if p.curl().is_some_and(|c| c <= st.grab_curl_m) {
                    grab_ms += dt;
                }
                if let Some(l) = p.index_lead() {
                    pointing = if pointing {
                        l >= st.point_lead_m * 0.7
                    } else {
                        l >= st.point_lead_m
                    };
                }
                if pointing {
                    point_ms += dt;
                }
                // roll while pinched (independent of the clutch's re-arm rule)
                match (prev_pinch, pinch) {
                    (PoseLatch::Inactive, PoseLatch::Active) => {
                        held_since = Some(s.at());
                        roll_total = 0.0;
                        last_rot = p.palm.map(|q| q.orientation);
                    }
                    (PoseLatch::Active, PoseLatch::Active) => {
                        if let (Some(prev), Some(q), Some(axis)) =
                            (last_rot, p.palm, p.distal_axis())
                        {
                            roll_total += twist_about(prev, q.orientation, axis);
                            roll_peak = roll_peak.max(roll_total.abs());
                            last_rot = Some(q.orientation);
                        }
                    }
                    (PoseLatch::Active, PoseLatch::Inactive) => {
                        releases += 1;
                        if let Some(v) = traj.velocity(st.flick_window_ms, |q| q.palm_position()) {
                            release_speeds.push((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt());
                        }
                        if held_since.is_some() {
                            peak_rolls.push(roll_peak);
                        }
                        roll_peak = 0.0;
                        held_since = None;
                    }
                    _ => {}
                }
                prev_pinch = pinch;
                if !pointing {
                    // the gated accumulator restarts whenever the point gate drops
                    acc_gated =
                        CircleAccumulator::new(st.circle_start_rad, st.circle_start_window_ms);
                }
                if let Some(tip) = p.index_tip
                    && let Some((a, r, _)) =
                        angle_about(mean, [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], tip)
                    && r >= st.circle_min_radius_m
                    && r <= st.circle_max_radius_m
                {
                    if acc_any.push(s.at(), a).began_now {
                        virt_begins_any += 1;
                    }
                    if pointing && acc_gated.push(s.at(), a).began_now {
                        virt_begins_gated += 1;
                    }
                }
            }
        }
    }
    let ub = |n: usize, min: f64| {
        if n == 0 {
            format!("0 (95% upper bound {:.2}/min)", 3.0 / min)
        } else {
            format!("{n} ({:.2}/min)", n as f64 / min)
        }
    };
    println!(
        "M8 data: {:.2} min of takes ({:.2} min on pinch takes), 23 takes, right hand only",
        minutes, pinch_minutes
    );
    for (vi, (name, _)) in variants.iter().enumerate() {
        let (all, pinch) = counts[vi];
        println!(
            "M8 {name}: drag began {} (pinch takes {}), flick {} (pinch takes {}), roll began {} (pinch takes {}), swipe {}, two-hand circle began {}",
            all[0],
            pinch[0],
            ub(all[1], minutes),
            pinch[1],
            ub(all[2], minutes),
            pinch[2],
            ub(all[3], minutes),
            all[4]
        );
    }
    release_speeds.sort_by(|a, b| a.partial_cmp(b).unwrap());
    peak_rolls.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pct = |v: &[f32], q: f32| {
        v.get(((v.len() as f32 - 1.0) * q).round() as usize)
            .copied()
            .unwrap_or(f32::NAN)
    };
    println!(
        "M8 pinch releases: {releases} observed; palm speed at release (m/s) p50 {:.2} p90 {:.2} max {:.2} (flick needs ≥ {:.2})",
        pct(&release_speeds, 0.5),
        pct(&release_speeds, 0.9),
        pct(&release_speeds, 1.0),
        hand_gestures::Profile::starter()
            .motion()
            .flick_min_speed_mps
    );
    println!(
        "M8 peak |roll| per pinch (deg): p50 {:.1} p90 {:.1} max {:.1} (roll begins at {:.0})",
        pct(&peak_rolls, 0.5).to_degrees(),
        pct(&peak_rolls, 0.9).to_degrees(),
        pct(&peak_rolls, 1.0).to_degrees(),
        hand_gestures::Profile::starter()
            .motion()
            .roll_start_rad
            .to_degrees()
    );
    println!(
        "M8 gates: pinch latched {:.1} s, grab (fist) {:.1} s, point {:.1} s of {:.1} s; grab/poke cancels of a live pinch primitive: {grab_cancels}",
        pinch_ms / 1e3,
        grab_ms / 1e3,
        point_ms / 1e3,
        minutes * 60.0
    );
    println!(
        "M8 single-hand circle around a virtual anchor (take's mean palm, axis up): began {} with the point gate, {} ungated",
        ub(virt_begins_gated, minutes),
        ub(virt_begins_any, minutes)
    );
}

/// M10b: how far the hand ray swings while a pinch closes, on the real takes, before and after
/// the aim stabilisation. The takes have no head pose: the head is assumed at the lab root
/// (`HeadPose::ASSUMED`), so the shoulder is a fixed point. "Aim" is the ray 300 ms (and
/// 250 ms) before the pinch latches, with the fingers still open; the error is the angle
/// between the ray the target gets and that aim, at the press and 100 / 200 ms into the hold.
/// Prints `M10B …` lines (p50 / max over the pinches).
#[test]
fn ray_aim_shift_at_real_pinch_onsets() {
    use glam::Vec3;
    use hand_gestures::{Finger, JointId, PoseLatch, ids};
    use hand_ray::{
        FrameIn, HandGeom, HeadPose, Hit, Ray, RayController, RayMode, RaySmoother, Settings,
        lookback_ms_for, ray_for, shoulder,
    };
    let Some(dir) = data() else { return };
    let head = HeadPose::ASSUMED;
    // per pinch: (t ms relative to the latch, geometry)
    let mut pinches: Vec<Vec<(f64, HandGeom)>> = Vec::new();
    for id in take::list_takes(&dir) {
        let t = take::load_take(&dir, &id).unwrap();
        let profile =
            gesture_lab::replay::profile_of(&t.header.profile_values, t.header.profile_revision)
                .unwrap();
        let mut e = hand_gestures::Engine::new(profile);
        let mut series: Vec<(f64, HandGeom, PoseLatch)> = Vec::new();
        for input in &t.inputs {
            let f = e.push(input.clone()).unwrap();
            let hand_gestures::EngineInput::Observed(s) = input else {
                continue;
            };
            let latch = f
                .latches
                .iter()
                .find(|l| l.track == s.track() && l.pose == ids::INDEX_PINCH)
                .map(|l| l.latch)
                .unwrap_or(PoseLatch::Inactive);
            let p = hand_gestures::TrajectoryPoint::from_sample(s);
            let root = s.joint(JointId::Metacarpal(Finger::Index)).known();
            let (Some(pinch), Some(palm), Some(n), Some(root)) =
                (p.pinch_point(), p.palm_position(), p.palm_normal(), root)
            else {
                continue;
            };
            let g = HandGeom {
                right: s.side() == hand_gestures::Side::Right,
                pinch: Vec3::from(pinch),
                aim_root: Vec3::from(root.position.0),
                palm: Vec3::from(palm),
                palm_normal: Vec3::from(n),
                anchor: None,
            };
            series.push((s.at().0 as f64 / 1e6, g, latch));
        }
        for i in 1..series.len() {
            if series[i].2 == PoseLatch::Active && series[i - 1].2 != PoseLatch::Active {
                let t0 = series[i].0;
                pinches.push(
                    series
                        .iter()
                        .filter(|x| x.0 >= t0 - 600.0 && x.0 <= t0 + 300.0)
                        .map(|x| (x.0 - t0, x.1))
                        .collect(),
                );
            }
        }
    }
    // the old shoulder ray: shoulder → pinch point (M10)
    let old_shoulder = |g: &HandGeom| {
        let v = g.pinch - shoulder(&head, g.right);
        Ray {
            origin: g.pinch,
            dir: v.normalize(),
        }
    };
    let deg = |a: &Ray, b: &Ray| a.angle_to(b).to_degrees();
    let stat = |mut v: Vec<f32>| {
        v.retain(|x| x.is_finite());
        v.sort_by(|a, b| a.total_cmp(b));
        (
            v.get(v.len() / 2).copied().unwrap_or(f32::NAN),
            v.last().copied().unwrap_or(f32::NAN),
            v.len(),
        )
    };
    // the ray the target gets, frame by frame, from the real controller (one target always
    // under the ray, so every press locks): published ray at each sample
    let published = |p: &[(f64, HandGeom)],
                     raw: &dyn Fn(&HandGeom) -> Option<Ray>,
                     lookback: f64,
                     smooth: bool| {
        let mut c = RayController::new(Settings {
            lookback_ms: lookback,
            // the M10b correction (off since M13)
            freeze_on_onset: true,
            ..Settings::default()
        });
        let mut sm = RaySmoother::default();
        let mut last = None;
        p.iter()
            .map(|(t, g)| {
                let r = raw(g).map(|r| {
                    let dt = last.map_or(0.0, |l: f64| ((t - l) / 1000.0) as f32);
                    if smooth { sm.push(r, dt) } else { r }
                });
                last = Some(*t);
                let out = c.step(FrameIn {
                    at_ms: *t,
                    tracked: true,
                    held: *t >= 0.0,
                    suppressed: false,
                    near: false,
                    armed: true,
                    onset: None,
                    ray: r,
                    ranked: vec![Hit {
                        target: 1,
                        min_distance: -0.05,
                        deepest: 1.5,
                    }],
                    base: None,
                    gap: None,
                });
                (*t, out.ray)
            })
            .collect::<Vec<_>>()
    };
    let at = |v: &[(f64, Option<Ray>)], t: f64| v.iter().rev().find(|x| x.0 <= t).and_then(|x| x.1);
    let report = |name: &str,
                  raw: &dyn Fn(&HandGeom) -> Option<Ray>,
                  lookback: f64,
                  smooth: bool| {
        for refw in [300.0, 250.0] {
            let mut cols: [Vec<f32>; 3] = Default::default();
            for p in &pinches {
                let pubs = published(p, raw, lookback, smooth);
                // the aim: the raw ray with the fingers still open
                let Some(aim) = p
                    .iter()
                    .rev()
                    .find(|x| x.0 <= -refw)
                    .and_then(|x| raw(&x.1))
                else {
                    continue;
                };
                for (k, t) in [0.0, 100.0, 200.0].into_iter().enumerate() {
                    cols[k].push(at(&pubs, t).map(|r| deg(&r, &aim)).unwrap_or(f32::NAN));
                }
            }
            let [a, b, c] = cols.map(stat);
            println!(
                "M10B {name}: aim error vs ray {refw:.0} ms before the latch (deg, p50/max, n={}): at press {:.1}/{:.1}, +100 ms {:.1}/{:.1}, +200 ms {:.1}/{:.1}",
                a.2, a.0, a.1, b.0, b.1, c.0, c.1
            );
        }
    };
    println!("M10B pinches: {}", pinches.len());
    let new_shoulder = |g: &HandGeom| ray_for(RayMode::ShoulderPinch, g, &head);
    let palm = |g: &HandGeom| ray_for(RayMode::Palm, g, &head);
    report(
        "shoulder BEFORE (pinch point, 60 ms, no correction)",
        &|g| Some(old_shoulder(g)),
        0.0,
        false,
    );
    report(
        "shoulder AFTER (hand base, 200 ms + correction)",
        &new_shoulder,
        lookback_ms_for(RayMode::ShoulderPinch),
        false,
    );
    report(
        "shoulder AFTER + one-euro",
        &new_shoulder,
        lookback_ms_for(RayMode::ShoulderPinch),
        true,
    );
    for lb in [60.0, 100.0, 150.0, 200.0, 250.0] {
        report(
            &format!("shoulder sweep look-back {lb:.0} ms + one-euro"),
            &new_shoulder,
            lb,
            true,
        );
    }
    report("palm BEFORE (60 ms, no correction)", &palm, 0.0, false);
    report(
        "palm AFTER (200 ms + correction)",
        &palm,
        lookback_ms_for(RayMode::Palm),
        false,
    );
    report(
        "palm AFTER + one-euro",
        &palm,
        lookback_ms_for(RayMode::Palm),
        true,
    );
}
