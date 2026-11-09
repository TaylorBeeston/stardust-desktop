# Gesture foundation + calibration lab — status (2026-11-08)

Thread: herdr project `stardust-gestures`, task t-0001 (Claude Code, claude-opus-5-5).
Worktree: `/home/taylor/.herdr/worktrees/stardust-desktop/hp-stardust-gestures-t-0001-gesture-foundation-and-calibration-lab`
Branch: `hp/stardust-gestures/t-0001-gesture-foundation-and-calibration-lab`. Base `dc74b13`. Local commits only; nothing pushed.

## Phase 2 (2026-11-08 evening): gestures as an add-on + observe-only server branch

Brief: `scratch/gesture-foundation-handoff/PHASE2-ADDON-BRIEF.md`. Labels: **Measured** = observed by running or reading source this session; **Inferred** = deduced from it; **Guess** = proposal needing others' agreement.

### Corrections to the brief's measured facts (Measured)
- `repos/server` is a stale checkout: local `main` = `c86af47` (2026-03-19, v0.51.0). The "each hand goes to the 10 nearest handlers" code (`oxr_hand.rs:435 .take(10)`) exists only there.
- Upstream at the version the live session and our 0.53 clients use (`2c22107`, 2026-10-24, 0.53.0-rc.1; the bootstrap submodule's `origin/main`) has no cap. `oxr_hand.rs:571-585` orders every queried handler by `abs()` of a weighted fingertip distance (`hand_sort_distance`, `:601`). `mod.rs:499-526` `order_by_distance`: while a capture is active, only the capturer gets input.
- asteroids `Dial` uses `semantic.order` only for its shimmer signifier (`dial.rs:244` at `05aea7b`), not for hover selection.
- The live SUIS `InputHandler` interface has no handler groups. `protocol/input.rs` in the 0.53 crate is a stale, uncompiled file. Handlers are found through the query system by interface ID, and queries report optional interfaces. That allows an observe-only marker with **no gluon schema change**.

### What was built
| Piece | Where | State |
|---|---|---|
| Add-on `stardust-gestures` | `crates/stardust-gestures` | Measured, works: asteroids `Gesture` CustomElement (`Gesture::any()/new(name)` + `on_start/on_complete/on_end/on_cancel/on_scope/on_profile/on_frame`, one line to adopt); molecules-style `GestureRecognizer` (feed `InputQueue::input()`); `GestureObserver` handler that never captures and advertises `org.stardustxr.SUIS.Observer` before the SUIS handler interface; per-method observe-only detection; shared-profile reader with ~2 Hz content-compared polling, unusable-file and source-compatibility rules |
| Shared profile | `stardust_gestures::profile` (types + paths defined once) | The lab is the only writer, through its store. `ACTIVE` is machine-wide: every consumer hot-reloads it, cancels in-flight gestures and awaits a valid release. Inferred: no daemon is needed |
| Lab dogfood | `crates/gesture-lab` | The lab's observer, adapter and live preview are the add-on's `GestureObserver` + `GestureRecognizer` reading `ACTIVE`; the session's private preview engine and private adapter were removed. The button is now `Activate (all apps)`; the take engine stays session-owned |
| Demo client | `stardust-gestures-demo` | One-line adoption, plus a verification capture pad that captures the pointer while `select` is held |
| Server branch | `/home/taylor/dev/open-source/stardustxr/repos/server-wt/observe-only-handlers`, branch `roadie/observe-only-handlers` = `c9f1bb2` on `2c22107` | `git diff --stat 2c22107..c9f1bb2`: 3 files under `src/objects/input/`, +461/−21 (~150 lines of logic, the rest tests). `QueryCache` keeps observers in a separate map, so helpers' ordering and `grant_capture` never see them. `send()` delivers to observers every cycle with `order = u32::MAX`, `captured = false`, including during captures. `get_spatial_data` serves observers during captures; `interfaces_changed` moves handlers between the ranked and observer sets; observers are swept on death/leave. Clippy is clean for the changed files; rustfmt uses the repo's tab config |

What I wrote into `repos/server/.git`: `FETCH_HEAD` (a local fetch of `2c22107` from the bootstrap submodule; no network), branches `roadie/observe-only-handlers`, `roadie/observe-only-handlers-verify` (PR + local screenshot patch, never for upstream) and `roadie/observe-only-base-verify` (control: `2c22107` + screenshot patch), and the worktree metadata. Its working tree, branch (`main`) and dirty `Cargo.lock` were not touched. The worktree's own `Cargo.lock` gains `[[patch.unused]]` lines from cargo; they are not committed. Nothing was installed, pushed or restarted.

### Verification (desktop `98d3d9f`, server `c9f1bb2`)
- **Core (Measured):** `core-verify.sh` → 22 kernel + 7 add-on + 11 lab tests pass, no leftovers, live unchanged. Evidence: `.verify-evidence/gesture-core/20261108-191945-1261372/`.
  - The add-on tests cover: missing ACTIVE gives the starter; hot reload cancels and awaits neutral; unusable files keep the current profile; an incompatible source falls back while a build-only difference is noted; polling is rate-limited; scope detection with teardown.
  - The lab test covers the activation contract between the lab and an independent consumer.
- **Server (Measured):** on `c9f1bb2`, `cargo test --offline --release --bin stardust-xr-server` → 57 passed, 12 ignored (benches). It includes 3 new in-process tests that use real queries and `InputMethod::send`: observer unranked without shifting order; observer fed during another handler's capture, cannot capture, capture still exclusive among ranked handlers; an unmarked big field is blocked by the capture. A mutation check (observer delivery disabled) fails the two feature tests. Evidence: `.verify-evidence/server-branch/test-*.txt`.
- **Real renderer, lab journey (Measured):** 26/26 on the stock verify server. On top of the phase-1 checks, it shows:
  - the restarted lab's add-on recognizer reloaded rev 3 from the shared file;
  - the **separate demo process** hot-reloaded rev 3;
  - the demo's `Gesture` element completed a pinch under rev 3;
  - the demo stayed app-local.

  Evidence: `.verify-evidence/gesture-lab/20261108-191948-1261696/`.
- **Real renderer, observe-only A/B (Measured):** the same XTEST drive of the server's own flatscreen MousePointer, which is server-side dispatch.
  - Control (`2c22107` + screenshots): never global; during a 4.27 s held capture, the demo's observer got **no** pointer input.
  - Branch (`c9f1bb2` + screenshots): the pointer delivered `order = u32::MAX` → the demo went `GLOBAL`. During a 4.21 s held capture the observer kept receiving the pointer, and the capturing pad still saw `order 0`. When the stock-style SYNTHETIC sim hand reappeared and reached the global field with a normal order, the element tore it down and reported why.

  Frames show the server's own "captured by stardust-gestur…" indicator. Evidence: `.verify-evidence/gesture-lab/20261108-191852-1257298/` (control) and `…/20261108-191910-1258985/` (branch).
- Every run: doctor 0 BAD, `survivors_in_owned_groups=[]`, live unchanged. Session-wide (17:35 baseline vs final): unchanged.
- One analysis mistake, caught and fixed: the first A/B analysis sampled stats by log order and wrongly concluded that stock captures weren't exclusive. Timestamps showed the release frame logs the element's stats before the pad's release line. The script now samples by time.

### Skills
| Skill | State |
|---|---|
| verify-gesture-core | updated for the add-on (new feature file `shared-profile-and-scope.md`); executed |
| verify-gesture-lab | updated (machine-wide activation, demo process); executed (journey) |
| verify-stardust-gestures (new) | `.agents/skills` + `.claude/skills` + `.cursor/skills` links; executed: server tests, both A/B variants, journey's cross-process checks |

### Still UNVERIFIED / needs others
- **Needs the headset:** real hands through the server's `oxr_hand` with observe-only (only the shared generic `InputMethod::send` path and the mouse pointer were exercised); real tracking/recognition quality; comfort and dial feel.
- **Inferred:** client-side input methods (molecules `InputMethod`: azimuth/manifold, Starleap, our sim hand) do not honour the marker. That needs the same change in molecules, which was not done. Until then, global gestures on those sources fall back to app-local, by design.
- **Guess, needs Nova:** `u32::MAX` as "unranked" changes the meaning documented on `SemanticData::order` in core's `org.stardustxr.SUIS.gluon` ("There are [order] objects that got this input data before this one"). Follow-up: document the marker and the unranked order in core (not touched), or add an explicit field in a later protocol revision.
- **Guess:** whether a separate observer map or a flag on `CachedHandler` reads better to the maintainers.
- **Not done:** ghost hands, palm-up fitting, time-range labels (after this restructure, per the brief).

---

## Phase 1 (earlier the same day). The activation semantics below are superseded by Phase 2 (activation is now machine-wide through the shared `ACTIVE` record)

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
