# Ghost-hand guidance

Optional tutorial aid: after at least one confirmed natural demonstration, the lab can show a ghost hand beside (never on top of) the live hand — the person's own recorded pose, or a clearly labelled generic exemplar scaled to their hand — that fades over assisted takes, is never shown during held-out takes, and is recorded as cue provenance in every assisted take.

## Sub-features

- `natural-first`: personal ghost refused until a natural take of the target gesture is confirmed (falls back to a labelled generic exemplar).
- `personal-ghost`: the person's own joints at the pose apex, rigid-translated beside the live hand; no warping, no snapping of the self-hand.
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
- **Personal ghost.** `lab-harness.sh press "Ghost guidance"`; `shot ghost-personal` shows a magenta skeleton beside the yellow live hand and the label `GHOST — guidance only, not a target` / `personal: your take-…` below-left of the ghost.
- **Assisted take.** `press "Rec fit pinch"`, `hands play pinch`, `press "Stop take"`. `LAB_EVENT guidance {"opacity":0.6,"after":"assisted take"}`; `lab inspect` → that take has `prompt: personal_ghost` and `cue.source.take_id` = the natural take.
- **Held-out stays clean.** `press "Rec held-out pinch"`; `shot` shows no ghost; the take has `prompt: validation_no_cue`, `cue: null`.
- **Generic / off.** `press "Ghost guidance"` → generic (labelled synthetic); again → off.
- **All of the above, asserted:** `scripts/verify/gesture/drive-ghost-guidance.sh` (pixel counts of the ghost colour per frame + headers + events).

## Gotchas

- Ghost visibility is checked by counting magenta-ish pixels; the hand and zone colours were chosen not to collide. Magenta is reserved for the ghost: a purple button row once added ~960 "ghost" pixels to every frame and failed 3 checks (Measured 2026-11-08). Re-run `drive-ghost-guidance.sh` after any colour change.
- A personal ghost from the sim hand is SYNTHETIC like its source; it proves the mechanism, not the tutorial value. Whether ghosts help real people is UNVERIFIED (needs Taylor in the headset; research says guidance helps static matching but ghosts specifically are unproven).
- Assisted takes are included in Fit (reported per condition) but can never validate (validation accepts only no-cue held-out takes).
