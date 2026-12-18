# AGENTS.md

Rules for everyone working in this repository. Read `README.md`,
`docs/PRD.md`, `docs/architecture/README.md`, `docs/plans/README.md`,
`docs/decisions/0001-v0-direction.md` and the accepted design report before
changing architecture.

## Non-negotiables for v0

- The target is an embedded-first GUI runtime in the Bevy ecosystem; it is not
  a game runtime, a second ECS, or a `bevy_ui` replacement.
- `embedded_ui_core` and `embedded_ui_render` are `#![no_std]` + `alloc`.
  `std`, Bevy, `bevy_ui`, `bevy_render`, `wgpu`, threads and OS services must
  not enter their dependency graphs. Use optional features for anything heavier.
- Dependency direction: `embedded_ui_core` ← `embedded_ui_render` ←
  `embedded_ui_widgets` ← `bevy_embedded_ui` (implemented in 0004; host-only std
  crate). Core must keep working without Bevy; only `bevy_embedded_ui` may depend
  on Bevy, and only on the minimal `bevy_app`/`bevy_ecs`/`bevy_input` crates
  pinning 0.20.1 (no `bevy_ui`/`bevy_render`/`bevy_window`/`bevy_winit`/`wgpu`).
  `just deps` guards this boundary.
- The retained UI tree, layout geometry, invalidation, damage, focus and
  binding state belong to the UI runtime. Do not turn every widget property
  into an ECS component; do not create another ECS.
- v0 accepts `alloc`. It does not accept unbounded growth: nodes, depth,
  damage regions, events, action queues, draw lists and caches need an explicit
  limit and a typed error. Never silently drop damage or input. Do not claim
  zero allocation.
- Layout is Taffy 0.14 behind our own style/API, `f32` logical geometry, integer
  physical damage. Do not add a second layout engine or switch to Q24.8 without
  a recorded decision and measurements.
- Text in v0 is single-line ASCII bitmap text; do not quietly add a text-shaping
  or CJK dependency as part of another change.
- Damage is acknowledged only by a successful surface commit. A failed
  `flush`/`end` must leave damage pending for retry. `needs_redraw` is content
  loss (query does not consume it); `Persistence::Transient` means full repaint.
- `unsafe` is forbidden in the crates unless a new decision documents the proof
  obligation and the reason. `#![forbid(unsafe_code)]` is the default.

## Changes and evidence

1. Read the affected code and tests first. State which milestone (`0001`–`0006`)
   the change belongs to and what its exit condition is.
2. Keep the smallest complete change. Add or update tests for behaviour and
   failure paths. If a milestone claim is not tested, mark it as not verified.
3. Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace`, and the `no_std` target check (`just check` once
   the local toolchain has `riscv32imac-unknown-none-elf`).
4. Every crate has a root `README.md` that explains capability, core design and
   a working example. The crate root includes it with
   `#![doc = include_str!("../README.md")]`. Update it with public behaviour.
5. Comments and rustdoc explain facts the code cannot show (units, ownership,
   ordering, failure, allocation). They must not require a separate document
   to be understood; do not cite report section numbers from code.
6. Update `docs/STATUS.md` when a milestone's state changes. Do not turn a plan
   into a claim without tests or measurements. Host results do not prove MCU
   results.

## Current milestone state

`0001`–`0005` are complete for their defined slices (see `docs/STATUS.md` for the
exact boundary, unverified items and the recorded placement of the remaining
budgets); `0006` (embedding hardening/hardware) is not implemented.
`bevy_embedded_ui` is a host-only std crate and Bevy has not run on an MCU.
`UiSet::Input` now hosts the `bevy_input` adapter; the cursor position is
forwarded by the host (`set_ui_pointer_position` / `queue_ui_event`) because the
adapter does not depend on `bevy_window`. Input/focus state lives in `Ui`
(`input`/`focus` modules, no second ECS); there is still no CJK/IME, gesture,
multi-touch, explicit tab index, accessibility or real-hardware input. The
accepted design report is the source for the six contracts and the full roadmap;
this file only restates the constraints an agent must not break.
