//! `hand-ray`: distance pinch for Stardust XR (M10; M9-SCOPE.md slice 1a).
//!
//! One client, no server or core changes:
//! * **hand source:** a [`GestureObserver`] on a 25 m sphere around the user receives the
//!   routed hands (it never requests a capture). The hands go through the M8 pose engine and
//!   `MotionEngine`, whose pinch clutch decides press and release.
//! * **one beam input method per hand** (molecules `InputMethod::new_beam`), its spatial moved
//!   to the hand's ray every frame. It sends an `InputDataType::Pointer` with `select` and
//!   `grab` = 1 while locked, which is what `Grabbable`s (protostar, battery, desk toys) and
//!   panels already react to.
//! * **near-reach sensing:** a points query (sends nothing) at each pinch point.
//! * **a drawn ray and hit marker** per hand.
//!
//! Usage:
//!   hand-ray                         run (needs STARDUST_INSTANCE set explicitly;
//!                                    HAND_RAY_NEAR_M=0.03..0.5 overrides near reach, 0.15 m;
//!                                    HAND_RAY_GATE=0 turns the intent gate off)
//!   hand-ray mode shoulder|palm|toggle|show   switch the live ray origin (bind to a key)
//! Logs `RAY_READY`, `RAY_MODE`, `RAY_EVENT {json}` (locked / released / press_ignored /
//! visibility) and `RAY_STATE {json}` (twice a second per tracked hand).

#![allow(
    clippy::mutable_key_type,
    reason = "InputMethod / InputHandler (gluon Ref proxies) hash by their stable ref identity; molecules keys its maps the same way"
)]

use glam::{Quat, Vec3};
use gluon_ipc::{Liveness as _, Node};
use hand_ray::controller::is_near;
use hand_ray::mode::{mode_path, read_mode, write_mode};
use hand_ray::{
    AimAnchor, Event, FrameIn, GateSettings, GateWhy, HandGeom, HeadPose, Hit, IntentGate, Out,
    Phase, PinchOnset, RayController, RayMode, RaySmoother, Settings, controller::OPEN_RAY_M, gate,
    lookback_ms_for, rank_hits, ray_for,
};
use serde_json::json;
use stardust_gestures::GestureObserver;
use stardust_gestures::adapter::SuisAdapter;
use stardust_gestures::hand_gestures::motion::ClutchState;
use stardust_gestures::hand_gestures::{
    Engine, EngineInput, Finger, JointId, MotionEngine, Profile, Side, TrackKey, TrajectoryPoint,
};
use stardust_gestures::profile::{SharedProfile, SharedUpdate, profile_dir};
use stardust_xr_fusion::{
    client::{Client, DefaultHandler},
    drawable::{Line, LinePoint, Lines, LinesExt as _},
    fields::{Field, FieldExt as _, FieldSample, RayMarchResult, Shape},
    query::QueryableId,
    spatial::{Spatial, SpatialExt as _, SpatialRef, Transform},
    spatial_query::{BeamQueryHandle, Point, PointsQueryHandle},
    suis::{DatamapData, InputDataType, InputHandler, Pointer},
    tracked::{Tracked, TrackedExt as _},
    types::{Color, Posef, Timestamp, rgba_linear},
};
use stardust_xr_molecules::input_method::{
    CachedHandler, DatamapBuilder, InputMethod, InputMethodHelper,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::broadcast::error::RecvError;
use tracing::{info, warn};

/// Radius of the hand-source sphere around the user (see `Settings::own_field_depth_m`).
const SOURCE_RADIUS_M: f32 = 25.0;

/// What a hand's beam publishes this frame (written by the frame loop, read by SUIS).
#[derive(Default)]
struct Publish {
    emit: bool,
    send_to: Vec<u64>,
    locked: Option<u64>,
    pressed: bool,
    select: bool,
    context: bool,
    scroll: [f32; 2],
    mode: &'static str,
}

struct Beam {
    shared: Arc<Mutex<Publish>>,
}

impl InputMethodHelper for Beam {
    type QueryValue = RayMarchResult;

    async fn order_handlers_and_captures(
        &self,
        handlers: &HashMap<QueryableId, CachedHandler<RayMarchResult>>,
        capture_requests: &HashSet<InputHandler>,
    ) -> (Vec<InputHandler>, Option<InputHandler>) {
        let p = self.shared.lock().unwrap();
        let get = |id: u64| handlers.get(&QueryableId { id }).map(|e| e.handler.clone());
        let order = p.send_to.iter().filter_map(|id| get(*id)).collect();
        // the locked target may hold a capture for as long as it is locked
        let capture = p
            .locked
            .and_then(get)
            .filter(|h| capture_requests.contains(h));
        (order, capture)
    }

    async fn input_data(&self, _time: Timestamp) -> Option<InputDataType> {
        // the beam's own spatial is the ray: origin at its origin, direction its −Z
        self.shared
            .lock()
            .unwrap()
            .emit
            .then(|| InputDataType::Pointer {
                data: Pointer {
                    pose: Posef {
                        position: [0.0; 3].into(),
                        orientation: Quat::IDENTITY.into(),
                    },
                    deepest_point: 0.0,
                },
            })
    }

    async fn datamap(&self) -> HashMap<String, DatamapData> {
        let p = self.shared.lock().unwrap();
        let f = |b: bool| if b { 1.0 } else { 0.0 };
        // objects (Grabbables, the bead) follow `grab` = the pinch; panels get `select`
        // (click tail / drag), `context` (right-click tail) and `scroll` (wheel notches, the
        // key the cylinder panels read) from the pinch intent (M11)
        DatamapBuilder::default()
            .f32("select", f(p.select))
            .f32("grab", f(p.pressed))
            .f32("context", f(p.context))
            .vec2("scroll", p.scroll)
            .vec2("scroll_continuous", [0.0, 0.0])
            .vec2("scroll_discrete", [0.0, 0.0])
            .string("source", format!("hand-ray {}", p.mode))
            .build()
    }
}

/// A points query that never sends: only its cache (fields near the pinch point) is read.
struct Sense;

impl InputMethodHelper for Sense {
    type QueryValue = FieldSample;
    async fn order_handlers_and_captures(
        &self,
        _handlers: &HashMap<QueryableId, CachedHandler<FieldSample>>,
        _capture_requests: &HashSet<InputHandler>,
    ) -> (Vec<InputHandler>, Option<InputHandler>) {
        (Vec::new(), None)
    }
    async fn input_data(&self, _time: Timestamp) -> Option<InputDataType> {
        None
    }
    async fn datamap(&self) -> HashMap<String, DatamapData> {
        HashMap::new()
    }
}

struct HandRig {
    side: Side,
    ctl: RayController,
    smoother: RaySmoother,
    onset: PinchOnset,
    gate: IntentGate,
    gate_why: Option<GateWhy>,
    shared: Arc<Mutex<Publish>>,
    beam: Node<InputMethod<Beam>>,
    beam_spatial: Spatial,
    sense: Node<InputMethod<Sense>>,
    sense_spatial: Spatial,
    lines: Lines,
    /// The query handles: dropping one ends its query.
    _queries: (BeamQueryHandle, PointsQueryHandle),
    /// Parent of the lines.
    _draw: Spatial,
    drawn: bool,
    last_ms: Option<f64>,
    frames: u64,
}

fn side_name(s: Side) -> &'static str {
    if s == Side::Left { "left" } else { "right" }
}

fn lp(p: Vec3, thickness: f32, color: Color) -> LinePoint {
    LinePoint {
        point: p.into(),
        thickness,
        color,
    }
}

/// The ray (to the hit, or 1.5 m) and, on a hit, a three-axis marker.
fn ray_lines(out: &Out) -> Vec<Line> {
    // a scroll or fling pins the pointer to its panel; the drawn ray follows the hand
    let Some(r) = out.draw.or(out.ray).filter(|_| out.visible) else {
        return Vec::new();
    };
    let color = match (out.locked, out.hit_point) {
        (Some(_), _) => rgba_linear!(1.0, 0.55, 0.1, 1.0),
        (None, Some(_)) => rgba_linear!(0.3, 0.9, 1.0, 0.9),
        (None, None) => rgba_linear!(0.9, 0.9, 1.0, 0.6),
    };
    // armed: always drawn, to the compact hit or a fixed length into open space (M10c)
    let end = out.hit_point.unwrap_or_else(|| r.at(OPEN_RAY_M));
    let mut lines = vec![Line {
        points: vec![lp(r.origin, 0.003, color), lp(end, 0.003, color)],
        cyclic: false,
    }];
    if out.hit_point.is_none() {
        // a faint dot at the end, so the far end of an open ray is findable
        let dot = rgba_linear!(0.9, 0.9, 1.0, 0.35);
        for axis in [Vec3::X, Vec3::Y] {
            lines.push(Line {
                points: vec![
                    lp(end - axis * 0.02, 0.012, dot),
                    lp(end + axis * 0.02, 0.012, dot),
                ],
                cyclic: false,
            });
        }
    }
    if let Some(h) = out.hit_point {
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            lines.push(Line {
                points: vec![
                    lp(h - axis * 0.012, 0.004, color),
                    lp(h + axis * 0.012, 0.004, color),
                ],
                cyclic: false,
            });
        }
    }
    lines
}

fn mode_cli(args: &[String]) -> ! {
    let path = mode_path();
    let (current, _) = read_mode(&path);
    let next = match args.first().map(String::as_str) {
        Some("toggle") => current.toggled(),
        Some("show") | None => {
            println!("{} ({})", current.as_str(), path.display());
            std::process::exit(0)
        }
        Some(m) => match RayMode::parse(m) {
            Some(m) => m,
            None => {
                eprintln!("usage: hand-ray mode shoulder|palm|toggle|show");
                std::process::exit(2)
            }
        },
    };
    if let Err(e) = write_mode(&path, next) {
        eprintln!("cannot write {}: {e}", path.display());
        std::process::exit(1)
    }
    println!("{} ({})", next.as_str(), path.display());
    std::process::exit(0)
}

async fn new_rig(
    client: &Client<DefaultHandler>,
    root: &SpatialRef,
    side: Side,
    settings: Settings,
) -> stardust_xr_fusion::Result<HandRig> {
    let shared = Arc::new(Mutex::new(Publish::default()));
    let (beam_spatial, beam_ref) = Spatial::new(client, root, Transform::IDENTITY).await?;
    let (beam, _proxy, beam_query) = InputMethod::new_beam(
        client,
        Beam {
            shared: shared.clone(),
        },
        beam_ref,
        [0.0, 0.0, 0.0].into(),
        [0.0, 0.0, -1.0].into(),
        settings.max_length_m,
        0.0,
    )
    .await?;
    let (sense_spatial, sense_ref) = Spatial::new(client, root, Transform::IDENTITY).await?;
    let (sense, _proxy, sense_query) = InputMethod::new_points(
        client,
        Sense,
        sense_ref,
        vec![Point {
            point: [0.0, 0.0, 0.0].into(),
            margin: settings.near_m,
        }],
    )
    .await?;
    let (draw, _) = Spatial::new(client, root, Transform::IDENTITY).await?;
    let lines = Lines::new(client, &draw, Vec::new()).await?;
    Ok(HandRig {
        side,
        ctl: RayController::new(settings),
        onset: PinchOnset::default(),
        gate: IntentGate::new(GateSettings::default()),
        gate_why: None,
        smoother: RaySmoother::default(),
        shared,
        beam,
        beam_spatial,
        sense,
        sense_spatial,
        lines,
        _queries: (beam_query, sense_query),
        _draw: draw,
        drawn: false,
        last_ms: None,
        frames: 0,
    })
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("mode") {
        mode_cli(&args[1..]);
    }
    tracing_subscriber::fmt()
        .compact()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("hand_ray=info".parse().unwrap()),
        )
        .init();
    if std::env::var_os("STARDUST_INSTANCE").is_none() {
        panic!("refusing to guess a server: set STARDUST_INSTANCE explicitly");
    }
    let debug_hits = std::env::var_os("HAND_RAY_DEBUG_HITS").is_some();
    // HAND_RAY_GATE=0 turns the intent gate off (always armed); hover stays quiet either way
    let gate_enabled = std::env::var("HAND_RAY_GATE").map_or(true, |v| v != "0");
    // near reach is tunable without a rebuild (the wrist menu's field sits ~15 cm from the
    // left pinch point, right at the default)
    let mut settings = Settings::default();
    if let Some(m) = std::env::var("HAND_RAY_NEAR_M")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|m| (0.03..=0.5).contains(m))
    {
        settings.near_m = m;
    }
    let (client, root) = Client::connect(&[] as &[&std::path::Path])
        .await
        .expect("connect to the stardust server");

    // hand source: an observe-only handler on a sphere around the user
    let (src_spatial, _) = Spatial::new(&client, &root, Transform::IDENTITY)
        .await
        .expect("source spatial");
    let (field, _) = Field::new(
        &client,
        &src_spatial,
        Shape::Sphere {
            radius: SOURCE_RADIUS_M,
        },
    )
    .await
    .expect("source field");
    let observer = GestureObserver::new(&client, src_spatial.clone(), field.clone(), root.clone())
        .await
        .expect("hand-source observer");

    let mut rigs = Vec::new();
    for side in [Side::Left, Side::Right] {
        rigs.push(
            new_rig(&client, &root, side, settings)
                .await
                .expect("hand rig"),
        );
    }

    let hmd = Tracked::hmd_spatial().await.ok();
    let mode_file = mode_path();
    let (mut mode, from_file) = read_mode(&mode_file);
    for r in &mut rigs {
        r.ctl.settings.lookback_ms = lookback_ms_for(mode);
    }
    let mut shared_profile = SharedProfile::new(profile_dir());
    let mut profile = Profile::starter();
    let mut profile_rev: Option<u64> = None;
    let mut engine = Engine::new(profile.clone());
    let mut motion = MotionEngine::new(&profile);
    let mut adapter = SuisAdapter::new();
    let start = Instant::now();
    info!(
        "RAY_READY mode={} near_m={} gate={gate_enabled} mode_file={} (set={from_file}) hmd={} profile_dir={}",
        mode.as_str(),
        settings.near_m,
        mode_file.display(),
        if hmd.is_some() {
            "tracked"
        } else {
            "unavailable"
        },
        shared_profile.dir().display()
    );

    let mut frames = client.frame_receiver();
    let mut n: u64 = 0;
    let mut head = HeadPose::ASSUMED;
    let mut head_src = "assumed";
    loop {
        let info = tokio::select! {
            f = frames.recv() => match f {
                Ok(info) => info,
                Err(RecvError::Lagged(k)) => { warn!(k, "lagged"); continue; }
                Err(RecvError::Closed) => break,
            },
            _ = client.server().death_notification() => break,
        };
        n += 1;
        let now_ms = start.elapsed().as_secs_f64() * 1000.0;

        // live mode switch and profile hot reload
        if n.is_multiple_of(15) {
            let (m, _) = read_mode(&mode_file);
            if m != mode {
                info!("RAY_MODE {} (was {})", m.as_str(), mode.as_str());
                mode = m;
                for r in &mut rigs {
                    r.smoother.reset();
                    r.ctl.settings.lookback_ms = lookback_ms_for(mode);
                }
            }
        }
        if let Some(update) = shared_profile.poll(Instant::now()) {
            match update {
                SharedUpdate::Activated(a) => {
                    profile = a.profile.clone();
                    profile_rev = Some(a.record.revision);
                }
                SharedUpdate::Starter => {
                    profile = Profile::starter();
                    profile_rev = None;
                }
                SharedUpdate::Unusable(why) => warn!("profile unusable, keeping current: {why}"),
            }
            engine = Engine::new(profile.clone());
            motion = MotionEngine::new(&profile);
            adapter = SuisAdapter::new();
            info!("RAY_PROFILE revision={profile_rev:?}");
        }

        // head pose (for the shoulder estimate)
        if let Some(h) = &hmd
            && !n.is_multiple_of(2)
        {
            match client
                .spatial_interface()
                .get_relative_transform(root.clone(), h.clone())
                .await
            {
                Ok(Ok(t)) => {
                    head = HeadPose {
                        position: Vec3::from(t.translation),
                        orientation: Quat::from(t.rotation),
                    };
                    head_src = "tracked";
                }
                _ => head_src = "assumed",
            }
        }

        // routed hands → clutch
        let snaps = observer.input();
        let inputs = adapter.frame(
            snaps.iter().map(|(m, s)| (m, s.as_ref())),
            info.predicted_display_time,
        );
        let mut seen: HashMap<Side, (TrackKey, TrajectoryPoint, Option<Vec3>, Option<Vec3>)> =
            HashMap::new();
        for input in &inputs {
            let Ok(frame) = engine.push(input.clone()) else {
                continue;
            };
            motion.push(input, &frame);
            if let EngineInput::Observed(s) = input {
                let root = s
                    .joint(JointId::Metacarpal(Finger::Index))
                    .known()
                    .map(|j| Vec3::from(j.position.0));
                // M13: the stable aim anchor (knuckle centroid)
                let j = |f| {
                    s.joint(JointId::Proximal(f))
                        .known()
                        .map(|j| Vec3::from(j.position.0))
                };
                let anchor = match (
                    s.joint(JointId::Wrist).known(),
                    j(Finger::Index),
                    j(Finger::Middle),
                    j(Finger::Ring),
                    j(Finger::Little),
                ) {
                    (Some(w), Some(a), Some(b), Some(c), Some(d)) => {
                        AimAnchor::from_joints(Vec3::from(w.position.0), a, b, c, d)
                    }
                    _ => None,
                };
                seen.entry(s.side()).or_insert((
                    s.track(),
                    TrajectoryPoint::from_sample(s),
                    root,
                    anchor,
                ));
            }
        }

        for rig in &mut rigs {
            rig.frames += 1;
            let dt_s = rig.last_ms.map_or(0.0, |l| ((now_ms - l) / 1000.0) as f32);
            rig.last_ms = Some(now_ms);
            let sample = seen.get(&rig.side);
            let clutch = sample.and_then(|(k, ..)| motion.clutch(*k));
            let geom = sample.and_then(|(_, p, root, anchor)| {
                Some(HandGeom {
                    right: rig.side == Side::Right,
                    pinch: Vec3::from(p.pinch_point()?),
                    aim_root: (*root)?,
                    palm: Vec3::from(p.palm_position()?),
                    palm_normal: Vec3::from(p.palm_normal()?),
                    anchor: *anchor,
                })
            });
            let tracked = geom.is_some();
            let ray = match geom.and_then(|g| ray_for(mode, &g, &head)) {
                Some(raw) => Some(rig.smoother.push(raw, dt_s)),
                None => {
                    rig.smoother.reset();
                    None
                }
            };
            if let Some(g) = geom {
                let _ = rig
                    .sense_spatial
                    .set_local_transform(Transform::from_translation(g.pinch));
            }
            let sensed: Vec<(u64, f32)> = rig
                .sense
                .handler()
                .cache()
                .handlers()
                .await
                .iter()
                .map(|(id, e)| (id.id, e.value.distance))
                .collect();
            let near = tracked && sensed.iter().any(|(_, d)| is_near(*d, &rig.ctl.settings));
            // pinch onset: freezes the aim from before the fingers started closing (M10c)
            let gap = sample.and_then(|(_, p, ..)| {
                let (a, b) = (p.thumb_tip?, p.index_tip?);
                Some(Vec3::from(a).distance(Vec3::from(b)))
            });
            let onset = rig.onset.step(
                now_ms,
                gap,
                matches!(clutch, Some(ClutchState::Held { .. })),
            );
            // the intent gate: the ray is drawn, and a pinch may lock, only while armed
            let curl = sample.and_then(|(_, p, ..)| p.curl());
            let gate_why = rig.gate.step(now_ms, geom.map(|g| (g.pinch, curl)), &head);
            let armed = !gate_enabled || rig.gate.armed();
            let feats = geom.map(|g| gate::features(g.pinch, &head));
            // log arm / disarm transitions (not every settling flicker between disarm reasons)
            let was_live = matches!(rig.gate_why, Some(GateWhy::Armed | GateWhy::Settling));
            let is_live = matches!(gate_why, GateWhy::Armed | GateWhy::Settling);
            if rig.gate_why != Some(gate_why) && (was_live || is_live || rig.gate_why.is_none()) {
                info!(
                    "RAY_GATE {}",
                    json!({
                        "side": side_name(rig.side),
                        "state": gate_why.as_str(),
                        "head": head_src,
                        "forward_m": feats.map(|f| f.forward),
                        "height_m": feats.map(|f| f.height),
                        "dist_head_m": feats.map(|f| f.dist_head),
                        "curl_m": curl,
                        "at_ms": now_ms.round(),
                    })
                );
            }
            rig.gate_why = Some(gate_why);
            let raw_hits: Vec<Hit> = rig
                .beam
                .handler()
                .cache()
                .handlers()
                .await
                .iter()
                .filter(|(_, e)| e.spatial.is_some())
                .map(|(id, e)| Hit {
                    target: id.id,
                    min_distance: e.value.min_distance,
                    deepest: e.value.deepest_point_distance,
                })
                .collect();
            if debug_hits && rig.frames.is_multiple_of(45) && tracked {
                info!(
                    "RAY_HITS {}",
                    json!({"side": side_name(rig.side), "hits": raw_hits.iter().map(|h| json!([h.target, h.min_distance, h.deepest])).collect::<Vec<_>>(), "sensed": sensed})
                );
            }
            let ranked = rank_hits(raw_hits, &rig.ctl.settings);
            let out = rig.ctl.step(FrameIn {
                at_ms: now_ms,
                tracked,
                held: matches!(clutch, Some(ClutchState::Held { .. })),
                suppressed: matches!(clutch, Some(ClutchState::Suppressed(_))),
                near,
                armed,
                onset,
                base: geom.map(|g| g.aim_root),
                gap,
                ray,
                ranked: ranked.clone(),
            });
            // the beam always follows the live ray (hidden or not) so its hits stay current;
            // a lock's final frame uses the last ray
            if let Some(r) = out.ray.or(ray) {
                let _ = rig
                    .beam_spatial
                    .set_local_transform(Transform::from_translation_rotation(
                        r.origin,
                        r.orientation(),
                    ));
            }
            {
                let mut p = rig.shared.lock().unwrap();
                p.emit = !out.send_to.is_empty() && out.ray.is_some();
                p.send_to = out.send_to.clone();
                p.locked = out.capture;
                p.pressed = out.pressed;
                p.select = out.select;
                p.context = out.context;
                p.scroll = out.scroll;
                p.mode = mode.as_str();
            }
            if out.scroll != [0.0, 0.0] {
                info!(
                    "RAY_SCROLL {}",
                    json!({"side": side_name(rig.side), "target": out.locked, "notches": out.scroll, "at_ms": now_ms.round()})
                );
            }
            let lines = ray_lines(&out);
            if !lines.is_empty() || rig.drawn {
                rig.drawn = !lines.is_empty();
                let _ = rig.lines.set_lines(lines);
            }
            // momentum lines of their own (M12): start (velocity), skipped (too slow), stop
            for ev in &out.events {
                let line = match ev {
                    Event::FlingStart {
                        target,
                        velocity,
                        opening_ms,
                    } => Some(
                        json!({"event": "start", "target": target, "velocity_mps": velocity, "speed_mps": glam::Vec2::from(*velocity).length(), "opening_ms": opening_ms.round()}),
                    ),
                    Event::FlingSkipped { target, speed } => {
                        Some(json!({"event": "skipped", "target": target, "speed_mps": speed}))
                    }
                    Event::FlingStop {
                        target,
                        end,
                        ms,
                        travelled_m,
                    } => Some(
                        json!({"event": "stop", "target": target, "end": format!("{end:?}"), "duration_ms": ms.round(), "travelled_m": travelled_m}),
                    ),
                    _ => None,
                };
                if let Some(mut l) = line {
                    l["side"] = json!(side_name(rig.side));
                    l["at_ms"] = json!(now_ms.round());
                    info!("RAY_FLING {l}");
                }
            }
            for ev in &out.events {
                let base = json!({
                    "side": side_name(rig.side),
                    "mode": mode.as_str(),
                    "head": head_src,
                    "at_ms": now_ms.round(),
                    "gate": gate_why.as_str(),
                    "forward_m": feats.map(|f| f.forward),
                    "dist_head_m": feats.map(|f| f.dist_head),
                    "height_m": feats.map(|f| f.height),
                });
                let detail = match ev {
                    Event::Locked {
                        target,
                        distance,
                        correction_deg,
                        from_onset,
                        ..
                    } => {
                        json!({"event": "locked", "target": target, "distance_m": distance, "aim_correction_deg": correction_deg, "aim_from": if *from_onset { "onset" } else { "lookback" }})
                    }
                    Event::Released {
                        target,
                        reason,
                        held_ms,
                    } => {
                        json!({"event": "released", "target": target, "reason": format!("{reason:?}"), "held_ms": held_ms.round()})
                    }
                    Event::PressIgnored { reason } => {
                        json!({"event": "press_ignored", "reason": format!("{reason:?}")})
                    }
                    Event::Visibility { visible, why } => {
                        json!({"event": "visibility", "visible": visible, "why": why})
                    }
                    Event::Gesture {
                        target,
                        gesture,
                        after_ms,
                    } => {
                        json!({"event": "gesture", "target": target, "gesture": format!("{gesture:?}"), "after_ms": after_ms.round()})
                    }
                    Event::Tapped { target, tap } => {
                        json!({"event": "tap", "target": target, "tap": format!("{tap:?}")})
                    }
                    Event::FlingStart { .. }
                    | Event::FlingSkipped { .. }
                    | Event::FlingStop { .. } => {
                        continue;
                    }
                };
                let mut m = base.as_object().unwrap().clone();
                m.extend(detail.as_object().unwrap().clone());
                info!("RAY_EVENT {}", serde_json::Value::Object(m));
            }
            if tracked && rig.frames.is_multiple_of(30) {
                let phase = match rig.ctl.phase() {
                    Phase::Idle => "idle",
                    Phase::Locked { .. } => "locked",
                    Phase::NearOwned => "near_owned",
                    Phase::EmptyPinch => "empty_pinch",
                    Phase::Disarmed => "disarmed_pinch",
                    Phase::Tapping { .. } => "tapping",
                    Phase::Flinging { .. } => "flinging",
                };
                info!(
                    "RAY_STATE {}",
                    json!({
                        "side": side_name(rig.side),
                        "mode": mode.as_str(),
                        "head": head_src,
                        "phase": phase,
                        "visible": out.visible,
                        "near": near,
                        "armed": armed,
                        "gate": gate_why.as_str(),
                        "sending": out.send_to.len(),
                        "gesture": out.gesture.map(|g| format!("{g:?}")),
                        "role": if out.send_to.is_empty() { "none" } else if out.locked.is_some() { "locked" } else if matches!(rig.ctl.phase(), Phase::Idle) && out.ray.is_some() && out.visible { "hover_catchall" } else { "release" },
                        "held": matches!(clutch, Some(ClutchState::Held { .. })),
                        "origin": ray.map(|r| r.origin.to_array()),
                        "dir": ray.map(|r| r.dir.to_array()),
                        "top": ranked.first().map(|h| json!([h.target, h.min_distance, h.deepest])),
                        "hits": ranked.len(),
                    })
                );
            }
            rig.beam.handler().send(info.predicted_display_time).await;
        }
    }
    drop(observer);
    drop(field);
}
