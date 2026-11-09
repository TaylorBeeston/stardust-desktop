# Observe-only scope detection

A `Gesture` element that asks for global observation creates a large observer field only after some input method proves it honours observe-only (delivers `order == u32::MAX`), and permanently falls back to app-local the moment any method treats that field as an ordinary handler.

## Sub-features

- `stock-app-local`: on a server/method that ignores the marker, the element stays app-local with the reason.
- `honoured-global`: on the branch server, a pointer delivery to the element's own field lights up global observation.
- `fed-during-capture`: the global observer keeps receiving the pointer while another handler (the capture pad) holds its capture.
- `order-unaffected`: recorded (the pad receives `order 0`), but NOT discriminating with the mouse pointer's ranking (a ranked enclosing field would sort after the pad anyway); the proof is the server test `observer_is_unranked_and_does_not_shift_ranked_order`.
- `teardown`: a non-honouring client-side method (sim hand) reaching the global field tears it down for good.

## How to get to it (user POV)

- App code: `.global(true)` on the element; watch `on_scope`.

## Driving it with lab-harness.sh

Preconditions:

- Server variants built (SKILL.md Launch 2).

- **Branch.** Run `scripts/verify/gesture/drive-observe-only-ab.sh target/server-variants/observe-only-handlers-verify branch honoured`. It hides the sim hand, runs `lab-harness.sh mouse move "gesture zone"`, `mouse down "capture pad"`, `mouse move "gesture zone"`, `mouse up`, then `hands show`. `ab-summary.json` passed; demo `scope` goes `GLOBAL` then `app-local: an input method that does not honour … reached the global field`.
- **Control.** Run the same with `target/server-variants/observe-only-base-verify control stock`. `scope` stays app-local (`not honoured`), `global_methods` stays 0.
- **Proof.** Frames `captured-pointer-over-zone.png` show the server's own `captured by stardust-gestur…` indicator while the demo's stats show the observer still fed (branch).

## Gotchas

- The flatscreen pointer's beam starts inside the 2.5 m global sphere, so on the branch the global observer receives the pointer wherever it points.
- Sample the capture window by timestamp: in the release frame the element logs its new stats *before* the pad logs its release, so the last stats line before the release line is post-release state (this misled one analysis on 2026-11-08).
- The sim hand ignores the marker by design; it is the teardown trigger, not a hand-gesture proof.
