# Gesture foundation + calibration lab — status (2026-11-08)

Thread: herdr project `stardust-gestures`, task t-0001 (Claude Code, claude-opus-5-5).
Worktree: `/home/taylor/.herdr/worktrees/stardust-desktop/hp-stardust-gestures-t-0001-gesture-foundation-and-calibration-lab`
Branch: `hp/stardust-gestures/t-0001-gesture-foundation-and-calibration-lab`. Base `dc74b13`. Local commits only; nothing pushed.

## What exists

| Piece | Where | State |
|---|---|---|
| Kernel `stardust-desktop-hand-gestures` (zero deps) | `crates/hand-gestures` | HandSample with explicit missingness and provenance; pure PoseModel with per-gate physical-unit evidence; one Engine owning all latches, time and lifecycle; catalogue-driven validated Profile; SYNTHETIC skeleton generator |
| Lab domain library | `crates/gesture-lab/src/{take,dataset,fit,validate,store,replay,session,codec,script}.rs` | sealed append-only takes with live event logs; take-level labels (prompt vs human-confirmed); lineage-checked splits; bounded pinch fit with insufficient, conflicting and unobservable outcomes; held-out validation with the exact Engine; proof-carrying ValidatedCandidate; CAS store with immutable revisions, undo-as-restore and separate activation |
| Lab UI `gesture-lab ui` (APP_ID `io.github.TaylorBeeston.GestureLab`) | `crates/gesture-lab/src/{main,adapter}.rs` | asteroids client: noncapturing InputQueue observer, live evidence, take review, fit/validation/profile panels, 12 buttons, 2 Asteroids dials; `inspect` and `replay` read-only CLI |
| SYNTHETIC hand source `gesture-sim-hands` | `crates/gesture-lab/src/bin/sim_hands.rs` | molecules `InputMethod::new_points` hand; normal SUIS routing; no captures; no native metrics |
| Private harness | `scripts/verify/gesture/{lab-harness.sh,drive-calibration-journey.sh,core-verify.sh,live-snapshot.py}` | private /tmp run dir, HOME/XDG/D-Bus/display/server copy; owned pid+starttime cleanup; live-invariance snapshots |
| Skills | `.agents/skills/verify-gesture-{core,lab}` (+ `.claude/skills`, `.cursor/skills` links) | authored, discoverable, **executed end to end** (below) |

Commits: `0b2a28a` kernel, `cce35f5` lab domain, `d5b0c30` UI/sim/harness, `eebdee0` skills, `c408ceb` doctor fix + lockfile, `0e6e97f` map status + Pillow fix, `772590f` status, `0b2545a` review fixes. The review fixes are: declared source identity, the untouched-held-out rule, and reload + rearm proof.

## Verification (all at `0b2545a`, clean tree)

### Core behaviour (deterministic, SYNTHETIC inputs) — tested
`scripts/verify/gesture/core-verify.sh` → exit 0: 22 kernel + 11 lab-domain tests, no leftover dirs, live unchanged.
Evidence: `.verify-evidence/gesture-core/20261108-182049-1069719/`.

The tests cover: index pinch, held palm-up (300 ms), missing vs zero, source/epoch/hand identity, native vs geometric provenance, loss and reacquisition, gaps, stale ticks, duplicate and backward timestamps, recenter and space change, source replacement, profile swap/cancel/rearm, explicit reset, non-exclusive poses, profile validation and round-trip, determinism, and real static fixture sanity. They also cover:
- the full lab lifecycle, including held-out takes viewed for another candidate being excluded;
- replay equality, tamper detection, lineage leaks and conflicting intents;
- failed-validation retirement, exclusion and CAS conflicts;
- activation during a held pinch;
- SYNTHETIC-declared takes being unsupported for another source;
- codec missingness.

### Real-renderer interaction — proven
Production UI in a private Stardust flatscreen server, driven by XTEST pointer clicks/drags on the server's MousePointer and by a SYNTHETIC hand routed through SUIS.
- **Journey** (`drive-calibration-journey.sh`): exit 0, 22/22 checks. Steps:
  1. Empty start, then 6 takes captured via buttons.
  2. Fit refused on unconfirmed labels; Confirm; Fit (enter 25.0→19.4 mm, exit 35.0→29.4 mm, with explanation).
  3. Validate PASSED; Commit rev 1.
  4. Dial −90° (draft enter 22.4 mm). Commit refused (draft changed). Validate gives INSUFFICIENT because the held-out takes were already viewed.
  5. Three fresh held-out takes; Validate PASSED; Commit rev 2.
  6. Undo = rev 3 restoring rev 1. Activate, then a pinch completes under rev 3/epoch 2.
  7. **Lab process restarted**: `session_open` reloads HEAD 3 / active 3 with the preview and draft hashes equal to rev 3, and a fresh pinch completes under the reloaded profile.

  All 9 takes and 3 revisions carry `declared_source = gesture-sim-hands SYNTHETIC`; replay is equal for all 9 takes.
  Evidence: `.verify-evidence/gesture-lab/20261108-182055-1070245/`.
- **Run B** (manual skill steps, replay-boundaries recipe): dropout take via UI → live `started, completed, cancelled:trackinglost`, replay equal.
  Evidence: `.verify-evidence/gesture-lab/20261108-182215-1077613/`.
- Every run: doctor 13 OK / 0 BAD; `survivors_in_owned_groups=[]`; `live unchanged: yes`.
- Session-wide: `.verify-evidence/gesture-baseline/live-invariance-session.json` (17:35 baseline vs final) → unchanged. It covers 6 services, 23 protected processes, 6 installed binaries, and the `~/.local/bin`, `~/.local/libexec` and `~/.config/stardust` listings.
- The only out-of-tree scratch, my own `/tmp/gls.*` spike copy of the verify server, was deleted. No `/tmp/glr.*` run dirs remain.

### Skill status
| Skill | Planned | Authored + discoverable | Executed end to end |
|---|---|---|---|
| verify-gesture-core | yes | yes (`.agents/skills`, `.claude/skills`, `.cursor/skills`) | yes. The first execution found a broken Doctor command (`cargo metadata --offline`); fixed and re-run. |
| verify-gesture-lab | yes | yes | yes (journey + manual run B; evidence retained after cleanup) |

### Stand-in differences (the target will differ)
- A private copy of the patched verify server in flatscreen mode, not the live WiVRn/OpenXR session.
- lavapipe instead of NVIDIA.
- Buttons and dials driven by the flatscreen pointer `select`, not a pinching hand. The Dial's hand path (`pinch_strength() > 0.5`) and TouchPlane pokes are untested.
- The sim hand's routing policy (≤3 cm, never grants capture) instead of the server's `oxr_hand` routing.
- A fixed camera with no head pose and no recenter.
- SYNTHETIC data.

### UNVERIFIED (needs Taylor + headset, or upstream)
- Real hand-tracking precision and latency, natural-gesture false activations, embodiment/comfort, and physical dial feel.
- Live/global observation. The lab sees only hands that input methods route to its field. The source lacks: per-joint validity, tracking quality, acquisition-time semantics, hardware/runtime fingerprint, and recenter events (recorded as unknown/unavailable).
- Whether the WiVRn/OpenXR or Starleap path publishes native `pinch_strength`/`grab_strength` or a `source` declaration to this lab.
- Not implemented: ghost guidance (conditions recorded as enum values only); interval labels; delete/export UI; palm-up/open-hand fitting (validation covers index_pinch only); the `Exclude last` button not driven through the UI (core-tested).

## Measured facts that shaped this
- The flatscreen server provides only a mouse pointer. A client can publish hands via molecules `InputMethod` (azimuth pattern), and an `InputQueue` observes routed input without capture.
- winit ignores xdotool `--window` (XSendEvent) clicks; XTEST works.
- lavapipe renders this client-only scene while the live NVIDIA session runs.
- Text changing every frame never finishes re-meshing in the server, so lab text refreshes about every 20 frames. Per-frame disk reads stalled UI frames, so review rows are cached.
- The audited unsafe harnesses (`headless-vr.sh`, `verify.sh`, side-harness, `hand-pose-recorder`) were never run.

## Next milestone
Run the lab with Taylor in the headset. Point a real hand source at a lab instance, and have the cooperating server owner settle the observation feed, routing to the lab field, and timestamp semantics. Then:
- record natural takes and ordinary-work negatives;
- add interval labels and palm-up fitting;
- build the optional personal-ghost condition with no-ghost validation.
