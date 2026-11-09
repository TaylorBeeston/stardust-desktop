//! Observe-only feature detection, per input method.
//!
//! A handler that advertises [`OBSERVER_INTERFACE`] is, on a server that honours it, delivered
//! input with `order == UNRANKED` and never ranked against other handlers or blocked by
//! captures. A server (or a client-side input method) that does not know the marker treats it
//! as a normal handler and delivers a normal order. Detection is therefore per method:
//!
//! * a global (large) observer field is only created after SOME method delivered `UNRANKED`
//!   to the element's own, small field;
//! * the moment ANY method delivers a normal order to the global field, that field is a
//!   giant ordinary handler for that method (it could rank first and disturb its UI), so it
//!   is torn down for good and the element stays app-local, with the reason.

use std::collections::BTreeSet;

/// Optional marker interface an observe-only input handler advertises alongside the SUIS
/// handler interface. (Proposed; see the server branch `roadie/observe-only-handlers`.)
pub const OBSERVER_INTERFACE: &str = "org.stardustxr.SUIS.Observer";
/// `SemanticData::order` value an observe-only delivery carries ("not ranked").
pub const UNRANKED: u32 = u32::MAX;

/// Where a gesture element can see hands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Recognition sees only hands routed to the element's own field.
    AppLocal {
        /// Why not global (not requested, not honoured yet, or torn down).
        reason: String,
    },
    /// A global observer field is live; honouring methods reach it everywhere, even during
    /// other handlers' captures.
    Global {
        /// How many input methods delivered `UNRANKED` so far.
        honoured_by: usize,
    },
}

/// What the owner of a [`ScopeDetector`] must do after a delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlobalAction {
    /// Nothing.
    None,
    /// Create the global observer field now.
    Create,
    /// Drop the global observer field; it will not be recreated.
    TearDown,
}

/// Per-method observe-only detection (see the module docs). Pure state, no I/O.
#[derive(Clone, Debug, Default)]
pub struct ScopeDetector {
    want_global: bool,
    honoured: BTreeSet<u64>,
    not_honoured: BTreeSet<u64>,
    global_live: bool,
    torn_down: Option<String>,
}

impl ScopeDetector {
    /// `want_global`: whether the app asked for global observation at all.
    pub fn new(want_global: bool) -> Self {
        ScopeDetector {
            want_global,
            ..Default::default()
        }
    }
    /// A delivery to the element's own field from method `m` with `order`.
    pub fn local_delivery(&mut self, m: u64, order: u32) -> GlobalAction {
        if order == UNRANKED {
            self.honoured.insert(m);
        } else {
            self.not_honoured.insert(m);
        }
        if self.want_global
            && !self.global_live
            && self.torn_down.is_none()
            && !self.honoured.is_empty()
        {
            self.global_live = true;
            return GlobalAction::Create;
        }
        GlobalAction::None
    }
    /// A delivery to the global field from method `m` with `order`.
    pub fn global_delivery(&mut self, m: u64, order: u32) -> GlobalAction {
        if order == UNRANKED {
            self.honoured.insert(m);
            return GlobalAction::None;
        }
        self.not_honoured.insert(m);
        if self.global_live {
            self.global_live = false;
            self.torn_down = Some(format!(
                "an input method that does not honour {OBSERVER_INTERFACE} reached the global field"
            ));
            return GlobalAction::TearDown;
        }
        GlobalAction::None
    }
    /// The current scope, with the reason when app-local.
    pub fn scope(&self) -> Scope {
        if self.global_live {
            return Scope::Global {
                honoured_by: self.honoured.len(),
            };
        }
        let reason = if !self.want_global {
            "global observation not requested".to_string()
        } else if let Some(r) = &self.torn_down {
            r.clone()
        } else if self.honoured.is_empty() && !self.not_honoured.is_empty() {
            "observe-only not honoured by any input method seen so far (stock server or client-side method)".to_string()
        } else {
            "waiting for a first delivery to detect observe-only support".to_string()
        };
        Scope::AppLocal { reason }
    }
    /// Methods that delivered `UNRANKED` (honour observe-only).
    pub fn honoured_methods(&self) -> usize {
        self.honoured.len()
    }
    /// Methods that delivered a normal order (treat the observer as an ordinary handler).
    pub fn not_honoured_methods(&self) -> usize {
        self.not_honoured.len()
    }
}
