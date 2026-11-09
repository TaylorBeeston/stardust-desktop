# Profiles and lab data lifecycle

Profiles validate instead of silently fixing; the lab domain keeps raw takes immutable, labels and splits as append-only revisions, fits bounded parameters, validates on sealed takes, and commits immutable revisions through compare-and-swap.

## Sub-features

- `profile-validation`: inverted/out-of-range/unknown parameters rejected with reasons.
- `profile-roundtrip`: values → profile → values with stable definition hash.
- `lifecycle`: capture → unconfirmed fit refused → confirm → fit → validate → commit → reload → dial → commit → undo.
- `replay-equality`: every take replays to its live log (incl. dropout cancellation).
- `tamper`: raw input change after seal detected.
- `lineage`: one lineage across partitions rejected.
- `conflict`: inseparable positives/negatives → ConflictingIntents, draft untouched.
- `retire`: failed validation moves viewed takes to Development.
- `exclusion`: excluded/unconfirmed takes never enter the dataset.
- `cas`: stale writer rejected.
- `activation`: activation during held pinch cancels and needs fresh release.
- `viewed-takes`: held-out takes viewed for another candidate are excluded (lifecycle test).
- `declared-source`: a SYNTHETIC-declared take is unsupported for a source that declares otherwise.
- `take-cards` / `set-target` (milestone 6): `CalibrationSession::take_cards` is the structured form of the review rows (same source; the text rows are unchanged), and `set_target` chooses a target directly; choosing the current target changes nothing. Test: `core-verify.sh take_cards_mirror` (`take_cards_mirror_the_review_rows_and_set_target_is_idempotent`).
- `ghost-guidance`: fade schedule; personal ghost needs a confirmed natural take and is the person's own unwarped joints; rigid placement pinned on the capture stage (`guidance::place(&g, STAGE_PALM)` puts the ghost's palm on the anchor; milestone 6, previously 16 cm beside the live hand); generic ghost labelled and scaled; held-out takes cue-free; fit reports assisted counts.
- `palm-up-fit`: sustained alignment over the hold window; bounded fit; conflicts reported; per-gesture validation; unvalidatable parameter changes block.
- `time-ranges`: typed suggestions, trim + confirm, episode validation with latency, take-level duplicates without ranges, range-segment fit.
- `open-hand-fit`: `fit::fit_open_hand` from peak fingertip spread (bounded, clearance-maximising); `replay::pose_activations` counts open-hand latch rising edges; `open_hand` is in `VALIDATABLE`, and `pose.open_hand.*` changes require open-hand held-out data.
- `take-management`: `manage::delete_take` removes an unused take's raw data, labels and partition, and is refused when a report names the take; `manage::export_takes` copies takes with labels and re-verifies each copy (never overwrites; a tampered source fails).
- `hand-paths`: `script::HandPath::{poke, pinch_turn}` (index tip through a plane and back; pinch inside, pull back 12 cm, sweep at 2.5 × radius).

## How to get to it (user POV)

- `Profile::starter().edit().set(..).validate()`, `Profile::from_values`.
- `CalibrationSession` commands (the same calls the lab buttons make).

## Driving it with core-verify.sh

Preconditions:

- Launch build done.

- **Profiles.** Run `core-verify.sh profile_validation_reports` and `core-verify.sh profile_round_trips`. `ok`.
- **Lifecycle.** Run `core-verify.sh full_lifecycle`. `ok`.
- **Replay.** Run `core-verify.sh every_take_replays`. `ok`.
- **Integrity.** Run `core-verify.sh tampered_raw_take`, `core-verify.sh lineage_leak`, `core-verify.sh excluded_and_unconfirmed`. `ok`.
- **Honest fitting.** Run `core-verify.sh inseparable_examples` and `core-verify.sh failed_validation_retires`. `ok`.
- **Store/activation.** Run `core-verify.sh store_compare_and_swap` and `core-verify.sh activation_during_a_held_pinch`. `ok`.
- **Source identity.** Run `core-verify.sh synthetic_declared_source`. `ok`.
- **Ghost guidance.** Run `core-verify.sh guidance_fades`, `core-verify.sh personal_ghost`, `core-verify.sh generic_ghost`, `core-verify.sh assisted_takes`. `ok`.
- **Palm-up.** Run `core-verify.sh sustained_palm_up`, `core-verify.sh palm_up_fit`, `core-verify.sh conflicting_palm_up`, `core-verify.sh changed_parameters_without`. `ok`.
- **Time ranges.** Run `core-verify.sh suggested_ranges`, `core-verify.sh multi_episode`, `core-verify.sh without_ranges`, `core-verify.sh range_segments`. `ok`.
- **Open-hand fit.** Run `core-verify.sh open_hand_fit`. `ok`: the starter fails on a half-open hand, the fitted enter lands in 86–96 mm, and fresh held-out takes give 2/2 recalled with 0 false.
- **Take management.** Run `core-verify.sh takes_can_be_excluded`. `ok`.
- **Hand paths.** Run `core-verify.sh hand_path_tests` (lab lib) and `core-verify.sh slow_dial_turns` (lab bin: the dial rounding fix, with the old behaviour as control). `ok`.

## Gotchas

- Lab tests write under `$TMPDIR/gesture-lab-test-*` and delete them; a crash mid-test can leave one (core-verify.sh flags it).
- Content hashes are FNV-1a (identity, not security).
- `changed_parameters_without_a_recipe_block_validation` changed meaning on purpose in M5: open hand now has a recipe, and only engine settings block.
- Open hand is a pose without a gesture: its "completions" in validation reports are pose activations, not gesture events.
