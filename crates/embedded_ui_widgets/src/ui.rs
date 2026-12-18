//! The v0 retained widget runtime: build tree, sync invalidations, paint
//! damaged regions and present through a Surface.

use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::fmt;

use embedded_ui_core::layout::{LayoutError, compute_layout};
use embedded_ui_core::{
    AlignItems, DirtyRegions, Edges, JustifyContent, LayoutStyle, LogicalRect, LogicalSize, NodeId,
    PhysicalRect, PhysicalSize, TreeError, UiTree,
};
use embedded_ui_render::{
    Color, DrawCommand, DrawList, FrameBuffer, Persistence, Surface, SurfaceError, SurfaceInfo,
    bitmap_text_size, rasterize,
};

use crate::action::{ACTION_QUEUE_CAPACITY, ActionError, ActionId, UiAction};
use crate::binding::{
    BindingError, BindingId, BindingProperty, BindingStep, BindingTable, BindingUpdate,
};
use crate::theme::Theme;
use crate::widget::{Border, Widget};

/// Explicit capacity limits for one [`Ui`] runtime.
///
/// These are the only runtime-adjustable budgets in 0003. Everything else is
/// either a fixed compile-time capacity (the damage set is `DirtyRegions<8>`)
/// or not implemented yet:
///
/// - the input/event queue and its `max_events` field belong to 0005;
/// - the tree-depth limit and the draw-command budget (`max_depth`,
///   `max_draw_commands`) belong to 0006 hardening.
///
/// 0004's Bevy adapter consumes these fields as they are and does not add
/// limits of its own. Future budgets (see plan 0003) add fields to this
/// struct, which breaks exhaustive struct literals: start from
/// [`UiLimits::default`] and override individual fields
/// (`UiLimits { max_nodes: 16, ..UiLimits::default() }`) to stay
/// source-compatible across such additions.
///
/// Defaults are 256 live nodes and 64 live bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiLimits {
    /// Maximum number of live nodes in the retained tree. Adding one more
    /// returns `UiError::Tree(TreeError::Capacity(limit))` and leaves the
    /// existing tree untouched.
    pub max_nodes: usize,
    /// Maximum number of live revisioned bindings. Registering one more
    /// returns `UiError::Binding(BindingError::Capacity(limit))`.
    pub max_bindings: usize,
}

impl Default for UiLimits {
    fn default() -> Self {
        Self {
            max_nodes: 256,
            max_bindings: 64,
        }
    }
}

#[derive(Debug)]
pub enum UiError {
    Tree(TreeError),
    Layout(LayoutError),
    Surface(SurfaceError),
    Binding(BindingError),
    Action(ActionError),
    RootAlreadySet,
    RootNotSet,
    WrongWidget {
        node: NodeId,
        expected: &'static str,
    },
}

impl fmt::Display for UiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tree(error) => write!(f, "{error}"),
            Self::Layout(error) => write!(f, "{error}"),
            Self::Surface(error) => write!(f, "{error}"),
            Self::Binding(error) => write!(f, "{error}"),
            Self::Action(error) => write!(f, "{error}"),
            Self::RootAlreadySet => f.write_str("a root already exists"),
            Self::RootNotSet => f.write_str("a root node is required before adding child nodes"),
            Self::WrongWidget { node, expected } => {
                write!(f, "UI node {} is not a {expected}", node.index())
            }
        }
    }
}

impl core::error::Error for UiError {}

impl From<TreeError> for UiError {
    fn from(value: TreeError) -> Self {
        Self::Tree(value)
    }
}

impl From<LayoutError> for UiError {
    fn from(value: LayoutError) -> Self {
        Self::Layout(value)
    }
}

impl From<SurfaceError> for UiError {
    fn from(value: SurfaceError) -> Self {
        Self::Surface(value)
    }
}

impl From<BindingError> for UiError {
    fn from(value: BindingError) -> Self {
        Self::Binding(value)
    }
}

impl From<ActionError> for UiError {
    fn from(value: ActionError) -> Self {
        Self::Action(value)
    }
}

/// Outcome of one render attempt. `damage` is the exact plan that was painted
/// (or attempted); it is useful for tests and diagnostics.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenderStats {
    pub layout_ran: bool,
    pub damage: Vec<PhysicalRect>,
    pub flushed_regions: usize,
    pub flushed_bytes: usize,
}

/// The painted half of a present attempt, returned by [`Ui::begin_paint`].
///
/// When `damage` is non-empty, the Surface transaction was started with
/// `Surface::begin` and the regions were painted into the `FrameBuffer`. The
/// value **must** be passed to [`Ui::present_painted`] so the adapter can
/// flush, end and acknowledge the transaction. Dropping a non-empty
/// `PaintedFrame` abandons an open Surface transaction: the runtime cannot
/// call `abort` without the surface. The Bevy adapter keeps it in a resource
/// between its Paint and Present systems of the same frame.
#[must_use = "a started surface transaction must be passed to Ui::present_painted"]
pub struct PaintedFrame {
    damage: Vec<PhysicalRect>,
    layout_ran: bool,
    started: bool,
}

impl PaintedFrame {
    /// The damage regions that were painted (and must be flushed).
    #[inline]
    pub fn damage(&self) -> &[PhysicalRect] {
        &self.damage
    }

    /// Whether a layout pass ran while preparing this frame.
    #[inline]
    pub fn layout_ran(&self) -> bool {
        self.layout_ran
    }

    /// True when nothing was damaged: no Surface call was made and the frame
    /// can be dropped without presenting.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.damage.is_empty()
    }
}

impl fmt::Debug for PaintedFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PaintedFrame")
            .field("damage", &self.damage)
            .field("layout_ran", &self.layout_ran)
            .field("started", &self.started)
            .finish()
    }
}

/// A v0 retained UI runtime.
pub struct Ui {
    tree: UiTree<Widget>,
    viewport: LogicalSize,
    scale: f32,
    physical_size: PhysicalSize,
    theme: Theme,
    damage: DirtyRegions<8>,
    layout_runs: u64,
    bindings: BindingTable,
    action_queue: VecDeque<UiAction>,
    action_tags: Vec<(NodeId, ActionId)>,
}

impl Ui {
    pub fn new(viewport: LogicalSize) -> Self {
        Self::with_scale(viewport, 1.0)
    }

    pub fn with_scale(viewport: LogicalSize, scale: f32) -> Self {
        Self::with_scale_and_limits(viewport, scale, UiLimits::default())
    }

    pub fn with_limits(viewport: LogicalSize, limits: UiLimits) -> Self {
        Self::with_scale_and_limits(viewport, 1.0, limits)
    }

    pub fn with_scale_and_limits(viewport: LogicalSize, scale: f32, limits: UiLimits) -> Self {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let physical_size =
            SurfaceInfo::new(viewport, scale, embedded_ui_render::PixelFormat::Rgba8888)
                .physical_size;
        Self {
            tree: UiTree::new(limits.max_nodes),
            viewport,
            scale,
            physical_size,
            theme: Theme::default(),
            damage: DirtyRegions::new(),
            layout_runs: 0,
            bindings: BindingTable::new(limits.max_bindings),
            action_queue: VecDeque::new(),
            action_tags: Vec::new(),
        }
    }

    #[inline]
    pub fn viewport(&self) -> LogicalSize {
        self.viewport
    }

    #[inline]
    pub fn scale(&self) -> f32 {
        self.scale
    }

    #[inline]
    pub fn physical_size(&self) -> PhysicalSize {
        self.physical_size
    }

    #[inline]
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    #[inline]
    pub fn tree(&self) -> &UiTree<Widget> {
        &self.tree
    }

    #[inline]
    pub fn layout_runs(&self) -> u64 {
        self.layout_runs
    }

    #[inline]
    pub fn damage(&self) -> &[PhysicalRect] {
        self.damage.as_slice()
    }

    pub fn node_count(&self) -> usize {
        self.tree.node_count()
    }

    pub fn bounds(&self, id: NodeId) -> Option<LogicalRect> {
        self.tree.bounds(id)
    }

    pub fn widget(&self, id: NodeId) -> Result<&Widget, UiError> {
        Ok(self.tree.data(id)?)
    }

    /// Add a root container that fills the viewport with the theme background.
    pub fn root(&mut self, style: LayoutStyle) -> Result<NodeId, UiError> {
        if self.tree.root().is_some() {
            return Err(UiError::RootAlreadySet);
        }
        let fill = self.theme.background;
        self.insert(None, Widget::container(Some(fill), None), style)
    }

    /// Transparent container.
    pub fn container(&mut self, parent: NodeId, style: LayoutStyle) -> Result<NodeId, UiError> {
        self.insert(Some(parent), Widget::container(None, None), style)
    }

    /// A themed filled panel with a one-pixel border.
    pub fn panel(&mut self, parent: NodeId, style: LayoutStyle) -> Result<NodeId, UiError> {
        let widget = Widget::container(
            Some(self.theme.surface),
            Some(Border {
                color: self.theme.border,
                width: 1,
            }),
        );
        self.insert(Some(parent), widget, style)
    }

    pub fn text(&mut self, parent: NodeId, text: &str) -> Result<NodeId, UiError> {
        self.text_styled(parent, text, self.theme.text, 2)
    }

    pub fn heading(&mut self, parent: NodeId, text: &str) -> Result<NodeId, UiError> {
        self.text_styled(parent, text, self.theme.text, 3)
    }

    pub fn muted(&mut self, parent: NodeId, text: &str) -> Result<NodeId, UiError> {
        self.text_styled(parent, text, self.theme.muted, 2)
    }

    pub fn text_styled(
        &mut self,
        parent: NodeId,
        text: &str,
        color: Color,
        scale: u16,
    ) -> Result<NodeId, UiError> {
        let widget = Widget::text(text, color, scale);
        self.insert(Some(parent), widget, LayoutStyle::default())
    }

    pub fn button(&mut self, parent: NodeId, label: &str) -> Result<NodeId, UiError> {
        let widget = Widget::button(
            label,
            self.theme.accent,
            self.theme.accent_text,
            Some(Border {
                color: self.theme.border,
                width: 1,
            }),
        );
        let style = LayoutStyle::row()
            .padding(Edges::symmetric(14.0, 8.0))
            .align_items(AlignItems::Center)
            .justify_content(JustifyContent::Center);
        self.insert(Some(parent), widget, style)
    }

    fn insert(
        &mut self,
        parent: Option<NodeId>,
        widget: Widget,
        style: LayoutStyle,
    ) -> Result<NodeId, UiError> {
        // Validate the parent before allocating a slot: a failed add must not
        // leave an unreachable orphan node behind or consume node capacity.
        if let Some(parent) = parent {
            self.tree.node(parent)?;
        }
        let id = self.tree.add(widget, style)?;
        if let Some(parent) = parent {
            self.tree.append_child(parent, id)?;
        } else {
            self.tree.set_root(id)?;
        }
        let measured = self.measure(id)?;
        if measured.is_some() {
            self.tree.set_measured_size(id, measured)?;
        }
        Ok(id)
    }

    fn measure(&self, id: NodeId) -> Result<Option<LogicalSize>, UiError> {
        let widget = self.tree.data(id)?;
        Ok(match widget {
            Widget::Text(text) => Some(bitmap_text_size(&text.text, text.scale)),
            Widget::Button(button) => Some(bitmap_text_size(&button.label, button.scale)),
            Widget::Container(_) => None,
        })
    }

    /// Change a Text node's content or a Button's label.
    ///
    /// Text/button measures are refreshed and paint is invalidated. If the
    /// measured size changes, the next layout pass will move siblings and
    /// produce damage for both old and new bounds.
    pub fn set_text(&mut self, id: NodeId, text: &str) -> Result<(), UiError> {
        let changed = {
            let widget = self.tree.data_mut(id)?;
            match widget {
                Widget::Text(widget) => {
                    if widget.text == text {
                        false
                    } else {
                        widget.text.clear();
                        widget.text.push_str(text);
                        true
                    }
                }
                Widget::Button(widget) => {
                    if widget.label == text {
                        false
                    } else {
                        widget.label.clear();
                        widget.label.push_str(text);
                        true
                    }
                }
                Widget::Container(_) => {
                    return Err(UiError::WrongWidget {
                        node: id,
                        expected: "text or button",
                    });
                }
            }
        };
        if changed {
            let measured = self.measure(id)?;
            self.tree.set_measured_size(id, measured)?;
            self.tree.mark_paint_dirty(id)?;
        }
        Ok(())
    }

    /// Change the fill of a Container or Button. This is paint-only: layout is
    /// untouched and only the node's current bounds become dirty.
    pub fn set_fill(&mut self, id: NodeId, fill: Color) -> Result<(), UiError> {
        let changed = {
            let widget = self.tree.data_mut(id)?;
            match widget {
                Widget::Container(widget) => {
                    if widget.fill == Some(fill) {
                        false
                    } else {
                        widget.fill = Some(fill);
                        true
                    }
                }
                Widget::Button(widget) => {
                    if widget.fill == fill {
                        false
                    } else {
                        widget.fill = fill;
                        true
                    }
                }
                Widget::Text(_) => {
                    return Err(UiError::WrongWidget {
                        node: id,
                        expected: "container or button",
                    });
                }
            }
        };
        if changed {
            self.tree.mark_paint_dirty(id)?;
        }
        Ok(())
    }

    /// Remove `node` and all of its descendants from the tree.
    ///
    /// A leaf is removed with the same call. Removal is deliberately
    /// conservative: the next [`Self::sync`] requests a full-viewport repaint
    /// because the removed subtree's old geometry is no longer available to
    /// compare. Bindings that target any removed node are released with it,
    /// and the old [`NodeId`]s become invalid (later calls report
    /// [`TreeError::UnknownNode`]).
    pub fn remove_subtree(&mut self, node: NodeId) -> Result<(), UiError> {
        let removed = self.collect_subtree(node)?;
        self.tree.remove_subtree(node)?;
        for id in &removed {
            self.bindings.remove_for_node(*id);
        }
        // Action tags and queued actions belong to nodes, not to the tree;
        // release them with the subtree so a removed node can never be
        // dispatched or matched later.
        self.action_tags.retain(|(id, _)| !removed.contains(id));
        self.action_queue
            .retain(|action| !removed.contains(&action.node()));
        Ok(())
    }

    /// Attach an opaque application action tag to a live node, replacing any
    /// previous tag. The runtime stores only the number; it never stores a
    /// closure.
    ///
    /// Removing the node (or its ancestor) also removes its tag. An unknown
    /// node returns [`TreeError::UnknownNode`] and leaves the table untouched.
    pub fn set_action(&mut self, node: NodeId, action: ActionId) -> Result<(), UiError> {
        self.tree.node(node)?;
        if let Some((_, tag)) = self.action_tags.iter_mut().find(|(id, _)| *id == node) {
            *tag = action;
        } else {
            self.action_tags.push((node, action));
        }
        Ok(())
    }

    /// The action tag currently attached to `node`, if any.
    ///
    /// Tags of removed nodes are released with the subtree, so a stale node
    /// can never return a tag.
    pub fn action_for(&self, node: NodeId) -> Option<ActionId> {
        self.action_tags
            .iter()
            .find(|(id, _)| *id == node)
            .map(|(_, tag)| *tag)
    }

    /// Remove the action tag attached to `node` and return it.
    pub fn clear_action(&mut self, node: NodeId) -> Option<ActionId> {
        let index = self.action_tags.iter().position(|(id, _)| *id == node)?;
        Some(self.action_tags.swap_remove(index).1)
    }

    /// Enqueue a semantic action for the host to drain.
    ///
    /// This is the 0004 emission entry point: 0005's input handling will call
    /// it after hit testing, and a test or host may call it directly in the
    /// meantime. The target node must be alive, otherwise the stale
    /// [`UiAction`] is rejected with [`TreeError::UnknownNode`]. The queue is
    /// bounded by [`ACTION_QUEUE_CAPACITY`]; a full queue returns
    /// [`ActionError::QueueFull`] and does not enqueue the action.
    pub fn enqueue_action(&mut self, action: UiAction) -> Result<(), UiError> {
        self.tree.node(action.node())?;
        if self.action_queue.len() >= ACTION_QUEUE_CAPACITY {
            return Err(UiError::Action(ActionError::QueueFull {
                capacity: ACTION_QUEUE_CAPACITY,
            }));
        }
        self.action_queue.push_back(action);
        Ok(())
    }

    /// Number of semantic actions waiting to be drained.
    #[inline]
    pub fn pending_action_count(&self) -> usize {
        self.action_queue.len()
    }

    /// Inspect queued actions without draining them (oldest first).
    pub fn pending_actions(&self) -> impl Iterator<Item = UiAction> + '_ {
        self.action_queue.iter().copied()
    }

    /// Drain the semantic action queue in FIFO order. Duplicates are kept;
    /// actions enqueued by a handler while draining stay queued for the next
    /// drain.
    pub fn take_actions(&mut self) -> Vec<UiAction> {
        self.action_queue.drain(..).collect()
    }

    /// Move `node` (and its subtree) under `new_parent`, detaching it from its
    /// previous parent.
    ///
    /// The node keeps its data and bindings. Moving a node under its own
    /// descendant is rejected with [`TreeError::Cycle`]; the current root
    /// cannot be moved ([`TreeError::RootCannotBeChild`]); a node already
    /// under `new_parent` is left where it is.
    ///
    /// Every layout change contributes its old and new bounds to damage, and
    /// the moved subtree is also marked paint-dirty so it is repainted through
    /// its new ancestor chain even when its geometry happens to be unchanged.
    pub fn reparent(&mut self, node: NodeId, new_parent: NodeId) -> Result<(), UiError> {
        if self.tree.root() == Some(node) {
            return Err(UiError::Tree(TreeError::RootCannotBeChild));
        }
        if self.tree.node(node)?.parent() == Some(new_parent) {
            return Ok(());
        }
        self.tree.append_child(new_parent, node)?;
        self.mark_subtree_paint_dirty(node)?;
        Ok(())
    }

    fn collect_subtree(&self, node: NodeId) -> Result<Vec<NodeId>, UiError> {
        let mut collected = Vec::new();
        let mut stack = alloc::vec![node];
        while let Some(current) = stack.pop() {
            let current_node = self.tree.node(current)?;
            collected.push(current);
            stack.extend_from_slice(current_node.children());
        }
        Ok(collected)
    }

    fn mark_subtree_paint_dirty(&mut self, node: NodeId) -> Result<(), UiError> {
        let mut stack = alloc::vec![node];
        while let Some(current) = stack.pop() {
            self.tree.mark_paint_dirty(current)?;
            let children = self.tree.node(current)?.children().to_vec();
            stack.extend(children);
        }
        Ok(())
    }

    /// Register a revisioned binding for a Text node's content or a Button's
    /// label. Registration itself does not change the widget or its damage.
    ///
    /// The binding table is bounded by [`UiLimits::max_bindings`]. A binding
    /// does not keep a copy of the application model; the caller supplies the
    /// revision and the current value to [`Self::update_text`].
    pub fn bind_text(&mut self, node: NodeId) -> Result<BindingId, UiError> {
        match self.widget(node)? {
            Widget::Text(_) | Widget::Button(_) => {}
            Widget::Container(_) => {
                return Err(UiError::WrongWidget {
                    node,
                    expected: "text or button",
                });
            }
        }
        Ok(self.bindings.bind(node, BindingProperty::Text)?)
    }

    /// Register a revisioned binding for a Container's fill or a Button's
    /// fill. Registration does not mark the widget dirty.
    pub fn bind_fill(&mut self, node: NodeId) -> Result<BindingId, UiError> {
        match self.widget(node)? {
            Widget::Container(_) | Widget::Button(_) => {}
            Widget::Text(_) => {
                return Err(UiError::WrongWidget {
                    node,
                    expected: "container or button",
                });
            }
        }
        Ok(self.bindings.bind(node, BindingProperty::Fill)?)
    }

    /// Offer a new application-state sample to a text binding.
    ///
    /// The revision is an opaque change stamp for the source value. If it is
    /// the same as the last one offered to this binding, the value is not read
    /// and nothing is invalidated. A new revision with an equal string also
    /// produces no invalidation but records the revision. A different string
    /// runs [`Self::set_text`] and therefore follows the normal paint and
    /// optional layout invalidation rules.
    pub fn update_text(
        &mut self,
        binding: BindingId,
        revision: u64,
        text: &str,
    ) -> Result<BindingUpdate, UiError> {
        let node = match self.bindings.begin_text(binding, revision)? {
            BindingStep::SameRevision => return Ok(BindingUpdate::SameRevision),
            BindingStep::CheckValue(node) => node,
        };
        if self.text_equals(node, text)? {
            return Ok(BindingUpdate::Unchanged);
        }
        self.set_text(node, text)?;
        Ok(BindingUpdate::Applied)
    }

    /// Offer a new application-state sample to a fill binding.
    ///
    /// The revision gating and outcomes mirror [`Self::update_text`]. A
    /// changed fill calls [`Self::set_fill`], which is paint-only.
    pub fn update_fill(
        &mut self,
        binding: BindingId,
        revision: u64,
        fill: Color,
    ) -> Result<BindingUpdate, UiError> {
        let node = match self.bindings.begin_fill(binding, revision)? {
            BindingStep::SameRevision => return Ok(BindingUpdate::SameRevision),
            BindingStep::CheckValue(node) => node,
        };
        if self.fill_equals(node, fill)? {
            return Ok(BindingUpdate::Unchanged);
        }
        self.set_fill(node, fill)?;
        Ok(BindingUpdate::Applied)
    }

    /// Release a binding. Its [`BindingId`] becomes invalid (a later id may
    /// reuse the slot with a different generation).
    pub fn remove_binding(&mut self, binding: BindingId) -> Result<(), UiError> {
        Ok(self.bindings.remove(binding)?)
    }

    #[inline]
    pub fn binding_count(&self) -> usize {
        self.bindings.len()
    }

    fn text_equals(&self, node: NodeId, text: &str) -> Result<bool, UiError> {
        Ok(match self.widget(node)? {
            Widget::Text(widget) => widget.text == text,
            Widget::Button(widget) => widget.label == text,
            Widget::Container(_) => {
                return Err(UiError::WrongWidget {
                    node,
                    expected: "text or button",
                });
            }
        })
    }

    fn fill_equals(&self, node: NodeId, fill: Color) -> Result<bool, UiError> {
        Ok(match self.widget(node)? {
            Widget::Container(widget) => widget.fill == Some(fill),
            Widget::Button(widget) => widget.fill == fill,
            Widget::Text(_) => {
                return Err(UiError::WrongWidget {
                    node,
                    expected: "container or button",
                });
            }
        })
    }

    /// Force the next render to repaint the whole viewport.
    pub fn invalidate_all(&mut self) {
        self.tree.request_full_repaint();
    }

    pub fn acknowledge_damage(&mut self) {
        self.damage.clear();
    }

    /// Consume layout, paint-only and structural invalidations into the
    /// pending physical damage set.
    ///
    /// A failing layout pass returns its error before any damage is added; the
    /// tree keeps the previous bounds and remains layout-dirty for retry.
    pub fn sync(&mut self) -> Result<(), UiError> {
        if self.tree.layout_dirty() {
            compute_layout(&mut self.tree, self.viewport)?;
            self.layout_runs += 1;
            for change in self.tree.take_layout_changes() {
                self.add_logical_damage(change.old.union(change.new));
            }
        }

        for id in self.tree.take_paint_dirty() {
            if let Some(bounds) = self.tree.bounds(id) {
                self.add_logical_damage(bounds);
            }
        }

        if self.tree.take_full_repaint() {
            self.damage.insert(PhysicalRect::new(
                0,
                0,
                self.physical_size.width,
                self.physical_size.height,
            ));
        }

        Ok(())
    }

    /// Convert a logical rectangle through the same viewport-clipped rule the
    /// paint traversal uses. v0 has no ancestor clipping, so damage is clipped
    /// only to the viewport even when a node overflows its parent.
    fn add_logical_damage(&mut self, rect: LogicalRect) {
        if let Some(rect) = PhysicalRect::from_logical(rect, self.scale, self.physical_size) {
            self.damage.insert(rect);
        }
    }

    /// Paint every pending damage region into `target` using the software
    /// rasterizer. Does not clear the damage: only a successful Surface commit
    /// acknowledges it.
    pub fn paint_damage(&self, target: &mut FrameBuffer) {
        for &region in self.damage.as_slice() {
            let mut list = DrawList::new();
            list.push(DrawCommand::PushClip(region));
            if let Some(root) = self.tree.root() {
                self.paint_node(root, region, &mut list);
            }
            list.push(DrawCommand::PopClip);
            rasterize(list.as_slice(), target);
        }
    }

    fn paint_node<'a>(&'a self, id: NodeId, region: PhysicalRect, list: &mut DrawList<'a>) {
        let Ok(node) = self.tree.node(id) else {
            return;
        };
        if !node.is_visible() {
            return;
        }
        // v0 has no ancestor clipping: a node is drawn at its own viewport-
        // clipped bounds whenever those intersect the damage region. Never
        // prune the children of a node that misses the region: an overflowing
        // descendant can intersect it even when its ancestor does not.
        if let Some(rect) =
            PhysicalRect::from_logical(node.bounds(), self.scale, self.physical_size)
            && rect.intersects(region)
        {
            match node.data() {
                Widget::Container(container) => {
                    if let Some(fill) = container.fill {
                        list.push(DrawCommand::FillRect { rect, color: fill });
                    }
                    if let Some(border) = container.border {
                        list.push(DrawCommand::StrokeRect {
                            rect,
                            color: border.color,
                            width: border.width,
                        });
                    }
                }
                Widget::Text(text) => {
                    list.push(DrawCommand::Text {
                        x: rect.x,
                        y: rect.y,
                        text: &text.text,
                        color: text.color,
                        scale: text.scale,
                    });
                }
                Widget::Button(button) => {
                    list.push(DrawCommand::FillRect {
                        rect,
                        color: button.fill,
                    });
                    if let Some(border) = button.border {
                        list.push(DrawCommand::StrokeRect {
                            rect,
                            color: border.color,
                            width: border.width,
                        });
                    }
                    let label_size = bitmap_text_size(&button.label, button.scale);
                    let x = rect.x + ((i32::from(rect.width) - label_size.width as i32) / 2).max(0);
                    let y =
                        rect.y + ((i32::from(rect.height) - label_size.height as i32) / 2).max(0);
                    list.push(DrawCommand::Text {
                        x,
                        y,
                        text: &button.label,
                        color: button.text_color,
                        scale: button.scale,
                    });
                }
            }
        }

        for child in node.children() {
            self.paint_node(*child, region, list);
        }
    }

    /// One complete present attempt: handle surface content loss/persistence,
    /// sync invalidations, paint damaged regions, flush and only then
    /// acknowledge the damage.
    ///
    /// This is the single-call form of [`Self::begin_paint`] followed by
    /// [`Self::present_painted`].
    ///
    /// Failure semantics: an error from `Surface::begin` returns
    /// `UiError::Surface` before any paint/flush/end and without calling
    /// `Surface::abort` (no transaction was started). An error from `flush` or
    /// `end` calls `abort`. In both cases the damage stays pending for retry.
    pub fn render<S: Surface + ?Sized>(
        &mut self,
        target: &mut FrameBuffer,
        surface: &mut S,
    ) -> Result<RenderStats, UiError> {
        let painted = self.begin_paint(target, surface)?;
        self.present_painted(target, surface, painted)
    }

    /// First half of a present attempt: handle surface content loss and
    /// persistence, sync invalidations into damage, begin the Surface
    /// transaction and paint every pending damage region into `target`.
    ///
    /// A non-empty plan starts a Surface transaction (`Surface::begin`
    /// succeeded) that **must** be completed by passing the returned
    /// [`PaintedFrame`] to [`Self::present_painted`]. The Bevy adapter calls
    /// this from its Paint stage and `present_painted` from its Present stage;
    /// [`Self::render`] runs both in one call.
    ///
    /// Failure semantics are the same as [`Self::render`]: a layout failure or
    /// a failed `begin` returns before any paint and leaves the damage pending.
    /// A failed `begin` does not call `abort` because no transaction started.
    ///
    /// `PaintedFrame::layout_ran()` reports whether *this call* ran a layout
    /// pass. If the caller already called [`Self::sync`] (the Bevy adapter's
    /// Layout stage does), layout is no longer dirty here, so the flag is
    /// false and the caller combines it with its own result.
    pub fn begin_paint<S: Surface + ?Sized>(
        &mut self,
        target: &mut FrameBuffer,
        surface: &mut S,
    ) -> Result<PaintedFrame, UiError> {
        if surface.needs_redraw() {
            self.tree.request_full_repaint();
        }
        let mut layout_ran = self.tree.layout_dirty();
        self.sync()?;

        if !self.damage.is_empty() && surface.persistence() == Persistence::Transient {
            self.tree.request_full_repaint();
            layout_ran |= self.tree.layout_dirty();
            self.sync()?;
        }

        let damage: Vec<PhysicalRect> = self.damage.as_slice().to_vec();
        if damage.is_empty() {
            return Ok(PaintedFrame {
                damage,
                layout_ran,
                started: false,
            });
        }

        // A failed begin did not start a transaction, so there is nothing to
        // abort; the damage stays pending for the next attempt. Painting
        // happens only after a successful begin.
        surface.begin()?;
        self.paint_damage(target);
        Ok(PaintedFrame {
            damage,
            layout_ran,
            started: true,
        })
    }

    /// Second half of a present attempt: flush the regions painted by
    /// [`Self::begin_paint`], end the Surface transaction and acknowledge the
    /// damage only when `end` succeeds.
    ///
    /// `flush` and `end` failures call `Surface::abort` and leave the damage
    /// pending for retry. A frame whose damage list is empty performs no
    /// Surface calls at all.
    pub fn present_painted<S: Surface + ?Sized>(
        &mut self,
        target: &FrameBuffer,
        surface: &mut S,
        painted: PaintedFrame,
    ) -> Result<RenderStats, UiError> {
        let mut stats = RenderStats {
            layout_ran: painted.layout_ran,
            damage: painted.damage.clone(),
            ..RenderStats::default()
        };
        if painted.damage.is_empty() {
            return Ok(stats);
        }
        debug_assert!(
            painted.started,
            "a non-empty PaintedFrame must have started its Surface transaction"
        );

        for region in painted.damage {
            let Some(window) = target.window(region) else {
                surface.abort();
                return Err(UiError::Surface(SurfaceError::Failed(
                    "damage region is outside the target",
                )));
            };
            let bytes = usize::from(window.width())
                * usize::from(window.height())
                * window.format().bytes_per_pixel();
            if let Err(error) = surface.flush(region, window) {
                surface.abort();
                return Err(UiError::Surface(error));
            }
            stats.flushed_regions += 1;
            stats.flushed_bytes += bytes;
        }

        if let Err(error) = surface.end() {
            surface.abort();
            return Err(UiError::Surface(error));
        }
        self.damage.clear();
        Ok(stats)
    }
}
