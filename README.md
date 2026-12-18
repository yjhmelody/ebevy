# ebevy

**Bevy Embedded UI** — an embedded-first, resource-efficient GUI runtime for the Bevy ecosystem.

> `ebevy` is the working repository name. The product name used in the design is **Bevy Embedded UI**.

**Status: 0001–0003 complete for their defined slices; 0004–0006 not started (2026-12-18).**
The first vertical slice exists: retained tree, Taffy layout adapter, bounded damage
tracking, software rendering, the Surface contract, and a small Text/Button/Panel
runtime with incremental damage, revision bindings, structural mutation, and
commit/retry tests. Bevy integration, input/focus and hardware are not implemented
yet. See [docs/STATUS.md](docs/STATUS.md) for the exact boundary and the explicit
limits (for example, v0 has no ancestor clipping: overflowing children are painted
and damaged at their own bounds).

## What it is

- A `no_std + alloc` UI runtime for MCU, RTOS and Embedded Linux targets: retained widget tree, bindings, Taffy-based layout, dirty tracking, input/focus, software rasterization and a small Surface contract.
- A thin, optional Bevy layer that keeps Bevy ECS, App, Plugin, Schedule and Input as the application foundation.
- One UI definition should target both a desktop preview and an embedded display without maintaining two UI semantics.

It is **not** a new ECS, not a full portable game runtime, and not a `bevy_ui` replacement for desktop. See the report for the full boundary.

## Accepted v0 decisions

Accepted 2026-12-18 (details: [decision record 0001](docs/decisions/0001-v0-direction.md)):

1. A standalone retained `UiTree` owned by the UI runtime; Bevy ECS stays the application-level ECS. No fork of mirui.
2. `no_std + alloc`; Taffy 0.14 (`f32`) for layout, converted to integer pixel rectangles at the paint boundary. No zero-allocation or Q24.8 promise in v0.
3. The desktop preview uses the same software renderer as the embedded path (headless snapshot / Bevy texture first). No `bevy_ui` implementation of the toolkit in v0.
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

The report recommends starting with four crates and only splitting further when a second real implementation exists:

```text
crates/
  embedded_ui_core/      # implemented: tree, layout, invalidation, bounded damage
  embedded_ui_render/    # implemented: DrawCommand, software raster, FrameBuffer, Surface trait
  embedded_ui_widgets/   # implemented: Text / Button / Container, Ui builder + incremental present
  bevy_embedded_ui/      # not created yet (0004): Bevy Plugin / schedule bridge / input adapter
examples/
  dashboard/             # implemented: 320x240 headless dashboard -> PPM snapshots
```

`bevy_embedded_ui` and the shared desktop/mcu-sim example hosts are next (0004–0006).
The four-crate split above is still the intended shape; new crates appear only
when a real dependency boundary is implemented.

## Try it

```bash
cargo test --workspace
cargo run -p dashboard
```

The dashboard example writes `target/ebevy/dashboard/dashboard-initial.ppm` and
`dashboard-updated.ppm`, and prints how many damage regions a text update
produced and whether layout ran. A same-size text change is paint-only; a status
text with a different measured width triggers layout and damages old/new bounds.

![320x240 headless dashboard rendered by the software rasterizer](docs/assets/dashboard-initial.png)

The example writes PPM; the PNG above is a converted copy of the initial frame
kept in the repository as a visual reference.

## Verification

The incremental tests are in
`crates/embedded_ui_widgets/tests/incremental.rs`: initial full frame, local
text update, paint-only fill update, text-measure relayout damage (old ∪ new
bounds plus sibling movement), failed flush/end retry, content-loss full repaint,
transient persistence, explicit node-capacity errors, same-value no-ops,
structural add/remove/reparent pixels, overflow children under the v0 clip rule,
`DirtyRegions<8>` overflow through `Ui::render`, and typed layout failure.
`crates/embedded_ui_widgets/tests/bindings.rs` covers the revision bindings.
`just check` runs formatting, Clippy, tests and the `no_std` target checks
(`riscv32imac-unknown-none-elf`).

## License

Not decided yet.
