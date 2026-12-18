use embedded_ui_core::{Edges, LayoutStyle, LogicalSize, NodeId, PhysicalRect};
use embedded_ui_render::Color;
use embedded_ui_widgets::{BindingError, BindingUpdate, Ui, UiError, UiLimits, Widget};

fn build_dashboard() -> (Ui, NodeId, NodeId) {
    let mut ui = Ui::new(LogicalSize::new(320.0, 240.0));
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0)
                .padding(Edges::all(14.0))
                .gap(8.0),
        )
        .unwrap();
    let card = ui
        .panel(
            root,
            LayoutStyle::column()
                .width_percent(100.0)
                .padding(Edges::all(12.0))
                .gap(4.0),
        )
        .unwrap();
    let temperature = ui.text(card, "25.3 C").unwrap();
    (ui, card, temperature)
}

fn text_of(ui: &Ui, node: NodeId) -> &str {
    match ui.widget(node).unwrap() {
        Widget::Text(widget) => &widget.text,
        _ => panic!("not a text node"),
    }
}

#[test]
fn revision_gating_avoids_invalidation() {
    let (mut ui, _card, temperature) = build_dashboard();
    let binding = ui.bind_text(temperature).unwrap();
    ui.sync().unwrap();
    ui.acknowledge_damage();

    let layout_runs = ui.layout_runs();
    // First sample with the same value: it is checked (nothing is known yet),
    // but there is no visible change and therefore no damage.
    assert_eq!(
        ui.update_text(binding, 7, "25.3 C").unwrap(),
        BindingUpdate::Unchanged
    );
    ui.sync().unwrap();
    assert!(ui.damage().is_empty());
    assert_eq!(ui.layout_runs(), layout_runs);

    // Same revision: the value is not read at all; a different string is ignored.
    assert_eq!(
        ui.update_text(binding, 7, "99 C").unwrap(),
        BindingUpdate::SameRevision
    );
    ui.sync().unwrap();
    assert!(ui.damage().is_empty());
    assert_eq!(text_of(&ui, temperature), "25.3 C");
    assert_eq!(ui.layout_runs(), layout_runs);

    // New revision, equal value: no invalidation, and the new revision sticks.
    assert_eq!(
        ui.update_text(binding, 8, "25.3 C").unwrap(),
        BindingUpdate::Unchanged
    );
    assert_eq!(
        ui.update_text(binding, 8, "99 C").unwrap(),
        BindingUpdate::SameRevision
    );
    ui.sync().unwrap();
    assert!(ui.damage().is_empty());

    // New revision, changed same-size value: paint-only (no layout).
    assert_eq!(
        ui.update_text(binding, 9, "26.8 C").unwrap(),
        BindingUpdate::Applied
    );
    ui.sync().unwrap();
    assert_eq!(text_of(&ui, temperature), "26.8 C");
    assert_eq!(
        ui.layout_runs(),
        layout_runs,
        "same-size text must not relayout"
    );
    assert!(!ui.damage().is_empty());
}

#[test]
fn text_binding_measure_change_relayouts() {
    let (mut ui, _card, temperature) = build_dashboard();
    let binding = ui.bind_text(temperature).unwrap();
    ui.sync().unwrap();
    ui.acknowledge_damage();
    let layout_runs = ui.layout_runs();

    assert_eq!(
        ui.update_text(binding, 1, "26.8 C and more text").unwrap(),
        BindingUpdate::Applied
    );
    ui.sync().unwrap();
    assert_eq!(ui.layout_runs(), layout_runs + 1);
    let bounds = PhysicalRect::from_logical(
        ui.bounds(temperature).unwrap(),
        ui.scale(),
        ui.physical_size(),
    )
    .unwrap();
    let centre = (
        bounds.x + i32::from(bounds.width) / 2,
        bounds.y + i32::from(bounds.height) / 2,
    );
    assert!(
        ui.damage()
            .iter()
            .any(|region| region.contains(centre.0, centre.1)),
        "new text bounds must be damaged"
    );
}

#[test]
fn fill_binding_is_paint_only_and_revision_gated() {
    let (mut ui, card, _temperature) = build_dashboard();
    let binding = ui.bind_fill(card).unwrap();
    ui.sync().unwrap();
    ui.acknowledge_damage();
    let layout_runs = ui.layout_runs();

    assert_eq!(
        ui.update_fill(binding, 1, Color::rgb(44, 58, 72)).unwrap(),
        BindingUpdate::Applied
    );
    ui.sync().unwrap();
    assert_eq!(ui.layout_runs(), layout_runs);
    let bounds =
        PhysicalRect::from_logical(ui.bounds(card).unwrap(), ui.scale(), ui.physical_size())
            .unwrap();
    assert_eq!(ui.damage().to_vec(), vec![bounds]);

    ui.acknowledge_damage();
    assert_eq!(
        ui.update_fill(binding, 1, Color::rgb(0, 0, 0)).unwrap(),
        BindingUpdate::SameRevision
    );
    assert_eq!(
        ui.update_fill(binding, 2, Color::rgb(44, 58, 72)).unwrap(),
        BindingUpdate::Unchanged
    );
    ui.sync().unwrap();
    assert!(ui.damage().is_empty());
    assert_eq!(ui.layout_runs(), layout_runs);
}

#[test]
fn binding_errors_are_explicit() {
    let (mut ui, card, temperature) = build_dashboard();
    assert!(matches!(
        ui.bind_text(card),
        Err(UiError::WrongWidget { .. })
    ));
    assert!(matches!(
        ui.bind_fill(temperature),
        Err(UiError::WrongWidget { .. })
    ));

    let text_binding = ui.bind_text(temperature).unwrap();
    assert!(matches!(
        ui.update_fill(text_binding, 1, Color::WHITE),
        Err(UiError::Binding(BindingError::WrongProperty { .. }))
    ));

    ui.remove_binding(text_binding).unwrap();
    assert!(matches!(
        ui.update_text(text_binding, 2, "x"),
        Err(UiError::Binding(BindingError::Unknown(id))) if id == text_binding
    ));
    assert_eq!(ui.binding_count(), 0);

    // The slot can be reused, but the generation makes the old id invalid.
    let reused = ui.bind_text(temperature).unwrap();
    assert_ne!(reused, text_binding);
    assert!(matches!(
        ui.update_text(text_binding, 3, "x"),
        Err(UiError::Binding(BindingError::Unknown(id))) if id == text_binding
    ));
}

#[test]
fn binding_capacity_is_explicit() {
    let (mut ui, _card, temperature) = build_dashboard();
    // This Ui was created with the default limits; check that the documented
    // default is available as a field before building a small-limit table.
    let mut small = Ui::with_limits(
        LogicalSize::new(100.0, 100.0),
        UiLimits {
            max_nodes: 16,
            max_bindings: 1,
            ..UiLimits::default()
        },
    );
    let root = small
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0),
        )
        .unwrap();
    let text = small.text(root, "a").unwrap();
    assert!(small.bind_text(text).is_ok());
    assert!(matches!(
        small.bind_text(text),
        Err(UiError::Binding(BindingError::Capacity(1)))
    ));

    // A default UiLimits allows at least one binding on a text node.
    assert!(ui.bind_text(temperature).is_ok());
}

#[test]
fn removing_a_subtree_releases_its_bindings() {
    let (mut ui, card, temperature) = build_dashboard();
    let text_binding = ui.bind_text(temperature).unwrap();
    let fill_binding = ui.bind_fill(card).unwrap();
    assert_eq!(ui.binding_count(), 2);

    ui.remove_subtree(card).unwrap();
    assert_eq!(
        ui.binding_count(),
        0,
        "bindings that target removed nodes must be released with the subtree"
    );
    assert!(matches!(
        ui.update_text(text_binding, 1, "x"),
        Err(UiError::Binding(BindingError::Unknown(id))) if id == text_binding
    ));
    assert!(matches!(
        ui.update_fill(fill_binding, 1, Color::WHITE),
        Err(UiError::Binding(BindingError::Unknown(id))) if id == fill_binding
    ));

    // Reusing the released slots produces new generations; old ids stay
    // invalid and the table does not leak capacity.
    let root = ui.tree().root().unwrap();
    let label = ui.text(root, "fresh").unwrap();
    let fresh = ui.bind_text(label).unwrap();
    assert_ne!(fresh, text_binding);
    assert_ne!(fresh, fill_binding);
    assert_eq!(ui.binding_count(), 1);
}

#[test]
fn reparent_keeps_bindings() {
    let (mut ui, _card, temperature) = build_dashboard();
    let root = ui.tree().root().unwrap();
    let other = ui
        .container(
            root,
            LayoutStyle::column().width_percent(100.0).height_px(20.0),
        )
        .unwrap();
    let binding = ui.bind_text(temperature).unwrap();
    ui.sync().unwrap();
    ui.acknowledge_damage();

    ui.reparent(temperature, other).unwrap();
    assert_eq!(ui.binding_count(), 1, "reparent keeps the binding");
    assert_eq!(
        ui.update_text(binding, 1, "26.8 C").unwrap(),
        BindingUpdate::Applied
    );
    ui.sync().unwrap();
    assert_eq!(text_of(&ui, temperature), "26.8 C");
    assert!(ui.bounds(temperature).is_some());
    assert!(!ui.damage().is_empty());
    assert_eq!(ui.binding_count(), 1);

    // Removing the new parent still releases the binding with its subtree.
    ui.remove_subtree(other).unwrap();
    assert_eq!(ui.binding_count(), 0);
}
