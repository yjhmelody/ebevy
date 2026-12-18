#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

//! Minimal 240×240 RGB565 MCU simulator host for the shared dashboard view.

use std::fs;
use std::io;
use std::path::Path;

use embedded_ui_core::{LogicalSize, PhysicalRect};
use embedded_ui_render::{
    FrameBuffer, PixelFormat, PixelWindow, Surface, SurfaceError, SurfaceInfo,
};
use embedded_ui_widgets::{BindingId, RenderStats, Ui, UiBuilder, UiError};
use shared_view::{DashboardState, DashboardView, dashboard_view};

/// Default logical/physical size of the simulated MCU screen.
pub const SCREEN_SIZE: LogicalSize = LogicalSize::new(240.0, 240.0);
/// Pixel format of the simulated LCD: 16-bit 5-6-5, low byte first.
pub const SCREEN_FORMAT: PixelFormat = PixelFormat::Rgb565;

/// A simulated RGB565 LCD: a framebuffer whose pixel bytes are written by
/// `PixelWindow` flushes (partial windows included).
pub struct Rgb565Surface {
    info: SurfaceInfo,
    screen: Vec<u8>,
    begins: usize,
    ends: usize,
    aborts: usize,
    flushes: Vec<PhysicalRect>,
    bytes_written: usize,
}

impl Rgb565Surface {
    /// Create a blank simulated screen for `info` (which must be RGB565).
    pub fn new(info: SurfaceInfo) -> Self {
        assert_eq!(info.format, SCREEN_FORMAT, "mcu-sim uses RGB565");
        let bytes = usize::from(info.physical_size.width)
            * usize::from(info.physical_size.height)
            * SCREEN_FORMAT.bytes_per_pixel();
        Self {
            info,
            screen: vec![0; bytes],
            begins: 0,
            ends: 0,
            aborts: 0,
            flushes: Vec::new(),
            bytes_written: 0,
        }
    }

    /// Surface info this screen was created for.
    pub fn info(&self) -> SurfaceInfo {
        self.info
    }

    /// Raw screen bytes: width × height × 2, little-endian RGB565.
    pub fn screen_rgb565(&self) -> &[u8] {
        &self.screen
    }

    /// Decode the screen to tightly packed RGB888 for viewing/tests.
    pub fn screen_rgb888(&self) -> Vec<u8> {
        let width = usize::from(self.info.physical_size.width);
        let height = usize::from(self.info.physical_size.height);
        let mut out = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                let offset = (y * width + x) * 2;
                let value = u16::from_le_bytes([self.screen[offset], self.screen[offset + 1]]);
                let r = ((value >> 11) & 0x1f) as u8;
                let g = ((value >> 5) & 0x3f) as u8;
                let b = (value & 0x1f) as u8;
                out.push((r << 3) | (r >> 2));
                out.push((g << 2) | (g >> 4));
                out.push((b << 3) | (b >> 2));
            }
        }
        out
    }

    /// One RGB565 pixel at `(x, y)` decoded as `(r, g, b)` 8-bit values.
    pub fn rgb_at(&self, x: u16, y: u16) -> Option<(u8, u8, u8)> {
        if x >= self.info.physical_size.width || y >= self.info.physical_size.height {
            return None;
        }
        let width = usize::from(self.info.physical_size.width);
        let offset = (usize::from(y) * width + usize::from(x)) * 2;
        let value = u16::from_le_bytes([self.screen[offset], self.screen[offset + 1]]);
        let r = ((value >> 11) & 0x1f) as u8;
        let g = ((value >> 5) & 0x3f) as u8;
        let b = (value & 0x1f) as u8;
        Some((
            (r << 3) | (r >> 2),
            (g << 2) | (g >> 4),
            (b << 3) | (b >> 2),
        ))
    }

    /// Flush regions since the surface was created (or last reset).
    pub fn flushes(&self) -> &[PhysicalRect] {
        &self.flushes
    }

    /// Bytes copied into the simulated screen since creation.
    pub fn bytes_written(&self) -> usize {
        self.bytes_written
    }

    /// Transaction counters: `(begins, ends, aborts)`.
    pub fn counters(&self) -> (usize, usize, usize) {
        (self.begins, self.ends, self.aborts)
    }

    /// Clear flush regions/counters (keeps the screen contents).
    pub fn reset_log(&mut self) {
        self.begins = 0;
        self.ends = 0;
        self.aborts = 0;
        self.flushes.clear();
        self.bytes_written = 0;
    }
}

impl Surface for Rgb565Surface {
    fn info(&self) -> SurfaceInfo {
        self.info
    }

    fn begin(&mut self) -> Result<(), SurfaceError> {
        self.begins += 1;
        Ok(())
    }

    fn flush(&mut self, region: PhysicalRect, pixels: PixelWindow<'_>) -> Result<(), SurfaceError> {
        if pixels.format() != SCREEN_FORMAT {
            return Err(SurfaceError::Failed("mcu-sim expects RGB565 windows"));
        }
        let width = usize::from(self.info.physical_size.width);
        let height = usize::from(self.info.physical_size.height);
        let bpp = SCREEN_FORMAT.bytes_per_pixel();
        let (origin_x, origin_y) = pixels.origin();
        for row in 0..pixels.height() {
            let source = pixels
                .row(row)
                .ok_or(SurfaceError::Failed("row outside PixelWindow"))?;
            let y = usize::from(origin_y) + usize::from(row);
            let x = usize::from(origin_x);
            if y >= height || x + usize::from(pixels.width()) > width {
                return Err(SurfaceError::Failed(
                    "flush window outside simulated screen",
                ));
            }
            let start = (y * width + x) * bpp;
            self.screen[start..start + source.len()].copy_from_slice(source);
            self.bytes_written += source.len();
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

/// The MCU-sim host: shared view + RGB565 target/surface + 0003 revision
/// bindings driven from a [`DashboardState`].
pub struct McuSimHost {
    ui: Ui,
    target: FrameBuffer,
    surface: Rgb565Surface,
    view: DashboardView,
    temperature_binding: BindingId,
    status_binding: BindingId,
    fill_binding: BindingId,
    revision: u64,
    last_stats: Option<RenderStats>,
}

impl McuSimHost {
    /// Build the shared view on an RGB565 target at `viewport` (240×240 for
    /// the default MCU simulator; any size is accepted for tests).
    pub fn new(viewport: LogicalSize) -> Result<Self, UiError> {
        let mut ui = Ui::new(viewport);
        let view = {
            let mut builder = UiBuilder::new(&mut ui);
            dashboard_view(&mut builder)?
        };
        let temperature_binding = ui.bind_text(view.temperature)?;
        let status_binding = ui.bind_text(view.status)?;
        let fill_binding = ui.bind_fill(view.card)?;
        let physical = ui.physical_size();
        let target = FrameBuffer::new(physical.width, physical.height, SCREEN_FORMAT);
        let info = SurfaceInfo {
            physical_size: physical,
            logical_size: ui.viewport(),
            scale: ui.scale(),
            format: SCREEN_FORMAT,
        };
        let surface = Rgb565Surface::new(info);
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

    /// The simulated RGB565 screen.
    pub fn surface(&self) -> &Rgb565Surface {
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

    /// Raw RGB565 screen bytes after the most recent render.
    pub fn screen_rgb565(&self) -> &[u8] {
        self.surface.screen_rgb565()
    }

    /// Flush regions of the most recent render.
    pub fn flushes(&self) -> &[PhysicalRect] {
        self.surface.flushes()
    }

    /// Forget the screen's flush log/counters before a measured frame.
    pub fn reset_log(&mut self) {
        self.surface.reset_log();
    }

    /// Offer `state` to the view's revision bindings.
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

    /// Write the decoded screen as a binary PPM (P6) for visual inspection.
    pub fn write_ppm<P: AsRef<Path>>(&self, path: P) -> io::Result<()> {
        let info = self.surface.info();
        write_ppm(
            path.as_ref(),
            info.physical_size.width,
            info.physical_size.height,
            &self.surface.screen_rgb888(),
        )
    }

    /// Write the raw little-endian RGB565 screen bytes.
    pub fn write_rgb565<P: AsRef<Path>>(&self, path: P) -> io::Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, self.surface.screen_rgb565())
    }
}
