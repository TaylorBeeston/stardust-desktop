//! Recognition for any client: a molecules-style action you feed routed snapshots each frame.
//!
//! * [`RecognizerCore`] is renderer-free: shared-profile hot reload, source compatibility and
//!   the kernel [`Engine`]. It takes `EngineInput`s and is what the tests exercise.
//! * [`GestureRecognizer`] adds the SUIS adapter, so a plain molecules `InputQueue` client
//!   adopts gestures with `recognizer.update_from_queue(&queue, info.predicted_display_time)`.

use crate::adapter::SuisAdapter;
use crate::profile::{
    ActiveRevision, Compatibility, ProfileStatus, SharedProfile, SharedUpdate, SourceFingerprint,
    compatibility,
};
use hand_gestures::{Engine, EngineInput, GestureEvent, Profile, RecognitionFrame, SampleTime};
use stardust_xr_fusion::{suis::InputMethod, types::Timestamp};
use stardust_xr_molecules::input_action::InputSnapshot;
use std::path::PathBuf;
use std::time::Instant;

/// Renderer-free recognition: the kernel [`Engine`] plus shared-profile hot reload and
/// source compatibility. Feed it [`EngineInput`]s with [`RecognizerCore::push`].
pub struct RecognizerCore {
    engine: Engine,
    shared: SharedProfile,
    status: ProfileStatus,
    active: Option<ActiveRevision>,
    observed: Option<SourceFingerprint>,
    last_at: SampleTime,
    status_changed: bool,
    rejected_inputs: u64,
}

impl RecognizerCore {
    /// Start on the starter profile; the shared profile in `profile_dir` is read on the first
    /// poll/check.
    pub fn new(profile_dir: PathBuf) -> Self {
        RecognizerCore {
            engine: Engine::new(Profile::starter()),
            shared: SharedProfile::new(profile_dir),
            status: ProfileStatus::Starter {
                reason: "nothing activated".into(),
            },
            active: None,
            observed: None,
            last_at: SampleTime(0),
            status_changed: true,
            rejected_inputs: 0,
        }
    }
    /// Inputs the engine refused (e.g. time running backwards). Warned about once.
    pub fn rejected_inputs(&self) -> u64 {
        self.rejected_inputs
    }
    /// The kernel engine (read-only).
    pub fn engine(&self) -> &Engine {
        &self.engine
    }
    /// The profile currently recognising.
    pub fn profile(&self) -> &Profile {
        self.engine.profile()
    }
    /// What is in use and why.
    pub fn status(&self) -> &ProfileStatus {
        &self.status
    }
    /// The shared-profile watcher (e.g. to force a [`SharedProfile::check`]).
    pub fn shared_mut(&mut self) -> &mut SharedProfile {
        &mut self.shared
    }
    /// Status if it changed since the last call.
    pub fn take_status_change(&mut self) -> Option<ProfileStatus> {
        std::mem::take(&mut self.status_changed).then(|| self.status.clone())
    }

    /// Rate-limited check of the shared ACTIVE file; applies changes. Returns cancellations.
    pub fn poll_shared(&mut self, now: Instant) -> Vec<GestureEvent> {
        match self.shared.poll(now) {
            Some(u) => self.apply(u),
            None => vec![],
        }
    }

    /// Apply a shared-profile update. Returns cancellations of in-flight gestures when the
    /// profile changes (the engine then waits for a valid release before recognising again).
    pub fn apply(&mut self, update: SharedUpdate) -> Vec<GestureEvent> {
        match update {
            SharedUpdate::Starter => self.active = None,
            SharedUpdate::Activated(a) => self.active = Some(*a),
            SharedUpdate::Unusable(reason) => {
                let keeping = match &self.status {
                    ProfileStatus::Error { keeping, .. } => keeping.clone(),
                    s => s.short(),
                };
                tracing::warn!(target: "stardust_gestures", profile_dir = %self.shared.dir().display(), "shared gesture profile unusable: {reason}; keeping the last good profile ({keeping})");
                self.set_status(ProfileStatus::Error { reason, keeping });
                return vec![];
            }
        }
        self.reevaluate()
    }

    /// What the consumer observes about its source (from the adapter).
    pub fn set_observed(&mut self, fp: SourceFingerprint) -> Vec<GestureEvent> {
        if self.observed.as_ref() == Some(&fp) {
            return vec![];
        }
        self.observed = Some(fp);
        self.reevaluate()
    }

    fn set_status(&mut self, s: ProfileStatus) {
        if s != self.status {
            self.status = s;
            self.status_changed = true;
        }
    }

    fn reevaluate(&mut self) -> Vec<GestureEvent> {
        let (target, status) = match &self.active {
            None => (
                Profile::starter(),
                ProfileStatus::Starter {
                    reason: "nothing activated".into(),
                },
            ),
            Some(a) => {
                let rev = a.record.revision;
                match self
                    .observed
                    .as_ref()
                    .map(|o| compatibility(&a.record.source_requirements, o))
                {
                    None => (
                        a.profile.clone(),
                        ProfileStatus::Active {
                            revision: rev,
                            definition_hash: a.record.definition_hash.clone(),
                            note: Some("source not observed yet".into()),
                        },
                    ),
                    Some(Compatibility::Exact) => (
                        a.profile.clone(),
                        ProfileStatus::Active {
                            revision: rev,
                            definition_hash: a.record.definition_hash.clone(),
                            note: None,
                        },
                    ),
                    Some(Compatibility::SameSemantics(d)) => (
                        a.profile.clone(),
                        ProfileStatus::Active {
                            revision: rev,
                            definition_hash: a.record.definition_hash.clone(),
                            note: (!d.is_empty())
                                .then(|| format!("differs only in {}", d.join(", "))),
                        },
                    ),
                    Some(Compatibility::Unsupported(d)) => (
                        Profile::starter(),
                        ProfileStatus::Incompatible {
                            revision: rev,
                            reason: format!("validated for a different source: {}", d.join(", ")),
                        },
                    ),
                }
            }
        };
        self.set_status(status);
        let cur = self.engine.profile();
        if cur.definition_hash() == target.definition_hash() && cur.revision() == target.revision()
        {
            return vec![];
        }
        // Cancels active instances, bumps the epoch, awaits valid neutral under the new profile.
        match self.engine.replace_profile(target, self.last_at) {
            Ok(f) => f.gestures,
            Err(_) => vec![],
        }
    }

    /// Run the engine over `inputs` (in time order). One frame per accepted input.
    pub fn push(&mut self, inputs: &[EngineInput]) -> Vec<RecognitionFrame> {
        let mut out = Vec::new();
        for i in inputs {
            let at = match i {
                EngineInput::Observed(s) => s.at(),
                EngineInput::Missing { at, .. }
                | EngineInput::Tick(at)
                | EngineInput::Discontinuity { at, .. } => *at,
            };
            match self.engine.push_ref(i) {
                Ok(f) => {
                    self.last_at = self.last_at.max(at);
                    out.push(f);
                }
                Err(e) => {
                    if self.rejected_inputs == 0 {
                        tracing::warn!(target: "stardust_gestures", "gesture engine rejected an input: {e:?} (further rejections are only counted; see rejected_inputs())");
                    }
                    self.rejected_inputs += 1;
                }
            }
        }
        out
    }
}

/// Output of one [`GestureRecognizer::update`].
#[derive(Debug, Default)]
pub struct RecognizerUpdate {
    /// What the adapter produced from this frame's snapshots (for logging/recording).
    pub inputs: Vec<EngineInput>,
    /// Per-input engine frames with evidence (for diagnostics UIs).
    pub frames: Vec<RecognitionFrame>,
    /// Every gesture transition this frame, including cancellations from profile reloads.
    pub events: Vec<GestureEvent>,
    /// The profile status, only when it changed (first update always reports it).
    pub status: Option<ProfileStatus>,
}

/// Adapter + core. One per consumer; never captures, never acts.
pub struct GestureRecognizer {
    adapter: SuisAdapter,
    core: RecognizerCore,
    /// Adapter fingerprint generation last handed to the core (None = never).
    fingerprint_seen: Option<u64>,
}
impl GestureRecognizer {
    /// Reads the shared profile from [`crate::profile::profile_dir`].
    pub fn new() -> Self {
        Self::with_profile_dir(crate::profile::profile_dir())
    }
    /// Read the shared profile from `dir` instead (tests, multi-user setups).
    pub fn with_profile_dir(dir: PathBuf) -> Self {
        GestureRecognizer {
            adapter: SuisAdapter::new(),
            core: RecognizerCore::new(dir),
            fingerprint_seen: None,
        }
    }
    /// The renderer-free core (status, profile, engine).
    pub fn core(&self) -> &RecognizerCore {
        &self.core
    }
    /// The SUIS adapter (source fingerprint, up source, rejection count).
    pub fn adapter(&self) -> &SuisAdapter {
        &self.adapter
    }
    /// Stage/world up in the consumer's space (from an [`crate::UpTracker`]); None = +Y.
    pub fn set_up(&mut self, up: Option<[f32; 3]>) {
        self.adapter.set_up(up);
    }
    /// Feed a molecules `InputQueue`. Call this on **every** frame, not only when
    /// `queue.handle_events()` reports a change: each update also advances engine time (a
    /// `Tick`), which holds and missing-data timeouts rely on when no snapshot changed.
    /// `frame_time` is the frame's `predicted_display_time`.
    pub fn update_from_queue(
        &mut self,
        queue: &stardust_xr_molecules::input_action::InputQueue,
        frame_time: Timestamp,
    ) -> RecognizerUpdate {
        let snaps = queue.input();
        self.update(snaps.iter().map(|(m, s)| (m, s.as_ref())), frame_time)
    }
    /// Feed any routed snapshots (e.g. from a [`crate::GestureObserver`]); same every-frame
    /// rule as [`GestureRecognizer::update_from_queue`].
    pub fn update<'a>(
        &mut self,
        snaps: impl Iterator<Item = (&'a InputMethod, &'a InputSnapshot)>,
        frame_time: Timestamp,
    ) -> RecognizerUpdate {
        let mut events = self.core.poll_shared(Instant::now());
        let inputs = self.adapter.frame(snaps, frame_time);
        let generation = self.adapter.fingerprint_generation();
        if self.fingerprint_seen != Some(generation) {
            self.fingerprint_seen = Some(generation);
            events.extend(self.core.set_observed(self.adapter.observed_fingerprint()));
        }
        let frames = self.core.push(&inputs);
        events.extend(frames.iter().flat_map(|f| f.gestures.iter().cloned()));
        RecognizerUpdate {
            inputs,
            frames,
            events,
            status: self.core.take_status_change(),
        }
    }
}
impl Default for GestureRecognizer {
    fn default() -> Self {
        Self::new()
    }
}
