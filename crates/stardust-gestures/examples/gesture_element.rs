//! The smallest asteroids adoption: count pinches made inside a 15 cm sphere.
//!
//! ```text
//! cargo run -p stardust-gestures --example gesture_element   # STARDUST_INSTANCE must be set
//! ```
//! The `Gesture` element below is the whole integration. It recognises with whatever profile
//! the Gesture Lab activated (or the starter profile), hot-reloads it, and never captures
//! input, so it composes with any other UI under the same hand.

use serde::{Deserialize, Serialize};
use stardust_gestures::{Gesture, ProfileStatus, gestures};
use stardust_xr_asteroids::{
    ClientState, Context, CustomElement as _, Element, Migrate, Reify, Tasker, Transformable as _,
    client::run,
    elements::{Spatial, Text},
};

/// Where the gesture sphere sits (client-root metres): in front of you, below eye level,
/// where a resting hand is (the Gesture Lab's capture stage uses the same spot).
const AT: [f32; 3] = [0.0, -0.26, -0.43];

#[derive(Default, Serialize, Deserialize)]
struct PinchCounter {
    #[serde(skip)]
    pinches: u32,
}
impl Migrate for PinchCounter {
    type Old = Self;
}
impl ClientState for PinchCounter {
    const APP_ID: &'static str = "org.example.stardust_gestures.PinchCounter";
}

impl Reify for PinchCounter {
    fn reify(
        &self,
        _context: &Context,
        _tasks: impl Tasker<Self>,
        _props: (),
    ) -> impl Element<Self> {
        Spatial::default()
            .build()
            .child(
                Gesture::new(gestures::INDEX_PINCH)
                    .radius(0.15)
                    .pos(AT)
                    .on_complete(|s: &mut PinchCounter, e| {
                        s.pinches += 1;
                        tracing::info!(
                            "EXAMPLE_EVENT pinch completed (total {}, profile revision {})",
                            s.pinches,
                            e.profile_revision
                        );
                    })
                    .on_profile(|_: &mut PinchCounter, p: &ProfileStatus| {
                        tracing::info!("EXAMPLE_EVENT profile {}", p.short())
                    })
                    .build(),
            )
            .child(
                Text::new(format!("pinches: {}", self.pinches))
                    .character_height(0.02)
                    .pos([AT[0] + 0.18, AT[1], AT[2]])
                    .build(),
            )
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new("info"))
        .init();
    run::<PinchCounter>(&[]).await.expect("stardust client");
}
