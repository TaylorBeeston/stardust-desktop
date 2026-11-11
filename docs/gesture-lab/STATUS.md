# Gesture foundation + calibration lab — status (2026-11-09)

Thread: herdr project `stardust-gestures`, task t-0001 (Claude Code, claude-opus-5-5).
Worktree: `/home/taylor/.herdr/worktrees/stardust-desktop/hp-stardust-gestures-t-0001-gesture-foundation-and-calibration-lab`
Branch: `hp/stardust-gestures/t-0001-gesture-foundation-and-calibration-lab`. Base `dc74b13`. Local commits only; nothing pushed.

## Milestone 13 (2026-11-11 morning): steady aim, no snap, panel-owned coasts

Brief: Taylor's 10:35 AM headset note. Detail: `HAND-RAY.md`, "M13". Local commits only; no
server change, nothing restarted. The shipped binary is
`target/gesture-verify/release/hand-ray`, which `startup.sh` autostarts.

- **Aim (M):** the ray is anchored at the knuckle centroid, and the M10c freeze is off.
  - The finger-induced hit shift at 1 m is 5.1 / 6.4 / 6.5 mm closing and 2.2 / 3.8 / 3.9 mm
    opening. The pinch point was 109 / 127 / 169 mm.
  - The published snap while pinched went from 114 / 546 / 601 mm to 0 / 0 / 18 mm.
- **Coasts (M):** in today's live log, 11 of 15 coasts died at once (`LeftTarget` /
  `Disarmed`).
  - Scrolls and coasts on a surface (a hit under 15 mm deep) now pin the pointer and beam to
    that panel.
  - A coast ends only on a new pinch, decay, or the panel going away. Objects are unchanged.
  - Replaying today's coasts under the new rules: 11 would run to decay (travel 1.70 m to
    about 6.35 m).
- **Proof:**
  - `drive-hand-scroll.sh` 19/19: scrolling off the top edge, with the live ray 0.96 m above
    the panel centre, kept scrolling, 69 of 69 notches; a coast survived the hand dropping;
  - `drive-hand-ray.sh` 21/21;
  - 30 ray tests; 280 workspace tests;
  - the M11, M12 and gate measurements are unchanged.

## Milestone 12 (2026-11-10 evening): momentum (fling) after a scroll

Brief: Taylor's 6:21 PM note. Detail: `HAND-RAY.md`, "M12". Commits `803a2ab` to `11623af`,
local only. No server change, nothing restarted. The shipped binary is
`target/gesture-verify/release/hand-ray`, which `startup.sh` autostarts.

- **What was built:** a scroll released while moving coasts with exponential friction
  (τ 325 ms, exact integral).
  - Release velocity is the least-squares slope over 80 ms ending where the pinch began to
    open.
  - No fling under 0.30 m/s; capped at 2.5 m/s.
  - Caught by a new pinch, the gate, losing the hand or leaving the target.
  - `RAY_FLING` start / skipped / stop lines.
  - M11's gesture rules are unchanged.
- **Measured** on his recorded pinches: the naive release flick reaches 0.37 m/s (1 of 8
  would fling); ending at the opening, the max is 0.06 m/s (0 of 8). The full pipeline over
  11 real pinches gives 0 flings.
- **Proof:**
  - `drive-hand-scroll.sh` 16/16: fling, momentum notches each delivered once, the catch,
    and no false flings;
  - `drive-hand-ray.sh` 21/21 (one earlier run missed a grab start under load, unrelated);
  - 27 ray tests; 276 workspace tests.

## Milestone 11 (2026-11-10, after 2:44 PM): hand scrolling through ray locks

Brief: Taylor's 2:44 PM note (M9-SCOPE item 3). Detail: `HAND-RAY.md`, "M11". Commits
`5fde771` to `770e201`, local only; nothing installed, no restart.

- **What was built:** `PinchIntent` on the hand base.
  - A quick still pinch is a click (at the release).
  - Pinch and move is a scroll (wheel notches, natural direction, from the ray's travel).
  - Still for 300 ms then move is a click-drag.
  - Still for 700 ms or more is a right-click.
  - Objects keep `grab`; panels get the keys the installed cylinder panels already read.
- **Measured** on 11 real still pinches, at 25 mm / 0.20 m/s:
  - 0/11 false scrolls and 1/11 false drags;
  - a 10 cm / 400 ms stroke (synthetic) scrolls after 153 ms.
- **Proof:** `drive-hand-scroll.sh` 10/10 (click, scroll axis with every notch delivered,
  drag, right click, objects and the bead stand-in unaffected); `drive-hand-ray.sh` 21/21;
  270 workspace tests.
- **Fix found in the sim:** the click pulse now keeps the capture (molecules only counts a
  captured press).
- **Logged for later:** disarm the gate while typing or mousing (hands low, palm down).

## Milestone 10c (2026-11-10, after 2:23 PM): pinch drift, open-space ray, bead target

Taylor's second round: keep the intent gate; remove pinch drift entirely; the ray only showed
on panels; the bead had no ray. Detail: `HAND-RAY.md`, "M10c". Local commits `dcf0cd9` to
`74f669f`. Nothing installed, no restart, and the live hand-ray wasn't touched.

- **Drift (M):** `PinchOnset` traces each closure back to where it began (122–766 ms before
  the latch on his pinches). From then the published ray is the pre-onset ray, unblended,
  until the pinch settles.
  - On 11 real pinches the shoulder aim error at the press is p50 0.2°, p90 1.5°, max 1.9°.
    It was 3.5 / 16.7 / 16.9 in M10 and 0.6 / 10.5 / 17.2 in M10b.
  - Without the one-euro filter it is 0.0 / 0.0 / 2.0.
  - Live M10b `aim_correction_deg`: p50 0.97°, max 37.8°, over 13 locks.
- **Open ray and bead (M, root cause live):** in 122 of 130 armed samples the bead's 6 m
  catch-all sphere was the top hit, so the hit point sat at the ray origin and the ray drew
  zero length.
  - Hit points now come from compact targets only.
  - The armed ray is always drawn (4 m with an end dot).
  - Catch-alls (the bead) get an unpressed hover so they can highlight; panels stay quiet.
- **Proof:** `drive-hand-ray.sh` 21/21 (live unchanged); 19 ray tests; 266 workspace tests.
- **Regression at `9c6b60b`** (M10b): playground 9, take-management 9 and guided-flow 17
  passed. Hand-path was 12/13 first (a pinch check, under load about 14), then 13/13 on
  rerun: a flake.

## Milestone 10b (2026-11-10 late afternoon): hand-ray fixes from the first headset try

Brief: Roadie's `m10b-ray-fixes.md`, plus Taylor's two follow-up notes.
- Shoulder stays the default and was tuned first.
- The bead pointer drag works.
- The ray must act only when he means it.

Detail and tables are in `HAND-RAY.md`, "M10b".
- Local commits only. Nothing went in `~/.local`, nothing was restarted, and the live
  hand-ray wasn't touched (Roadie relaunches it).

**The three fixes:**
- **Fist (M):**
  - **Cause:** a fist closed from a held pinch keeps the pinch latched, with the index 68–82 mm
    out, so the all-four 50 mm grab never fired. 0 of 51 live locks ended `Suppressed`.
  - **Fix:** `motion.grab.held_curl_m` (68 mm): while held, middle, ring and little curled
    counts as a fist. 0 false suppressions on 11 real pinches, and hashes are unchanged.
- **Aim shift (M):** the shoulder ray goes through the base of the index, with a 200 ms
  look-back and a correction kept through the drag, plus a one-euro filter. On 11 real
  pinches the aim error at the press went from p50 3.1° (max 15.0°) to 1.3° (max 9.1°), and at
  +100 ms from 4.6° to 1.7°.
- **Unintended cursor movement (M):**
  - Live, the unpinched ray sat on a target 38 % of the time, and the apps under it got
    input. Now hover is quiet: apps get the ray only during a pinch lock.
  - An intent gate arms the ray in a head-relative aim zone for 150 ms, disarming near the
    head, behind, dropped or in a fist.
  - Pose-gate options were measured and rejected: they miss 7–9 of 11 real pinches. The zone
    distances are guesses until the logs give head-relative data.

**Proof (M):**
- 16 ray tests and 17 motion tests.
- `drive-hand-ray.sh` 18/18, with new checks:
  - E: a fist releases;
  - F: hover is quiet;
  - G: a hand at the head is disarmed and ignored.
- Both measurement tests are env-gated on copies of the Nov 9 and Nov 10 recordings.

## Milestone 10 (2026-11-10 afternoon): distance pinch, the `hand-ray` app

Brief: Roadie's `m10-ray.md` (M9-SCOPE slice 1a, with Taylor's answers). Full write-up:
`HAND-RAY.md`.
- Local commits only. Nothing went in `~/.local`, nothing was restarted or pushed, and the
  live `stardust-0` was not touched.

**What was built:**
- **The app:** `crates/hand-ray`, a pure library (ray, lock, near-reach; 13 tests) plus a
  client.
  - The client runs one beam input method per hand. The M8 clutch commits, and the target
    locks from the ray 60 ms before the press.
  - Near reach (15 cm, `HAND_RAY_NEAR_M`) wins. Tracking loss counts as a release, and a fist
    ends the lock.
  - It draws the ray and a hit marker.
  - Shoulder and palm rays switch live (`hand-ray mode …`), and each lock logs its mode.
- **Test target:** `examples/ray_target`, a logging `Grabbable` like the battery, Protostar
  and the desk toys use.
- **Harness:** `client` / `client-exec` / `client-stop`, and sim-hand `pinch on|off` and
  `glide` (additive).
- **Bead:** `cylinder-shell` accepts a Pointer (1 test). It's live only after a session
  restart.

**Proof (Measured):**
- **Drive:** `drive-hand-ray.sh` passed 11 of 11 at HEAD `83218a4`
  (`.verify-evidence/gesture-lab/20261110-134400-538682`; live unchanged; 0 `lagged`).
  - The hand-ray binary has sha256 `b979d40e…`.
  - It also passed 11 of 11 at `60b054a` (`20261110-133706-496261`).
  - A far pinch grabs, drags at least 15 cm and releases.
  - Near reach hides the ray and ignores the pinch.
  - Loss ends as `TrackingLost`, and nothing re-grabs until a fresh pinch.
  - A palm-mode switch and grab work.
- **Workspace:** 255 tests pass, 1 ignored. clippy, fmt and rustdoc are clean for the gesture
  crates.
- **Regression:** 4 of 15 existing drives were rerun, because only the harness and the sim
  hand changed (additively):
  - playground 9/9;
  - hand-path 13/13;
  - take-management 9/9;
  - guided-flow 17/17;
  - live unchanged each time.

**Main risks (detail in HAND-RAY.md):**
- **Panels (M: code):** a hovering ray probably moves the host-mirror cursor, and a pinch
  clicks in that window.
- **Wrist menu (I):** its field is about 15 cm from the left pinch point, so it may hide the
  left ray.
- **Captures (I):** another app's capture starves the ray, which looks like tracking loss.
- **Hand-watching apps (M):** the lab's own field counts as near reach.

**Crate cache:** `~/.cargo/registry` was emptied at about 13:27. No command of mine touched it
directly; the cause is unknown (cargo's own cache cleanup isn't ruled out). With Taylor's OK
it was refetched with `cargo fetch --locked`, and the lockfile is unchanged.

## Milestone 9 (2026-11-10): daily-driver scope (no code)

Brief: Roadie's `m9-scope.md`. The deliverable is `docs/gesture-lab/M9-SCOPE.md`, which covers:
- distance pinch;
- one-step startup and recovery;
- hand scrolling.

Nothing was built, installed or restarted.

**Key findings:**
- **Reach (M):** the server's hand method only reaches handlers within about 0.5 m of a fingertip (`oxr_hand.rs` points query).
- **Widget positions (M):** they are never saved; asteroids writes `initial_state.ron` once.
- **Recenter (M):** Super+Ctrl+R never sends the cylinder `Reanchor`.
- **Scroll rule (M):** on the 7 real pinches, the brief's 300 ms / 10 mm rule false-scrolls 6.
  - Re-zeroing the dead zone 150 ms after the press removes them.
  - Drift during long holds still drags 3–6 of 7.

## Milestone 8 (2026-11-09 night): time-dependent gesture primitives, headset-free

Brief: Roadie's `gesture-m8.md`, re-aimed by its 9:06 PM update after Lens's research.
- **Defaults:** pinch-anchored primitives (flick, drag, roll dial) with clutch semantics.
- **Experiments only:** the swipe and the palm-up + circling-index dial.
- **No vocabulary was chosen.**

Taylor was out of VR. The live `stardust-0` session was not touched: every drive used a private server.

### What changed (Measured unless marked)
1. **Two M7 proposals adopted as defaults, each in its own commit** (revert either to reopen it):
   - `b197157`: a nudge holds until Re-fit, behind one constant, `NUDGE_HOLDS_UNTIL_REFIT` (`false` = new takes always win).
   - `1b48cc5`: check takes stay visible, with no verdict and no discard. The alternative isn't built.
2. **Data shape first** (`6105632`, `docs/gesture-lab/MOTION.md`):
   - a `Trajectory` ring per hand (128 points, 1 s, continuous by construction);
   - `MotionEvent::Discrete` and `MotionEvent::Continuous` (Began, Updated, Ended(Released or TrackingLost), Cancelled(why)), carrying a translation or a signed, unwrapped angle;
   - `TwoHandRelation`, `ClutchState`, `MotionSettings`, and typed `Experiments`.
3. **`motion.*` thresholds in the hot-reloaded profile** (`7f474cf`): 15 parameters with units, ranges and dial scaling.
   - A value is stored, and hashed, only away from its default. So every existing profile keeps its `definition_hash`.
   - Golden tests pin the starter (`741a8fb2a9be0b78`) and a tuned profile (`665c69f451037c8e`).
   - Taylor's 2 stored revisions and 23 takes still rebuild to their hashes and replay to exactly their live logs (env-gated real-data test).
   - The add-on's reader needed no change.
4. **The primitives** (`deb6b15`, `hand_gestures::motion::MotionEngine`): it runs beside the pose `Engine` on the same inputs plus its latches. `ENGINE_VERSION` and the engine are untouched.
   - **Defaults:**
     - **pinch drag:** translation after 1 cm;
     - **pinch flick:** palm velocity over 80 ms at an *observed* release, in-plane only;
     - **pinch roll:** twist about the fingertip axis, unwrapped and signed, after 15°.
   - **Clutch:**
     - tracking loss ends a gesture as a release (`TrackingLost`, never a flick);
     - a grab (fist) or a poke (the app calls `set_poking`) cancels with `Suppressed`, until the pinch is released;
     - a hand that appears already pinched must release first;
     - a recenter, source change or profile swap cancels.
   - **Experiments, off by default:**
     - **swipe:** no clutch, palm-leading or pinch;
     - **two-hand anchored circle:** begins after 90° within 1.5 s.
5. **Measurement on real takes** (`cf973f8`, env-gated, copy only): see below.

**Where the clutch semantics live (my interpretation of "in the engine").** They are in the motion engine (`MotionEngine`), not the pose `Engine`:
- The pose engine is unchanged. On loss it still cancels (`Cancelled(TrackingLost)`), and it knows nothing of poke or grab, so its `index_pinch` press and `palm_up_hold` events are *not* suppressed by a grab.
- Why: changing it would bump `ENGINE_VERSION` and break replay equality for all 23 recorded takes, and every stored validation.
- Nothing calls `set_poking` yet, so poke suppression is proven only through the API (synthetic test).
- Open decision: should the pose engine adopt "loss = release" and "poke or grab suppresses" in a versioned engine v2?

6. **Verify skill:** `verify-gesture-core/features/motion-primitives.md` (`989d222`).

### False fires on Taylor's real takes (Measured)

**Data:**
- a copy of the 2026-11-09 headset session: 23 takes, **2.66 min**, right hand only, about 34 Hz;
- 7 observed pinches (0.56 min of pinch takes);
- each take replayed with the profile it was recorded under.

None of these takes was meant to contain a flick, roll, swipe or circle, so every such event is a false fire. For a zero, the 95 % upper bound is 3 / 2.66 min = **1.13 per minute**.

| Primitive | False fires | Margin (Measured) |
|---|---|---|
| **Pinch flick** (default) | **0** (≤ 1.13/min) | Palm speed at the 7 releases: p50 0.12, p90 0.35, max 0.36 m/s, against a 0.70 m/s threshold (about 2×). |
| **Pinch roll** (default) | **3 of 7 pinches** (1.13/min) | Peak twist per pinch: p50 4°, p90 47°, max 68°, against a 15° start. In 3 of the 7, his wrist turned slowly by 16°, 47° and 68° over about 0.5–1.5 s while holding. |
| Pinch drag (default) | began on 7 of 7 pinches | The pinch point moved more than 1 cm in every pinch. That is expected (a pinch plus movement is a drag) and becomes false only if a binding treats a pinch-click as a drag. |
| Swipe, no clutch (experiment) | 1 (0.38/min) | |
| Swipe, palm-leading 0.5 (experiment) | 0 (≤ 1.13/min) | |
| Swipe, pinch clutch (experiment) | 0 (≤ 1.13/min) | |
| Two-hand anchored circle (experiment) | 0, which **says nothing**: the data has no second hand | |
| Single-hand circle around a virtual anchor (the take's mean palm, axis up) | 0 with the point gate; 4 (1.51/min) ungated | |

**Gates:**
- **Pinch:** latched 25.1 s.
- **Point** (index leads by 25 mm or more): latched 18.5 s of 159.5 s (12 %).
- **Grab** (fist): 0 s, so grab suppression is untested on real hands.

**Inferred:**
- The flick threshold has room on his hands.
- **The roll dial false-fires on ordinary pinches.** A start angle alone won't separate a deliberate turn from the slow wrist drift of a held pinch. It needs a different trigger (a turn rate, an explicit dial affordance, or a hold-still before turning). That is a question for Lens, not a threshold to fit to 7 pinches.
- Pointing is common in ordinary motion, so a point gate alone is weak.

### Verification
**Code:**
- **Workspace tests:** 241 pass, 0 fail, 1 ignored (242 listed). M8 adds 20 `#[test]` functions: 16 synthetic motion tests, 2 profile-hash tests and 2 env-gated real-data tests (`git grep` count: 220 → 240), plus one check folded into an existing lab test. M7's report said 219 passed; I can't attribute the other 2 of the difference.
- **Lint:** clippy, rustdoc `-D warnings` and rustfmt are clean for hand-gestures, gesture-lab and stardust-gestures.
- **`core-verify.sh`:** rc 0, with live invariance unchanged (`.verify-evidence/gesture-core/20261109-212309-2575160`).

**Drives** (Measured): real private renderer, simulated hand, one at a time, at host load 5–26.
- **Build:** HEAD `989d222`, verify binary sha256 `8bbfe7e7…`, rebuilt for these runs.
- **Result: 15 of 15 runs pass, 155 checks, 0 fail, 0 RETRY.** Every run's live snapshot is unchanged.

| Drive | Checks | Drive | Checks |
|---|---|---|---|
| every control | 12/12 | gravity | 10/10 |
| guided flow | 17/17 | robustness | 7/7 |
| playground | 9/9 | examples | 8/8 |
| calibration journey (incl. add-on hot reload) | 26/26 | hand path | 13/13 |
| ghost | 11/11 | open hand | 8/8 |
| palm-up | 8/8 | take management | 9/9 |
| time ranges | 9/9 | observe-only A/B, branch / control | 5/5, 3/3 |

The lab code changed only in `session.rs` (the pin constant), `validate.rs` (the union of value keys) and the profile it reads. These drives are regression proof that nothing broke. They don't prove the motion primitives, which no drive exercises yet.

### Limits (not claimed)
- **No real recall:** no real flick, roll, swipe or circle has been recorded, so recall is unmeasured.
- **Small dataset:** 2.66 min of calibration takes in front of the lab, not everyday use.
- **No renderer:** nothing in the lab draws or binds these primitives yet. The flatscreen visualization was optional and was not built.
- **Hash trade-off:** changing a motion *default* changes no hash. `MOTION_ALGORITHM_VERSION` travels on every motion event instead.
- **Direction frame:** "right" and "up" are +X and +Y of the sample space (`ViewBasis::default`). Taylor's samples use a stage-reference up (+Y), with the palm at z ≈ −0.37, so +X reads as right (Inferred, not checked in the headset).

- **No consumer runs `MotionEngine` yet** (not the lab, not the add-on). Hot reload of the motion thresholds is shown only by the `replace_profile` unit test. The journey's 26/26 proves the add-on still reads profiles, not that it uses motion values.
- **Forward compatibility:** an older installed add-on would reject a profile carrying a non-default `motion.*` key as an unknown parameter. The lab can't produce one:
  - Measured by grep: no UI or code path sets `motion.*`.
  - Measured by test: a changed motion value is "blocked", meaning no held-out recipe validates it.
  - Inferred from the code: Commit and Activate need a validated candidate.
- **verify-stardust-gestures coverage:** I ran its journey and observe-only A/B drives, not the server branch's unit tests. The server branch is untouched in M8.

### Open questions for Lens
1. **Roll dial trigger:** what separates a deliberate roll from the drift of a held pinch? (Literature on knob or twist widgets: turn rate, dwell, an affordance-first mode.)
2. **Flick:** what release speed and direction tolerance do shipped systems use? Should a flick need a short pinch (a grab-and-throw), or may it end a long drag?
3. **Drag vs click:** what dead zone or time gate do platforms use so a pinch-click doesn't drag?
4. **Grab and poke:** how do platforms define grab (fist, or grab strength)? Does poke beat pinch, or the other way round, when both happen?
5. **Two-hand anchoring:** is there any shipped two-hand dial or anchor worth keeping? If so, what two-hand data should Taylor record (both hands, in front of the lab)?
6. **Tracking loss as release:** do platforms commit the drop where the hand was last seen, or snap it back?

## Milestone 7 (2026-11-09 afternoon): a flow Taylor understands, a demo hand, a playground

Brief: `scratch/gesture-foundation-handoff/MILESTONE7-FLOW-AND-PLAYGROUND-BRIEF.md`.
- **Input:** Taylor's headset feedback, plus his session data in `~/gesture-lab-headset-20261109/`, analysed from a copy only; raw takes are never committed.
- **Rules:** same as before. Labels: Measured / Inferred / Guess.
- **Design and rationale:** [`DESIGN.md`](./DESIGN.md), "Milestone 7".

### What his session showed (Measured, from the copy)
- **Replay:** all 23 takes replay equal.
- **Review was a rubber stamp:** five of five Review visits lasted 1–3 s.
- **Commit/Activate confusion:** he pressed Activate without Commit for pinch, which re-activated the palm-up revision 1.
- **Open hand:**
  - One attempt stalled for 76 s.
  - In the second he skipped Fit, and Validate "passed" with open hand never fitted. In the old flow, Validate checked only what had a candidate (Inferred).
- **Jargon:** validation spoke it: "1 duplicate completions", "need ≥1 held-out negative".
- **Feature separation on his hands:**
  - **Pinch** separates well: 1.6–8.9 mm pinched vs 23.6–43.3 mm otherwise.
  - **Palm-up** separates: 0.92–0.98 vs 0.81–0.82.
  - **Open hand does not separate.** His open-hand peaks are 123.7–126.3 mm, his near-misses reach 121 mm and his palm-up takes 127.8 mm. Index–little span and finger fan don't separate either.
  - The starter's 80 mm enter means his ordinary hand already reads as "open". The feature needs redefining, or the gesture dropping (a decision for Taylor).
- **The new Save on his own data** (`tests/real_data.rs`, env-gated, on a temp copy):
  - pinch and palm-up refuse in plain words: "need fresh check takes: 2 more … and 1 more near-miss";
  - open hand refuses with "Your open hand and your other poses look the same to the lab…".
  - The old flow had passed or stalled silently in both cases.

### What changed (Measured unless marked)
1. **Five steps instead of seven: Pick → Teach → Try → Save → Play.**
   - **Review folded into Teach:** inline verdict chips, odd and missed fit takes flagged with "poke to discard", one-poke discard with no confirm.
   - **Labels:** confirmed by recording intent.
   - **Fit or check:** decided when a take starts.
   - The expert pipeline keeps its ids in the Inspector.
2. **Auto-fit** after 2 examples and 1 near-miss, then after every take, unless pinned. **Try** runs the draft live:
   - the needle on the band;
   - "caught N <gesture>" with a flash;
   - a dial per target (pinch enter; palm-up enter + hold; open-hand enter). A nudge pins the band until "Re-fit from takes".
3. **One Save:** validate on fresh check takes, then commit, then activate.
   - On failure: one headline in plain words and one fix (stricter, looser, or record fresh checks). Every fix returns to Teach, because a failed Save retires its checks.
   - The held-out split, validated hash, store revisions and Undo are unchanged underneath.
4. **Demo ghost:** a real recorded hand, derived from his takes: palm-relative joints only, yaw-normalised, 20 fps, 0.1 mm, 20–42 KB per clip.
   - It loops each gesture on the left half of the stage in Pick and Teach, with a caption.
   - Open hand is described in words on its tile ("all five fingers wide apart") and in the caption.
5. **Done / Close:** a `Done` header button opens "All done?":
   - each gesture's status (`tuned · rev N` / `default`);
   - where to go next (close the lab, open an app; the stardust-gestures demo counts them);
   - **Close the lab**, which exits the process.
6. **Playground (Play)**, driven by the active profile:
   - pinch-grab blocks into a ring;
   - palm-up holds a light for 2 s;
   - open hand (palm not up) sends a push wave;
   - physics, score, flashes and three challenges on the panel.
7. **Verification tooling:**
   - `drive-guided-flow.sh` (17 checks) and `drive-playground.sh` (9 checks);
   - `drive-every-control.sh` rewritten for the new ids, with Close last;
   - the M7 sequence in `drive-hero-shots.sh`;
   - sim `carry` and `palm-up-long`;
   - a 500 ms poke hold and one logged `RETRY`;
   - a drive's in-pipe failures now fail the drive (before, they were lost in a subshell; the Python checks were the real guard).

### Verification
**Drives on the build at `a44b53d` (the playground commit).**
- Each drive ran one at a time, through the simulated hand or the pointer, at host load 30–41 on 32 cores from unrelated jobs (Measured).
- **0 RETRY lines in all 13 drives.**
- **Builds:** after `a44b53d`, the only code changes are in `ui/play.rs` plus one type alias in `ui/views.rs` (`git diff --stat a44b53d..b4d54a0 -- crates/`; Measured). They come from `99c2e1f` (lint), `00e11de` (hold and push timing) and `b4d54a0` (palm-up label). So the 12 older drives below ran on `a44b53d` and were not rerun. The A/B, stress and hero renders ran on `99c2e1f`. Guided flow, every control and the playground were rerun on `b4d54a0` (below).

| Drive | Result |
|---|---|
| **every control** (sim hand only) | **12/12** checks (rerun clean on `b4d54a0`, below): all 48 buttons poked once each, all 6 dials turned, all three Save fixes used, Close lab last (the lab exited by itself). The drive's rc was 1 only because its teardown saw the **live** session change: see "Live session crash" below. |
| **guided flow** (new) | **17/17** |
| **playground** (new) | **9/9** |
| journey | 26/26 |
| ghost | 11/11 (shoots from Try, past the demo ghost) |
| palm-up | 8/8 |
| time ranges | 9/9 |
| gravity | 10/10 |
| robustness | 7/7 |
| examples | 8/8 |
| hand path | 13/13 |
| open hand | 8/8 |
| take management | 9/9 |

**Final runs on the HEAD build `b4d54a0`** (verify binary sha256 `801ebe0d…`; Measured; host load 34–49):

| Run | Result |
|---|---|
| observe-only A/B (on `99c2e1f`) | branch 5/5, control 3/3 |
| stress (on `99c2e1f`) | 10/10 cycles, private server died 0 times |
| hero renders, eye point and close-up (on `99c2e1f`) | both rc 0, 0 RETRY |
| **guided flow** | **17/17**, 0 RETRY (`…164924-1674916`) |
| **every control** | **12/12**, 0 RETRY, rc 0 (`…165143-1691274`) |
| **playground**, close-up camera | **9/9**, 0 RETRY, scene build p50 0.157 ms (`…165808-1745651`); also 9/9 twice on `00e11de` |

Every run's own before/after live snapshot compares unchanged.

The harness logs `instance=stardust-0` too. That is the private server's own name inside its private `XDG_RUNTIME_DIR` (`/tmp/glr.*/xdg`), which the harness checks is not under `/run/user`. It isn't the live `stardust-0`.

**Earlier failed attempts, kept for the record (Measured):**
- **Playground on `99c2e1f` (15:10): 7/9.** The light hold and "all done" failed. At about 7 fps the hold counted frame time clamped for physics, so 2 s of wall time never added up. Fixed in `00e11de` (hold on wall time; the push waits for palm-up) and `b4d54a0` (the palm-up row keeps its label mid-hold).
- **Guided flow and every control (15:17–15:27): the third Save failed in both** ("2 of 2 pinches weren't recognised"; every control then lacked `Save: play`).
  - **Measured:** the candidate band was fine (enter 19.7 mm against pinches at 9.1 mm). The sim hand's samples in those check takes came 115–162 ms apart at the median, with 2–14 gaps over the engine's 150 ms `max_gap_ms`. The passing run had 36 ms and no such gaps. The same build passed both drives at 16:49–16:58.
  - **Inferred:** those gaps made the engine read each pinch as a tracking break.
  - **Unknown:** what starved the sim then. Load average doesn't separate the runs: the passing reruns saw 34–49, the failing ones 30–41. The 15:10 playground run was already at about 7 fps, before the live session came back at 15:14.
  - **Inferred:** a lab whose own loop runs at headset rate (72–90 Hz) never sees 150 ms gaps, so the lab needs no change; only the drives can fail this way.

**Code checks (on `99c2e1f`):**
- **Workspace tests:** 219 pass, 0 fail, 1 ignored (192+ required). gesture-lab has 60 (bin 20, lib 5, lab 32, real-data 3 env-gated; they skip without the env var).
- **clippy:** gesture-lab, hand-gestures and stardust-gestures, all targets: 0 warnings. Other crates have pre-existing warnings that aren't ours.
- **rustdoc** `-D warnings` for those three: clean.
- **`core-verify.sh`:** rc 0.
- **Real data:** `GESTURE_LAB_REAL_DATA=<copy> cargo test --test real_data` passes. It prints the three refusals quoted above.

**Frame cost** (Measured, real renderer, a sim hand moving, 600-frame samples, host load ≈ 37):

| Step | Scene build p50 | p99 (wall) | Whole process CPU / frame |
|---|---|---|---|
| Play (physics + blocks + light) | 0.15 ms | 0.41–1.21 ms | 0.60 ms |
| Try (draft engine + live gate) | 0.16 ms | 0.77 ms | 0.87 ms |
| Teach | 0.16–0.17 ms | 0.73–1.45 ms | 0.88 ms |
| Save | 0.16 ms | 0.42 ms | 1.01 ms |

- The lab's own work, the scene build (layout, views, hands, ghost, demo and playground), is **0.15–0.17 ms at the median**, well under 1 ms. The recognizer adds 0.02–0.03 ms.
- The wall-time p99 goes over 1 ms only with preemption on this loaded host (Inferred).
- Whole-process CPU per frame includes asteroids diffing, IPC and tokio, and was 0.6–1.0 ms on a CPU shared with the software renderer. Only the scene build is claimed to be under 1 ms.

**Live session crash (Measured; cause unknown; not touched):**
- **What:** at **14:35:36** the live `stardust-session.service` (the installed `stardust-xr-server`, WiVRn streaming at the time) aborted: SIGABRT, core dumped, `Result=core-dump`, and its clients exited with it.
- **When:** after 2 h 29 min up, during my every-control drive (14:32–14:39).
- **Not from these runs:** the drive only talks to its own private server on a private display, socket and data dir, and nothing here signals or connects to the live instance. The harness's before/after snapshot flagged it.
- **Cause:** the crashing thread aborts inside the server binary (no symbols). The journal around it shows no message, and it doesn't match the private server's cpal/ALSA allocation failure from M6, which printed `memory allocation of … failed`. Host load was 30–41 then.
- **State left:** per the rules I didn't restart it. The other twelve drives ran after it and compare unchanged against that already-failed state. **It was restarted at 15:14:03, not by me** (`systemctl --user show`: active since 15:14:03; Measured). Nothing here touched it after that.


### Findings (details in DESIGN.md, Milestone 7)
- **White text:** text renders white in the flatscreen captures whatever its colour (Measured; true at M6 too). The design never relies on text colour alone. Headset check: HEADSET-SESSION §1.
- **Missed pokes under load (Measured, load ≈ 40):** at a 200 ms hold the sim poke could press nothing. Now it holds 500 ms, with one logged RETRY. Real hands are not affected (Inferred).
- **Starter open-hand band:** with enter 80 mm and exit 70 mm, it keeps the sim's relaxed (75 mm) hand latched after one opening (Measured). On Taylor's hands the starter latch should be on nearly always (Inferred from the spreads above): one push as his hand enters the stage, then none. Part of the open-hand decision.
- **A starved sim hand loses recorded pinches:** at about 7–8 fps the samples come more than 150 ms apart (Measured). The engine then treats the gaps as tracking breaks (Inferred; see the failed attempts above). The drives can fail for this reason alone; the evidence to check is the take sample spacing.
- **The score label can be blank in a capture:** it's missing in `hero-playground-light.png` and back as `score 82` in the next frame (Measured). Cause: it's keyed by value, so each change re-meshes it, like the palm-up row did (Inferred). It's cosmetic; I left it as is.
- **Palm-up spreads the fingers too,** so the playground's push is gated on palm not up. Otherwise every light would also push (Measured with the sim; his palm-up takes reach 127.8 mm).

### Decisions for Taylor (new; M4 and M6 decisions are untouched)
- **Demo clips from your hands are in the repo** (`crates/gesture-lab/assets/demo/`, commit `2e10c3c`): palm-relative joint positions only, from takes 0008, 0001 and 0017. If you'd rather not, they can be re-recorded from another hand, or replaced by synthetic clips from the sim (less natural). Same format, same tests.
- **Auto-fit vs a manual nudge:** a nudge pins the band until Re-fit. **Adopted as the default in M8** (`NUDGE_HOLDS_UNTIL_REFIT = true`; `false` = new takes always win).
- **Check-take visibility:** check takes show as chips with no verdict and can't be discarded (unless tracking dropped), so Save stays an honest held-out check. A failed Save retires them. **Adopted as the default in M8.** The alternative (verdicts and discard on check takes) is deliberately not built, because it would make Save a check on seen data.
- **Open hand:** redefine the feature (it does not separate on your hands), or drop the gesture. This decides whether the playground's push works for you on the starter profile.

## Milestone 6 (2026-11-09 morning): make the Gesture Lab beautiful

Brief: `scratch/gesture-foundation-handoff/MILESTONE6-VISUAL-DESIGN-BRIEF.md`. Labels: Measured / Inferred / Guess. Same rules (private test copy only, nothing installed, no restarts, local commits, no pushes). The design note, guidance and iteration log are in [`DESIGN.md`](./DESIGN.md).

### What changed (Measured unless marked)
- **One step at a time.** A rail of seven pokeable steps (Choose → Record → Test → Review → Fit → Validate → Activate). Each card shows its title, one or two lines of copy, its own visual and one to three buttons.
  - The step's visual is one of: gesture tiles, take progress + a live meter, take chips, a threshold track + dial, a verdict, or the profile state.
  - The amber primary button follows what is next.
  - The raw readout and the rare or destructive buttons moved into an **Inspector**, off by default: two wings turned ±45°.
- **A capture stage** below the panel: a floor disc with ticks, a faint dome, a hand shadow and a "HAND HERE" mark.
  - **Shared position:** one constant (`gesture_lab::STAGE_PALM`) places the lab's observer, the sim hand's home and the add-on demo's and examples' zones.
- **Crafted look** (`crates/gesture-lab/src/ui/`):
  - **Theme:** 7 named colours, 4 type sizes.
  - **Meshes:** procedural glTF with baked shading, generated at startup (no assets to license).
  - **Buttons:** poke buttons with depth, a cap that follows the fingertip in, and a hover rim light.
  - **Dials:** knurled knobs that turn with the value, with value arcs.
  - **Hand and ghost:** a tactile live hand with fingertip glow near a control. The pinned, breathing ice ghost warms to amber joint by joint as you line up, with pull lines and an alignment %.
  - **Celebration:** a ring of light when a fit validates; a halo and stage ripple when a profile activates.
  - **Sky:** a dim starfield.
- **Comfort, by the numbers (unit-tested):**
  - every hit area ≥ 40 mm with ≥ 14 mm gaps in every reachable view (old: 7 mm gaps);
  - smallest text ≈ 0.74° cap height at 0.46 m (Microsoft's comfortable band);
  - every text colour ≥ 5.2:1 contrast;
  - main panel within ±28° azimuth (old: ±62°);
  - periodic motion ≤ 0.5 Hz.
- **Renderer findings** that shaped it (details in DESIGN.md "Findings"):
  1. gluon's 8192-byte message limit silently drops large `Lines`, so line sets are chunked.
  2. Translucent surfaces wash out text, so solids are opaque.
  3. Tangent text recedes behind a concave plate, so the panels are flat facets.
  4. Meshes far from their origin didn't render, so meshes are built around their own centre.
  5. A `Model` keeps its first resource, so caps are keyed by look.
6. The private test server sometimes died. The cause was its own audio thread under machine load, not the lab (see "Test-server crashes" below).
7. **A lab bug the every-control drive caught (Measured, fixed):** at about 9 fps under host load, one poke on a step chip pressed it twice, 60 ms apart, within a single capture grant.
   - molecules' `pressed()` reports the last input update. When a lagging client runs queued frames back to back, the button's `frame()` sees the same press again.
   - `PokeButton` now acts only on frames that processed new input.
   - asteroids' own `Button` has the same pattern, so the pre-M6 lab could double-press under load too (Inferred; worth reporting upstream).

### Verification
**Final run, on the committed build `899b05e`** (`gesture-lab` sha256 `cb41f8a1…`, frozen at `target/gesture-m6-final5`; Measured). The host was heavily loaded by unrelated jobs (load average 35–50 on 32 cores).

| Drive | Result |
|---|---|
| journey | 26/26 |
| ghost | 11/11 |
| palm-up | 8/8 |
| time ranges | 9/9 on re-run |
| gravity | 10/10 |
| robustness | 7/7 |
| examples | 8/8 |
| hand path | 13/13 on re-run |
| open hand | 8/8 |
| take management | 9/9 |
| **every control** | **8/8**: all 32 buttons poked once each by the sim hand, all 4 dials turned |
| observe-only A/B, branch | 5/5 |
| observe-only A/B, control | 3/3 |
| hero sets | both |
| core-verify | rc=0 |
| workspace tests | 201 passed, 0 failed |
| clippy and rustdoc | `-D warnings` clean |
| click retries | 0 |
| test-server deaths | 0 |

**Load-caused misses on the first attempt (all UI checks in those runs passed):**
- Time ranges missed one held-out pinch episode, and hand path missed the closing pinch. The previous build's run also had one palm-up validation miss.
- In each, the lab saw **half to a third of the usual hand samples per take** (e.g. 29–85 vs 102–130 for palm-up; 79 vs 220 for the 3-pinch take; Measured), at about 9 fps instead of about 42.
- Inferred: frame gaps above the engine's 150 ms maximum break holds and pinches in the recorded data.
- Both re-runs on the same build passed (`20261109-112612-422965`, `…112719-428487`).

**Live session:** each run snapshots it before and after, and every snapshot was unchanged. The live `stardust-session.service` was restarted once during the milestone, at 09:59:43, between two of my runs.
- The journal shows a clean systemd stop/start; the unit is "started by stardust-vr-start on Quest connect". Inferred: a headset connected.
- Nothing in this milestone touches systemd or the live server.

**Selectors updated, not weakened:**
- **Addressing:** drives address controls by id from the lab's `UI_LAYOUT` log and reveal hidden ones through their home chip (`UI_HOME`). They click only after `UI_READY`, with the same input the drive uses.
- **Target:** `Target gesture` became `Target: <gesture>`.
- **Hand path:** the drive now checks navigation presses separately, and switches target before the hold dial.
- **Ghost check:** it now counts the ghost *alone* in the stage's projected box (sim hand hidden) against the no-ghost baseline: 1,516 / 937 / 802 ghost pixels for personal / faded / generic, and 0 for every no-ghost frame. Before, it counted magenta across the whole frame.

**New drives and tools:**
- `drive-every-control.sh`: all **32 declared buttons poked by the simulated hand, each pressed exactly once**, and **all 4 dials turned by the hand**, each moving only its own value. No pointer action anywhere.
- `drive-hero-shots.sh`, `contact-sheet.py`.

**Harness:**
- **Camera switch:** `GESTURE_CAM` moves the flatscreen camera for legible close-ups; the lab projects its targets from the same point.
- **Demo switch:** `GESTURE_NO_DEMO=1` keeps the demo out of hero frames.
- **Clicks:** the dwell before pressing is now 0.3 s, with one logged `RETRY`. One pointer click in about 285 was missed once (Measured), with no reproduction in 8 more targeted cycles.
  - Inferred cause: molecules grants a press only to a pointer seen hovering in an earlier input update, and the old 0.15 s dwell could fall inside one slow lab update.
  - The final run logged 0 retries.

### Test-server crashes (root cause found; Measured unless marked)
- **What happened:** the private verify server (stock `2c22107` + the screenshot patch, run from a copy) died 7 times in about 180 runs on this machine. All 7 came after 09:08 today; 0 in the 112 runs before.
- **The new lab is not the cause:**
  - **The old lab crashes too.** The pre-milestone-6 lab build (`target/gesture-before-m6`) crashed the server the same way (`…100849-4074114`).
  - **Load:** the shared machine was heavily loaded by unrelated jobs (load average ≈ 28 on 32 cores).
- **Main signature, audio:** `memory allocation of 1414130282994335xxx bytes failed`.
  - A **debug-info build** of the same server source (built in a scratch worktree, nothing installed) gave the backtrace (`…101240-4101392`).
  - It is the **server's audio output thread**: `cpal 0.15.3` ALSA backend, `poll_descriptors_and_prepare_buffer` (`host/alsa/mod.rs:772`), resizing a byte buffer to an absurd size.
  - The server opens that stream through `bevy_audio` → rodio → cpal → the host's default ALSA device. Inferred: under heavy load, ALSA reports an error or underrun, and cpal turns it into a buffer size.
- **Fix in the harness (verification only):** each private instance now gets a null ALSA default device (`$run/alsa.conf`, `ALSA_CONFIG_PATH`). That also keeps the test server off the host's sound hardware.
- **Live session (Inferred):** the live server uses real audio, so this cpal/ALSA failure could hit it under heavy load with **any** client. It is worth reporting upstream (cpal / Stardust); not touched here.
- **Second signature, `model.rs:800`:** `Option::unwrap()` on `None` from `LOAD_MODEL.send()`.
  - Seen twice, each on the lab's first frame while I was compiling heavily. Never reproduced with the debug server.
  - Inferred: a load-dependent start-up race, where a client creates models before the server's Bevy app has initialised its model loader.
  - The lab now creates meshes only after it has received 10 server frames. That is a precaution, not proven.

### Frame cost (Measured, real renderer, lavapipe, a hand moving)
| What | Normal host load (09:00) | Host load ≈ 40 (final run) |
|---|---|---|
| Scene build in `reify` (layout, views, hands, ghost), p50 | 0.19 ms | 0.17–0.21 ms |
| Scene build, p99 | 0.37 ms | 0.6–1.7 ms (wall time, includes preemption) |
| `GestureRecognizer::update`, p50 / p99 | 0.03 / 0.07 ms | 0.03 / 0.08–0.47 ms |
| Whole lab process CPU per frame (incl. asteroids diffing, IPC, tokio) | 0.63–0.83 ms | 0.65–0.95 ms |

- The lab's own work (scene build + recognizer) is about 0.2 ms at the median, well under 1 ms.
- Its wall-time p99 exceeded 1 ms only on the overloaded host, where preemption is counted (Inferred). CPU per frame stayed under 1 ms.
- The whole-process figure is an upper bound, measured on a CPU also running the software renderer.
- The static sky and stage geometry are sent once (`CachedLines`), and layout logging skips unchanged frames.

### Hero frames
In the project library at `m6-visual/`:
- **Eye point:** overview and inspector.
- **Close-up:** camera 15 cm forward and 8 cm down, for the 1280×720 capture; captions say so.
- **Contact sheet:** before (left) vs after (right), both at the eye point, like for like.

### Limits (not claimed)
- **Simulated hands only.** All verification used the SYNTHETIC hand and the flatscreen pointer, so real-hand comfort, legibility in the headset optics, poke feel and whether the ghost helps a person are untested. HEADSET-SESSION.md §1 and §3 now ask exactly these.
- **Flatscreen frames.** Hero frames come from a 100°-FOV flatscreen camera at 1280×720, far lower pixel density than a headset, so text looks smaller there than it will in the headset (Inferred).
- **Software renderer.** Everything was rendered with lavapipe, not the NVIDIA GPU, and against a black background, not passthrough.
- **Sim hand pose.** It now faces forward-left (45°) for legible frames. Recognition is yaw-invariant (Inferred from the features; every drive passed).

### Decisions for Taylor (new; Milestone 4's open decisions are untouched)
- **Upstream report:** whether to report the server's cpal/ALSA audio abort (and the `model.rs:800` unwrap) upstream. Neither is caused by the lab, but either could end a live session.
- **Touch distance:** 0.46 m (Meta's 42–46 cm for direct touch) instead of the brief's 0.5–0.8 m.
- **Ghost placement:** the ghost is pinned in the stage (you move into it) instead of floating 16 cm beside your hand.
- **Stage position:** the stage sits below the panel (palm 31° below eye level). Confirm in the headset that it's comfortable for a minute.

## Milestone 5 (2026-11-09 night): no-headset follow-up

Brief: `scratch/gesture-foundation-handoff/MILESTONE5-FOLLOWUP-BRIEF.md`. Labels: Measured / Inferred / Guess. Same rules as M4; Milestone 4's "Decisions for you" are left untouched. One commit per item.

### 1. Hand-path interaction (Measured unless marked)
The lab's buttons and dials can now be driven by the simulated hand. Doing so found **one gap in our verification tool and one lab bug**.

1. **Tool gap: the sim hand never granted captures, so it could not press a button or turn a dial.** Real hands go through the server's input method, which does grant captures (capture exclusivity Measured in Phase 2), so real hands were most likely never affected (Inferred; untested in the headset).
   - molecules `MultiAction` (used by TouchPlane buttons and asteroids Dial) calls `start_capture` when an interaction starts, and counts only snapshots with `semantic.captured`.
   - Probe before the fix: a poke routed to all 11 nearby handlers, with the nearest field distance going 0.060 → 0.001 → 0.060 m, but produced no `UI_PRESSED` (`.verify-evidence/gesture-lab/20261109-005331-2278827/`, `…005402-2281405/`).
   - Fix: the sim hand grants a capture to the nearest requesting handler and, while captured, sends only to it. This mirrors the server's input methods (Inferred from `mod.rs` capture exclusivity at `2c22107`). Every grant in the drive was released (7/7).
2. **Lab bug: slow dial turns rounded away** (Measured with the sim hand; the pointer hid it).
   - The lab fed each dial its *rounded* stored value (0.1 mm for pinch enter). A smooth hand turn adds ~0.04 mm per frame, so every frame rounded back.
   - Probe: +90° by hand left the value at 24.90 mm, from 25.00 (`…005559-2288273/`). The pointer drive only worked because it jumps 6° at a time.
   - Inferred: a person turning a dial slowly in the headset would have seen the same stall.
   - Fix: `DialMemory` keeps each dial's unrounded value while it still rounds to the stored one. Test: `slow_dial_turns_accumulate_instead_of_rounding_away`, which includes the old behaviour as the control.

**New tools:**
- **Sim-hand commands:** `route <m>`, `home`, `poke x y z`, `pinch-turn x y z r deg`. The hand moves by moving its input method's spatial, and its query point moves with it (Measured from routing distances).
- **Paths:** `script::HandPath::{poke, pinch_turn}`, unit-tested. Dial sweeps anchor on `Hand::predicted_pinch_position()`: a first attempt anchored on the thumb–index midpoint barely changed the dial's angle, because the two points are several cm apart.
- **Lab:** logs `WORLD_TARGET` positions.
- **Harness:** `hand-press "<button>"` / `hand-turn "<dial>" <deg>`.

**Drive:** `drive-hand-path.sh` 11/11, with everything done by the hand:
- `Rec fit pinch` → a pinch in the zone (the take sealed with 1 live completion) → `Stop take` → `Confirm labels`, each exactly one press;
- `Pinch enter` −90° → 27.5 mm and +90° → 25.0 mm;
- `Palm-up hold` +72° → 200 ms (from 300), with no other dial moved and no button pressed while turning;
- `Target gesture`;
- then the hand back in the zone still recognised a pinch.

Evidence: `.verify-evidence/gesture-lab/20261109-005913-2302088/`.

**Regressions** (the sim hand now grants captures): core-verify passes; journey 26/26, ghost 11/11, palm-up 8/8, ranges 9/9 (pointer dial turns still exact), gravity 10/10, robustness 7/7, examples 8/8; observe-only A/B branch 5/5 and control 3/3.

**Limits:** SYNTHETIC kinematics (a perfectly straight poke, a perfect circle) and the sim's own routing, not `oxr_hand`. Real pokes and pinches need the headset.

### 2. Open-hand fitting (Measured unless marked)
**Why a pose-level recipe, not a new gesture (Inferred trade-off):** open hand is a kernel pose with no temporal gesture. Adding an `open_hand_hold` gesture would change the profile's definition hash, so every saved revision would refuse to load, and `Gesture::any()` apps would start receiving a new event. Whether to add one is left to Taylor.

**What was built:**
- **Fit:** `fit::fit_open_hand` fits enter/exit from the **peak fingertip spread**, the same bounded way pinch fits from the minimum gap: enter maximises clearance between the widest negative and the narrowest positive, within ±15 mm of baseline with ≥4 mm separation; exit keeps the baseline width. It reports conflicts and insufficient evidence instead of guessing.
- **Validation:** `replay::pose_activations` counts rising edges of the open-hand latch in each held-out take, used as recalls on positives and false activations on negatives. `pose.open_hand.*` changes now map to `open_hand`, not "no recipe"; engine settings still block a pass.
- **Lab:**
  - **Takes:** `Rec fit open hand` / `Rec held-out open hand`; review rows show the peak spread.
  - **Target:** `Target gesture` now cycles pinch → palm-up → open hand.
  - **Target-aware features:** ghost apex, a generic open-hand exemplar, and range suggestions (spread ≥ 85 mm).
  - **Layout:** buttons now sit in four rows (fit takes, held-out takes, review + profile, guide + ranges), with columns lined up by gesture. The session text budget dropped from 34 to 31 lines to stay above the taller button block.
- **Sim scripts:** `open-hand` (~98 mm) and `half-open` (~84 mm, a confuser above the starter's 80 mm enter).

**Test:** `open_hand_fit_separates_a_half_open_hand_and_validates_on_pose_activations`. The starter fails (one false activation on the half-open hand); the fitted enter lands in 86–96 mm; fresh held-out takes then give 2/2 recalled, 0 false, 0 duplicates; commit. Takes the starter's validation had already viewed were excluded (2, not 4, recalls).
- `changed_parameters_without_a_recipe_block_validation` now expects `open_hand` as a recipe and the engine parameter still blocked; this is the intended behaviour change.
- Lab tests: 26.

**Real renderer:** `drive-open-hand-fit.sh` 8/8.
- **Starter:** validated on open hand and failed (1 false activation in 2.7 s of negative time).
- **Fit:** enter 80 → 91 mm.
- **Fitted profile:** passed 2/2 recalled with 0 false; only `open_hand` was required; rev 1 carries the fitted enter.
- **Replay:** all 11 takes equal.

Evidence: `.verify-evidence/gesture-lab/20261109-032703-2699935/`.

**Regressions on this build:** core-verify passes; hand-path 11/11, journey 26/26, ghost 11/11, palm-up 8/8, ranges 9/9, gravity 10/10, robustness 7/7, examples 8/8.

**Limits:**
- Apps still get no open-hand *event*: it is a tunable, validated pose that the lab shows, not a gesture.
- Peak spread is the evidence, so a one-frame spike counts (Inferred risk for jittery real tracking).
- Synthetic spreads are exact; real hands need the headset.

### 3. Take management in the UI (Measured)
- **`Exclude last`** was already an annotation. It is now driven through the UI, and the excluded take is shown to be absent from the following fit.
- **`Delete last take`** (new, `manage::delete_take`) removes the newest take's raw data, labels and partition for good. It is refused while recording, and when any fit or validation report names the take: such a take is evidence behind a decision, so the lab says "press Exclude last … instead" and history stays auditable. The seal is removed first, so an interrupted delete leaves an unsealed take that listing ignores. Take ids come from a per-session counter, so they are never reused.
- **`Export takes`** (new, `manage::export_takes`) copies every take with its labels and assignments to `data/exports/<ms>/` and writes `export.json` (ids, input hashes, declared source, latest label). Each copied take is loaded back, which re-checks its hashes, and an existing export is never overwritten.
- **Buttons:** both sit in the guide row, renamed "GUIDE · RANGES · TAKES".
- **Test:** `takes_can_be_excluded_deleted_when_unused_and_exported_verified` covers:
  - exclusion keeping a take out of the fit;
  - refusal for a take a fit used;
  - a real delete (all three folders gone);
  - fit still works afterwards;
  - the export matches the originals and is never overwritten;
  - a tampered source take fails export verification.
- **Real renderer:** `drive-take-management.sh` 9/9, all through the real pointer:
  - 6 takes; take 4 excluded and absent from the fit;
  - deleting take 5 refused (a fit report names it); take 6 deleted, its folders gone;
  - 5 takes remain;
  - the export lists exactly those, with identical seals and the exclusion label kept;
  - replay equal.

  Evidence: `.verify-evidence/gesture-lab/20261109-033639-2748808/`.
- **Regressions on this build:** core-verify passes; open hand 8/8, hand path 11/11, journey 26/26, ghost 11/11, palm-up 8/8, ranges 9/9, gravity 10/10, robustness 7/7, examples 8/8. Clippy `-D warnings` is clean.
- **Limits (Guess at UX):**
  - Delete has no confirmation step; it only touches the newest unused take.
  - Exports are unencrypted local folders of raw hand data.
  - There is no import.

### 4. Headset checklist updated
`docs/gesture-lab/HEADSET-SESSION.md` (now "about 30 minutes", with a note on what to keep if time runs short):
- **§1:** index-finger pokes (exactly one press? neighbour presses?); the hand dial gesture "pinch, pull back, circle"; and a deliberately **slow** dial turn, which is the M5 rounding fix.
- **§2:** `Exclude last` after a fumbled take.
- **New §4b, open hand:** the starter vs fitted threshold on your own open and half-open hands, and whether palm-up trips open hand. That is Inferred possible from the synthetic palm-up spread of 90 mm.
- **New §6b, take management:** delete a throwaway take, see a used take refused, export.
- **Wrap-up:** notes that exports are raw personal data.
- **Decision table:** three new rows.

### Final checks (Measured)
- `cargo test --offline --workspace`: 192 passed, 0 failed.
- `cargo doc -D warnings` clean on the three gesture crates.
- clippy `-D warnings` clean.
- Live invariance from the M4 start to now: unchanged (`live-invariance-m5.json`).
- The verify-gesture-core feature map now lists the open-hand, take-management and hand-path tests.

### Milestone 5 commits
`db02248` (1) · `11f448b` (2) · `f3e3c9a` (3) · item 4 and these notes in the commit after `f3e3c9a`, plus an earlier status-only commit `1e3bca0`. All local; nothing pushed, installed or restarted. Milestone 4's open decisions were not touched.

## Milestone 4 (2026-11-08 overnight): polish

Brief: `scratch/gesture-foundation-handoff/MILESTONE4-POLISH-BRIEF.md`. Labels: Measured / Inferred / Guess. Baseline `.verify-evidence/gesture-baseline/live-m4-start.json`; it was unchanged since the end of milestone 3 (Measured). One commit per item.

### 1. Every suggested range is trimmable (Measured)
- `Next range` selects which pending range the `Range start/end` dials edit; each range keeps its own trim. Trimmed ranges stay inside the take, ordered and non-overlapping: a start is clamped to the previous end, and a trim that would empty a range is ignored.
- Test: `every_suggested_range_can_be_trimmed_and_ranges_never_overlap` (lab tests 24/24).
- Real renderer, `drive-time-ranges.sh` 9/9: range 1 start +100 ms and range 2 end −100 ms, both via the real dials; the confirmed revision matches each dial value exactly. Evidence: `.verify-evidence/gesture-lab/20261108-232355-1935729/`.

### 2. Gravity-aware palm-up (Measured, except where marked)
- **Measured:** the 0.53 server always publishes a `stardust-stage` reference (`objects/stage.rs`); in flatscreen it is the world identity.
- **Inferred:** in XR it follows the OpenXR STAGE space, which the spec defines as gravity-aligned.
- `stardust_gestures::UpTracker` reads the stage's +Y in the consumer's own reference space (~4 Hz, `SpatialInterface::get_relative_transform`). Both the lab and the `Gesture` element use it, falling back to the frame's +Y when there's no stage (or `GESTURE_UP_SOURCE=assumed`). Every sample records the source (new kernel `UpSource::StageReference`), and the lab shows it.
- Test with SYNTHETIC tilted-frame data: `stage_up_restores_palm_up_alignment_in_a_tilted_frame`.
- Real renderer, `drive-gravity-up.sh`, lab frame tilted 40°:
  - **Stage:** up = (0.64, 0.77, 0) in the lab frame, held alignment 0.970, palm-up recognised.
  - **Assumed:** alignment 0.743, not recognised; every sample is tagged with the source used.

  Evidence: `.verify-evidence/gesture-lab/20261108-232807-1951611/` (stage) and `…/20261108-232821-1953429/` (assumed).
- The adapter's coordinate-convention string changed. That alters the source fingerprint, so profiles committed by earlier builds count as a different source (Inferred consequence; fresh data per run here).

### 3. Profile robustness (Measured)
- One implementation in the add-on, used by the lab's store and every reader:
  - `profile::write_atomic`: a unique temp file per writer (pid + counter + nanos), fsync, rename, fsync the dir. Readers see the old or the new file, never a mix; last writer wins.
  - `profile::write_new_atomic`: an immutable revision appears complete via a no-clobber hard link. Creating revision N **is** the compare-and-swap, so concurrent commits have exactly one winner. `HEAD` is now a hint, rolled forward over a revision whose writer stopped before updating it (before this change, such an orphan blocked every later commit).
- **Versioned schema.** `check_schema` accepts `<name>-vN` up to the version in that schema's own constant (both 1 today; each format can move independently). Newer files are refused with "written by a newer format (vN); this build understands up to v1". Non-essential fields default when missing (user, parent, timestamps, versions, scope); a missing essential field is named ("missing field `definition_hash`").
- **Readers keep the last good profile** and log `WARN shared gesture profile unusable: <reason>; keeping the last good profile (rev N)` once per distinct failure. A failed read is re-checked each poll even if the bytes are unchanged, so an ACTIVE written before its revision recovers by itself. The status no longer nests "keeping error: … keeping …".
- **Tests:** add-on 16 (8 new: truncated, newer format, sparse/missing fields, out-of-order write, 4 concurrent writers vs a polling reader, no-clobber race, and cross-process (the test binary re-executes itself as a separate writer process while a running recognizer hot-reloads)); lab 25 (concurrent commits + interrupted writer). `core-verify.sh` passes, live unchanged: `.verify-evidence/gesture-core/20261108-233338-1971377/`.
- **Negative control:** with the concurrent test's writers switched to `std::fs::write`, the reader saw an empty ACTIVE on its first read. The test detects the failure it guards against.
- **Real renderer:** `drive-profile-robustness.sh` 7/7. The demo hot-reloads rev 1; with ACTIVE truncated it shows `error: ACTIVE unreadable…; keeping rev 1`, logs a WARN and still completes a pinch under rev 1; with a v2 ACTIVE it says "newer format (v2)"; pressing `Activate (all apps)` recovers it; no temp files are left. Evidence: `.verify-evidence/gesture-lab/20261108-233501-1975886/`.
- **Limitations (Inferred):** rename and hard-link atomicity assume one local POSIX filesystem; network filesystems are not covered. Last-writer-wins on ACTIVE is intended (activation is an explicit user action). The harness enables `stardust_gestures=warn` for the demo; an app with its own log filter must do the same to see the warning.

### 4. Visual/UX pass (Measured from in-engine screenshots)
Reviewed frames from every drive at 1280×720. Problems found, and the fix for each:

| Problem in the before frames | Fix |
|---|---|
| Buttons were bare text, visible only on hover | A tinted face for every button. Three rows in workflow order: CAPTURE (orange), REVIEW + PROFILE (blue), GUIDE + RANGES (teal). Each row has a heading |
| "Rec held-out negative" ran into "Stop take" | Wider buttons (15 cm) on a fixed 16 cm grid, text inset from the face |
| Range controls were scattered; "Range end" dial clipped at the bottom; the two range dials overlapped | All four dials in one row above the bottom edge. Range dials say which range they edit ("range 2 of 3" / "no ranges") |
| The right column ran off-screen; the PREVIEW error line ran into the right column | Wrap at measured widths (110 / 72 chars) with indented continuations. The right column has a 34-line budget ending "… N more line(s) — run `gesture-lab inspect`" (oldest messages drop first). Takes beyond 6 are counted ("… N older take(s)") |
| The ghost label was tiny and overlapped the zone ring | Larger, shorter ("GHOST — guidance only, not a target"), placed below-left of the ghost |
| The "observation zone" label overlapped the ring | Moved below it |
| The demo's status was clipped at the screen edge | Wrapped at 64 chars |

- **Colour:** magenta is now reserved for the ghost. A first attempt tinted the GUIDE row purple; `drive-ghost-guidance.sh` failed 3/11 (963 "ghost" pixels with no ghost shown). The row is teal now, and pixel counts are back to 0/1052/327/0/972/0.
- **Button labels are unchanged** (the drives and skills press by label; positions come from `UI_TARGET` logs, so no drive needed edits).
- **Tests:** `layout_tests` in the lab binary: wrap keeps every word within the width; clipping says what it cut; no two buttons overlap; no button or dial is off-screen or overlapping a row.
- **Real renderer, all with this build:** ranges 9/9, ghost 11/11, palm-up 8/8, robustness 7/7, journey 26/26 (`.verify-evidence/gesture-lab/20261108-234145-2002898/`).
- **Before/after pairs:** `.herdr-project/stardust-gestures-t-0001/library/m4-ux-before-after/` (README lists the source runs).
- **Not done (Guess at value; needs the headset):** text size is unchanged (0.0125 m at 0.45 m ≈ 1.6°). That reads at 1280×720 here, but comfort in the headset is unverified. Buttons are still flat text plates; no icons.

### 5. Developer experience for stardust-gestures (Measured)
- **`crates/stardust-gestures/README.md`:** both adoption paths, the gesture table and callback meanings, profile behaviour (incl. damaged files), global observation with its privacy note, and "rules that are easy to get wrong".
- **Rustdoc:** every public item is documented; `#![warn(missing_docs)]` keeps it that way, and `cargo doc -D warnings` is clean (incl. intra-doc links).
- **Examples** (both build, and run as real clients in the harness):
  - `examples/gesture_element.rs`: 56 lines; asteroids, counts pinches.
  - `examples/queue_recognizer.rs`: 54 lines; plain fusion + molecules `InputQueue` → `GestureRecognizer`, with `UpTracker`.
  - New harness command `lab-harness.sh example <name>` (owned pid, private env, stopped by `down`). `drive-examples.sh` 8/8: the element example counted exactly one pinch and ignored palm-up; the queue example recognised the pinch and the palm-up hold; the demo saw the same pinch (nobody captured); no WARN/ERROR. Evidence: `.verify-evidence/gesture-lab/20261108-235255-2051738/`.
- **Footguns found and fixed:**
  - **Misspelled gesture names never fired, silently.** Now there are `gestures::{INDEX_PINCH, PALM_UP_HOLD}`, `gestures::check`, and an error log at element creation naming the known gestures. Test: `gesture_name_constants_match_the_profile_and_typos_are_named`.
  - **Engine rejections (e.g. a wrong time base) were counted silently.** Now there's one WARN, and the count is read through a getter.
  - **The `update_from_queue` doc said to call it after `handle_events()`, "as usual".** The molecules idiom updates only when that returns true, which would stop engine time on quiet frames. The docs now say every frame, and the example does it.
  - **Public mutable counters** (`rejected`, `declared`, `rejected_inputs`) are now private with getters.
  - **`GestureFrame` docs** had been attached to the wrong fields.
- **Skill fix:** the verify-gesture-lab build step built only `gesture-lab`, so the harness could copy a stale add-on demo. Both skills now build `-p gesture-lab -p stardust-gestures --bins --examples`.
- **API size:** the new public surface is the `gestures` module (2 constants + 2 fns), 3 getters and the docs; no new types.
- **Tests:** add-on 17 + 1 adoption; `core-verify.sh` passes (`.verify-evidence/gesture-core/20261108-235411-2057759/`).

### 6. Performance (Measured unless marked)
**Method:**
- `benches/recognizer.rs` (no server, SYNTHETIC hands at 90 Hz, 10 800 frames, first 10% warm-up, counting global allocator) times what a consumer does per display frame: the shared-profile poll plus `RecognizerCore::push` of one sample per hand and a `Tick`.
- The lab now logs `LAB_EVENT perf` every 600 frames with the wall time of the full `GestureRecognizer::update` (SUIS adapter + core) in the real renderer.

**Results (core path, one bench run before, two after; allocations are deterministic):**

| Scenario | p50 before → after | p99 after | allocs/frame before → after | bytes/frame before → after |
|---|---|---|---|---|
| idle (Tick only) | 52 ns → 49–79 ns | 0.9–1.4 µs | 1.0 → 1.0 | 420 → 420 |
| one hand | 766 ns → 490–509 ns | 1.5–1.6 µs | 27.2 → 18.2 | 4266 → 1912 |
| two hands | 1.61 µs → 1.10–1.18 µs | 2.3–2.6 µs | 52.3 → 34.3 | 8113 → 3405 |

Behaviour is unchanged: completions are identical (104 / 208).

**Hot spots found** (by allocation attribution, then a temporary per-phase timer in the renderer, since removed):
1. **`RecognizerCore::push` cloned every input** (8 allocations per hand sample) although the engine only reads it. Fix: new `Engine::push_ref(&EngineInput)`; `push` delegates to it.
2. **`GestureRecognizer::update` rebuilt and compared the full source fingerprint every frame** (7 allocations). Fix: the adapter bumps `fingerprint_generation()` only when the declared source changes; the recognizer (and the lab) rebuild only then.
3. **Engine recipe loop collected a `Vec` per sample.** Fix: iterate by index.
4. **Adapter built an intermediate joint list per sample.** Fix: feed the builder directly. In the renderer, adapter median went 26 → 22 µs under load.

**In the real renderer** (private instance, lavapipe; whole `update`, one routed hand): p50 ≈ 35–41 µs, p99 ≈ 76–91 µs across the final runs (`library/m4-perf/`). The split by phase was adapter ≈ 22 µs, core ≈ 11 µs, poll ≈ 0.8 µs. The core takes 0.5 µs in the idle bench, so the renderer numbers are inflated ~23× by lavapipe saturating the CPU (Inferred), putting the adapter near 1 µs on an idle CPU (Inferred).
- Even the inflated p99 is 0.8% of a 90 Hz frame (11.1 ms).

**What's left, and why:** the remaining ~16 allocations per sample are the explanation the engine returns every frame (per-pose evidence, latches, temporal "why"), which the lab and `on_frame` show, plus the sample's own `BTreeMap` and provenance strings. Removing them would mean an opt-out explanation mode or an arena: more API for a cost below a microsecond. Not done; flagged for Taylor.

### 7. Hygiene (Measured)
- **`cargo fmt`:** the three crates of this work (`stardust-desktop-hand-gestures`, `stardust-gestures`, `gesture-lab`) were reformatted; `cargo fmt --check` is clean for them. There is no `rustfmt.toml`. Other crates were left alone (e.g. palm-reach still has 12 diffs); they aren't part of this work.
- **`cargo clippy --all-targets -- -D warnings`** is clean for the three crates. Fixes: 10 collapsible `if`s and small rewrites (`clippy --fix`), type aliases for callback types, `?` in `UpTracker::poll`, and `SharedUpdate::Activated` boxed (rare, large). `clippy::mutable_key_type` is allowed with a stated reason: `InputMethod` hashes by its stable ref identity, as molecules' own `InputQueue` map does.
- **Dead code removed:** `CalibrationSession::dial_released` and `audition` (an A/B helper never wired into the UI). Kept deliberately: `Profile::pose_name` (pairs with `gesture_name`) and `GestureObserver::take_dirty` (documented API mirroring `InputQueue::handle_events`).
- **Verify skills on the final code:** every gesture skill end to end. Of verify-stardust-desktop, only the safe subset ran (see below; whether the rest may run is a decision for Taylor).
  - **verify-gesture-core:** `core-verify.sh` passes, live unchanged (`.verify-evidence/gesture-core/20261109-000845-2137492/`).
  - **verify-gesture-lab:** journey 26/26, ghost 11/11, palm-up 8/8, ranges 9/9, gravity 10/10 (stage + assumed), robustness 7/7.
  - **verify-stardust-gestures:**
    - examples 8/8;
    - server branch `3f1a7c3`, ancestry doctor OK, server tests 58 passed / 12 ignored, incl. 4 `observer_tests`;
    - A/B branch 5/5 and control 3/3 (`…/20261109-000803-2133872`, `…/20261109-000821-2135484`).
  - **verify-stardust-desktop** (not this work's crates; safe subset only):
    - doctor 8 ok / 0 bad, `ipc-scenarios.sh` ALL OK (private temp sock), `cargo test --workspace` all pass;
    - headless-vr / `scripts/verify.sh` / side-harness **not run**: they install into `~/.local`, which this milestone's rules forbid.
- **Milestone-wide live invariance:** `.verify-evidence/gesture-baseline/live-invariance-m4.json` (M4 start vs now) is unchanged: 6 services, 23 processes, 6 installed binaries. No `/tmp/glr.*` run dirs or test dirs left.

### 8. Core-team pitch (draft, not sent)
- `docs/gesture-lab/PITCH.md` covers:
  - the problem (personal thresholds; listening without disturbing ranking or being cut off by captures);
  - what already works as an add-on with no core changes (app-local);
  - the observe-only proposal (no schema change; 3 files, +527/−21);
  - the security trade-off with four gating options; it suggests option B, "no observer delivery during other clients' captures", as a starting point (Guess, for the maintainers);
  - the evidence (server tests + mutation checks, stock-vs-branch A/B, add-on/lab tests and drives, cost);
  - what still needs real hands;
  - three concrete questions.
- Every claim carries a Measured / Inferred / Guess label. Nothing was sent or posted.

### 9. Headset session checklist
- `docs/gesture-lab/HEADSET-SESSION.md`: a 20–30 minute plan, written for Taylor in the headset. It runs from the worktree's private build against the live instance and uses a **dedicated** data dir, so activation reaches only the lab and demo started with it.
- Blocks:
  - setup;
  - comfort and legibility;
  - pinch fit/validate/activate with own hands;
  - ghost readability, usefulness and held-out vanishing;
  - palm-up across head postures (the key test of the stage reference);
  - time ranges with real pinches;
  - observe-only with the real hand method (scope line, far pinches, pinches during a capture, side effects on other apps, privacy feel);
  - wrap-up with `inspect` / `replay` and keeping the data dir.
- It ends with what each block decides, and suggests turning a few consented real takes into a regression fixture.
- The command lines were checked against this build. The replay line format and the `STARDUST_INSTANCE` requirement were Measured; the live instance name `stardust-0` is a default to check.

### Milestone 4 commits
`d76899f` (1) · `a372bda` (2) · `f835f04` (3) · `79bfefd` (4) · `afca8e0` (5) · `5a3f96e` (6) · `de61dc9` (7) · `05acc6a` (8) · `24bd248` (9)
- After those, there are review follow-ups: final perf ranges; per-schema format versions; rustdoc `-D warnings` clean on all three crates (it had been checked on the add-on only); the headset capture-step fix. See `git log` on this branch for the last hash.
- All local; nothing pushed, installed or restarted.

## Milestone 3 (2026-11-08 night): ghost guidance, palm-up fitting, time-range labels

Labels as in Phase 2 (Measured / Inferred / Guess). Desktop `fbef7cf` (commits `f206998` ghost, `e184120` palm-up, `fbef7cf` ranges). The server branch is unchanged (`3f1a7c3`). Local commits only; nothing installed or restarted.

**Live environment changed between milestones (Measured, not by me):** `stardust-session.service` was restarted (MainPID 1444124) and the bootstrap `stardust-xr-server` binary has a new hash (`12ece234…`). That is consistent with the observe-only server going live. I didn't probe or touch it. This milestone's baseline is `.verify-evidence/gesture-baseline/live-m3-start.json`; milestone-wide comparison (`live-invariance-m3.json`): unchanged. The `~/.local` verify binary the harness copies is unchanged (`01b5de18…`).

### What was built
| Piece | Behaviour (Measured in tests and the real renderer) |
|---|---|
| Ghost-hand guidance (`guidance.rs`, `Ghost guidance` button) | **Personal ghost:** the person's own joints at the pose apex of their newest confirmed **natural** take, refused before one exists. **Generic ghost:** a SYNTHETIC exemplar uniformly scaled 0.7–1.3 to the live palm→middle-tip length, labelled GENERIC. **Placement:** the ghost is drawn 16 cm beside the live hand by rigid translation; the self-hand is never moved or warped. **Fade:** 1.0 → 0.6 → 0.3 → off over assisted fit takes. **Held-out takes:** always `validation_no_cue`, with the ghost hidden while they record. **Provenance:** every assisted take stores `cue {mode, source, opacity, placement}`, labels keep the prompt condition, and Fit reports natural vs assisted positives. The evidence column now names the most limiting gate of the target pose |
| Palm-up fitting (`fit_palm_up`, `Target gesture`, `Rec fit/held-out palm-up`) | **Feature:** per segment, the alignment held continuously for the hold window (unknown samples break windows). **Fit:** enter between the strongest negative and the weakest positive, within ±0.25 of baseline; exit keeps the baseline width; hold time is not fitted (dial). Conflicts are reported. **Validation:** every gesture whose parameters differ from HEAD must pass on its own held-out takes; other-gesture takes count as negatives; changed parameters no recipe covers (open hand, engine) block a pass; before the first commit, every gesture with held-out positives is validated |
| Time-range labels (`ranges.rs`, `Suggest ranges`, `Range start/end` dials) | **Ranges:** `[start,end)` data-time ranges on label revisions. **Suggestions:** a feature-trace heuristic, stored as `ModelSuggested` and never counted. **Trim:** the dials trim the first pending range. **Confirm:** `Confirm labels` appends `UserConfirmed` with the trim and a count equal to the number of ranges; the suggestion stays in history. **Validation:** recall per range, duplicates within a range, false activations outside ranges, negative exposure = valid time outside ranges, onset-latency median/p95. **Fit:** uses range segments plus the runs outside them |

### Verification at `fbef7cf`
- **Core (Measured):** `core-verify.sh` → 22 kernel + 7 add-on + 1 adoption + 23 lab tests pass (12 new: 4 ghost, 4 palm-up, 4 ranges), no leftovers, live unchanged. Evidence: `.verify-evidence/gesture-core/20261108-223841-1809727/`. An earlier run flagged 3 leftover test dirs from my own aborted run; I removed exactly those and re-ran.
- **Real renderer (Measured, private instance, SYNTHETIC sim hand, real XTEST pointer):**
  - `drive-ghost-guidance.sh` 11/11. Ghost-colour pixel counts per frame: before 0, personal 1054, faded 335, held-out 0, generic 972, off 0. Take prompts are natural / personal_ghost / validation_no_cue; the cue records its source take; fades to 0.6. Evidence: `.verify-evidence/gesture-lab/20261108-224009-1817260/`.
  - `drive-palm-up-fit.sh` 8/8. Fit enter 0.80→0.76, exit 0.65→0.61 (weakest held 0.97, strongest negative 0.55). Validation passed; rev 1 committed and activated; a fresh palm-up hold completes under rev 1 in the lab **and** the separate demo app; replay equal. Evidence: `…/20261108-224039-1820317/`.
  - `drive-time-ranges.sh` 7/7. Three ranges suggested; the `Range start` dial trimmed +100 ms; the confirmed revision moved the start by exactly 100 ms; validation passed with 3 range episodes, 0 duplicates, latencies ≈154/252/252 ms (the first shorter by the trim); replay equal. Evidence: `…/20261108-224128-1825150/`.
  - Regressions: `drive-calibration-journey.sh` 26/26; observe-only A/B control 3/3 and branch 5/5 (ancestry doctor OK).
- Library: `m3-ghost/`, `m3-palm-up/`, `m3-time-ranges/` (frames + summaries).

### UNVERIFIED / limits
- **Needs Taylor in the headset:**
  - whether ghosts help a real person (research supports corrective guidance for static matching, not ghosts specifically);
  - comfort and viewpoint;
  - real palm-up alignment with real gravity (the lab assumes +Y up);
  - real ranges and latencies from human data.
- **SYNTHETIC caveat:** all lab data is SYNTHETIC; a personal ghost from sim data proves the mechanism only.
- **Not built:** only the first suggested range is trimmable; other ranges are accepted or the take excluded. Interval editing beyond that, and interval labels for negative takes, are not built.

## Phase 2 (2026-11-08 evening): gestures as an add-on + observe-only server branch

Brief: `scratch/gesture-foundation-handoff/PHASE2-ADDON-BRIEF.md`. Labels: **Measured** = observed by running or reading source this session; **Inferred** = deduced from it; **Guess** = proposal needing others' agreement.
Final revisions: desktop `f074ac7` (branch `hp/stardust-gestures/t-0001-gesture-foundation-and-calibration-lab`); server `3f1a7c3` (`roadie/observe-only-handlers` on upstream `2c22107`). All local; nothing pushed, installed or restarted.

### Corrections to the brief's measured facts (Measured)
- `repos/server` is a stale checkout: local `main` = `c86af47` (2026-03-19, v0.51.0). The "each hand goes to the 10 nearest handlers" code (`oxr_hand.rs:435 .take(10)`) exists only there.
- Upstream at the version the live session and our 0.53 clients use (`2c22107`, 2026-10-24, 0.53.0-rc.1; the bootstrap submodule's `origin/main`) has no cap. `oxr_hand.rs:571-585` orders every queried handler by `abs()` of a weighted fingertip distance (`:601`). `mod.rs:499-526` `order_by_distance`: while a capture is active, only the capturer gets input. The control A/B below confirms this live for the mouse pointer.
- asteroids `Dial` uses `semantic.order` only for its shimmer signifier (`dial.rs:244` at `05aea7b`).
- The live SUIS `InputHandler` interface has no handler groups (`protocol/input.rs` in the 0.53 crate is a stale, uncompiled file). Handlers are found through the query system by interface ID, and queries report optional interfaces. That allows an observe-only marker with no gluon schema change.

### What was built
| Piece | Where | State |
|---|---|---|
| Add-on `stardust-gestures` | `crates/stardust-gestures` | Measured, works: asteroids `Gesture` CustomElement (one line: `Gesture::new("index_pinch").on_complete(..)`; also `on_start/on_end/on_cancel/on_scope/on_profile/on_frame`); molecules-style `GestureRecognizer::update_from_queue(&InputQueue, t)` (compile-checked adoption test); `GestureObserver` handler that never captures and advertises `org.stardustxr.SUIS.Observer` before the SUIS handler interface; per-method observe-only detection; shared-profile reader (~2 Hz, content-compared; unusable-file and source-compatibility rules) |
| Shared profile | `stardust_gestures::profile` (types + paths defined once) | The lab is the only writer. `ACTIVE` is machine-wide: every consumer hot-reloads it, cancels in-flight gestures and awaits a valid release. Inferred: no daemon is needed |
| Lab dogfood | `crates/gesture-lab` | The lab's observer, adapter and live preview are the add-on's; the private preview engine and adapter were removed. The button is now `Activate (all apps)` |
| Demo client | `stardust-gestures-demo` | One-line adoption, plus a verification capture pad |
| Server branch | worktree `/home/taylor/dev/open-source/stardustxr/repos/server-wt/observe-only-handlers` | `git diff --stat 2c22107..3f1a7c3`: 3 files under `src/objects/input/`, +527/−21 (~160 lines of logic, the rest tests). Observers live in a separate `QueryCache` map, so helpers' ordering/eligibility and `grant_capture` never see them. `send()` delivers to them every cycle with `order = u32::MAX`, `captured = false`, including during captures. `get_spatial_data` serves them during captures. `interfaces_changed` and query re-entry move handlers between the sets, never turning a capturing handler into an observer. Clippy is clean for the changed files; rustfmt uses the repo config. The commit message includes a security and semantics section for the maintainers |

What I wrote into `repos/server/.git`: `FETCH_HEAD` (a local fetch of `2c22107` from the bootstrap submodule; no network), branches `roadie/observe-only-handlers` (the PR), `roadie/observe-only-handlers-verify` and `roadie/observe-only-base-verify` (local screenshot-patch variants, recreated from the PR head by `scripts/verify/gesture/build-server-variants.sh`; never for upstream), and the worktree metadata. Its working tree, branch (`main`) and dirty `Cargo.lock` were not touched. The worktree's own `Cargo.lock` gains cargo `[[patch.unused]]` lines; they are not committed.

### Verification (desktop `f074ac7`, server `3f1a7c3`)
- **Core (Measured):** `core-verify.sh` → 22 kernel + 7 add-on (+1 compile-checked adoption) + 11 lab tests pass, no leftovers, live unchanged. Evidence: `.verify-evidence/gesture-core/20261108-194720-1344227/`.
- **Server (Measured):** `cargo test --offline --release --bin stardust-xr-server` → 58 passed, 12 ignored (benches); 10/10 repeated runs green after a test-timing fix. The 4 new in-process tests use real queries and `InputMethod::send`:
  - observer unranked without shifting ranked order (a 2.0 m observer field that would otherwise sort first);
  - observer fed during another handler's capture, cannot capture, capture still exclusive among ranked handlers;
  - an unmarked big field is blocked by the capture;
  - a late marker moves a handler to the observers unless it is capturing.

  Mutation checks: disabling observer delivery fails 2 tests; disabling the capture guard fails the late-marker test. Evidence: `.verify-evidence/server-branch/test-20261108-194835.txt`.
- **Real renderer, lab journey (Measured):** 26/26 on the stock verify server, including:
  - the restarted lab's add-on recognizer reloads rev 3 from the shared file;
  - a **separate demo process** hot-reloads rev 3 and its `Gesture` element completes a pinch under it;
  - the demo stays app-local.

  Evidence: `.verify-evidence/gesture-lab/20261108-194725-1345724/`.
- **Real renderer, observe-only A/B (Measured),** run as the skill documents (variants rebuilt from the PR head; ancestry doctor passed). The same XTEST drive of the server's own flatscreen MousePointer (server-side dispatch):
  - Control (`2c22107` + screenshots): never global; while the pad held its capture, the demo observer received no pointer input.
  - Branch (`3f1a7c3` + screenshots): the pointer delivered `order = u32::MAX` → `GLOBAL`. During the held capture the observer kept receiving the pointer, with the server's own "captured by stardust-gestur…" indicator in the frame. When the stock-style SYNTHETIC sim hand reached the global field with a normal order, the element tore it down and reported why.
  - The pad's `order 0` is recorded but is not discriminating with the pointer's ranking; the ranking proof is the server test above.

  Evidence: `.verify-evidence/gesture-lab/20261108-194635-1340546/` (control), `…/20261108-194652-1342134/` (branch).
- Every run: doctor 0 BAD, `survivors_in_owned_groups=[]`, live unchanged. Session-wide (17:35 baseline vs final): unchanged.
- Mistakes caught and fixed this phase:
  - An A/B analysis sampled by log order and briefly concluded stock captures weren't exclusive; it now samples by timestamp.
  - A test dropped its query handle (later interface changes were never delivered).
  - A post-release assertion raced the asynchronous guard release.
  - The A/B variants could have gone stale relative to the PR head; they are now always rebuilt from it.
  - One lavapipe start exceeded the 15 s readiness wait; it is now 60 s.

### Skills (all executed at the revisions above)
| Skill | State |
|---|---|
| verify-gesture-core | updated for the add-on (new `shared-profile-and-scope.md`) |
| verify-gesture-lab | updated (machine-wide activation, demo process) |
| verify-stardust-gestures (new) | linked from `.agents/skills`, `.claude/skills` and `.cursor/skills`; Launch step 2 = `build-server-variants.sh`; Doctor includes the ancestry check |

### Security and semantics (Guess, needs Nova's decision)
- With the server change, any client can keep receiving pointer/hand data during another client's capture. Observers are unranked, so they show no signifier and the user gets no visual hint that they're being observed. The SUIS docs say the input method decides who gets input "for security and reliability". Options:
  - same-client-only observation during captures;
  - an observer policy or permission in the server;
  - no observer delivery during captures by default.

  The add-on's `.global(true)` inherits this: it means "this app may see every hand near the user". This is documented on the element and in the skill.
- Observers also bypass each method's eligibility filter (for example the mouse pointer's near-miss rejection), not only its ranking.
- Two documented core contracts change:
  - `SemanticData::order` gains the `u32::MAX` "unranked" value;
  - `InputMethod::get_spatial_data` ("should return None when captured by another handler") now answers observers.

  Core docs (not touched) or an explicit protocol field would need to follow.

### Still UNVERIFIED / not done
- **Needs the headset:** real hands through the server's `oxr_hand` with observe-only (only the shared `InputMethod::send` path and the mouse pointer were exercised); real recognition quality; comfort and dial feel.
- **Inferred:** client-side input methods (molecules `InputMethod`: azimuth/manifold, Starleap, our sim hand) don't honour the marker; that needs a molecules change (outside this project's repos). Until then, global mode falls back to app-local on those sources, by design.
- Not done (after this restructure, per the brief): ghost hands, palm-up fitting, time-range labels.

---

## Phase 1 (earlier the same day). The activation semantics below are superseded by Phase 2 (activation is now machine-wide through the shared `ACTIVE` record)

## What exists

| Piece | Where | State |
|---|---|---|
| Kernel `stardust-desktop-hand-gestures` (zero deps) | `crates/hand-gestures` | HandSample with explicit missingness and provenance; pure PoseModel with per-gate physical-unit evidence; one Engine owning all latches, time and lifecycle; catalogue-driven validated Profile; SYNTHETIC skeleton generator |
| Lab domain library | `crates/gesture-lab/src/{take,dataset,fit,validate,store,replay,session,codec,script}.rs` | sealed append-only takes with live event logs; take-level labels (prompt vs human-confirmed); lineage-checked splits; bounded pinch fit with insufficient, conflicting and unobservable outcomes; held-out validation with the exact Engine; proof-carrying ValidatedCandidate; CAS store with immutable revisions, undo-as-restore and separate activation |
| Lab UI `gesture-lab ui` (APP_ID `io.github.TaylorBeeston.GestureLab`) | `crates/gesture-lab/src/{main,adapter}.rs` | asteroids client: noncapturing InputQueue observer, live evidence, take review, fit/validation/profile panels, 12 buttons, 2 Asteroids dials; `inspect` and `replay` read-only CLI |
| SYNTHETIC hand source `gesture-sim-hands` | `crates/gesture-lab/src/bin/sim_hands.rs` | molecules `InputMethod::new_points` hand; normal SUIS routing; no captures (M5: now grants captures like the server's methods); no native metrics |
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
