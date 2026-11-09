//! Gesture Lab domain (io.github.TaylorBeeston.GestureLab). Renderer-free and testable:
//! raw takes, labels and split lineage, bounded fitting, held-out validation, versioned
//! profiles and replay. The Stardust UI and the SUIS adapter live in the binary.
//!
//! Nothing here sends actions, captures input or touches other applications.

pub mod codec;
pub mod dataset;
pub mod fit;
pub mod guidance;
pub mod hash;
pub mod manage;
pub mod ranges;
pub mod replay;
pub mod script;
pub mod session;
pub mod store;
pub mod take;
pub mod validate;

pub const APP_ID: &str = stardust_gestures::profile::APP_DATA_ID;

/// Data root: `GESTURE_LAB_DATA_DIR` if set, else `$XDG_DATA_HOME/<APP_ID>` (local only).
/// Defined once in the add-on so the lab's writer and every consumer agree on the path.
pub use stardust_gestures::profile::data_dir;
