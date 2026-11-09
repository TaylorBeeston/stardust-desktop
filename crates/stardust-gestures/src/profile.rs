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
//! Reader rules:
//! * missing ACTIVE → starter profile;
//! * unreadable, truncated, newer-format, unknown-schema or hash-mismatched files → keep the
//!   current profile, report [`ProfileStatus::Error`] and log one `WARN` per distinct failure;
//! * a revision validated for an incompatible source → starter, reported.
//!
//! Writer rules: replace mutable files with [`write_atomic`] and create immutable revisions
//! with [`write_new_atomic`]; both are safe against concurrent writers and crashes.

use hand_gestures::{ParameterId, Profile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// App id whose XDG data directory holds the profile (the Gesture Lab's).
pub const APP_DATA_ID: &str = "io.github.TaylorBeeston.GestureLab";
/// The only user key used today (one person per machine).
pub const DEFAULT_USER: &str = "local-user";
/// Schema tag of a revision file (`revisions/NNNNNN.json`).
pub const PROFILE_SCHEMA: &str = "gesture-lab-profile-revision-v1";
/// Schema tag of the `ACTIVE` file.
pub const ACTIVATION_SCHEMA: &str = "stardust-gestures-activation-v1";
/// Accept `<prefix>-vN` when N is at most the version in `expected` (each schema constant
/// carries its own newest supported version, so the two formats can move independently);
/// explain anything else.
pub fn check_schema(found: &str, expected: &str) -> Result<(), String> {
    let (prefix, supported) = expected
        .rsplit_once("-v")
        .and_then(|(p, v)| Some((p, v.parse::<u32>().ok()?)))
        .expect("schema constants end in -vN");
    let Some((p, v)) = found.rsplit_once("-v") else {
        return Err(format!("unrecognised schema '{found}'"));
    };
    if p != prefix {
        return Err(format!(
            "unrecognised schema '{found}' (expected {prefix}-vN)"
        ));
    }
    match v.parse::<u32>() {
        Ok(n) if n <= supported => Ok(()),
        Ok(n) => Err(format!(
            "written by a newer format (v{n}); this build understands up to v{supported}"
        )),
        Err(_) => Err(format!("unrecognised schema version in '{found}'")),
    }
}

fn unique_tmp(path: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let name = format!(
        ".{}.{}.{}.{}.tmp",
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed),
        nanos
    );
    path.with_file_name(name)
}

fn write_tmp(path: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write;
    let tmp = unique_tmp(path);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(tmp)
}

fn sync_dir(path: &Path) {
    if let Some(dir) = path.parent()
        && let Ok(d) = std::fs::File::open(dir)
    {
        let _ = d.sync_all();
    }
}

/// Replace `path` atomically: readers see the old or the new complete file, never a mix.
/// Each writer uses its own temp file, so concurrent writers cannot corrupt each other
/// (last rename wins).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = write_tmp(path, bytes)?;
    let r = std::fs::rename(&tmp, path);
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r?;
    sync_dir(path);
    Ok(())
}

/// Create an immutable file atomically and only if it does not exist (`AlreadyExists`
/// otherwise): the complete file appears at once via a hard link, never partially.
pub fn write_new_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = write_tmp(path, bytes)?;
    let r = std::fs::hard_link(&tmp, path);
    let _ = std::fs::remove_file(&tmp);
    r?;
    sync_dir(path);
    Ok(())
}

/// Lab data root: `GESTURE_LAB_DATA_DIR`, else `$XDG_DATA_HOME/<APP_DATA_ID>`.
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("GESTURE_LAB_DATA_DIR") {
        return d.into();
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
        });
    base.join(APP_DATA_ID)
}

/// The one place that maps a data root + user to the profile directory.
pub fn profile_dir_in(data: &Path, user: &str) -> PathBuf {
    data.join("profiles").join(user)
}

/// Profile directory consumers read: `STARDUST_GESTURES_PROFILE_DIR`, else the lab default.
pub fn profile_dir() -> PathBuf {
    std::env::var_os("STARDUST_GESTURES_PROFILE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| profile_dir_in(&data_dir(), DEFAULT_USER))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
/// A fact about a hand source that may be unknown. Unknown is never guessed.
pub enum Metadata {
    /// The source reported this value.
    Reported(String),
    /// The source could have reported it but did not.
    Unavailable,
    /// The question does not apply to this source.
    NotApplicable,
}

/// What we can say about a hand source. Unknown stays unknown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFingerprint {
    /// How hands reach the recognizer (e.g. `suis-hand-via-inputqueue`).
    pub source_family: String,
    /// The input method's self-declaration (datamap `source`), Unavailable if it gives none.
    /// A SYNTHETIC simulator declares itself here, so its data can never pass as a real hand.
    pub declared_source: Metadata,
    /// Tracking hardware model, if reported.
    pub hardware_model: Metadata,
    /// Tracking runtime (e.g. an OpenXR runtime), if reported.
    pub tracker_runtime: Metadata,
    /// Tracker firmware, if reported.
    pub firmware: Metadata,
    /// Build of the adapter that turned SUIS data into samples.
    pub adapter_build: String,
    /// Joint naming/order the adapter produces.
    pub joint_schema: String,
    /// Units and meaning of measured values (e.g. metres).
    pub metric_semantics: Vec<String>,
    /// Coordinate frame and up convention of samples.
    pub coordinate_convention: String,
    /// What sample timestamps mean (clock basis).
    pub time_semantics: String,
    /// How the tracker is mounted relative to the head, if known.
    pub mount_alignment: Metadata,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// Whether a revision validated for one source may be used with another.
pub enum Compatibility {
    /// Identical fingerprints.
    Exact,
    /// Same observable semantics; only build/hardware metadata differ. Usable, reported.
    SameSemantics(Vec<&'static str>),
    /// Observable semantics differ (listed); the revision must not be used for this source.
    Unsupported(Vec<&'static str>),
}

/// Compare a profile's source requirements with what a consumer observes.
pub fn compatibility(required: &SourceFingerprint, observed: &SourceFingerprint) -> Compatibility {
    if required == observed {
        return Compatibility::Exact;
    }
    let mut semantic = Vec::new();
    if required.source_family != observed.source_family {
        semantic.push("source_family");
    }
    if required.declared_source != observed.declared_source {
        semantic.push("declared_source");
    }
    if required.joint_schema != observed.joint_schema {
        semantic.push("joint_schema");
    }
    if required.metric_semantics != observed.metric_semantics {
        semantic.push("metric_semantics");
    }
    if required.coordinate_convention != observed.coordinate_convention {
        semantic.push("coordinate_convention");
    }
    if required.time_semantics != observed.time_semantics {
        semantic.push("time_semantics");
    }
    if !semantic.is_empty() {
        return Compatibility::Unsupported(semantic);
    }
    let mut other = Vec::new();
    if required.adapter_build != observed.adapter_build {
        other.push("adapter_build");
    }
    if required.hardware_model != observed.hardware_model
        || required.tracker_runtime != observed.tracker_runtime
        || required.firmware != observed.firmware
    {
        other.push("hardware/runtime/firmware");
    }
    if required.mount_alignment != observed.mount_alignment {
        other.push("mount_alignment");
    }
    Compatibility::SameSemantics(other)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
/// How a revision came to exist.
pub enum RevisionKind {
    /// A fitted/dialled candidate that passed held-out validation.
    AcceptedCandidate {
        /// Hash of the validation report that accepted it.
        validation_report_hash: String,
        /// Hash of the dataset manifest it was validated on.
        manifest_hash: String,
    },
    /// A copy of an earlier accepted revision (undo is a restore; history is immutable).
    Restore {
        /// The revision whose values were restored.
        restored_from: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
/// One committed, immutable profile revision (`revisions/NNNNNN.json`).
pub struct RevisionRecord {
    /// [`PROFILE_SCHEMA`] or an older `-vN` of it.
    pub schema: String,
    /// Whose profile this is.
    #[serde(default)]
    pub user_key: String,
    /// Revision number (1-based; 0 means the starter profile and is never written).
    pub revision: u64,
    /// The HEAD this revision was committed on top of.
    #[serde(default)]
    pub parent: Option<u64>,
    /// Accepted candidate or restore.
    pub kind: RevisionKind,
    /// Commit time.
    #[serde(default)]
    pub created_unix_ms: u64,
    /// Parameter id → value; rebuilt and re-validated with [`rebuild`] on every load.
    pub values: BTreeMap<String, f64>,
    /// Hash of the rebuilt definition; a mismatch means the file was edited or corrupted.
    pub definition_hash: String,
    /// Feature algorithm version that produced the values.
    #[serde(default)]
    pub feature_version: String,
    /// Kernel engine version that validated the values.
    #[serde(default)]
    pub engine_version: String,
    /// Source this revision was validated for; other sources need revalidation.
    pub source_requirements: SourceFingerprint,
}

/// The single machine-wide "use this revision" record every consumer follows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Activation {
    /// [`ACTIVATION_SCHEMA`] or an older `-vN` of it.
    #[serde(default = "activation_schema")]
    pub schema: String,
    /// The revision to use.
    pub revision: u64,
    /// Must equal that revision's `definition_hash`, or the activation is refused.
    pub definition_hash: String,
    /// Activation time.
    #[serde(default)]
    pub activated_unix_ms: u64,
    /// Human-readable statement of who is affected.
    #[serde(default)]
    pub scope: String,
}
fn activation_schema() -> String {
    ACTIVATION_SCHEMA.into()
}

/// Rebuild a kernel profile from persisted values (ranges and constraints re-validated).
pub fn rebuild(values: &BTreeMap<String, f64>, revision: u64) -> Result<Profile, String> {
    let typed: BTreeMap<ParameterId, f64> = values
        .iter()
        .map(|(k, v)| (ParameterId(k.clone()), *v))
        .collect();
    Profile::from_values(revision, &typed).map_err(|e| e.to_string())
}

/// Path of revision `r` inside a profile directory.
pub fn revision_path(dir: &Path, r: u64) -> PathBuf {
    dir.join("revisions").join(format!("{r:06}.json"))
}

/// Read and fully verify one revision (schema, rebuild, definition hash).
pub fn load_revision(dir: &Path, r: u64) -> Result<(RevisionRecord, Profile), String> {
    let text =
        std::fs::read_to_string(revision_path(dir, r)).map_err(|e| format!("revision {r}: {e}"))?;
    let rec: RevisionRecord =
        serde_json::from_str(&text).map_err(|e| format!("revision {r}: {e}"))?;
    check_schema(&rec.schema, PROFILE_SCHEMA).map_err(|e| format!("revision {r}: {e}"))?;
    let p = rebuild(&rec.values, r)?;
    if p.definition_hash() != rec.definition_hash {
        return Err(format!(
            "revision {r}: stored hash {} != rebuilt {} (definitions/algorithm changed)",
            rec.definition_hash,
            p.definition_hash()
        ));
    }
    Ok((rec, p))
}

/// What a consumer is currently using and why.
#[derive(Clone, Debug, PartialEq)]
pub enum ProfileStatus {
    /// Using the built-in starter profile.
    Starter {
        /// Why (e.g. "nothing activated").
        reason: String,
    },
    /// Using an activated revision.
    Active {
        /// The revision in use.
        revision: u64,
        /// Its definition hash.
        definition_hash: String,
        /// Caveat, e.g. "source not observed yet" or "differs only in adapter_build".
        note: Option<String>,
    },
    /// An activated revision exists but was validated for a different source; using the
    /// starter profile instead.
    Incompatible {
        /// The refused revision.
        revision: u64,
        /// Which source semantics differ.
        reason: String,
    },
    /// The shared file could not be used; `keeping` describes the profile still in use.
    Error {
        /// What was wrong with the file.
        reason: String,
        /// The last good profile still in use (e.g. "rev 2").
        keeping: String,
    },
}
impl ProfileStatus {
    /// One line for status displays and logs.
    pub fn short(&self) -> String {
        match self {
            ProfileStatus::Starter { reason } => format!("starter ({reason})"),
            ProfileStatus::Active { revision, note, .. } => format!(
                "rev {revision}{}",
                note.as_ref().map(|n| format!(" ({n})")).unwrap_or_default()
            ),
            ProfileStatus::Incompatible { revision, reason } => {
                format!("starter: rev {revision} incompatible ({reason})")
            }
            ProfileStatus::Error { reason, keeping } => {
                format!("error: {reason}; keeping {keeping}")
            }
        }
    }
}

/// A verified activation ready to apply.
#[derive(Clone, Debug)]
pub struct ActiveRevision {
    /// The revision file as read.
    pub record: RevisionRecord,
    /// The kernel profile rebuilt from it (hash-checked).
    pub profile: Profile,
}

/// Result of a [`SharedProfile`] check that saw a change.
#[derive(Clone, Debug)]
pub enum SharedUpdate {
    /// Nothing is activated (or the activation was withdrawn).
    Starter,
    /// A verified revision is activated (boxed: rare and much larger than the others).
    Activated(Box<ActiveRevision>),
    /// The file changed but cannot be used; keep the current profile.
    Unusable(String),
}

/// Read-only watcher of `ACTIVE`. Content-compared, rate-limited polling.
pub struct SharedProfile {
    dir: PathBuf,
    last: Option<Option<Vec<u8>>>,
    /// Reason the current bytes were unusable; while set, unchanged bytes are re-checked
    /// (e.g. ACTIVE written before its revision file) without repeating the same report.
    failing: Option<String>,
    last_poll: Option<Instant>,
    /// Minimum time between reads in [`SharedProfile::poll`] (default 500 ms).
    pub interval: Duration,
}
impl SharedProfile {
    /// Watch `dir/ACTIVE` (see [`profile_dir`]). Nothing is read until the first check.
    pub fn new(dir: PathBuf) -> Self {
        SharedProfile {
            dir,
            last: None,
            failing: None,
            last_poll: None,
            interval: Duration::from_millis(500),
        }
    }
    /// The watched profile directory.
    pub fn dir(&self) -> &Path {
        &self.dir
    }
    /// Check now if the interval elapsed (or never polled). Returns an update only on change.
    pub fn poll(&mut self, now: Instant) -> Option<SharedUpdate> {
        if self
            .last_poll
            .is_some_and(|t| now.duration_since(t) < self.interval)
        {
            return None;
        }
        self.last_poll = Some(now);
        self.check()
    }
    /// Unconditional check (still change-detected). After an unusable result the same bytes
    /// are re-evaluated on every check; an identical failure is reported only once.
    pub fn check(&mut self) -> Option<SharedUpdate> {
        let bytes = std::fs::read(self.dir.join("ACTIVE")).ok();
        let unchanged = self.last.as_ref() == Some(&bytes);
        if unchanged && self.failing.is_none() {
            return None;
        }
        self.last = Some(bytes.clone());
        let update = Self::evaluate(&self.dir, bytes);
        match &update {
            SharedUpdate::Unusable(reason) => {
                if unchanged && self.failing.as_deref() == Some(reason.as_str()) {
                    return None;
                }
                self.failing = Some(reason.clone());
            }
            _ => self.failing = None,
        }
        Some(update)
    }

    fn evaluate(dir: &Path, bytes: Option<Vec<u8>>) -> SharedUpdate {
        let Some(bytes) = bytes else {
            return SharedUpdate::Starter;
        };
        let act: Activation = match serde_json::from_slice(&bytes) {
            Ok(a) => a,
            Err(e) => return SharedUpdate::Unusable(format!("ACTIVE unreadable: {e}")),
        };
        if let Err(e) = check_schema(&act.schema, ACTIVATION_SCHEMA) {
            return SharedUpdate::Unusable(format!("ACTIVE {e}"));
        }
        match load_revision(dir, act.revision) {
            Ok((record, profile)) => {
                if record.definition_hash != act.definition_hash {
                    return SharedUpdate::Unusable(format!(
                        "ACTIVE hash {} != revision {} hash {}",
                        act.definition_hash, act.revision, record.definition_hash
                    ));
                }
                SharedUpdate::Activated(Box::new(ActiveRevision { record, profile }))
            }
            Err(e) => SharedUpdate::Unusable(e),
        }
    }
}
