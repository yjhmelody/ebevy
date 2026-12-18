//! 0005 core input tests: queue bounds, hit testing, pointer capture and
//! ensure-layout-before-hit. Focus/keyboard lives in `focus.rs`, slider and
//! visual-state coverage in `slider.rs`.

mod support;

use embedded_ui_core::{Edges, LayoutStyle, LogicalPoint, LogicalSize, NodeId, PhysicalRect};
use embedded_ui_widgets::{
    ActionId, InputError, Key, PointerId, SliderSpec, Ui, UiAction, UiError, UiEvent, UiLimits,
};
use support::*;

/// Root column (200x120, 8px padding, 6px gap) with two buttons "A" and "B".
fn button_tree() -> (Ui, NodeId, NodeId, NodeId) {
    let mut ui = Ui::new(LogicalSize::new(200.0, 120.0));
    let root = ui.root(root_style()).unwrap();
    let a = ui.button(root, "A").unwrap();
    ui.set_action(a, ActionId(1)).unwrap();
    let b = ui.button(root, "B").unwrap();
    ui.set_action(b, ActionId(2)).unwrap();
    (ui, root, a, b)
}

fn center(ui: &mut Ui, node: NodeId) -> (f32, f32) {
    ui.ensure_layout().unwrap();
    let rect = ui.bounds(node).unwrap();
    (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5)
}

fn click_at(ui: &mut Ui, x: f32, y: f32) -> Vec<UiAction> {
    ui.enqueue_event(UiEvent::pointer_down(x, y)).unwrap();
    ui.enqueue_event(UiEvent::pointer_up(x, y)).unwrap();
    ui.process_events().unwrap();
    ui.take_actions()
}

#[test]
fn click_hits_the_topmost_button_and_misses_do_not_activate() {
    let (mut ui, _root, a, b) = button_tree();
    let (ax, ay) = center(&mut ui, a);
    let (bx, by) = center(&mut ui, b);
    assert_eq!(ui.layout_runs(), 1);

    let actions = click_at(&mut ui, ax, ay);
    assert_eq!(actions, vec![UiAction::Click(a)]);
    assert_eq!(ui.focused(), Some(a));
    assert_eq!(ui.captured(), None);
    assert_eq!(ui.hovered(), Some(a));
    assert_eq!(ui.layout_runs(), 1, "clicking does not relayout");

    let actions = click_at(&mut ui, bx, by);
    assert_eq!(actions, vec![UiAction::Click(b)]);
    assert_eq!(ui.focused(), Some(b));

    // Empty viewport area: no action, focus cleared, hover cleared.
    let actions = click_at(&mut ui, 190.0, 110.0);
    assert!(actions.is_empty());
    assert_eq!(ui.focused(), None);
    assert_eq!(ui.hovered(), None);
    assert_eq!(ui.captured(), None);

    // The right edge of a button is exclusive (half-open bounds).
    let a_bounds = ui.bounds(a).unwrap();
    let edge_x = a_bounds.right();
    let edge_y = a_bounds.y + a_bounds.height * 0.5;
    assert!(click_at(&mut ui, edge_x, edge_y).is_empty());
    assert_eq!(ui.focused(), None);

    // Outside the logical viewport is always a miss.
    assert!(click_at(&mut ui, 500.0, 10.0).is_empty());
    assert_eq!(ui.focused(), None);
    assert!(ui.pending_actions().next().is_none());
}

#[test]
fn press_captures_and_release_inside_activates_but_release_outside_cancels() {
    let (mut ui, _root, a, _b) = button_tree();
    let (ax, ay) = center(&mut ui, a);

    // Move first: hover is set without an action.
    ui.enqueue_event(UiEvent::pointer_move(ax, ay)).unwrap();
    let report = ui.process_events().unwrap();
    assert_eq!(report.events, 1);
    assert_eq!(report.hover, Some(a));
    assert_eq!(ui.hovered(), Some(a));
    assert!(ui.take_actions().is_empty());

    // Press: capture + focus + pressed, still no click.
    ui.enqueue_event(UiEvent::pointer_down(ax, ay)).unwrap();
    let report = ui.process_events().unwrap();
    assert_eq!(report.capture, Some(a));
    assert_eq!(report.focus, Some(a));
    assert_eq!(ui.captured(), Some(a));
    assert_eq!(ui.captured_by(), Some((PointerId::MOUSE, a)));
    assert!(ui.is_pressed(a));
    assert!(ui.take_actions().is_empty());

    // Move outside while captured: capture is kept, pressed visual turns off.
    ui.enqueue_event(UiEvent::pointer_move(150.0, 100.0))
        .unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.captured(), Some(a), "capture survives moving outside");
    assert!(!ui.is_pressed(a), "pressed visual follows the pointer");
    assert_eq!(ui.hovered(), None);

    // Move back in: pressed again.
    ui.enqueue_event(UiEvent::pointer_move(ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert!(ui.is_pressed(a));

    // Release inside: exactly one Click.
    ui.enqueue_event(UiEvent::pointer_up(ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.take_actions(), vec![UiAction::Click(a)]);
    assert_eq!(ui.captured(), None);
    assert!(!ui.is_pressed(a));

    // Press inside, leave, release outside: captured up is delivered but no
    // click (release must be inside the button).
    ui.enqueue_event(UiEvent::pointer_down(ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.captured(), Some(a));
    ui.enqueue_event(UiEvent::pointer_up(150.0, 100.0)).unwrap();
    ui.process_events().unwrap();
    assert!(ui.take_actions().is_empty());
    assert_eq!(ui.captured(), None);
    assert!(!ui.is_pressed(a));

    // A release without a preceding press never activates.
    ui.enqueue_event(UiEvent::pointer_up(ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert!(ui.take_actions().is_empty());
}

#[test]
fn pointers_do_not_cross_talk_while_a_capture_is_active() {
    let (mut ui, _root, a, b) = button_tree();
    let (ax, ay) = center(&mut ui, a);
    let (bx, by) = center(&mut ui, b);

    // A touch contact captures A.
    ui.enqueue_event(UiEvent::touch_start(7, ax, ay)).unwrap();
    let report = ui.process_events().unwrap();
    assert_eq!(report.capture, Some(a));
    assert_eq!(ui.captured_by(), Some((PointerId::touch(7), a)));
    assert_eq!(ui.captured_by().unwrap().0.0, 8, "touch id 7 maps to 8");

    // Another pointer's down/move/up is ignored while the capture is held.
    ui.enqueue_event(UiEvent::pointer_down(bx, by)).unwrap();
    ui.enqueue_event(UiEvent::pointer_move(bx, by)).unwrap();
    ui.enqueue_event(UiEvent::pointer_up(bx, by)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(
        ui.captured(),
        Some(a),
        "second pointer cannot steal capture"
    );
    assert!(ui.take_actions().is_empty());

    // The owning touch ends inside → Click.
    ui.enqueue_event(UiEvent::touch_end(7, ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.take_actions(), vec![UiAction::Click(a)]);
    assert_eq!(ui.captured(), None);

    // Touch cancel ends capture without a click.
    ui.enqueue_event(UiEvent::touch_start(1, ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.captured(), Some(a));
    ui.enqueue_event(UiEvent::touch_cancel(1)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.captured(), None);
    assert!(!ui.is_pressed(a));
    ui.enqueue_event(UiEvent::touch_end(1, ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert!(ui.take_actions().is_empty());
}

#[test]
fn touch_events_are_pointer_aliases() {
    let (mut ui, _root, a, _b) = button_tree();
    let (ax, ay) = center(&mut ui, a);
    let start = UiEvent::touch_start(3, ax, ay);
    assert_eq!(
        start,
        UiEvent::PointerDown {
            pointer: PointerId::touch(3),
            button: embedded_ui_widgets::PointerButton::Primary,
            position: LogicalPoint::new(ax, ay),
        }
    );
    assert_eq!(start.pointer_id(), Some(PointerId::touch(3)));
    assert_eq!(start.position(), Some(LogicalPoint::new(ax, ay)));
    assert!(start.is_spatial());

    ui.enqueue_event(start).unwrap();
    ui.enqueue_event(UiEvent::touch_move(3, ax + 2.0, ay))
        .unwrap();
    ui.enqueue_event(UiEvent::touch_end(3, ax + 2.0, ay))
        .unwrap();
    let report = ui.process_events().unwrap();
    assert_eq!(report.events, 3);
    assert_eq!(ui.take_actions(), vec![UiAction::Click(a)]);
}

#[test]
fn pointer_leave_and_cancel_cancel_capture_without_click() {
    let (mut ui, _root, a, _b) = button_tree();
    let (ax, ay) = center(&mut ui, a);

    ui.enqueue_event(UiEvent::pointer_move(ax, ay)).unwrap();
    ui.enqueue_event(UiEvent::pointer_down(ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.hovered(), Some(a));
    assert_eq!(ui.captured(), Some(a));

    // Leaving the surface: hover cleared, capture cancelled, no click on the
    // following up event.
    ui.enqueue_event(UiEvent::pointer_leave()).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.hovered(), None);
    assert_eq!(ui.captured(), None);
    assert!(!ui.is_pressed(a));
    ui.enqueue_event(UiEvent::pointer_up(ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert!(ui.take_actions().is_empty());
    assert_eq!(ui.hovered(), None, "up without capture does not hover");

    // Cancel behaves the same for an active capture.
    ui.enqueue_event(UiEvent::pointer_move(ax, ay)).unwrap();
    ui.enqueue_event(UiEvent::pointer_down(ax, ay)).unwrap();
    ui.process_events().unwrap();
    ui.enqueue_event(UiEvent::pointer_cancel()).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.captured(), None);
    assert_eq!(ui.hovered(), None);
    assert!(!ui.is_pressed(a));
    ui.enqueue_event(UiEvent::pointer_up(ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert!(ui.take_actions().is_empty());

    // Cancel with no capture never activates anything, but it still clears the
    // pointer hover (the runtime promise is "cancel clears hover").
    ui.enqueue_event(UiEvent::pointer_move(ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.hovered(), Some(a));
    ui.enqueue_event(UiEvent::pointer_cancel()).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.captured(), None);
    assert_eq!(ui.hovered(), None);
    assert!(ui.take_actions().is_empty());
}

#[test]
fn hover_follows_the_topmost_enabled_control_and_settles_paint_only() {
    let (ui, _root, a, b) = button_tree();
    let mut harness = Harness::new(ui);
    let (layout, damage, flushes) = harness.frame();
    assert!(layout);
    assert_eq!(damage, vec![PhysicalRect::new(0, 0, 200, 120)]);
    assert_eq!(flushes, damage);
    harness.ui.take_actions();
    let layout_runs = harness.ui.layout_runs();

    let (ax, ay) = center(&mut harness.ui, a);
    let (bx, by) = center(&mut harness.ui, b);
    let a_bounds = physical(&harness.ui, a);
    let b_bounds = physical(&harness.ui, b);

    let before = harness.rgb();
    harness
        .ui
        .enqueue_event(UiEvent::pointer_move(ax, ay))
        .unwrap();
    let report = harness.ui.process_events().unwrap();
    assert_eq!(report.hover, Some(a));
    assert!(!report.layout_ran);
    let (layout, damage, flushes) = harness.frame();
    assert!(!layout, "hover is paint-only");
    assert_eq!(harness.ui.layout_runs(), layout_runs);
    assert_eq!(damage, vec![a_bounds]);
    assert_eq!(flushes, damage);
    let changed = changed_pixels(&before, &harness.rgb(), 200, 120);
    assert!(!changed.is_empty(), "hover must change the button pixels");
    assert_changes_within(&changed, &damage);

    // Hover moves to B: A is repainted back to normal, B highlighted.
    let before = harness.rgb();
    harness
        .ui
        .enqueue_event(UiEvent::pointer_move(bx, by))
        .unwrap();
    harness.ui.process_events().unwrap();
    assert_eq!(harness.ui.hovered(), Some(b));
    let (layout, damage, _) = harness.frame();
    assert!(!layout);
    assert_eq!(harness.ui.layout_runs(), layout_runs);
    let changed = changed_pixels(&before, &harness.rgb(), 200, 120);
    assert!(!changed.is_empty());
    assert!(
        changed
            .iter()
            .any(|&(x, y)| a_bounds.contains(i32::from(x), i32::from(y))),
        "old hovered button must be repainted"
    );
    assert!(
        changed
            .iter()
            .any(|&(x, y)| b_bounds.contains(i32::from(x), i32::from(y))),
        "new hovered button must be repainted"
    );
    assert_changes_within(&changed, &damage);

    // Moving off both controls clears hover and damages only B.
    let before = harness.rgb();
    harness
        .ui
        .enqueue_event(UiEvent::pointer_move(190.0, 110.0))
        .unwrap();
    harness.ui.process_events().unwrap();
    assert_eq!(harness.ui.hovered(), None);
    let (layout, damage, _) = harness.frame();
    assert!(!layout);
    assert_eq!(damage, vec![b_bounds]);
    let changed = changed_pixels(&before, &harness.rgb(), 200, 120);
    assert_changes_within(&changed, &damage);

    // An idle next frame does no Surface work and no layout.
    let (layout, damage, flushes) = harness.frame();
    assert!(!layout);
    assert!(damage.is_empty());
    assert!(flushes.is_empty());
    assert_eq!(harness.surface.begins, 0);
    assert_eq!(harness.surface.ends, 0);
    assert_eq!(harness.ui.layout_runs(), layout_runs);
}

#[test]
fn disabled_controls_do_not_hover_focus_capture_or_activate() {
    let (mut ui, _root, a, b) = button_tree();
    let (ax, ay) = center(&mut ui, a);
    let (bx, by) = center(&mut ui, b);

    // Focus A first, then disable it: focus must not dangle.
    ui.focus_node(a).unwrap();
    assert_eq!(ui.focused(), Some(a));
    ui.set_disabled(a, true).unwrap();
    assert_eq!(ui.focused(), None);
    assert!(ui.is_disabled(a).unwrap());
    // The button stays alive and focusable once re-enabled.
    assert_eq!(ui.focus_order(), vec![b]);

    // Hover over the disabled control: no hover state.
    ui.enqueue_event(UiEvent::pointer_move(ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.hovered(), None);

    // Press/release on the disabled control: nothing happens, no capture.
    assert!(click_at(&mut ui, ax, ay).is_empty());
    assert_eq!(ui.focused(), None);
    assert_eq!(ui.captured(), None);
    assert!(!ui.is_pressed(a));

    // A request to focus a disabled control is a typed error.
    assert!(matches!(
        ui.focus_node(a),
        Err(UiError::Focus(
            embedded_ui_widgets::FocusError::NotFocusable(node)
        )) if node == a
    ));
    // Text/container nodes are not focusable either.
    let root = ui.tree().root().unwrap();
    assert!(matches!(
        ui.focus_node(root),
        Err(UiError::Focus(
            embedded_ui_widgets::FocusError::NotFocusable(node)
        )) if node == root
    ));

    // Enabling again restores hover/click.
    ui.set_disabled(a, false).unwrap();
    ui.enqueue_event(UiEvent::pointer_move(ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.hovered(), Some(a));
    assert_eq!(click_at(&mut ui, ax, ay), vec![UiAction::Click(a)]);
    assert_eq!(ui.focused(), Some(a));

    // Disabling mid-capture cancels the press without a click.
    ui.enqueue_event(UiEvent::pointer_down(bx, by)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.captured(), Some(b));
    ui.set_disabled(b, true).unwrap();
    assert_eq!(ui.captured(), None);
    assert!(!ui.is_pressed(b));
    ui.enqueue_event(UiEvent::pointer_up(bx, by)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.take_actions(), vec![]);

    // set_disabled is only for controls.
    assert!(matches!(
        ui.set_disabled(root, true),
        Err(UiError::WrongWidget { .. })
    ));
}

#[test]
fn deleting_a_control_clears_focus_hover_and_capture_and_later_events_are_noops() {
    let (mut ui, _root, a, b) = button_tree();
    let (ax, ay) = center(&mut ui, a);
    let (bx, by) = center(&mut ui, b);

    // Hover B, focus A, then press B to capture it.
    ui.enqueue_event(UiEvent::pointer_move(bx, by)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.hovered(), Some(b));
    ui.focus_node(a).unwrap();
    ui.enqueue_event(UiEvent::pointer_down(bx, by)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.captured(), Some(b));
    assert_eq!(ui.focused(), Some(b));

    // Removing the captured & focused node drops all state.
    ui.remove_subtree(b).unwrap();
    assert_eq!(ui.captured(), None);
    assert_eq!(ui.focused(), None);
    assert_eq!(ui.hovered(), None);
    assert!(!ui.is_pressed(b));
    assert_eq!(ui.focus_order(), vec![a]);

    // The release at the old point cannot activate the removed node.
    ui.enqueue_event(UiEvent::pointer_up(bx, by)).unwrap();
    ui.process_events().unwrap();
    assert!(ui.take_actions().is_empty());
    assert_eq!(ui.focused(), None);

    // Removing a hovered node clears hover as well.
    ui.enqueue_event(UiEvent::pointer_move(ax, ay)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.hovered(), Some(a));
    ui.remove_subtree(a).unwrap();
    assert_eq!(ui.hovered(), None);
    assert_eq!(ui.focused(), None);
}

#[test]
fn hidden_nodes_and_their_subtrees_are_not_hit_and_focus_is_cleared() {
    let mut ui = Ui::new(LogicalSize::new(200.0, 120.0));
    let root = ui.root(root_style()).unwrap();
    // A container holding a button: hiding the container hides the button.
    let group = ui.container(root, LayoutStyle::row().gap(4.0)).unwrap();
    let inner = ui.button(group, "Inner").unwrap();
    ui.ensure_layout().unwrap();
    let (ix, iy) = center(&mut ui, inner);
    ui.enqueue_event(UiEvent::pointer_move(ix, iy)).unwrap();
    ui.process_events().unwrap();
    assert_eq!(ui.hovered(), Some(inner));
    ui.focus_node(inner).unwrap();

    // Hiding the ancestor clears hover/focus for the whole subtree.
    ui.set_visible(group, false).unwrap();
    assert_eq!(ui.focused(), None);
    assert_eq!(ui.hovered(), None);
    assert_eq!(ui.focus_order(), Vec::<NodeId>::new());
    assert!(click_at(&mut ui, ix, iy).is_empty());

    // Showing it again restores hit testing and focusability, but not focus.
    ui.set_visible(group, true).unwrap();
    ui.ensure_layout().unwrap();
    let (ix, iy) = center(&mut ui, inner);
    assert_eq!(ui.hit_test(LogicalPoint::new(ix, iy)).unwrap(), Some(inner));
    assert_eq!(ui.focused(), None);
    assert_eq!(ui.focus_order(), vec![inner]);
    assert_eq!(click_at(&mut ui, ix, iy), vec![UiAction::Click(inner)]);
}

#[test]
fn overflowing_controls_are_hit_and_painted_outside_their_parent_but_not_outside_the_viewport() {
    // Root (200x120, no padding) → small parent container (40x20) → slider
    // (140x24) that overflows its parent. v0 has no ancestor clip, so paint
    // and hit testing must both use the slider's own bounds.
    let mut ui = Ui::new(LogicalSize::new(200.0, 120.0));
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0),
        )
        .unwrap();
    let parent = ui
        .container(root, LayoutStyle::row().width_px(40.0).height_px(20.0))
        .unwrap();
    let slider = ui
        .slider_styled(
            parent,
            LayoutStyle::row()
                .width_px(140.0)
                .height_px(24.0)
                .shrink(0.0),
            SliderSpec::new(0.0, 100.0, 0.0, 10.0),
        )
        .unwrap();
    let mut harness = Harness::new(ui);
    harness.frame();
    let parent_bounds = harness.ui.bounds(parent).unwrap();
    let slider_bounds = harness.ui.bounds(slider).unwrap();
    assert!(
        slider_bounds.right() > parent_bounds.right(),
        "the test needs a slider that overflows its parent: parent={parent_bounds:?} slider={slider_bounds:?}"
    );

    // A point outside the parent (x=100) but inside the slider and viewport
    // is painted (not background) and is a hit.
    let outside_parent = LogicalPoint::new(100.0, 10.0);
    assert!(
        slider_bounds.contains(outside_parent),
        "point must lie in the overflowing slider"
    );
    assert!(!parent_bounds.contains(outside_parent));
    let background = harness.ui.theme().background;
    assert_ne!(
        harness.target.rgb_at(100, 10),
        Some((background.r, background.g, background.b)),
        "the overflowing slider must be painted at (100,10)"
    );
    assert_eq!(
        harness.ui.hit_test(outside_parent).unwrap(),
        Some(slider),
        "hit testing matches paint: overflowing controls are hit outside the parent"
    );

    // Clicking the overflowing part drags the slider from its start.
    let mut actions = Vec::new();
    harness
        .ui
        .enqueue_event(UiEvent::pointer_down(outside_parent.x, outside_parent.y))
        .unwrap();
    harness
        .ui
        .enqueue_event(UiEvent::pointer_up(outside_parent.x, outside_parent.y))
        .unwrap();
    harness.ui.process_events().unwrap();
    actions.extend(harness.ui.take_actions());
    assert_eq!(actions.len(), 1, "one ValueChanged expected: {actions:?}");
    match actions[0] {
        UiAction::ValueChanged(node, value) => {
            assert_eq!(node, slider);
            assert!(
                value > 50.0,
                "mid-track click should set a value above 50, got {value}"
            );
        }
        other => panic!("expected ValueChanged, got {other:?}"),
    }
    assert_eq!(harness.ui.captured(), None);

    // Outside the viewport nothing is hit even if bounds would contain it.
    let outside_viewport = LogicalPoint::new(250.0, 10.0);
    assert!(!slider_bounds.contains(outside_viewport));
    assert_eq!(harness.ui.hit_test(outside_viewport).unwrap(), None);
    assert!(click_at(&mut harness.ui, 250.0, 10.0).is_empty());

    // A point inside the parent but below the slider (y=22) is not over the
    // slider (height 24 starts at y=0 — use a point below it instead).
    let below = LogicalPoint::new(20.0, 30.0);
    assert!(!slider_bounds.contains(below));
    assert_eq!(harness.ui.hit_test(below).unwrap(), None);
}

#[test]
fn hit_test_ensures_layout_before_using_geometry() {
    // A hidden spacer shifts the button; hit testing must run the pending
    // layout before matching, never test against stale bounds.
    let mut ui = Ui::new(LogicalSize::new(200.0, 60.0));
    let root = ui
        .root(
            LayoutStyle::row()
                .width_percent(100.0)
                .height_percent(100.0),
        )
        .unwrap();
    let spacer = ui
        .container(root, LayoutStyle::row().width_px(40.0).height_px(20.0))
        .unwrap();
    let button = ui.button(root, "Go").unwrap();
    ui.set_visible(spacer, false).unwrap();
    ui.ensure_layout().unwrap();
    let old_center = center(&mut ui, button);
    assert_eq!(ui.layout_runs(), 1);
    assert!(
        old_center.0 < 40.0,
        "button starts at the left when the spacer is hidden"
    );

    // Show the spacer: layout is now dirty and the button moves right.
    ui.set_visible(spacer, true).unwrap();
    let old_point = LogicalPoint::new(old_center.0, old_center.1);
    assert_eq!(
        ui.hit_test(old_point).unwrap(),
        None,
        "the old position must be re-tested against the fresh layout"
    );
    assert_eq!(ui.layout_runs(), 2, "hit_test ran ensure_layout once");
    let new_center = center(&mut ui, button);
    assert!(new_center.0 > 40.0);
    assert_eq!(
        ui.hit_test(LogicalPoint::new(new_center.0, new_center.1))
            .unwrap(),
        Some(button)
    );
    assert_eq!(
        ui.layout_runs(),
        2,
        "no extra layout for the cached-geometry hit"
    );

    // The same pending-layout guard applies to pointer events: enqueue at the
    // new center without syncing first, process_events must hit the button.
    ui.set_visible(spacer, false).unwrap();
    ui.set_visible(spacer, true).unwrap();
    ui.enqueue_event(UiEvent::pointer_down(new_center.0, new_center.1))
        .unwrap();
    ui.enqueue_event(UiEvent::pointer_up(new_center.0, new_center.1))
        .unwrap();
    let report = ui.process_events().unwrap();
    assert!(
        report.layout_ran,
        "process_events must run the pending layout before hit testing"
    );
    assert_eq!(ui.take_actions(), vec![UiAction::Click(button)]);
}

#[test]
fn a_layout_failure_blocks_spatial_dispatch_and_keeps_events_for_retry() {
    // A tree that has been laid out and then lost its root is layout-dirty
    // and layout fails before any event is dispatched.
    let mut ui = Ui::new(LogicalSize::new(100.0, 100.0));
    let root = ui.root(root_style()).unwrap();
    let _button = ui.button(root, "A").unwrap();
    ui.ensure_layout().unwrap();
    ui.remove_subtree(root).unwrap();
    ui.enqueue_event(UiEvent::pointer_down(10.0, 10.0)).unwrap();
    ui.enqueue_event(UiEvent::pointer_up(10.0, 10.0)).unwrap();
    ui.enqueue_event(UiEvent::key_down(Key::Tab)).unwrap();
    let error = ui.process_events().unwrap_err();
    assert!(
        matches!(error, UiError::Layout(_)),
        "expected a layout error, got {error:?}"
    );
    assert_eq!(
        ui.pending_event_count(),
        3,
        "failed layout consumes no event"
    );
    assert_eq!(ui.focused(), None);
    assert_eq!(ui.captured(), None);
    assert_eq!(ui.hovered(), None);
    assert_eq!(ui.pending_action_count(), 0);
    assert_eq!(ui.layout_runs(), 1, "the failed pass is not counted");

    // Once a root and a button exist the queued events are still there and
    // are dispatched against the fresh layout (Tab first, then the click at
    // (10,10), which lies inside the button at (8,8)-(52,40)).
    let root = ui.root(root_style()).unwrap();
    let button = ui.button(root, "A").unwrap();
    let report = ui.process_events().unwrap();
    assert!(report.layout_ran, "the retry ran the pending layout");
    assert_eq!(report.events, 3);
    assert_eq!(ui.take_actions(), vec![UiAction::Click(button)]);
    assert_eq!(ui.focused(), Some(button));
}

#[test]
fn event_queue_is_bounded_reports_errors_and_coalesces_moves_without_reordering_presses() {
    let limits = UiLimits {
        max_events: 4,
        ..UiLimits::default()
    };
    let mut ui = Ui::with_limits(LogicalSize::new(200.0, 120.0), limits);
    let root = ui.root(root_style()).unwrap();
    let a = ui.button(root, "A").unwrap();
    let (ax, ay) = center(&mut ui, a);
    assert_eq!(ui.max_events(), 4);
    assert_eq!(UiLimits::default().max_events, 32);

    // Consecutive moves for the same pointer coalesce; the newest sample wins.
    ui.enqueue_event(UiEvent::pointer_move(1.0, 1.0)).unwrap();
    ui.enqueue_event(UiEvent::pointer_move(2.0, 2.0)).unwrap();
    ui.enqueue_event(UiEvent::pointer_move(3.0, 3.0)).unwrap();
    assert_eq!(ui.pending_event_count(), 1);
    assert_eq!(
        ui.pending_events().collect::<Vec<_>>(),
        vec![UiEvent::pointer_move(3.0, 3.0)]
    );

    // A down/up pair on either side is never merged or reordered.
    ui.enqueue_event(UiEvent::pointer_down(ax, ay)).unwrap();
    ui.enqueue_event(UiEvent::pointer_up(ax, ay)).unwrap();
    assert_eq!(ui.pending_event_count(), 3);
    assert_eq!(
        ui.pending_events().collect::<Vec<_>>(),
        vec![
            UiEvent::pointer_move(3.0, 3.0),
            UiEvent::pointer_down(ax, ay),
            UiEvent::pointer_up(ax, ay),
        ]
    );

    // Fourth slot is free; a fifth distinct event hits the explicit limit.
    ui.enqueue_event(UiEvent::key_down(Key::Tab)).unwrap();
    assert_eq!(ui.pending_event_count(), 4);
    let error = ui.enqueue_event(UiEvent::key_down(Key::Tab)).unwrap_err();
    assert!(
        matches!(error, UiError::Input(InputError::QueueFull { capacity }) if capacity == 4),
        "got {error:?}"
    );
    assert_eq!(ui.pending_event_count(), 4, "rejected event is not queued");

    // Processing drains in order: the move hovers, down/up clicks, Tab focuses.
    let report = ui.process_events().unwrap();
    assert_eq!(report.events, 4);
    assert_eq!(report.actions_emitted, 1);
    assert_eq!(ui.take_actions(), vec![UiAction::Click(a)]);
    assert_eq!(ui.hovered(), Some(a));
    assert_eq!(ui.focused(), Some(a));

    // Moves for different pointers are not coalesced (mouse then touch).
    let mut ui = Ui::new(LogicalSize::new(100.0, 100.0));
    ui.enqueue_event(UiEvent::pointer_move(1.0, 1.0)).unwrap();
    ui.enqueue_event(UiEvent::touch_move(1, 2.0, 2.0)).unwrap();
    assert_eq!(ui.pending_event_count(), 2);
    ui.clear_events();
    assert_eq!(ui.pending_event_count(), 0);
}

#[test]
fn scaled_surfaces_take_logical_event_coordinates_and_emit_physical_damage() {
    // Logical viewport 100x60 at scale 2 → 200x120 physical pixels.
    let mut ui = Ui::with_scale(LogicalSize::new(100.0, 60.0), 2.0);
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0)
                .padding(Edges::all(4.0)),
        )
        .unwrap();
    let button = ui.button(root, "Go").unwrap();
    let mut harness = Harness::new(ui);
    assert_eq!(
        harness.ui.physical_size(),
        embedded_ui_core::PhysicalSize::new(200, 120)
    );
    let (layout, damage, _) = harness.frame();
    assert!(layout);
    assert_eq!(damage, vec![PhysicalRect::new(0, 0, 200, 120)]);
    let logical = harness.ui.bounds(button).unwrap();
    let physical_rect = physical(&harness.ui, button);
    assert_eq!(physical_rect.x, (logical.x * 2.0) as i32);
    assert_eq!(physical_rect.width, (logical.width * 2.0) as u16);

    // A logical point inside the button hits even though its raw numbers are
    // half of the physical pixels (proving no second scale is applied).
    let cx = logical.x + logical.width * 0.5;
    let cy = logical.y + logical.height * 0.5;
    assert_eq!(
        harness.ui.hit_test(LogicalPoint::new(cx, cy)).unwrap(),
        Some(button)
    );
    // The same raw numbers interpreted as physical pixels would be a miss
    // here: logical x=logical.right()+1 is outside the button.
    let just_outside = LogicalPoint::new(logical.right() + 1.0, cy);
    assert_eq!(harness.ui.hit_test(just_outside).unwrap(), None);

    // Click with logical coordinates → click + physical damage only.
    harness
        .ui
        .enqueue_event(UiEvent::pointer_down(cx, cy))
        .unwrap();
    harness
        .ui
        .enqueue_event(UiEvent::pointer_up(cx, cy))
        .unwrap();
    harness.ui.process_events().unwrap();
    assert_eq!(harness.ui.take_actions(), vec![UiAction::Click(button)]);
    let (layout, damage, flushes) = harness.frame();
    assert!(!layout);
    assert_eq!(damage, vec![physical_rect]);
    assert_eq!(flushes, vec![physical_rect]);
    assert_eq!(
        harness.ui.layout_runs(),
        1,
        "hit testing uses cached geometry; no relayout at scale 2"
    );

    // Clicking with coordinates that would only be inside if they were
    // physical pixels misses (logical x = physical x = 2x logical center).
    assert!(
        click_at(&mut harness.ui, cx * 2.0, cy * 2.0).is_empty(),
        "event coordinates are logical, not physical"
    );
}
