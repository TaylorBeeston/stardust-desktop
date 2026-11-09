//! Gestures in a plain fusion + molecules client (no asteroids): an `InputQueue` like any
//! molecules app, plus a `GestureRecognizer` fed from it every frame.
//!
//! ```text
//! cargo run -p stardust-gestures --example queue_recognizer   # STARDUST_INSTANCE must be set
//! ```

use stardust_gestures::hand_gestures::GestureTransition;
use stardust_gestures::{GestureRecognizer, UpTracker, gestures};
use stardust_xr_fusion::{
    client::Client,
    fields::{Field, FieldExt as _, Shape},
    spatial::{Spatial, SpatialExt as _, Transform},
};
use stardust_xr_molecules::input_action::InputQueue;
use std::sync::Arc;
use tokio::sync::broadcast::error::RecvError;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new("info"))
        .init();
    let (client, root) = Client::connect(&[]).await?;
    let client = Arc::new(client);

    // An ordinary molecules input queue on a 15 cm sphere.
    let (spatial, space) = Spatial::new(
        &client,
        &root,
        Transform::from_translation([0.0, -0.24, -0.42]),
    )
    .await?;
    let (field, _) = Field::new(&client, &spatial, Shape::Sphere { radius: 0.15 }).await?;
    let queue = InputQueue::new(&client, spatial, field, space.clone()).await?;

    // The gesture part: a recognizer, and gravity's "up" for palm-up (optional).
    let mut recognizer = GestureRecognizer::new();
    let mut up = UpTracker::new(space).await;

    let mut frames = client.frame_receiver();
    loop {
        let info = match frames.recv().await {
            Ok(info) => info,
            Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => return Ok(()),
        };
        queue.handle_events();
        // every frame, not only when handle_events() reports a change: holds need time
        recognizer.set_up(up.poll(&client));
        let update = recognizer.update_from_queue(&queue, info.predicted_display_time);
        if let Some(status) = &update.status {
            tracing::info!("EXAMPLE_EVENT profile {}", status.short());
        }
        for e in &update.events {
            if e.transition == GestureTransition::Completed
                && (e.gesture_name == gestures::INDEX_PINCH
                    || e.gesture_name == gestures::PALM_UP_HOLD)
            {
                tracing::info!(
                    "EXAMPLE_EVENT {} completed (profile revision {})",
                    e.gesture_name,
                    e.profile_revision
                );
            }
        }
    }
}
