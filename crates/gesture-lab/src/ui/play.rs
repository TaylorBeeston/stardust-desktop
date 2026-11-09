//! The playground (milestone 7): a small physics space on the capture stage that needs each
//! gesture, driven by the ACTIVE (saved) profile, so it plays with what you just tuned.
//!
//! - pinch: grab a block (pinch within 4.5 cm of it), carry or throw it, let go; a block that
//!   lands inside the amber ring scores a toss.
//! - palm up: a light appears above your palm while palm-up is held; hold it for 2 s.
//! - open hand: opening your hand sends a push wave from your palm; blocks it knocks off the
//!   stage count as pushed.
//!
//! Fixed 120 Hz steps, gravity, a floor only where the stage disc is, simple block-block
//! separation. Pure state + maths (no renderer), so it is unit-tested here.

use super::views::{PlayView, STAGE_DROP, STAGE_R};
use glam::Vec3;

pub const BLOCK: f32 = 0.026;
pub const GRAB_R: f32 = 0.045;
pub const PUSH_R: f32 = 0.17;
pub const RING_R: f32 = 0.034;
pub const HOLD_GOAL_MS: f32 = 2000.0;
/// how long an opening waits before it pushes (palm-up may still be engaging)
pub const PUSH_DELAY: f32 = 0.3;
/// the light floats this far above the palm
pub const ORB_DY: f32 = 0.055;
const H: f32 = 1.0 / 120.0;
const GRAVITY: f32 = 9.81;
/// The floor exists only on the stage disc (its mesh radius).
pub const DISC_R: f32 = STAGE_R + 0.016;
const HOMES: [[f32; 2]; 5] = [
    [-0.072, 0.034],
    [-0.040, 0.062],
    [-0.082, -0.022],
    [-0.036, 0.004],
    [-0.058, -0.062],
];

/// The stage floor centre (client-root metres, untilted frame).
pub fn floor_centre() -> Vec3 {
    let p = Vec3::from(gesture_lab::STAGE_PALM);
    Vec3::new(p.x, p.y - STAGE_DROP, p.z)
}
pub fn ring_centre() -> Vec3 {
    floor_centre() + Vec3::new(0.066, 0.0, -0.004)
}

/// What the playground reads from the hand each frame.
#[derive(Clone, Copy, Debug)]
pub struct HandIn {
    pub palm: Vec3,
    /// midpoint of the thumb and index tips
    pub grab: Vec3,
    pub pinch: bool,
    pub palm_up: bool,
    pub open: bool,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub pos: Vec3,
    pub vel: Vec3,
    pub home: Vec3,
    /// let go by the hand and not yet settled: may score a toss
    pub released: bool,
    /// hit by a push wave: leaving the stage counts as pushed
    pub pushed: bool,
    /// off the stage or scored, waiting to reappear at home
    pub gone_at: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flash {
    Toss,
    Push,
    Grab,
    Light,
}

pub struct Playground {
    pub blocks: Vec<Block>,
    pub held: Option<usize>,
    trail: Vec<(f32, Vec3)>,
    prev: (bool, bool, bool),
    pub orb: Option<Vec3>,
    pub hold_ms: f32,
    pub best_hold_ms: f32,
    pub pinches: u32,
    pub palm_ups: u32,
    pub opens: u32,
    pub tossed: u32,
    pub pushed: u32,
    acc: f32,
    last_t: Option<f32>,
    /// recent effects: (when, where, what)
    pub flashes: Vec<(f32, Vec3, Flash)>,
    done_logged: bool,
    /// an opening seen, its push wave due at this time unless the palm comes up first
    push_at: Option<f32>,
}

impl Default for Playground {
    fn default() -> Self {
        let c = floor_centre();
        Playground {
            blocks: HOMES
                .iter()
                .map(|h| {
                    let home = c + Vec3::new(h[0], BLOCK / 2.0, h[1]);
                    Block {
                        pos: home,
                        vel: Vec3::ZERO,
                        home,
                        released: false,
                        pushed: false,
                        gone_at: None,
                    }
                })
                .collect(),
            held: None,
            trail: Vec::new(),
            prev: (false, false, false),
            orb: None,
            hold_ms: 0.0,
            best_hold_ms: 0.0,
            pinches: 0,
            palm_ups: 0,
            opens: 0,
            tossed: 0,
            pushed: 0,
            acc: 0.0,
            last_t: None,
            flashes: Vec::new(),
            done_logged: false,
            push_at: None,
        }
    }
}

fn event(what: &str, detail: serde_json::Value) {
    tracing::info!(target: "gesture_lab", "LAB_EVENT {}", serde_json::json!({"event": "playground", "detail": {"what": what, "info": detail}}));
}

fn horizontal(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

impl Playground {
    pub fn reset(&mut self) {
        *self = Playground::default();
        event("reset", serde_json::json!({}));
    }
    pub fn all_done(&self) -> bool {
        self.tossed >= 3 && self.best_hold_ms >= HOLD_GOAL_MS && self.pushed >= 3
    }
    pub fn score(&self) -> u32 {
        self.tossed * 10 + self.pushed * 5 + (self.best_hold_ms.min(5000.0) / 100.0) as u32
    }

    /// Advance to `now` (seconds) with this frame's hand.
    pub fn step(&mut self, now: f32, hand: Option<HandIn>) {
        // wall time since the last frame: the hold timer uses it as is (a slow frame still
        // took that long); the physics clamps it so one stall can't tunnel blocks
        let wall = self.last_t.map_or(0.0, |t| (now - t).clamp(0.0, 0.5));
        let dt = wall.min(0.1);
        self.last_t = Some(now);
        self.flashes.retain(|(t, _, _)| now - t < 1.2);
        let (pinch, up, open) =
            hand.map_or((false, false, false), |h| (h.pinch, h.palm_up, h.open));
        let (was_pinch, was_up, was_open) = self.prev;
        self.prev = (pinch, up, open);

        // pinch: grab on the rising edge, release (with the hand's velocity) on the falling
        if let Some(h) = hand {
            self.trail.push((now, h.grab));
            self.trail.retain(|(t, _)| now - t < 0.12);
        } else {
            self.trail.clear();
        }
        if pinch && !was_pinch {
            self.pinches += 1;
            let h = hand.expect("pinch implies a hand");
            let near = self
                .blocks
                .iter()
                .enumerate()
                .filter(|(_, b)| b.gone_at.is_none())
                .map(|(i, b)| (i, b.pos.distance(h.grab)))
                .filter(|(_, d)| *d < GRAB_R)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, d)) = near {
                self.held = Some(i);
                let b = &mut self.blocks[i];
                b.vel = Vec3::ZERO;
                b.released = false;
                self.flashes.push((now, b.pos, Flash::Grab));
                event(
                    "grab",
                    serde_json::json!({"block": i, "distance_mm": (d * 1000.0).round()}),
                );
            } else {
                event("pinch_empty", serde_json::json!({}));
            }
        }
        if let Some(i) = self.held
            && (!pinch || hand.is_none())
        {
            self.held = None;
            let v = match (self.trail.first(), self.trail.last()) {
                (Some(a), Some(b)) if b.0 - a.0 > 0.02 => (b.1 - a.1) / (b.0 - a.0),
                _ => Vec3::ZERO,
            };
            let b = &mut self.blocks[i];
            b.vel = v.clamp_length_max(2.5);
            b.released = true;
            event(
                "release",
                serde_json::json!({"block": i, "speed": (b.vel.length() * 100.0).round() / 100.0}),
            );
        }
        if let (Some(i), Some(h)) = (self.held, hand) {
            self.blocks[i].pos = h.grab - Vec3::Y * (BLOCK * 0.35);
        }

        // palm up: a light above the palm while held
        if up && !was_up {
            self.palm_ups += 1;
            event("light_on", serde_json::json!({}));
        }
        if up && let Some(h) = hand {
            self.hold_ms += wall * 1000.0;
            let before = self.best_hold_ms;
            self.best_hold_ms = self.best_hold_ms.max(self.hold_ms);
            self.orb = Some(h.palm + Vec3::Y * ORB_DY);
            if before < HOLD_GOAL_MS && self.best_hold_ms >= HOLD_GOAL_MS {
                self.flashes
                    .push((now, h.palm + Vec3::Y * ORB_DY, Flash::Light));
                event(
                    "light_held",
                    serde_json::json!({"ms": self.hold_ms.round()}),
                );
            }
        } else {
            if was_up && self.hold_ms > 0.0 {
                event(
                    "light_off",
                    serde_json::json!({"held_ms": self.hold_ms.round()}),
                );
            }
            self.hold_ms = 0.0;
            self.orb = None;
        }

        // open hand: a push wave from the palm, palm NOT up. A palm-up hold spreads the
        // fingers too (Taylor's real palm-up takes reach 128 mm of spread), and the fingers
        // usually spread before the palm-up latch engages, so the wave waits up to PUSH_DELAY
        // after the opening and is dropped if the palm comes up meanwhile.
        if open && !was_open {
            self.push_at = Some(now + PUSH_DELAY);
        }
        if self.push_at.is_some() && up {
            self.push_at = None;
            event("push_skipped", serde_json::json!({"why": "palm up"}));
        }
        // due, or the hand already closed again (a quick flick still pushes)
        if let Some(t) = self.push_at
            && (now >= t || !open)
            && let Some(h) = hand
        {
            self.push_at = None;
            self.opens += 1;
            let mut moved = 0;
            for (i, b) in self.blocks.iter_mut().enumerate() {
                if Some(i) == self.held || b.gone_at.is_some() {
                    continue;
                }
                let d = b.pos - h.palm;
                if d.length() < PUSH_R {
                    let out = horizontal(b.pos - h.palm)
                        .try_normalize()
                        .unwrap_or(-Vec3::Z);
                    // nearer blocks fly harder
                    let k = 1.0 - d.length() / PUSH_R;
                    b.vel += out * (1.1 + 1.2 * k) + Vec3::Y * (0.9 + 0.6 * k);
                    b.pushed = true;
                    b.released = false;
                    moved += 1;
                }
            }
            self.flashes.push((now, h.palm, Flash::Push));
            event("push_wave", serde_json::json!({"moved": moved}));
        }

        // physics at a fixed step
        self.acc = (self.acc + dt).min(0.25);
        while self.acc >= H {
            self.acc -= H;
            self.physics(now);
        }
        for b in &mut self.blocks {
            if let Some(t) = b.gone_at
                && now - t > 0.9
            {
                b.pos = b.home;
                b.vel = Vec3::ZERO;
                b.released = false;
                b.pushed = false;
                b.gone_at = None;
            }
        }
        if self.all_done() && !self.done_logged {
            self.done_logged = true;
            event("all_done", serde_json::json!({"score": self.score()}));
        }
    }

    fn physics(&mut self, now: f32) {
        let floor = floor_centre();
        let ring = ring_centre();
        for i in 0..self.blocks.len() {
            if Some(i) == self.held || self.blocks[i].gone_at.is_some() {
                continue;
            }
            let b = &mut self.blocks[i];
            b.vel.y -= GRAVITY * H;
            b.vel *= 1.0 - 0.3 * H;
            let was_above = b.pos.y >= floor.y + BLOCK / 2.0 - 0.004;
            b.pos += b.vel * H;
            let on_disc = horizontal(b.pos - floor).length() <= DISC_R;
            if on_disc && was_above && b.pos.y < floor.y + BLOCK / 2.0 {
                b.pos.y = floor.y + BLOCK / 2.0;
                if b.vel.y < 0.0 {
                    b.vel.y = -b.vel.y * 0.25;
                }
                b.vel.x *= 0.86;
                b.vel.z *= 0.86;
                if b.released && horizontal(b.pos - ring).length() <= RING_R {
                    self.tossed += 1;
                    b.gone_at = Some(now);
                    self.flashes.push((now, ring, Flash::Toss));
                    event(
                        "toss",
                        serde_json::json!({"block": i, "tossed": self.tossed}),
                    );
                    continue;
                }
                if b.vel.length() < 0.05 {
                    b.released = false;
                }
            }
            if b.pos.y < floor.y - 0.12 {
                b.gone_at = Some(now);
                if b.pushed {
                    self.pushed += 1;
                    self.flashes.push((now, b.pos, Flash::Push));
                    event(
                        "pushed_off",
                        serde_json::json!({"block": i, "pushed": self.pushed}),
                    );
                }
            }
        }
        // keep blocks from sitting inside each other (position-only separation)
        for i in 0..self.blocks.len() {
            for j in i + 1..self.blocks.len() {
                let skip = |k: usize| Some(k) == self.held || self.blocks[k].gone_at.is_some();
                if skip(i) || skip(j) {
                    continue;
                }
                let d = self.blocks[j].pos - self.blocks[i].pos;
                let l = d.length();
                if l < BLOCK && l > 1e-6 {
                    let push = d / l * (BLOCK - l) * 0.5;
                    self.blocks[i].pos -= push;
                    self.blocks[j].pos += push;
                }
            }
        }
    }

    pub fn view(&self) -> PlayView {
        PlayView {
            rows: vec![
                (
                    "Pinch",
                    self.pinches,
                    format!(
                        "grab a block and drop it in the ring ({}/3)",
                        self.tossed.min(3)
                    ),
                    self.tossed >= 3,
                ),
                (
                    "Palm up",
                    self.palm_ups,
                    // fixed text: the light's own arc shows the progress. A changing label
                    // re-meshes and blanks for a moment each time (Measured: blank in the
                    // capture even at 0.5 s steps on a loaded host)
                    "hold the light up for 2 s (watch its ring fill)".to_string(),
                    self.best_hold_ms >= HOLD_GOAL_MS,
                ),
                (
                    "Open hand",
                    self.opens,
                    format!("push 3 blocks off the stage ({}/3)", self.pushed.min(3)),
                    self.pushed >= 3,
                ),
            ],
            score: self.score(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hand(palm: Vec3, grab: Vec3, pinch: bool, up: bool, open: bool) -> Option<HandIn> {
        Some(HandIn {
            palm,
            grab,
            pinch,
            palm_up: up,
            open,
        })
    }
    fn run(p: &mut Playground, t0: f32, secs: f32, f: impl Fn(f32) -> Option<HandIn>) -> f32 {
        let mut t = t0;
        while t < t0 + secs {
            p.step(t, f(t - t0));
            t += 1.0 / 72.0;
        }
        t
    }

    #[test]
    fn blocks_rest_on_the_stage_and_stay_put() {
        let mut p = Playground::default();
        let start: Vec<Vec3> = p.blocks.iter().map(|b| b.pos).collect();
        run(&mut p, 0.0, 3.0, |_| None);
        for (b, s) in p.blocks.iter().zip(start) {
            assert!(b.pos.distance(s) < 0.003, "{:?} drifted from {s:?}", b.pos);
            assert!(b.gone_at.is_none());
        }
    }

    #[test]
    fn pinch_carry_and_release_over_the_ring_scores_a_toss() {
        let mut p = Playground::default();
        let from = p.blocks[0].pos + Vec3::Y * 0.004;
        let to = ring_centre() + Vec3::Y * 0.05;
        let palm = |g: Vec3| g + Vec3::new(0.0, 0.05, 0.06);
        // reach (open), pinch, carry 1 s to above the ring, let go, wait
        let mut t = run(&mut p, 0.0, 0.3, |_| {
            hand(palm(from), from, false, false, false)
        });
        t = run(&mut p, t, 0.2, |_| {
            hand(palm(from), from, true, false, false)
        });
        assert_eq!(p.held, Some(0));
        t = run(&mut p, t, 1.0, |s| {
            let g = from.lerp(to, s.min(1.0));
            hand(palm(g), g, true, false, false)
        });
        t = run(&mut p, t, 0.2, |_| hand(palm(to), to, false, false, false));
        assert_eq!(p.held, None);
        run(&mut p, t, 1.0, |_| None);
        assert_eq!(p.tossed, 1, "a block let go over the ring lands in it");
        assert_eq!(p.pinches, 1);
    }

    #[test]
    fn a_pinch_far_from_any_block_grabs_nothing() {
        let mut p = Playground::default();
        let far = ring_centre() + Vec3::Y * 0.1;
        run(&mut p, 0.0, 0.5, |_| hand(far, far, true, false, false));
        assert_eq!((p.held, p.pinches), (None, 1));
    }

    #[test]
    fn holding_palm_up_lights_the_orb_and_counts_the_best_hold() {
        let mut p = Playground::default();
        let palm = Vec3::from(gesture_lab::STAGE_PALM);
        let t = run(&mut p, 0.0, 1.0, |_| hand(palm, palm, false, true, false));
        assert!(p.orb.is_some() && p.best_hold_ms > 900.0);
        let t = run(&mut p, t, 0.3, |_| hand(palm, palm, false, false, false));
        assert!(
            p.orb.is_none() && p.hold_ms == 0.0,
            "letting go turns it off"
        );
        run(&mut p, t, 2.2, |_| hand(palm, palm, false, true, false));
        assert!(p.best_hold_ms >= HOLD_GOAL_MS, "{}", p.best_hold_ms);
        assert_eq!(p.palm_ups, 2);
    }

    #[test]
    fn an_open_hand_over_the_stage_pushes_blocks_off_it() {
        let mut p = Playground::default();
        let palm = Vec3::from(gesture_lab::STAGE_PALM);
        let t = run(&mut p, 0.0, 0.2, |_| hand(palm, palm, false, false, false));
        let t = run(&mut p, t, 0.3, |_| hand(palm, palm, false, false, true));
        run(&mut p, t, 2.0, |_| hand(palm, palm, false, false, false));
        assert_eq!(p.opens, 1);
        assert!(
            p.pushed >= 3,
            "one wave from above the stage knocks most blocks off: {}",
            p.pushed
        );
        // and they come back
        run(&mut p, 10.0, 1.5, |_| None);
        assert!(p.blocks.iter().all(|b| b.gone_at.is_none()));
    }

    #[test]
    fn fingers_spreading_just_before_palm_up_engages_do_not_push() {
        // the hand opens 0.15 s before the palm-up latch comes on (turning the palm up)
        let mut p = Playground::default();
        let palm = Vec3::from(gesture_lab::STAGE_PALM);
        let t = run(&mut p, 0.0, 0.2, |_| hand(palm, palm, false, false, false));
        let t = run(&mut p, t, 0.15, |_| hand(palm, palm, false, false, true));
        run(&mut p, t, 1.0, |_| hand(palm, palm, false, true, true));
        assert_eq!((p.opens, p.pushed), (0, 0));
    }

    #[test]
    fn a_slow_frame_rate_still_counts_the_whole_hold() {
        // 7 fps (Measured on a loaded host): 2.2 s of palm-up must count as 2.2 s
        let mut p = Playground::default();
        let palm = Vec3::from(gesture_lab::STAGE_PALM);
        let mut t = 0.0;
        while t < 2.2 {
            p.step(t, hand(palm, palm, false, true, false));
            t += 1.0 / 7.0;
        }
        assert!(p.best_hold_ms >= HOLD_GOAL_MS, "{}", p.best_hold_ms);
    }

    #[test]
    fn opening_the_hand_while_palm_up_does_not_push() {
        let mut p = Playground::default();
        let palm = Vec3::from(gesture_lab::STAGE_PALM);
        let t = run(&mut p, 0.0, 0.2, |_| hand(palm, palm, false, true, false));
        run(&mut p, t, 1.5, |_| hand(palm, palm, false, true, true));
        assert_eq!((p.opens, p.pushed), (0, 0));
        assert!(p.blocks.iter().all(|b| b.gone_at.is_none()));
    }

    #[test]
    fn three_tosses_a_two_second_light_and_three_pushes_finish_it() {
        let p = Playground {
            tossed: 3,
            pushed: 3,
            best_hold_ms: 2000.0,
            ..Default::default()
        };
        assert!(p.all_done());
        assert!(p.view().rows.iter().all(|r| r.3));
        assert_eq!(p.score(), 30 + 15 + 20);
    }

    #[test]
    fn a_step_costs_well_under_a_millisecond() {
        let mut p = Playground::default();
        let palm = Vec3::from(gesture_lab::STAGE_PALM);
        let t0 = std::time::Instant::now();
        run(&mut p, 0.0, 10.0, |s| {
            hand(palm, palm, s % 2.0 < 1.0, s % 3.0 < 1.5, s % 4.0 < 0.5)
        });
        let per = t0.elapsed().as_secs_f64() * 1000.0 / 720.0;
        assert!(per < 0.2, "{per} ms per step");
    }
}
