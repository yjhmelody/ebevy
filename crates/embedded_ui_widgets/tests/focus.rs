//! 0005 focus tests: tab order, directional navigation, Enter/Space,
//! deletion/hide/disable fallback, and paint-only focus rings.

mod support;

use embedded_ui_core::{LayoutStyle, LogicalPoint, LogicalSize, NodeId, PhysicalRect, TreeError};
use embedded_ui_widgets::{
    FocusError, Key, KeyModifiers, NavigationDirection, Ui, UiAction, UiError, UiEvent,
};
use support::*;

struct Grid {
    ui: Ui,
    row1: NodeId,
    row2: NodeId,
    a: NodeId,
    b: NodeId,
    c: NodeId,
    d: NodeId,
}

/// 2x2 grid of buttons in a 200x160 viewport:
/// A (top-left), B (top-right), C (bottom-left), D (bottom-right).
fn grid() -> Grid {
    let mut ui = Ui::new(LogicalSize::new(200.0, 160.0));
    let root = ui.root(root_style()).unwrap();
    let row1 = ui.container(root, LayoutStyle::row().gap(6.0)).unwrap();
    let a = ui.button(row1, "A").unwrap();
    let b = ui.button(row1, "B").unwrap();
    let row2 = ui.container(root, LayoutStyle::row().gap(6.0)).unwrap();
    let c = ui.button(row2, "C").unwrap();
    let d = ui.button(row2, "D").unwrap();
    Grid {
        ui,
        row1,
        row2,
        a,
        b,
        c,
        d,
    }
}

fn key(g: &mut Grid, event: UiEvent) -> Vec<UiAction> {
    g.ui.enqueue_event(event).unwrap();
    g.ui.process_events().unwrap();
    g.ui.take_actions()
}

#[test]
fn tab_and_shift_tab_follow_tree_order_wrap_and_skip_disabled_or_hidden_controls() {
    let mut g = grid();
    assert_eq!(g.ui.focus_order(), vec![g.a, g.b, g.c, g.d]);
    assert_eq!(g.ui.focused(), None);

    // Tab from the neutral state focuses the first control.
    assert_eq!(g.ui.focus_next(), Some(g.a));
    assert_eq!(g.ui.focus_next(), Some(g.b));
    assert_eq!(g.ui.focus_next(), Some(g.c));
    assert_eq!(g.ui.focus_next(), Some(g.d));
    assert_eq!(g.ui.focus_next(), Some(g.a), "Tab wraps to the first");
    assert_eq!(g.ui.focus_previous(), Some(g.d), "Shift+Tab wraps backward");
    assert_eq!(g.ui.focus_previous(), Some(g.c));
    assert_eq!(g.ui.focus_previous(), Some(g.b));
    assert_eq!(g.ui.focus_previous(), Some(g.a));

    // Shift+Tab from the neutral state starts at the last focusable node.
    g.ui.clear_focus();
    assert_eq!(g.ui.focus_previous(), Some(g.d));

    // Tabbing via events is the same order; Shift is the only modifier that
    // changes direction.
    g.ui.clear_focus();
    key(&mut g, UiEvent::key_down(Key::Tab));
    assert_eq!(g.ui.focused(), Some(g.a));
    key(
        &mut g,
        UiEvent::key_down_with(Key::Tab, KeyModifiers::SHIFT, false),
    );
    assert_eq!(g.ui.focused(), Some(g.d));

    // Auto-repeat does not cycle focus.
    key(
        &mut g,
        UiEvent::key_down_with(Key::Tab, KeyModifiers::NONE, true),
    );
    assert_eq!(g.ui.focused(), Some(g.d));

    // Disabled controls leave the tab order; focus never lands on them.
    g.ui.set_disabled(g.b, true).unwrap();
    assert_eq!(g.ui.focus_order(), vec![g.a, g.c, g.d]);
    g.ui.clear_focus();
    let mut visited = Vec::new();
    for _ in 0..4 {
        visited.push(g.ui.focus_next().unwrap());
    }
    assert_eq!(visited, vec![g.a, g.c, g.d, g.a]);

    // Hiding an ancestor removes its whole subtree from the tab order.
    g.ui.set_disabled(g.b, false).unwrap();
    g.ui.focus_node(g.a).unwrap();
    g.ui.set_visible(g.row1, false).unwrap();
    assert_eq!(
        g.ui.focused(),
        None,
        "hiding the focused node's ancestor clears focus"
    );
    assert_eq!(g.ui.focus_order(), vec![g.c, g.d]);
    assert_eq!(g.ui.focus_next(), Some(g.c));
    assert_eq!(g.ui.focus_previous(), Some(g.d));

    // With nothing focusable, Tab clears focus and returns None.
    g.ui.set_visible(g.row2, false).unwrap();
    assert!(g.ui.focus_order().is_empty());
    assert_eq!(g.ui.focus_next(), None);
    assert_eq!(g.ui.focused(), None);
    assert_eq!(g.ui.focus_previous(), None);
}

#[test]
fn directional_navigation_uses_cached_geometry_skips_disabled_and_does_not_wrap() {
    let mut g = grid();
    g.ui.ensure_layout().unwrap();
    let runs = g.ui.layout_runs();
    assert_eq!(runs, 1);
    g.ui.focus_node(g.a).unwrap();

    // Right → B, Down → D, Left → C, Up → A. Each step uses cached bounds;
    // no layout pass runs for focus navigation.
    assert_eq!(
        g.ui.focus_direction(NavigationDirection::Right).unwrap(),
        Some(g.b)
    );
    assert_eq!(
        g.ui.focus_direction(NavigationDirection::Down).unwrap(),
        Some(g.d)
    );
    assert_eq!(
        g.ui.focus_direction(NavigationDirection::Left).unwrap(),
        Some(g.c)
    );
    assert_eq!(
        g.ui.focus_direction(NavigationDirection::Up).unwrap(),
        Some(g.a)
    );
    assert_eq!(g.ui.layout_runs(), runs, "direction nav never relayouts");

    // No candidate in a direction: focus stays put (no wrap).
    assert_eq!(
        g.ui.focus_direction(NavigationDirection::Left).unwrap(),
        Some(g.a)
    );
    assert_eq!(
        g.ui.focus_direction(NavigationDirection::Up).unwrap(),
        Some(g.a)
    );
    g.ui.focus_node(g.d).unwrap();
    assert_eq!(
        g.ui.focus_direction(NavigationDirection::Right).unwrap(),
        Some(g.d)
    );
    assert_eq!(
        g.ui.focus_direction(NavigationDirection::Down).unwrap(),
        Some(g.d)
    );
    assert_eq!(g.ui.layout_runs(), runs);

    // Arrow keys drive the same navigation (and also work from no focus).
    g.ui.clear_focus();
    key(&mut g, UiEvent::key_down(Key::ArrowRight));
    assert_eq!(
        g.ui.focused(),
        Some(g.a),
        "arrows from neutral focus the first"
    );
    key(&mut g, UiEvent::key_down(Key::ArrowRight));
    assert_eq!(g.ui.focused(), Some(g.b));
    key(&mut g, UiEvent::key_down(Key::ArrowDown));
    assert_eq!(g.ui.focused(), Some(g.d));
    // Auto-repeat does not navigate focus.
    key(
        &mut g,
        UiEvent::key_down_with(Key::ArrowLeft, KeyModifiers::NONE, true),
    );
    assert_eq!(g.ui.focused(), Some(g.d));

    // Disabled B is skipped by spatial navigation: Right from A reaches D.
    g.ui.set_disabled(g.b, true).unwrap();
    g.ui.focus_node(g.a).unwrap();
    key(&mut g, UiEvent::key_down(Key::ArrowRight));
    assert_eq!(g.ui.focused(), Some(g.d));
    // Up from D: C is on the same row (primary axis distance 0, not strictly
    // above), so the only candidate in the upward half-plane is A (up-left).
    key(&mut g, UiEvent::key_down(Key::ArrowUp));
    assert_eq!(g.ui.focused(), Some(g.a));

    // A pending layout is ensured before navigation. Hiding B and pressing
    // Right from A uses the newly laid-out geometry (and C's row is still
    // below A, D is still to the right of A).
    g.ui.set_disabled(g.b, false).unwrap();
    g.ui.set_visible(g.b, false).unwrap();
    g.ui.focus_node(g.a).unwrap();
    let report = {
        g.ui.enqueue_event(UiEvent::key_down(Key::ArrowRight))
            .unwrap();
        g.ui.process_events().unwrap()
    };
    assert!(
        report.layout_ran,
        "direction nav ensures layout before using bounds"
    );
    assert_eq!(g.ui.focused(), Some(g.d));
}

#[test]
fn enter_and_space_activate_the_focused_button_exactly_once_per_press() {
    let mut g = grid();
    g.ui.ensure_layout().unwrap();
    let mut harness = Harness::new(core::mem::replace(
        &mut g.ui,
        Ui::new(LogicalSize::new(1.0, 1.0)),
    ));
    harness.frame();
    harness.ui.focus_node(g.b).unwrap();

    // Enter down activates once and shows the pressed visual until key up.
    harness
        .ui
        .enqueue_event(UiEvent::key_down(Key::Enter))
        .unwrap();
    harness.ui.process_events().unwrap();
    assert_eq!(harness.ui.take_actions(), vec![UiAction::Click(g.b)]);
    assert!(harness.ui.is_pressed(g.b), "keyboard press is visible");
    let b_bounds = physical(&harness.ui, g.b);
    let (layout, damage, _) = harness.frame();
    assert!(!layout);
    assert_eq!(damage, vec![b_bounds]);

    // Auto-repeat while held does not emit more clicks.
    harness
        .ui
        .enqueue_event(UiEvent::key_down_with(Key::Enter, KeyModifiers::NONE, true))
        .unwrap();
    harness.ui.process_events().unwrap();
    assert!(harness.ui.take_actions().is_empty());

    // Key up releases the pressed visual without an action.
    harness
        .ui
        .enqueue_event(UiEvent::key_up(Key::Enter))
        .unwrap();
    harness.ui.process_events().unwrap();
    assert!(!harness.ui.is_pressed(g.b));
    assert!(harness.ui.take_actions().is_empty());
    let (layout, damage, _) = harness.frame();
    assert!(!layout);
    assert_eq!(damage, vec![b_bounds]);

    // Space behaves the same.
    harness
        .ui
        .enqueue_event(UiEvent::key_down(Key::Space))
        .unwrap();
    harness.ui.process_events().unwrap();
    assert_eq!(harness.ui.take_actions(), vec![UiAction::Click(g.b)]);
    assert!(harness.ui.is_pressed(g.b));
    harness
        .ui
        .enqueue_event(UiEvent::key_up(Key::Space))
        .unwrap();
    harness.ui.process_events().unwrap();
    assert!(!harness.ui.is_pressed(g.b));

    // Enter/Space with no focus do nothing.
    harness.ui.clear_focus();
    harness
        .ui
        .enqueue_event(UiEvent::key_down(Key::Enter))
        .unwrap();
    harness
        .ui
        .enqueue_event(UiEvent::key_down(Key::Space))
        .unwrap();
    harness.ui.process_events().unwrap();
    assert!(harness.ui.take_actions().is_empty());

    // Escape clears focus. Focus change also releases a held keyboard press.
    harness.ui.focus_node(g.a).unwrap();
    harness
        .ui
        .enqueue_event(UiEvent::key_down(Key::Enter))
        .unwrap();
    harness.ui.process_events().unwrap();
    assert_eq!(harness.ui.take_actions(), vec![UiAction::Click(g.a)]);
    assert!(harness.ui.is_pressed(g.a));
    harness
        .ui
        .enqueue_event(UiEvent::key_down(Key::Escape))
        .unwrap();
    harness.ui.process_events().unwrap();
    assert_eq!(harness.ui.focused(), None);
    assert!(!harness.ui.is_pressed(g.a));
}

#[test]
fn focus_never_dangles_and_navigation_restarts_from_the_ends() {
    // Deleting the focused node clears focus; Tab starts at the first node and
    // Shift+Tab at the last.
    let mut g = grid();
    g.ui.ensure_layout().unwrap();
    g.ui.focus_node(g.b).unwrap();
    g.ui.remove_subtree(g.b).unwrap();
    assert_eq!(g.ui.focused(), None);
    assert_eq!(g.ui.focus_order(), vec![g.a, g.c, g.d]);
    assert_eq!(g.ui.focus_next(), Some(g.a));
    g.ui.clear_focus();
    assert_eq!(g.ui.focus_previous(), Some(g.d));

    // Deleting an ancestor of the focused node also clears focus.
    let mut g = grid();
    g.ui.ensure_layout().unwrap();
    g.ui.focus_node(g.c).unwrap();
    g.ui.remove_subtree(g.row2).unwrap();
    assert_eq!(g.ui.focused(), None);
    assert_eq!(g.ui.focus_order(), vec![g.a, g.b]);

    // Hiding and disabling the focused node clear focus.
    let mut g = grid();
    g.ui.ensure_layout().unwrap();
    g.ui.focus_node(g.c).unwrap();
    g.ui.set_visible(g.c, false).unwrap();
    assert_eq!(g.ui.focused(), None);
    assert_eq!(g.ui.focus_order(), vec![g.a, g.b, g.d]);
    g.ui.set_visible(g.c, true).unwrap();
    g.ui.ensure_layout().unwrap();
    g.ui.focus_node(g.c).unwrap();
    g.ui.set_disabled(g.c, true).unwrap();
    assert_eq!(g.ui.focused(), None);
    assert_eq!(g.ui.focus_order(), vec![g.a, g.b, g.d]);

    // Stale and non-focusable programmatic focus requests are typed errors.
    assert!(matches!(g.ui.focus_node(g.d), Ok(())));
    g.ui.remove_subtree(g.d).unwrap();
    assert_eq!(g.ui.focused(), None);
    assert!(matches!(
        g.ui.focus_node(g.d),
        Err(UiError::Tree(TreeError::UnknownNode(node))) if node == g.d
    ));
    assert!(matches!(
        g.ui.focus_node(g.row1),
        Err(UiError::Focus(FocusError::NotFocusable(node))) if node == g.row1
    ));
    assert_eq!(g.ui.focus_order(), vec![g.a, g.b]);
}

#[test]
fn focus_ring_changes_are_paint_only_and_damage_only_the_affected_buttons() {
    let mut g = grid();
    let mut harness = Harness::new(core::mem::replace(
        &mut g.ui,
        Ui::new(LogicalSize::new(1.0, 1.0)),
    ));
    let (layout, damage, _) = harness.frame();
    assert!(layout);
    assert_eq!(damage, vec![PhysicalRect::new(0, 0, 200, 160)]);
    let runs = harness.ui.layout_runs();
    let a_bounds = physical(&harness.ui, g.a);
    let b_bounds = physical(&harness.ui, g.b);
    let ring = harness.ui.theme().focus_ring;
    let ring_rgb = Some((ring.r, ring.g, ring.b));
    assert_ne!(
        harness.target.rgb_at(a_bounds.x as u16, a_bounds.y as u16),
        ring_rgb,
        "unfocused button has no focus ring"
    );
    let before = harness.rgb();

    // Tab focuses A: only A's bounds are damaged, nothing relayouts.
    harness
        .ui
        .enqueue_event(UiEvent::key_down(Key::Tab))
        .unwrap();
    harness.ui.process_events().unwrap();
    assert_eq!(harness.ui.focused(), Some(g.a));
    let (layout, damage, flushes) = harness.frame();
    assert!(!layout, "focus ring is a paint-only change");
    assert_eq!(harness.ui.layout_runs(), runs);
    assert_eq!(damage, vec![a_bounds]);
    assert_eq!(flushes, vec![a_bounds]);
    let changed = changed_pixels(&before, &harness.rgb(), 200, 160);
    assert!(!changed.is_empty());
    assert_changes_within(&changed, &damage);
    assert_eq!(
        harness.target.rgb_at(a_bounds.x as u16, a_bounds.y as u16),
        ring_rgb,
        "focused button draws the ring inside its own bounds"
    );
    let focused_pixels = harness.rgb();

    // Tab moves focus to B: both the old and new ring areas are repainted.
    harness
        .ui
        .enqueue_event(UiEvent::key_down(Key::Tab))
        .unwrap();
    harness.ui.process_events().unwrap();
    assert_eq!(harness.ui.focused(), Some(g.b));
    let (layout, damage, flushes) = harness.frame();
    assert!(!layout);
    assert_eq!(harness.ui.layout_runs(), runs);
    assert_eq!(damage.len(), 2, "old and new focused bounds: {damage:?}");
    assert!(damage.contains(&a_bounds));
    assert!(damage.contains(&b_bounds));
    assert_eq!(flushes, damage);
    let changed = changed_pixels(&focused_pixels, &harness.rgb(), 200, 160);
    assert!(!changed.is_empty());
    assert_changes_within(&changed, &damage);
    assert_ne!(
        harness.target.rgb_at(a_bounds.x as u16, a_bounds.y as u16),
        ring_rgb,
        "the old focus ring is erased"
    );
    assert_eq!(
        harness.target.rgb_at(b_bounds.x as u16, b_bounds.y as u16),
        ring_rgb,
        "the new focus ring is drawn"
    );

    // Idle frame: no damage, no flush, no layout.
    let (layout, damage, flushes) = harness.frame();
    assert!(!layout);
    assert!(damage.is_empty());
    assert!(flushes.is_empty());
    assert_eq!(harness.ui.layout_runs(), runs);

    // Focus geometry and hit testing share the same cached bounds: the center
    // of the focused node is a hit for that same node.
    let b_logical = harness.ui.bounds(g.b).unwrap();
    let center = LogicalPoint::new(
        b_logical.x + b_logical.width * 0.5,
        b_logical.y + b_logical.height * 0.5,
    );
    assert_eq!(
        harness.ui.hit_test(center).unwrap(),
        Some(g.b),
        "focus and hit testing agree on the cached bounds"
    );
    assert_eq!(harness.ui.layout_runs(), runs);
}
