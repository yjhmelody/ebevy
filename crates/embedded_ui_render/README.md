# embedded_ui_render

Renderer and display-sink contracts for ebevy. `#![no_std]`, no Bevy, no
`bevy_ui`, no `wgpu`.

## What it provides

- `DrawCommand` / `DrawList` — ordered, transient commands: fill/stroke a
  physical rectangle, draw one line of 8x8 bitmap text, push/pop a clip.
- `FrameBuffer` / `PixelFormat` — an owned RGB565, RGB565-swapped, RGB888 or
  RGBA8888 software target.
- `rasterize` — the v0 CPU rasterizer. `bitmap_text_size` is the matching
  measurement used by widgets.
- `Surface`, `SurfaceInfo`, `Persistence`, `SurfaceError`, `PixelWindow` — the
  display transaction contract. `flush` receives a region plus a window with
  origin/stride/format; the driver does not compute row offsets from a raw
  full-frame buffer.

## Basic use

```rust
use embedded_ui_core::PhysicalRect;
use embedded_ui_render::{Color, DrawCommand, FrameBuffer, PixelFormat, rasterize};

let mut fb = FrameBuffer::new(64, 32, PixelFormat::Rgb565);
let commands = [
    DrawCommand::FillRect { rect: PhysicalRect::new(0, 0, 64, 32), color: Color::rgb(20, 30, 40) },
    DrawCommand::Text { x: 4, y: 8, text: "OK", color: Color::WHITE, scale: 1 },
];
rasterize(&commands, &mut fb);
assert_eq!(fb.rgb_at(0, 0).is_some(), true);
```

## Design and limits

- Text is **single-line ASCII/bitmap only** in v0: 8x8 cells from `font8x8`
  basic Latin, scaled by an integer factor. There is no shaping, CJK, IME,
  wrapping or glyph cache. Unknown glyphs are skipped (still one cell wide).
- `FrameBuffer` blends straight-alpha source colors into its target. `Surface`
  has no rendering knowledge; the runtime paints a target and presents
  damaged regions through the surface.
- `Surface` is synchronous in v0: the `PixelWindow` borrow must not be stored.
  Asynchronous DMA needs a separate submit/completion protocol so buffer
  ownership is explicit; it is not pretended here. A failed `begin` starts no
  transaction and is not followed by `abort`; `abort` is for a `flush`/`end`
  failure after a successful `begin`.
- `Persistence::Transient` means any damage requires a full-frame repaint.
  `Surface::needs_redraw` reports content loss and does not consume the request.
- Fill/stroke are integer rectangles; no rounded corners, shadows, gradients,
  images or antialiasing yet. A pixel format is chosen when the target is made.
- Clipping is the rasterizer's clip stack: the root clip is the target, each
  `PushClip` intersects with its parent and `PopClip` restores it. The v0 widget
  runtime pushes one clip per damage region and does **no ancestor clipping**;
  overflowing children are still drawn at their own viewport-clipped bounds (see
  the `embedded_ui_widgets` README). Damage clipping is only to the viewport.
- Each target allocates `width * height * bytes_per_pixel`. Damage bound
  capacities live in `embedded_ui_core::DirtyRegions`, not here. The per-region
  `DrawList` is still an unbounded `Vec`; the draw-command budget belongs to
  0006 hardening and is not implemented yet.
