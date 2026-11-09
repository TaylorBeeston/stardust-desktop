---
name: verify-gesture-lab
description: Verify the Gesture Lab (io.github.TaylorBeeston.GestureLab, crates/gesture-lab) the way a user drives it — a real Stardust flatscreen server, the lab's buttons and Asteroids dials clicked through the server's pointer, simulated hands routed through SUIS — in a fully private, isolated instance. Use when changing gesture-lab UI/session/fit/validation/profile code, the hand-gestures engine as seen by the lab, or the gesture verify harness. Never touches the live Stardust session.
---

# Verify the Gesture Lab

Read cold, mid-task. The feature map in `features/` is the maintained list of user paths.
Core engine/domain behaviour without a renderer has its own skill: `verify-gesture-core`.

## Surface

| Surface | What a person touches | Driven here by |
|---|---|---|
| Lab panel in Stardust (primary) | A guided flow (`features/guided-flow-and-playground.md`, `features/guided-stepper-and-visuals.md`): step chips `Step: Pick` … `Step: Play`; `Target: pinch/palm-up/open hand`, `Teach: example`, `Teach: near-miss`, `Stop take`, `Discard 1`–`6`, `Try: re-fit`, `Save`, `Fix: tighten/loosen/record`, `Save: play`, `Play: reset`, header `Done` → `Close lab` / `Done: back`; dials `Pinch enter`, `Palm-up enter`, `Palm-up hold`, `Open-hand enter`, `Range start`, `Range end`; `Inspector` (wings: raw evidence/session text and the whole expert pipeline with unchanged ids: `Rec fit <target>`, `Rec fit negative`, `Rec held-out …`, `Confirm labels`, `Exclude last`, `Fit`, `Validate`, `Commit`, `Activate (all apps)`, `Undo`, `Ghost guidance`, `Suggest ranges`, `Next range`, `Delete last take`, `Export takes`); capture stage with the hand, its shadow, the demo ghost, the line-up ghost and the playground | XTEST pointer on a private Xvfb display → server flatscreen `MousePointer` (`select`); controls addressed by id from the lab's `UI_LAYOUT` log, revealed through their home chip (`UI_HOME`) |
| Their hand | A hand routed to the lab's observation field | `gesture-sim-hands`: SYNTHETIC hand published with molecules `InputMethod::new_points` (normal SUIS routing; grants captures to the nearest requester like the server's methods; no native metrics; `hand-press` / `hand-turn` drive buttons and dials with it) |
| `gesture-lab inspect` / `replay` CLI | Read-only JSON of takes, labels, splits, revisions, draft, activation; replay equality | `lab-harness.sh lab …` |

The lab's live preview is the stardust-gestures add-on recognizer reading the shared profile
(`<data>/profiles/local-user/ACTIVE`); `Activate (all apps)` writes that record for every
add-on consumer on the machine, not just the lab.

Isolation: every run gets its own `/tmp/glr.XXXXXX` (mode 700) with private `HOME`, `XDG_*`,
D-Bus session bus, X display (first free of :141–199), Stardust instance socket, a
null ALSA audio device (`$run/alsa.conf`: the server's cpal audio thread aborted under host load
with the real default device) and a hash-checked *copy* of the verify server. Processes are launched with `env -i` + allowlist.
Parallel runs are fine (each picks its own display and run dir) but `current-run` is one
pointer per checkout: run one journey per worktree at a time.

**Never** run `scripts/verify/headless-vr.sh`, `scripts/verify.sh`, `side-harness.sh`,
`cyl-headset-*` or `hand-pose-recorder` for this: they install into `~/.local`, copy into
tracked docs, read command lines, or default to the live `stardust-0`.

## Launch

1. Build privately (no install, offline, private target dir):
   ```bash
   export CARGO_TARGET_DIR="$PWD/target/gesture-verify"
   GESTURE_LAB_GIT_REV=$(git rev-parse HEAD) cargo build --offline --release -p gesture-lab -p stardust-gestures --bins --examples   # the harness also copies the add-on demo and examples
   ```
2. Start an empty, isolated instance (Xvfb + private dbus + private server + lab + sim hands):
   ```bash
   scripts/verify/gesture/lab-harness.sh up
   ```
   It snapshots the live baseline first, copies binaries into the run, starts everything
   (including the stardust-gestures demo client, see `verify-stardust-gestures`), and
   waits for usable readiness: server instance socket in the private XDG dir, startup script
   ran, lab logged `GESTURE_LAB_READY` (30 rendered frames, session opened on an empty data
   dir), sim hands logged `SIM_HANDS_READY`. Prints `UP run=… evidence=… display=… vk=…`.

Renderer: `GESTURE_VK=lavapipe` (default; measured to render text/lines/dials while the live
NVIDIA session runs) or `GESTURE_VK=nvidia`. Requires `~/.local/bin/stardust-xr-server-verify`
(in-engine screenshots; read-only use, copied, never executed in place), `Xvfb`, `xdotool`,
`dbus-daemon`, `python3` + Pillow, and `$STARDUST_BOOTSTRAP/prefix/usr/share` resources.

## Doctor

```bash
scripts/verify/gesture/lab-harness.sh doctor
```
Read-only. Requires 0 BAD: private run dir, XDG not under `/run/user`, instance socket in the
private dir, each owned pid alive with its recorded start ticks, server exe is the private
copy, lab ready, lab data dir private, sim hands ready, lab build revision logged.
`scripts/verify/gesture/lab-harness.sh status` lists owned processes.

## Drive

All UI actions are real pointer input on the private display. Controls are addressed by id
through the lab's own `UI_LAYOUT` log line (projected from its layout), never coordinates you
guess. A control not shown in the current step is revealed first by pressing its home chip
(`UI_HOME`), and clicked only after its `UI_READY` line.

| Goal | Command | Observable result |
|---|---|---|
| Press a button | `lab-harness.sh press "Fit"` | reveals it (`Step: Fit`) if needed, waits for `UI_PRESSED Fit`, logs to `actions.log` |
| What is shown | `lab-harness.sh controls` | latest `UI_LAYOUT` + every `UI_HOME` |
| Turn a dial | `lab-harness.sh turn "Pinch enter" -90` | press at centre, drag to 3× radius, sweep; clockwise (negative) increases. `LAB_EVENT {"event":"dial",…}` |
| Play a hand script | `lab-harness.sh hands play pinch` | waits for `SCRIPT_DONE play pinch`; scripts: `pinch`, `near-miss`, `deep-near-miss`, `rest`, `palm-up-hold`, `pinch-dropout`, `palm-up-brief`, `palm-tilt`, `pinch-x3` |
| Tracking loss | `lab-harness.sh hands hide` / `show` | hand stops being published (`Missing`) |
| Screenshot | `lab-harness.sh shot <label>` | `evidence/NN-<label>.png` + `.meta.json` (fails on blank frames) |
| Reload from disk | `lab-harness.sh restart-lab` | stops only the verified lab pid, relaunches on the same data dir, keeps the old log as `lab-session-N.log`; new `session_open` shows head/active/preview/draft hashes |
| Read state | `lab-harness.sh lab inspect` | JSON: takes, labels, partitions, seals, revisions, draft, active |
| Replay equality | `lab-harness.sh lab replay` | one JSON line per take, exit 1 on any mismatch |

Full journey (the canonical proof; 9 takes, two validated commits with fresh held-out takes for
the second, undo, activation + rearm, lab restart + reload, replay equality; 22 assertions):
```bash
scripts/verify/gesture/drive-calibration-journey.sh
```

## Evidence

Per run: `.verify-evidence/gesture-lab/<run-id>/` (gitignored, survives cleanup) holding
`NN-*.png` before/after frames, `actions.log` (every press/turn/hands command with
coordinates), `journey.log`, `doctor.txt`, `inspect-before.json`, `inspect-after-commit.json`,
`inspect-final.json`, `replay.jsonl`, `journey-summary.json`, `final-data/` (copy of the
run's takes/labels/splits/profiles), `logs/` (server, lab, hands, xvfb, dbus),
`owned-processes.log`, `live-before.json`, `live-after.json`, `live-invariance.json`, `run.txt`.

Proof standard: a screenshot alone proves nothing. Pair each pointer action with the lab's
`UI_PRESSED`/`LAB_EVENT` line, the frame after it, and the persisted side effect read back by
`inspect` (revision files, HEAD, ACTIVE, labels) plus `replay` equality. Do not use internal
setters, direct file edits or the domain test API as UI proof. The sim hand is SYNTHETIC:
it proves the pipeline, not human recognition quality or live-headset observation.

## Cleanup

```bash
scripts/verify/gesture/lab-harness.sh down
```
Stops only recorded pids whose start ticks still match (signalling their own process group),
lists any survivors in owned groups (must be `[]`), copies logs and data into evidence, takes
the live after-snapshot and compares (`live unchanged: yes`), then deletes the `/tmp/glr.*`
run dir. Evidence stays. Run it after every failed attempt too. Never `pkill`, never kill by
name or port, never touch WiVRn/WayVR/GNOME/dashboards/grok-bot/live Stardust.

## Helpers

| Helper | Invocation |
|---|---|
| `scripts/verify/gesture/lab-harness.sh` | `up`, `doctor`, `status`, `restart-lab`, `press "<label>"`, `turn "<dial>" <deg> [start_deg]`, `hand-press "<id>"` (one logged `RETRY` if a poke produced no press), `hand-turn "<dial>" <deg>`, `hands <cmd>` (`play <script>`, `poke`, `pinch-turn`, `carry x0 y0 z0 x1 y1 z1`, `nudge`, `home`, `route`, `hide`/`show`), `shot <label>`, `click <x> <y>`, `drag <x> <y> <x2> <y2> [steps]`, `lab inspect`, `lab replay [--take ID]`, `evidence`, `down` |
| `scripts/verify/gesture/drive-calibration-journey.sh` | no args; exit 0 only if all journey checks pass and live state is unchanged |
| `scripts/verify/gesture/drive-ghost-guidance.sh` | no args; ghost guidance drive with pixel-count + provenance checks |
| `scripts/verify/gesture/drive-palm-up-fit.sh` | no args; palm-up fit → validate → commit → activate → recognised in lab + demo |
| `scripts/verify/gesture/drive-gravity-up.sh` | no args; palm-up in a 40°-tilted lab frame with stage up vs forced `assumed` fallback |
| `scripts/verify/gesture/drive-time-ranges.sh` | no args; suggest → dial trim → confirm → episode validation with latency |
| `scripts/verify/gesture/drive-every-control.sh` | no args; every button (48) and dial (6) operated by the SIMULATED HAND only; Close lab last (the lab must exit) |
| `scripts/verify/gesture/drive-guided-flow.sh` | no args; the milestone-7 flow with the sim hand (split, auto-fit, live Try, dial nudge, Save refusals + fixes, demo ghost, Close); `GUIDED_ROUND=rN` names frames |
| `scripts/verify/gesture/drive-playground.sh` | no args; Play with the sim hand (carry/toss, light, push wave, reset) + frame cost on the Play step |
| `scripts/verify/gesture/drive-hero-shots.sh` | `[--m6\|--before]`; design-review frames (default: the milestone-7 flow); `GESTURE_NO_DEMO=1`, `GESTURE_CAM=x,y,z` |
| `scripts/verify/gesture/contact-sheet.py` | `BEFORE AFTER OUT.png`; before/after grid of hero frames |
| `scripts/verify/gesture/stress-server.sh` | `<cycles>`; lab restart + UI churn per cycle, fails if the private server dies (`STRESS_CONTROL=1` for the pre-M6 build) |
| `scripts/verify/gesture/live-snapshot.py` | `snapshot OUT.json`; `compare BEFORE AFTER [REPORT]` (reads systemd user props, /proc comm/stat/exe hashes, binary hashes; never cmdlines/environ) |

## Stand-in differences (what this proof does that the real target will not)

- A private copy of the patched `stardust-xr-server-verify` in flatscreen mode, not the live
  `stardust-xr-server -s` session on WiVRn/OpenXR.
- lavapipe software Vulkan, not the NVIDIA GPU the live session uses.
- Buttons and dials are operated by the server's flatscreen mouse pointer (`select`) via
  XTEST, and by the SIMULATED hand (`hand-press` pokes, `hand-turn` pinch-and-sweep,
  `drive-hand-path.sh`). Real-hand pokes and pinches (overshoot, drift) are untested.
- Hands come from `gesture-sim-hands` with its own routing policy (only fields ≤3 cm from the
  palm by default, `route` widens it; grants captures like the server's methods), not from the server's `oxr_hand` routing, which may order,
  capture or withhold hands differently.
- Fixed camera at the origin: no head pose, no recenter, no reference-space changes.
- Data is SYNTHETIC and declares itself (`declared_source`), so it can never validate a
  profile for a real source.

## Unverified here (needs Taylor + headset)

Real hand-tracking precision and latency, natural-gesture false activations, embodiment and
comfort, physical dial feel with a pinching hand, whether live headset hands are routed to
the lab's field at all, and whether ghost guidance actually helps a real person.

Maintenance: after behaviour changes update `features/*.md` and rerun the journey; use
`/maintain-verification-skill` for honesty passes.
