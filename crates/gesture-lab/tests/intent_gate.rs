//! M10b intent-gate options on real takes (runs only with `GESTURE_LAB_REAL_DATA`, a
//! colon-separated list of COPIES of headset data dirs). Negatives: every frame of the takes
//! not meant to contain a pinch (rest, near-miss, ordinary movement, palm up, open hand).
//! Positives: each real pinch latch in the pinch takes. The takes carry no head pose, so only
//! head-independent conditions are simulated (palm facing, thumb-index gap, fist, pinch-point
//! speed, dwell). Prints `GATE OPTION …` lines: false arms per minute on the negatives and
//! how many real pinches the gate had armed at the latch.
#![allow(
    clippy::type_complexity,
    clippy::collapsible_if,
    reason = "a measurement script: per-hand frame series kept inline"
)]

use gesture_lab::take;
use hand_gestures::{Engine, EngineInput, Finger, JointId, PoseLatch, TrajectoryPoint, ids};
use std::path::PathBuf;
type V = [f32; 3];
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn len(a: V) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn pct(v: &mut [f32], q: f32) -> f32 {
    v.sort_by(|a, b| a.total_cmp(b));
    if v.is_empty() {
        f32::NAN
    } else {
        v[((v.len() - 1) as f32 * q) as usize]
    }
}
#[test]
fn intent_gate_options_on_real_takes() {
    let Some(dirs) =
        std::env::var_os("GESTURE_LAB_REAL_DATA").map(|v| v.to_string_lossy().to_string())
    else {
        return;
    };
    // per frame: (take is pinch?, ms rel to nearest latch or None, features)
    let mut series: Vec<(bool, Vec<(f64, [f32; 6], bool)>)> = vec![];
    let mut neg: Vec<[f32; 6]> = vec![];
    let mut pos: Vec<[f32; 6]> = vec![];
    let mut neg_minutes = 0.0f64;
    for dir in dirs.split(':') {
        let dir = PathBuf::from(dir);
        for id in take::list_takes(&dir) {
            let t = take::load_take(&dir, &id).unwrap();
            let profile = gesture_lab::replay::profile_of(
                &t.header.profile_values,
                t.header.profile_revision,
            )
            .unwrap();
            let pinch_take = t.header.intent.gesture == "index_pinch";
            let mut e = Engine::new(profile);
            let mut by: std::collections::BTreeMap<u64, Vec<(f64, [f32; 6], bool)>> =
                Default::default();
            for input in &t.inputs {
                let f = e.push(input.clone()).unwrap();
                let EngineInput::Observed(s) = input else {
                    continue;
                };
                let latch = f
                    .latches
                    .iter()
                    .find(|l| l.track == s.track() && l.pose == ids::INDEX_PINCH)
                    .map(|l| l.latch == PoseLatch::Active)
                    .unwrap_or(false);
                let p = TrajectoryPoint::from_sample(s);
                let (Some(pp), Some(n), Some(curl)) = (p.pinch_point(), p.palm_normal(), p.curl())
                else {
                    continue;
                };
                let gap = p
                    .thumb_tip
                    .zip(p.index_tip)
                    .map(|(a, b)| len(sub(a, b)))
                    .unwrap();
                let root = s
                    .joint(JointId::Metacarpal(Finger::Index))
                    .known()
                    .map(|j| j.position.0)
                    .unwrap();
                // head assumed at the lab root, looking -Z

                let sh = [
                    if s.side() == hand_gestures::Side::Right {
                        0.17
                    } else {
                        -0.17
                    },
                    -0.20,
                    0.05,
                ];
                let d = sub(root, sh);
                let l = len(d);
                let d = [d[0] / l, d[1] / l, d[2] / l];
                by.entry(s.side() as u64).or_default().push((
                    s.at().0 as f64 / 1e6,
                    [pp[0], pp[1], pp[2], -n[2], gap, curl],
                    latch,
                ));
                let _ = d;
            }
            for (side, rows) in by {
                series.push((pinch_take, rows.clone()));
                let latches: Vec<f64> = rows
                    .windows(2)
                    .filter(|w| w[1].2 && !w[0].2)
                    .map(|w| w[1].0)
                    .collect();
                let hz = rows.len() as f64
                    / ((rows.last().map(|r| r.0).unwrap_or(0.0)
                        - rows.first().map(|r| r.0).unwrap_or(0.0))
                        / 1000.0);
                println!(
                    "GATE take {} {} side {side} latches {} frames {} ~{:.0} Hz",
                    dir.display().to_string().rsplit('/').next().unwrap(),
                    t.header.intent.gesture,
                    latches.len(),
                    rows.len(),
                    hz
                );
                if let (Some(a), Some(b)) = (rows.first(), rows.last()) {
                    if !pinch_take {
                        neg_minutes += (b.0 - a.0) / 60000.0;
                    }
                }
                for r in &rows {
                    let near = latches.iter().any(|l| r.0 >= l - 300.0 && r.0 <= *l);
                    if pinch_take && near {
                        pos.push(r.1);
                    } else if !pinch_take {
                        neg.push(r.1);
                    }
                }
            }
        }
    }
    println!(
        "GATE pos frames {} (last 300 ms before each latch in pinch takes), neg frames {} ({:.2} min, non-pinch takes)",
        pos.len(),
        neg.len(),
        neg_minutes
    );
    // gate simulation: (name, enter, exit, dwell ms)
    struct G {
        name: &'static str,
        palm_min: f32,
        palm_exit: f32,
        gap: (f32, f32),
        gap_exit: f32,
        speed: f32,
        speed_exit: f32,
        dwell: f64,
    }
    let gates = [
        G {
            name: "A pre-pinch hold (palm>=0, gap 15-85 mm, steady<0.30 m/s, 200 ms)",
            palm_min: 0.0,
            palm_exit: -0.2,
            gap: (0.015, 0.085),
            gap_exit: 0.10,
            speed: 0.30,
            speed_exit: 0.8,
            dwell: 200.0,
        },
        G {
            name: "B posture only (palm>=0.2, steady<0.20 m/s, 250 ms)",
            palm_min: 0.2,
            palm_exit: 0.0,
            gap: (0.0, 1.0),
            gap_exit: 1.0,
            speed: 0.20,
            speed_exit: 0.6,
            dwell: 250.0,
        },
        G {
            name: "D loose visual gate (palm>=-0.3, not fist, steady<0.5 m/s, 150 ms)",
            palm_min: -0.3,
            palm_exit: -0.5,
            gap: (0.0, 1.0),
            gap_exit: 1.0,
            speed: 0.5,
            speed_exit: 1.2,
            dwell: 150.0,
        },
        G {
            name: "D2 (palm>=-0.5, not fist, steady<0.8 m/s, 150 ms)",
            palm_min: -0.5,
            palm_exit: -0.7,
            gap: (0.0, 1.0),
            gap_exit: 1.0,
            speed: 0.8,
            speed_exit: 1.5,
            dwell: 150.0,
        },
        G {
            name: "E dwell only (not fist, 150 ms; the chosen gate's head-independent part)",
            palm_min: -2.0,
            palm_exit: -3.0,
            gap: (0.0, 1.0),
            gap_exit: 1.0,
            speed: 100.0,
            speed_exit: 100.0,
            dwell: 150.0,
        },
        G {
            name: "C strict pre-pinch (palm>=0.1, gap 15-70 mm, steady<0.15 m/s, 250 ms)",
            palm_min: 0.1,
            palm_exit: -0.1,
            gap: (0.015, 0.070),
            gap_exit: 0.09,
            speed: 0.15,
            speed_exit: 0.5,
            dwell: 250.0,
        },
    ];
    for g in &gates {
        let (mut arms, mut armed_ms, mut neg_ms) = (0usize, 0.0f64, 0.0f64);
        let (mut hit, mut total, mut lead) = (0usize, 0usize, Vec::<f32>::new());
        for (pinch_take, rows) in &series {
            let mut armed = false;
            let mut since: Option<f64> = None;
            let mut armed_at = 0.0;
            let mut prev: Option<(f64, [f32; 6], bool)> = None;
            let mut prev_latch = false;
            let mut hist: std::collections::VecDeque<(f64, [f32; 3])> = Default::default();
            for r in rows {
                let f = r.1;
                // speed of the pinch point over ~60 ms
                let pt = [f[0], f[1], f[2]];
                hist.push_back((r.0, pt));
                while hist.front().is_some_and(|h| r.0 - h.0 > 60.0) {
                    hist.pop_front();
                }
                let sp = hist
                    .front()
                    .map(|h| {
                        let dt = ((r.0 - h.0) / 1000.0) as f32;
                        if dt > 0.0 {
                            len(sub(pt, h.1)) / dt
                        } else {
                            0.0
                        }
                    })
                    .unwrap_or(0.0);
                let cond = f[3] >= g.palm_min
                    && f[4] >= g.gap.0
                    && f[4] <= g.gap.1
                    && f[5] >= 0.09
                    && sp <= g.speed;
                let exit =
                    f[3] < g.palm_exit || f[4] > g.gap_exit || f[5] < 0.07 || sp > g.speed_exit;
                if let Some(p) = &prev {
                    if !pinch_take {
                        neg_ms += r.0 - p.0;
                        if armed {
                            armed_ms += r.0 - p.0;
                        }
                    }
                }
                if armed {
                    if exit && !r.2 {
                        armed = false;
                    }
                } else if cond {
                    let st = *since.get_or_insert(r.0);
                    if r.0 - st >= g.dwell {
                        armed = true;
                        armed_at = r.0;
                        if !pinch_take {
                            arms += 1;
                        }
                    }
                } else {
                    since = None;
                }
                if !cond {
                    if !armed {
                        since = None;
                    }
                }
                if *pinch_take && r.2 && !prev_latch {
                    total += 1;
                    if armed {
                        hit += 1;
                        lead.push((r.0 - armed_at) as f32);
                    }
                }
                prev_latch = r.2;
                prev = Some(*r);
            }
        }
        lead.sort_by(|a, b| a.total_cmp(b));
        println!(
            "GATE OPTION {}: non-aim takes ({:.2} min): {} false arms ({:.1}/min), armed {:.0}% of the time | real pinches: armed at the latch {}/{}, armed for p50 {:.0} ms before it",
            g.name,
            neg_ms / 60000.0,
            arms,
            arms as f64 / (neg_ms / 60000.0),
            100.0 * armed_ms / neg_ms.max(1.0),
            hit,
            total,
            lead.get(lead.len() / 2).copied().unwrap_or(f32::NAN)
        );
    }
    let names = [
        "x",
        "y",
        "z",
        "palm_fwd (normal . forward)",
        "gap_m (thumb-index)",
        "curl_m (max 4 tips)",
    ];
    for (k, n) in names.iter().enumerate().skip(3) {
        let mut p: Vec<f32> = pos.iter().map(|r| r[k]).collect();
        let mut q: Vec<f32> = neg.iter().map(|r| r[k]).collect();
        println!(
            "GATE {n:30} pos p5/p50/p95 {:.3}/{:.3}/{:.3}   neg p5/p50/p95 {:.3}/{:.3}/{:.3}",
            pct(&mut p, 0.05),
            pct(&mut p, 0.5),
            pct(&mut p, 0.95),
            pct(&mut q, 0.05),
            pct(&mut q, 0.5),
            pct(&mut q, 0.95)
        );
    }
}
