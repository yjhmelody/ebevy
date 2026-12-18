//! `Changed<Resource>` / `Changed<Component>` binding adapter.
//!
//! The adapter bridges Bevy change detection to the revisioned binding table
//! of the 0003 runtime (`Ui::bind_text`/`bind_fill` + `update_text`/`update_fill`).
//! It never treats ECS change detection as a layout dependency: a changed
//! source is only an input signal. The value is offered to the runtime, whose
//! own equality gate decides whether anything is invalidated, and the
//! property kind (text vs fill) decides layout vs paint.
//!
//! Bindings are stored per source type (and, for components, per entity).
//! One generic system is registered for each source type that actually has a
//! binding. That system runs only when its own source changed, so evaluating
//! bindings is O(changed sources + their bindings), not a scan of every
//! binding every frame. A changed resource evaluates only the bindings of
//! that resource type; a changed component evaluates only the bindings of
//! that entity. Value equality (via the 0003 update path) then suppresses
//! writes that would not change the UI.

use bevy_platform::collections::{HashMap, HashSet};
use std::any::{Any, TypeId, type_name};

use bevy_app::{App, PostUpdate};
use bevy_ecs::prelude::*;
use embedded_ui_core::{NodeId, TreeError};
use embedded_ui_render::Color;
use embedded_ui_widgets::{BindingError, BindingId, BindingProperty, Ui, UiError};

use crate::plugin::{UiRuntime, UiSet, require_plugin};
use crate::status::{UiBridgeError, UiErrorKind, UiStatus};

type TextProjector<T> = Box<dyn Fn(&T) -> String + Send + Sync>;
type FillProjector<T> = Box<dyn Fn(&T) -> Color + Send + Sync>;

/// What a binding writes. The property kind lives with the projection so the
/// adapter never has to guess which runtime setter to call.
enum Projection<T> {
    Text(TextProjector<T>),
    Fill(FillProjector<T>),
}

impl<T> Projection<T> {
    fn property(&self) -> BindingProperty {
        match self {
            Self::Text(_) => BindingProperty::Text,
            Self::Fill(_) => BindingProperty::Fill,
        }
    }
}

struct ResourceEntry<T: Resource> {
    node: NodeId,
    binding: BindingId,
    project: Projection<T>,
}

struct ComponentEntry<T: Component> {
    node: NodeId,
    binding: BindingId,
    project: Projection<T>,
}

/// A binding removed from the adapter; the caller releases its runtime slot
/// and reports the source removal.
pub(crate) struct RetiredBinding {
    pub node: NodeId,
    pub binding: BindingId,
    pub property: BindingProperty,
}

trait ResourceBindingList: Any + Send + Sync {
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn eval(&mut self, source: &dyn Any, revision: u64, ui: &mut Ui, status: &mut UiStatus);
    fn retire_all(&mut self) -> Vec<RetiredBinding>;
    fn remove_binding(&mut self, binding: BindingId) -> bool;
    fn len(&self) -> usize;
}

trait ComponentBindingList: Any + Send + Sync {
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn eval_entity(
        &mut self,
        entity: Entity,
        source: &dyn Any,
        revision: u64,
        ui: &mut Ui,
        status: &mut UiStatus,
    );
    fn retire_entity(&mut self, entity: Entity) -> Vec<RetiredBinding>;
    fn remove_binding(&mut self, binding: BindingId) -> bool;
    fn len(&self) -> usize;
}

/// Resource bindings for one source type `T`.
struct ResourceEntries<T: Resource> {
    entries: Vec<ResourceEntry<T>>,
}

impl<T: Resource> ResourceBindingList for ResourceEntries<T> {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn eval(&mut self, source: &dyn Any, revision: u64, ui: &mut Ui, status: &mut UiStatus) {
        // The generic system for `T` always passes a `&T`; if that invariant
        // is ever broken the entries are left untouched rather than panicking.
        let Some(source) = source.downcast_ref::<T>() else {
            return;
        };
        let entries = &mut self.entries;
        entries.retain(|entry| {
            apply_projection(
                entry.node,
                entry.binding,
                &entry.project,
                source,
                revision,
                ui,
                status,
            )
        });
    }

    fn retire_all(&mut self) -> Vec<RetiredBinding> {
        self.entries
            .drain(..)
            .map(|entry| RetiredBinding {
                node: entry.node,
                binding: entry.binding,
                property: entry.project.property(),
            })
            .collect()
    }

    fn remove_binding(&mut self, binding: BindingId) -> bool {
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.binding == binding)
        {
            self.entries.swap_remove(index);
            true
        } else {
            false
        }
    }

    fn len(&self) -> usize {
        self.entries.len()
    }
}

/// Component bindings for one component type `T`, grouped by source entity.
struct ComponentEntries<T: Component> {
    by_entity: HashMap<Entity, Vec<ComponentEntry<T>>>,
}

impl<T: Component> ComponentBindingList for ComponentEntries<T> {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn eval_entity(
        &mut self,
        entity: Entity,
        source: &dyn Any,
        revision: u64,
        ui: &mut Ui,
        status: &mut UiStatus,
    ) {
        let Some(source) = source.downcast_ref::<T>() else {
            return;
        };
        let Some(entries) = self.by_entity.get_mut(&entity) else {
            return;
        };
        entries.retain(|entry| {
            apply_projection(
                entry.node,
                entry.binding,
                &entry.project,
                source,
                revision,
                ui,
                status,
            )
        });
        if entries.is_empty() {
            self.by_entity.remove(&entity);
        }
    }

    fn retire_entity(&mut self, entity: Entity) -> Vec<RetiredBinding> {
        self.by_entity
            .remove(&entity)
            .map(|entries| {
                entries
                    .into_iter()
                    .map(|entry| RetiredBinding {
                        node: entry.node,
                        binding: entry.binding,
                        property: entry.project.property(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn remove_binding(&mut self, binding: BindingId) -> bool {
        let mut found = false;
        self.by_entity.retain(|_, entries| {
            if let Some(index) = entries.iter().position(|entry| entry.binding == binding) {
                entries.swap_remove(index);
                found = true;
            }
            !entries.is_empty()
        });
        found
    }

    fn len(&self) -> usize {
        self.by_entity.values().map(Vec::len).sum()
    }
}

/// Offer one projected value to the 0003 binding and interpret the outcome.
///
/// Returns `true` when the entry should stay registered. A stale runtime
/// binding (the node or binding was removed) drops the entry and records a
/// typed error; no stale id is used again.
fn apply_projection<T>(
    node: NodeId,
    binding: BindingId,
    project: &Projection<T>,
    source: &T,
    revision: u64,
    ui: &mut Ui,
    status: &mut UiStatus,
) -> bool {
    let result = match project {
        Projection::Text(project) => {
            let text = project(source);
            ui.update_text(binding, revision, &text).map(|_| ())
        }
        Projection::Fill(project) => {
            let fill = project(source);
            ui.update_fill(binding, revision, fill).map(|_| ())
        }
    };
    match result {
        Ok(()) => true,
        Err(error) if is_stale(&error) => {
            status.record(UiBridgeError::StaleBinding {
                node,
                binding,
                property: project.property(),
            });
            false
        }
        Err(error) => {
            status.record(UiBridgeError::Runtime(UiErrorKind::of(&error)));
            true
        }
    }
}

/// Is this error the result of a removed runtime binding/node?
///
/// `BindingError::Unknown` is what `update_text`/`update_fill` return after
/// `Ui::remove_subtree` released the binding. `TreeError::UnknownNode` covers
/// a node that disappeared while its binding slot was somehow still present.
fn is_stale(error: &UiError) -> bool {
    matches!(
        error,
        UiError::Binding(BindingError::Unknown(_)) | UiError::Tree(TreeError::UnknownNode(_))
    )
}

/// Adapter-owned binding registry.
///
/// One entry per registered binding, grouped by Bevy source. The registry
/// stores no UI property values; it stores the projection and the runtime
/// `BindingId` that owns the value in the UI runtime. `revision` is a
/// monotonically increasing stamp handed to the 0003 `update_*` calls (the
/// runtime still applies its own value-equality gate).
#[derive(Resource, Default)]
pub struct UiBindings {
    resources: HashMap<TypeId, Box<dyn ResourceBindingList>>,
    components: HashMap<TypeId, Box<dyn ComponentBindingList>>,
    resource_systems: HashSet<TypeId>,
    component_systems: HashSet<TypeId>,
    next_revision: u64,
}

impl UiBindings {
    /// Number of binding entries held by the adapter (resource + component).
    pub fn len(&self) -> usize {
        let resources: usize = self.resources.values().map(|list| list.len()).sum();
        let components: usize = self.components.values().map(|list| list.len()).sum();
        resources + components
    }

    /// True when the adapter holds no binding entries.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn next_revision(&mut self) -> u64 {
        self.next_revision = self.next_revision.wrapping_add(1);
        self.next_revision
    }

    /// Insert a resource binding entry. Returns `true` when the generic
    /// evaluation system for `T` still has to be added.
    fn add_resource_entry<T: Resource>(&mut self, entry: ResourceEntry<T>) -> bool {
        let type_id = TypeId::of::<T>();
        let list = self.resources.entry(type_id).or_insert_with(|| {
            Box::new(ResourceEntries::<T> {
                entries: Vec::new(),
            })
        });
        if let Some(typed) = list.as_any_mut().downcast_mut::<ResourceEntries<T>>() {
            typed.entries.push(entry);
        }
        self.resource_systems.insert(type_id)
    }

    /// Insert a component binding entry. Returns `true` when the generic
    /// evaluation/cleanup systems for `T` still have to be added.
    fn add_component_entry<T: Component>(
        &mut self,
        entity: Entity,
        entry: ComponentEntry<T>,
    ) -> bool {
        let type_id = TypeId::of::<T>();
        let list = self.components.entry(type_id).or_insert_with(|| {
            Box::new(ComponentEntries::<T> {
                by_entity: HashMap::new(),
            })
        });
        if let Some(typed) = list.as_any_mut().downcast_mut::<ComponentEntries<T>>() {
            typed.by_entity.entry(entity).or_default().push(entry);
        }
        self.component_systems.insert(type_id)
    }

    /// Remove one adapter entry by runtime binding id. Returns `true` if it
    /// was present. The caller is responsible for releasing the runtime slot.
    pub(crate) fn remove_binding(&mut self, binding: BindingId) -> bool {
        let mut found = false;
        for list in self.resources.values_mut() {
            found |= list.remove_binding(binding);
        }
        for list in self.components.values_mut() {
            found |= list.remove_binding(binding);
        }
        found
    }
}

enum Initial {
    Text(String),
    Fill(Color),
}

fn bind_property(
    ui: &mut Ui,
    node: NodeId,
    property: BindingProperty,
) -> Result<BindingId, UiBridgeError> {
    let result = match property {
        BindingProperty::Text => ui.bind_text(node),
        BindingProperty::Fill => ui.bind_fill(node),
    };
    result.map_err(|error| UiBridgeError::Runtime(UiErrorKind::of(&error)))
}

/// Apply the source's value at registration time. The runtime's equality gate
/// still applies, so registering a binding whose value already matches the
/// widget causes no damage. On failure (not expected after a successful bind)
/// the registration is rolled back and the typed error is returned.
fn apply_initial(
    app: &mut App,
    binding: BindingId,
    revision: u64,
    initial: Initial,
) -> Result<BindingId, UiBridgeError> {
    let result = {
        let mut ui = app.world_mut().resource_mut::<UiRuntime>();
        match initial {
            Initial::Text(text) => ui.update_text(binding, revision, &text).map(|_| ()),
            Initial::Fill(fill) => ui.update_fill(binding, revision, fill).map(|_| ()),
        }
    };
    match result {
        Ok(()) => Ok(binding),
        Err(error) => {
            let report = UiBridgeError::Runtime(UiErrorKind::of(&error));
            let removed = {
                let mut bindings = app.world_mut().resource_mut::<UiBindings>();
                bindings.remove_binding(binding)
            };
            if removed {
                let _ = app
                    .world_mut()
                    .resource_mut::<UiRuntime>()
                    .remove_binding(binding);
            }
            Err(report)
        }
    }
}

fn register_resource<T: Resource>(
    app: &mut App,
    node: NodeId,
    project: Projection<T>,
) -> Result<BindingId, UiBridgeError> {
    require_plugin(app)?;
    let property = project.property();

    // The source must exist at registration time; this keeps the error path
    // unambiguous (a binding that exists always had a source). A later
    // removal is reported as SourceRemoved by the evaluation system.
    let Some(source) = app.world().get_resource::<T>() else {
        return Err(UiBridgeError::SourceUnavailable {
            property,
            source: type_name::<T>(),
        });
    };
    let initial = match &project {
        Projection::Text(project) => Initial::Text(project(source)),
        Projection::Fill(project) => Initial::Fill(project(source)),
    };

    let binding = {
        let mut ui = app.world_mut().resource_mut::<UiRuntime>();
        bind_property(&mut ui, node, property)?
    };

    let (revision, needs_system) = {
        let mut bindings = app.world_mut().resource_mut::<UiBindings>();
        let revision = bindings.next_revision();
        let needs_system = bindings.add_resource_entry::<T>(ResourceEntry {
            node,
            binding,
            project,
        });
        (revision, needs_system)
    };
    if needs_system {
        app.add_systems(PostUpdate, eval_resource_bindings::<T>.in_set(UiSet::Bind));
    }
    apply_initial(app, binding, revision, initial)
}

fn register_component<T: Component>(
    app: &mut App,
    node: NodeId,
    entity: Entity,
    project: Projection<T>,
) -> Result<BindingId, UiBridgeError> {
    require_plugin(app)?;
    let property = project.property();

    let Some(source) = app.world().get::<T>(entity) else {
        return Err(UiBridgeError::SourceUnavailable {
            property,
            source: type_name::<T>(),
        });
    };
    let initial = match &project {
        Projection::Text(project) => Initial::Text(project(source)),
        Projection::Fill(project) => Initial::Fill(project(source)),
    };

    let binding = {
        let mut ui = app.world_mut().resource_mut::<UiRuntime>();
        bind_property(&mut ui, node, property)?
    };

    let (revision, needs_system) = {
        let mut bindings = app.world_mut().resource_mut::<UiBindings>();
        let revision = bindings.next_revision();
        let needs_system = bindings.add_component_entry::<T>(
            entity,
            ComponentEntry {
                node,
                binding,
                project,
            },
        );
        (revision, needs_system)
    };
    if needs_system {
        app.add_systems(
            PostUpdate,
            (retire_component_sources::<T>, eval_component_bindings::<T>)
                .chain()
                .in_set(UiSet::Bind),
        );
    }
    apply_initial(app, binding, revision, initial)
}

/// Evaluate the bindings of `T` when the resource changed, or retire them once
/// when the resource is gone.
///
/// `Option<Res<T>>` is used so a removed resource is a typed report, not a
/// Bevy system-parameter panic. The system only touches bindings of its own
/// source type; other sources are handled by their own generic systems.
pub(crate) fn eval_resource_bindings<T: Resource>(
    source: Option<Res<T>>,
    mut ui: ResMut<UiRuntime>,
    mut bindings: ResMut<UiBindings>,
    mut status: ResMut<UiStatus>,
) {
    let type_id = TypeId::of::<T>();
    let Some(source) = source else {
        let retired = match bindings.resources.get_mut(&type_id) {
            Some(list) => list.retire_all(),
            None => return,
        };
        for retired in retired {
            let _ = ui.remove_binding(retired.binding);
            status.record(UiBridgeError::SourceRemoved {
                node: retired.node,
                binding: retired.binding,
                property: retired.property,
                source: type_name::<T>(),
            });
        }
        return;
    };
    if !source.is_changed() {
        return;
    }
    let revision = bindings.next_revision();
    let Some(list) = bindings.resources.get_mut(&type_id) else {
        return;
    };
    let source_any: &dyn Any = &*source;
    list.eval(source_any, revision, &mut ui, &mut status);
}

/// Evaluate the bindings of `T` for entities whose component changed.
///
/// The `Changed<T>` filter is the only driver: no per-frame scan of bindings
/// or of unchanged entities.
pub(crate) fn eval_component_bindings<T: Component>(
    changed: Query<(Entity, &T), Changed<T>>,
    mut ui: ResMut<UiRuntime>,
    mut bindings: ResMut<UiBindings>,
    mut status: ResMut<UiStatus>,
) {
    let type_id = TypeId::of::<T>();
    if !bindings.components.contains_key(&type_id) {
        return;
    }
    let revision = bindings.next_revision();
    for (entity, source) in &changed {
        if let Some(list) = bindings.components.get_mut(&type_id) {
            let source_any: &dyn Any = source;
            list.eval_entity(entity, source_any, revision, &mut ui, &mut status);
        }
    }
}

/// Retire bindings whose source component was removed (including despawn).
///
/// `RemovedComponents<T>` reports only removals; entities that never lose the
/// component cost nothing here. Runs before the evaluation system of `T` so a
/// removed source cannot be evaluated through a stale entry.
pub(crate) fn retire_component_sources<T: Component>(
    mut removed: RemovedComponents<T>,
    still_present: Query<(), With<T>>,
    mut ui: ResMut<UiRuntime>,
    mut bindings: ResMut<UiBindings>,
    mut status: ResMut<UiStatus>,
) {
    let type_id = TypeId::of::<T>();
    for entity in removed.read() {
        // Removed and re-inserted before this system ran: the source is
        // present again, so keep the binding; the evaluation system sees the
        // new component through `Changed<T>` in the same stage.
        if still_present.get(entity).is_ok() {
            continue;
        }
        let retired = match bindings.components.get_mut(&type_id) {
            Some(list) => list.retire_entity(entity),
            None => Vec::new(),
        };
        for retired in retired {
            let _ = ui.remove_binding(retired.binding);
            status.record(UiBridgeError::SourceRemoved {
                node: retired.node,
                binding: retired.binding,
                property: retired.property,
                source: type_name::<T>(),
            });
        }
    }
}

/// Bind a text node to a value projected from resource `T`.
///
/// The projection is called only when `T` changed (or once at registration).
/// A returned `String` is offered to `Ui::update_text` with a fresh revision;
/// equality is decided by the runtime's 0003 binding. A text change always
/// marks paint and only re-runs layout when the measured size changed.
pub(crate) fn bind_text_resource<T, F>(
    app: &mut App,
    node: NodeId,
    project: F,
) -> Result<BindingId, UiBridgeError>
where
    T: Resource,
    F: Fn(&T) -> String + Send + Sync + 'static,
{
    register_resource(app, node, Projection::Text(Box::new(project)))
}

/// Bind a container/button fill to a value projected from resource `T`.
/// Fill is paint-only in the runtime: a changed value never runs layout.
pub(crate) fn bind_fill_resource<T, F>(
    app: &mut App,
    node: NodeId,
    project: F,
) -> Result<BindingId, UiBridgeError>
where
    T: Resource,
    F: Fn(&T) -> Color + Send + Sync + 'static,
{
    register_resource(app, node, Projection::Fill(Box::new(project)))
}

/// Bind a text node to a value projected from component `T` on `entity`.
///
/// Change detection is Bevy's `Changed<T>`: only entities whose `T` changed
/// are visited, and only their bindings are evaluated.
pub(crate) fn bind_text_component<T, F>(
    app: &mut App,
    node: NodeId,
    entity: Entity,
    project: F,
) -> Result<BindingId, UiBridgeError>
where
    T: Component,
    F: Fn(&T) -> String + Send + Sync + 'static,
{
    register_component(app, node, entity, Projection::Text(Box::new(project)))
}

/// Bind a container/button fill to a value projected from component `T` on
/// `entity`. Fill is paint-only in the runtime.
pub(crate) fn bind_fill_component<T, F>(
    app: &mut App,
    node: NodeId,
    entity: Entity,
    project: F,
) -> Result<BindingId, UiBridgeError>
where
    T: Component,
    F: Fn(&T) -> Color + Send + Sync + 'static,
{
    register_component(app, node, entity, Projection::Fill(Box::new(project)))
}
