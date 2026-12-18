//! Minimal semantic action types for the v0 host bridge.
//!
//! Widgets never store closures. They emit small semantic actions into a
//! bounded queue owned by [`crate::Ui`]; a host (the Bevy adapter in 0004 or an
//! MCU application) drains that queue and maps actions to its own handlers.
//!
//! The queue is bounded by `UiLimits::max_events` (the same configured limit
//! as the input event queue). A full queue is reported as
//! [`ActionError::QueueFull`]; nothing is dropped silently. Hit testing,
//! pointer/key input and focus produce `Click` and `ValueChanged` actions
//! through [`crate::Ui::process_events`]; a host may also enqueue an action
//! explicitly through [`crate::Ui::enqueue_action`].

use core::fmt;

use embedded_ui_core::NodeId;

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
///
/// `Click` is emitted when a button is released inside itself after a press
/// capture, or when Enter/Space activates a focused button. `ValueChanged`
/// is emitted by a slider after pointer dragging or a keyboard step actually
/// changes its value; the value is already clamped to the slider's bounds and
/// snapped to its step. Both actions are emitted only for live nodes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UiAction {
    /// The node was activated (button click / Enter / Space).
    Click(NodeId),
    /// A slider's value changed to `value`.
    ValueChanged(NodeId, f32),
}

impl UiAction {
    /// The node this action refers to.
    #[inline]
    pub fn node(self) -> NodeId {
        match self {
            Self::Click(node) => node,
            Self::ValueChanged(node, _) => node,
        }
    }
}

/// Typed failure of the action queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionError {
    /// The queue is full; the action was not enqueued.
    QueueFull {
        /// The configured capacity (`UiLimits::max_events`).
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
