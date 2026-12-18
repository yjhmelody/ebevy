//! The v0 retained widget runtime: build tree, sync invalidations, paint
//! damaged regions and present through a Surface.

use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::fmt;

use embedded_ui_core::layout::{LayoutError, compute_layout};
use embedded_ui_core::{
    AlignItems, DirtyRegions, Edges, JustifyContent, LayoutStyle, LogicalPoint, LogicalRect,
    LogicalSize, NodeId, PhysicalRect, PhysicalSize, TreeError, UiTree,
};
use embedded_ui_render::{
    Color, DrawCommand, DrawList, FrameBuffer, Persistence, Surface, SurfaceError, SurfaceInfo,
    bitmap_text_size, rasterize,
};

use crate::action::{ActionError, ActionId, UiAction};
use crate::binding::{
    BindingError, BindingId, BindingProperty, BindingStep, BindingTable, BindingUpdate,
};
use crate::focus::{self, FocusError};
use crate::input::{
    InputError, InputReport, Key, KeyModifiers, NavigationDirection, PointerButton, PointerId,
    UiEvent,
};
use crate::theme::Theme;
use crate::widget::{Border, SliderError, SliderSpec, Widget};

/// Logical width of the slider knob. The same constant is used to map pointer
/// x positions to values and to paint the knob, so hit geometry and painting
/// cannot drift apart.
const SLIDER_KNOB_WIDTH: f32 = 10.0;
/// Logical height of the slider knob.
const SLIDER_KNOB_HEIGHT: f32 = 16.0;
/// Logical height of the slider track.
const SLIDER_TRACK_HEIGHT: f32 = 6.0;
/// Logical thickness of the focus ring (scaled at paint time).
const FOCUS_RING_WIDTH: f32 = 2.0;

/// One active pointer capture: the pointer that went down and the node that
/// received the press. Only one capture exists at a time in v0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Capture {
    pointer: PointerId,
    node: NodeId,
}

/// Explicit capacity limits for one [`Ui`] runtime.
///
/// These are the only runtime-adjustable budgets as of 0005. Everything else
/// is either a fixed compile-time capacity (the damage set is
/// `DirtyRegions<8>`, one pointer capture, one focused node) or not
/// implemented yet:
///
/// - the tree-depth limit and the draw-command budget (`max_depth`,
///   `max_draw_commands`) belong to 0006 hardening.
///
/// The Bevy adapter consumes these fields as they are and does not add limits
/// of its own. Future budgets (see the plan index) add fields to this struct,
/// which breaks exhaustive struct literals: start from [`UiLimits::default`]
/// and override individual fields
/// (`UiLimits { max_nodes: 16, ..UiLimits::default() }`) to stay
/// source-compatible across such additions.
///
/// `max_events` bounds **both** the input event queue and the semantic action
/// queue. An event that does not fit returns
/// `UiError::Input(InputError::QueueFull { capacity })`; an action that does
/// not fit returns `UiError::Action(ActionError::QueueFull { capacity })`.
/// Consecutive pointer moves for the same pointer are coalesced before the
/// limit is checked, so a fast drag does not consume one slot per sample.
///
/// Defaults are 256 live nodes, 64 live bindings and 32 events/actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiLimits {
    /// Maximum number of live nodes in the retained tree. Adding one more
    /// returns `UiError::Tree(TreeError::Capacity(limit))` and leaves the
    /// existing tree untouched.
    pub max_nodes: usize,
    /// Maximum number of live revisioned bindings. Registering one more
    /// returns `UiError::Binding(BindingError::Capacity(limit))`.
    pub max_bindings: usize,
    /// Maximum number of queued input events and, separately, queued semantic
    /// actions.
    pub max_events: usize,
}

impl Default for UiLimits {
    fn default() -> Self {
        Self {
            max_nodes: 256,
            max_bindings: 64,
            max_events: 32,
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
    Input(InputError),
    Focus(FocusError),
    Slider(SliderError),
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
            Self::Input(error) => write!(f, "{error}"),
            Self::Focus(error) => write!(f, "{error}"),
            Self::Slider(error) => write!(f, "{error}"),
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

impl From<InputError> for UiError {
    fn from(value: InputError) -> Self {
        Self::Input(value)
    }
}

impl From<FocusError> for UiError {
    fn from(value: FocusError) -> Self {
        Self::Focus(value)
    }
}

impl From<SliderError> for UiError {
    fn from(value: SliderError) -> Self {
        Self::Slider(value)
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
    max_events: usize,
    damage: DirtyRegions<8>,
    layout_runs: u64,
    bindings: BindingTable,
    action_queue: VecDeque<UiAction>,
    action_tags: Vec<(NodeId, ActionId)>,
    events: VecDeque<UiEvent>,
    focus: Option<NodeId>,
    hover: Option<NodeId>,
    capture: Option<Capture>,
    /// Pointer-pressed visual target (a button under the pressed pointer, or
    /// the slider being dragged).
    pressed: Option<NodeId>,
    /// Button pressed through Enter/Space while the key is held.
    key_pressed: Option<NodeId>,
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
            max_events: limits.max_events,
            damage: DirtyRegions::new(),
            layout_runs: 0,
            bindings: BindingTable::new(limits.max_bindings),
            action_queue: VecDeque::new(),
            action_tags: Vec::new(),
            events: VecDeque::new(),
            focus: None,
            hover: None,
            capture: None,
            pressed: None,
            key_pressed: None,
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

    /// Add a horizontal slider under `parent` with the default v0 style: 100%
    /// width, 20 logical pixels high, vertically centred.
    ///
    /// The specification is validated first; an invalid range/step or a
    /// non-finite value returns [`UiError::Slider`] without adding a node.
    /// The value is clamped to `min..=max` and snapped to the nearest step.
    pub fn slider(&mut self, parent: NodeId, spec: SliderSpec) -> Result<NodeId, UiError> {
        let style = LayoutStyle::row()
            .width_percent(100.0)
            .height_px(20.0)
            .align_items(AlignItems::Center);
        self.slider_styled(parent, style, spec)
    }

    /// Add a slider with an explicit layout style (the style controls the
    /// slider's bounds; pointer mapping uses those bounds).
    pub fn slider_styled(
        &mut self,
        parent: NodeId,
        style: LayoutStyle,
        spec: SliderSpec,
    ) -> Result<NodeId, UiError> {
        let value = spec.normalized().map_err(UiError::Slider)?;
        self.insert(Some(parent), Widget::slider(spec, value), style)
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
            Widget::Container(_) | Widget::Slider(_) => None,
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
                Widget::Container(_) | Widget::Slider(_) => {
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
                Widget::Text(_) | Widget::Slider(_) => {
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

    /// Show or hide a node. Hiding a subtree makes it non-interactive: if the
    /// focused node, hover target, pointer capture or pressed target lies in
    /// the hidden subtree it is cleared first (no click is emitted), and the
    /// next layout pass damages the old bounds.
    pub fn set_visible(&mut self, id: NodeId, visible: bool) -> Result<(), UiError> {
        let was_visible = self.tree.node(id)?.is_visible();
        if was_visible == visible {
            return Ok(());
        }
        self.tree.set_visible(id, visible)?;
        if !visible {
            self.reconcile_interaction_state();
        }
        Ok(())
    }

    /// Enable or disable a button/slider.
    ///
    /// Disabling a control clears any hover, pointer capture, press and focus
    /// state that targets it (no click/value action is emitted), marks it
    /// paint-dirty and hides it from tab order and hit testing. Enabling does
    /// not move focus or hover to it. Non-controls return
    /// [`UiError::WrongWidget`].
    pub fn set_disabled(&mut self, id: NodeId, disabled: bool) -> Result<(), UiError> {
        let changed = match self.tree.data_mut(id)? {
            Widget::Button(button) => {
                let changed = button.disabled != disabled;
                button.disabled = disabled;
                changed
            }
            Widget::Slider(slider) => {
                let changed = slider.disabled != disabled;
                slider.disabled = disabled;
                changed
            }
            Widget::Container(_) | Widget::Text(_) => {
                return Err(UiError::WrongWidget {
                    node: id,
                    expected: "button or slider",
                });
            }
        };
        if changed {
            self.tree.mark_paint_dirty(id)?;
            self.reconcile_interaction_state();
        }
        Ok(())
    }

    /// Whether a button/slider is disabled. Non-controls are never disabled.
    pub fn is_disabled(&self, id: NodeId) -> Result<bool, UiError> {
        Ok(self.widget(id)?.is_disabled())
    }

    /// Current value of a slider, already clamped to its bounds.
    pub fn slider_value(&self, id: NodeId) -> Result<f32, UiError> {
        match self.widget(id)? {
            Widget::Slider(slider) => Ok(slider.value),
            _ => Err(UiError::WrongWidget {
                node: id,
                expected: "slider",
            }),
        }
    }

    /// Set a slider's value programmatically.
    ///
    /// The value is clamped to the slider's bounds and snapped to its step; a
    /// non-finite value returns [`UiError::Slider`]. Returns `true` when the
    /// stored value actually changed. A change marks the slider's bounds
    /// paint-dirty only (no layout) and does **not** emit `ValueChanged`: that
    /// action belongs to pointer/keyboard interaction, so a host applying state
    /// cannot echo itself into an action loop.
    pub fn set_slider_value(&mut self, id: NodeId, value: f32) -> Result<bool, UiError> {
        if !value.is_finite() {
            return Err(UiError::Slider(SliderError::NonFiniteValue));
        }
        let (current, spec) = match self.tree.data(id)? {
            Widget::Slider(slider) => (slider.value, slider.spec()),
            _ => {
                return Err(UiError::WrongWidget {
                    node: id,
                    expected: "slider",
                });
            }
        };
        let next = spec.snap(value);
        if next == current {
            return Ok(false);
        }
        if let Widget::Slider(slider) = self.tree.data_mut(id)? {
            slider.value = next;
        }
        self.tree.mark_paint_dirty(id)?;
        Ok(true)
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
        // Focus, hover, capture and pressed state must never dangle after a
        // removal. The removed node's action tags/actions are already gone;
        // if it held a capture the subsequent up is a no-op (no click).
        self.reconcile_interaction_state();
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
    /// bounded by [`UiLimits::max_events`]; a full queue returns
    /// [`ActionError::QueueFull`] and does not enqueue the action.
    pub fn enqueue_action(&mut self, action: UiAction) -> Result<(), UiError> {
        self.tree.node(action.node())?;
        if self.action_queue.len() >= self.max_events {
            return Err(UiError::Action(ActionError::QueueFull {
                capacity: self.max_events,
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

    // ---------------------------------------------------------------------
    // Input events, hit testing, pointer capture and focus
    // ---------------------------------------------------------------------

    /// Configured maximum for both the input event queue and the action queue.
    #[inline]
    pub fn max_events(&self) -> usize {
        self.max_events
    }

    /// Number of queued input events waiting for [`Self::process_events`].
    #[inline]
    pub fn pending_event_count(&self) -> usize {
        self.events.len()
    }

    /// Inspect queued input events without consuming them (oldest first).
    pub fn pending_events(&self) -> impl Iterator<Item = UiEvent> + '_ {
        self.events.iter().copied()
    }

    /// Drop all queued input events without dispatching them.
    pub fn clear_events(&mut self) {
        self.events.clear();
    }

    /// Enqueue one normalized input event.
    ///
    /// Consecutive [`UiEvent::PointerMove`] events for the same pointer are
    /// coalesced into the newest sample, so a fast drag uses one slot. That
    /// replacement never crosses a down/up/cancel/leave or key event, so the
    /// press/release order is always preserved. A queue at
    /// [`UiLimits::max_events`] returns
    /// `UiError::Input(InputError::QueueFull { capacity })` and leaves the
    /// queue unchanged; it never silently drops an event.
    pub fn enqueue_event(&mut self, event: UiEvent) -> Result<(), UiError> {
        if let UiEvent::PointerMove { pointer, .. } = event
            && let Some(back) = self.events.back_mut()
            && let UiEvent::PointerMove { pointer: last, .. } = *back
            && last == pointer
        {
            *back = event;
            return Ok(());
        }
        if self.events.len() >= self.max_events {
            return Err(UiError::Input(InputError::QueueFull {
                capacity: self.max_events,
            }));
        }
        self.events.push_back(event);
        Ok(())
    }

    /// Enqueue and immediately process one event. Convenience for external
    /// hosts that have no frame loop of their own; a Bevy app enqueues in the
    /// Input stage and calls [`Self::process_events`] there.
    pub fn dispatch_event(&mut self, event: UiEvent) -> Result<InputReport, UiError> {
        self.enqueue_event(event)?;
        self.process_events()
    }

    /// Process the queued input events in FIFO order and return a summary.
    ///
    /// Ordering and failure rules:
    ///
    /// - If the queue is empty nothing runs: no layout, no state change.
    /// - **Before any dispatch** the runtime calls [`Self::ensure_layout`].
    ///   Hit testing, pointer capture and focus geometry therefore never use
    ///   stale bounds. If layout fails (for example the tree has no root), the
    ///   error is returned, **no event is consumed and no spatial input is
    ///   dispatched**; the queue stays intact for a retry.
    /// - Events are handled one at a time. State transitions (capture, press,
    ///   focus, hover, slider value) happen before any semantic action is
    ///   enqueued, so a full action queue returns `UiError::Action` after the
    ///   triggering event was consumed and leaves the input state consistent.
    ///   Remaining events stay queued for the next call.
    /// - Processing never re-enters itself and never enqueues new events.
    ///   Paint-only invalidation caused by input (hover/pressed/focus/value)
    ///   enters the same frame's [`Self::sync`], and an idle next frame does
    ///   no work.
    pub fn process_events(&mut self) -> Result<InputReport, UiError> {
        let mut report = InputReport {
            focus: self.focus,
            hover: self.hover,
            capture: self.capture.map(|capture| capture.node),
            ..InputReport::default()
        };
        if self.events.is_empty() {
            return Ok(report);
        }
        let runs_before = self.layout_runs;
        self.ensure_layout()?;
        report.layout_ran = self.layout_runs > runs_before;
        while let Some(event) = self.events.pop_front() {
            let emitted = self.handle_event(event)?;
            report.events += 1;
            report.actions_emitted += emitted;
        }
        report.focus = self.focus;
        report.hover = self.hover;
        report.capture = self.capture.map(|capture| capture.node);
        Ok(report)
    }

    /// Guarantee fresh layout before spatial queries.
    ///
    /// This is [`Self::sync`]: it runs the layout pass when the tree is
    /// layout-dirty and turns pending invalidations into damage. It is a
    /// no-op when layout is already clean. On failure the previous bounds and
    /// dirty state are preserved (0003 semantics).
    pub fn ensure_layout(&mut self) -> Result<(), UiError> {
        self.sync()
    }

    /// Topmost visible interactive node (button or slider) at `point`, after
    /// ensuring layout.
    ///
    /// Rules, chosen to match v0 paint semantics exactly:
    ///
    /// - the point must be inside the logical viewport (half-open on the far
    ///   edges); points outside it miss;
    /// - a hidden node hides its whole subtree;
    /// - only interactive controls (button, slider) are hit candidates, even
    ///   when disabled, so a topmost disabled control absorbs the press and
    ///   blocks controls painted below it; non-interactive containers/text do
    ///   not block a control painted below them;
    /// - topmost is reverse paint order: later-painted children beat earlier
    ///   siblings and their parent; a non-interactive descendant routes to the
    ///   nearest interactive ancestor;
    /// - **v0 has no ancestor clipping**: a control overflowing its parent is
    ///   still painted at its own viewport-clipped bounds and is hit there too.
    ///
    /// Disabled hits are returned so callers can tell what absorbed the press;
    /// check [`Self::is_disabled`] before acting.
    pub fn hit_test(&mut self, point: LogicalPoint) -> Result<Option<NodeId>, UiError> {
        self.ensure_layout()?;
        Ok(self.hit_test_ready(point))
    }

    /// The node currently holding the pointer capture, if any.
    #[inline]
    pub fn captured(&self) -> Option<NodeId> {
        self.capture.map(|capture| capture.node)
    }

    /// The captured node together with the pointer id that captured it.
    #[inline]
    pub fn captured_by(&self) -> Option<(PointerId, NodeId)> {
        self.capture.map(|capture| (capture.pointer, capture.node))
    }

    /// The enabled interactive node under the pointer (hover state).
    #[inline]
    pub fn hovered(&self) -> Option<NodeId> {
        self.hover
    }

    /// The focused node, if any. Focus is always a visible, enabled button or
    /// slider; removals, hiding and disabling clear it.
    #[inline]
    pub fn focused(&self) -> Option<NodeId> {
        self.focus
    }

    /// Whether `node` is drawn pressed (pointer press or Enter/Space held).
    #[inline]
    pub fn is_pressed(&self, node: NodeId) -> bool {
        self.pressed == Some(node) || self.key_pressed == Some(node)
    }

    /// Current tab order: paint-order pre-order of visible, enabled controls.
    /// Uses the tree only, so it never triggers layout.
    pub fn focus_order(&self) -> Vec<NodeId> {
        focus::focus_order(self)
    }

    /// Move focus to `node`.
    ///
    /// A stale id returns `TreeError::UnknownNode`; an alive node that is not
    /// an effectively visible, enabled button/slider returns
    /// `UiError::Focus(FocusError::NotFocusable)`. Focus change is paint-only
    /// and damages the old and new focused nodes on the next settle.
    pub fn focus_node(&mut self, node: NodeId) -> Result<(), UiError> {
        self.tree.node(node)?;
        if !focus::is_focusable(self, node) {
            return Err(UiError::Focus(FocusError::NotFocusable(node)));
        }
        self.update_focus(Some(node));
        Ok(())
    }

    /// Clear focus to the neutral state. Paint-only.
    pub fn clear_focus(&mut self) {
        self.update_focus(None);
    }

    /// Focus the next focusable node in tab order (wrapping).
    ///
    /// With no current focus this is the first focusable node. With no
    /// focusable nodes focus is cleared and `None` is returned. Does not run
    /// layout and does not change hover/capture.
    pub fn focus_next(&mut self) -> Option<NodeId> {
        let order = focus::focus_order(self);
        let target = focus::next_focusable(&order, self.focus, true);
        self.update_focus(target);
        target
    }

    /// Focus the previous focusable node in tab order (wrapping).
    ///
    /// With no current focus this is the last focusable node (Shift+Tab from
    /// the neutral state).
    pub fn focus_previous(&mut self) -> Option<NodeId> {
        let order = focus::focus_order(self);
        let target = focus::next_focusable(&order, self.focus, false);
        self.update_focus(target);
        target
    }

    /// Basic directional focus navigation over cached bounds.
    ///
    /// Directional candidates come from the same cached geometry as hit
    /// testing (layout is ensured first, but only if it is dirty). With no
    /// current focus the first focusable node is focused. When no candidate
    /// lies in the requested direction, focus stays where it is. Returns the
    /// focused node after the attempt, or `None` when there is nothing to
    /// focus. Arrow navigation does not wrap; Tab/Shift+Tab do.
    pub fn focus_direction(
        &mut self,
        direction: NavigationDirection,
    ) -> Result<Option<NodeId>, UiError> {
        self.ensure_layout()?;
        let order = focus::focus_order(self);
        if order.is_empty() {
            self.update_focus(None);
            return Ok(None);
        }
        let current = self.focus.filter(|node| order.contains(node));
        let target = match current {
            Some(current) => {
                focus::directional_target(self, &order, current, direction).unwrap_or(current)
            }
            None => order[0],
        };
        self.update_focus(Some(target));
        Ok(Some(target))
    }

    fn hit_test_ready(&self, point: LogicalPoint) -> Option<NodeId> {
        if !point.is_finite() || !self.point_in_viewport(point) {
            return None;
        }
        let root = self.tree.root()?;
        self.hit_node(root, point)
    }

    fn point_in_viewport(&self, point: LogicalPoint) -> bool {
        LogicalRect::new(0.0, 0.0, self.viewport.width, self.viewport.height).contains(point)
    }

    /// Reverse paint order: last-painted child first, then the node itself.
    /// Non-interactive nodes only forward to their children.
    fn hit_node(&self, id: NodeId, point: LogicalPoint) -> Option<NodeId> {
        let node = self.tree.node(id).ok()?;
        if !node.is_visible() {
            return None;
        }
        for &child in node.children().iter().rev() {
            if let Some(hit) = self.hit_node(child, point) {
                return Some(hit);
            }
        }
        if node.data().is_interactive() && node.bounds().contains(point) {
            return Some(id);
        }
        None
    }

    fn pointer_hit(&self, position: LogicalPoint) -> Option<NodeId> {
        self.hit_test_ready(position)
    }

    /// Whether `point` is over `node`'s own logical bounds inside the viewport.
    /// Used for button release-to-click and pressed-visual checks while
    /// captured; capture moves themselves are always routed to the captured
    /// node regardless of where the point is.
    fn point_inside_node(&self, node: NodeId, point: LogicalPoint) -> bool {
        if !point.is_finite() || !self.point_in_viewport(point) {
            return false;
        }
        if !focus::is_effectively_visible(self, node) {
            return false;
        }
        self.tree
            .node(node)
            .is_ok_and(|node| node.bounds().contains(point))
    }

    fn node_is_slider(&self, node: NodeId) -> bool {
        matches!(self.widget(node), Ok(Widget::Slider(_)))
    }

    fn node_is_button(&self, node: NodeId) -> bool {
        matches!(self.widget(node), Ok(Widget::Button(_)))
    }

    fn mark_paint(&mut self, node: NodeId) {
        if self.tree.is_alive(node) {
            let _ = self.tree.mark_paint_dirty(node);
        }
    }

    fn update_focus(&mut self, target: Option<NodeId>) {
        if self.focus == target {
            return;
        }
        let old = core::mem::replace(&mut self.focus, target);
        if let Some(old) = old {
            self.mark_paint(old);
        }
        if let Some(new) = target {
            self.mark_paint(new);
        }
        // A keyboard press belongs to the previously focused button.
        self.update_key_pressed(None);
    }

    fn update_hover(&mut self, target: Option<NodeId>) {
        if self.hover == target {
            return;
        }
        let old = core::mem::replace(&mut self.hover, target);
        if let Some(old) = old {
            self.mark_paint(old);
        }
        if let Some(new) = target {
            self.mark_paint(new);
        }
    }

    fn update_pressed(&mut self, target: Option<NodeId>) {
        if self.pressed == target {
            return;
        }
        let old = core::mem::replace(&mut self.pressed, target);
        if let Some(old) = old {
            self.mark_paint(old);
        }
        if let Some(new) = target {
            self.mark_paint(new);
        }
    }

    fn update_key_pressed(&mut self, target: Option<NodeId>) {
        if self.key_pressed == target {
            return;
        }
        let old = core::mem::replace(&mut self.key_pressed, target);
        if let Some(old) = old {
            self.mark_paint(old);
        }
        if let Some(new) = target {
            self.mark_paint(new);
        }
    }

    /// Drop interaction state that no longer targets a valid control.
    ///
    /// Called after structural/visibility/disabled changes. Removed nodes
    /// cannot be painted; a live node that lost eligibility (hidden,
    /// disabled) gets a paint-only invalidation so its old ring/press visual
    /// is erased. A capture that becomes invalid is cancelled without a click.
    fn reconcile_interaction_state(&mut self) {
        if let Some(node) = self.focus
            && !focus::is_focusable(self, node)
        {
            self.update_focus(None);
        }
        if let Some(node) = self.hover
            && !focus::is_enabled_interactive(self, node)
        {
            self.update_hover(None);
        }
        if let Some(capture) = self.capture
            && !focus::is_enabled_interactive(self, capture.node)
        {
            self.capture = None;
            self.update_pressed(None);
            self.update_hover(None);
        }
        if let Some(node) = self.pressed
            && !focus::is_enabled_interactive(self, node)
        {
            self.update_pressed(None);
        }
        if let Some(node) = self.key_pressed
            && !focus::is_focusable(self, node)
        {
            self.update_key_pressed(None);
        }
    }

    fn handle_event(&mut self, event: UiEvent) -> Result<usize, UiError> {
        match event {
            UiEvent::PointerMove { pointer, position } => self.pointer_move(pointer, position),
            UiEvent::PointerDown {
                pointer,
                button,
                position,
            } => self.pointer_down(pointer, button, position),
            UiEvent::PointerUp {
                pointer,
                button,
                position,
            } => self.pointer_up(pointer, button, position),
            UiEvent::PointerCancel { pointer } => {
                self.pointer_cancel(pointer);
                Ok(0)
            }
            UiEvent::PointerLeave { pointer } => {
                self.pointer_leave(pointer);
                Ok(0)
            }
            UiEvent::KeyDown {
                key,
                modifiers,
                repeat,
            } => self.key_down(key, modifiers, repeat),
            UiEvent::KeyUp { key, .. } => {
                self.key_up(key);
                Ok(0)
            }
        }
    }

    fn pointer_move(
        &mut self,
        pointer: PointerId,
        position: LogicalPoint,
    ) -> Result<usize, UiError> {
        let Some(capture) = self.capture else {
            let target = self
                .pointer_hit(position)
                .filter(|node| focus::is_enabled_interactive(self, *node));
            self.update_hover(target);
            return Ok(0);
        };
        if capture.pointer != pointer || !self.tree.is_alive(capture.node) {
            return Ok(0);
        }
        if self.node_is_slider(capture.node) {
            // Dragging is captured: a pointer outside the slider (or outside
            // the viewport) keeps steering and clamps to the value range.
            return Ok(usize::from(self.drag_slider(capture.node, position.x)?));
        }
        if self.node_is_button(capture.node) {
            // A button only looks pressed while the captured pointer is over
            // it; releasing outside cancels the click.
            let inside = self.point_inside_node(capture.node, position);
            self.update_pressed(inside.then_some(capture.node));
            self.update_hover(inside.then_some(capture.node));
        }
        Ok(0)
    }

    fn pointer_down(
        &mut self,
        pointer: PointerId,
        button: PointerButton,
        position: LogicalPoint,
    ) -> Result<usize, UiError> {
        if button != PointerButton::Primary || self.capture.is_some() {
            // Only the primary button drives v0 interaction and only one
            // pointer can be captured at a time.
            return Ok(0);
        }
        let Some(hit) = self.pointer_hit(position) else {
            // Pressing empty space clears focus and hover (no capture).
            self.update_hover(None);
            self.update_focus(None);
            return Ok(0);
        };
        if !focus::is_enabled_interactive(self, hit) {
            // Topmost disabled control: absorbed, no state change, no
            // fall-through to controls beneath.
            return Ok(0);
        }
        self.update_hover(Some(hit));
        self.update_focus(Some(hit));
        self.update_key_pressed(None);
        self.capture = Some(Capture { pointer, node: hit });
        self.update_pressed(Some(hit));
        if self.node_is_slider(hit) {
            return Ok(usize::from(self.drag_slider(hit, position.x)?));
        }
        Ok(0)
    }

    fn pointer_up(
        &mut self,
        pointer: PointerId,
        button: PointerButton,
        position: LogicalPoint,
    ) -> Result<usize, UiError> {
        if button != PointerButton::Primary {
            return Ok(0);
        }
        let Some(capture) = self.capture else {
            // A release without a matching press never activates anything.
            return Ok(0);
        };
        if capture.pointer != pointer {
            return Ok(0);
        }
        self.capture = None;
        self.update_pressed(None);
        let mut emitted = 0;
        if self.node_is_button(capture.node)
            && focus::is_enabled_interactive(self, capture.node)
            && self.point_inside_node(capture.node, position)
        {
            // Capture/press state is released before emission: if the action
            // queue is full the release is still consumed and not replayed.
            self.enqueue_action(UiAction::Click(capture.node))?;
            emitted += 1;
        }
        let hover = self
            .pointer_hit(position)
            .filter(|node| focus::is_enabled_interactive(self, *node));
        self.update_hover(hover);
        Ok(emitted)
    }

    fn pointer_cancel(&mut self, pointer: PointerId) {
        if let Some(capture) = self.capture {
            if capture.pointer != pointer {
                return;
            }
            self.capture = None;
            self.update_pressed(None);
        }
        // A cancel always clears the hover of that pointer's pointer state,
        // even when no capture was active (0005 docs promise this).
        self.update_hover(None);
    }

    fn pointer_leave(&mut self, pointer: PointerId) {
        if let Some(capture) = self.capture {
            if capture.pointer != pointer {
                return;
            }
            // Leaving the surface cancels the sequence: no click. A slider
            // keeps the value its last move produced.
            self.capture = None;
            self.update_pressed(None);
        }
        self.update_hover(None);
    }

    /// Map a logical pointer x to a slider value update and emit
    /// `ValueChanged` only when the snapped value actually changed.
    fn drag_slider(&mut self, node: NodeId, x: f32) -> Result<bool, UiError> {
        let (current, spec, bounds) = match self.tree.data(node)? {
            Widget::Slider(slider) => (slider.value, slider.spec(), self.tree.node(node)?.bounds()),
            _ => return Ok(false),
        };
        let Some(fraction) = slider_fraction(bounds, x) else {
            return Ok(false);
        };
        let raw = spec.min + fraction * (spec.max - spec.min);
        let next = spec.snap(raw);
        if next == current {
            return Ok(false);
        }
        self.ensure_action_capacity()?;
        if let Widget::Slider(slider) = self.tree.data_mut(node)? {
            slider.value = next;
        }
        self.tree.mark_paint_dirty(node)?;
        self.enqueue_action(UiAction::ValueChanged(node, next))?;
        Ok(true)
    }

    fn step_slider(
        &mut self,
        node: NodeId,
        direction: NavigationDirection,
    ) -> Result<bool, UiError> {
        let (current, spec) = match self.tree.data(node)? {
            Widget::Slider(slider) => (slider.value, slider.spec()),
            _ => return Ok(false),
        };
        let delta = match direction {
            NavigationDirection::Left | NavigationDirection::Up => -1.0,
            NavigationDirection::Right | NavigationDirection::Down => 1.0,
        };
        let next = spec.stepped(current, delta);
        if next == current {
            return Ok(false);
        }
        self.ensure_action_capacity()?;
        if let Widget::Slider(slider) = self.tree.data_mut(node)? {
            slider.value = next;
        }
        self.tree.mark_paint_dirty(node)?;
        self.enqueue_action(UiAction::ValueChanged(node, next))?;
        Ok(true)
    }

    fn ensure_action_capacity(&self) -> Result<(), UiError> {
        if self.action_queue.len() >= self.max_events {
            Err(UiError::Action(ActionError::QueueFull {
                capacity: self.max_events,
            }))
        } else {
            Ok(())
        }
    }

    fn key_down(
        &mut self,
        key: Key,
        modifiers: KeyModifiers,
        repeat: bool,
    ) -> Result<usize, UiError> {
        match key {
            Key::Tab => {
                // Auto-repeat must not cycle focus continuously.
                if !repeat {
                    if modifiers.shift {
                        self.focus_previous();
                    } else {
                        self.focus_next();
                    }
                }
                Ok(0)
            }
            Key::Escape => {
                if !repeat {
                    self.clear_focus();
                }
                Ok(0)
            }
            Key::Enter | Key::Space => {
                if repeat {
                    return Ok(0);
                }
                let Some(node) = self.focus else {
                    return Ok(0);
                };
                if !self.node_is_button(node) || !focus::is_focusable(self, node) {
                    return Ok(0);
                }
                self.update_key_pressed(Some(node));
                self.enqueue_action(UiAction::Click(node))?;
                Ok(1)
            }
            Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown => {
                let direction = match key {
                    Key::ArrowLeft => NavigationDirection::Left,
                    Key::ArrowRight => NavigationDirection::Right,
                    Key::ArrowUp => NavigationDirection::Up,
                    Key::ArrowDown => NavigationDirection::Down,
                    _ => NavigationDirection::Left,
                };
                let horizontal = matches!(
                    direction,
                    NavigationDirection::Left | NavigationDirection::Right
                );
                if horizontal
                    && let Some(node) = self.focus.filter(|node| {
                        self.node_is_slider(*node) && focus::is_focusable(self, *node)
                    })
                {
                    // A focused horizontal slider consumes Left/Right to step
                    // its value (auto-repeat steps repeatedly). Up/Down still
                    // navigate focus.
                    let stepped = self.step_slider(node, direction)?;
                    return Ok(usize::from(stepped));
                }
                if !repeat {
                    self.focus_direction(direction)?;
                }
                Ok(0)
            }
        }
    }

    fn key_up(&mut self, key: Key) {
        if matches!(key, Key::Enter | Key::Space) {
            self.update_key_pressed(None);
        }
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
            Widget::Container(_) | Widget::Slider(_) => {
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
            Widget::Text(_) | Widget::Slider(_) => {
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
            Widget::Container(_) | Widget::Slider(_) => {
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
            Widget::Text(_) | Widget::Slider(_) => {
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
                    // Visual states are derived from runtime interaction
                    // state; changing hover/press/focus only marks the node
                    // paint-dirty, so layout never runs for them.
                    let focused = self.focus == Some(id);
                    let hovered = self.hover == Some(id) && !button.disabled;
                    let pressed = self.is_pressed(id) && !button.disabled;
                    let fill = if button.disabled {
                        mix_color(button.fill, self.theme.background, 0.62)
                    } else if pressed {
                        mix_color(button.fill, Color::BLACK, 0.22)
                    } else if hovered {
                        mix_color(button.fill, Color::WHITE, 0.14)
                    } else {
                        button.fill
                    };
                    let text_color = if button.disabled {
                        self.theme.disabled_text
                    } else {
                        button.text_color
                    };
                    list.push(DrawCommand::FillRect { rect, color: fill });
                    if let Some(border) = button.border {
                        list.push(DrawCommand::StrokeRect {
                            rect,
                            color: if button.disabled {
                                self.theme.border
                            } else {
                                border.color
                            },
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
                        color: text_color,
                        scale: button.scale,
                    });
                    if focused {
                        list.push(DrawCommand::StrokeRect {
                            rect,
                            color: self.theme.focus_ring,
                            width: focus_ring_width(self.scale),
                        });
                    }
                }
                Widget::Slider(slider) => {
                    let focused = self.focus == Some(id);
                    let hovered = self.hover == Some(id) && !slider.disabled;
                    let pressed = self.is_pressed(id) && !slider.disabled;
                    self.paint_slider(slider, node.bounds(), rect, focused, hovered, pressed, list);
                }
            }
        }

        for child in node.children() {
            self.paint_node(*child, region, list);
        }
    }

    /// Paint a slider inside the node bounds already converted to `rect`.
    ///
    /// The knob/track geometry uses the same logical bounds and knob width as
    /// pointer mapping (`slider_fraction`), so a click at the painted knob
    /// position maps back to the current value.
    #[allow(clippy::too_many_arguments)]
    fn paint_slider<'a>(
        &self,
        slider: &crate::widget::SliderWidget,
        bounds: LogicalRect,
        rect: PhysicalRect,
        focused: bool,
        hovered: bool,
        pressed: bool,
        list: &mut DrawList<'a>,
    ) {
        let disabled = slider.disabled;
        let accent = if disabled {
            self.theme.disabled_text
        } else if pressed {
            mix_color(self.theme.accent, Color::WHITE, 0.22)
        } else if hovered {
            mix_color(self.theme.accent, Color::WHITE, 0.14)
        } else {
            self.theme.accent
        };
        let track_color = if disabled {
            self.theme.border
        } else {
            self.theme.track
        };
        let knob_color = if disabled {
            self.theme.disabled_text
        } else {
            self.theme.knob
        };

        let half = (SLIDER_KNOB_WIDTH * 0.5).min(bounds.width * 0.5);
        let start = bounds.x + half;
        let end = bounds.right() - half;
        let span = (end - start).max(0.0);
        let fraction = slider_fraction_value(slider.value, slider.min, slider.max);
        let center_x = start + fraction * span;
        let center_y = bounds.y + bounds.height * 0.5;
        let track_h = SLIDER_TRACK_HEIGHT.min(bounds.height);
        let knob_w = (half * 2.0).min(bounds.width);
        let knob_h = SLIDER_KNOB_HEIGHT.min(bounds.height);

        let track = LogicalRect::new(start, center_y - track_h * 0.5, span, track_h);
        let filled = LogicalRect::new(start, center_y - track_h * 0.5, center_x - start, track_h);
        let knob = LogicalRect::new(center_x - half, center_y - knob_h * 0.5, knob_w, knob_h);

        for (shape, color) in [(track, track_color), (filled, accent), (knob, knob_color)] {
            if let Some(physical) =
                PhysicalRect::from_logical(shape, self.scale, self.physical_size)
            {
                list.push(DrawCommand::FillRect {
                    rect: physical,
                    color,
                });
            }
        }
        if focused {
            list.push(DrawCommand::StrokeRect {
                rect,
                color: self.theme.focus_ring,
                width: focus_ring_width(self.scale),
            });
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

/// Fraction of the slider's usable track under logical `x`, clamped to 0..=1.
///
/// The usable track starts and ends half a knob width inside the node bounds,
/// which is exactly where the knob's center can travel. Returns `None` for a
/// non-finite coordinate or an empty slider.
fn slider_fraction(bounds: LogicalRect, x: f32) -> Option<f32> {
    if !x.is_finite() || !bounds.width.is_finite() || bounds.width <= 0.0 {
        return None;
    }
    let half = (SLIDER_KNOB_WIDTH * 0.5).min(bounds.width * 0.5);
    let start = bounds.x + half;
    let end = bounds.right() - half;
    let span = end - start;
    if span <= f32::EPSILON {
        return Some(0.5);
    }
    Some(((x - start) / span).clamp(0.0, 1.0))
}

#[inline]
fn slider_fraction_value(value: f32, min: f32, max: f32) -> f32 {
    let range = max - min;
    if !range.is_finite() || range <= 0.0 {
        return 0.0;
    }
    ((value - min) / range).clamp(0.0, 1.0)
}

/// Opaque colour lerp used for hover/pressed/disabled button fills.
#[inline]
fn mix_color(from: Color, to: Color, amount: f32) -> Color {
    let t = amount.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| -> u8 { (f32::from(a) * (1.0 - t) + f32::from(b) * t + 0.5) as u8 };
    Color::rgb(mix(from.r, to.r), mix(from.g, to.g), mix(from.b, to.b))
}

#[inline]
fn focus_ring_width(scale: f32) -> u16 {
    let width = FOCUS_RING_WIDTH * scale;
    (width + 0.5).max(1.0) as u16
}
