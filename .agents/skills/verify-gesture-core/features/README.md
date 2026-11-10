# Gesture core verification map

Maintained list of library behaviours and the tests that prove them. Harness: `scripts/verify/gesture/core-verify.sh` (abbreviated `core-verify.sh`). Tests run in `target/gesture-verify`, offline.

## Baseline preconditions

- `cargo build --offline … --tests` succeeds (SKILL.md Launch).
- No live service, socket, display or network is used.

## Driving conventions

- Run one behaviour with `core-verify.sh <test-name-substring>`; run everything with no argument.
- Treat a test that was filtered out as not run.

## Proof and skip reporting

- Proof is the saved `test-<pkg>.txt` showing the named test `ok`, plus `live-invariance.json` unchanged.
- SYNTHETIC inputs prove semantics, not human accuracy.

## Feature entry contract

Each file: H1, paragraph, then exactly `Sub-features`, `How to get to it (user POV)`, `Driving it with core-verify.sh`, `Gotchas`.

## Features

| Feature | File |
|---|---|
| Pose evidence: missingness, provenance, non-exclusive poses | [pose-evidence.md](./pose-evidence.md) |
| Temporal engine: holds, rearm, loss/stale/time/recenter/source | [temporal-engine.md](./temporal-engine.md) |
| Profiles and lab data lifecycle: validate, fit, splits, store, replay | [profile-and-lab-lifecycle.md](./profile-and-lab-lifecycle.md) |
| Motion primitives: pinch drag/flick/roll, clutch, experiments, real-take false fires | [motion-primitives.md](./motion-primitives.md) |
| Shared profile + observe-only detection (add-on, no renderer) | [shared-profile-and-scope.md](./shared-profile-and-scope.md) |
