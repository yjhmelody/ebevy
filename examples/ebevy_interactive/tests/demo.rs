//! Scripted interactive demo tests: actions, focus/pointer state, local
//! damage/flush/layout stats, deterministic snapshots and pixel coverage.

use ebevy_core::{LogicalSize, PhysicalRect};
use ebevy_dashboard::SnapshotSurface;
use ebevy_interactive::{DemoRun, InteractiveSession, StepLog, run_demo, run_demo_observed};
use ebevy_render::{PixelFormat, SurfaceInfo};
use ebevy_shared_view::{
    INITIAL_VOLUME_TEXT, STATUS_APPLIED, STATUS_IDLE, STATUS_RESET, SettingsView,
};
use ebevy_widgets::{Ui, UiAction, Widget};

const WIDTH: u16 = 320;
const HEIGHT: u16 = 240;
const FULL: PhysicalRect = PhysicalRect::new(0, 0, WIDTH, HEIGHT);

fn snapshot_session() -> InteractiveSession<SnapshotSurface> {
    let viewport = LogicalSize::new(f32::from(WIDTH), f32::from(HEIGHT));
    let info = SurfaceInfo::new(viewport, 1.0, PixelFormat::Rgb888);
    InteractiveSession::new(viewport, SnapshotSurface::new(info)).expect("session builds")
}

fn step<'a>(run: &'a DemoRun, name: &str) -> &'a StepLog {
    run.steps
        .iter()
        .find(|step| step.name == name)
        .unwrap_or_else(|| {
            panic!(
                "missing step {name:?}; have {:?}",
                run.steps.iter().map(|s| s.name).collect::<Vec<_>>()
            )
        })
}

fn widget_text(ui: &Ui, node: ebevy_core::NodeId) -> String {
    match ui.widget(node).expect("widget") {
        Widget::Text(text) => text.text.clone(),
        other => panic!("expected a text widget, got {other:?}"),
    }
}

fn changed_pixels(before: &[u8], after: &[u8]) -> Vec<(u16, u16)> {
    let mut changed = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let offset = (usize::from(y) * usize::from(WIDTH) + usize::from(x)) * 3;
            if before[offset..offset + 3] != after[offset..offset + 3] {
                changed.push((x, y));
            }
        }
    }
    changed
}

fn assert_changes_within(changed: &[(u16, u16)], regions: &[PhysicalRect], label: &str) {
    for &(x, y) in changed {
        assert!(
            regions
                .iter()
                .any(|region| region.contains(i32::from(x), i32::from(y))),
            "{label}: pixel ({x}, {y}) changed outside the reported damage {regions:?}"
        );
    }
}

/// The slider knob's physical center for `value`, using the runtime's usable
/// track (half a 10px knob inside each edge).
fn knob_pixel(ui: &Ui, view: SettingsView, value: f32) -> (u16, u16) {
    let bounds = ui.bounds(view.slider).expect("slider bounds");
    let half = 5.0_f32.min(bounds.width * 0.5);
    let start = bounds.x + half;
    let end = bounds.right() - half;
    let fraction = (value - ebevy_shared_view::VOLUME_MIN)
        / (ebevy_shared_view::VOLUME_MAX - ebevy_shared_view::VOLUME_MIN);
    let x = start + fraction * (end - start);
    let y = bounds.y + bounds.height * 0.5;
    (x.floor() as u16, y.floor() as u16)
}

#[test]
fn scripted_demo_logs_actions_focus_damage_flush_and_layout() {
    let mut session = snapshot_session();
    let run = run_demo(&mut session).unwrap();
    let view = run.view;
    assert_eq!(view, session.view());
    assert_eq!(run.steps.len(), 21);

    // Initial frame: full viewport damage, one layout pass, no focus.
    let initial = step(&run, "initial frame");
    assert_eq!(initial.damage, vec![FULL]);
    assert_eq!(initial.flushed_regions, 1);
    assert_eq!(
        initial.flushed_bytes,
        usize::from(WIDTH) * usize::from(HEIGHT) * 3
    );
    assert!(initial.layout_ran);
    assert_eq!(initial.layout_runs, 1);
    assert_eq!(initial.focus, None);
    assert_eq!(initial.hover, None);
    assert_eq!(initial.capture, None);
    assert_eq!(initial.volume, 50.0);
    assert_eq!(initial.status, STATUS_IDLE);

    // Tab to the slider: paint-only focus ring, damage = slider bounds.
    let slider_phys = PhysicalRect::from_logical(
        session.ui().bounds(view.slider).unwrap(),
        1.0,
        session.ui().physical_size(),
    )
    .unwrap();
    let tab = step(&run, "tab to slider");
    assert!(tab.actions.is_empty());
    assert_eq!(tab.focus, Some(view.slider));
    assert!(!tab.layout_ran);
    assert_eq!(tab.layout_runs, 1);
    assert_eq!(tab.damage, vec![slider_phys]);
    assert_eq!(tab.flushed_regions, 1);

    // Arrow steps: ValueChanged, local damage on slider + bound value label.
    let label_phys = PhysicalRect::from_logical(
        session.ui().bounds(view.volume_value).unwrap(),
        1.0,
        session.ui().physical_size(),
    )
    .unwrap();
    for (name, value) in [("arrow right: 55", 55.0_f32), ("arrow right: 60", 60.0)] {
        let arrow = step(&run, name);
        assert_eq!(
            arrow.actions,
            vec![UiAction::ValueChanged(view.slider, value)]
        );
        assert_eq!(arrow.volume, value);
        assert!(!arrow.layout_ran, "arrow step must not relayout");
        assert_eq!(arrow.layout_runs, 1);
        assert!(arrow.damage.contains(&slider_phys), "{name}: {arrow:?}");
        assert!(
            arrow.damage.contains(&label_phys),
            "{name}: the bound value label must be repainted locally: {arrow:?}"
        );
        assert!(
            arrow.damage.iter().all(|region| *region != FULL),
            "{name}: value change must not become a full-screen repaint"
        );
    }
    // (Bound text at each step is checked in the observed run below.)

    // Tab to Apply, Enter activates it; the host updates status to "Done!"
    // and the bound text is repainted in the same frame without layout.
    let tab_apply = step(&run, "tab to apply");
    assert!(tab_apply.actions.is_empty());
    assert_eq!(tab_apply.focus, Some(view.apply));
    assert!(!tab_apply.layout_ran);
    let apply_phys = PhysicalRect::from_logical(
        session.ui().bounds(view.apply).unwrap(),
        1.0,
        session.ui().physical_size(),
    )
    .unwrap();
    let status_phys = PhysicalRect::from_logical(
        session.ui().bounds(view.status).unwrap(),
        1.0,
        session.ui().physical_size(),
    )
    .unwrap();
    let enter = step(&run, "enter apply");
    assert_eq!(enter.actions, vec![UiAction::Click(view.apply)]);
    assert_eq!(enter.status, STATUS_APPLIED);
    assert_eq!(enter.focus, Some(view.apply));
    assert_eq!(enter.volume, 60.0);
    assert!(!enter.layout_ran, "same-length status text is paint-only");
    assert_eq!(enter.layout_runs, 1);
    assert!(enter.damage.contains(&apply_phys));
    assert!(enter.damage.contains(&status_phys));
    assert!(enter.damage.iter().all(|region| *region != FULL));
    assert_eq!(session.apply_count(), 1);
    let release = step(&run, "release enter");
    assert!(release.actions.is_empty());
    assert_eq!(release.focus, Some(view.apply));
    assert!(!release.layout_ran);
    assert!(release.damage.contains(&apply_phys));

    // Space on Reset: Click(reset) → slider value back to 50, label "50%",
    // status "Reset"; all local, no layout.
    let space = step(&run, "space reset");
    assert_eq!(space.actions, vec![UiAction::Click(view.reset)]);
    assert_eq!(space.volume, 50.0);
    assert_eq!(space.status, STATUS_RESET);
    assert_eq!(space.focus, Some(view.reset));
    assert!(!space.layout_ran);
    assert_eq!(space.layout_runs, 1);
    assert!(
        space.damage.iter().all(|region| *region != FULL),
        "reset state changes are local: {:?}",
        space.damage
    );
    assert!(space.damage.contains(&slider_phys));
    assert!(space.damage.contains(&label_phys));
    // Pointer drag: press at 50 (value already 50 → no action), drag to 75
    // → ValueChanged, release; capture is paired and ends.
    let hover = step(&run, "hover slider");
    assert!(hover.actions.is_empty());
    assert_eq!(hover.hover, Some(view.slider));
    assert_eq!(hover.focus, Some(view.reset), "hover does not move focus");
    assert!(!hover.layout_ran);
    let press = step(&run, "press slider at 50");
    assert!(
        press.actions.is_empty(),
        "pressing at the current value emits nothing"
    );
    assert_eq!(press.focus, Some(view.slider));
    assert_eq!(press.capture, Some(view.slider));
    assert!(!press.layout_ran);
    assert!(press.damage.contains(&slider_phys));
    assert!(!press.damage.contains(&FULL));

    let drag = step(&run, "drag to 75");
    assert_eq!(
        drag.actions,
        vec![UiAction::ValueChanged(view.slider, 75.0)]
    );
    assert_eq!(drag.volume, 75.0);
    assert_eq!(
        drag.capture,
        Some(view.slider),
        "pointer capture holds through the drag"
    );
    assert_eq!(drag.focus, Some(view.slider));
    assert!(!drag.layout_ran);
    assert_eq!(drag.layout_runs, 1);
    assert!(!drag.damage.contains(&FULL));
    assert!(drag.damage.contains(&slider_phys));
    assert!(drag.damage.contains(&label_phys));
    let release_slider = step(&run, "release slider");
    assert!(release_slider.actions.is_empty());
    assert_eq!(release_slider.capture, None);
    assert_eq!(release_slider.focus, Some(view.slider));
    assert_eq!(release_slider.hover, Some(view.slider));
    assert_eq!(release_slider.volume, 75.0);
    assert!(!release_slider.layout_ran);

    // Disabled Lock: hover is not set, press/release emit nothing and do not
    // steal focus or capture; the value stays 75.
    let move_lock = step(&run, "move to disabled lock");
    assert_eq!(move_lock.hover, None, "disabled controls are not hovered");
    assert_eq!(move_lock.focus, Some(view.slider));
    assert!(!move_lock.layout_ran);
    let press_lock = step(&run, "press disabled lock");
    assert!(press_lock.actions.is_empty());
    assert_eq!(press_lock.capture, None);
    assert_eq!(
        press_lock.focus,
        Some(view.slider),
        "disabled press keeps existing focus"
    );
    assert_eq!(press_lock.volume, 75.0);
    assert!(
        press_lock.damage.is_empty(),
        "a disabled press changes nothing"
    );
    assert_eq!(press_lock.flushed_regions, 0);
    let release_lock = step(&run, "release disabled lock");
    assert!(release_lock.actions.is_empty());
    assert!(release_lock.damage.is_empty());
    assert_eq!(release_lock.volume, 75.0);
    assert_eq!(session.apply_count(), 1);

    // Keyboard navigation continues from the slider's pointer focus.
    let tab_from_slider = step(&run, "tab from slider");
    assert_eq!(tab_from_slider.focus, Some(view.apply));
    assert!(tab_from_slider.damage.contains(&slider_phys));
    assert!(tab_from_slider.damage.contains(&apply_phys));
    assert!(!tab_from_slider.layout_ran);
    let shift_tab = step(&run, "shift-tab back to slider");
    assert_eq!(shift_tab.focus, Some(view.slider));
    assert_eq!(shift_tab.actions, vec![]);
    assert!(!shift_tab.layout_ran);
    let escape = step(&run, "escape clears focus");
    assert_eq!(escape.focus, None);
    assert_eq!(
        escape.damage,
        vec![slider_phys],
        "only the old focus ring is erased"
    );
    assert!(!escape.layout_ran);

    // Idle frame: nothing to do.
    let idle = step(&run, "idle frame");
    assert!(idle.actions.is_empty());
    assert!(idle.damage.is_empty());
    assert_eq!(idle.flushed_regions, 0);
    assert_eq!(idle.flushed_bytes, 0);
    assert!(!idle.layout_ran);
    assert_eq!(
        session.last_stats().unwrap().damage,
        Vec::<PhysicalRect>::new()
    );
    assert_eq!(session.apply_count(), 1);
    assert_eq!(session.volume(), 75.0);
    assert_eq!(session.status_text(), STATUS_RESET);
    assert_eq!(widget_text(session.ui(), view.volume_value), "75%");
    assert_eq!(widget_text(session.ui(), view.status), STATUS_RESET);

    // Every step's flush byte count matches its damage area; after the first
    // full frame no step damages the whole viewport.
    for (index, s) in run.steps.iter().enumerate() {
        let bytes: usize = s.damage.iter().map(|rect| rect.area() as usize * 3).sum();
        assert_eq!(s.flushed_bytes, bytes, "step {index} {}", s.name);
        assert_eq!(s.flushed_regions, s.damage.len(), "step {index} {}", s.name);
        assert_eq!(
            s.layout_runs, 1,
            "step {index} {} must not relayout",
            s.name
        );
        if index > 0 {
            assert!(
                !s.damage.contains(&FULL),
                "step {index} {} must not fall back to full-screen damage: {:?}",
                s.name,
                s.damage
            );
        }
    }
}

#[test]
fn every_changed_pixel_lies_inside_that_steps_damage_and_pixels_are_deterministic() {
    let mut session = snapshot_session();
    let mut captures: Vec<(String, Vec<u8>)> = Vec::new();
    let mut texts: Vec<(String, String, String)> = Vec::new();
    let run = run_demo_observed(&mut session, |name, session| {
        captures.push((name.to_string(), session.surface().presented().to_vec()));
        texts.push((
            name.to_string(),
            widget_text(session.ui(), session.view().volume_value),
            widget_text(session.ui(), session.view().status),
        ));
    })
    .unwrap();
    assert_eq!(captures.len(), run.steps.len());
    assert_eq!(texts.len(), run.steps.len());
    let text_at = |name: &str| {
        let entry = texts.iter().find(|(step, _, _)| step == name).unwrap();
        (entry.1.as_str(), entry.2.as_str())
    };
    assert_eq!(text_at("initial frame"), ("50%", STATUS_IDLE));
    assert_eq!(text_at("arrow right: 55"), ("55%", STATUS_IDLE));
    assert_eq!(text_at("arrow right: 60"), ("60%", STATUS_IDLE));
    assert_eq!(text_at("tab to apply"), ("60%", STATUS_IDLE));
    assert_eq!(text_at("enter apply"), ("60%", STATUS_APPLIED));
    assert_eq!(text_at("space reset"), (INITIAL_VOLUME_TEXT, STATUS_RESET));
    assert_eq!(text_at("drag to 75"), ("75%", STATUS_RESET));
    assert_eq!(text_at("idle frame"), ("75%", STATUS_RESET));
    for index in 1..run.steps.len() {
        let changed = changed_pixels(&captures[index - 1].1, &captures[index].1);
        let damage = &run.steps[index].damage;
        assert_changes_within(&changed, damage, run.steps[index].name);
        if damage.is_empty() {
            assert!(
                changed.is_empty(),
                "step {} reported no damage but changed {} pixels",
                run.steps[index].name,
                changed.len()
            );
        } else {
            assert!(
                !changed.is_empty(),
                "step {} reported damage {damage:?} but changed no pixels",
                run.steps[index].name
            );
        }
    }
    // The idle frame's snapshot equals the previous frame byte for byte.
    let last = captures.len() - 1;
    assert_eq!(captures[last].1, captures[last - 1].1);

    // Focus ring, slider knob and label/status pixels at key steps.
    let theme = session.ui().theme();
    let view = run.view;
    let at = |index: usize, x: u16, y: u16| -> (u8, u8, u8) {
        let bytes = &captures[index].1;
        let offset = (usize::from(y) * usize::from(WIDTH) + usize::from(x)) * 3;
        (bytes[offset], bytes[offset + 1], bytes[offset + 2])
    };
    let index_of = |name: &str| run.steps.iter().position(|s| s.name == name).unwrap();
    let slider_bounds = session.ui().bounds(view.slider).unwrap();
    let sx = slider_bounds.x.floor() as u16;
    let sy = slider_bounds.y.floor() as u16;
    // Initial: no focus ring at the slider's top-left; knob at 50%.
    let initial_index = index_of("initial frame");
    assert_ne!(
        at(initial_index, sx, sy),
        (theme.focus_ring.r, theme.focus_ring.g, theme.focus_ring.b)
    );
    let (kx, ky) = knob_pixel(session.ui(), view, 50.0);
    assert_eq!(
        at(initial_index, kx, ky),
        (theme.knob.r, theme.knob.g, theme.knob.b)
    );
    // After Tab: focus ring at the slider's top-left; knob still at 50%.
    let tab_index = index_of("tab to slider");
    assert_eq!(
        at(tab_index, sx, sy),
        (theme.focus_ring.r, theme.focus_ring.g, theme.focus_ring.b)
    );
    assert_eq!(
        at(tab_index, kx, ky),
        (theme.knob.r, theme.knob.g, theme.knob.b)
    );
    // After dragging to 75%: the knob moved to 75%; the old 50% knob spot is
    // no longer knob-coloured; the slider still has the focus ring.
    let drag_index = index_of("drag to 75");
    let (kx75, ky75) = knob_pixel(session.ui(), view, 75.0);
    assert_eq!(
        at(drag_index, kx75, ky75),
        (theme.knob.r, theme.knob.g, theme.knob.b)
    );
    assert_ne!(
        at(drag_index, kx, ky),
        (theme.knob.r, theme.knob.g, theme.knob.b)
    );
    assert_eq!(
        at(drag_index, sx, sy),
        (theme.focus_ring.r, theme.focus_ring.g, theme.focus_ring.b)
    );

    // A second run of the entire script is identical: same logs, same frames.
    let mut second = snapshot_session();
    let mut second_captures: Vec<(String, Vec<u8>)> = Vec::new();
    let second_run = run_demo_observed(&mut second, |name, session| {
        second_captures.push((name.to_string(), session.surface().presented().to_vec()));
    })
    .unwrap();
    assert_eq!(run, second_run, "the scripted run is deterministic");
    assert_eq!(
        captures, second_captures,
        "every committed frame is deterministic"
    );
}
