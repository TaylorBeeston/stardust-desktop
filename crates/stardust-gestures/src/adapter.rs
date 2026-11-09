//! SUIS adapter: turns routed `InputSnapshot`s into source-neutral `EngineInput`s.
//!
//! Measured limits (molecules/fusion 0.53): the lab only sees hands routed to its own field
//! (no global feed); SUIS publishes no per-joint validity or tracking quality; the snapshot
//! time is whatever the input method declared (acquisition semantics unknown); native metrics
//! exist only if the source puts them in the datamap. All of that is recorded, not invented.

use hand_gestures::*;
use stardust_xr_fusion::suis::{Chirality, DatamapData, InputDataType, InputMethod};
use stardust_xr_fusion::types::Timestamp;
use stardust_xr_molecules::input_action::InputSnapshot;
use std::collections::{BTreeSet, HashMap};

use crate::profile::{Metadata, SourceFingerprint};

/// [`SourceFingerprint::source_family`] of every sample this adapter produces.
pub const FAMILY: &str = "suis-hand-via-inputqueue";
/// [`SourceFingerprint::joint_schema`].
pub const JOINT_SCHEMA: &str = "suis-0.53-hand (26 joints, no validity flags)";
/// [`SourceFingerprint::coordinate_convention`].
pub const COORDINATES: &str =
    "consumer handler space, metres; up per sample (stage reference, else +Y assumed)";
/// [`SourceFingerprint::time_semantics`].
pub const TIME_SEMANTICS: &str = "input-method declared Timestamp (acquisition unknown)";
/// [`SourceFingerprint::adapter_build`].
pub const ADAPTER_BUILD: &str = concat!("stardust-gestures ", env!("CARGO_PKG_VERSION"));
/// [`SourceFingerprint::metric_semantics`].
pub const METRIC_SEMANTICS: &str = "SUIS 0.53 joints (no per-joint validity); datamap pinch_strength/grab_strength only if published";

/// Converts routed SUIS hand snapshots into kernel [`EngineInput`]s, one track per method
/// and hand, with explicit missing data and per-sample up provenance.
pub struct SuisAdapter {
    stream: StreamId,
    epochs: HashMap<InputMethod, u64>,
    next_epoch: u64,
    origin_ns: Option<i128>,
    seen: BTreeSet<TrackKey>,
    last_at: HashMap<TrackKey, SampleTime>,
    space: SpaceEpoch,
    rejected: u64,
    declared: Option<String>,
    /// Bumped whenever anything [`SuisAdapter::observed_fingerprint`] reports changes.
    fingerprint_generation: u64,
    /// Stage +Y in the consumer's space, if known (see [`crate::up::UpTracker`]).
    up: Option<[f32; 3]>,
}

fn ns(t: Timestamp) -> i128 {
    t.seconds as i128 * 1_000_000_000 + t.nanoseconds as i128
}

fn native(datamap: &HashMap<String, DatamapData>, key: &str) -> Availability<f32> {
    match datamap.get(key) {
        Some(DatamapData::Float { value }) if value.is_finite() && (0.0..=1.0).contains(value) => {
            Availability::Known(*value)
        }
        Some(_) => Availability::Unknown(MissingReason::InvalidGeometry),
        None => Availability::Unknown(MissingReason::NotPublished),
    }
}

impl Default for SuisAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl SuisAdapter {
    /// What this adapter can say about its source right now.
    pub fn observed_fingerprint(&self) -> SourceFingerprint {
        SourceFingerprint {
            source_family: FAMILY.into(),
            declared_source: self
                .declared
                .as_ref()
                .map(|d| Metadata::Reported(d.clone()))
                .unwrap_or(Metadata::Unavailable),
            hardware_model: Metadata::Unavailable,
            tracker_runtime: Metadata::Unavailable,
            firmware: Metadata::Unavailable,
            adapter_build: ADAPTER_BUILD.into(),
            joint_schema: JOINT_SCHEMA.into(),
            metric_semantics: vec![METRIC_SEMANTICS.into()],
            coordinate_convention: COORDINATES.into(),
            time_semantics: TIME_SEMANTICS.into(),
            mount_alignment: Metadata::Unavailable,
        }
    }

    /// Use the stage/world up (in the consumer's space) instead of the assumed +Y.
    pub fn set_up(&mut self, up: Option<[f32; 3]>) {
        self.up = up;
    }
    /// Which up the next samples will carry.
    pub fn up_source(&self) -> UpSource {
        if self.up.is_some() {
            UpSource::StageReference
        } else {
            UpSource::AssumedSpaceConvention
        }
    }

    /// Snapshots that could not become samples (e.g. non-finite joints), counted not hidden.
    pub fn rejected(&self) -> u64 {
        self.rejected
    }
    /// Latest self-declaration (datamap `source` string) of any routed hand source.
    pub fn declared(&self) -> Option<&str> {
        self.declared.as_deref()
    }
    /// Changes exactly when [`SuisAdapter::observed_fingerprint`] would return something
    /// different, so callers can skip rebuilding and comparing it on every frame.
    pub fn fingerprint_generation(&self) -> u64 {
        self.fingerprint_generation
    }
    /// A fresh adapter: no tracks, time origin set by the first snapshot.
    pub fn new() -> Self {
        SuisAdapter {
            stream: StreamId(1),
            epochs: HashMap::new(),
            next_epoch: 1,
            origin_ns: None,
            seen: BTreeSet::new(),
            last_at: HashMap::new(),
            space: SpaceEpoch(1),
            rejected: 0,
            declared: None,
            fingerprint_generation: 0,
            up: None,
        }
    }
    fn time(&mut self, t: Timestamp) -> SampleTime {
        let n = ns(t);
        let o = *self.origin_ns.get_or_insert(n);
        SampleTime((n - o).max(0) as u64)
    }

    /// One frame's worth of routed snapshots → inputs (sorted by track for determinism).
    pub fn frame<'a>(
        &mut self,
        snaps: impl Iterator<Item = (&'a InputMethod, &'a InputSnapshot)>,
        frame_time: Timestamp,
    ) -> Vec<EngineInput> {
        let mut observed = Vec::new();
        let mut present = BTreeSet::new();
        for (method, snap) in snaps {
            let InputDataType::Hand { data: h } = snap.input() else {
                continue;
            };
            let epoch = *self.epochs.entry(method.clone()).or_insert_with(|| {
                let e = self.next_epoch;
                self.next_epoch += 1;
                e
            });
            let side = if h.chirality == Chirality::Left {
                Side::Left
            } else {
                Side::Right
            };
            let key = TrackKey {
                stream: self.stream,
                epoch: SourceEpoch(epoch),
                hand: HandId(side as u64),
            };
            let at = self.time(snap.time);
            let declared = match snap.semantic.datamap.get("source") {
                Some(DatamapData::String { value }) => Some(value.clone()),
                _ => None,
            };
            let family = format!(
                "{FAMILY} (declared: {})",
                declared.as_deref().unwrap_or("unavailable")
            );
            if self.declared != declared {
                self.declared = declared;
                self.fingerprint_generation += 1;
            }
            let prov = Provenance {
                source: SourceDescriptor {
                    family,
                    adapter_version: env!("CARGO_PKG_VERSION").into(),
                    metric_semantics: METRIC_SEMANTICS.into(),
                },
                clock: ClockBasis::SourceDeclared,
                timing_uncertainty_ns: Availability::Unknown(MissingReason::UnknownClock),
            };
            let conv = |joint: &stardust_xr_fusion::suis::Joint| {
                let p = joint.pose.position;
                let o = joint.pose.orientation;
                match (
                    Point3::new([p.x, p.y, p.z]),
                    Rotation::new([o.v.x, o.v.y, o.v.z, o.s]),
                ) {
                    (Ok(position), Ok(orientation)) => Availability::Known(Joint {
                        position,
                        orientation,
                        radius: joint.radius.max(0.0),
                    }),
                    _ => Availability::Unknown(MissingReason::InvalidGeometry),
                }
            };
            // straight into the builder: no intermediate joint list per sample
            let mut b = HandSample::builder(key, side, ObservationId(at.0), at, self.space, prov)
                .joint(JointId::Palm, conv(&h.palm))
                .joint(JointId::Wrist, conv(&h.wrist))
                .joint(
                    JointId::Metacarpal(Finger::Thumb),
                    conv(&h.thumb.metacarpal),
                )
                .joint(JointId::Proximal(Finger::Thumb), conv(&h.thumb.proximal))
                .joint(JointId::Distal(Finger::Thumb), conv(&h.thumb.distal))
                .joint(JointId::Tip(Finger::Thumb), conv(&h.thumb.tip));
            if let Some(e) = &h.elbow {
                b = b.joint(JointId::Elbow, conv(e));
            }
            for (f, fd) in [
                (Finger::Index, &h.index),
                (Finger::Middle, &h.middle),
                (Finger::Ring, &h.ring),
                (Finger::Little, &h.little),
            ] {
                b = b
                    .joint(JointId::Metacarpal(f), conv(&fd.metacarpal))
                    .joint(JointId::Proximal(f), conv(&fd.proximal))
                    .joint(JointId::Intermediate(f), conv(&fd.intermediate))
                    .joint(JointId::Distal(f), conv(&fd.distal))
                    .joint(JointId::Tip(f), conv(&fd.tip));
            }
            let dm = &snap.semantic.datamap;
            let b = b
                .native(NativeMetric::PinchStrength, native(dm, "pinch_strength"))
                .native(NativeMetric::GrabStrength, native(dm, "grab_strength"))
                .native(
                    NativeMetric::TrackingQuality,
                    Availability::Unknown(MissingReason::NotPublished),
                )
                .up(Availability::Known(
                    match self.up.and_then(|u| UnitVector::new(u).ok()) {
                        Some(u) => (u, UpSource::StageReference),
                        None => (
                            UnitVector([0.0, 1.0, 0.0]),
                            UpSource::AssumedSpaceConvention,
                        ),
                    },
                ));
            match b.build() {
                Ok(s) => {
                    present.insert(key);
                    self.last_at.insert(key, at);
                    observed.push(s);
                }
                Err(_) => self.rejected += 1,
            }
        }
        observed.sort_by_key(|s| s.track());
        let mut out: Vec<EngineInput> = Vec::new();
        let tick = self.time(frame_time);
        for gone in self.seen.difference(&present).copied().collect::<Vec<_>>() {
            // never before the track's last observation (lab and source clocks may differ)
            let at = self
                .last_at
                .get(&gone)
                .copied()
                .map_or(tick, |l| l.max(tick));
            out.push(EngineInput::Missing {
                track: gone,
                at,
                reason: MissingReason::NotTracked,
            });
        }
        out.extend(observed.into_iter().map(EngineInput::Observed));
        out.push(EngineInput::Tick(tick));
        self.seen = present;
        out
    }
}
