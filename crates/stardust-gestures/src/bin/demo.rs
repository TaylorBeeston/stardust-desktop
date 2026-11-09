//! stardust-gestures-demo (io.github.TaylorBeeston.GestureDemo)
//!
//! The smallest adopting client: one `Gesture` element (that one line is the whole
//! integration) plus a *capture pad* that deliberately captures the pointer while you hold
//! `select` on it, so observe-only behaviour during someone else's capture is observable.
//! Logs `DEMO_EVENT {...}` lines for verification. Performs no actions.

#![allow(
    clippy::mutable_key_type,
    reason = "InputMethod (a gluon Ref proxy) hashes by its stable ref identity; molecules keys its InputQueue map the same way"
)]

use serde::{Deserialize, Serialize};
use serde_json::json;
use stardust_gestures::{Gesture, GestureFrame, ProfileStatus, Scope};
use stardust_xr_asteroids::{
    ClientState, Component, ComponentCreateInfo, Context, CustomElement as _, Element, Entity,
    Inners, Migrate, Reify, Tasker, Transformable as _,
    elements::{Spatial as SpatialEl, Text},
};
use stardust_xr_fusion::{
    client::FrameInfo, fields::Shape, suis::InputDataType, types::rgba_linear,
};
use stardust_xr_molecules::input_action::InputQueue;
use std::collections::HashSet;

/// Where hands are observed: the Gesture Lab's capture stage (`gesture_lab::STAGE_PALM`), so
/// the lab, this demo and the simulated hand used in verification all watch the same hand.
const ZONE: [f32; 3] = [0.0, -0.26, -0.43];
const PAD: [f32; 3] = [0.66, -0.30, -0.45];

fn log(event: &str, detail: serde_json::Value) {
    tracing::info!(target: "stardust_gestures_demo", "DEMO_EVENT {}", json!({"event": event, "detail": detail}));
}

/// (local, global, global pointers, honoured, not honoured, global live, local pointers, local hands)
type Stats = (usize, usize, usize, usize, usize, bool, usize, usize);

#[derive(Default, Serialize, Deserialize)]
struct Demo {
    #[serde(skip)]
    completed: u32,
    #[serde(skip)]
    scope: String,
    #[serde(skip)]
    profile: String,
    #[serde(skip)]
    pad_captured: bool,
    #[serde(skip)]
    pad_order: Option<u32>,
    #[serde(skip)]
    last_stats: Option<Stats>,
}
impl Migrate for Demo {
    type Old = Self;
}

/// Deliberate capture: holds the pointer's capture while `select` is held on the pad.
#[derive(Debug, Clone, Copy)]
struct CapturePad;
pub struct PadInner {
    queue: InputQueue,
    requested: HashSet<stardust_xr_fusion::suis::InputMethod>,
}
impl Component<Demo> for CapturePad {
    type Inner = PadInner;
    type Error = stardust_xr_fusion::Error;
    async fn create_inner(
        &self,
        context: &Context,
        info: ComponentCreateInfo<'_>,
    ) -> Result<PadInner, Self::Error> {
        let queue = InputQueue::new(
            &context.stardust_client,
            info.spatial.clone(),
            info.field.clone(),
            info.parent_space.clone(),
        )
        .await?;
        Ok(PadInner {
            queue,
            requested: HashSet::new(),
        })
    }
    fn diff(
        &self,
        _: &Self,
        _: &Context,
        _: ComponentCreateInfo<'_>,
        _: &mut Inners<'_, Demo, Self>,
    ) {
    }
    fn frame(
        &self,
        _: &Context,
        _: &FrameInfo,
        state: &mut Demo,
        inners: &mut Inners<'_, Demo, Self>,
    ) {
        let inner = inners.self_inner();
        inner.queue.handle_events();
        let mut captured = false;
        for (m, snap) in inner.queue.input() {
            if !matches!(snap.input(), InputDataType::Pointer { .. }) {
                continue;
            }
            let select = snap.datamap_f32("select") > 0.5;
            if select && snap.distance() <= 0.0 && inner.requested.insert(m.clone()) {
                inner.queue.start_capture(&snap);
            }
            if !select && inner.requested.remove(&m) {
                inner.queue.release_capture(&snap);
            }
            captured |= snap.captured();
            if Some(snap.semantic.order) != state.pad_order {
                state.pad_order = Some(snap.semantic.order);
                log(
                    "capture_pad_order",
                    json!({"order": snap.semantic.order, "captured": snap.captured()}),
                );
            }
        }
        if captured != state.pad_captured {
            state.pad_captured = captured;
            log("capture_pad", json!({"captured": captured}));
        }
    }
}

impl Reify for Demo {
    fn reify(
        &self,
        _context: &Context,
        _tasks: impl Tasker<Self>,
        _props: (),
    ) -> impl Element<Self> {
        let white = rgba_linear!(0.9, 0.95, 1.0, 1.0);
        SpatialEl::default()
            .build()
            // ---- the whole integration ----
            .child(
                Gesture::any()
                    .radius(0.12)
                    .global(true)
                    .pos(ZONE)
                    .on_start(|_: &mut Demo, e| log("gesture", json!({"gesture": e.gesture_name, "transition": "started", "revision": e.profile_revision, "epoch": e.recognition_epoch.0, "hash": e.definition_hash})))
                    .on_complete(|s: &mut Demo, e| {
                        s.completed += 1;
                        log("gesture", json!({"gesture": e.gesture_name, "transition": "completed", "revision": e.profile_revision, "epoch": e.recognition_epoch.0, "hash": e.definition_hash}))
                    })
                    .on_end(|_: &mut Demo, e| log("gesture", json!({"gesture": e.gesture_name, "transition": "ended", "revision": e.profile_revision})))
                    .on_cancel(|_: &mut Demo, e| log("gesture", json!({"gesture": e.gesture_name, "transition": format!("{:?}", e.transition), "revision": e.profile_revision})))
                    .on_scope(|s: &mut Demo, sc: &Scope| {
                        s.scope = match sc {
                            Scope::Global { honoured_by } => format!("GLOBAL (observe-only honoured by {honoured_by} method(s))"),
                            Scope::AppLocal { reason } => format!("app-local: {reason}"),
                        };
                        log("scope", json!({"global": matches!(sc, Scope::Global { .. }), "text": s.scope}));
                    })
                    .on_profile(|s: &mut Demo, p: &ProfileStatus| {
                        s.profile = p.short();
                        let rev = match p { ProfileStatus::Active { revision, .. } => Some(*revision), _ => None };
                        log("profile", json!({"status": s.profile, "revision": rev}));
                    })
                    .on_frame(|s: &mut Demo, f: &GestureFrame| {
                        let k = (f.local_methods, f.global_methods, f.global_pointer_methods, f.honoured_methods, f.not_honoured_methods, f.global_live, f.local_pointer_methods, f.local_hand_methods);
                        if s.last_stats != Some(k) {
                            s.last_stats = Some(k);
                            log("stats", json!({"local_methods": k.0, "global_methods": k.1, "global_pointer_methods": k.2, "honoured_methods": k.3, "not_honoured_methods": k.4, "global_live": k.5, "local_pointer_methods": k.6, "local_hand_methods": k.7}));
                        }
                    })
                    .build(),
            )
            // ---- verification-only capture pad ----
            .child(Entity::new(Shape::Box { size: [0.14, 0.07, 0.02].into() }).pos(PAD).component(CapturePad).build())
            .child(Text::new(if self.pad_captured { "CAPTURE PAD: captured (hold select)" } else { "CAPTURE PAD (hold select to capture)" }).character_height(0.012).color(white).pos([PAD[0] - 0.07, PAD[1] + 0.012, PAD[2] + 0.012]).build())
            .child(
                Text::new(wrap(&format!("stardust-gestures demo\nscope: {}\nprofile: {}\ncompleted gestures: {}", self.scope, self.profile, self.completed), 64))
                    .character_height(0.011)
                    .color(white)
                    .pos([0.42, -0.42, -0.45])
                    .build(),
            )
    }
}

/// Keep status lines inside the 1280×720 verification view (long reasons used to clip).
fn wrap(text: &str, width: usize) -> String {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut cur = String::new();
        for word in line.split(' ') {
            if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > width {
                out.push(std::mem::take(&mut cur));
                cur.push_str("  ");
            } else if !cur.is_empty() && !cur.ends_with("  ") {
                cur.push(' ');
            }
            cur.push_str(word);
        }
        out.push(cur);
    }
    out.join("\n")
}

impl ClientState for Demo {
    const APP_ID: &'static str = "io.github.TaylorBeeston.GestureDemo";
    fn initial_state_update(&mut self) {
        // projected for the verification camera (origin, −Z, 100° vertical FOV, 1280×720)
        let screen = |p: [f32; 3]| {
            let f = 360.0 / (50f32).to_radians().tan();
            (
                (640.0 + p[0] / -p[2] * f).round() as i32,
                (360.0 - p[1] / -p[2] * f).round() as i32,
            )
        };
        for (name, p) in [("capture pad", PAD), ("gesture zone", ZONE)] {
            let (x, y) = screen(p);
            tracing::info!(target: "stardust_gestures_demo", "UI_TARGET demo \"{name}\" {x} {y}");
        }
        log(
            "open",
            json!({"profile_dir": stardust_gestures::profile::profile_dir(), "observer_interface": stardust_gestures::OBSERVER_INTERFACE}),
        );
    }
    fn on_frame(&mut self, _: &Context, _: &FrameInfo) {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(
            || tracing::info!(target: "stardust_gestures_demo", "STARDUST_GESTURES_DEMO_READY"),
        );
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    tracing_subscriber::fmt()
        .compact()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("stardust_gestures_demo=info".parse().unwrap()),
        )
        .init();
    if std::env::var_os("STARDUST_INSTANCE").is_none() {
        eprintln!("refusing to guess a Stardust server: set STARDUST_INSTANCE");
        std::process::exit(2);
    }
    stardust_xr_asteroids::client::run::<Demo>(&[])
        .await
        .expect("demo client");
}
