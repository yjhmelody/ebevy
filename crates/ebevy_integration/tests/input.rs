//! 0005 headless Bevy interactions: `bevy_input` messages → `UiSet::Input` →
//! hit test/capture/focus → semantic actions → observers → bindings → local
//! damage, all in one `App::update()` without a window.

mod support;

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::*;
use bevy_input::ButtonState;
use bevy_input::keyboard::{Key as BevyKey, KeyCode, KeyboardInput, NativeKey};
use bevy_input::mouse::{MouseButton, MouseButtonInput};
use bevy_input::touch::{TouchInput, TouchPhase};
use bevy_math::Vec2;
use ebevy_integration::{
    AppUiExt, EmbeddedUiPlugin, InputError, LogicalPoint, LogicalSize, NodeId, PhysicalRect,
    PixelFormat, PointerId, PresentOutcome, RenderStats, UiAction, UiActionEvent, UiBridgeError,
    UiErrorKind, UiEvent, UiLimits, UiRuntime, UiStatus,
};
use ebevy_shared_view::{
    ACTION_APPLY, ACTION_RESET, ACTION_VOLUME, INITIAL_VOLUME_TEXT, STATUS_APPLIED, STATUS_IDLE,
    STATUS_RESET, SettingsView, settings_view,
};
use support::*;

#[derive(Resource)]
struct Panel {
    volume: f32,
    status: String,
    applies: usize,
    resets: usize,
}

impl Panel {
    fn initial() -> Self {
        Self {
            volume: ebevy_shared_view::INITIAL_VOLUME,
            status: STATUS_IDLE.to_string(),
            applies: 0,
            resets: 0,
        }
    }
}

#[derive(Resource, Default)]
struct Seen(Vec<UiActionEvent>);

fn find_slider(ui: &UiRuntime) -> Option<NodeId> {
    ui.tree()
        .iter()
        .find_map(|(id, _)| (ui.action_for(id) == Some(ACTION_VOLUME)).then_some(id))
}

fn build_app_with(limits: UiLimits, input_plugin: bool) -> (App, SharedHandle, SettingsView) {
    let viewport = LogicalSize::new(240.0, 240.0);
    let (surface, handle) = SharedSurface::new(viewport, 1.0, PixelFormat::Rgb888);
    let info = surface.info();
    let mut app = App::new();
    app.insert_resource(Panel::initial());
    app.init_resource::<Seen>();
    if input_plugin {
        app.add_plugins(bevy_input::InputPlugin);
    }
    app.add_plugins(EmbeddedUiPlugin::deferred(info).with_limits(limits));
    let view = app.ui(settings_view).unwrap();
    app.bind_text_resource::<Panel, _>(view.status, |panel| panel.status.clone())
        .unwrap();
    app.bind_text_resource::<Panel, _>(view.volume_value, |panel| format!("{:.0}%", panel.volume))
        .unwrap();
    app.insert_ui_surface(surface).unwrap();
    app.add_observer(
        |event: On<UiActionEvent>,
         mut panel: ResMut<Panel>,
         mut ui: ResMut<UiRuntime>,
         mut seen: ResMut<Seen>| {
            seen.0.push(*event);
            // Dispatch by the opaque node tag: this keeps working even after
            // the whole tree was removed and rebuilt with fresh NodeIds.
            match (event.action, event.tag) {
                (UiAction::Click(_), Some(ACTION_APPLY)) => {
                    panel.applies += 1;
                    panel.status = STATUS_APPLIED.to_string();
                }
                (UiAction::Click(_), Some(ACTION_RESET)) => {
                    if let Some(slider) = find_slider(&ui) {
                        let _ = ui.set_slider_value(slider, ebevy_shared_view::INITIAL_VOLUME);
                    }
                    panel.volume = ebevy_shared_view::INITIAL_VOLUME;
                    panel.resets += 1;
                    panel.status = STATUS_RESET.to_string();
                }
                (UiAction::ValueChanged(_, value), Some(ACTION_VOLUME)) => {
                    panel.volume = value;
                }
                _ => {}
            }
        },
    );
    app.update();
    (app, handle, view)
}

fn build_app() -> (App, SharedHandle, SettingsView) {
    build_app_with(UiLimits::default(), false)
}

fn node_center(app: &App, node: NodeId) -> LogicalPoint {
    let rect = logical_bounds(app, node);
    LogicalPoint::new(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5)
}

fn keyboard(app: &mut App, key_code: KeyCode, state: ButtonState) {
    let logical_key = match key_code {
        KeyCode::Tab => BevyKey::Tab,
        KeyCode::Enter | KeyCode::NumpadEnter => BevyKey::Enter,
        KeyCode::Space => BevyKey::Space,
        KeyCode::Escape => BevyKey::Escape,
        KeyCode::ArrowLeft => BevyKey::ArrowLeft,
        KeyCode::ArrowRight => BevyKey::ArrowRight,
        KeyCode::ArrowUp => BevyKey::ArrowUp,
        KeyCode::ArrowDown => BevyKey::ArrowDown,
        KeyCode::ShiftLeft | KeyCode::ShiftRight => BevyKey::Shift,
        KeyCode::ControlLeft | KeyCode::ControlRight => BevyKey::Control,
        KeyCode::AltLeft | KeyCode::AltRight => BevyKey::Alt,
        _ => BevyKey::Unidentified(NativeKey::Unidentified),
    };
    app.world_mut().write_message(KeyboardInput {
        key_code,
        logical_key,
        state,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
}

fn tap_key(app: &mut App, key_code: KeyCode) {
    keyboard(app, key_code, ButtonState::Pressed);
    keyboard(app, key_code, ButtonState::Released);
}

fn mouse_button(app: &mut App, state: ButtonState) {
    app.world_mut().write_message(MouseButtonInput {
        button: MouseButton::Left,
        state,
        window: Entity::PLACEHOLDER,
    });
}

fn touch(app: &mut App, phase: TouchPhase, id: u64, position: LogicalPoint) {
    app.world_mut().write_message(TouchInput {
        phase,
        position: Vec2::new(position.x, position.y),
        window: Entity::PLACEHOLDER,
        force: None,
        id,
    });
}

fn slider_x(app: &App, node: NodeId, value: f32) -> f32 {
    let rect = logical_bounds(app, node);
    let half = 5.0_f32.min(rect.width * 0.5);
    let start = rect.x + half;
    let end = rect.right() - half;
    start
        + (value - ebevy_shared_view::VOLUME_MIN)
            / (ebevy_shared_view::VOLUME_MAX - ebevy_shared_view::VOLUME_MIN)
            * (end - start)
}

fn slider_point(app: &App, node: NodeId, value: f32) -> LogicalPoint {
    let rect = logical_bounds(app, node);
    LogicalPoint::new(slider_x(app, node, value), rect.y + rect.height * 0.5)
}

const FULL: PhysicalRect = PhysicalRect::new(0, 0, 240, 240);

fn assert_local(stats: &RenderStats, label: &str) {
    assert!(
        stats.damage.iter().all(|region| *region != FULL),
        "{label}: must not fall back to a full-screen repaint: {:?}",
        stats.damage
    );
}

fn has_error(app: &App, predicate: impl Fn(&UiBridgeError) -> bool) -> bool {
    app.world()
        .resource::<UiStatus>()
        .errors()
        .iter()
        .any(predicate)
}

#[test]
fn pointer_click_in_the_input_stage_activates_apply_and_updates_bound_status_same_frame() {
    let (mut app, handle, view) = build_app();
    assert_eq!(layout_runs(&app), 1);
    assert_eq!(widget_text(&app, view.status), STATUS_IDLE);
    let apply_center = node_center(&app, view.apply);
    let apply_bounds = physical_bounds(&app, view.apply);
    let status_bounds = physical_bounds(&app, view.status);

    // A windowed host forwards the logical cursor position; the mouse button
    // messages themselves carry no position.
    app.set_ui_pointer_position(apply_center).unwrap();
    mouse_button(&mut app, ButtonState::Pressed);
    mouse_button(&mut app, ButtonState::Released);
    let before = frame_rgb(&app);
    handle.reset_frame();
    app.update();

    // Input → Actions → observer → Resource → Bind → Paint, same update.
    assert_eq!(app.world().resource::<Panel>().applies, 1);
    assert_eq!(widget_text(&app, view.status), STATUS_APPLIED);
    assert_eq!(widget_text(&app, view.volume_value), INITIAL_VOLUME_TEXT);
    let stats = committed_stats(&app);
    assert!(
        !stats.layout_ran,
        "button states and same-length status text are paint-only"
    );
    assert_eq!(layout_runs(&app), 1);
    assert!(
        stats.damage.contains(&apply_bounds),
        "the clicked button's focus/press feedback is damaged: {:?}",
        stats.damage
    );
    assert!(
        stats.damage.contains(&status_bounds),
        "the bound status text is damaged in the same frame: {:?}",
        stats.damage
    );
    assert_local(&stats, "apply click");
    let log = handle.log();
    assert_eq!((log.begins, log.ends, log.aborts), (1, 1, 0));
    let flushed: Vec<PhysicalRect> = log.flushes.iter().map(|flush| flush.region).collect();
    assert_eq!(flushed, stats.damage);
    drop(log);
    let changed = changed_pixels(&before, &frame_rgb(&app), 240, 240);
    assert!(!changed.is_empty());
    assert_changes_within(&changed, &stats.damage);

    let ui = app.world().resource::<UiRuntime>();
    assert_eq!(ui.focused(), Some(view.apply));
    assert_eq!(ui.captured(), None);
    assert_eq!(ui.hovered(), Some(view.apply));
    let seen = &app.world().resource::<Seen>().0;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].action, UiAction::Click(view.apply));
    assert_eq!(seen[0].tag, Some(ACTION_APPLY));

    // The next update is idle: no damage, no Surface calls, no layout.
    handle.reset_frame();
    app.update();
    let stats = committed_stats(&app);
    assert!(stats.damage.is_empty());
    assert!(!stats.layout_ran);
    assert_eq!(handle.log().begins, 0);
    assert_eq!(handle.log().ends, 0);
    assert_eq!(layout_runs(&app), 1);
}

#[test]
fn keyboard_tab_arrows_enter_and_space_drive_the_panel_in_headless_bevy() {
    let (mut app, handle, view) = build_app();
    let slider_bounds = physical_bounds(&app, view.slider);
    let label_bounds = physical_bounds(&app, view.volume_value);
    let apply_bounds = physical_bounds(&app, view.apply);
    let reset_bounds = physical_bounds(&app, view.reset);
    let status_bounds = physical_bounds(&app, view.status);

    // Tab from the neutral state → slider (tree-order focus).
    tap_key(&mut app, KeyCode::Tab);
    app.update();
    assert_eq!(
        app.world().resource::<UiRuntime>().focused(),
        Some(view.slider)
    );
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![slider_bounds]);
    assert_local(&stats, "tab to slider");
    handle.reset_frame();

    // ArrowRight steps the focused slider: ValueChanged → observer → bound
    // "55%" label; damage is the slider + label only.
    tap_key(&mut app, KeyCode::ArrowRight);
    app.update();
    assert_eq!(app.world().resource::<Panel>().volume, 55.0);
    assert_eq!(widget_text(&app, view.volume_value), "55%");
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(layout_runs(&app), 1);
    assert!(stats.damage.contains(&slider_bounds), "{:?}", stats.damage);
    assert!(stats.damage.contains(&label_bounds), "{:?}", stats.damage);
    assert_local(&stats, "arrow right");
    let seen = &app.world().resource::<Seen>().0;
    assert_eq!(
        seen.last().unwrap().action,
        UiAction::ValueChanged(view.slider, 55.0)
    );
    assert_eq!(seen.last().unwrap().tag, Some(ACTION_VOLUME));
    handle.reset_frame();

    tap_key(&mut app, KeyCode::ArrowRight);
    app.update();
    assert_eq!(app.world().resource::<Panel>().volume, 60.0);
    assert_eq!(widget_text(&app, view.volume_value), "60%");
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert!(stats.damage.contains(&slider_bounds));
    assert!(stats.damage.contains(&label_bounds));
    handle.reset_frame();

    // Tab → Apply, Enter activates it (Click), the status resource changes and
    // its bound text is updated in the same frame.
    tap_key(&mut app, KeyCode::Tab);
    app.update();
    assert_eq!(
        app.world().resource::<UiRuntime>().focused(),
        Some(view.apply)
    );
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert!(
        stats.damage.contains(&slider_bounds),
        "old focus ring erased"
    );
    assert!(stats.damage.contains(&apply_bounds), "new focus ring drawn");
    handle.reset_frame();

    keyboard(&mut app, KeyCode::Enter, ButtonState::Pressed);
    app.update();
    assert_eq!(app.world().resource::<Panel>().applies, 1);
    assert_eq!(widget_text(&app, view.status), STATUS_APPLIED);
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(layout_runs(&app), 1);
    assert!(stats.damage.contains(&apply_bounds));
    assert!(stats.damage.contains(&status_bounds));
    assert_local(&stats, "enter apply");
    assert!(app.world().resource::<UiRuntime>().is_pressed(view.apply));
    handle.reset_frame();

    keyboard(&mut app, KeyCode::Enter, ButtonState::Released);
    app.update();
    assert!(!app.world().resource::<UiRuntime>().is_pressed(view.apply));
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![apply_bounds], "pressed visual released");
    handle.reset_frame();

    // Tab → Reset, Space activates it: Click(reset) → the observer resets the
    // slider and status (all paint-only, all local).
    tap_key(&mut app, KeyCode::Tab);
    app.update();
    assert_eq!(
        app.world().resource::<UiRuntime>().focused(),
        Some(view.reset)
    );
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert!(stats.damage.contains(&apply_bounds));
    assert!(stats.damage.contains(&reset_bounds));
    handle.reset_frame();

    keyboard(&mut app, KeyCode::Space, ButtonState::Pressed);
    app.update();
    assert_eq!(app.world().resource::<Panel>().resets, 1);
    assert_eq!(app.world().resource::<Panel>().volume, 50.0);
    assert_eq!(widget_text(&app, view.volume_value), INITIAL_VOLUME_TEXT);
    assert_eq!(widget_text(&app, view.status), STATUS_RESET);
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran, "reset state changes must not relayout");
    assert_eq!(layout_runs(&app), 1);
    assert!(stats.damage.contains(&reset_bounds), "{:?}", stats.damage);
    assert!(stats.damage.contains(&slider_bounds), "{:?}", stats.damage);
    assert!(stats.damage.contains(&label_bounds), "{:?}", stats.damage);
    assert!(stats.damage.contains(&status_bounds), "{:?}", stats.damage);
    assert_local(&stats, "space reset");
    handle.reset_frame();

    keyboard(&mut app, KeyCode::Space, ButtonState::Released);
    app.update();
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![reset_bounds]);
    handle.reset_frame();

    // Tab wraps from Reset to the slider; ArrowLeft steps it down to 45.
    tap_key(&mut app, KeyCode::Tab);
    app.update();
    assert_eq!(
        app.world().resource::<UiRuntime>().focused(),
        Some(view.slider)
    );
    handle.reset_frame();

    tap_key(&mut app, KeyCode::ArrowLeft);
    app.update();
    assert_eq!(app.world().resource::<Panel>().volume, 45.0);
    assert_eq!(widget_text(&app, view.volume_value), "45%");
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(layout_runs(&app), 1);
    assert!(stats.damage.contains(&slider_bounds));
    assert!(stats.damage.contains(&label_bounds));
    assert_local(&stats, "arrow left");
    assert_eq!(
        app.world().resource::<UiRuntime>().focused(),
        Some(view.slider)
    );
}

#[test]
fn mouse_hover_press_drag_and_release_are_local_and_capture_paired() {
    let (mut app, handle, view) = build_app();
    let slider_bounds = physical_bounds(&app, view.slider);
    let label_bounds = physical_bounds(&app, view.volume_value);
    handle.reset_frame();

    // Cursor over the slider (at 50%) → hover, paint-only.
    let p50 = slider_point(&app, view.slider, 50.0);
    let p75 = slider_point(&app, view.slider, 75.0);
    app.set_ui_pointer_position(p50).unwrap();
    app.update();
    assert_eq!(
        app.world().resource::<UiRuntime>().hovered(),
        Some(view.slider)
    );
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![slider_bounds]);
    handle.reset_frame();

    // Press at 50: capture + focus + pressed; value already 50 → no action.
    mouse_button(&mut app, ButtonState::Pressed);
    app.update();
    {
        let ui = app.world().resource::<UiRuntime>();
        assert_eq!(ui.captured(), Some(view.slider));
        assert_eq!(ui.captured_by(), Some((PointerId::MOUSE, view.slider)));
        assert_eq!(ui.focused(), Some(view.slider));
        assert!(ui.is_pressed(view.slider));
        assert_eq!(ui.slider_value(view.slider).unwrap(), 50.0);
    }
    assert_eq!(app.world().resource::<Panel>().volume, 50.0);
    assert_eq!(app.world().resource::<Seen>().0.len(), 0);
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![slider_bounds]);
    handle.reset_frame();

    // Drag to 75: the captured move emits ValueChanged; the observer updates
    // the bound label; damage stays local (slider + value label).
    app.set_ui_pointer_position(p75).unwrap();
    app.update();
    assert_eq!(app.world().resource::<Panel>().volume, 75.0);
    assert_eq!(widget_text(&app, view.volume_value), "75%");
    {
        let ui = app.world().resource::<UiRuntime>();
        assert_eq!(ui.captured(), Some(view.slider));
        assert_eq!(ui.slider_value(view.slider).unwrap(), 75.0);
    }
    let seen = &app.world().resource::<Seen>().0;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].action, UiAction::ValueChanged(view.slider, 75.0));
    assert_eq!(seen[0].tag, Some(ACTION_VOLUME));
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(layout_runs(&app), 1);
    assert!(stats.damage.contains(&slider_bounds), "{:?}", stats.damage);
    assert!(stats.damage.contains(&label_bounds), "{:?}", stats.damage);
    assert_local(&stats, "mouse drag");
    let log = handle.log();
    let flushed: Vec<PhysicalRect> = log.flushes.iter().map(|flush| flush.region).collect();
    assert_eq!(flushed, stats.damage);
    drop(log);
    handle.reset_frame();

    // Release at 75: capture ends, no extra action, hover stays on the slider.
    mouse_button(&mut app, ButtonState::Released);
    app.update();
    {
        let ui = app.world().resource::<UiRuntime>();
        assert_eq!(ui.captured(), None);
        assert_eq!(ui.hovered(), Some(view.slider));
        assert_eq!(ui.focused(), Some(view.slider));
    }
    assert_eq!(app.world().resource::<Seen>().0.len(), 1);
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![slider_bounds]);
    handle.reset_frame();

    // Moving the pointer off the slider clears hover; still local.
    app.set_ui_pointer_position(LogicalPoint::new(4.0, 4.0))
        .unwrap();
    app.update();
    assert_eq!(app.world().resource::<UiRuntime>().hovered(), None);
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![slider_bounds]);
    assert_eq!(app.world().resource::<Panel>().volume, 75.0);
}

#[test]
fn touch_messages_are_pointer_aliases_with_their_own_pointer_id() {
    let (mut app, handle, view) = build_app();
    let slider_bounds = physical_bounds(&app, view.slider);
    let label_bounds = physical_bounds(&app, view.volume_value);
    let p50 = slider_point(&app, view.slider, 50.0);
    let p75 = slider_point(&app, view.slider, 75.0);
    handle.reset_frame();

    // Touch start = primary pointer down with a touch-derived pointer id.
    touch(&mut app, TouchPhase::Started, 5, p50);
    app.update();
    {
        let ui = app.world().resource::<UiRuntime>();
        assert_eq!(ui.captured(), Some(view.slider));
        assert_eq!(ui.captured_by(), Some((PointerId::touch(5), view.slider)));
        assert_eq!(ui.focused(), Some(view.slider));
        assert_eq!(ui.slider_value(view.slider).unwrap(), 50.0);
    }
    assert_eq!(app.world().resource::<Seen>().0.len(), 0);
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![slider_bounds]);
    handle.reset_frame();

    // Touch move = captured pointer move: value changes, local damage.
    touch(&mut app, TouchPhase::Moved, 5, p75);
    app.update();
    assert_eq!(app.world().resource::<Panel>().volume, 75.0);
    assert_eq!(widget_text(&app, view.volume_value), "75%");
    let seen = &app.world().resource::<Seen>().0;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].action, UiAction::ValueChanged(view.slider, 75.0));
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert!(stats.damage.contains(&slider_bounds));
    assert!(stats.damage.contains(&label_bounds));
    assert_local(&stats, "touch move");
    handle.reset_frame();

    // Touch cancel ends the capture without a click/action; value stays.
    touch(&mut app, TouchPhase::Canceled, 5, p75);
    app.update();
    {
        let ui = app.world().resource::<UiRuntime>();
        assert_eq!(ui.captured(), None);
        assert!(!ui.is_pressed(view.slider));
        assert_eq!(ui.slider_value(view.slider).unwrap(), 75.0);
    }
    assert_eq!(app.world().resource::<Seen>().0.len(), 1);
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![slider_bounds]);
    handle.reset_frame();

    // Touch ended after a start at a different value is a normal paired
    // down/up: the start changes the value once, the end emits nothing more.
    let p60 = slider_point(&app, view.slider, 60.0);
    touch(&mut app, TouchPhase::Started, 5, p60);
    app.update();
    assert_eq!(app.world().resource::<Panel>().volume, 60.0);
    assert_eq!(
        app.world().resource::<UiRuntime>().captured(),
        Some(view.slider)
    );
    assert_eq!(app.world().resource::<Seen>().0.len(), 2);
    handle.reset_frame();
    touch(&mut app, TouchPhase::Ended, 5, p60);
    app.update();
    assert_eq!(app.world().resource::<UiRuntime>().captured(), None);
    assert_eq!(app.world().resource::<Seen>().0.len(), 2);
    assert_eq!(app.world().resource::<Panel>().volume, 60.0);
    assert_eq!(widget_text(&app, view.volume_value), "60%");
    assert_eq!(layout_runs(&app), 1);
}

#[test]
fn shift_tab_reads_modifier_state_from_bevy_input_plugin() {
    let (mut app, _handle, view) = build_app_with(UiLimits::default(), true);
    // Focus order: slider, Apply, Reset. Two Tabs land on Apply.
    tap_key(&mut app, KeyCode::Tab);
    app.update();
    assert_eq!(
        app.world().resource::<UiRuntime>().focused(),
        Some(view.slider)
    );
    tap_key(&mut app, KeyCode::Tab);
    app.update();
    assert_eq!(
        app.world().resource::<UiRuntime>().focused(),
        Some(view.apply)
    );

    // Hold Shift (InputPlugin maintains ButtonInput<KeyCode>) across frames.
    keyboard(&mut app, KeyCode::ShiftLeft, ButtonState::Pressed);
    app.update();
    assert_eq!(
        app.world().resource::<UiRuntime>().focused(),
        Some(view.apply)
    );

    // Shift+Tab goes backward: Apply → slider.
    tap_key(&mut app, KeyCode::Tab);
    app.update();
    assert_eq!(
        app.world().resource::<UiRuntime>().focused(),
        Some(view.slider),
        "Shift+Tab uses the modifier state updated by InputPlugin before UiSet::Input"
    );

    keyboard(&mut app, KeyCode::ShiftLeft, ButtonState::Released);
    app.update();
    // Without Shift, Tab goes forward again: slider → Apply.
    tap_key(&mut app, KeyCode::Tab);
    app.update();
    assert_eq!(
        app.world().resource::<UiRuntime>().focused(),
        Some(view.apply)
    );
    assert_eq!(layout_runs(&app), 1, "focus navigation never relayouts");
}

#[test]
fn layout_failure_blocks_spatial_dispatch_and_queued_events_apply_after_rebuild() {
    let (mut app, handle, view) = build_app();
    let apply_center = node_center(&app, view.apply);
    handle.reset_frame();

    // Remove the whole tree: the next update fails layout and presents nothing.
    app.world_mut()
        .resource_mut::<UiRuntime>()
        .remove_subtree(view.root)
        .unwrap();
    app.update();
    {
        let status = app.world().resource::<UiStatus>();
        assert!(matches!(status.last, Some(PresentOutcome::LayoutFailed)));
        assert_eq!(status.layout_error, Some(UiErrorKind::LayoutNoRoot));
    }
    assert_eq!(
        app.world().resource::<UiRuntime>().pending_event_count(),
        0,
        "no input was queued yet"
    );

    // Queue a full click while there is no layout; neither update may dispatch
    // it, and the events stay queued for a retry.
    app.queue_ui_event(UiEvent::pointer_down(apply_center.x, apply_center.y))
        .unwrap();
    app.queue_ui_event(UiEvent::pointer_up(apply_center.x, apply_center.y))
        .unwrap();
    app.update();
    {
        let status = app.world().resource::<UiStatus>();
        assert!(matches!(status.last, Some(PresentOutcome::LayoutFailed)));
    }
    assert_eq!(app.world().resource::<UiRuntime>().pending_event_count(), 2);
    assert_eq!(app.world().resource::<Panel>().applies, 0);
    assert_eq!(app.world().resource::<UiRuntime>().focused(), None);
    assert_eq!(app.world().resource::<UiRuntime>().captured(), None);
    assert_eq!(layout_runs(&app), 1, "failed layout passes are not counted");
    assert_eq!(app.world().resource::<Seen>().0.len(), 0);

    // Rebuild the same view; the queued down/up now hit the fresh Apply button
    // (dispatched by tag, so the fresh NodeIds work). 0003/0004 bindings are
    // released with the removed node, so the new text nodes are bound again;
    // the old adapter entries are reported as stale and dropped by Bind.
    let rebuilt = app.ui(settings_view).unwrap();
    app.bind_text_resource::<Panel, _>(rebuilt.status, |panel| panel.status.clone())
        .unwrap();
    app.bind_text_resource::<Panel, _>(rebuilt.volume_value, |panel| {
        format!("{:.0}%", panel.volume)
    })
    .unwrap();
    app.update();
    let stats = committed_stats(&app);
    assert!(
        stats.layout_ran,
        "the layout pass run by UiSet::Input's ensure_layout is reported in RenderStats"
    );
    assert_eq!(layout_runs(&app), 2);
    assert_eq!(app.world().resource::<Panel>().applies, 1);
    assert_eq!(widget_text(&app, rebuilt.status), STATUS_APPLIED);
    assert_eq!(app.world().resource::<UiRuntime>().pending_event_count(), 0);
    assert_eq!(
        stats.damage,
        vec![FULL],
        "the first frame after rebuilding the tree is a full repaint"
    );
    assert_eq!(
        app.world().resource::<UiRuntime>().focused(),
        Some(rebuilt.apply)
    );

    // Idle afterwards.
    handle.reset_frame();
    app.update();
    let stats = committed_stats(&app);
    assert!(stats.damage.is_empty());
    assert!(!stats.layout_ran);
    assert_eq!(handle.log().begins, 0);
}

#[test]
fn event_and_action_queue_overflow_are_reported_in_ui_status() {
    // --- input event queue full -------------------------------------------------
    let (mut app, _handle, view) = build_app_with(
        UiLimits {
            max_events: 2,
            ..UiLimits::default()
        },
        false,
    );
    assert_eq!(app.world().resource::<UiRuntime>().max_events(), 2);
    keyboard(&mut app, KeyCode::Tab, ButtonState::Pressed);
    keyboard(&mut app, KeyCode::Tab, ButtonState::Pressed);
    keyboard(&mut app, KeyCode::Tab, ButtonState::Pressed);
    app.update();
    // Two events fit and are processed; the third is a typed, observable
    // error and is not silently dropped into the queue.
    assert_eq!(app.world().resource::<UiRuntime>().pending_event_count(), 0);
    assert!(has_error(&app, |error| matches!(
        error,
        UiBridgeError::Runtime(UiErrorKind::Input(InputError::QueueFull { capacity: 2 }))
    )));
    assert_eq!(
        app.world().resource::<UiRuntime>().focused(),
        Some(view.apply),
        "two Tabs moved focus from the slider to Apply"
    );

    // --- action queue full while input tries to emit a click -------------------
    let (mut app, handle, view) = build_app_with(
        UiLimits {
            max_events: 2,
            ..UiLimits::default()
        },
        false,
    );
    let apply_center = node_center(&app, view.apply);
    // Pre-fill the action queue (capacity 2) before the same frame's input.
    app.enqueue_ui_action(UiAction::Click(view.apply)).unwrap();
    app.enqueue_ui_action(UiAction::Click(view.apply)).unwrap();
    app.queue_ui_event(UiEvent::pointer_down(apply_center.x, apply_center.y))
        .unwrap();
    app.queue_ui_event(UiEvent::pointer_up(apply_center.x, apply_center.y))
        .unwrap();
    handle.reset_frame();
    app.update();
    // Input dispatch stops at the full action queue with a typed error, but
    // the release is still consumed (capture/press cleared, not replayed).
    assert!(has_error(&app, |error| matches!(
        error,
        UiBridgeError::Runtime(UiErrorKind::Action(ebevy_widgets::ActionError::QueueFull {
            capacity: 2
        }))
    )));
    assert_eq!(app.world().resource::<UiRuntime>().pending_event_count(), 0);
    assert_eq!(app.world().resource::<UiRuntime>().captured(), None);
    assert_eq!(
        app.world().resource::<UiRuntime>().focused(),
        Some(view.apply)
    );
    // Actions stage then dispatches the two actions that were already queued;
    // the rejected third click is not delivered.
    assert_eq!(app.world().resource::<Panel>().applies, 2);
    let seen = &app.world().resource::<Seen>().0;
    assert_eq!(seen.len(), 2);
    assert!(
        seen.iter()
            .all(|event| event.action == UiAction::Click(view.apply))
    );
    assert_eq!(widget_text(&app, view.status), STATUS_APPLIED);
    // The input-triggered focus/press feedback is painted this frame.
    let stats = committed_stats(&app);
    assert!(!stats.layout_ran);
    assert!(
        stats.damage.contains(&physical_bounds(&app, view.apply)),
        "{:?}",
        stats.damage
    );

    // Clear the error and try again with an empty action queue: the click is
    // delivered normally.
    app.world_mut().resource_mut::<UiStatus>().clear_errors();
    app.queue_ui_event(UiEvent::pointer_down(apply_center.x, apply_center.y))
        .unwrap();
    app.queue_ui_event(UiEvent::pointer_up(apply_center.x, apply_center.y))
        .unwrap();
    app.update();
    assert_eq!(app.world().resource::<Panel>().applies, 3);
    assert_eq!(app.world().resource::<Seen>().0.len(), 3);
    assert!(
        app.world().resource::<UiStatus>().errors().is_empty(),
        "no new errors: {:?}",
        app.world().resource::<UiStatus>().errors()
    );
}

#[test]
fn mouse_buttons_without_a_tracked_pointer_position_are_reported_and_ignored() {
    let (mut app, _handle, view) = build_app();
    mouse_button(&mut app, ButtonState::Pressed);
    mouse_button(&mut app, ButtonState::Released);
    app.update();
    assert_eq!(app.world().resource::<Panel>().applies, 0);
    assert_eq!(app.world().resource::<UiRuntime>().focused(), None);
    assert!(has_error(&app, |error| matches!(
        error,
        UiBridgeError::PointerPositionUnavailable
    )));

    // Once the host provides the logical cursor position, the same messages
    // activate the button.
    let apply_center = node_center(&app, view.apply);
    app.set_ui_pointer_position(apply_center).unwrap();
    mouse_button(&mut app, ButtonState::Pressed);
    mouse_button(&mut app, ButtonState::Released);
    app.update();
    assert_eq!(app.world().resource::<Panel>().applies, 1);
    assert_eq!(widget_text(&app, view.status), STATUS_APPLIED);
}

#[test]
fn input_stage_layout_is_reported_even_when_the_action_queue_overflows() {
    let (mut app, _handle, view) = build_app_with(
        UiLimits {
            max_events: 2,
            ..UiLimits::default()
        },
        false,
    );
    let apply_center = node_center(&app, view.apply);
    let runs_before = layout_runs(&app);

    // Make layout dirty before the Input stage, as a PreUpdate user change would.
    app.world_mut()
        .resource_mut::<UiRuntime>()
        .set_text(view.status, "A longer status line forces a layout pass")
        .unwrap();
    // Fill the action queue with clicks on a node that has no action tag, so
    // the Actions stage later drains them without changing any UI state.
    app.enqueue_ui_action(UiAction::Click(view.status)).unwrap();
    app.enqueue_ui_action(UiAction::Click(view.status)).unwrap();
    app.queue_ui_event(UiEvent::pointer_down(apply_center.x, apply_center.y))
        .unwrap();
    app.queue_ui_event(UiEvent::pointer_up(apply_center.x, apply_center.y))
        .unwrap();

    app.update();

    assert_eq!(layout_runs(&app), runs_before + 1);
    assert!(
        committed_stats(&app).layout_ran,
        "the layout run by UiSet::Input must be reported even if process_events returns an error"
    );
    assert!(has_error(&app, |error| matches!(
        error,
        UiBridgeError::Runtime(UiErrorKind::Action(ebevy_widgets::ActionError::QueueFull {
            capacity: 2
        }))
    )));
}
