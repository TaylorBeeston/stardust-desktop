# stardust-gestures verification map

Maintained user/app paths for the add-on and the observe-only server branch. Harness: `scripts/verify/gesture/lab-harness.sh` (`lab-harness.sh`) plus the two drive scripts. Baseline and conventions are those of `verify-gesture-lab/features/README.md`.

## Baseline preconditions

- Clients built (SKILL.md Launch 1); for A/B also the server variants (Launch 2).
- `lab-harness.sh up` (optionally with `GESTURE_SERVER_BIN`) and `doctor` 0 BAD, including `STARDUST_GESTURES_DEMO_READY`.

## Driving conventions

- Pointer actions are XTEST on the private display; demo targets by name (`"capture pad"`, `"gesture zone"`).
- Read results from the demo's `DEMO_EVENT` lines and frames; never from internal state.

## Proof and skip reporting

- Pair each pointer action with the demo's received `order`/`captured`/`scope` and a frame.
- Hand input through the server's `oxr_hand` is headset-only; say so, do not substitute the sim hand.

## Feature entry contract

Each file: H1, paragraph, then exactly `Sub-features`, `How to get to it (user POV)`, `Driving it with lab-harness.sh`, `Gotchas`.

## Features

| Feature | File | Status (2026-11-08) |
|---|---|---|
| Gesture element + shared profile across processes | [element-and-shared-profile.md](./element-and-shared-profile.md) | DRIVEN (journey, stock server) |
| Observe-only scope detection and fallback | [observe-only-scope.md](./observe-only-scope.md) | DRIVEN (A/B: branch + control) |
| Observe-only handlers in the server branch | [server-observe-only-branch.md](./server-observe-only-branch.md) | server tests + pointer A/B; oxr_hand UNVERIFIED |
