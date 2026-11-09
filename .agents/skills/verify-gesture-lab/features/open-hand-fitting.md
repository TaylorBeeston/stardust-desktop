# Open-hand fitting (pose-level recipe)

Fit the open-hand pose thresholds (fingertip spread enter/exit) from your own takes and validate them on held-out takes. Open hand is a pose, not a temporal gesture: it has no hold/rearm recipe, so validation counts the pose switching on (rising edges of its latch) instead of gesture completions.

## Sub-features

- `open-takes`: `Rec fit open hand` / `Rec held-out open hand` (intent `open_hand`). Review rows show `peak spread N mm` and `pose (validated by activations)`.
- `open-fit`: `fit_open_hand`. Enter goes between the widest negative peak and the narrowest open-hand peak, maximising clearance; bounded ±15 mm from baseline; ≥4 mm separation, else `conflicting_intents`. Exit keeps the baseline hysteresis width.
- `open-validate`: `pose.open_hand.*` changes require `open_hand` held-out data. Recall = an activation in each positive take; false = activations in negative takes. Before the first commit, the starter is validated whenever open-hand held-out positives exist.
- `target`: step 1 (Choose) has three tiles, `Target: pinch` / `Target: palm-up` / `Target: open hand` (`session.set_target`; choosing the current target changes nothing). Guidance, ghost apex and range suggestions (spread ≥ 85 mm) follow the target.

## How to get to it (user POV)

- Step 1 (Choose) → `Open hand`. Step 2 (Record) records fit takes (`Record a open hand` = `Rec fit open hand`, `Record a near-miss`), step 3 (Test) the held-out ones; then Review → `Confirm labels`, Fit, Validate, Activate → `Commit`.

## Driving it with lab-harness.sh

Preconditions:

- Baseline (`README.md`).

- **Whole recipe.** Run `scripts/verify/gesture/drive-open-hand-fit.sh`. It presses `Target: open hand`, records the fit takes (open-hand ×2, half-open, rest) and the held-out takes, then validates the STARTER (it must fail), fits, records fresh held-out takes, validates (pass) and commits. Expect 8 PASS lines; `open-summary.json` shows enter ≈ 91 mm, the starter's `false_events` 1, and the fitted profile 2/2 recalled with 0 false.
- **Sim scripts:** `hands play open-hand` (spread ~98 mm), `hands play half-open` (~84 mm, a confuser above the starter's 80 mm enter).

## Gotchas

- There are no `open_hand` gesture events anywhere (lab preview, demo, `Gesture` element). Apps can't subscribe to open hand yet; adding a gesture would change the definition hash and invalidate saved revisions (a decision for Taylor).
- `palm-up-hold` takes spread 90 mm, so under the starter (enter 80 mm) palm-up takes also open the hand. As negatives they push the fitted enter above 90 mm.
- Evidence is the PEAK spread, like pinch's minimum gap; a one-frame spike counts. Real-hand jitter is untested.
- Time ranges for open hand are suggested, but are only used if confirmed; the drive uses whole takes.
