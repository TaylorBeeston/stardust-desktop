//! `ray_panel`: a stand-in desktop panel for the private-server drives (M11). It consumes a
//! Pointer exactly the way the cylinder panels do (`cylinder-shell/src/curved_pointer.rs`):
//! the nearest hovering pointer drives motion, its `"scroll"` datamap is forwarded as wheel
//! axis events whenever non-zero, and `"select"` / `"context"` > 0.5 are the left / right
//! buttons through a molecules `SingleAction`. Instead of a Wayland surface it logs
//! `RAY_PANEL {json}`: ready, button (left/right, down/up), axis ([x, y] notches) and a motion
//! count, so a drive can check what a desktop window would have received.
//!
//! Env: `RAY_PANEL_POS=x,y,z` (client-root metres; the panel faces the origin).

#![allow(
    clippy::mutable_key_type,
    reason = "InputMethod (a gluon Ref proxy) hashes by its stable ref identity; molecules keys its InputQueue map the same way"
)]

use glam::{Quat, Vec3};
use gluon_ipc::Liveness as _;
use serde_json::json;
use stardust_xr_fusion::{
    client::Client,
    drawable::{Line, LinePoint, Lines, LinesExt as _},
    fields::{Field, FieldExt as _, Shape},
    spatial::{Spatial, SpatialExt as _, Transform},
    suis::InputDataType,
    types::rgba_linear,
};
use stardust_xr_molecules::input_action::{InputQueue, SingleAction};
use tokio::sync::broadcast::error::RecvError;
use tracing::info;

const W: f32 = 1.2;
const H: f32 = 0.7;

fn log(what: serde_json::Value) {
    info!("RAY_PANEL {what}");
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    tracing_subscriber::fmt()
        .compact()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("ray_panel=info".parse().unwrap()),
        )
        .init();
    if std::env::var_os("STARDUST_INSTANCE").is_none() {
        panic!("refusing to guess a server: set STARDUST_INSTANCE explicitly");
    }
    let pos = std::env::var("RAY_PANEL_POS")
        .ok()
        .and_then(|s| {
            let v: Vec<f32> = s
                .split(',')
                .map(|p| p.trim().parse().ok())
                .collect::<Option<_>>()?;
            (v.len() == 3).then(|| Vec3::new(v[0], v[1], v[2]))
        })
        .unwrap_or(Vec3::new(0.0, 0.0, -1.2));
    let (client, root) = Client::connect(&[] as &[&std::path::Path])
        .await
        .expect("connect to the (private) stardust server");
    // face the origin (the eye point): local +Z toward it
    let facing = (-pos).normalize_or_zero();
    let rot = Quat::from_rotation_arc(
        Vec3::Z,
        if facing == Vec3::ZERO {
            Vec3::Z
        } else {
            facing
        },
    );
    let (spatial, spatial_ref) = Spatial::new(
        &client,
        &root,
        Transform::from_translation_rotation(pos, rot),
    )
    .await
    .expect("panel spatial");
    let (field, _) = Field::new(
        &client,
        &spatial,
        Shape::Box {
            size: [W, H, 0.02].into(),
        },
    )
    .await
    .expect("panel field");
    let queue = InputQueue::new(&client, spatial.clone(), field.clone(), spatial_ref)
        .await
        .expect("panel input queue");
    let c = rgba_linear!(0.4, 0.6, 1.0, 1.0);
    let p = |x: f32, y: f32| LinePoint {
        point: [x, y, 0.0].into(),
        thickness: 0.006,
        color: c,
    };
    let _lines = Lines::new(
        &client,
        &spatial,
        vec![Line {
            points: vec![
                p(-W / 2.0, -H / 2.0),
                p(W / 2.0, -H / 2.0),
                p(W / 2.0, H / 2.0),
                p(-W / 2.0, H / 2.0),
            ],
            cyclic: true,
        }],
    )
    .await
    .expect("panel outline");
    log(json!({"what": "ready", "pos": pos.to_array()}));

    let mut left = SingleAction::default();
    let mut right = SingleAction::default();
    let mut motion_frames: u64 = 0;
    let mut raw_keys = (false, false, 0usize);
    let mut frames = client.frame_receiver();
    loop {
        tokio::select! {
            f = frames.recv() => match f {
                Ok(_) => {}
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => break,
            },
            _ = client.server().death_notification() => break,
        }
        queue.handle_events();
        let is_pointer = |s: &stardust_xr_molecules::input_action::InputSnapshot| {
            matches!(s.input(), InputDataType::Pointer { .. })
        };
        // the nearest hovering pointer drives motion and scroll (curved_pointer's `best`)
        let input = queue.input();
        let best = input
            .values()
            .filter(|s| is_pointer(s))
            .min_by(|a, b| a.distance().total_cmp(&b.distance()));
        // raw key changes as delivered (debug: what reached the panel, before SingleAction)
        let now = (
            best.is_some_and(|s| s.datamap_f32("select") > 0.5),
            best.is_some_and(|s| s.datamap_f32("context") > 0.5),
            input.len(),
        );
        if now != raw_keys {
            log(json!({"what": "raw", "select": now.0, "context": now.1, "inputs": now.2}));
            raw_keys = now;
        }
        if let Some(snap) = best {
            motion_frames += 1;
            if motion_frames % 30 == 1 {
                log(json!({"what": "motion", "frames": motion_frames}));
            }
            let scroll = snap.datamap_vec2("scroll");
            if scroll.x != 0.0 || scroll.y != 0.0 {
                log(json!({"what": "axis", "notches": [scroll.x, scroll.y]}));
            }
        }
        for (action, key, name) in [
            (&mut left, "select", "left"),
            (&mut right, "context", "right"),
        ] {
            action.update(false, &queue, is_pointer, |s| s.datamap_f32(key) > 0.5);
            if action.actor_started() {
                log(json!({"what": "button", "button": name, "state": "down"}));
            }
            if action.actor_stopped() {
                log(json!({"what": "button", "button": name, "state": "up"}));
            }
        }
    }
    drop(queue);
    drop(field);
}
