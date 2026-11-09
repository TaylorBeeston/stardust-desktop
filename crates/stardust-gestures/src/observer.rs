//! `GestureObserver`: an input handler that only listens.
//!
//! It never requests captures. It advertises [`OBSERVER_INTERFACE`] (before the SUIS handler
//! interface, so a query can never see it without the marker) and the SUIS handler interface
//! on its field. Servers/methods that honour the marker deliver it input unranked and keep
//! delivering during other handlers' captures; others treat it like any handler.

use crate::scope::OBSERVER_INTERFACE;
use gluon_ipc::{Context, Handler, Node, RefExt};
use stardust_xr_fusion::{
    client::{Client, ClientHandler},
    fields::{Field, FieldRef},
    query::{QueryableExt, QueryableInterface, QueryableObject},
    spatial::{Spatial, SpatialRef},
    suis::{
        InputHandler as InputHandlerProxy, InputHandlerHandler, InputMethod, SemanticData,
        SpatialData,
    },
    types::Timestamp,
};
use stardust_xr_molecules::input_action::InputSnapshot;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Default)]
struct ObserverState {
    current: HashMap<InputMethod, Arc<InputSnapshot>>,
    dirty: bool,
}

#[derive(Handler)]
struct ObserverInner {
    field: FieldRef,
    reference_space: SpatialRef,
    state: Mutex<ObserverState>,
    _queryable: OnceLock<QueryableObject>,
    _interfaces: OnceLock<(QueryableInterface, QueryableInterface)>,
}
impl std::fmt::Debug for ObserverInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GestureObserver").finish_non_exhaustive()
    }
}

impl InputHandlerHandler for ObserverInner {
    async fn get_spatial(&self, _ctx: Context) -> SpatialRef {
        self.reference_space.clone()
    }
    async fn get_field(&self, _ctx: Context) -> FieldRef {
        self.field.clone()
    }
    async fn input_gained(
        &self,
        _ctx: Context,
        method: InputMethod,
        time: Timestamp,
        spatial: SpatialData,
        semantic: SemanticData,
    ) {
        self.store(method, time, spatial, semantic);
    }
    async fn input_updated(
        &self,
        _ctx: Context,
        method: InputMethod,
        time: Timestamp,
        spatial: SpatialData,
        semantic: SemanticData,
    ) {
        self.store(method, time, spatial, semantic);
    }
    async fn input_left(&self, _ctx: Context, method: InputMethod, _time: Timestamp) {
        let mut s = self.state.lock().unwrap();
        s.current.remove(&method);
        s.dirty = true;
    }
}
impl ObserverInner {
    fn store(
        &self,
        method: InputMethod,
        time: Timestamp,
        spatial: SpatialData,
        semantic: SemanticData,
    ) {
        let snap = Arc::new(InputSnapshot {
            method: method.clone(),
            spatial,
            semantic,
            time,
        });
        let mut s = self.state.lock().unwrap();
        s.current.insert(method, snap);
        s.dirty = true;
    }
}

/// Owns the handler node, queryable and both interface advertisements; drop to withdraw.
pub struct GestureObserver {
    node: Node<ObserverInner>,
    _field: Option<Field>,
}

/// Stable per-process identity of an input method (for per-method feature detection).
pub fn method_key(m: &InputMethod) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    m.hash(&mut h);
    h.finish()
}

impl GestureObserver {
    /// Observe input routed to `field`. Coordinates are reported relative to `reference_space`.
    pub async fn new<H: ClientHandler>(
        client: &Client<H>,
        query_spatial: Spatial,
        field: Field,
        reference_space: SpatialRef,
    ) -> stardust_xr_fusion::Result<Self> {
        Self::with_owned_field(client, query_spatial, field, reference_space, false).await
    }
    pub(crate) async fn with_owned_field<H: ClientHandler>(
        client: &Client<H>,
        query_spatial: Spatial,
        field: Field,
        reference_space: SpatialRef,
        own: bool,
    ) -> stardust_xr_fusion::Result<Self> {
        let inner = ObserverInner {
            field: field.field_ref().await?,
            reference_space,
            state: Mutex::new(ObserverState::default()),
            _queryable: OnceLock::new(),
            _interfaces: OnceLock::new(),
        };
        let (node, handler) = InputHandlerProxy::new_node(inner)?;
        let queryable = QueryableObject::new(client, query_spatial, field.clone()).await?;
        // marker first: a query requiring the handler interface then always sees both
        let marker = queryable
            .add_interface(&handler, OBSERVER_INTERFACE)
            .await??;
        let suis = queryable
            .add_interface(&handler, InputHandlerProxy::QUERY_INTERFACE)
            .await??;
        let _ = node._queryable.set(queryable);
        let _ = node._interfaces.set((marker, suis));
        Ok(GestureObserver {
            node,
            _field: own.then_some(field),
        })
    }

    /// Current routed snapshots (method → latest data).
    pub fn input(&self) -> HashMap<InputMethod, Arc<InputSnapshot>> {
        self.node.state.lock().unwrap().current.clone()
    }
    /// True if anything arrived or left since the last call.
    pub fn take_dirty(&self) -> bool {
        std::mem::take(&mut self.node.state.lock().unwrap().dirty)
    }
}
