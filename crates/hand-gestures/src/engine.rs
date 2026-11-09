//! The single owner of time, latches, history and gesture lifecycle.
//!
//! Rules (all enforced here, none by callers):
//! * Data time only. Per-track time must not go backwards; an exact duplicate observation is
//!   idempotent; a different observation at the same time is rejected. Errors never mutate.
//! * A new track, a profile swap, a reset, a recenter, a gap/loss/stale cancellation all put
//!   every gesture into `AwaitNeutral`: no Started/Completed until the recipe's own pose has
//!   been observed *validly released* (features known, exit failing) for its rearm interval.
//! * Unknown is never release and never neutral. Missing data cancels; it never ends.
//! * `Tick` can only expire/cancel. Holds complete only on a fresh observation.

use crate::hand::{
    Availability, Error, HandSample, MissingReason, ObservationId, SampleTime, Side, SpaceEpoch,
    StreamId, TrackKey,
};
use crate::pose::{PoseFrame, PoseModel};
use crate::profile::{GestureId, PoseId, Profile, RecipeSpec};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RecognitionEpoch(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Discontinuity {
    /// Headset recenter / reference-space change. World-relative history is invalid.
    Recenter {
        new_space: SpaceEpoch,
    },
    /// The source behind a stream was replaced; its tracks are dropped.
    SourceReplaced {
        stream: StreamId,
    },
    ExplicitReset,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EngineInput {
    Observed(HandSample),
    /// The adapter knows this track is not observable right now.
    Missing {
        track: TrackKey,
        at: SampleTime,
        reason: MissingReason,
    },
    /// Data-time heartbeat: only expires stale tracks; never completes anything.
    Tick(SampleTime),
    Discontinuity {
        at: SampleTime,
        kind: Discontinuity,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cancellation {
    TrackingLost,
    /// Observations of the track were further apart than `max_gap_ms`.
    Gap,
    Stale,
    SpaceChanged,
    SourceChanged,
    ProfileChanged,
    /// The pose was released before the recipe completed.
    PoseReleased,
    ExplicitReset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GestureTransition {
    Started,
    Completed,
    Ended,
    Cancelled(Cancellation),
}

/// A recognition fact. Carries full identity; it is not an action or a permission.
#[derive(Clone, Debug, PartialEq)]
pub struct GestureEvent {
    pub recognition_epoch: RecognitionEpoch,
    pub gesture: GestureId,
    pub gesture_name: String,
    pub definition_hash: String,
    pub profile_revision: u64,
    pub track: TrackKey,
    pub observation: Option<ObservationId>,
    pub at: SampleTime,
    pub instance: u64,
    pub transition: GestureTransition,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PoseLatch {
    Inactive,
    Active,
    Unknown(MissingReason),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PoseStatus {
    pub track: TrackKey,
    pub pose: PoseId,
    pub latch: PoseLatch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemporalPhase {
    AwaitNeutral,
    Armed,
    Holding,
    HeldComplete,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TemporalBlocker {
    /// The recipe's features are unknown; unknown is not neutral.
    Missing(MissingReason),
    /// Needs a valid observed release for `required_ms`; has `released_ms` so far.
    NeedsRelease { released_ms: f64, required_ms: f64 },
    /// Armed and waiting for the pose to enter.
    PoseNotPresent,
    /// Holding; needs `required_ms` of fresh observations.
    HoldIncomplete { held_ms: f64, required_ms: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TemporalExplanation {
    pub track: TrackKey,
    pub gesture: GestureId,
    pub phase: TemporalPhase,
    pub instance: Option<u64>,
    pub blocker: Option<TemporalBlocker>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct RecognitionFrame {
    pub poses: Vec<PoseFrame>,
    pub latches: Vec<PoseStatus>,
    pub gestures: Vec<GestureEvent>,
    pub why: Vec<TemporalExplanation>,
    /// The input was an exact duplicate and changed nothing.
    pub duplicate: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum GState {
    AwaitNeutral {
        since: Option<SampleTime>,
    },
    Armed,
    Holding {
        started: SampleTime,
        instance: u64,
        completed: bool,
    },
}

#[derive(Clone, Debug)]
struct TrackState {
    side: Side,
    last_at: SampleTime,
    last_obs: Option<ObservationId>,
    space: SpaceEpoch,
    /// `None` = no latch history (fresh after reset): entry threshold required.
    latches: BTreeMap<PoseId, PoseLatch>,
    gestures: BTreeMap<GestureId, GState>,
    /// Cancellation for loss already emitted; don't emit again until observed.
    lost: bool,
}

/// One Engine per observation consumer. Deterministic for identical input sequences.
#[derive(Clone, Debug)]
pub struct Engine {
    model: PoseModel,
    tracks: BTreeMap<TrackKey, TrackState>,
    epoch: u64,
    next_instance: u64,
    last_global: Option<SampleTime>,
}

impl Engine {
    pub fn new(profile: Profile) -> Self {
        Engine {
            model: PoseModel::new(&profile),
            tracks: BTreeMap::new(),
            epoch: 1,
            next_instance: 1,
            last_global: None,
        }
    }
    pub fn profile(&self) -> &Profile {
        self.model.profile()
    }
    pub fn recognition_epoch(&self) -> RecognitionEpoch {
        RecognitionEpoch(self.epoch)
    }
    pub fn tracks(&self) -> Vec<TrackKey> {
        self.tracks.keys().copied().collect()
    }

    pub fn push(&mut self, input: EngineInput) -> Result<RecognitionFrame, Error> {
        self.push_ref(&input)
    }

    /// [`Engine::push`] without taking ownership: the engine only reads the sample, so a
    /// caller that also keeps its inputs (e.g. to record them) need not clone them.
    pub fn push_ref(&mut self, input: &EngineInput) -> Result<RecognitionFrame, Error> {
        match input {
            EngineInput::Observed(s) => self.observe(s),
            EngineInput::Missing { track, at, reason } => self.missing(*track, *at, *reason),
            EngineInput::Tick(at) => self.tick(*at),
            EngineInput::Discontinuity { at, kind } => self.discontinuity(*at, *kind),
        }
    }

    /// Atomically: cancel every active instance, bump the recognition epoch, swap the
    /// definitions, clear latch/history, and await valid neutral under the NEW profile.
    pub fn replace_profile(
        &mut self,
        profile: Profile,
        at: SampleTime,
    ) -> Result<RecognitionFrame, Error> {
        self.check_global(at)?;
        let mut frame = RecognitionFrame::default();
        let keys: Vec<TrackKey> = self.tracks.keys().copied().collect();
        for k in &keys {
            self.cancel_track(*k, at, Cancellation::ProfileChanged, None, &mut frame);
        }
        self.model = PoseModel::new(&profile);
        self.epoch += 1;
        for k in keys {
            let ts = self.tracks.get_mut(&k).unwrap();
            ts.latches.clear();
            ts.gestures = Self::fresh_gestures(&self.model);
            self.explain(k, &mut frame);
        }
        self.last_global = Some(at);
        Ok(frame)
    }

    pub fn reset(&mut self, at: SampleTime) -> Result<RecognitionFrame, Error> {
        self.discontinuity(at, Discontinuity::ExplicitReset)
    }

    fn fresh_gestures(model: &PoseModel) -> BTreeMap<GestureId, GState> {
        model
            .profile()
            .gestures()
            .iter()
            .map(|(g, _)| (*g, GState::AwaitNeutral { since: None }))
            .collect()
    }

    fn check_global(&self, at: SampleTime) -> Result<(), Error> {
        match self.last_global {
            Some(last) if at < last => Err(Error::TimeOrder {
                track: None,
                last,
                got: at,
            }),
            _ => Ok(()),
        }
    }

    fn event(
        &self,
        track: TrackKey,
        gesture: GestureId,
        at: SampleTime,
        obs: Option<ObservationId>,
        instance: u64,
        transition: GestureTransition,
    ) -> GestureEvent {
        let p = self.model.profile();
        GestureEvent {
            recognition_epoch: RecognitionEpoch(self.epoch),
            gesture,
            gesture_name: p.gesture_name(gesture).to_string(),
            definition_hash: p.definition_hash().to_string(),
            profile_revision: p.revision(),
            track,
            observation: obs,
            at,
            instance,
            transition,
        }
    }

    /// Cancel active instances; every gesture returns to AwaitNeutral{None}.
    fn cancel_track(
        &mut self,
        key: TrackKey,
        at: SampleTime,
        why: Cancellation,
        obs: Option<ObservationId>,
        frame: &mut RecognitionFrame,
    ) {
        let Some(ts) = self.tracks.get(&key) else {
            return;
        };
        let mut events = Vec::new();
        for (g, st) in &ts.gestures {
            if let GState::Holding { instance, .. } = st {
                events.push(self.event(
                    key,
                    *g,
                    at,
                    obs,
                    *instance,
                    GestureTransition::Cancelled(why),
                ));
            }
        }
        frame.gestures.extend(events);
        let ts = self.tracks.get_mut(&key).unwrap();
        for st in ts.gestures.values_mut() {
            *st = GState::AwaitNeutral { since: None };
        }
    }

    fn observe(&mut self, s: &HandSample) -> Result<RecognitionFrame, Error> {
        let key = s.track();
        let settings = self.model.profile().engine();
        // ---- validation (no mutation before this block passes) ----
        match self.tracks.get(&key) {
            Some(ts) => {
                if ts.side != s.side() {
                    return Err(Error::IdentityCollision(key));
                }
                if s.at() < ts.last_at {
                    return Err(Error::TimeOrder {
                        track: Some(key),
                        last: ts.last_at,
                        got: s.at(),
                    });
                }
                if s.at() == ts.last_at && ts.last_obs.is_some() {
                    if ts.last_obs == Some(s.observation()) {
                        let mut frame = RecognitionFrame {
                            duplicate: true,
                            ..Default::default()
                        };
                        self.explain(key, &mut frame);
                        return Ok(frame);
                    }
                    return Err(Error::TimeOrder {
                        track: Some(key),
                        last: ts.last_at,
                        got: s.at(),
                    });
                }
            }
            None => {
                if self.tracks.len() >= settings.max_tracks {
                    return Err(Error::TooManyTracks {
                        capacity: settings.max_tracks,
                    });
                }
            }
        }
        let mut frame = RecognitionFrame::default();
        let at = s.at();
        let obs = Some(s.observation());
        if !self.tracks.contains_key(&key) {
            self.tracks.insert(
                key,
                TrackState {
                    side: s.side(),
                    last_at: at,
                    last_obs: None,
                    space: s.space(),
                    latches: BTreeMap::new(),
                    gestures: Self::fresh_gestures(&self.model),
                    lost: false,
                },
            );
        } else {
            let ts = &self.tracks[&key];
            let gap = at.since(ts.last_at) > settings.max_gap_ms as u64 * 1_000_000;
            if gap && !ts.lost {
                self.cancel_track(key, at, Cancellation::Gap, obs, &mut frame);
                self.tracks.get_mut(&key).unwrap().latches.clear();
            }
            if self.tracks[&key].space != s.space() {
                self.cancel_track(key, at, Cancellation::SpaceChanged, obs, &mut frame);
                self.tracks.get_mut(&key).unwrap().latches.clear();
            }
        }

        // ---- pure evidence → latches ----
        let pf = self.model.evaluate(s);
        {
            let ts = self.tracks.get_mut(&key).unwrap();
            for ev in &pf.evidence {
                let prev = ts.latches.get(&ev.pose).copied();
                let next = match (prev, ev.enter_satisfied, ev.exit_satisfied) {
                    (_, _, Availability::Unknown(r)) | (_, Availability::Unknown(r), _) => {
                        PoseLatch::Unknown(r)
                    }
                    (Some(PoseLatch::Active), _, Availability::Known(hold)) => {
                        if hold {
                            PoseLatch::Active
                        } else {
                            PoseLatch::Inactive
                        }
                    }
                    (_, Availability::Known(enter), _) => {
                        if enter {
                            PoseLatch::Active
                        } else {
                            PoseLatch::Inactive
                        }
                    }
                };
                ts.latches.insert(ev.pose, next);
            }
        }

        // ---- temporal recipes ----
        // by index: the loop mutates track state while reading the profile (no per-sample Vec)
        for gi in 0..self.model.profile().gestures().len() {
            let (g, recipe, rearm_pose, rearm_ms) = {
                let (g, spec) = &self.model.profile().gestures()[gi];
                (
                    *g,
                    spec.recipe.clone(),
                    spec.rearm.released_pose,
                    spec.rearm.minimum_valid_release_ms,
                )
            };
            let RecipeSpec::Hold {
                pose,
                min_duration_ms,
            } = recipe;
            let (latch, rearm_latch, state) = {
                let ts = &self.tracks[&key];
                (ts.latches[&pose], ts.latches[&rearm_pose], ts.gestures[&g])
            };
            let mut emit = Vec::new();
            let next = match state {
                GState::AwaitNeutral { since } => match rearm_latch {
                    PoseLatch::Inactive => {
                        let since = since.unwrap_or(at);
                        if at.since(since) >= rearm_ms as u64 * 1_000_000 {
                            GState::Armed
                        } else {
                            GState::AwaitNeutral { since: Some(since) }
                        }
                    }
                    PoseLatch::Active | PoseLatch::Unknown(_) => {
                        GState::AwaitNeutral { since: None }
                    }
                },
                GState::Armed => match latch {
                    PoseLatch::Active => {
                        let instance = self.next_instance;
                        self.next_instance += 1;
                        emit.push((instance, GestureTransition::Started));
                        let completed = min_duration_ms == 0;
                        if completed {
                            emit.push((instance, GestureTransition::Completed));
                        }
                        GState::Holding {
                            started: at,
                            instance,
                            completed,
                        }
                    }
                    PoseLatch::Inactive => GState::Armed,
                    PoseLatch::Unknown(_) => GState::AwaitNeutral { since: None },
                },
                GState::Holding {
                    started,
                    instance,
                    completed,
                } => match latch {
                    PoseLatch::Active => {
                        let done =
                            completed || at.since(started) >= min_duration_ms as u64 * 1_000_000;
                        if done && !completed {
                            emit.push((instance, GestureTransition::Completed));
                        }
                        GState::Holding {
                            started,
                            instance,
                            completed: done,
                        }
                    }
                    PoseLatch::Inactive => {
                        emit.push((
                            instance,
                            if completed {
                                GestureTransition::Ended
                            } else {
                                GestureTransition::Cancelled(Cancellation::PoseReleased)
                            },
                        ));
                        // This observation is itself a valid release.
                        if rearm_ms == 0 {
                            GState::Armed
                        } else {
                            GState::AwaitNeutral { since: Some(at) }
                        }
                    }
                    PoseLatch::Unknown(_) => {
                        emit.push((
                            instance,
                            GestureTransition::Cancelled(Cancellation::TrackingLost),
                        ));
                        GState::AwaitNeutral { since: None }
                    }
                },
            };
            for (instance, t) in emit {
                frame
                    .gestures
                    .push(self.event(key, g, at, obs, instance, t));
            }
            self.tracks.get_mut(&key).unwrap().gestures.insert(g, next);
        }

        let ts = self.tracks.get_mut(&key).unwrap();
        ts.last_at = at;
        ts.last_obs = obs;
        ts.space = s.space();
        ts.lost = false;
        frame.poses.push(pf);
        self.explain(key, &mut frame);
        Ok(frame)
    }

    fn missing(
        &mut self,
        key: TrackKey,
        at: SampleTime,
        reason: MissingReason,
    ) -> Result<RecognitionFrame, Error> {
        let mut frame = RecognitionFrame::default();
        let Some(ts) = self.tracks.get(&key) else {
            return Ok(frame);
        };
        if at < ts.last_at {
            return Err(Error::TimeOrder {
                track: Some(key),
                last: ts.last_at,
                got: at,
            });
        }
        self.cancel_track(key, at, Cancellation::TrackingLost, None, &mut frame);
        let ts = self.tracks.get_mut(&key).unwrap();
        for l in ts.latches.values_mut() {
            *l = PoseLatch::Unknown(reason);
        }
        ts.lost = true;
        ts.last_at = at;
        ts.last_obs = None;
        self.explain(key, &mut frame);
        Ok(frame)
    }

    fn tick(&mut self, at: SampleTime) -> Result<RecognitionFrame, Error> {
        self.check_global(at)?;
        let stale_ns = self.model.profile().engine().stale_after_ms as u64 * 1_000_000;
        let mut frame = RecognitionFrame::default();
        let keys: Vec<TrackKey> = self.tracks.keys().copied().collect();
        for k in keys {
            let ts = &self.tracks[&k];
            if !ts.lost && at > ts.last_at && at.since(ts.last_at) > stale_ns {
                self.cancel_track(k, at, Cancellation::Stale, None, &mut frame);
                let ts = self.tracks.get_mut(&k).unwrap();
                for l in ts.latches.values_mut() {
                    *l = PoseLatch::Unknown(MissingReason::NotTracked);
                }
                ts.lost = true;
                self.explain(k, &mut frame);
            }
        }
        self.last_global = Some(at);
        Ok(frame)
    }

    fn discontinuity(
        &mut self,
        at: SampleTime,
        kind: Discontinuity,
    ) -> Result<RecognitionFrame, Error> {
        self.check_global(at)?;
        let mut frame = RecognitionFrame::default();
        let keys: Vec<TrackKey> = self.tracks.keys().copied().collect();
        match kind {
            Discontinuity::Recenter { new_space } => {
                for k in keys {
                    self.cancel_track(k, at, Cancellation::SpaceChanged, None, &mut frame);
                    let ts = self.tracks.get_mut(&k).unwrap();
                    ts.latches.clear();
                    ts.space = new_space;
                    self.explain(k, &mut frame);
                }
            }
            Discontinuity::SourceReplaced { stream } => {
                for k in keys.into_iter().filter(|k| k.stream == stream) {
                    self.cancel_track(k, at, Cancellation::SourceChanged, None, &mut frame);
                    self.tracks.remove(&k);
                }
            }
            Discontinuity::ExplicitReset => {
                for k in &keys {
                    self.cancel_track(*k, at, Cancellation::ExplicitReset, None, &mut frame);
                }
                self.epoch += 1;
                for k in keys {
                    self.tracks.get_mut(&k).unwrap().latches.clear();
                    self.explain(k, &mut frame);
                }
            }
        }
        self.last_global = Some(at);
        Ok(frame)
    }

    fn explain(&self, key: TrackKey, frame: &mut RecognitionFrame) {
        let Some(ts) = self.tracks.get(&key) else {
            return;
        };
        let p = self.model.profile();
        for (pose, latch) in &ts.latches {
            frame.latches.push(PoseStatus {
                track: key,
                pose: *pose,
                latch: *latch,
            });
        }
        for (g, spec) in p.gestures() {
            let RecipeSpec::Hold {
                pose,
                min_duration_ms,
            } = spec.recipe;
            let st = ts
                .gestures
                .get(g)
                .copied()
                .unwrap_or(GState::AwaitNeutral { since: None });
            let latch = ts.latches.get(&spec.rearm.released_pose).copied();
            let (phase, instance, blocker) = match st {
                GState::AwaitNeutral { since } => {
                    let blocker = match latch {
                        Some(PoseLatch::Unknown(r)) => TemporalBlocker::Missing(r),
                        _ => TemporalBlocker::NeedsRelease {
                            released_ms: since
                                .map(|s| ts.last_at.since(s) as f64 / 1e6)
                                .unwrap_or(0.0),
                            required_ms: spec.rearm.minimum_valid_release_ms as f64,
                        },
                    };
                    (TemporalPhase::AwaitNeutral, None, Some(blocker))
                }
                GState::Armed => (
                    TemporalPhase::Armed,
                    None,
                    Some(TemporalBlocker::PoseNotPresent),
                ),
                GState::Holding {
                    started,
                    instance,
                    completed,
                } => {
                    if completed {
                        (TemporalPhase::HeldComplete, Some(instance), None)
                    } else {
                        let _ = pose;
                        (
                            TemporalPhase::Holding,
                            Some(instance),
                            Some(TemporalBlocker::HoldIncomplete {
                                held_ms: ts.last_at.since(started) as f64 / 1e6,
                                required_ms: min_duration_ms as f64,
                            }),
                        )
                    }
                }
            };
            frame.why.push(TemporalExplanation {
                track: key,
                gesture: *g,
                phase,
                instance,
                blocker,
            });
        }
    }
}
