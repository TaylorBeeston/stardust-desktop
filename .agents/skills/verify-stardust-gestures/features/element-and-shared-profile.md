# Gesture element and shared profile

An app adds hand gestures with one `Gesture` element; the element recognises with whatever revision the Gesture Lab activated machine-wide, hot-reloads it from disk, and waits for a valid release after every reload.

## Sub-features

- `element-callbacks`: `on_start`, `on_complete`, `on_end`, `on_cancel`, `on_scope`, `on_profile`, `on_frame`.
- `starter-until-activated`: before any activation the element uses the starter profile.
- `cross-process-reload`: the lab's `Activate (all apps)` writes ACTIVE; the separate demo process reloads it.
- `damaged-profile`: a truncated or newer-format ACTIVE leaves the demo on its last good revision with an error status and a `WARN` line; re-activating from the lab recovers.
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
- **Damaged profile.** Run `scripts/verify/gesture/drive-profile-robustness.sh`. It commits and activates rev 1, truncates the PRIVATE run's ACTIVE, pinches, writes a v2 ACTIVE, then presses `Activate (all apps)`. Expect 7 PASS lines and `robustness-summary.json` `passed: true`; the demo text reads `profile: error: … keeping rev 1` in `02-truncated.png` / `03-newer-format.png`.

## Gotchas

- Reload cancels a held gesture and requires a valid release first; a pinch held across activation never fires.
- The demo text is positioned for the 1280×720 verification camera and may clip on the right.
- The demo's `WARN` lines appear only because the harness sets `RUST_LOG=…,stardust_gestures=warn`; apps that install their own subscriber must enable that target to see them.
- Activation affects every add-on consumer on the machine that reads the same profile dir (`GESTURE_LAB_DATA_DIR` / `STARDUST_GESTURES_PROFILE_DIR`).
