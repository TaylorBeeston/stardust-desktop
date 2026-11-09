//! Raw takes: explicit, local, append-only recordings of domain observations (never camera
//! imagery). A take is immutable once sealed; labels and splits live elsewhere.

use crate::codec::{self, EventDto, InputDto};
use crate::hash::content_hash;
use hand_gestures::{EngineInput, GestureEvent};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

pub const TAKE_SCHEMA: &str = "gesture-lab-take-v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Metadata {
    Reported(String),
    Unavailable,
    NotApplicable,
}

/// What we can say about the source. Unknown stays unknown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFingerprint {
    pub source_family: String,
    /// What the input method itself declared (datamap `source`), Unavailable if nothing.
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Partition {
    Fit,
    Development,
    SealedValidation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptCondition {
    NaturalNoCue,
    TextPrompt,
    ValidationNoCue,
    // Planned guidance conditions (not implemented in this slice; recorded so that assisted
    // and unassisted data can never silently mix once they exist).
    GenericGhost,
    PersonalGhost,
    FadedGhost,
}
impl PromptCondition {
    pub fn is_assisted(&self) -> bool {
        matches!(self, PromptCondition::GenericGhost | PromptCondition::PersonalGhost | PromptCondition::FadedGhost)
    }
}

/// What the person said they were about to do. A prompt, not a confirmed label.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakeIntent {
    /// gesture name (e.g. "index_pinch") or "none" for a negative take
    pub gesture: String,
    /// intended number of gesture episodes in the take (0 for negatives)
    pub expected_count: u32,
    /// free text: "natural pinch", "near-miss pinch", "rest", "typing", ...
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Consent {
    pub purpose: String,
    pub retention: String,
    pub camera_images: bool,
    pub upload: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TakeHeader {
    pub schema: String,
    pub take_id: String,
    pub session_id: String,
    pub user_key: String,
    /// wall-clock metadata only; never used by recognition
    pub created_unix_ms: u64,
    pub intent: TakeIntent,
    pub requested_partition: Partition,
    pub prompt: PromptCondition,
    pub consent: Consent,
    pub source: SourceFingerprint,
    /// Profile the live take engine used; replay rebuilds exactly this.
    pub profile_values: BTreeMap<String, f64>,
    pub profile_definition_hash: String,
    pub profile_revision: u64,
    pub feature_version: String,
    pub engine_version: String,
    /// Raw-take lineage root: derived takes keep their root so splits cannot leak.
    pub lineage_root: String,
    pub parent: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seal {
    pub n_inputs: u64,
    pub n_observed: u64,
    pub inputs_hash: String,
    pub live_events_hash: String,
    pub first_at_ns: Option<u64>,
    pub last_at_ns: Option<u64>,
    /// Sum of inter-observation intervals no longer than 150 ms (tracking-valid coverage).
    pub valid_observation_ms: f64,
}

#[derive(Clone, Debug)]
pub struct Take {
    pub header: TakeHeader,
    pub inputs: Vec<EngineInput>,
    pub live_events: Vec<EventDto>,
    pub seal: Seal,
}

pub fn takes_dir(data: &Path) -> PathBuf {
    data.join("takes")
}

/// Append-only writer. Header is written with create_new (never overwritten).
pub struct TakeWriter {
    dir: PathBuf,
    inputs: File,
    events: File,
    n_inputs: u64,
    n_observed: u64,
    first: Option<u64>,
    last_obs: Option<u64>,
    last: Option<u64>,
    valid_ns: u64,
    header: TakeHeader,
}

impl TakeWriter {
    pub fn create(data: &Path, header: TakeHeader) -> std::io::Result<TakeWriter> {
        let dir = takes_dir(data).join(&header.take_id);
        fs::create_dir_all(&dir)?;
        let mut h = OpenOptions::new().write(true).create_new(true).open(dir.join("header.json"))?;
        h.write_all(serde_json::to_string_pretty(&header)?.as_bytes())?;
        h.sync_all()?;
        let inputs = OpenOptions::new().append(true).create_new(true).open(dir.join("inputs.jsonl"))?;
        let events = OpenOptions::new().append(true).create_new(true).open(dir.join("live-events.jsonl"))?;
        Ok(TakeWriter { dir, inputs, events, n_inputs: 0, n_observed: 0, first: None, last_obs: None, last: None, valid_ns: 0, header })
    }
    pub fn header(&self) -> &TakeHeader {
        &self.header
    }
    pub fn push(&mut self, input: &EngineInput, live: &[GestureEvent]) -> std::io::Result<()> {
        let line = serde_json::to_string(&codec::input_to_dto(input))?;
        writeln!(self.inputs, "{line}")?;
        self.n_inputs += 1;
        let at = match input {
            EngineInput::Observed(s) => {
                self.n_observed += 1;
                let t = s.at().0;
                if let Some(prev) = self.last_obs {
                    let d = t.saturating_sub(prev);
                    if d <= 150_000_000 {
                        self.valid_ns += d;
                    }
                }
                self.last_obs = Some(t);
                t
            }
            EngineInput::Missing { at, .. } => {
                self.last_obs = None;
                at.0
            }
            EngineInput::Tick(at) => at.0,
            EngineInput::Discontinuity { at, .. } => at.0,
        };
        self.first.get_or_insert(at);
        self.last = Some(at);
        for e in live {
            writeln!(self.events, "{}", serde_json::to_string(&codec::event_to_dto(e))?)?;
        }
        Ok(())
    }
    pub fn n_observed(&self) -> u64 {
        self.n_observed
    }
    pub fn seal(mut self) -> std::io::Result<Seal> {
        self.inputs.sync_all()?;
        self.events.sync_all()?;
        let seal = Seal {
            n_inputs: self.n_inputs,
            n_observed: self.n_observed,
            inputs_hash: content_hash(&fs::read(self.dir.join("inputs.jsonl"))?),
            live_events_hash: content_hash(&fs::read(self.dir.join("live-events.jsonl"))?),
            first_at_ns: self.first,
            last_at_ns: self.last,
            valid_observation_ms: self.valid_ns as f64 / 1e6,
        };
        let mut f = OpenOptions::new().write(true).create_new(true).open(self.dir.join("seal.json"))?;
        f.write_all(serde_json::to_string_pretty(&seal)?.as_bytes())?;
        f.sync_all()?;
        let _ = &mut self.events;
        Ok(seal)
    }
}

pub fn list_takes(data: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(takes_dir(data))
        .map(|rd| rd.filter_map(|e| e.ok()).filter(|e| e.path().join("seal.json").exists()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

pub fn load_take(data: &Path, id: &str) -> Result<Take, String> {
    let dir = takes_dir(data).join(id);
    let rd = |f: &str| fs::read_to_string(dir.join(f)).map_err(|e| format!("{id}/{f}: {e}"));
    let header: TakeHeader = serde_json::from_str(&rd("header.json")?).map_err(|e| e.to_string())?;
    let seal: Seal = serde_json::from_str(&rd("seal.json")?).map_err(|e| e.to_string())?;
    let raw = fs::read(dir.join("inputs.jsonl")).map_err(|e| e.to_string())?;
    if content_hash(&raw) != seal.inputs_hash {
        return Err(format!("{id}: inputs hash mismatch (raw take modified after seal)"));
    }
    let mut inputs = Vec::new();
    for line in BufReader::new(raw.as_slice()).lines() {
        let line = line.map_err(|e| e.to_string())?;
        let dto: InputDto = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        inputs.push(codec::dto_to_input(&dto)?);
    }
    let mut live_events = Vec::new();
    for line in rd("live-events.jsonl")?.lines() {
        live_events.push(serde_json::from_str(line).map_err(|e| e.to_string())?);
    }
    Ok(Take { header, inputs, live_events, seal })
}
