//! gesture-sim-hands: a SYNTHETIC hand input method for verification.
//!
//! Publishes `InputDataType::Hand` through the normal SUIS input-method path (molecules
//! `InputMethod::new_points`, the same mechanism a hardware hand source client uses), so the
//! lab observes it exactly like any routed hand. Like the server's input methods it grants a
//! capture to the nearest handler that requests one (buttons and dials only register a hand
//! that they captured) and, while captured, sends only to the capturer. It publishes no
//! native metrics, and by default only routes to handlers whose field is within 3 cm of the
//! palm (`route <m>` widens that, like the real server's hand method, which ranks every
//! queried handler by distance).
//!
//! Commands arrive one per line on the FIFO named by `GESTURE_SIM_FIFO`:
//!   play `<script>` (see `gesture_lab::script::NAMES`)    hide | show    side left|right
//!   nudge `<dx> <dy> <dz>`  hold the hand that far from home (until `home`)
//!   route `<metres>`    home (back to the observation zone)
//!   poke `<x> <y> <z> [yaw°]`  index tip pokes a TouchPlane (button) at that point; the plane
//!                       faces +Z turned by `yaw` about +Y (the lab's curved panels)
//!   pinch-turn `<x> <y> <z> <radius> <deg> [yaw°]`  pinch inside a dial, pull back, sweep, release
//!   carry `<x0> <y0> <z0> <x1> <y1> <z1>`  reach, pinch at the first point, carry, let go
//!                       3 cm above the second (the playground)
//!   pinch on|off        hold a pinch (or relax) where the hand is, without moving it
//!   pose `<pinch_gap_m> <palm_up> <spread_m>`  hold any synthetic pose in place (e.g. a fist:
//!                       `pose 0.015 -0.2 0.04`)
//!   glide `<dx> <dy> <dz> <ms>`  move the hand smoothly to that offset from home over `ms`,
//!                       keeping its pose (a pinched drag at a distance)
//! Positions are client-root metres (all clients share the root in flatscreen).
//! Each finished command logs `SCRIPT_DONE <command> frames=<n>`.

#![allow(
    clippy::mutable_key_type,
    reason = "InputMethod (a gluon Ref proxy) hashes by its stable ref identity; molecules keys its InputQueue map the same way"
)]

use gesture_lab::script::{self, Anchor, HandPath, Key};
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

/// Palm position in the client root frame: the lab's capture stage.
pub const PALM: [f32; 3] = gesture_lab::STAGE_PALM;
/// Display yaw about +Y: fingers point forward-left, like a right hand held out in front of
/// you over the lab's stage (palm-up alignment and pinch gaps are yaw-invariant).
const YAW_RAD: f32 = std::f32::consts::FRAC_PI_4;

struct SimState {
    side: Side,
    visible: bool,
    pose: PoseParams,
    playing: Option<(String, Vec<Key>, Instant, u64)>,
    /// hand translation from its home (the observation zone), applied to the method's spatial
    offset: [f32; 3],
    /// route only to handlers whose field is within this distance of the palm
    route_m: f32,
    moving: Option<(String, HandPath, Instant, u64)>,
    /// handler currently holding this hand's capture
    capture: Option<InputHandler>,
    gliding: Option<Glide>,
}

/// A smooth move: (from offset, to offset, start, duration ms, frames so far).
type Glide = ([f32; 3], [f32; 3], Instant, f64, u64);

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
        capture_requests: &HashSet<InputHandler>,
    ) -> (Vec<InputHandler>, Option<InputHandler>) {
        let (route, moving_frame) = {
            let s = self.state.lock().unwrap();
            (s.route_m, s.moving.as_ref().map(|m| m.3))
        };
        if let Some(f) = moving_frame.filter(|f| f % 15 == 0) {
            let nearest = handlers
                .values()
                .map(|e| e.value.distance)
                .fold(f32::INFINITY, f32::min);
            let routed = handlers
                .values()
                .filter(|e| e.spatial.is_some() && e.value.distance <= route)
                .count();
            info!(
                "ROUTE_DEBUG frame={f} cached={} nearest={nearest:.3} routed={routed}",
                handlers.len()
            );
        }
        let mut near: Vec<(f32, InputHandler)> = handlers
            .values()
            .filter(|e| e.spatial.is_some() && e.value.distance <= route)
            .map(|e| (e.value.distance, e.handler.clone()))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        // a capture lasts while its handler still requests it and still exists, however far
        // the hand moves (a dial is turned from outside its field); otherwise the nearest
        // routed requester gets it
        let mut s = self.state.lock().unwrap();
        let keep = s
            .capture
            .clone()
            .filter(|c| capture_requests.contains(c) && handlers.values().any(|e| e.handler == *c));
        let capture = keep.or_else(|| {
            near.iter()
                .map(|(_, h)| h)
                .find(|h| capture_requests.contains(*h))
                .cloned()
        });
        if capture != s.capture {
            info!(
                "CAPTURE {}",
                if capture.is_some() {
                    "granted"
                } else {
                    "released"
                }
            );
        }
        s.capture = capture.clone();
        match capture {
            Some(c) => (vec![c.clone()], Some(c)),
            None => (near.into_iter().map(|(_, h)| h).collect(), None),
        }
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

/// Where the path's anchor is on a hand built at home in `pose`.
fn anchor_point(side: Side, pose: PoseParams, anchor: Anchor) -> glam::Vec3 {
    let h = build_hand(side, pose);
    let v = |j: &Joint| glam::Vec3::new(j.pose.position.x, j.pose.position.y, j.pose.position.z);
    match anchor {
        Anchor::IndexTip => v(&h.index.tip),
        // exactly what a Dial measures the angle of
        Anchor::Pinch => glam::Vec3::from(h.predicted_pinch_position()),
    }
}

fn tick_path(s: &mut SimState) {
    let Some((name, path, start, frames)) = s.moving.take() else {
        return;
    };
    let t = start.elapsed().as_secs_f64() * 1000.0;
    let (target, pose) = path.at(t);
    s.pose = pose;
    s.visible = true;
    s.offset = (glam::Vec3::from(target) - anchor_point(s.side, pose, path.anchor)).to_array();
    if t > path.duration_ms() {
        info!("SCRIPT_DONE {name} frames={frames}");
        return;
    }
    s.moving = Some((name, path, start, frames + 1));
}

fn tick_glide(s: &mut SimState) {
    let Some((from, to, start, dur, frames)) = s.gliding.take() else {
        return;
    };
    let t = (start.elapsed().as_secs_f64() * 1000.0 / dur.max(1.0)).min(1.0) as f32;
    // smoothstep, so the hand starts and stops gently
    let e = t * t * (3.0 - 2.0 * t);
    s.offset = (glam::Vec3::from(from).lerp(glam::Vec3::from(to), e)).to_array();
    if t >= 1.0 {
        info!("SCRIPT_DONE glide frames={frames}");
        return;
    }
    s.gliding = Some((from, to, start, dur, frames + 1));
}

fn tick(state: &Mutex<SimState>) {
    let mut s = state.lock().unwrap();
    tick_path(&mut s);
    tick_glide(&mut s);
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
        (Some("route"), Some(m)) => match m.parse::<f32>() {
            Ok(m) if (0.0..=1.0).contains(&m) => {
                s.route_m = m;
                info!("SCRIPT_DONE route {m} frames=0");
            }
            _ => info!("SCRIPT_DONE {line} error=bad-route"),
        },
        (Some("nudge"), Some(first)) => {
            // hold the hand `dx dy dz` metres from its home (a pose off the ghost, for frames)
            let v: Vec<f32> = std::iter::once(first)
                .chain(parts.by_ref())
                .filter_map(|v| v.parse().ok())
                .collect();
            if let [dx, dy, dz] = v[..] {
                s.moving = None;
                s.gliding = None;
                s.offset = [dx, dy, dz];
                info!("SCRIPT_DONE nudge frames=0");
            } else {
                info!("SCRIPT_DONE {line} error=bad-nudge");
            }
        }
        (Some("pinch"), Some(on @ ("on" | "off"))) => {
            s.playing = None;
            s.moving = None;
            s.visible = true;
            s.pose = if on == "on" {
                synthetic::PoseParams::PINCH
            } else {
                synthetic::PoseParams::RELAXED
            };
            info!("SCRIPT_DONE pinch {on} frames=0");
        }
        (Some("pose"), Some(first)) => {
            let v: Vec<f32> = std::iter::once(first)
                .chain(parts.by_ref())
                .filter_map(|v| v.parse().ok())
                .collect();
            if let [pinch_gap_m, palm_up, spread_m] = v[..] {
                s.playing = None;
                s.moving = None;
                s.visible = true;
                s.pose = synthetic::PoseParams {
                    pinch_gap_m,
                    palm_up,
                    spread_m,
                };
                info!("SCRIPT_DONE pose frames=0");
            } else {
                info!("SCRIPT_DONE {line} error=bad-pose");
            }
        }
        (Some("glide"), Some(first)) => {
            let v: Vec<f64> = std::iter::once(first)
                .chain(parts.by_ref())
                .filter_map(|v| v.parse().ok())
                .collect();
            if let [dx, dy, dz, ms] = v[..] {
                s.moving = None;
                info!("SCRIPT_START {line}");
                s.gliding = Some((
                    s.offset,
                    [dx as f32, dy as f32, dz as f32],
                    Instant::now(),
                    ms,
                    0,
                ));
            } else {
                info!("SCRIPT_DONE {line} error=bad-glide");
            }
        }
        (Some("home"), _) => {
            s.gliding = None;
            s.moving = None;
            s.offset = [0.0; 3];
            s.pose = synthetic::PoseParams::RELAXED;
            info!("SCRIPT_DONE home frames=0");
        }
        (Some(cmd @ ("poke" | "pinch-turn" | "carry")), Some(first)) => {
            let nums: Option<Vec<f32>> = std::iter::once(first)
                .chain(parts.by_ref())
                .map(|v| v.parse().ok())
                .collect();
            let path = match (cmd, nums.as_deref()) {
                ("poke", Some(&[x, y, z])) => Some(HandPath::poke([x, y, z])),
                ("poke", Some(&[x, y, z, yaw])) => {
                    Some(HandPath::poke([x, y, z]).facing([x, y, z], yaw))
                }
                ("carry", Some(&[x0, y0, z0, x1, y1, z1])) => {
                    Some(HandPath::carry([x0, y0, z0], [x1, y1, z1]))
                }
                ("pinch-turn", Some(&[x, y, z, r, deg])) => {
                    Some(HandPath::pinch_turn([x, y, z], r, deg))
                }
                ("pinch-turn", Some(&[x, y, z, r, deg, yaw])) => {
                    Some(HandPath::pinch_turn([x, y, z], r, deg).facing([x, y, z], yaw))
                }
                _ => None,
            };
            match path {
                Some(p) => {
                    info!("SCRIPT_START {line}");
                    s.playing = None;
                    s.moving = Some((cmd.to_string(), p, Instant::now(), 0));
                }
                None => info!("SCRIPT_DONE {line} error=bad-arguments"),
            }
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
        offset: [0.0; 3],
        route_m: 0.03,
        moving: None,
        capture: None,
        gliding: None,
    }));
    let (spatial, spatial_ref) = Spatial::new(&client, &root, Transform::IDENTITY)
        .await
        .expect("spatial");
    let mut applied_offset = [0.0f32; 3];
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
    info!(palm = ?PALM, "SIM_HANDS_READY synthetic right hand via SUIS points input method (grants captures like the server; no native metrics)");
    let mut frames = client.frame_receiver();
    loop {
        tokio::select! {
            f = frames.recv() => match f {
                Ok(info) => {
                    while let Ok(line) = rx.try_recv() { command(&cmd_state, &line); }
                    tick(&state);
                    let offset = state.lock().unwrap().offset;
                    if offset != applied_offset {
                        // the whole method (hand data and its query point) moves with its spatial
                        let _ = spatial.set_local_transform(Transform::from_translation(offset));
                        applied_offset = offset;
                    }
                    method.handler().send(info.predicted_display_time).await;
                }
                Err(RecvError::Lagged(n)) => warn!(n, "lagged"),
                Err(RecvError::Closed) => break,
            },
            _ = client.server().death_notification() => break,
        }
    }
}
