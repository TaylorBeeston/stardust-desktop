//! Labels and splits. Both are append-only revision logs that reference raw takes; neither
//! rewrites raw data. Only human-confirmed labels enter a frozen dataset, and every take
//! descending from one raw lineage root must sit in one partition.

use crate::hash::content_hash;
use crate::take::{Partition, PromptCondition, TakeHeader};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AnnotationOrigin {
    UserConfirmed { annotator: String },
    PromptSuggested,
    ModelSuggested { profile_hash: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IntendedClass {
    /// `count` intended episodes of `gesture` in the take.
    Gesture { gesture: String, count: u32 },
    /// No intended gesture (rest, near-miss confuser, ordinary work…).
    Negative { description: String },
    /// Not usable, with reason (tracking failure, discomfort, wrong take…).
    Exclude { reason: String },
}

/// Take-level label. Interval labels are a later extension; take-level counts avoid
/// pretending start/stop prompts are precise boundaries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Annotation {
    pub take_id: String,
    pub revision: u32,
    pub intended: IntendedClass,
    pub origin: AnnotationOrigin,
    pub prompt: PromptCondition,
    pub reason: String,
    /// Optional time ranges within the take. When present (and confirmed) they replace the
    /// take-level count: each range is one intended episode, time outside is negative.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub intervals: Vec<IntervalLabel>,
}

/// One intended episode, `[start_ns, end_ns)` in the take's own data time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntervalLabel {
    pub start_ns: u64,
    pub end_ns: u64,
    pub gesture: String,
}
impl IntervalLabel {
    pub fn contains(&self, t: u64) -> bool {
        self.start_ns <= t && t < self.end_ns
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assignment {
    pub take_id: String,
    pub revision: u32,
    pub partition: Partition,
    pub lineage_root: String,
    pub reason: String,
}

fn log_dir(data: &Path, kind: &str, take: &str) -> PathBuf {
    data.join(kind).join(take)
}

fn append<T: Serialize>(
    data: &Path,
    kind: &str,
    take: &str,
    rev: u32,
    v: &T,
) -> std::io::Result<()> {
    let dir = log_dir(data, kind, take);
    fs::create_dir_all(&dir)?;
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(format!("{rev:06}.json")))?;
    f.write_all(serde_json::to_string_pretty(v)?.as_bytes())?;
    f.sync_all()
}

fn revisions<T: for<'a> Deserialize<'a>>(data: &Path, kind: &str, take: &str) -> Vec<T> {
    let mut files: Vec<PathBuf> = fs::read_dir(log_dir(data, kind, take))
        .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    files.sort();
    files
        .iter()
        .filter_map(|p| serde_json::from_str(&fs::read_to_string(p).ok()?).ok())
        .collect()
}

pub fn annotations(data: &Path, take: &str) -> Vec<Annotation> {
    revisions(data, "annotations", take)
}
pub fn latest_annotation(data: &Path, take: &str) -> Option<Annotation> {
    annotations(data, take).pop()
}
pub fn add_annotation(
    data: &Path,
    take: &str,
    intended: IntendedClass,
    origin: AnnotationOrigin,
    prompt: PromptCondition,
    reason: &str,
) -> std::io::Result<Annotation> {
    add_annotation_with_intervals(data, take, intended, origin, prompt, reason, vec![])
}
pub fn add_annotation_with_intervals(
    data: &Path,
    take: &str,
    intended: IntendedClass,
    origin: AnnotationOrigin,
    prompt: PromptCondition,
    reason: &str,
    intervals: Vec<IntervalLabel>,
) -> std::io::Result<Annotation> {
    let rev = annotations(data, take)
        .last()
        .map(|a| a.revision + 1)
        .unwrap_or(1);
    let a = Annotation {
        take_id: take.into(),
        revision: rev,
        intended,
        origin,
        prompt,
        reason: reason.into(),
        intervals,
    };
    append(data, "annotations", take, rev, &a)?;
    Ok(a)
}

pub fn latest_assignment(data: &Path, take: &str) -> Option<Assignment> {
    revisions::<Assignment>(data, "assignments", take).pop()
}
pub fn assign(
    data: &Path,
    take: &str,
    partition: Partition,
    lineage_root: &str,
    reason: &str,
) -> std::io::Result<Assignment> {
    let rev = revisions::<Assignment>(data, "assignments", take)
        .last()
        .map(|a| a.revision + 1)
        .unwrap_or(1);
    let a = Assignment {
        take_id: take.into(),
        revision: rev,
        partition,
        lineage_root: lineage_root.into(),
        reason: reason.into(),
    };
    append(data, "assignments", take, rev, &a)?;
    Ok(a)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub take_id: String,
    pub partition: Partition,
    pub lineage_root: String,
    pub inputs_hash: String,
    pub annotation_revision: u32,
    pub intended: IntendedClass,
    pub prompt: PromptCondition,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub intervals: Vec<IntervalLabel>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DatasetManifest {
    pub entries: Vec<ManifestEntry>,
    /// Takes left out and why (unconfirmed label, excluded, unassigned).
    pub left_out: Vec<(String, String)>,
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DatasetError {
    /// Descendants of one raw lineage were assigned to different partitions.
    LineageLeak {
        lineage_root: String,
        partitions: Vec<Partition>,
    },
}

/// Immutable snapshot; only constructible via [`freeze`].
#[derive(Clone, Debug)]
pub struct FrozenDataset {
    manifest: DatasetManifest,
}
impl FrozenDataset {
    pub fn manifest(&self) -> &DatasetManifest {
        &self.manifest
    }
    pub fn entries(&self, p: Partition) -> impl Iterator<Item = &ManifestEntry> {
        self.manifest
            .entries
            .iter()
            .filter(move |e| e.partition == p)
    }
}

/// `takes`: (header, inputs_hash) for every sealed take.
pub fn freeze(data: &Path, takes: &[(TakeHeader, String)]) -> Result<FrozenDataset, DatasetError> {
    let mut entries = Vec::new();
    let mut left_out = Vec::new();
    let mut by_root: BTreeMap<String, Vec<Partition>> = BTreeMap::new();
    for (h, inputs_hash) in takes {
        let Some(asg) = latest_assignment(data, &h.take_id) else {
            left_out.push((h.take_id.clone(), "no partition assignment".into()));
            continue;
        };
        by_root
            .entry(h.lineage_root.clone())
            .or_default()
            .push(asg.partition.clone());
        let Some(ann) = latest_annotation(data, &h.take_id) else {
            left_out.push((h.take_id.clone(), "no label".into()));
            continue;
        };
        if !matches!(ann.origin, AnnotationOrigin::UserConfirmed { .. }) {
            left_out.push((h.take_id.clone(), "label not confirmed by a person".into()));
            continue;
        }
        if let IntendedClass::Exclude { reason } = &ann.intended {
            left_out.push((h.take_id.clone(), format!("excluded: {reason}")));
            continue;
        }
        entries.push(ManifestEntry {
            take_id: h.take_id.clone(),
            partition: asg.partition,
            lineage_root: h.lineage_root.clone(),
            inputs_hash: inputs_hash.clone(),
            annotation_revision: ann.revision,
            intended: ann.intended,
            prompt: ann.prompt,
            intervals: ann.intervals,
        });
    }
    for (root, parts) in by_root {
        let first = &parts[0];
        if parts.iter().any(|p| p != first) {
            let mut ps = parts.clone();
            ps.dedup();
            return Err(DatasetError::LineageLeak {
                lineage_root: root,
                partitions: ps,
            });
        }
    }
    entries.sort_by(|a, b| a.take_id.cmp(&b.take_id));
    let body = serde_json::to_vec(&(&entries, &left_out)).expect("serialize manifest");
    let hash = content_hash(&body);
    Ok(FrozenDataset {
        manifest: DatasetManifest {
            entries,
            left_out,
            hash,
        },
    })
}
