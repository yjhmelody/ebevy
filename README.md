# ebevy

**Bevy Embedded UI** — an embedded-first, resource-efficient GUI runtime for the Bevy ecosystem.

> `ebevy` is the working repository name. The product name used in the design is **Bevy Embedded UI**.

**Status: 0001–0005 complete for their defined slices; 0006 not started (2026-12-18).**
The runtime slice exists: retained tree, Taffy layout adapter, bounded damage tracking,
software rendering, the Surface contract, a small Text/Button/Panel runtime with
incremental damage, revision bindings, structural mutation and commit/retry tests.
0004 adds the host-only `ebevy_integration` layer (Bevy 0.20.1 plugin, named
SystemSet schedule, `Changed<Resource>`/`Changed<Component>` bindings, plain-Rust
builder, `UiNodeRef` handles and a semantic action queue → observer/message path),
plus a shared dashboard view rendered by a desktop snapshot host and a 240×240
RGB565 MCU simulator. 0005 adds input, focus and interaction: normalized `UiEvent`s
with a bounded queue (`UiLimits::max_events`), `ensure_layout` before hit testing,
pointer capture, Tab/Shift+Tab/arrow focus navigation, Enter/Space activation,
`Click`/`ValueChanged` actions, Button visual states and a horizontal Slider, the
`bevy_input` adapter in `UiSet::Input`, a 21-step headless settings demo
(`examples/ebevy_interactive`) and a headless Bevy interactive test suite. Hardware/DMA
and budgets (0006) are not implemented yet. See [docs/STATUS.md](docs/STATUS.md)
for the exact boundary and explicit limits (for example, v0 has no ancestor
clipping: overflowing children are painted, damaged and hit at their own bounds;
no CJK/IME, gestures, multi-touch, explicit tab index, accessibility or real
hardware input; the Bevy cursor position is forwarded by the host).

## What it is

- A `no_std + alloc` UI runtime for MCU, RTOS and Embedded Linux targets: retained widget tree, bindings, Taffy-based layout, dirty tracking, input/focus, software rasterization and a small Surface contract.
- A thin, optional Bevy layer that keeps Bevy ECS, App, Plugin, Schedule and Input as the application foundation.
- One UI definition should target both a desktop preview and an embedded display without maintaining two UI semantics.

It is **not** a new ECS, not a full portable game runtime, and not a `bevy_ui` replacement for desktop. See the report for the full boundary.

## Accepted v0 decisions

Accepted 2026-12-18 (details: [decision record 0001](docs/decisions/0001-v0-direction.md)):

1. A standalone retained `UiTree` owned by the UI runtime; Bevy ECS stays the application-level ECS. No fork of mirui.
2. `no_std + alloc`; Taffy 0.14 (`f32`) for layout, converted to integer pixel rectangles at the paint boundary. No zero-allocation or Q24.8 promise in v0.
3. The desktop preview uses the same software renderer as the embedded path (headless snapshot first). No `bevy_ui` implementation of the toolkit in v0.
4. First hardware target: ESP32-S3. Host-side simulation precedes real-board validation.
5. ASCII bitmap text in v0. Chinese text, shaping and IME are a separate later milestone.

## Start here

- [PRD](docs/PRD.md) — product positioning, users, v0 goals, functional/non-functional requirements, acceptance.
- [Architecture](docs/architecture/README.md) — six contracts, ownership, Bevy boundary, rendering/memory/text rules.
- [Plans](docs/plans/README.md) — dependency-ordered milestones 0001–0006, then the 0007–0019 post-v0 plans.
- [vut / mirui research and design report](docs/research/bevy-embedded-ui-research-and-design.md) — the background evidence, trade-offs and source decisions.
- [mirui capability parity matrix](docs/research/mirui-capability-parity.md) — the long-term capability target mapped to post-v0 plans 0008–0019.
- [mirui 0.62 architecture gap assessment](docs/research/mirui-0.62-architecture-gap-analysis.md) — module-level/contract gaps (View/Style/Dirty, Renderer/Surface, reactive state, app layer) and decisions needed before 0009/0011/0014/0016.
- [Decision record 0001](docs/decisions/0001-v0-direction.md) — the five decisions above, with their consequences.
- [Decision record 0002](docs/decisions/0002-bevy-ui-boundary.md) — why `bevy_ui` is not the default cross-target backend; what Bevy pieces we reuse instead.

## Workspace

```text
crates/
  ebevy_core/      # implemented: tree, layout, invalidation, bounded damage
  ebevy_render/    # implemented: DrawCommand, software raster, FrameBuffer, Surface trait
  ebevy_widgets/   # implemented: Ui runtime, widgets/slider, builder, bindings, actions, input/focus
  ebevy_integration/      # implemented (0004-0005, host-only): Bevy plugin / schedule / bindings / handles / bevy_input adapter
examples/
  ebevy_shared_view/     # implemented: host-independent dashboard + settings views (builder only)
  ebevy_dashboard/       # implemented: 320x240 desktop headless snapshot (RGB888 -> PPM)
  ebevy_mcu_sim/         # implemented: 240x240 RGB565 MCU simulator host
  ebevy_interactive/     # implemented (0005): headless scripted settings demo (PPM snapshots + stats)
```

Dependency direction: `ebevy_core ← ebevy_render ← ebevy_widgets ←
ebevy_integration`. The shared crates are `no_std + alloc` and Bevy-free; the Bevy layer is a
host-only `std` crate pinned to **Bevy 0.20.1** with only `bevy_app`/`bevy_ecs`/`bevy_input`
(`default-features = false`; `bevy_input` features `keyboard`/`mouse`/`touch`) — no `bevy_ui`,
`bevy_render`, `bevy_window`, `bevy_winit` or `wgpu`. `bevy_math` is a dev-dependency only.
`just deps` checks that boundary with `cargo tree`.

## Try it

```bash
cargo test --workspace
cargo run -p ebevy_dashboard      # desktop headless snapshot: 320x240 RGB888 -> target/ebevy/dashboard/*.ppm
cargo run -p ebevy_mcu_sim        # MCU simulator: 240x240 RGB565 -> target/ebevy/mcu-sim/*.ppm + *.rgb565
cargo run -p ebevy_interactive    # 0005 headless settings demo: 21 scripted steps + PPM snapshots + stats
cargo test -p ebevy_dashboard --test host_parity   # desktop vs mcu-sim parity
cargo test -p ebevy_integration               # headless Bevy plugin/binding/handle/action/input tests
cargo test -p ebevy_interactive                    # 21-step demo assertions + RGB888/RGB565 parity
just check                  # fmt-check + clippy + workspace tests + no_std checks + deps
just interactive-demo       # same as `cargo run -p ebevy_interactive`
```

The dashboard example writes `target/ebevy/dashboard/dashboard-initial.ppm` and
`dashboard-updated.ppm`, and prints how many damage regions a text update produced and
whether layout ran. A same-size text change is paint-only; a panel fill change is
paint-only; a status text with a different measured width triggers layout and damages
old/new bounds.

`cargo run -p ebevy_interactive` (`just interactive-demo`) writes
`target/ebevy/interactive/interactive-{initial,applied,dragged,idle}.ppm` and prints one
line per scripted step (21 steps): actions, damage rectangles, flushed region count/bytes,
`layout_ran`, total layout runs and focus/hover/capture/volume/status. After the first full
frame every step damages only the controls/text that changed (slider moves damage the slider
and its `%` label; the disabled Lock click is a no-op; the idle frame has no damage and no
Surface calls). No window is opened.

![320x240 headless dashboard rendered by the software rasterizer](docs/assets/dashboard-initial.png)

The same shared view at 240×240 on the RGB565 MCU simulator:

![240x240 RGB565 mcu-sim snapshot of the shared dashboard](docs/assets/mcu-sim-initial.png)

The examples write PPM (and raw RGB565 for mcu-sim); the PNGs above are converted copies
of the initial frames kept in the repository as visual references.

## Shared view and hosts (0004)

`ebevy_shared_view::dashboard_view` is built only through the plain-Rust `UiBuilder` and returns
the `NodeId`s of every interesting node. It has no host or Bevy dependency. The three
hosts differ only in target/surface, how they bind state and how they display:

- **desktop** (`ebevy_dashboard`): RGB888 `FrameBuffer` + `SnapshotSurface` (copies committed
  `PixelWindow` rows into a display snapshot), 0003 revision bindings, PPM output;
- **MCU simulator** (`ebevy_mcu_sim`): 240×240 RGB565 `FrameBuffer` + `Rgb565Surface` (partial
  window flushes into a simulated LCD), same view and revision bindings, PPM + raw RGB565;
- **headless Bevy** (`ebevy_integration` tests): the same `dashboard_view` through
  `app.ui(...)` + `bind_text_resource`/`bind_fill_resource`, with an action observer that
  mutates a Resource and triggers a local redraw in the same `App::update()`.

`examples/ebevy_dashboard/tests/host_parity.rs` compares desktop and mcu-sim at the same
240×240/scale-1 viewport: logical bounds, damage plans and flush regions are identical;
RGB565 pixels equal the RGB888 pixels quantized to 5-6-5 (the pixel-format difference is
the only legitimate one). Full transfer-buffer/DMA budgets and ESP32-S3 parameters are
0006.

## Input, focus and interaction (0005)

- **Events/queue**: `UiEvent` (pointer move/down/up/cancel/leave, touch aliases, key
  down/up) in logical `LogicalPoint` coordinates; `UiLimits::max_events` (default 32) bounds
  both the input event queue and the action queue. Consecutive pointer moves for the same
  pointer coalesce; press/release order never changes; overflow is
  `InputError::QueueFull`/`ActionError::QueueFull`. External hosts use `enqueue_event` /
  `process_events` / `dispatch_event`; the runtime never polls a window or reads a clock.
- **Hit testing**: `ensure_layout` runs first; a layout failure consumes no event and
  dispatches nothing (events stay queued for retry). Hit testing matches v0 paint: visible
  chain only, topmost = reverse paint order, only Button/Slider are candidates (a disabled
  one absorbs the press without state change), non-interactive descendants route to the
  nearest interactive ancestor, and—because v0 has no ancestor clip—an overflowing child is
  hit at its own viewport-clipped bounds. Points outside the logical viewport always miss.
- **Pointer capture**: one primary-button capture per `PointerId`. A Button clicks only when
  released inside itself; release outside, `PointerLeave`, `PointerCancel`, hiding,
  disabling or deleting the node cancels without a click. Slider drags continue outside and
  clamp to range. Hover is the topmost enabled control under the last un-captured move.
- **Focus/keyboard**: focusable = visible, enabled Button/Slider; tab order = tree pre-order
  (no explicit tab index in v0); Tab/Shift+Tab wrap, arrows use a gap heuristic over cached
  bounds, a focused Slider consumes Left/Right to step, Enter/Space activate a focused
  Button, Escape clears focus. Deleting/hiding/disabling a focused node clears focus to
  `None` (next Tab starts at the first, Shift+Tab at the last). Focus ring and button
  hover/pressed/disabled visuals are paint-only and damage only the affected nodes.
- **Controls/actions**: `UiAction::{Click, ValueChanged}` through the 0004 observer/message
  path; horizontal Slider (`SliderSpec { min, max, value, step }`) with click/drag,
  keyboard step, bounds, disabled, `ValueChanged` only on real changes, and local
  damage/flush (the slider plus any bound label the host updates, never the full screen).
  `set_slider_value` is a clamped/snapped programmatic write without an action.
- **Bevy**: `bevy_input` 0.20.1 (`keyboard`/`mouse`/`touch`, no default features) messages
  are adapted in `UiSet::Input`, after `bevy_input::InputSystems` and before `Actions`:
  `KeyboardInput`, `TouchInput`, left `MouseButtonInput`. Because `bevy_input` has no
  absolute cursor event and the adapter does not depend on `bevy_window`, a windowed host
  forwards the logical cursor with `AppUiExt::set_ui_pointer_position` (or sends complete
  events with `queue_ui_event`); `clear_ui_pointer_position` sends a pointer leave. A mouse
  button without a tracked position is ignored and recorded as
  `PointerPositionUnavailable`. `UiPointerState` caches the host cursor; `just deps` keeps
  the adapter free of `bevy_ui`/`bevy_render`/`bevy_window`/`bevy_winit`/`wgpu`.
- **Examples/tests**: `ebevy_shared_view::settings_view` (Apply/Reset/disabled Lock + volume
  Slider + value/status text) is driven by `examples/ebevy_interactive` (`run_demo`, 21 steps,
  PPM snapshots, per-step damage/flush/layout/focus stats). `tests/parity.rs` runs the same
  script on RGB888 desktop and RGB565 mcu-sim at 240×240 (bounds, actions, damage/flush
  plans, layout flags, input state and quantized pixels agree). `ebevy_integration/tests/
  input.rs` runs the headless Bevy pointer/keyboard/touch flow.

Not claimed in 0005: CJK/IME/text input, gestures, multi-touch, wheel/inertia, explicit
tab index, accessibility, animation, windowed `bevy_winit` integration, real hardware
input, or ancestor/scroll clipping. See [STATUS](docs/STATUS.md) for the full list.

## Verification

Workspace tests include:

- `crates/ebevy_widgets/tests/` — incremental runtime (16), revision bindings (7),
  builder (5), action queue/tags (5), two-phase present (3), input/hit-test/capture (14),
  focus/keyboard (5), slider/button visuals (8). Covers initial full frame, local text
  update, paint-only fill update, text-measure relayout damage (old ∪ new bounds plus
  sibling movement), failed flush/end retry, content-loss full repaint, transient
  persistence, capacity errors, same-value no-ops, structural add/remove/reparent pixels,
  overflow children under the v0 clip rule, `DirtyRegions<8>` overflow through `Ui::render`,
  typed layout failure, builder rollback, action queue/stale purge, split present, click
  hit/miss, capture pairing/cancel, disabled, deletion/hide fallback, ensure-layout-before-hit
  and layout-failure retry, queue bounds/coalescing, scale-2 logical coordinates, Tab/
  Shift+Tab/arrow navigation, Enter/Space, paint-only focus ring and button states, Slider
  drag/keyboard/bounds/disabled/ValueChanged/local damage.
- `crates/ebevy_integration/tests/` — headless `App::update()` pipeline and schedule order
  (14), bindings (12), handles/lifecycle (7), actions (9), shared view via Bevy (1),
  headless input/focus/slider (8). Covers build → layout → paint → present → ack,
  fill/text/same-value resource changes, component bindings, source removal, stale
  binding/action reports, non-Send surface install, surface failure retry, content
  loss/transient, typed errors, bounded error log, handle despawn/removal and shared-view
  action → observer → local redraw, plus mouse/keyboard/touch → `UiSet::Input` → Actions →
  observer → binding local redraw, InputPlugin Shift+Tab, layout failure + queued-event
  retry, queue-full `UiStatus` errors and missing-pointer-position reporting.
- `examples/ebevy_shared_view/tests/view.rs` (3), `examples/ebevy_shared_view/tests/settings.rs` (3),
  `examples/ebevy_dashboard/tests/host_parity.rs` (1), `examples/ebevy_interactive/tests/demo.rs` (2)
  and `examples/ebevy_interactive/tests/parity.rs` (1).

`just check` runs formatting, Clippy, all workspace tests, the `no_std` target checks
(`riscv32imac-unknown-none-elf` for the shared crates and `ebevy_shared_view`; the Bevy layer is
host-only and not checked for that target) and `just deps` (dependency boundary guard).
Host test results do not prove MCU results; the riscv32 checks are compile checks only.

## License

Not decided yet.
