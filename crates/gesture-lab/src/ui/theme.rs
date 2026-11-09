//! The lab's whole visual vocabulary: palette, type scale, sizes and motion. Every colour
//! and text size in the UI comes from here (see docs/gesture-lab/DESIGN.md for the why).

use stardust_xr_fusion::types::{Color, rgba_linear};

/// A palette colour as linear RGB (converted from the sRGB hex in DESIGN.md).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone(pub [f32; 3]);

pub const VOID: Tone = Tone([0.0033, 0.0048, 0.0103]); // #0B0F1A
pub const SLATE: Tone = Tone([0.0116, 0.0176, 0.0331]); // #1C2433
pub const MIST: Tone = Tone([0.2623, 0.3050, 0.4020]); // #8C96AA
pub const BONE: Tone = Tone([0.8070, 0.7605, 0.6724]); // #E8E2D6
pub const AMBER: Tone = Tone([0.8879, 0.3813, 0.1022]); // #F2A65A
pub const ICE: Tone = Tone([0.1683, 0.5776, 0.8879]); // #72C8F2
pub const ROSE: Tone = Tone([0.8388, 0.1946, 0.2159]); // #EC7A80

/// The whole palette (5–7 named colours; the brief's limit). Shades of these (`k`, `mix`,
/// alpha) are allowed; new hues are not.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the palette's single listing, checked by tests")
)]
pub const PALETTE: [(&str, Tone); 7] = [
    ("VOID", VOID),
    ("SLATE", SLATE),
    ("MIST", MIST),
    ("BONE", BONE),
    ("AMBER", AMBER),
    ("ICE", ICE),
    ("ROSE", ROSE),
];

impl Tone {
    pub const fn a(self, alpha: f32) -> Color {
        rgba_linear!(self.0[0], self.0[1], self.0[2], alpha)
    }
    pub const fn c(self) -> Color {
        self.a(1.0)
    }
    /// Linear RGBA for baked vertex colours.
    pub const fn v(self, alpha: f32) -> [f32; 4] {
        [self.0[0], self.0[1], self.0[2], alpha]
    }
    /// `self` scaled in brightness (a shade of the same palette colour, not a new hue).
    pub fn k(self, gain: f32) -> Tone {
        Tone(self.0.map(|x| x * gain))
    }
    pub fn mix(self, other: Tone, t: f32) -> Tone {
        let t = t.clamp(0.0, 1.0);
        Tone([0, 1, 2].map(|i| self.0[i] + (other.0[i] - self.0[i]) * t))
    }
}

/// Type scale: `character_height` (em) in metres, sized by visual angle at the touch
/// distance `TOUCH_R` (DISPLAY 3.0°, TITLE 2.0°, BODY 1.43°, CAPTION 1.06°).
pub const DISPLAY: f32 = 0.024;
pub const TITLE: f32 = 0.016;
pub const BODY: f32 = 0.0115;
pub const CAPTION: f32 = 0.0085;

/// Eye-to-panel distance for everything you poke (Meta: 42–46 cm for direct touch).
pub const TOUCH_R: f32 = 0.46;
/// Smallest hit area edge and the gap between adjacent hit areas (Microsoft 3.2 cm,
/// Meta ≥ 22 mm targets with 12 mm spacing; we keep a margin over both).
#[cfg_attr(not(test), allow(dead_code, reason = "enforced by the layout tests"))]
pub const MIN_TARGET: f32 = 0.040;
#[cfg_attr(not(test), allow(dead_code, reason = "enforced by the layout tests"))]
pub const MIN_GAP: f32 = 0.014;

/// Motion: critically damped follow rates (1/s). Higher = snappier.
pub const EASE_FAST: f32 = 18.0; // hover, press
pub const EASE_CALM: f32 = 7.0; // meters, needles, step transitions
/// Periodic motion stays far below WCAG's 3 flashes/s.
pub const BREATH_HZ: f32 = 0.25;
pub const PULSE_HZ: f32 = 0.5;

#[cfg(test)]
mod tests {
    use super::*;

    fn lum(t: Tone) -> f32 {
        0.2126 * t.0[0] + 0.7152 * t.0[1] + 0.0722 * t.0[2]
    }
    fn contrast(a: Tone, b: Tone) -> f32 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn every_text_colour_meets_wcag_aa_on_every_surface() {
        for fg in [BONE, MIST, AMBER, ICE, ROSE] {
            for bg in [VOID, SLATE] {
                assert!(
                    contrast(fg, bg) >= 4.5,
                    "{fg:?} on {bg:?}: {}",
                    contrast(fg, bg)
                );
            }
        }
    }

    #[test]
    fn smallest_text_is_in_microsofts_comfortable_band_at_touch_distance() {
        // cap height ≈ 0.7 em; Microsoft: comfortable 0.65°–0.8° at 45 cm (5.1–6.3 mm)
        let cap_deg = (CAPTION * 0.7 / TOUCH_R).atan().to_degrees();
        assert!(cap_deg >= 0.65, "{cap_deg}");
        let scale = [DISPLAY, TITLE, BODY, CAPTION];
        assert!(scale.windows(2).all(|w| w[0] > w[1]));
    }

    #[test]
    fn palette_is_five_to_seven_distinct_colours() {
        assert!((5..=7).contains(&PALETTE.len()));
        for (i, a) in PALETTE.iter().enumerate() {
            for b in &PALETTE[i + 1..] {
                assert_ne!(a.1, b.1, "{} = {}", a.0, b.0);
            }
        }
    }

    const _: () = assert!(
        BREATH_HZ < 1.0 && PULSE_HZ < 1.0,
        "periodic motion must stay far below 3 Hz (WCAG 2.3.1)"
    );
}
