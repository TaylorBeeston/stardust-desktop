# Temporal engine

One `Engine` owns latches, time and lifecycle; it only activates from a recipe-specific valid release and cancels on anything that breaks continuity.

## Sub-features

- `pinch-press`: index pinch Started+Completed once per fresh entry; Ended on release; hysteresis.
- `palm-up-hold`: Completed only after 300 ms of fresh observations; early release cancels.
- `await-neutral`: already-held pose at start/swap/reacquire never fires.
- `loss-gap-stale`: Missing, observation gap and stale Tick cancel; Tick never completes.
- `time-order`: duplicates idempotent; backward or same-time-different-observation rejected without mutation.
- `identity`: stream/epoch/hand identity, side collision, bounded tracks.
- `recenter-source-reset`: recenter, sample space change, source replacement, explicit reset.
- `profile-swap`: cancel, epoch+1, await neutral under the new definitions.
- `determinism`: identical inputs → identical frames.
- `cost`: per-frame time and allocations of `RecognizerCore` (engine + profile poll) via `benches/recognizer.rs`; the SUIS adapter's share is logged by the lab in the real renderer (`LAB_EVENT perf`).

## How to get to it (user POV)

- `Engine::new(profile)`, `engine.push(EngineInput::…)`, `engine.replace_profile(p, at)`, `engine.reset(at)`.

## Driving it with core-verify.sh

Preconditions:

- Launch build done.

- **Pinch.** Run `core-verify.sh index_pinch_completes_once` and `core-verify.sh pinch_hysteresis`. `ok`.
- **Palm-up hold.** Run `core-verify.sh palm_up`. Both palm-up tests `ok`.
- **Await neutral.** Run `core-verify.sh already_held_pose_at_start`. `ok`.
- **Loss/gap/stale.** Run `core-verify.sh tracking_loss`, `core-verify.sh observation_gap`, `core-verify.sh stale_tick`. `ok`.
- **Time order.** Run `core-verify.sh duplicate_is_idempotent`. `ok`.
- **Identity.** Run `core-verify.sh identity_is_stream_epoch_hand`. `ok`.
- **Discontinuities.** Run `core-verify.sh recenter_and_space_change`, `core-verify.sh source_replacement`, `core-verify.sh explicit_reset`. `ok`.
- **Profile swap.** Run `core-verify.sh profile_swap_during_held_pinch`. `ok`.
- **Determinism.** Run `core-verify.sh replay_is_deterministic`. `ok`.
- **Cost.** Run `CARGO_TARGET_DIR=$PWD/target/gesture-verify cargo bench --offline -p stardust-gestures --bench recognizer`. It prints a table (idle / one hand / two hands: p50, p99, max, allocs/frame, bytes/frame, completed) plus `BENCH_JSON` lines. `completed` must stay 104 / 208 for the default 10 800 frames (behaviour unchanged); allocations are deterministic, times vary about ±10% between runs. `ATTRIBUTION=1` prints allocations per step instead.

## Gotchas

- All inputs are SYNTHETIC skeletons at 10 ms spacing; real cadence/jitter is untested.
- Stale threshold (200 ms) and max gap (150 ms) are provisional profile parameters.
- Bench times are wall clock on an idle machine. Inside the harness, lavapipe saturates the CPU and the same core work measured ~23× slower (12 µs vs 0.5 µs), so compare renderer `perf` numbers only with each other.
