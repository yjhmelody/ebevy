//! Retained UI tree: stable node identities, hierarchy, layout inputs and
//! invalidations. This is deliberately independent of any ECS.

use alloc::vec::Vec;
use core::fmt;

use crate::geometry::{LogicalRect, LogicalSize};
use crate::style::LayoutStyle;

/// Opaque, generation-checked identity of a live node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId {
    index: u32,
    generation: u32,
}

impl NodeId {
    #[inline]
    pub const fn index(self) -> usize {
        self.index as usize
    }

    #[inline]
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

/// A retained node. Fields are private so invalidation rules cannot be
/// bypassed by mutating geometry or style directly.
pub struct Node<D> {
    pub(crate) parent: Option<NodeId>,
    pub(crate) children: Vec<NodeId>,
    pub(crate) style: LayoutStyle,
    pub(crate) data: D,
    pub(crate) visible: bool,
    pub(crate) measured_size: Option<LogicalSize>,
    pub(crate) bounds: LogicalRect,
}

impl<D> Node<D> {
    #[inline]
    pub fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    #[inline]
    pub fn children(&self) -> &[NodeId] {
        &self.children
    }

    #[inline]
    pub fn style(&self) -> &LayoutStyle {
        &self.style
    }

    #[inline]
    pub fn data(&self) -> &D {
        &self.data
    }

    #[inline]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Logical bounds from the latest layout pass. Zero before the first pass.
    #[inline]
    pub fn bounds(&self) -> LogicalRect {
        self.bounds
    }

    #[inline]
    pub fn measured_size(&self) -> Option<LogicalSize> {
        self.measured_size
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeError {
    /// No free slot remained (argument is the configured limit).
    Capacity(usize),
    UnknownNode(NodeId),
    Cycle,
    /// The current root cannot become a child; make another node the root
    /// first with [`UiTree::set_root`].
    RootCannotBeChild,
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Capacity(max) => write!(f, "UI node capacity exhausted (max {max})"),
            Self::UnknownNode(id) => {
                write!(f, "UI node {:?}/{} is not alive", id.index, id.generation)
            }
            Self::Cycle => f.write_str("attaching this child would create a cycle"),
            Self::RootCannotBeChild => f.write_str("the UI root cannot be attached as a child"),
        }
    }
}

impl core::error::Error for TreeError {}

/// Record of a node's bounds changing during one layout pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutChange {
    pub node: NodeId,
    pub old: LogicalRect,
    pub new: LogicalRect,
}

struct Slot<D> {
    generation: u32,
    node: Option<Node<D>>,
}

/// A bounded, generation-safe, retained tree.
///
/// All remove/insert operations update invalidation state. A layout pass
/// should read styles/measures, call [`Self::set_layout_bounds`] for every
/// reachable node, then call [`Self::finish_layout`].
pub struct UiTree<D> {
    slots: Vec<Slot<D>>,
    free: Vec<usize>,
    root: Option<NodeId>,
    max_nodes: usize,
    layout_dirty: bool,
    paint_dirty: Vec<NodeId>,
    layout_changes: Vec<LayoutChange>,
    full_repaint: bool,
}

impl<D> UiTree<D> {
    pub fn new(max_nodes: usize) -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            root: None,
            max_nodes,
            layout_dirty: false,
            paint_dirty: Vec::new(),
            layout_changes: Vec::new(),
            full_repaint: false,
        }
    }

    #[inline]
    pub fn max_nodes(&self) -> usize {
        self.max_nodes
    }

    #[inline]
    pub fn root(&self) -> Option<NodeId> {
        self.root
    }

    #[inline]
    pub fn layout_dirty(&self) -> bool {
        self.layout_dirty
    }

    /// Number of live nodes (not the capacity).
    pub fn node_count(&self) -> usize {
        self.slots.iter().filter(|slot| slot.node.is_some()).count()
    }

    #[inline]
    fn resolve(&self, id: NodeId) -> Option<&Node<D>> {
        self.slots
            .get(id.index as usize)
            .filter(|slot| slot.generation == id.generation)
            .and_then(|slot| slot.node.as_ref())
    }

    #[cfg(feature = "taffy-layout")]
    #[inline]
    pub(crate) fn measured_size_at(&self, index: usize) -> Option<LogicalSize> {
        self.slots
            .get(index)
            .and_then(|slot| slot.node.as_ref())
            .and_then(|node| node.measured_size)
    }

    #[inline]
    fn resolve_mut(&mut self, id: NodeId) -> Option<&mut Node<D>> {
        self.slots
            .get_mut(id.index as usize)
            .filter(|slot| slot.generation == id.generation)
            .and_then(|slot| slot.node.as_mut())
    }

    #[inline]
    pub fn node(&self, id: NodeId) -> Result<&Node<D>, TreeError> {
        self.resolve(id).ok_or(TreeError::UnknownNode(id))
    }

    #[inline]
    pub fn node_mut(&mut self, id: NodeId) -> Result<&mut Node<D>, TreeError> {
        self.resolve_mut(id).ok_or(TreeError::UnknownNode(id))
    }

    #[inline]
    pub fn data(&self, id: NodeId) -> Result<&D, TreeError> {
        Ok(&self.node(id)?.data)
    }

    #[inline]
    pub fn data_mut(&mut self, id: NodeId) -> Result<&mut D, TreeError> {
        Ok(&mut self.node_mut(id)?.data)
    }

    #[inline]
    pub fn bounds(&self, id: NodeId) -> Option<LogicalRect> {
        self.resolve(id).map(|node| node.bounds)
    }

    #[inline]
    pub fn is_alive(&self, id: NodeId) -> bool {
        self.resolve(id).is_some()
    }

    /// Create an unattached node. It becomes visible to layout once attached.
    pub fn add(&mut self, data: D, style: LayoutStyle) -> Result<NodeId, TreeError> {
        let node = Node {
            parent: None,
            children: Vec::new(),
            style,
            data,
            visible: true,
            measured_size: None,
            bounds: LogicalRect::ZERO,
        };

        let (index, generation) = if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index];
            debug_assert!(slot.node.is_none());
            slot.node = Some(node);
            (index, slot.generation)
        } else {
            if self.slots.len() >= self.max_nodes {
                return Err(TreeError::Capacity(self.max_nodes));
            }
            let index = self.slots.len();
            self.slots.push(Slot {
                generation: 0,
                node: Some(node),
            });
            (index, 0)
        };

        let id = NodeId {
            index: index as u32,
            generation,
        };
        self.layout_dirty = true;
        self.paint_dirty.push(id);
        Ok(id)
    }

    pub fn set_root(&mut self, id: NodeId) -> Result<(), TreeError> {
        let old_parent = self.node(id)?.parent;
        if let Some(parent) = old_parent {
            self.detach(id, parent)?;
        }
        self.node_mut(id)?.parent = None;
        self.root = Some(id);
        self.layout_dirty = true;
        Ok(())
    }

    /// Append `child` as the last child of `parent`, detaching it from any
    /// previous parent first. Cycles are rejected.
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), TreeError> {
        if parent == child {
            return Err(TreeError::Cycle);
        }
        let mut cursor = Some(parent);
        while let Some(current) = cursor {
            if current == child {
                return Err(TreeError::Cycle);
            }
            cursor = self.node(current)?.parent;
        }
        if self.root == Some(child) {
            return Err(TreeError::RootCannotBeChild);
        }

        let (child_parent, same_parent) = {
            let node = self.node(child)?;
            (node.parent, node.parent == Some(parent))
        };
        if same_parent {
            return Ok(());
        }
        if let Some(old_parent) = child_parent {
            self.detach(child, old_parent)?;
        }
        self.node_mut(child)?.parent = Some(parent);
        self.node_mut(parent)?.children.push(child);
        self.layout_dirty = true;
        Ok(())
    }

    fn detach(&mut self, child: NodeId, parent: NodeId) -> Result<(), TreeError> {
        let parent_node = self.node_mut(parent)?;
        parent_node.children.retain(|candidate| *candidate != child);
        if let Some(node) = self.resolve_mut(child) {
            node.parent = None;
        }
        Ok(())
    }

    /// Remove a node and all descendants. Old ids become invalid because the
    /// slot generation is bumped. Removal requests a full repaint because a
    /// removed subtree's old geometry is no longer available to compare.
    pub fn remove_subtree(&mut self, id: NodeId) -> Result<(), TreeError> {
        if self.resolve(id).is_none() {
            return Err(TreeError::UnknownNode(id));
        }
        let parent = self.resolve(id).and_then(|node| node.parent);

        let mut stack = alloc::vec![id];
        while let Some(current) = stack.pop() {
            let children = match self.resolve(current) {
                Some(node) => node.children.clone(),
                None => continue,
            };
            stack.extend(children);
            self.release(current);
        }

        if let Some(parent) = parent {
            if let Some(node) = self.resolve_mut(parent) {
                node.children.retain(|candidate| *candidate != id);
            }
        } else if self.root == Some(id) {
            self.root = None;
        }

        self.layout_dirty = true;
        self.full_repaint = true;
        Ok(())
    }

    fn release(&mut self, id: NodeId) {
        if let Some(slot) = self.slots.get_mut(id.index as usize)
            && slot.generation == id.generation
            && slot.node.take().is_some()
        {
            slot.generation = slot.generation.wrapping_add(1);
            self.free.push(id.index as usize);
        }
    }

    pub fn set_style(&mut self, id: NodeId, style: LayoutStyle) -> Result<(), TreeError> {
        let node = self.node_mut(id)?;
        if node.style != style {
            node.style = style;
            self.layout_dirty = true;
        }
        Ok(())
    }

    pub fn set_measured_size(
        &mut self,
        id: NodeId,
        size: Option<LogicalSize>,
    ) -> Result<(), TreeError> {
        let node = self.node_mut(id)?;
        if node.measured_size != size {
            node.measured_size = size;
            self.layout_dirty = true;
        }
        Ok(())
    }

    pub fn set_visible(&mut self, id: NodeId, visible: bool) -> Result<(), TreeError> {
        let node = self.node_mut(id)?;
        if node.visible != visible {
            node.visible = visible;
            self.layout_dirty = true;
        }
        Ok(())
    }

    /// Mark a node's appearance as changed without changing layout inputs.
    pub fn mark_paint_dirty(&mut self, id: NodeId) -> Result<(), TreeError> {
        if self.resolve(id).is_none() {
            return Err(TreeError::UnknownNode(id));
        }
        if !self.paint_dirty.contains(&id) {
            self.paint_dirty.push(id);
        }
        Ok(())
    }

    /// Called by the layout adapter once bounds for `id` are known.
    pub fn set_layout_bounds(&mut self, id: NodeId, bounds: LogicalRect) -> Result<(), TreeError> {
        let node = self.node_mut(id)?;
        let old = node.bounds;
        if old != bounds {
            node.bounds = bounds;
            self.layout_changes.push(LayoutChange {
                node: id,
                old,
                new: bounds,
            });
        }
        Ok(())
    }

    /// Signals that the pass consumed every pending layout input.
    pub fn finish_layout(&mut self) {
        self.layout_dirty = false;
    }

    pub fn take_layout_changes(&mut self) -> Vec<LayoutChange> {
        core::mem::take(&mut self.layout_changes)
    }

    pub fn take_paint_dirty(&mut self) -> Vec<NodeId> {
        core::mem::take(&mut self.paint_dirty)
    }

    /// Force a full viewport repaint on the next frame.
    pub fn request_full_repaint(&mut self) {
        self.full_repaint = true;
    }

    pub fn take_full_repaint(&mut self) -> bool {
        core::mem::replace(&mut self.full_repaint, false)
    }

    /// Iterate live nodes in slot order. This is used by runtime bookkeeping;
    /// painting follows the tree's child order instead.
    pub fn iter(&self) -> impl Iterator<Item = (NodeId, &Node<D>)> {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            slot.node.as_ref().map(|node| {
                (
                    NodeId {
                        index: index as u32,
                        generation: slot.generation,
                    },
                    node,
                )
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree_with_root() -> (UiTree<&'static str>, NodeId) {
        let mut tree = UiTree::new(8);
        let root = tree.add("root", LayoutStyle::column()).unwrap();
        tree.set_root(root).unwrap();
        (tree, root)
    }

    #[test]
    fn generations_reject_stale_ids() {
        let (mut tree, root) = tree_with_root();
        let child = tree.add("child", LayoutStyle::default()).unwrap();
        tree.append_child(root, child).unwrap();
        tree.remove_subtree(child).unwrap();
        assert!(!tree.is_alive(child));
        assert!(tree.data(child).is_err());
        let reused = tree.add("reused", LayoutStyle::default()).unwrap();
        assert_ne!(reused.generation(), child.generation());
    }

    #[test]
    fn cycles_are_rejected() {
        let (mut tree, root) = tree_with_root();
        let child = tree.add("child", LayoutStyle::default()).unwrap();
        tree.append_child(root, child).unwrap();
        assert_eq!(tree.append_child(child, root), Err(TreeError::Cycle));
    }

    #[test]
    fn the_root_cannot_become_a_child() {
        let (mut tree, root) = tree_with_root();
        let standalone = tree.add("standalone", LayoutStyle::default()).unwrap();
        assert_eq!(
            tree.append_child(standalone, root),
            Err(TreeError::RootCannotBeChild)
        );
        assert_eq!(tree.root(), Some(root));
        assert_eq!(tree.node(root).unwrap().parent(), None);
        assert!(tree.node(standalone).unwrap().children().is_empty());
        assert!(tree.is_alive(root));
    }

    #[test]
    fn capacity_is_explicit() {
        let mut tree = UiTree::new(1);
        let root = tree.add("root", LayoutStyle::default()).unwrap();
        tree.set_root(root).unwrap();
        assert_eq!(
            tree.add("second", LayoutStyle::default()),
            Err(TreeError::Capacity(1))
        );
    }

    #[test]
    fn bounds_changes_are_recorded_and_paint_is_separate() {
        let (mut tree, root) = tree_with_root();
        tree.set_layout_bounds(root, LogicalRect::new(0.0, 0.0, 10.0, 10.0))
            .unwrap();
        assert_eq!(tree.take_layout_changes().len(), 1);
        tree.finish_layout();
        tree.set_layout_bounds(root, LogicalRect::new(0.0, 0.0, 10.0, 10.0))
            .unwrap();
        assert!(tree.take_layout_changes().is_empty());
        tree.mark_paint_dirty(root).unwrap();
        assert_eq!(tree.take_paint_dirty(), alloc::vec![root]);
        assert!(!tree.layout_dirty());
    }
}
