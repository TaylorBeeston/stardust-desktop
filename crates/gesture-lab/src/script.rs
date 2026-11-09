//! SYNTHETIC motion scripts for the simulated-hand client and for tests. Keyframed
//! parametric poses (see `hand_gestures::synthetic`), linearly interpolated. They exercise
//! the pipeline; they say nothing about how real people move or how well recognition works.

use hand_gestures::synthetic::PoseParams;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    /// (time ms from script start, pose)
    Pose(f64, PoseParams),
    /// hand not published from this time until the next key
    Hidden(f64),
}

fn p(gap_mm: f32, palm_up: f32, spread_mm: f32) -> PoseParams {
    PoseParams {
        pinch_gap_m: gap_mm / 1000.0,
        palm_up,
        spread_m: spread_mm / 1000.0,
    }
}

pub const NAMES: &[&str] = &[
    "pinch",
    "near-miss",
    "rest",
    "palm-up-hold",
    "pinch-dropout",
    "deep-near-miss",
    "palm-up-brief",
    "palm-tilt",
    "pinch-x3",
];

/// Named scripts. Durations are a few seconds so a take is short and low-effort.
pub fn script(name: &str) -> Option<Vec<Key>> {
    let relaxed = p(60.0, -0.2, 75.0);
    Some(match name {
        // one natural pinch: relaxed → close to ~9 mm → hold → release
        "pinch" => vec![
            Key::Pose(0.0, relaxed),
            Key::Pose(500.0, relaxed),
            Key::Pose(700.0, p(9.0, -0.15, 74.0)),
            Key::Pose(1100.0, p(9.5, -0.15, 74.0)),
            Key::Pose(1300.0, relaxed),
            Key::Pose(1900.0, relaxed),
        ],
        // confuser: fingers approach to ~31 mm (inside the starter release band) but no pinch
        "near-miss" => vec![
            Key::Pose(0.0, relaxed),
            Key::Pose(400.0, relaxed),
            Key::Pose(700.0, p(31.0, -0.1, 72.0)),
            Key::Pose(1000.0, p(30.0, 0.1, 70.0)),
            Key::Pose(1300.0, relaxed),
            Key::Pose(1600.0, p(45.0, -0.3, 80.0)),
            Key::Pose(2200.0, relaxed),
        ],
        // stronger confuser that a 25 mm starter threshold DOES admit (~22 mm)
        "deep-near-miss" => vec![
            Key::Pose(0.0, relaxed),
            Key::Pose(400.0, relaxed),
            Key::Pose(700.0, p(22.0, -0.1, 72.0)),
            Key::Pose(1000.0, p(22.0, 0.0, 70.0)),
            Key::Pose(1300.0, relaxed),
            Key::Pose(1800.0, relaxed),
        ],
        "rest" => vec![
            Key::Pose(0.0, relaxed),
            Key::Pose(1000.0, p(55.0, -0.25, 74.0)),
            Key::Pose(2000.0, relaxed),
        ],
        "palm-up-hold" => vec![
            Key::Pose(0.0, relaxed),
            Key::Pose(400.0, relaxed),
            Key::Pose(650.0, p(70.0, 0.97, 90.0)),
            Key::Pose(1250.0, p(70.0, 0.97, 90.0)),
            Key::Pose(1500.0, relaxed),
            Key::Pose(1900.0, relaxed),
        ],
        // three natural pinches in one take, with rests between (multi-episode; needs ranges)
        "pinch-x3" => {
            let mut k = vec![Key::Pose(0.0, relaxed), Key::Pose(400.0, relaxed)];
            for i in 0..3 {
                let t = 400.0 + i as f64 * 1300.0;
                k.extend([
                    Key::Pose(t + 200.0, p(9.0, -0.15, 74.0)),
                    Key::Pose(t + 500.0, p(9.5, -0.15, 74.0)),
                    Key::Pose(t + 700.0, relaxed),
                    Key::Pose(t + 1300.0, relaxed),
                ]);
            }
            k
        }
        // confuser: palm flips up only briefly (~150 ms at the top), shorter than a 300 ms hold
        "palm-up-brief" => vec![
            Key::Pose(0.0, relaxed),
            Key::Pose(400.0, relaxed),
            Key::Pose(550.0, p(70.0, 0.95, 88.0)),
            Key::Pose(700.0, p(70.0, 0.95, 88.0)),
            Key::Pose(850.0, relaxed),
            Key::Pose(1400.0, relaxed),
        ],
        // confuser: palm tilted part-way up (≈0.55) and held, e.g. looking at the wrist
        "palm-tilt" => vec![
            Key::Pose(0.0, relaxed),
            Key::Pose(400.0, relaxed),
            Key::Pose(650.0, p(65.0, 0.55, 82.0)),
            Key::Pose(1350.0, p(65.0, 0.55, 82.0)),
            Key::Pose(1600.0, relaxed),
            Key::Pose(2000.0, relaxed),
        ],
        // pinch, then the hand drops out mid-hold and comes back still pinched
        "pinch-dropout" => vec![
            Key::Pose(0.0, relaxed),
            Key::Pose(400.0, relaxed),
            Key::Pose(600.0, p(9.0, -0.15, 74.0)),
            Key::Hidden(800.0),
            Key::Pose(1200.0, p(9.0, -0.15, 74.0)),
            Key::Pose(1500.0, p(9.0, -0.15, 74.0)),
            Key::Pose(1700.0, relaxed),
            Key::Pose(2100.0, relaxed),
        ],
        _ => return None,
    })
}

pub fn duration_ms(keys: &[Key]) -> f64 {
    keys.iter()
        .map(|k| match k {
            Key::Pose(t, _) | Key::Hidden(t) => *t,
        })
        .fold(0.0, f64::max)
}

/// Pose at time `t` (None = hidden).
pub fn at(keys: &[Key], t: f64) -> Option<PoseParams> {
    let mut prev: Option<&Key> = None;
    for k in keys {
        let kt = match k {
            Key::Pose(t, _) | Key::Hidden(t) => *t,
        };
        if kt > t {
            return match (prev, k) {
                (Some(Key::Hidden(_)), _) => None,
                (Some(Key::Pose(t0, a)), Key::Pose(t1, b)) => {
                    Some(PoseParams::lerp(*a, *b, ((t - t0) / (t1 - t0)) as f32))
                }
                (Some(Key::Pose(_, a)), Key::Hidden(_)) => Some(*a),
                (None, _) => None,
            };
        }
        prev = Some(k);
    }
    match prev {
        Some(Key::Pose(_, a)) => Some(*a),
        _ => None,
    }
}
