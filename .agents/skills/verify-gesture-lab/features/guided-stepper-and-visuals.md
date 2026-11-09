# Guided stepper, reveal protocol and visuals

Since milestone 6 the lab shows one step at a time. Since milestone 7 the rail has five steps, Pick → Teach → Try → Save → Play (the flow itself: `guided-flow-and-playground.md`). Under the rail a card holds that step's copy, a visual (tiles, take chips, threshold track with "caught N", the Save verdict, the playground's challenges) and one or two buttons. Everything else lives in the Inspector, which now also holds the whole expert pipeline (Rec fit/held-out, Confirm, Exclude, Fit, Validate, Commit, Activate, Undo, ghost, ranges): two wings turned ±45° toward you, with the raw evidence and session text, `Delete last take` and `Export takes`. Below the panel sits the capture stage, a floor disc with ticks and a faint dome, where the live hand, its shadow and a pinned ghost appear. Design and the guidance used: `docs/gesture-lab/DESIGN.md`.

## Sub-features

- `steps`: each rail chip (`Step: Pick` … `Step: Play`) is a poke target. The current step is amber, done steps carry an ice check, and the first step not yet done breathes at 0.5 Hz. On start the lab opens at the first step not yet done.
- `homes`: every control has exactly one home (`UI_HOME "<id>" "<chip>" "<needs>"` in the lab log).
  - Rec buttons depend on the target: `Rec fit pinch` exists only while the target is pinch.
  - `Stop take` replaces the step's buttons while recording, in its own slot.
  - Range dials and `Next range` appear only once ranges are suggested.
  - `Pinch enter`, `Palm-up enter` / `Palm-up hold` and `Open-hand enter` appear in Try only for their target.
  - Expert controls home on `Inspector`; `Close lab` / `Done: back` home on `Done`.
- `layout-log`: every layout change logs `UI_LAYOUT {"seq","step","inspector","target","recording","controls":[{id,kind,screen,world,yaw,size|r}]}`. Each control logs `UI_READY "<id>"` once its field exists and `UI_GONE "<id>"` when removed.
- `meter`: the target's most limiting gate as a track. Amber shows the pass band, a hatched band the hysteresis between enter and exit, and an eased needle the live value; the number beside it reads `● on` while the pose is latched.
- `fit-track`: the same track for the draft thresholds, with fit takes marked (amber dots for positives, rose rings for near-misses). The target's dial sits to its right.
- `verdict`: a glyph (✓ / ✗ / !), its colour and a word (Passed / Failed / Not enough evidence), plus recall, false and double counts. A passed validation, and an activation that makes HEAD live, each play one 1.6 s celebration: a ring and sparks, and on activation also a ripple across the stage floor.
- `stage`: hand shadow on the floor; `HAND HERE` on the far rim when no hand is present; the pinned ghost with its alignment label.

## How to get to it (user POV)

Poke a step chip to move between steps. Poke `Inspector` in the header to open or close the wings.

## Driving it with lab-harness.sh

- `lab-harness.sh controls`: the shown controls and every home.
- `press` / `turn` / `hand-press` / `hand-turn` reveal a hidden control the way a person would:
  1. press its home chip (with the same input: pointer for `press`, the hand's poke for `hand-press`);
  2. wait for the control's `UI_READY`;
  3. act.

  They fail loudly if the control never appears, for example a target-specific button while another target is chosen. Revealing never changes the target.
- `scripts/verify/gesture/drive-every-control.sh`: every declared button poked by the simulated hand (exactly one press each) and every dial turned by it. No pointer is used.
- `scripts/verify/gesture/drive-hero-shots.sh [--before]`: the design-review frames (overview, guided step, ghost alignment, fit review, validated, activated, inspector).
  - Optional: `GESTURE_NO_DEMO=1` leaves the add-on demo out of the frame.
  - Optional: `GESTURE_CAM=x,y,z` moves the flatscreen camera; the lab projects its click targets from the same position.

  `scripts/verify/gesture/contact-sheet.py BEFORE AFTER OUT.png` builds the before/after grid.

## Gotchas

- **IPC size limit.** gluon messages are capped at **8192 bytes** (`strong-ipc` `MAX_MESSAGE_SIZE`). A `Lines` set over about 230 points is rejected and its element silently draws nothing. The lab splits lines with `ui::geom::chunks` (about 6 KB each); keep any new line-heavy drawing chunked (Measured 2026-11-09: the rail, stage and ghost vanished until chunked).
- **Translucent surfaces wash out text.** The server blends every BLEND surface order-independently, so text in front of a translucent plate gets mixed into it. Solid surfaces (plates, caps, wells, knob) are written as OPAQUE glTF (`Mesh::solid`).
- **No curved text.** Text and controls are flat planes. On a concave cylinder a tangent plane recedes behind the surface (about 11 mm at 10 cm), so long labels vanished behind an opaque curved plate. Panels are therefore flat facets (main, and wings at ±45°).
- **Meshes near their origin.** A mesh whose vertices were authored half a metre from its model origin never rendered (Measured; cause not established). Every mesh is built around its own centre and placed with a transform.
- **Fixed window size.** The flatscreen window stays 1280×720 whatever the X display size, so screenshots and click targets are always 1280×720.
- **Model resources are fixed at creation.** asteroids `Model` ignores a resource change on an existing element (a TODO in its `diff`), so a button whose look changes (Commit primary → secondary) kept its amber cap. Caps are therefore keyed by id *and* look (Measured 2026-11-09 in the final hero frame, then fixed).
- **Double presses under load.** molecules' `pressed()` repeats on every queued frame a lagging client runs. `PokeButton` checks `handle_events()` first; asteroids' `Button` does not. `drive-every-control.sh`'s "exactly once" check is the guard (it caught this at about 9 fps).
- **Server deaths are not the lab.** If the private server dies with `memory allocation of ~1.4e18 bytes failed`, that is its cpal/ALSA audio thread under host load (debug-info backtrace, 2026-11-09). The harness's null ALSA device prevents it. Check `stress-server.sh` before blaming the lab, and run it on the pre-M6 build as a control.
- **Live-state text.** Text colour can't change after creation (asteroids `Text` has no colour setter), so coloured labels are keyed by colour and recreated when it changes.
