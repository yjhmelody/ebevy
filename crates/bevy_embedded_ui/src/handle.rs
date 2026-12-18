//! Entity ↔ runtime node links and their lifecycle.
//!
//! A [`UiNodeRef`] (also exported as [`UiHandle`]) is a small non-owning
//! component: it stores only the generation-checked `NodeId` and never copies
//! node state, geometry or styles. The policy is deliberately explicit (see
//! the crate README for the full table):
//!
//! - **Entity first, node second.** Despawning an entity or removing its
//!   `UiNodeRef` does **not** remove the UI node, invalidate anything, damage
//!   anything or call the surface. The runtime tree owns its nodes; a node
//!   may be referenced by zero, one or several entities.
//! - **Node first, entity second.** Removing a node with
//!   [`crate::Ui::remove_subtree`] also releases its bindings and action tags and
//!   requests a full-viewport repaint (0003 semantics). Entities that still
//!   carry a `UiNodeRef` to the removed subtree are not despawned (they may
//!   hold application state); the adapter's cleanup runs in the Actions stage
//!   (before dispatch) and again in the Ack stage (after Present), so a stale
//!   link is removed before any UI-pipeline system could use it and by the end
//!   of the frame in which the node was removed.
//! - **Typed failures, no stale access.** Direct calls with a removed
//!   `NodeId` fail with `UiError::Tree(TreeError::UnknownNode)` /
//!   `BindingError::Unknown`; the binding adapter records
//!   [`crate::UiBridgeError::StaleBinding`] and actions targeting removed nodes
//!   record [`crate::UiBridgeError::StaleAction`]. No API in this crate
//!   dereferences a `NodeId` without going through a checked runtime method.
//!
//! `UiHandle` is **not RAII**: there is no `Drop` that removes the node.
//! Removal is always explicit through the runtime (`Ui::remove_subtree`).

use bevy_ecs::prelude::*;

use crate::plugin::UiRuntime;
use embedded_ui_core::NodeId;

/// A non-owning link from an entity to a runtime UI node.
///
/// The `NodeId` stays generation-checked: if the node (or an ancestor) is
/// removed, the old id no longer resolves. The adapter removes this component
/// from entities whose node disappeared; see the module docs for the lifecycle
/// policy.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UiNodeRef(pub NodeId);

/// Alias for the entity ↔ node link component: a "UI handle" that can be
/// spawned on an entity. It is not RAII.
pub type UiHandle = UiNodeRef;

impl UiNodeRef {
    /// Link an entity to `node`.
    pub const fn new(node: NodeId) -> Self {
        Self(node)
    }

    /// The runtime node id this handle refers to.
    pub const fn node(self) -> NodeId {
        self.0
    }
}

/// Remove `UiNodeRef` components that point at nodes no longer in the tree.
///
/// Runs in [`crate::UiSet::Actions`] (before action dispatch and before all
/// binding/layout/paint stages), chained before dispatch so its deferred
/// removals are applied before dispatch runs, and again in [`crate::UiSet::Ack`]
/// so nodes removed by a user `Update` system are pruned by the end of the
/// same frame. It only visits entities that have `UiNodeRef`; it never scans
/// bindings and it never mutates the UI tree, so cleanup cannot damage or
/// repaint anything. An entity whose node was removed keeps its other
/// components; only the stale link component is removed.
pub(crate) fn prune_stale_node_refs(
    mut commands: Commands,
    ui: Res<UiRuntime>,
    node_refs: Query<(Entity, &UiNodeRef)>,
) {
    for (entity, node_ref) in &node_refs {
        if !ui.tree().is_alive(node_ref.0) {
            commands.entity(entity).remove::<UiNodeRef>();
        }
    }
}
