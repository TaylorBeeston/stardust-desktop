# Capture and review takes

A person records short, explicit, local takes of a natural index pinch and of things that should not trigger (rest, near-miss confusers), reviews them in the lab, and confirms the labels. Prompt-suggested labels are never treated as truth until confirmed.

## Sub-features

- `capture-fit-pinch` records one intended pinch into the Fit partition.
- `capture-fit-negative` records a no-pinch take (near-miss/rest) into Fit.
- `capture-heldout` records pinch/negative takes into SealedValidation with the no-cue prompt.
- `capture-seal` seals a take (hashes of inputs and live events) on Stop.
- `review-list` shows each take's partition, label state and observed minimum gap.
- `confirm-labels` turns prompt-suggested labels into user-confirmed revisions.
- `exclude-last` appends an Exclude label revision for the newest take.
- `delete-last`: `Delete last take` removes the newest take's raw data, labels and partition for good. It is refused while recording, and when any fit/validation report names the take (exclude it instead).
- `export`: `Export takes` copies every take with its labels and assignments to `data/exports/<ms>/` and writes `export.json`. Each copy is re-verified by loading it (hash check); an existing export is never overwritten.

## How to get to it (user POV)

- Press `Rec fit pinch` / `Rec fit negative` / `Rec held-out pinch` / `Rec held-out negative`, perform the movement, press `Stop take`.
- Read the `TAKES (newest first)` list on the right of the panel.
- Press `Confirm labels` after reviewing; press `Exclude last` to drop a bad take. `Delete last take` and `Export takes` live one level down, in the Inspector's right wing (press `Inspector` in the header).

## Driving it with lab-harness.sh

Preconditions:

- Baseline state; `lab inspect` shows `"takes": []` and `"head": 0`.

- **Record a pinch.** Run `lab-harness.sh press "Rec fit pinch"`, `lab-harness.sh hands play pinch`, `lab-harness.sh press "Stop take"`. The panel shows `● RECORDING fit pinch` during the take and the log has `LAB_EVENT take_begin` then `take_sealed` with `live_completions: 1`.
- **Record a negative.** Same with `"Rec fit negative"` and `hands play near-miss`. `take_sealed` has `live_completions: 0`.
- **Review before confirming.** Run `lab-harness.sh shot review-unconfirmed`. Rows read `[Fit] UNCONFIRMED min gap 9.0 mm` (pinch) and `30.0 mm` (near-miss).
- **Fit refuses unconfirmed data.** Run `lab-harness.sh press "Fit"`. `LAB_EVENT fit` outcome `insufficient_evidence` with `have 0` confirmed takes.
- **Confirm.** Run `lab-harness.sh press "Confirm labels"`. `LAB_EVENT labels_confirmed {"count":N}`; rows change to `confirmed`.
- **Proof.** Run `lab-harness.sh lab inspect`: every take has `label_origin: "user_confirmed"`, `label_revisions: 2`, a `seal` with `inputs_hash`, the requested `partition`, and `declared_source: {"kind":"reported","value":"gesture-sim-hands SYNTHETIC"}`.
- **Exclude.** Run `lab-harness.sh press "Exclude last"`; `inspect` lists the take under `excluded` and its label log grows by one revision.
- **Exclude, delete, refuse, export (whole path).** Run `scripts/verify/gesture/drive-take-management.sh`. Expect 9 PASS lines:
  - the excluded take is absent from the fit;
  - deleting a take the fit used is refused (`LAB_EVENT take_delete_refused` with report names);
  - an unused take is deleted (`take_deleted`, its three folders gone);
  - the export lists exactly the remaining takes with identical seals;
  - replay is equal.

## Gotchas

- `Delete last take` has no confirmation step; it only ever touches the newest, unused take (re-recording is the cost of a mis-press). The delete is real (personal data), not a move to a trash folder.
- Exports are local folders inside the data dir; nothing is uploaded. They contain raw hand data.
- A press registers on the lab's next frame; `press` waits for `UI_PRESSED`. If it times out, check frame stalls in `logs/lab.log`.
- Hands outside the observation zone are not observed at all; a take then seals with `n_observed: 0`.
- Takes are append-only; there is no delete in this slice (deletion/export UI is unimplemented).
- Labels are take-level counts (`index_pinch ×1` or negative), not precise onset/offset intervals.
