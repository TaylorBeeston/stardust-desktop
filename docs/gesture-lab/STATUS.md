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

Commits: `0b2a28a` kernel, `cce35f5` lab domain, `d5b0c30` UI/sim/harness, `eebdee0` skills, `c408ceb` doctor fix + lockfile, `0e6e97f` map status + Pillow fix.

## Verification

### Core behaviour (deterministic, SYNTHETIC inputs) — tested
`scripts/verify/gesture/core-verify.sh` at `c408ceb` → exit 0: 22 kernel + 10 lab-domain tests, no leftover dirs, live unchanged.
Evidence: `.verify-evidence/gesture-core/20261108-181127-1036122/`.

The tests cover: index pinch, held palm-up (300 ms), missing vs zero, source/epoch/hand identity, native vs geometric provenance, loss and reacquisition, gaps, stale ticks, duplicate and backward timestamps, recenter and space change, source replacement, profile swap/cancel/rearm, explicit reset, non-exclusive poses, profile validation and round-trip, determinism, and real static fixture sanity. They also cover the full lab lifecycle, replay equality, tamper detection, lineage leaks, conflicting intents, failed-validation retirement, exclusion, CAS conflicts, activation during a held pinch, and the codec's missingness.

### Real-renderer interaction — proven
Production UI in a private Stardust flatscreen server (stardust-xr-server-verify copy, lavapipe), driven by XTEST pointer clicks/drags on the server's MousePointer and by a SYNTHETIC hand routed through SUIS.
- **Journey A** (`drive-calibration-journey.sh` at `c408ceb`): exit 0, 16/16 checks. Steps: empty start → 6 takes captured via buttons → Fit refused on unconfirmed labels → Confirm → Fit (enter 25.0→19.4 mm, exit 35.0→29.4 mm, with explanation) → Validate PASSED (2/2 held-out pinches, 0 false in 3.0 s negatives) → Commit rev 1 → dial −90° (draft enter 22.4 mm) → Commit refused (draft changed since validation) → Validate + Commit rev 2 → Undo = rev 3 restoring rev 1 → Activate (preview epoch 2) → pinch. Results: replay equal for all 6 takes; before/after frames; `inspect` before, after commit, and final.
  Evidence: `.verify-evidence/gesture-lab/20261108-181133-1036457/`.
- **Run B** (manual skill steps, replay-boundaries recipe): dropout take via UI → live `started, completed, cancelled:trackinglost`, 1 `Missing` input, replay equal.
  Evidence: `.verify-evidence/gesture-lab/20261108-181231-1042271/`.
- Every run: doctor 13 OK / 0 BAD; `survivors_in_owned_groups=[]`; `live unchanged: yes`.
- Session-wide: `.verify-evidence/gesture-baseline/live-invariance-session.json` → unchanged (6 services, 23 protected processes, 6 installed binaries, plus `~/.local/bin`, `~/.local/libexec` and `~/.config/stardust` listings).

### Skill status
| Skill | Planned | Authored + discoverable | Executed end to end |
|---|---|---|---|
| verify-gesture-core | yes | yes | yes. Executing it found a broken Doctor command (`cargo metadata --offline`); fixed and re-run. |
| verify-gesture-lab | yes | yes | yes (journey A + manual run B; cleanup verified evidence retained) |

### UNVERIFIED (needs Taylor + headset, or upstream)
- Real hand-tracking precision and latency, natural-gesture false activations, embodiment/comfort, and physical dial feel.
- Live/global observation. The lab sees only hands that input methods route to its field. The source lacks: per-joint validity, tracking quality, acquisition-time semantics, hardware/runtime fingerprint, and recenter events (recorded as unknown/unavailable).
- Whether the WiVRn/OpenXR or Starleap path publishes native `pinch_strength`/`grab_strength` to this lab.
- Not implemented: ghost guidance (conditions recorded as enum values only); interval labels; delete/export UI; palm-up/open-hand fitting (validation covers index_pinch only).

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
