# stardust-gestures

Hand gestures for Stardust XR clients as an **add-on**: no server or core changes needed. It provides an asteroids `Gesture` element, a molecules-style `GestureRecognizer`, and a shared on-disk profile that the [Gesture Lab](../gesture-lab) tunes and every app hot-reloads.

It recognises; it never acts and never captures input. A `Gesture` element composes with any other UI under the same hand.

## Asteroids: one element

```rust
use stardust_gestures::{gestures, Gesture};

Gesture::new(gestures::INDEX_PINCH)
    .radius(0.15)                                    // observation sphere, metres
    .on_complete(|state: &mut MyState, _event| state.pinches += 1)
    .build()
```

Full app: [`examples/gesture_element.rs`](examples/gesture_element.rs).

## Molecules (no asteroids): feed a recognizer every frame

```rust
let mut recognizer = GestureRecognizer::new();
// each frame:
queue.handle_events();
let update = recognizer.update_from_queue(&queue, frame_info.predicted_display_time);
for event in &update.events { /* event.gesture_name, event.transition */ }
```

Full app: [`examples/queue_recognizer.rs`](examples/queue_recognizer.rs). It also shows `UpTracker`, which supplies gravity's "up" for palm-up.

## Gestures

| Constant | Fires |
|---|---|
| `gestures::INDEX_PINCH` | Once per thumb–index pinch; rearms after a valid release |
| `gestures::PALM_UP_HOLD` | When the palm faces up for the profile's hold time. "Up" comes from the server's stage reference when there is one, otherwise the app's +Y |

Callbacks:
- `on_start`: began; may not complete.
- `on_complete`: recognised; **act here**.
- `on_end`: released.
- `on_cancel`: will not complete (tracking lost, profile reloaded); undo any preview.
- `on_profile` / `on_scope`: status changes; also called once at startup.

## The shared profile

The Gesture Lab writes `profiles/<user>/` under `$XDG_DATA_HOME/io.github.TaylorBeeston.GestureLab`. Override with `GESTURE_LAB_DATA_DIR`, or `STARDUST_GESTURES_PROFILE_DIR` for the profile dir itself.

Every consumer polls `ACTIVE` about twice a second:
- **Nothing activated:** the built-in starter profile.
- **An activated revision:** used after its schema, values and hash are verified. In-flight gestures are cancelled, and recognition waits for a release under the new revision.
- **A revision validated for a different hand source** (e.g. a simulator vs a real tracker): starter, with the reason.
- **A damaged or newer-format file:** the app keeps its last good profile, reports `ProfileStatus::Error`, and logs `WARN … keeping the last good profile` on the `stardust_gestures` target.

Writers use `profile::write_atomic` / `write_new_atomic`, so readers never see a partial file.

## Global observation (optional, needs a server that supports it)

`.global(true)` asks to see hands **outside** the element's own sphere, including while other apps hold captures. That only happens on servers and input methods that honour the proposed observe-only handler marker (`org.stardustxr.SUIS.Observer`). Detection is per input method, and the global field is withdrawn for good if any method treats it as an ordinary handler. On a stock server, the element stays app-local and `on_scope` says why.

**Privacy:** global observation lets the app see every hand near the user. Request it only when the app genuinely needs ambient gestures.

## Rules that are easy to get wrong

- **Use the constants in `gestures`.** A misspelled name never fires; the element logs an error naming the known gestures.
- **Call `update`/`update_from_queue` every frame**, not only when `handle_events()` returns true. Each call advances engine time.
- **Pass the frame's `predicted_display_time`.** The engine rejects time running backwards: it warns once, and `core().rejected_inputs()` counts the rest.
- **Apps with their own log filter** must enable `stardust_gestures=warn` to see profile warnings.
- **Call a recognizer once per frame.** To observe several fields, merge their snapshots and call `update` once; the `Gesture` element does this for its local and global fields.

## Verification

- Renderer-free tests: `cargo test -p stardust-gestures` (shared-profile rules, robustness, scope detection, stage up).
- Real-renderer drives (private instance; never the live session): see the `verify-stardust-gestures` skill and `scripts/verify/gesture/drive-examples.sh`.
