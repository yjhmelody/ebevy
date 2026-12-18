# Status

Last updated: 2026-12-18. Host: macOS arm64, Rust 1.100.1. Bare-metal checks used
the installed `riscv32imac-unknown-none-elf` target. No real hardware was used.
The Bevy layer is host-only (std crate); riscv32 checks cover the shared crates
and the shared view (compile checks, not run results).

## Milestones

| Milestone | State | Evidence / boundary |
| --- | --- | --- |
| **0001** — contracts + feasibility | **complete for this slice** | Workspace and decision record exist. `embedded_ui_core` builds `no_std + alloc`, with and without the Taffy feature. Taffy 0.14 layout tests pass. Layout/damage/tree tests pass. `cargo check` for core, render and widgets on `riscv32imac-unknown-none-elf` passes. |
| **0002** — CPU vertical slice | **complete for the v0 widget subset** | 320x240 headless dashboard writes PPM snapshots (`cargo run -p dashboard`). Container/panel/text/button render through the software rasterizer. A FNV-1a golden hash test pins the initial frame. Layout unit tests cover padding/gap/measurement/hidden nodes. |
| **0003** — incremental path | **complete for this slice** | Layout vs paint invalidation, old ∪ new bounds, bounded `DirtyRegions<8>` (merge on overflow, core unit + `Ui::render` integration), paint-only updates without layout, Surface begin/flush/end/abort transaction semantics (failed begin needs no abort; failed flush/end abort; damage kept for retry), `needs_redraw` full repaint, transient full repaint, explicit node/binding capacity errors, minimal revisioned bindings, structural add/remove/reparent damage, same-value no-ops, typed non-corrupting layout failure, and the v0 clip rule (viewport-only clip; overflowing children are painted and damaged, never silently skipped). Exit conditions are met for this slice; deferred budgets and non-v0 capabilities are listed below. |
| **0004** — Bevy integration + declarative API | **complete for this slice** | `bevy_embedded_ui` (Bevy 0.20.1, only `bevy_app` + `bevy_ecs`, no default features): `EmbeddedUiPlugin` resources + non-Send `UiSurface`, named `UiSet` order (`Input → Actions → User → Bind → Layout → Paint → Present → Ack`), `Changed<Resource>` / `Changed<Component>` bindings over the 0003 revision table, `UiNodeRef`/`UiHandle` lifecycle, plain-Rust `UiBuilder` + `app.ui(...)`, semantic `UiAction` queue → Bevy observer events/messages, typed errors in `UiStatus`. Shared view (`examples/shared-view`) used by desktop snapshot (`dashboard`), 240x240 RGB565 `mcu_sim`, and headless Bevy; parity test compares bounds, damage/flush plans and quantized pixels. `just check` + `just deps` pass. Input/focus interaction is 0005. |
| **0005** — input / focus / interaction | **not started** | No input event queue, hit testing, focus or keyboard navigation. `UiSet::Input` is reserved and empty; `Click` actions are enqueued explicitly by hosts/tests. 0005 adds `UiLimits::max_events` and the input/action queue limit (0004 uses the interim fixed `ACTION_QUEUE_CAPACITY`). |
| **0006** — embedding hardening + board | **not started** | No ESP32-S3 simulation, no measured stack/heap budget, no real board check. Tree depth, draw-command cap, transfer-buffer/DMA and allocation/timing evidence belong here. |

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
  `update_text`/`update_fill`. 0004 adds: `UiBuilder` (plain-Rust parent-stack
  builder with rollback), `UiAction::Click` + bounded action queue + opaque
  `ActionId` tags, and the two-phase present (`begin_paint` → `PaintedFrame` →
  `present_painted`; `render` is both in sequence). Tests: 16 incremental, 7
  bindings, 5 builder, 5 action, 3 split-present, 4 README doctests. The
  incremental tests include same-value no-ops, structural add/remove/reparent
  pixel coverage, `DirtyRegions<8>` overflow through `Ui::render`, overflow-paint
  clip coverage, layout failure, and begin/flush/end surface failure retries.
- `bevy_embedded_ui` (0004, host only): `EmbeddedUiPlugin` (Ui/FrameBuffer
  newtype resources + non-send `UiSurface` + bindings/status; `new(Send surface)`
  and `deferred(info)` + `insert_ui_surface(!Send surface)` paths), named `UiSet`
  stages with an explicit chain tested by a headless `App::update()`,
  `UiStatus` (`PresentOutcome`, bounded typed error log, `layout_error`),
  `AppUiExt` (`ui`, surface install, bind/unbind, enqueue, spawn node), `UiBindings`
  generic per-source-type adapters, `UiNodeRef`/`UiHandle` + stale-link cleanup,
  `UiActionEvent`/`UiActionMessage` dispatch with action tags. 43 integration
  tests: 9 actions, 12 bindings, 7 handles, 14 pipeline, 1 shared-view. README
  included with `include_str!`.
- `examples/shared-view`: host-independent `dashboard_view` + `DashboardState`
  constants; no host/Bevy code; `no_std`; riscv32 compile check passes. 3 tests
  (fits 240x240 and 320x240 without overflow, initial values, duplicate root).
- `examples/dashboard`: desktop / headless snapshot host (RGB888 `FrameBuffer` +
  `SnapshotSurface` copying committed rows, PPM output, 0003 revision bindings);
  `cargo run -p dashboard`; `tests/host_parity.rs` compares against mcu-sim.
- `examples/mcu-sim`: 240x240 RGB565 host (`Rgb565Surface` simulated LCD, PPM +
  raw RGB565 output, same shared view and bindings); `cargo run -p mcu_sim`.

Test-count note for `bevy_embedded_ui`: `cargo test -p bevy_embedded_ui` runs 9
actions, 12 bindings, 7 handles, 14 pipeline and 1 shared-view tests (43 total).

## Surface failure semantics (0003, preserved by the Bevy adapter)

- `Surface::begin` failure: `Ui::render` returns `UiError::Surface` without
  painting, flushing or calling `end`; `abort` is **not** called because no
  transaction started. Damage stays pending and a later retry starts at `begin`.
- `Surface::flush` / `Surface::end` failure (after a successful `begin`):
  `abort` is called and damage stays pending; only a later successful `end`
  clears it.
- `PixelWindow` exposes origin, stride and format; a partial flush is asserted
  against the region's row bytes with the full-frame stride and against
  `RenderStats::flushed_bytes`.
- 0004 Bevy mapping: `Start`/layout in `UiSet::Layout`; `Ui::begin_paint` in
  `UiSet::Paint` (begin → paint; a failed begin returns before paint and leaves
  the target untouched); `Ui::present_painted` in `UiSet::Present` (flush → end →
  acknowledge). Surface failures surface as
  `UiStatus.last = Some(PresentOutcome::Failed(UiBridgeError::Runtime(
  UiErrorKind::Surface(..))))` and stay in the bounded `UiStatus::errors()` log;
  the next `App::update()` retries. A failed layout gives
  `PresentOutcome::LayoutFailed` with `layout_error = Some(UiErrorKind::LayoutNoRoot)`;
  nothing is begun, painted, flushed or acknowledged.
- `Ui::render` is still the single-call presenter; the split API is literally
  the same two phases in the same order, and the existing 0003 retry tests pass
  unchanged. The split path's `PaintedFrame` is `#[must_use]`; a caller that
  never hands it to `present_painted` would leave a Surface transaction open
  (the runtime has no surface to abort). The Bevy adapter keeps it in a private
  resource between Paint and Present of the same frame.

## Capacity and limits (0003 decision, updated by 0004)

- `UiLimits` (public, documented, defaults): `max_nodes = 256`, `max_bindings = 64`.
  Adding beyond either returns a typed error (`UiError::Tree(TreeError::Capacity)`
  or `UiError::Binding(BindingError::Capacity)`) and leaves the existing state
  untouched. A failed add under an unknown/stale parent is validated before slot
  allocation, so it does not leave an orphan node or consume capacity.
- 0004 does **not** change the `UiLimits` shape. It adds one fixed compile-time
  bound for the semantic action queue: `ACTION_QUEUE_CAPACITY = 16`
  (`UiError::Action(ActionError::QueueFull { capacity })`). An action for a
  non-live node is rejected with `TreeError::UnknownNode`; `remove_subtree`
  purges tags and queued actions for the removed subtree.
- Damage capacity is the compile-time `DirtyRegions<8>` in `Ui`, not a `UiLimits`
  field. When full it merges rectangles (overlap/adjacency first, then the
  least-area union); it never drops a damaged pixel. `DirtyRegions<0>` is only a
  defensive debug assertion, not a supported configuration.
- Bevy adapter report bounds: `UiStatus::errors()` holds at most
  `MAX_REPORTED_ERRORS = 8` typed errors (oldest dropped, `dropped_errors()`
  counts drops); `UiStatus::layout_error` is one slot.
- Placement decision for the remaining budgets:
  - **input event queue / `max_events` → 0005**: the input queue is introduced
    there; 0005 adds `max_events` to `UiLimits` and moves the action queue
    capacity into it. 0004's action queue is interim and its capacity is the
    fixed constant above.
  - **draw commands → 0006**: add `max_draw_commands` to `UiLimits`, enforced by
    the render/paint path with a typed error. The current per-region `DrawList`
    is still an unbounded `Vec`.
  - **tree depth → 0006**: add `max_depth` and check it in `append_child`;
    currently only node count is bounded.
  - text/glyph cache budgets belong to the text milestone (0008), not v0.
- Structural APIs: `Ui::remove_subtree` removes a leaf or a subtree, releases
  bindings targeting any removed node, releases action tags/queued actions for
  it, and requests a full-viewport repaint. `Ui::reparent` moves an existing
  subtree under another parent (cycle and root-cannot-be-child are typed
  errors), keeps its bindings and damages old ∪ new bounds; it does not fall back
  to a full repaint. `Ui` uses `TreeError::RootCannotBeChild` for the root; core
  users get the same guard from `UiTree::append_child`.

## Bevy adapter details (0004)

- **Dependencies**: pinned `bevy_app = "=0.20.1"`, `bevy_ecs = "=0.20.1"` with
  `default-features = false`; no `bevy_input`/`bevy_time` yet (0005). The normal
  dependency tree contains only the minimal Bevy app/ECS crates and has no
  `bevy_ui`, `bevy_render`, `bevy_winit`, `wgpu`, `naga`, `bevy_text`,
  `bevy_sprite`, `bevy_asset`, `bevy_window` or `bevy_core_pipeline`; `just deps`
  enforces this and that shared crates/hosts stay Bevy-free.
- **Upgrade policy**: Bevy versions are pinned exactly. A bump is a separate
  change: run the core contract tests, then `cargo test -p bevy_embedded_ui`,
  then `just check`; no incidental `Cargo.lock` drift.
- **Non-Send surfaces**: `UiSurface(Box<dyn Surface>)` is a Bevy non-send
  resource used by `NonSendMut` systems; the core `Surface` trait has no `Send`
  bound. `EmbeddedUiPlugin::new(Send surface)` takes the convenience path;
  `EmbeddedUiPlugin::deferred(info)` + `AppUiExt::insert_ui_surface(!Send surface)`
  takes the non-send path and validates `SurfaceInfo` (mismatch =
  `UiBridgeError::SurfaceInfoMismatch`). Before a surface is installed the
  deferred path uses a placeholder returning `SurfaceError::Unavailable`
  (reported, damage kept, no panic).
- **Handles**: `UiNodeRef(pub NodeId)` (alias `UiHandle`) is a non-owning,
  non-RAII `Component`. Despawning the entity or removing the component does not
  touch the UI node, damage or surface. Removing a node is explicit
  (`Ui::remove_subtree`, 0003 full repaint) and does not despawn entities; the
  Actions-stage cleanup (and the same cleanup again in `Ack` for nodes removed by a user `Update` system) removes their stale `UiNodeRef`. Direct stale-id access
  is a typed error; the adapter never panics on it.
- **Bindings**: one generic eval system per source type with bindings;
  `Option<Res<T>>` + `Res::is_changed()` for resources, `Changed<T>` +
  `RemovedComponents<T>` for components; groups by `(TypeId, Entity)`; fresh
  monotonic adapter revision per offered sample; equality gate stays in 0003.
  Registration applies the current value once (source must exist, otherwise
  `SourceUnavailable`); a later source removal retires the binding with
  `SourceRemoved` (no damage); a removed target node yields `StaleBinding` on
  the next source change (or explicit `unbind_ui`).
- **Actions**: `UiAction::Click(NodeId)`; `ActionId` opaque tags; Actions stage
  drains in FIFO order, writes `UiActionMessage` and triggers `UiActionEvent`
  immediately (before user `Update`, so observer state changes reach Bind in
  the same frame); actions enqueued while dispatching stay for the next frame;
  dead targets are purged at `remove_subtree` or reported as `StaleAction`.
  **Input/focus/hit testing is 0005** — 0004 has no pointer/key handling and
  `UiSet::Input` has no default systems.
- **Not Bevy**: no windowing, no texture upload/GPU path, no `bevy_ui`/`bevy_render`.
  The desktop preview is a headless software snapshot. Bevy on bare metal is
  not attempted or claimed.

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
- No tree-depth limit, input event queue, focus or hit-testing, and no
  draw-command limit yet; those are assigned to 0005/0006 above. The 0004 action
  queue is a fixed 16-entry interim bound. No allocation counters, allocation
  peak, stack use, binary-size or timing measurement. The `no_std`/riscv32
  checks are compile checks only. Host output is not an MCU result.
- **No real input interactions in 0004**: buttons are appearance + an action tag;
  `Click` must be enqueued explicitly until 0005. No windowed Bevy app, no
  `bevy_winit`, no upload of the software frame to a Bevy texture/GPU, no
  hardware Surface/driver, no SPI/DMA/transfer budget. Bevy is host-only here.
- `compute_layout`'s only reachable failure today is `LayoutError::NoRoot`; Taffy
  `Engine` errors have no injection seam, so the no-partial-write property is
  enforced by the two-phase pass and tested for `NoRoot`, not by error injection.
- Binding adapter closure projections return owned `String`/`Color`; only the
  Text and Fill properties are bindable. No visibility/size bindings, no general
  reactive graph, no `ValueChanged` action yet (0005).
- The Bevy adapter is tested through headless `App::update()` with
  `bevy_app`/`bevy_ecs` default features off (single-threaded executor). A full
  default-feature `bevy` app (multi-threaded executor, window, render plugins)
  was not built or tested; the non-Send paint/present systems rely on Bevy's
  documented main-thread execution for `NonSend` parameters. No texture upload
  or windowed preview was attempted.

## Verification commands

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p embedded_ui_core --no-default-features --target riscv32imac-unknown-none-elf
cargo check -p embedded_ui_core --target riscv32imac-unknown-none-elf
cargo check -p embedded_ui_render --target riscv32imac-unknown-none-elf
cargo check -p embedded_ui_widgets --target riscv32imac-unknown-none-elf
cargo check -p shared_view --target riscv32imac-unknown-none-elf
cargo run -p dashboard
cargo run -p mcu_sim
cargo tree -p bevy_embedded_ui -e normal --depth 1
```

The workspace `justfile` groups these as `just check` (fmt-check, clippy, workspace
tests, `no-std` including `shared_view`, and `deps`), `just deps`, `just demo`
and `just mcu-demo`. The target triple must be installed for the `no_std`
commands (`rustup target add riscv32imac-unknown-none-elf`). `just check` was
run for this status update and passed.
