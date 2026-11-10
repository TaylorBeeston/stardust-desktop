# Motion primitives (milestone 8)

The motion layer, `hand_gestures::motion::MotionEngine`, runs beside the pose `Engine`. It takes the same inputs plus the engine's latches. The defaults are pinch-anchored primitives (drag, flick and roll) sharing one clutch per hand. The swipe and the two-hand anchored circle are experiments and stay off by default. Design: `docs/gesture-lab/MOTION.md`.

## Sub-features

- `pinch-drag`: Began after 1 cm, Updated each sample, Ended(Released) on release, carrying the total translation.
- `pinch-flick`: one discrete event on an observed fast release. A slow release never fires, and neither does a mostly-depth one. Has a cooldown.
- `pinch-roll`: a signed, unwrapped twist about the hand's fingertip axis. It begins after 15°; a smaller turn never begins.
- `clutch-loss`: Missing, a gap or a stale tick ends the gesture with Ended(TrackingLost), with no flick. The hand must release before clutching again.
- `clutch-suppress`: a grab (fist) or a poke (`set_poking`) cancels with Suppressed. Nothing clutches again until the pinch is released.
- `clutch-rearm`: a hand that appears already pinched never drags.
- `frame-breaks`: a recenter, source replacement or profile swap cancels; it does not end.
- `jitter`: 30 s of jitter (2 mm, 3°) fires nothing, pinched or not, and the anchored circle never begins.
- `experiments`: the swipe (no clutch, palm-leading or pinch; it blocks the return stroke and needs 100 ms of history) and the anchored circle (signed, with a 90° start, ending on anchor turnover or loss). Both are off by default.
- `profile-params`: `motion.*` thresholds are stored and hashed only away from their defaults. Golden hashes stay unchanged.
- `real-takes`: false fires on a COPY of a real session (env-gated).

## How to get to it (user POV)

- Call `MotionEngine::new(&profile)`, then `.push(&input, &frame)` after each `engine.push`. Use `.set_poking(track, bool, at)`, `.replace_profile(&p, at)`, and `.with_experiments(...)` for the lab only.

## Driving it with core-verify.sh

Preconditions:

- Launch build done.

- **Primitives.** Run `core-verify.sh pinch_`. Expect the four `pinch_drag/flick/roll` tests `ok`.
- **Clutch.** Run `core-verify.sh tracking_loss_counts_as_release`, `core-verify.sh grab_and_poke`, `core-verify.sh already_pinched` and `core-verify.sh cancel_not_end`. Expect `ok` for each.
- **Jitter.** Run `core-verify.sh thirty_seconds_of_jitter`. Expect `ok`.
- **Experiments.** Run `core-verify.sh swipe` and `core-verify.sh anchored_circle`. Expect `ok`.
- **Hashes.** Run `core-verify.sh motion_parameters_leave_existing` and `core-verify.sh stored_and_hashed_only_away`. Expect `ok`.
- **Real takes** (personal data, so use a copy only):
  - Command: `GESTURE_LAB_REAL_DATA=<copy> cargo test --offline -p gesture-lab --test real_data -- --nocapture`.
  - Read the `M8 …` lines, and check that `real_revisions_and_takes_keep_their_hashes_after_motion_parameters` is `ok`.

## Gotchas

- All the motion tests are SYNTHETIC. They prove the semantics, not human recall, and no real flick, roll, swipe or circle has been recorded yet.
- The real-data numbers in the M8 report come from about 2.7 min of calibration takes: right hand only, at about 34 Hz. The two-hand circle can't fire on that data, so its zero says nothing.
- Twist and angle signs follow the right-hand rule about the axis: the fingertip axis for roll, and the axis out of the anchor palm for the circle.
