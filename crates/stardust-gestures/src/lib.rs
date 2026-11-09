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
//! captures input.

pub mod adapter;
pub mod element;
pub mod observer;
pub mod profile;
pub mod recognizer;
pub mod scope;
pub mod up;

pub use element::{Gesture, GestureFrame};
pub use hand_gestures;
pub use observer::GestureObserver;
pub use profile::ProfileStatus;
pub use recognizer::{GestureRecognizer, RecognizerCore, RecognizerUpdate};
pub use scope::{Scope, OBSERVER_INTERFACE, UNRANKED};
pub use up::UpTracker;
