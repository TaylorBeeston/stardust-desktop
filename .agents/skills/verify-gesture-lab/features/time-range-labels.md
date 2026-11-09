# Time-range labels

A take can hold several intended episodes: the lab suggests time ranges from a simple feature-trace heuristic (typed `ModelSuggested`, never counted), the person trims the first range with dials and confirms, and from then on fit and validation treat each confirmed range as one episode and the time outside the ranges as negative, reporting onset latency from range start.

## Sub-features

- `suggest`: `Suggest ranges` (newest take) — heuristic (pinch gap ≤ 40 mm / palm-up ≥ 0.5, merge < 150 ms, pad 200 ms), stored as a ModelSuggested label revision.
- `trim`: `Range start` / `Range end` dials (500 ms per turn, ±1 s) adjust the selected pending range; `Next range` cycles the selection; trimmed ranges stay ordered and never overlap.
- `confirm`: `Confirm labels` appends a UserConfirmed revision with the trimmed ranges and count = number of ranges; the suggestion stays in history; raw takes are never rewritten.
- `episode-validation`: recall per range, duplicates within a range, completions outside every range = false activations, negative exposure = tracking-valid time outside the ranges, latency median/p95 in the report notes.
- `range-fit`: Fit uses one positive segment per range and negative runs outside them.

## How to get to it (user POV)

- Record a take, press `Suggest ranges`, read `RANGES SUGGESTED … 0.84-1.74s, …` in the session panel, turn the Range dials if needed, press `Confirm labels`.

## Driving it with lab-harness.sh

Preconditions:

- Baseline run.

- **Multi-episode take.** `lab-harness.sh press "Rec held-out pinch"`, `hands play pinch-x3`, `press "Stop take"`.
- **Suggest.** `press "Suggest ranges"` → `LAB_EVENT ranges_suggested` with 3 ranges; take row shows `SUGGESTED ranges …`.
- **Trim.** `lab-harness.sh turn "Range start" -72` (clockwise ≈ +100 ms) → `LAB_EVENT dial {"id":"range.start_ms",…}`; panel shows `trim start +100 ms`.
- **Trim another range.** `press "Next range"` → `LAB_EVENT range_selected {"selected":1}`; `turn "Range end" 72` (≈ −100 ms) trims range 2's end only.
- **Confirm.** `press "Confirm labels"` → `labels_confirmed` with `ranges`; the take's newest annotation revision is `user_confirmed` with the first `start_ns` moved by exactly the dial value.
- **Validate.** Record a held-out pinch and a held-out negative, confirm, `press "Validate"` → passed, `index_pinch.range_episodes = 3`, no duplicates, three latencies.
- **All asserted:** `scripts/verify/gesture/drive-time-ranges.sh`.

## Gotchas

- A trim that would push a range into the previous one is clamped to the previous end; a trim that would empty a range is ignored.
- Without confirmed ranges, a multi-episode take counted at take level fails on "duplicate completions" (by design).
- Latency is relative to human-trimmed, uncertain boundaries; it is not an end-to-end system latency.
- Suggestions come from the same sample stream as recognition; the heuristic is generous and can include transitions — that is why a person must confirm.
