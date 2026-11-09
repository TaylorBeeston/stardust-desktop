//! Gravity-aware "up" for palm-orientation features.
//!
//! The server publishes a `stardust-stage` reference (Measured, 0.53: `objects/stage.rs`; in
//! XR it follows the OpenXR stage space, gravity-aligned by the OpenXR spec — Inferred; in
//! flatscreen it is the world identity). [`UpTracker`] reads the stage's +Y expressed in a
//! consumer's reference space a few times a second. Without a stage (or when disabled with
//! `GESTURE_UP_SOURCE=assumed`) consumers fall back to their own space's +Y, and every sample
//! records which one was used (`UpSource`).

use stardust_xr_fusion::{
    client::{Client, ClientHandler},
    spatial::SpatialRef,
    tracked::{Tracked, TrackedExt},
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Tracks the stage's +Y in one reference space. Cheap to poll every frame.
pub struct UpTracker {
    stage: Option<SpatialRef>,
    reference: SpatialRef,
    latest: Arc<Mutex<Option<[f32; 3]>>>,
    last_query: Option<Instant>,
    /// Minimum time between background queries (default 250 ms).
    pub interval: Duration,
}

impl UpTracker {
    /// Looks up the stage reference once; `None` stage means permanent fallback.
    pub async fn new(reference: SpatialRef) -> Self {
        let disabled = std::env::var("GESTURE_UP_SOURCE").is_ok_and(|v| v == "assumed");
        let stage = if disabled {
            None
        } else {
            Tracked::stage_spatial().await.ok()
        };
        UpTracker {
            stage,
            reference,
            latest: Arc::new(Mutex::new(None)),
            last_query: None,
            interval: Duration::from_millis(250),
        }
    }
    /// Whether a stage reference was found (false = permanent +Y fallback).
    pub fn has_stage(&self) -> bool {
        self.stage.is_some()
    }
    /// Latest stage-up in the reference space (None = no stage yet / fallback). Refreshes in
    /// the background at `interval`; never blocks.
    pub fn poll<H: ClientHandler>(&mut self, client: &Arc<Client<H>>) -> Option<[f32; 3]> {
        let stage = self.stage.clone()?;
        if self.last_query.is_none_or(|t| t.elapsed() >= self.interval) {
            self.last_query = Some(Instant::now());
            let (client, reference, latest) =
                (client.clone(), self.reference.clone(), self.latest.clone());
            tokio::spawn(async move {
                if let Ok(Ok(t)) = client
                    .spatial_interface()
                    .get_relative_transform(reference, stage)
                    .await
                {
                    let q = glam::Quat::from(t.rotation);
                    *latest.lock().unwrap() =
                        Some((q * glam::Vec3::Y).normalize_or(glam::Vec3::Y).to_array());
                }
            });
        }
        *self.latest.lock().unwrap()
    }
}
