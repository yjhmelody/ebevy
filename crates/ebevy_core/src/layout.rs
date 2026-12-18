//! Taffy-backed layout adapter.
//!
//! Taffy 0.14 is the same layout line used by Bevy 0.20.1. The public style
//! types live in this crate; no Taffy type escapes this module's API.

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use taffy::prelude::{
    AlignItems as TaffyAlignItems, AvailableSpace, Dimension as TaffyDimension, Display,
    FlexDirection as TaffyFlexDirection, JustifyContent as TaffyJustifyContent, LengthPercentage,
    Size, Style, TaffyTree,
};
use taffy::{NodeId as TaffyNodeId, compute_leaf_layout};

use crate::geometry::{LogicalRect, LogicalSize};
use crate::style::{AlignItems, Dimension, FlexDirection, JustifyContent, LayoutStyle};
use crate::tree::UiTree;

#[derive(Debug)]
pub enum LayoutError {
    NoRoot,
    Engine(taffy::TaffyError),
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRoot => f.write_str("cannot lay out a tree without a root node"),
            Self::Engine(error) => write!(f, "layout engine error: {error}"),
        }
    }
}

impl core::error::Error for LayoutError {}

impl From<taffy::TaffyError> for LayoutError {
    fn from(value: taffy::TaffyError) -> Self {
        Self::Engine(value)
    }
}

fn map_dimension(value: Dimension) -> TaffyDimension {
    match value {
        Dimension::Auto => TaffyDimension::auto(),
        Dimension::Px(px) => TaffyDimension::length(px),
        Dimension::Percent(percent) => TaffyDimension::percent(percent / 100.0),
    }
}

fn map_style(style: &LayoutStyle, visible: bool) -> Style {
    let align_items = match style.align_items {
        AlignItems::Start => TaffyAlignItems::START,
        AlignItems::Center => TaffyAlignItems::CENTER,
        AlignItems::End => TaffyAlignItems::END,
        AlignItems::Stretch => TaffyAlignItems::STRETCH,
    };
    let justify_content = match style.justify_content {
        JustifyContent::Start => TaffyJustifyContent::START,
        JustifyContent::Center => TaffyJustifyContent::CENTER,
        JustifyContent::End => TaffyJustifyContent::END,
        JustifyContent::SpaceBetween => TaffyJustifyContent::SPACE_BETWEEN,
    };

    Style {
        display: if visible {
            Display::Flex
        } else {
            Display::None
        },
        flex_direction: match style.direction {
            FlexDirection::Row => TaffyFlexDirection::Row,
            FlexDirection::Column => TaffyFlexDirection::Column,
        },
        size: Size {
            width: map_dimension(style.width),
            height: map_dimension(style.height),
        },
        padding: taffy::geometry::Rect {
            left: LengthPercentage::length(style.padding.left),
            right: LengthPercentage::length(style.padding.right),
            top: LengthPercentage::length(style.padding.top),
            bottom: LengthPercentage::length(style.padding.bottom),
        },
        gap: Size {
            width: LengthPercentage::length(style.gap),
            height: LengthPercentage::length(style.gap),
        },
        align_items: Some(align_items),
        justify_content: Some(justify_content),
        flex_grow: style.grow,
        flex_shrink: style.shrink,
        ..Style::DEFAULT
    }
}

/// Compute logical bounds for every node reachable from the tree root.
///
/// This is an explicit, caller-driven pass: it runs only when the tree is
/// layout-dirty. Taffy's own cache handles unchanged internals; the adapter
/// currently rebuilds its mirror tree, which is the simple and correct v0
/// baseline.
///
/// The pass is two-phase: every fallible engine call and every new rectangle
/// is computed first, and only then are the bounds written back to the tree.
/// A failed pass therefore leaves the previous bounds, the pending layout
/// changes and the dirty flag untouched, so the caller can retry.
pub fn compute_layout<D>(tree: &mut UiTree<D>, viewport: LogicalSize) -> Result<(), LayoutError> {
    let Some(root) = tree.root() else {
        return Err(LayoutError::NoRoot);
    };

    // Reachable nodes in parent-before-child order. Taffy needs all nodes
    // created before their parent/child links are attached.
    let mut reachable = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        reachable.push(id);
        let node = tree.node(id).map_err(|_| LayoutError::NoRoot)?;
        for &child in node.children().iter().rev() {
            stack.push(child);
        }
    }

    let max_index = reachable.iter().map(|id| id.index()).max().unwrap_or(0) + 1;
    let mut taffy_ids: Vec<Option<TaffyNodeId>> = vec![None; max_index];

    let mut taffy: TaffyTree<usize> = TaffyTree::with_capacity(reachable.len().max(1));
    for &id in &reachable {
        let node = tree.node(id).map_err(|_| LayoutError::NoRoot)?;
        let style = map_style(node.style(), node.is_visible());
        let taffy_id = taffy.new_leaf_with_context(style, id.index())?;
        taffy_ids[id.index()] = Some(taffy_id);
    }

    for &id in &reachable {
        let children = tree
            .node(id)
            .map_err(|_| LayoutError::NoRoot)?
            .children()
            .to_vec();
        let Some(parent_taffy) = taffy_ids[id.index()] else {
            continue;
        };
        for child in children {
            if let Some(child_taffy) = taffy_ids[child.index()] {
                taffy.add_child(parent_taffy, child_taffy)?;
            }
        }
    }

    let Some(root_taffy) = taffy_ids[root.index()] else {
        return Err(LayoutError::NoRoot);
    };

    let available = Size {
        width: AvailableSpace::Definite(viewport.width.max(0.0)),
        height: AvailableSpace::Definite(viewport.height.max(0.0)),
    };

    taffy.compute_layout_with_measure(root_taffy, available, |inputs, _node, context, style| {
        let measured = context
            .and_then(|index| tree.measured_size_at(*index))
            .unwrap_or(LogicalSize::ZERO);
        compute_leaf_layout(
            inputs,
            style,
            |_, _| 0.0,
            |known, _available| Size {
                width: known.width.unwrap_or(measured.width),
                height: known.height.unwrap_or(measured.height),
            },
        )
    })?;

    let mut absolute: Vec<LogicalRect> = vec![LogicalRect::ZERO; max_index];
    for &id in &reachable {
        let Some(taffy_id) = taffy_ids[id.index()] else {
            continue;
        };
        let layout = taffy.layout(taffy_id)?;
        let parent_origin = tree
            .node(id)
            .ok()
            .and_then(|node| node.parent())
            .and_then(|parent| absolute.get(parent.index()).copied())
            .unwrap_or(LogicalRect::ZERO);
        let rect = LogicalRect::new(
            parent_origin.x + layout.location.x,
            parent_origin.y + layout.location.y,
            layout.size.width.max(0.0),
            layout.size.height.max(0.0),
        );
        absolute[id.index()] = rect;
    }

    // Everything fallible has succeeded; apply the new bounds in one pass.
    for &id in &reachable {
        tree.set_layout_bounds(id, absolute[id.index()])
            .map_err(|_| LayoutError::NoRoot)?;
    }

    tree.finish_layout();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{Edges, LayoutStyle};
    use crate::tree::UiTree;

    fn style(direction: FlexDirection) -> LayoutStyle {
        LayoutStyle {
            direction,
            width: Dimension::percent(100.0),
            height: Dimension::percent(100.0),
            padding: Edges::all(10.0),
            gap: 5.0,
            ..LayoutStyle::default()
        }
    }

    #[test]
    fn column_padding_and_gap_are_applied() {
        let mut tree = UiTree::new(16);
        let root = tree.add((), style(FlexDirection::Column)).unwrap();
        tree.set_root(root).unwrap();
        let a = tree
            .add((), LayoutStyle::default().width_px(20.0).height_px(10.0))
            .unwrap();
        let b = tree
            .add((), LayoutStyle::default().width_px(20.0).height_px(10.0))
            .unwrap();
        tree.append_child(root, a).unwrap();
        tree.append_child(root, b).unwrap();

        compute_layout(&mut tree, LogicalSize::new(100.0, 80.0)).unwrap();
        let root_bounds = tree.bounds(root).unwrap();
        let a_bounds = tree.bounds(a).unwrap();
        let b_bounds = tree.bounds(b).unwrap();
        assert_eq!(root_bounds, LogicalRect::new(0.0, 0.0, 100.0, 80.0));
        assert_eq!(a_bounds, LogicalRect::new(10.0, 10.0, 20.0, 10.0));
        assert_eq!(b_bounds, LogicalRect::new(10.0, 25.0, 20.0, 10.0));
        assert!(!tree.layout_dirty());
    }

    #[test]
    fn measured_leaf_size_flows_into_layout() {
        let mut tree = UiTree::new(8);
        let root = tree.add((), style(FlexDirection::Column)).unwrap();
        tree.set_root(root).unwrap();
        let text = tree.add((), LayoutStyle::default()).unwrap();
        tree.set_measured_size(text, Some(LogicalSize::new(36.0, 16.0)))
            .unwrap();
        tree.append_child(root, text).unwrap();

        compute_layout(&mut tree, LogicalSize::new(80.0, 60.0)).unwrap();
        assert_eq!(
            tree.bounds(text).unwrap(),
            LogicalRect::new(10.0, 10.0, 36.0, 16.0)
        );
    }

    #[test]
    fn hidden_node_has_zero_bounds() {
        let mut tree = UiTree::new(8);
        let root = tree.add((), style(FlexDirection::Column)).unwrap();
        tree.set_root(root).unwrap();
        let child = tree
            .add((), LayoutStyle::default().width_px(20.0).height_px(10.0))
            .unwrap();
        tree.append_child(root, child).unwrap();
        compute_layout(&mut tree, LogicalSize::new(100.0, 100.0)).unwrap();
        tree.set_visible(child, false).unwrap();
        compute_layout(&mut tree, LogicalSize::new(100.0, 100.0)).unwrap();
        assert_eq!(tree.bounds(child).unwrap(), LogicalRect::ZERO);
    }

    #[test]
    fn failed_layout_keeps_previous_bounds_and_dirty_state() {
        let mut tree = UiTree::new(8);
        let root = tree.add((), style(FlexDirection::Column)).unwrap();
        tree.set_root(root).unwrap();
        let child = tree
            .add((), LayoutStyle::default().width_px(20.0).height_px(10.0))
            .unwrap();
        tree.append_child(root, child).unwrap();
        compute_layout(&mut tree, LogicalSize::new(100.0, 80.0)).unwrap();
        let root_bounds = tree.bounds(root).unwrap();
        let child_bounds = tree.bounds(child).unwrap();
        assert_ne!(root_bounds, LogicalRect::ZERO);
        assert_ne!(root_bounds, child_bounds);
        tree.take_layout_changes();

        // Make `child` the root and drop it again. `root` stays alive as an
        // orphan with its old geometry, and the tree now has no root.
        tree.set_root(child).unwrap();
        tree.remove_subtree(child).unwrap();
        assert_eq!(tree.root(), None);
        assert!(tree.layout_dirty());
        tree.take_layout_changes();

        assert!(matches!(
            compute_layout(&mut tree, LogicalSize::new(100.0, 80.0)),
            Err(LayoutError::NoRoot)
        ));
        assert_eq!(tree.bounds(root), Some(root_bounds));
        assert!(tree.take_layout_changes().is_empty());
        assert!(
            tree.layout_dirty(),
            "a failed pass must keep layout pending for retry"
        );

        // The same live tree recovers once a root is available again.
        tree.set_root(root).unwrap();
        compute_layout(&mut tree, LogicalSize::new(100.0, 80.0)).unwrap();
        assert_eq!(tree.bounds(root), Some(root_bounds));
        assert!(!tree.layout_dirty());
    }
}
