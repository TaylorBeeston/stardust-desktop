# Distance pinch: the `hand-ray` app (milestone 10)

This is M9-SCOPE.md item 1, slice 1a. You aim with a hand ray and pinch to grab, so you can
move things you can't reach. It is built to Taylor's answers of Nov 10, 1:07 PM:
- Both ray origins exist and switch live. The default is shoulder-through-pinch, and every
  lock logs which mode it used.
- The live launch is Roadie's call.

Labels: **(M)** measured, **(I)** inferred, **(G)** guess.

## M13: steady aim, no snap, coasts that stay with their panel (Nov 11, 10:35 AM)

Taylor, from the headset: "the current click is a bit janky with the way it freezes
position… not dependent on where my thumb/pointer are… snaps too aggressively… hard to
naturally do the momentum scrolling… momentum scrolling breaks if I scroll above the panel."

**1. Aim from a stable hand anchor, with no hard freeze.**
- **The ray** starts at, and aims from the shoulder through, the **centroid of the four
  finger knuckles** (`AimAnchor`). It is published live with only the one-euro filter.
- **The M10c onset freeze** and the drag correction are **off** (`freeze_on_onset`, kept only
  to reproduce M10c). The onset still picks the *target* from before the fingers moved; it no
  longer pins the ray.
- **Measured** (`tests/aim_anchor.rs`): 11 real pinches, Nov 9 and 10, both hands. The hit
  is on a panel 1 m away, with the hand's own rigid motion removed (each anchor taken in the
  palm's frame). p50 / p90 / max:

| Anchor | Pinch closing | Pinch opening | Still (noise) |
|---|---|---|---|
| Pinch point (M10c started the ray here) | 109 / 127 / 169 mm | 93 / 126 / 157 mm | 0.9 / 7.3 / 8.4 mm |
| Index base (M10c aimed through it) | 7.5 / 8.7 / 9.3 mm | 3.5 / 5.4 / 6.3 mm | 0.3 / 1.2 / 1.6 mm |
| Index knuckle | 5.0 / 5.5 / 5.9 mm | 2.6 / 3.2 / 4.1 mm | 0.3 / 0.6 / 1.0 mm |
| **Knuckle centroid (chosen)** | **5.1 / 6.4 / 6.5 mm** | **2.2 / 3.8 / 3.9 mm** | 0.2 / 0.9 / 1.1 mm |
| Wrist | 6.7 / 9.4 / 9.9 mm | 3.4 / 4.2 / 5.0 mm | 0.6 / 1.2 / 1.3 mm |

- **Snap:** how far the *published* ray is pulled from where the hand points, while pinched
  (closing through release):

  | | Pull | Largest jump |
  |---|---|---|
  | **Before (M10c)** | 114 / 546 / 601 mm | 5.5 / 346 / 585 mm |
  | **After (M13)** | **0 / 0 / 18 mm** | **0 / 0 / 18 mm** |

  - That pull and jump is the snapping Taylor felt.
  - After a release, a click pulse still holds the release ray for 80 ms on purpose, so the
    click lands where he released.

**2. A scroll and its coast belong to the panel they started on.**
- **Cause, from today's live log:** of 15 coasts, 7 ended `LeftTarget` and 4 ended `Disarmed`,
  most after 7–24 ms with 0 m travelled. Only 2 decayed.
  - A panel stays in the beam's hit list only while the ray is on it. So a hand dropping
    after the flick, or a scroll drifting past the edge, cut it off.
- **Surface vs object:** a compact hit the ray enters less than 15 mm deep is a **surface**.
  Live, panels measure 0 to −10 mm (the cylinder panels are 6 mm fields); widgets measure
  −40 mm and deeper.
- **A scroll on a surface pins the pointer, and the beam,** where the scroll was decided:
  - the panel keeps receiving it however far the hand drifts;
  - the travel still comes from the live ray;
  - the drawn ray runs from the hand to the pinned point;
  - the cursor stays where the scroll began.
- **A coast runs on that pinned ray.** It ends only on a **new pinch** (`Caught`), **decay**
  (or 2.5 s), or the **panel going away** (`TargetGone`). The gate disarming, the hand
  dropping or the ray wandering off no longer end it.
- **Objects** (deeper hits: Grabbables, widgets, the bead's sphere) keep the live pointer, so
  their drag is unchanged. They neither scroll nor coast.
- **Today's 15 live coasts replayed under the new rules:** the 11 that ended early would have
  run to decay (about 0.8–1.4 s each), taking total coast travel from 1.70 m to about 6.35 m.
  The 2 caught and 2 decayed are unchanged.

**3. Unchanged:** click, drag, right-click, the M11 scroll rules (0/11 false scrolls, 1/11
false drags), the arm gate (11/11 armed in time) and M12's no-false-flings (0 on the 11 real
pinches) all re-measured.

**Proof:**
- **Unit tests:** 30 ray + 1 mode. New ones cover:
  - a lock publishes the live ray (no snap);
  - a surface scroll pins and keeps scrolling past the edge;
  - an object gets a live drag, with no pin and no notches;
  - a coast survives the gate disarming;
  - only a new pinch or the panel going away ends it.
- **Sim** (`drive-hand-scroll.sh` **19/19**, `20261111-104504-3633376`, live unchanged; built
  in `target/m13-verify`):
  - a scroll whose live ray went **0.96 m above the panel's centre** (half-height 0.35 m)
    kept scrolling: 69 notches sent, 69 received;
  - a flick then a dropped hand (gate `dropped`) still coasted to decay (1.17 m/s, 1.21 s,
    0.37 m);
  - the M11 and M12 checks still pass.
- **`drive-hand-ray.sh`:** 21/21. **Workspace:** 280 tests. Lint and fmt are clean.

**Headset checklist for M13:**
1. Aim at a small button and pinch slowly, then quickly. The ray barely moves as your fingers
   close and open (about 5 mm at 1 m), and it never jumps back.
2. Click a link: it lands where the ray was, with no snap.
3. Scroll a page and keep moving up past the panel's top edge. It keeps scrolling that page.
4. Flick to coast, then drop your hand or look away. It keeps coasting to a stop.
5. Pinch during a coast. It stops at once.
6. Drag the bead and a widget: unchanged.
7. Send back `RAY_FLING` and `RAY_EVENT` lines from `hand-ray.log`.

## M12: momentum after a scroll (Nov 10, 6:21 PM)

Taylor: scrolling stopped dead on release and felt jarring. M11's gesture rules are unchanged.

**What it does** (`src/fling.rs`, wired in `src/controller.rs`):
- **Fling:** a scroll released while the hand is still moving carries on in the same
  natural-direction wheel notches, slowing with exponential friction:
  - `v(t) = v0 · e^(−t/τ)`, τ = **325 ms**, as in libinput's kinetic scroll and Android's
    `OverScroller`;
  - each frame's distance is the exact integral, so total travel is `v0 · τ` at any frame
    rate (tested at 90 vs 30 Hz).
- **Release velocity:** a least-squares slope over **80 ms** of the scroll's travel on the
  panel, ending **where the thumb–index gap began to open**, not at the release itself.
  - Opening a pinch moves the hand. Ending the window at the opening (the aim-freeze idea,
    mirrored) keeps that out of the fling.
- **Limits:**
  - no fling under **0.30 m/s** (small and slow releases);
  - capped at **2.5 m/s**;
  - ends below **0.03 m/s** or after **2.5 s**.
- **Catch:** a fling stops at once on a new pinch, the gate disarming, the hand being lost,
  or the ray leaving the target. The frame then carries on as an idle one, so a catching
  pinch can lock straight away.
- **While flinging,** the pointer stays at the release ray (the cursor doesn't move) and no
  button is pressed.
- **Logs:** `RAY_FLING` lines:
  - `start`: `velocity_mps`, `speed_mps`, `opening_ms`;
  - `skipped`: `speed_mps`, for a scroll released too slowly;
  - `stop`: `end` (Decayed / MaxTime / Caught / Disarmed / Untracked / LeftTarget),
    `duration_ms`, `travelled_m`.

**Measured on his recorded pinches** (`tests/fling.rs`; Nov 9 and 10, both hands, all still
holds):

| Release velocity on a panel 1 m away (m/s) | p50 | p90 | max | Over the 0.30 m/s threshold |
|---|---|---|---|---|
| Naive: the last 80 ms up to the release | 0.09 | 0.15 | 0.37 | 1 of 8 |
| **Ending where the pinch began to open** (66–78 ms earlier) | **0.01** | **0.06** | **0.06** | **0 of 8** |

- **Whole pipeline on the 11 real pinches:** 11 locks gave 0 scrolls, 1 drag, 10 clicks or
  right-clicks, and **0 flings**.
- **Threshold choice:** 0.30 m/s is 5× the largest release flick once the opening is
  excluded. A deliberate fling in the sim releases at 1.2–1.4 m/s.
- **Release data:** 8 of the 11 pinches have enough data before their release; the others
  end the take still pinched.

**Proof:**
- **Unit tests** (27 ray + 1 mode), 5 of them new:
  - decay and travel are frame-rate independent;
  - the opening flick is excluded;
  - a fast release flings and decays;
  - a scroll stopped before its release doesn't fling;
  - a new pinch, the gate or leaving the target catches it at once.
- **Sim** (`drive-hand-scroll.sh` 16/16, `20261110-182837-1360279`, live unchanged; built in
  a separate `target/m12-verify`):
  - a scroll released mid-stroke flung at 1.40 m/s, decayed after 1252 ms over 0.45 m, and
    kept sending notches after the release (22). **All 30 notches sent arrived exactly
    once**;
  - a new pinch caught a fling (1.19 m/s) after 216 ms;
  - no fling after a scroll that stopped first, a click, a drag or a right-click;
  - M11's click, scroll, drag, right-click and object checks still pass.
- **`drive-hand-ray.sh`:** 21/21.
  - Its first run failed one check: a fist target never logged a grab start, with load
    about 14. The lock and the fist release itself worked, and M12 doesn't touch that path.
  - The rerun passed 21/21.
- **Workspace:** 276 tests pass.

**Headset checklist for M12:**
1. Flick a page up and let go while still moving. It keeps scrolling and slows to a stop in
   about 1 s.
2. Pinch again during the coast. It stops at once.
3. Scroll, stop your hand, then let go. No coast.
4. A quick click, a drag and a right-click behave as in M11, with no coast after them.
5. Send back the `RAY_FLING` lines from `hand-ray.log`. The speed, duration and travel let τ
   and the 0.30 m/s threshold be tuned.

## M11: hand scrolling through ray locks (Nov 10, 2:44 PM)

Taylor: the M10c ray feels great. M11 is scrolling, per M9-SCOPE item 3.

**What a locked pinch means for a panel** (`src/intent.rs` `PinchIntent`):

| Gesture | Result |
|---|---|
| Quick still pinch | Left **click**, sent at the release (button held 80 ms / at least 4 frames) |
| Pinch and move straight away | **Scroll**: wheel notches, no button |
| Still for 300 ms, then move | **Click-drag** (left held until release) |
| Still for 700 ms or more, released without moving | **Right-click** |

- **Movement is measured on the hand base** (the index metacarpal joint), not the pinch
  point. The fingers keep closing after the latch and shift the pinch point 6–48 mm (M9);
  the base stays far steadier.
- **A move needs both 25 mm and 0.20 m/s,** and nothing is decided in the first 100 ms. So
  slow drift during a long hold is neither a scroll nor a drag.
- **Scroll amount:**
  - It comes from the ray's travel across the panel, at 2 cm per wheel notch.
  - It is measured from where the pinch latched, so the content catches up with movement
    made before the scroll was decided.
  - It uses the **natural direction**: the content follows the hand, so hand up gives
    positive y (scroll down) and hand right gives negative x.
  - No momentum yet (optional; later).
- **Objects are untouched.** Grabbables and the bead still follow `grab` = the pinch. Only
  panels read `select` / `context` / `scroll`, which are exactly the keys the *installed*
  cylinder panels already use (`scroll` → `pointer_scroll_discrete`), so **no session
  restart is needed**.
- **Behaviour change on panels:** a pinch no longer presses the left button at once. A
  click arrives at the release, and a drag after the 300 ms hold.

**Measured on his 11 real still pinches** (2–6 s holds, Nov 9 and 10, both hands;
`tests/pinch_intent.rs`; none was meant to scroll or drag):

| Hand-base drift after the latch | Measured |
|---|---|
| Within 300 ms | 2.7–33 mm (p50 ≈ 8 mm) |
| Whole hold | ≤ 55 mm |
| Peak speed | 0.03–0.35 m/s |

| Dead zone / speed gate | False scrolls | False drags | 10 cm / 400 ms stroke starts scrolling after |
|---|---|---|---|
| 10 mm / 0.05 m/s | 1/11 | 4/11 | 111 ms |
| 20 mm / 0.12 m/s | 1/11 | 2/11 | 139 ms |
| 20 mm / 0.20 m/s | 0/11 | 2/11 | 139 ms |
| **25 mm / 0.20 m/s (chosen)** | **0/11** | **1/11** | **153 ms** |
| 30 mm / 0.20 m/s | 0/11 | 1/11 | 167 ms |

- **Remaining false drag (1/11):** slow drift late in a 5.4 s hold, reaching 0.25 m/s.
- **Latency is for a synthetic stroke (I):** his takes contain no deliberate scroll.
- **Limit (I):** a stroke slower than about 0.2 m/s peak never scrolls (for a smooth stroke,
  under about 11 cm/s on average).
- **Sim:** the scroll was decided 270 ms after the latch and the drag 934 ms after it. The
  sim adds command round-trips, and its lavapipe server renders few frames per second.

**Proof:**
- **Sim** (`drive-hand-scroll.sh`, 10/10, `20261110-145610-831125`, live unchanged). The
  stand-in panel (`examples/ray_panel`) consumes the ray exactly as `curved_pointer` does:
  - a quick pinch gives one left click;
  - pinch and move gives **14 axis notches, all positive y (natural), each sent notch
    received exactly once**, and no button;
  - hold then move gives a left drag with no axis;
  - a long still pinch gives a right click;
  - a far Grabbable and a 12 m catch-all (the bead's stand-in) still drag.
- `drive-hand-ray.sh` still passes 21/21; 270 workspace tests pass.
- **A fix found by the drive:** a molecules action only counts a press once it holds the
  input method's capture. The release-time click had none, so the tapped target now keeps
  the capture for its pulse.

**Not proven, so check it in the headset:**
- whether host GNOME applies the wheel axis in the natural direction (sign assumed from
  Wayland: positive = scroll down);
- the notch size;
- that the cursor follows the ray during a scroll (it does: `on_motion`).

**Later gate refinement (logged, not built):** the ray shows while he types or uses the
mouse. Hands at keyboard height with the palm down should disarm.

**Headset checklist for M11:**
1. Quick pinch on a link or button: one click.
2. Pinch and immediately pull up on a page: it scrolls with your hand, and nothing gets
   selected.
3. Pinch, hold still for 1/3 s, then move: text is selected (a drag).
4. Pinch and hold still for about 1 s, then let go: a context menu opens.
5. Drag the bead and a widget: unchanged.
6. Send back the `RAY_EVENT` lines (`gesture` / `tap`) and the `RAY_SCROLL` lines.

**Relaunch:** the M10b command below (binary sha256 `9c153637…`). No session restart.

## M10c: second headset round (Nov 10, 2:23 PM)

Taylor: the intent gate is good, so keep it. Pinch drift is still noticeable and must be
fully removed. The ray only shows when it hits a panel. The bead shows no ray.

**1. Pinch drift: the aim is frozen at the pinch onset.**
- **New detector** (`src/onset.rs` `PinchOnset`): it sees the thumb–index gap closing before
  the pinch latches and traces it back to where the closure *began*: the latest frame within
  1 mm of the widest gap on the walk back, at most 500 ms.
  - On his 11 real pinches the closure begins 122–766 ms before the latch, from gaps of
    52–98 mm (M).
  - The detector found that start exactly on 9 of 11. One was capped at 500 ms (it began at
    583). One had an earlier partial closure, so it froze at 778.
- **From that moment the published ray *is* the pre-onset ray,** origin and direction, with
  zero blending.
  - That holds through the press and until the pinch settles (gap still for 60 ms, at most
    300 ms after the latch).
  - After that the drag follows the hand *from* the frozen aim.
  - The 200 ms look-back remains only as a fallback; locks log `aim_from: onset|lookback`.
- **Aim joint:** the shoulder ray still aims through the base of the index. On the same data
  the wrist measured the same (below), so I kept the base.
- **Measured** (`tests/ray_freeze.rs`): 11 real pinches, both hands, Nov 9 and Nov 10. Error
  is against the raw ray where the closure began, in degrees, p50 / p90 / max:

| Shoulder mode | At the press | +100 ms | +300 ms |
|---|---|---|---|
| M10 (pinch point) | 3.5 / 16.7 / 16.9 | 5.0 / 17.0 / 17.9 | 4.6 / 17.9 / 18.4 |
| M10b (hand base, 200 ms look-back) | 0.6 / 10.5 / 17.2 | 1.0 / 11.6 / 17.4 | 1.5 / 11.4 / 17.3 |
| **M10c (hand base, onset freeze)** | **0.2 / 1.5 / 1.9** | **0.2 / 1.5 / 2.0** | **0.2 / 1.2 / 2.4** |
| M10c without one-euro | 0.0 / 0.0 / 2.0 | 0.0 / 0.2 / 2.0 | 0.2 / 0.8 / 2.1 |
| M10c via the wrist | 0.2 / 1.7 / 1.8 | 0.2 / 1.8 / 1.9 | 0.1 / 1.4 / 2.3 |
| Palm M10c | 0.5 / 2.1 / 9.3 | 0.5 / 3.9 / 9.3 | 1.4 / 4.5 / 8.3 |

  - The residual with one-euro on (0.2° p50) is the filter's lag between the drawn ray and
    the raw one.
  - The frozen aim is the ray he *saw* when the closure began, and the press reproduces it
    exactly: 0° against what was drawn.
- **Live** (M10b build, 13 locks since the 14:19 relaunch): `aim_correction_deg` was p50
  0.97°, p90 4.3°, max 37.8°. The max was over the 25° cap, so it went uncorrected. The
  next session logs `aim_from` and the same field for M10c.

**2. The ray only showed on panels; the bead had none. One cause, measured live.**
- In 122 of 130 armed samples the top hit was the bead's **6 m catch-all sphere**. A ray that
  starts inside a field hits it at distance ~0, so the hit point was the ray's own origin
  and the ray was drawn zero length unless a panel was hit.
- **The fix:**
  - Hit points and markers come only from compact targets.
  - An armed ray is **always drawn**: to the compact hit, or 4 m with a faint end dot.
  - Catch-all targets such as the bead **are sent the hover, unpressed**. The bead's own
    highlight (its pointer support is already installed live) shows when the ray is on it,
    and a pinch on it locks it as before.
  - Panels (compact) still hear nothing until a pinch, so quiet hover holds for the cursor.
- **Sim proof:** drive check H. A 12 m box stands in for the bead's sphere: the ray stays
  full length, and the box is hovered.

**Proof:**
- `drive-hand-ray.sh` **21/21** (`20261110-143115-717082`, live unchanged). New checks:
  - H: the open ray is drawn;
  - H: the catch-all is hovered;
  - I: every lock's aim came from the onset.
- 19 ray tests (onset trace-back, near-miss cancel, frozen lock and settle, open ray,
  catch-all), and 266 workspace tests.
- **Not provable in the sim:** the sim hand pinches in one frame, so its onset is trivial.
  The detector's real-data behaviour is the measurement above.

**Relaunch:** no session restart is needed (the bead's pointer support is already live).
Use the M10b command below.

## M10b: fixes from Taylor's first headset try (Nov 10)

Taylor reported:
- Everything looks good, and the bead pointer drag works.
- Shoulder mode is clearly better than palm.

Three things needed fixing.

**1. A fist didn't release a drag.**
- **Cause (M, from his labelled pose recordings `crates/cylinder-shell/tests/fixtures/hand_poses`):**
  - A fist closed from a held pinch keeps the thumb on the index, so the pinch stays latched.
  - The index tip stays out: 68–82 mm from the palm in his "loose fist".
  - The M8 grab rule needs all four fingertips within 50 mm, so it never fired.
  - In his live log, 0 of 51 locks ended as `Suppressed`.
- **Fix** (`hand-gestures`, `motion.grab.held_curl_m` = 0.068):
  - While a pinch is held, middle, ring and little all within 68 mm of the palm counts as a
    fist.
  - His fists put those fingers at 34–65 mm; his pinches keep them at 115–128 mm.
  - 0 false suppressions on his 11 real pinches.
  - Hashes are unchanged (the value is stored only away from its default).
    `MOTION_ALGORITHM_VERSION` is now v2.
- **Proof:** 1 unit test, and drive check E (a fist during a far drag ends it as
  `Suppressed`).

**2. Pinching moved the ray.**
- **The change** (shoulder tuned first):
  - The shoulder ray now aims **through the base of the index finger** (its metacarpal joint)
    instead of the pinch point. The ray is still drawn from the pinch point.
  - The lock takes target *and* aim from the ray **200 ms before the press**. His fingers
    start closing 0–232 ms before the latch.
  - It keeps that as a rotation correction for the whole drag, so the drag never jumps. The
    correction is capped at 25°; more than that counts as a deliberate move.
  - The hover ray gets a light **one-euro filter**.
  - Every lock logs `aim_correction_deg`.
- **Measured** on his 11 real pinches (`real_data.rs` `ray_aim_shift_at_real_pinch_onsets`).
  The takes have no head pose, so the shoulder is fixed. Error is against the ray 300 ms
  before the latch, p50 / max:

| | At the press | +100 ms | +200 ms |
|---|---|---|---|
| Shoulder, before (pinch point, no correction) | 3.1° / 15.0° | 4.6° / 16.6° | 4.4° / 18.2° |
| Shoulder, after (hand base, 200 ms, correction, one-euro) | **1.3° / 9.1°** | **1.7° / 9.2°** | **1.8° / 9.0°** |
| Palm, before | 3.5° / 31.5° | 6.6° / 24.7° | 5.8° / 17.9° |
| Palm, after | 2.6° / 32.5° | 3.5° / 28.1° | 3.6° / 20.7° |

  - Palm gains little: its big swings exceed the 25° cap.
  - From the live log (3 Hz, too coarse to tune on), the shoulder ray moved by p50 2.3°
    between the last sample before a lock and the first after.

**3. The ray moved the desktop cursor whenever his hand pointed somewhere.**
- **Measured, live today:** in 16 min, the unpinched ray sat on a target in **38 %** of
  samples, and every app under it got pointer input. That includes the desktop cursor via
  the panels.
- **Gate options measured on his recordings** (`tests/intent_gate.rs`): 2.75 min of non-aim
  takes (rest, near-miss, ordinary movement, palm up, open hand) and 11 real pinches.
  - The takes have no head pose, so only head-independent rules could be tested.
  - "Armed in time" means armed at the pinch latch.

  | Option | False arms on non-aim motion | Real pinches armed in time |
  |---|---|---|
  | A: pre-pinch hold (palm forward, gap 15–85 mm, steady, 200 ms) | 5.1/min | 4/11 |
  | B: posture only (palm forward, steady, 250 ms) | 5.8/min | 3/11 |
  | C: strict pre-pinch (250 ms) | 4.7/min | 2/11 |
  | D2: loose palm and steadiness (150 ms) | 11.3/min | 11/11 |
  | **E: dwell, not a fist (150 ms) + head zone (chosen)** | 8.4/min* | **11/11** (p50 757 ms ahead) |

  \* E's measured part is without the head zone. With quiet hover, a false arm only *shows*
  the ray; it sends nothing.
  - Pose rules can't separate intent on these recordings (everything was done over the
    lab's stage), and they miss most real pinches. So they're not used.
- **What was built:**
  - **Quiet hover:** while hovering, the ray sends **nothing**. Apps and the desktop cursor
    get it only while a pinch holds a lock.
    - A lock first sends the ray unpressed for 60 ms, so the target sees a press edge.
    - Measured: on non-aim takes the pinch clutch never fired (0 locks in 2.75 min), so the
      exposure that was 38 % live is now 0 while hovering.
  - **Intent gate** (`src/gate.rs`): the ray is drawn, and a pinch may lock, only while
    armed. Armed means the pinch point is:
    - at least 20 cm in front of the head;
    - at least 25 cm from it (scratching your head disarms);
    - no more than 10 cm above it and no more than 80 cm below it;
    - not a fist;
    - for 150 ms.
  - A pinch while disarmed is ignored (`NotArmed`) until it's released. A lock in progress
    isn't dropped by the gate.
  - **The zone distances are guesses (G).** No recording has a head pose. Every `RAY_GATE`
    line logs `forward_m`, `height_m` and `dist_head_m` at each arm and disarm, and so does
    every lock, so the next session can fit them.
  - `HAND_RAY_GATE=0` turns the gate off.
- **Proof:** drive checks
  - F: in the whole run, the ray reached an app only for a lock or its release frame.
  - G: a hand beside the head (15 cm) disarmed (`near_head`), the ray hid, its pinch was
    ignored, and the gate re-armed back in front.

**Relaunching after M10b (Roadie).**
- It stops only the recorded live hand-ray PID, after checking that its `comm` is
  `hand-ray`.
- It sets shoulder mode and relaunches the rebuilt binary. No session restart is needed.

```
W=/home/taylor/.herdr/worktrees/stardust-desktop/hp-stardust-gestures-t-0001-gesture-foundation-and-calibration-lab
RUN="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"; B="$W/target/gesture-verify/release/hand-ray"
old=$(cat "$RUN/hand-ray.pid"); [ "$(cat /proc/$old/comm 2>/dev/null)" = hand-ray ] && kill "$old"
"$B" mode shoulder
pid=$(bash -c 'STARDUST_INSTANCE=stardust-0 setsid nohup "$1" >> "$2/hand-ray.log" 2>&1 < /dev/null & echo $!' _ "$B" "$RUN")
sleep 0.5; [ "$(cat /proc/$pid/comm 2>/dev/null)" = hand-ray ] && echo "$pid" > "$RUN/hand-ray.pid"
```

**Headset checklist for M10b:**
1. Scratch your head, rest your hand on your lap, and gesture while talking. No ray appears,
   and the cursor never moves.
2. Raise your hand in front to aim. The ray appears after about 0.15 s, and the cursor still
   doesn't move until you pinch.
3. Pinch on a window. After about 60 ms the cursor jumps to the ray and clicks; drag, release.
4. Pinch on a small target. The lock lands where you were aiming before the pinch.
5. Drag, then close the pinch into a fist. It lets go.
6. Send back `RAY_GATE` and `RAY_EVENT` from `hand-ray.log`. Their `forward_m`, `height_m`
   and `dist_head_m` values let the aim zone be fitted.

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

- **Panels (updated in M10b).** Hover no longer sends anything, so the cursor only moves
  during a pinch lock. The earlier risk below now applies only while locked.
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
