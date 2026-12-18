//! A plain-Rust parent-stack builder on top of [`Ui`].
//!
//! The builder is only a cursor over the runtime: it borrows `Ui` and tracks
//! the current parent. It does not own the tree, styles, geometry or binding
//! state, and it is not a macro DSL. `Ui` remains the single owner of all UI
//! state; the Bevy adapter builds the same tree through this builder.

use embedded_ui_core::{FlexDirection, LayoutStyle, NodeId};

use crate::action::ActionId;
use crate::binding::BindingId;
use crate::ui::{Ui, UiError};
use crate::widget::SliderSpec;

/// A parent-stack builder for the retained tree.
///
/// Create it with [`UiBuilder::new`], add the root with
/// [`UiBuilder::root`] and build children in the closure passed to
/// [`UiBuilder::column`], [`UiBuilder::row`], [`UiBuilder::container`] and
/// [`UiBuilder::panel`].
///
/// A children closure runs with the node just created as the current parent.
/// If the closure returns `Err`, the node created for that closure is removed
/// again with [`Ui::remove_subtree`], so a failed build does not leave a
/// half-built subtree behind. Removal requests a full repaint; a tree that
/// failed to build has not laid out yet, so the next successful frame is a
/// full frame anyway.
pub struct UiBuilder<'a> {
    ui: &'a mut Ui,
    parent: Option<NodeId>,
}

impl<'a> UiBuilder<'a> {
    /// Start a builder with no current parent. Only [`Self::root`] may be
    /// called first.
    pub fn new(ui: &'a mut Ui) -> Self {
        Self { ui, parent: None }
    }

    /// The runtime under construction.
    #[inline]
    pub fn ui(&self) -> &Ui {
        self.ui
    }

    /// Mutable access to the runtime (for setters and explicit bindings that
    /// are not covered by a builder helper).
    #[inline]
    pub fn ui_mut(&mut self) -> &mut Ui {
        self.ui
    }

    /// The node that new children would be added to.
    #[inline]
    pub fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    fn parent_or_err(&self) -> Result<NodeId, UiError> {
        self.parent.ok_or(UiError::RootNotSet)
    }

    /// Add the root container (themed background), then run `children` with
    /// the root as the current parent.
    pub fn root<F>(&mut self, style: LayoutStyle, children: F) -> Result<NodeId, UiError>
    where
        F: FnOnce(&mut UiBuilder<'_>) -> Result<(), UiError>,
    {
        let node = self.ui.root(style)?;
        self.with_children(node, children)?;
        Ok(node)
    }

    /// Add a column container ([`FlexDirection::Column`]) under the current
    /// parent. The `direction` field of `style` is replaced; every other
    /// field is kept.
    pub fn column<F>(&mut self, style: LayoutStyle, children: F) -> Result<NodeId, UiError>
    where
        F: FnOnce(&mut UiBuilder<'_>) -> Result<(), UiError>,
    {
        self.container(
            LayoutStyle {
                direction: FlexDirection::Column,
                ..style
            },
            children,
        )
    }

    /// Add a row container ([`FlexDirection::Row`]) under the current parent.
    /// The `direction` field of `style` is replaced; every other field is kept.
    pub fn row<F>(&mut self, style: LayoutStyle, children: F) -> Result<NodeId, UiError>
    where
        F: FnOnce(&mut UiBuilder<'_>) -> Result<(), UiError>,
    {
        self.container(
            LayoutStyle {
                direction: FlexDirection::Row,
                ..style
            },
            children,
        )
    }

    /// Add a transparent container under the current parent.
    pub fn container<F>(&mut self, style: LayoutStyle, children: F) -> Result<NodeId, UiError>
    where
        F: FnOnce(&mut UiBuilder<'_>) -> Result<(), UiError>,
    {
        let parent = self.parent_or_err()?;
        let node = self.ui.container(parent, style)?;
        self.with_children(node, children)?;
        Ok(node)
    }

    /// Add a themed filled panel with a one-pixel border under the current
    /// parent.
    pub fn panel<F>(&mut self, style: LayoutStyle, children: F) -> Result<NodeId, UiError>
    where
        F: FnOnce(&mut UiBuilder<'_>) -> Result<(), UiError>,
    {
        let parent = self.parent_or_err()?;
        let node = self.ui.panel(parent, style)?;
        self.with_children(node, children)?;
        Ok(node)
    }

    /// Add a text node under the current parent.
    pub fn text(&mut self, text: &str) -> Result<NodeId, UiError> {
        let parent = self.parent_or_err()?;
        self.ui.text(parent, text)
    }

    /// Add a heading text node (theme text colour, 3x bitmap scale).
    pub fn heading(&mut self, text: &str) -> Result<NodeId, UiError> {
        let parent = self.parent_or_err()?;
        self.ui.heading(parent, text)
    }

    /// Add a muted text node (muted colour, 2x bitmap scale).
    pub fn muted(&mut self, text: &str) -> Result<NodeId, UiError> {
        let parent = self.parent_or_err()?;
        self.ui.muted(parent, text)
    }

    /// Add a themed button under the current parent. It has no action tag yet;
    /// attach one with [`Self::set_action`] or use
    /// [`Self::button_with_action`].
    pub fn button(&mut self, label: &str) -> Result<NodeId, UiError> {
        let parent = self.parent_or_err()?;
        self.ui.button(parent, label)
    }

    /// Add a button and attach an opaque action tag to it. If attaching the
    /// tag fails, the new button is removed again before the error returns.
    pub fn button_with_action(&mut self, label: &str, action: ActionId) -> Result<NodeId, UiError> {
        let node = self.button(label)?;
        if let Err(error) = self.set_action(node, action) {
            let _ = self.ui.remove_subtree(node);
            return Err(error);
        }
        Ok(node)
    }

    /// Add a horizontal slider with the default v0 style.
    pub fn slider(&mut self, spec: SliderSpec) -> Result<NodeId, UiError> {
        let parent = self.parent_or_err()?;
        self.ui.slider(parent, spec)
    }

    /// Add a slider and attach an opaque action tag to it. On failure the new
    /// slider is removed again before the error returns.
    pub fn slider_with_action(
        &mut self,
        spec: SliderSpec,
        action: ActionId,
    ) -> Result<NodeId, UiError> {
        let node = self.slider(spec)?;
        if let Err(error) = self.set_action(node, action) {
            let _ = self.ui.remove_subtree(node);
            return Err(error);
        }
        Ok(node)
    }

    /// Enable or disable a button/slider (see [`Ui::set_disabled`]).
    pub fn set_disabled(&mut self, node: NodeId, disabled: bool) -> Result<(), UiError> {
        self.ui.set_disabled(node, disabled)
    }

    /// Attach an opaque action tag to `node` (see [`Ui::set_action`]).
    pub fn set_action(&mut self, node: NodeId, action: ActionId) -> Result<(), UiError> {
        self.ui.set_action(node, action)
    }

    /// Register a revisioned text binding for `node` (see [`Ui::bind_text`]).
    pub fn bind_text(&mut self, node: NodeId) -> Result<BindingId, UiError> {
        self.ui.bind_text(node)
    }

    /// Register a revisioned fill binding for `node` (see [`Ui::bind_fill`]).
    pub fn bind_fill(&mut self, node: NodeId) -> Result<BindingId, UiError> {
        self.ui.bind_fill(node)
    }

    fn with_children<F>(&mut self, node: NodeId, children: F) -> Result<(), UiError>
    where
        F: FnOnce(&mut UiBuilder<'_>) -> Result<(), UiError>,
    {
        let previous = self.parent.replace(node);
        let result = children(self);
        self.parent = previous;
        if result.is_err() {
            // The closure may itself have removed the node; removing an
            // already-removed id is an error we deliberately ignore here
            // because the original closure error is the one to report.
            let _ = self.ui.remove_subtree(node);
        }
        result
    }
}
