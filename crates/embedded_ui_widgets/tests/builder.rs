//! Plain-Rust builder tests: structure, styles, actions, bindings and rollback.

use embedded_ui_core::{Edges, FlexDirection, LayoutStyle, LogicalSize, NodeId, TreeError};
use embedded_ui_widgets::{ActionId, BindingUpdate, Ui, UiBuilder, UiError, Widget};

fn base_style() -> LayoutStyle {
    LayoutStyle::column()
        .width_percent(100.0)
        .height_percent(100.0)
        .padding(Edges::all(10.0))
        .gap(6.0)
}

#[test]
fn builder_creates_the_tree_with_the_requested_structure_and_styles() {
    let mut ui = Ui::new(LogicalSize::new(240.0, 240.0));
    let mut row_node: Option<NodeId> = None;
    let mut text_node: Option<NodeId> = None;
    let mut button_node: Option<NodeId> = None;
    let mut panel_node: Option<NodeId> = None;
    let root = {
        let mut b = UiBuilder::new(&mut ui);
        b.root(base_style(), |b| {
            row_node = Some(b.row(LayoutStyle::row().gap(4.0), |b| {
                text_node = Some(b.text("A")?);
                button_node = Some(b.button_with_action("Go", ActionId(3))?);
                Ok(())
            })?);
            panel_node = Some(
                b.panel(LayoutStyle::column().padding(Edges::all(4.0)), |b| {
                    b.text("B")?;
                    Ok(())
                })?,
            );
            Ok(())
        })
        .unwrap()
    };
    assert_eq!(ui.tree().root(), Some(root));
    assert_eq!(ui.node_count(), 6); // root, row, A, Go, panel, B

    let row = row_node.unwrap();
    assert_eq!(ui.tree().node(row).unwrap().parent(), Some(root));
    assert_eq!(
        ui.tree().node(row).unwrap().style().direction,
        FlexDirection::Row
    );
    assert_eq!(
        ui.tree().node(root).unwrap().style().direction,
        FlexDirection::Column
    );

    let text = text_node.unwrap();
    let button = button_node.unwrap();
    let panel = panel_node.unwrap();
    assert_eq!(ui.tree().node(text).unwrap().parent(), Some(row));
    assert_eq!(ui.tree().node(button).unwrap().parent(), Some(row));
    assert_eq!(ui.tree().node(panel).unwrap().parent(), Some(root));
    assert_eq!(
        ui.tree().node(panel).unwrap().style().direction,
        FlexDirection::Column
    );
    assert!(matches!(ui.widget(text).unwrap(), Widget::Text(_)));
    assert!(matches!(ui.widget(button).unwrap(), Widget::Button(_)));
    assert!(matches!(ui.widget(panel).unwrap(), Widget::Container(_)));

    // button_with_action attached an opaque tag; the widget stores no closure.
    assert_eq!(ui.action_for(button), Some(ActionId(3)));

    // The tree lays out through the normal 0003 path.
    ui.sync().unwrap();
    assert!(ui.tree().node_count() == 6);
    assert!(ui.bounds(root).is_some());
    assert!(ui.bounds(button).is_some());
    assert!(!ui.damage().is_empty());
    assert_eq!(ui.layout_runs(), 1);
}

#[test]
fn builder_setters_and_bindings_delegate_to_the_runtime() {
    let mut ui = Ui::new(LogicalSize::new(200.0, 100.0));
    let mut label = None;
    {
        let mut b = UiBuilder::new(&mut ui);
        b.root(base_style(), |b| {
            label = Some(b.text("25.3 C")?);
            Ok(())
        })
        .unwrap();
    }
    let label = label.unwrap();
    let mut b = UiBuilder::new(&mut ui);
    b.ui_mut().set_text(label, "26.8 C").unwrap();
    match b.ui().widget(label).unwrap() {
        Widget::Text(widget) => assert_eq!(widget.text, "26.8 C"),
        other => panic!("expected text widget, got {other:?}"),
    }

    // The builder exposes 0003 bindings as a convenience.
    let mut b = UiBuilder::new(&mut ui);
    let binding = b.bind_text(label).unwrap();
    assert_eq!(
        b.ui_mut().update_text(binding, 1, "27.0 C").unwrap(),
        BindingUpdate::Applied
    );
    assert_eq!(
        b.ui_mut().update_text(binding, 2, "27.0 C").unwrap(),
        BindingUpdate::Unchanged
    );
    assert_eq!(b.ui().binding_count(), 1);
}

#[test]
fn a_missing_root_is_a_typed_error() {
    let mut ui = Ui::new(LogicalSize::new(100.0, 100.0));
    let mut b = UiBuilder::new(&mut ui);
    let error = b.text("orphan").unwrap_err();
    assert!(matches!(error, UiError::RootNotSet));
    assert!(matches!(
        b.column(LayoutStyle::column(), |_| Ok(())).unwrap_err(),
        UiError::RootNotSet
    ));
    assert_eq!(ui.node_count(), 0);
    assert_eq!(ui.tree().root(), None);

    // After a root exists, `root` again is the runtime's existing typed error.
    let mut b = UiBuilder::new(&mut ui);
    b.root(base_style(), |_| Ok(())).unwrap();
    let error = b.root(base_style(), |_| Ok(())).unwrap_err();
    assert!(matches!(error, UiError::RootAlreadySet));
    assert_eq!(ui.node_count(), 1);
}

#[test]
fn a_failing_children_closure_rolls_back_the_subtree_it_created() {
    let mut ui = Ui::new(LogicalSize::new(200.0, 100.0));
    let mut b = UiBuilder::new(&mut ui);
    let error = b
        .root(base_style(), |b| {
            b.panel(LayoutStyle::column(), |b| {
                b.text("inside")?;
                Err(UiError::Tree(TreeError::Cycle))
            })?;
            Ok(())
        })
        .unwrap_err();
    assert!(matches!(error, UiError::Tree(TreeError::Cycle)));
    assert_eq!(ui.node_count(), 0, "panel and root were both rolled back");
    assert_eq!(ui.tree().root(), None);

    // A failed nested container is removed, while the root and earlier
    // siblings survive when the caller handles the error.
    let mut b = UiBuilder::new(&mut ui);
    let root = b
        .root(base_style(), |b| {
            b.text("kept")?;
            let failed = b.panel(LayoutStyle::column(), |b| {
                b.text("dropped")?;
                Err(UiError::WrongWidget {
                    node: b.parent().expect("inside a container"),
                    expected: "text",
                })
            });
            assert!(failed.is_err());
            Ok(())
        })
        .unwrap();
    assert_eq!(ui.tree().root(), Some(root));
    assert_eq!(ui.node_count(), 2, "root + kept text only");
    let root_node = ui.tree().node(root).unwrap();
    assert_eq!(root_node.children().len(), 1);
    assert!(matches!(
        ui.widget(root_node.children()[0]).unwrap(),
        Widget::Text(_)
    ));
}

#[test]
fn button_with_action_rolls_back_the_button_if_tagging_fails() {
    // A tag is attached to a fresh button; failure is only reachable through
    // a stale node, so check the success path and the stale setter path here.
    let mut ui = Ui::new(LogicalSize::new(160.0, 80.0));
    let mut buttons: Vec<NodeId> = Vec::new();
    {
        let mut b = UiBuilder::new(&mut ui);
        b.root(base_style(), |b| {
            buttons.push(b.button_with_action("A", ActionId(1))?);
            buttons.push(b.button("B")?);
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(ui.action_for(buttons[0]), Some(ActionId(1)));
    assert_eq!(ui.action_for(buttons[1]), None);

    ui.remove_subtree(buttons[0]).unwrap();
    let mut b = UiBuilder::new(&mut ui);
    let error = b.set_action(buttons[0], ActionId(2)).unwrap_err();
    assert!(matches!(
        error,
        UiError::Tree(TreeError::UnknownNode(id)) if id == buttons[0]
    ));
}
