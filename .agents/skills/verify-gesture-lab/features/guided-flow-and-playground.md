# Guided flow, demo ghost and playground (milestone 7)

The lab's default path since milestone 7 is five steps: Pick → Teach → Try → Save → Play.
- **Teach** records takes. Fit or check is decided when each take starts. Each take gets an inline verdict chip with one-poke discard.
- **Auto-fit** runs after enough takes.
- **Try** runs the DRAFT profile live, counts what it recognises and has a dial that pins a manual nudge.
- **Save** is one poke: validate on the check takes, commit, activate. On failure it gives plain words and a fix.
- **Play** is a physics playground driven by the ACTIVE profile.
- **Demo ghost:** a recorded real hand loops each gesture on the stage during Pick and Teach.
- **Done** (header) says where to go next. **Close the lab** exits the process.

The old pipeline keeps its ids in the Inspector. Design and rationale: `docs/gesture-lab/DESIGN.md`, "Milestone 7".

## Sub-features

- `flow-ids`:
  - steps: `Step: Pick` … `Step: Play`;
  - targets: `Target: pinch|palm-up|open hand`;
  - recording: `Teach: example`, `Teach: near-miss`, `Stop take`;
  - discard: `Discard 1` … `Discard 6` (a chip in that slot that may be discarded);
  - Try: `Try: re-fit` (only after a manual nudge);
  - Save: `Save`, `Fix: tighten|loosen|record` (only after a failed Save), `Save: play`;
  - Play: `Play: reset`;
  - header: `Done` → `Close lab` / `Done: back`.
- `dials`:
  - `Pinch enter`, `Palm-up enter`, `Palm-up hold` and `Open-hand enter` (Try, by target);
  - `Range start` and `Range end` (ranges pending).

  Enter dials move the enter and exit thresholds together (`nudge_band`, which keeps the hysteresis width), and pin the band.
- `split-at-record-time`: `LAB_EVENT guided_take {"role":"fit"|"check"}`. The first 2 examples and 1 near-miss are fit takes, then 2 + 1 checks, then alternating.
- `auto-fit`: a `fit` event after each guided take once the fit pool is full, unless pinned (`pinned` event).
- `try-live`: `LAB_EVENT try_hit {"target","total"}` per draft recognition, shown on the Try step as "caught N …" with a flash.
- `save`: `LAB_EVENT save {"outcome": "Saved { revision }" | "Problem { headline, fix, more }"}`, then `save_fix`.
  - A failed Save retires its check takes, so the next Save asks for fresh ones (`fix: Some(RecordChecks)`).
- `demo-ghost`: `UI_DEMO "<gesture>" on|off`. It shows on Pick and Teach; it's hidden while recording, while the line-up ghost shows, and on Try, Save and Play. Clips: `crates/gesture-lab/assets/demo/*.json`.
- `playground`: `LAB_EVENT playground {"what": …}`. Values: grab, pinch_empty, release, toss, light_on, light_held, light_off, push_wave, push_skipped, pushed_off, all_done, reset.
- `close`: `LAB_EVENT closed`, then the lab process exits by itself (status 0).

## How to get to it (user POV)

Follow the panel: poke a gesture tile, then `Step: Teach`. Record examples and a near-miss until both counts are full, then go to Try, then Save, then Play. `Done` (top right) closes the lab.

## Driving it with lab-harness.sh

- `scripts/verify/gesture/drive-guided-flow.sh`: the whole flow with the SIMULATED HAND only, 17 checks:
  - the split;
  - auto-fit;
  - Try ignores the near-miss and catches the pinch;
  - a dial nudge makes the SAME near-miss count;
  - Save refuses with Tighten;
  - Re-fit;
  - Save asks for fresh checks;
  - Save saves and activates;
  - demo ghost by log and stage pixels;
  - Close lab exits.

  `GUIDED_ROUND=rN` prefixes its review frames.
- `scripts/verify/gesture/drive-playground.sh`: Play with the sim hand, 9 checks:
  - three carried tosses (`hands carry x0 y0 z0 x1 y1 z1`);
  - one open-hand push wave pushes ≥ 3 blocks off;
  - a 2 s light (`hands play palm-up-long`);
  - all_done once;
  - reset;
  - scene-build p50 < 1 ms from a `ui_perf` sample taken on the Play step.
- `scripts/verify/gesture/drive-every-control.sh` covers every guided id too: Discard 1–6, all three fixes and Close lab last.
- `scripts/verify/gesture/drive-hero-shots.sh` (default) renders the M7 review frames; `--m6` and `--before` render the older builds' sequences.

## Gotchas

- **Starter open-hand band versus the sim's relaxed hand.** The band is enter 80 mm, exit 70 mm, and the sim's relaxed spread is 75 mm. After one `open-hand` the latch stays on, so only the first opening is a fresh edge. `drive-playground.sh` pushes before the palm-up hold for that reason.
  - Taylor's real near-miss takes reach 121 mm, so the same thing should be expected in the headset on the starter profile (Inferred). See STATUS.md, Milestone 7.
- **Push is gated on palm not up.** `push_skipped {"why":"palm up"}` is expected when opening during a palm-up hold.
- **A too-loose pinch band can miss a pinch on a loaded host**, from sparse sim samples. Save then offers Loosen instead of Tighten. The guided drive loosens to about 40 mm, well past the near-miss's 30 mm. The hero drive presses whichever fix is shown.
- **The demo ghost is ice-coloured, like the line-up ghost.** Pixel checks for the line-up ghost must shoot from Try (`drive-ghost-guidance.sh` does).
- **Failures inside a drive's piped block.** Each drive runs its steps in `{ … } | tee`, so `rc=1` inside is lost. Drives touch `$E/FAILED` instead and check it after the pipe.
