//! Semantic action dispatch: runtime action queue → Bevy observers/messages.
//!
//! Widgets and the runtime never store closures. They enqueue small
//! [`UiAction`] values; this adapter drains the queue in the
//! [`crate::UiSet::Actions`] stage (PreUpdate, before user `Update` systems) and
//! delivers each action twice:
//!
//! - as a [`UiActionEvent`] triggered immediately on the World, so Bevy
//!   observers (`On<UiActionEvent>`) run right away and may change application
//!   state (bindings then see the change in the same frame's Bind stage);
//! - as a buffered [`UiActionMessage`], readable by systems with
//!   `MessageReader<UiActionMessage>`.
//!
//! The action tag registered for the node (`Ui::set_action`) travels with the
//! action as `tag: Option<ActionId>`.
//!
//! 0005 input/focus handling produces `Click` and `ValueChanged` actions in
//! the [`crate::UiSet::Input`] stage (before this stage), and a host or test
//! can still enqueue an action explicitly through
//! [`crate::Ui::enqueue_action`] (or [`crate::AppUiExt::enqueue_ui_action`]).

use bevy_ecs::prelude::*;
use embedded_ui_widgets::{ActionId, UiAction};

use crate::plugin::UiRuntime;
use crate::status::{UiBridgeError, UiStatus};

/// Event triggered for each semantic action drained from the runtime.
///
/// Observers registered with `app.add_observer(...)` receive it as
/// `On<UiActionEvent>` during the Actions stage. `tag` is the opaque action
/// tag registered for the node (`Ui::set_action`), if any.
#[derive(Event, Clone, Copy, Debug, PartialEq)]
pub struct UiActionEvent {
    /// The semantic action that was drained from the runtime queue.
    pub action: UiAction,
    /// The action tag attached to the target node, if one was registered.
    pub tag: Option<ActionId>,
}

/// Buffered form of [`UiActionEvent`] for systems (`MessageReader`).
///
/// The message is written in the Actions stage. A system in `Update` or
/// `PostUpdate` can read it the same frame; reads advance a per-system cursor,
/// so each system sees every action once.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct UiActionMessage {
    /// The semantic action that was drained from the runtime queue.
    pub action: UiAction,
    /// The action tag attached to the target node, if one was registered.
    pub tag: Option<ActionId>,
}

/// Drain the runtime action queue and deliver each action to Bevy.
///
/// Runs as an exclusive system in [`crate::UiSet::Actions`] so `World::trigger`
/// observers execute immediately: an observer can update a resource or the
/// UI, and the following Bind/Layout/Paint stages of the same frame see the
/// result.
///
/// Order and failure rules:
/// - actions are drained in FIFO order; duplicate actions are all delivered;
/// - an action whose target node is no longer alive is not delivered; a typed
///   [`UiBridgeError::StaleAction`] is recorded in [`UiStatus`] instead;
/// - actions enqueued while dispatching (for example by an observer) stay in
///   the queue for the next frame, so a handler cannot cause an unbounded loop
///   inside one frame.
pub(crate) fn dispatch_actions(world: &mut World) {
    let actions = world.resource_mut::<UiRuntime>().take_actions();
    for action in actions {
        let (alive, tag) = {
            let ui = world.resource::<UiRuntime>();
            (
                ui.tree().is_alive(action.node()),
                ui.action_for(action.node()),
            )
        };
        if !alive {
            world
                .resource_mut::<UiStatus>()
                .record(UiBridgeError::StaleAction { action });
            continue;
        }
        // Buffered readers that run later in this frame see the action; then
        // observers run immediately with the same payload.
        world.write_message(UiActionMessage { action, tag });
        world.trigger(UiActionEvent { action, tag });
    }
}
