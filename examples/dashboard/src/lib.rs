#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

//! Desktop / headless-snapshot host for the shared dashboard view.

use std::fs;
use std::io;
use std::path::Path;

use embedded_ui_core::{LogicalSize, PhysicalRect};
use embedded_ui_render::{
    FrameBuffer, PixelFormat, PixelWindow, Surface, SurfaceError, SurfaceInfo,
};
use embedded_ui_widgets::{BindingId, RenderStats, Ui, UiBuilder, UiError};
use shared_view::{DashboardState, DashboardView, dashboard_view};

/// A headless snapshot surface.
///
/// It models a persistent RGB888 display: each flushed `PixelWindow` is
/// copied row by row into a tightly packed "presented" snapshot, so the PPM
/// written by the host comes from committed pixels, not from the renderer's
/// scratch `FrameBuffer`. It also records the damage plan that was flushed.
pub struct SnapshotSurface {
    info: SurfaceInfo,
    presented: Vec<u8>,
    begins: usize,
    ends: usize,
    aborts: usize,
    flushes: Vec<PhysicalRect>,
}

impl SnapshotSurface {
    /// Create an empty snapshot for `info` (which must be RGB888).
    pub fn new(info: SurfaceInfo) -> Self {
        assert_eq!(
            info.format,
            PixelFormat::Rgb888,
            "desktop snapshot is RGB888"
        );
        let bytes = usize::from(info.physical_size.width)
            * usize::from(info.physical_size.height)
            * PixelFormat::Rgb888.bytes_per_pixel();
        Self {
            info,
            presented: vec![0; bytes],
            begins: 0,
            ends: 0,
            aborts: 0,
            flushes: Vec::new(),
        }
    }

    /// Surface info this snapshot was created for.
    pub fn info(&self) -> SurfaceInfo {
        self.info
    }

    /// The committed display pixels, tightly packed RGB888.
    pub fn presented(&self) -> &[u8] {
        &self.presented
    }

    /// Flush regions since the surface was created (or last reset).
    pub fn flushes(&self) -> &[PhysicalRect] {
        &self.flushes
    }

    /// Transaction counters: `(begins, ends, aborts)`.
    pub fn counters(&self) -> (usize, usize, usize) {
        (self.begins, self.ends, self.aborts)
    }

    /// Clear flush regions and transaction counters (keeps the snapshot).
    pub fn reset_log(&mut self) {
        self.begins = 0;
        self.ends = 0;
        self.aborts = 0;
        self.flushes.clear();
    }
}

impl Surface for SnapshotSurface {
    fn info(&self) -> SurfaceInfo {
        self.info
    }

    fn begin(&mut self) -> Result<(), SurfaceError> {
        self.begins += 1;
        Ok(())
    }

    fn flush(&mut self, region: PhysicalRect, pixels: PixelWindow<'_>) -> Result<(), SurfaceError> {
        if pixels.format() != PixelFormat::Rgb888 {
            return Err(SurfaceError::Failed("snapshot expects RGB888 windows"));
        }
        let width = usize::from(self.info.physical_size.width);
        let height = usize::from(self.info.physical_size.height);
        let bpp = PixelFormat::Rgb888.bytes_per_pixel();
        let (origin_x, origin_y) = pixels.origin();
        for row in 0..pixels.height() {
            let source = pixels
                .row(row)
                .ok_or(SurfaceError::Failed("row outside PixelWindow"))?;
            let y = usize::from(origin_y) + usize::from(row);
            let x = usize::from(origin_x);
            if y >= height || x + usize::from(pixels.width()) > width {
                return Err(SurfaceError::Failed("flush window outside snapshot"));
            }
            let start = (y * width + x) * bpp;
            self.presented[start..start + source.len()].copy_from_slice(source);
        }
        self.flushes.push(region);
        Ok(())
    }

    fn end(&mut self) -> Result<(), SurfaceError> {
        self.ends += 1;
        Ok(())
    }

    fn abort(&mut self) {
        self.aborts += 1;
    }
}

fn write_ppm(path: &Path, width: u16, height: u16, rgb: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let header = format!("P6\n{width} {height}\n255\n");
    let mut out = Vec::with_capacity(header.len() + rgb.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(rgb);
    fs::write(path, out)
}

/// The desktop host: shared view + RGB888 target + snapshot surface +
/// 0003 revision bindings driven from a [`DashboardState`].
pub struct DesktopHost {
    ui: Ui,
    target: FrameBuffer,
    surface: SnapshotSurface,
    view: DashboardView,
    temperature_binding: BindingId,
    status_binding: BindingId,
    fill_binding: BindingId,
    revision: u64,
    last_stats: Option<RenderStats>,
}

impl DesktopHost {
    /// Build the shared view at `viewport` (logical pixels, scale 1) as an
    /// RGB888 desktop snapshot.
    pub fn new(viewport: LogicalSize) -> Result<Self, UiError> {
        let mut ui = Ui::new(viewport);
        let view = {
            let mut builder = UiBuilder::new(&mut ui);
            dashboard_view(&mut builder)?
        };
        // The shared view's initial text/fill are `DashboardState::INITIAL`, so
        // binding the same values applies nothing until a state changes.
        let temperature_binding = ui.bind_text(view.temperature)?;
        let status_binding = ui.bind_text(view.status)?;
        let fill_binding = ui.bind_fill(view.card)?;
        let physical = ui.physical_size();
        let target = FrameBuffer::new(physical.width, physical.height, PixelFormat::Rgb888);
        let info = SurfaceInfo {
            physical_size: physical,
            logical_size: ui.viewport(),
            scale: ui.scale(),
            format: PixelFormat::Rgb888,
        };
        let surface = SnapshotSurface::new(info);
        Ok(Self {
            ui,
            target,
            surface,
            view,
            temperature_binding,
            status_binding,
            fill_binding,
            revision: 0,
            last_stats: None,
        })
    }

    /// The runtime (for bounds/damage assertions and debugging).
    pub fn ui(&self) -> &Ui {
        &self.ui
    }

    /// The shared view handles.
    pub fn view(&self) -> DashboardView {
        self.view
    }

    /// The snapshot surface.
    pub fn surface(&self) -> &SnapshotSurface {
        &self.surface
    }

    /// The renderer's scratch target.
    pub fn target(&self) -> &FrameBuffer {
        &self.target
    }

    /// Stats of the most recent [`Self::render`].
    pub fn last_stats(&self) -> Option<&RenderStats> {
        self.last_stats.as_ref()
    }

    /// Committed display pixels (RGB888) after the most recent render.
    pub fn snapshot_rgb(&self) -> &[u8] {
        self.surface.presented()
    }

    /// Flush regions of the most recent render.
    pub fn flushes(&self) -> &[PhysicalRect] {
        self.surface.flushes()
    }

    /// Forget the surface's flush log/counters before a measured frame.
    pub fn reset_log(&mut self) {
        self.surface.reset_log();
    }

    /// Offer `state` to the view's revision bindings (one new revision for
    /// this host). Equal values produce no invalidation through the 0003
    /// equality gate.
    pub fn apply(&mut self, state: &DashboardState) -> Result<(), UiError> {
        self.revision += 1;
        let revision = self.revision;
        self.ui
            .update_text(self.temperature_binding, revision, state.temperature)?;
        self.ui
            .update_text(self.status_binding, revision, state.status)?;
        self.ui
            .update_fill(self.fill_binding, revision, state.card_fill)?;
        Ok(())
    }

    /// Run the complete 0003 present (sync → paint → flush → end → ack).
    pub fn render(&mut self) -> Result<RenderStats, UiError> {
        let stats = self.ui.render(&mut self.target, &mut self.surface)?;
        self.last_stats = Some(stats.clone());
        Ok(stats)
    }

    /// Write the committed snapshot as a binary PPM (P6).
    pub fn write_ppm<P: AsRef<Path>>(&self, path: P) -> io::Result<()> {
        let info = self.surface.info();
        write_ppm(
            path.as_ref(),
            info.physical_size.width,
            info.physical_size.height,
            self.surface.presented(),
        )
    }
}
