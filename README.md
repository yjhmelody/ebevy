# ebevy

**Bevy Embedded UI** — an embedded-first, resource-efficient GUI runtime for the Bevy ecosystem.

> `ebevy` is the working repository name. The product name used in the design is **Bevy Embedded UI**.

**Status: 0001–0004 complete for their defined slices; 0005–0006 not started (2026-12-18).**
The runtime slice exists: retained tree, Taffy layout adapter, bounded damage tracking,
software rendering, the Surface contract, a small Text/Button/Panel runtime with
incremental damage, revision bindings, structural mutation and commit/retry tests.
0004 adds the host-only `bevy_embedded_ui` layer (Bevy 0.20.1 plugin, named
SystemSet schedule, `Changed<Resource>`/`Changed<Component>` bindings, plain-Rust
builder, `UiNodeRef` handles and a semantic action queue → observer/message path),
plus a shared dashboard view rendered by a desktop snapshot host and a 240×240
RGB565 MCU simulator. Input/focus interaction (0005), hardware/DMA and budgets
(0006) are not implemented yet. See [docs/STATUS.md](docs/STATUS.md) for the exact
boundary and the explicit limits (for example, v0 has no ancestor clipping:
overflowing children are painted and damaged at their own bounds).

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
- [Decision record 0001](docs/decisions/0001-v0-direction.md) — the five decisions above, with their consequences.
- [Decision record 0002](docs/decisions/0002-bevy-ui-boundary.md) — why `bevy_ui` is not the default cross-target backend; what Bevy pieces we reuse instead.

## Workspace

```text
crates/
  embedded_ui_core/      # implemented: tree, layout, invalidation, bounded damage
  embedded_ui_render/    # implemented: DrawCommand, software raster, FrameBuffer, Surface trait
  embedded_ui_widgets/   # implemented: Ui runtime, widgets, builder, bindings, actions
  bevy_embedded_ui/      # implemented (0004, host-only): Bevy plugin / schedule / bindings / handles
examples/
  shared-view/           # implemented: host-independent dashboard view (builder only)
  dashboard/             # implemented: 320x240 desktop headless snapshot (RGB888 -> PPM)
  mcu-sim/               # implemented: 240x240 RGB565 MCU simulator host
```

Dependency direction: `embedded_ui_core ← embedded_ui_render ← embedded_ui_widgets ←
bevy_embedded_ui`. The shared crates are `no_std + alloc` and Bevy-free; the Bevy layer is a
host-only `std` crate pinned to **Bevy 0.20.1** with only `bevy_app`/`bevy_ecs`
(`default-features = false`) — no `bevy_ui`, `bevy_render`, `bevy_winit` or `wgpu`.
`just deps` checks that boundary with `cargo tree`.

## Try it

```bash
cargo test --workspace
cargo run -p dashboard      # desktop headless snapshot: 320x240 RGB888 -> target/ebevy/dashboard/*.ppm
cargo run -p mcu_sim        # MCU simulator: 240x240 RGB565 -> target/ebevy/mcu-sim/*.ppm + *.rgb565
cargo test -p dashboard --test host_parity   # desktop vs mcu-sim parity
cargo test -p bevy_embedded_ui               # headless Bevy plugin/binding/handle/action tests
just check                  # fmt-check + clippy + workspace tests + no_std checks + deps
```

The dashboard example writes `target/ebevy/dashboard/dashboard-initial.ppm` and
`dashboard-updated.ppm`, and prints how many damage regions a text update produced and
whether layout ran. A same-size text change is paint-only; a panel fill change is
paint-only; a status text with a different measured width triggers layout and damages
old/new bounds.

![320x240 headless dashboard rendered by the software rasterizer](docs/assets/dashboard-initial.png)

The same shared view at 240×240 on the RGB565 MCU simulator:

![240x240 RGB565 mcu-sim snapshot of the shared dashboard](docs/assets/mcu-sim-initial.png)

The examples write PPM (and raw RGB565 for mcu-sim); the PNGs above are converted copies
of the initial frames kept in the repository as visual references.

## Shared view and hosts (0004)

`shared_view::dashboard_view` is built only through the plain-Rust `UiBuilder` and returns
the `NodeId`s of every interesting node. It has no host or Bevy dependency. The three
hosts differ only in target/surface, how they bind state and how they display:

- **desktop** (`dashboard`): RGB888 `FrameBuffer` + `SnapshotSurface` (copies committed
  `PixelWindow` rows into a display snapshot), 0003 revision bindings, PPM output;
- **MCU simulator** (`mcu_sim`): 240×240 RGB565 `FrameBuffer` + `Rgb565Surface` (partial
  window flushes into a simulated LCD), same view and revision bindings, PPM + raw RGB565;
- **headless Bevy** (`bevy_embedded_ui` tests): the same `dashboard_view` through
  `app.ui(...)` + `bind_text_resource`/`bind_fill_resource`, with an action observer that
  mutates a Resource and triggers a local redraw in the same `App::update()`.

`examples/dashboard/tests/host_parity.rs` compares desktop and mcu-sim at the same
240×240/scale-1 viewport: logical bounds, damage plans and flush regions are identical;
RGB565 pixels equal the RGB888 pixels quantized to 5-6-5 (the pixel-format difference is
the only legitimate one). Full transfer-buffer/DMA budgets and ESP32-S3 parameters are
0006.

## Verification

Workspace tests include:

- `crates/embedded_ui_widgets/tests/` — incremental runtime (16), revision bindings (7),
  builder (5), action queue/tags (5), two-phase present (3). Covers initial full frame,
  local text update, paint-only fill update, text-measure relayout damage (old ∪ new bounds
  plus sibling movement), failed flush/end retry, content-loss full repaint, transient
  persistence, capacity errors, same-value no-ops, structural add/remove/reparent pixels,
  overflow children under the v0 clip rule, `DirtyRegions<8>` overflow through `Ui::render`,
  typed layout failure, builder rollback, action queue/stale purge, and the split
  `begin_paint`/`present_painted` semantics.
- `crates/bevy_embedded_ui/tests/` — headless `App::update()` pipeline and schedule order
  (14), bindings (12), handles/lifecycle (7), actions (9), shared view via Bevy (1).
  Covers build → layout → paint → present → ack, fill/text/same-value resource changes,
  component bindings, source removal, stale binding/action reports, non-Send surface
  install, surface failure retry, content loss/transient, typed errors, bounded error
  log, handle despawn/removal and shared-view action → observer → local redraw.
- `examples/shared-view/tests/view.rs` (3) and `examples/dashboard/tests/host_parity.rs`
  (1).

`just check` runs formatting, Clippy, all workspace tests, the `no_std` target checks
(`riscv32imac-unknown-none-elf` for the shared crates and `shared_view`; the Bevy layer is
host-only and not checked for that target) and `just deps` (dependency boundary guard).
Host test results do not prove MCU results; the riscv32 checks are compile checks only.

## License

Not decided yet.
