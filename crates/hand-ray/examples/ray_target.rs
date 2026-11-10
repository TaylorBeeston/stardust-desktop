//! `ray_target`: a 12 cm wireframe box with the same asteroids `Grabbable` that protostar's
//! hexagon launcher, the battery and the desk toys use (`PointerMode::Align` by default, as
//! they do), logging every grab so a drive can check what a ray did to it.
//!
//! Env: `RAY_TARGET_POS=x,y,z` (client-root metres), `RAY_TARGET_MODE=align|parent|move`,
//! `RAY_TARGET_ID=<name>` (log tag; also keeps two targets' config dirs apart),
//! `RAY_TARGET_SIZE=<m>` (box edge; 12 makes a catch-all field around the user, like the
//! cylinder bead's 6 m sphere).
//! Logs `RAY_TARGET {json}`: ready, grab_start, moved (every 5 mm), grab_stop.

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use stardust_xr_asteroids::{
    ClientState, Context, CustomElement as _, Element, Entity, Migrate, Reify, Tasker,
    Transformable as _,
    components::{Grabbable, PointerMode},
    elements::Lines,
};
use stardust_xr_fusion::{
    drawable::{Line, LinePoint},
    fields::Shape,
    types::{QuatF, Vec3F, rgba_linear},
};
use tracing::info;

const SIZE: f32 = 0.12;

#[derive(Debug, Serialize, Deserialize)]
struct State {
    pos: Vec3F,
    rot: QuatF,
    #[serde(skip)]
    logged: Option<[f32; 3]>,
    #[serde(skip)]
    grabbing: bool,
}
impl Default for State {
    fn default() -> Self {
        State {
            pos: [0.0, -0.3, -1.2].into(),
            rot: Quat::IDENTITY.into(),
            logged: None,
            grabbing: false,
        }
    }
}
impl Migrate for State {
    type Old = State;
}

fn tag() -> String {
    std::env::var("RAY_TARGET_ID").unwrap_or_else(|_| "target".into())
}
fn log(what: &str, s: &State) {
    let p = Vec3::from(s.pos);
    info!(
        "RAY_TARGET {}",
        serde_json::json!({"id": tag(), "what": what, "pos": [p.x, p.y, p.z]})
    );
}

impl ClientState for State {
    const APP_ID: &'static str = "io.github.TaylorBeeston.RayTarget";
    fn initial_state_update(&mut self) {
        if let Some(v) = std::env::var("RAY_TARGET_POS").ok().and_then(|s| {
            let v: Vec<f32> = s
                .split(',')
                .map(|p| p.trim().parse().ok())
                .collect::<Option<_>>()?;
            (v.len() == 3).then(|| [v[0], v[1], v[2]])
        }) {
            self.pos = v.into();
        }
        self.rot = Quat::IDENTITY.into();
        log("ready", self);
    }
}

fn cube_lines() -> Vec<Line> {
    let h = SIZE / 2.0;
    let c = rgba_linear!(0.2, 1.0, 0.45, 1.0);
    let p = |x: f32, y: f32, z: f32| LinePoint {
        point: [x * h, y * h, z * h].into(),
        thickness: 0.004,
        color: c,
    };
    let face = |z: f32| Line {
        points: vec![
            p(-1.0, -1.0, z),
            p(1.0, -1.0, z),
            p(1.0, 1.0, z),
            p(-1.0, 1.0, z),
        ],
        cyclic: true,
    };
    let mut lines = vec![face(-1.0), face(1.0)];
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        lines.push(Line {
            points: vec![p(x, y, -1.0), p(x, y, 1.0)],
            cyclic: false,
        });
    }
    lines
}

impl Reify for State {
    fn reify(
        &self,
        _context: &Context,
        _tasks: impl Tasker<Self>,
        _props: (),
    ) -> impl Element<Self> {
        let mode = match std::env::var("RAY_TARGET_MODE").as_deref() {
            Ok("parent") => PointerMode::Parent,
            Ok("move") => PointerMode::Move,
            _ => PointerMode::Align,
        };
        let size = std::env::var("RAY_TARGET_SIZE")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(SIZE);
        Entity::new(Shape::Box {
            size: [size; 3].into(),
        })
        .pos(self.pos)
        .rot(self.rot)
        .component(
            Grabbable::new(|state: &mut State, pose| {
                state.pos = pose.position;
                state.rot = pose.orientation;
                let p = Vec3::from(state.pos);
                if state
                    .logged
                    .is_none_or(|l| Vec3::from(l).distance(p) > 0.005)
                {
                    state.logged = Some(p.to_array());
                    log("moved", state);
                }
            })
            .grab_start(|state: &mut State| {
                state.grabbing = true;
                log("grab_start", state);
            })
            .grab_stop(|state: &mut State| {
                state.grabbing = false;
                log("grab_stop", state);
            })
            .pointer_mode(mode),
        )
        .build()
        .child(Lines::new(cube_lines()).build())
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    tracing_subscriber::fmt()
        .compact()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("ray_target=info".parse().unwrap()),
        )
        .init();
    if std::env::var_os("STARDUST_INSTANCE").is_none() {
        panic!("refusing to guess a server: set STARDUST_INSTANCE explicitly");
    }
    stardust_xr_asteroids::client::run::<State>(&[])
        .await
        .unwrap();
}
