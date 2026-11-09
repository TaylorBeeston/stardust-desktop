//! Replay = the same `Engine::push` over the take's recorded inputs, from the take's start,
//! with a fresh engine. No OS clock, frame rate or callbacks.

use crate::codec::{self, EventDto};
use crate::take::Take;
use hand_gestures::{Engine, EngineInput, PoseId, PoseLatch, Profile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub fn profile_of(values: &BTreeMap<String, f64>, revision: u64) -> Result<Profile, String> {
    stardust_gestures::profile::rebuild(values, revision)
}

pub fn replay(take: &Take, profile: &Profile) -> Result<Vec<EventDto>, String> {
    let mut e = Engine::new(profile.clone());
    let mut out = Vec::new();
    for (i, input) in take.inputs.iter().enumerate() {
        // The live recorder only wrote inputs the engine accepted, so an error is corruption.
        let f = e
            .push(input.clone())
            .map_err(|err| format!("input {i}: {err}"))?;
        out.extend(f.gestures.iter().map(codec::event_to_dto));
    }
    Ok(out)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplayComparison {
    pub take_id: String,
    pub profile_definition_hash: String,
    pub live_events: usize,
    pub replay_events: usize,
    pub equal: bool,
    pub first_difference: Option<String>,
}

/// Replays with exactly the profile the live take engine used and compares event logs.
pub fn compare_with_live(take: &Take) -> Result<ReplayComparison, String> {
    let p = profile_of(&take.header.profile_values, take.header.profile_revision)?;
    if p.definition_hash() != take.header.profile_definition_hash {
        return Err(format!(
            "profile hash mismatch: header {} rebuilt {} (definitions or algorithm version changed)",
            take.header.profile_definition_hash,
            p.definition_hash()
        ));
    }
    let r = replay(take, &p)?;
    let first = take
        .live_events
        .iter()
        .zip(r.iter())
        .position(|(a, b)| a != b)
        .or_else(|| {
            (take.live_events.len() != r.len()).then(|| take.live_events.len().min(r.len()))
        });
    Ok(ReplayComparison {
        take_id: take.header.take_id.clone(),
        profile_definition_hash: p.definition_hash().into(),
        live_events: take.live_events.len(),
        replay_events: r.len(),
        equal: first.is_none(),
        first_difference: first.map(|i| {
            format!(
                "index {i}: live={:?} replay={:?}",
                take.live_events.get(i),
                r.get(i)
            )
        }),
    })
}

/// Times (ns) at which `pose` latched Active, per track rising edge, replaying the take under
/// `profile`. For pose-level recipes (open hand), whose "completion" is the pose turning on.
pub fn pose_activations(take: &Take, profile: &Profile, pose: PoseId) -> Result<Vec<u64>, String> {
    let mut e = Engine::new(profile.clone());
    let mut active = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for (i, input) in take.inputs.iter().enumerate() {
        let at = match input {
            EngineInput::Observed(s) => s.at(),
            EngineInput::Missing { at, .. }
            | EngineInput::Tick(at)
            | EngineInput::Discontinuity { at, .. } => *at,
        };
        let f = e
            .push_ref(input)
            .map_err(|err| format!("input {i}: {err}"))?;
        for st in f.latches.iter().filter(|l| l.pose == pose) {
            let on = st.latch == PoseLatch::Active;
            if on && active.insert(st.track) {
                out.push(at.0);
            } else if !on {
                active.remove(&st.track);
            }
        }
    }
    Ok(out)
}
