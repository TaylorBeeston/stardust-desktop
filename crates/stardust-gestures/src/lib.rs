//! Hand gestures for Stardust XR clients, as an add-on (not part of the server or core).
//!
//! * [`Gesture`]: asteroids element, one line to adopt, callbacks on start/complete/end/cancel.
//! * [`GestureRecognizer`]: molecules-style recognizer for non-asteroids clients; call
//!   `update_from_queue(&queue, info.predicted_display_time)` each frame (or `update` with a
//!   [`GestureObserver`]'s snapshots).
//! * [`profile`]: the shared, versioned on-disk profile the Gesture Lab writes and every
//!   consumer hot-reloads. No daemon.
//! * [`scope`]: observe-only feature detection; global observation lights up only where the
//!   server honours observe-only handlers, and is withdrawn wherever it does not.
//!
//! Recognition results are facts for the app; this crate performs no actions and never
//! captures input. See `README.md` and `examples/` for adoption in a few lines.

#![warn(missing_docs)]
#![allow(
    clippy::mutable_key_type,
    reason = "InputMethod (a gluon Ref proxy) hashes by its stable ref identity; molecules keys its InputQueue map the same way"
)]

pub mod adapter;
pub mod element;
pub mod observer;
pub mod profile;
pub mod recognizer;
pub mod scope;
pub mod up;

/// Names of the gestures the profile defines. Use these instead of string literals: a
/// misspelled name would otherwise never fire (the element also logs an error for one).
pub mod gestures {
    /// Thumb and index tip close (a "click"). Completes once per pinch; rearms after release.
    pub const INDEX_PINCH: &str = "index_pinch";
    /// Palm facing up (against gravity where the stage is known) for the profile's hold time.
    pub const PALM_UP_HOLD: &str = "palm_up_hold";

    /// Every gesture name the current profile definitions know.
    pub fn known() -> Vec<String> {
        hand_gestures::Profile::starter()
            .gestures()
            .iter()
            .map(|(_, g)| g.name.clone())
            .collect()
    }

    /// `Ok` if `name` is a known gesture, else an error naming the known ones.
    pub fn check(name: &str) -> Result<(), String> {
        let known = known();
        if known.iter().any(|k| k == name) {
            Ok(())
        } else {
            Err(format!(
                "unknown gesture '{name}'; known gestures: {}",
                known.join(", ")
            ))
        }
    }
}

pub use element::{Gesture, GestureFrame};
pub use hand_gestures;
pub use observer::GestureObserver;
pub use profile::ProfileStatus;
pub use recognizer::{GestureRecognizer, RecognizerCore, RecognizerUpdate};
pub use scope::{OBSERVER_INTERFACE, Scope, UNRANKED};
pub use up::UpTracker;
