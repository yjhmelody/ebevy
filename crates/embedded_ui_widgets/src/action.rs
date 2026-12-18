//! Minimal semantic action types for the v0 host bridge.
//!
//! Widgets never store closures. They emit small semantic actions into a
//! bounded queue owned by [`crate::Ui`]; a host (the Bevy adapter in 0004 or an
//! MCU application) drains that queue and maps actions to its own handlers.
//!
//! 0004 ships the queue, an opaque per-node action tag and a public way to
//! enqueue an action. Hit testing, pointer/key input and focus (which produce
//! `Click` actions) are 0005; until then a host or test enqueues an action
//! explicitly through [`crate::Ui::enqueue_action`].

use core::fmt;

use embedded_ui_core::NodeId;

/// Fixed capacity of the v0 semantic action queue.
///
/// The queue is bounded so a host that forgets to drain it cannot grow memory
/// without limit. 0005 moves this capacity into `UiLimits::max_events`
/// together with the input event queue; 0004 keeps the fixed bound and
/// reports a typed [`ActionError::QueueFull`] when it is reached.
pub const ACTION_QUEUE_CAPACITY: usize = 16;

/// An opaque, application-defined action tag attached to a UI node.
///
/// The runtime stores only this number; the application decides what it
/// means. A Bevy app can attach a tag with [`crate::Ui::set_action`] and match
/// it on the action event delivered by the adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ActionId(pub u32);

impl ActionId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

/// A semantic action emitted by the UI runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiAction {
    /// The node was activated. Only buttons are intended targets in v0; hit
    /// testing and pointer input arrive in 0005.
    Click(NodeId),
}

impl UiAction {
    /// The node this action refers to.
    #[inline]
    pub fn node(self) -> NodeId {
        match self {
            Self::Click(node) => node,
        }
    }
}

/// Typed failure of the action queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionError {
    /// The queue is full; the action was not enqueued.
    QueueFull {
        /// The configured capacity (see [`ACTION_QUEUE_CAPACITY`]).
        capacity: usize,
    },
}

impl fmt::Display for ActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::QueueFull { capacity } => {
                write!(f, "UI action queue is full (capacity {capacity})")
            }
        }
    }
}

impl core::error::Error for ActionError {}
