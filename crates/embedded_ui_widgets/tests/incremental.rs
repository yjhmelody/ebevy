use embedded_ui_core::layout::LayoutError;
use embedded_ui_core::{Edges, LayoutStyle, LogicalSize, NodeId, PhysicalRect, TreeError};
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
    origin: (u16, u16),
    stride: usize,
    format: PixelFormat,
}

struct RecordingSurface {
    info: SurfaceInfo,
    flushes: Vec<Flush>,
    begins: usize,
    ends: usize,
    aborts: usize,
    fail_next_begin: bool,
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
            fail_next_begin: false,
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
        if self.fail_next_begin {
            self.fail_next_begin = false;
            return Err(SurfaceError::Failed("injected begin error"));
        }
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
            origin: pixels.origin(),
            stride: pixels.stride(),
            format: pixels.format(),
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

/// Assert that every pixel of `rect` lies inside at least one damage region.
fn assert_fully_damaged(regions: &[PhysicalRect], rect: PhysicalRect) {
    for y in rect.y..rect.bottom() {
        for x in rect.x..rect.right() {
            assert!(
                regions.iter().any(|region| region.contains(x, y)),
                "pixel ({x},{y}) of {rect:?} is not covered by damage {regions:?}"
            );
        }
    }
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
    // The partial flush carries the window's origin, stride and format, and
    // its bytes are the region's rows copied with the full-frame stride.
    assert_eq!(surface.flushes.len(), 1);
    let flush = &surface.flushes[0];
    let flush_bytes = usize::from(text_rect.width) * usize::from(text_rect.height) * 3;
    assert_eq!(stats.flushed_bytes, flush_bytes);
    assert!(stats.flushed_bytes > 0);
    assert!(stats.flushed_bytes < 320 * 240 * 3);
    assert_eq!(flush.region, text_rect);
    assert_eq!(flush.width, text_rect.width);
    assert_eq!(flush.height, text_rect.height);
    assert_eq!(flush.origin, (text_rect.x as u16, text_rect.y as u16));
    assert_eq!(flush.stride, target.stride());
    assert_eq!(flush.format, PixelFormat::Rgb888);
    assert_eq!(flush.bytes.len(), flush_bytes);
    assert!(flush.stride > usize::from(flush.width) * 3);
    for row in 0..flush.height {
        let y = text_rect.y + i32::from(row);
        let expected_start = (y as usize * 320 + text_rect.x as usize) * 3;
        let row_bytes = usize::from(flush.width) * 3;
        let expected = &after[expected_start..expected_start + row_bytes];
        let actual_start = usize::from(row) * row_bytes;
        let actual = &flush.bytes[actual_start..actual_start + row_bytes];
        assert_eq!(actual, expected, "row {row} of the partial flush window");
    }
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
            LayoutStyle::row()
                .width_percent(100.0)
                .height_percent(100.0)
                .padding(Edges::all(8.0))
                .gap(4.0),
        )
        .unwrap();
    let first = ui.text(root, "9").unwrap();
    let second = ui.text(root, "OK").unwrap();
    let mut target = FrameBuffer::new(200, 120, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();

    let old = physical(&ui, first);
    let second_old = physical(&ui, second);
    let old_logical = ui.bounds(first).unwrap();
    ui.set_text(first, "10.0").unwrap();
    let stats = ui.render(&mut target, &mut surface).unwrap();
    let new = physical(&ui, first);
    let second_new = physical(&ui, second);
    let new_logical = ui.bounds(first).unwrap();

    assert!(stats.layout_ran);
    assert!(new_logical.width > old_logical.width);
    assert_ne!(old, new);
    assert_ne!(
        second_old, second_new,
        "the sibling must move when the first text grows"
    );
    for rect in [old, new, second_old, second_new] {
        assert_fully_damaged(&stats.damage, rect);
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
    let aborts = surface.aborts;
    let ends = surface.ends;
    surface.fail_next_end = true;
    let error = ui.render(&mut target, &mut surface).unwrap_err();
    assert!(matches!(error, UiError::Surface(SurfaceError::Failed(_))));
    assert!(!ui.damage().is_empty());
    assert_eq!(
        surface.aborts,
        aborts + 1,
        "an end failure must abort the unfinished frame"
    );
    assert_eq!(
        surface.ends, ends,
        "a failing end is not a successful commit"
    );
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert_eq!(stats.flushed_regions, 1);
    assert!(ui.damage().is_empty());
    assert_eq!(surface.ends, ends + 1);
}

#[test]
fn failed_begin_keeps_damage_without_flush_end_or_abort_and_retries() {
    let (mut ui, card, _temperature) = build_dashboard();
    let mut target = FrameBuffer::new(320, 240, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();
    surface.flushes.clear();

    let before = target.to_rgb888();
    let card_rect = physical(&ui, card);
    ui.set_fill(card, Color::rgb(60, 70, 80)).unwrap();
    let begins = surface.begins;
    let ends = surface.ends;
    let aborts = surface.aborts;
    surface.fail_next_begin = true;
    let error = ui.render(&mut target, &mut surface).unwrap_err();
    assert!(matches!(error, UiError::Surface(SurfaceError::Failed(_))));
    assert!(
        !ui.damage().is_empty(),
        "a failed begin must keep damage pending"
    );
    assert_eq!(surface.begins, begins + 1, "begin was attempted once");
    assert_eq!(surface.ends, ends, "no end after a failed begin");
    assert_eq!(
        surface.aborts, aborts,
        "no transaction was started, so begin failure needs no abort"
    );
    assert!(surface.flushes.is_empty(), "no flush after a failed begin");
    assert_eq!(
        target.to_rgb888(),
        before,
        "painting happens after a successful begin, so the target is untouched"
    );

    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert_eq!(stats.flushed_regions, 1);
    assert_eq!(
        stats.flushed_bytes,
        usize::from(card_rect.width) * usize::from(card_rect.height) * 3
    );
    assert_eq!(surface.flushes.len(), 1);
    assert_eq!(surface.flushes[0].region, card_rect);
    assert_eq!(surface.ends, ends + 1);
    assert_eq!(surface.aborts, aborts);
    assert!(ui.damage().is_empty());
    assert_ne!(target.to_rgb888(), before);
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

#[test]
fn failed_add_to_a_stale_parent_does_not_leak_a_node() {
    let mut ui = Ui::new(LogicalSize::new(100.0, 60.0));
    let root = ui
        .root(
            LayoutStyle::row()
                .width_percent(100.0)
                .height_percent(100.0),
        )
        .unwrap();
    let temporary = ui.text(root, "x").unwrap();
    ui.remove_subtree(temporary).unwrap();
    let count = ui.node_count();

    let error = ui.text(temporary, "y").unwrap_err();
    assert!(matches!(
        error,
        UiError::Tree(TreeError::UnknownNode(id)) if id == temporary
    ));
    assert_eq!(
        ui.node_count(),
        count,
        "a failed add must not leave an orphan node or consume capacity"
    );

    // The tree is still usable: adding under the live root works and renders.
    let label = ui.text(root, "ok").unwrap();
    let mut target = FrameBuffer::new(100, 60, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(stats.layout_ran);
    assert!(ui.bounds(label).is_some());
    assert!(ui.damage().is_empty());
}

#[test]
fn same_value_set_text_and_set_fill_do_no_work() {
    let (mut ui, card, temperature) = build_dashboard();
    let mut target = FrameBuffer::new(320, 240, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();
    let layout_runs = ui.layout_runs();
    let begins = surface.begins;
    let ends = surface.ends;
    surface.flushes.clear();

    // Both setters compare first: writing the value that is already visible
    // must not mark paint, queue layout or create damage.
    let current_fill = ui.theme().surface;
    ui.set_text(temperature, "25.3 C").unwrap();
    ui.set_fill(card, current_fill).unwrap();
    assert!(ui.damage().is_empty());
    assert!(!ui.tree().layout_dirty());

    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(!stats.layout_ran);
    assert_eq!(ui.layout_runs(), layout_runs);
    assert!(stats.damage.is_empty());
    assert_eq!(stats.flushed_regions, 0);
    assert_eq!(stats.flushed_bytes, 0);
    assert_eq!(surface.begins, begins);
    assert_eq!(surface.ends, ends);
    assert!(surface.flushes.is_empty());
    assert!(ui.damage().is_empty());
}

#[test]
fn v0_clip_rule_paints_and_damages_overflowing_children() {
    // v0 clips damage and paint only to the viewport; there is no ancestor
    // clip. A child that overflows its parent is still painted at its own
    // bounds, and a damage region that misses the parent must still reach it.
    let mut ui = Ui::new(LogicalSize::new(120.0, 80.0));
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0)
                .padding(Edges::all(10.0)),
        )
        .unwrap();
    let parent = ui
        .container(
            root,
            LayoutStyle::row()
                .width_px(20.0)
                .height_px(10.0)
                .shrink(0.0),
        )
        .unwrap();
    let near = ui
        .container(
            parent,
            LayoutStyle::default()
                .width_px(30.0)
                .height_px(10.0)
                .shrink(0.0),
        )
        .unwrap();
    let far = ui
        .container(
            parent,
            LayoutStyle::default()
                .width_px(30.0)
                .height_px(10.0)
                .shrink(0.0),
        )
        .unwrap();
    let near_color = Color::rgb(200, 40, 40);
    let far_color = Color::rgb(40, 200, 40);
    let far_next = Color::rgb(40, 40, 200);
    ui.set_fill(near, near_color).unwrap();
    ui.set_fill(far, far_color).unwrap();

    let mut target = FrameBuffer::new(120, 80, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();

    let parent_rect = physical(&ui, parent);
    let near_rect = physical(&ui, near);
    let far_rect = physical(&ui, far);
    assert_eq!(parent_rect, PhysicalRect::new(10, 10, 20, 10));
    assert_eq!(near_rect, PhysicalRect::new(10, 10, 30, 10));
    assert_eq!(far_rect, PhysicalRect::new(40, 10, 30, 10));
    assert!(
        !parent_rect.intersects(far_rect),
        "the far child must lie wholly outside its parent: parent={parent_rect:?}, far={far_rect:?}"
    );

    let rgb = |color: Color| Some((color.r, color.g, color.b));
    // Both overflowing children are painted, including pixels past the
    // parent's right edge and pixels outside the parent entirely.
    assert_eq!(target.rgb_at(35, 15), rgb(near_color));
    assert_eq!(target.rgb_at(45, 15), rgb(far_color));

    let before = target.to_rgb888();
    surface.flushes.clear();
    ui.set_fill(far, far_next).unwrap();
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(!stats.layout_ran);
    assert_eq!(stats.damage, vec![far_rect]);
    assert!(
        !parent_rect.intersects(stats.damage[0]),
        "this damage region does not touch the parent, so it exercises the traversal rule"
    );
    let after = target.to_rgb888();
    let changed = assert_changed_only_inside(&before, &after, 120, &stats.damage);
    assert!(changed > 0);
    assert_eq!(target.rgb_at(45, 15), rgb(far_next));
}

#[test]
fn dirty_regions_overflow_through_render_loses_no_changed_area() {
    let mut ui = Ui::new(LogicalSize::new(320.0, 80.0));
    let root = ui
        .root(
            LayoutStyle::row()
                .width_percent(100.0)
                .height_percent(100.0)
                .padding(Edges::all(10.0))
                .gap(4.0),
        )
        .unwrap();
    let mut nodes = Vec::new();
    for _ in 0..12 {
        let node = ui
            .container(root, LayoutStyle::default().width_px(20.0).height_px(10.0))
            .unwrap();
        ui.set_fill(node, Color::rgb(30, 30, 30)).unwrap();
        nodes.push(node);
    }
    let mut target = FrameBuffer::new(320, 80, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();
    assert!(ui.damage().is_empty());
    let before = target.to_rgb888();
    let layout_runs = ui.layout_runs();
    surface.flushes.clear();

    let mut expected = Vec::new();
    for (index, node) in nodes.iter().copied().enumerate() {
        let color = Color::rgb(60 + index as u8 * 10, 120, 180);
        ui.set_fill(node, color).unwrap();
        expected.push((physical(&ui, node), color));
    }
    // 12 disjoint changed rectangles go through the real sync/render path,
    // overflowing DirtyRegions<8>; the merge policy must cover all of them.
    ui.sync().unwrap();
    assert_eq!(
        ui.damage().len(),
        8,
        "12 disjoint fills overflow into 8 regions"
    );

    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(!stats.layout_ran);
    assert_eq!(ui.layout_runs(), layout_runs);
    assert_eq!(stats.damage.len(), 8);
    assert_eq!(stats.flushed_regions, 8);
    assert_eq!(surface.flushes.len(), 8);
    for (rect, _) in &expected {
        assert!(
            stats
                .damage
                .iter()
                .any(|region| region.intersect(*rect) == *rect),
            "damage {:?} lost changed area {rect:?}",
            stats.damage
        );
    }
    let after = target.to_rgb888();
    let changed = assert_changed_only_inside(&before, &after, 320, &stats.damage);
    assert!(changed > 0);
    for (rect, color) in &expected {
        let x = (rect.x + i32::from(rect.width) / 2) as u16;
        let y = (rect.y + i32::from(rect.height) / 2) as u16;
        assert_eq!(
            target.rgb_at(x, y),
            Some((color.r, color.g, color.b)),
            "overlapped/merged region at {rect:?} was not repainted"
        );
    }
    assert!(ui.damage().is_empty());
}

#[test]
fn adding_a_node_over_existing_pixels_damages_and_paints_it() {
    let mut ui = Ui::new(LogicalSize::new(120.0, 80.0));
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0)
                .padding(Edges::all(8.0)),
        )
        .unwrap();
    let panel = ui
        .panel(root, LayoutStyle::row().width_px(60.0).height_px(30.0))
        .unwrap();
    let mut target = FrameBuffer::new(120, 80, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();
    let panel_rect = physical(&ui, panel);
    let surface_color = ui.theme().surface;
    let overlay_color = Color::rgb(180, 60, 20);
    let cx = (panel_rect.x + i32::from(panel_rect.width) / 2) as u16;
    let cy = (panel_rect.y + i32::from(panel_rect.height) / 2) as u16;
    assert_eq!(
        target.rgb_at(cx, cy),
        Some((surface_color.r, surface_color.g, surface_color.b))
    );

    let before = target.to_rgb888();
    surface.flushes.clear();
    // A new opaque child covers the panel's previous pixels.
    let overlay = ui
        .container(panel, LayoutStyle::default().width_px(60.0).height_px(30.0))
        .unwrap();
    ui.set_fill(overlay, overlay_color).unwrap();
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(stats.layout_ran, "adding a node must run layout");
    let overlay_rect = physical(&ui, overlay);
    assert_eq!(overlay_rect, panel_rect);
    assert_eq!(stats.damage, vec![panel_rect]);
    let after = target.to_rgb888();
    let changed = assert_changed_only_inside(&before, &after, 120, &stats.damage);
    assert!(changed > 0);
    assert_eq!(
        target.rgb_at(cx, cy),
        Some((overlay_color.r, overlay_color.g, overlay_color.b))
    );
    assert!(ui.damage().is_empty());

    // Removing the leaf again must cover the stale overlay pixels by
    // repainting the full viewport.
    let before = target.to_rgb888();
    surface.flushes.clear();
    ui.remove_subtree(overlay).unwrap();
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(stats.layout_ran);
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 120, 80)]);
    assert_eq!(stats.flushed_regions, 1);
    assert_eq!(surface.flushes.len(), 1);
    assert_eq!(surface.flushes[0].region, PhysicalRect::new(0, 0, 120, 80));
    let after = target.to_rgb888();
    let changed = assert_changed_only_inside(&before, &after, 120, &stats.damage);
    assert!(changed > 0);
    assert_eq!(
        target.rgb_at(cx, cy),
        Some((surface_color.r, surface_color.g, surface_color.b))
    );
    assert!(ui.bounds(overlay).is_none());
    assert!(ui.widget(overlay).is_err());
    assert!(matches!(
        ui.remove_subtree(overlay),
        Err(UiError::Tree(TreeError::UnknownNode(id))) if id == overlay
    ));
    assert!(ui.damage().is_empty());
}

#[test]
fn remove_subtree_clears_descendant_pixels_and_old_ids() {
    let mut ui = Ui::new(LogicalSize::new(160.0, 80.0));
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0)
                .padding(Edges::all(8.0)),
        )
        .unwrap();
    let panel = ui
        .panel(
            root,
            LayoutStyle::column()
                .width_px(120.0)
                .height_px(30.0)
                .padding(Edges::all(4.0)),
        )
        .unwrap();
    let label = ui.text(panel, "ALERT").unwrap();
    let mut target = FrameBuffer::new(160, 80, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();
    let panel_rect = physical(&ui, panel);
    let label_rect = physical(&ui, label);
    let surface_color = ui.theme().surface;
    let background = ui.theme().background;

    let mut ink = 0;
    for y in label_rect.y..label_rect.bottom() {
        for x in label_rect.x..label_rect.right() {
            if target.rgb_at(x as u16, y as u16)
                != Some((surface_color.r, surface_color.g, surface_color.b))
            {
                ink += 1;
            }
        }
    }
    assert!(
        ink > 0,
        "the text must be painted before the subtree is removed"
    );

    let before = target.to_rgb888();
    surface.flushes.clear();
    ui.remove_subtree(panel).unwrap();
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(stats.layout_ran);
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 160, 80)]);
    let after = target.to_rgb888();
    let changed = assert_changed_only_inside(&before, &after, 160, &stats.damage);
    assert!(changed > 0);
    for y in panel_rect.y..panel_rect.bottom() {
        for x in panel_rect.x..panel_rect.right() {
            assert_eq!(
                target.rgb_at(x as u16, y as u16),
                Some((background.r, background.g, background.b)),
                "stale pixel at ({x}, {y}) after subtree removal"
            );
        }
    }
    assert!(ui.bounds(panel).is_none());
    assert!(ui.bounds(label).is_none());
    assert!(matches!(
        ui.widget(label),
        Err(UiError::Tree(TreeError::UnknownNode(id))) if id == label
    ));
    assert_eq!(ui.node_count(), 1, "only the root remains");
}

#[test]
fn reparent_moves_damage_and_repaints_old_and_new_locations() {
    let mut ui = Ui::new(LogicalSize::new(120.0, 100.0));
    let root = ui
        .root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0)
                .padding(Edges::all(8.0))
                .gap(6.0),
        )
        .unwrap();
    let first = ui
        .panel(root, LayoutStyle::row().width_px(100.0).height_px(30.0))
        .unwrap();
    let second = ui
        .panel(root, LayoutStyle::row().width_px(100.0).height_px(30.0))
        .unwrap();
    let moved = ui
        .container(
            first,
            LayoutStyle::default()
                .width_px(20.0)
                .height_px(10.0)
                .shrink(0.0),
        )
        .unwrap();
    let nested = ui
        .container(
            moved,
            LayoutStyle::default()
                .width_px(10.0)
                .height_px(10.0)
                .shrink(0.0),
        )
        .unwrap();
    let first_color = Color::rgb(40, 50, 60);
    let second_color = Color::rgb(70, 80, 90);
    let moved_color = Color::rgb(200, 30, 30);
    let nested_color = Color::rgb(20, 180, 180);
    ui.set_fill(first, first_color).unwrap();
    ui.set_fill(second, second_color).unwrap();
    ui.set_fill(moved, moved_color).unwrap();
    ui.set_fill(nested, nested_color).unwrap();

    let mut target = FrameBuffer::new(120, 100, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    ui.render(&mut target, &mut surface).unwrap();
    let old_rect = physical(&ui, moved);
    let old_nested = physical(&ui, nested);
    let first_rect = physical(&ui, first);
    let second_rect = physical(&ui, second);
    assert_eq!(first_rect, PhysicalRect::new(8, 8, 100, 30));
    assert_eq!(second_rect, PhysicalRect::new(8, 44, 100, 30));
    assert_eq!(old_rect, PhysicalRect::new(8, 8, 20, 10));
    assert_eq!(old_nested, PhysicalRect::new(8, 8, 10, 10));
    let rgb = |color: Color| Some((color.r, color.g, color.b));
    assert_eq!(target.rgb_at(12, 12), rgb(nested_color));
    assert_eq!(target.rgb_at(22, 12), rgb(moved_color));
    assert_eq!(target.rgb_at(58, 59), rgb(second_color));

    let before = target.to_rgb888();
    surface.flushes.clear();
    let layout_runs = ui.layout_runs();
    ui.reparent(moved, second).unwrap();
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(stats.layout_ran);
    assert_eq!(ui.layout_runs(), layout_runs + 1);
    let new_rect = physical(&ui, moved);
    let new_nested = physical(&ui, nested);
    assert_eq!(new_rect, PhysicalRect::new(8, 44, 20, 10));
    assert_eq!(new_nested, PhysicalRect::new(8, 44, 10, 10));
    assert!(!stats.damage.is_empty());
    assert!(
        stats
            .damage
            .iter()
            .any(|region| region.intersect(old_rect) == old_rect)
    );
    assert!(
        stats
            .damage
            .iter()
            .any(|region| region.intersect(new_rect) == new_rect)
    );
    assert!(
        stats
            .damage
            .iter()
            .any(|region| region.intersect(old_nested) == old_nested)
    );
    assert!(
        stats
            .damage
            .iter()
            .any(|region| region.intersect(new_nested) == new_nested)
    );
    assert!(
        stats
            .damage
            .iter()
            .all(|region| *region != PhysicalRect::new(0, 0, 120, 100)),
        "reparenting must stay local rather than falling back to a full repaint"
    );
    let after = target.to_rgb888();
    let changed = assert_changed_only_inside(&before, &after, 120, &stats.damage);
    assert!(changed > 0);
    assert_eq!(
        target.rgb_at(12, 12),
        rgb(first_color),
        "the old location must be refilled with the old parent's fill"
    );
    assert_eq!(
        target.rgb_at(22, 12),
        rgb(first_color),
        "the whole moved subtree must leave its old location"
    );
    assert_eq!(
        target.rgb_at(12, 48),
        rgb(nested_color),
        "the moved node's child must be painted at its new location"
    );
    assert_eq!(
        target.rgb_at(22, 48),
        rgb(moved_color),
        "the moved node must be painted at its new location"
    );
    assert_eq!(
        target.rgb_at(58, 59),
        rgb(second_color),
        "unaffected pixels must stay intact"
    );
    assert!(ui.damage().is_empty());

    // Rejected moves must not invalidate anything or mutate the tree.
    assert!(matches!(
        ui.reparent(second, moved),
        Err(UiError::Tree(TreeError::Cycle))
    ));
    assert!(matches!(
        ui.reparent(root, first),
        Err(UiError::Tree(TreeError::RootCannotBeChild))
    ));
    assert!(
        ui.reparent(moved, second).is_ok(),
        "same-parent move is a no-op"
    );
    ui.sync().unwrap();
    assert!(
        ui.damage().is_empty(),
        "a rejected reparent must not produce damage"
    );
}

#[test]
fn layout_failure_is_typed_and_leaves_damage_and_surface_untouched() {
    let mut ui = Ui::new(LogicalSize::new(100.0, 60.0));
    // Nothing to lay out yet: sync is a no-op, not an error.
    ui.sync().unwrap();
    assert_eq!(ui.layout_runs(), 0);
    assert!(ui.damage().is_empty());

    let root = ui
        .root(
            LayoutStyle::row()
                .width_percent(100.0)
                .height_percent(100.0),
        )
        .unwrap();
    let _text = ui.text(root, "ok").unwrap();
    let mut target = FrameBuffer::new(100, 60, PixelFormat::Rgb888);
    let mut surface = RecordingSurface::new(&ui);
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(stats.layout_ran);
    assert_eq!(ui.layout_runs(), 1);
    assert!(ui.damage().is_empty());

    // Removing the root leaves the tree without a root. Layout must fail with
    // a typed error before touching damage or beginning a frame.
    ui.remove_subtree(root).unwrap();
    let layout_runs = ui.layout_runs();
    let begins = surface.begins;
    let ends = surface.ends;
    surface.flushes.clear();
    let error = ui.render(&mut target, &mut surface).unwrap_err();
    assert!(matches!(error, UiError::Layout(LayoutError::NoRoot)));
    assert_eq!(
        ui.layout_runs(),
        layout_runs,
        "a failed layout is not counted"
    );
    assert!(ui.damage().is_empty());
    assert_eq!(surface.begins, begins);
    assert_eq!(surface.ends, ends);
    assert!(surface.flushes.is_empty());
    assert!(
        ui.tree().layout_dirty(),
        "the failed layout must stay pending for a later retry"
    );
    assert!(
        matches!(
            ui.render(&mut target, &mut surface),
            Err(UiError::Layout(LayoutError::NoRoot))
        ),
        "retry sees the same error; state is not silently dropped"
    );

    // The runtime is not poisoned: a new root lays out and the pending full
    // repaint request still produces a complete frame.
    let new_root = ui
        .root(
            LayoutStyle::row()
                .width_percent(100.0)
                .height_percent(100.0),
        )
        .unwrap();
    let _text = ui.text(new_root, "again").unwrap();
    let stats = ui.render(&mut target, &mut surface).unwrap();
    assert!(stats.layout_ran);
    assert_eq!(stats.damage, vec![PhysicalRect::new(0, 0, 100, 60)]);
    assert_eq!(stats.flushed_regions, 1);
    assert!(ui.damage().is_empty());
}
