//! The playground (milestone 7): a small physics space on the capture stage that needs each
//! gesture. Filled in by the playground commit; this is the state the rest of the UI reads.

use super::views::PlayView;

#[derive(Default)]
pub struct Playground {
    pub pinches: u32,
    pub palm_ups: u32,
    pub opens: u32,
    pub tossed: u32,
    pub held_ms: f32,
    pub pushed: u32,
}

impl Playground {
    pub fn reset(&mut self) {
        *self = Playground::default();
        tracing::info!(target: "gesture_lab", "LAB_EVENT {}", serde_json::json!({"event": "playground", "detail": {"what": "reset"}}));
    }
    pub fn all_done(&self) -> bool {
        self.tossed >= 3 && self.held_ms >= 2000.0 && self.pushed >= 3
    }
    pub fn view(&self) -> PlayView {
        PlayView {
            rows: vec![
                (
                    "Pinch",
                    self.pinches,
                    format!(
                        "grab and toss a block into the ring ({}/3)",
                        self.tossed.min(3)
                    ),
                    self.tossed >= 3,
                ),
                (
                    "Palm up",
                    self.palm_ups,
                    format!(
                        "hold the light up for 2 s ({:.1} s)",
                        (self.held_ms / 1000.0).min(2.0)
                    ),
                    self.held_ms >= 2000.0,
                ),
                (
                    "Open hand",
                    self.opens,
                    format!("push 3 blocks off the stage ({}/3)", self.pushed.min(3)),
                    self.pushed >= 3,
                ),
            ],
            score: self.tossed * 10 + (self.held_ms / 100.0) as u32 + self.pushed * 5,
        }
    }
}
