# Explanations and advanced dials

The lab explains each gate in physical units (observed value, enter/exit thresholds, signed margin, heuristic fit, latch) and why each gesture is or is not progressing; advanced Asteroids dials edit the draft profile, never the committed one.

## Sub-features

- `explain-gates` shows thumb-index gap (mm), palm-up alignment and fingertip spread per track with margins and latch.
- `explain-temporal` shows `armed`, `await neutral: released x/y ms`, `holding x/y ms`, `blocked: <reason> (unknown is not neutral)`.
- `dial-pinch-enter` edits `pose.index_pinch.gap.enter_m` (10 mm per turn).
- `dial-palm-hold` edits `gesture.palm_up_hold.hold_ms` (500 ms per turn).
- `draft-validity` shows `INVALID: <constraint>` instead of silently fixing inconsistent values.

## How to get to it (user POV)

- Look at the left column (`PREVIEW ENGINE … track …`).
- Pinch the dial and turn it (in the flatscreen lab: click the dial centre, drag outward, sweep).

## Driving it with lab-harness.sh

Preconditions:

- Baseline state with the sim hand routed (`hands routed to this lab's field: 1`).

- **Read gates.** Run `lab-harness.sh shot evidence`. Left column shows `index_pinch thumb-index gap = 60.0 mm enter <=25.0 mm / exit 35.0 mm margin -35.0 fit 0.00 [Inactive]` for the relaxed hand.
- **Turn pinch dial.** Run `lab-harness.sh turn "Pinch enter" -90`. Log shows `LAB_EVENT {"event":"dial","id":"pose.index_pinch.gap.enter_m",…}`; panel `DRAFT pinch enter` rises by ≈2.5 mm; `lab inspect` → `profile.draft` has the new value and `head` is unchanged.
- **Turn hold dial.** Run `lab-harness.sh turn "Palm-up hold" 90`. Counter-clockwise lowers the value (300 → ≈175 ms measured).
- **Proof.** Pair the `dial-turned` frame with `inspect` draft values and the unchanged `history`.

## Gotchas

- Dial turning only happens while the pointer is outside the dial's small disc; `turn` drags to 3× radius first.
- Values are not snapped; asteroids `precisions` is not implemented upstream.
- Evidence text refreshes about every 20 frames to keep the server's text re-meshing from starving frames.
- Physical dial feel with a real pinching hand is UNVERIFIED (headset only).
