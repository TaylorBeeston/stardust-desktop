//! M11: pinch intent (click / scroll / drag / right-click) on real still pinches.
//!
//! Runs only with `GESTURE_LAB_REAL_DATA` = colon-separated COPIES of headset data dirs.
//! Every real pinch in those takes is a pinch held still for 2-6 s (the lab's pinch takes), so
//! any scroll or drag it is classified as is a false one. Prints the hand-base drift per hold
//! (`M11 hold …`), then a threshold sweep (`M11 SWEEP …`) through the real `PinchIntent`:
//! false scrolls and false drags on the holds, and the scroll start latency for a deliberate
//! scroll (a synthetic minimum-jerk stroke, not his data: none of his takes scrolls).
use gesture_lab::take;
use glam::Vec3;
use hand_gestures::{Engine, EngineInput, Finger, JointId, PoseLatch, TrajectoryPoint, ids};
use std::collections::BTreeMap;
use std::path::PathBuf;
#[test]
fn pinch_intent_on_real_still_pinches() {
    use hand_ray::{Gesture, IntentSettings, PinchIntent};
    let mut holds: Vec<Vec<(f64, Vec3)>> = Vec::new();
    let Some(dirs) = std::env::var_os("GESTURE_LAB_REAL_DATA") else {
        return;
    };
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
            let mut by: BTreeMap<u64, Vec<(f64, Vec3, Vec3, bool)>> = BTreeMap::new();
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
                let (Some(base), Some(pp)) = (
                    s.joint(JointId::Metacarpal(Finger::Index)).known(),
                    p.pinch_point(),
                ) else {
                    continue;
                };
                by.entry(s.side() as u64).or_default().push((
                    s.at().0 as f64 / 1e6,
                    Vec3::from(base.position.0),
                    Vec3::from(pp),
                    latched,
                ));
            }
            for f in by.values() {
                for i in 1..f.len() {
                    if !f[i].3 || f[i - 1].3 {
                        continue;
                    }
                    let t0 = f[i].0;
                    let b0 = f[i].1;
                    let p0 = f[i].2;
                    let end = f[i..]
                        .iter()
                        .position(|x| !x.3)
                        .map(|k| i + k)
                        .unwrap_or(f.len());
                    let hold = &f[i..end];
                    holds.push(hold.iter().map(|x| (x.0 - t0, x.1)).collect());
                    let maxd = |w: f64, pinch: bool| {
                        hold.iter()
                            .filter(|x| x.0 - t0 <= w)
                            .map(|x| {
                                if pinch {
                                    (x.2 - p0).length()
                                } else {
                                    (x.1 - b0).length()
                                }
                            })
                            .fold(0f32, f32::max)
                            * 1000.0
                    };
                    // speed of base over 60 ms windows
                    let mut vmax = 0f32;
                    let mut vmax_after150 = 0f32;
                    for (k, x) in hold.iter().enumerate() {
                        if let Some(y) = hold[..k].iter().rev().find(|y| x.0 - y.0 >= 60.0) {
                            let v = (x.1 - y.1).length() / ((x.0 - y.0) / 1000.0) as f32;
                            vmax = vmax.max(v);
                            if x.0 - t0 >= 150.0 {
                                vmax_after150 = vmax_after150.max(v);
                            }
                        }
                    }
                    println!(
                        "M11 hold {:.0} ms ({}): base drift mm @150 {:.1} @300 {:.1} @600 {:.1} @1000 {:.1} all {:.1} | pinch-point all {:.1} | base speed max {:.2} m/s (after 150 ms {:.2})",
                        hold.last().unwrap().0 - t0,
                        t.header.intent.gesture,
                        maxd(150.0, false),
                        maxd(300.0, false),
                        maxd(600.0, false),
                        maxd(1000.0, false),
                        maxd(1e9, false),
                        maxd(1e9, true),
                        vmax,
                        vmax_after150
                    );
                }
            }
        }
    }
    println!("M11 holds: {}", holds.len());
    // a deliberate scroll: a 10 cm minimum-jerk stroke over 400 ms starting at the latch
    let stroke = |t: f64| {
        let u = (t / 400.0).clamp(0.0, 1.0) as f32;
        Vec3::Y * 0.10 * (10.0 * u.powi(3) - 15.0 * u.powi(4) + 6.0 * u.powi(5))
    };
    for dz in [0.010f32, 0.015, 0.020, 0.025, 0.030] {
        for v in [0.05f32, 0.08, 0.12, 0.16, 0.20] {
            let s = IntentSettings {
                dead_zone_m: dz,
                min_speed_mps: v,
                ..IntentSettings::default()
            };
            let (mut scroll, mut drag) = (0, 0);
            for h in &holds {
                let mut p = PinchIntent::new(s, 0.0, h[0].1);
                for (t, b) in h.iter().skip(1) {
                    p.step(*t, *b);
                }
                match p.gesture() {
                    Gesture::Scroll => scroll += 1,
                    Gesture::Drag => drag += 1,
                    Gesture::Undecided => {}
                }
            }
            let mut p = PinchIntent::new(s, 0.0, Vec3::ZERO);
            let mut t = 0.0;
            while t < 600.0 && p.gesture() == Gesture::Undecided {
                t += 1000.0 / 72.0;
                p.step(t, stroke(t));
            }
            let lat = p.decided_ms().filter(|_| p.gesture() == Gesture::Scroll);
            println!(
                "M11 SWEEP dead zone {:.0} mm, speed {:.2} m/s: false scroll {}/{} false drag {}/{} | deliberate 10 cm stroke scrolls after {}",
                dz * 1000.0,
                v,
                scroll,
                holds.len(),
                drag,
                holds.len(),
                lat.map_or("never (became a drag or nothing)".into(), |l| format!(
                    "{l:.0} ms"
                ))
            );
        }
    }
}
