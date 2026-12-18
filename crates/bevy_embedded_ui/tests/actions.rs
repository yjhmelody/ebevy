//! Semantic action path: runtime queue → Bevy observer events / messages,
//! action tags, ordering, queue bounds and stale actions.

mod support;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_embedded_ui::{
    ActionError, ActionId, AppUiExt, EmbeddedUiPlugin, LogicalSize, PixelFormat, UiAction,
    UiActionEvent, UiActionMessage, UiBridgeError, UiErrorKind, UiLimits, UiRuntime, UiStatus,
};
use embedded_ui_core::TreeError;
use support::*;

#[derive(Resource, Default)]
struct Observed(Vec<UiActionEvent>);

#[derive(Resource, Default)]
struct Buffered(Vec<UiActionMessage>);

#[derive(Resource, Default)]
struct Seen(Vec<UiActionEvent>);

fn read_messages(mut reader: MessageReader<UiActionMessage>, mut buffered: ResMut<Buffered>) {
    for message in reader.read() {
        buffered.0.push(*message);
    }
}

fn build_app() -> (App, SharedHandle, TestView) {
    build_app_with_limits(UiLimits::default())
}

fn build_app_with_limits(limits: UiLimits) -> (App, SharedHandle, TestView) {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    app.init_resource::<Observed>();
    app.init_resource::<Buffered>();
    app.add_plugins(EmbeddedUiPlugin::deferred(info).with_limits(limits));
    let view = app.ui(test_view).unwrap();
    app.insert_ui_surface(surface).unwrap();
    app.add_observer(|event: On<UiActionEvent>, mut observed: ResMut<Observed>| {
        observed.0.push(*event);
    });
    app.add_systems(Update, read_messages);
    app.update(); // initial frame
    (app, handle, view)
}

#[test]
fn click_action_is_triggered_as_an_observer_event_and_a_buffered_message() {
    let (mut app, _handle, view) = build_app();

    app.enqueue_ui_action(UiAction::Click(view.button)).unwrap();
    assert_eq!(
        app.world().resource::<UiRuntime>().pending_action_count(),
        1
    );
    app.update();

    let expected = UiActionEvent {
        action: UiAction::Click(view.button),
        tag: Some(ActionId(7)), // test_view's button_with_action("Refresh", ActionId(7))
    };
    assert_eq!(app.world().resource::<Observed>().0, vec![expected]);
    assert_eq!(
        app.world().resource::<Buffered>().0,
        vec![UiActionMessage {
            action: UiAction::Click(view.button),
            tag: Some(ActionId(7)),
        }]
    );
    assert_eq!(
        app.world().resource::<UiRuntime>().pending_action_count(),
        0
    );
    assert!(app.world().resource::<UiStatus>().errors().is_empty());

    // Nothing left: the next frame is idle and does not re-deliver.
    app.update();
    assert_eq!(app.world().resource::<Observed>().0.len(), 1);
    assert_eq!(app.world().resource::<Buffered>().0.len(), 1);
}

#[test]
fn tag_is_none_for_a_node_without_a_registered_action() {
    let (mut app, _handle, view) = build_app();
    app.enqueue_ui_action(UiAction::Click(view.label)).unwrap();
    app.update();
    let observed = &app.world().resource::<Observed>().0;
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].action, UiAction::Click(view.label));
    assert_eq!(observed[0].tag, None);
}

#[test]
fn order_and_duplicates_are_preserved() {
    let (mut app, _handle, view) = build_app();
    let actions = [
        UiAction::Click(view.button),
        UiAction::Click(view.label),
        UiAction::Click(view.button),
        UiAction::Click(view.button),
    ];
    for action in actions {
        app.enqueue_ui_action(action).unwrap();
    }
    app.update();
    let observed = &app.world().resource::<Observed>().0;
    assert_eq!(
        observed
            .iter()
            .map(|event| event.action)
            .collect::<Vec<_>>(),
        actions
    );
    assert_eq!(
        observed.iter().map(|event| event.tag).collect::<Vec<_>>(),
        vec![
            Some(ActionId(7)),
            None,
            Some(ActionId(7)),
            Some(ActionId(7))
        ]
    );
    let buffered = &app.world().resource::<Buffered>().0;
    assert_eq!(
        buffered
            .iter()
            .map(|message| message.action)
            .collect::<Vec<_>>(),
        actions
    );
}

#[test]
fn an_observer_state_change_is_seen_by_bind_in_the_same_frame() {
    #[derive(Resource)]
    struct Reading {
        text: String,
    }

    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, _handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    app.insert_resource(Reading {
        text: "25.3 C".into(),
    });
    app.init_resource::<Observed>();
    app.add_plugins(EmbeddedUiPlugin::deferred(info));
    let view = app.ui(test_view).unwrap();
    app.bind_text_resource::<Reading, _>(view.label, |r| r.text.clone())
        .unwrap();
    app.insert_ui_surface(surface).unwrap();
    let button = view.button;
    app.add_observer(
        move |event: On<UiActionEvent>,
              mut reading: ResMut<Reading>,
              mut observed: ResMut<Observed>| {
            observed.0.push(*event);
            if event.action == UiAction::Click(button) {
                reading.text = "26.8 C".into();
            }
        },
    );
    app.update();
    let runs = layout_runs(&app);
    let label = physical_bounds(&app, view.label);

    app.enqueue_ui_action(UiAction::Click(view.button)).unwrap();
    app.update();

    // The observer ran in the PreUpdate Actions stage; the resource change it
    // made reached Bind in the same frame: same-size text → paint-only damage.
    assert_eq!(widget_text(&app, view.label), "26.8 C");
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![label]);
    assert_eq!(layout_runs(&app), runs);
    assert_eq!(app.world().resource::<Observed>().0.len(), 1);
}

#[test]
fn actions_enqueued_by_an_observer_wait_for_the_next_frame() {
    #[derive(Resource, Default)]
    struct FollowUp(bool);

    let (mut app, _handle, view) = build_app();
    app.init_resource::<FollowUp>();
    let button = view.button;
    app.add_observer(
        move |event: On<UiActionEvent>,
              mut follow_up: ResMut<FollowUp>,
              mut ui: ResMut<UiRuntime>,
              mut observed: ResMut<Observed>| {
            observed.0.push(*event);
            if !follow_up.0 {
                follow_up.0 = true;
                ui.enqueue_action(UiAction::Click(button))
                    .expect("queue has room");
            }
        },
    );
    // The generic observer added by build_app also records into Observed, so
    // count events from a dedicated resource instead.
    app.init_resource::<Seen>();
    app.add_observer(|event: On<UiActionEvent>, mut seen: ResMut<Seen>| {
        seen.0.push(*event);
    });

    app.enqueue_ui_action(UiAction::Click(view.button)).unwrap();
    app.update();
    assert_eq!(
        app.world().resource::<Seen>().0.len(),
        1,
        "the follow-up action is not dispatched in the same frame"
    );
    assert_eq!(
        app.world().resource::<UiRuntime>().pending_action_count(),
        1
    );

    app.update();
    assert_eq!(
        app.world().resource::<Seen>().0.len(),
        2,
        "the follow-up action is dispatched next frame"
    );
    assert_eq!(
        app.world().resource::<UiRuntime>().pending_action_count(),
        0
    );

    app.update();
    assert_eq!(app.world().resource::<Seen>().0.len(), 2);
}

#[test]
fn queue_is_bounded_and_reports_a_typed_error() {
    // The action queue uses the same configured `max_events` budget as the
    // input event queue.
    let (mut app, _handle, view) = build_app_with_limits(UiLimits {
        max_events: 4,
        ..UiLimits::default()
    });
    for _ in 0..4 {
        app.enqueue_ui_action(UiAction::Click(view.button)).unwrap();
    }
    let error = app
        .enqueue_ui_action(UiAction::Click(view.button))
        .unwrap_err();
    assert!(
        matches!(
            error,
            UiBridgeError::Runtime(UiErrorKind::Action(ActionError::QueueFull { capacity }))
                if capacity == 4
        ),
        "got {error:?}"
    );
    assert_eq!(
        app.world().resource::<UiRuntime>().pending_action_count(),
        4,
        "the rejected action was not enqueued"
    );
    app.update();
    assert_eq!(app.world().resource::<Observed>().0.len(), 4);
    assert_eq!(
        app.world().resource::<UiRuntime>().pending_action_count(),
        0
    );
}

#[test]
fn enqueue_rejects_a_removed_node_with_a_typed_error() {
    let (mut app, _handle, view) = build_app();
    app.world_mut()
        .resource_mut::<UiRuntime>()
        .remove_subtree(view.button)
        .unwrap();
    let error = app
        .enqueue_ui_action(UiAction::Click(view.button))
        .unwrap_err();
    assert!(
        matches!(
            error,
            UiBridgeError::Runtime(UiErrorKind::Tree(TreeError::UnknownNode(id))) if id == view.button
        ),
        "got {error:?}"
    );
    assert_eq!(
        app.world().resource::<UiRuntime>().pending_action_count(),
        0
    );
}

#[test]
fn action_drained_after_an_observer_removed_its_node_is_a_typed_stale_report() {
    let (mut app, _handle, view) = build_app();
    // When the button's action is observed, remove the label. The label's
    // queued action is then stale by the time the dispatcher reaches it.
    let (button, label) = (view.button, view.label);
    app.add_observer(move |event: On<UiActionEvent>, mut ui: ResMut<UiRuntime>| {
        if event.action == UiAction::Click(button) {
            ui.remove_subtree(label).expect("label is alive");
        }
    });
    app.enqueue_ui_action(UiAction::Click(view.button)).unwrap();
    app.enqueue_ui_action(UiAction::Click(view.label)).unwrap();
    app.update();

    // Only the button's action reached observers.
    let observed = &app.world().resource::<Observed>().0;
    assert_eq!(
        observed
            .iter()
            .map(|event| event.action)
            .collect::<Vec<_>>(),
        vec![UiAction::Click(view.button)]
    );
    let status = app.world().resource::<UiStatus>();
    assert!(
        status
            .errors()
            .iter()
            .any(|error| matches!(error, UiBridgeError::StaleAction { action } if *action == UiAction::Click(view.label))),
        "got {:?}",
        status.errors()
    );
    assert_eq!(
        app.world().resource::<UiRuntime>().pending_action_count(),
        0
    );
    assert!(
        !app.world()
            .resource::<UiRuntime>()
            .tree()
            .is_alive(view.label)
    );
}

#[test]
fn set_action_replaces_the_tag_and_builder_action_helper_attaches_it() {
    let (mut app, _handle, view) = build_app();
    {
        let mut ui = app.world_mut().resource_mut::<UiRuntime>();
        assert_eq!(ui.action_for(view.button), Some(ActionId(7)));
        ui.set_action(view.button, ActionId(42)).unwrap();
        assert_eq!(ui.action_for(view.button), Some(ActionId(42)));
        assert_eq!(ui.clear_action(view.button), Some(ActionId(42)));
        assert_eq!(ui.action_for(view.button), None);
        // A stale node cannot receive a tag.
        ui.remove_subtree(view.label).unwrap();
        assert!(matches!(
            ui.set_action(view.label, ActionId(1)),
            Err(bevy_embedded_ui::UiError::Tree(TreeError::UnknownNode(id))) if id == view.label
        ));
    }
    app.enqueue_ui_action(UiAction::Click(view.button)).unwrap();
    app.update();
    assert_eq!(app.world().resource::<Observed>().0[0].tag, None);
}
