//! gesture-sim-hands: a SYNTHETIC hand input method for verification.
//!
//! Publishes `InputDataType::Hand` through the normal SUIS input-method path (molecules
//! `InputMethod::new_points`, the same mechanism a hardware hand source client uses), so the
//! lab observes it exactly like any routed hand. It never grants captures, publishes no
//! native metrics, and only routes to handlers whose field is within 3 cm of the palm.
//!
//! Commands arrive one per line on the FIFO named by `GESTURE_SIM_FIFO`:
//!   play `<script>` (see `gesture_lab::script::NAMES`)    hide | show    side left|right
//! Each finished command logs `SCRIPT_DONE <command> frames=<n>`.

#![allow(
    clippy::mutable_key_type,
    reason = "InputMethod (a gluon Ref proxy) hashes by its stable ref identity; molecules keys its InputQueue map the same way"
)]

use gesture_lab::script::{self, Key};
use gluon_ipc::Liveness;
use hand_gestures::synthetic::{self, PoseParams};
use hand_gestures::{Finger, JointId, Side};
use stardust_xr_fusion::{
    client::Client,
    fields::FieldSample,
    query::QueryableId,
    spatial::{Spatial, SpatialExt, Transform},
    spatial_query::Point,
    suis::{
        Chirality, DatamapData, Finger as SFinger, Hand, InputDataType, InputHandler, Joint, Thumb,
    },
    types::{Posef, Timestamp},
};
use stardust_xr_molecules::input_method::{
    CachedHandler, DatamapBuilder, InputMethod, InputMethodHelper,
};
use std::collections::{HashMap, HashSet};
use std::io::BufRead;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::broadcast::error::RecvError;
use tracing::{info, warn};

/// Palm position in the client root frame (below/right of the lab panel, in view).
pub const PALM: [f32; 3] = [0.66, 0.05, -0.42];
/// Display yaw about +Y so fingers point left across the view (palm-up alignment is yaw-invariant).
const YAW_RAD: f32 = std::f32::consts::FRAC_PI_2;

struct SimState {
    side: Side,
    visible: bool,
    pose: PoseParams,
    playing: Option<(String, Vec<Key>, Instant, u64)>,
}

struct SimHand {
    state: Arc<Mutex<SimState>>,
}

fn joint(pos: [f32; 3], rot: [f32; 4], radius: f32) -> Joint {
    Joint {
        pose: Posef {
            position: pos.into(),
            orientation: mint::Quaternion {
                v: [rot[0], rot[1], rot[2]].into(),
                s: rot[3],
            },
        },
        radius,
        distance: 0.0,
    }
}

fn build_hand(side: Side, p: PoseParams) -> Hand {
    let sk = synthetic::skeleton(side, p, PALM);
    let yaw = glam::Quat::from_rotation_y(YAW_RAD);
    let palm = glam::Vec3::from(PALM);
    let get = |id: JointId| {
        let j = sk.iter().find(|j| j.id == id).expect("skeleton joint");
        let pos = palm + yaw * (glam::Vec3::from(j.position) - palm);
        let o = yaw * glam::Quat::from_array(j.orientation_xyzw);
        joint(pos.to_array(), o.to_array(), j.radius)
    };
    let finger = |f: Finger| SFinger {
        tip: get(JointId::Tip(f)),
        distal: get(JointId::Distal(f)),
        intermediate: get(JointId::Intermediate(f)),
        proximal: get(JointId::Proximal(f)),
        metacarpal: get(JointId::Metacarpal(f)),
    };
    Hand {
        chirality: if side == Side::Left {
            Chirality::Left
        } else {
            Chirality::Right
        },
        thumb: Thumb {
            tip: get(JointId::Tip(Finger::Thumb)),
            distal: get(JointId::Distal(Finger::Thumb)),
            proximal: get(JointId::Proximal(Finger::Thumb)),
            metacarpal: get(JointId::Metacarpal(Finger::Thumb)),
        },
        index: finger(Finger::Index),
        middle: finger(Finger::Middle),
        ring: finger(Finger::Ring),
        little: finger(Finger::Little),
        palm: get(JointId::Palm),
        wrist: get(JointId::Wrist),
        elbow: None,
    }
}

impl InputMethodHelper for SimHand {
    type QueryValue = FieldSample;

    async fn order_handlers_and_captures(
        &self,
        handlers: &HashMap<QueryableId, CachedHandler<FieldSample>>,
        _capture_requests: &HashSet<InputHandler>,
    ) -> (Vec<InputHandler>, Option<InputHandler>) {
        let mut near: Vec<(f32, InputHandler)> = handlers
            .values()
            .filter(|e| e.spatial.is_some() && e.value.distance <= 0.03)
            .map(|e| (e.value.distance, e.handler.clone()))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        (near.into_iter().map(|(_, h)| h).collect(), None) // never grants a capture
    }

    async fn input_data(&self, _time: Timestamp) -> Option<InputDataType> {
        let s = self.state.lock().unwrap();
        s.visible.then(|| InputDataType::Hand {
            data: build_hand(s.side, s.pose),
        })
    }

    async fn datamap(&self) -> HashMap<String, DatamapData> {
        DatamapBuilder::default()
            .string("source", "gesture-sim-hands SYNTHETIC")
            .build()
    }
}

fn tick(state: &Mutex<SimState>) {
    let mut s = state.lock().unwrap();
    let Some((name, keys, start, frames)) = s.playing.take() else {
        return;
    };
    let t = start.elapsed().as_secs_f64() * 1000.0;
    if t > script::duration_ms(&keys) {
        if let Some(p) = script::at(&keys, script::duration_ms(&keys)) {
            s.pose = p;
        }
        s.visible = true;
        info!("SCRIPT_DONE play {name} frames={frames}");
        return;
    }
    match script::at(&keys, t) {
        Some(p) => {
            s.pose = p;
            s.visible = true;
        }
        None => s.visible = false,
    }
    s.playing = Some((name, keys, start, frames + 1));
}

fn command(state: &Mutex<SimState>, line: &str) {
    let mut parts = line.split_whitespace();
    let mut s = state.lock().unwrap();
    match (parts.next(), parts.next()) {
        (Some("play"), Some(name)) => match script::script(name) {
            Some(keys) => {
                info!("SCRIPT_START play {name}");
                s.playing = Some((name.to_string(), keys, Instant::now(), 0));
            }
            None => info!(
                "SCRIPT_DONE play {name} error=unknown-script known={:?}",
                script::NAMES
            ),
        },
        (Some("hide"), _) => {
            s.visible = false;
            info!("SCRIPT_DONE hide frames=0");
        }
        (Some("show"), _) => {
            s.visible = true;
            info!("SCRIPT_DONE show frames=0");
        }
        (Some("side"), Some(side)) => {
            s.side = if side == "left" {
                Side::Left
            } else {
                Side::Right
            };
            info!("SCRIPT_DONE side {side} frames=0");
        }
        _ => info!("SCRIPT_DONE {line} error=unknown-command"),
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    tracing_subscriber::fmt()
        .compact()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("gesture_sim_hands=info".parse().unwrap()),
        )
        .init();
    let fifo = std::env::var_os("GESTURE_SIM_FIFO").expect("GESTURE_SIM_FIFO must name a fifo");
    if std::env::var_os("STARDUST_INSTANCE").is_none() {
        panic!("refusing to guess a server: set STARDUST_INSTANCE explicitly");
    }
    let (client, root) = Client::connect(&[] as &[&std::path::Path])
        .await
        .expect("connect to the (private) stardust server");
    let state = Arc::new(Mutex::new(SimState {
        side: Side::Right,
        visible: true,
        pose: synthetic::PoseParams::RELAXED,
        playing: None,
    }));
    let (spatial, spatial_ref) = Spatial::new(&client, &root, Transform::IDENTITY)
        .await
        .expect("spatial");
    let _ = spatial;
    let (method, _proxy, _query) = InputMethod::new_points(
        &client,
        SimHand {
            state: state.clone(),
        },
        spatial_ref,
        vec![Point {
            point: PALM.into(),
            margin: 0.25,
        }],
    )
    .await
    .expect("points input method");

    let cmd_state = state.clone();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    std::thread::spawn(move || {
        loop {
            match std::fs::File::open(&fifo) {
                Ok(f) => {
                    for line in std::io::BufReader::new(f).lines().map_while(Result::ok) {
                        if tx.send(line).is_err() {
                            return;
                        }
                    }
                }
                Err(e) => {
                    eprintln!("fifo open failed: {e}");
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            }
        }
    });
    info!(palm = ?PALM, "SIM_HANDS_READY synthetic right hand via SUIS points input method (no captures, no native metrics)");
    let mut frames = client.frame_receiver();
    loop {
        tokio::select! {
            f = frames.recv() => match f {
                Ok(info) => {
                    while let Ok(line) = rx.try_recv() { command(&cmd_state, &line); }
                    tick(&state);
                    method.handler().send(info.predicted_display_time).await;
                }
                Err(RecvError::Lagged(n)) => warn!(n, "lagged"),
                Err(RecvError::Closed) => break,
            },
            _ = client.server().death_notification() => break,
        }
    }
}
