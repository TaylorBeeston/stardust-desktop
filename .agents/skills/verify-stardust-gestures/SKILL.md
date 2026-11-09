---
name: verify-stardust-gestures
description: Verify the stardust-gestures add-on (crates/stardust-gestures — asteroids Gesture element, molecules-style recognizer, shared-profile hot reload, observe-only feature detection) in a private real Stardust renderer, and the local observe-only server branch (StardustXR/server worktree, branch roadie/observe-only-handlers) with its server tests and a stock-vs-branch UI A/B. Use when changing the add-on, its demo client, the shared profile format, or the server branch. Never installs or runs anything against the live session.
---

# Verify stardust-gestures (add-on + observe-only server branch)

Read cold. Shares the private harness with `verify-gesture-lab` (read its Launch/Doctor/Cleanup;
they apply unchanged here). Feature map: `features/`.

## Surface

| Surface | What a person/app touches | Driven here by |
|---|---|---|
| `Gesture` element (add-on) | one line in an asteroids app: `Gesture::any().global(true).on_complete(..)` | `stardust-gestures-demo` (io.github.TaylorBeeston.GestureDemo), started by `lab-harness.sh up` |
| Shared profile | Gesture Lab `Activate (all apps)` → every consumer reloads | lab UI press + demo `DEMO_EVENT profile` |
| Observe-only scope | element goes global only where honoured | server pointer (XTEST) + SYNTHETIC sim hand |
| Server branch | observe-only handlers in `InputMethod::send` | in-process server tests + A/B via `GESTURE_SERVER_BIN` |

Server checkout: `/home/taylor/dev/open-source/stardustxr/repos/server-wt/observe-only-handlers`
(worktree of `repos/server`; branches: `roadie/observe-only-handlers` = the PR commit on upstream
`2c22107`; `roadie/observe-only-handlers-verify` = PR + local screenshot patch;
`roadie/observe-only-base-verify` = `2c22107` + screenshot patch, the control). The two
`-verify` branches are local verification scaffolding and must never be proposed upstream.

## Launch

1. Clients (private target, offline):
   ```bash
   export CARGO_TARGET_DIR="$PWD/target/gesture-verify"
   GESTURE_LAB_GIT_REV=$(git rev-parse HEAD) cargo build --offline --release -p gesture-lab -p stardust-gestures
   ```
2. Server variants (only for the A/B; each ~5 min first time, incremental after):
   ```bash
   W=/home/taylor/dev/open-source/stardustxr/repos/server-wt/observe-only-handlers
   mkdir -p target/server-variants
   for b in observe-only-handlers-verify observe-only-base-verify; do
     git -C $W switch -q roadie/$b
     (cd $W && CARGO_TARGET_DIR=$W/target cargo build --offline --release)
     cp $W/target/release/stardust-xr-server target/server-variants/$b
   done
   git -C $W switch -q roadie/observe-only-handlers
   ```
   (Produces `target/server-variants/observe-only-handlers-verify` and `…/observe-only-base-verify`.)
   Never `install` these anywhere; the harness copies them into its private run dir.
3. An instance: `GESTURE_SERVER_BIN=<binary> scripts/verify/gesture/lab-harness.sh up`
   (default binary: the stock `~/.local/bin/stardust-xr-server-verify`, copied, never run in place).
   Ready = `UP …` plus `doctor` 0 BAD, which now also requires `STARDUST_GESTURES_DEMO_READY`.

## Doctor

`scripts/verify/gesture/lab-harness.sh doctor` (owned pids incl. `demo`, private dirs, ready
lines). Server branch: `git -C $W log --oneline -1 roadie/observe-only-handlers` and
`git -C $W diff --stat 2c22107..roadie/observe-only-handlers` (expect 3 files under
`src/objects/input/`).

## Drive

| Goal | Command | Observable result |
|---|---|---|
| Server unit/integration tests | `cd $W && git switch -q roadie/observe-only-handlers && CARGO_TARGET_DIR=$PWD/target cargo test --offline --release --bin stardust-xr-server` | `observer_tests::*` ok; whole suite ok |
| Cross-process shared profile | `scripts/verify/gesture/drive-calibration-journey.sh` | journey checks `separate demo app hot-reloaded rev3`, `demo Gesture element completed a pinch under rev3`, `demo stays app-local` |
| Observe-only A/B (branch) | `scripts/verify/gesture/drive-observe-only-ab.sh target/server-variants/observe-only-handlers-verify branch honoured` | `ab-summary.json` passed: global lit up, observer fed during capture, pad order 0, teardown by sim hand |
| Observe-only A/B (control) | `scripts/verify/gesture/drive-observe-only-ab.sh target/server-variants/observe-only-base-verify control stock` | never global; stats during capture recorded |
| Raw pointer | `lab-harness.sh mouse down|move|up "capture pad"|"gesture zone"|<x y>` | demo `capture_pad`, `stats`, `scope` events |

## Evidence

Per run under `.verify-evidence/gesture-lab/<run-id>/`: `ab-variant.txt`, `ab-summary.json`,
`ab.log`, `demo-before-down.log` (all `DEMO_EVENT` lines: `scope`, `profile`, `gesture`,
`stats`, `capture_pad`, `capture_pad_order`), frames `NN-hover-zone.png`,
`NN-captured-pointer-over-zone.png` (server's own "captured by …" indicator visible),
`NN-sim-hand-back.png`, plus the usual harness evidence and `live-invariance.json`.
Proof standard: real pointer input on the server's own MousePointer (server-side dispatch
code under test), paired with the client's received `order`/`captured` and the frame.

## Cleanup

`scripts/verify/gesture/lab-harness.sh down` (stops `demo` too). The server worktree and its
`target/` stay; leave `repos/server`'s own checkout and its dirty `Cargo.lock` alone.

## Helpers

| Helper | Invocation |
|---|---|
| `scripts/verify/gesture/drive-observe-only-ab.sh` | `<server-binary> <label> honoured|stock` |
| `scripts/verify/gesture/lab-harness.sh` | as in verify-gesture-lab, plus `mouse …`; env `GESTURE_SERVER_BIN` |

## Limits (stand-in vs target)

- The branch was proven with the server's flatscreen **mouse pointer**; the same generic
  `InputMethod::send` path serves `oxr_hand`/`oxr_controller`, but real hands through
  `oxr_hand` need a headset session (UNVERIFIED).
- Client-side input methods (molecules `InputMethod`: azimuth/manifold, Starleap, the sim
  hand) do not honour the marker; that needs the same change in molecules (not done).
- `order == u32::MAX` as "unranked" is a proposal that changes the meaning documented on
  `SemanticData::order` in core's SUIS.gluon; needs maintainer agreement.
