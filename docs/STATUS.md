# Status

Last updated: 2026-12-18. Host: macOS arm64, Rust 1.100.1. Bare-metal checks used
the installed `riscv32imac-unknown-none-elf` target. No real hardware was used.
The Bevy layer is host-only (std crate); riscv32 checks cover the shared crates
and the shared view (compile checks, not run results).

## Milestones

| Milestone | State | Evidence / boundary |
| --- | --- | --- |
| **0001** — contracts + feasibility | **complete for this slice** | Workspace and decision record exist. `ebevy_core` builds `no_std + alloc`, with and without the Taffy feature. Taffy 0.14 layout tests pass. Layout/damage/tree tests pass. `cargo check` for core, render and widgets on `riscv32imac-unknown-none-elf` passes. |
| **0002** — CPU vertical slice | **complete for the v0 widget subset** | 320x240 headless dashboard writes PPM snapshots (`cargo run -p ebevy_dashboard`). Container/panel/text/button render through the software rasterizer. A FNV-1a golden hash test pins the initial frame. Layout unit tests cover padding/gap/measurement/hidden nodes. |
| **0003** — incremental path | **complete for this slice** | Layout vs paint invalidation, old ∪ new bounds, bounded `DirtyRegions<8>` (merge on overflow, core unit + `Ui::render` integration), paint-only updates without layout, Surface begin/flush/end/abort transaction semantics (failed begin needs no abort; failed flush/end abort; damage kept for retry), `needs_redraw` full repaint, transient full repaint, explicit node/binding capacity errors, minimal revisioned bindings, structural add/remove/reparent damage, same-value no-ops, typed non-corrupting layout failure, and the v0 clip rule (viewport-only clip; overflowing children are painted and damaged, never silently skipped). |
| **0004** — Bevy integration + declarative API | **complete for this slice** | `ebevy_integration` (Bevy 0.20.1): `EmbeddedUiPlugin` resources + non-Send `UiSurface`, named `UiSet` order (`Input → Actions → User → Bind → Layout → Paint → Present → Ack`), `Changed<Resource>` / `Changed<Component>` bindings over the 0003 revision table, `UiNodeRef`/`UiHandle` lifecycle, plain-Rust `UiBuilder` + `app.ui(...)`, semantic `UiAction` queue → Bevy observer events/messages, typed errors in `UiStatus`. Shared view (`examples/ebevy_shared_view`) used by desktop snapshot (`ebevy_dashboard`), 240x240 RGB565 `ebevy_mcu_sim`, and headless Bevy; parity test compares bounds, damage/flush plans and quantized pixels. |
| **0005** — input / focus / interaction | **complete for this slice** | `UiEvent` (pointer move/down/up/cancel/leave, touch aliases, key down/up, logical coordinates) + bounded event queue sharing `UiLimits::max_events` with the action queue (interim `ACTION_QUEUE_CAPACITY` removed); external-drive API (`enqueue_event`/`process_events`/`dispatch_event`); `ensure_layout` before hit testing (layout failure dispatches nothing and keeps events); hit testing (visible chain, topmost reverse paint order, disabled absorbed, non-interactive descendants route to the nearest interactive ancestor, v0 viewport-only clip); single-pointer capture with paired move/up, leave/cancel/delete/hide/disable semantics; focus manager (tree-order Tab/Shift+Tab with wrap, directional nav over cached geometry, Enter/Space activation, paint-only focus ring, fallback to `None` on delete/hide/disable); `UiAction::{Click, ValueChanged}`; Button hover/pressed/disabled/focus visuals (paint-only); horizontal Slider (pointer drag/click-to-seek, keyboard step, bounds, disabled, `ValueChanged`, local damage); `bevy_input` adapter in `UiSet::Input`; `examples/ebevy_interactive` 21-step headless settings demo + desktop/mcu-sim parity; headless Bevy tests. `just check` passes. |
| **0006** — embedding hardening + board | **not started** | No ESP32-S3 simulation, no measured stack/heap budget, no real board check. Tree depth, draw-command cap, transfer-buffer/DMA and allocation/timing evidence belong here. |

## Implemented and tested

- `ebevy_core`: generational retained `UiTree<D>`, bounded node capacity,
  ordered children, style/measure invalidation, `DirtyRegions<N>`, logical→physical
  rectangle conversion, Taffy 0.14 layout adapter. `append_child` rejects attaching
  the current root (`TreeError::RootCannotBeChild`); `compute_layout` computes all
  new rectangles before writing any back, so a failed pass keeps the old bounds and
  dirty state. 0005 adds `LogicalPoint` and half-open `LogicalRect::contains` for
  pointer hit testing. 17 unit tests.
- `ebevy_render`: RGB565 / swapped-RGB565 / RGB888 / RGBA8888 frame buffer,
  fill/stroke/text draw commands, clip stack, 8x8 bitmap text, `Surface` trait
  with `PixelWindow` (origin + stride + format), alpha blending. 8 unit tests +
  one README doctest.
- `ebevy_widgets`: `Ui` runtime, fixed dark `Theme`, Container/Text/Button
  payloads, builder + `set_text`/`set_fill`, `sync`, `paint_damage`, `render`,
  `remove_subtree`, `reparent`, and revisioned `bind_text`/`bind_fill` /
  `update_text`/`update_fill`. 0004 adds: `UiBuilder` (plain-Rust parent-stack
  builder with rollback), `UiAction::Click` + bounded action queue + opaque
  `ActionId` tags, and the two-phase present (`begin_paint` → `PaintedFrame` →
  `present_painted`; `render` is both in sequence). 0005 adds (see the dedicated
  section below): `input` and `focus` modules, `UiEvent`/queue/capture/hit test,
  focus navigation, `UiAction::ValueChanged`, Button visual states, `Slider`
  (`SliderSpec`/`SliderWidget`), `set_disabled`/`set_visible`, `UiLimits::max_events`.
  Tests: 16 incremental, 7 bindings, 5 builder, 5 actions, 3 split-present,
  14 input, 5 focus, 9 slider, 5 README doctests (64 integration + 5 doctests).
- `ebevy_integration` (host only): `EmbeddedUiPlugin` (Ui/FrameBuffer newtype
  resources + non-send `UiSurface` + bindings/status; `new(Send surface)` and
  `deferred(info)` + `insert_ui_surface(!Send surface)` paths), named `UiSet`
  stages with an explicit chain tested by a headless `App::update()`, `UiStatus`
  (`PresentOutcome`, bounded typed error log, `layout_error`), `AppUiExt` (`ui`,
  surface install, bind/unbind, enqueue, spawn node, 0005 pointer position and
  queued events), `UiBindings` generic per-source-type adapters,
  `UiNodeRef`/`UiHandle` + stale-link cleanup, `UiActionEvent`/`UiActionMessage`
  dispatch with action tags. 0005 adds the default `UiSet::Input` adapter over
  `bevy_input` 0.20.1 (`keyboard`/`mouse`/`touch` features, no default features)
  and `UiPointerState`. 52 integration tests: 9 actions, 12 bindings, 7 handles,
  14 pipeline, 1 shared-view, 9 input. README included with `include_str!`.
- `examples/ebevy_shared_view`: host-independent `dashboard_view` + `DashboardState`
  constants, and 0005 `settings_view` + `SettingsView` + action tags/status
  constants; no host/Bevy code; `no_std`; riscv32 compile check passes. 6 tests
  (dashboard 3 + settings 3).
- `examples/ebevy_dashboard`: desktop / headless snapshot host (RGB888 `FrameBuffer` +
  `SnapshotSurface` copying committed rows, PPM output, 0003 revision bindings);
  `cargo run -p ebevy_dashboard`; `tests/host_parity.rs` compares against mcu-sim.
- `examples/ebevy_mcu_sim`: 240x240 RGB565 host (`Rgb565Surface` simulated LCD, PPM +
  raw RGB565 output, same shared view and bindings); `cargo run -p ebevy_mcu_sim`.
- `examples/ebevy_interactive`: 0005 headless interactive settings/control-panel demo
  (`InteractiveSession`, `run_demo`/`run_demo_observed`, 21 deterministic steps,
  PPM snapshots, printed damage/flush/layout stats); `cargo run -p ebevy_interactive`
  (`just interactive-demo`); 2 demo tests + 1 RGB888/RGB565 parity test.

## Input, focus and interaction (0005)

Detailed rules are in [architecture/01-contracts.md](architecture/01-contracts.md)
§I and the [0005 plan](plans/0005-input-focus.md); the short version:

- **Events and queue.** `UiEvent` is `PointerMove/PointerDown/PointerUp/PointerCancel/
  PointerLeave/KeyDown/KeyUp`; positions are logical `LogicalPoint`s supplied by
  the host (the runtime never applies `scale` to event coordinates). Touch
  constructors are pointer aliases (`PointerId::touch(id) = id + 1`, mouse = 0).
  `UiLimits::max_events` (default 32) bounds **both** the event queue and the
  action queue. `InputError::QueueFull { capacity }` and
  `ActionError::QueueFull { capacity }` are typed. Consecutive pointer moves for
  the same pointer coalesce into the newest sample; presses/releases never merge
  or reorder. `Ui::enqueue_event`/`process_events`/`dispatch_event` are the
  external-drive API; core never polls a window, reads a clock or blocks.
- **`ensure_layout` before hit testing.** `process_events` calls
  `ensure_layout` (= `sync`) once before dispatching; `hit_test` and
  `focus_direction` do the same. A layout failure returns `UiError::Layout`,
  consumes **no** event, dispatches **no** input and leaves the queue for retry.
  Input-induced invalidation (hover/pressed/focus/slider value) is paint-only and
  enters the same frame's settle. If an action would overflow the action queue,
  the triggering event is consumed (state stays consistent) and the error is
  returned; remaining events stay queued.
- **Hit testing.** Point must be inside the logical viewport (half-open); hidden
  nodes hide their subtree; only interactive controls (Button/Slider) are hit
  candidates, including disabled ones (a topmost disabled control absorbs the
  press without state change or fall-through); non-interactive containers/text do
  not block controls beneath; topmost is reverse paint order and a hit on a
  non-interactive descendant resolves to the nearest interactive ancestor.
  **v0 has no ancestor clip**: an overflowing child is painted at its own
  viewport-clipped bounds and is hit there too.
- **Pointer capture.** One primary-button capture at a time, keyed by
  `PointerId`. Press focuses and presses the hit control; moves route to the
  captured node (Button pressed only while inside; Slider drag clamps to range);
  a Button emits `Click` only on release inside itself; release outside, leave,
  cancel, hide, disable or node deletion end the capture without a click; a
  release without a matching press does nothing. Hover is the topmost enabled
  interactive node under the last un-captured move and is cleared on leave/cancel/
  miss.
- **Focus.** Focusable = effectively visible, enabled Button/Slider; tab order =
  tree pre-order (= paint order), no explicit tab index in v0. Tab/Shift+Tab wrap
  and skip disabled/hidden nodes; arrows use cached bounds (`primary gap + 2 ×
  off-axis gap`, touching counts as in front, no wrap); a focused Slider consumes
  Left/Right to step (repeat allowed) while Up/Down still navigate. Enter/Space
  emit `Click` for a focused Button (repeat ignored; pressed visual until keyup).
  Escape clears focus. Deletion/hiding/disabling clears focus to `None`; the next
  Tab/Shift+Tab starts at the first/last focusable node. The focus ring is drawn
  inside the node's own bounds and only old/new nodes are marked paint-dirty.
- **Controls/actions.** `UiAction::Click(NodeId)` and
  `UiAction::ValueChanged(NodeId, f32)`. Button visuals (hover/pressed/disabled/
  focus) are derived from runtime state at paint time; state changes are
  paint-only. Slider (`SliderSpec { min, max, value, step }`) validates its range
  (`UiError::Slider`), clamps/snaps values to the step grid, supports pointer
  click/drag, keyboard Left/Right steps, bounds, disabled and `ValueChanged` only
  on real changes; `set_slider_value` is a clamped/snapped programmatic write that
  emits no action. All value/visual changes damage only the slider (plus any
  bound label the host updates), never the full viewport.

## Bevy adapter details (0004, extended by 0005)

- **Dependencies**: pinned `bevy_app = "=0.20.1"`, `bevy_ecs = "=0.20.1"`,
  `bevy_input = "=0.20.1"` with `default-features = false`
  (`bevy_input` features: `keyboard`, `mouse`, `touch`); `bevy_math` is a
  dev-dependency only (tests construct `Vec2`). `bevy_input` brings
  `bevy_math`/`bevy_platform`/`bevy_tasks`/`bevy_utils` and friends, but the
  normal tree still has no `bevy_ui`, `bevy_ui_render`, `bevy_render`,
  `bevy_winit`, `wgpu`, `naga`, `bevy_text`, `bevy_sprite`, `bevy_asset`,
  `bevy_window`, `bevy_core_pipeline`, `bevy_reflect` or `smol_str`; `just deps`
  enforces this and that shared crates/hosts stay Bevy-free.
- **Input adapter (`UiSet::Input`, 0005)**: `bevy_input_to_ui` runs in PreUpdate
  after `bevy_input::InputSystems` and before `UiSet::Actions`. It drains
  `KeyboardInput` (physical `KeyCode` → `Key`; modifiers from
  `Option<Res<ButtonInput<KeyCode>>>`), `TouchInput` (touch pointer alias) and
  left `MouseButtonInput` (at the tracked logical position), enqueues
  `UiEvent`s and calls `Ui::process_events`. Because that is before `Actions`,
  a `Click`/`ValueChanged` emitted by input reaches observers in the same
  `App::update()`; observer Resource changes then reach Bind/Layout/Paint of the
  same frame. `EmbeddedUiPlugin` registers the three input message types and
  `UiPointerState`; add `bevy_input::InputPlugin` to populate
  `ButtonInput<KeyCode>` (needed for Shift+Tab) and to update input resources.
- **Cursor position**: `bevy_input` has no absolute pointer event. The adapter
  deliberately does **not** depend on `bevy_window`; a windowed host calls
  `AppUiExt::set_ui_pointer_position(LogicalPoint)` (recording the position and
  enqueueing a primary-pointer move; `clear_ui_pointer_position` enqueues a
  pointer leave), or sends complete events with `AppUiExt::queue_ui_event`.
  `MouseMotion` is raw physical delta and is not used for the cursor. A mouse
  button message without a tracked position is ignored and recorded as
  `UiBridgeError::PointerPositionUnavailable`. Touch positions are treated as UI
  logical coordinates (host converts if its surface and window logical spaces
  differ).
- **Errors/status**: `UiErrorKind` now also has `Input(InputError)`,
  `Focus(FocusError)`, `Slider(SliderError)`; `UiBridgeError` adds
  `PointerPositionUnavailable`. Queue-full from input/action is recorded in the
  bounded `UiStatus::errors()` as `Runtime(Input/Action(QueueFull))`.
  `process_events`' `Layout` failure is not double-reported (the Layout stage
  reports `LayoutFailed`/`layout_error`); queued events stay for retry.
- **Layout reporting**: `UiSet::Input`'s `ensure_layout` may run layout before
  the Layout stage; `UiFrameState::input_layout_ran` is ORed into
  `RenderStats::layout_ran` by Present so that pass is not lost.
- **Upgrade policy**: Bevy versions are pinned exactly. A bump is a separate
  change: run the core contract tests, then `cargo test -p ebevy_integration`,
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
- **Actions**: `UiAction::{Click, ValueChanged}`; `ActionId` opaque tags; Actions
  stage drains in FIFO order, writes `UiActionMessage` and triggers
  `UiActionEvent` immediately (before user `Update`, so observer state changes
  reach Bind in the same frame); actions enqueued while dispatching stay for the
  next frame; dead targets are purged at `remove_subtree` or reported as
  `StaleAction`. `UiActionEvent`/`UiActionMessage`/`UiErrorKind` no longer
  derive `Eq` (`ValueChanged` carries `f32`); `PartialEq` remains.
- **Not Bevy**: no windowing, no texture upload/GPU path, no `bevy_ui`/`bevy_render`.
  The desktop preview is a headless software snapshot. Bevy on bare metal is
  not attempted or claimed.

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

## Capacity and limits (0003 decision, updated by 0004 and 0005)

- `UiLimits` (public, documented, defaults): `max_nodes = 256`,
  `max_bindings = 64`, `max_events = 32`.
  - Adding nodes beyond `max_nodes` returns `UiError::Tree(TreeError::Capacity)`
    and leaves the existing state untouched.
  - Registering bindings beyond `max_bindings` returns
    `UiError::Binding(BindingError::Capacity)`.
  - `max_events` bounds **both** the input event queue
    (`UiError::Input(InputError::QueueFull { capacity })`) and the semantic
    action queue (`UiError::Action(ActionError::QueueFull { capacity })`).
    0004's fixed `ACTION_QUEUE_CAPACITY = 16` is removed. An action for a
    non-live node is rejected with `TreeError::UnknownNode`; `remove_subtree`
    purges tags and queued actions for the removed subtree. Consecutive pointer
    moves for the same pointer coalesce before the limit check.
  - `max_events = 0` is accepted by construction but means no event/action can
    be queued; the typed `QueueFull { capacity: 0 }` is reported.
- Fixed/non-UiLimits bounds: `DirtyRegions<8>` in `Ui` (merges on overflow, never
  drops a damaged pixel; `DirtyRegions<0>` is a defensive debug assertion only);
  `MAX_REPORTED_ERRORS = 8` in `UiStatus::errors()` (oldest dropped,
  `dropped_errors()` counts); one `UiStatus::layout_error` slot; one pointer
  capture; one focused node.
- Placement decision for the remaining budgets:
  - **draw commands → 0006**: add `max_draw_commands` to `UiLimits`, enforced by
    the render/paint path with a typed error. The current per-region `DrawList`
    is still an unbounded `Vec` (tests measure damage, not command count).
  - **tree depth → 0006**: add `max_depth` and check it in `append_child`;
    currently only node count is bounded.
  - text/glyph cache budgets belong to the text milestone (0008), not v0.
  - action tags are a `Vec` bounded in practice by the node count (one per live
    node); removing a node releases its tag.
- Structural APIs: `Ui::remove_subtree` removes a leaf or a subtree, releases
  bindings targeting any removed node, releases action tags/queued actions for
  it, clears focus/hover/capture/pressed for the removed subtree, and requests a
  full-viewport repaint. `Ui::reparent` moves an existing subtree under another
  parent (cycle and root-cannot-be-child are typed errors), keeps its bindings
  and damages old ∪ new bounds; it does not fall back to a full repaint. `Ui` uses
  `TreeError::RootCannotBeChild` for the root; core users get the same guard from
  `UiTree::append_child`. `Ui::set_visible` hides a subtree and clears any
  interaction state inside it; `Ui::set_disabled` clears interaction state on
  that control.

## Explicitly not claimed

- Not a complete GUI framework: no List, Scroll, TextInput, Toggle, Dropdown,
  Text selection, IME, accessibility, animation, theme switching or docking.
  Button and horizontal Slider are the only interactive controls.
- No CJK text, shaping, BiDi, wrapping or glyph cache. Text is single-line basic
  Latin from `font8x8`.
- **No ancestor/parent clipping in v0.** By contract, damage and paint both clip
  only to the viewport (paint additionally clips to the current damage region via
  the rasterizer clip stack). An overflowing child is painted and damaged at its
  own viewport-clipped bounds; the paint traversal visits descendants even when an
  ancestor does not intersect the damage region. **Hit testing follows paint**:
  the same overflowing interactive child is hit outside its parent's bounds,
  while a point outside the logical viewport is never hit. Ancestor clip,
  rounded clip and scroll clip are later plans (0009 / 0011) and are not
  implemented; when added, hit testing must change with paint/damage.
- No per-subtree incremental layout: an invalidated tree rebuilds its internal
  Taffy mirror and recomputes from the root; damage is limited, layout work is
  not yet demonstrated to be limited. `layout_runs` is a count of passes, not a
  timing measurement. `RenderStats::layout_ran` reports passes run inside that
  present attempt; a layout run by `ensure_layout` before present (hit test /
  focus / Bevy Input stage) is reported via `InputReport::layout_ran` and ORed
  into `RenderStats::layout_ran` by the Bevy adapter (standalone hosts see it in
  the input report).
- No tree-depth limit and no draw-command limit yet; those are 0006. No
  allocation counters, allocation peak, stack use, binary-size or timing
  measurement. The `no_std`/riscv32 checks are compile checks only. Host output
  is not an MCU result.
- **No real windows, GPU upload or hardware input.** `bevy_window`/`bevy_winit`
  are not used; the cursor position is forwarded by the host via
  `set_ui_pointer_position` (or events via `queue_ui_event`); raw `MouseMotion`
  does not drive the cursor; there is no automatic window-focus-loss input
  (a host can call `clear_ui_pointer_position`). No `bevy_winit`, no upload of
  the software frame to a Bevy texture/GPU, no hardware Surface/driver, no
  SPI/DMA/transfer budget, no real ESP32-S3 input peripheral. Bevy is host-only.
- Input scope: no multi-touch gestures, wheel/scroll, inertia, right/middle
  button semantics, text input, IME, explicit tab index, focus traps/groups or
  W3C-grade spatial navigation; directional navigation is the documented gap
  heuristic. Only primary pointer button and one capture at a time are
  interpreted. Touch coordinates are assumed to be in UI logical space (host
  conversion), and scaling is tested only in core (scale 2); the Bevy adapter
  tests run at scale 1.
- `compute_layout`'s only reachable failure today is `LayoutError::NoRoot`; Taffy
  `Engine` errors have no injection seam, so the no-partial-write property is
  enforced by the two-phase pass and tested for `NoRoot`, not by error injection.
- Binding adapter closure projections return owned `String`/`Color`; only the
  Text and Fill properties are bindable. No visibility/size bindings, no general
  reactive graph, no slider-value binding (hosts read/write the slider value via
  the action and `Ui::set_slider_value`/`slider_value`).
- The Bevy adapter is tested through headless `App::update()` with
  `bevy_app`/`bevy_ecs`/`bevy_input` default features off (single-threaded
  executor). A full default-feature `bevy` app (multi-threaded executor, window,
  render plugins) was not built or tested; the non-Send paint/present systems
  rely on Bevy's documented main-thread execution for `NonSend` parameters.

## Verification commands

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p ebevy_widgets --test input
cargo test -p ebevy_widgets --test focus
cargo test -p ebevy_widgets --test slider
cargo test -p ebevy_integration --test input
cargo test -p ebevy_interactive
cargo check -p ebevy_core --no-default-features --target riscv32imac-unknown-none-elf
cargo check -p ebevy_core --target riscv32imac-unknown-none-elf
cargo check -p ebevy_render --target riscv32imac-unknown-none-elf
cargo check -p ebevy_widgets --target riscv32imac-unknown-none-elf
cargo check -p ebevy_shared_view --target riscv32imac-unknown-none-elf
cargo run -p ebevy_dashboard
cargo run -p ebevy_mcu_sim
cargo run -p ebevy_interactive
cargo tree -p ebevy_integration -e normal --depth 1
```

The workspace `justfile` groups these as `just check` (fmt-check, clippy, workspace
tests, `no-std` including `ebevy_shared_view`, and `deps`), `just deps`, `just demo`,
`just mcu-demo` and `just interactive-demo`. The target triple must be installed
for the `no_std` commands (`rustup target add riscv32imac-unknown-none-elf`).
`just check` was run for this status update and passed.

### Test counts (this status update)

- `ebevy_core`: 17 unit.
- `ebevy_render`: 8 unit.
- `ebevy_widgets`: 64 integration (actions 5, bindings 7, builder 5,
  incremental 16, input 14, focus 5, slider 9, split_present 3) + 5 doctests.
- `ebevy_integration`: 52 integration (actions 9, bindings 12, handles 7,
  pipeline 14, shared-view 1, input 9); README doctests are `ignore`.
- `ebevy_shared_view`: 6 integration (dashboard 3, settings 3).
- `ebevy_dashboard`: 1 host parity.
- `ebevy_interactive`: 2 demo + 1 RGB888/RGB565 parity.
- `ebevy_mcu_sim`: 0 (binary demo).
- Doctests: core 1, render 1, widgets 5; ebevy_shared_view has 2 ignored; bevy README doctests are ignored.
