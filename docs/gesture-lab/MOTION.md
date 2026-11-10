# Motion primitives (milestone 8)

These are time-dependent gesture primitives in `crates/hand-gestures/src/motion.rs`. This
note names the data shape first, as the M8 brief asks, and was written before the
detectors. It was updated after Lens's research came back (Roadie's 9:06 PM update).

Labels used throughout:
- **Measured:** from a test, a replay or a computation.
- **Inferred:** deduced from a measurement.
- **Guess:** a proposal.

## Why pinch-anchored (Roadie's update, from Lens's research)

- **A bare pose is never a command.** Pointing only aims, and palm-up only shows an affordance; a pinch, poke or grab commits.
- **Whole-arm waves and an always-on palm-up dial both fail,** on fatigue, false triggers and self-occlusion.
- **So the defaults hang off a pinch:**
  - **Pinch drag:** continuous; the translation while pinched (move, scroll).
  - **Pinch flick:** discrete; the hand's velocity at an observed pinch release gives a page event, e.g. paging the cylinder.
  - **Pinch roll:** continuous; the hand's twist about its own fingertip axis while pinched, used as a dial.
- **Swipe and the palm-up + circling-index dial are kept as experiments, off by default.** They exist to measure false fires, not as bindings.
- **No vocabulary is chosen here.** These are primitives; a binding decides what they do.

## Data shape

| Type | What it is |
|---|---|
| `TrajectoryPoint` | One observation's palm pose (position and orientation) plus the five fingertips, each `Option` (unknown stays unknown). |
| `Trajectory` | Per hand: a ring of at most 128 points spanning at most 1 s. It is *continuous by construction*: a gap longer than `engine.max_gap_ms` or a space change empties it, so velocity is never taken across a discontinuity. |
| `MotionEvent::Discrete` | Fired once: `kind`, `track`, `at`, `instance`, a `PlanarDirection` (left, right, up or down in the caller's `ViewBasis`), and the raw velocity it came from. |
| `MotionEvent::Continuous` | `Began → Updated… → Ended(reason) / Cancelled(why)`, with a `MotionValue`: a `Translation {total, step}` in metres, or an `Angle {total, step}` in radians. Angles are signed by the right-hand rule about the primitive's axis and unwrapped, so a dial can pass ±180°. |
| `TwoHandRelation` | The anchor hand's palm frame (origin; axis out of the palm), with the actor point's radial distance, height and angle in it. |
| `ClutchState` | Per hand: `AwaitRelease`, `Armed`, `Held` or `Suppressed`. All three pinch primitives share it. |
| `MotionSettings` | Every threshold, from the profile's `motion.*` parameters. |
| `Experiments` | Typed, in code, off by default: `swipe: Option<SwipeClutch>` and `anchored_circle`. |

## Clutch semantics (Roadie's update, item 2)

- **The clutch** is the pose engine's `index_pinch` latch on that hand. The engine owns pose hysteresis; this layer adds time.
- **Tracking loss counts as release.**
  - A missing hand, a gap or a stale tick ends a held pinch's primitives with `Ended(TrackingLost)`: the interaction stays where it was.
  - A lost release never flicks, because its velocity is unknown.
- **A poke or grab suppresses the other detectors.**
  - **Grab** is detected here: all four fingertips curled to the palm.
  - **Poke** is reported by the application (`set_poking`), because only the app knows a fingertip is pressing a surface.
  - Either one cancels the live primitives (`Cancelled(Suppressed)`), and nothing clutches again until the pinch is released.
- **Re-arming:**
  - A hand seen pinched without a release first (a new track, or after a loss or a suppression) must release once before it can clutch. This mirrors the engine's own rearm rule.
  - So a hand entering view already pinched never starts a drag mid-air.
- **Cancel, don't end, when the frame of reference breaks.** A recenter, a source replacement, a profile swap or an explicit reset cancels (`Cancelled(...)`): positions before and after aren't comparable.

**Where the clutch semantics live (my interpretation of "in the engine").** They are in the motion engine (`MotionEngine`), not the pose `Engine`:
- The pose engine is unchanged. On loss it still cancels (`Cancelled(TrackingLost)`), and it knows nothing of poke or grab, so its `index_pinch` press and `palm_up_hold` events are *not* suppressed by a grab.
- Why: changing it would bump `ENGINE_VERSION` and break replay equality for all 23 recorded takes, and every stored validation.
- Nothing calls `set_poking` yet, so poke suppression is proven only through the API (synthetic test).
- Open decision: should the pose engine adopt "loss = release" and "poke or grab suppresses" in a versioned engine v2?

## Profile parameters and hashes

- **Storage:** motion thresholds live in the same hot-reloaded profile, as `motion.*` parameters, so the lab and the add-on read them like any other parameter.
- **Hashes:** a `motion.*` value is stored, and hashed, *only when it differs from its default*. Every existing profile, stored revision and recorded take keeps its exact `definition_hash` (golden tests).
- **Trade-off (open decision):** changing a motion *default* changes no hash. `MOTION_ALGORITHM_VERSION` is carried on every motion event instead, and must be bumped when a default or an algorithm changes.

## Thresholds (starter guesses, not fitted)

| Parameter | Default | Meaning |
|---|---|---|
| `motion.drag.start_m` | 10 mm | the pinch point must move this far before a drag begins |
| `motion.flick.min_speed_mps` | 0.70 m/s | in-plane palm speed at an observed release |
| `motion.flick.window_ms` | 80 ms | velocity window ending at the release |
| `motion.flick.cooldown_ms` | 250 ms | between two flicks |
| `motion.roll.start_deg` | 15° | twist before a roll begins |
| `motion.grab.curl_m` | 50 mm | all four fingertips within this distance of the palm = a fist (releases 8 mm looser) |
| `motion.swipe.*` (experiment) | 0.15 m, 0.8 m/s, ≤450 ms, 400 ms cooldown | a stroke's distance, speed, duration and cooldown |
| `motion.circle.*` (experiment) | 90° within 1.5 s, 2–20 cm radius | how a circle begins, and the radius band |
| `motion.point.lead_m` (experiment) | 25 mm | how far the index must reach past the other fingers (releases at 70 %) |

Not in the profile: these are fixed in code (typed or structural):
- the clutch choice, and whether the experiments are on;
- the 100 ms of history a swipe needs;
- the return-stroke block, at twice the cooldown;
- the swipe's off-axis limit, at most 0.5 of the main axis;
- the circle's height band above the anchor palm, −3 to +30 cm.

## What is proven, and how (milestone 8)

- **Synthetic, Measured:** 16 tests in `crates/hand-gestures/tests/motion.rs`, covering:
  - clean drag, flick and roll;
  - a slow release and a depth release, which must not flick;
  - a reverse roll, and one past ±180°;
  - a 10° roll, which must not begin;
  - 30 s of jitter (2 mm, 3°), pinched or not, and at 5 cm from an anchor palm;
  - each clutch rule;
  - swipe: a clean stroke, a 0.15 m/s drift, the return stroke, a hand entering while moving, and the palm-leading clutch;
  - circle: 1.5 turns, a reverse, a 60° partial, not pointing, the anchor turning over, the anchor lost, and off by default;
  - determinism.
- **Real data, Measured:** `motion_false_fires_on_real_takes` on a copy of Taylor's 2026-11-09 session (numbers in STATUS.md, Milestone 8).
- **Not proven:**
  - **Real recall:** no real flick, roll, swipe or circle has been recorded.
  - **Renderer:** nothing in the lab draws these yet.
  - **Two hands:** no two-hand data exists.
