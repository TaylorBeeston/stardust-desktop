# Shared profile and observe-only detection

Every stardust-gestures consumer reads the one machine-wide `ACTIVE` profile the lab writes, hot-reloads it safely, refuses profiles validated for a different source, and only goes global where observe-only delivery is actually honoured.

## Sub-features

- `missing-starter`: no `ACTIVE` file means the starter profile.
- `hot-reload`: a changed `ACTIVE` cancels in-flight gestures, bumps the epoch and awaits a valid release under the new revision; an unchanged file is not re-applied.
- `unusable-keeps-current`: unreadable/unknown-schema/hash-mismatch files keep the last good profile and report an error.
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

## Gotchas

- Tests write under `$TMPDIR/stardust-gestures-test-*` and remove it.
- Scope detection is per input method: a server-side pointer can honour the marker while a client-side molecules hand source (e.g. `gesture-sim-hands`, Starleap) does not.
