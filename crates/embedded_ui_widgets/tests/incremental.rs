use embedded_ui_core::{Edges, LayoutStyle, LogicalSize, NodeId, PhysicalRect};
use embedded_ui_render::{
    Color, FrameBuffer, Persistence, PixelFormat, PixelWindow, Surface, SurfaceError, SurfaceInfo,
};
use embedded_ui_widgets::{Ui, UiError, UiLimits};

#[derive(Clone, Debug)]
struct Flush {
    region: PhysicalRect,
    bytes: Vec<u8>,
    width: u16,
    height: u16,
}

struct RecordingSurface {
    info: SurfaceInfo,
    flushes: Vec<Flush>,
    begins: usize,
    ends: usize,
    aborts: usize,
    fail_next_flush: bool,
    fail_next_end: bool,
    needs_redraw: bool,
    persistence: Persistence,
}

impl RecordingSurface {
    fn new(ui: &Ui) -> Self {
        Self {
            info: SurfaceInfo::new(ui.viewport(), ui.scale(), PixelFormat::Rgb888),
            flushes: Vec::new(),
            begins: 0,
            ends: 0,
            aborts: 0,
            fail_next_flush: false,
            fail_next_end: false,
            needs_redraw: false,
            persistence: Persistence::Persistent,
        }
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
        if self.fail_next_flush {
            self.fail_next_flush = false;
            return Err(SurfaceError::Failed("injected flush error"));
        }
        let mut bytes = Vec::new();
        for row in 0..pixels.height() {
            bytes.extend_from_slice(pixels.row(row).expect("row in window"));
        }
        self.flushes.push(Flush {
            region,
            bytes,
            width: pixels.width(),
            height: pixels.height(),
        });
        Ok(())
    }

    fn end(&mut self) -> Result<(), SurfaceError> {
        if self.fail_next_end {
            self.fail_next_end = false;
            return Err(SurfaceError::Failed("injected end error"));
        }
        self.ends += 1;
        self.needs_redraw = false;
        Ok(())
    }

    fn abort(&mut self) {
        self.aborts += 1;
    }

    fn persistence(&self) -> Persistence {
        self.persistence
    }

    fn needs_redraw(&self) -> bool {
        self.needs_redraw
    }
}

fn build_dashboard() -> (Ui, NodeId, NodeId) {
    let mut ui = Ui::new(LogicalSize::new(320.0, 240.0));
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0)
                .padding(Edges::all(14.0))
                .gap(8.0),
        )
        .unwrap();
    let _heading = ui.heading(root, "Device Status").unwrap();
    let card = ui
        .panel(
            root,
            LayoutStyle::column()
                .width_percent(100.0)
                .padding(Edges::all(12.0))
                .gap(4.0),
        )
        .unwrap();
    let _caption = ui.muted(card, "TEMPERATURE").unwrap();
    let temperature = ui.text(card, "25.3 C").unwrap();
    (ui, card, temperature)
}

fn physical(ui: &Ui, id: NodeId) -> PhysicalRect {
    PhysicalRect::from_logical(ui.bounds(id).unwrap(), ui.scale(), ui.physical_size()).unwrap()
}

fn assert_changed_only_inside(
    before: &[u8],
    after: &[u8],
    width: u16,
    regions: &[PhysicalRect],
) -> usize {
    let mut changed = 0;
    for (index, (a, b)) in before
        .as_chunks::<3>()
        .0
        .iter()
        .zip(after.as_chunks::<3>().0.iter())
        .enumerate()
    {
        if a != b {
            changed += 1;
            let x = (index % usize::from(width)) as i32;
            let y = (index / usize::from(width)) as i32;
            assert!(
                regions.iter().any(|rect| rect.contains(x, y)),
                "pixel ({x},{y}) changed outside damage {regions:?}"
            );
        }
    }
    changed
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[test]
fn initial_frame_pixels_are_deterministic() {
    let (mut ui, _card, _temperature) = build_dashboard();
    let mut target = FrameBuffer::new(320, 240, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();
    let hash = fnv1a(&target.to_rgb888());
    assert_eq!(
        hash, 0x7dabc9a62ed75105,
        "the initial software-rendered frame changed"
    );
}

#[test]
fn initial_frame_is_full_then_text_update_is_local() {
    let (mut ui, _card, temperature) = build_dashboard();
    let mut target = FrameBuffer::new(320, 240, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);

    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(stats.layout_ran);
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 320, 240)]);
    assert_eq!(stats.flushed_regions, 1);
    assert_eq!(surface.flushes.len(), 1);
    assert_eq!(surface.flushes[0].region, stats.damage[0]);
    assert_eq!(surface.flushes[0].width, 320);
    assert_eq!(surface.flushes[0].height, 240);
    assert_eq!(surface.flushes[0].bytes.len(), 320 * 240 * 3);
    assert_eq!(surface.ends, 1);
    assert!(ui.damage().is_empty());

    let before = target.to_rgb888();
    let text_rect = physical(&ui, temperature);
    let layout_runs = ui.layout_runs();
    surface.flushes.clear();

    ui.set_text(temperature, "26.8 C").unwrap();
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(!stats.layout_ran);
    assert_eq!(
        ui.layout_runs(),
        layout_runs,
        "same-size text must not relayout"
    );
    assert_eq!(stats.damage, vec![text_rect]);
    assert_eq!(stats.flushed_regions, 1);
    let after = target.to_rgb888();
    let changed = assert_changed_only_inside(&before, &after, 320, &stats.damage);
    assert!(
        changed > 0,
        "text change must alter pixels inside the damaged region"
    );
    assert!(
        changed < 320 * 240,
        "text change must not repaint the whole screen"
    );
    assert!(ui.damage().is_empty());

    // Rendering again without a state change is a true no-op.
    let begins = surface.begins;
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(stats.damage.is_empty());
    assert_eq!(stats.flushed_regions, 0);
    assert_eq!(surface.begins, begins);
}

#[test]
fn paint_only_change_skips_layout_and_only_damages_that_node() {
    let (mut ui, card, _temperature) = build_dashboard();
    let mut target = FrameBuffer::new(320, 240, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();
    let before = target.to_rgb888();
    let layout_runs = ui.layout_runs();
    let card_rect = physical(&ui, card);

    ui.set_fill(card, Color::rgb(40, 54, 66)).unwrap();
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(!stats.layout_ran);
    assert_eq!(ui.layout_runs(), layout_runs);
    assert_eq!(stats.damage, vec![card_rect]);
    assert!(card_rect.area() < 320 * 240);

    let after = target.to_rgb888();
    let changed = assert_changed_only_inside(&before, &after, 320, &stats.damage);
    assert!(changed > 0);
    assert!(changed < 320 * 240);
}

#[test]
fn text_measure_change_relayouts_and_damages_old_and_new_bounds() {
    let mut ui = Ui::new(LogicalSize::new(200.0, 120.0));
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0)
                .padding(Edges::all(8.0))
                .gap(4.0),
        )
        .unwrap();
    let first = ui.text(root, "9").unwrap();
    let _second = ui.text(root, "OK").unwrap();
    let mut target = FrameBuffer::new(200, 120, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();

    let old = physical(&ui, first);
    let old_logical = ui.bounds(first).unwrap();
    ui.set_text(first, "10.0").unwrap();
    let stats = ui.render(&mut target, &mut surface).unwrap();
    let new = physical(&ui, first);
    let new_logical = ui.bounds(first).unwrap();

    assert!(stats.layout_ran);
    assert!(new_logical.width > old_logical.width);
    assert_ne!(old, new);
    for rect in [old, new] {
        let cx = rect.x + i32::from(rect.width) / 2;
        let cy = rect.y + i32::from(rect.height) / 2;
        assert!(
            stats.damage.iter().any(|region| region.contains(cx, cy)),
            "damage {:?} must cover {rect:?}",
            stats.damage
        );
    }
}

#[test]
fn failed_flush_keeps_damage_and_retry_acknowledges_it() {
    let (mut ui, card, _temperature) = build_dashboard();
    let mut target = FrameBuffer::new(320, 240, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();
    surface.flushes.clear();

    ui.set_fill(card, Color::rgb(60, 70, 80)).unwrap();
    surface.fail_next_flush = true;
    let error = ui.render(&mut target, &mut surface).unwrap_err();
    assert!(matches!(error, UiError::Surface(SurfaceError::Failed(_))));
    assert!(
        !ui.damage().is_empty(),
        "failed transfer must keep damage pending"
    );
    assert_eq!(surface.aborts, 1);
    assert!(surface.flushes.is_empty());

    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert_eq!(stats.flushed_regions, 1);
    assert!(ui.damage().is_empty());
    assert_eq!(surface.flushes.len(), 1);

    // The end/commit step is part of the same contract: failure there also
    // leaves the damage pending for another attempt.
    surface.flushes.clear();
    ui.set_fill(card, Color::rgb(70, 80, 90)).unwrap();
    surface.fail_next_end = true;
    let error = ui.render(&mut target, &mut surface).unwrap_err();
    assert!(matches!(error, UiError::Surface(SurfaceError::Failed(_))));
    assert!(!ui.damage().is_empty());
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert_eq!(stats.flushed_regions, 1);
    assert!(ui.damage().is_empty());
}

#[test]
fn content_loss_and_transient_surfaces_promote_to_full_repaint() {
    let (mut ui, card, _temperature) = build_dashboard();
    let mut target = FrameBuffer::new(320, 240, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();

    surface.needs_redraw = true;
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 320, 240)]);
    assert!(
        !surface.needs_redraw,
        "successful end acknowledges content loss"
    );
    assert!(ui.damage().is_empty());

    surface.persistence = Persistence::Transient;
    ui.set_fill(card, Color::rgb(50, 60, 70)).unwrap();
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 320, 240)]);

    // No damage = no transfer, even on a transient surface.
    let begins = surface.begins;
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(stats.damage.is_empty());
    assert_eq!(surface.begins, begins);
}

#[test]
fn node_capacity_is_an_explicit_error() {
    let mut ui = Ui::with_limits(
        LogicalSize::new(100.0, 100.0),
        UiLimits {
            max_nodes: 2,
            ..UiLimits::default()
        },
    );
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0),
        )
        .unwrap();
    let _first = ui.text(root, "a").unwrap();
    let error = ui.text(root, "b").unwrap_err();
    assert!(matches!(error, UiError::Tree(_)));
    assert_eq!(ui.node_count(), 2);
}
