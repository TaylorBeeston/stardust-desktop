# Headset session: about 35 minutes with real hands

Everything so far was verified with a SYNTHETIC hand in a private flatscreen server. This session answers what only real hands in the headset can.

> **Known risk (milestone 6; Inferred for the live server).** The redesigned lab made the private *test* server crash 4 times in about 75 runs: `model.rs:800` unwrap and an absurd memory allocation (STATUS.md, "Test-server crashes"). A server crash ends the whole Stardust session. Until this is resolved, either:
> - run this session with the milestone 5 build (`git checkout 7c89c2b` in a separate worktree; the old layout matches the old instructions in git history), or
> - run it at a time when losing the session is fine.

Work top to bottom. Each block has a time box, steps, and **what to record**. A failed step is a result too: write it down and move on. If time runs short, §1, §2, §4 and §6 matter most; §4b and §6b are quick extras added in milestone 5, and §1 grew in milestone 6 (the redesign).

**How the lab looks since milestone 6.**
- **Main panel:** one panel at arm's length (46 cm) shows one step at a time. A rail of seven pokeable dots runs along the top (Choose → Record → Test → Review → Fit → Validate → Activate); the card under it shows that step's one to three buttons.
- **Capture stage:** a glowing floor ring with a faint dome, below and in front of the panel. Rest your hand over it.
- **Inspector:** the old raw text and the rarely used buttons (`Delete last take`, `Export takes`) are one level down: poke `Inspector` (top right) to open two side wings turned toward you.
- **Button names:** buttons are named below by their id (as the drives use them) followed by the caption you see, e.g. `Rec fit pinch` ("Record a pinch").

## 0. Setup (≈3 min, before putting the headset on)

1. Build from this worktree (offline, private target; nothing installed):
   ```bash
   cd ~/.herdr/worktrees/stardust-desktop/hp-stardust-gestures-t-0001-gesture-foundation-and-calibration-lab
   export CARGO_TARGET_DIR=$PWD/target/gesture-verify
   GESTURE_LAB_GIT_REV=$(git rev-parse HEAD) cargo build --offline --release -p gesture-lab -p stardust-gestures --bins --examples
   ```
2. Pick the live instance name with `ls $XDG_RUNTIME_DIR/stardust-server/` (usually `stardust-0`).
3. Use a **dedicated data dir** for this session, so activation only affects apps started with the same dir:
   ```bash
   export STARDUST_INSTANCE=stardust-0
   export GESTURE_LAB_DATA_DIR=~/gesture-lab-headset-$(date +%Y%m%d)
   mkdir -p "$GESTURE_LAB_DATA_DIR/logs"
   RUST_LOG=gesture_lab=info target/gesture-verify/release/gesture-lab ui > "$GESTURE_LAB_DATA_DIR/logs/lab.log" 2>&1 &
   RUST_LOG=stardust_gestures_demo=info,stardust_gestures=warn target/gesture-verify/release/stardust-gestures-demo > "$GESTURE_LAB_DATA_DIR/logs/demo.log" 2>&1 &
   ```
4. Open a notes file next to the logs (`$GESTURE_LAB_DATA_DIR/notes.md`). For every block, write **pass / fail / unclear** and one line on why.

**Record:**
- the server you are on: `systemctl --user status stardust-session` (first lines only), and whether it's the observe-only build if you know;
- the headset and tracking runtime;
- the time.

## 1. Comfort, legibility and the new design (≈6 min)

- **Reading:** can you read the step title, the instructions and the smallest labels (the rail's step names, the meter's `enter ≤ …`) without leaning in? They are sized for 46 cm (smallest text ≈ 0.75° cap height, Microsoft's "comfortable" band; see DESIGN.md). Note the distance you settle at.
- **Panel placement:** is the panel at a comfortable height and reach, or does it sit too high (its top edge is about 25° above eye level, its bottom about 22° below) or too close? The stage puts your palm about 31° below eye level.
- **Stage:** rest your hand over the stage. Is that a comfortable place to hold a hand for a minute? Does the live hand (warm bones, rounded joints) sit where your hand really is? Does the soft shadow on the floor help you judge height?
- **Pokes:** poke the rail dots and the step buttons with your index fingertip (push through the face and back). Each control is ≥ 40 mm with ≥ 14 mm gaps.
  - Does each poke press **exactly once**? Does a neighbour ever fire?
  - Does the cap visibly follow your fingertip in and spring back?
  - Does the rim light come up as your finger approaches?
- **Dials:** go to step 5 (Fit) and turn the **Pinch enter** knob: pinch inside it, pull your hand ~10 cm toward you, circle, release. The knob's knurls turn with the value and the amber arc grows.
  - Try a fast turn and a **very slow** one (10 mm per turn).
  - Then do the same with the pointer, if you have one.
- **Inspector:** poke `Inspector`. Are the two wings (±45°) readable with a small head turn, or uncomfortable?
- **Flow:** walk the rail once without recording anything. Is it obvious which step you're on and what to do next? (The next suggested step breathes slowly.)

**Record:**
- **Text size:** OK / too small / too big, for the title, the body text and the smallest labels separately.
- **Placement:** panel height and distance, and stage height, each OK / adjust (which way).
- **Pokes:** double or missed presses, neighbour presses, and whether the press animation helped.
- **Dials:** whether "pinch, pull back, circle" feels natural or confusing; whether slow turns move.
- **Look:** anything that felt busy, too bright, flickery or hard to tell apart. The palette is dark navy with amber (you, act) and ice blue (guide, done).
- **Fatigue:** anything that tires your arm in under a minute.

## 2. Pinch with your own hands (≈5 min)

1. In step 2 (Record), do 3–4 natural pinches over the stage. The meter shows the thumb–index gap against the pass band, and the number turns `● on` while a pinch is held. Note your typical *closed* gap and *open* gap.
2. Record takes:
   - in step 2, `Rec fit pinch` ("Record a pinch") ×2, one pinch each;
   - in step 2, `Rec fit negative` ("Record a near-miss") ×1: fingers close but not touching;
   - in step 3 (Test), `Rec held-out pinch` ("Test a pinch") ×2;
   - in step 3, `Rec held-out negative` ("Test a near-miss") ×1.

   Press `Stop take` (the rose button that replaces the record buttons) after each. If a take went wrong (you fumbled, or did the wrong thing), go to step 4 (Review) and press `Exclude last`. Excluded takes never reach Fit or Validate.
3. Step 4 `Confirm labels`, step 5 `Fit` ("Fit thresholds"), step 6 `Validate`. If validation passes (✓ Passed, with a short ring of light), go to step 7 and press `Commit`, then `Activate (all apps)` ("Activate for all apps").
4. Pinch at the demo (it uses the same data dir). Its `completed gestures` count should go up by exactly one per pinch.

**Record:**
- your closed and open gap numbers;
- what Fit proposed (the FIT CANDIDATE lines), whether Validate passed and its `false … in … negatives` figure;
- any pinch the demo missed or double-counted (missed vs double).

## 3. Ghost-hand guidance (≈4 min)

1. In step 2, press `Ghost guidance` until it reads **Ghost: yours**. A soft, slowly breathing ice-blue hand (your own earlier pinch) appears pinned in the stage. A label beside the stage reads `line up with the ghost · N%`.
2. Move your hand into the ghost and shape it like the ghost.
   - Its joints should warm from ice to amber as yours line up, and the dashed pull lines from your fingertips should shorten.
   - Then record a `Rec fit pinch` while the ghost is shown, and another. The ghost should fade (1.0 → 0.6 → 0.3).
3. In step 3, press `Rec held-out pinch`. The ghost must disappear while it records.
4. Cycle to **Ghost: generic** and look at it once, then **Ghost: off**.

**Record:**
- **Readability:** can you tell the ghost from your own hand at a glance? Does the label read?
- **Usefulness:** did the ghost change how you pinched? Did copying it feel natural or forced?
- **Lining up:** did the ice → amber warming and the % tell you how to move? Did you try to match the ghost exactly (good or bad)?
- **Comfort:** any discomfort from your hand overlapping a second hand?
- **Held-out:** did it really vanish during held-out recording?

## 4. Palm-up against real gravity (≈5 min)

1. Open the Inspector and check the evidence wing. It should say `up: stage reference (…)`. If it says `+Y assumed`, the server has no stage reference; note that and continue anyway.
2. In step 1 (Choose), poke **Palm up**.
3. Hold your palm up, facing the ceiling, for about a second in each of these postures:
   - standing, looking straight ahead;
   - **looking down** at your hand;
   - **head tilted sideways**;
   - seated, if you can.

   Watch `palm-up alignment` (1.0 = facing straight up) and whether `palm_up_hold` completes.
4. Record `Rec fit palm-up` ×2, a `Rec fit negative` (palm sideways), `Rec held-out palm-up` ×2 and a held-out negative. Then `Confirm labels`, `Fit`, `Validate`.

**Record:**
- **The alignment you naturally hold** (it was 0.97 for the simulated hand).
- **Head posture:** does looking down or tilting your head change alignment? It should not, if up comes from the stage. This is the key question for gravity-aware palm-up.
- **Fit and validation:** what Fit proposed, and whether validation passed.
- **Mis-triggers:** any accidental palm-up completions while you did other things.

## 4b. Open hand (≈3 min)

Open hand is a tunable **pose**, not a gesture: apps get no open-hand event yet. With the target set to open hand, the meter shows the fingertip spread (and `● on` while open); the Inspector's evidence wing has the full `open hand … fingertip spread = … mm … [Active]` line. Validation counts how often the pose turns on.

1. In step 1 (Choose), poke **Open hand**.
2. Spread your fingers wide a few times and note the `fingertip spread` you reach. Then let your hand relax half-open and note that spread too.
3. Record:
   - `Rec fit open hand` ×2;
   - `Rec fit negative` ×1 (a relaxed, half-open hand);
   - `Rec held-out open hand` ×2;
   - `Rec held-out negative` ×1.

   Then `Confirm labels`, `Validate` (this tests the starter's 80 mm threshold), `Fit`, then `Validate` again. The second Validate needs **fresh** held-out takes, because the first one already viewed them.
4. Hold a palm-up for a second. Does the Inspector's evidence wing also show open hand as `[Active]`? A flat, spread palm-up hand may count as open.

**Record:**
- your open and half-open spreads;
- whether the starter opened on your half-open hand;
- the fitted enter, and Validate's recall and false counts;
- whether palm-up or ordinary movement trips open hand.

## 5. Time-range labels (≈4 min)

1. In step 3, press `Rec held-out pinch` and do **three** separate pinches in one take, with a pause between them. Then `Stop take`.
2. In step 4 (Review), press `Suggest ranges`. The card shows `Range 1 of 3`.
3. Use the `Range start` / `Range end` knobs that appear to trim range 1. Press `Next range` and trim range 2.
4. Press `Confirm labels`, then `Validate`.

**Record:**
- Did the suggestions match your three pinches (count and timing)?
- Are the dials understandable for trimming?
- The latency figures Validate reports (`onset latency` in the notes).

## 6. Observe-only with real hands (≈4 min; only meaningful on the observe-only server)

1. Look at the demo text. `scope:` says **GLOBAL** if your hand's input method honours observe-only, otherwise **app-local** with a reason.
2. If GLOBAL: pinch **outside** the demo's zone (anywhere near you). The demo's count should still go up.
3. **Pinch during someone else's capture.** The demo's capture pad captures **pointers only**; it ignores hands.
   - **With a controller or other pointer:** hold `select` on the capture pad, and pinch with your free hand. Does the demo still count it?
   - **With bare hands:** the pad can't capture. Use something that captures your hand instead, if you know one (grabbing and dragging a panel probably does; Inferred). Hold that capture with one hand and pinch with the other.
   - If neither is possible, write **"capture step not done: nothing captured the hand"**. An empty result here must not count as a pass: this is the step that tests the privacy question.
4. Open any ordinary app panel and use it normally. Does anything behave differently (hover highlights, buttons) while the demo is running? It shouldn't.

**Record:**
- **Scope:** the demo's scope line, word for word.
- **Observation:** whether far-away pinches and pinches during a capture were seen.
- **Interference:** any app that behaved differently while the demo ran (this is the risk the server change must not introduce).
- **Privacy, your judgement:** how it felt that the demo could see your hands everywhere.

## 6b. Take management (≈1 min)

1. Record a throwaway take (`Rec fit negative`, then `Stop take`). Open the Inspector and press `Delete last take` (rose, in the right wing). The session wing should say it was deleted.
2. Press `Delete last take` again. If that take was used by a Fit or Validate, the lab must **refuse** and suggest `Exclude last`. Nothing should be deleted.
3. Press `Export takes`. The session wing names the export folder.

There's no confirmation step on delete, and it only touches the newest unused take.

**Record:**
- whether delete and refuse behaved as described;
- whether a delete button with no confirmation feels safe enough in the headset;
- the export folder name.

## 7. Wrap up (≈2 min, headset off)

```bash
target/gesture-verify/release/gesture-lab inspect > "$GESTURE_LAB_DATA_DIR/logs/inspect.json"
target/gesture-verify/release/gesture-lab replay  > "$GESTURE_LAB_DATA_DIR/logs/replay.jsonl"   # every take must say "equal": true
grep -c '"equal":true' "$GESTURE_LAB_DATA_DIR/logs/replay.jsonl"
kill %1 %2    # the lab and demo you started in step 0 (this shell's jobs only)
```

Keep the whole `$GESTURE_LAB_DATA_DIR`: it holds the takes, labels, revisions, reports, logs, your notes and the §6b export (`exports/<ms>/`). An export is raw hand data, so treat it as personal. Real takes are what the next milestone should test against (see below).

## What this session decides

| Question | Answered by |
|---|---|
| Do fitted pinch thresholds work on real hands, with few misses and no doubles? | §2 |
| Does the ghost help, or just distract? Keep it, change it, or drop it? | §3 |
| Is palm-up independent of head posture with the stage reference? | §4 |
| Are suggested ranges good enough to trim instead of re-recording? | §5 |
| Does observe-only work with the headset's real hand method, without side effects? | §6 |
| Is text, button and dial comfort acceptable? | §1 |
| Is the redesign (one step at a time, stage below, inspector wings) clear and comfortable at 46 cm? Should the panel move? | §1 |
| Does the pinned ghost with warming joints help you line up? | §3 |
| Do index-finger pokes press exactly once, and is "pinch, pull back, circle" a usable dial gesture? | §1 |
| Does a fitted open-hand threshold separate your open hand from a half-open one, and does palm-up trip it? | §4b |
| Are exclude, delete (with refusal) and export understandable in the headset? | §2, §6b |

**Afterwards:** convert two or three real takes (with Taylor's consent) into a regression fixture, so the synthetic tests are joined by at least one real-hand replay.
