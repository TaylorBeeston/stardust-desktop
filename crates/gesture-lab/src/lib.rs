//! Gesture Lab domain (io.github.TaylorBeeston.GestureLab). Renderer-free and testable:
//! raw takes, labels and split lineage, bounded fitting, held-out validation, versioned
//! profiles and replay. The Stardust UI and the SUIS adapter live in the binary.
//!
//! Nothing here sends actions, captures input or touches other applications.

pub mod codec;
pub mod dataset;
pub mod fit;
pub mod hash;
pub mod replay;
pub mod script;
pub mod session;
pub mod store;
pub mod take;
pub mod validate;

pub const APP_ID: &str = "io.github.TaylorBeeston.GestureLab";

/// Data root: `GESTURE_LAB_DATA_DIR` if set, else `$XDG_DATA_HOME/<APP_ID>` (local only).
pub fn data_dir() -> std::path::PathBuf {
    if let Some(d) = std::env::var_os("GESTURE_LAB_DATA_DIR") {
        return d.into();
    }
    let base = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| {
        std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
    });
    base.join(APP_ID)
}
