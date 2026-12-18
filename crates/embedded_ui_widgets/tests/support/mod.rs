//! Shared helpers for the 0005 input/focus/slider integration tests.

#![allow(dead_code)]

use embedded_ui_core::{Edges, LayoutStyle, LogicalRect, PhysicalRect};
use embedded_ui_render::{
    FrameBuffer, Persistence, PixelFormat, PixelWindow, Surface, SurfaceError, SurfaceInfo,
};
use embedded_ui_widgets::Ui;

#[derive(Clone, Debug)]
pub struct Flush {
    pub region: PhysicalRect,
    pub width: u16,
    pub height: u16,
}

pub struct RecordingSurface {
    info: SurfaceInfo,
    pub flushes: Vec<Flush>,
    pub begins: usize,
    pub ends: usize,
    pub aborts: usize,
}

impl RecordingSurface {
    pub fn new(ui: &Ui) -> Self {
        Self {
            info: SurfaceInfo::new(ui.viewport(), ui.scale(), PixelFormat::Rgb888),
            flushes: Vec::new(),
            begins: 0,
            ends: 0,
            aborts: 0,
        }
    }

    pub fn reset(&mut self) {
        self.flushes.clear();
        self.begins = 0;
        self.ends = 0;
        self.aborts = 0;
    }

    pub fn regions(&self) -> Vec<PhysicalRect> {
        self.flushes.iter().map(|flush| flush.region).collect()
    }
}

impl Surface for RecordingSurface {
    fn info(&self) -> SurfaceInfo {
        self.info
    }

    fn begin(&mut self) -> Result<(), SurfaceError> {
        self.begins += 1;
        Ok(())
    }

    fn flush(&mut self, region: PhysicalRect, pixels: PixelWindow<'_>) -> Result<(), SurfaceError> {
        self.flushes.push(Flush {
            region,
            width: pixels.width(),
            height: pixels.height(),
        });
        Ok(())
    }

    fn end(&mut self) -> Result<(), SurfaceError> {
        self.ends += 1;
        Ok(())
    }

    fn abort(&mut self) {
        self.aborts += 1;
    }

    fn persistence(&self) -> Persistence {
        Persistence::Persistent
    }
}

/// A thin wrapper keeping the common `Ui` + target + surface triple together.
pub struct Harness {
    pub ui: Ui,
    pub target: FrameBuffer,
    pub surface: RecordingSurface,
}

impl Harness {
    pub fn new(ui: Ui) -> Self {
        let physical = ui.physical_size();
        let target = FrameBuffer::new(physical.width, physical.height, PixelFormat::Rgb888);
        let surface = RecordingSurface::new(&ui);
        Self {
            ui,
            target,
            surface,
        }
    }

    /// Present the current frame and return `(layout_ran, damage, flush regions)`.
    pub fn frame(&mut self) -> (bool, Vec<PhysicalRect>, Vec<PhysicalRect>) {
        self.surface.reset();
        let stats = self.ui.render(&mut self.target, &mut self.surface).unwrap();
        (stats.layout_ran, stats.damage, self.surface.regions())
    }

    pub fn rgb(&self) -> Vec<u8> {
        self.target.to_rgb888()
    }
}

pub fn physical(ui: &Ui, id: embedded_ui_core::NodeId) -> PhysicalRect {
    PhysicalRect::from_logical(ui.bounds(id).unwrap(), ui.scale(), ui.physical_size())
        .expect("visible bounds")
}

pub fn logical(ui: &Ui, id: embedded_ui_core::NodeId) -> LogicalRect {
    ui.bounds(id).expect("node has bounds")
}

pub fn changed_pixels(before: &[u8], after: &[u8], width: u16, height: u16) -> Vec<(u16, u16)> {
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

pub fn assert_changes_within(changed: &[(u16, u16)], regions: &[PhysicalRect]) {
    for &(x, y) in changed {
        assert!(
            regions
                .iter()
                .any(|region| region.contains(i32::from(x), i32::from(y))),
            "pixel ({x}, {y}) changed outside the reported damage {regions:?}"
        );
    }
}

/// Root column filling a 200x120 viewport with 8px padding and 6px gaps.
pub fn root_style() -> LayoutStyle {
    LayoutStyle::column()
        .width_percent(100.0)
        .height_percent(100.0)
        .padding(Edges::all(8.0))
        .gap(6.0)
}
