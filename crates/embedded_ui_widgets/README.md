# embedded_ui_widgets

The small retained widget runtime for ebevy v0. `#![no_std] + alloc`; it
depends on `embedded_ui_core` and `embedded_ui_render`, not on Bevy.

## What it provides

- `Ui` — a runtime owning a retained `UiTree<Widget>`, viewport/scale, the
  damage set and the software-paint step.
- `Widget` — v0 payloads: `Container`, `Text`, `Button`, `Slider`. Containers can
  be transparent, a themed panel or a root with the background fill. Text and
  buttons use single-line 8x8 bitmap glyphs. Buttons and sliders carry a
  `disabled` flag; the slider payload holds `{ value, min, max, step }`.
- Builders: `root`, `container`, `panel`, `text`, `heading`, `muted`,
  `text_styled`, `button`, `slider`, `slider_styled`. Setters: `set_text`,
  `set_fill`, `set_disabled`, `set_visible`, `set_slider_value`,
  `focus_node`, `clear_focus`. Query: `slider_value`, `is_disabled`,
  `focused`, `hovered`, `captured`, `hit_test`. Structural mutation:
  `remove_subtree` and `reparent`.
- `UiBuilder` — a plain-Rust parent-stack builder (`root`, `column`, `row`,
  `container`, `panel`, `text`, `heading`, `muted`, `button`,
  `button_with_action`, `slider`, `slider_with_action`, `set_disabled`,
  `set_action`, `bind_text`, `bind_fill`). It owns no state of its own; it is a
  cursor over `Ui`.
- **Input/focus (0005)**: `UiEvent` (pointer move/down/up/cancel/leave, touch
  aliases, key down/up in logical pixels), the bounded event queue
  (`UiLimits::max_events`, shared with the action queue),
  `enqueue_event`/`process_events`/`dispatch_event`, `ensure_layout` before
  hit testing, `hit_test`, single-pointer capture, hover/pressed state,
  tree-order Tab/Shift+Tab, directional focus navigation, Enter/Space
  activation, and focus fallback (`None` when a focused node is removed, hidden
  or disabled). `input` and `focus` are separate modules; all state lives in
  `Ui`.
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
- Semantic actions: `UiAction::Click(NodeId)` and
  `UiAction::ValueChanged(NodeId, f32)` go into a FIFO queue bounded by
  `UiLimits::max_events` (`enqueue_action`, `take_actions`,
  `pending_action_count`), and a node may carry an opaque `ActionId`
  (`set_action`, `action_for`, `clear_action`). Widgets store no closures.
  `Click` comes from a button release/Enter/Space; `ValueChanged` from slider
  pointer dragging or keyboard steps (only when the snapped value changed).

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

The queue is bounded by `UiLimits::max_events` (default 32, the same configured
limit as the input event queue) and returns
`UiError::Action(ActionError::QueueFull { capacity })` instead of growing or
dropping silently. Enqueueing for a removed node returns
`TreeError::UnknownNode`. `remove_subtree` purges action tags and queued actions
that target the removed subtree.

## Input, focus and interaction (0005)

```rust
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use embedded_ui_core::{LayoutStyle, LogicalPoint, LogicalSize};
use embedded_ui_widgets::{Key, Ui, UiAction, UiEvent, UiLimits};

let mut ui = Ui::with_limits(
    LogicalSize::new(200.0, 120.0),
    UiLimits { max_events: 16, ..UiLimits::default() },
);
let root = ui.root(
    LayoutStyle::column().width_percent(100.0).height_percent(100.0),
)?;
let slider = ui.slider(
    root,
    embedded_ui_widgets::SliderSpec::new(0.0, 100.0, 50.0, 5.0),
)?;
ui.ensure_layout()?; // hit testing always ensures fresh layout itself
let bounds = ui.bounds(slider).unwrap();

// Focus the slider with Tab, step it with the keyboard, then click Apply.
ui.enqueue_event(UiEvent::key_down(Key::Tab))?;
ui.process_events()?;
assert_eq!(ui.focused(), Some(slider));
ui.dispatch_event(UiEvent::key_down(Key::ArrowRight))?;
assert_eq!(ui.take_actions(), vec![UiAction::ValueChanged(slider, 55.0)]);
assert_eq!(ui.slider_value(slider)?, 55.0);

// Mouse-style pointer events carry logical coordinates; a press on the
// slider captures the pointer until the matching release.
let x = bounds.x + 5.0 + 0.75 * (bounds.width - 10.0); // 75% on the track
let y = bounds.y + bounds.height * 0.5;
ui.enqueue_event(UiEvent::pointer_down(x, y))?;
ui.enqueue_event(UiEvent::pointer_up(x, y))?;
ui.process_events()?;
assert_eq!(ui.slider_value(slider)?, 75.0);
assert_eq!(ui.captured(), None);
assert_eq!(ui.hit_test(LogicalPoint::new(x, y))?, Some(slider));
# let _ = ui.take_actions();
# Ok(())
# }
```

- **Queue.** `UiLimits::max_events` bounds the input event queue and the action
  queue. Consecutive `PointerMove`s for the same pointer are coalesced into the
  newest sample; down/up/cancel/leave/key events are never merged or reordered.
  `InputError::QueueFull { capacity }` / `ActionError::QueueFull { capacity }`
  are typed. `enqueue_event` / `process_events` / `dispatch_event` are the
  external-drive API; core never polls a window, reads a clock or blocks.
- **Ordering/failure.** `process_events` calls `ensure_layout` (= `sync`) before
  dispatching anything. If layout fails, it returns `UiError::Layout`, consumes
  no event, dispatches no input and leaves the queue for retry. If an action
  would overflow the action queue, the triggering event is consumed with
  consistent input state, the error is returned and remaining events stay
  queued. Input-induced invalidation is paint-only and settles in the same
  frame's `sync`; an idle next frame does nothing.
- **Hit testing.** Only points inside the logical viewport hit. Hidden nodes
  hide their subtree. Only Button/Slider are candidates, including disabled
  ones (a disabled control absorbs the press and changes no state). Topmost is
  reverse paint order; a non-interactive descendant routes to the nearest
  interactive ancestor. v0 has no ancestor clip: an overflowing control is
  painted and hit at its own viewport-clipped bounds. `hit_test` returns the
  topmost candidate (check `is_disabled`), and `ensure_layout` before it.
- **Capture.** One primary-button capture at a time, keyed by `PointerId`.
  A Button emits `Click` only on release inside itself; release outside,
  `PointerLeave`, `PointerCancel`, hiding, disabling or removing the node end
  the capture without a click. A Slider drag keeps steering outside and clamps
  to range. Hover is the topmost enabled interactive node under the last
  un-captured move. Removing/hiding/disabling clears any focus/hover/capture/
  pressed state that pointed into it.
- **Focus.** Focusable = effectively visible, enabled Button/Slider; tab order =
  tree pre-order (= paint order; no explicit tab index in v0). Tab/Shift+Tab
  wrap and skip disabled/hidden nodes; arrows use a gap heuristic over cached
  bounds (no wrap; touching edges count as in front); a focused Slider consumes
  Left/Right to step and Up/Down still navigates; Enter/Space activate a
  focused Button; Escape clears focus. Deleting/hiding/disabling a focused node
  clears focus to `None`; the next Tab starts at the first focusable, Shift+Tab
  at the last. Focus and hit testing share cached geometry; the focus ring is
  drawn inside the node's own bounds and is a paint-only change.
- **Controls.** Button hover/pressed/disabled/focus visuals are derived from
  runtime state at paint time. Slider: `SliderSpec { min, max, value, step }`,
  validated range/step (`UiError::Slider`), clamped and snapped values,
  click-to-seek + drag, keyboard step, disabled, and `ValueChanged` only when
  the snapped value changed. `set_slider_value` performs the same clamp/snap
  without emitting an action. Slider value/visual changes damage only the
  slider (plus any bound label the host updates).
- **Limits/state.** Input queue, action queue and bindings are bounded by
  `UiLimits`; focus/hover/capture/pressed are fixed `Option` fields in `Ui`.
  There is no second ECS and no per-node interaction state map.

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
  change does not repaint overflowing children;
- **hit testing follows the same rule (0005)**: an overflowing interactive child
  is hit at its own viewport-clipped bounds (outside its parent), while a point
  outside the logical viewport never hits. Adding ancestor/scroll clip later
  must change paint, damage and hit testing together.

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
  `process_events`/`hit_test`/`focus_direction` call `ensure_layout` first, so a
  failed layout suppresses spatial input and keeps queued events for retry.
- **Limits are explicit.** `UiLimits { max_nodes, max_bindings, max_events }`
  defaults to 256 nodes, 64 bindings and 32 events/actions; exceeding them
  returns `UiError::Tree(..)` / `UiError::Binding(..)` / `UiError::Input(..)` /
  `UiError::Action(..)` capacity errors without mutating existing state (a
  rejected event/action is not enqueued). A failed add under an unknown/stale
  parent is rejected before a slot is allocated, so it does not leak an orphan
  node or consume capacity. Damage capacity is the compile-time
  `DirtyRegions<8>`; when full, regions merge (overlap/adjacency, then
  least-area union) rather than disappear — this is tested through the real
  `Ui::render` path with 12 disjoint changes. `max_events` bounds both the input
  event queue and the action queue (`ACTION_QUEUE_CAPACITY` was removed in
  0005). Limits not yet implemented are assigned, not silently unbounded: tree
  depth (`max_depth`) and draw commands (`max_draw_commands`) in 0006;
  text/glyph cache budgets in 0008. Future budget fields break exhaustive
  struct literals, so derive a value from `UiLimits::default()` and override
  fields with `..UiLimits::default()`.
- This is a v0 widget set. There is no scrolling, no images, no rounded corners,
  no theming API beyond the fixed dark `Theme`, and no accessibility. Input is
  limited to the primary pointer + keyboard keys listed in the `input` module
  (no CJK/IME, gestures, multi-touch, wheel or explicit tab index). Those are
  deliberately later milestones.
- Minimal revisioned bindings compare an opaque source revision and the visible
  value. This is a bounded table, not a general reactive graph; the binding does
  not duplicate the widget's property storage.
