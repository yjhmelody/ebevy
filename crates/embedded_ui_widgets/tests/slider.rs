//! 0005 stateful-control tests: slider drag/keyboard/bounds/disabled and the
//! button hover/pressed/disabled/focus visual states (all paint-only).

mod support;

use embedded_ui_core::{LayoutStyle, LogicalRect, LogicalSize, NodeId, PhysicalRect};
use embedded_ui_widgets::{
    ActionError, ActionId, FocusError, Key, KeyModifiers, NavigationDirection, SliderError,
    SliderSpec, Ui, UiAction, UiBuilder, UiError, UiEvent, UiLimits,
};
use support::*;

struct SliderTree {
    ui: Ui,
    go: NodeId,
    slider: NodeId,
    end: NodeId,
}

/// Root column (200x120, no padding/gap), full-width slider between two
/// buttons: "Go" (0..32), slider (32..52), "End" (52..84).
fn slider_tree(spec: SliderSpec) -> SliderTree {
    let mut ui = Ui::new(LogicalSize::new(200.0, 120.0));
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0),
        )
        .unwrap();
    let go = ui.button(root, "Go").unwrap();
    let slider = ui.slider(root, spec).unwrap();
    let end = ui.button(root, "End").unwrap();
    SliderTree {
        ui,
        go,
        slider,
        end,
    }
}

fn harness(tree: SliderTree) -> Harness {
    Harness::new(tree.ui)
}

/// Logical x for `value` on a slider with the given bounds (same usable-track
/// rule as the runtime: half a 10px knob inside each edge).
fn value_x(rect: LogicalRect, value: f32, min: f32, max: f32) -> f32 {
    let half = 5.0_f32.min(rect.width * 0.5);
    let start = rect.x + half;
    let end = rect.right() - half;
    start + (value - min) / (max - min) * (end - start)
}

fn key(h: &mut Harness, event: UiEvent) -> Vec<UiAction> {
    h.ui.enqueue_event(event).unwrap();
    h.ui.process_events().unwrap();
    h.ui.take_actions()
}

#[test]
fn slider_drag_updates_value_clamps_snaps_emits_value_changed_and_damages_only_its_bounds() {
    let tree = slider_tree(SliderSpec::new(0.0, 100.0, 50.0, 5.0));
    let (slider, go, end) = (tree.slider, tree.go, tree.end);
    let mut h = harness(tree);
    let (layout, damage, _) = h.frame();
    assert!(layout);
    assert_eq!(damage, vec![PhysicalRect::new(0, 0, 200, 120)]);
    let slider_bounds = h.ui.bounds(slider).unwrap();
    let y = slider_bounds.y + slider_bounds.height * 0.5;
    let value_rect = |value: f32| value_x(slider_bounds, value, 0.0, 100.0);

    // Press at the center: the value is already 50, so there is no
    // ValueChanged, but capture/focus/pressed begin.
    h.ui.enqueue_event(UiEvent::pointer_down(value_rect(50.0), y))
        .unwrap();
    h.ui.process_events().unwrap();
    assert_eq!(h.ui.captured(), Some(slider));
    assert_eq!(h.ui.focused(), Some(slider));
    assert!(h.ui.is_pressed(slider));
    assert_eq!(h.ui.slider_value(slider).unwrap(), 50.0);
    assert!(h.ui.take_actions().is_empty());

    // Each snapped value change emits exactly one ValueChanged.
    h.ui.enqueue_event(UiEvent::pointer_move(value_rect(55.0), y))
        .unwrap();
    h.ui.process_events().unwrap();
    assert_eq!(
        h.ui.take_actions(),
        vec![UiAction::ValueChanged(slider, 55.0)]
    );
    assert_eq!(h.ui.slider_value(slider).unwrap(), 55.0);

    // 57 snaps back to the same 55 step: no action, value unchanged.
    h.ui.enqueue_event(UiEvent::pointer_move(value_rect(57.0), y))
        .unwrap();
    h.ui.process_events().unwrap();
    assert!(
        h.ui.take_actions().is_empty(),
        "a snapped-equal move emits nothing"
    );
    assert_eq!(h.ui.slider_value(slider).unwrap(), 55.0);

    h.ui.enqueue_event(UiEvent::pointer_move(value_rect(60.0), y))
        .unwrap();
    h.ui.process_events().unwrap();
    assert_eq!(
        h.ui.take_actions(),
        vec![UiAction::ValueChanged(slider, 60.0)]
    );
    assert_eq!(h.ui.slider_value(slider).unwrap(), 60.0);

    // Dragging past the right edge (even outside the viewport) clamps to max
    // and emits once; further movement at max emits nothing.
    h.ui.enqueue_event(UiEvent::pointer_move(260.0, y)).unwrap();
    h.ui.process_events().unwrap();
    assert_eq!(
        h.ui.take_actions(),
        vec![UiAction::ValueChanged(slider, 100.0)]
    );
    h.ui.enqueue_event(UiEvent::pointer_move(400.0, y)).unwrap();
    h.ui.process_events().unwrap();
    assert!(h.ui.take_actions().is_empty());
    assert_eq!(h.ui.slider_value(slider).unwrap(), 100.0);
    assert_eq!(h.ui.captured(), Some(slider), "capture still holds outside");

    // Dragging past the left edge clamps to min.
    h.ui.enqueue_event(UiEvent::pointer_move(-80.0, y)).unwrap();
    h.ui.process_events().unwrap();
    assert_eq!(
        h.ui.take_actions(),
        vec![UiAction::ValueChanged(slider, 0.0)]
    );
    assert_eq!(h.ui.slider_value(slider).unwrap(), 0.0);

    // Release at the 25 mark: no extra action, capture ends, focus stays.
    h.ui.enqueue_event(UiEvent::pointer_move(value_rect(25.0), y))
        .unwrap();
    h.ui.process_events().unwrap();
    assert_eq!(
        h.ui.take_actions(),
        vec![UiAction::ValueChanged(slider, 25.0)]
    );
    h.ui.enqueue_event(UiEvent::pointer_up(value_rect(25.0), y))
        .unwrap();
    h.ui.process_events().unwrap();
    assert!(h.ui.take_actions().is_empty(), "release does not re-emit");
    assert_eq!(h.ui.captured(), None);
    assert_eq!(h.ui.focused(), Some(slider));
    assert_eq!(h.ui.slider_value(slider).unwrap(), 25.0);

    // All of this is local, paint-only damage.
    let slider_phys = physical(&h.ui, slider);
    let (layout, damage, flushes) = h.frame();
    assert!(!layout, "drag/value change must not relayout");
    assert_eq!(
        damage,
        vec![slider_phys],
        "only the slider bounds are damaged"
    );
    assert_eq!(flushes, vec![slider_phys]);
    assert_eq!(h.ui.layout_runs(), 1);
    assert_eq!(h.surface.begins, 1);
    assert_eq!(h.surface.ends, 1);

    // The frame after the local flush is idle: no damage, no Surface call.
    let (layout, damage, flushes) = h.frame();
    assert!(!layout);
    assert!(damage.is_empty());
    assert!(flushes.is_empty());
    assert_eq!(h.surface.begins, 0);

    // Other caret/control nodes were never in the damage plan.
    assert!(!damage.contains(&physical(&h.ui, go)));
    assert!(!damage.contains(&physical(&h.ui, end)));
}

#[test]
fn slider_keyboard_step_bounds_repeat_and_programmatic_value_are_consistent() {
    let tree = slider_tree(SliderSpec::new(0.0, 100.0, 50.0, 5.0));
    let (slider, go) = (tree.slider, tree.go);
    let mut h = harness(tree);
    h.frame();
    let slider_phys = physical(&h.ui, slider);

    h.ui.focus_node(slider).unwrap();
    let (layout, damage, _) = h.frame();
    assert!(!layout, "focus ring is paint-only");
    assert_eq!(damage, vec![slider_phys]);
    let runs = h.ui.layout_runs();

    // Right steps up, Left steps down; each change emits ValueChanged.
    assert_eq!(
        key(&mut h, UiEvent::key_down(Key::ArrowRight)),
        vec![UiAction::ValueChanged(slider, 55.0)]
    );
    assert_eq!(h.ui.focused(), Some(slider), "slider consumes Left/Right");
    assert_eq!(
        key(&mut h, UiEvent::key_down(Key::ArrowRight)),
        vec![UiAction::ValueChanged(slider, 60.0)]
    );
    assert_eq!(
        key(&mut h, UiEvent::key_down(Key::ArrowLeft)),
        vec![UiAction::ValueChanged(slider, 55.0)]
    );
    let (layout, damage, _) = h.frame();
    assert!(!layout);
    assert_eq!(damage, vec![slider_phys]);
    assert_eq!(h.ui.layout_runs(), runs);

    // Auto-repeat is allowed to step a slider.
    assert_eq!(
        key(
            &mut h,
            UiEvent::key_down_with(Key::ArrowRight, KeyModifiers::NONE, true)
        ),
        vec![UiAction::ValueChanged(slider, 60.0)]
    );

    // At the upper bound the step clamps to exactly max, then is a no-op.
    assert!(h.ui.set_slider_value(slider, 95.0).unwrap());
    assert!(
        h.ui.take_actions().is_empty(),
        "programmatic set emits no action"
    );
    let (layout, damage, _) = h.frame();
    assert!(!layout);
    assert_eq!(damage, vec![slider_phys]);
    assert_eq!(
        key(&mut h, UiEvent::key_down(Key::ArrowRight)),
        vec![UiAction::ValueChanged(slider, 100.0)]
    );
    let (layout, damage, _) = h.frame();
    assert!(!layout);
    assert_eq!(damage, vec![slider_phys]);
    // No value change at max → no action and no damage at all.
    assert!(key(&mut h, UiEvent::key_down(Key::ArrowRight)).is_empty());
    let (layout, damage, flushes) = h.frame();
    assert!(!layout);
    assert!(damage.is_empty());
    assert!(flushes.is_empty());
    assert_eq!(h.ui.slider_value(slider).unwrap(), 100.0);
    // A repeated Left at max steps down once per repeat event.
    assert_eq!(
        key(
            &mut h,
            UiEvent::key_down_with(Key::ArrowLeft, KeyModifiers::NONE, true)
        ),
        vec![UiAction::ValueChanged(slider, 95.0)]
    );

    // Same at the lower bound.
    assert!(h.ui.set_slider_value(slider, 0.0).unwrap());
    h.frame();
    assert!(key(&mut h, UiEvent::key_down(Key::ArrowLeft)).is_empty());
    let (_, damage, _) = h.frame();
    assert!(damage.is_empty());
    assert_eq!(
        key(&mut h, UiEvent::key_down(Key::ArrowRight)),
        vec![UiAction::ValueChanged(slider, 5.0)]
    );

    // Clamping/snapping of programmatic writes; equality is a no-op; NaN is a
    // typed error; a change is paint-only and emits nothing.
    assert_eq!(h.ui.slider_value(slider).unwrap(), 5.0);
    assert!(!h.ui.set_slider_value(slider, 5.0).unwrap());
    assert!(h.ui.set_slider_value(slider, 52.4).unwrap());
    assert_eq!(h.ui.slider_value(slider).unwrap(), 50.0);
    assert!(h.ui.set_slider_value(slider, 57.6).unwrap());
    assert_eq!(h.ui.slider_value(slider).unwrap(), 60.0);
    assert!(h.ui.set_slider_value(slider, 1000.0).unwrap());
    assert_eq!(h.ui.slider_value(slider).unwrap(), 100.0);
    assert!(h.ui.set_slider_value(slider, -1000.0).unwrap());
    assert_eq!(h.ui.slider_value(slider).unwrap(), 0.0);
    let (layout, damage, _) = h.frame();
    assert!(!layout);
    assert_eq!(damage, vec![slider_phys]);
    assert_eq!(h.ui.layout_runs(), runs);
    assert!(matches!(
        h.ui.set_slider_value(slider, f32::NAN),
        Err(UiError::Slider(SliderError::NonFiniteValue))
    ));
    assert_eq!(h.ui.slider_value(slider).unwrap(), 0.0);

    // Wrong widget kinds are typed errors.
    assert!(matches!(
        h.ui.slider_value(go),
        Err(UiError::WrongWidget { .. })
    ));
    assert!(matches!(
        h.ui.set_slider_value(go, 1.0),
        Err(UiError::WrongWidget { .. })
    ));
    assert!(h.ui.take_actions().is_empty());
}

#[test]
fn slider_ignores_pointer_and_keyboard_while_disabled_and_reenabling_restores_it() {
    let tree = slider_tree(SliderSpec::new(0.0, 100.0, 50.0, 5.0));
    let (slider, go, end) = (tree.slider, tree.go, tree.end);
    let mut h = harness(tree);
    h.frame();
    let slider_bounds = h.ui.bounds(slider).unwrap();
    let y = slider_bounds.y + slider_bounds.height * 0.5;
    let x50 = value_x(slider_bounds, 50.0, 0.0, 100.0);
    let slider_phys = physical(&h.ui, slider);
    let baseline = h.rgb();

    // Focus the slider, then disable it: focus clears and the disabled visual
    // is a paint-only change of the slider bounds.
    h.ui.focus_node(slider).unwrap();
    h.frame();
    h.ui.set_disabled(slider, true).unwrap();
    assert_eq!(h.ui.focused(), None);
    assert!(h.ui.is_disabled(slider).unwrap());
    let (layout, damage, flushes) = h.frame();
    assert!(!layout, "disabling is paint-only");
    assert_eq!(damage, vec![slider_phys]);
    assert_eq!(flushes, vec![slider_phys]);
    let changed = changed_pixels(&baseline, &h.rgb(), 200, 120);
    assert!(!changed.is_empty(), "disabled visual differs from enabled");
    assert_changes_within(&changed, &damage);

    // Hit testing still reports the disabled control as the topmost target,
    // but a click does nothing: no focus, capture, value change or action.
    assert_eq!(
        h.ui.hit_test(embedded_ui_core::LogicalPoint::new(x50, y))
            .unwrap(),
        Some(slider)
    );
    h.ui.enqueue_event(UiEvent::pointer_down(x50, y)).unwrap();
    h.ui.enqueue_event(UiEvent::pointer_move(
        value_x(slider_bounds, 80.0, 0.0, 100.0),
        y,
    ))
    .unwrap();
    h.ui.enqueue_event(UiEvent::pointer_up(
        value_x(slider_bounds, 80.0, 0.0, 100.0),
        y,
    ))
    .unwrap();
    h.ui.process_events().unwrap();
    assert!(h.ui.take_actions().is_empty());
    assert_eq!(h.ui.slider_value(slider).unwrap(), 50.0);
    assert_eq!(h.ui.captured(), None);
    assert_eq!(h.ui.focused(), None);
    assert_eq!(h.ui.hovered(), None);

    // Tab order skips the disabled slider; programmatic focus is rejected.
    assert_eq!(h.ui.focus_order(), vec![go, end]);
    assert_eq!(h.ui.focus_next(), Some(go));
    assert!(matches!(
        h.ui.focus_node(slider),
        Err(UiError::Focus(FocusError::NotFocusable(node))) if node == slider
    ));
    // Keyboard arrows while another control has focus skip the disabled
    // slider (Down from Go lands on End and never changes the value).
    h.ui.focus_node(go).unwrap();
    assert!(key(&mut h, UiEvent::key_down(Key::ArrowDown)).is_empty());
    assert_eq!(h.ui.focused(), Some(end));
    assert_eq!(h.ui.slider_value(slider).unwrap(), 50.0);
}

#[test]
fn disabled_slider_is_excluded_from_keyboard_navigation_and_capture_cancels_on_disable() {
    let tree = slider_tree(SliderSpec::new(0.0, 100.0, 50.0, 5.0));
    let (slider, go, end) = (tree.slider, tree.go, tree.end);
    let mut h = harness(tree);
    h.frame();
    let slider_bounds = h.ui.bounds(slider).unwrap();
    let y = slider_bounds.y + slider_bounds.height * 0.5;
    let slider_phys = physical(&h.ui, slider);

    // Disabled slider is not focusable: focus_order has only the buttons, and
    // Down from Go goes to End (the slider is skipped).
    h.ui.set_disabled(slider, true).unwrap();
    assert_eq!(h.ui.focus_order(), vec![go, end]);
    h.ui.focus_node(go).unwrap();
    h.frame();
    assert!(key(&mut h, UiEvent::key_down(Key::ArrowDown)).is_empty());
    assert_eq!(h.ui.focused(), Some(end));
    assert_eq!(h.ui.slider_value(slider).unwrap(), 50.0);
    h.frame();

    // Re-enable and start a drag: capture and value follow the pointer.
    h.ui.set_disabled(slider, false).unwrap();
    h.frame();
    let x50 = value_x(slider_bounds, 50.0, 0.0, 100.0);
    let x80 = value_x(slider_bounds, 80.0, 0.0, 100.0);
    h.ui.enqueue_event(UiEvent::pointer_down(x50, y)).unwrap();
    h.ui.enqueue_event(UiEvent::pointer_move(x80, y)).unwrap();
    h.ui.process_events().unwrap();
    assert_eq!(h.ui.captured(), Some(slider));
    assert_eq!(h.ui.focused(), Some(slider));
    assert_eq!(
        h.ui.take_actions(),
        vec![UiAction::ValueChanged(slider, 80.0)]
    );
    assert_eq!(h.ui.slider_value(slider).unwrap(), 80.0);
    let end_phys = physical(&h.ui, end);
    let (layout, damage, flushes) = h.frame();
    assert!(!layout);
    assert!(
        damage.contains(&slider_phys),
        "the slider's own bounds are damaged: {damage:?}"
    );
    assert!(
        damage.contains(&end_phys),
        "the old focus ring on End is erased in the same frame: {damage:?}"
    );
    assert_eq!(flushes, damage);
    assert!(
        damage.iter().all(|rect| rect.area() < 200 * 120),
        "no full-screen damage for a slider drag: {damage:?}"
    );

    // Disabling mid-drag cancels the capture, clears focus and pressed, and
    // keeps the last value; further moves/up do nothing.
    h.ui.set_disabled(slider, true).unwrap();
    assert_eq!(h.ui.captured(), None);
    assert_eq!(h.ui.focused(), None);
    assert!(!h.ui.is_pressed(slider));
    h.ui.enqueue_event(UiEvent::pointer_move(
        value_x(slider_bounds, 20.0, 0.0, 100.0),
        y,
    ))
    .unwrap();
    h.ui.enqueue_event(UiEvent::pointer_up(
        value_x(slider_bounds, 20.0, 0.0, 100.0),
        y,
    ))
    .unwrap();
    h.ui.process_events().unwrap();
    assert!(h.ui.take_actions().is_empty());
    assert_eq!(h.ui.slider_value(slider).unwrap(), 80.0);
    assert_eq!(h.ui.captured(), None);
    h.frame();

    // Re-enabled: clicking at a point actually sets the value.
    h.ui.set_disabled(slider, false).unwrap();
    h.frame();
    h.ui.enqueue_event(UiEvent::pointer_down(x50, y)).unwrap();
    h.ui.enqueue_event(UiEvent::pointer_up(x50, y)).unwrap();
    h.ui.process_events().unwrap();
    assert_eq!(
        h.ui.take_actions(),
        vec![UiAction::ValueChanged(slider, 50.0)]
    );
    assert_eq!(h.ui.slider_value(slider).unwrap(), 50.0);

    // Non-controls cannot be disabled.
    let root = h.ui.tree().root().unwrap();
    assert!(matches!(
        h.ui.set_disabled(root, true),
        Err(UiError::WrongWidget { .. })
    ));
}

#[test]
fn arrow_keys_navigate_to_and_from_a_full_width_slider_but_do_not_change_its_value() {
    let tree = slider_tree(SliderSpec::new(0.0, 100.0, 50.0, 5.0));
    let (slider, go, end) = (tree.slider, tree.go, tree.end);
    let mut h = harness(tree);
    h.ui.ensure_layout().unwrap();
    let runs = h.ui.layout_runs();

    // Slider consumes Left/Right for its value, but Up/Down navigate focus.
    h.ui.focus_node(slider).unwrap();
    assert!(key(&mut h, UiEvent::key_down(Key::ArrowUp)).is_empty());
    assert_eq!(h.ui.focused(), Some(go));
    h.ui.focus_node(slider).unwrap();
    assert!(key(&mut h, UiEvent::key_down(Key::ArrowDown)).is_empty());
    assert_eq!(h.ui.focused(), Some(end));

    // Down from Go reaches the full-width slider (its x range overlaps Go),
    // not the narrower End button further below; Up from End returns.
    h.ui.focus_node(go).unwrap();
    assert!(key(&mut h, UiEvent::key_down(Key::ArrowDown)).is_empty());
    assert_eq!(h.ui.focused(), Some(slider));
    h.ui.focus_node(end).unwrap();
    assert!(key(&mut h, UiEvent::key_down(Key::ArrowUp)).is_empty());
    assert_eq!(h.ui.focused(), Some(slider));

    assert_eq!(h.ui.slider_value(slider).unwrap(), 50.0);
    assert!(h.ui.take_actions().is_empty());
    assert_eq!(h.ui.layout_runs(), runs, "arrow navigation never relayouts");

    // The directional API uses the same cached geometry; no layout pass runs.
    h.ui.focus_node(go).unwrap();
    assert_eq!(
        h.ui.focus_direction(NavigationDirection::Down).unwrap(),
        Some(slider)
    );
    assert_eq!(h.ui.layout_runs(), runs);
}

#[test]
fn button_hover_pressed_disabled_and_focus_visuals_are_paint_only() {
    let tree = slider_tree(SliderSpec::new(0.0, 100.0, 50.0, 5.0));
    let (slider, go) = (tree.slider, tree.go);
    let mut h = harness(tree);
    let (layout, damage, _) = h.frame();
    assert!(layout);
    assert_eq!(damage, vec![PhysicalRect::new(0, 0, 200, 120)]);
    let go_bounds = h.ui.bounds(go).unwrap();
    let go_phys = physical(&h.ui, go);
    let probe_x = (go_phys.x + 4) as u16;
    let probe_y = (go_phys.y + 4) as u16;
    let accent = h.ui.theme().accent;
    let ring = h.ui.theme().focus_ring;
    let probe = |h: &Harness| h.target.rgb_at(probe_x, probe_y);
    let normal = probe(&h);
    assert_eq!(normal, Some((accent.r, accent.g, accent.b)));
    let runs = h.ui.layout_runs();
    let cx = go_bounds.x + go_bounds.width * 0.5;
    let cy = go_bounds.y + go_bounds.height * 0.5;

    // Hover.
    let before = h.rgb();
    h.ui.enqueue_event(UiEvent::pointer_move(cx, cy)).unwrap();
    h.ui.process_events().unwrap();
    assert_eq!(h.ui.hovered(), Some(go));
    let (layout, damage, flushes) = h.frame();
    assert!(!layout);
    assert_eq!(damage, vec![go_phys]);
    assert_eq!(flushes, vec![go_phys]);
    let hovered = probe(&h);
    assert_ne!(hovered, normal, "hover changes the button fill");
    let changed = changed_pixels(&before, &h.rgb(), 200, 120);
    assert_changes_within(&changed, &damage);

    // Pressed (pointer down): different fill again, still no action and no
    // layout.
    let before = h.rgb();
    h.ui.enqueue_event(UiEvent::pointer_down(cx, cy)).unwrap();
    h.ui.process_events().unwrap();
    assert!(h.ui.is_pressed(go));
    assert!(h.ui.take_actions().is_empty());
    let (layout, damage, _) = h.frame();
    assert!(!layout);
    assert_eq!(damage, vec![go_phys]);
    let pressed = probe(&h);
    assert_ne!(pressed, hovered, "pressed changes the button fill");
    assert_ne!(pressed, normal);
    let changed = changed_pixels(&before, &h.rgb(), 200, 120);
    assert_changes_within(&changed, &damage);

    // Release inside: click + hover visual; pressed gone.
    h.ui.enqueue_event(UiEvent::pointer_up(cx, cy)).unwrap();
    h.ui.process_events().unwrap();
    assert_eq!(h.ui.take_actions(), vec![UiAction::Click(go)]);
    assert_eq!(h.ui.focused(), Some(go));
    let (layout, damage, _) = h.frame();
    assert!(!layout);
    assert_eq!(damage, vec![go_phys]);
    assert_eq!(
        probe(&h),
        hovered,
        "after release the button is hovered again"
    );
    assert_eq!(
        h.target.rgb_at(go_phys.x as u16, go_phys.y as u16),
        Some((ring.r, ring.g, ring.b)),
        "focused button shows the focus ring"
    );

    // Disabled: different fill, no hover, no focus ring, paint-only.
    let before = h.rgb();
    h.ui.set_disabled(go, true).unwrap();
    assert_eq!(h.ui.focused(), None);
    assert_eq!(h.ui.hovered(), None);
    let (layout, damage, flushes) = h.frame();
    assert!(!layout);
    assert_eq!(damage, vec![go_phys]);
    assert_eq!(flushes, vec![go_phys]);
    let disabled = probe(&h);
    assert_ne!(disabled, normal);
    assert_ne!(disabled, pressed);
    let changed = changed_pixels(&before, &h.rgb(), 200, 120);
    assert_changes_within(&changed, &damage);
    assert_ne!(
        h.target.rgb_at(go_phys.x as u16, go_phys.y as u16),
        Some((ring.r, ring.g, ring.b)),
        "disabled button has no focus ring"
    );
    // Hovering a disabled button does not change it.
    let before = h.rgb();
    h.ui.enqueue_event(UiEvent::pointer_move(cx, cy)).unwrap();
    h.ui.process_events().unwrap();
    assert_eq!(h.ui.hovered(), None);
    let (_, damage, _) = h.frame();
    assert!(damage.is_empty(), "disabled hover is a no-op");
    assert_eq!(before, h.rgb());

    // Re-enabling restores the normal fill, still without layout.
    h.ui.set_disabled(go, false).unwrap();
    let (layout, damage, _) = h.frame();
    assert!(!layout);
    assert_eq!(damage, vec![go_phys]);
    assert_eq!(probe(&h), normal);
    assert_eq!(h.ui.layout_runs(), runs);
    // Slider untouched throughout.
    assert_eq!(h.ui.slider_value(slider).unwrap(), 50.0);
}

#[test]
fn slider_builder_helpers_validate_specs_and_attach_action_tags() {
    let mut ui = Ui::new(LogicalSize::new(200.0, 120.0));
    let mut slider = None;
    let mut plain = None;
    let mut go = None;
    {
        let mut builder = UiBuilder::new(&mut ui);
        builder
            .root(
                LayoutStyle::column()
                    .width_percent(100.0)
                    .height_percent(100.0),
                |ui| {
                    go = Some(ui.button("Go")?);
                    slider = Some(ui.slider_with_action(
                        SliderSpec::new(10.0, 30.0, 20.0, 2.0),
                        ActionId(41),
                    )?);
                    plain = Some(ui.slider(SliderSpec::new(0.0, 1.0, 0.5, 0.25))?);
                    Ok(())
                },
            )
            .unwrap();
    }
    let slider = slider.unwrap();
    let plain = plain.unwrap();
    let go = go.unwrap();
    assert_eq!(ui.action_for(slider), Some(ActionId(41)));
    assert_eq!(ui.action_for(plain), None);
    assert_eq!(ui.slider_value(slider).unwrap(), 20.0);
    assert_eq!(ui.slider_value(plain).unwrap(), 0.5);
    assert!(!ui.is_disabled(slider).unwrap());
    ui.ensure_layout().unwrap();
    assert_eq!(ui.bounds(slider).unwrap().height, 20.0);
    assert_eq!(ui.bounds(slider).unwrap().width, 200.0);

    // Builder-level disable toggles the same runtime state.
    let mut builder = UiBuilder::new(&mut ui);
    builder.set_disabled(slider, true).unwrap();
    assert!(ui.is_disabled(slider).unwrap());
    assert_eq!(ui.focus_order(), vec![go, plain]);
}

#[test]
fn invalid_slider_specifications_are_rejected_without_adding_nodes() {
    let mut ui = Ui::new(LogicalSize::new(200.0, 120.0));
    let root = ui.root(root_style()).unwrap();
    let before = ui.node_count();
    let invalid = [
        (
            SliderSpec::new(10.0, 10.0, 5.0, 1.0),
            SliderError::InvalidRange {
                min: 10.0,
                max: 10.0,
                step: 1.0,
            },
        ),
        (
            SliderSpec::new(20.0, 10.0, 5.0, 1.0),
            SliderError::InvalidRange {
                min: 20.0,
                max: 10.0,
                step: 1.0,
            },
        ),
        (
            SliderSpec::new(0.0, 10.0, 5.0, 0.0),
            SliderError::InvalidRange {
                min: 0.0,
                max: 10.0,
                step: 0.0,
            },
        ),
        (
            SliderSpec::new(0.0, 10.0, 5.0, -1.0),
            SliderError::InvalidRange {
                min: 0.0,
                max: 10.0,
                step: -1.0,
            },
        ),
        (
            SliderSpec::new(0.0, f32::INFINITY, 5.0, 1.0),
            SliderError::InvalidRange {
                min: 0.0,
                max: f32::INFINITY,
                step: 1.0,
            },
        ),
        (
            SliderSpec::new(0.0, 10.0, f32::NAN, 1.0),
            SliderError::NonFiniteValue,
        ),
    ];
    for (spec, expected) in invalid {
        match ui.slider(root, spec).unwrap_err() {
            UiError::Slider(error) => assert_eq!(error, expected, "spec {spec:?}"),
            other => panic!("expected a slider error for {spec:?}, got {other:?}"),
        }
    }
    assert_eq!(ui.node_count(), before, "failed slider builds add no nodes");

    // Initial values are clamped and snapped by the spec.
    let low = ui
        .slider(root, SliderSpec::new(0.0, 100.0, 99.0, 5.0))
        .unwrap();
    assert_eq!(ui.slider_value(low).unwrap(), 100.0);
    let high = ui
        .slider(root, SliderSpec::new(0.0, 100.0, -10.0, 5.0))
        .unwrap();
    assert_eq!(ui.slider_value(high).unwrap(), 0.0);
    assert_eq!(
        SliderSpec::new(0.0, 100.0, 52.4, 5.0).normalized().unwrap(),
        50.0
    );
    assert_eq!(
        SliderSpec::new(0.0, 100.0, 57.6, 5.0).normalized().unwrap(),
        60.0
    );
}

#[test]
fn slider_change_with_a_full_action_queue_leaves_the_value_until_room_exists() {
    let mut ui = Ui::with_limits(
        LogicalSize::new(200.0, 120.0),
        UiLimits {
            max_events: 2,
            ..UiLimits::default()
        },
    );
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0),
        )
        .unwrap();
    let go = ui.button(root, "Go").unwrap();
    let slider = ui
        .slider(root, SliderSpec::new(0.0, 100.0, 50.0, 5.0))
        .unwrap();
    let mut h = Harness::new(ui);
    let _ = h.frame();

    // Fill the shared action budget with two legitimate queued actions.
    h.ui.enqueue_action(UiAction::Click(go)).unwrap();
    h.ui.enqueue_action(UiAction::Click(go)).unwrap();
    let bounds = h.ui.bounds(slider).unwrap();
    let y = bounds.y + bounds.height * 0.5;
    let x50 = value_x(bounds, 50.0, 0.0, 100.0);
    let x75 = value_x(bounds, 75.0, 0.0, 100.0);

    // Press at the current value begins a capture without emitting anything.
    h.ui.enqueue_event(UiEvent::pointer_down(x50, y)).unwrap();
    h.ui.process_events().unwrap();
    assert_eq!(h.ui.captured(), Some(slider));

    // The drag would emit ValueChanged, but the action queue is full: the
    // value must not be mutated and the typed error must be returned.
    h.ui.enqueue_event(UiEvent::pointer_move(x75, y)).unwrap();
    let error = h.ui.process_events().unwrap_err();
    assert!(matches!(
        error,
        UiError::Action(ActionError::QueueFull { capacity: 2 })
    ));
    assert_eq!(h.ui.slider_value(slider).unwrap(), 50.0);
    assert_eq!(h.ui.captured(), Some(slider));

    // Draining the action queue frees room; the next move applies normally.
    assert_eq!(h.ui.take_actions().len(), 2);
    h.ui.enqueue_event(UiEvent::pointer_move(x75, y)).unwrap();
    h.ui.process_events().unwrap();
    assert_eq!(h.ui.slider_value(slider).unwrap(), 75.0);
    assert_eq!(h.ui.captured(), Some(slider));
    assert_eq!(
        h.ui.take_actions(),
        vec![UiAction::ValueChanged(slider, 75.0)]
    );
}
