# Gesture Lab verification map

Maintained source of user-facing paths for the Gesture Lab (`io.github.TaylorBeeston.GestureLab`). Read this index, then use the matching feature file as the recipe. Harness: `scripts/verify/gesture/lab-harness.sh` (abbreviated `lab-harness.sh` below).

## Baseline preconditions

- Private release build done (`SKILL.md` Launch step 1).
- `lab-harness.sh up` succeeded from an empty run dir and `lab-harness.sh doctor` reports 0 BAD.
- The sim hand rests on the capture stage below the panel (`STAGE_PALM` in the lab log); the inspector's evidence wing shows `hands routed here: 1` once it is up.
- Never drive an instance this run did not start; never the live `stardust-0`.

## Driving conventions

- Controls by id: `lab-harness.sh press "<id>"` (revealed through their step chip when hidden). Dials by name: `lab-harness.sh turn "<dial>" <deg>`. The same with the simulated hand: `hand-press` / `hand-turn` (see `hand-path-interaction.md`).
- Hands: `lab-harness.sh hands play <script>`; all hand data is SYNTHETIC.
- Pair every action with its `UI_PRESSED`/`LAB_EVENT` log line, a frame (`shot`), and a read-only `lab inspect`.
- Start from the baseline state unless a recipe says otherwise.

## Proof and skip reporting

- Proof = action + resulting frame + persisted side effect read back + (for takes) replay equality.
- A path not driven in a run is reported as not verified, never as covered by another path.
- Headset-only behaviour stays UNVERIFIED (see `SKILL.md`).

## Feature entry contract

Each file: H1 title, one paragraph, then exactly `Sub-features`, `How to get to it (user POV)`, `Driving it with lab-harness.sh`, `Gotchas`.

## Features

| Feature | File | Status (2026-11-08) |
|---|---|---|
| Capture natural pinches + negatives, review, confirm labels | [capture-and-review.md](./capture-and-review.md) | DRIVEN by journey; exclude-last, delete-last and export DRIVEN by `drive-take-management.sh` |
| Replay with missing-data/time/source boundaries | [replay-boundaries.md](./replay-boundaries.md) | equality + dropout DRIVEN via UI; recenter/source change core-tested only (no UI trigger) |
| Inspect gate explanations, adjust physical-unit dials | [explain-and-dial.md](./explain-and-dial.md) | pinch dial DRIVEN; palm-up dial driven ad hoc, not in journey |
| Validate on whole held-out, no-cue takes | [held-out-validation.md](./held-out-validation.md) | pass + viewed-take refusal DRIVEN; failure/retire path core-tested only |
| Ghost-hand guidance (personal/generic, fade, held-out no cue, provenance) | [ghost-guidance.md](./ghost-guidance.md) | DRIVEN (`drive-ghost-guidance.sh`) |
| Palm-up fitting + per-gesture validation | [palm-up-fitting.md](./palm-up-fitting.md) | DRIVEN (`drive-palm-up-fit.sh`) |
| Open-hand pose fitting + activation-based validation | [open-hand-fitting.md](./open-hand-fitting.md) | DRIVEN (`drive-open-hand-fit.sh`) |
| Time-range labels (suggest, trim, confirm; episode validation) | [time-range-labels.md](./time-range-labels.md) | DRIVEN (`drive-time-ranges.sh`) |
| Guided flow (Pick → Teach → Try → Save → Play), demo ghost, playground, Done/Close (milestone 7) | [guided-flow-and-playground.md](./guided-flow-and-playground.md) | DRIVEN (`drive-guided-flow.sh`, `drive-playground.sh`, `drive-every-control.sh`) |
| Buttons and dials operated by the simulated hand (poke, pinch-turn, capture) | [hand-path-interaction.md](./hand-path-interaction.md) | DRIVEN (`drive-hand-path.sh`; every control: `drive-every-control.sh`) |
| Guided stepper, reveal protocol, meters, verdict, celebration, inspector, stage | [guided-stepper-and-visuals.md](./guided-stepper-and-visuals.md) | DRIVEN by every drive (reveal) + `drive-hero-shots.sh` frames; look judged by eye, not asserted |
| Commit / undo / reload / activate with neutral rearm | [commit-undo-activate.md](./commit-undo-activate.md) | commit, refused commit, undo, activate + rearm, restart + reload DRIVEN; held-pinch activation core-tested only |
