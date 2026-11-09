//! Compile-checked adoption paths (this file only needs to type-check; nothing runs a server).
#![allow(dead_code)]
#![allow(
    clippy::mutable_key_type,
    reason = "InputMethod (a gluon Ref proxy) hashes by its stable ref identity; molecules keys its InputQueue map the same way"
)]

use stardust_gestures::{Gesture, GestureObserver, GestureRecognizer, gestures};
use stardust_xr_fusion::types::Timestamp;
use stardust_xr_molecules::input_action::InputQueue;

/// A molecules client: one recognizer, fed from its existing InputQueue each frame.
fn molecules_client(queue: &InputQueue, recognizer: &mut GestureRecognizer, t: Timestamp) -> usize {
    queue.handle_events();
    recognizer.update_from_queue(queue, t).events.len()
}

/// The observe-only observer feeds the same recognizer.
fn observer_client(
    observer: &GestureObserver,
    recognizer: &mut GestureRecognizer,
    t: Timestamp,
) -> usize {
    let snaps = observer.input();
    recognizer
        .update(snaps.iter().map(|(m, s)| (m, s.as_ref())), t)
        .events
        .len()
}

/// An asteroids app: one element.
#[derive(Default)]
struct App {
    pinches: u32,
}
fn asteroids_element() -> Gesture<App> {
    Gesture::new(gestures::INDEX_PINCH).on_complete(|s: &mut App, _| s.pinches += 1)
}

#[test]
fn adoption_paths_type_check() {
    let _ = asteroids_element();
}
