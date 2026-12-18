//! Two-phase present tests (`begin_paint` + `present_painted`), the split the
//! Bevy adapter uses for its Paint and Present stages.

use embedded_ui_core::{Edges, LayoutStyle, LogicalSize, PhysicalRect};
use embedded_ui_render::{
    Color, FrameBuffer, Persistence, PixelFormat, PixelWindow, Surface, SurfaceError, SurfaceInfo,
};
use embedded_ui_widgets::{Ui, UiError};

#[derive(Default)]
struct SurfaceLog {
    begins: usize,
    ends: usize,
    aborts: usize,
    flushes: Vec<PhysicalRect>,
    fail_next_begin: bool,
    fail_next_flush: bool,
    fail_next_end: bool,
}

struct RecordingSurface {
    info: SurfaceInfo,
    log: SurfaceLog,
}

impl RecordingSurface {
    fn new(ui: &Ui) -> Self {
        Self {
            info: SurfaceInfo::new(ui.viewport(), ui.scale(), PixelFormat::Rgb888),
            log: SurfaceLog::default(),
        }
    }
}

impl Surface for RecordingSurface {
    fn info(&self) -> SurfaceInfo {
        self.info
    }

    fn begin(&mut self) -> Result<(), SurfaceError> {
        self.log.begins += 1;
        if self.log.fail_next_begin {
            self.log.fail_next_begin = false;
            return Err(SurfaceError::Failed("begin"));
        }
        Ok(())
    }

    fn flush(&mut self, region: PhysicalRect, pixels: PixelWindow<'_>) -> Result<(), SurfaceError> {
        if self.log.fail_next_flush {
            self.log.fail_next_flush = false;
            return Err(SurfaceError::Failed("flush"));
        }
        // Touch every row so the borrow contract is exercised.
        for row in 0..pixels.height() {
            assert!(pixels.row(row).is_some());
        }
        self.log.flushes.push(region);
        Ok(())
    }

    fn end(&mut self) -> Result<(), SurfaceError> {
        if self.log.fail_next_end {
            self.log.fail_next_end = false;
            return Err(SurfaceError::Failed("end"));
        }
        self.log.ends += 1;
        Ok(())
    }

    fn abort(&mut self) {
        self.log.aborts += 1;
    }

    fn persistence(&self) -> Persistence {
        Persistence::Persistent
    }
}

fn dashboard() -> (Ui, NodeIdAlias) {
    let mut ui = Ui::new(LogicalSize::new(160.0, 120.0));
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0)
                .padding(Edges::all(8.0)),
        )
        .unwrap();
    let card = ui
        .panel(root, LayoutStyle::column().width_percent(100.0))
        .unwrap();
    let _label = ui.text(card, "25.3 C").unwrap();
    (ui, NodeIdAlias { root, card })
}

struct NodeIdAlias {
    root: embedded_ui_core::NodeId,
    card: embedded_ui_core::NodeId,
}

#[test]
fn begin_paint_does_not_acknowledge_until_present_painted_succeeds() {
    let (mut ui, view) = dashboard();
    let mut target = FrameBuffer::new(160, 120, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    let _ = view.root;

    let painted = ui.begin_paint(&mut target, &mut surface).unwrap();
    assert!(!painted.is_empty());
    assert!(painted.layout_ran());
    assert_eq!(painted.damage(), &[PhysicalRect::new(0, 0, 160, 120)]);
    // Paint began the transaction and painted, but has not flushed or ended.
    assert_eq!(
        (surface.log.begins, surface.log.ends, surface.log.aborts),
        (1, 0, 0)
    );
    assert!(surface.log.flushes.is_empty());
    assert!(
        !ui.damage().is_empty(),
        "damage is not acknowledged before Present"
    );

    let stats = ui.present_painted(&target, &mut surface, painted).unwrap();
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 160, 120)]);
    assert!(stats.layout_ran);
    assert_eq!(stats.flushed_regions, 1);
    assert_eq!(stats.flushed_bytes, 160 * 120 * 3);
    assert_eq!(
        (surface.log.begins, surface.log.ends, surface.log.aborts),
        (1, 1, 0)
    );
    assert_eq!(surface.log.flushes.len(), 1);
    assert!(ui.damage().is_empty());
    assert_eq!(ui.layout_runs(), 1);

    // An idle split frame makes no Surface calls at all.
    let painted = ui.begin_paint(&mut target, &mut surface).unwrap();
    assert!(painted.is_empty());
    let stats = ui.present_painted(&target, &mut surface, painted).unwrap();
    assert!(stats.damage.is_empty());
    assert_eq!((surface.log.begins, surface.log.ends), (1, 1));
    assert_eq!(surface.log.flushes.len(), 1);
}

#[test]
fn a_failed_begin_in_begin_paint_leaves_target_and_damage_untouched_for_retry() {
    let (mut ui, view) = dashboard();
    let mut target = FrameBuffer::new(160, 120, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();
    surface.log.flushes.clear();
    let before = target.to_rgb888();

    ui.set_fill(view.card, Color::rgb(60, 70, 80)).unwrap();
    surface.log.fail_next_begin = true;
    let error = ui.begin_paint(&mut target, &mut surface).unwrap_err();
    assert!(matches!(
        error,
        UiError::Surface(SurfaceError::Failed("begin"))
    ));
    assert!(
        !ui.damage().is_empty(),
        "damage stays pending after failed begin"
    );
    assert_eq!(
        (surface.log.begins, surface.log.ends, surface.log.aborts),
        (2, 1, 0),
        "no transaction started, so no abort"
    );
    assert!(surface.log.flushes.is_empty());
    assert_eq!(target.to_rgb888(), before, "begin runs before any paint");

    // Retry through the split API commits and acknowledges.
    let painted = ui.begin_paint(&mut target, &mut surface).unwrap();
    let stats = ui.present_painted(&target, &mut surface, painted).unwrap();
    assert_eq!(stats.flushed_regions, 1);
    assert_eq!(surface.log.flushes.len(), 1);
    assert!(ui.damage().is_empty());
    assert_eq!((surface.log.begins, surface.log.ends), (3, 2));
}

#[test]
fn flush_and_end_failures_in_present_painted_abort_and_keep_damage() {
    let (mut ui, view) = dashboard();
    let mut target = FrameBuffer::new(160, 120, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();
    surface.log.flushes.clear();
    let card = PhysicalRect::from_logical(
        ui.bounds(view.card).unwrap(),
        ui.scale(),
        ui.physical_size(),
    )
    .unwrap();

    // Failed flush.
    ui.set_fill(view.card, Color::rgb(60, 70, 80)).unwrap();
    let painted = ui.begin_paint(&mut target, &mut surface).unwrap();
    surface.log.fail_next_flush = true;
    let error = ui
        .present_painted(&target, &mut surface, painted)
        .unwrap_err();
    assert!(matches!(
        error,
        UiError::Surface(SurfaceError::Failed("flush"))
    ));
    assert_eq!(surface.log.aborts, 1);
    assert_eq!(
        surface.log.ends, 1,
        "end was not called after a failed flush"
    );
    assert_eq!(ui.damage(), &[card], "damage kept for retry");

    // Retry succeeds with a fresh split frame.
    let painted = ui.begin_paint(&mut target, &mut surface).unwrap();
    let stats = ui.present_painted(&target, &mut surface, painted).unwrap();
    assert_eq!(stats.damage, vec![card]);
    assert_eq!(surface.log.flushes, vec![card]);

    // Failed end.
    surface.log.flushes.clear();
    ui.set_fill(view.card, Color::rgb(50, 60, 70)).unwrap();
    let painted = ui.begin_paint(&mut target, &mut surface).unwrap();
    surface.log.fail_next_end = true;
    let error = ui
        .present_painted(&target, &mut surface, painted)
        .unwrap_err();
    assert!(matches!(
        error,
        UiError::Surface(SurfaceError::Failed("end"))
    ));
    assert_eq!(surface.log.aborts, 2);
    assert_eq!(ui.damage(), &[card]);
    assert_eq!(surface.log.flushes.len(), 1);

    let painted = ui.begin_paint(&mut target, &mut surface).unwrap();
    let stats = ui.present_painted(&target, &mut surface, painted).unwrap();
    assert_eq!(stats.damage, vec![card]);
    assert!(ui.damage().is_empty());
    assert_eq!(surface.log.ends, 3);
}
