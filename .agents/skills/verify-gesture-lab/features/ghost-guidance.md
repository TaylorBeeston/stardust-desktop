# Ghost-hand guidance

Optional tutorial aid: after at least one confirmed natural demonstration, the lab can show a ghost hand pinned in the capture stage (so you can move your hand into it and line up) — the person's own recorded pose, or a clearly labelled generic exemplar scaled to their hand — that fades over assisted takes, is never shown during held-out takes, and is recorded as cue provenance in every assisted take.

## Sub-features

- `natural-first`: personal ghost refused until a natural take of the target gesture is confirmed (falls back to a labelled generic exemplar).
- `personal-ghost`: the person's own joints at the pose apex, rigid-translated so its palm sits on the stage's palm point (`guidance::PLACEMENT`); no warping, no snapping of the self-hand. Each ghost joint warms from ice to amber as the matching live joint comes within ~1.5 cm; dashed pull lines run from live to ghost fingertips; a label beside the stage reads `line up with the ghost · N%`.
- `generic-ghost`: SYNTHETIC exemplar uniformly scaled (0.7–1.3) to the live palm→middle-tip length, labelled GENERIC.
- `fade`: opacity 1.0 → 0.6 → 0.3 → off over assisted fit takes.
- `heldout-no-cue`: held-out takes record `validation_no_cue`, no cue, and the ghost is hidden while they record.
- `provenance`: assisted takes carry `cue {mode, source, opacity, placement}`; labels keep the prompt condition; Fit reports natural vs assisted positives.
- `most-limiting`: the evidence column names the target pose's most limiting gate in physical units.

## How to get to it (user POV)

- Record and confirm a natural `Rec fit pinch`, then press `Ghost guidance` (cycles off → personal → generic → off).

## Driving it with lab-harness.sh

Preconditions:

- Baseline run (`lab-harness.sh up`, doctor 0 BAD).

- **Natural first.** `lab-harness.sh press "Rec fit pinch"`, `hands play pinch`, `press "Stop take"`, `press "Confirm labels"`.
- **Personal ghost.** `lab-harness.sh press "Ghost guidance"`; `shot ghost-personal` shows a translucent, breathing ice-blue hand in the stage dome (the drive hides the sim hand for the frame so the ghost is alone). The button reads `Ghost: yours` / `Ghost: generic` / `Ghost: off`.
- **Assisted take.** `press "Rec fit pinch"`, `hands play pinch`, `press "Stop take"`. `LAB_EVENT guidance {"opacity":0.6,"after":"assisted take"}`; `lab inspect` → that take has `prompt: personal_ghost` and `cue.source.take_id` = the natural take.
- **Held-out stays clean.** `press "Rec held-out pinch"`; `shot` shows no ghost; the take has `prompt: validation_no_cue`, `cue: null`.
- **Generic / off.** `press "Ghost guidance"` → generic (labelled synthetic); again → off.
- **All of the above, asserted:** `scripts/verify/gesture/drive-ghost-guidance.sh` (pixel counts of the ghost colour per frame + headers + events).

## Gotchas

- Ghost visibility is checked by counting bright-ice pixels inside the stage's projected box (`UI_STAGE_BOX` in the lab log) with the sim hand hidden, relative to the no-ghost `before` frame. The stage's own tick marks give a constant baseline (~190 px, Measured 2026-11-09). Aligned ghost joints turn amber, so never count the ghost with a live hand on top of it. Re-run `drive-ghost-guidance.sh` after any colour change. (Before milestone 6 the ghost was magenta and floated 16 cm beside the moving hand.)
- A personal ghost from the sim hand is SYNTHETIC like its source; it proves the mechanism, not the tutorial value. Whether ghosts help real people is UNVERIFIED (needs Taylor in the headset; research says guidance helps static matching but ghosts specifically are unproven).
- Assisted takes are included in Fit (reported per condition) but can never validate (validation accepts only no-cue held-out takes).
