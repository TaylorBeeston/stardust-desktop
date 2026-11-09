---
name: verify-gesture-core
description: Verify the renderer-independent hand gesture kernel (crates/hand-gestures), the stardust-gestures add-on's renderer-free parts (shared-profile reader, hot reload, source compatibility, observe-only scope detection) and the Gesture Lab domain library with deterministic, offline, private-target tests and live-invariance proof. Use when changing pose evidence, the temporal Engine, profiles, the shared profile format, takes/labels/splits, fit, validation, the profile store or replay. For the Stardust UI use verify-gesture-lab; for the add-on element and the observe-only server branch use verify-stardust-gestures.
---

# Verify the gesture core

Read cold, mid-task. The feature map in `features/` lists the behaviours and the exact tests
that prove them.

## Surface

A Rust library API (no UI): `HandSample` → `PoseModel::evaluate` → `Engine::push` →
`RecognitionFrame`; the add-on's `RecognizerCore`, `SharedProfile`, `compatibility` and
`ScopeDetector`; plus the lab domain (`CalibrationSession`, `fit`, `validate`,
`ProfileStore`, `replay`). Consumers are the Gesture Lab binary and future cooperating
clients. The kernel has zero dependencies; the lab library compiles Stardust crates but its
tests never connect to a server.

## Launch

```bash
export CARGO_TARGET_DIR="$PWD/target/gesture-verify"
cargo build --offline -p stardust-desktop-hand-gestures -p stardust-gestures -p gesture-lab --tests
```
Ready = the build exits 0. There is no long-running process; each test run starts fresh, and
the lab tests create and delete their own `$TMPDIR/gesture-lab-test-*` directories.

## Doctor

```bash
cargo --version && test -f crates/hand-gestures/Cargo.toml && test -f crates/gesture-lab/Cargo.toml \
  && cargo tree --offline -p gesture-lab --depth 0 >/dev/null && echo "doctor: ok"
```
Read-only: toolchain present, crates present, host dependency graph resolves offline (no
network fetch). Do not use `cargo metadata --offline`: it resolves every target platform and
fails on crates that were never downloaded (measured: `redox_users`).

## Drive

```bash
scripts/verify/gesture/core-verify.sh            # all kernel + lab-domain tests
scripts/verify/gesture/core-verify.sh replay     # cargo test name filter
```
It runs `cargo test --offline` for `stardust-desktop-hand-gestures`, `stardust-gestures` and
`gesture-lab` in the private target dir, prints every `test …` line, and fails on any failure, on leftover test
dirs, or on a live-invariance difference. Individual behaviours: see `features/*.md`.

## Evidence

`.verify-evidence/gesture-core/<ts>-<pid>/`: `test-<pkg>.txt` (full output, one per package), `run.txt` (git
HEAD, dirty count, cargo version, target dir, leftover dir count), `live-before.json`,
`live-after.json`, `live-invariance.json`. Proof standard: tests assert behaviour through the
public API (engine inputs → events/explanations; session commands → files read back), not
private state. All temporal inputs are SYNTHETIC (`hand_gestures::synthetic`,
`gesture_lab::script`); `real_static_fixture_gap_sanity` reads 16 real static human frames
(archived palm-reach fixtures) only as a feature sanity check. None of this measures human
recognition accuracy.

## Cleanup

Nothing long-running. Tests remove their own temp dirs; `core-verify.sh` fails if any
`gesture-lab-test-*` or `stardust-gestures-test-*` remains. Never delete `.verify-evidence/`. The private target dir
`target/gesture-verify` may be kept for incremental builds or removed with
`rm -rf target/gesture-verify` (it only holds this checkout's build outputs).

## Helpers

| Helper | Invocation |
|---|---|
| `scripts/verify/gesture/core-verify.sh` | `[cargo test filter]`; exit 0 only if all tests pass, no leftovers, live unchanged |
| `scripts/verify/gesture/live-snapshot.py` | `snapshot OUT.json`; `compare BEFORE AFTER [REPORT]` |

Maintenance: keep `features/*.md` test names in sync; use `/maintain-verification-skill`.
