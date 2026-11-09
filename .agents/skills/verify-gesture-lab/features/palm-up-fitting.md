# Palm-up fitting

The lab fits the palm-up hold's alignment thresholds from natural palm-up takes and confusers (tilts, brief flips, other gestures), using the alignment actually held for the whole hold window, and validates any changed gesture on its own held-out takes before a commit.

## Sub-features

- `target`: the step-1 tiles (`Target: pinch` / `Target: palm-up` / `Target: open hand`) switch Fit, the ghost, the live meter and the record buttons between targets.
- `sustained-feature`: per take, the highest alignment held continuously for the hold time (unknown samples break a window).
- `bounded-fit`: enter between the strongest negative and the weakest positive, within ±0.25 of baseline; exit keeps the baseline width; hold time is NOT fitted (dial).
- `conflict`: overlapping positives/negatives → `ConflictingIntents`, draft untouched.
- `per-gesture-validation`: every gesture whose parameters differ from HEAD must pass on its own held-out data; takes intended for another gesture are negatives; changed parameters no recipe covers (open hand, engine) block the pass. Before the first commit, every gesture with held-out positives is validated.

## How to get to it (user POV)

- Step 1 → `Palm up`, then step 2 `Record a palm-up` (`Rec fit palm-up`), step 3 `Test a palm-up` (`Rec held-out palm-up`), the near-miss buttons, `Confirm labels`, `Fit`, `Validate`, `Commit`, `Activate (all apps)`.

## Driving it with lab-harness.sh

Preconditions:

- Baseline run.

- **Target.** `lab-harness.sh press "Target: palm-up"` → `LAB_EVENT target {"target":"palm_up_hold"}`.
- **Fit data.** For each of `palm-up-hold` ×2 (button `Rec fit palm-up`) and `palm-tilt`, `palm-up-brief` (button `Rec fit negative`): `press "<button>"`, `hands play <script>`, `press "Stop take"`; then `press "Confirm labels"`.
- **Fit.** `press "Fit"` → `LAB_EVENT fit` candidate `pose.palm_up.alignment.enter 0.80→0.76`, exit `0.65→0.61`, explanation `weakest held alignment 0.97 over 300 ms … strongest held alignment 0.55`.
- **Validate.** Same four scripts with the held-out buttons; `Confirm labels`; `press "Validate"` → `palm_up_hold: held-out 2/2 recalled | false 0`.
- **Use it.** `Commit`, `Activate (all apps)`, `hands play rest`, `hands play palm-up-hold` → `preview_gesture palm_up_hold completed` with `profile_revision 1` in the lab and `DEMO_EVENT gesture … palm_up_hold … revision 1` in the demo.
- **All asserted:** `scripts/verify/gesture/drive-palm-up-fit.sh`.

## Gotchas

- "Up" comes from the server's `stardust-stage` reference expressed in the lab's frame when available (`up_source: stage_reference`), else the lab frame's +Y (`assumed_space_convention`); the evidence column says which. `scripts/verify/gesture/drive-gravity-up.sh` proves it with a 40°-tilted lab frame. That the stage is truly gravity-aligned in XR is Inferred from OpenXR's STAGE definition — UNVERIFIED until the headset session.
- `palm-up-brief` peaks at 0.95 but only ~150 ms: it is a confuser for the HOLD, not for the pose.
- Fitting palm-up after a pinch commit requires palm-up held-out takes; pinch data alone gives `InsufficientEvidence` for `palm_up_hold`.
