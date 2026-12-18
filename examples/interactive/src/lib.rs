#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

//! Headless interactive host for the shared settings view.
//!
//! The host owns only host concerns: a software `FrameBuffer` + `Surface`,
//! 0003 revision bindings for the value/status text, and the small event→
//! action→state loop. All input semantics (hit testing, pointer capture,
//! focus, Tab/arrow/Enter/Space, slider dragging, local damage) live in
//! `embedded_ui_widgets`; the view lives in `shared_view::settings_view`.

use std::fs;
use std::io;
use std::path::Path;

use embedded_ui_core::{LogicalSize, PhysicalRect};
use embedded_ui_render::{FrameBuffer, Surface, SurfaceError};
use embedded_ui_widgets::{
    BindingId, InputReport, RenderStats, Ui, UiAction, UiBuilder, UiError, UiEvent,
};
use shared_view::{
    INITIAL_VOLUME, INITIAL_VOLUME_TEXT, STATUS_APPLIED, STATUS_IDLE, STATUS_RESET, SettingsView,
    settings_view,
};

/// What one [`InteractiveSession::send`] call did: the runtime input report
/// and the semantic actions that the host then applied to its own state.
#[derive(Clone, Debug, PartialEq)]
pub struct Interaction {
    pub report: InputReport,
    pub actions: Vec<UiAction>,
}

/// A host around the shared settings view.
///
/// `S` is any [`Surface`] whose `SurfaceInfo` matches the scale-1 viewport
/// (the desktop/interactive host uses `dashboard::SnapshotSurface`; the parity
/// test also runs `mcu_sim::Rgb565Surface`). The host keeps the application
/// state that the view text is bound to (`volume` and `status`) and reacts to
/// the semantic actions produced by input.
pub struct InteractiveSession<S: Surface> {
    ui: Ui,
    target: FrameBuffer,
    surface: S,
    view: SettingsView,
    volume_binding: BindingId,
    status_binding: BindingId,
    revision: u64,
    volume: f32,
    status: &'static str,
    apply_count: usize,
    last_stats: Option<RenderStats>,
}

impl<S: Surface> InteractiveSession<S> {
    /// Build the shared settings view on a fresh [`Ui`] for `viewport`.
    ///
    /// The surface must describe exactly this viewport at scale 1 (its
    /// physical size and format are used for the internal `FrameBuffer`).
    /// A mismatch is a typed [`UiError::Surface`] before any UI state exists.
    pub fn new(viewport: LogicalSize, surface: S) -> Result<Self, UiError> {
        let info = surface.info();
        if info.logical_size != viewport || info.scale != 1.0 {
            return Err(UiError::Surface(SurfaceError::Failed(
                "interactive session needs a scale-1 surface matching the viewport",
            )));
        }
        let mut ui = Ui::new(viewport);
        let view = {
            let mut builder = UiBuilder::new(&mut ui);
            settings_view(&mut builder)?
        };
        let volume_binding = ui.bind_text(view.volume_value)?;
        let status_binding = ui.bind_text(view.status)?;
        let physical = ui.physical_size();
        if info.physical_size != physical {
            return Err(UiError::Surface(SurfaceError::Failed(
                "surface physical size does not match the UI viewport",
            )));
        }
        let target = FrameBuffer::new(physical.width, physical.height, info.format);
        Ok(Self {
            ui,
            target,
            surface,
            view,
            volume_binding,
            status_binding,
            revision: 0,
            volume: INITIAL_VOLUME,
            status: STATUS_IDLE,
            apply_count: 0,
            last_stats: None,
        })
    }

    /// The runtime (bounds, damage, focus, hover, capture, layout counters).
    pub fn ui(&self) -> &Ui {
        &self.ui
    }

    /// The shared view handles.
    pub fn view(&self) -> SettingsView {
        self.view
    }

    /// The surface the host presents through.
    pub fn surface(&self) -> &S {
        &self.surface
    }

    /// Mutable access to the surface (for test-side flush-log inspection).
    pub fn surface_mut(&mut self) -> &mut S {
        &mut self.surface
    }

    /// Stats of the most recent [`Self::render`].
    pub fn last_stats(&self) -> Option<&RenderStats> {
        self.last_stats.as_ref()
    }

    /// Current application volume (starts at [`INITIAL_VOLUME`], changes on
    /// slider `ValueChanged` and Reset).
    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// Current bound status text.
    pub fn status_text(&self) -> &'static str {
        self.status
    }

    /// How many Apply clicks the host has handled.
    pub fn apply_count(&self) -> usize {
        self.apply_count
    }

    /// Deliver one input event: enqueue/dispatch it (ensure layout → hit test
    /// → capture/focus → semantic actions), then apply the drained actions to
    /// the host state through the 0003 revision text bindings.
    ///
    /// The frame is not rendered here; call [`Self::render`] for the settle
    /// (damage → paint → flush). This mirrors the Bevy order Input → Actions →
    /// (Bind) → Layout → Paint → Present.
    pub fn send(&mut self, event: UiEvent) -> Result<Interaction, UiError> {
        let report = self.ui.dispatch_event(event)?;
        let actions = self.ui.take_actions();
        for &action in &actions {
            self.apply_action(action)?;
        }
        Ok(Interaction { report, actions })
    }

    fn apply_action(&mut self, action: UiAction) -> Result<(), UiError> {
        match action {
            UiAction::Click(node) if node == self.view.apply => {
                self.apply_count += 1;
                self.status = STATUS_APPLIED;
                self.revision += 1;
                self.ui
                    .update_text(self.status_binding, self.revision, self.status)?;
            }
            UiAction::Click(node) if node == self.view.reset => {
                self.ui.set_slider_value(self.view.slider, INITIAL_VOLUME)?;
                self.volume = self.ui.slider_value(self.view.slider)?;
                self.status = STATUS_RESET;
                self.revision += 1;
                self.ui
                    .update_text(self.status_binding, self.revision, self.status)?;
                self.revision += 1;
                self.ui
                    .update_text(self.volume_binding, self.revision, INITIAL_VOLUME_TEXT)?;
            }
            UiAction::ValueChanged(node, value) if node == self.view.slider => {
                self.volume = value;
                let label = format!("{value:.0}%");
                self.revision += 1;
                self.ui
                    .update_text(self.volume_binding, self.revision, &label)?;
            }
            // The disabled Lock button never emits. Any other action is not
            // part of this demo's handler table and is ignored on purpose.
            _ => {}
        }
        Ok(())
    }

    /// Present the current frame: sync pending invalidations into damage,
    /// begin the surface transaction, paint the damaged regions, flush, end
    /// and only then acknowledge the damage (0003 semantics).
    pub fn render(&mut self) -> Result<RenderStats, UiError> {
        let stats = self.ui.render(&mut self.target, &mut self.surface)?;
        self.last_stats = Some(stats.clone());
        Ok(stats)
    }
}

/// One scripted step: the input event (if any), the semantic actions it
/// produced, the frame's damage/flush/layout plan and the input state after.
#[derive(Clone, Debug, PartialEq)]
pub struct StepLog {
    pub name: &'static str,
    pub actions: Vec<UiAction>,
    pub damage: Vec<PhysicalRect>,
    pub flushed_regions: usize,
    pub flushed_bytes: usize,
    pub layout_ran: bool,
    pub layout_runs: u64,
    pub focus: Option<embedded_ui_core::NodeId>,
    pub hover: Option<embedded_ui_core::NodeId>,
    pub capture: Option<embedded_ui_core::NodeId>,
    pub volume: f32,
    pub status: &'static str,
}

/// The result of [`run_demo`]: every step log plus the shared view handles.
#[derive(Clone, Debug, PartialEq)]
pub struct DemoRun {
    pub steps: Vec<StepLog>,
    pub view: SettingsView,
}

fn center(bounds: embedded_ui_core::LogicalRect) -> (f32, f32) {
    (
        bounds.x + bounds.width * 0.5,
        bounds.y + bounds.height * 0.5,
    )
}

/// Logical x for `value` on the slider's usable track (half a 10px knob
/// inside each edge, matching the runtime's mapping).
fn slider_x(bounds: embedded_ui_core::LogicalRect, value: f32) -> f32 {
    let half = 5.0_f32.min(bounds.width * 0.5);
    let start = bounds.x + half;
    let end = bounds.right() - half;
    start
        + (value - shared_view::VOLUME_MIN) / (shared_view::VOLUME_MAX - shared_view::VOLUME_MIN)
            * (end - start)
}

fn record_step<S: Surface>(
    session: &mut InteractiveSession<S>,
    name: &'static str,
    event: Option<UiEvent>,
    steps: &mut Vec<StepLog>,
    observe: &mut impl FnMut(&'static str, &InteractiveSession<S>),
) -> Result<(), UiError> {
    let mut actions = Vec::new();
    let mut input_layout_ran = false;
    if let Some(event) = event {
        let interaction = session.send(event)?;
        actions = interaction.actions;
        input_layout_ran = interaction.report.layout_ran;
    }
    let stats = session.render()?;
    steps.push(StepLog {
        name,
        actions,
        damage: stats.damage.clone(),
        flushed_regions: stats.flushed_regions,
        flushed_bytes: stats.flushed_bytes,
        layout_ran: input_layout_ran || stats.layout_ran,
        layout_runs: session.ui().layout_runs(),
        focus: session.ui().focused(),
        hover: session.ui().hovered(),
        capture: session.ui().captured(),
        volume: session.volume(),
        status: session.status_text(),
    });
    observe(name, session);
    Ok(())
}

/// Run the deterministic settings-control demo script.
///
/// The script covers: initial frame; Tab to the slider (focus ring, paint
/// only); two arrow steps (ValueChanged + local damage); Tab to Apply and
/// Enter activation (Click → observer-like host state → same-frame bound text
/// update); Tab to Reset and Space activation; hovering/pressing/dragging the
/// slider with the pointer (click-to-seek + drag, ValueChanged, local
/// damage); a click on the disabled Lock button (no action); Shift+Tab back;
/// Escape to clear focus; and a final idle frame.
///
/// Every step is followed by one `render()`, so the log records the exact
/// damage, flush and layout plan for that step. The same function drives the
/// desktop (RGB888) and MCU-sim (RGB565) surfaces in the parity test.
pub fn run_demo<S: Surface>(session: &mut InteractiveSession<S>) -> Result<DemoRun, UiError> {
    run_demo_observed(session, |_, _| {})
}

/// Like [`run_demo`], calling `observe(name, session)` after each rendered
/// step (the desktop host uses it to copy committed snapshots).
pub fn run_demo_observed<S: Surface>(
    session: &mut InteractiveSession<S>,
    mut observe: impl FnMut(&'static str, &InteractiveSession<S>),
) -> Result<DemoRun, UiError> {
    let view = session.view();
    let mut steps = Vec::new();

    // Initial frame: full viewport damage and one layout pass.
    record_step(session, "initial frame", None, &mut steps, &mut observe)?;
    let locked = center(session.ui().bounds(view.locked).expect("lock bounds"));
    let slider_bounds = session.ui().bounds(view.slider).expect("slider bounds");
    let slider_y = slider_bounds.y + slider_bounds.height * 0.5;

    record_step(
        session,
        "tab to slider",
        Some(UiEvent::key_down(embedded_ui_widgets::Key::Tab)),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "arrow right: 55",
        Some(UiEvent::key_down(embedded_ui_widgets::Key::ArrowRight)),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "arrow right: 60",
        Some(UiEvent::key_down(embedded_ui_widgets::Key::ArrowRight)),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "tab to apply",
        Some(UiEvent::key_down(embedded_ui_widgets::Key::Tab)),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "enter apply",
        Some(UiEvent::key_down(embedded_ui_widgets::Key::Enter)),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "release enter",
        Some(UiEvent::key_up(embedded_ui_widgets::Key::Enter)),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "tab to reset",
        Some(UiEvent::key_down(embedded_ui_widgets::Key::Tab)),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "space reset",
        Some(UiEvent::key_down(embedded_ui_widgets::Key::Space)),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "release space",
        Some(UiEvent::key_up(embedded_ui_widgets::Key::Space)),
        &mut steps,
        &mut observe,
    )?;
    // Pointer drag: hover, press at 50, drag to 75, release.
    record_step(
        session,
        "hover slider",
        Some(UiEvent::pointer_move(
            slider_x(slider_bounds, 50.0),
            slider_y,
        )),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "press slider at 50",
        Some(UiEvent::pointer_down(
            slider_x(slider_bounds, 50.0),
            slider_y,
        )),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "drag to 75",
        Some(UiEvent::pointer_move(
            slider_x(slider_bounds, 75.0),
            slider_y,
        )),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "release slider",
        Some(UiEvent::pointer_up(slider_x(slider_bounds, 75.0), slider_y)),
        &mut steps,
        &mut observe,
    )?;
    // Disabled Lock absorbs the click: no action, no capture, value stays 75.
    record_step(
        session,
        "move to disabled lock",
        Some(UiEvent::pointer_move(locked.0, locked.1)),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "press disabled lock",
        Some(UiEvent::pointer_down(locked.0, locked.1)),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "release disabled lock",
        Some(UiEvent::pointer_up(locked.0, locked.1)),
        &mut steps,
        &mut observe,
    )?;
    // Tab from the slider (last pointer focus) goes to Apply (tree order);
    // Shift+Tab comes back.
    record_step(
        session,
        "tab from slider",
        Some(UiEvent::key_down(embedded_ui_widgets::Key::Tab)),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "shift-tab back to slider",
        Some(UiEvent::key_down_with(
            embedded_ui_widgets::Key::Tab,
            embedded_ui_widgets::KeyModifiers::SHIFT,
            false,
        )),
        &mut steps,
        &mut observe,
    )?;
    record_step(
        session,
        "escape clears focus",
        Some(UiEvent::key_down(embedded_ui_widgets::Key::Escape)),
        &mut steps,
        &mut observe,
    )?;
    // Idle frame: nothing changed, so no damage and no Surface calls.
    record_step(session, "idle frame", None, &mut steps, &mut observe)?;

    Ok(DemoRun {
        steps,
        view: session.view(),
    })
}

/// Write tightly packed RGB888 pixels as a binary PPM (P6).
pub fn write_ppm<P: AsRef<Path>>(path: P, width: u16, height: u16, rgb: &[u8]) -> io::Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let header = format!("P6\n{width} {height}\n255\n");
    let mut out = Vec::with_capacity(header.len() + rgb.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(rgb);
    fs::write(path, out)
}

/// Format one step log for the console.
pub fn format_step(index: usize, step: &StepLog) -> String {
    let actions = if step.actions.is_empty() {
        "none".to_string()
    } else {
        format!("{:?}", step.actions)
    };
    format!(
        "step {index:02} {name:24} actions={actions} damage={damage:?} flushed_regions={flushed} flushed_bytes={bytes} layout_ran={layout} layout_runs={runs} focus={focus:?} hover={hover:?} capture={capture:?} volume={volume} status={status:?}",
        name = step.name,
        damage = step.damage,
        flushed = step.flushed_regions,
        bytes = step.flushed_bytes,
        layout = step.layout_ran,
        runs = step.layout_runs,
        focus = step.focus,
        hover = step.hover,
        capture = step.capture,
        volume = step.volume,
        status = step.status,
    )
}
