//! Source-neutral, validated hand observations.
//!
//! Convention (adapters must map into it): metres, right-handed sample space. A joint's
//! orientation maps local −Y to "out of the palm" and local −Z to "toward the fingertips"
//! (the SUIS/OpenXR convention). The palm normal is therefore `palm.orientation * −Y`.

use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    InvalidSample(String),
    InvalidProfile(Vec<String>),
    /// Observation time went backwards (or repeated with a different observation) for a track.
    TimeOrder {
        track: Option<TrackKey>,
        last: SampleTime,
        got: SampleTime,
    },
    /// Same track key reported with a different side.
    IdentityCollision(TrackKey),
    TooManyTracks {
        capacity: usize,
    },
    UnknownParameter(String),
    ParameterOutOfRange {
        id: String,
        value: f64,
        min: f64,
        max: f64,
    },
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidSample(s) => write!(f, "invalid sample: {s}"),
            Error::InvalidProfile(v) => write!(f, "invalid profile: {}", v.join("; ")),
            Error::TimeOrder { track, last, got } => {
                write!(f, "time order: {track:?} last={}ns got={}ns", last.0, got.0)
            }
            Error::IdentityCollision(t) => write!(f, "identity collision for {t:?}"),
            Error::TooManyTracks { capacity } => write!(f, "more than {capacity} tracks"),
            Error::UnknownParameter(id) => write!(f, "unknown parameter {id}"),
            Error::ParameterOutOfRange {
                id,
                value,
                min,
                max,
            } => {
                write!(f, "{id}={value} outside [{min}, {max}]")
            }
        }
    }
}
impl std::error::Error for Error {}

macro_rules! id_type {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub u64);
    };
}
id_type!(
    /// One observation stream (an adapter instance). Session-local, not a device serial.
    StreamId
);
id_type!(
    /// Hand identity within a stream, as far as the source can tell (not just left/right).
    HandId
);
id_type!(
    /// Increments when a source restarts/reacquires such that history must not carry over.
    SourceEpoch
);
id_type!(
    /// Coordinate-space epoch; changes on recenter or any frame discontinuity.
    SpaceEpoch
);
id_type!(
    /// Adapter-assigned observation id, unique within a stream.
    ObservationId
);

/// Full identity of one tracked hand: never left/right alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrackKey {
    pub stream: StreamId,
    pub epoch: SourceEpoch,
    pub hand: HandId,
}

/// Session data time in nanoseconds. Never wall-clock; adapters map their clock into this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SampleTime(pub u64);
impl SampleTime {
    pub fn from_millis(ms: u64) -> Self {
        SampleTime(ms * 1_000_000)
    }
    pub fn millis_f64(self) -> f64 {
        self.0 as f64 / 1e6
    }
    pub fn since(self, earlier: SampleTime) -> u64 {
        self.0.saturating_sub(earlier.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Finger {
    Thumb,
    Index,
    Middle,
    Ring,
    Little,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum JointId {
    Palm,
    Wrist,
    Metacarpal(Finger),
    Proximal(Finger),
    Intermediate(Finger),
    Distal(Finger),
    Tip(Finger),
    Elbow,
}

/// Why a value is not known. Unknown is never "zero" and never "released".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MissingReason {
    /// The source does not publish this value at all.
    NotPublished,
    Occluded,
    NotTracked,
    InvalidGeometry,
    /// Needed context (e.g. gravity) is not available in this sample's space.
    NoContext,
    UnknownClock,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Availability<T> {
    Known(T),
    Unknown(MissingReason),
}
impl<T: Copy> Availability<T> {
    pub fn known(&self) -> Option<T> {
        match self {
            Availability::Known(v) => Some(*v),
            Availability::Unknown(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point3(pub [f32; 3]);
impl Point3 {
    pub fn new(xyz: [f32; 3]) -> Result<Self, Error> {
        if xyz.iter().all(|v| v.is_finite()) {
            Ok(Point3(xyz))
        } else {
            Err(Error::InvalidSample(format!("non-finite point {xyz:?}")))
        }
    }
    pub fn distance(&self, o: &Point3) -> f32 {
        let d = [self.0[0] - o.0[0], self.0[1] - o.0[1], self.0[2] - o.0[2]];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnitVector(pub [f32; 3]);
impl UnitVector {
    pub fn new(xyz: [f32; 3]) -> Result<Self, Error> {
        let n = (xyz[0] * xyz[0] + xyz[1] * xyz[1] + xyz[2] * xyz[2]).sqrt();
        if !n.is_finite() || n < 1e-6 {
            return Err(Error::InvalidSample(format!(
                "degenerate direction {xyz:?}"
            )));
        }
        Ok(UnitVector([xyz[0] / n, xyz[1] / n, xyz[2] / n]))
    }
    pub fn dot(&self, o: &UnitVector) -> f32 {
        self.0[0] * o.0[0] + self.0[1] * o.0[1] + self.0[2] * o.0[2]
    }
}

/// Unit quaternion, XYZW order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rotation(pub [f32; 4]);
impl Rotation {
    pub const IDENTITY: Rotation = Rotation([0.0, 0.0, 0.0, 1.0]);
    pub fn new(xyzw: [f32; 4]) -> Result<Self, Error> {
        let n = xyzw.iter().map(|v| v * v).sum::<f32>().sqrt();
        if !n.is_finite() || (n - 1.0).abs() > 1e-2 {
            return Err(Error::InvalidSample(format!("non-unit rotation {xyzw:?}")));
        }
        Ok(Rotation([
            xyzw[0] / n,
            xyzw[1] / n,
            xyzw[2] / n,
            xyzw[3] / n,
        ]))
    }
    /// Rotate a vector by this quaternion.
    pub fn rotate(&self, v: [f32; 3]) -> [f32; 3] {
        let [x, y, z, w] = self.0;
        // t = 2 * cross(q.xyz, v); v' = v + w*t + cross(q.xyz, t)
        let t = [
            2.0 * (y * v[2] - z * v[1]),
            2.0 * (z * v[0] - x * v[2]),
            2.0 * (x * v[1] - y * v[0]),
        ];
        [
            v[0] + w * t[0] + (y * t[2] - z * t[1]),
            v[1] + w * t[1] + (z * t[0] - x * t[2]),
            v[2] + w * t[2] + (x * t[1] - y * t[0]),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    pub position: Point3,
    pub orientation: Rotation,
    /// metres
    pub radius: f32,
}

/// Source-native scalar metrics. These are never silently substituted for geometric features.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NativeMetric {
    PinchStrength,
    GrabStrength,
    TrackingQuality,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClockBasis {
    /// Source reports when the hand was acquired, mapped into session time.
    AcquisitionMapped,
    /// The input method declared a time for the data, acquisition semantics unknown.
    SourceDeclared,
    /// Only the time the adapter received the data is known.
    ReceiptOnly,
}

/// Where a sample's gravity-up direction came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UpSource {
    /// Reported by the tracking runtime in this sample's space.
    Reported,
    /// Assumed from the space convention (e.g. "client root +Y is up"); not measured.
    AssumedSpaceConvention,
    /// +Y of the runtime's stage/world reference, expressed in this sample's space. The
    /// stage is gravity-aligned where the runtime makes it so (e.g. an OpenXR STAGE space).
    StageReference,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SourceDescriptor {
    /// e.g. "suis-hand-via-inputqueue"
    pub family: String,
    pub adapter_version: String,
    /// e.g. "suis-joints-v0.53; datamap pinch_strength unknown"
    pub metric_semantics: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Provenance {
    pub source: SourceDescriptor,
    pub clock: ClockBasis,
    /// Known bound on |sample time − true acquisition time|, if any.
    pub timing_uncertainty_ns: Availability<u64>,
}

/// One validated observation of one hand. Construct with [`HandSample::builder`].
#[derive(Clone, Debug, PartialEq)]
pub struct HandSample {
    track: TrackKey,
    side: Side,
    observation: ObservationId,
    at: SampleTime,
    space: SpaceEpoch,
    provenance: Provenance,
    joints: BTreeMap<JointId, Availability<Joint>>,
    native: BTreeMap<NativeMetric, Availability<f32>>,
    up: Availability<(UnitVector, UpSource)>,
}

impl HandSample {
    pub fn builder(
        track: TrackKey,
        side: Side,
        observation: ObservationId,
        at: SampleTime,
        space: SpaceEpoch,
        provenance: Provenance,
    ) -> HandSampleBuilder {
        HandSampleBuilder {
            sample: HandSample {
                track,
                side,
                observation,
                at,
                space,
                provenance,
                joints: BTreeMap::new(),
                native: BTreeMap::new(),
                up: Availability::Unknown(MissingReason::NoContext),
            },
            errors: Vec::new(),
        }
    }
    pub fn track(&self) -> TrackKey {
        self.track
    }
    pub fn side(&self) -> Side {
        self.side
    }
    pub fn observation(&self) -> ObservationId {
        self.observation
    }
    pub fn at(&self) -> SampleTime {
        self.at
    }
    pub fn space(&self) -> SpaceEpoch {
        self.space
    }
    pub fn provenance(&self) -> &Provenance {
        &self.provenance
    }
    /// A joint the builder never received is `Unknown(NotPublished)`.
    pub fn joint(&self, id: JointId) -> Availability<Joint> {
        self.joints
            .get(&id)
            .copied()
            .unwrap_or(Availability::Unknown(MissingReason::NotPublished))
    }
    pub fn joints(&self) -> impl Iterator<Item = (JointId, Availability<Joint>)> + '_ {
        self.joints.iter().map(|(k, v)| (*k, *v))
    }
    /// A metric the source never published is `Unknown(NotPublished)`, never 0.
    pub fn native(&self, metric: NativeMetric) -> Availability<f32> {
        self.native
            .get(&metric)
            .copied()
            .unwrap_or(Availability::Unknown(MissingReason::NotPublished))
    }
    pub fn natives(&self) -> impl Iterator<Item = (NativeMetric, Availability<f32>)> + '_ {
        self.native.iter().map(|(k, v)| (*k, *v))
    }
    pub fn up(&self) -> Availability<(UnitVector, UpSource)> {
        self.up
    }
}

/// Validates duplicates, finite geometry, ratio ranges and context.
pub struct HandSampleBuilder {
    sample: HandSample,
    errors: Vec<String>,
}
impl HandSampleBuilder {
    pub fn joint(mut self, id: JointId, value: Availability<Joint>) -> Self {
        if let Availability::Known(j) = &value
            && !(j.radius.is_finite() && j.radius >= 0.0)
        {
            self.errors.push(format!("{id:?} radius {}", j.radius));
        }
        if self.sample.joints.insert(id, value).is_some() {
            self.errors.push(format!("duplicate joint {id:?}"));
        }
        self
    }
    pub fn native(mut self, metric: NativeMetric, value: Availability<f32>) -> Self {
        if let Availability::Known(v) = value
            && !(v.is_finite() && (0.0..=1.0).contains(&v))
        {
            self.errors.push(format!("{metric:?}={v} not a 0..1 ratio"));
        }
        if self.sample.native.insert(metric, value).is_some() {
            self.errors
                .push(format!("duplicate native metric {metric:?}"));
        }
        self
    }
    /// Gravity-up in sample space with its provenance.
    pub fn up(mut self, up: Availability<(UnitVector, UpSource)>) -> Self {
        self.sample.up = up;
        self
    }
    pub fn build(self) -> Result<HandSample, Error> {
        if self.errors.is_empty() {
            Ok(self.sample)
        } else {
            Err(Error::InvalidSample(self.errors.join("; ")))
        }
    }
}
