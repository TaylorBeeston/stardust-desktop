//! `Gesture`: an asteroids element that recognizes hand gestures with the shared profile.
//!
//! ```ignore
//! Gesture::new(gestures::INDEX_PINCH).on_complete(|s: &mut State, _| s.pinches += 1).build()
//! ```
//! The element owns a small observe-only field (app-local recognition). With `.global(true)`
//! it adds a large observer field once observe-only delivery is detected (see `scope`), and
//! removes it for good if any input method treats it as an ordinary handler.

use crate::observer::{GestureObserver, method_key};
use crate::profile::ProfileStatus;
use crate::recognizer::GestureRecognizer;
use crate::scope::{GlobalAction, Scope, ScopeDetector};
use hand_gestures::{GestureEvent, GestureTransition, RecognitionFrame};
use stardust_xr_asteroids::{
    Context, CreateInnerInfo, CustomElement, FnWrapper, Transformable, ValidState,
};
use stardust_xr_fusion::{
    client::FrameInfo,
    fields::{Field, FieldExt as _, Shape},
    spatial::{Spatial, SpatialExt as _, SpatialRef, Transform},
    suis::InputDataType,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

type EventFn<S> = FnWrapper<dyn Fn(&mut S, &GestureEvent) + Send + Sync>;
type StatusFn<S, T> = FnWrapper<dyn Fn(&mut S, &T) + Send + Sync>;

/// Per-frame diagnostics handed to `on_frame`.
#[derive(Debug, Default, Clone)]
pub struct GestureFrame {
    /// Engine frames (per-pose evidence) produced this frame.
    pub frames: Vec<RecognitionFrame>,
    /// Input methods (of any kind) delivering to the element's own field.
    pub local_methods: usize,
    /// Of those, pointers (e.g. a mouse beam).
    pub local_pointer_methods: usize,
    /// Of those, hands.
    pub local_hand_methods: usize,
    /// Input methods (of any kind) delivering to the global field.
    pub global_methods: usize,
    /// Of those, pointers.
    pub global_pointer_methods: usize,
    /// Methods seen honouring observe-only (see [`crate::scope::ScopeDetector`]).
    pub honoured_methods: usize,
    /// Methods seen treating the observer as an ordinary handler.
    pub not_honoured_methods: usize,
    /// Whether the global observer field is live.
    pub global_live: bool,
}

/// Asteroids element: recognise hand gestures with the shared profile and call back into
/// app state. Never captures input and never acts on its own; see the crate docs.
#[derive_where::derive_where(Debug)]
pub struct Gesture<State: ValidState> {
    transform: Transform,
    radius: f32,
    gesture: Option<String>,
    global: bool,
    global_radius: f32,
    on_start: Option<EventFn<State>>,
    on_complete: Option<EventFn<State>>,
    on_end: Option<EventFn<State>>,
    on_cancel: Option<EventFn<State>>,
    on_scope: Option<StatusFn<State, Scope>>,
    on_profile: Option<StatusFn<State, ProfileStatus>>,
    on_frame: Option<StatusFn<State, GestureFrame>>,
}

impl<State: ValidState> Gesture<State> {
    /// Recognize one named gesture from the shared profile; use the constants in
    /// [`crate::gestures`] (e.g. [`crate::gestures::INDEX_PINCH`]). An unknown name logs an
    /// error when the element is created and never fires.
    pub fn new(gesture: impl Into<String>) -> Self {
        Self::build_with(Some(gesture.into()))
    }
    /// Receive every gesture the profile defines.
    pub fn any() -> Self {
        Self::build_with(None)
    }
    fn build_with(gesture: Option<String>) -> Self {
        Gesture {
            transform: Transform::IDENTITY,
            radius: 0.2,
            gesture,
            global: false,
            global_radius: 2.5,
            on_start: None,
            on_complete: None,
            on_end: None,
            on_cancel: None,
            on_scope: None,
            on_profile: None,
            on_frame: None,
        }
    }
    /// Radius (m) of the element's own observation sphere.
    pub fn radius(mut self, r: f32) -> Self {
        self.radius = r;
        self
    }
    /// Ask for global observation where the server honours observe-only handlers.
    ///
    /// Privacy: this means the app may see every hand near the user, including while other
    /// apps hold captures. Only request it when the app genuinely needs ambient gestures.
    pub fn global(mut self, on: bool) -> Self {
        self.global = on;
        self
    }
    /// Radius (m) of the global observer field (default 2.5 m), centred on the element.
    pub fn global_radius(mut self, r: f32) -> Self {
        self.global_radius = r;
        self
    }
    /// A gesture began (e.g. the pinch closed). Not every start completes.
    pub fn on_start(
        mut self,
        f: impl Fn(&mut State, &GestureEvent) + Send + Sync + 'static,
    ) -> Self {
        self.on_start = Some(FnWrapper(Box::new(f)));
        self
    }
    /// The gesture is recognised: act here. Fires once per performance.
    pub fn on_complete(
        mut self,
        f: impl Fn(&mut State, &GestureEvent) + Send + Sync + 'static,
    ) -> Self {
        self.on_complete = Some(FnWrapper(Box::new(f)));
        self
    }
    /// A recognised gesture was released.
    pub fn on_end(mut self, f: impl Fn(&mut State, &GestureEvent) + Send + Sync + 'static) -> Self {
        self.on_end = Some(FnWrapper(Box::new(f)));
        self
    }
    /// A started gesture will not complete (tracking lost, profile reloaded, …). Undo any
    /// preview you showed in `on_start`.
    pub fn on_cancel(
        mut self,
        f: impl Fn(&mut State, &GestureEvent) + Send + Sync + 'static,
    ) -> Self {
        self.on_cancel = Some(FnWrapper(Box::new(f)));
        self
    }
    /// Scope changed (app-local ↔ global). Called once at startup too.
    pub fn on_scope(mut self, f: impl Fn(&mut State, &Scope) + Send + Sync + 'static) -> Self {
        self.on_scope = Some(FnWrapper(Box::new(f)));
        self
    }
    /// The profile in use changed (activated, incompatible, unreadable, …). Called once at
    /// startup too.
    pub fn on_profile(
        mut self,
        f: impl Fn(&mut State, &ProfileStatus) + Send + Sync + 'static,
    ) -> Self {
        self.on_profile = Some(FnWrapper(Box::new(f)));
        self
    }
    /// Every frame, with diagnostics. For debugging UIs; keep it cheap.
    pub fn on_frame(
        mut self,
        f: impl Fn(&mut State, &GestureFrame) + Send + Sync + 'static,
    ) -> Self {
        self.on_frame = Some(FnWrapper(Box::new(f)));
        self
    }
}
impl<State: ValidState> Transformable for Gesture<State> {
    fn transform(&self) -> &Transform {
        &self.transform
    }
    fn transform_mut(&mut self) -> &mut Transform {
        &mut self.transform
    }
}

enum GlobalSlot {
    None,
    Pending,
    Live(GestureObserver),
}

/// Runtime state of a [`Gesture`] (owned by asteroids; not used directly).
pub struct GestureInner {
    spatial: Spatial,
    field: Field,
    reference: SpatialRef,
    local: GestureObserver,
    global: Arc<Mutex<GlobalSlot>>,
    recognizer: GestureRecognizer,
    scope: ScopeDetector,
    last_scope: Option<Scope>,
    up: crate::up::UpTracker,
}

impl<State: ValidState> CustomElement<State> for Gesture<State> {
    type Inner = GestureInner;
    type Error = stardust_xr_fusion::Error;

    async fn create_inner(
        &self,
        context: &Context,
        info: CreateInnerInfo,
    ) -> Result<GestureInner, Self::Error> {
        if let Some(Err(e)) = self.gesture.as_deref().map(crate::gestures::check) {
            tracing::error!(target: "stardust_gestures", "Gesture element: {e}; this element will never fire");
        }
        let spatial = info.child_space;
        spatial.set_local_transform(self.transform)?;
        let field = Field::new(
            &context.stardust_client,
            &spatial,
            Shape::Sphere {
                radius: self.radius,
            },
        )
        .await?
        .0;
        let reference = spatial.spatial_ref().await?;
        let local = GestureObserver::new(
            &context.stardust_client,
            spatial.clone(),
            field.clone(),
            reference.clone(),
        )
        .await?;
        Ok(GestureInner {
            spatial,
            field,
            reference: reference.clone(),
            local,
            global: Arc::new(Mutex::new(GlobalSlot::None)),
            recognizer: GestureRecognizer::new(),
            scope: ScopeDetector::new(self.global),
            last_scope: None,
            up: crate::up::UpTracker::new(reference).await,
        })
    }

    fn diff(&self, old: &Self, _context: &Context, inner: &mut GestureInner) {
        self.apply_transform(old, &inner.spatial);
        if self.radius != old.radius {
            let _ = inner.field.set_shape(Shape::Sphere {
                radius: self.radius,
            });
        }
    }

    fn frame(
        &self,
        context: &Context,
        info: &FrameInfo,
        state: &mut State,
        inner: &mut GestureInner,
    ) {
        let local = inner.local.input();
        let mut stats = GestureFrame {
            local_methods: local.len(),
            local_pointer_methods: local
                .values()
                .filter(|s| matches!(s.input(), InputDataType::Pointer { .. }))
                .count(),
            local_hand_methods: local
                .values()
                .filter(|s| matches!(s.input(), InputDataType::Hand { .. }))
                .count(),
            ..Default::default()
        };
        for (m, s) in &local {
            if inner.scope.local_delivery(method_key(m), s.semantic.order) == GlobalAction::Create {
                *inner.global.lock().unwrap() = GlobalSlot::Pending;
                let client = context.stardust_client.clone();
                let reference = inner.reference.clone();
                let slot = inner.global.clone();
                let radius = self.global_radius;
                tokio::spawn(async move {
                    let made = async {
                        let (spatial, _) =
                            Spatial::new(&client, &reference, Transform::IDENTITY).await?;
                        let field = Field::new(&client, &spatial, Shape::Sphere { radius })
                            .await?
                            .0;
                        GestureObserver::with_owned_field(&client, spatial, field, reference, true)
                            .await
                    }
                    .await;
                    let mut s = slot.lock().unwrap();
                    if matches!(*s, GlobalSlot::Pending) {
                        *s = match made {
                            Ok(o) => GlobalSlot::Live(o),
                            Err(e) => {
                                tracing::warn!("global observer creation failed: {e}");
                                GlobalSlot::None
                            }
                        };
                    }
                });
            }
        }
        let mut merged: HashMap<_, _> = local;
        let global = match &*inner.global.lock().unwrap() {
            GlobalSlot::Live(o) => Some(o.input()),
            _ => None,
        };
        if let Some(global) = global {
            stats.global_methods = global.len();
            stats.global_pointer_methods = global
                .values()
                .filter(|s| matches!(s.input(), InputDataType::Pointer { .. }))
                .count();
            for (m, s) in global {
                if inner
                    .scope
                    .global_delivery(method_key(&m), s.semantic.order)
                    == GlobalAction::TearDown
                {
                    *inner.global.lock().unwrap() = GlobalSlot::None;
                }
                merged.entry(m).or_insert(s);
            }
        }
        let up = inner.up.poll(&context.stardust_client);
        inner.recognizer.set_up(up);
        let update = inner.recognizer.update(
            merged.iter().map(|(m, s)| (m, s.as_ref())),
            info.predicted_display_time,
        );
        for e in &update.events {
            if self.gesture.as_ref().is_some_and(|g| *g != e.gesture_name) {
                continue;
            }
            let f = match e.transition {
                GestureTransition::Started => &self.on_start,
                GestureTransition::Completed => &self.on_complete,
                GestureTransition::Ended => &self.on_end,
                GestureTransition::Cancelled(_) => &self.on_cancel,
            };
            if let Some(f) = f {
                (f.0)(state, e);
            }
        }
        if let (Some(s), Some(f)) = (&update.status, &self.on_profile) {
            (f.0)(state, s);
        }
        let scope = inner.scope.scope();
        if inner.last_scope.as_ref() != Some(&scope) {
            if let Some(f) = &self.on_scope {
                (f.0)(state, &scope);
            }
            inner.last_scope = Some(scope);
        }
        if let Some(f) = &self.on_frame {
            stats.honoured_methods = inner.scope.honoured_methods();
            stats.not_honoured_methods = inner.scope.not_honoured_methods();
            stats.global_live = matches!(*inner.global.lock().unwrap(), GlobalSlot::Live(_));
            stats.frames = update.frames;
            (f.0)(state, &stats);
        }
    }
}
