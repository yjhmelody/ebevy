//! The same shared view (`ebevy_shared_view::dashboard_view`) in a headless Bevy
//! app: Resource change → Changed<Resource> → 0003 binding → local damage,
//! plus action → observer → Resource → same-frame local redraw.

mod support;

use bevy_app::App;
use bevy_ecs::prelude::*;
use ebevy_integration::{
    ActionId, AppUiExt, Color, EmbeddedUiPlugin, LogicalSize, PhysicalRect, PixelFormat, UiAction,
    UiActionEvent, UiRuntime, UiStatus,
};
use ebevy_shared_view::{
    ACTION_REFRESH, DashboardState, UPDATED_CARD_FILL, UPDATED_STATUS, UPDATED_TEMPERATURE,
    dashboard_view,
};
use support::*;

#[derive(Resource)]
struct Dashboard {
    temperature: String,
    status: String,
    accent: Color,
}

impl Dashboard {
    fn initial() -> Self {
        let initial = DashboardState::INITIAL;
        Self {
            temperature: initial.temperature.to_string(),
            status: initial.status.to_string(),
            accent: initial.card_fill,
        }
    }
}

#[test]
fn ebevy_shared_view_resource_binding_and_action_observer_in_headless_bevy() {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    app.insert_resource(Dashboard::initial());
    app.add_plugins(EmbeddedUiPlugin::deferred(info));

    // The exact same view function the desktop and mcu-sim hosts call.
    let view = app.ui(dashboard_view).unwrap();
    let temp_binding = app
        .bind_text_resource::<Dashboard, _>(view.temperature, |d| d.temperature.clone())
        .unwrap();
    let status_binding = app
        .bind_text_resource::<Dashboard, _>(view.status, |d| d.status.clone())
        .unwrap();
    let fill_binding = app
        .bind_fill_resource::<Dashboard, _>(view.card, |d| d.accent)
        .unwrap();
    assert_eq!(
        app.world().resource::<UiRuntime>().action_for(view.refresh),
        Some(ACTION_REFRESH)
    );
    app.insert_ui_surface(surface).unwrap();

    app.update();
    let stats = committed_stats(&app);
    assert!(stats.layout_ran);
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 240, 240)]);
    assert_eq!(layout_runs(&app), 1);
    assert_eq!(widget_text(&app, view.temperature), "25.3 C");

    // --- action observer changes a Resource; binding + paint happen in the
    // same App::update() ------------------------------------------------------
    app.init_resource::<ClickCount>();
    app.add_observer(
        |event: On<UiActionEvent>,
         mut dashboard: ResMut<Dashboard>,
         mut clicks: ResMut<ClickCount>| {
            if event.tag == Some(ACTION_REFRESH) {
                clicks.0 += 1;
                dashboard.temperature = UPDATED_TEMPERATURE.to_string();
            }
        },
    );
    let temp_bounds = physical_bounds(&app, view.temperature);
    let before_click = frame_rgb(&app);
    handle.reset_frame();
    app.enqueue_ui_action(UiAction::Click(view.refresh))
        .unwrap();
    app.update();

    assert_eq!(app.world().resource::<ClickCount>().0, 1);
    assert_eq!(widget_text(&app, view.temperature), UPDATED_TEMPERATURE);
    let stats = committed_stats(&app);
    assert!(
        !stats.layout_ran,
        "same-size temperature text is paint-only"
    );
    assert_eq!(stats.damage, vec![temp_bounds]);
    assert_eq!(layout_runs(&app), 1);
    let log = handle.log();
    assert_eq!((log.begins, log.ends), (1, 1));
    assert_eq!(log.flushes.len(), 1);
    assert_eq!(log.flushes[0].region, temp_bounds);
    drop(log);
    let changed = changed_pixels(&before_click, &frame_rgb(&app), 240, 240);
    assert!(!changed.is_empty());
    assert_changes_within(&changed, &[temp_bounds]);

    // --- fill-only Resource change: no layout, only the card's bounds --------
    let card_bounds = physical_bounds(&app, view.card);
    let before_fill = frame_rgb(&app);
    handle.reset_frame();
    app.world_mut().resource_mut::<Dashboard>().accent = UPDATED_CARD_FILL;
    app.update();
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![card_bounds]);
    assert_eq!(layout_runs(&app), 1);
    assert_eq!(handle.log().flushes.len(), 1);
    assert_eq!(handle.log().flushes[0].region, card_bounds);
    let changed = changed_pixels(&before_fill, &frame_rgb(&app), 240, 240);
    assert!(!changed.is_empty());
    assert_changes_within(&changed, &[card_bounds]);

    // --- status text changes measured width: layout and old ∪ new damage -----
    let old_status = physical_bounds(&app, view.status);
    handle.reset_frame();
    app.world_mut().resource_mut::<Dashboard>().status = UPDATED_STATUS.to_string();
    app.update();
    let stats = committed_stats(&app);
    assert!(stats.layout_ran, "a measured-size change runs layout");
    assert_eq!(layout_runs(&app), 2);
    let new_status = physical_bounds(&app, view.status);
    assert_ne!(old_status, new_status);
    let damage = stats.damage.clone();
    assert!(
        damage
            .iter()
            .any(|r| r.contains(old_status.x, old_status.y))
    );
    assert!(
        damage
            .iter()
            .any(|r| r.contains(new_status.x, new_status.y))
    );
    assert!(current_damage(&app).is_empty());

    // --- same-value write through DerefMut: adapter evaluates, runtime gate
    // suppresses damage -------------------------------------------------------
    handle.reset_frame();
    app.world_mut().resource_mut::<Dashboard>().status = UPDATED_STATUS.to_string();
    app.update();
    let stats = committed_stats(&app);
    assert!(stats.damage.is_empty(), "same-value write causes no damage");
    assert!(!stats.layout_ran);
    assert_eq!(handle.log().begins, 0);
    assert_eq!(layout_runs(&app), 2);

    // The three bindings are still registered and the last frame was quiet.
    assert_eq!(app.world().resource::<UiRuntime>().binding_count(), 3);
    assert!(matches!(
        app.world().resource::<UiStatus>().last,
        Some(ebevy_integration::PresentOutcome::Committed(_))
    ));
    let _ = (temp_binding, status_binding, fill_binding, ActionId(1));
}

#[derive(Resource, Default)]
struct ClickCount(usize);
