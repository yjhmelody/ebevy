//! The shared view fits the intended small screen and uses the builder only.

use embedded_ui_core::{LogicalSize, PhysicalRect};
use embedded_ui_widgets::{ActionId, Ui, UiBuilder, Widget};
use shared_view::{ACTION_REFRESH, DashboardState, dashboard_view};

fn build(width: f32, height: f32) -> (Ui, shared_view::DashboardView) {
    let mut ui = Ui::new(LogicalSize::new(width, height));
    let view = {
        let mut builder = UiBuilder::new(&mut ui);
        dashboard_view(&mut builder).expect("view builds")
    };
    ui.sync().expect("layout runs");
    (ui, view)
}

#[test]
fn view_fits_240x240_and_320x240_without_overflow_or_wrapping() {
    for (width, height) in [(240.0, 240.0), (320.0, 240.0)] {
        let (ui, view) = build(width, height);
        let viewport = ui.viewport();
        for node in view.nodes() {
            let bounds = ui
                .bounds(node)
                .unwrap_or_else(|| panic!("{node:?} has bounds"));
            assert!(
                bounds.x >= 0.0
                    && bounds.y >= 0.0
                    && bounds.right() <= viewport.width + 0.01
                    && bounds.bottom() <= viewport.height + 0.01,
                "{width}x{height}: node {node:?} bounds {bounds:?} overflow the viewport"
            );
        }
        // The temperature text is a Text widget, the button is a Button,
        // and the whole view is an ordinary retained tree (no ECS here).
        assert!(matches!(
            ui.widget(view.temperature).unwrap(),
            Widget::Text(_)
        ));
        assert!(matches!(
            ui.widget(view.refresh).unwrap(),
            Widget::Button(_)
        ));
        assert_eq!(ui.action_for(view.refresh), Some(ACTION_REFRESH));
        assert_eq!(ACTION_REFRESH, ActionId(1));
        assert_eq!(ui.node_count(), 10);
        assert_eq!(ui.layout_runs(), 1);
        assert_eq!(
            ui.damage(),
            &[PhysicalRect::new(0, 0, width as u16, height as u16)]
        );
    }
}

#[test]
fn initial_state_values_match_the_built_view() {
    let (ui, view) = build(240.0, 240.0);
    let initial = DashboardState::INITIAL;
    match ui.widget(view.temperature).unwrap() {
        Widget::Text(text) => assert_eq!(text.text, initial.temperature),
        other => panic!("expected text, got {other:?}"),
    }
    match ui.widget(view.status).unwrap() {
        Widget::Text(text) => assert_eq!(text.text, initial.status),
        other => panic!("expected text, got {other:?}"),
    }
    match ui.widget(view.card).unwrap() {
        Widget::Container(card) => assert_eq!(card.fill, Some(initial.card_fill)),
        other => panic!("expected container, got {other:?}"),
    }
}

#[test]
fn a_second_view_on_the_same_runtime_is_a_typed_error() {
    let mut ui = Ui::new(LogicalSize::new(240.0, 240.0));
    let mut builder = UiBuilder::new(&mut ui);
    let view = dashboard_view(&mut builder).unwrap();
    let error = dashboard_view(&mut builder).unwrap_err();
    assert!(matches!(
        error,
        embedded_ui_widgets::UiError::RootAlreadySet
    ));
    assert_eq!(ui.tree().root(), Some(view.root));
}
