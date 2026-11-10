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
    pub palm: Vec3,
    /// Unit vector out of the palm (palm-local −Y).
    pub palm_normal: Vec3,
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
            let s = shoulder(head, hand.right);
            let v = hand.pinch - s;
            (v.length() >= MIN_ARM_M).then(|| Ray {
                origin: hand.pinch,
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

/// Exponential smoothing of origin and direction with time constants (seconds), so the
/// result is frame-rate independent. A reset (tracking regained, mode change) snaps.
#[derive(Clone, Debug)]
pub struct RaySmoother {
    pub tau_origin_s: f32,
    pub tau_dir_s: f32,
    state: Option<Ray>,
}

impl Default for RaySmoother {
    fn default() -> Self {
        RaySmoother {
            tau_origin_s: 0.02,
            tau_dir_s: 0.05,
            state: None,
        }
    }
}

impl RaySmoother {
    pub fn reset(&mut self) {
        self.state = None;
    }
    pub fn push(&mut self, raw: Ray, dt_s: f32) -> Ray {
        let next = match self.state {
            None => raw,
            Some(prev) => {
                let k = |tau: f32| {
                    if tau <= 0.0 {
                        1.0
                    } else {
                        1.0 - (-dt_s.max(0.0) / tau).exp()
                    }
                };
                let origin = prev.origin.lerp(raw.origin, k(self.tau_origin_s));
                // turn by a fraction of the angle (not a chord lerp), so the decay is exactly
                // exponential in angle whatever the frame rate
                let turn = Quat::from_rotation_arc(prev.dir, raw.dir);
                let dir = (Quat::IDENTITY.slerp(turn, k(self.tau_dir_s)) * prev.dir).normalize();
                Ray { origin, dir }
            }
        };
        self.state = Some(next);
        next
    }
}
