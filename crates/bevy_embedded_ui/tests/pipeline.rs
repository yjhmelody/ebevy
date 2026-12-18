//! Headless `App::update()` pipeline tests: build → bind → layout → paint →
//! present → ack, schedule order, surface failure/retry and typed setup errors.

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bevy_app::{App, PostUpdate, PreUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_embedded_ui::{
    AppUiExt, Color, EmbeddedUiPlugin, LogicalSize, PhysicalRect, PixelFormat, PresentOutcome,
    SurfaceError, UiBridgeError, UiErrorKind, UiLimits, UiRuntime, UiSet, UiStatus,
};
use embedded_ui_core::{Edges, LayoutStyle};
use embedded_ui_render::Persistence;
use embedded_ui_widgets::Widget;
use support::*;

#[derive(Resource)]
struct Palette {
    accent: Color,
}

#[derive(Resource)]
struct Reading {
    text: String,
}

#[test]
fn headless_update_builds_layouts_paints_presents_and_acks() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    app.add_plugins(EmbeddedUiPlugin::deferred(info));
    let view = app.ui(test_view).unwrap();
    app.insert_ui_surface(surface).unwrap();
    assert_eq!(app.world().resource::<UiRuntime>().node_count(), 5);

    app.update();

    let ui = app.world().resource::<UiRuntime>();
    assert_eq!(ui.layout_runs(), 1);
    assert!(ui.bounds(view.root).is_some());
    assert!(ui.bounds(view.card).is_some());
    assert!(
        ui.damage().is_empty(),
        "a successful end acknowledges damage"
    );
    assert!(!ui.tree().layout_dirty());

    let status = app.world().resource::<UiStatus>();
    assert_eq!(status.frames, 1);
    assert!(status.layout_error.is_none());
    match status.last.as_ref().expect("present ran") {
        PresentOutcome::Committed(stats) => {
            assert!(stats.layout_ran);
            assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 240, 240)]);
            assert_eq!(stats.flushed_regions, 1);
            assert_eq!(stats.flushed_bytes, 240 * 240 * 3);
        }
        other => panic!("expected a committed frame, got {other:?}"),
    }

    let log = handle.log();
    assert_eq!(log.begins, 1);
    assert_eq!(log.ends, 1);
    assert_eq!(log.aborts, 0);
    assert_eq!(log.flushes.len(), 1);
    assert_eq!(log.flushes[0].region, PhysicalRect::new(0, 0, 240, 240));
    assert_eq!(log.flushes[0].width, 240);
    assert_eq!(log.flushes[0].height, 240);
    assert_eq!(log.flushes[0].origin, (0, 0));
    assert_eq!(log.flushes[0].stride, 240 * 3);
    assert_eq!(log.flushes[0].format, PixelFormat::Rgb888);
    drop(log);

    // An idle second frame must not lay out, begin, flush or end.
    handle.reset_frame();
    app.update();
    let stats = committed_stats(&app);
    assert!(stats.damage.is_empty());
    assert!(!stats.layout_ran);
    assert_eq!(layout_runs(&app), 1);
    let log = handle.log();
    assert_eq!(log.begins, 0);
    assert_eq!(log.ends, 0);
    assert_eq!(log.flushes.len(), 0);
}

#[test]
fn fill_only_resource_change_is_paint_only_and_damages_only_that_node() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    // Matches Theme::DARK.surface, the panel's initial fill.
    app.insert_resource(Palette {
        accent: Color::rgb(25, 35, 46),
    });
    app.add_plugins(EmbeddedUiPlugin::deferred(info));
    let view = app.ui(test_view).unwrap();
    app.bind_fill_resource::<Palette, _>(view.card, |p| p.accent)
        .unwrap();
    app.insert_ui_surface(surface).unwrap();
    app.update();

    let card = physical_bounds(&app, view.card);
    assert_eq!(layout_runs(&app), 1);
    assert_eq!(handle.log().flushes.len(), 1);
    let before = frame_rgb(&app);
    handle.reset_frame();

    app.world_mut().resource_mut::<Palette>().accent = Color::rgb(60, 70, 80);
    app.update();

    let stats = committed_stats(&app);
    assert!(!stats.layout_ran, "a fill change must not run layout");
    assert_eq!(
        stats.damage,
        vec![card],
        "only the card's bounds are damaged"
    );
    assert_eq!(layout_runs(&app), 1, "layout runs unchanged");
    assert!(current_damage(&app).is_empty(), "damage was acknowledged");

    let log = handle.log();
    assert_eq!((log.begins, log.ends, log.aborts), (1, 1, 0));
    assert_eq!(log.flushes.len(), 1);
    assert_eq!(log.flushes[0].region, card);
    drop(log);

    let after = frame_rgb(&app);
    let changed = changed_pixels(&before, &after, 240, 240);
    assert!(!changed.is_empty(), "the card fill visibly changed");
    assert_changes_within(&changed, &[card]);
    assert!(
        changed
            .iter()
            .all(|&(x, y)| card.contains(i32::from(x), i32::from(y))),
        "no pixel outside the card may change"
    );
}

#[test]
fn same_value_resource_write_produces_no_damage_or_surface_calls() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    app.insert_resource(Palette {
        accent: Color::rgb(25, 35, 46),
    });
    app.insert_resource(Reading {
        text: "25.3 C".into(),
    });
    app.add_plugins(EmbeddedUiPlugin::deferred(info));
    let view = app.ui(test_view).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    app.bind_fill_resource::<Palette, _>(view.card, |p| p.accent)
        .unwrap();
    app.bind_text_resource::<Reading, _>(view.label, move |r| {
        counted.fetch_add(1, Ordering::SeqCst);
        r.text.clone()
    })
    .unwrap();
    app.insert_ui_surface(surface).unwrap();
    app.update();

    let before = frame_rgb(&app);
    handle.reset_frame();
    calls.store(0, Ordering::SeqCst);

    // Writing the same values through DerefMut marks the Bevy sources as
    // changed, so the adapter evaluates them; value equality must gate the
    // runtime invalidation (no damage, no layout, no surface call).
    app.world_mut().resource_mut::<Palette>().accent = Color::rgb(25, 35, 46);
    app.world_mut().resource_mut::<Reading>().text = "25.3 C".to_string();
    app.update();

    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "the changed text source was evaluated once"
    );
    let stats = committed_stats(&app);
    assert!(stats.damage.is_empty(), "same-value writes cause no damage");
    assert!(!stats.layout_ran);
    assert_eq!(layout_runs(&app), 1);
    assert!(current_damage(&app).is_empty());
    let log = handle.log();
    assert_eq!(log.begins, 0, "idle frame must not begin a transaction");
    assert_eq!(log.ends, 0);
    assert_eq!(log.flushes.len(), 0);
    drop(log);
    assert_eq!(frame_rgb(&app), before, "pixels are untouched");
}

#[test]
fn text_change_is_paint_only_until_the_measured_size_changes() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    app.insert_resource(Reading {
        text: "25.3 C".into(),
    });
    app.add_plugins(EmbeddedUiPlugin::deferred(info));
    let view = app.ui(test_view).unwrap();
    app.bind_text_resource::<Reading, _>(view.label, |r| r.text.clone())
        .unwrap();
    app.insert_ui_surface(surface).unwrap();
    app.update();

    let old_bounds = physical_bounds(&app, view.label);
    let before = frame_rgb(&app);
    handle.reset_frame();

    // Same character count → same measured size → paint only.
    app.world_mut().resource_mut::<Reading>().text = "26.8 C".to_string();
    app.update();
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran, "same-size text must not relayout");
    assert_eq!(layout_runs(&app), 1);
    assert_eq!(stats.damage, vec![old_bounds]);
    assert_eq!(widget_text(&app, view.label), "26.8 C");
    let log = handle.log();
    assert_eq!(log.flushes.len(), 1);
    assert_eq!(log.flushes[0].region, old_bounds);
    assert_eq!((log.begins, log.ends), (1, 1));
    drop(log);
    let after = frame_rgb(&app);
    let changed = changed_pixels(&before, &after, 240, 240);
    assert!(!changed.is_empty());
    assert_changes_within(&changed, &[old_bounds]);

    // A longer string changes the measured width → layout runs and the old
    // and new bounds (plus moved siblings) are damaged.
    handle.reset_frame();
    app.world_mut().resource_mut::<Reading>().text = "26.8 C and more".to_string();
    app.update();
    let stats = committed_stats(&app);
    assert!(stats.layout_ran, "a measured-size change runs layout");
    assert_eq!(layout_runs(&app), 2);
    assert_eq!(widget_text(&app, view.label), "26.8 C and more");
    let new_bounds = physical_bounds(&app, view.label);
    assert_ne!(new_bounds, old_bounds);
    let damage = stats.damage.clone();
    assert!(
        damage
            .iter()
            .any(|r| r.contains(old_bounds.x, old_bounds.y))
    );
    assert!(
        damage
            .iter()
            .any(|r| r.contains(new_bounds.x, new_bounds.y))
    );
    assert!(current_damage(&app).is_empty());
    assert!(!handle.log().flushes.is_empty());
}

#[test]
fn only_the_changed_source_is_evaluated() {
    #[derive(Resource)]
    struct Temperature {
        value: String,
    }
    #[derive(Resource)]
    struct Other {
        value: String,
    }

    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    app.insert_resource(Temperature {
        value: "25.3 C".into(),
    });
    app.insert_resource(Other {
        value: "Refresh".into(),
    });
    app.add_plugins(EmbeddedUiPlugin::deferred(info));
    let view = app.ui(test_view).unwrap();

    let temp_calls = Arc::new(AtomicUsize::new(0));
    let other_calls = Arc::new(AtomicUsize::new(0));
    {
        let counter = temp_calls.clone();
        app.bind_text_resource::<Temperature, _>(view.label, move |t| {
            counter.fetch_add(1, Ordering::SeqCst);
            t.value.clone()
        })
        .unwrap();
    }
    {
        let counter = other_calls.clone();
        app.bind_text_resource::<Other, _>(view.button, move |o| {
            counter.fetch_add(1, Ordering::SeqCst);
            o.value.clone()
        })
        .unwrap();
    }
    app.insert_ui_surface(surface).unwrap();
    app.update();

    handle.reset_frame();
    temp_calls.store(0, Ordering::SeqCst);
    other_calls.store(0, Ordering::SeqCst);

    // Change only Temperature: the Other resource system must return early
    // (not changed) and its projection must never run.
    app.world_mut().resource_mut::<Temperature>().value = "26.8 C".to_string();
    app.update();
    assert_eq!(temp_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        other_calls.load(Ordering::SeqCst),
        0,
        "bindings of an unchanged source are not evaluated"
    );
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![physical_bounds(&app, view.label)]);
    assert_eq!(widget_text(&app, view.label), "26.8 C");
    assert_eq!(widget_text(&app, view.button), "Refresh");

    // Change only Other, to the same value: its projection runs, value
    // equality gates the runtime invalidation, and the text source is not
    // evaluated at all.
    handle.reset_frame();
    temp_calls.store(0, Ordering::SeqCst);
    other_calls.store(0, Ordering::SeqCst);
    app.world_mut().resource_mut::<Other>().value = "Refresh".to_string();
    app.update();
    assert_eq!(other_calls.load(Ordering::SeqCst), 1);
    assert_eq!(temp_calls.load(Ordering::SeqCst), 0);
    let stats = committed_stats(&app);
    assert!(stats.damage.is_empty());
    assert_eq!(handle.log().begins, 0);
    assert_eq!(layout_runs(&app), 1);
}

#[test]
fn damaged_frames_without_a_surface_install_keep_damage_until_retry() {
    let info = bevy_embedded_ui::SurfaceInfo::new(
        LogicalSize::new(240.0, 240.0),
        1.0,
        PixelFormat::Rgb888,
    );
    let mut app = App::new();
    app.add_plugins(EmbeddedUiPlugin::deferred(info));
    app.ui(test_view).unwrap();
    app.update();

    let status = app.world().resource::<UiStatus>();
    assert!(
        matches!(
            status.last,
            Some(PresentOutcome::Failed(UiBridgeError::Runtime(
                UiErrorKind::Surface(SurfaceError::Unavailable)
            )))
        ),
        "missing surface is reported as a typed error, got {:?}",
        status.last
    );
    assert!(!status.errors().is_empty());
    assert!(status.layout_error.is_none());
    assert_eq!(layout_runs(&app), 1, "layout still ran");
    assert!(!current_damage(&app).is_empty(), "damage stays pending");

    // A mismatched surface is rejected without replacing the placeholder.
    let (wrong, _) = SharedSurface::new(LogicalSize::new(320.0, 240.0), 1.0, PixelFormat::Rgb888);
    let error = app.insert_ui_surface(wrong).unwrap_err();
    assert!(
        matches!(error, UiBridgeError::SurfaceInfoMismatch { .. }),
        "got {error:?}"
    );
    assert!(!current_damage(&app).is_empty());

    // Installing a matching, non-Send surface lets the retry commit.
    let (surface, handle) =
        SharedSurface::new(LogicalSize::new(240.0, 240.0), 1.0, PixelFormat::Rgb888);
    app.insert_ui_surface(surface).unwrap();
    app.update();
    let stats = committed_stats(&app);
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 240, 240)]);
    assert!(current_damage(&app).is_empty());
    let log = handle.log();
    assert_eq!((log.begins, log.ends, log.aborts), (1, 1, 0));
    assert_eq!(log.flushes.len(), 1);
}

#[test]
fn surface_failures_are_reported_keep_damage_and_retry() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    app.insert_resource(Palette {
        accent: Color::rgb(25, 35, 46),
    });
    app.add_plugins(EmbeddedUiPlugin::deferred(info));
    let view = app.ui(test_view).unwrap();
    app.bind_fill_resource::<Palette, _>(view.card, |p| p.accent)
        .unwrap();
    app.insert_ui_surface(surface).unwrap();
    app.update();
    let card = physical_bounds(&app, view.card);
    let runs_before = layout_runs(&app);
    assert_eq!(runs_before, 1);
    handle.reset_frame();

    // --- failed begin: no paint, no flush, no end, no abort -----------------
    app.world_mut().resource_mut::<Palette>().accent = Color::rgb(60, 70, 80);
    let before = frame_rgb(&app);
    handle.fails().borrow_mut().fail_next_begin = true;
    app.update();
    {
        let status = app.world().resource::<UiStatus>();
        assert!(matches!(
            status.last,
            Some(PresentOutcome::Failed(UiBridgeError::Runtime(
                UiErrorKind::Surface(SurfaceError::Failed(_))
            )))
        ));
        assert!(
            status
                .errors()
                .iter()
                .any(|error| matches!(error, UiBridgeError::Runtime(UiErrorKind::Surface(_)))),
            "surface errors are retained in the bounded error log"
        );
    }
    assert!(
        !current_damage(&app).is_empty(),
        "damage kept after failed begin"
    );
    assert_eq!(layout_runs(&app), runs_before);
    {
        let log = handle.log();
        assert_eq!(log.begins, 1);
        assert_eq!(log.ends, 0);
        assert_eq!(log.aborts, 0, "begin failure needs no abort");
        assert_eq!(log.flushes.len(), 0);
    }
    assert_eq!(
        frame_rgb(&app),
        before,
        "a failed begin happens before any paint"
    );

    handle.reset_frame();
    app.update();
    let stats = committed_stats(&app);
    assert_eq!(stats.damage, vec![card]);
    assert!(current_damage(&app).is_empty());
    assert_eq!(handle.log().flushes.len(), 1);
    assert_eq!((handle.log().begins, handle.log().ends), (1, 1));

    // --- failed flush: abort, damage kept, retry commits --------------------
    handle.reset_frame();
    app.world_mut().resource_mut::<Palette>().accent = Color::rgb(70, 80, 90);
    handle.fails().borrow_mut().fail_next_flush = true;
    app.update();
    {
        let status = app.world().resource::<UiStatus>();
        assert!(matches!(
            status.last,
            Some(PresentOutcome::Failed(UiBridgeError::Runtime(
                UiErrorKind::Surface(SurfaceError::Failed(_))
            )))
        ));
    }
    assert!(!current_damage(&app).is_empty());
    {
        let log = handle.log();
        assert_eq!(log.begins, 1);
        assert_eq!(log.aborts, 1);
        assert_eq!(log.ends, 0);
        assert_eq!(log.flushes.len(), 0);
    }
    handle.reset_frame();
    app.update();
    let stats = committed_stats(&app);
    assert_eq!(stats.damage, vec![card]);
    assert!(current_damage(&app).is_empty());
    assert_eq!(
        (handle.log().begins, handle.log().ends, handle.log().aborts),
        (1, 1, 0)
    );

    // --- failed end: abort, damage kept, retry commits ----------------------
    handle.reset_frame();
    app.world_mut().resource_mut::<Palette>().accent = Color::rgb(80, 90, 100);
    handle.fails().borrow_mut().fail_next_end = true;
    app.update();
    {
        let status = app.world().resource::<UiStatus>();
        assert!(matches!(
            status.last,
            Some(PresentOutcome::Failed(UiBridgeError::Runtime(
                UiErrorKind::Surface(SurfaceError::Failed(_))
            )))
        ));
    }
    assert!(!current_damage(&app).is_empty());
    {
        let log = handle.log();
        assert_eq!(log.begins, 1);
        assert_eq!(log.ends, 0);
        assert_eq!(log.aborts, 1);
        assert_eq!(log.flushes.len(), 1);
    }
    handle.reset_frame();
    app.update();
    let stats = committed_stats(&app);
    assert_eq!(stats.damage, vec![card]);
    assert!(current_damage(&app).is_empty());
    assert_eq!(
        (handle.log().begins, handle.log().ends, handle.log().aborts),
        (1, 1, 0)
    );
}

#[test]
fn content_loss_and_transient_surfaces_promote_to_full_frame() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    app.insert_resource(Palette {
        accent: Color::rgb(25, 35, 46),
    });
    app.add_plugins(EmbeddedUiPlugin::deferred(info));
    let view = app.ui(test_view).unwrap();
    app.bind_fill_resource::<Palette, _>(view.card, |p| p.accent)
        .unwrap();
    app.insert_ui_surface(surface).unwrap();
    app.update();
    handle.reset_frame();

    // Content loss is a query: the runtime requests a full repaint and only
    // a successful end acknowledges it (SharedSurface clears the flag on end).
    handle.fails().borrow_mut().needs_redraw = true;
    app.update();
    let stats = committed_stats(&app);
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 240, 240)]);
    assert!(!handle.log().needs_redraw);
    assert_eq!(handle.log().flushes.len(), 1);
    assert_eq!(
        handle.log().flushes[0].region,
        PhysicalRect::new(0, 0, 240, 240)
    );

    // Transient: any damage becomes a full-frame repaint.
    handle.reset_frame();
    handle.fails().borrow_mut().persistence = Persistence::Transient;
    app.world_mut().resource_mut::<Palette>().accent = Color::rgb(60, 70, 80);
    app.update();
    let stats = committed_stats(&app);
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 240, 240)]);
    assert_eq!(handle.log().flushes.len(), 1);
    assert_eq!(
        handle.log().flushes[0].region,
        PhysicalRect::new(0, 0, 240, 240)
    );

    // No damage: a transient surface still does not begin a transaction.
    handle.reset_frame();
    app.update();
    let stats = committed_stats(&app);
    assert!(stats.damage.is_empty());
    assert_eq!(handle.log().begins, 0);
}

#[test]
fn plugin_constructor_path_works_with_a_send_surface() {
    assert_send_surface();
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SendSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let mut app = App::new();
    app.add_plugins(EmbeddedUiPlugin::new(surface));
    let view = app.ui(test_view).unwrap();
    assert_eq!(app.world().resource::<UiRuntime>().node_count(), 5);
    app.update();
    let stats = committed_stats(&app);
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 240, 240)]);
    assert_eq!(handle.log().flushes.len(), 1);
    assert_eq!(
        view.root,
        app.world().resource::<UiRuntime>().tree().root().unwrap()
    );
}

#[test]
fn a_failed_build_rolls_back_and_reports_typed_errors() {
    let info = bevy_embedded_ui::SurfaceInfo::new(
        LogicalSize::new(240.0, 240.0),
        1.0,
        PixelFormat::Rgb888,
    );
    let mut app = App::new();
    app.add_plugins(EmbeddedUiPlugin::deferred(info).with_limits(UiLimits {
        max_nodes: 2,
        ..UiLimits::default()
    }));
    let error = app.ui(test_view).unwrap_err();
    assert!(
        matches!(
            error,
            UiBridgeError::Runtime(UiErrorKind::Tree(embedded_ui_core::TreeError::Capacity(2)))
        ),
        "got {error:?}"
    );
    let ui = app.world().resource::<UiRuntime>();
    assert_eq!(ui.node_count(), 0, "a failed build leaves no orphan nodes");
    assert!(ui.tree().root().is_none(), "a failed build leaves no root");

    // A second attempt with the same limits reports the same typed error.
    let error = app.ui(test_view).unwrap_err();
    assert!(matches!(
        error,
        UiBridgeError::Runtime(UiErrorKind::Tree(embedded_ui_core::TreeError::Capacity(2)))
    ));
}

#[test]
fn app_ui_rolls_back_a_new_root_when_the_closure_fails() {
    let info = bevy_embedded_ui::SurfaceInfo::new(
        LogicalSize::new(240.0, 240.0),
        1.0,
        PixelFormat::Rgb888,
    );
    let mut app = App::new();
    app.add_plugins(EmbeddedUiPlugin::deferred(info));
    let error = app
        .ui(|ui| -> Result<(), bevy_embedded_ui::UiError> {
            ui.root(
                LayoutStyle::column()
                    .width_percent(100.0)
                    .height_percent(100.0)
                    .padding(Edges::all(10.0)),
                |ui| {
                    ui.text("will be rolled back")?;
                    Ok(())
                },
            )?;
            Err(bevy_embedded_ui::UiError::Tree(
                embedded_ui_core::TreeError::Cycle,
            ))
        })
        .unwrap_err();
    assert!(
        matches!(
            error,
            UiBridgeError::Runtime(UiErrorKind::Tree(embedded_ui_core::TreeError::Cycle))
        ),
        "got {error:?}"
    );
    let ui = app.world().resource::<UiRuntime>();
    assert_eq!(ui.node_count(), 0, "the half-built subtree was removed");
    assert!(ui.tree().root().is_none());
}

#[test]
fn missing_plugin_is_a_typed_error() {
    let mut app = App::new();
    let error = app.ui(test_view).unwrap_err();
    assert!(
        matches!(error, UiBridgeError::MissingPlugin),
        "got {error:?}"
    );
    let (surface, _) = SharedSurface::new(LogicalSize::new(240.0, 240.0), 1.0, PixelFormat::Rgb888);
    let error = app.insert_ui_surface(surface).unwrap_err();
    assert!(
        matches!(error, UiBridgeError::MissingPlugin),
        "got {error:?}"
    );
}

// --- schedule order --------------------------------------------------------

#[derive(Resource, Default)]
struct OrderLog(Vec<&'static str>);

#[derive(Resource)]
struct OrderText {
    value: String,
}

#[derive(Resource, Clone)]
struct OrderSurfaceHandle(SendHandle);

fn mark_input(mut log: ResMut<OrderLog>) {
    log.0.push("input");
}

fn mark_after_actions(mut log: ResMut<OrderLog>, ui: Res<UiRuntime>) {
    assert_eq!(
        ui.pending_action_count(),
        0,
        "Actions stage drained the queue"
    );
    log.0.push("actions");
}

fn mark_user(mut log: ResMut<OrderLog>, mut text: ResMut<OrderText>) {
    log.0.push("user");
    text.value = "26.8 C".to_string();
}

fn mark_plain(mut log: ResMut<OrderLog>) {
    log.0.push("plain");
}

fn mark_before_bind(
    mut log: ResMut<OrderLog>,
    ui: Res<UiRuntime>,
    status: Res<UiStatus>,
    view: Res<OrderView>,
) {
    assert_eq!(status.frames, 0, "present has not run before Bind");
    assert!(ui.damage().is_empty(), "no damage before the Layout stage");
    // The user's Update mutation is not visible to the UI until Bind runs.
    assert_eq!(widget_text_from_ui(&ui, view.label), "25.3 C");
    log.0.push("before_bind");
}

fn mark_after_bind(mut log: ResMut<OrderLog>, ui: Res<UiRuntime>, view: Res<OrderView>) {
    assert_eq!(
        widget_text_from_ui(&ui, view.label),
        "26.8 C",
        "user Update mutation reached the widget through Changed<Resource> in Bind"
    );
    log.0.push("after_bind");
}

fn mark_after_layout(mut log: ResMut<OrderLog>, ui: Res<UiRuntime>) {
    assert!(
        !ui.damage().is_empty(),
        "Layout produced damage before Paint"
    );
    assert_eq!(
        ui.layout_runs(),
        1,
        "exactly one layout pass in the first frame"
    );
    log.0.push("after_layout");
}

fn mark_after_paint(
    mut log: ResMut<OrderLog>,
    ui: Res<UiRuntime>,
    surface: Res<OrderSurfaceHandle>,
) {
    let surface = surface.0.log();
    assert_eq!(surface.begins, 1, "Paint began the transaction");
    assert_eq!(surface.ends, 0, "Present has not ended it yet");
    assert!(
        !ui.damage().is_empty(),
        "damage is still pending before Present"
    );
    drop(surface);
    log.0.push("after_paint");
}

fn mark_ack(
    mut log: ResMut<OrderLog>,
    ui: Res<UiRuntime>,
    status: Res<UiStatus>,
    surface: Res<OrderSurfaceHandle>,
) {
    let surface = surface.0.log();
    assert_eq!(surface.begins, 1);
    assert_eq!(surface.ends, 1, "Present ended the transaction before Ack");
    assert!(ui.damage().is_empty(), "damage was acknowledged by Present");
    drop(surface);
    assert!(matches!(status.last, Some(PresentOutcome::Committed(_))));
    log.0.push("ack");
}

#[derive(Resource)]
struct OrderView {
    label: embedded_ui_core::NodeId,
}

fn widget_text_from_ui(ui: &UiRuntime, node: embedded_ui_core::NodeId) -> String {
    match ui.widget(node).expect("widget") {
        Widget::Text(widget) => widget.text.clone(),
        Widget::Button(widget) => widget.label.clone(),
        Widget::Container(_) | Widget::Slider(_) => panic!("not a text node"),
    }
}

#[test]
fn named_system_sets_run_in_the_documented_order() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, send_handle) = SendSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let mut app = App::new();
    app.insert_resource(OrderLog::default());
    app.insert_resource(OrderText {
        value: "25.3 C".into(),
    });
    app.insert_resource(OrderSurfaceHandle(send_handle));
    app.add_plugins(EmbeddedUiPlugin::new(surface));
    let view = app.ui(test_view).unwrap();
    app.insert_resource(OrderView { label: view.label });
    app.bind_text_resource::<OrderText, _>(view.label, |t| t.value.clone())
        .unwrap();

    app.add_systems(PreUpdate, mark_input.in_set(UiSet::Input));
    app.add_systems(PreUpdate, mark_after_actions.after(UiSet::Actions));
    app.add_systems(Update, (mark_user.in_set(UiSet::User), mark_plain).chain());
    app.add_systems(PostUpdate, mark_before_bind.before(UiSet::Bind));
    app.add_systems(
        PostUpdate,
        mark_after_bind.after(UiSet::Bind).before(UiSet::Layout),
    );
    app.add_systems(
        PostUpdate,
        mark_after_layout.after(UiSet::Layout).before(UiSet::Paint),
    );
    app.add_systems(
        PostUpdate,
        mark_after_paint.after(UiSet::Paint).before(UiSet::Present),
    );
    app.add_systems(PostUpdate, mark_ack.in_set(UiSet::Ack));

    app.update();

    let log = app.world().resource::<OrderLog>();
    assert_eq!(
        log.0,
        vec![
            "input",
            "actions",
            "user",
            "plain",
            "before_bind",
            "after_bind",
            "after_layout",
            "after_paint",
            "ack",
        ],
        "UiSet order: Input -> Actions -> Update(user) -> Bind -> Layout -> Paint -> Present -> Ack"
    );
    // Frame 1 includes the tree's initial layout, so the whole viewport is
    // damaged; the ordering assertions above are the point of this test.
    let stats = committed_stats(&app);
    assert!(stats.layout_ran, "the first frame runs the initial layout");
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 240, 240)]);
    assert_eq!(layout_runs(&app), 1);
    assert_eq!(widget_text(&app, view.label), "26.8 C");
}

#[test]
fn layout_failure_is_observed_and_prevents_paint_present_and_ack() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    app.add_plugins(EmbeddedUiPlugin::deferred(info));
    app.ui(test_view).unwrap();
    app.insert_ui_surface(surface).unwrap();
    app.update();
    let runs = layout_runs(&app);
    let frames = app.world().resource::<UiStatus>().frames;
    handle.reset_frame();

    // Removing the root leaves a tree without a root; the next Layout stage
    // fails with LayoutError::NoRoot before any damage, paint or surface call.
    let root = app.world().resource::<UiRuntime>().tree().root().unwrap();
    app.world_mut()
        .resource_mut::<UiRuntime>()
        .remove_subtree(root)
        .unwrap();
    app.update();

    {
        let status = app.world().resource::<UiStatus>();
        assert!(
            matches!(status.last, Some(PresentOutcome::LayoutFailed)),
            "got {:?}",
            status.last
        );
        assert_eq!(status.layout_error, Some(UiErrorKind::LayoutNoRoot));
        assert_eq!(status.frames, frames + 1);
        assert!(
            status.errors().is_empty(),
            "the layout error is reported in layout_error/last, not duplicated in the error log"
        );
    }
    assert_eq!(
        layout_runs(&app),
        runs,
        "the failed pass did not count as a layout run"
    );
    assert_eq!(
        handle.log().begins,
        0,
        "a failed layout must not begin a surface transaction"
    );
    assert_eq!(handle.log().flushes.len(), 0);
    assert_eq!(handle.log().ends, 0);
    assert!(current_damage(&app).is_empty());
    assert!(app.world().resource::<UiRuntime>().tree().layout_dirty());

    // Retry still fails without side effects.
    app.update();
    assert!(matches!(
        app.world().resource::<UiStatus>().last,
        Some(PresentOutcome::LayoutFailed)
    ));
    assert_eq!(handle.log().begins, 0);

    // Rebuilding a root recovers: layout runs and a full frame commits.
    app.ui(|ui| {
        ui.root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0),
            |ui| {
                ui.text("recovered")?;
                Ok(())
            },
        )?;
        Ok(())
    })
    .unwrap();
    app.update();
    let status = app.world().resource::<UiStatus>();
    assert!(
        status.layout_error.is_none(),
        "a later Layout success clears it"
    );
    assert!(matches!(status.last, Some(PresentOutcome::Committed(_))));
    assert_eq!(layout_runs(&app), runs + 1);
    let stats = committed_stats(&app);
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 240, 240)]);
    assert_eq!(handle.log().begins, 1);
    assert_eq!(handle.log().ends, 1);
    assert_eq!(handle.log().flushes.len(), 1);
    assert!(current_damage(&app).is_empty());
}
