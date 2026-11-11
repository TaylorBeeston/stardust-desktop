//! Per-hand ray state: who gets the ray, when a target locks, and how a lock ends.
//!
//! Inputs per frame come from the client: whether the hand is tracked, the M8 clutch
//! (`held` = `ClutchState::Held`, so a hand that appears pinched must release first and a
//! fist suppresses), whether any compact handler is within near reach, the smoothed ray and
//! the beam's ranked hits. Rules:
//!
//! * **Near reach wins.** While any compact handler is within near reach of the pinch point
//!   the ray is hidden and sends nothing, and a pinch that starts there never locks
//!   ([`IgnoreReason::NearReach`]) until it is released.
//! * **The target locks at pinch-down**, chosen from the ray as it was `lookback_ms`
//!   *before* the press (the fingers closing swing the ray). While locked only that target
//!   gets the ray, with `select`/`grab` pressed, even if the ray drifts off it or the hand
//!   comes near something else.
//! * **A lock ends** on release, on tracking loss (loss counts as release: one last
//!   unpressed frame at the last ray, never a flick), or on a suppression (fist/poke).
//! * **Hidden** while untracked, while near (and not locked), or with no usable ray.

use crate::fling::{Fling, FlingSettings, ReleaseTracker};
use crate::intent::{Gesture, IntentSettings, PinchIntent, Tap};
use crate::ray::Ray;
use glam::{Quat, Vec2, Vec3};
use std::collections::VecDeque;

/// A handler as the beam sees it (`QueryableId.id` in the client).
pub type TargetId = u64;

/// One beam-query result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub target: TargetId,
    /// Ray march: how far inside the field the ray got (< 0 = it intersected).
    pub min_distance: f32,
    /// Distance along the ray to that deepest point.
    pub deepest: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// How long before the press the locking ray (target and aim) is taken from: the fingers
    /// start closing 0–232 ms before the pinch latches on Taylor's recorded pinches. Set per
    /// mode with [`lookback_ms_for`].
    pub lookback_ms: f64,
    /// A press may correct the aim back by at most this much (a larger difference is a
    /// deliberate move, not the pinch closing).
    pub max_correction_deg: f32,
    /// Hits deeper than this are this app's own hand-source field (a 25 m sphere around the
    /// user): ignored. Heuristic: no other app is known to use a field this large.
    pub own_field_depth_m: f32,
    /// Hits deeper than this are catch-all fields (e.g. the cylinder bead's 6 m sphere): they
    /// still get the ray, but rank after every compact target.
    pub catch_all_depth_m: f32,
    /// Beam length.
    pub max_length_m: f32,
    /// After a lock the target first gets the ray unpressed for this long (it heard no
    /// hover), so the press arrives as an edge it can act on.
    pub prime_ms: f64,
    /// Click / scroll / drag / right-click thresholds (M11).
    pub intent: IntentSettings,
    /// Ray-hit travel on the panel per wheel notch of scroll.
    pub notch_m: f32,
    /// How long a click (or right-click) holds its button after the release, and in at least
    /// how many sent frames (a slow consumer must see the press).
    pub tap_ms: f64,
    pub tap_min_frames: u32,
    /// Momentum after a scroll (M12).
    pub fling: FlingSettings,
    /// M10c's hard aim freeze: pin the published ray to the pre-onset aim through the press
    /// and correct the drag back to it. Off since M13: the ray comes from a stable hand anchor
    /// instead, so it is published live (no snap); the onset still picks the target.
    pub freeze_on_onset: bool,
    /// A compact hit the ray enters less than this deep is a surface (a desktop panel, a 6 mm
    /// field; live hits 0 to −10 mm) rather than an object (widgets −40 mm and deeper): a
    /// scroll on a surface pins the pointer to it, and its fling stays with it (M13).
    pub surface_depth_m: f32,
    /// Pinch point to a compact field closer than this = near reach.
    pub near_m: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lookback_ms: 200.0,
            max_correction_deg: 25.0,
            own_field_depth_m: 15.0,
            catch_all_depth_m: 1.0,
            max_length_m: 8.0,
            prime_ms: 60.0,
            intent: IntentSettings::default(),
            notch_m: 0.02,
            tap_ms: 80.0,
            tap_min_frames: 4,
            fling: FlingSettings::default(),
            freeze_on_onset: false,
            surface_depth_m: 0.015,
            near_m: 0.15,
        }
    }
}

/// The look-back for a ray mode (M10b, from Taylor's recorded pinches). The fingers start
/// closing 0, 14, 83, 122, 222 and 232 ms before the pinch latches (6 of his 7 pinches); 200 ms
/// covers 4 of 6 and stays inside the 100-200 ms the brief allows, so a late re-aim still
/// counts. Same for both modes (shoulder was tuned first; palm gains little either way).
pub fn lookback_ms_for(mode: crate::mode::RayMode) -> f64 {
    match mode {
        crate::mode::RayMode::ShoulderPinch | crate::mode::RayMode::Palm => 200.0,
    }
}

/// Real hits only, compact targets first (nearest-to-centre like the server's mouse beam:
/// `hypot(deepest, 5·|min|)`), catch-alls after, ties by id (deterministic).
pub fn rank_hits(hits: impl IntoIterator<Item = Hit>, s: &Settings) -> Vec<Hit> {
    let mut v: Vec<Hit> = hits
        .into_iter()
        .filter(|h| {
            h.min_distance <= 0.0
                && h.min_distance > -s.own_field_depth_m
                && h.deepest <= s.max_length_m
                && h.deepest.is_finite()
        })
        .collect();
    let key = |h: &Hit| {
        (
            h.min_distance < -s.catch_all_depth_m,
            h.deepest.hypot(5.0 * h.min_distance.abs()),
        )
    };
    v.sort_by(|a, b| {
        let (ca, sa) = key(a);
        let (cb, sb) = key(b);
        ca.cmp(&cb)
            .then(sa.total_cmp(&sb))
            .then(a.target.cmp(&b.target))
    });
    v
}

/// Whether a near-reach sample counts: a compact field within `near_m` (a field the pinch
/// point is deep inside is a catch-all or this app's own, not "something in reach").
pub fn is_near(distance: f32, s: &Settings) -> bool {
    distance < s.near_m && distance > -s.catch_all_depth_m
}

#[derive(Clone, Debug, PartialEq)]
pub struct FrameIn {
    pub at_ms: f64,
    pub tracked: bool,
    /// The M8 clutch is `Held`.
    pub held: bool,
    /// The M8 clutch is `Suppressed` (fist or poke).
    pub suppressed: bool,
    pub near: bool,
    /// The intent gate ([`crate::gate::IntentGate`]) is armed: the hand is up to aim.
    pub armed: bool,
    /// While a pinch closure is active ([`crate::onset::PinchOnset`]): when it started (the
    /// gap's last peak, before the fingers moved).
    pub onset: Option<f64>,
    pub ray: Option<Ray>,
    /// From [`rank_hits`], for the current ray.
    pub ranked: Vec<Hit>,
    /// The hand base (index metacarpal joint): what the pinch intent measures movement on.
    pub base: Option<Vec3>,
    /// The thumb-index gap: a fling's release velocity ends where the pinch began to open.
    pub gap: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Locked {
        target: TargetId,
        since_ms: f64,
        /// Along the ray to the hit (None for a catch-all target such as the bead's sphere).
        distance: Option<f32>,
        /// Rotation from the live ray back to the aim, kept for the whole lock so the
        /// pinch's aim shift never reaches the target.
        correction: Quat,
        /// The aim at the lock (the pre-onset ray, or the look-back one).
        aim: Ray,
        /// Origin offset from the live ray to the aim (kept, like `correction`).
        offset: Vec3,
        /// While the pinch is still closing / settling the published ray *is* `aim`, exactly;
        /// `correction` and `offset` are re-taken each frame so the hand-over is seamless.
        pinned: bool,
        /// The target is a surface (a panel): scrolls and flings belong to it.
        surface: bool,
    },
    /// Pinched while in near reach: the ray stays out until release.
    NearOwned,
    /// Pinched with nothing under the (look-back) ray: no lock until release.
    EmptyPinch,
    /// Pinched while the intent gate was not armed: nothing until release.
    Disarmed,
    /// After a released lock that was a click / right-click: the button is held for `tap_ms`
    /// at the lock's last ray, then released.
    Tapping {
        target: TargetId,
        tap: Tap,
        since_ms: f64,
        ray: Option<Ray>,
        frames: u32,
    },
    /// A released scroll carrying on with momentum (M12), at the release ray.
    Flinging {
        target: TargetId,
        fling: Fling,
        ray: Option<Ray>,
        travelled: f32,
    },
}

/// Why a fling ended. A fling belongs to the panel it started on (M13): the hand dropping,
/// the gate disarming or the ray wandering off do not end it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlingEnd {
    /// It slowed below the stop speed.
    Decayed,
    /// It ran for `max_ms`.
    MaxTime,
    /// A new pinch caught it (touchscreen "catch").
    Caught,
    /// The panel went away (no longer under the fling's pinned ray at all).
    TargetGone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IgnoreReason {
    NearReach,
    NoTarget,
    /// The intent gate was not armed (now or at the look-back).
    NotArmed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseReason {
    Released,
    TrackingLost,
    Suppressed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Locked {
        target: TargetId,
        at_ms: f64,
        distance: f32,
        /// How far the press had swung the ray from the aimed one (degrees, before correction).
        correction_deg: f32,
        /// The aim came from the pinch onset (frozen before the fingers moved), not the
        /// fixed look-back.
        from_onset: bool,
    },
    Released {
        target: TargetId,
        reason: ReleaseReason,
        held_ms: f64,
    },
    PressIgnored {
        reason: IgnoreReason,
    },
    Visibility {
        visible: bool,
        why: &'static str,
    },
    /// A lock's pinch became a scroll or a drag, this long after the latch.
    Gesture {
        target: TargetId,
        gesture: Gesture,
        after_ms: f64,
    },
    /// A lock's pinch was a click or a right-click (sent after the release).
    Tapped {
        target: TargetId,
        tap: Tap,
    },
    /// A scroll was released fast enough to fling (velocity on the panel, m/s right / up).
    FlingStart {
        target: TargetId,
        velocity: [f32; 2],
        opening_ms: f64,
    },
    /// A scroll was released too slowly to fling.
    FlingSkipped {
        target: TargetId,
        speed: f32,
    },
    FlingStop {
        target: TargetId,
        end: FlingEnd,
        ms: f64,
        travelled_m: f32,
    },
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Out {
    /// Draw the ray and marker.
    pub visible: bool,
    /// The ray to publish (also on the final unpressed frame after a loss).
    pub ray: Option<Ray>,
    /// Who gets the Pointer this frame, in order.
    pub send_to: Vec<TargetId>,
    /// `grab` pressed: objects (Grabbables, the bead) follow the pinch itself.
    pub pressed: bool,
    /// `select` pressed: a panel's left button (click tail or a drag).
    pub select: bool,
    /// `context` pressed: a panel's right button (right-click tail).
    pub context: bool,
    /// Wheel notches this frame for the panel (`scroll` datamap), natural direction.
    pub scroll: [f32; 2],
    /// What the locked pinch is so far (M11).
    pub gesture: Option<Gesture>,
    pub locked: Option<TargetId>,
    /// Who may hold this method's capture: the locked target, and a tapped one until its
    /// button pulse ends (a molecules action only counts a press once it is captured).
    pub capture: Option<TargetId>,
    pub hit_point: Option<Vec3>,
    /// What to draw, when it differs from the published `ray` (a scroll pins the pointer to
    /// its panel while the drawn ray keeps following the hand).
    pub draw: Option<Ray>,
    pub events: Vec<Event>,
}

#[derive(Clone, Debug)]
pub struct RayController {
    pub settings: Settings,
    phase: Phase,
    prev_held: bool,
    last_ray: Option<Ray>,
    /// (at, top hit, ray, armed) per frame, newest last; trimmed to a second.
    history: VecDeque<(f64, Option<Hit>, Option<Ray>, bool)>,
    visible: Option<(bool, &'static str)>,
    /// The aim frozen at the pinch onset: (top hit, ray, armed) from just before it.
    frozen: Option<(Option<Hit>, Option<Ray>, bool)>,
    /// The locked pinch's intent, and the scroll state (last hit on the panel, metres not
    /// yet sent as notches).
    intent: Option<PinchIntent>,
    scroll_last: Option<Vec3>,
    scroll_acc: (f32, f32),
    /// Panel-space position of the scroll so far (metres right / up) and its history.
    scroll_pos: Vec2,
    release: ReleaseTracker,
    /// Where a surface scroll pinned the pointer (the ray when the scroll was decided).
    scroll_pin: Option<Ray>,
}

/// A compact target (not a catch-all field the ray starts inside).
fn compact(h: &Hit, s: &Settings) -> bool {
    h.min_distance >= -s.catch_all_depth_m
}

/// The length of the drawn ray when it hits nothing compact.
pub const OPEN_RAY_M: f32 = 4.0;

impl RayController {
    pub fn new(settings: Settings) -> Self {
        RayController {
            settings,
            phase: Phase::Idle,
            prev_held: false,
            last_ray: None,
            history: VecDeque::new(),
            visible: None,
            frozen: None,
            intent: None,
            scroll_last: None,
            scroll_acc: (0.0, 0.0),
            scroll_pos: Vec2::ZERO,
            release: ReleaseTracker::default(),
            scroll_pin: None,
        }
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// The top hit and ray as they were `lookback_ms` before `at`: the newest entry at or
    /// before that time, else the oldest one there is.
    fn aimed(&self, at: f64) -> (Option<Hit>, Option<Ray>, bool) {
        let cut = at - self.settings.lookback_ms;
        self.history
            .iter()
            .rev()
            .find(|(t, ..)| *t <= cut)
            .or(self.history.front())
            .map(|(_, h, r, a)| (*h, *r, *a))
            .unwrap_or((None, None, false))
    }
    /// Panel travel (metres right / up) into whole wheel notches, natural direction: the
    /// content follows the hand, so up is positive and right is negative.
    fn notches(&mut self, step: Vec2) -> [f32; 2] {
        self.scroll_acc.0 += step.x;
        self.scroll_acc.1 += step.y;
        let n = self.settings.notch_m;
        let nx = (self.scroll_acc.0 / n).trunc();
        let ny = (self.scroll_acc.1 / n).trunc();
        self.scroll_acc.0 -= nx * n;
        self.scroll_acc.1 -= ny * n;
        [-nx, ny]
    }

    /// The newest history entry at or before `at` (else the oldest).
    fn entry_at(&self, at: f64) -> (Option<Hit>, Option<Ray>, bool) {
        self.history
            .iter()
            .rev()
            .find(|(t, ..)| *t <= at)
            .or(self.history.front())
            .map(|(_, h, r, a)| (*h, *r, *a))
            .unwrap_or((None, None, false))
    }
    /// The rotation taking `live` back to `aimed`, if within `max_correction_deg`.
    fn correction(&self, live: Option<Ray>, aimed: Option<Ray>) -> (Quat, f32) {
        match (live, aimed) {
            (Some(l), Some(a)) => {
                let deg = l.angle_to(&a).to_degrees();
                if deg <= self.settings.max_correction_deg {
                    (Quat::from_rotation_arc(l.dir, a.dir), deg)
                } else {
                    (Quat::IDENTITY, deg)
                }
            }
            _ => (Quat::IDENTITY, 0.0),
        }
    }

    pub fn step(&mut self, f: FrameIn) -> Out {
        let mut out = Out::default();
        let press = f.held && !self.prev_held;
        if f.ray.is_some() {
            self.last_ray = f.ray;
        }
        if !f.tracked {
            self.history.clear();
        }
        // freeze the aim the moment a closure starts (from just before it); drop it when the
        // closure ends without a lock
        if !matches!(self.phase, Phase::Locked { .. }) {
            match f.onset {
                Some(start) if self.frozen.is_none() => self.frozen = Some(self.entry_at(start)),
                Some(_) => {}
                None => self.frozen = None,
            }
        }
        // a fling stops the moment it is caught (a new pinch), the gate disarms, the hand is
        // lost or the ray leaves the target; the frame then goes on as an idle one
        if let Phase::Flinging {
            target,
            fling,
            travelled,
            ..
        } = self.phase
        {
            // the beam stays on the fling's pinned ray, so the panel stays hit unless it is
            // really gone; hand, gate and ray position don't matter (M13)
            let present = f.ranked.iter().any(|h| h.target == target);
            let end = if f.held {
                Some(FlingEnd::Caught)
            } else if !present {
                Some(FlingEnd::TargetGone)
            } else {
                None
            };
            if let Some(end) = end {
                out.events.push(Event::FlingStop {
                    target,
                    end,
                    ms: f.at_ms - fling.start,
                    travelled_m: travelled,
                });
                self.phase = Phase::Idle;
            }
        }
        match self.phase {
            Phase::Flinging {
                target,
                mut fling,
                ray,
                travelled,
            } => {
                let s = self.settings.fling;
                out.ray = ray;
                // the pointer stays on the panel; the drawn ray follows the hand (if armed)
                out.draw = f.ray;
                out.visible = f.tracked && f.armed && f.ray.is_some() && !f.near;
                match fling.step(f.at_ms, &s) {
                    Some(d) => {
                        out.send_to = vec![target];
                        out.scroll = self.notches(d);
                        self.phase = Phase::Flinging {
                            target,
                            fling,
                            ray,
                            travelled: travelled + d.length(),
                        };
                    }
                    None => {
                        let ms = f.at_ms - fling.start;
                        out.events.push(Event::FlingStop {
                            target,
                            end: if ms > s.max_ms {
                                FlingEnd::MaxTime
                            } else {
                                FlingEnd::Decayed
                            },
                            ms,
                            travelled_m: travelled,
                        });
                        self.phase = Phase::Idle;
                    }
                }
            }
            Phase::Locked {
                target,
                since_ms,
                distance,
                mut correction,
                aim,
                mut offset,
                pinned,
                surface,
            } => {
                // still closing / settling: re-take the correction so the published ray stays
                // exactly the aim; once settled, keep it
                let pinned = pinned && f.onset.is_some();
                if pinned && let Some(live) = f.ray {
                    correction = Quat::from_rotation_arc(live.dir, aim.dir);
                    offset = aim.origin - live.origin;
                }
                self.phase = Phase::Locked {
                    target,
                    since_ms,
                    distance,
                    correction,
                    aim,
                    offset,
                    pinned,
                    surface,
                };
                let fix = |r: Ray| Ray {
                    origin: r.origin + offset,
                    dir: (correction * r.dir).normalize(),
                };
                let end = if !f.tracked {
                    Some(ReleaseReason::TrackingLost)
                } else if f.suppressed {
                    Some(ReleaseReason::Suppressed)
                } else if !f.held {
                    Some(ReleaseReason::Released)
                } else {
                    None
                };
                match end {
                    Some(reason) => {
                        out.events.push(Event::Released {
                            target,
                            reason,
                            held_ms: f.at_ms - since_ms,
                        });
                        // one last unpressed frame to the target at the last known ray (a
                        // surface scroll's pinned ray, so the panel still gets it)
                        out.ray = self
                            .scroll_pin
                            .filter(|_| surface)
                            .or(self.last_ray.map(fix));
                        out.send_to = vec![target];
                        out.pressed = false;
                        out.visible = f.tracked && f.ray.is_some() && !f.near;
                        self.phase = Phase::Idle;
                        // a plain release of a pinch that never moved: a click / right-click
                        let tap = (reason == ReleaseReason::Released)
                            .then(|| self.intent.as_ref().and_then(|i| i.release(f.at_ms)))
                            .flatten();
                        let scrolled = surface
                            && self
                                .intent
                                .as_ref()
                                .is_some_and(|i| i.gesture() == Gesture::Scroll);
                        if reason == ReleaseReason::Released && scrolled {
                            let s = self.settings.fling;
                            match self.release.release_velocity(&s) {
                                Some(rv) => match Fling::start(f.at_ms, rv.velocity, &s) {
                                    Some(fling) => {
                                        out.events.push(Event::FlingStart {
                                            target,
                                            velocity: fling.v0.to_array(),
                                            opening_ms: rv.opening_ms,
                                        });
                                        self.phase = Phase::Flinging {
                                            target,
                                            fling,
                                            // owned by the panel: on the scroll's pinned ray
                                            ray: self.scroll_pin.or(out.ray),
                                            travelled: 0.0,
                                        };
                                    }
                                    None => out.events.push(Event::FlingSkipped {
                                        target,
                                        speed: rv.velocity.length(),
                                    }),
                                },
                                None => out.events.push(Event::FlingSkipped { target, speed: 0.0 }),
                            }
                        }
                        if let Some(tap) = tap {
                            out.capture = Some(target);
                            out.events.push(Event::Tapped { target, tap });
                            out.select = tap == Tap::Click;
                            out.context = tap == Tap::RightClick;
                            self.phase = Phase::Tapping {
                                target,
                                tap,
                                since_ms: f.at_ms,
                                ray: out.ray,
                                frames: 1,
                            };
                        }
                        self.intent = None;
                    }
                    None => {
                        out.ray = if pinned {
                            Some(aim)
                        } else {
                            self.last_ray.map(fix)
                        };
                        out.send_to = vec![target];
                        out.pressed = f.at_ms - since_ms >= self.settings.prime_ms;
                        out.locked = Some(target);
                        out.capture = Some(target);
                        out.visible = f.ray.is_some();
                        out.hit_point = distance.and_then(|d| out.ray.map(|r| r.at(d)));
                        // M11: what the pinch means for a panel
                        if let (Some(i), Some(b)) = (self.intent.as_mut(), f.base) {
                            let before = i.gesture();
                            let g = i.step(f.at_ms, b);
                            if before == Gesture::Undecided && g != Gesture::Undecided {
                                out.events.push(Event::Gesture {
                                    target,
                                    gesture: g,
                                    after_ms: i.decided_ms().unwrap_or(0.0),
                                });
                            }
                        }
                        let g = self.intent.as_ref().map(|i| i.gesture());
                        out.gesture = g;
                        out.select = g == Some(Gesture::Drag);
                        // a scroll on a surface pins the pointer (and the beam) where the scroll
                        // was decided, so the panel keeps receiving it however far the hand
                        // drifts off its edge; the travel comes from the live ray (M13)
                        let live = (out.hit_point, out.ray);
                        if surface
                            && g == Some(Gesture::Scroll)
                            && let Some(lr) = out.ray
                        {
                            let pin = *self.scroll_pin.get_or_insert(lr);
                            out.draw = Some(lr);
                            out.ray = Some(pin);
                            out.hit_point = distance.map(|d| pin.at(d));
                        }
                        if surface
                            && g == Some(Gesture::Scroll)
                            && let (Some(hit), Some(ray)) = live
                        {
                            // natural direction: the content follows the hand, so moving the
                            // ray up scrolls down (positive) and moving it right scrolls left
                            if let Some(last) = self.scroll_last {
                                let d = hit - last;
                                let right = ray.dir.cross(Vec3::Y).normalize_or_zero();
                                let up = right.cross(ray.dir).normalize_or_zero();
                                let step = Vec2::new(d.dot(right), d.dot(up));
                                self.scroll_pos += step;
                                out.scroll = self.notches(step);
                            }
                            self.release.push(f.at_ms, self.scroll_pos, f.gap);
                            self.scroll_last = Some(hit);
                        }
                    }
                }
            }
            Phase::Tapping {
                target,
                tap,
                since_ms,
                ray,
                frames,
            } => {
                // hold the button for tap_ms and tap_min_frames, then one frame released
                out.ray = ray;
                out.send_to = vec![target];
                out.capture = Some(target);
                out.visible = f.tracked && f.armed && f.ray.is_some() && !f.near;
                if f.at_ms - since_ms < self.settings.tap_ms
                    || frames < self.settings.tap_min_frames
                {
                    out.select = tap == Tap::Click;
                    out.context = tap == Tap::RightClick;
                    self.phase = Phase::Tapping {
                        target,
                        tap,
                        since_ms,
                        ray,
                        frames: frames + 1,
                    };
                } else {
                    self.phase = Phase::Idle;
                }
            }
            Phase::NearOwned | Phase::EmptyPinch | Phase::Disarmed if f.held && f.tracked => {
                out.visible = matches!(self.phase, Phase::EmptyPinch) && f.ray.is_some() && !f.near;
                out.ray = f.ray;
            }
            _ => {
                self.phase = Phase::Idle;
                if f.tracked && press {
                    if f.near {
                        out.events.push(Event::PressIgnored {
                            reason: IgnoreReason::NearReach,
                        });
                        self.phase = Phase::NearOwned;
                    } else if !f.armed && !self.frozen.unwrap_or(self.aimed(f.at_ms)).2 {
                        out.events.push(Event::PressIgnored {
                            reason: IgnoreReason::NotArmed,
                        });
                        self.phase = Phase::Disarmed;
                    } else if let (Some(h), aimed_ray, _) =
                        self.frozen.unwrap_or_else(|| self.aimed(f.at_ms))
                    {
                        let from_onset = self.frozen.is_some();
                        let (correction, correction_deg) = if from_onset {
                            // zero blending: the pre-onset aim, however far the closure swung
                            match (f.ray, aimed_ray) {
                                (Some(l), Some(a)) => (
                                    Quat::from_rotation_arc(l.dir, a.dir),
                                    l.angle_to(&a).to_degrees(),
                                ),
                                _ => (Quat::IDENTITY, 0.0),
                            }
                        } else {
                            self.correction(f.ray, aimed_ray)
                        };
                        // M13: no freeze, no correction: the ray stays live (the anchor keeps it
                        // steady), only the target comes from before the onset
                        let freeze = self.settings.freeze_on_onset;
                        let (correction, pin) = if freeze || !from_onset {
                            (
                                if freeze { correction } else { Quat::IDENTITY },
                                freeze && from_onset,
                            )
                        } else {
                            (Quat::IDENTITY, false)
                        };
                        let distance = compact(&h, &self.settings).then_some(h.deepest);
                        let live = f.ray;
                        let aim = aimed_ray.or(live).unwrap_or(Ray {
                            origin: Vec3::ZERO,
                            dir: Vec3::NEG_Z,
                        });
                        let offset = match (pin, live) {
                            (true, Some(l)) => aim.origin - l.origin,
                            _ => Vec3::ZERO,
                        };
                        out.events.push(Event::Locked {
                            target: h.target,
                            at_ms: f.at_ms,
                            distance: h.deepest,
                            correction_deg,
                            from_onset,
                        });
                        self.phase = Phase::Locked {
                            target: h.target,
                            since_ms: f.at_ms,
                            distance,
                            correction,
                            aim,
                            offset,
                            pinned: pin,
                            surface: compact(&h, &self.settings)
                                && h.min_distance > -self.settings.surface_depth_m,
                        };
                        self.scroll_pin = None;
                        self.frozen = None;
                        self.intent = f
                            .base
                            .map(|b| PinchIntent::new(self.settings.intent, f.at_ms, b));
                        self.scroll_acc = (0.0, 0.0);
                        self.scroll_pos = Vec2::ZERO;
                        self.release.clear();
                        out.ray = if pin {
                            Some(aim)
                        } else {
                            f.ray.map(|r| Ray {
                                origin: r.origin,
                                dir: (correction * r.dir).normalize(),
                            })
                        };
                        // with quiet hover the target has not seen the ray yet: unpressed for
                        // `prime_ms` first (as a mouse moves onto something before it clicks),
                        // so the press is an edge it can act on
                        out.send_to = vec![h.target];
                        out.pressed = false;
                        out.locked = Some(h.target);
                        out.capture = Some(h.target);
                        out.visible = f.ray.is_some();
                        out.hit_point = distance.and_then(|d| out.ray.map(|r| r.at(d)));
                        // a scroll measures from where the pinch latched, so the content
                        // catches up with the hand's movement before the scroll was decided
                        self.scroll_last = out.hit_point;
                    } else {
                        out.events.push(Event::PressIgnored {
                            reason: IgnoreReason::NoTarget,
                        });
                        self.phase = Phase::EmptyPinch;
                        out.ray = f.ray;
                        out.visible = f.ray.is_some();
                    }
                } else if f.tracked
                    && f.armed
                    && !f.near
                    && !f.held
                    && let Some(r) = f.ray
                {
                    // quiet hover: drawn (with our own hit marker) but nothing compact hears it,
                    // so no panel and no desktop cursor moves until a pinch locks. Catch-all
                    // targets (the bead's sphere) do get it, unpressed, so the bead can show
                    // it is under the ray. While a closure is active the ray is frozen.
                    let (fh, fr) = match self.frozen {
                        Some((h, Some(fr), _)) if self.settings.freeze_on_onset => {
                            (h.into_iter().collect::<Vec<_>>(), fr)
                        }
                        _ => (f.ranked.clone(), r),
                    };
                    out.ray = Some(fr);
                    out.visible = true;
                    out.hit_point = fh
                        .iter()
                        .find(|h| compact(h, &self.settings))
                        .map(|h| fr.at(h.deepest));
                    out.send_to = f
                        .ranked
                        .iter()
                        .filter(|h| !compact(h, &self.settings))
                        .map(|h| h.target)
                        .collect();
                }
            }
        }
        // history of what the ray was on (only while tracked)
        if f.tracked {
            self.history
                .push_back((f.at_ms, f.ranked.first().copied(), f.ray, f.armed));
            while self
                .history
                .front()
                .is_some_and(|(t, ..)| f.at_ms - *t > 1000.0)
            {
                self.history.pop_front();
            }
        }
        self.prev_held = f.held && f.tracked;
        let why = if !f.tracked {
            "untracked"
        } else if out.visible {
            "shown"
        } else if f.near {
            "near"
        } else if !f.armed {
            "disarmed"
        } else if f.ray.is_none() {
            "no-ray"
        } else {
            "pinched-near"
        };
        if self.visible.map(|v| v.0) != Some(out.visible) {
            self.visible = Some((out.visible, why));
            out.events.push(Event::Visibility {
                visible: out.visible,
                why,
            });
        }
        out
    }
}
