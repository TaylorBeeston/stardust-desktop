//! The shared, versioned on-disk gesture profile. The Gesture Lab is its only writer; every
//! element/recognizer is a read-only consumer that hot-reloads it. No daemon.
//!
//! Layout (under [`profile_dir`]):
//! ```text
//! revisions/NNNNNN.json   immutable RevisionRecord per committed revision
//! HEAD                    {"revision": N}  newest committed (not necessarily active)
//! ACTIVE                  Activation       what every consumer should use
//! draft.json              lab-private draft values (consumers ignore it)
//! ```
//! Reader rules: missing ACTIVE → starter profile; unreadable/unknown-schema/hash-mismatch →
//! keep the current profile and report an error; an incompatible source → starter, reported.

use hand_gestures::{ParameterId, Profile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const APP_DATA_ID: &str = "io.github.TaylorBeeston.GestureLab";
pub const DEFAULT_USER: &str = "local-user";
pub const PROFILE_SCHEMA: &str = "gesture-lab-profile-revision-v1";
pub const ACTIVATION_SCHEMA: &str = "stardust-gestures-activation-v1";

/// Lab data root: `GESTURE_LAB_DATA_DIR`, else `$XDG_DATA_HOME/<APP_DATA_ID>`.
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("GESTURE_LAB_DATA_DIR") {
        return d.into();
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    base.join(APP_DATA_ID)
}

/// The one place that maps a data root + user to the profile directory.
pub fn profile_dir_in(data: &Path, user: &str) -> PathBuf {
    data.join("profiles").join(user)
}

/// Profile directory consumers read: `STARDUST_GESTURES_PROFILE_DIR`, else the lab default.
pub fn profile_dir() -> PathBuf {
    std::env::var_os("STARDUST_GESTURES_PROFILE_DIR").map(PathBuf::from).unwrap_or_else(|| profile_dir_in(&data_dir(), DEFAULT_USER))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Metadata {
    Reported(String),
    Unavailable,
    NotApplicable,
}

/// What we can say about a hand source. Unknown stays unknown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFingerprint {
    pub source_family: String,
    /// The input method's self-declaration (datamap `source`), Unavailable if it gives none.
    /// A SYNTHETIC simulator declares itself here, so its data can never pass as a real hand.
    pub declared_source: Metadata,
    pub hardware_model: Metadata,
    pub tracker_runtime: Metadata,
    pub firmware: Metadata,
    pub adapter_build: String,
    pub joint_schema: String,
    pub metric_semantics: Vec<String>,
    pub coordinate_convention: String,
    pub time_semantics: String,
    pub mount_alignment: Metadata,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Compatibility {
    Exact,
    /// Same observable semantics; only build/hardware metadata differ. Usable, reported.
    SameSemantics(Vec<&'static str>),
    Unsupported(Vec<&'static str>),
}

/// Compare a profile's source requirements with what a consumer observes.
pub fn compatibility(required: &SourceFingerprint, observed: &SourceFingerprint) -> Compatibility {
    if required == observed {
        return Compatibility::Exact;
    }
    let mut semantic = Vec::new();
    if required.source_family != observed.source_family { semantic.push("source_family"); }
    if required.declared_source != observed.declared_source { semantic.push("declared_source"); }
    if required.joint_schema != observed.joint_schema { semantic.push("joint_schema"); }
    if required.metric_semantics != observed.metric_semantics { semantic.push("metric_semantics"); }
    if required.coordinate_convention != observed.coordinate_convention { semantic.push("coordinate_convention"); }
    if required.time_semantics != observed.time_semantics { semantic.push("time_semantics"); }
    if !semantic.is_empty() {
        return Compatibility::Unsupported(semantic);
    }
    let mut other = Vec::new();
    if required.adapter_build != observed.adapter_build { other.push("adapter_build"); }
    if required.hardware_model != observed.hardware_model || required.tracker_runtime != observed.tracker_runtime || required.firmware != observed.firmware {
        other.push("hardware/runtime/firmware");
    }
    if required.mount_alignment != observed.mount_alignment { other.push("mount_alignment"); }
    Compatibility::SameSemantics(other)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RevisionKind {
    AcceptedCandidate { validation_report_hash: String, manifest_hash: String },
    Restore { restored_from: u64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RevisionRecord {
    pub schema: String,
    pub user_key: String,
    pub revision: u64,
    pub parent: Option<u64>,
    pub kind: RevisionKind,
    pub created_unix_ms: u64,
    pub values: BTreeMap<String, f64>,
    pub definition_hash: String,
    pub feature_version: String,
    pub engine_version: String,
    /// Source this revision was validated for; other sources need revalidation.
    pub source_requirements: SourceFingerprint,
}

/// The single machine-wide "use this revision" record every consumer follows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Activation {
    #[serde(default = "activation_schema")]
    pub schema: String,
    pub revision: u64,
    pub definition_hash: String,
    pub activated_unix_ms: u64,
    pub scope: String,
}
fn activation_schema() -> String {
    ACTIVATION_SCHEMA.into()
}

/// Rebuild a kernel profile from persisted values (ranges and constraints re-validated).
pub fn rebuild(values: &BTreeMap<String, f64>, revision: u64) -> Result<Profile, String> {
    let typed: BTreeMap<ParameterId, f64> = values.iter().map(|(k, v)| (ParameterId(k.clone()), *v)).collect();
    Profile::from_values(revision, &typed).map_err(|e| e.to_string())
}

pub fn revision_path(dir: &Path, r: u64) -> PathBuf {
    dir.join("revisions").join(format!("{r:06}.json"))
}

/// Read and fully verify one revision (schema, rebuild, definition hash).
pub fn load_revision(dir: &Path, r: u64) -> Result<(RevisionRecord, Profile), String> {
    let text = std::fs::read_to_string(revision_path(dir, r)).map_err(|e| format!("revision {r}: {e}"))?;
    let rec: RevisionRecord = serde_json::from_str(&text).map_err(|e| format!("revision {r}: {e}"))?;
    if rec.schema != PROFILE_SCHEMA {
        return Err(format!("revision {r}: unknown schema {}", rec.schema));
    }
    let p = rebuild(&rec.values, r)?;
    if p.definition_hash() != rec.definition_hash {
        return Err(format!("revision {r}: stored hash {} != rebuilt {} (definitions/algorithm changed)", rec.definition_hash, p.definition_hash()));
    }
    Ok((rec, p))
}

/// What a consumer is currently using and why.
#[derive(Clone, Debug, PartialEq)]
pub enum ProfileStatus {
    Starter { reason: String },
    Active { revision: u64, definition_hash: String, note: Option<String> },
    Incompatible { revision: u64, reason: String },
    /// The shared file could not be used; `keeping` describes the profile still in use.
    Error { reason: String, keeping: String },
}
impl ProfileStatus {
    pub fn short(&self) -> String {
        match self {
            ProfileStatus::Starter { reason } => format!("starter ({reason})"),
            ProfileStatus::Active { revision, note, .. } => format!("rev {revision}{}", note.as_ref().map(|n| format!(" ({n})")).unwrap_or_default()),
            ProfileStatus::Incompatible { revision, reason } => format!("starter: rev {revision} incompatible ({reason})"),
            ProfileStatus::Error { reason, keeping } => format!("error: {reason}; keeping {keeping}"),
        }
    }
}

/// A verified activation ready to apply.
#[derive(Clone, Debug)]
pub struct ActiveRevision {
    pub record: RevisionRecord,
    pub profile: Profile,
}

#[derive(Clone, Debug)]
pub enum SharedUpdate {
    /// Nothing is activated (or the activation was withdrawn).
    Starter,
    Activated(ActiveRevision),
    /// The file changed but cannot be used; keep the current profile.
    Unusable(String),
}

/// Read-only watcher of `ACTIVE`. Content-compared, rate-limited polling.
pub struct SharedProfile {
    dir: PathBuf,
    last: Option<Option<Vec<u8>>>,
    last_poll: Option<Instant>,
    pub interval: Duration,
}
impl SharedProfile {
    pub fn new(dir: PathBuf) -> Self {
        SharedProfile { dir, last: None, last_poll: None, interval: Duration::from_millis(500) }
    }
    pub fn dir(&self) -> &Path {
        &self.dir
    }
    /// Check now if the interval elapsed (or never polled). Returns an update only on change.
    pub fn poll(&mut self, now: Instant) -> Option<SharedUpdate> {
        if self.last_poll.is_some_and(|t| now.duration_since(t) < self.interval) {
            return None;
        }
        self.last_poll = Some(now);
        self.check()
    }
    /// Unconditional check (still change-detected).
    pub fn check(&mut self) -> Option<SharedUpdate> {
        let bytes = std::fs::read(self.dir.join("ACTIVE")).ok();
        if self.last.as_ref() == Some(&bytes) {
            return None;
        }
        self.last = Some(bytes.clone());
        let Some(bytes) = bytes else { return Some(SharedUpdate::Starter) };
        let act: Activation = match serde_json::from_slice(&bytes) {
            Ok(a) => a,
            Err(e) => return Some(SharedUpdate::Unusable(format!("ACTIVE unreadable: {e}"))),
        };
        if act.schema != ACTIVATION_SCHEMA {
            return Some(SharedUpdate::Unusable(format!("ACTIVE unknown schema {}", act.schema)));
        }
        match load_revision(&self.dir, act.revision) {
            Ok((record, profile)) => {
                if record.definition_hash != act.definition_hash {
                    return Some(SharedUpdate::Unusable(format!("ACTIVE hash {} != revision {} hash {}", act.definition_hash, act.revision, record.definition_hash)));
                }
                Some(SharedUpdate::Activated(ActiveRevision { record, profile }))
            }
            Err(e) => Some(SharedUpdate::Unusable(e)),
        }
    }
}
