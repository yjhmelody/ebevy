//! Binding adapter tests: `Changed<Resource>` / `Changed<Component>`, value
//! equality gating, per-source evaluation, source removal, stale bindings and
//! typed registration errors.

mod support;

use bevy_app::App;
use bevy_ecs::prelude::*;
use ebevy_integration::{
    AppUiExt, Color, EmbeddedUiPlugin, LogicalSize, PhysicalRect, PixelFormat, PresentOutcome,
    UiBridgeError, UiErrorKind, UiLimits, UiRuntime, UiStatus,
};
use ebevy_widgets::{BindingError, BindingProperty, BindingUpdate};
use support::*;

#[derive(Resource)]
struct Palette {
    accent: Color,
}

#[derive(Resource)]
struct Reading {
    text: String,
}

fn deferred_app(viewport: LogicalSize, format: PixelFormat) -> (App, SharedHandle) {
    let (surface, handle) = SharedSurface::new(viewport, 1.0, format);
    let info = surface.info();
    let mut app = App::new();
    app.add_plugins(EmbeddedUiPlugin::deferred(info));
    app.insert_ui_surface(surface).unwrap();
    (app, handle)
}

#[test]
fn registration_applies_the_current_value_once_and_equal_initial_value_is_free() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (mut app, _handle) = deferred_app(viewport, PixelFormat::Rgb888);
    app.insert_resource(Reading {
        text: "25.3 C".into(),
    });
    let view = app.ui(test_view).unwrap();
    let binding = app
        .bind_text_resource::<Reading, _>(view.label, |r| r.text.clone())
        .unwrap();
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 1);
    assert_eq!(
        app.world()
            .resource::<ebevy_integration::UiBindings>()
            .len(),
        1
    );

    // The bind applied the same value: no damage was produced before layout.
    assert!(current_damage(&app).is_empty());
    app.update();
    assert_eq!(widget_text(&app, view.label), "25.3 C");
    assert_eq!(
        committed_stats(&app).damage,
        vec![PhysicalRect::new(0, 0, 240, 240)]
    );

    // A different initial value does invalidate through the normal setter path.
    let mut app2 = App::new();
    let (surface, _handle2) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    app2.insert_resource(Reading {
        text: "99.9 C".into(),
    });
    app2.add_plugins(EmbeddedUiPlugin::deferred(info));
    let view2 = app2.ui(test_view).unwrap();
    app2.bind_text_resource::<Reading, _>(view2.label, |r| r.text.clone())
        .unwrap();
    assert_eq!(
        widget_text(&app2, view2.label),
        "99.9 C",
        "registration applies the current source value immediately"
    );
    assert!(
        current_damage(&app2).is_empty(),
        "damage is only produced by sync"
    );
    app2.insert_ui_surface(surface).unwrap();
    app2.update();
    assert_eq!(widget_text(&app2, view2.label), "99.9 C");
    assert_eq!(
        committed_stats(&app2).damage,
        vec![PhysicalRect::new(0, 0, 240, 240)]
    );
    let _ = binding;
}

#[derive(Component)]
struct TemperatureLabel(String);

#[derive(Component)]
struct Accent(Color);

#[test]
fn component_text_binding_follows_changed_component_and_gates_equal_values() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (mut app, handle) = deferred_app(viewport, PixelFormat::Rgb888);
    let view = app.ui(test_view).unwrap();
    let source = app
        .world_mut()
        .spawn(TemperatureLabel("25.3 C".into()))
        .id();
    let binding = app
        .bind_text_component::<TemperatureLabel, _>(view.label, source, |t| t.0.clone())
        .unwrap();
    app.update();
    assert_eq!(widget_text(&app, view.label), "25.3 C");
    let runs = layout_runs(&app);
    handle.reset_frame();
    let before = frame_rgb(&app);
    let label_bounds = physical_bounds(&app, view.label);

    // Changed<Component> on the same entity: paint-only for a same-size text.
    app.world_mut()
        .get_mut::<TemperatureLabel>(source)
        .unwrap()
        .0 = "26.8 C".into();
    app.update();
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(layout_runs(&app), runs);
    assert_eq!(stats.damage, vec![label_bounds]);
    assert_eq!(widget_text(&app, view.label), "26.8 C");
    let log = handle.log();
    assert_eq!(log.flushes.len(), 1);
    assert_eq!(log.flushes[0].region, label_bounds);
    drop(log);
    let changed = changed_pixels(&before, &frame_rgb(&app), 240, 240);
    assert!(!changed.is_empty());
    assert_changes_within(&changed, &[label_bounds]);

    // Same value written through the component: Bevy flags the component as
    // changed, the projection runs, the runtime equality gate suppresses all
    // invalidation.
    handle.reset_frame();
    app.world_mut()
        .get_mut::<TemperatureLabel>(source)
        .unwrap()
        .0 = "26.8 C".into();
    app.update();
    let stats = committed_stats(&app);
    assert!(
        stats.damage.is_empty(),
        "same-value component write is a no-op"
    );
    assert_eq!(handle.log().begins, 0);
    assert_eq!(layout_runs(&app), runs);

    // A longer value changes the measured width → layout.
    handle.reset_frame();
    app.world_mut()
        .get_mut::<TemperatureLabel>(source)
        .unwrap()
        .0 = "26.8 C and more".into();
    app.update();
    let stats = committed_stats(&app);
    assert!(stats.layout_ran);
    assert_eq!(layout_runs(&app), runs + 1);
    assert_eq!(widget_text(&app, view.label), "26.8 C and more");
    assert!(current_damage(&app).is_empty());
    let _ = binding;
}

#[test]
fn component_fill_binding_is_paint_only() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (mut app, handle) = deferred_app(viewport, PixelFormat::Rgb888);
    let view = app.ui(test_view).unwrap();
    let source = app.world_mut().spawn(Accent(Color::rgb(25, 35, 46))).id();
    app.bind_fill_component::<Accent, _>(view.card, source, |a| a.0)
        .unwrap();
    app.update();
    let runs = layout_runs(&app);
    handle.reset_frame();
    let before = frame_rgb(&app);
    let card = physical_bounds(&app, view.card);

    app.world_mut().get_mut::<Accent>(source).unwrap().0 = Color::rgb(60, 70, 80);
    app.update();
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(layout_runs(&app), runs);
    assert_eq!(stats.damage, vec![card]);
    let log = handle.log();
    assert_eq!(log.flushes.len(), 1);
    assert_eq!(log.flushes[0].region, card);
    drop(log);
    let changed = changed_pixels(&before, &frame_rgb(&app), 240, 240);
    assert!(!changed.is_empty());
    assert_changes_within(&changed, &[card]);
}

#[test]
fn removing_a_component_source_retires_the_binding_with_a_typed_report() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (mut app, handle) = deferred_app(viewport, PixelFormat::Rgb888);
    let view = app.ui(test_view).unwrap();
    let source = app
        .world_mut()
        .spawn(TemperatureLabel("26.8 C".into()))
        .id();
    app.bind_text_component::<TemperatureLabel, _>(view.label, source, |t| t.0.clone())
        .unwrap();
    app.update();
    assert_eq!(widget_text(&app, view.label), "26.8 C");
    let runs = layout_runs(&app);

    handle.reset_frame();
    app.world_mut().despawn(source);
    app.update(); // RemovedComponents<T> sees the despawn in Bind

    let status = app.world().resource::<UiStatus>();
    let removed = status
        .errors()
        .iter()
        .find(|error| matches!(error, UiBridgeError::SourceRemoved { .. }))
        .unwrap_or_else(|| panic!("expected SourceRemoved, got {:?}", status.errors()));
    match removed {
        UiBridgeError::SourceRemoved {
            node,
            property,
            source,
            ..
        } => {
            assert_eq!(*node, view.label);
            assert_eq!(*property, BindingProperty::Text);
            assert!(source.ends_with("TemperatureLabel"), "source = {source}");
        }
        other => panic!("unexpected error {other:?}"),
    }
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 0);
    assert_eq!(
        app.world()
            .resource::<ebevy_integration::UiBindings>()
            .len(),
        0
    );
    assert_eq!(widget_text(&app, view.label), "26.8 C", "last value stays");
    assert!(
        current_damage(&app).is_empty(),
        "source removal does not damage UI"
    );
    let stats = committed_stats(&app);
    assert!(stats.damage.is_empty());
    assert!(!stats.layout_ran);
    assert_eq!(layout_runs(&app), runs);
    assert_eq!(
        handle.log().begins,
        0,
        "no surface transaction for a retired source"
    );

    // The source is gone; further unrelated updates do not report again.
    app.update();
    let status = app.world().resource::<UiStatus>();
    assert_eq!(
        status
            .errors()
            .iter()
            .filter(|error| matches!(error, UiBridgeError::SourceRemoved { .. }))
            .count(),
        1
    );
}

#[test]
fn removing_a_resource_source_retires_bindings_and_keeps_the_ui_unchanged() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (mut app, handle) = deferred_app(viewport, PixelFormat::Rgb888);
    app.insert_resource(Palette {
        accent: Color::rgb(25, 35, 46),
    });
    let view = app.ui(test_view).unwrap();
    app.bind_fill_resource::<Palette, _>(view.card, |p| p.accent)
        .unwrap();
    app.update();
    let runs = layout_runs(&app);
    handle.reset_frame();

    app.world_mut().remove_resource::<Palette>();
    app.update();

    let status = app.world().resource::<UiStatus>();
    assert!(
        status.errors().iter().any(|error| matches!(
            error,
            UiBridgeError::SourceRemoved {
                property: BindingProperty::Fill,
                source,
                ..
            } if source.ends_with("Palette")
        )),
        "got {:?}",
        status.errors()
    );
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 0);
    assert_eq!(
        app.world()
            .resource::<ebevy_integration::UiBindings>()
            .len(),
        0
    );
    assert!(current_damage(&app).is_empty());
    assert!(committed_stats(&app).damage.is_empty());
    assert_eq!(layout_runs(&app), runs);
    assert_eq!(handle.log().begins, 0);
}

#[test]
fn stale_binding_after_node_removal_is_dropped_without_stale_access() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (mut app, handle) = deferred_app(viewport, PixelFormat::Rgb888);
    app.insert_resource(Reading {
        text: "25.3 C".into(),
    });
    let view = app.ui(test_view).unwrap();
    app.bind_text_resource::<Reading, _>(view.label, |r| r.text.clone())
        .unwrap();
    app.update();
    let runs = layout_runs(&app);

    // Removing the card removes the label subtree. 0003 releases the runtime
    // bindings and requests a full-viewport repaint.
    handle.reset_frame();
    app.world_mut()
        .resource_mut::<UiRuntime>()
        .remove_subtree(view.card)
        .unwrap();
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 0);
    assert_eq!(
        app.world()
            .resource::<ebevy_integration::UiBindings>()
            .len(),
        1,
        "the adapter entry is dropped lazily on the next source evaluation"
    );

    app.world_mut().resource_mut::<Reading>().text = "26.8 C".into();
    app.update();

    let status = app.world().resource::<UiStatus>();
    let stale = status
        .errors()
        .iter()
        .find(|error| matches!(error, UiBridgeError::StaleBinding { .. }))
        .unwrap_or_else(|| panic!("expected StaleBinding, got {:?}", status.errors()));
    match stale {
        UiBridgeError::StaleBinding {
            node,
            binding,
            property,
        } => {
            assert_eq!(*node, view.label);
            assert_eq!(*property, BindingProperty::Text);
            assert_eq!(binding.index(), 0);
        }
        other => panic!("unexpected error {other:?}"),
    }
    assert_eq!(
        app.world()
            .resource::<ebevy_integration::UiBindings>()
            .len(),
        0
    );
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 0);
    // The removal's full-viewport repaint was committed; the stale binding
    // added no damage of its own.
    let stats = committed_stats(&app);
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 240, 240)]);
    assert!(
        stats.layout_ran,
        "removing the card subtree dirties layout and forces the documented full repaint"
    );
    assert_eq!(layout_runs(&app), runs + 1);
    assert_eq!(handle.log().flushes.len(), 1);
    assert!(
        app.world()
            .resource::<UiRuntime>()
            .bounds(view.label)
            .is_none()
    );

    // The entry is gone: another change is just an idle frame, no new error.
    let errors = app.world().resource::<UiStatus>().errors().len();
    handle.reset_frame();
    app.world_mut().resource_mut::<Reading>().text = "27.0 C".into();
    app.update();
    assert!(committed_stats(&app).damage.is_empty());
    assert_eq!(handle.log().begins, 0);
    assert_eq!(app.world().resource::<UiStatus>().errors().len(), errors);
    assert!(
        !app.world()
            .resource::<UiRuntime>()
            .tree()
            .is_alive(view.label)
    );
}

#[test]
fn registration_errors_are_typed_and_leave_no_partial_state() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (mut app, _handle) = deferred_app(viewport, PixelFormat::Rgb888);
    let view = app.ui(test_view).unwrap();

    // Missing resource source.
    let error = app
        .bind_text_resource::<Reading, _>(view.label, |r| r.text.clone())
        .unwrap_err();
    assert!(matches!(
        error,
        UiBridgeError::SourceUnavailable {
            property: BindingProperty::Text,
            source
        } if source.ends_with("Reading")
    ));
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 0);
    assert_eq!(
        app.world()
            .resource::<ebevy_integration::UiBindings>()
            .len(),
        0
    );

    // Wrong widget kind: no adapter entry, no runtime binding.
    app.insert_resource(Reading {
        text: "25.3 C".into(),
    });
    let error = app
        .bind_text_resource::<Reading, _>(view.card, |r| r.text.clone())
        .unwrap_err();
    assert!(
        matches!(
            error,
            UiBridgeError::Runtime(UiErrorKind::WrongWidget { .. })
        ),
        "got {error:?}"
    );
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 0);
    assert_eq!(
        app.world()
            .resource::<ebevy_integration::UiBindings>()
            .len(),
        0
    );

    // Missing entity / component source.
    let empty = app.world_mut().spawn_empty().id();
    let error = app
        .bind_text_component::<TemperatureLabel, _>(view.label, empty, |t| t.0.clone())
        .unwrap_err();
    assert!(matches!(
        error,
        UiBridgeError::SourceUnavailable {
            property: BindingProperty::Text,
            source
        } if source.ends_with("TemperatureLabel")
    ));
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 0);

    // A normal binding still works after the failures.
    let binding = app
        .bind_text_resource::<Reading, _>(view.label, |r| r.text.clone())
        .unwrap();
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 1);

    // Wrong binding property through the runtime's own binding table.
    let error = app
        .world_mut()
        .resource_mut::<UiRuntime>()
        .update_fill(binding, 1, Color::rgb(1, 2, 3))
        .unwrap_err();
    assert!(matches!(
        error,
        ebevy_integration::UiError::Binding(BindingError::WrongProperty { .. })
    ));

    // Unbind releases both sides and is idempotent.
    app.unbind_ui(binding).unwrap();
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 0);
    assert_eq!(
        app.world()
            .resource::<ebevy_integration::UiBindings>()
            .len(),
        0
    );
    app.unbind_ui(binding).unwrap();
    app.update();
    assert!(committed_stats(&app).damage == vec![PhysicalRect::new(0, 0, 240, 240)]);
}

#[test]
fn binding_capacity_is_a_typed_error_and_keeps_earlier_bindings_working() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    app.insert_resource(Reading {
        text: "25.3 C".into(),
    });
    app.add_plugins(EmbeddedUiPlugin::deferred(info).with_limits(UiLimits {
        max_bindings: 1,
        ..UiLimits::default()
    }));
    app.insert_resource(Palette {
        accent: Color::rgb(25, 35, 46),
    });
    let view = app.ui(test_view).unwrap();
    let first = app
        .bind_text_resource::<Reading, _>(view.label, |r| r.text.clone())
        .unwrap();
    let error = app
        .bind_fill_resource::<Palette, _>(view.card, |p| p.accent)
        .unwrap_err();
    assert!(
        matches!(
            error,
            UiBridgeError::Runtime(UiErrorKind::Binding(BindingError::Capacity(1)))
        ),
        "got {error:?}"
    );
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 1);
    assert_eq!(
        app.world()
            .resource::<ebevy_integration::UiBindings>()
            .len(),
        1
    );

    app.insert_ui_surface(surface).unwrap();
    app.update();
    let runs = layout_runs(&app);
    handle.reset_frame();
    app.world_mut().resource_mut::<Reading>().text = "26.8 C".into();
    app.update();
    assert_eq!(widget_text(&app, view.label), "26.8 C");
    assert_eq!(layout_runs(&app), runs);
    assert_eq!(
        committed_stats(&app).damage,
        vec![physical_bounds(&app, view.label)]
    );
    let _ = first;
}

#[test]
fn update_outcome_is_reported_through_the_runtime_binding() {
    // Directly exercise the 0003 update path through the adapter's helper:
    // the value-equality gate returns Unchanged and the revision gate returns
    // SameRevision, so no invalidation is produced for either.
    let viewport = LogicalSize::new(240.0, 240.0);
    let (mut app, _handle) = deferred_app(viewport, PixelFormat::Rgb888);
    app.insert_resource(Reading {
        text: "25.3 C".into(),
    });
    let view = app.ui(test_view).unwrap();
    let binding = app
        .bind_text_resource::<Reading, _>(view.label, |r| r.text.clone())
        .unwrap();
    app.update();
    {
        let mut ui = app.world_mut().resource_mut::<UiRuntime>();
        let unchanged = ui
            .update_text(binding, 1, "25.3 C")
            .expect("raw update on the adapter's binding");
        assert_eq!(unchanged, BindingUpdate::Unchanged);
        let same = ui
            .update_text(binding, 1, "99 C")
            .expect("same revision skips the value");
        assert_eq!(same, BindingUpdate::SameRevision);
    }
    assert!(matches!(
        app.world().resource::<UiStatus>().last,
        Some(PresentOutcome::Committed(_))
    ));
}

#[test]
fn the_error_log_is_bounded_and_counts_dropped_errors() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (mut app, _handle) = deferred_app(viewport, PixelFormat::Rgb888);
    app.insert_resource(Reading {
        text: "25.3 C".into(),
    });
    let view = app.ui(test_view).unwrap();
    // Ten bindings on the label, all sourced from the same resource.
    let mut bindings = Vec::new();
    for _ in 0..10 {
        bindings.push(
            app.bind_text_resource::<Reading, _>(view.label, |r| r.text.clone())
                .unwrap(),
        );
    }
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 10);
    assert_eq!(
        app.world()
            .resource::<ebevy_integration::UiBindings>()
            .len(),
        10
    );
    app.update();

    // Removing the label's subtree releases all ten runtime bindings. The
    // next changed source makes the adapter discover all ten stale entries.
    app.world_mut()
        .resource_mut::<UiRuntime>()
        .remove_subtree(view.card)
        .unwrap();
    app.world_mut().resource_mut::<Reading>().text = "26.8 C".into();
    app.update();

    let status = app.world().resource::<UiStatus>();
    assert_eq!(
        status.errors().len(),
        ebevy_integration::MAX_REPORTED_ERRORS
    );
    assert_eq!(status.dropped_errors(), 2);
    assert!(
        status
            .errors()
            .iter()
            .all(|error| matches!(error, UiBridgeError::StaleBinding { .. }))
    );
    assert!(matches!(
        status.last_error(),
        Some(UiBridgeError::StaleBinding { .. })
    ));
    assert_eq!(
        app.world()
            .resource::<ebevy_integration::UiBindings>()
            .len(),
        0
    );
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 0);

    // Clearing the log resets the dropped counter too.
    app.world_mut().resource_mut::<UiStatus>().clear_errors();
    let status = app.world().resource::<UiStatus>();
    assert!(status.errors().is_empty());
    assert_eq!(status.dropped_errors(), 0);
    let _ = bindings.pop();
}

#[test]
fn a_component_removed_and_reinserted_in_the_same_frame_keeps_its_binding() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (mut app, handle) = deferred_app(viewport, PixelFormat::Rgb888);
    let view = app.ui(test_view).unwrap();
    let source = app
        .world_mut()
        .spawn(TemperatureLabel("25.3 C".into()))
        .id();
    app.bind_text_component::<TemperatureLabel, _>(view.label, source, |t| t.0.clone())
        .unwrap();
    app.update();
    let runs = layout_runs(&app);
    handle.reset_frame();

    // Remove and re-insert the source component before the next update. The
    // removal event is seen, but the entity has the component again, so the
    // binding must survive and pick up the new value through Changed<T>.
    app.world_mut()
        .entity_mut(source)
        .remove::<TemperatureLabel>();
    app.world_mut()
        .entity_mut(source)
        .insert(TemperatureLabel("26.8 C".into()));
    app.update();

    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 1);
    assert_eq!(
        app.world()
            .resource::<ebevy_integration::UiBindings>()
            .len(),
        1
    );
    assert_eq!(widget_text(&app, view.label), "26.8 C");
    assert!(app.world().resource::<UiStatus>().errors().is_empty());
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(layout_runs(&app), runs);
    assert_eq!(stats.damage, vec![physical_bounds(&app, view.label)]);
}

#[test]
fn a_binding_registered_after_the_first_update_still_evaluates() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (mut app, handle) = deferred_app(viewport, PixelFormat::Rgb888);
    app.insert_resource(Reading {
        text: "99.9 C now".into(),
    });
    let view = app.ui(test_view).unwrap();
    app.update(); // no bindings yet: first frame is the built-in "25.3 C"
    assert_eq!(widget_text(&app, view.label), "25.3 C");
    let runs = layout_runs(&app);
    handle.reset_frame();

    // Registering later adds the generic source system to an already
    // initialized schedule; the initial value is applied immediately and the
    // next update runs layout because the measured width changed.
    app.bind_text_resource::<Reading, _>(view.label, |r| r.text.clone())
        .unwrap();
    assert_eq!(widget_text(&app, view.label), "99.9 C now");
    app.update();
    let stats = committed_stats(&app);
    assert!(
        stats.layout_ran,
        "a different-width initial value runs layout"
    );
    assert_eq!(layout_runs(&app), runs + 1);
    let label = physical_bounds(&app, view.label);
    let damage = stats.damage.clone();
    assert!(!damage.is_empty());
    assert!(damage.iter().any(|r| r.contains(label.x, label.y)));
    assert_eq!(handle.log().flushes.len(), stats.flushed_regions);

    // Later source changes are handled by the dynamically added system.
    // Same character count as the current text → paint-only.
    handle.reset_frame();
    app.world_mut().resource_mut::<Reading>().text = "88.8 C now".into();
    app.update();
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![label]);
    assert_eq!(widget_text(&app, view.label), "88.8 C now");
    assert_eq!(handle.log().flushes.len(), 1);
}
