# Headset session: about 20 minutes with real hands (milestone 7)

Everything here was verified with a SYNTHETIC hand in a private flatscreen server. This checklist covers what only your hands in the headset can answer. It is shorter than the milestone-6 one: the lab now walks you through itself, so most steps are "do what the panel says, then note what was unclear".

> **Known server risk (Inferred).** The private *test* server aborted under heavy machine load in milestone 6, from its audio thread (cpal ALSA), not from the lab. Avoid big builds during the session. See STATUS.md, "Test-server crashes".

**How the lab works since milestone 7.**
- **Rail:** five steps along the top: **Pick → Teach → Try → Save → Play**. Poke a dot to jump; the card below shows that step's one or two buttons.
- **Stage:** a glowing floor disc below the panel. On Pick and Teach a blue **demo hand** (a real recorded hand) loops the gesture on its left half. Put your own hand in the middle.
- **Header:** `Inspector` opens the expert wings (the old pipeline, raw text, delete and export). `Done` says where to go next and has **Close the lab**.
- **Ids:** buttons are named below by their id (the drives use these), followed by the caption you see. Example: `Teach: example` ("Record a pinch").

Write **pass / fail / unclear** and one line for each block in `$GESTURE_LAB_DATA_DIR/notes.md`. A failure is a result too: note it and move on. If time runs short, do §1–§5.

## 0. Setup (≈3 min, before the headset)

```bash
cd ~/.herdr/worktrees/stardust-desktop/hp-stardust-gestures-t-0001-gesture-foundation-and-calibration-lab
export CARGO_TARGET_DIR=$PWD/target/gesture-verify
GESTURE_LAB_GIT_REV=$(git rev-parse HEAD) cargo build --offline --release -p gesture-lab -p stardust-gestures --bins --examples
export STARDUST_INSTANCE=stardust-0          # see: ls $XDG_RUNTIME_DIR/stardust-server/
export GESTURE_LAB_DATA_DIR=~/gesture-lab-headset-$(date +%Y%m%d)   # a FRESH dir: Save only affects apps using it
mkdir -p "$GESTURE_LAB_DATA_DIR/logs"
RUST_LOG=gesture_lab=info target/gesture-verify/release/gesture-lab ui > "$GESTURE_LAB_DATA_DIR/logs/lab.log" 2>&1 &
```

Write down the time, the headset and tracking runtime, and the first lines of `systemctl --user status stardust-session`.

## 1. Look, reading and pokes (≈3 min)

- Can you read the title, the instructions and the smallest labels (rail names, chip lines) without leaning in?
- **Colours (new check).** In the flatscreen captures *all text renders white*. In the headset, are any labels amber (e.g. "caught 3 pinches" in Try) or ice blue (chip verdicts like "recognised")? Write which.
- Poke a few rail dots. Each poke should press **exactly once**, never a neighbour.

## 2. Pick: does the demo hand explain each gesture? (≈3 min)

Poke each tile in turn (`Target: pinch`, `Target: palm-up`, `Target: open hand`) and watch the demo hand loop.
- Pinch: is the thumb-to-index touch obvious?
- Palm up: does it read as "turn your palm to the sky and hold"?
- **Open hand:** without reading the caption, would you know what to do? Then read the caption ("spread all five fingers as wide apart as they go"). Better now?
- Does the demo hand ever get in the way of your own hand on the stage?

**Record:** for each gesture: clear / unclear / misleading. Also note if the demo looks wrong (mirrored, wrong angle, jerky at the loop point).

## 3. Teach: one pinch, start to finish (≈4 min)

On Pick choose **Pinch**, then poke `Step: Teach`.
1. Poke `Teach: example` ("Record a pinch"), pinch once naturally, poke `Stop take`. Do it twice more.
2. Poke `Teach: near-miss`, bring thumb and index close but do not pinch, poke `Stop take`.
3. Keep going until the copy line says `Learn from: 2/2 · 1/1` and `Save check: 3/3` (6 takes).

Watch the chips:
- Each fit take gets a verdict line ("recognised", "ignored, good", "missed · poke to discard").
- The check takes say "kept for the Save check" and get no verdict, on purpose.
- Try one discard: poke a chip that says "poke to discard" (if none does, skip this).

**Record:**
- Was it clear which button to press and when to stop?
- Did the verdicts match what you did?
- Did "kept for the Save check" make sense, or did it feel like hidden information?
- Did a poke on a chip discard it at once, without a confirm step?

## 4. Try: feel the band live (≈3 min)

Poke `Step: Try`.
- Pinch a few times. The needle should cross the amber band and "caught N pinches" should count up with a short flash. Does each real pinch count **once**?
- Do a few near-misses and relaxed hands. Nothing should count.
- Turn the **Pinch enter** dial (pinch inside it, pull back about 10 cm, circle, release) a little in each direction. Does what counts change immediately? The line under the track should now say "manual: your nudge is kept until Re-fit". Poke `Try: re-fit` to go back to the fitted band.

**Record:** misses and doubles out of about 10 pinches; whether the dial's effect was obvious; whether the "pinned" rule made sense.

## 5. Save, then Play (≈4 min)

1. Poke `Step: Save`, then `Save` ("Save my pinch"). Expect **Saved** with a ring, or a plain-words problem with one fix button (`Fix: tighten`, `Fix: loosen` or `Fix: record`).
   - If it refuses, follow its fix (it takes you back to Teach for fresh check takes), then Save again.
   - Write the exact wording of every refusal: was it clear what to do?
2. Poke `Save: play` ("Go play"). On the stage:
   - **Pinch** a block (left side), carry it over the amber ring, let go. Three of them.
   - **Palm up** and hold: a light appears above your palm, and the arc fills in 2 s.
   - **Open hand**, palm facing down or forward, over the blocks: a push wave knocks them off.

   > **Expect the open hand to misbehave on the starter profile (Inferred from your own data).** In your first session, your near-miss takes reached 121 mm of spread and your palm-up takes 128 mm, far over the starter's 80 mm, so the open-hand latch may already be on as your hand arrives. You'd get one push as your hand enters the stage, then nothing. Teaching open hand first (§6) should help, if it separates at all. See STATUS.md, Milestone 7.

   - Watch the **score** at the top right as it goes up: does it flicker or vanish for a moment? It went blank in one flatscreen capture.

**Record:** was Play fun? Which challenge was hardest, and why: the gesture, the physics, or seeing where things are? Any block that was impossible to reach?

## 6. Optional: palm-up and open hand (≈4 min)

Repeat §3–§5 briefly for **Palm up** and **Open hand** (Pick → Teach → Try → Save).
- For open hand, the lab may refuse to Save with "Your open hand and your other poses look the same to the lab…". On your first session's data that was the right answer (see STATUS.md, Milestone 7). Note whether the demo hand plus caption made you open your hand *wider* than last time: that is the question.

## 7. Done and Close (≈1 min)

Poke `Done` (top right). Does the card tell you where to go next, and the status of each gesture ("tuned · rev N" or "default")? Poke **Close the lab**. The lab should vanish.

Then, headset off:

```bash
target/gesture-verify/release/gesture-lab inspect > "$GESTURE_LAB_DATA_DIR/logs/inspect.json"
target/gesture-verify/release/gesture-lab replay  > "$GESTURE_LAB_DATA_DIR/logs/replay.jsonl"   # every take must say "equal": true
grep -c '"equal":true' "$GESTURE_LAB_DATA_DIR/logs/replay.jsonl"
```

Keep the whole `$GESTURE_LAB_DATA_DIR`: takes are personal hand data.

## What this session decides

| Question | Answered by |
|---|---|
| Does the 5-step flow make sense without help? Where did you hesitate? | §3–§5 |
| Does a looping real hand explain each gesture, especially open hand? | §2, §6 |
| Inline verdict chips instead of Review: clear? Is "kept for the Save check" acceptable? | §3 |
| Is a live "caught N" plus a dial a good replacement for Fit? Should a nudge stay pinned? | §4 |
| Is one Save with plain-words fixes enough, and is anything lost from Validate/Commit/Activate? | §5 |
| Is the playground fun, and does it really need each gesture? | §5 |
| Should open hand be redefined (or dropped) because it does not separate on your hands? | §5, §6 |
| Does text colour show in the headset? | §1 |

The milestone-6 checklist (ghost guidance, gravity, ranges, observe-only, take management) is in git history (`git show 491a79f:docs/gesture-lab/HEADSET-SESSION.md`). Those features are unchanged and still in the Inspector.
