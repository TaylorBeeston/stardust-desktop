//! The live ray-mode switch: one word in a small file, read by the running app.
//!
//! Taylor asked for both ray origins with a live switch (profile setting or a wrist/keyboard
//! toggle). The shared gesture profile is lab-written and hash-checked, so the mode lives in
//! its own file instead: `hand-ray mode toggle` can be bound to any key. Absent or unreadable
//! file → the default, shoulder-through-pinch.

use std::path::{Path, PathBuf};

pub const APP_ID: &str = "io.github.TaylorBeeston.HandRay";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RayMode {
    /// From an estimated shoulder through the pinch point (Quest style). Default.
    #[default]
    ShoulderPinch,
    /// Out of the palm, along the palm normal (today's palm-reach ray).
    Palm,
}

impl RayMode {
    pub fn as_str(self) -> &'static str {
        match self {
            RayMode::ShoulderPinch => "shoulder",
            RayMode::Palm => "palm",
        }
    }
    pub fn parse(s: &str) -> Option<RayMode> {
        match s.trim() {
            "shoulder" | "shoulder-pinch" => Some(RayMode::ShoulderPinch),
            "palm" => Some(RayMode::Palm),
            _ => None,
        }
    }
    pub fn toggled(self) -> RayMode {
        match self {
            RayMode::ShoulderPinch => RayMode::Palm,
            RayMode::Palm => RayMode::ShoulderPinch,
        }
    }
}

/// `HAND_RAY_MODE_FILE`, else `$XDG_CONFIG_HOME/<APP_ID>/mode` (else `~/.config/...`).
pub fn mode_path() -> PathBuf {
    if let Some(p) = std::env::var_os("HAND_RAY_MODE_FILE") {
        return p.into();
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    base.join(APP_ID).join("mode")
}

/// The mode in `path`: (mode, whether the file named one).
pub fn read_mode(path: &Path) -> (RayMode, bool) {
    match std::fs::read_to_string(path)
        .ok()
        .and_then(|s| RayMode::parse(&s))
    {
        Some(m) => (m, true),
        None => (RayMode::default(), false),
    }
}

/// Atomically replace the mode file (tmp + rename).
pub fn write_mode(path: &Path, mode: RayMode) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, format!("{}\n", mode.as_str()))?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_toggle_and_round_trip() {
        assert_eq!(RayMode::parse(" palm\n"), Some(RayMode::Palm));
        assert_eq!(RayMode::parse("shoulder"), Some(RayMode::ShoulderPinch));
        assert_eq!(RayMode::parse("nonsense"), None);
        assert_eq!(RayMode::default().toggled(), RayMode::Palm);
        let dir = std::env::temp_dir().join(format!("hand-ray-mode-{}", std::process::id()));
        let p = dir.join("mode");
        assert_eq!(read_mode(&p), (RayMode::ShoulderPinch, false));
        write_mode(&p, RayMode::Palm).unwrap();
        assert_eq!(read_mode(&p), (RayMode::Palm, true));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
