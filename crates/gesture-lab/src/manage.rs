//! Take management beyond labelling: export (copy out, verified) and delete (really remove
//! an unused take). Exclusion stays an annotation (`CalibrationSession::exclude_last`).
//!
//! A take named by any fit or validation report is evidence behind a decision already made,
//! so it can't be deleted (exclude it instead); history stays auditable.

use crate::take;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The per-take folders a take's data lives in.
const PER_TAKE_DIRS: &[&str] = &["takes", "annotations", "assignments"];

/// Report files (fit-*.json, validation-*.json) that name `take_id`.
pub fn references(data: &Path, take_id: &str) -> Vec<String> {
    let quoted = format!("\"{take_id}");
    let mut out: Vec<String> = std::fs::read_dir(data.join("reports"))
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| std::fs::read_to_string(p).is_ok_and(|t| t.contains(&quoted)))
                .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeleteError {
    NoSuchTake(String),
    /// Used by these reports; exclude it instead.
    Referenced(Vec<String>),
    Io(String),
}

/// Remove a take, its labels and its partition assignment for good. Refused while any report
/// names it.
pub fn delete_take(data: &Path, take_id: &str) -> Result<(), DeleteError> {
    if !take::list_takes(data).iter().any(|t| t == take_id)
        || take_id.contains('/')
        || take_id.contains("..")
    {
        return Err(DeleteError::NoSuchTake(take_id.into()));
    }
    let refs = references(data, take_id);
    if !refs.is_empty() {
        return Err(DeleteError::Referenced(refs));
    }
    // the seal goes first: an interrupted delete leaves an unsealed take, which listing ignores
    let dir = take::takes_dir(data).join(take_id);
    std::fs::remove_file(dir.join("seal.json")).map_err(|e| DeleteError::Io(e.to_string()))?;
    for sub in PER_TAKE_DIRS {
        let p = data.join(sub).join(take_id);
        if p.exists() {
            std::fs::remove_dir_all(&p)
                .map_err(|e| DeleteError::Io(format!("{}: {e}", p.display())))?;
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportedTake {
    pub take_id: String,
    pub inputs_hash: String,
    pub declared_source: String,
    pub latest_label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportManifest {
    pub schema: String,
    pub created_unix_ms: u64,
    pub takes: Vec<ExportedTake>,
    pub note: String,
}

/// Copy every sealed take (with its labels and assignments) to `dest` (a new directory) and
/// write `export.json`. Each exported take is loaded back (hashes re-checked) before success.
pub fn export_takes(data: &Path, dest: &Path) -> Result<ExportManifest, String> {
    if dest.exists() {
        return Err(format!("{} already exists", dest.display()));
    }
    let ids = take::list_takes(data);
    let mut takes = Vec::new();
    for id in &ids {
        for sub in PER_TAKE_DIRS {
            let from = data.join(sub).join(id);
            if from.exists() {
                copy_dir(&from, &dest.join(sub).join(id)).map_err(|e| format!("{id}: {e}"))?;
            }
        }
        let t =
            take::load_take(dest, id).map_err(|e| format!("exported {id} does not verify: {e}"))?;
        takes.push(ExportedTake {
            take_id: id.clone(),
            inputs_hash: t.seal.inputs_hash.clone(),
            declared_source: format!("{:?}", t.header.source.declared_source),
            latest_label: crate::dataset::latest_annotation(dest, id)
                .map(|a| format!("{:?}", a.intended)),
        });
    }
    let manifest = ExportManifest {
        schema: "gesture-lab-takes-export-v1".into(),
        created_unix_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
        takes,
        note: "raw hand recordings: personal data; nothing here was uploaded".into(),
    };
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    stardust_gestures::profile::write_new_atomic(
        &dest.join("export.json"),
        serde_json::to_string_pretty(&manifest)
            .map_err(|e| e.to_string())?
            .as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    Ok(manifest)
}

/// Where the lab puts an export made now.
pub fn export_dir(data: &Path, stamp: &str) -> PathBuf {
    data.join("exports").join(stamp)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let p = e.path();
        if e.file_type()?.is_dir() {
            copy_dir(&p, &to.join(e.file_name()))?;
        } else {
            std::fs::copy(&p, to.join(e.file_name()))?;
        }
    }
    Ok(())
}
