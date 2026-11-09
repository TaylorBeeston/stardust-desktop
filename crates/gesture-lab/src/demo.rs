//! Demo clips: a short, looping recording of a real hand doing each gesture, played by the
//! demo ghost on the capture stage so a person can SEE the motion before doing it.
//!
//! The clips in `assets/demo/` are derived from one real headset take per gesture: joint
//! positions relative to the palm only (no absolute position, timestamps, ids or device
//! fields), yaw-normalised so the fingers point away from the viewer, resampled to 20 fps,
//! rounded to 0.1 mm, and loop-blended (the last 0.4 s fades into the first frame).

use serde::Deserialize;
use std::sync::OnceLock;

/// One clip: frames of 26 joints in [`crate::guidance::DRAW_ORDER`] order, metres, relative
/// to the palm, +Y up, fingers toward −Z.
#[derive(Debug)]
pub struct DemoClip {
    pub gesture: String,
    pub fps: f32,
    pub provenance: String,
    pub frames: Vec<Vec<[f32; 3]>>,
}

#[derive(Deserialize)]
struct RawClip {
    gesture: String,
    fps: f32,
    joints: Vec<String>,
    provenance: String,
    frames: Vec<Vec<[f32; 3]>>,
}

/// The asset's joint names, in the order of [`crate::guidance::DRAW_ORDER`].
pub const JOINT_NAMES: [&str; 26] = [
    "wrist",
    "palm",
    "thumb.metacarpal",
    "thumb.proximal",
    "thumb.distal",
    "thumb.tip",
    "index.metacarpal",
    "index.proximal",
    "index.intermediate",
    "index.distal",
    "index.tip",
    "middle.metacarpal",
    "middle.proximal",
    "middle.intermediate",
    "middle.distal",
    "middle.tip",
    "ring.metacarpal",
    "ring.proximal",
    "ring.intermediate",
    "ring.distal",
    "ring.tip",
    "little.metacarpal",
    "little.proximal",
    "little.intermediate",
    "little.distal",
    "little.tip",
];

fn parse(src: &str) -> DemoClip {
    let raw: RawClip = serde_json::from_str(src).expect("bundled demo clip is valid JSON");
    assert_eq!(raw.joints, JOINT_NAMES, "bundled demo clip joint order");
    DemoClip {
        gesture: raw.gesture,
        fps: raw.fps,
        provenance: raw.provenance,
        frames: raw
            .frames
            .into_iter()
            .map(|f| f.into_iter().map(|p| p.map(|v| v / 1000.0)).collect())
            .collect(),
    }
}

/// The bundled clip for a gesture name (`index_pinch`, `palm_up_hold`, `open_hand`).
pub fn clip(gesture: &str) -> Option<&'static DemoClip> {
    static CLIPS: OnceLock<[DemoClip; 3]> = OnceLock::new();
    let clips = CLIPS.get_or_init(|| {
        [
            parse(include_str!("../assets/demo/index_pinch.json")),
            parse(include_str!("../assets/demo/palm_up_hold.json")),
            parse(include_str!("../assets/demo/open_hand.json")),
        ]
    });
    clips.iter().find(|c| c.gesture == gesture)
}

impl DemoClip {
    pub fn seconds(&self) -> f32 {
        self.frames.len() as f32 / self.fps
    }
    /// The pose at `t` seconds, looping, linearly interpolated between frames.
    pub fn at(&self, t: f32) -> Vec<[f32; 3]> {
        let n = self.frames.len();
        let x = (t.rem_euclid(self.seconds())) * self.fps;
        let (i, u) = (x.floor() as usize % n, x.fract());
        let (a, b) = (&self.frames[i], &self.frames[(i + 1) % n]);
        a.iter()
            .zip(b)
            .map(|(p, q)| std::array::from_fn(|k| p[k] + (q[k] - p[k]) * u))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: [f32; 3], b: [f32; 3]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }
    fn frames(g: &str) -> &'static [Vec<[f32; 3]>] {
        &clip(g).unwrap().frames
    }

    #[test]
    fn every_clip_is_26_joints_relative_to_the_palm_and_loops() {
        for g in ["index_pinch", "palm_up_hold", "open_hand"] {
            let c = clip(g).unwrap();
            assert!(
                c.seconds() > 1.0 && c.seconds() < 6.0,
                "{g}: {} s",
                c.seconds()
            );
            for f in &c.frames {
                assert_eq!(f.len(), 26);
                assert!(d(f[1], [0.0; 3]) < 1e-4, "{g}: palm is the origin");
                assert!(
                    f.iter().all(|p| d(*p, [0.0; 3]) < 0.25),
                    "{g}: a hand, not a room"
                );
            }
            let (a, b) = (&c.frames[0], c.frames.last().unwrap());
            let gap = a.iter().zip(b).map(|(p, q)| d(*p, *q)).fold(0.0, f32::max);
            assert!(gap < 0.006, "{g}: loop seam {gap} m");
        }
    }

    #[test]
    fn each_clip_actually_shows_its_gesture() {
        // pinch: thumb and index tips close; open hand: thumb-to-little spread wide; palm-up:
        // the palm normal turns to face the sky (and the clip starts away from it)
        let tips = |f: &Vec<[f32; 3]>, a: usize, b: usize| d(f[a], f[b]);
        let p = frames("index_pinch");
        let min_gap = p.iter().map(|f| tips(f, 5, 10)).fold(1.0, f32::min);
        let max_gap = p.iter().map(|f| tips(f, 5, 10)).fold(0.0, f32::max);
        assert!(
            min_gap < 0.012 && max_gap > 0.03,
            "pinch {min_gap}..{max_gap}"
        );
        let o = frames("open_hand");
        let spread = o.iter().map(|f| tips(f, 5, 25)).fold(0.0, f32::max);
        assert!(spread > 0.13, "open hand spread {spread}");
        let up = |f: &Vec<[f32; 3]>| {
            let (w, i, l) = (
                glam::Vec3::from(f[0]),
                glam::Vec3::from(f[6]),
                glam::Vec3::from(f[21]),
            );
            (i - w).cross(l - w).normalize().y
        };
        let u = frames("palm_up_hold");
        let best = u.iter().map(up).fold(-1.0, f32::max);
        assert!(
            best > 0.8 && up(&u[0]) < best - 0.3,
            "palm-up {} -> {best}",
            up(&u[0])
        );
    }

    #[test]
    fn playback_interpolates_and_wraps() {
        let c = clip("index_pinch").unwrap();
        assert_eq!(c.at(0.0), c.frames[0]);
        let a = c.at(0.5 / c.fps);
        assert!(d(a[10], c.frames[0][10]) <= d(c.frames[1][10], c.frames[0][10]) + 1e-6);
        assert_eq!(c.at(c.seconds()), c.frames[0]);
    }
}
