# Hand-path interaction (buttons and dials driven by the simulated hand)

The lab's buttons and dials operated by a hand instead of the flatscreen pointer. Buttons are molecules TouchPlanes: the index fingertip pokes through the plane. Dials take the asteroids hand path: `pinch_strength() > 0.5` inside the dial, then rotation measured from `predicted_pinch_position()` once the hand is outside the dial's field. Both only register a hand they have **captured**.

## Sub-features

- `poke-press`: index tip from 5 cm in front, 12 mm through the button plane, held there 500 ms (milestone 7; was 200 ms), back out → exactly one `UI_PRESSED` for that button.
- `dial-pinch-turn`: pinch inside the dial (0.6 × radius), pull back 12 cm, move out to 2.5 × radius, sweep, release. Counter-clockwise lowers the value, as with the pointer.
- `slow-turn-accumulates`: smooth per-frame dial deltas below the parameter's rounding step add up (the lab keeps each dial's unrounded value).
- `capture-grant`: the sim hand grants a capture to the nearest requesting handler and sends only to it while captured; every grant is released.
- `zone-after-interaction`: back at home, the hand is recognised in the observation zone as before.

## How to get to it (user POV)

- In the headset: poke a lab button with your index finger; pinch a dial, pull your hand toward you and circle.
- Code: `crates/gesture-lab/src/script.rs` (`HandPath::poke`, `HandPath::pinch_turn`), `crates/gesture-lab/src/bin/sim_hands.rs` (commands, capture grant), `DialMemory` in `crates/gesture-lab/src/main.rs`.

## Driving it with lab-harness.sh

Preconditions:

- Baseline (`README.md`). The lab's latest `UI_LAYOUT {…}` line lists every control shown right now, with `world` (client-root metres) and `yaw` (degrees about +Y; the inspector wings are turned ±45°). `hand-press` / `hand-turn` poke and sweep along that control's own normal (`sim_hands poke x y z yaw`, `pinch-turn … yaw`). A control that isn't shown is revealed by poking its home chip first.

- **Poke a button.** Run `lab-harness.sh hand-press "<label>"`. It runs `hands route 0.25`, then `hands poke x y z`, then `hands home`, then `hands route 0.03`. Expect `hand pressed "<label>" (1 press) -> <Cmd>` and `CAPTURE granted` / `CAPTURE released` in `hands.log`. If no `UI_PRESSED` arrives within 1 s of the poke, it pokes once more and logs `RETRY hand-press` in `actions.log`. Report RETRY counts with results.
- **Turn a dial.** Run `lab-harness.sh hand-turn "<dial>" <deg>`. `LAB_EVENT dial` lines follow, e.g. `Pinch enter` −90 → 27.5 mm from 25.0, and `Palm-up hold` +72 → 200 ms from 300.
- **Whole path.** Run `scripts/verify/gesture/drive-hand-path.sh`. It runs `Rec fit pinch` → `hands play pinch` → `Stop take` → `Confirm labels` → two `Pinch enter` turns → `Target: palm-up` → a `Palm-up hold` turn → `Target: pinch` → a pinch on the stage. Expect 13 PASS lines and `hand-path-summary.json` `passed: true`.
- **Every control.** Run `scripts/verify/gesture/drive-every-control.sh`: every button id the lab declares (`UI_HOME`) is poked by the hand exactly once or more (each poke presses exactly once), every dial is turned by the hand and moves only its own value, and `actions.log` holds no pointer action. Destructive controls run last.
- **Raw commands** (`lab-harness.sh hands …`): `route <m>`, `home`, `poke x y z`, `pinch-turn x y z r deg`; each logs `SCRIPT_DONE`. While moving, `hands.log` also has `ROUTE_DEBUG` lines: cached handlers, nearest field distance, routed count.

## Gotchas

- **Missed pokes under host load (Measured 2026-11-09, load ≈ 40).** With a 200 ms hold at depth, the sim (about 10 fps then) sometimes gave the lab only a hover frame: `CAPTURE granted` then `released` 0.1 s later, and no press. A missed `Stop take` left a take recording, and every later step drifted. Hence the 500 ms hold and the single logged retry.

- Without a capture grant, pokes and pinches are hovered but never pressed: `MultiAction` counts only captured snapshots. The sim hand used to never grant one (Measured 2026-11-09).
- Before `DialMemory`, a smooth hand turn (~0.04 mm/frame) rounded away every frame and the dial never moved (+90° left it at 24.90). The pointer only worked because it jumps 6° at a time.
- Anchor dial sweeps on `predicted_pinch_position()`, not the thumb–index midpoint: they are several cm apart, and a sweep around the wrong point barely changes the dial's angle.
- `route 0.25` is needed while away from the zone (the default 3 cm only covers the observation zone); `hand-press`/`hand-turn` restore 0.03.
- The lab draws only hands routed to its observation zone, so frames don't show the hand at the buttons; the proof is the logs.
- SYNTHETIC kinematics: a perfectly straight poke and a perfect circle. Real pokes overshoot and real pinches drift; that needs the headset.
