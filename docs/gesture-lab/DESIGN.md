# Gesture Lab: visual design

Milestone 6. This note was written before any of the redesign code, and is updated as the renders come back. **Measured** = read from a render, log or computation; **Inferred** = deduced from that; **Guess** = taste or a proposal.

## What was wrong (the "before" render, evidence `20261109-075325-3436968`)

- **A debug dump as the first view.** Two columns of dense raw text and 22 identical outline buttons in four rows, all equally loud.
- **Too wide for a headset.** At 0.45 m the panel spanned x = ±0.85 m, about ±62° of azimuth (Measured from the layout constants). Comfortable central vision is roughly ±30° (Apple HIG and WWDC23, below).
- **Too tight for fingertips.** Buttons were 150 × 48 mm with **7 mm** vertical and 10 mm horizontal gaps. That is below Meta's 12 mm spacing between adjacent touch targets (Measured: 0.055 m row pitch − 0.048 m height).
- **No depth at all.** The capture zone was a wireframe circle seen face-on, and the hand was drawn with 3 mm lines seen edge-on. The ghost was a flat magenta copy floating 16 cm to the side of the hand, so you could never actually line up with it.
- **Colour carried meaning on its own.** Row tints, the hand turning green on pinch, and PASSED/FAILED shown only as words in a text column.

## Art direction

A calm, precise instrument: a luthier's bench crossed with a planetarium.
- **Space and light:** dark space, a few softly lit surfaces, one warm accent (amber: *you, now, act*) and one cool accent (ice: *guide, reference, done*).
- **Glow:** restrained, only where attention should go.
- **Lighting:** the server lights models with ambient light only (`AmbientLight` 1000, no directional light, tonemapping off; Measured from the server source). So all shading is **baked into vertex colours** on unlit meshes, and the lab never changes the shared sky or lighting.

### Palette (`theme.rs`; the only colours in the UI, alpha variants allowed)

| Name | sRGB | Use |
|---|---|---|
| `VOID` | `#0B0F1A` | backplates, wells (deep blue-black, never pure black) |
| `SLATE` | `#1C2433` | raised surfaces: button bodies, rails, dial bodies |
| `MIST` | `#8C96AA` | secondary text, ticks, inactive outlines |
| `BONE` | `#E8E2D6` | primary text (warm off-white, below `#EBEBEB` per Microsoft) |
| `AMBER` | `#F2A65A` | warm accent: the live hand, the current step, primary actions, "aligned" |
| `ICE` | `#72C8F2` | cool accent: ghost, guidance, completed steps, passed |
| `ROSE` | `#EC7A80` | recording, failed, destructive (never alone: always with a glyph and a word) |

Contrast for text (WCAG relative luminance, Measured):
- Bone on Void 14.8:1, Bone on Slate 12.1:1.
- Mist on Void 6.4:1, Mist on Slate 5.2:1.
- Amber on Void 9.5:1, Ice on Void 10.3:1, Rose on Void 7.0:1.

Every pair clears WCAG AA (4.5:1).

### Type scale (`theme.rs`; `character_height` is the em size in metres, see the server's `text.rs`)

Sizes are set by visual angle at the touch distance of 0.46 m. The angles are em sizes; cap height ≈ 0.7 em (Inferred for a typical sans).

| Name | em | Angle at 0.46 m | Use |
|---|---|---|---|
| `DISPLAY` | 24 mm | 3.0° | step title, wordmark |
| `TITLE` | 16 mm | 2.0° | primary button labels, section headings |
| `BODY` | 11.5 mm | 1.43° | instructions, values |
| `CAPTION` | 8.5 mm | 1.06° (cap ≈ 6 mm ≈ 0.74°) | units, chip labels, inspector readout. Smallest text anywhere |

The server renders all text bold (`Weight::BOLD`, Measured in `text.rs`), so there is no light weight to avoid.

## VR comfort and legibility (guidance used)

| Topic | Guidance | What the lab does |
|---|---|---|
| Touch distance | Meta, *Hands UI best practices*: direct-touch panels at **42–46 cm**; avoid the 0.5–0.8 m "middle distance" where hover shows but you can't reach. | The touch panel sits on a cylinder of radius **0.46 m** around the eye point. The brief said 0.5–0.8 m; Meta's touch guidance wins for pokeable UI (see "Decisions"). |
| Text size | Microsoft, *Typography* / *Text in Unity*: at 45 cm, minimum legible 0.4–0.5° (3.1–3.9 mm); comfortable 0.65–0.8° (5.1–6.3 mm). | The smallest text (Caption, cap ≈ 6 mm) sits in the comfortable band. Body and above are larger. White-ish text on a dark backplate. |
| Target size | Microsoft, *Buttons*: 3.2 × 3.2 cm recommended for direct interaction at 45 cm (1.6 cm minimum). Meta: ≥ 22 × 22 mm physical. | Every pokeable target is **≥ 40 mm** in both directions; primary buttons are 170 × 52 mm. |
| Spacing | Meta, *Hands UI best practices*: **12 mm** between adjacent interactables. | ≥ 14 mm between every pair of hit areas. A unit test checks it in world millimetres. |
| Field of view | Apple HIG, *Spatial layout*, and WWDC23 *Principles of spatial design*: keep main content centred; the edges of the view are less comfortable. | Primary content stays within about ±32° azimuth and +20°/−20° elevation. The capture stage sits below and in front, where hands rest. The inspector opens on demand at about −45°, turned to face you. |
| Curvature | **No published radius found.** This is the brief's request; the radius is a **Guess** (equal focal distance across the panel). | The backplate is a cylindrical section of radius 0.46 m centred on the eye. Every control is a flat tile tangent to it, turned toward the eye. |
| Large bright areas | Microsoft, *Color, light and materials*: large bright areas cause eye fatigue; use dark backplates and about RGB 235 rather than pure white. Meta: avoid pure `#FFFFFF`/`#000000`. | Backplates are `VOID` at about 88% alpha. The brightest surfaces are text, thin accent strokes and small glows. No large light fills. |
| Flicker | W3C WCAG 2.3.1: no more than three flashes in any second. | All motion is continuous easing. The only periodic effects are the ghost's breathing (0.25 Hz) and the next-step pulse (0.5 Hz), both well under 3 Hz and low in luminance change. The celebration is a single expanding ring. |

Sources:
- [Microsoft: Typography](https://learn.microsoft.com/en-us/windows/mixed-reality/design/typography)
- [Microsoft: Text in Unity](https://learn.microsoft.com/en-us/windows/mixed-reality/develop/unity/text-in-unity)
- [Microsoft: Button](https://learn.microsoft.com/en-us/windows/mixed-reality/design/button)
- [Microsoft: Color, light and materials](https://learn.microsoft.com/en-us/windows/mixed-reality/design/color-light-and-materials)
- [Meta: Hands UI best practices](https://developers.meta.com/horizon/design/hands-ui-best-practices/)
- [Meta: Hit targets](https://developers.meta.com/horizon/design/styles_inputs_hit_targets/)
- [Apple HIG: Spatial layout](https://developer.apple.com/design/human-interface-guidelines/spatial-layout)
- [WWDC23: Principles of spatial design](https://developer.apple.com/videos/play/wwdc2023/10072/)
- [W3C: Understanding WCAG 2.3.1](https://www.w3.org/WAI/WCAG22/Understanding/three-flashes-or-below-threshold.html)

## Layout (client-root metres; the eye/camera is at the origin, looking −Z)

```
                        ┌──────────── curved backplate, r = 0.46 m ────────────┐
   (on demand)          │ Gesture Lab            ◦ local only · no actions…  [Inspector] │  y +0.17
 ┌──────────────┐       │  ●────●────◉────○────○────○────○                         │  step rail
 │ INSPECTOR    │       │ Choose Record Test Review Fit Validate Activate          │
 │ raw readout, │       │                                                          │
 │ take list,   │       │  2 · Record natural examples                             │  DISPLAY
 │ more controls│       │  Pinch the way you normally would. One pinch per take.   │  BODY
 │ (az ≈ −45°,  │       │  ┌ live meter: gap ▮▮▮▮▮▯▯▯ enter│exit band ┐  takes 1/2 ·│
 │  turned in)  │       │  [ ● Record a pinch ]   [ Record a near-miss ]  ◌ ghost  │  y −0.15
 └──────────────┘       └──────────────────────────────────────────────────────────┘
                                    ╭─────── capture stage ───────╮
                                    │  soft light column (r 0.11)  │  palm home (0, −0.25, −0.40)
                                    │      ✋ live hand / ghost      │
                                    ╰═══ floor disc + ticks ═══════╯  y −0.34
```

- **Stage below the panel.** That's where hands rest, so a poke reaches *up* to the buttons and never crosses the text. The observer's field and the simulated hand's home move with it (one shared constant).
- **The ghost doesn't follow your hand.** It is pinned in the stage, so it reads as "put your hand here, shaped like this". Pull lines run from your fingertips to its fingertips, and each ghost joint warms from ice to amber as your joint gets within about 1.5 cm of it.

## Information design

- **One step at a time.** A seven-step rail: **Choose → Record → Test → Review → Fit → Validate → Activate**. Every step chip is pokeable.
  - Done steps show an ice check. The current step is amber. The suggested next step breathes slowly.
  - The card under the rail shows the step's title, one sentence of instruction, its own visual (meter, take chips, threshold bands or a result badge) and **only that step's one to three buttons**.
- **Where each control lives (exactly one home):**
  - Choose: the three targets.
  - Record: record target, record near-miss, ghost.
  - Test: record held-out target, record held-out near-miss.
  - Review: confirm labels, exclude last, suggest ranges, plus next range and the trim dials once ranges exist.
  - Fit: fit, plus the pinch-enter or palm-up-hold dial.
  - Validate: validate.
  - Activate: commit, activate, undo.
  - Inspector: delete last take, export takes, and the full raw readout.
  - Stop take replaces the record buttons while a take is recording.
- **The Inspector** is off by default and toggled from the header. It holds today's two text columns unchanged (evidence and session), so nothing is lost.
- **Numbers drawn, not printed:**
  - Threshold track: the feature axis with the enter band (amber), the hysteresis band between enter and exit (hatched mist) and the live value needle (eased).
  - Fit evidence: positive takes as amber dots, negatives as rose rings, and the fitted candidate as a ghost marker.
  - Pass/fail: an ice ✓ or rose ✗ glyph drawn as geometry, plus colour, plus the word.
- **Safety copy:** "local only · no actions · no capture · no upload" becomes a small status chip in the header.

## Components

| Component | Built from | Notes |
|---|---|---|
| Backplate | glTF: a curved rounded slab with baked vertex-colour gradient, unlit, alpha | generated by `crates/gesture-lab/assets/gen_models.py`, committed |
| PokeButton | molecules `Button` with **no visuals** inside a custom asteroids element; glTF cap (rounded slab, baked bevel) + well | hover lifts a rim light; the cap follows the fingertip's depth and springs back; a press is still molecules' captured `interact` |
| LabDial | asteroids `Dial`'s interaction verbatim (same field, `SingleAction`, `pinch_strength() > 0.5`, angle from `predicted_pinch_position`) with lab visuals | knurled rim (tube ridges), value arc, centred readable value |
| Step rail | Lines (tubes, lathed discs) + PokeButtons | |
| Threshold track | Lines | |
| Capture stage | Lines: lathed floor disc, tick ring, light column | |
| Live hand | Lines: tapered tubes between joints, lathed joint spheres, fingertip glow when within 6 cm of a control or when a pinch latches | |
| Ghost | Lines: soft wide tubes in ice at about 30% alpha, breathing; per-joint alignment colour; fingertip pull lines | |
| Celebration | Lines: a single expanding ring plus a few rising sparks for 1.2 s, eased out | on validation pass and on activation |

Motion: every animated value is critically damped toward its target (no overshoot, no jitter). Durations are 120–250 ms for hover and press, and about 400 ms for meters.

## Decisions (for Taylor)

- **Touch distance 0.46 m instead of the brief's 0.5–0.8 m.** Meta's hand guidance says pokeable UI should sit at 42–46 cm and avoid 0.5–0.8 m. Reading-only content (the inspector) could sit further out.
