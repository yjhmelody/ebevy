//! Shared helpers for the bevy_embedded_ui integration tests.

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use bevy_embedded_ui::{
    FrameBuffer, LogicalSize, NodeId, PhysicalRect, PixelFormat, PixelWindow, Surface,
    SurfaceError, SurfaceInfo,
};
use embedded_ui_core::{Edges, LayoutStyle};
use embedded_ui_widgets::{UiBuilder, UiError};

/// One flush recorded by a test surface.
#[derive(Clone, Debug)]
pub struct Flush {
    pub region: PhysicalRect,
    pub bytes: Vec<u8>,
    pub width: u16,
    pub height: u16,
    pub origin: (u16, u16),
    pub stride: usize,
    pub format: PixelFormat,
}

#[derive(Debug)]
pub struct SurfaceLog {
    pub begins: usize,
    pub ends: usize,
    pub aborts: usize,
    pub flushes: Vec<Flush>,
    pub fail_next_begin: bool,
    pub fail_next_flush: bool,
    pub fail_next_end: bool,
    pub needs_redraw: bool,
    pub persistence: bevy_embedded_ui::embedded_ui_render::Persistence,
}

impl Default for SurfaceLog {
    fn default() -> Self {
        Self {
            begins: 0,
            ends: 0,
            aborts: 0,
            flushes: Vec::new(),
            fail_next_begin: false,
            fail_next_flush: false,
            fail_next_end: false,
            needs_redraw: false,
            persistence: bevy_embedded_ui::embedded_ui_render::Persistence::Persistent,
        }
    }
}

impl SurfaceLog {
    /// Forget the recorded transactions so a test can assert on one frame.
    pub fn reset_frame(&mut self) {
        self.begins = 0;
        self.ends = 0;
        self.aborts = 0;
        self.flushes.clear();
    }
}

type Log = Rc<RefCell<SurfaceLog>>;

/// A `!Send` recording surface (Rc/RefCell) used through the deferred,
/// non-send surface path.
pub struct SharedSurface {
    info: SurfaceInfo,
    log: Log,
}

/// The test-side view of a [`SharedSurface`] log.
#[derive(Clone)]
pub struct SharedHandle(Log);

impl SharedHandle {
    pub fn log(&self) -> std::cell::Ref<'_, SurfaceLog> {
        self.0.borrow()
    }

    pub fn reset_frame(&self) {
        self.0.borrow_mut().reset_frame();
    }

    pub fn fails(&self) -> &Log {
        &self.0
    }
}

impl SharedSurface {
    pub fn info(&self) -> SurfaceInfo {
        self.info
    }

    pub fn new(viewport: LogicalSize, scale: f32, format: PixelFormat) -> (Self, SharedHandle) {
        let info = SurfaceInfo::new(viewport, scale, format);
        let log: Log = Rc::new(RefCell::new(SurfaceLog::default()));
        (
            Self {
                info,
                log: log.clone(),
            },
            SharedHandle(log),
        )
    }
}

fn record_flush(log: &mut SurfaceLog, region: PhysicalRect, pixels: PixelWindow<'_>) {
    let mut bytes = Vec::new();
    for row in 0..pixels.height() {
        bytes.extend_from_slice(pixels.row(row).expect("row in window"));
    }
    log.flushes.push(Flush {
        region,
        bytes,
        width: pixels.width(),
        height: pixels.height(),
        origin: pixels.origin(),
        stride: pixels.stride(),
        format: pixels.format(),
    });
}

impl Surface for SharedSurface {
    fn info(&self) -> SurfaceInfo {
        self.info
    }

    fn begin(&mut self) -> Result<(), SurfaceError> {
        let mut log = self.log.borrow_mut();
        log.begins += 1;
        if log.fail_next_begin {
            log.fail_next_begin = false;
            return Err(SurfaceError::Failed("injected begin error"));
        }
        Ok(())
    }

    fn flush(&mut self, region: PhysicalRect, pixels: PixelWindow<'_>) -> Result<(), SurfaceError> {
        let mut log = self.log.borrow_mut();
        if log.fail_next_flush {
            log.fail_next_flush = false;
            return Err(SurfaceError::Failed("injected flush error"));
        }
        record_flush(&mut log, region, pixels);
        Ok(())
    }

    fn end(&mut self) -> Result<(), SurfaceError> {
        let mut log = self.log.borrow_mut();
        if log.fail_next_end {
            log.fail_next_end = false;
            return Err(SurfaceError::Failed("injected end error"));
        }
        log.ends += 1;
        log.needs_redraw = false;
        Ok(())
    }

    fn abort(&mut self) {
        self.log.borrow_mut().aborts += 1;
    }

    fn persistence(&self) -> bevy_embedded_ui::embedded_ui_render::Persistence {
        self.log.borrow().persistence
    }

    fn needs_redraw(&self) -> bool {
        self.log.borrow().needs_redraw
    }
}

/// A `Send` recording surface (Arc/Mutex) used to exercise
/// `EmbeddedUiPlugin::new(surface)`.
pub struct SendSurface {
    info: SurfaceInfo,
    log: Arc<Mutex<SurfaceLog>>,
}

#[derive(Clone)]
pub struct SendHandle(Arc<Mutex<SurfaceLog>>);

impl SendHandle {
    pub fn log(&self) -> std::sync::MutexGuard<'_, SurfaceLog> {
        self.0.lock().expect("surface log lock")
    }
}

impl SendSurface {
    pub fn info(&self) -> SurfaceInfo {
        self.info
    }

    pub fn new(viewport: LogicalSize, scale: f32, format: PixelFormat) -> (Self, SendHandle) {
        let info = SurfaceInfo::new(viewport, scale, format);
        let log = Arc::new(Mutex::new(SurfaceLog::default()));
        (
            Self {
                info,
                log: log.clone(),
            },
            SendHandle(log),
        )
    }
}

fn assert_send<T: Send>() {}

/// Compile-time proof that the Send convenience path is really `Send`.
pub fn assert_send_surface() {
    assert_send::<SendSurface>();
}

impl Surface for SendSurface {
    fn info(&self) -> SurfaceInfo {
        self.info
    }

    fn begin(&mut self) -> Result<(), SurfaceError> {
        let mut log = self.log.lock().expect("surface log lock");
        log.begins += 1;
        if log.fail_next_begin {
            log.fail_next_begin = false;
            return Err(SurfaceError::Failed("injected begin error"));
        }
        Ok(())
    }

    fn flush(&mut self, region: PhysicalRect, pixels: PixelWindow<'_>) -> Result<(), SurfaceError> {
        let mut log = self.log.lock().expect("surface log lock");
        if log.fail_next_flush {
            log.fail_next_flush = false;
            return Err(SurfaceError::Failed("injected flush error"));
        }
        record_flush(&mut log, region, pixels);
        Ok(())
    }

    fn end(&mut self) -> Result<(), SurfaceError> {
        let mut log = self.log.lock().expect("surface log lock");
        if log.fail_next_end {
            log.fail_next_end = false;
            return Err(SurfaceError::Failed("injected end error"));
        }
        log.ends += 1;
        log.needs_redraw = false;
        Ok(())
    }

    fn abort(&mut self) {
        self.log.lock().expect("surface log lock").aborts += 1;
    }

    fn persistence(&self) -> bevy_embedded_ui::embedded_ui_render::Persistence {
        self.log.lock().expect("surface log lock").persistence
    }

    fn needs_redraw(&self) -> bool {
        self.log.lock().expect("surface log lock").needs_redraw
    }
}

/// Handles of the small test view used by the pipeline tests.
#[derive(Clone, Copy, Debug)]
pub struct TestView {
    pub root: NodeId,
    pub card: NodeId,
    pub label: NodeId,
    pub button: NodeId,
}

/// A compact deterministic view: a panel with a temperature label and a
/// button. Layout: root column padding 10 gap 6; card fills width with 8px
/// padding.
pub fn test_view(ui: &mut UiBuilder<'_>) -> Result<TestView, UiError> {
    let mut card = None;
    let mut label = None;
    let mut button = None;
    let root = ui.root(
        LayoutStyle::column()
            .width_percent(100.0)
            .height_percent(100.0)
            .padding(Edges::all(10.0))
            .gap(6.0),
        |ui| {
            card = Some(
                ui.panel(
                    LayoutStyle::column()
                        .width_percent(100.0)
                        .padding(Edges::all(8.0))
                        .gap(2.0),
                    |ui| {
                        ui.muted("TEMPERATURE")?;
                        label = Some(ui.text("25.3 C")?);
                        Ok(())
                    },
                )?,
            );
            button = Some(ui.button_with_action("Refresh", bevy_embedded_ui::ActionId(7))?);
            Ok(())
        },
    )?;
    Ok(TestView {
        root,
        card: card.expect("card"),
        label: label.expect("label"),
        button: button.expect("button"),
    })
}

/// Fresh 240x240 RGB888 test target.
pub fn target(viewport: LogicalSize) -> FrameBuffer {
    FrameBuffer::new(
        viewport.width as u16,
        viewport.height as u16,
        PixelFormat::Rgb888,
    )
}

/// Convert an RGB888 frame to a compact list of changed pixel coordinates.
pub fn diff_pixels(before: &FrameBuffer, after: &FrameBuffer) -> Vec<(u16, u16)> {
    let mut changed = Vec::new();
    for y in 0..before.height() {
        for x in 0..before.width() {
            if before.rgb_at(x, y) != after.rgb_at(x, y) {
                changed.push((x, y));
            }
        }
    }
    changed
}

/// Assert that every changed pixel lies inside at least one of `regions`.
pub fn assert_changes_within(changed: &[(u16, u16)], regions: &[PhysicalRect]) {
    for &(x, y) in changed {
        assert!(
            regions
                .iter()
                .any(|r| r.contains(i32::from(x), i32::from(y))),
            "pixel ({x}, {y}) changed outside the reported damage plan {regions:?}"
        );
    }
}

/// Changed pixel coordinates between two tightly packed RGB888 frames.
pub fn changed_pixels(before: &[u8], after: &[u8], width: u16, height: u16) -> Vec<(u16, u16)> {
    assert_eq!(before.len(), after.len());
    let mut changed = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let offset = (usize::from(y) * usize::from(width) + usize::from(x)) * 3;
            if before[offset..offset + 3] != after[offset..offset + 3] {
                changed.push((x, y));
            }
        }
    }
    changed
}

// --- App inspection helpers -------------------------------------------------

use bevy_app::App;
use bevy_embedded_ui::{PresentOutcome, RenderStats, UiRuntime, UiStatus};
use embedded_ui_core::LogicalRect;
use embedded_ui_widgets::Widget;

/// Runs of the layout pass in `Ui`.
pub fn layout_runs(app: &App) -> u64 {
    app.world().resource::<UiRuntime>().layout_runs()
}

/// Physical bounds of a node, or panic if it has no bounds.
pub fn physical_bounds(app: &App, node: NodeId) -> PhysicalRect {
    let ui = app.world().resource::<UiRuntime>();
    let logical = ui.bounds(node).expect("node has bounds");
    PhysicalRect::from_logical(logical, ui.scale(), ui.physical_size()).expect("visible bounds")
}

/// Logical bounds of a node, or panic if it has no bounds.
pub fn logical_bounds(app: &App, node: NodeId) -> LogicalRect {
    app.world()
        .resource::<UiRuntime>()
        .bounds(node)
        .expect("node has bounds")
}

/// Pending (unacknowledged) damage.
pub fn current_damage(app: &App) -> Vec<PhysicalRect> {
    app.world().resource::<UiRuntime>().damage().to_vec()
}

/// Text or button label of a node.
pub fn widget_text(app: &App, node: NodeId) -> String {
    let ui = app.world().resource::<UiRuntime>();
    match ui.widget(node).expect("widget") {
        Widget::Text(widget) => widget.text.clone(),
        Widget::Button(widget) => widget.label.clone(),
        Widget::Container(_) | Widget::Slider(_) => {
            panic!("node {node:?} is not text or a button")
        }
    }
}

/// The committed stats of the latest present, panicking for other outcomes.
pub fn committed_stats(app: &App) -> RenderStats {
    match app.world().resource::<UiStatus>().last.clone() {
        Some(PresentOutcome::Committed(stats)) => stats,
        other => panic!("expected a committed frame, got {other:?}"),
    }
}

/// Current RGB888 bytes of the Bevy-owned frame buffer.
pub fn frame_rgb(app: &App) -> Vec<u8> {
    app.world()
        .resource::<bevy_embedded_ui::UiFrameBuffer>()
        .to_rgb888()
}
