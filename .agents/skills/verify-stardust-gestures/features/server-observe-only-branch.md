# Observe-only handlers (server branch)

A handler that also advertises the optional `org.stardustxr.SUIS.Observer` interface only listens: never ranked, never captures, keeps receiving during other handlers' captures, deliveries marked `order == u32::MAX`. Unmarked handlers behave exactly as before.

## Sub-features

- `unranked`: observers never shift ranked handlers' `order`.
- `capture-proof`: observers keep receiving during a capture; capture stays exclusive among ranked handlers.
- `no-capture`: `request_capture` from an observer returns None.
- `unchanged-stock`: a large unmarked field is an ordinary handler (blocked by capture).
- `marker-changes`: `interfaces_changed` (and query re-entry) moves a handler between ranked and observer sets; a capturing handler is never turned into an observer.

## How to get to it (user POV)

- Client: advertise `org.stardustxr.SUIS.Observer` on the handler's queryable before the SUIS handler interface (as `stardust_gestures::GestureObserver` does).
- Server: `src/objects/input/{mod.rs,query_cache.rs}` on `roadie/observe-only-handlers`.

## Driving it with lab-harness.sh

Preconditions:

- Worktree on `roadie/observe-only-handlers`.

- **Tests.** Run `cd $W && CARGO_TARGET_DIR=$PWD/target cargo test --offline --release --bin stardust-xr-server observer_tests`. Four tests `ok`; the full suite `ok` (58 passed, 12 benches ignored at `3f1a7c3`).
- **Mutation checks.** Disabling the observer delivery in `send()` fails `observer_is_unranked…` and `observer_keeps_receiving…`; disabling the capturing guard fails `a_late_marker…` (measured 2026-11-08; restore afterwards).
- **Live pointer A/B.** See observe-only-scope.md (`lab-harness.sh` with `GESTURE_SERVER_BIN`).

## Gotchas

- Tests share the process-wide query registry; each test builds its scene at its own x offset.
- A query lives exactly as long as its handle: tests must keep the `new_points` handle alive or later interface changes are never delivered.
- A dropped capture guard is released asynchronously; wait before asserting post-release dispatch.
- `cargo` appends `[[patch.unused]]` entries to the worktree `Cargo.lock`; never commit that.
- No install, no push: this branch is local until Taylor approves going live/upstream.
