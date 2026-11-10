# Gesture Lab: visual design

Milestones 6 and 7. This note was written before the redesign code and updated as the renders came back.
- **Measured:** read from a render, a log or a computation.
- **Inferred:** deduced from that.
- **Guess:** taste, or a proposal.

The hero frames and the before/after contact sheets are in the project library under `m6-visual/` and `m7-flow/`.

## Milestone 7: the guided flow, the demo ghost and the playground

Taylor used the milestone-6 lab in the headset on 2026-11-09 (session data in
`~/gesture-lab-headset-20261109/`; a copy was analysed, never the original). He loved the
look, so the art direction below is unchanged. What did not work was the flow:
- the open hand was confusing;
- Review made no sense;
- Fit was not live;
- Validate felt unnecessary;
- Commit and Activate should be one thing;
- he did not know how to close the lab or try his gestures.

His session log shows the same things (Measured, from the copy):
- He passed through Review in 1–3 s every time, five times out of five.
- For pinch he pressed Activate without Commit, which re-activated the palm-up revision 1.
- One open-hand attempt stalled for 76 s.
- On the second open-hand attempt he skipped Fit, and Validate "passed" without the open hand ever being fitted.
- Validation spoke jargon: "1 duplicate completions", "need ≥1 held-out negative".

### The flow: Pick → Teach → Try → Save → Play

| Old (7 steps) | New (5 steps) | Why |
|---|---|---|
| Choose | **Pick** | The same tiles. Each one now says whether the gesture is `default` or `tuned · rev N`. A **demo ghost** (a real recorded hand) plays the motion on the stage, and a caption says it in words. |
| Record + Test | **Teach** | One place to record. Whether a take is used to *fit* or kept back to *check* is decided by the lab when the take starts (fit first, then checks, then alternating). The person only chooses "example" or "near-miss". |
| Review | folded into **Teach** | Each take becomes a chip with a live verdict: `recognised`, `missed`, `ignored, good`, `would trigger`, `odd one out`, `tracking dropped`, or `kept for the Save check`. Labels are confirmed by recording intent (the annotation says so). Odd or missed fit takes say "poke to discard". One poke discards, with no confirm step. |
| Fit | automatic, shown in **Try** | After 2 examples and 1 near-miss the lab fits, and re-fits after every take. Try shows your live hand on the band, the draft recognising it ("caught 3 pinches", with a flash), and a dial to nudge it. |
| Validate | inside **Save** | Runs silently. It only speaks on failure, in plain words, with one fix button. |
| Commit + Activate | **Save** | One poke: validate on the check takes, then commit, then activate for every app. The old safety stays underneath: the held-out split, the validated hash, the store's revisions and Undo. |
| (none) | **Play** | A physics playground that needs each gesture. |
| (none) | **Done** (header) | "All done?" lists each gesture's status and says where to go next: close the lab, then open an app (the stardust-gestures demo counts them). **Close the lab** exits the process. |

Inferred: five steps fit the rail with room to spare, and every step's card has 1–2 buttons.
The expert pipeline is unchanged and keeps its ids in the Inspector:
- Rec fit/held-out, Confirm, Exclude, Fit, Validate, Commit, Activate, Undo;
- ghost, ranges, export, delete.

Drives and power users keep it, and nobody has to see it.

**Auto-fit and the pin rule (adopted as the default in milestone 8; flip `NUDGE_HOLDS_UNTIL_REFIT` in `session.rs`, or revert that commit, to reopen).**
- Auto-fit runs after every Teach take *unless the band is pinned*.
- Turning a Try dial pins it ("manual: your nudge is kept until Re-fit"), and new takes no longer move it.
- "Re-fit from takes" unpins it.
- Alternative: let new takes always win, at the cost of silently discarding the person's nudge. Guess: pinning is less surprising.

**Check takes (adopted as the default in milestone 8; revert that commit to reopen).**
- A check take shows as a chip ("kept for the Save check") but gets no verdict, so tuning against it stays blind.
- It can't be discarded unless tracking dropped out (more than 25 % unknown), so it can't be cherry-picked.
- A failed Save *retires* its check takes: they were seen, so they no longer count as fresh.
- So every fix button returns to Teach. "Make it stricter" or "Make it looser" also moves the band half a hysteresis width, pinned.
- The next Save asks for 2 fresh checks and a near-miss, in words.

**Save's words (Measured, from Taylor's real data through `tests/real_data.rs`).**
- On his pinch and palm-up sessions, Save refuses with "need fresh check takes: 2 more … and 1 more near-miss", where the old flow had passed silently after a rubber-stamped review.
- On his open hand it refuses with "Your open hand and your other poses look the same to the lab…".

### The demo ghost

- **The clips:** three short loops in `crates/gesture-lab/assets/demo/` (20–42 KB each), derived from one of Taylor's real takes per gesture:
  - pinch: take-0008;
  - palm-up: take-0001, chosen because it shows the turn from palm-sideways to palm-up;
  - open hand: take-0017, 158 mm thumb–little spread.
- **What they keep:** joint positions *relative to the palm only*; no position in the room, no timestamps, ids or device fields. Each clip is yaw-normalised so the fingers point away from you, resampled to 20 fps, rounded to 0.1 mm, and loop-blended over 0.4 s.
- **Tests:** unit tests check each clip really shows its gesture (pinch tips under 12 mm, spread over 130 mm, palm normal over 0.8 up), loops seamlessly, and stays hand-sized.
- **Where it plays:** on the left half of the stage, so your own hand at the centre stays clear of it. It shows on Pick and Teach; it's hidden while recording and while the line-up ghost is shown.
- **Style:** the same ice silhouette as the ghost, brighter, with the label "watch: <gesture> (a real recorded hand)".
- **Proof:** the log line `UI_DEMO "<gesture>" on|off` and the stage pixel check in `drive-guided-flow.sh`.

### The playground (Play)

The stage becomes a small physics space, and it uses the **active (saved) profile**, so you play with what you just tuned:
- **Pinch:** grab a block (within 4.5 cm of the thumb–index midpoint), carry or throw it, and let go. A block that lands in the amber ring scores a toss.
- **Palm up:** a light appears 5.5 cm above your palm while palm-up holds. A progress ring fills toward 2 s. The hold is timed on wall time, so slow frames don't shorten it.
- **Open hand (palm not up):** sends a push wave from your palm, up to 0.3 s after the opening. It is dropped if palm-up engages in that time, because fingers spread before the palm-up latch does. Blocks it knocks off the stage count as pushed. A palm-up hold spreads the fingers too: Taylor's palm-up takes reach 128 mm of spread, so a wave while the palm is up would be a false push (Inferred).

How it's built and what it shows:
- 120 Hz fixed steps, gravity, a floor only on the stage disc, and position-only block separation. Blocks respawn at home 0.9 s after leaving the stage or scoring.
- The panel lists the three challenges with a check, a count per gesture and a score. Toss, push and light each flash.
- Measured with the simulated hand: three carried tosses, a 2.6 s light, and one wave that pushed 5 blocks off. The scene build (which includes the physics) had p50 ≈ 0.18 ms while playing.

### Findings this milestone

- **Text renders white in the flatscreen captures (Measured):**
  - pixel samples of amber, ice and mist labels are all neutral white or grey;
  - the colour is passed (`Text::color`), and the server puts it in the vertex colours;
  - it was true at M6 too (the "Failed" verdict renders white).
  - The design never relies on text colour alone: glyph + word + stroke colour carry the meaning.
  - Whether the headset shows the colours is a headset check (HEADSET-SESSION §1).
- **A missed poke under host load (Measured, at load ≈ 40):** the simulated poke held 200 ms at depth, about 2 frames at the ~10 fps the sim reached. The lab saw hover but no press. The sim poke now holds 500 ms, and `hand-press` retries once, logged as `RETRY`. Real hands at 72–90 Hz are not affected (Inferred).
- **A too-loose band can also miss a pinch on a loaded host (Measured):** recorded pinch takes had only about 2 samples under the band at about 20 Hz. Save then offered "Make it looser". The hero drive presses whichever fix Save offers.
- **The starter open-hand band holds the sim's relaxed hand latched (Measured):**
  - the band is enter 80 mm / exit 70 mm, and the sim's relaxed spread is 75 mm, so after one opening the latch never re-arms;
  - Taylor's own near-miss takes reach 121 mm and his palm-up takes 127.8 mm, far over the 80 mm starter enter (Measured). On the starter profile his latch would be on nearly always (Inferred): one push as his hand enters the stage, then none.
  - This belongs to the open-hand redefinition decision.

### Iterations (milestone 7)

| Round | Run | Seen | Changed |
|---|---|---|---|
| 1 | `20261109-133204-832314` | Teach's counts line collided with the first chip row, and a hairline ran through the chips. Try's lower half was empty. The close-up camera crops the Inspector wings. | counts moved into the copy (one line: `Learn from: 2/2 · 1/1   Save check: 3/3`); no hairline in Teach; Inspector frames from the eye point |
| 2 | `20261109-134517-886166` | Teach clean. The Try card needed a live verdict. All text renders white (the finding above). After a failed Save, "Save again" could only fail again. | Try: "caught N <gesture>" with a 0.8 s amber flash ring; every fix returns to Teach |
| 3 | `20261109-141019-1023824` (hero), `20261109-141559-1048266` | The demo ghost sat on top of the live hand; the hero drive assumed a tighten fix | demo moved 7.5 cm left, opacity 1.7 → 1.35; drive presses whichever fix Save offers |
| 4 | `20261109-142424-1082387`, `…142616…`, `…142814…` (playground) | The push wave fired during the palm-up hold. Block tops were dark slab sides. The palm-up row went blank mid-hold (text re-meshes on every 0.1 s change). The light hid the panel edge. | push gated on palm not up; lighter block shading; hold text in 0.5 s steps; the light 5.5 cm above the palm |
| 5 (final) | hero `20261109-150436-1300245` (eye point), `…150736-1315955` (close-up), playground `…151057…`, `…151532…` | Final playground run, sim at about 7 fps: a 2.6 s hold counted as 1.78 s (dt clamp), and turning the palm up sent a push (fingers spread before the palm-up latch). The palm-up row was blank again mid-hold. In Save, "Save again" after a refusal that retired its checks only refuses again, harmlessly (left as is). | hold timer on wall time; an opening's push waits up to 0.3 s and is dropped if palm-up engages; fixed row label (the ring shows progress) |

The sections below are the milestone-6 design. They still hold, except that the rail now has five steps and the step table is the one above.

## What was wrong (the "before" render, evidence `20261109-075325-3436968`)

- **A debug dump as the first view.** Two columns of dense raw text and 22 identical outline buttons in four rows, all equally loud.
- **Too wide for a headset.** At 0.45 m the panel spanned x = ±0.85 m, about ±62° of azimuth (Measured from the layout constants). Comfortable central vision is roughly ±30° (Apple HIG and WWDC23, below).
- **Too tight for fingertips.** Buttons were 150 × 48 mm with **7 mm** vertical and 10 mm horizontal gaps, below Meta's 12 mm spacing between touch targets (Measured: 0.055 m row pitch − 0.048 m height).
- **No depth.** The capture zone was a wireframe circle seen face-on, and the hand was 3 mm lines seen edge-on. The ghost was a flat magenta copy floating 16 cm beside the moving hand, so you could never line up with it.
- **Colour carried meaning on its own.** Row tints, the hand turning green on pinch, and PASSED/FAILED shown only as words in a text column.

## Art direction

A calm, precise instrument: a luthier's bench crossed with a planetarium.
- **The look:** dark space and a few softly lit surfaces. One warm accent (amber: *you, now, act*), one cool accent (ice: *guide, reference, done*), and glow only where attention should go.
- **The server's lighting:** models get ambient light only (`AmbientLight` 1000, no directional light, tonemapping off; Measured in the server source). So every surface is an **unlit, vertex-coloured mesh** with its shading baked in: top-lit gradients, a bevel rim light, darker sides.
- **No global changes:** the lab never changes the shared sky or lighting.

### Palette (`crates/gesture-lab/src/ui/theme.rs`; the only colours in the UI, shades and alpha allowed)

| Name | sRGB | Use |
|---|---|---|
| `VOID` | `#0B0F1A` | wells, the plate's lower half (deep blue-black, never pure black) |
| `SLATE` | `#1C2433` | raised surfaces: plates, button caps, knob |
| `MIST` | `#8C96AA` | secondary text, ticks, inactive outlines, hatching |
| `BONE` | `#E8E2D6` | primary text, the live hand's bones (warm off-white, below `#EBEBEB` per Microsoft) |
| `AMBER` | `#F2A65A` | warm accent: the live hand's joints, current step, primary action, pass band, "aligned" |
| `ICE` | `#72C8F2` | cool accent: ghost, stage, done steps, passed, status dot |
| `ROSE` | `#EC7A80` | recording, near-miss marks, failed, destructive (always with a glyph and a word) |

Text contrast, by WCAG relative luminance (Measured; also a unit test):

| Text colour | on `VOID` | on `SLATE` |
|---|---|---|
| Bone | 14.8:1 | 12.1:1 |
| Mist | 6.4:1 | 5.2:1 |
| Amber | 9.5:1 | |
| Ice | 10.3:1 | |
| Rose | 7.0:1 | |

Every pair clears WCAG AA (4.5:1).

### Type scale (`theme.rs`; `character_height` is the em in metres)

Sizes are set by visual angle at the touch distance (0.46 m). Cap height ≈ 0.7 em (Inferred for a sans).

| Name | em | Angle | Use |
|---|---|---|---|
| `DISPLAY` | 24 mm | 3.0° | step title, verdict word |
| `TITLE` | 16 mm | 2.0° | wordmark, primary button labels, tile names |
| `BODY` | 11.5 mm | 1.43° | instructions, values, secondary labels |
| `CAPTION` | 8.5 mm | 1.06° (cap ≈ 6 mm ≈ 0.74°) | rail labels, track labels, the inspector's raw text. The smallest text anywhere, tested |

The server renders all text bold (`Weight::BOLD` in `text.rs`, Measured), so there is no light weight to avoid.

## VR comfort and legibility (guidance used)

| Topic | Guidance | What the lab does |
|---|---|---|
| Touch distance | Meta, *Hands UI best practices*: direct-touch panels at **42–46 cm**; avoid the 0.5–0.8 m "middle distance" where hover shows but you can't reach. | The main panel is a flat plane **0.46 m** in front of the eye. The brief said 0.5–0.8 m; Meta's touch guidance wins for pokeable UI (see Decisions). |
| Text size | Microsoft, *Typography* / *Text in Unity*: at 45 cm, minimum legible 0.4–0.5° (3.1–3.9 mm); comfortable 0.65–0.8° (5.1–6.3 mm). | The smallest text (Caption, cap ≈ 6 mm) is in the comfortable band; everything else is larger. Light text on dark plates. |
| Target size | Microsoft, *Buttons*: 3.2 × 3.2 cm recommended for direct interaction at 45 cm (1.6 cm minimum). Meta: ≥ 22 × 22 mm. | Every hit area is **≥ 40 mm** on each side; primary buttons are 160 × 52 mm. Unit-tested for every reachable view. |
| Spacing | Meta: **12 mm** between adjacent interactables. | **≥ 14 mm** between every pair of hit areas, unit-tested. The old layout had 7 mm. |
| Field of view | Apple HIG *Spatial layout* and WWDC23 *Principles of spatial design*: keep main content centred; the edges are less comfortable. | The main panel spans ±28° azimuth, +25° to −22° elevation; the stage puts the palm 31° below eye level. The inspector wings open on demand between 30° and 60° (tested ≤ 60°). |
| Curvature | **No published radius found.** The brief asks for it; the shape is a **Guess**. | A *faceted* curve: the flat main panel faces you, and the two inspector wings are flat panels turned ±45° toward you. A true cylinder failed (see Findings). |
| Large bright areas | Microsoft, *Color, light and materials*: large bright areas cause eye fatigue; use dark backplates and about RGB 235 rather than pure white. Meta: avoid `#FFFFFF`/`#000000`. | Plates are dark slate-to-void. The brightest things are text, thin strokes, small caps and the dim stage disc. The only large fill is the amber primary button (160 × 52 mm). |
| Flicker | W3C WCAG 2.3.1: no more than three flashes in any second. | All motion is continuous easing. The periodic effects are the ghost's breathing (0.25 Hz), the next-step pulse (0.5 Hz) and the recording dot (0.5 Hz), all small and low in contrast change. The celebration is one 1.6 s ring. The rates are a compile-time check. |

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
 (Inspector open)                                                    (Inspector open)
 ┌ wing L, turned +45° ┐  ┌──────────── main panel, 0.46 m, flat ────────────┐  ┌ wing R, turned −45° ┐
 │ LIVE EVIDENCE        │  │ ◉ Gesture Lab  (· local · no actions · no capture · no upload)  [Inspector] │
 │ (raw recognizer      │  │  ✓───◉───○───✓───○───○───○   rail: 7 pokeable steps                       │
 │  readout)            │  │ Choose Record Test Review Fit Validate Activate                         │
 │                      │  │  2  Record natural examples                     DISPLAY                   │
 │                      │  │  Do a pinch the way you normally would…         BODY                      │
 │                      │  │  Pinchs ●○  Near-misses ○   │ meter: gap ▬▬▬▬╫╫╫──── needle   60 mm │
 │                      │  │ [ Record a pinch ] [ Record a near-miss ] [ Ghost: off ]               │
 └──────────────────────┘  └──────────────────────────────────────────────────┘  │ SESSION · TAKES …   │
                                    ╭─ dome rings ─╮                              │ [Delete] [Export]   │
                                    │  live hand +  │  ← "line up with the ghost · 45%"
                                    │  pinned ghost │    palm at (0, −0.26, −0.43)
                                    ╰═ floor disc, ticks, shadow ═╯                └─────────────────────┘
```

- **Stage below the panel.** That's where hands rest, so a poke reaches *up* to the buttons. The observer field, the simulated hand's home and the add-on demo's and examples' zones all use one constant (`gesture_lab::STAGE_PALM`).
- **The ghost is pinned in the stage.** It doesn't follow your hand, so it reads as "put your hand here, shaped like this".
  - Each ghost joint warms from ice to amber as your joint comes within about 1.5 cm.
  - Dashed pull lines run from your fingertips to its fingertips.
  - A label beside the dome reads `line up with the ghost · N%`.

## Information design

- **One step at a time.** The rail dots are the navigation. Done steps carry an ice check, the current step is amber, and the first step not yet done breathes slowly. The lab opens at the first unfinished step.
- **The card:** the step's title, one or two lines of instruction, the step's visual, and **one to three buttons**:

  | Step | Visual | Buttons |
  |---|---|---|
  | Choose | three gesture tiles with glyphs | the tiles themselves |
  | Record / Test | take progress dots + live meter | record, near-miss (Record also has Ghost) |
  | Review | take chips (✓ confirmed / ○ unconfirmed / ✗ excluded) | Confirm labels, Exclude last, Suggest ranges; the range editor with its knobs once ranges exist |
  | Fit | threshold track + the target's dial | Fit thresholds |
  | Validate | verdict | Validate |
  | Activate | saved / active revision | Commit, Activate, Undo |

  - **Stop take** takes over the button row while recording, in its own slot.
  - **The primary (amber) button follows what is next:** Commit, then Activate, then none once everything is live.
- **Inspector** (off by default): the two wings hold today's raw evidence and session text, unchanged and wrapped to fit, plus `Delete last take` and `Export takes`. Nothing was removed; it's one level down.
- **Numbers drawn, not printed:**
  - Threshold tracks show the pass band (amber), the hysteresis band between enter and exit (hatched), labelled ticks, an eased live needle, and take marks: amber dots for your takes, rose rings for near-misses.
  - Pass/fail is a glyph drawn as geometry (✓ ✗ !), its colour and a word.
- **Safety copy:** "local · no actions · no capture · no upload" is a small chip in the header with an ice status dot.

## Components (all in `crates/gesture-lab/src/ui/`)

| Component | Built from | Notes |
|---|---|---|
| Plates, caps, wells, chips, pill | `mesh::rounded_slab`: procedural glTF, baked gradient + bevel rim, OPAQUE | generated at startup into `$XDG_CACHE_HOME/<app>/models/`, named by content hash; nothing authored or downloaded, so there is no licence question |
| Knob | `mesh::knob`: 28 knurls, domed face, rim gradient | the whole knob rotates with the value, so the knurls move under your fingers |
| Stage disc, light column, shadow | `mesh::radial_disc`, `mesh::light_column` (BLEND) | shadow scales with hand height |
| PokeButton | molecules `Button` with no built-in visuals | reports hover, fingertip approach (0–6 cm) and depth. The cap follows the fingertip in (8 mm travel) and eases back; a rim light rises on approach. Presses are still molecules' captured hover→interact edge |
| LabDial | the asteroids `Dial` interaction verbatim (MIT), lab visuals | knob + 270° value arc + notch + readable value + unit + label |
| Rail, tracks, glyphs, hands, ghost, celebration | `Lines` tubes (8-sided, per-point radius and colour): lathed spheres and discs, tapered bones | chunked under the IPC limit |
| Static sky + stage ticks | `elements::CachedLines`: built once, sent once (versioned) | 140 dim stars at 2.2–2.8 m |

**Motion:**
- **Easing:** every animated value follows its target with a frame-rate-independent exponential approach. It never overshoots, so nothing jitters around rest.
- **Rates:** hover and press 18/s; needles 7/s.
- **Celebration:** a passed validation plays a ring and sparks around the verdict; an activation plays an amber halo around the Activate button and a ripple across the stage floor. Both last 1.6 s, ease out, and hold their light before letting go.

## Findings from the renderer (they shaped the design)

1. **The IPC limit (Measured).** gluon messages are capped at 8192 bytes (`strong-ipc` `MAX_MESSAGE_SIZE`). A `Lines` set over about 230 points is rejected and its element **silently draws nothing**: the rail, ticks and glyphs all vanished in the first render. Fix: `geom::chunks` splits every line set at about 6 KB.
2. **Translucent surfaces wash out text (Measured).** The server blends every BLEND surface order-independently, so text just in front of a translucent plate was mixed into it. Fix: solid surfaces are OPAQUE glTF (`Mesh::solid`).
3. **No text on a concave cylinder (Measured).** Text and controls are flat planes; a tangent plane recedes behind the cylinder (about 11 mm at 10 cm), so long titles disappeared behind the curved plate. Fix: flat facets.
4. **Meshes far from their own origin didn't render (Measured; cause not established).** Every mesh is now built around its own centre and placed with a transform.
5. **Model resources are fixed at creation too (Measured):** asteroids ignores a resource change on an existing `Model`, so Commit kept its amber cap after it became secondary. Caps are keyed by id and look.
6. **Text colour is fixed at creation** (asteroids `Text` has no colour setter). Coloured labels are keyed by colour, so a colour change recreates them.
7. **Test-server crashes were not the lab.** The pre-M6 lab crashed the server the same way. A debug-info server build put the cause in its audio thread (cpal ALSA backend under machine load). The harness now gives private instances a null audio device. See STATUS.md, "Test-server crashes".
8. **A press could fire twice when the lab lags (Measured, fixed):** with several queued frames run back to back, molecules' `pressed()` is seen again without new input. `PokeButton` acts only on fresh input.
9. **The flatscreen window is 1280×720** whatever the X display size (Measured). For the detail hero frames the harness moves the flatscreen camera instead (`GESTURE_CAM`); the lab projects its click targets from the same position.

## Iterations (renders reviewed, then fixed)

| Round | Seen in the render | Changed |
|---|---|---|
| 1 | No backplate; no lines at all; clicks missed at a 1920×1080 display | found the IPC limit (chunking); window size is fixed (dropped the screen switch, added `GESTURE_CAM`) |
| 2 | Plate visible but text cut off behind it; huge bright cyan wings | flat facets; opaque solids; dark plate shading |
| 3 | Light column a hard cyan box over the panel; the hand a side-on comb; "no upload" missing from the chip; label off-screen; black void | short faint column + dome rings; sim hand turned 45° (fingers forward-left); full safety copy; label on the far rim; a dim starfield; hand shadow |
| 4 | Ghost a cluster of blobs; overlap with the resting hand made it invisible; a missing font glyph (○); the Inspector cap overhung the plate; the activation ring centred on nothing; Commit still primary after activation | softer ghost silhouette; hero frame holds the hand 1.4 cm off the ghost; worded legend; header inset; celebration follows its cause; the primary button follows progress; Choose tiles fill the card |
| 5 (final) | Commit still amber after activation in the final frames | caps keyed by look (asteroids keeps a Model's first resource) |

## Measured frame cost

See STATUS.md, Milestone 6, for the final run.
- **Lab's own work per frame** (scene build in `reify`: layout, views, hands, ghost): p50 ≈ 0.19 ms, p99 ≈ 0.37 ms.
- **Recognizer:** p50 ≈ 0.03 ms.
- **Whole lab process CPU** (including asteroids diffing, IPC and tokio): 0.6–0.8 ms per frame, with a hand moving, on a CPU shared with software rendering.

## Decisions (for Taylor)

- **Touch distance 0.46 m instead of the brief's 0.5–0.8 m.** Meta's hand guidance says pokeable UI should sit at 42–46 cm and avoid 0.5–0.8 m. Reading-only content (the inspector wings, 0.5 m) is a little further out.
- **The ghost is pinned in the stage** instead of following 16 cm beside the hand. The recorded cue provenance says so (`guidance::PLACEMENT`). The previous design was "beside, never on top".
- **The sim hand faces forward-left (45°)** instead of left (90°), so the frames show a hand rather than an edge-on comb. Recognition is yaw-invariant, and every drive passed.
