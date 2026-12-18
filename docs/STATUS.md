# Status

Last updated: 2026-12-18. Host: macOS arm64, Rust 1.100.1. Bare-metal checks used
the installed `riscv32imac-unknown-none-elf` target. No real hardware was used.

## Milestones

| Milestone | State | Evidence / boundary |
| --- | --- | --- |
| **0001** — contracts + feasibility | **complete for this slice** | Workspace and decision record exist. `embedded_ui_core` builds `no_std + alloc`, with and without the Taffy feature. Taffy 0.14 layout tests pass. Layout/damage/tree tests pass. `cargo check` for core, render and widgets on `riscv32imac-unknown-none-elf` passes. |
| **0002** — CPU vertical slice | **complete for the v0 widget subset** | 320x240 headless dashboard writes PPM snapshots (`cargo run -p dashboard`). Container/panel/text/button render through the software rasterizer. A FNV-1a golden hash test pins the initial frame. Layout unit tests cover padding/gap/measurement/hidden nodes. |
| **0003** — incremental path | **in progress** | Implemented: layout vs paint invalidation, old ∪ new bound damage, bounded `DirtyRegions<8>`, paint-only updates without layout, Surface begin/flush/end/abort acknowledgement, failed-flush/end retry, `needs_redraw` full repaint, transient full repaint, explicit node-capacity error. Tests cover these. **Not yet implemented:** a general binding/revision table (updates are explicit `set_text`/`set_fill`), damage culls on clip areas beyond the viewport, allocation counters, and runtime-level overflow tests (the `DirtyRegions` merge-on-full behaviour is unit-tested in core). |
| **0004** — Bevy integration + declarative API | **not started** | `bevy_embedded_ui` crate does not exist yet. No Bevy dependency in the shared crates. |
| **0005** — input / focus / interaction | **not started** | No event queue, hit testing, focus or keyboard navigation. Buttons currently have appearance only. |
| **0006** — embedding hardening + board | **not started** | No ESP32-S3 simulation, no measured stack/heap budget, no real board check. |

## Implemented and tested

- `embedded_ui_core`: generational retained `UiTree<D>`, bounded node capacity,
  ordered children, style/measure invalidation, `DirtyRegions<N>`, logical→physical
  rectangle conversion, Taffy 0.14 layout adapter. 13 unit tests.
- `embedded_ui_render`: RGB565 / swapped-RGB565 / RGB888 / RGBA8888 frame buffer,
  fill/stroke/text draw commands, clip stack, 8x8 bitmap text, `Surface` trait
  with `PixelWindow` (origin + stride + format), alpha blending. 8 unit tests +
  one README doctest.
- `embedded_ui_widgets`: `Ui` runtime, fixed dark `Theme`, Container/Text/Button
  payloads, builder + `set_text`/`set_fill`, `sync`, `paint_damage`, `render`.
  7 integration tests (including a golden hash) + one README doctest.
- `examples/dashboard`: builds and renders a 320x240 dashboard; prints damage
  count and whether layout ran; writes initial and updated PPM files under
  `target/ebevy/dashboard/`.

## Explicitly not claimed

- Not a complete GUI framework: no Slider, List, Scroll, TextInput, focus, IME,
  accessibility, animation, themes or docking.
- No CJK text, shaping, BiDi, wrapping or glyph cache. Text is single-line basic
  Latin from `font8x8`.
- No clipping by ancestor/parent bounds (only the per-damage-region clip stack
  exists in the rasterizer).
- No per-subtree incremental layout: an invalidated tree rebuilds its internal
  Taffy mirror and recomputes from the root; damage is limited, layout work is
  not yet demonstrated to be limited. `layout_runs` is a count of passes, not a
  timing measurement.
- No allocation, stack-depth, binary-size or timing measurement. The `no_std`
  checks are compile checks only. Host output is not an MCU result.
- No Bevy plugin, no ECS bridge, no declarative API, no input, no Surface
  /driver other than the test recorder, and no network or storage integration.

## Verification commands

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p embedded_ui_core --no-default-features --target riscv32imac-unknown-none-elf
cargo check -p embedded_ui_core --target riscv32imac-unknown-none-elf
cargo check -p embedded_ui_render --target riscv32imac-unknown-none-elf
cargo check -p embedded_ui_widgets --target riscv32imac-unknown-none-elf
cargo run -p dashboard
```

The workspace `justfile` groups these as `just check` and `just demo`. The target
triple must be installed for the `no_std` commands (`rustup target add
riscv32imac-unknown-none-elf`).
