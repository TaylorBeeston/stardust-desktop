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
    "open-hand",
    "half-open",
    "palm-up-long",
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
        // open the hand wide (fingertip spread ~98 mm) for half a second, then relax
        "open-hand" => vec![
            Key::Pose(0.0, relaxed),
            Key::Pose(400.0, relaxed),
            Key::Pose(650.0, p(75.0, -0.2, 98.0)),
            Key::Pose(1150.0, p(75.0, -0.2, 98.0)),
            Key::Pose(1400.0, relaxed),
            Key::Pose(1800.0, relaxed),
        ],
        // confuser: fingers part to ~84 mm (above the starter's 80 mm enter) without opening
        "half-open" => vec![
            Key::Pose(0.0, relaxed),
            Key::Pose(400.0, relaxed),
            Key::Pose(650.0, p(65.0, -0.2, 84.0)),
            Key::Pose(1150.0, p(65.0, -0.2, 84.0)),
            Key::Pose(1400.0, relaxed),
            Key::Pose(1800.0, relaxed),
        ],
        // the playground's light: palm up held for about 2.6 s
        "palm-up-long" => vec![
            Key::Pose(0.0, relaxed),
            Key::Pose(400.0, relaxed),
            Key::Pose(650.0, p(70.0, 0.97, 90.0)),
            Key::Pose(3250.0, p(70.0, 0.97, 90.0)),
            Key::Pose(3500.0, relaxed),
            Key::Pose(3900.0, relaxed),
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

// ---------------- hand-path interaction (pokes and dial pinches) ----------------

/// Which point of the hand a [`Waypoint`] target places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// The index fingertip (what a TouchPlane/button tests).
    IndexTip,
    /// The hand's predicted pinch position (`Hand::predicted_pinch_position`, what a Dial
    /// measures its angle from).
    Pinch,
}

/// A point of a hand path: at `t_ms` the anchor is at `target` (client-root metres) in `pose`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waypoint {
    pub t_ms: f64,
    pub target: [f32; 3],
    pub pose: PoseParams,
}

/// A SYNTHETIC hand motion in space (not just pose), linearly interpolated.
#[derive(Clone, Debug, PartialEq)]
pub struct HandPath {
    pub anchor: Anchor,
    pub points: Vec<Waypoint>,
}

const RELAXED: PoseParams = PoseParams {
    pinch_gap_m: 0.060,
    palm_up: -0.2,
    spread_m: 0.075,
};
const PINCHED: PoseParams = PoseParams {
    pinch_gap_m: 0.009,
    palm_up: -0.15,
    spread_m: 0.074,
};

impl HandPath {
    /// Total duration.
    pub fn duration_ms(&self) -> f64 {
        self.points.last().map_or(0.0, |w| w.t_ms)
    }
    /// Anchor target and pose at `t` (clamped to the path).
    pub fn at(&self, t: f64) -> ([f32; 3], PoseParams) {
        let pts = &self.points;
        let i = pts.iter().rposition(|w| w.t_ms <= t).unwrap_or(0);
        let a = pts[i];
        let Some(b) = pts.get(i + 1) else {
            return (a.target, a.pose);
        };
        let f = (((t - a.t_ms) / (b.t_ms - a.t_ms).max(1e-9)).clamp(0.0, 1.0)) as f32;
        let lerp = |x: f32, y: f32| x + (y - x) * f;
        (
            [
                lerp(a.target[0], b.target[0]),
                lerp(a.target[1], b.target[1]),
                lerp(a.target[2], b.target[2]),
            ],
            PoseParams::lerp(a.pose, b.pose, f),
        )
    }

    /// Carry something from `from` to `to` (the playground): the index tip reaches `from`
    /// from 6 cm above, pinches there, lifts, moves above `to`, lowers to 3 cm over it and
    /// lets go, then rises away. The pinch point sits within a few mm of the index tip.
    pub fn carry(from: [f32; 3], to: [f32; 3]) -> HandPath {
        let up = |p: [f32; 3], dy: f32| [p[0], p[1] + dy, p[2]];
        let w = |t_ms, target, pose| Waypoint { t_ms, target, pose };
        HandPath {
            anchor: Anchor::IndexTip,
            points: vec![
                w(0.0, up(from, 0.06), RELAXED),
                w(300.0, up(from, 0.06), RELAXED),
                w(800.0, from, RELAXED),
                w(1000.0, from, RELAXED),
                w(1300.0, from, PINCHED),
                w(1600.0, from, PINCHED),
                w(1900.0, up(from, 0.07), PINCHED),
                w(2700.0, up(to, 0.07), PINCHED),
                w(3000.0, up(to, 0.03), PINCHED),
                w(3200.0, up(to, 0.03), PINCHED),
                w(3500.0, up(to, 0.03), RELAXED),
                w(3900.0, up(to, 0.08), RELAXED),
            ],
        }
    }

    /// Poke a TouchPlane (e.g. a button) whose front faces +Z at `at`: the index tip comes
    /// in from 5 cm in front, goes 12 mm through the plane, and returns.
    pub fn poke(at: [f32; 3]) -> HandPath {
        let z = |dz: f32| [at[0], at[1], at[2] + dz];
        let w = |t_ms, target| Waypoint {
            t_ms,
            target,
            pose: RELAXED,
        };
        HandPath {
            anchor: Anchor::IndexTip,
            points: vec![
                w(0.0, z(0.05)),
                w(300.0, z(0.05)),
                w(650.0, z(-0.012)),
                // held 500 ms at depth: a loaded test host runs the sim and the lab at ~10 fps,
                // and a 200 ms hold could fall between two lab frames (Measured, load 40)
                w(1150.0, z(-0.012)),
                w(1500.0, z(0.05)),
                w(1700.0, z(0.05)),
            ],
        }
    }

    /// The same path for a control turned `yaw_deg` about +Y around `center` (a tile on a
    /// curved panel): every waypoint is rotated rigidly about that vertical axis.
    pub fn facing(mut self, center: [f32; 3], yaw_deg: f32) -> HandPath {
        let q = glam::Quat::from_rotation_y(yaw_deg.to_radians());
        let c = glam::Vec3::from(center);
        for w in &mut self.points {
            w.target = (c + q * (glam::Vec3::from(w.target) - c)).to_array();
        }
        self
    }

    /// Turn a dial lying in the XY plane at `center` (radius `radius`) by `deg` (+ = counter-
    /// clockwise seen from +Z): pinch inside the dial off-centre, pull back 12 cm toward +Z so
    /// every joint leaves the dial's field (the dial only accumulates rotation then), move out
    /// radially to 2.5× the radius (no rotation), sweep around the centre, and release.
    pub fn pinch_turn(center: [f32; 3], radius: f32, deg: f32) -> HandPath {
        let at_r = |rr: f32, a_deg: f32, dz: f32| {
            let a = a_deg.to_radians();
            [
                center[0] + rr * a.cos(),
                center[1] + rr * a.sin(),
                center[2] + dz,
            ]
        };
        let (inner, outer) = (radius * 0.6, radius * 2.5);
        let at = |a_deg: f32, dz: f32| at_r(inner, a_deg, dz);
        let out = |a_deg: f32| at_r(outer, a_deg, 0.12);
        let w = |t_ms, target, pose| Waypoint { t_ms, target, pose };
        let mut pts = vec![
            w(0.0, at(0.0, 0.002), RELAXED),
            w(400.0, at(0.0, 0.002), RELAXED),
            w(700.0, at(0.0, 0.002), PINCHED),
            w(900.0, at(0.0, 0.002), PINCHED),
            w(1300.0, at(0.0, 0.12), PINCHED),
            w(1500.0, out(0.0), PINCHED),
        ];
        // small steps: the dial integrates the angle between consecutive frames
        let n = (deg.abs() / 5.0).ceil().max(1.0) as usize;
        for i in 1..=n {
            pts.push(w(
                1500.0 + i as f64 * (1500.0 / n as f64),
                out(deg * i as f32 / n as f32),
                PINCHED,
            ));
        }
        let end = pts.last().unwrap().t_ms;
        pts.push(w(end + 200.0, out(deg), PINCHED));
        pts.push(w(end + 500.0, out(deg), RELAXED));
        pts.push(w(end + 800.0, out(deg), RELAXED));
        HandPath {
            anchor: Anchor::Pinch,
            points: pts,
        }
    }
}

#[cfg(test)]
mod hand_path_tests {
    use super::*;

    #[test]
    fn poke_crosses_the_plane_once_and_returns() {
        let p = HandPath::poke([0.1, -0.2, -0.45]);
        let zs: Vec<f32> = (0..=170)
            .map(|i| p.at(i as f64 * 10.0).0[2] + 0.45)
            .collect();
        let crossings = zs
            .windows(2)
            .filter(|w| (w[0] > 0.0) != (w[1] > 0.0))
            .count();
        assert_eq!(crossings, 2, "in through the plane and back out");
        assert!(zs.iter().cloned().fold(f32::INFINITY, f32::min) < -0.01);
        assert_eq!(p.at(0.0).0, p.at(p.duration_ms()).0);
    }

    #[test]
    fn pinch_turn_pinches_inside_then_sweeps_outside_the_field() {
        let (c, r) = ([-0.08, -0.405, -0.45], 0.035);
        let p = HandPath::pinch_turn(c, r, 90.0);
        let (start, pose) = p.at(850.0);
        assert!(
            pose.pinch_gap_m < 0.015 && (start[2] - c[2]).abs() < 0.005,
            "pinched inside the dial"
        );
        let dist = |q: [f32; 3]| ((q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2)).sqrt();
        assert!(dist(start) < r);
        // during the sweep: still pinched, 12 cm in front, angle advancing to +90°
        let (mid, pose) = p.at(2250.0);
        assert!(pose.pinch_gap_m < 0.015 && (mid[2] - c[2] - 0.12).abs() < 1e-4);
        let (end, _) = p.at(3000.0);
        let ang = (end[1] - c[1]).atan2(end[0] - c[0]).to_degrees();
        assert!((ang - 90.0).abs() < 0.5, "{ang}");
        // consecutive sweep frames never jump more than 10°
        let a = |t: f64| {
            let q = p.at(t).0;
            (q[1] - c[1]).atan2(q[0] - c[0]).to_degrees()
        };
        assert!(
            (1500..3000)
                .step_by(11)
                .all(|t| (a(t as f64 + 11.0) - a(t as f64)).abs() < 10.0)
        );
        assert!(
            p.at(p.duration_ms()).1.pinch_gap_m > 0.05,
            "released at the end"
        );
    }
}
