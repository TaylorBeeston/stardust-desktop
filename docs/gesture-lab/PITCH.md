# DRAFT: hand gestures for Stardust as an add-on, plus one small server proposal

> **Status: draft for Taylor to edit. Not sent to anyone.**
> **Audience:** Stardust XR core maintainers.
> **Labels:** **Measured** = run or read in source; **Inferred** = deduced from that; **Guess** = a proposal that needs your judgement.

## The problem

Stardust apps can already react to a hand that touches their UI. What they can't do well is recognise *gestures*: a pinch as a click, or "palm up for a moment" to summon a menu. Two difficulties:

1. **Thresholds are personal.** A pinch threshold that works for one person's hands and tracker misfires for another's. Today each app would hard-code its own numbers, untested on anyone's hands but the author's.
2. **Listening to a hand without disturbing anyone.** A gesture listener is just another input handler today. It takes a place in the input method's ranking (it can shift other handlers' `order`, which drives hover signifiers), and it goes deaf whenever any other handler captures the hand.

## What works today with no core changes (Measured)

Everything below is a client-side crate plus a tuning app. There's no server, protocol or core change.

- **`stardust-gestures`, an add-on crate:**
  - An asteroids `Gesture` element (one line: `Gesture::new(gestures::INDEX_PINCH).on_complete(…)`).
  - A molecules-style `GestureRecognizer` for plain fusion clients (`update_from_queue(&queue, frame_time)`).
  - A renderer-independent recognition kernel (pose evidence with explicit "unknown", hysteresis, holds, await-release after reloads).

  It never acts and never captures; it only reports.
- **The Gesture Lab, a Stardust client for tuning with your own hands.** You record labelled takes, confirm the labels, fit thresholds, then validate on *held-out* takes the fit never saw. You can commit and undo. Activation writes one small, versioned, atomically written profile that every app using the crate hot-reloads (no daemon). The lab dogfoods the same crate.
- **Limitation without the server change:** recognition is **app-local**. An element only sees hands routed to its own field, and only while nobody else holds a capture.

## The proposal: observe-only input handlers (server branch, ~160 lines of logic + tests)

A handler that also advertises an optional query interface `org.stardustxr.SUIS.Observer` *only listens*:

- It is never ranked, so it never shifts anyone's `order`, and input-method helpers never see it.
- It can never capture (`request_capture` → `None`).
- It keeps receiving input while another handler holds a capture.
- Its deliveries carry `order == u32::MAX` ("unranked"). That also lets a client feature-detect support per input method.

**There is no protocol schema change.** The marker is an optional interface dependency on the existing queries, and handlers without it behave exactly as before. The change is 3 files under `src/objects/input/`, +527/−21, on upstream `2c22107`:
- a separate observer set in `QueryCache`;
- delivery in `send()`;
- `get_spatial_data` answering observers;
- moving a handler between the ranked and observer sets when its interfaces change, never while it holds or requests a capture.

**Client side degrades safely (Measured).** The add-on asks for a large observer field only after some input method has delivered `UNRANKED` to its small one. It withdraws that field for good the moment any method treats it as an ordinary handler, and tells the app why. On a stock server the element simply stays app-local.

## The security question (Guess; this is the decision we need from you)

The SUIS docs say the input method decides who gets input "for security and reliability". With the patch as written:

- **Any client** can keep receiving pointer/hand data **during another client's capture**.
- Observers are unranked, so they get **no signifier**: the user sees no hint that they are being observed.
- Observers also **bypass each method's eligibility filter** (e.g. the mouse pointer's near-miss rejection), not just its ranking.
- **Two documented contracts change:**
  - `SemanticData::order` gains a `u32::MAX` value;
  - `InputMethod::get_spatial_data` ("None when captured by another handler") now answers observers.

  The docs would need updating, or a future protocol revision could carry an explicit `observer` field instead.

Gating options, roughly from least to most restrictive:

| Option | What an observer gets | Cost |
|---|---|---|
| A. As written | Everything, always | No consent story |
| B. No delivery during *other clients'* captures | Ambient gestures, but nothing while another app has the hand | Covers "don't spy on my password pad"; gestures pause during captures |
| C. Same-client-only during captures | B, plus its own captures | Still no cross-app observation during captures |
| D. Server policy / permission for the marker (e.g. a list of allowed app ids, or a prompt) | Whatever the policy grants | Needs a permission surface Stardust doesn't have yet |

**My suggestion, to argue with:** ship **B** first. It keeps the main value (ambient gestures without stealing hover order) and removes the worst case (reading input another app captured). Then treat D as the long-term answer when Stardust grows a permission model. The add-on already documents `.global(true)` as "this app may see every hand near the user".

## Evidence

Measured, on a private Stardust instance (Xvfb + lavapipe, never the live session), with in-engine screenshots and the server's own input dispatch:

- **Server tests** (the branch's `cargo test --release`): 58 passed, 12 ignored (benches). The 4 new in-process tests use real queries and `InputMethod::send`:
  - an observer is unranked and doesn't shift ranked order;
  - an observer keeps receiving during another handler's capture and can't capture;
  - an unmarked large field still behaves as an ordinary, capture-blocked handler;
  - a late marker moves a handler to the observers unless it is capturing.

  Mutation checks: disabling observer delivery fails 2 tests; disabling the capture guard fails 1.
- **A/B in the real renderer**, the same pointer drive on stock `2c22107` vs the branch, with a demo app and a "capture pad" that deliberately captures the pointer:
  - **Stock:** never global; the observer got nothing while the pad held its capture.
  - **Branch:** the pointer delivered `UNRANKED` → global. The observer kept receiving during the capture (the server's own "captured by …" indicator is in the frame). A non-honouring client-side hand reaching the global field made the element tear it down, as designed.
- **Add-on and lab:** about 70 renderer-free tests (kernel 22, add-on 18, lab 28) plus scripted UI journeys (26 checks) through the real lab buttons and dials. Cross-process hot reload into a separate app. Damaged profile files (truncated or newer format) keep the last good profile and warn. The examples run as real clients.
- **Cost:** about 0.5 µs per frame for one hand (kernel + profile), 18 allocations (Measured, bench). The whole update including the SUIS adapter is ≈ 40 µs p50 on a CPU saturated by software rendering. That's under 0.5% of a 90 Hz frame at p50 and under 1% at p99.

## What still needs real hands (not claimed)

- **Real hands only:** all recognition so far used a SYNTHETIC simulated hand.
  - Real tracking jitter, dropouts, and whether fitted thresholds generalise across sessions are untested.
- **The branch with real hands:** the patch was exercised through the shared `InputMethod::send` path and the mouse pointer, not the server's OpenXR hand method in a headset.
- **Client-side input methods (Inferred):** molecules-based methods (our sim hand, Starleap, etc.) don't honour the marker without a matching molecules change, so global mode falls back to app-local on them.
- **Palm-up against real gravity:** it uses the server's `stardust-stage` reference. In XR that should follow the OpenXR stage space (Inferred from the spec), but it is only proven in a simulated tilted frame.
- **Whether ghost-hand guidance helps people tune** is unproven. It is built and verified mechanically.

## What we're asking

1. Is an optional observer marker on the existing queries acceptable to you in principle, or would you rather see an explicit protocol field?
2. Which gating option (A–D, or another) should a PR implement?
3. If yes to both: we'd open a PR from the branch with the chosen gate and doc updates for `order` and `get_spatial_data`. A molecules follow-up would let client-side input methods honour the marker.

*Source: the `stardust-gestures` crate and Gesture Lab in TaylorBeeston/stardust-desktop, plus the server branch `roadie/observe-only-handlers` (local, not pushed).*
