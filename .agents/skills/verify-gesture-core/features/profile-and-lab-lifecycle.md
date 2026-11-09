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
- `ghost-guidance`: fade schedule; personal ghost needs a confirmed natural take and is the person's own unwarped joints; rigid placement; generic ghost labelled and scaled; held-out takes cue-free; fit reports assisted counts.
- `palm-up-fit`: sustained alignment over the hold window; bounded fit; conflicts reported; per-gesture validation; unvalidatable parameter changes block.
- `time-ranges`: typed suggestions, trim + confirm, episode validation with latency, take-level duplicates without ranges, range-segment fit.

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

## Gotchas

- Lab tests write under `$TMPDIR/gesture-lab-test-*` and delete them; a crash mid-test can leave one (core-verify.sh flags it).
- Content hashes are FNV-1a (identity, not security).
