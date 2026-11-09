//! ProfileStore: the ONLY writer of accepted profiles. Revisions are immutable files
//! (create_new); HEAD moves by atomic rename under a compare-and-swap revision check.
//! Undo = a new revision restoring an older one's values. Activation is a separate record
//! and never happens as a side effect of commit.

use crate::hash::content_hash;
use crate::take::SourceFingerprint;
use crate::validate::ValidatedCandidate;
use hand_gestures::{ENGINE_VERSION, FEATURE_ALGORITHM_VERSION, Profile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const PROFILE_SCHEMA: &str = "gesture-lab-profile-revision-v1";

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Head {
    revision: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Activation {
    pub revision: u64,
    pub definition_hash: String,
    pub activated_unix_ms: u64,
    pub scope: String,
}

#[derive(Debug, PartialEq)]
pub enum StoreError {
    RevisionConflict { expected: u64, actual: u64 },
    NoSuchRevision(u64),
    Io(String),
    Corrupt(String),
}
impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::RevisionConflict { expected, actual } => write!(f, "revision conflict: expected HEAD {expected}, found {actual}"),
            StoreError::NoSuchRevision(r) => write!(f, "no revision {r}"),
            StoreError::Io(e) => write!(f, "io: {e}"),
            StoreError::Corrupt(e) => write!(f, "corrupt store: {e}"),
        }
    }
}
fn io(e: impl std::fmt::Display) -> StoreError {
    StoreError::Io(e.to_string())
}

pub enum CommitRequest<'a> {
    Candidate(&'a ValidatedCandidate),
    RestoreAccepted(u64),
}

pub struct ProfileStore {
    root: PathBuf,
    user: String,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = OpenOptions::new().write(true).create(true).truncate(true).open(&tmp).map_err(io)?;
        f.write_all(bytes).map_err(io)?;
        f.sync_all().map_err(io)?;
    }
    fs::rename(&tmp, path).map_err(io)
}

impl ProfileStore {
    pub fn open(data: &Path, user: &str) -> Result<Self, StoreError> {
        let root = data.join("profiles").join(user);
        fs::create_dir_all(root.join("revisions")).map_err(io)?;
        Ok(ProfileStore { root, user: user.into() })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn head(&self) -> Result<u64, StoreError> {
        match fs::read_to_string(self.root.join("HEAD")) {
            Ok(s) => Ok(serde_json::from_str::<Head>(&s).map_err(|e| StoreError::Corrupt(e.to_string()))?.revision),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
            Err(e) => Err(io(e)),
        }
    }
    pub fn revision(&self, r: u64) -> Result<RevisionRecord, StoreError> {
        let p = self.root.join("revisions").join(format!("{r:06}.json"));
        let s = fs::read_to_string(&p).map_err(|_| StoreError::NoSuchRevision(r))?;
        serde_json::from_str(&s).map_err(|e| StoreError::Corrupt(e.to_string()))
    }
    pub fn history(&self) -> Result<Vec<RevisionRecord>, StoreError> {
        let mut v: Vec<PathBuf> = fs::read_dir(self.root.join("revisions")).map_err(io)?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        v.sort();
        v.iter().map(|p| serde_json::from_str(&fs::read_to_string(p).map_err(io)?).map_err(|e| StoreError::Corrupt(e.to_string()))).collect()
    }
    /// Head profile, or the starter profile when nothing was ever committed.
    pub fn load_head_profile(&self) -> Result<(Profile, u64), StoreError> {
        let h = self.head()?;
        if h == 0 {
            return Ok((Profile::starter(), 0));
        }
        let r = self.revision(h)?;
        let p = crate::replay::profile_of(&r.values, h).map_err(StoreError::Corrupt)?;
        if p.definition_hash() != r.definition_hash {
            return Err(StoreError::Corrupt(format!("revision {h} hash {} != rebuilt {}", r.definition_hash, p.definition_hash())));
        }
        Ok((p, h))
    }

    pub fn commit(&mut self, expected_head: u64, req: CommitRequest<'_>, source: &SourceFingerprint) -> Result<RevisionRecord, StoreError> {
        let actual = self.head()?;
        if actual != expected_head {
            return Err(StoreError::RevisionConflict { expected: expected_head, actual });
        }
        let next = actual + 1;
        let (values, kind, source_req) = match req {
            CommitRequest::Candidate(v) => {
                let report_bytes = serde_json::to_vec(v.report()).map_err(io)?;
                (
                    v.profile().values().iter().map(|(k, x)| (k.0.clone(), *x)).collect::<BTreeMap<_, _>>(),
                    RevisionKind::AcceptedCandidate { validation_report_hash: content_hash(&report_bytes), manifest_hash: v.report().manifest_hash.clone() },
                    source.clone(),
                )
            }
            CommitRequest::RestoreAccepted(r) => {
                let old = self.revision(r)?;
                (old.values, RevisionKind::Restore { restored_from: r }, old.source_requirements)
            }
        };
        let profile = crate::replay::profile_of(&values, next).map_err(StoreError::Corrupt)?;
        let rec = RevisionRecord {
            schema: PROFILE_SCHEMA.into(),
            user_key: self.user.clone(),
            revision: next,
            parent: (actual > 0).then_some(actual),
            kind,
            created_unix_ms: now_ms(),
            values,
            definition_hash: profile.definition_hash().into(),
            feature_version: FEATURE_ALGORITHM_VERSION.into(),
            engine_version: ENGINE_VERSION.into(),
            source_requirements: source_req,
        };
        let path = self.root.join("revisions").join(format!("{next:06}.json"));
        let mut f = OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists { StoreError::RevisionConflict { expected: expected_head, actual: next } } else { io(e) }
        })?;
        f.write_all(serde_json::to_string_pretty(&rec).map_err(io)?.as_bytes()).map_err(io)?;
        f.sync_all().map_err(io)?;
        // CAS again right before moving HEAD
        let again = self.head()?;
        if again != expected_head {
            return Err(StoreError::RevisionConflict { expected: expected_head, actual: again });
        }
        write_atomic(&self.root.join("HEAD"), serde_json::to_string(&Head { revision: next }).map_err(io)?.as_bytes())?;
        Ok(rec)
    }

    /// Undo = restore HEAD's parent as a NEW revision (history stays immutable).
    pub fn undo(&mut self, source: &SourceFingerprint) -> Result<RevisionRecord, StoreError> {
        let h = self.head()?;
        let cur = self.revision(h)?;
        let target = match cur.kind {
            RevisionKind::Restore { restored_from } => self.revision(restored_from)?.parent,
            RevisionKind::AcceptedCandidate { .. } => cur.parent,
        }
        .ok_or(StoreError::NoSuchRevision(0))?;
        self.commit(h, CommitRequest::RestoreAccepted(target), source)
    }

    pub fn save_draft(&self, values: &BTreeMap<String, f64>) -> Result<(), StoreError> {
        write_atomic(&self.root.join("draft.json"), serde_json::to_string_pretty(values).map_err(io)?.as_bytes())
    }
    pub fn load_draft(&self) -> Option<BTreeMap<String, f64>> {
        serde_json::from_str(&fs::read_to_string(self.root.join("draft.json")).ok()?).ok()
    }

    /// Explicit, separate activation record (scope: which consumer opted in).
    pub fn activate(&self, revision: u64, scope: &str) -> Result<Activation, StoreError> {
        let r = self.revision(revision)?;
        let a = Activation { revision, definition_hash: r.definition_hash, activated_unix_ms: now_ms(), scope: scope.into() };
        write_atomic(&self.root.join("ACTIVE"), serde_json::to_string_pretty(&a).map_err(io)?.as_bytes())?;
        Ok(a)
    }
    pub fn active(&self) -> Option<Activation> {
        serde_json::from_str(&fs::read_to_string(self.root.join("ACTIVE")).ok()?).ok()
    }
}
