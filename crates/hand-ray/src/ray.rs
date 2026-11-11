//! Where a hand's ray starts and points.

use crate::mode::RayMode;
use glam::{Quat, Vec3};

/// Estimated shoulder offset from the head, in the head's yaw-only frame (metres).
/// Guesses from typical adult proportions, not fitted.
pub const SHOULDER_SIDE_M: f32 = 0.17;
pub const SHOULDER_DOWN_M: f32 = 0.20;
pub const SHOULDER_BACK_M: f32 = 0.05;
/// A pinch closer than this to the shoulder gives no usable direction.
pub const MIN_ARM_M: f32 = 0.08;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    /// Unit length.
    pub dir: Vec3,
}

impl Ray {
    pub fn at(&self, t: f32) -> Vec3 {
        self.origin + self.dir * t
    }
    /// Orientation whose −Z is the ray direction (SUIS `Pointer::direction`).
    pub fn orientation(&self) -> Quat {
        Quat::from_rotation_arc(Vec3::NEG_Z, self.dir)
    }
    /// Angle between two rays' directions (radians).
    pub fn angle_to(&self, other: &Ray) -> f32 {
        self.dir.dot(other.dir).clamp(-1.0, 1.0).acos()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeadPose {
    pub position: Vec3,
    pub orientation: Quat,
}

impl HeadPose {
    /// Used when the head pose is unavailable: the eye point at the client root, looking −Z.
    pub const ASSUMED: HeadPose = HeadPose {
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
    };
}

/// The hand geometry a ray needs, in the same space as the head.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandGeom {
    pub right: bool,
    /// Midpoint of the thumb and index tips.
    pub pinch: Vec3,
    /// The base of the index finger (its metacarpal joint): barely moves while the thumb and
    /// index close, so the shoulder ray aims through it (M10b).
    pub aim_root: Vec3,
    pub palm: Vec3,
    /// Unit vector out of the palm (palm-local −Y).
    pub palm_normal: Vec3,
    /// A stable hand anchor that the thumb and index barely move ([`AimAnchor`], M13). When
    /// present the shoulder ray starts at it and aims through it; else it falls back to the
    /// pinch point and the index base.
    pub anchor: Option<Vec3>,
}

/// The M13 aim anchor: the centroid of the four finger knuckles (proximal joints). Closing or
/// opening a pinch moves the fingertips, not the knuckles, so a ray from the shoulder through
/// this point holds its hit while the pinch closes and opens (measured in
/// `gesture-lab/tests/aim_anchor.rs`).
pub struct AimAnchor;

impl AimAnchor {
    pub fn from_joints(
        _wrist: Vec3,
        index_knuckle: Vec3,
        middle_knuckle: Vec3,
        ring_knuckle: Vec3,
        little_knuckle: Vec3,
    ) -> Option<Vec3> {
        let c = (index_knuckle + middle_knuckle + ring_knuckle + little_knuckle) / 4.0;
        c.is_finite().then_some(c)
    }
}

/// Shoulder estimate: head position, then side / down / back in the head's yaw-only frame
/// (pitch and roll of the head don't move the shoulders).
pub fn shoulder(head: &HeadPose, right: bool) -> Vec3 {
    let f = head.orientation * Vec3::NEG_Z;
    let flat = Vec3::new(f.x, 0.0, f.z);
    let fwd = if flat.length_squared() > 1e-6 {
        flat.normalize()
    } else {
        Vec3::NEG_Z
    };
    let right_v = fwd.cross(Vec3::Y);
    let side = if right {
        SHOULDER_SIDE_M
    } else {
        -SHOULDER_SIDE_M
    };
    head.position + right_v * side - Vec3::Y * SHOULDER_DOWN_M - fwd * SHOULDER_BACK_M
}

/// The raw (unsmoothed) ray for a hand in `mode`.
pub fn ray_for(mode: RayMode, hand: &HandGeom, head: &HeadPose) -> Option<Ray> {
    match mode {
        RayMode::ShoulderPinch => {
            // aim from the shoulder through the base of the hand, not the pinch point: the
            // pinch point swings as the fingers close (on Taylor's recorded pinches the onset
            // swing p50 halves, 5.8° → 2.7°); the ray is still drawn from the pinch point
            let s = shoulder(head, hand.right);
            // M13: from the stable anchor (start and aim both), so the fingertips don't move
            // the hit; without one, the M10b ray (pinch-point origin, index-base aim)
            let (origin, through) = match hand.anchor {
                Some(a) => (a, a),
                None => (hand.pinch, hand.aim_root),
            };
            let v = through - s;
            (v.length() >= MIN_ARM_M).then(|| Ray {
                origin,
                dir: v.normalize(),
            })
        }
        RayMode::Palm => {
            let n = hand.palm_normal;
            (n.length_squared() > 1e-6).then(|| Ray {
                origin: hand.palm,
                dir: n.normalize(),
            })
        }
    }
}

/// One-euro filter (Casiez et al. 2012) on the ray: heavy smoothing when the hand is still
/// (jitter), light when it moves (lag). Direction is filtered by angle, origin by distance,
/// each with its own speed-adaptive cutoff; a reset (tracking regained, mode change) snaps.
#[derive(Clone, Debug)]
pub struct RaySmoother {
    /// Cutoff (Hz) at rest, for the direction and the origin.
    pub min_cutoff_hz: f32,
    /// Cutoff increase per rad/s of direction speed.
    pub beta_dir: f32,
    /// Cutoff increase per m/s of origin speed.
    pub beta_origin: f32,
    /// Cutoff (Hz) of the speed estimate itself.
    pub d_cutoff_hz: f32,
    state: Option<(Ray, f32, f32)>,
}

impl Default for RaySmoother {
    fn default() -> Self {
        // light: 1.5 Hz at rest (≈106 ms), ~10 Hz at 3 rad/s
        RaySmoother {
            min_cutoff_hz: 1.5,
            beta_dir: 3.0,
            beta_origin: 20.0,
            d_cutoff_hz: 1.0,
            state: None,
        }
    }
}

fn alpha(cutoff_hz: f32, dt_s: f32) -> f32 {
    let tau = 1.0 / (std::f32::consts::TAU * cutoff_hz.max(1e-3));
    1.0 / (1.0 + tau / dt_s.max(1e-4))
}

impl RaySmoother {
    pub fn reset(&mut self) {
        self.state = None;
    }
    pub fn push(&mut self, raw: Ray, dt_s: f32) -> Ray {
        let next = match self.state {
            None => (raw, 0.0, 0.0),
            Some(st) if dt_s <= 0.0 => st,
            Some((prev, dir_speed, origin_speed)) => {
                // speed estimates, themselves low-passed
                let a_d = alpha(self.d_cutoff_hz, dt_s);
                let ds = dir_speed + a_d * (prev.angle_to(&raw) / dt_s - dir_speed);
                let os =
                    origin_speed + a_d * (prev.origin.distance(raw.origin) / dt_s - origin_speed);
                let k_dir = alpha(self.min_cutoff_hz + self.beta_dir * ds, dt_s);
                let k_org = alpha(self.min_cutoff_hz + self.beta_origin * os, dt_s);
                let turn = Quat::from_rotation_arc(prev.dir, raw.dir);
                let dir = (Quat::IDENTITY.slerp(turn, k_dir) * prev.dir).normalize();
                let origin = prev.origin.lerp(raw.origin, k_org);
                (Ray { origin, dir }, ds, os)
            }
        };
        self.state = Some(next);
        next.0
    }
}
