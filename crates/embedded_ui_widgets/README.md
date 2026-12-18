# embedded_ui_widgets

The small retained widget runtime for ebevy v0. `#![no_std] + alloc`; it
depends on `embedded_ui_core` and `embedded_ui_render`, not on Bevy.

## What it provides

- `Ui` — a runtime owning a retained `UiTree<Widget>`, viewport/scale, the
  damage set and the software-paint step.
- `Widget` — v0 payloads: `Container`, `Text`, `Button`. Containers can be
  transparent, a themed panel or a root with the background fill. Text and
  buttons use single-line 8x8 bitmap glyphs.
- Builders: `root`, `container`, `panel`, `text`, `heading`, `muted`,
  `text_styled`, `button`. Setters: `set_text` and `set_fill`. Structural
  mutation: `remove_subtree` and `reparent`.
- `UiBuilder` — a plain-Rust parent-stack builder (`root`, `column`, `row`,
  `container`, `panel`, `text`, `heading`, `muted`, `button`,
  `button_with_action`, `set_action`, `bind_text`, `bind_fill`). It owns no
  state of its own; it is a cursor over `Ui`.
- Incremental path: `sync` turns layout changes (old ∪ new bounds), paint-only
  invalidations and structural full-repaint requests into physical damage;
  `paint_damage` paints only those regions; `render` performs the Surface
  transaction and acknowledges damage only after `end` succeeds.
- Two-phase present: `begin_paint` handles content loss/transient/sync,
  begins the Surface transaction and paints damage, returning a `PaintedFrame`
  that `present_painted` flushes, ends and acknowledges. `render` is exactly
  those two calls in sequence. The Bevy adapter maps them to its Paint and
  Present system sets; failure semantics are identical.
- Revision bindings: `bind_text` / `bind_fill` return a `BindingId`;
  `update_text(binding, revision, &str)` / `update_fill(binding, revision, Color)`
  skip an unchanged source revision, skip an equal value under a new revision,
  and otherwise use the normal setter paths. `remove_binding` releases a slot.
- Semantic actions: `UiAction::Click(NodeId)` goes into a bounded FIFO queue
  (`enqueue_action`, `take_actions`, `pending_action_count`), and a node may
  carry an opaque `ActionId` (`set_action`, `action_for`, `clear_action`).
  Widgets store no closures; 0004 provides the queue/registration path, 0005
  produces `Click` from real input and focus.

## Basic use

```rust
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use embedded_ui_core::{LayoutStyle, LogicalSize};
use embedded_ui_widgets::Ui;

let mut ui = Ui::new(LogicalSize::new(200.0, 120.0));
let root = ui.root(
    LayoutStyle::column()
        .width_percent(100.0)
        .height_percent(100.0),
)?;
let temperature = ui.text(root, "25.3 C")?;
ui.sync()?;
assert!(ui.bounds(temperature).is_some());

ui.set_text(temperature, "26.8 C")?;
ui.sync()?;
assert!(!ui.damage().is_empty());
# Ok(())
# }
```

For a complete present cycle use `Ui::render(&mut FrameBuffer, &mut Surface)`;
the Surface can be a display sink or a test recorder.

## Declarative builder

```rust
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use embedded_ui_core::{Edges, LayoutStyle, LogicalSize};
use embedded_ui_widgets::{ActionId, Ui, UiBuilder};

let mut ui = Ui::new(LogicalSize::new(200.0, 120.0));
let mut button = None;
{
    let mut builder = UiBuilder::new(&mut ui);
    builder.root(
        LayoutStyle::column()
            .width_percent(100.0)
            .height_percent(100.0)
            .padding(Edges::all(8.0))
            .gap(6.0),
        |ui| {
            ui.heading("Status")?;
            ui.panel(LayoutStyle::column().padding(Edges::all(6.0)), |ui| {
                ui.muted("TEMPERATURE")?;
                ui.text("25.3 C")?;
                Ok(())
            })?;
            button = Some(ui.button_with_action("Refresh", ActionId(1))?);
            Ok(())
        },
    )?;
}
assert_eq!(ui.action_for(button.unwrap()), Some(ActionId(1)));
ui.sync()?;
# Ok(())
# }
```

`column`/`row` take a `LayoutStyle` and replace its `direction`; every
container method takes a children closure that runs with the new node as the
current parent. If the closure returns `Err`, the node it created is removed
again (`remove_subtree`), so a failed build does not leave a half-built
subtree. Calling a non-root method before `root` returns `UiError::RootNotSet`.
The builder is plain Rust — there is no proc macro.

## Semantic actions

```rust
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use embedded_ui_core::{LayoutStyle, LogicalSize};
use embedded_ui_widgets::{Ui, UiAction};

let mut ui = Ui::new(LogicalSize::new(120.0, 80.0));
let root = ui
    .root(LayoutStyle::column().width_percent(100.0).height_percent(100.0))?;
let button = ui.button(root, "Refresh")?;
ui.enqueue_action(UiAction::Click(button))?;
assert_eq!(ui.take_actions(), vec![UiAction::Click(button)]);
# Ok(())
# }
```

The queue has a fixed capacity (`ACTION_QUEUE_CAPACITY`, 16) and returns
`UiError::Action(ActionError::QueueFull { .. })` instead of growing or dropping
silently. Enqueueing for a removed node returns `TreeError::UnknownNode`.
`remove_subtree` purges action tags and queued actions that target the removed
subtree. The capacity is interim: 0005 adds input/focus and moves it into
`UiLimits::max_events` together with the input event queue.

## Two-phase present

`Ui::begin_paint(&mut target, &mut surface) -> Result<PaintedFrame, UiError>`
performs the same content-loss/transient/sync handling as `render`, takes the
damage snapshot, calls `Surface::begin` and paints every region. It does not
flush or acknowledge. `Ui::present_painted(&target, &mut surface, painted)`
flushes each region, calls `Surface::end`, and clears damage only on success.
`render` is these two calls in sequence.

`PaintedFrame` is `#[must_use]`: dropping a non-empty one abandons an open
Surface transaction because the runtime has no surface to abort. A caller that
splits the calls must present the frame. `PaintedFrame::layout_ran()` reports
whether `begin_paint` itself ran layout; if the caller already called `sync()`
(as the Bevy Layout stage does), that flag is false and the caller combines it
with its own layout result (`RenderStats::layout_ran` in the Bevy adapter does
this).

## Structural changes

```rust
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use embedded_ui_core::{LayoutStyle, LogicalSize};
use embedded_ui_widgets::Ui;

let mut ui = Ui::new(LogicalSize::new(120.0, 80.0));
let root = ui.root(
    LayoutStyle::column()
        .width_percent(100.0)
        .height_percent(100.0),
)?;
let first = ui.container(root, LayoutStyle::default().width_px(40.0).height_px(10.0))?;
let second = ui.container(root, LayoutStyle::default().width_px(40.0).height_px(10.0))?;
ui.reparent(first, second)?; // move `first` (and its subtree) under `second`
ui.sync()?;
assert!(ui.bounds(first).is_some());
ui.remove_subtree(second)?; // removes `second` and `first`
assert!(ui.bounds(first).is_none());
# Ok(())
# }
```

- **Add** (`container`, `text`, ...): layout runs; the new node's bounds enter
  damage; an opaque new node over an existing area covers the old pixels.
- **Remove** (`remove_subtree`, leaf or subtree): the next `sync` requests a
  full-viewport repaint because the removed geometry is no longer comparable;
  old `NodeId`s are rejected (`TreeError::UnknownNode`) and bindings that target
  any removed node are released. Removing an unknown id returns an error.
- **Reparent** (`reparent(node, new_parent)`): keeps data and bindings. Layout
  changes damage old ∪ new bounds of every moved node, and the moved subtree is
  marked paint-dirty; a real move stays local instead of forcing a full repaint.
  A cycle returns `TreeError::Cycle`; moving the root returns
  `TreeError::RootCannotBeChild`; moving under the current parent is a no-op.
  `UiTree::append_child` enforces the same root guard for core users.

## Clip rule in v0

**v0 clips damage and paint only to the viewport; there is no ancestor clipping.**
This is a contract, not a silent limitation:

- a child that overflows its parent is still painted and damaged at its own
  viewport-clipped bounds;
- the paint traversal keeps visiting children even when the node or an ancestor
  does not intersect the current damage region — an overflowing descendant can
  be the only thing inside that region;
- a paint change damages the node's own bounds, not its parent's; a parent fill
  change does not repaint overflowing children.

`v0_clip_rule_paints_and_damages_overflowing_children` fixes the behaviour in
tests. Because there is no ancestor clip, the root must cover the viewport with
a background so each damage region can be repainted without reading old pixels.
Ancestor clip, rounded clip and scroll clip belong to later plans (0009/0011).

## Design and limits

- **Invalidation is layered.** A style/measure change runs Taffy layout and
  contributes old ∪ new bounds to damage. `set_fill` only marks paint and never
  re-runs layout. `set_text` always marks paint and updates the measured size,
  which runs layout only when the measurement actually changes. Same-value
  `set_text`/`set_fill` mark nothing.
- **Damage is not consumed by `sync` or painting.** Only a successful
  `Surface::end` clears it. A failed transfer leaves the same regions for the
  next attempt; `Ui::acknowledge_damage` is available for manual flows.
- **Surface failure semantics.** A failed `begin` returns `UiError::Surface`
  before any paint/`flush`/`end` and does **not** call `abort` (no transaction
  was started). A failed `flush` or `end` after a successful `begin` calls
  `abort`. In every case damage stays pending for retry. `PixelWindow` exposes
  origin/stride/format; a partial flush receives the region's rows with the
  full-frame stride, and `RenderStats::flushed_bytes` counts the flushed bytes.
- `Persistence::Transient` promotes any damage to the full viewport;
  `Surface::needs_redraw` is treated as content loss and also promotes to full.
- **Layout failure** (`UiError::Layout`): `sync` returns before adding damage and
  keeps the previous bounds and `layout_dirty` for retry; `render` does not call
  `begin`/`flush`/`end`. The core layout pass computes all new rectangles before
  writing any back. Today the only reachable failure is `LayoutError::NoRoot`;
  spatial-input suppression is tested in 0005 when that entry point exists.
- **Limits are explicit.** `UiLimits { max_nodes, max_bindings }` defaults to
  256 nodes and 64 bindings; exceeding them returns `UiError::Tree(..)` /
  `UiError::Binding(..)` capacity errors without mutating existing state.
  A failed add under an unknown/stale parent is rejected before a slot is
  allocated, so it does not leak an orphan node or consume capacity.
  Damage capacity is the compile-time `DirtyRegions<8>`; when full, regions merge
  (overlap/adjacency, then least-area union) rather than disappear — this is
  tested through the real `Ui::render` path with 12 disjoint changes.
  Limits not yet implemented are assigned, not silently unbounded: the input
  event queue and `UiLimits::max_events` in 0005; tree depth (`max_depth`) and
  draw commands (`max_draw_commands`) in 0006; text/glyph cache budgets in
  0008. 0004 consumes `UiLimits` as-is and adds only the fixed
  `ACTION_QUEUE_CAPACITY` bound for the semantic action queue. Future budget
  fields break exhaustive struct literals, so derive a value from
  `UiLimits::default()` and override fields with `..UiLimits::default()`.
- This is a v0 widget set. There is no input or focus yet (0005), no scrolling,
  no images, no rounded corners, no theming API (the fixed dark `Theme` is a
  placeholder) and no accessibility. Those are deliberately later milestones.
- Minimal revisioned bindings compare an opaque source revision and the visible
  value. This is a bounded table, not a general reactive graph; the binding does
  not duplicate the widget's property storage.
