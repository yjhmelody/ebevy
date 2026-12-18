//! Ergonomic entry points on Bevy's `App`: `app.ui(...)`, surface
//! installation, bindings, action enqueueing and node-handle spawning.

use bevy_app::App;
use bevy_ecs::prelude::*;
use embedded_ui_core::{NodeId, TreeError};
use embedded_ui_render::{Color, Surface, SurfaceInfo};
use embedded_ui_widgets::{BindingId, UiAction, UiBuilder, UiError};

use crate::binding::{
    UiBindings, bind_fill_component, bind_fill_resource, bind_text_component, bind_text_resource,
};
use crate::handle::UiNodeRef;
use crate::plugin::{UiFrameBuffer, UiRuntime, require_plugin};
use crate::status::{UiBridgeError, UiErrorKind};
use crate::surface::{UiSurface, check_surface_matches};

/// Extension methods on [`bevy_app::App`] for the embedded UI adapter.
///
/// All methods return a typed [`UiBridgeError`] instead of panicking. They
/// require [`crate::EmbeddedUiPlugin`] to be added first (otherwise
/// [`UiBridgeError::MissingPlugin`] is returned).
pub trait AppUiExt {
    /// Install a surface for the plugin's non-send `UiSurface` resource.
    ///
    /// This is the entry point for `!Send` surfaces (the plugin never adds a
    /// `Send` bound to the core `Surface` trait). The surface's
    /// [`SurfaceInfo`] is validated against the plugin's `Ui` viewport/scale
    /// and `FrameBuffer` size/format; a mismatch returns
    /// [`UiBridgeError::SurfaceInfoMismatch`] and leaves the currently
    /// installed surface untouched.
    fn insert_ui_surface<S: Surface + 'static>(&mut self, surface: S) -> Result<(), UiBridgeError>;

    /// Build UI nodes through the plain-Rust [`UiBuilder`], using the `Ui`
    /// resource installed by the plugin.
    ///
    /// ```ignore
    /// let handles = app.ui(|ui| {
    ///     let root = ui.root(LayoutStyle::column().width_percent(100.0).height_percent(100.0), |ui| {
    ///         ui.heading("Status")?;
    ///         ui.button("Refresh")?;
    ///         Ok(())
    ///     })?;
    ///     Ok(root)
    /// })?;
    /// ```
    ///
    /// The closure runs immediately, on the calling thread, with exclusive
    /// access to the `UiRuntime` resource (`Ui` through `DerefMut`). If it returns an error and no root existed
    /// before the call, the root it created (and its whole subtree) is removed
    /// again, so a failed startup build does not leave a half-built tree.
    fn ui<R>(
        &mut self,
        build: impl FnOnce(&mut UiBuilder<'_>) -> Result<R, UiError>,
    ) -> Result<R, UiBridgeError>;

    /// Enqueue a semantic [`UiAction`] into the runtime queue (the 0005 input
    /// adapter will do this after hit testing). The queue is bounded; a full
    /// queue and a stale target node are returned as typed errors and also
    /// leave the runtime state unchanged.
    fn enqueue_ui_action(&mut self, action: UiAction) -> Result<(), UiBridgeError>;

    /// Spawn an entity carrying a [`UiNodeRef`] link to `node` and return its
    /// `Entity`. A stale `NodeId` is rejected with a typed tree error instead
    /// of creating a dangling link.
    fn spawn_ui_node(&mut self, node: NodeId) -> Result<Entity, UiBridgeError>;

    /// Bind a text node to a value projected from resource `T`
    /// (`Changed<Resource>` / `Res::is_changed`).
    fn bind_text_resource<T, F>(
        &mut self,
        node: NodeId,
        project: F,
    ) -> Result<BindingId, UiBridgeError>
    where
        T: Resource,
        F: Fn(&T) -> String + Send + Sync + 'static;

    /// Bind a container/button fill to a value projected from resource `T`.
    /// Fill is paint-only: a changed value never runs layout.
    fn bind_fill_resource<T, F>(
        &mut self,
        node: NodeId,
        project: F,
    ) -> Result<BindingId, UiBridgeError>
    where
        T: Resource,
        F: Fn(&T) -> Color + Send + Sync + 'static;

    /// Bind a text node to a value projected from component `T` on `entity`
    /// (`Changed<Component>`).
    fn bind_text_component<T, F>(
        &mut self,
        node: NodeId,
        entity: Entity,
        project: F,
    ) -> Result<BindingId, UiBridgeError>
    where
        T: Component,
        F: Fn(&T) -> String + Send + Sync + 'static;

    /// Bind a container/button fill to a value projected from component `T`
    /// on `entity`. Fill is paint-only.
    fn bind_fill_component<T, F>(
        &mut self,
        node: NodeId,
        entity: Entity,
        project: F,
    ) -> Result<BindingId, UiBridgeError>
    where
        T: Component,
        F: Fn(&T) -> Color + Send + Sync + 'static;

    /// Release a binding: removes the adapter entry and the runtime binding
    /// slot. Idempotent; an unknown id is ignored.
    fn unbind_ui(&mut self, binding: BindingId) -> Result<(), UiBridgeError>;
}

impl AppUiExt for App {
    fn insert_ui_surface<S: Surface + 'static>(&mut self, surface: S) -> Result<(), UiBridgeError> {
        require_plugin(self)?;
        let info: SurfaceInfo = surface.info();
        {
            let world = self.world();
            let ui = world.resource::<UiRuntime>();
            let frame_buffer = world.resource::<UiFrameBuffer>();
            if let Err((expected, actual)) = check_surface_matches(info, &ui.0, &frame_buffer.0) {
                return Err(UiBridgeError::SurfaceInfoMismatch { expected, actual });
            }
        }
        self.insert_non_send(UiSurface::new(surface));
        Ok(())
    }

    fn ui<R>(
        &mut self,
        build: impl FnOnce(&mut UiBuilder<'_>) -> Result<R, UiError>,
    ) -> Result<R, UiBridgeError> {
        require_plugin(self)?;
        let world = self.world_mut();
        let mut ui = world.resource_mut::<UiRuntime>();
        let had_root = ui.tree().root().is_some();
        let result = {
            let mut builder = UiBuilder::new(&mut ui);
            build(&mut builder)
        };
        match result {
            Ok(value) => Ok(value),
            Err(error) => {
                if !had_root && let Some(root) = ui.tree().root() {
                    let _ = ui.remove_subtree(root);
                }
                Err(UiBridgeError::Runtime(UiErrorKind::of(&error)))
            }
        }
    }

    fn enqueue_ui_action(&mut self, action: UiAction) -> Result<(), UiBridgeError> {
        require_plugin(self)?;
        let result = self
            .world_mut()
            .resource_mut::<UiRuntime>()
            .enqueue_action(action);
        result.map_err(|error| UiBridgeError::Runtime(UiErrorKind::of(&error)))
    }

    fn spawn_ui_node(&mut self, node: NodeId) -> Result<Entity, UiBridgeError> {
        require_plugin(self)?;
        if !self.world().resource::<UiRuntime>().tree().is_alive(node) {
            return Err(UiBridgeError::Runtime(UiErrorKind::Tree(
                TreeError::UnknownNode(node),
            )));
        }
        Ok(self.world_mut().spawn(UiNodeRef(node)).id())
    }

    fn bind_text_resource<T, F>(
        &mut self,
        node: NodeId,
        project: F,
    ) -> Result<BindingId, UiBridgeError>
    where
        T: Resource,
        F: Fn(&T) -> String + Send + Sync + 'static,
    {
        bind_text_resource(self, node, project)
    }

    fn bind_fill_resource<T, F>(
        &mut self,
        node: NodeId,
        project: F,
    ) -> Result<BindingId, UiBridgeError>
    where
        T: Resource,
        F: Fn(&T) -> Color + Send + Sync + 'static,
    {
        bind_fill_resource(self, node, project)
    }

    fn bind_text_component<T, F>(
        &mut self,
        node: NodeId,
        entity: Entity,
        project: F,
    ) -> Result<BindingId, UiBridgeError>
    where
        T: Component,
        F: Fn(&T) -> String + Send + Sync + 'static,
    {
        bind_text_component(self, node, entity, project)
    }

    fn bind_fill_component<T, F>(
        &mut self,
        node: NodeId,
        entity: Entity,
        project: F,
    ) -> Result<BindingId, UiBridgeError>
    where
        T: Component,
        F: Fn(&T) -> Color + Send + Sync + 'static,
    {
        bind_fill_component(self, node, entity, project)
    }

    fn unbind_ui(&mut self, binding: BindingId) -> Result<(), UiBridgeError> {
        require_plugin(self)?;
        let _ = self
            .world_mut()
            .resource_mut::<UiBindings>()
            .remove_binding(binding);
        // Idempotent in the runtime: Unknown(id) is ignored.
        let _ = self
            .world_mut()
            .resource_mut::<UiRuntime>()
            .remove_binding(binding);
        Ok(())
    }
}
