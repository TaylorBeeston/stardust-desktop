//! Compile-checked adoption paths (this file only needs to type-check; nothing runs a server).
#![allow(dead_code)]

use stardust_gestures::{gestures, Gesture, GestureObserver, GestureRecognizer};
use stardust_xr_fusion::types::Timestamp;
use stardust_xr_molecules::input_action::InputQueue;

/// A molecules client: one recognizer, fed from its existing InputQueue each frame.
fn molecules_client(queue: &InputQueue, recognizer: &mut GestureRecognizer, t: Timestamp) -> usize {
    queue.handle_events();
    recognizer.update_from_queue(queue, t).events.len()
}

/// The observe-only observer feeds the same recognizer.
fn observer_client(observer: &GestureObserver, recognizer: &mut GestureRecognizer, t: Timestamp) -> usize {
    let snaps = observer.input();
    recognizer.update(snaps.iter().map(|(m, s)| (m, s.as_ref())), t).events.len()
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
