# Distance pinch: the `hand-ray` app (milestone 10)

This is M9-SCOPE.md item 1, slice 1a. You aim with a hand ray and pinch to grab, so you can
move things you can't reach. It is built to Taylor's answers of Nov 10, 1:07 PM:
- Both ray origins exist and switch live. The default is shoulder-through-pinch, and every
  lock logs which mode it used.
- The live launch is Roadie's call.

Labels: **(M)** measured, **(I)** inferred, **(G)** guess.

## What it is

`crates/hand-ray` is one client. There are no server or core changes, and nothing goes in
`~/.local`.

- **Where the hands come from:** an observe-only handler on a 25 m sphere around the user.
  - It never asks to hold a hand (capture) (M: code).
  - Its hands go through the M8 pose engine and `MotionEngine`, so the **M8 pinch clutch
    decides when a pinch starts and ends**. It uses Taylor's active shared profile, read-only.
- **One beam per hand:** a molecules `InputMethod::new_beam`, moved to the hand's ray every
  frame.
  - It sends a `Pointer` with `select` and `grab` set to 1 while locked.
  - Protostar's hexagon launcher, the battery, the desk toys and the panels already react to
    that (asteroids `Grabbable`, `grab` > 0.9). They need no changes (M: code; M: drive, on a
    `Grabbable` test target).
- **The rules** (`src/controller.rs`, 12 unit tests):
  - **Target lock:** the target locks at pinch-down. It is taken from the ray **60 ms before
    the press**, because closing the fingers swings the ray (M9: 6–48 mm of onset motion).
    While locked, only that target gets the ray, even if the ray drifts off it.
  - **Near reach wins:** while anything compact is within **15 cm** of the pinch point, the
    ray hides and sends nothing, and a pinch that starts there never locks.
  - **What ends a lock:** a release, a **tracking loss** (it counts as a release: one last
    unpressed frame at the last ray), or a **fist** (M8 clutch suppression).
  - **A hand that comes back still pinched** must release before it can lock again (M8
    clutch).
  - **When the ray hides:** while the hand is untracked, near something, or has no usable
    ray.
- **The two rays** (`src/ray.rs`):
  - **Shoulder (default):** from an estimated shoulder, through the pinch point. The shoulder
    is the head pose (`stardust-hmd`) offset 17 cm to the side, 20 cm down and 5 cm back, in
    the head's yaw-only frame. These offsets are guesses (G).
  - **Palm:** out of the palm, along the palm normal (today's palm-reach ray).
  - Both are smoothed with time constants of 20 ms (origin) and 50 ms (direction), so
    smoothing doesn't depend on the frame rate (M: test).
- **What you see:** a ray to the hit point (or 1.5 m) with a small 3-axis marker at the hit.
  - grey: nothing under the ray;
  - cyan: over a target;
  - orange: locked.
- **Which hits count:**
  - Its own sphere is ignored: any hit more than 15 m deep.
  - Catch-all fields (more than 1 m deep, such as the bead's 6 m sphere) rank after compact
    targets.
  - The rest rank like the server's mouse beam: `hypot(deepest, 5·|min|)`.
- **The bead** (`cylinder-shell/src/wire_bead.rs`, separate commit) now accepts a `Pointer`.
  - A ray on the bead lands at the point along the ray at the bead's distance.
  - A drag keeps following the ray (1 unit test).
  - **It isn't live until the session is restarted** with the new cylinder-shell.

## Switching the mode live

```
hand-ray mode shoulder|palm|toggle|show
```

- It writes `~/.config/io.github.TaylorBeeston.HandRay/mode`, which the app re-reads about 4
  times a second. Bind `hand-ray mode toggle` to a key to switch from the keyboard.
- I didn't put it in the shared gesture profile: the lab writes that profile and its hashes
  are checked.

## Launching into the live session (Roadie)

Only after the private-server drive passes; see Verification. **Read the first risk below
(host-mirror panels) before launching.**

```
W=/home/taylor/.herdr/worktrees/stardust-desktop/hp-stardust-gestures-t-0001-gesture-foundation-and-calibration-lab
RUN="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
pid=$(bash -c 'STARDUST_INSTANCE=stardust-0 setsid nohup "$1" >> "$2/hand-ray.log" 2>&1 < /dev/null & echo $!' \
  _ "$W/target/gesture-verify/release/hand-ray" "$RUN")
sleep 0.5; [ "$(cat /proc/$pid/comm 2>/dev/null)" = hand-ray ] && echo "$pid" > "$RUN/hand-ray.pid"
```

- **Why `bash -c`:** there's no job control in it, so `setsid` doesn't fork and `$!` is the
  real PID. The `comm` check confirms it before the PID file is written.
- **Optional:** add `HAND_RAY_NEAR_M=0.10` after `STARDUST_INSTANCE=stardust-0` to shrink
  near reach (see the wrist-menu risk). The default is 0.15.
- **To stop it:** kill that recorded PID only.
- **No restart needed:** it's an ordinary client.
- **Watch it:** `grep -E 'RAY_(READY|MODE|EVENT)' "$XDG_RUNTIME_DIR/hand-ray.log"`.
- **Startup:** it refuses to start without `STARDUST_INSTANCE`. It logs `RAY_READY` with the
  mode, the mode file and whether the head pose is available.
- **The bead** also needs the new cylinder-shell, which means a session restart. That's
  separate, and Taylor's call.

## Verification (headset-free)

- **Unit tests** (`cargo test -p hand-ray`, 13): geometry, smoothing, ranking, and the lock
  state machine frame by frame. That covers hover, the 60 ms lookback lock, drift while
  locked, near reach, a near pinch moving away, tracking loss, re-arming, suppression, a
  pinch on nothing, and determinism.
- **Bead** (`cargo test -p cylinder-shell pointer_ray`, 1).
- **Real renderer:** `scripts/verify/gesture/drive-hand-ray.sh` runs a private flatscreen
  Stardust server with the sim hand, `hand-ray` and `ray_target`.
  - `ray_target` is a 12 cm box with the same asteroids `Grabbable` and
    `PointerMode::Align` as the battery, Protostar and spin sign. It logs each grab.
  - The drive makes 11 checks, all from the clients' own logs:
    - **A.** A far pinch locks one target (shoulder mode, head tracked), drags it at least
      15 cm and releases it.
    - **B.** Near reach hides the ray, the near pinch is ignored (`NearReach`), and the near
      target never gets a grab from the ray.
    - **C.** Tracking loss ends the lock as `TrackingLost`, and the target stops where the
      hand was last seen. A hand back in view still pinched doesn't grab until a fresh pinch.
    - **D.** `hand-ray mode palm` switches the live ray, a palm-mode pinch locks (logged
      `mode: palm`) and moves the target, and it switches back.
  - Screenshots:
    - **far drag:** the orange locked ray and marker on the green box, beside the lab panel;
    - **near:** the box next to the hand, and no ray;
    - **palm drag:** an orange ray into the box, turned to face along the ray (Align mode).
    - The sim hand itself isn't drawn; the hand shown is the lab's guide hand.

## Known risks

- **It will act on Taylor's host-mirror panels (M: code).**
  - Panels route a `Pointer` by its ray (`curved_pointer.rs` `snapshot_hit`), feed the
    hovering input to `on_motion` (the host cursor), and click on `select` > 0.5. The
    open-palm suppression filters only `Hand` input, not a `Pointer`.
  - hand-ray hovers like a mouse: an unpressed Pointer goes to every hit. So while a ray
    crosses comms, jira or the terminal, it will **probably move the real desktop cursor**,
    competing with his mouse. A pinch there locks the panel and **clicks or drags** in that
    window.
  - That is the M9 goal ("usable on Wayland windows"), but the hover-moves-cursor part may be
    unwelcome. Whether to launch before panels are excluded or hover-only is limited is
    **Roadie's or Taylor's call**. I added no heuristic.
- **The wrist menu may hide the left-hand ray (I).**
  - `wrist-menu` runs live and keeps a box field 4.5 cm up and 7.5 cm back from the left palm
    (`wrist_menu.rs` L679 and L660). By the synthetic hand's proportions, that's roughly
    15 cm from the left pinch point, right at the near-reach default.
  - The left ray may flicker or stay hidden whenever the menu shows. `HAND_RAY_NEAR_M=0.10`
    is the knob; check in the headset.
- **Another client holding the hand (I).** While a hand is captured, the server sends it
  only to the capturer. That is the repo's model, which `sim_hands` copies.
  - So hand-ray sees no hand data, and treats it like tracking loss: the ray hides, and a lock
    in progress ends as `TrackingLost`.
  - Under "near wins" this is mostly harmless. But a near grab in another app makes the ray
    vanish and then reappear when the grab ends.
  - The observe-only server branch would fix it, but needs a server restart.
- **Apps that watch hands block the ray (M).**
  - A field around the hand counts as near reach: the Gesture Lab's stage field sat at 5 cm
    and 9 cm in the drive, and the add-on demo has one too. Near them the ray stays hidden.
  - The live session's `startup.sh` launches neither (M9).
- **Field-depth heuristics (I).**
  - Any other app with a field more than 15 m deep would be ignored.
  - Catch-alls more than 1 m deep, such as the bead, are always under the ray and get hover
    input. The bead itself decides whether the ray is on it.
- **Two pinch definitions.** The ray uses the lab profile's geometric pinch, while near-field
  apps use the server's `pinch_strength` > 0.9. Within 15 cm the ray stays out of the way
  (near wins), so they shouldn't both act on one pinch (I).
- **Thresholds are guesses (G):** the shoulder offsets, the 15 cm near reach and the 60 ms
  lookback are not fitted.
- **Align mode turns things (M: code).** In `PointerMode::Align` (battery, Protostar, spin
  sign), a ray-held object turns to face along the ray. How that feels in the headset is
  unknown.
- **Not covered by the sim:**
  - **The left hand:** the sim only has a right hand.
  - **A near grab by the hand itself:** the sim hand publishes no `pinch_strength`, and
    `Grabbable` needs it for a hand grab (M: code).
  - **Real tracking jitter, the frame rate, and cost per frame.**
- **The bead is unproven in a renderer.** The harness can't run cylinder-shell, and the bead
  change isn't live until a session restart.

## Headset checklist (Taylor)

0. Point the ray across a host-mirror window without pinching. Does the desktop cursor
   follow the ray? If that's unwanted, stop the app and tell Roadie.
1. With the app launched, a grey ray comes from each hand. It hides when your hand is within
   a hand's width of a widget. Raise your left wrist with the wrist menu showing: does the
   left ray stay hidden?
2. Point at the battery 1–2 m away. The ray turns cyan; pinch and it turns orange. Move your
   hand and the battery follows; let go and it stays.
3. Do the same with Protostar's hexagon and a desk toy.
4. During a drag, drop your hand out of view. The thing stays where it was.
5. Bring your hand back still pinched. Nothing is grabbed until you release and pinch again.
6. Make a fist during a drag. It lets go.
7. Run `hand-ray mode palm`: the ray now comes out of your palm. Run `hand-ray mode toggle`
   to switch back.
8. Rest your hands for 2 minutes with the ray visible. Count the `"event":"locked"` lines you
   didn't intend.
9. After the next session restart with the new cylinder-shell: point at the bead, pinch and
   drag. The cylinder turns.
10. Send the `RAY_EVENT` lines from `hand-ray.log` back.

## For later (Taylor's answers, not built)

- A long still pinch on a window will be a **right-click** (the scroll slice, M9 item 3).
- Recenter keeps the bead and widgets **fixed in the room**: no head-relative placement.
- No recovery tool: restarting WiVRn covers that.
