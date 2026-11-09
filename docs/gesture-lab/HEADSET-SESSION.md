# Headset session: about 30 minutes with real hands

Everything so far was verified with a SYNTHETIC hand in a private flatscreen server. This session answers what only real hands in the headset can.

Work top to bottom. Each block has a time box, steps, and **what to record**. A failed step is a result too: write it down and move on. If time runs short, §1, §2, §4 and §6 matter most; §4b and §6b are quick extras added in milestone 5.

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

## 1. Comfort and legibility (≈3 min)

- Can you read the lab's left (evidence) and right (session) columns without leaning in? Note the distance you settle at.
- Are the four button rows (CAPTURE: FIT / CAPTURE: HELD-OUT / REVIEW + PROFILE / GUIDE · RANGES · TAKES) reachable without stretching?
- **Poke buttons with your index fingertip** (push through the button face and back). Milestone 5 made this work for a simulated hand; real hands are untested. Try `Target gesture` a few times: does each poke press **exactly once**? Does a neighbouring button ever fire?
- **Turn a dial with your hand:** pinch inside the **Pinch enter** dial, pull your hand ~10 cm toward you, circle, and release. The dial only turns once your hand has left its disc. Try a fast turn and a **very slow** one; slow turns used to round away to nothing and now should move steadily (10 mm per turn). Then do the same with the pointer, if you have one.
- Your live hand skeleton should appear in the observation zone. Is it where your hand is?

**Record:**
- **Text size:** OK / too small / too big.
- **Pokes:** double or missed presses, and neighbour presses.
- **Dials:** whether "pinch, pull back, circle" feels natural or confusing; whether slow turns move.
- **Fatigue:** anything that tires your arm in under a minute.

## 2. Pinch with your own hands (≈5 min)

1. Do 3–4 natural pinches in the zone. The evidence column shows `thumb-index gap = … mm`. Note your typical *closed* gap and *open* gap.
2. Record takes:
   - `Rec fit pinch` ×2 (one pinch each);
   - `Rec fit negative` ×1 (a near-miss: fingers close but not touching);
   - `Rec held-out pinch` ×2;
   - `Rec held-out negative` ×1.

   Press `Stop take` after each. If a take went wrong (you fumbled, or did the wrong thing), press `Exclude last` right after it. Excluded takes never reach Fit or Validate.
3. Press `Confirm labels`, `Fit`, `Validate`. If validation passes, press `Commit`, then `Activate (all apps)`.
4. Pinch at the demo (it uses the same data dir). Its `completed gestures` count should go up by exactly one per pinch.

**Record:**
- your closed and open gap numbers;
- what Fit proposed (the FIT CANDIDATE lines), whether Validate passed and its `false … in … negatives` figure;
- any pinch the demo missed or double-counted (missed vs double).

## 3. Ghost-hand guidance (≈4 min)

1. Press `Ghost guidance` until it says **Personal**. A magenta skeleton of your own earlier pinch should appear beside your hand.
2. Record a `Rec fit pinch` while the ghost is shown, then another. The ghost should fade (1.0 → 0.6 → 0.3).
3. Press `Rec held-out pinch`. The ghost must disappear while it records.
4. Cycle to **Generic** and look at it once, then **Off**.

**Record:**
- **Readability:** can you tell the ghost from your own hand at a glance? Does the label read?
- **Usefulness:** did the ghost change how you pinched? Did copying it feel natural or forced?
- **Comfort:** any discomfort from seeing a second hand beside yours?
- **Held-out:** did it really vanish during held-out recording?

## 4. Palm-up against real gravity (≈5 min)

1. Check the evidence column. It should say `up: stage reference (…)`. If it says `+Y assumed`, the server has no stage reference; note that and continue anyway.
2. Press `Target gesture` until the target is `palm_up_hold`.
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

Open hand is a tunable **pose**, not a gesture: apps get no open-hand event yet. The lab shows it on the evidence column's `open hand … fingertip spread = … mm` line, ending `[Active]` while open, and validates it by counting how often it turns on.

1. Press `Target gesture` until the target is `open_hand` (pinch → palm-up → open hand).
2. Spread your fingers wide a few times and note the `fingertip spread` you reach. Then let your hand relax half-open and note that spread too.
3. Record:
   - `Rec fit open hand` ×2;
   - `Rec fit negative` ×1 (a relaxed, half-open hand);
   - `Rec held-out open hand` ×2;
   - `Rec held-out negative` ×1.

   Then `Confirm labels`, `Validate` (this tests the starter's 80 mm threshold), `Fit`, then `Validate` again. The second Validate needs **fresh** held-out takes, because the first one already viewed them.
4. Hold a palm-up for a second. Does the evidence column also show open hand as `[Active]`? A flat, spread palm-up hand may count as open.

**Record:**
- your open and half-open spreads;
- whether the starter opened on your half-open hand;
- the fitted enter, and Validate's recall and false counts;
- whether palm-up or ordinary movement trips open hand.

## 5. Time-range labels (≈4 min)

1. Press `Rec held-out pinch` and do **three** separate pinches in one take, with a pause between them. Then `Stop take`.
2. Press `Suggest ranges`. Three ranges should be listed.
3. Use `Range start` / `Range end` to trim range 1. Press `Next range` and trim range 2. The dial label says which range you're editing.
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

1. Record a throwaway take (`Rec fit negative`, then `Stop take`), then press `Delete last take`. The session column should say it was deleted.
2. Press `Delete last take` again. If that take was used by a Fit or Validate, the lab must **refuse** and suggest `Exclude last`. Nothing should be deleted.
3. Press `Export takes`. The session column names the export folder.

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
| Do index-finger pokes press exactly once, and is "pinch, pull back, circle" a usable dial gesture? | §1 |
| Does a fitted open-hand threshold separate your open hand from a half-open one, and does palm-up trip it? | §4b |
| Are exclude, delete (with refusal) and export understandable in the headset? | §2, §6b |

**Afterwards:** convert two or three real takes (with Taylor's consent) into a regression fixture, so the synthetic tests are joined by at least one real-hand replay.
