//! The v0 retained widget runtime: build tree, sync invalidations, paint
//! damaged regions and present through a Surface.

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

use crate::binding::{
    BindingError, BindingId, BindingProperty, BindingStep, BindingTable, BindingUpdate,
};
use crate::theme::Theme;
use crate::widget::{Border, Widget};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiLimits {
    pub max_nodes: usize,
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
    RootAlreadySet,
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
            Self::RootAlreadySet => f.write_str("a root already exists"),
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

/// Outcome of one render attempt. `damage` is the exact plan that was painted
/// (or attempted); it is useful for tests and diagnostics.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenderStats {
    pub layout_ran: bool,
    pub damage: Vec<PhysicalRect>,
    pub flushed_regions: usize,
    pub flushed_bytes: usize,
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
        let Some(rect) = PhysicalRect::from_logical(node.bounds(), self.scale, self.physical_size)
        else {
            return;
        };
        if !rect.intersects(region) {
            return;
        }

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
                let y = rect.y + ((i32::from(rect.height) - label_size.height as i32) / 2).max(0);
                list.push(DrawCommand::Text {
                    x,
                    y,
                    text: &button.label,
                    color: button.text_color,
                    scale: button.scale,
                });
            }
        }

        for child in node.children() {
            self.paint_node(*child, region, list);
        }
    }

    /// One complete present attempt: handle surface content loss/persistence,
    /// sync invalidations, paint damaged regions, flush and only then
    /// acknowledge the damage.
    pub fn render<S: Surface>(
        &mut self,
        target: &mut FrameBuffer,
        surface: &mut S,
    ) -> Result<RenderStats, UiError> {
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
        let mut stats = RenderStats {
            layout_ran,
            damage: damage.clone(),
            ..RenderStats::default()
        };
        if damage.is_empty() {
            return Ok(stats);
        }

        surface.begin()?;
        self.paint_damage(target);

        for region in damage {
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
