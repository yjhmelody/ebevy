//! Semantic action queue and action-tag lifecycle tests for the shared runtime.

use embedded_ui_core::{LayoutStyle, LogicalSize, NodeId, TreeError};
use embedded_ui_widgets::{ActionError, ActionId, Ui, UiAction, UiError, UiLimits};

fn tree() -> (Ui, NodeId, NodeId, NodeId) {
    let mut ui = Ui::new(LogicalSize::new(200.0, 120.0));
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0),
        )
        .unwrap();
    let a = ui.button(root, "A").unwrap();
    let b = ui.button(root, "B").unwrap();
    (ui, root, a, b)
}

#[test]
fn actions_are_fifo_and_drained_by_the_host() {
    let (mut ui, _root, a, b) = tree();
    ui.enqueue_action(UiAction::Click(a)).unwrap();
    ui.enqueue_action(UiAction::Click(b)).unwrap();
    ui.enqueue_action(UiAction::Click(a)).unwrap();
    assert_eq!(ui.pending_action_count(), 3);
    assert_eq!(
        ui.pending_actions().collect::<Vec<_>>(),
        vec![UiAction::Click(a), UiAction::Click(b), UiAction::Click(a),]
    );
    // Inspecting does not consume.
    assert_eq!(ui.pending_action_count(), 3);

    let drained = ui.take_actions();
    assert_eq!(
        drained,
        vec![UiAction::Click(a), UiAction::Click(b), UiAction::Click(a),]
    );
    assert_eq!(ui.pending_action_count(), 0);
    assert!(ui.take_actions().is_empty());
    assert_eq!(UiAction::Click(a).node(), a);
}

#[test]
fn the_queue_capacity_is_explicit_and_reported() {
    // The action queue shares the configured `max_events` budget with the
    // input event queue; here it is deliberately tiny.
    let limits = UiLimits {
        max_events: 4,
        ..UiLimits::default()
    };
    let mut ui = Ui::with_limits(LogicalSize::new(200.0, 120.0), limits);
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0),
        )
        .unwrap();
    let a = ui.button(root, "A").unwrap();
    assert_eq!(ui.max_events(), 4);
    for _ in 0..4 {
        ui.enqueue_action(UiAction::Click(a)).unwrap();
    }
    let error = ui.enqueue_action(UiAction::Click(a)).unwrap_err();
    assert!(matches!(
        error,
        UiError::Action(ActionError::QueueFull { capacity }) if capacity == 4
    ));
    assert_eq!(ui.pending_action_count(), 4);
    // Draining frees room again.
    assert_eq!(ui.take_actions().len(), 4);
    ui.enqueue_action(UiAction::Click(a)).unwrap();
    assert_eq!(ui.pending_action_count(), 1);
}

#[test]
fn enqueue_rejects_unknown_and_removed_nodes() {
    let (mut ui, root, a, _b) = tree();
    ui.remove_subtree(a).unwrap();
    let error = ui.enqueue_action(UiAction::Click(a)).unwrap_err();
    assert!(matches!(
        error,
        UiError::Tree(TreeError::UnknownNode(id)) if id == a
    ));
    assert_eq!(ui.pending_action_count(), 0);

    ui.remove_subtree(root).unwrap();
    let error = ui.enqueue_action(UiAction::Click(root)).unwrap_err();
    assert!(matches!(
        error,
        UiError::Tree(TreeError::UnknownNode(id)) if id == root
    ));
}

#[test]
fn action_tags_replace_clear_and_are_released_with_the_subtree() {
    let (mut ui, root, a, b) = tree();
    assert_eq!(ui.action_for(a), None);
    ui.set_action(a, ActionId(1)).unwrap();
    ui.set_action(a, ActionId(9)).unwrap();
    assert_eq!(ui.action_for(a), Some(ActionId(9)), "set_action replaces");
    ui.set_action(b, ActionId(2)).unwrap();

    // Removing one button releases its tag and purges its queued actions only.
    ui.enqueue_action(UiAction::Click(a)).unwrap();
    ui.enqueue_action(UiAction::Click(b)).unwrap();
    ui.remove_subtree(a).unwrap();
    assert_eq!(ui.action_for(a), None);
    assert_eq!(ui.action_for(b), Some(ActionId(2)));
    assert_eq!(
        ui.pending_actions().collect::<Vec<_>>(),
        vec![UiAction::Click(b)],
        "actions for the removed node are purged; others stay"
    );

    // Removing the root releases everything.
    ui.remove_subtree(root).unwrap();
    assert_eq!(ui.action_for(b), None);
    assert_eq!(ui.pending_action_count(), 0);
    assert!(matches!(
        ui.enqueue_action(UiAction::Click(b)).unwrap_err(),
        UiError::Tree(TreeError::UnknownNode(id)) if id == b
    ));
}

#[test]
fn clear_action_returns_the_previous_tag_and_stale_nodes_cannot_be_tagged() {
    let (mut ui, _root, a, _b) = tree();
    assert_eq!(ui.clear_action(a), None);
    ui.set_action(a, ActionId(5)).unwrap();
    assert_eq!(ui.clear_action(a), Some(ActionId(5)));
    assert_eq!(ui.action_for(a), None);

    ui.remove_subtree(a).unwrap();
    let error = ui.set_action(a, ActionId(6)).unwrap_err();
    assert!(matches!(
        error,
        UiError::Tree(TreeError::UnknownNode(id)) if id == a
    ));
}
