# M9 scope: Stardust as Taylor's daily driver

Scope only: no code, installs, restarts or pushes went into this. It covers Roadie's brief
`m9-scope.md` (Nov 10, 2026), items 1 to 3. "Later" items are listed at the end, unscoped.

Labels:
- **(M) Measured:** read in source, a file, a replay or a command this session.
- **(I) Inferred:** deduced from a measurement.
- **(G) Guess:** a proposal or estimate.

Source paths are relative to:
- **this repo**, the `stardust-desktop` worktree;
- **`bootstrap/`**, `~/dev/open-source/stardust-bootstrap`, which is what `stardust-session.service` runs (M);
- **`molecules`**, the crates.io `stardust-xr-molecules 0.53.0-rc.1`;
- **`asteroids`**, the git checkout `05aea7b` that `Cargo.lock` resolves through `[patch.crates-io]` (M).

## Taylor's answers (Nov 10, 1:07 PM) and what changed

1. **Ray origin:** build both (shoulder through the pinch, and along the palm), with a live
   switch. The default is shoulder, and each commit logs its mode. Built in M10: see
   `HAND-RAY.md`.
2. **Launching:** OK into the live session once the private-server sim tests pass. Roadie
   does the launch.
3. **Recenter:** the bead and widgets stay fixed in the room, as now. Head-relative placement
   is dropped from item 2.
4. **A long still pinch on a window** is a **right-click**. That's for the later scroll slice
   (item 3); not built.
5. **No recovery tool:** restarting WiVRn covers it. Dropped from scope.

## The one finding behind all three items

Today a hand can only reach what is near it. The server's hand input method is a *points* query:
- it uses the four fingertips, with `margin: joint.radius + 0.5` (`bootstrap/org.stardustxr.Server/src/objects/input/oxr_hand.rs` ~L380-390) (M);
- handlers are ranked by fingertip-to-field distance (`hand_sort_distance`, same file) (M).

So a handler whose field is more than about 0.5 m from every fingertip never receives that hand (I).

The mouse pointer is the only input method with a ray (a beam, `mouse_pointer.rs` L360) (M). The controller is another points method (`oxr_controller.rs` L469), and it is disabled when hands are tracked (bootstrap commit `2c22107`) (M).

That is Taylor's "only what I can physically reach", in code.

**What already exists to build on:**
- **Client-hosted input methods.** molecules 0.53 lets any client host one, including a beam (`InputMethod::new_beam`, `molecules/src/input_method/mod.rs` L360) (M). The lab's `gesture-sim-hands` is exactly such a client (M).
- **Pointer-ready existing elements.** They respond to an `InputDataType::Pointer` that carries the right datamap keys:
  - `Grabbable` grabs on `"grab"` > 0.9 (`grab_pinch_interact`) (M);
  - buttons and selects use `"select"` > 0.9 (`select_pinch_interact`) (M);
  - cylinder panels click on `"select"` and route a Pointer by ray (`crates/cylinder-shell/src/curved_pointer.rs` `snapshot_hit`) (M).
  - Battery and Protostar use a `Grabbable`, and so do the desk toys (asteroids `components::Grabbable`, which wraps the molecules one: I) (M by grep).
  - So a hand-driven Pointer would move them, and click panels, without changing those apps (I). The harness must confirm this for each app.
- **The M8 pinch clutch** (`hand_gestures::motion`): pinch drag, flick and roll, with "tracking loss = release" and "grab or poke suppresses" (M, synthetic and replay only).

## 1. Distance pinch: aim with a hand ray, pinch to commit

### Where it lives today

| Piece | Where | What it does |
|---|---|---|
| Hand input method | `bootstrap/.../objects/input/oxr_hand.rs` | Points query, ~0.5 m reach; `pinch_strength` and `grab_strength` datamap (M) |
| Mouse beam | `bootstrap/.../objects/input/mouse_pointer.rs` | The only beam the server builds; `select/context/grab/scroll_*` datamap (M) |
| Palm-reach ray | `crates/palm-reach` (`palm_wm`) | Open palm *arms* a ray along the palm normal; a **fist** grabs. Fitted thresholds in STATUS.md ("Palm reach fit") (M) |
| Bead grab | `crates/cylinder-shell/src/wire_bead.rs` | Near-field: pinch or grab within `BEAD_GRAB_M` = 4.5 cm. Far: the palm-reach ray plus a fist. A big sphere field is how far hands reach it at all (M) |
| Panel input | `crates/cylinder-shell/src/curved_pointer.rs` | Pointer: by ray. Hand: `stable_pinch_position` within ±0.2 m of the surface. Pinch = BTN_LEFT. Open palm = slide/settle (M) |
| Widgets | `bootstrap/org.stardustxr.Battery`, `bootstrap/org.stardustxr.Protostar/hexagon_launcher`, `crates/desk-toys` (spin sign, Newton's cradles) | `Grabbable` (molecules, or asteroids wrapping it), near-field only for hands (M by grep; reach I) |
| Protostar fork | `~/dev/open-source/protostar-cylinder`, branch `roadie/cylinder-launch` (M) | Cylinder launch support; pushed, not installed over the live hexagon (STATUS.md) |
| Wayland windows | cylinder panels (host-mirror / `stardust-xr-wayland-service -p stardust_cylinder_shell`) | Same as panel input (M) |

**Conflict with Lens's rule:** the palm-reach path arms on a bare open palm and commits on a fist. The rule is "a bare pose is never a command; pinch commits".

### Data shape first

| Type | Meaning |
|---|---|
| `HandRay { origin, direction, source }` | `source` is either `PinchPoint` (origin at the pinch point, direction from an estimated shoulder through it, the Quest-style ray) or `PalmNormal` (today's palm-reach ray). It is smoothed with a direction low-pass. |
| `RayTarget { handler, hit_distance, hit_point }` | What the ray hits, nearest first: the beam query's result. |
| `Clutch` | M8's `ClutchState` (`Armed`, `Held`, `AwaitRelease`, `Suppressed`). An observed pinch press while `Armed` locks the target. A release or tracking loss ends it, and nothing fires on loss. |
| `TargetLock { target, ray_at_press, hit_at_press }` | The target stays locked for the whole pinch even if the ray drifts off it. Deltas are measured against `ray_at_press`. |
| `NearFarArbiter` | Near wins. If any handler is within the near band of the fingertips, the ray is hidden and sends nothing. |

**Emitted** as an `InputDataType::Pointer` with this datamap:
- `select` = 1.0 while pinched;
- `grab` = 1.0 while pinched (so `Grabbable`s follow);
- `scroll_continuous`, filled by item 3.

### Where it should run (recommendation)

| Option | Hand source | Needs | Testable without a headset |
|---|---|---|---|
| **A. Client "hand-ray" method** (new crate) | The hand data the server already routes to it. It needs a field that sits near the hands, or the observe-only marker. | Launch into the session; no server change (I) | Yes: `gesture-sim-hands` publishes `InputDataType::Hand` the same way (M) |
| B. Beam inside `oxr_hand.rs` | OpenXR joints directly | Server rebuild + stardust-session restart | **No.** The private flatscreen harness has no OpenXR hand tracker, so `sim_hands` can't drive it (I) |

**Recommendation (G):**
- Put the ray, clutch, lock and arbiter in a dependency-free module next to `hand_gestures::motion`, so replays and synthetic tests cover it.
- Run it first as **option A**: a small client that hosts one molecules beam per hand.
- **Risk in A (I):** its hand-source field must not disturb ranking for other apps. `hand_sort_distance` takes `.abs()` of field distance, so fingertips deep inside a large enclosing field rank it *last*, not first (I, not yet tested). Measure this in the harness before relying on it.
- The observe-only server branch would remove the risk, but it needs a server restart.

**Ray origin:**
- Replay can test only hand-derived rays. Takes record hand samples and no head pose (`EngineInput` has no HMD; M).
- The shoulder estimate needs the HMD pose at run time. That is available from the server's `stardust-hmd` spatial (M: `objects/hmd.rs`), but not replayable.

### Smallest first slice Taylor can feel

**Slice 1a, the bead, then everything:**
- A hand ray drawn from the pinch point. Pinch while it is on the bead, move your hand, and the cylinder turns and lifts (today's `GroupGrab` IPC). Release ends it.
- The same client then drives any `Grabbable` (Protostar, Battery, desk toys) and panel clicks with no changes to those apps (I).
- Thresholds go in the shared profile as `ray.*` parameters, stored only away from their default like `motion.*`.

**Not in the slice:**
- two-handed resize;
- ray-scrolling (item 3);
- retiring the palm-reach fist path. It stays until the pinch ray is proven in the headset.

### Verify without the headset

- **Unit and synthetic tests:** for the ray, clutch, lock and arbiter, as in `crates/hand-gestures/tests/motion.rs`:
  - a ray swept across a target;
  - a pinch off-target, which must not lock;
  - loss mid-drag, which ends at the last pose;
  - near beats far;
  - a fist or poke cancelling.
- **Replay:** of `~/gesture-lab-headset-20261109` (always a copy) for false *locks*: a pinch press while a target is under the ray during ordinary use.
  - There is no `~/gesture-lab-headset-20261110` (M: only `…09` exists).
  - Replay can't place targets, so this measures ray steadiness (angular jitter at pinch press and release), not hits.
- **Real renderer:** `scripts/verify/gesture/lab-harness.sh` plus `gesture-sim-hands`, extended with `aim <x y z>`.
  - The private server holds a bead-like target and a molecules `Grabbable` 1.5 m away. The sim hand stays at home, aims and pinches.
  - Assert the target moved, and that the live snapshot is unchanged.
  - **Not** `headless-vr.sh`, `scripts/verify.sh` or `side-harness` (standing rule).

### Headset checklist (Taylor)

1. With your arm relaxed at your side, point at the bead at its usual spot and pinch. The cylinder follows; release leaves it there.
2. Pinch at the bead with the ray just off it. Nothing happens.
3. Drag the bead out of view (your hand leaves tracking). It stays where it was last seen and doesn't jump.
4. Point at Protostar, the battery and one desk toy, pinch-carry each one 1 m, and release.
5. Point at a host-mirror window and pinch. It clicks where the ray is.
6. Reach a widget within 20 cm. The ray hides, and the near pinch works as today.
7. Make a fist or poke during a ray drag. It cancels.
8. Rest your hands for 2 minutes with the ray visible. Count unintended locks.

### Risks, and restarts it needs

- **Restart (flag; don't do it):**
  - option A needs Taylor to launch a new client into the session (no server restart, I);
  - any cylinder-shell change needs a session restart (STATUS precedent);
  - option B needs a server rebuild plus a stardust-session restart.
- **Double delivery:** a widget within 0.5 m gets both Hand (points) and Pointer (ray). The arbiter must be the only thing that sends.
- **Ranking disturbance** from option A's hand-source field (see above).
- **Captures starve option A (I).** The repo's model of the server's hand method (the `sim_hands` header) is that while a hand is captured, it sends only to the capturer.
  - So the ray freezes or vanishes whenever any app captures that hand. That's fine under "near wins", but it must be visible as such.
  - The client's own field must never request a capture.
- **Ray jitter at pinch onset:** onset motion of 6–48 mm within 150 ms (item 3 table, M) also swings a pinch-point ray. The lock must use the ray from *before* the press (G: about 50–100 ms earlier).

## 2. One-step startup and recovery

### Where it lives today

| Piece | Where | Status |
|---|---|---|
| Recenter hotkey | GNOME custom keybinding `<Super><Control>r` → `~/.local/bin/stardust-recenter-all` (identical to `scripts/stardust-recenter-all`) (M) | Calls `stardust-shell recenter` (`~/dev/open-source/stardust-shell/src/recenter.rs`: libmonado `mnd_root_recenter_local_spaces`), then `stardust-dual-mirror-recenter` (curved *Flatland* panels via `$XDG_RUNTIME_DIR/flatland-curve/`) (M) |
| Cylinder recenter | `crates/cylinder-shell/src/cylinder.rs` `reanchor`; `LayoutRequest::Reanchor` in `layout_ipc.rs` (M) | **Nothing sends it on recenter.** It is only sent on bead release when `CYLINDER_BEAD_REANCHOR=1` (`xr.rs` ~L543) (M). Cylinder yaw and height live in the `cylinder-layout` process's memory (I). |
| Widget positions | asteroids `initial_state()` (`asteroids/src/client.rs` L44-62) (M) | Writes `~/.config/<app_id>/initial_state.ron` **only if it doesn't exist** and never saves a move (M). Every file there is at the origin (M): `io.github.TaylorBeeston.{CylinderShell,NewtonsCradles,SpinSign}` and `org.stardustxr.{Battery,…}`. |
| Session restore | `bootstrap/org.stardustxr.Server/src/session.rs` `save_session` (M) | The per-client save loop is commented out (M). |
| Startup | `stardust-session.service` → `bootstrap/startup.sh` (cylinder-layout, wayland-service, `gravity -- 0 0.0 -0.5 hexagon_launcher`, black-hole, wrist-menu, toasts); mirrors via `ExecStartPost=stardust-mirrors-autostart` (M) | Protostar is placed at a fixed offset from the session root at launch (I). How Battery and the desk toys are launched isn't in `startup.sh` (M) and wasn't traced. |
| Bead out of reach | The gap is straight ahead at yaw 0, with the bead on the lower ring at radius 0.70 m (`cylinder.rs` relayout, `wire.rs`) (M) | 0.70 m forward, below the panels, is at or past arm's length (I). After a session restart or recenter, the yaw and height don't follow Taylor (I). |

**Perf:** Roadie reports VRAM growing about 1.1 GB/hr on a fresh server. I haven't measured it; the GPU is NVIDIA (vendor `0x10de`, M). Recovery today is a manual wivrn and stardust restart (brief).

### Data shape first

- **`Placement { app_id, anchor, pose }`.** `anchor` is `Cylinder` (relative to the gap and the cylinder axis), `Body` (relative to the head at the last recenter) or `World`.
  - One file, `~/.config/stardust-desktop/placements.ron`. It is written on grab release (debounced) and read at launch.
  - It replaces the never-updated `initial_state.ron` pose fields (G).
- **`RecenterEvent { at, hmd_pose }`.** One fan-out:
  1. runtime recenter (`stardust-shell`);
  2. cylinder `Reanchor(hmd_yaw, hmd_height)`;
  3. every `Body`/`Cylinder` placement re-placed from the new anchor.
- **`HealthSample { at, server_pid, vram_mib, frame_ms_p95 }`.** It feeds the perf gate and the "recover?" prompt.

### Smallest first slice Taylor can feel

**Slice 2a: Super+Ctrl+R also fixes the cylinder.**
- After the runtime recenter, `stardust-recenter-all` runs `stardust-cylinder-nudge reanchor <yaw> <height>`. That subcommand exists and sends `Reanchor` (M: `scripts/stardust-cylinder-nudge` L40).
- **Inputs:** a shell script has no head pose. It sends yaw 0, meaning straight ahead in the freshly re-originated LOCAL frame, and a stored preferred height.
  - That works only if the cylinder lives in the frame Monado's recenter moves (I; checklist item 2 proves it).
  - If it doesn't, 2a needs cylinder-shell to read the `stardust-hmd` pose and reanchor itself. The only existing caller (`xr.rs` ~L543) sends the group's own yaw and y, and its comment calls the head-pose version a headset follow-up (M).
- Then cylinder-shell adds the placement record for its own bead and height.

**Slice 2b: Protostar, the Battery and the desk toys save on release and restore at launch.**
- Each saves its `Placement` on grab release and restores it at launch.
- That is one shared helper crate (G), but each app needs a rebuild. Battery and Protostar live in bootstrap with their own lockfiles.

**Slice 2c, later: `stardust-recover`.**
- One command (and a wrist-menu button) that restarts the stack in a known order and reports what it did.
- It is gated on Taylor's OK, because it is by definition a restart tool.

### Perf gate (scoped)

- Extend `scripts/verify/gesture/stress-server.sh`: it already runs the private server with churn and tracks only its own PID (M).
- Sample VRAM for **that PID only**, every 30 s for 20–30 min.
  - `nvidia-smi --query-compute-apps=pid,used_memory` may list only compute contexts; a Vulkan renderer may show up only as a type-G process (I).
  - The first gate run must confirm the PID appears. If it doesn't, fall back to `nvidia-smi pmon -s m` or the process table.
- Fail if the VRAM slope is above a threshold (G: 100 MiB/hr).
- **Not proven:** whether the flatscreen private server reproduces the leak. If it doesn't, the leak is in the XR path, and the gate has to run on the live session, which is Taylor's call.

### Verify without the headset

- `cylinder.rs` unit tests for `reanchor`; one exists today (`grab_wraps_and_reanchor_resets`, M). Add "recenter after a group grab puts the bead ahead within reach".
- **Private layout socket only.** Run `cylinder-layout` with `CYLINDER_LAYOUT_SOCK` in a temp dir, and send `Reanchor` from the recenter script pointed at it. **Never** the live `stardust-cylinder/layout.sock` (AGENTS.md).
- **Placement round-trip:** launch a widget in the private harness, sim-hand carry it (`carry` already exists, M), quit, relaunch, and assert the pose.

### Headset checklist (Taylor)

1. Cold start. The widgets appear where you last left them; nothing needs pinching back.
2. Turn 90°, press Super+Ctrl+R. The cylinder gap and bead are straight ahead at chest height.
3. Move the battery, restart the session, and the battery comes back where you put it.
4. After 1 h of normal use, note the VRAM reading the gate prints, and whether recover was needed.

### Risks, and restarts it needs

- **Restarts:**
  - cylinder-shell and cylinder-layout changes need a stardust-session restart (I; STATUS precedent);
  - each widget with save-on-move needs a rebuild and relaunch;
  - `stardust-recover` is a restart tool.
- **Reference frame:** `Body` placements depend on what "recenter" moves. Monado re-origins LOCAL, while the old flatland-curve anchor lives in STAGE (comment in `stardust-recenter-all`, M). Placements must be stored in the frame recenter moves, or they drift by the recenter delta (I).
- **The VRAM figure is reported by Roadie, not measured here.**

## 3. Hand scrolling on pointed-at windows

### Where it lives today

- **Hand on a panel:** pinch = BTN_LEFT press and release (`curved_pointer.rs`, `pressed("select", |h| &h.index)`) (M).
- **No hand scroll path exists** (M).
  - In `curved_pointer.rs`, scroll comes in only as an input's `"scroll"` datamap, which is the controller's key (`oxr_controller.rs` L1070) (M).
  - The mouse beam publishes `scroll_continuous` and `scroll_discrete` instead (M). Panels probably receive those through asteroids `MouseHandler` (`xr.rs` ~L321) (I: not traced).
- The panel side already accepts `ScrollSource::Finger` → `Touch` (`xr.rs` L125) (M). That gives GTK and Chromium kinetic scrolling with a stop on release (I).

### Data shape first

```
PinchIntent = Undecided | Click | Scroll{ total, step } | Drag{ total, step }
inputs: clutch press/release (M8), pinch point (or ray hit on the panel), time since press
Undecided ─ release before HOLD_MS, never left DEAD_ZONE ─────────────▶ Click
          ─ left DEAD_ZONE before HOLD_MS ─────────────────────────────▶ Scroll (Finger source)
          ─ inside DEAD_ZONE for HOLD_MS, then left it ────────────────▶ Drag (BTN_LEFT held)
```

- The button press is **deferred** until the intent is known:
  - `Click` sends press and release on release;
  - `Drag` sends press at the hold point;
  - `Scroll` sends no button at all.
- It is a sibling of M8's `PinchDrag`, consuming the same clutch. For a distant window, "pinch point" becomes the ray hit point (item 1).

### Measured: the brief's rule on Taylor's real takes

**Method (repeatable):**
- A temporary test replayed every take in a copy of `~/gesture-lab-headset-20261109` through the pose engine, at the take's own profile revision. It was deleted and not committed.
- For each `index_pinch` latch Active span it took:
  - the pinch point (thumb and index tip midpoint) and the palm position;
  - the time each first left a dead zone, measured from the press point, or from the point at a "settle" time after the press.

**Data:** 2.66 min, 23 takes, right hand only, about 34 Hz, **7 pinches**. All were long pinches held deliberately still (2.0–5.4 s), from the lab's pinch takes. With no quick clicks and no deliberate scrolls, this measures only **false scroll and drag**. Click recall and scroll recall are unknown.

**Pinch-point displacement from the press point (mm, M):**

| Pinch | Duration | By 150 ms | By 300 ms | Whole hold |
|---|---|---|---|---|
| 1 | 3.7 s | 6.1 | 6.4 | 13.6 |
| 2 | 5.4 s | 8.8 | 16.1 | 39.5 |
| 3 | 2.0 s | 15.4 | 15.4 | 15.4 |
| 4 | 2.2 s | 12.3 | 14.9 | 20.0 |
| 5 | 3.1 s | 48.3 | 56.0 | 78.1 |
| 6 | 4.3 s | 10.3 | 10.3 | 17.2 |
| 7 | 4.3 s | 13.3 | 13.7 | 39.9 |

**The brief's rule as written** (scroll if the hand moves before HOLD; dead zone from the press point), on the 7 held-still pinches (M):

| HOLD | Dead zone | Scroll (false) | Drag (false) | Click/hold (correct) |
|---|---|---|---|---|
| 300 ms | 10 mm | **6** | 1 | 0 |
| 300 ms | 15 mm | 3 | 3 | 1 |
| 300 ms | 20 mm | 1 | 2 | 4 |
| 300 ms | 30 mm | 1 | 2 | 4 |
| 150 / 500 ms | 10 mm | 5 / 6 | 2 / 1 | 0 / 0 |

On the palm position instead of the pinch point, at 300 ms / 10 mm: 3 scroll, 3 drag, 1 click (M).

**Settle first** (re-zero the dead zone at a settle time after the press; HOLD still counted from the press) (M):

| Settle | Dead zone | Scroll | Drag | Click/hold |
|---|---|---|---|---|
| 100 ms | 10 mm | 1 | 5 | 1 |
| 150 ms | 10 mm | 0 | 6 | 1 |
| 150 ms | 20 mm | 0 | 4 | 3 |
| 200 ms | 30 mm | 0 | 3 | 4 |

**Reading it:**
- (I) Most of the false scrolls come from the fingers closing during the first ~150 ms. With 30–50 ms between samples, the latch fires before the fingers have stopped moving.
- (M) Ignoring motion in the first 150 ms removes every false scroll here. (Unknown) What that costs a deliberate "pinch then move" can't be measured, because no take contains one.
- (I) The false drags that remain come from slow drift during holds of 2–5 s, which is longer than a click-then-drag. A speed gate on the drag ("moving faster than drift") is the likely fix.
- (G) Don't fit to 7 pinches. Directions only:
  - a settle of about 150 ms;
  - a scroll dead zone of at least 15 mm;
  - a drag that also needs a minimum speed.
- This answers part of M8 Lens question 3 (the dead zone that keeps a pinch-click from dragging).

**Caveats:**
- These spans come from the **lab engine's** pinch latch. The live cylinder uses the server's `pinch_strength` > 0.9 (`select`), whose press timing differs (I).
- The data is about 34 Hz, against 72–90 Hz live.
- All 7 pinches are one person, the right hand, and one session.

### Smallest first slice Taylor can feel

- **Near-field first.** On a cylinder panel, the `PinchIntent` classifier replaces the immediate BTN_LEFT:
  - a pinch that moves scrolls the window (Finger source, so kinetic);
  - a quick pinch clicks;
  - pinch, hold, then move drag-selects.
- **Then** the same classifier on the item 1 ray hit, for distant windows.
- Thresholds go in the profile as `scroll.*` parameters, stored only away from their default.

### Verify without the headset

- **Unit tests:** of the classifier, with synthetic onset motion (fingers closing for 120 ms, then still), drift and real strokes.
- **Replay:** the measurement above becomes a committed env-gated test, `GESTURE_LAB_REAL_DATA`, like M8's `motion_false_fires_on_real_takes`. It must report 0 false scrolls at the chosen defaults.
- **Private renderer:** `gesture-sim-hands` with a new `pinch-stroke` command over a private cylinder panel showing a scrollable test client. Assert scroll events, no BTN_LEFT, and that a quick pinch gives exactly one click.

### Headset checklist (Taylor)

1. Pinch and pull down on a browser page. It scrolls, keeps coasting after release, and selects no text.
2. Quick pinch on a link. One click.
3. Pinch, hold still about ⅓ s, then move. Text selects (a drag).
4. Pinch and hold still for 3 s, then release. No scroll, no drag, and one click (or a long-press, per question 4).
5. Repeat 1–3 in the comms and jira windows (Electron and the terminal).

### Risks, and restarts it needs

- **Deferring the button press** adds HOLD of latency to drags, and up to a release's worth to clicks (I). Taylor will feel it.
- **Restart:** any cylinder-shell change needs a stardust-session restart (I).
- **Host-mirror windows** reach the host through host-mirror. Whether host GNOME honours continuous Finger scroll from a virtual pointer is untested (I).

## Restarts and installs this work would need (flagged; none done)

| Change | Needs |
|---|---|
| Hand-ray client (option A) | Launching a new client into the live session (Taylor) |
| Hand beam in the server (option B) | Server rebuild, stardust-session restart |
| cylinder-shell / cylinder-layout (Reanchor on recenter, scroll classifier) | Install to `~/.local`, stardust-session restart |
| `stardust-recenter-all` change | Install to `~/.local/bin` (no restart) |
| Widget save-on-move | Rebuild and relaunch each widget, including the bootstrap Battery and Protostar |
| `stardust-recover` | It *is* a restart tool: Taylor's OK |
| VRAM gate on the live server (only if the private server doesn't leak) | Taylor's OK |

## Later (unscoped, from the brief)

- One cylinder panel per window instead of workspaces (`PanelShell`, `xr.rs` L36).
- Panels that follow Taylor when he walks away.
- 3D apps he can handle by hand.

## Questions for Taylor (max 5)

1. **Ray origin:** should the ray come from your shoulder through the pinch (Quest style, steadier) or along your palm (today's palm-reach)?
2. **Launching:** may the hand-ray client be launched into your live session as its own process, or should it wait until a session restart bundles everything?
3. **Where should "home" be for the bead and widgets:** relative to where you look when you press Super+Ctrl+R, or fixed in the room?
4. **A long still pinch on a window** (3 s, no movement): what should it do? A plain click, a right-click/long-press, or nothing?
5. **Recovery:** when perf is bad, may one button restart WiVRn and Stardust in order without asking, or should it only show what it would restart and wait for you?
