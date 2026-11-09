//! Interactive elements with the lab's own visuals.
//!
//! - `PokeButton`: molecules' `Button` (TouchPlane + MultiAction, so presses still need a
//!   fresh hover→interact edge and a granted capture) with **no** built-in visuals, firing only
//!   on frames that processed new input (asteroids' `Button` fires again on every queued frame). It reports
//!   how a fingertip or pointer feels it (hover, approach, depth) so the lab draws the cap.
//! - `LabDial`: the asteroids `Dial` interaction, verbatim (same cylinder field, `SingleAction`,
//!   hover `distance() < 0`, interact `pinch_strength() > 0.5` / `select > 0.5`, angle from
//!   `predicted_pinch_position` or the pointer ray, accumulation only outside the disc), minus
//!   its wireframe circles. asteroids is MIT licensed (© 2024 Stardust XR).
//!
//! Both log `UI_READY "<id>"` once their field exists and `UI_GONE "<id>"` when dropped, so
//! drives click only controls that can actually receive input.

use glam::{FloatExt as _, Mat4, Vec2, Vec3, Vec3Swizzles};
use stardust_xr_asteroids::{
    Context, CreateInnerInfo, CustomElement, FnWrapper, Transformable, ValidState,
};
use stardust_xr_fusion::{
    fields::{Field, FieldExt, Shape},
    spatial::{Spatial, Transform},
    suis::InputDataType,
    types::Vec2F,
};
use stardust_xr_molecules::{
    UIElement,
    button::{Button, ButtonSettings},
    input_action::{InputQueue, SingleAction},
};
use std::f32::consts::{FRAC_PI_2, TAU};

/// How a control is being touched this frame (for drawing only).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Feel {
    /// something is in front of / pointing at it
    pub hover: bool,
    /// 0..1: a fingertip approaching within 6 cm in front of the face
    pub near: f32,
    /// a press is being held (captured interact)
    pub pressing: bool,
    /// metres a fingertip is behind the face (0 for pointers)
    pub depth: f32,
    /// dials: the interaction point in the dial plane (local), while an actor holds it
    pub point: Option<[f32; 2]>,
}

struct Ready(&'static str);
impl Drop for Ready {
    fn drop(&mut self) {
        tracing::info!(target: "gesture_lab", "UI_GONE \"{}\"", self.0);
    }
}

pub type FeelFn<S> = FnWrapper<dyn Fn(&mut S, &'static str, Feel) + Send + Sync>;

pub struct PokeButton<S: ValidState> {
    transform: Transform,
    id: &'static str,
    size: [f32; 2],
    on_press: FnWrapper<dyn Fn(&mut S) + Send + Sync>,
    on_feel: FeelFn<S>,
}
impl<S: ValidState> std::fmt::Debug for PokeButton<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PokeButton")
            .field("id", &self.id)
            .field("size", &self.size)
            .finish()
    }
}
impl<S: ValidState> PokeButton<S> {
    pub fn new(
        id: &'static str,
        size: [f32; 2],
        on_press: impl Fn(&mut S) + Send + Sync + 'static,
        on_feel: impl Fn(&mut S, &'static str, Feel) + Send + Sync + 'static,
    ) -> Self {
        PokeButton {
            transform: Transform::IDENTITY,
            id,
            size,
            on_press: FnWrapper(Box::new(on_press)),
            on_feel: FnWrapper(Box::new(on_feel)),
        }
    }
    pub fn transform(mut self, t: Transform) -> Self {
        self.transform = t;
        self
    }
}
impl<S: ValidState> Transformable for PokeButton<S> {
    fn transform(&self) -> &Transform {
        &self.transform
    }
    fn transform_mut(&mut self) -> &mut Transform {
        &mut self.transform
    }
}
pub struct PokeInner {
    button: Button,
    last: Feel,
    _ready: Ready,
}
impl<S: ValidState> CustomElement<S> for PokeButton<S> {
    type Inner = PokeInner;
    type Error = stardust_xr_fusion::Error;

    async fn create_inner(
        &self,
        context: &Context,
        info: CreateInnerInfo,
    ) -> Result<PokeInner, Self::Error> {
        let button = Button::new(
            &context.stardust_client,
            &info.parent_space,
            self.transform,
            Vec2F::from(self.size),
            ButtonSettings {
                max_hover_distance: 0.025,
                visuals: None,
            },
        )
        .await?;
        info.child_space
            .set_parent(button.touch_plane().root().spatial_ref().await?)?;
        tracing::info!(target: "gesture_lab", "UI_READY \"{}\"", self.id);
        Ok(PokeInner {
            button,
            last: Feel::default(),
            _ready: Ready(self.id),
        })
    }
    fn diff(&self, old: &Self, _context: &Context, inner: &mut PokeInner) {
        if self.transform != old.transform {
            let _ = inner
                .button
                .touch_plane()
                .root()
                .set_local_transform(self.transform);
        }
        if self.size != old.size {
            inner.button.set_size(Vec2F::from(self.size));
        }
    }
    fn frame(
        &self,
        _context: &Context,
        _info: &stardust_xr_fusion::client::FrameInfo,
        state: &mut S,
        inner: &mut PokeInner,
    ) {
        // `pressed()` reports the last input update's delta. When a lagging client runs several
        // queued frames back to back, frame() is called again without a new update and the same
        // press would fire twice (Measured: one poke, one capture, two presses 60 ms apart at
        // ~9 fps). So act only on frames that processed new input.
        let fresh = inner.button.handle_events();
        if !fresh {
            return;
        }
        let tp = inner.button.touch_plane();
        let action = tp.action();
        let mut feel = Feel {
            hover: !action.hover().current().is_empty() || !action.interact().current().is_empty(),
            pressing: !action.interact().current().is_empty(),
            ..Default::default()
        };
        for s in action.hover().current() {
            if let InputDataType::Hand { .. } = s.input() {
                let z = tp.interact_point(s).1;
                feel.near = feel.near.max((1.0 - z / 0.06).clamp(0.0, 1.0));
            } else {
                feel.near = feel.near.max(0.6);
            }
        }
        for s in action.interact().current() {
            feel.near = 1.0;
            if let InputDataType::Hand { .. } = s.input() {
                feel.depth = feel.depth.max(-tp.interact_point(s).1);
            }
        }
        if feel != inner.last {
            inner.last = feel;
            (self.on_feel.0)(state, self.id, feel);
        }
        if inner.button.pressed() {
            (self.on_press.0)(state);
        }
    }
}

// ------------------------------------ dial ------------------------------------

pub struct LabDial<S: ValidState> {
    transform: Transform,
    id: &'static str,
    current_value: f32,
    radius: f32,
    thickness: f32,
    turn_unit_amount: f32,
    range: std::ops::Range<f32>,
    on_change: ChangeFn<S>,
    on_feel: FeelFn<S>,
}
pub type ChangeFn<S> = FnWrapper<dyn Fn(&mut S, f32) + Send + Sync>;
impl<S: ValidState> std::fmt::Debug for LabDial<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LabDial")
            .field("id", &self.id)
            .field("value", &self.current_value)
            .finish()
    }
}
impl<S: ValidState> LabDial<S> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: &'static str,
        current_value: f32,
        radius: f32,
        turn_unit_amount: f32,
        range: std::ops::Range<f32>,
        on_change: impl Fn(&mut S, f32) + Send + Sync + 'static,
        on_feel: impl Fn(&mut S, &'static str, Feel) + Send + Sync + 'static,
    ) -> Self {
        LabDial {
            transform: Transform::IDENTITY,
            id,
            current_value,
            radius,
            thickness: 0.01,
            turn_unit_amount,
            range,
            on_change: FnWrapper(Box::new(on_change)),
            on_feel: FnWrapper(Box::new(on_feel)),
        }
    }
    pub fn transform(mut self, t: Transform) -> Self {
        self.transform = t;
        self
    }
}
impl<S: ValidState> Transformable for LabDial<S> {
    fn transform(&self) -> &Transform {
        &self.transform
    }
    fn transform_mut(&mut self) -> &mut Transform {
        &mut self.transform
    }
}
fn dial_shape(radius: f32, thickness: f32) -> Shape {
    Shape::Transform {
        shape: Box::new(Shape::Cylinder {
            radius,
            length: thickness,
        }),
        transform: Mat4::from_rotation_x(FRAC_PI_2).into(),
    }
}
pub struct DialInner {
    spatial: Spatial,
    field: Field,
    input: InputQueue,
    single_action: SingleAction,
    last_vector: Option<Vec2>,
    last: Feel,
    _ready: Ready,
}
impl<S: ValidState> CustomElement<S> for LabDial<S> {
    type Inner = DialInner;
    type Error = stardust_xr_fusion::Error;

    async fn create_inner(
        &self,
        context: &Context,
        info: CreateInnerInfo,
    ) -> Result<DialInner, Self::Error> {
        if self.transform != Transform::IDENTITY {
            info.child_space.set_local_transform(self.transform)?;
        }
        let (field, _) = Field::new(
            &context.stardust_client,
            &info.child_space,
            dial_shape(self.radius, self.thickness),
        )
        .await?;
        let input = InputQueue::new(
            &context.stardust_client,
            info.child_space.clone(),
            field.clone(),
            info.child_space.spatial_ref().await?,
        )
        .await?;
        tracing::info!(target: "gesture_lab", "UI_READY \"{}\"", self.id);
        Ok(DialInner {
            spatial: info.child_space,
            field,
            input,
            single_action: SingleAction::default(),
            last_vector: None,
            last: Feel::default(),
            _ready: Ready(self.id),
        })
    }
    fn diff(&self, old: &Self, _context: &Context, inner: &mut DialInner) {
        if self.transform != old.transform {
            let _ = inner.spatial.set_local_transform(self.transform);
        }
        if self.radius != old.radius || self.thickness != old.thickness {
            let _ = inner
                .field
                .set_shape(dial_shape(self.radius, self.thickness));
        }
    }
    fn frame(
        &self,
        _context: &Context,
        _info: &stardust_xr_fusion::client::FrameInfo,
        state: &mut S,
        inner: &mut DialInner,
    ) {
        let (value, feel) = inner.update(self);
        if feel != inner.last {
            inner.last = feel;
            (self.on_feel.0)(state, self.id, feel);
        }
        if value != self.current_value {
            (self.on_change.0)(state, value);
        }
    }
}
impl DialInner {
    /// asteroids `DialInner::update` (05aea7b), with the signifier lines removed.
    fn update<S: ValidState>(&mut self, decl: &LabDial<S>) -> (f32, Feel) {
        let hovered = |q: &InputQueue| q.input().values().any(|d| d.distance() < 0.0);
        if !self.input.handle_events() {
            return (decl.current_value, self.last);
        }
        self.single_action.update(
            false,
            &self.input,
            |data| data.distance() < 0.0,
            |data| match &data.input() {
                InputDataType::Hand { data: hand } => hand.pinch_strength() > 0.5,
                _ => data.datamap_f32("select") > 0.5,
            },
        );
        if self.single_action.actor_stopped() {
            self.last_vector.take();
        }
        let mut feel = Feel {
            hover: hovered(&self.input),
            ..Default::default()
        };
        let Some(actor) = self.single_action.actor() else {
            return (decl.current_value, feel);
        };
        if actor.distance() <= 0.0 {
            self.last_vector.take();
        }
        let interact_point: Vec2 = match actor.input() {
            InputDataType::Pointer { data: pointer } => {
                let origin: Vec3 = pointer.pose.position.into();
                let direction: Vec3 = pointer.direction().into();
                let t = -origin.z / direction.z;
                (origin + direction * t).xy()
            }
            InputDataType::Hand { data: hand } => Vec3::from(hand.predicted_pinch_position()).xy(),
            InputDataType::Tip { data: tip } => Vec3::from(tip.pose.position).xy(),
        };
        let new_value = if let Some(last_vector) = &mut self.last_vector {
            let delta_rad = interact_point.angle_to(*last_vector);
            let delta = delta_rad / TAU * decl.turn_unit_amount;
            let new_value = decl.current_value + delta;
            self.last_vector.replace(interact_point);
            new_value.clamp(decl.range.start, decl.range.end)
        } else {
            if actor.distance() > 0.0 {
                self.last_vector.replace(interact_point);
            }
            decl.current_value
        };
        feel.pressing = true;
        feel.near = 1.0;
        feel.point = Some(interact_point.to_array());
        (new_value, feel)
    }
}

/// Smoothly follow `target` at `rate` (1/s): exponential approach, frame-rate independent,
/// never overshoots (so nothing jitters around its rest value).
pub fn follow(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    current.lerp(target, 1.0 - (-rate * dt.clamp(0.0, 0.1)).exp())
}

/// A `Lines` element that only re-sends its lines when `version` changes, so geometry that
/// never changes is neither rebuilt nor compared point by point every frame.
#[derive(Clone)]
pub struct CachedLines {
    pub version: u64,
    pub lines: std::sync::Arc<Vec<stardust_xr_fusion::drawable::Line>>,
}
impl std::fmt::Debug for CachedLines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CachedLines")
            .field("version", &self.version)
            .field("lines", &self.lines.len())
            .finish()
    }
}
impl<S: ValidState> CustomElement<S> for CachedLines {
    type Inner = stardust_xr_fusion::drawable::Lines;
    type Error = stardust_xr_fusion::Error;

    async fn create_inner(
        &self,
        context: &Context,
        info: CreateInnerInfo,
    ) -> Result<Self::Inner, Self::Error> {
        use stardust_xr_fusion::drawable::LinesExt;
        stardust_xr_fusion::drawable::Lines::new(
            &context.stardust_client,
            &info.child_space,
            self.lines.to_vec(),
        )
        .await
    }
    fn diff(&self, old: &Self, _context: &Context, inner: &mut Self::Inner) {
        if self.version != old.version {
            let _ = inner.set_lines(self.lines.to_vec());
        }
    }
}
