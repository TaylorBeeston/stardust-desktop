# Shared profile and observe-only detection

Every stardust-gestures consumer reads the one machine-wide `ACTIVE` profile the lab writes, hot-reloads it safely, refuses profiles validated for a different source, and only goes global where observe-only delivery is actually honoured.

## Sub-features

- `missing-starter`: no `ACTIVE` file means the starter profile.
- `hot-reload`: a changed `ACTIVE` cancels in-flight gestures, bumps the epoch and awaits a valid release under the new revision; an unchanged file is not re-applied.
- `unusable-keeps-current`: unreadable/unknown-schema/hash-mismatch files keep the last good profile, report an error and log one `WARN … keeping the last good profile (…)` per distinct failure.
- `robust-files`: writers use `write_atomic` (unique temp + fsync + rename) and `write_new_atomic` (no-clobber hard link for immutable revisions); truncated files, a newer format (`-vN` above the version in that schema's constant), missing optional fields (defaulted) and missing required fields (named) are handled; an ACTIVE written before its revision recovers without a new write; concurrent writers never expose a partial file; concurrent lab commits have exactly one winner; HEAD rolls forward over an interrupted writer.
- `source-compat`: a different declared source (e.g. SYNTHETIC vs a real tracker) falls back to the starter profile; a build-only difference is accepted with a note.
- `rate-limit`: polling reads the file at most every 500 ms.
- `scope-detection`: a global field only after some method delivers `order == u32::MAX`; torn down for good when any method treats it as an ordinary handler.
- `activation-contract`: the lab's Activate writes the record an independent consumer reloads.
- `stage-up`: SYNTHETIC tilted-frame data: stage-referenced up restores the world palm-up alignment, the assumed +Y underestimates it; provenance records which.

## How to get to it (user POV)

- `stardust_gestures::RecognizerCore::new(profile_dir)` + `shared_mut().check()/poll()` + `apply()`; `stardust_gestures::scope::ScopeDetector`.
- `CalibrationSession::activate_head()` in the lab.

## Driving it with core-verify.sh

Preconditions:

- Launch build done.

- **Starter.** Run `core-verify.sh missing_active_means_starter`. `ok`.
- **Hot reload.** Run `core-verify.sh hot_reload_cancels`. `ok`.
- **Unusable file.** Run `core-verify.sh unusable_file_keeps`. `ok`.
- **Compatibility.** Run `core-verify.sh incompatible_source_falls_back` and `core-verify.sh compatibility_rules`. `ok`.
- **Rate limit.** Run `core-verify.sh poll_is_rate_limited`. `ok`.
- **Scope.** Run `core-verify.sh global_field_needs_an_honouring_method`. `ok`.
- **Activation contract.** Run `core-verify.sh activation_writes_the_shared_record`. `ok`.
- **Stage up.** Run `core-verify.sh stage_up_restores`. `ok`.
- **Robust files.** Run `core-verify.sh truncated_active`, `newer_format`, `missing_optional_fields`, `activation_written_before`, `concurrent_writers`, `no_clobber_create`, `another_process_activating` (re-executes the test binary as a separate writer process) and `concurrent_commits`. `ok`; `concurrent_writers` prints its write/read counts with `--nocapture`.

## Gotchas

- Tests write under `$TMPDIR/stardust-gestures-test-*` and remove it. A failed run leaves its dir; remove only the dirs whose pid suffix is your own run's.
- Negative control for `concurrent_writers`: replacing `write_atomic` with `std::fs::write` in the test makes the reader see an empty ACTIVE on the first read (Measured 2026-11-08).
- Scope detection is per input method: a server-side pointer can honour the marker while a client-side molecules hand source (e.g. `gesture-sim-hands`, Starleap) does not.
