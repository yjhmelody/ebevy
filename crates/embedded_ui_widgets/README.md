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
  `text_styled`, `button`. Setters: `set_text` and `set_fill`.
- Incremental path: `sync` turns layout changes (old ∪ new bounds), paint-only
  invalidations and structural full-repaint requests into physical damage;
  `paint_damage` paints only those regions; `render` performs the Surface
  transaction and acknowledges damage only after `end` succeeds.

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

## Design and limits

- **Invalidation is layered.** A style/measure change runs Taffy layout and
  contributes old ∪ new bounds to damage. `set_fill` only marks paint and never
  re-runs layout. `set_text` always marks paint and updates the measured size,
  which runs layout only when the measurement actually changes.
- **Damage is not consumed by `sync` or painting.** Only a successful
  `Surface::end` clears it. A failed transfer leaves the same regions for the
  next attempt; `Ui::acknowledge_damage` is available for manual flows.
- `Persistence::Transient` promotes any damage to the full viewport;
  `Surface::needs_redraw` is treated as content loss and also promotes to full.
- This is a v0 widget set. There is no input or focus yet (0005), no scrolling,
  no images, no layout clipping by parent bounds beyond the damage-region clip,
  no rounded corners, no theming API (the fixed dark `Theme` is a placeholder)
  and no accessibility. Those are deliberately later milestones.
- Node capacity is explicit (`UiLimits { max_nodes, max_bindings }`, defaults 256
  and 64); exceeding it returns a typed capacity error (`UiError::Tree(..)` or
  `UiError::Binding(..)`). Dirty regions are fixed at 8 (`DirtyRegions<8>`); when
  full, regions merge rather than disappear.
- Minimal revisioned bindings: `bind_text(node)` / `bind_fill(node)` return a
  `BindingId`; `update_text(binding, revision, &str)` /
  `update_fill(binding, revision, Color)` compare an opaque source revision and
  the visual value. The same revision is skipped without reading the value; a
  new revision with an equal value produces no invalidation; a changed value
  uses the normal `set_text`/`set_fill` paths (paint-only for fill, paint plus
  layout only when text measurement changes). This is a bounded table, not a
  general reactive graph; `remove_binding` bumps the slot generation.
