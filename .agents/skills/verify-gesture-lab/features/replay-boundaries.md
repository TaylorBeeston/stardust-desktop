# Replay with missing-data, time and source boundaries

Every take can be replayed from its start with the exact engine and profile the live take engine used; replay must reproduce the live event log exactly, including cancellations caused by tracking loss.

## Sub-features

- `replay-equality` replays each sealed take and compares with `live-events.jsonl`.
- `replay-tamper` rejects a take whose raw inputs changed after sealing.
- `replay-dropout` reproduces `cancelled:trackinglost` when the hand vanishes mid-pinch.
- `replay-profile-hash` refuses replay if definitions/algorithm versions changed.

## How to get to it (user POV)

- Run `gesture-lab replay` (all takes) or `gesture-lab replay --take <id>` against the lab data dir.
- Record a take while the hand drops out (`pinch-dropout`) and replay it.

## Driving it with lab-harness.sh

Preconditions:

- At least one sealed take (see capture-and-review).

- **Replay all.** Run `lab-harness.sh lab replay`. Exit 0; each line has `"equal":true` and `live_events == replay_events`.
- **Dropout take.** Run `lab-harness.sh press "Rec fit pinch"`, `lab-harness.sh hands play pinch-dropout`, `lab-harness.sh press "Stop take"`, then `lab-harness.sh lab replay --take <id>`. Equal, and the take's live log shows `started, completed, cancelled:trackinglost` (never `ended`).
- **Proof.** Keep `replay.jsonl` and `final-data/takes/<id>/live-events.jsonl` in evidence.

## Gotchas

- The dropout recipe is not part of `drive-calibration-journey.sh`; it was driven manually through the UI on 2026-11-08 (live log `started, completed, cancelled:trackinglost`, replay equal) and is also covered by `cargo test -p gesture-lab every_take_replays_to_exactly_the_live_event_log`.
- Recenter and source replacement have no UI trigger in this slice; they are core-tested only.
- Exact duplicate inputs are not recorded (the engine ignores them); that is intended.
