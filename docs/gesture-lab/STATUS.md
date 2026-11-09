# Gesture foundation + calibration lab — status

Thread: herdr project `stardust-gestures`, task t-0001 (Claude Code, claude-opus-5-5).
Worktree: `/home/taylor/.herdr/worktrees/stardust-desktop/hp-stardust-gestures-t-0001-gesture-foundation-and-calibration-lab`
Branch: `hp/stardust-gestures/t-0001-gesture-foundation-and-calibration-lab` (herdr-managed).
Base: `dc74b13abd0473f2040b1d67a88e36420040167b` (verified `git rev-parse HEAD` at start; clean tree).

## Milestone 1 — base, scope, unsafe-harness audit (done)

### Scope (this thread)
- New kernel crate `crates/hand-gestures` (Cargo `stardust-desktop-hand-gestures`): source-neutral
  hand sample, pose evidence, single-owner temporal Engine, validated profile. No Fusion/Asteroids deps.
- New lab crate `crates/gesture-lab` (APP_ID `io.github.TaylorBeeston.GestureLab`): takes, labels,
  split lineage, bounded fit, held-out validation, versioned profile store, replay, and a Stardust UI.
- Private verification harness `scripts/verify/gesture/` + skills `verify-gesture-core`, `verify-gesture-lab`.
- Out of scope: DSL, action mapping, arbitration, controller unification, palm reach, server changes.
- Not touched: user checkout (`roadie/layout-session-lifetime` @ c582696), other worktrees
  (cyl-fix, inertia, host-mirror-button-release, wire-bead, overnight, /tmp/roadie-nopalm),
  `palm-reach` and `hand-pose-recorder` crates, installed skills, live services.

### Unsafe harness audit (measured by reading source; none of these were executed)
| Harness | Hazard |
|---|---|
| `scripts/verify/headless-vr.sh` `ensure_bins` | `PREFIX` defaults to `~/.local`; builds and `install`s `cylinder-layout`/`cylinder-shell` into `~/.local/bin` (LIVE) and writes `~/.local/libexec/stardust_cylinder_shell`. |
| `headless-vr.sh cmd_screenshot` | Copies every frame into tracked `docs/verify-screenshots/<label>.png` (colliding filenames). |
| `headless-vr.sh cmd_scenario` | Uses `pgrep -f` (reads process command lines — forbidden here). |
| `headless-vr.sh` state | Fixed shared `STATE=~/.local/state/cylinder-headless-vr` and fixed `DISPLAY :97`; passes real `HOME`. |
| `headless-vr.sh cmd_stop` | Kills by pidfile only; no comm/starttime re-check, so a recycled PID could be signalled. |
| `scripts/verify.sh` | Runs `side-harness.sh` (live-server legacy) and `just install` (tmp PREFIX — OK) but also full workspace builds into shared `target/`. |
| `scripts/verify/side-harness.sh` → `cyl-headset-side-start` | Documented to have installed cylinder binaries into `~/.local/bin` in a prior run. |
| `crates/hand-pose-recorder` | Defaults `STARDUST_INSTANCE=stardust-0` (live) and writes `$HOME/.local/state/hand-pose-recorder`. |
| asteroids `client::run` | Debug builds write shared `/tmp/asteroids_config/<APP_ID>.ron`; release writes `$XDG_CONFIG_HOME/<APP_ID>/initial_state.ron`; always opens the D-Bus *session* bus. |

Decision: write a new private harness under `scripts/verify/gesture/`; do not edit or run the old
one. Every launch uses `env -i` + allowlist, private `HOME`/`XDG_*`/D-Bus/`CARGO_TARGET_DIR`/display,
a private copy of the verify server binary (hash-checked), and owned pid+starttime records.

### Live baseline
`python3 -I scripts/verify/gesture/live-snapshot.py snapshot .verify-evidence/gesture-baseline/live-20261108-173502.json`
— 6 services, 23 protected-comm processes, 6 installed binary hashes, `~/.local/{bin,libexec}`
and `~/.config/stardust` listings. PIDs/hashes match the coordinator's 16:29 baseline.

### Input/observation facts (measured from source, not yet executed)
- Flatscreen server input = `MousePointer` beam InputMethod (`select`/`grab` datamap). No simulated hands.
- molecules 0.53 `InputMethod::new_points/new_zone` + `InputMethodHelper` lets a *client* publish
  `InputDataType::Hand` through normal SUIS routing (azimuth does this for a pointer).
- An `InputQueue` on a field observes inputs routed to it **without** requesting capture. It is
  not a global feed: it only sees methods whose query includes that field, and a capture
  elsewhere removes it. Live/global noncapturing observation therefore remains UNVERIFIED.
- asteroids `Dial` turns with hand pinch (`pinch_strength() > 0.5`, geometry) or pointer `select`;
  `Button` (TouchPlane) accepts pointer `select` and hand pokes.

## Skill status
- `verify-gesture-core`: planned.
- `verify-gesture-lab`: planned.

## Next milestone
Renderer spike (private lavapipe/nvidia flatscreen server + hello client + non-blank frame),
then kernel crate + tests, then the narrow lab path.
