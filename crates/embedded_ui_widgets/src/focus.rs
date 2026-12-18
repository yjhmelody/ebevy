//! Focus rules for the v0 runtime.
//!
//! # Order
//!
//! The tab order is the tree's **pre-order** (parent, then children in child
//! order), filtered to nodes that are effectively visible and carry an
//! enabled interactive widget (button or slider). It is paint order, so the
//! order is deterministic and needs no separate tab-index table; explicit tab
//! indices are not part of v0.
//!
//! # Fallback
//!
//! Focus never dangles. Removing a focused node (or an ancestor), hiding it or
//! an ancestor, or disabling it clears focus to the neutral `None` state. The
//! next Tab focuses the first focusable node and Shift+Tab focuses the last.
//! There is no implicit focus transfer to another node.
//!
//! # Geometry
//!
//! Directional navigation reads the same cached logical bounds that hit
//! testing uses (after `ensure_layout`); it never triggers a layout pass of
//! its own and never calls Taffy. A candidate must lie strictly in the
//! requested direction (touching edges count as in front). The score is
//! `primary_axis_gap + 2 * off_axis_gap`, where a gap is the distance between
//! the two node rectangles on that axis (0 when their projections overlap).
//! The lowest score wins and ties go to the earlier node in tab order. This
//! keeps wide controls reachable: a full-width slider overlaps a button above
//! it on the x axis, so moving down lands on the slider rather than on a
//! narrow button further below. Arrow navigation does not wrap; Tab/Shift+Tab
//! do.

use alloc::vec::Vec;
use core::fmt;

use embedded_ui_core::NodeId;

use crate::input::NavigationDirection;
use crate::ui::Ui;

/// Typed failure of a programmatic focus request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusError {
    /// The node is alive but is not a visible, enabled button or slider.
    NotFocusable(NodeId),
}

impl fmt::Display for FocusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFocusable(node) => write!(
                f,
                "UI node {} is not a visible, enabled button or slider",
                node.index()
            ),
        }
    }
}

impl core::error::Error for FocusError {}

/// Whether `id` is alive and every node on its ancestor chain is visible.
///
/// Paint skips a hidden node and its whole subtree; hit testing, focus and
/// hover use this predicate so a descendant of a hidden container is never
/// interactive while it is invisible.
pub(crate) fn is_effectively_visible(ui: &Ui, id: NodeId) -> bool {
    let mut cursor = Some(id);
    while let Some(current) = cursor {
        let Ok(node) = ui.tree().node(current) else {
            return false;
        };
        if !node.is_visible() {
            return false;
        }
        cursor = node.parent();
    }
    true
}

/// Whether `id` can take focus right now: effectively visible, interactive
/// (button/slider) and not disabled.
pub(crate) fn is_focusable(ui: &Ui, id: NodeId) -> bool {
    if !is_effectively_visible(ui, id) {
        return false;
    }
    ui.widget(id).is_ok_and(|widget| widget.is_focusable())
}

/// Whether `id` is an effectively visible, enabled interactive widget. This is
/// the hover/target predicate; a disabled control is not hovered.
pub(crate) fn is_enabled_interactive(ui: &Ui, id: NodeId) -> bool {
    if !is_effectively_visible(ui, id) {
        return false;
    }
    ui.widget(id)
        .is_ok_and(|widget| widget.is_interactive() && !widget.is_disabled())
}

/// The current tab order: paint/tree pre-order of visible, enabled controls.
pub(crate) fn focus_order(ui: &Ui) -> Vec<NodeId> {
    let mut order = Vec::new();
    let Some(root) = ui.tree().root() else {
        return order;
    };
    let mut stack = alloc::vec![root];
    while let Some(id) = stack.pop() {
        let Ok(node) = ui.tree().node(id) else {
            continue;
        };
        if !node.is_visible() {
            continue;
        }
        if is_focusable(ui, id) {
            order.push(id);
        }
        for &child in node.children().iter().rev() {
            stack.push(child);
        }
    }
    order
}

/// Next (or previous) focusable node in `order`, wrapping at the ends.
///
/// With no current focus the first node is chosen going forward and the last
/// going backward. A current node that is no longer in `order` is treated as
/// no focus.
pub(crate) fn next_focusable(
    order: &[NodeId],
    current: Option<NodeId>,
    forward: bool,
) -> Option<NodeId> {
    if order.is_empty() {
        return None;
    }
    let Some(index) = current.and_then(|node| order.iter().position(|item| *item == node)) else {
        return Some(if forward {
            order[0]
        } else {
            order[order.len() - 1]
        });
    };
    let next = if forward {
        (index + 1) % order.len()
    } else {
        (index + order.len() - 1) % order.len()
    };
    Some(order[next])
}

/// Distance between two 1D intervals (`0` when they overlap).
#[inline]
fn interval_gap(a0: f32, a1: f32, b0: f32, b1: f32) -> f32 {
    (b0 - a1).max(a0 - b1).max(0.0)
}

/// Basic spatial focus navigation over the cached layout rectangles.
pub(crate) fn directional_target(
    ui: &Ui,
    order: &[NodeId],
    current: NodeId,
    direction: NavigationDirection,
) -> Option<NodeId> {
    let current_bounds = ui.bounds(current)?;
    let mut best: Option<(NodeId, f32)> = None;
    for &candidate in order {
        if candidate == current {
            continue;
        }
        let Some(bounds) = ui.bounds(candidate) else {
            continue;
        };
        let (primary, off_axis) = match direction {
            NavigationDirection::Right => (
                bounds.x - current_bounds.right(),
                interval_gap(
                    current_bounds.y,
                    current_bounds.bottom(),
                    bounds.y,
                    bounds.bottom(),
                ),
            ),
            NavigationDirection::Left => (
                current_bounds.x - bounds.right(),
                interval_gap(
                    current_bounds.y,
                    current_bounds.bottom(),
                    bounds.y,
                    bounds.bottom(),
                ),
            ),
            NavigationDirection::Down => (
                bounds.y - current_bounds.bottom(),
                interval_gap(
                    current_bounds.x,
                    current_bounds.right(),
                    bounds.x,
                    bounds.right(),
                ),
            ),
            NavigationDirection::Up => (
                current_bounds.y - bounds.bottom(),
                interval_gap(
                    current_bounds.x,
                    current_bounds.right(),
                    bounds.x,
                    bounds.right(),
                ),
            ),
        };
        // The candidate must not be behind the current node on the requested
        // axis. A zero gap (touching edges, e.g. a button directly above a
        // full-width slider) counts as being in front; half a logical pixel
        // absorbs float noise from Taffy's layout without accepting same-line
        // peers.
        if primary < -0.5 {
            continue;
        }
        let score = primary.max(0.0) + 2.0 * off_axis;
        if best.is_none_or(|(_, best_score)| score < best_score) {
            best = Some((candidate, score));
        }
    }
    best.map(|(node, _)| node)
}
