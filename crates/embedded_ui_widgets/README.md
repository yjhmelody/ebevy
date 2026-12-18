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
- Node capacity is explicit (`UiLimits { max_nodes }`, default 256); overflowing
  it returns `UiError::Tree(TreeError::Capacity(..))`. Dirty regions are fixed at
  8 (`DirtyRegions<8>`); when full, regions merge rather than disappear.
