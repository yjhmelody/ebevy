//! The shared interactive settings view fits the intended small screens,
//! uses only the builder and exposes the expected handles/actions.

use embedded_ui_core::{LogicalSize, PhysicalRect};
use embedded_ui_widgets::{Ui, UiBuilder, Widget};
use shared_view::{
    ACTION_APPLY, ACTION_LOCKED, ACTION_RESET, ACTION_VOLUME, SettingsView, VOLUME_MAX, VOLUME_MIN,
    VOLUME_STEP, settings_view,
};

fn build(width: f32, height: f32) -> (Ui, SettingsView) {
    let mut ui = Ui::new(LogicalSize::new(width, height));
    let view = {
        let mut builder = UiBuilder::new(&mut ui);
        settings_view(&mut builder).expect("settings view builds")
    };
    ui.sync().expect("layout runs");
    (ui, view)
}

#[test]
fn settings_view_fits_240x240_and_320x240_without_overflow() {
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
        let slider = ui.bounds(view.slider).unwrap();
        assert_eq!(slider.height, 20.0, "slider uses the default 20px height");
        assert!(
            slider.width > 150.0,
            "slider should span the panel content width, got {slider:?}"
        );
        assert_eq!(ui.node_count(), 14);
        assert_eq!(ui.layout_runs(), 1);
        assert_eq!(
            ui.damage(),
            &[PhysicalRect::new(0, 0, width as u16, height as u16)]
        );
    }
}

#[test]
fn settings_view_widgets_actions_and_initial_values() {
    let (ui, view) = build(240.0, 240.0);
    assert!(matches!(ui.widget(view.apply).unwrap(), Widget::Button(_)));
    assert!(matches!(ui.widget(view.reset).unwrap(), Widget::Button(_)));
    assert!(matches!(ui.widget(view.locked).unwrap(), Widget::Button(_)));
    assert!(matches!(ui.widget(view.slider).unwrap(), Widget::Slider(_)));
    assert!(matches!(
        ui.widget(view.volume_value).unwrap(),
        Widget::Text(_)
    ));
    assert!(matches!(ui.widget(view.status).unwrap(), Widget::Text(_)));

    assert_eq!(ui.action_for(view.apply), Some(ACTION_APPLY));
    assert_eq!(ui.action_for(view.reset), Some(ACTION_RESET));
    assert_eq!(ui.action_for(view.slider), Some(ACTION_VOLUME));
    assert_eq!(ui.action_for(view.locked), Some(ACTION_LOCKED));
    assert_eq!(ACTION_APPLY, embedded_ui_widgets::ActionId(11));
    assert_eq!(ACTION_RESET, embedded_ui_widgets::ActionId(12));
    assert_eq!(ACTION_VOLUME, embedded_ui_widgets::ActionId(13));
    assert_eq!(ACTION_LOCKED, embedded_ui_widgets::ActionId(14));

    assert_eq!(ui.slider_value(view.slider).unwrap(), 50.0);
    assert_eq!(VOLUME_MIN, 0.0);
    assert_eq!(VOLUME_MAX, 100.0);
    assert_eq!(VOLUME_STEP, 5.0);
    assert!(ui.is_disabled(view.locked).unwrap());
    assert!(!ui.is_disabled(view.apply).unwrap());
    assert!(!ui.is_disabled(view.reset).unwrap());
    assert!(!ui.is_disabled(view.slider).unwrap());

    match ui.widget(view.volume_value).unwrap() {
        Widget::Text(text) => assert_eq!(text.text, "50%"),
        other => panic!("expected text, got {other:?}"),
    }
    match ui.widget(view.status).unwrap() {
        Widget::Text(text) => assert_eq!(text.text, "Ready"),
        other => panic!("expected text, got {other:?}"),
    }

    // Paint/tree pre-order focus order: slider first (inside the panel), then
    // Apply and Reset; the disabled Lock is skipped.
    assert_eq!(ui.focus_order(), vec![view.slider, view.apply, view.reset]);
}

#[test]
fn a_second_settings_view_on_the_same_runtime_is_a_typed_error() {
    let mut ui = Ui::new(LogicalSize::new(240.0, 240.0));
    let mut builder = UiBuilder::new(&mut ui);
    let view = settings_view(&mut builder).unwrap();
    let error = settings_view(&mut builder).unwrap_err();
    assert!(matches!(
        error,
        embedded_ui_widgets::UiError::RootAlreadySet
    ));
    assert_eq!(ui.tree().root(), Some(view.root));
}
