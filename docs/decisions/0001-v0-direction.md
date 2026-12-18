# 0001 · v0 direction and constraints

- **Status:** Accepted
- **Date:** 2026-12-18
- **Source:** [Bevy Embedded UI research and design report](../research/bevy-embedded-ui-research-and-design.md), §5–§9

## Context

`vut` shows the Bevy-native authoring experience but its real UI runtime sits on Bevy's full UI/render stack; its `no_std` core is a solver library and an unwired headless layout helper. `mirui` proves the embedded runtime path end-to-end but owns a second ECS and a 344k-line ecosystem. The project needs the Bevy application model without depending on `bevy_ui`/`bevy_render` on the device.

## Decisions

### D1 — Standalone retained UiTree; Bevy owns the application world

The UI runtime owns the widget tree, layout styles, computed geometry, invalidation flags, damage regions, bindings and focus state. Bevy ECS remains the only ECS and owns application state; Bevy Plugin/Schedule/Input/Observer are used at the boundary through a thin handle.

- We do **not** turn every widget property into an ECS Component.
- We do **not** implement a second ECS or fork mirui.
- An ECS `UiHandle(NodeId)`-style link is allowed; it must not duplicate node state.

### D2 — `no_std + alloc`, Taffy 0.14, `f32` layout → integer pixels

The core builds as `#![no_std]` with `alloc`, without `std`, Bevy, `wgpu` or `bevy_ui`. Layout uses Taffy 0.14 (the same minor line as Bevy 0.20.1) behind our own style contract. Layout geometry is `f32`; it becomes integer rectangles at the paint/damage boundary.

- v0 makes **no** zero-allocation promise.
- v0 does **not** use Q24.8 end-to-end. Reconsider only after measurement on the target.
- Explicit limits (nodes, tree depth, dirty regions, events, draw commands, bindings, text cache) are required; overflow is a typed error and never silently drops damage.

### D3 — Software renderer first; desktop preview shares it

v0 renders in software to a pixel buffer and presents through a small Surface contract. Desktop preview is a headless snapshot or an upload of that same result (for example a Bevy texture) — not a separate `bevy_ui` UI.

- `bevy_ui`/`bevy_render` are not dependencies of the embedded path.
- A GPU or desktop-specific backend can be added later only if the shared UI semantics stay intact.

### D4 — First hardware target: ESP32-S3

0006 uses host-side simulation with ESP32-S3-class parameters (RGB565, limited transfer buffer, SPI window update). Real-board validation is a separate gate and is not implied by host tests.

### D5 — ASCII bitmap text in v0

v0 ships single-line ASCII bitmap text to establish the text measurement/raster area and its failure paths. Chinese text, shaping, BiDi, IME and glyph cache budgets are a separate text milestone.

## Consequences

- The six contracts in report §5.4 (Widget Tree, Reactive Binding, Layout, Dirty Tracking, Renderer, Surface) are the architectural starting point.
- Iteration order is 0001 (contract feasibility), 0002 (CPU vertical slice), 0003 (incremental path — the core value proof), 0004 (Bevy integration + declarative API), 0005 (input/focus), 0006 (embedding hardening + first board).
- If any of these assumptions fails on measurement, record a new decision that revisits the specific point rather than silently relaxing the constraint.
