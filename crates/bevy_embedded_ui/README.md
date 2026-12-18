# bevy_embedded_ui

Bevy 0.20.1 adapter for the ebevy embedded UI runtime (plan 0004).

It wires the 0003 `Ui` runtime into a Bevy `App`: the `Ui` tree, layout,
damage, bindings and the software `FrameBuffer` stay in the UI runtime, while
Bevy owns the application ECS, the schedule, resources and the surface
resource. The crate is a thin bridge — no second ECS, no `bevy_ui`, no
`bevy_render`, no per-property UI components.

**Status: 0004 complete for its slice, host-only.** The Bevy layer targets host builds
(`std`); running Bevy on a bare-metal MCU is a 0006+ topic. Shared crates
(`embedded_ui_core`, `embedded_ui_render`, `embedded_ui_widgets`) remain
`no_std + alloc` and do not depend on Bevy.

## Bevy version, features, upgrade policy

- Pinned **Bevy 0.20.1**: `bevy_app = "=0.20.1"` and `bevy_ecs = "=0.20.1"` with
  `default-features = false`. These are the only Bevy crates the adapter
  depends on. `bevy_ui`, `bevy_render`, `bevy_winit`, `wgpu`, `bevy_text`,
  `bevy_sprite`, `bevy_asset`, `bevy_window`, `bevy_input` and `bevy_time` are
  **not** in the dependency graph (input/time adapters belong to 0005; a
  windowed desktop backend is not part of 0004).
- `just deps` checks the normal dependency trees of `bevy_embedded_ui` and the
  shared crates: the shared crates must not contain any Bevy crate, and the
  adapter must not contain `bevy_ui`, `bevy_render`, `bevy_winit`, `wgpu` or
  `naga`.
- Upgrade policy: a Bevy bump is its own change. Run the core contract tests
  first, then this adapter's tests (`cargo test -p bevy_embedded_ui`), then
  `just check`; do not let `Cargo.lock` drift in unrelated changes. The
  adapter uses only `bevy_app` (App/Plugin/schedules/SystemSet) and `bevy_ecs`
  (resources, queries, change detection, observers, messages).

## Quick start

```rust,ignore
use bevy_app::App;
use bevy_embedded_ui::{AppUiExt, EmbeddedUiPlugin};
use embedded_ui_core::LayoutStyle;

#[derive(bevy_ecs::prelude::Resource, Default)]
struct Status {
    temperature: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = App::new();
    app.insert_resource(Status {
        temperature: "25.3 C".into(),
    });
    app.add_plugins(EmbeddedUiPlugin::new(MySurface::new(240, 240)));
    // Non-Send surface instead: EmbeddedUiPlugin::deferred(info) +
    // app.insert_ui_surface(surface)? (see below).

    let mut temp = None;
    app.ui(|ui| {
        ui.root(
            LayoutStyle::column()
                .width_percent(100.0)
                .height_percent(100.0)
                .padding(embedded_ui_core::Edges::all(10.0)),
            |ui| {
                temp = Some(ui.text("--")?);
                Ok(())
            },
        )?;
        Ok(())
    })?;
    let temp = temp.expect("the view built a temperature label");

    app.bind_text_resource::<Status, _>(temp, |s| s.temperature.clone())?;

    app.update(); // build -> bind -> layout -> paint -> present -> ack
    Ok(())
}
```

`App::update()` runs the whole pipeline headlessly; no window is opened.

## Plugin and resources

`EmbeddedUiPlugin` inserts:

| Resource | Kind | Purpose |
| --- | --- | --- |
| `UiRuntime` | `Resource` | newtype around `Ui`: retained tree, layout, damage, bindings, action queue (`Deref`/`DerefMut` to `Ui`) |
| `UiFrameBuffer` | `Resource` | newtype around `FrameBuffer`: software pixel target, physical size/format from `SurfaceInfo` |
| `UiSurface` | **non-send resource** | the display sink (`Surface` has no `Send` bound) |
| `UiBindings` | `Resource` | adapter-owned binding registry (projections + `BindingId`s) |
| `UiStatus` | `Resource` | per-frame present outcome and typed error report |
| `UiFrameState` | private `Resource` | Layout → Paint → Present hand-off |
| `Messages<UiActionMessage>` | `Resource` | buffered semantic actions (`app.add_message` is done by the plugin) |

`Ui` and `FrameBuffer` live in the shared crates, which must not depend on
Bevy, so the adapter cannot implement Bevy's `Resource` for them directly. It
wraps them in `UiRuntime` / `UiFrameBuffer`; both dereference to the shared
type, so `ResMut<UiRuntime>` can call `set_text`, `remove_subtree`, `sync`, ...
and `Res<UiFrameBuffer>` exposes the pixels:

```rust,ignore
fn update(mut ui: ResMut<UiRuntime>, status: Res<UiStatus>) {
    ui.remove_subtree(node).unwrap();          // Ui method through DerefMut
    let _damage = ui.damage();                 // &[PhysicalRect]
    let _ = status.last.as_ref();              // PresentOutcome
}
```

The viewport, scale and pixel format come from the surface's
`SurfaceInfo` (`SurfaceInfo::new(logical_size, scale, format)`). The adapter
uses the runtime's own physical size rounding; `insert_ui_surface` rejects a
surface whose `SurfaceInfo` does not match.

`EmbeddedUiPlugin::new(surface)` takes a `Send` surface and installs it in
`build`. `EmbeddedUiPlugin::with_limits(limits)` overrides the 0003 `UiLimits`
(`max_nodes`, `max_bindings`); the adapter adds no `UiLimits` fields.

### Non-Send surfaces

`embedded_ui_render::Surface` deliberately has **no `Send` bound**. The plugin
never adds one: the surface is stored in the non-send `UiSurface` resource and
the paint/present/fallback systems take `NonSendMut<UiSurface>` (Bevy runs
those systems on the main thread).

- `EmbeddedUiPlugin::new(surface)` is the convenience path for a `Send`
  surface (for example the software snapshot/framebuffer surfaces in the
  examples). The `Send` bound is on this constructor only, never on the core
  `Surface` trait.
- For a `!Send` surface (a raw peripheral handle, an `Rc<RefCell<_>>` recorder
  in a test), use the deferred path:

  ```rust,ignore
  app.add_plugins(EmbeddedUiPlugin::deferred(info)); // info = SurfaceInfo
  app.insert_ui_surface(non_send_surface)?;          // validated, may be !Send
  ```

  Until a surface is installed the deferred plugin uses a placeholder whose
  `begin` returns `SurfaceError::Unavailable`; that is reported through
  `UiStatus` and the damage stays pending, so nothing panics or is silently
  dropped.

## Schedule

The adapter defines one named `UiSet` per stage. It touches two schedules and
adds no assumptions about implicit ordering:

```text
PreUpdate:  UiSet::Input -> UiSet::Actions
Update:     user systems (UiSet::User is an optional label inside Update)
PostUpdate: UiSet::Bind -> UiSet::Layout -> UiSet::Paint -> UiSet::Present -> UiSet::Ack
```

| Set | Schedule | Default systems / meaning |
| --- | --- | --- |
| `Input` | `PreUpdate` | reserved for the 0005 input adapter; no default system |
| `Actions` | `PreUpdate` | prune stale `UiNodeRef`s, then drain the action queue to observers/messages |
| `User` | `Update` | optional label for user systems; plain `Update` systems also run before all PostUpdate stages |
| `Bind` | `PostUpdate` | evaluate bindings of changed sources only |
| `Layout` | `PostUpdate` | `Ui::sync()` — the only layout entry point |
| `Paint` | `PostUpdate` | `Ui::begin_paint()` — begin Surface transaction, paint damage |
| `Present` | `PostUpdate` | `Ui::present_painted()` — flush, end, acknowledge damage on success |
| `Ack` | `PostUpdate` | runs after Present; damage is already acknowledged (or failed) |

The `PostUpdate` sets are explicitly chained (`configure_sets(...).chain()`);
`PreUpdate` chains `Input -> Actions`. User `Update` systems therefore always
take effect before the binding stage of the same `App::update()`. The
acknowledgement itself is done inside `Ui::present_painted` when
`Surface::end` succeeds; `UiSet::Ack` is the ordered stage for systems that
want to observe the committed frame.

`Ui::render` remains the single-call 0003 presenter. The adapter uses its split
form, `begin_paint` + `present_painted`, so Paint and Present are separate
stages; `Ui::render` is literally those two calls in sequence, so the 0003
failure semantics are unchanged: a failed `Surface::begin` happens before any
paint and does not call `abort`; a failed `flush`/`end` calls `abort`; damage is
acknowledged only on a successful `end`.

### Present outcome and surface errors

After every `App::update()`, `Res<UiStatus>` describes the frame:

```rust,ignore
match status.last.as_ref() {
    Some(PresentOutcome::Committed(stats)) => { /* stats.damage, flushed_regions, ... */ }
    Some(PresentOutcome::LayoutFailed) => { /* nothing begun/painted/acked */ }
    Some(PresentOutcome::Failed(error)) => { /* typed UiBridgeError; damage kept */ }
    None => { /* present has not run yet */ }
}
```

`UiStatus::errors()` is a bounded (8 entries, oldest dropped, drops counted in
`dropped_errors()`) log of typed errors: surface failures, binding source
removals, stale bindings, stale actions. `UiStatus::layout_error` holds the
latest layout error and is cleared by a later successful Layout stage. None of
these paths panic. A failed surface frame keeps its damage pending; the next
`App::update()` retries.

## Bindings: `Changed<Resource>` / `Changed<Component>` → 0003 revisions

```rust,ignore
#[derive(Resource)]
struct Dashboard { temperature: String, accent: Color }

// `temp` and `card` are NodeIds returned from the builder closure (or taken
// from a shared-view handle struct).
let text_binding = app.bind_text_resource::<Dashboard, _>(temp, |d| d.temperature.clone())?;
let fill_binding = app.bind_fill_resource::<Dashboard, _>(card, |d| d.accent)?;

// component source on `entity`
let comp_binding =
    app.bind_text_component::<TemperatureLabel, _>(temp, entity, |c| c.0.clone())?;

// spawn an entity that links to a node (non-owning, see Handles below)
let handle_entity = app.spawn_ui_node(temp)?;

app.unbind_ui(text_binding)?; // explicit release
```

How it works:

- Each binding registers through the 0003 table (`Ui::bind_text`/`bind_fill`)
  and gets a `BindingId`. The adapter stores the projection closure and the
  `BindingId`; the UI property value itself lives only in the runtime.
- Registration applies the current source value once through
  `update_text`/`update_fill`; the runtime's value-equality gate still applies,
  so binding a value equal to the widget's current text/fill causes no damage.
- The adapter registers **one generic system per source type** that has
  bindings (deduplicated). Resource systems take `Option<Res<T>>` and return
  immediately unless `Res::is_changed()`; component systems use
  `Query<(Entity, &T), Changed<T>>`. A source that did not change is never
  visited, and bindings of other source types are not scanned.
- Every offered sample has a fresh adapter revision handed to
  `update_text`/`update_fill`. Value equality is still decided by the 0003
  binding (`BindingUpdate::Unchanged` for an equal value under a new revision
  → no invalidation, no damage).
- **ECS change detection is not a layout dependency.** A changed source only
  produces a candidate value. Text goes through `set_text` (paint always;
  layout only when the measured size actually changed); fill goes through
  `set_fill` (paint only, never layout). Nothing marks ancestors or siblings
  dirty.
- A changed resource evaluates all bindings registered against that resource;
  a changed component evaluates only bindings for that `(type, entity)`. Both
  are independent of the total number of bindings.

Failure and lifetime rules (all typed, no panic):

| Situation | Result |
| --- | --- |
| Binding registered without the source (resource absent / entity or component missing) | `Err(UiBridgeError::SourceUnavailable { .. })`; no binding created |
| Source resource/component removed later (including entity despawn) | binding is retired (adapter entry + runtime slot); `SourceRemoved` recorded in `UiStatus.errors`; the widget keeps its last value; no damage |
| Target node removed (`Ui::remove_subtree`) | its runtime bindings are released by 0003; the next time the source changes the adapter sees the stale id, records `StaleBinding`, drops the entry, and never reads/writes through it. `app.unbind_ui` releases both sides explicitly. |
| Binding capacity full (`UiLimits.max_bindings`) | `Err(UiBridgeError::Runtime(UiErrorKind::Binding(BindingError::Capacity(..))))`; existing state untouched |

The adapter allocates a fresh revision counter for offered samples; it is not
a Bevy tick and carries no scheduling semantics.

## Handles and entity lifecycle

`UiNodeRef(pub NodeId)` is a `Component`; `UiHandle` is an alias for it.
`app.spawn_ui_node(node)` spawns an entity that carries the link (and rejects a
stale node id with a typed error). The node id stays generation-checked.

Policy — **the handle is not RAII**:

| Action | Effect on the UI node | Effect on the entity / link |
| --- | --- | --- |
| Despawn an entity carrying `UiNodeRef` | **none**: node, bounds, bindings, damage and surface are untouched (no hidden full-screen repaint) | entity gone |
| Remove `UiNodeRef` from an entity | none | link gone |
| `Ui::remove_subtree(node)` | 0003 semantics: subtree removed, its runtime bindings and action tags released, full-viewport repaint requested (documented, not hidden) | entities with a link into the removed subtree keep their other components; the adapter's Actions-stage cleanup removes stale `UiNodeRef` before any pipeline use; the same cleanup runs again in `UiSet::Ack`, so a node removed by a user `Update` system is pruned by the end of the same frame |
| Use a removed node id directly | typed `TreeError::UnknownNode` / `BindingError::Unknown` | — |

The cleanup system runs in `UiSet::Actions` (before dispatch) and again in
`UiSet::Ack` (after Present); it only visits entities that have `UiNodeRef`
and never mutates the UI tree. A component
binding whose source entity was despawned is retired with `SourceRemoved`; a
binding whose target node was removed is dropped lazily with `StaleBinding` on
the next source change (or immediately with `unbind_ui`).

## Semantic actions

Widgets/core never store closures. The runtime has a bounded action queue
(`ACTION_QUEUE_CAPACITY = 16`), opaque per-node tags (`ActionId`) and the
`UiAction::Click(NodeId)` semantic action:

```rust,ignore
let mut refresh = None;
app.ui(|ui| {
    ui.root(LayoutStyle::column(), |ui| {
        refresh = Some(ui.button_with_action("Refresh", ActionId(1))?);
        Ok(())
    })?;
    Ok(())
})?;
let refresh = refresh.unwrap();

app.add_observer(|event: On<UiActionEvent>, mut clicks: ResMut<ClickCount>| {
    if event.tag == Some(ActionId(1)) {
        clicks.0 += 1;
    }
});
app.add_systems(Update, |mut actions: MessageReader<UiActionMessage>, mut seen: ResMut<Seen>| {
    for action in actions.read() {
        seen.push(*action);
    }
});

// 0004 has no input yet: the host/test enqueues an action explicitly (0005's
// input adapter will do this after hit testing).
app.enqueue_ui_action(UiAction::Click(refresh))?;
app.update(); // Actions stage: drain -> write UiActionMessage -> trigger UiActionEvent
```

- The Actions stage (PreUpdate) drains the queue in FIFO order. Each live
  action is written as a buffered `UiActionMessage` (`MessageReader`) and
  triggered immediately as `UiActionEvent` (`On<UiActionEvent>` observers), so
  an observer can mutate application state before user `Update` systems and
  before the same frame's Bind stage.
- The node's tag (`Ui::set_action` / `UiBuilder::set_action` /
  `UiBuilder::button_with_action`) travels as `tag: Option<ActionId>`.
- A stale node enqueued before removal is purged by `remove_subtree`; if an
  action is drained for a node removed meanwhile (for example an observer
  removed it while earlier actions of the same batch were dispatching), it is
  dropped and recorded as `StaleAction`.
- The queue is bounded: a full queue returns `Err(UiError::Action(
  ActionError::QueueFull { capacity: 16 }))` (mapped to `UiBridgeError` by
  `enqueue_ui_action`). Actions enqueued while dispatching stay for the next
  frame, so a handler cannot cause an unbounded in-frame loop.
- Full input/focus/hit-testing is 0005. 0004 ships the registration, queue,
  dispatch, event/message path and tests; the fixed capacity is interim and
  0005 moves it to `UiLimits.max_events` together with the input queue.

## Declarative plain-Rust builder

`UiBuilder` is a parent-stack builder over `Ui` (no proc macro). It lives in
`embedded_ui_widgets`, so the same view code is used by the Bevy app and by
the desktop/mcu-sim hosts:

```rust,ignore
let mut temperature = None;
let mut button = None;
let root = app.ui(|ui| {
    ui.root(
        LayoutStyle::column().width_percent(100.0).height_percent(100.0).padding(Edges::all(10.0)),
        |ui| {
            ui.heading("Status")?;
            ui.panel(LayoutStyle::column().padding(Edges::all(8.0)), |ui| {
                ui.muted("TEMPERATURE")?;
                temperature = Some(ui.text("25.3 C")?);
                Ok(())
            })?;
            button = Some(ui.button("Refresh")?);
            Ok(())
        },
    )
})?;
```

Methods: `root`, `column`, `row`, `container`, `panel`, `text`, `heading`,
`muted`, `button`, `button_with_action`, `set_action`, `bind_text`, `bind_fill`;
`ui()`/`ui_mut()` reach the runtime for setters. Container methods take a
`LayoutStyle` and a children closure; `column`/`row` force the direction field.
`app.ui(...)` returns whatever the closure returns (for example a struct of
`NodeId`s) and reports failures as typed errors. If a children closure fails,
that node's subtree is removed; if the top-level `app.ui` closure fails and no
root existed before, the created root is removed too — no half-built tree is
left behind.

No UI state is mirrored into ECS components: geometry, styles, invalidation,
damage and binding state stay in `Ui`; `UiNodeRef` is only a small link.

## Shared view and hosts

The shared view lives in `examples/shared-view` (`shared_view::dashboard_view`)
and depends only on `embedded_ui_core` / `embedded_ui_render` /
`embedded_ui_widgets` — no host or Bevy code. Three hosts use the same view:

| Host | Target | Command |
| --- | --- | --- |
| desktop / headless snapshot | `FrameBuffer` RGB888 + `SnapshotSurface`, PPM output | `cargo run -p dashboard` |
| MCU simulator | 240×240 `Rgb565` target (one window per damage region) | `cargo run -p mcu_sim` |
| Bevy headless app | `EmbeddedUiPlugin` + resources, tests | `cargo test -p bevy_embedded_ui` |

`cargo test -p dashboard` runs `tests/host_parity.rs`: the same shared view at
the same viewport/scale in the desktop and MCU hosts must produce identical
logical bounds and damage plans, and the MCU RGB565 pixels must equal the
desktop RGB888 pixels quantized to RGB565 (the legitimate difference is the
pixel format; layout/damage/paint order are the same code).

The shared view returns `NodeId` handles; each host binds its own state source
to those handles (Bevy resources/components in the Bevy test, explicit 0003
`bind_text`/`update_text` revisions in the two standalone hosts). Only
host/binding glue differs; structure, styles and text come from the shared
view.

The mcu-sim host uses an RGB565 surface that flushes one pixel window per
damage region (`begin`/per-region `flush`/`end`, bounded by the 0003 damage set);
transfer-buffer budgets, DMA and real ESP32-S3 parameters are 0006.

## Limits and non-goals

- Runtime limits are the 0003 ones (`max_nodes` 256, `max_bindings` 64,
  `DirtyRegions<8>`); the adapter adds the fixed 16-entry action queue. No
  tree-depth, draw-command, event-queue or memory budget is claimed here
  (0005/0006).
- Not in 0004: input/focus/hit testing (0005), windowing or GPU/`bevy_ui`
  rendering, themes/animation, CJK text, real hardware/DMA (0006).
- Bevy is used only for App/Plugin/Schedule/ECS/resources/observers/messages;
  the UI runtime, layout (Taffy 0.14) and software rasterizer remain ours and
  are identical on every host.
- Tests drive `App::update()` headlessly with `bevy_app`/`bevy_ecs` default
  features off (single-threaded executor). A full default-feature `bevy` app
  (multi-threaded executor, window, render plugins) and texture upload are not
  built or tested; the non-Send Paint/Present systems rely on Bevy's documented
  main-thread execution for `NonSend` parameters.

## Verification

```bash
cargo test -p bevy_embedded_ui
cargo test -p dashboard --test host_parity
just check          # fmt-check + clippy + workspace tests + no_std target checks + deps
just deps           # dependency boundary guard
cargo tree -p bevy_embedded_ui -e normal --depth 1
```

See `docs/STATUS.md` and `docs/plans/0004-bevy-integration.md` for the exact
verified checklist and anything left unchecked.
