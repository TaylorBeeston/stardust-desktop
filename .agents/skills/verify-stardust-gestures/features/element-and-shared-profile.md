# Gesture element and shared profile

An app adds hand gestures with one `Gesture` element; the element recognises with whatever revision the Gesture Lab activated machine-wide, hot-reloads it from disk, and waits for a valid release after every reload.

## Sub-features

- `element-callbacks`: `on_start`, `on_complete`, `on_end`, `on_cancel`, `on_scope`, `on_profile`, `on_frame`.
- `starter-until-activated`: before any activation the element uses the starter profile.
- `cross-process-reload`: the lab's `Activate (all apps)` writes ACTIVE; the separate demo process reloads it.
- `damaged-profile`: a truncated or newer-format ACTIVE leaves the demo on its last good revision with an error status and a `WARN` line; re-activating from the lab recovers.
- `examples`: `examples/gesture_element.rs` (asteroids element counting pinches) and `examples/queue_recognizer.rs` (plain molecules `InputQueue` + `GestureRecognizer` + `UpTracker`) run as real clients beside the lab and demo.
- `name-check`: `gestures::INDEX_PINCH` / `PALM_UP_HOLD`; an unknown name logs an error naming the known gestures (core-tested: `gesture_name_constants_match…`).
- `source-gate`: a revision validated for another declared source is not used (starter, reported). Core-tested only (`incompatible_source_falls_back…`); not asserted in a renderer run.

## How to get to it (user POV)

- App code: `Gesture::any().global(true).on_complete(|s, e| …).build()` (see `crates/stardust-gestures/src/bin/demo.rs`).
- Lab: press `Activate (all apps)` after committing a revision.

## Driving it with lab-harness.sh

Preconditions:

- Fresh run; the demo logs `DEMO_EVENT profile {"status":"starter (nothing activated)"}`.

- **Recognise under starter.** Run `lab-harness.sh hands play pinch`. Demo logs `gesture … "transition":"completed","revision":0` (not asserted by the journey; observed in demo logs).
- **Activate machine-wide.** Commit a revision in the lab (see verify-gesture-lab), then `lab-harness.sh press "Activate (all apps)"`. Within ~0.5 s the demo logs `profile {"revision":N}` and the lab logs `profile_status` with the same revision.
- **Recognise under the new revision.** Run `lab-harness.sh hands play rest` then `hands play pinch`. Demo logs `completed` with `"revision":N`.
- **Proof.** `drive-calibration-journey.sh` asserts all three; keep `demo-before-down.log` and `journey-summary.json`.
- **Examples.** Run `scripts/verify/gesture/drive-examples.sh` (or by hand: `lab-harness.sh example gesture_element`, then `example queue_recognizer`, then `hands play pinch` / `palm-up-hold`). Expect 8 PASS lines: the element example counts exactly one pinch and ignores palm-up, the queue example logs `EXAMPLE_EVENT index_pinch completed` and `palm_up_hold completed`, the demo still sees the same pinch, and no example logs WARN/ERROR.
- **Damaged profile.** Run `scripts/verify/gesture/drive-profile-robustness.sh`. It commits and activates rev 1, truncates the PRIVATE run's ACTIVE, pinches, writes a v2 ACTIVE, then presses `Activate (all apps)`. Expect 7 PASS lines and `robustness-summary.json` `passed: true`; the demo text reads `profile: error: … keeping rev 1` in `02-truncated.png` / `03-newer-format.png`.

## Gotchas

- Reload cancels a held gesture and requires a valid release first; a pinch held across activation never fires.
- The demo text is positioned for the 1280×720 verification camera and may clip on the right.
- `lab-harness.sh example <name>` copies `target/gesture-verify/release/examples/<name>`; build with `--examples` first or it refuses. `down` stops every `example-*` pid it recorded.
- Demo JSON keys are sorted (`detail` before `event`, `gesture` before `transition`); match with a regex, not a literal substring.
- The demo's `WARN` lines appear only because the harness sets `RUST_LOG=…,stardust_gestures=warn`; apps that install their own subscriber must enable that target to see them.
- Activation affects every add-on consumer on the machine that reads the same profile dir (`GESTURE_LAB_DATA_DIR` / `STARDUST_GESTURES_PROFILE_DIR`).
