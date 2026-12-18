# Status

Last updated: 2026-12-18. Host: macOS arm64, Rust 1.100.1. Bare-metal checks used
the installed `riscv32imac-unknown-none-elf` target. No real hardware was used.

## Milestones

| Milestone | State | Evidence / boundary |
| --- | --- | --- |
| **0001** — contracts + feasibility | **complete for this slice** | Workspace and decision record exist. `embedded_ui_core` builds `no_std + alloc`, with and without the Taffy feature. Taffy 0.14 layout tests pass. Layout/damage/tree tests pass. `cargo check` for core, render and widgets on `riscv32imac-unknown-none-elf` passes. |
| **0002** — CPU vertical slice | **complete for the v0 widget subset** | 320x240 headless dashboard writes PPM snapshots (`cargo run -p dashboard`). Container/panel/text/button render through the software rasterizer. A FNV-1a golden hash test pins the initial frame. Layout unit tests cover padding/gap/measurement/hidden nodes. |
| **0003** — incremental path | **complete for this slice** | Layout vs paint invalidation, old ∪ new bounds, bounded `DirtyRegions<8>` (merge on overflow, core unit + `Ui::render` integration), paint-only updates without layout, Surface begin/flush/end/abort transaction semantics (failed begin needs no abort; failed flush/end abort; damage kept for retry), `needs_redraw` full repaint, transient full repaint, explicit node/binding capacity errors, minimal revisioned bindings, structural add/remove/reparent damage, same-value no-ops, typed non-corrupting layout failure, and the v0 clip rule (viewport-only clip; overflowing children are painted and damaged, never silently skipped). Exit conditions are met for this slice; deferred budgets and non-v0 capabilities are listed below. |
| **0004** — Bevy integration + declarative API | **not started** | `bevy_embedded_ui` crate does not exist yet. No Bevy dependency in the shared crates. It consumes `UiLimits` as-is (see capacity decision). |
| **0005** — input / focus / interaction | **not started** | No event queue, hit testing, focus or keyboard navigation. Buttons currently have appearance only. It will add the event/action queue limit (`max_events`). |
| **0006** — embedding hardening + board | **not started** | No ESP32-S3 simulation, no measured stack/heap budget, no real board check. Tree depth, draw-command cap and allocation/timing evidence belong here. |

## Implemented and tested

- `embedded_ui_core`: generational retained `UiTree<D>`, bounded node capacity,
  ordered children, style/measure invalidation, `DirtyRegions<N>`, logical→physical
  rectangle conversion, Taffy 0.14 layout adapter. `append_child` rejects attaching
  the current root (`TreeError::RootCannotBeChild`); `compute_layout` computes all
  new rectangles before writing any back, so a failed pass keeps the old bounds and
  dirty state. 16 unit tests.
- `embedded_ui_render`: RGB565 / swapped-RGB565 / RGB888 / RGBA8888 frame buffer,
  fill/stroke/text draw commands, clip stack, 8x8 bitmap text, `Surface` trait
  with `PixelWindow` (origin + stride + format), alpha blending. 8 unit tests +
  one README doctest.
- `embedded_ui_widgets`: `Ui` runtime, fixed dark `Theme`, Container/Text/Button
  payloads, builder + `set_text`/`set_fill`, `sync`, `paint_damage`, `render`,
  `remove_subtree`, `reparent`, and revisioned `bind_text`/`bind_fill` /
  `update_text`/`update_fill`. 23 integration tests (16 incremental, 7 bindings)
  + two README doctests. The incremental tests now include same-value no-ops,
  structural add/remove/reparent pixel coverage, `DirtyRegions<8>` overflow
  through `Ui::render`, overflow-paint clip coverage, layout failure, and
  begin/flush/end surface failure retries (including abort assertions, full
  old ∪ new rect coverage, and partial-flush `PixelWindow` origin/stride/format,
  row bytes and `flushed_bytes`).
- `examples/dashboard`: builds and renders a 320x240 dashboard; prints damage
  count and whether layout ran; writes initial and updated PPM files under
  `target/ebevy/dashboard/`.

## Surface failure semantics (0003)

- `Surface::begin` failure: `Ui::render` returns `UiError::Surface` without
  painting, flushing or calling `end`; `abort` is **not** called because no
  transaction started. Damage stays pending and a later retry starts at `begin`.
- `Surface::flush` / `Surface::end` failure (after a successful `begin`):
  `abort` is called and damage stays pending; only a later successful `end`
  clears it.
- `PixelWindow` exposes origin, stride and format; a partial flush is asserted
  against the region's row bytes with the full-frame stride and against
  `RenderStats::flushed_bytes`.

## Capacity and limits (0003 decision)

- `UiLimits` (public, documented, defaults): `max_nodes = 256`, `max_bindings = 64`.
  Adding beyond either returns a typed error (`UiError::Tree(TreeError::Capacity)`
  or `UiError::Binding(BindingError::Capacity)`) and leaves the existing state
  untouched. A failed add under an unknown/stale parent is validated before slot
  allocation, so it does not leave an orphan node or consume capacity.
- Damage capacity is the compile-time `DirtyRegions<8>` in `Ui`, not a `UiLimits`
  field. When full it merges rectangles (overlap/adjacency first, then the
  least-area union); it never drops a damaged pixel. `DirtyRegions<0>` is only a
  defensive debug assertion, not a supported configuration.
- Placement decision for the remaining budgets (recorded in plan 0003 so 0004 does
  not change the `UiLimits` shape):
  - **events / actions → 0005**: the input queue is introduced there; add
    `max_events` to `UiLimits` and define its typed error in 0005. 0004's Bevy
    adapter forwards input and maps errors; it adds no limits.
  - **draw commands → 0006**: add `max_draw_commands` to `UiLimits`, enforced by
    the render/paint path with a typed error. The current per-region `DrawList`
    is still an unbounded `Vec`.
  - **tree depth → 0006**: add `max_depth` and check it in `append_child`; currently
    only node count is bounded.
  - text/glyph cache budgets belong to the text milestone (0008), not v0.
- Structural APIs: `Ui::remove_subtree` removes a leaf or a subtree, releases
  bindings targeting any removed node, invalidates the old `NodeId`s and requests
  a full-viewport repaint. `Ui::reparent` moves an existing subtree under another
  parent (cycle and root-cannot-be-child are typed errors), keeps its bindings and
  damages old ∪ new bounds; it does not fall back to a full repaint. `Ui` uses
  `TreeError::RootCannotBeChild` for the root; core users get the same guard from
  `UiTree::append_child`.

## Explicitly not claimed

- Not a complete GUI framework: no Slider, List, Scroll, TextInput, focus, IME,
  accessibility, animation, themes or docking.
- No CJK text, shaping, BiDi, wrapping or glyph cache. Text is single-line basic
  Latin from `font8x8`.
- **No ancestor/parent clipping in v0.** By contract, damage and paint both clip
  only to the viewport (paint additionally clips to the current damage region via
  the rasterizer clip stack). An overflowing child is painted and damaged at its
  own viewport-clipped bounds; the paint traversal visits descendants even when an
  ancestor does not intersect the damage region. Ancestor clip, rounded clip and
  scroll clip are later plans (0009 / 0011) and are not implemented.
- No per-subtree incremental layout: an invalidated tree rebuilds its internal
  Taffy mirror and recomputes from the root; damage is limited, layout work is
  not yet demonstrated to be limited. `layout_runs` is a count of passes, not a
  timing measurement.
- No tree-depth limit, event queue, action queue or draw-command limit yet; those
  are assigned to 0005/0006 above. No allocation counters, allocation peak, stack
  use, binary-size or timing measurement. The `no_std` checks are compile checks
  only. Host output is not an MCU result.
- No Bevy plugin, no ECS bridge, no declarative API, no input, no Surface/driver
  other than the test recorder, and no network or storage integration.
- `compute_layout`'s only reachable failure today is `LayoutError::NoRoot`; Taffy
  `Engine` errors have no injection seam, so the no-partial-write property is
  enforced by the two-phase pass and tested for `NoRoot`, not by error injection.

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
riscv32imac-unknown-none-elf`). `just check` was run for this status update and
passed.
