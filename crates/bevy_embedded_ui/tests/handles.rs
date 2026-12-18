//! `UiNodeRef` / `UiHandle` lifecycle tests.
//!
//! Policy: the link is non-owning and not RAII. Despawning an entity does not
//! touch the node (no damage, no layout, no surface call). Removing a node
//! does not despawn entities; the Actions-stage cleanup removes their stale
//! `UiNodeRef` component before any pipeline system could use it.

mod support;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_embedded_ui::{
    AppUiExt, EmbeddedUiPlugin, LogicalSize, PhysicalRect, PixelFormat, UiBridgeError, UiErrorKind,
    UiHandle, UiNodeRef, UiRuntime, UiStatus,
};
use embedded_ui_core::TreeError;
use support::*;

#[derive(Component)]
struct Keep;

fn app_with_view() -> (App, SharedHandle, TestView) {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    app.add_plugins(EmbeddedUiPlugin::deferred(info));
    let view = app.ui(test_view).unwrap();
    app.insert_ui_surface(surface).unwrap();
    app.update();
    (app, handle, view)
}

#[test]
fn spawn_ui_node_links_an_entity_to_the_runtime_node() {
    let (mut app, _handle, view) = app_with_view();
    let entity = app.spawn_ui_node(view.label).unwrap();
    let link = app.world().get::<UiNodeRef>(entity).expect("component");
    assert_eq!(link.node(), view.label);
    assert_eq!(link.0, view.label);
    // `UiHandle` is the same component type.
    let as_handle: UiHandle = UiNodeRef::new(view.label);
    assert_eq!(as_handle.node(), view.label);

    let entity: Entity = entity;
    let entity_ref = app.world().get_entity(entity).expect("entity exists");
    assert!(entity_ref.get::<UiNodeRef>().is_some());
}

#[test]
fn despawning_a_handle_entity_does_not_touch_the_node_or_the_surface() {
    let (mut app, handle, view) = app_with_view();
    let entity = app.spawn_ui_node(view.label).unwrap();
    let runs = layout_runs(&app);
    let bounds = physical_bounds(&app, view.label);
    let before = frame_rgb(&app);
    handle.reset_frame();

    app.world_mut().despawn(entity);
    app.update();

    let stats = committed_stats(&app);
    assert!(
        stats.damage.is_empty(),
        "despawning a handle entity causes no damage"
    );
    assert!(
        !stats.layout_ran,
        "despawning a handle entity does not relayout"
    );
    assert_eq!(layout_runs(&app), runs);
    assert_eq!(physical_bounds(&app, view.label), bounds);
    assert!(
        app.world()
            .resource::<UiRuntime>()
            .tree()
            .is_alive(view.label)
    );
    assert_eq!(widget_text(&app, view.label), "25.3 C");
    assert_eq!(frame_rgb(&app), before, "pixels are untouched");
    let log = handle.log();
    assert_eq!(
        (log.begins, log.ends, log.flushes.len()),
        (0, 0, 0),
        "no hidden surface transaction on despawn"
    );
    drop(log);
    assert_eq!(app.world().resource::<UiRuntime>().node_count(), 5);
}

#[test]
fn removing_the_link_component_has_no_ui_side_effect() {
    let (mut app, handle, view) = app_with_view();
    let entity = app.spawn_ui_node(view.label).unwrap();
    let runs = layout_runs(&app);
    handle.reset_frame();

    app.world_mut().entity_mut(entity).remove::<UiNodeRef>();
    app.update();

    let stats = committed_stats(&app);
    assert!(stats.damage.is_empty());
    assert!(!stats.layout_ran);
    assert_eq!(layout_runs(&app), runs);
    assert!(app.world().get::<UiNodeRef>(entity).is_none());
    assert!(
        app.world().get_entity(entity).is_ok(),
        "entity still exists"
    );
    assert!(
        app.world()
            .resource::<UiRuntime>()
            .tree()
            .is_alive(view.label)
    );
    let log = handle.log();
    assert_eq!(log.begins, 0);
}

#[test]
fn removing_a_node_prunes_stale_links_without_despawning_or_hidden_damage() {
    let (mut app, handle, view) = app_with_view();
    let label_entity = app.spawn_ui_node(view.label).unwrap();
    let card_entity = app.spawn_ui_node(view.card).unwrap();
    app.world_mut().entity_mut(label_entity).insert(Keep);
    app.world_mut().entity_mut(card_entity).insert(Keep);

    let runs = layout_runs(&app);
    let before_nodes = app.world().resource::<UiRuntime>().node_count();
    handle.reset_frame();

    // Remove the card subtree (card + caption + label).
    app.world_mut()
        .resource_mut::<UiRuntime>()
        .remove_subtree(view.card)
        .unwrap();
    assert!(
        app.world()
            .resource::<UiRuntime>()
            .bounds(view.label)
            .is_none()
    );
    assert!(app.world().resource::<UiRuntime>().tree().root().is_some());

    app.update();

    // The only UI change is the documented 0003 removal repaint: layout runs
    // and the full viewport is damaged once.
    let stats = committed_stats(&app);
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 240, 240)]);
    assert!(stats.layout_ran, "removal dirties layout");
    assert_eq!(layout_runs(&app), runs + 1);
    assert_eq!(handle.log().begins, 1);
    assert_eq!(handle.log().ends, 1);
    assert_eq!(handle.log().flushes.len(), 1);
    assert_eq!(
        app.world().resource::<UiRuntime>().node_count(),
        before_nodes - 3
    );

    // Stale links were removed from otherwise intact entities; nothing was
    // despawned and no hidden extra work happened.
    for entity in [label_entity, card_entity] {
        assert!(app.world().get::<Keep>(entity).is_some(), "entity survives");
        assert!(
            app.world().get::<UiNodeRef>(entity).is_none(),
            "stale UiNodeRef component was pruned"
        );
    }

    // Direct access with the removed id is a typed error, never a stale hit.
    let mut ui = app.world_mut().resource_mut::<UiRuntime>();
    assert!(matches!(
        ui.set_text(view.label, "x"),
        Err(bevy_embedded_ui::UiError::Tree(TreeError::UnknownNode(id))) if id == view.label
    ));
    assert!(!ui.tree().is_alive(view.card));

    // The next frame is idle: cleanup did not schedule more UI work.
    handle.reset_frame();
    app.update();
    let stats = committed_stats(&app);
    assert!(stats.damage.is_empty());
    assert!(!stats.layout_ran);
    assert_eq!(handle.log().begins, 0);
    assert!(app.world().resource::<UiStatus>().errors().is_empty());
}

#[test]
fn spawn_ui_node_rejects_a_stale_id_and_creates_nothing() {
    let (mut app, _handle, view) = app_with_view();
    app.world_mut()
        .resource_mut::<UiRuntime>()
        .remove_subtree(view.label)
        .unwrap();
    let error = app.spawn_ui_node(view.label).unwrap_err();
    assert!(
        matches!(
            error,
            UiBridgeError::Runtime(UiErrorKind::Tree(TreeError::UnknownNode(id))) if id == view.label
        ),
        "got {error:?}"
    );
}

#[test]
fn an_enqueued_action_for_a_removed_node_is_purged_by_remove_subtree() {
    let (mut app, _handle, view) = app_with_view();
    app.enqueue_ui_action(bevy_embedded_ui::UiAction::Click(view.button))
        .unwrap();
    assert_eq!(
        app.world().resource::<UiRuntime>().pending_action_count(),
        1
    );
    app.enqueue_ui_action(bevy_embedded_ui::UiAction::Click(view.card))
        .unwrap();
    assert_eq!(
        app.world().resource::<UiRuntime>().pending_action_count(),
        2
    );

    // Removing the card also removes the button (it is a sibling under the
    // root, so remove the root to cover both). Just remove the button first:
    // only its queued action is purged.
    app.world_mut()
        .resource_mut::<UiRuntime>()
        .remove_subtree(view.button)
        .unwrap();
    assert_eq!(
        app.world().resource::<UiRuntime>().pending_action_count(),
        1
    );
    assert_eq!(
        app.world()
            .resource::<UiRuntime>()
            .pending_actions()
            .collect::<Vec<_>>(),
        vec![bevy_embedded_ui::UiAction::Click(view.card)]
    );
    assert!(
        app.world()
            .resource::<UiRuntime>()
            .action_for(view.button)
            .is_none()
    );
}

#[test]
fn a_node_removed_by_a_user_update_system_prunes_links_in_the_same_frame() {
    let (mut app, handle, view) = app_with_view();
    let entity = app.spawn_ui_node(view.label).unwrap();
    app.world_mut().entity_mut(entity).insert(Keep);
    let runs = layout_runs(&app);
    handle.reset_frame();

    // A user Update system removes the label's node. The Actions cleanup has
    // already run for this frame; the Ack cleanup must prune the link before
    // App::update() returns.
    app.add_systems(bevy_app::Update, move |mut ui: ResMut<UiRuntime>| {
        ui.remove_subtree(view.label).expect("label is alive");
    });
    app.update();

    assert_eq!(layout_runs(&app), runs + 1);
    assert!(app.world().get::<Keep>(entity).is_some(), "entity survives");
    assert!(
        app.world().get::<UiNodeRef>(entity).is_none(),
        "the stale link was pruned in the same frame by the Ack cleanup"
    );
    assert!(
        !app.world()
            .resource::<UiRuntime>()
            .tree()
            .is_alive(view.label)
    );
    let stats = committed_stats(&app);
    assert!(stats.layout_ran);
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 240, 240)]);
    assert_eq!(handle.log().begins, 1);
    assert_eq!(handle.log().ends, 1);
    assert!(app.world().resource::<UiStatus>().errors().is_empty());
}
