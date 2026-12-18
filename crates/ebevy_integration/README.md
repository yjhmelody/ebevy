# ebevy_integration

Bevy 0.20.1 adapter for the ebevy embedded UI runtime (plans 0004 and 0005).

It wires the 0003 `Ui` runtime into a Bevy `App`: the `Ui` tree, layout,
damage, bindings and the software `FrameBuffer` stay in the UI runtime, while
Bevy owns the application ECS, the schedule, resources and the surface
resource. The crate is a thin bridge — no second ECS, no `bevy_ui`, no
`bevy_render`, no per-property UI components.

**Status: 0004 and 0005 complete for their slices, host-only.** The Bevy layer targets host builds
(`std`); running Bevy on a bare-metal MCU is a 0006+ topic. Shared crates
(`ebevy_core`, `ebevy_render`, `ebevy_widgets`) remain
`no_std + alloc` and do not depend on Bevy.

## Bevy version, features, upgrade policy

- Pinned **Bevy 0.20.1**: `bevy_app = "=0.20.1"`, `bevy_ecs = "=0.20.1"`,
  `bevy_input = "=0.20.1"` (features `keyboard`, `mouse`, `touch`) and
  `bevy_platform = "=0.20.1"` (features `alloc`; its `collections::{HashMap,
  HashSet}` back the adapter registries), all with `default-features = false`.
  `bevy_input` brings its small `bevy_math`/`bevy_platform`/`bevy_utils`
  dependencies; `bevy_math` is also a dev-dependency (tests build `Vec2`).
  `bevy_ui`, `bevy_render`, `bevy_ui_render`, `bevy_winit`, `wgpu`, `naga`,
  `bevy_text`, `bevy_sprite`, `bevy_asset`, `bevy_window`, `bevy_reflect` and
  `bevy_time` are **not** in the dependency graph. A windowed desktop backend
  is not part of 0004/0005; the cursor position is forwarded by the host (see
  "Input adapter" below).
- `just deps` checks the normal dependency trees of `ebevy_integration` and the
  shared crates: the shared crates must not contain any Bevy crate, and the
  adapter must not contain `bevy_ui`, `bevy_ui_render`, `bevy_render`,
  `bevy_winit`, `wgpu`, `naga` or the other desktop-only Bevy stacks.
- Upgrade policy: a Bevy bump is its own change. Run the core contract tests
  first, then this adapter's tests (`cargo test -p ebevy_integration`), then
  `just check`; do not let `Cargo.lock` drift in unrelated changes. The
  adapter uses only `bevy_app` (App/Plugin/schedules/SystemSet), `bevy_ecs`
  (resources, queries, change detection, observers, messages) and `bevy_input`
  (input messages, `ButtonInput<KeyCode>`).

## Quick start

```rust,ignore
use bevy_app::App;
use ebevy_integration::{AppUiExt, EmbeddedUiPlugin};
use ebevy_core::LayoutStyle;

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
                .padding(ebevy_core::Edges::all(10.0)),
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
| `UiRuntime` | `Resource` | newtype around `Ui`: retained tree, layout, damage, bindings, action queue, input queue/focus/capture/hover/slider state (`Deref`/`DerefMut` to `Ui`) |
| `UiFrameBuffer` | `Resource` | newtype around `FrameBuffer`: software pixel target, physical size/format from `SurfaceInfo` |
| `UiSurface` | **non-send resource** | the display sink (`Surface` has no `Send` bound) |
| `UiBindings` | `Resource` | adapter-owned binding registry (projections + `BindingId`s) |
| `UiStatus` | `Resource` | per-frame present outcome and typed error report |
| `UiPointerState` | `Resource` | the host-forwarded logical cursor position used for mouse buttons (0005); `None` until `set_ui_pointer_position` |
| `UiFrameState` | private `Resource` | Layout → Paint → Present hand-off |
| `Messages<UiActionMessage>` | `Resource` | buffered semantic actions (`app.add_message` is done by the plugin) |
| `Messages<KeyboardInput/MouseButtonInput/TouchInput>` | `Resource` | `bevy_input` messages drained by `UiSet::Input` (registered idempotently by the plugin) |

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
(`max_nodes`, `max_bindings`, `max_events`); the adapter adds no `UiLimits`
fields.

### Non-Send surfaces

`ebevy_render::Surface` deliberately has **no `Send` bound**. The plugin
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
| `Input` | `PreUpdate` | `bevy_input_to_ui`: drain `bevy_input` messages into `UiEvent`s, then `Ui::process_events` (ensure layout → hit test → capture/focus → actions); after `bevy_input::InputSystems` |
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

### Input adapter (`UiSet::Input`, 0005)

`bevy_input_to_ui` runs in `PreUpdate`, after `bevy_input::InputSystems` and
before `UiSet::Actions`, so a `Click`/`ValueChanged` emitted by input is
dispatched to observers in the same `App::update()`; an observer's Resource
change then reaches Bind/Layout/Paint of that same frame.

```rust,ignore
use bevy_input::keyboard::{KeyCode, KeyboardInput};
use bevy_input::mouse::{MouseButton, MouseButtonInput};
use bevy_input::ButtonState;
use bevy_ecs::entity::Entity;
use ebevy_integration::{AppUiExt, LogicalPoint};

// A windowed host forwards the logical cursor position (bevy_input has no
// absolute cursor event and this adapter does not depend on bevy_window).
app.set_ui_pointer_position(LogicalPoint::new(40.0, 26.0))?;

// Mouse messages carry no position: the tracked one is used.
app.world_mut().write_message(MouseButtonInput {
    button: MouseButton::Left,
    state: ButtonState::Pressed,
    window: Entity::PLACEHOLDER,
});
app.world_mut().write_message(MouseButtonInput {
    button: MouseButton::Left,
    state: ButtonState::Released,
    window: Entity::PLACEHOLDER,
});

// Keyboard messages are mapped by physical KeyCode (Tab/Enter/Space/Escape/
// arrows). Add `bevy_input::InputPlugin` to populate `ButtonInput<KeyCode>`
// so Shift is seen (Shift+Tab); without it modifiers are NONE.
app.world_mut().write_message(KeyboardInput {
    key_code: KeyCode::Tab,
    logical_key: bevy_input::keyboard::Key::Tab,
    state: ButtonState::Pressed,
    text: None,
    repeat: false,
    window: Entity::PLACEHOLDER,
});

app.update(); // Input stage: messages -> queue -> process_events -> Actions/observers
```

- **Messages → events.** `KeyboardInput` → `KeyDown`/`KeyUp` using `KeyCode`
  (`Tab`, `Enter`/`NumpadEnter`, `Space`, `Escape`, arrows; other keys ignored;
  `repeat` carried). `TouchInput` → pointer aliases (Started/Moved/Ended/
  Canceled; pointer id `PointerId::touch(id)`; position treated as UI logical
  coordinates). Left `MouseButtonInput` → pointer down/up at the tracked
  `UiPointerState` position; other buttons ignored. `EmbeddedUiPlugin`
  idempotently registers the three message types, so a headless app can
  `write_message` without `InputPlugin`; a real app should add
  `bevy_input::InputPlugin` for `ButtonInput<KeyCode>` and the standard input
  systems.
- **Cursor position.** `bevy_input` has no absolute pointer event; Bevy 0.20's
  `CursorMoved` lives in `bevy_window`, which this adapter deliberately does
  not depend on. A host calls
  `AppUiExt::set_ui_pointer_position(LogicalPoint)` (records the logical
  position and enqueues a primary-pointer move so hover updates) on cursor
  movement, and `clear_ui_pointer_position()` (enqueues a pointer leave) when
  the cursor leaves. A host with a different coordinate mapping can send
  complete events with `AppUiExt::queue_ui_event(UiEvent)`. Raw `MouseMotion`
  is an unfiltered physical delta and is not used for the cursor. A mouse
  button message with no tracked position is ignored and recorded as
  `UiBridgeError::PointerPositionUnavailable`.
- **Events already queued** with `queue_ui_event` are processed by the Input
  stage of the next `App::update()` (after the messages of that frame are
  enqueued).
- **Errors.** Input/action queue overflow, layout failures inside
  `process_events` and other runtime errors are typed; queue-full errors are
  recorded in `UiStatus::errors()` as `Runtime(Input/Action(QueueFull))`.
  A layout failure in the Input stage consumes no event and dispatches no
  spatial input; the Layout stage reports `PresentOutcome::LayoutFailed` /
  `layout_error`, the events stay queued and are retried once the tree lays
  out again. A layout pass run by `ensure_layout` in the Input stage is
  reported through `UiFrameState::input_layout_ran` and ORed into
  `RenderStats::layout_ran`.
- **State.** Input/focus/hover/capture/pressed/slider state stays in
  `UiRuntime`; `UiPointerState` is only the host's logical cursor cache. No
  per-property ECS components are added.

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
(capacity `UiLimits::max_events`, default 32, shared with the input event
queue), opaque per-node tags (`ActionId`) and the semantic actions
`UiAction::Click(NodeId)` and `UiAction::ValueChanged(NodeId, f32)`:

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

// A host/test may still enqueue an action explicitly; 0005 input produces
// Click / ValueChanged in UiSet::Input before this stage.
app.enqueue_ui_action(UiAction::Click(refresh))?;
app.update(); // Actions stage: drain -> write UiActionMessage -> trigger UiActionEvent
```

- The Actions stage (PreUpdate) drains the queue in FIFO order. Each live
  action is written as a buffered `UiActionMessage` (`MessageReader`) and
  triggered immediately as `UiActionEvent` (`On<UiActionEvent>` observers), so
  an observer can mutate application state before user `Update` systems and
  before the same frame's Bind stage.
- The node's tag (`Ui::set_action` / `UiBuilder::set_action` /
  `UiBuilder::button_with_action` / `UiBuilder::slider_with_action`) travels
  as `tag: Option<ActionId>`.
- A stale node enqueued before removal is purged by `remove_subtree`; if an
  action is drained for a node removed meanwhile (for example an observer
  removed it while earlier actions of the same batch were dispatching), it is
  dropped and recorded as `StaleAction`.
- The queue is bounded by `UiLimits::max_events`: a full queue returns
  `Err(UiError::Action(ActionError::QueueFull { capacity }))` (capacity =
  `max_events`; mapped to `UiBridgeError` by `enqueue_ui_action`, and recorded
  in `UiStatus::errors()` when input emission overflows it). An event whose
  action would overflow is consumed with consistent input state and remaining
  events stay queued. Actions enqueued while dispatching stay for the next
  frame, so a handler cannot cause an unbounded in-frame loop.
- `Click` comes from a button release inside itself or Enter/Space on a
  focused button; `ValueChanged(node, value)` comes from a slider pointer drag
  or keyboard step, only when the snapped value actually changed. The three
  action types derive `PartialEq` (not `Eq`, because of `f32`).

## Declarative plain-Rust builder

`UiBuilder` is a parent-stack builder over `Ui` (no proc macro). It lives in
`ebevy_widgets`, so the same view code is used by the Bevy app and by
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

The shared view lives in `examples/ebevy_shared_view` (`ebevy_shared_view::dashboard_view`)
and depends only on `ebevy_core` / `ebevy_render` /
`ebevy_widgets` — no host or Bevy code. Three hosts use the same view:

| Host | Target | Command |
| --- | --- | --- |
| desktop / headless snapshot | `FrameBuffer` RGB888 + `SnapshotSurface`, PPM output | `cargo run -p ebevy_dashboard` |
| MCU simulator | 240×240 `Rgb565` target (one window per damage region) | `cargo run -p ebevy_mcu_sim` |
| Bevy headless app | `EmbeddedUiPlugin` + resources, tests | `cargo test -p ebevy_integration` |

`cargo test -p ebevy_dashboard` runs `tests/host_parity.rs`: the same shared view at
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

0005 adds a second shared view, `ebevy_shared_view::settings_view` (`SettingsView`:
Apply/Reset buttons, a full-width volume slider, a disabled Lock button and
value/status text; action tags 11–14). `examples/ebevy_interactive` drives it with a
deterministic 21-step pointer/key script (`run_demo`), prints per-step
actions/damage/flush/layout/focus/hover/capture/volume/status and writes PPM
snapshots (`cargo run -p ebevy_interactive`). `examples/ebevy_interactive/tests/parity.rs`
runs the same script on RGB888 desktop and RGB565 mcu-sim surfaces at 240×240
and compares actions, damage, flush counts/pixels, layout flags, input state
and quantized final pixels. This crate's `tests/input.rs` (8 tests) runs the
same `settings_view` through headless Bevy with `bevy_input` messages and
`AppUiExt` — the Bevy-side interactive test.

## Limits and non-goals

- Runtime limits are `UiLimits { max_nodes: 256, max_bindings: 64, max_events:
  32 }` plus the compile-time `DirtyRegions<8>`. `max_events` bounds both the
  input event queue and the action queue (0004's fixed 16-entry action queue is
  gone). No tree-depth, draw-command or memory budget is claimed here (0006).
- Not in 0004/0005: windowing or GPU/`bevy_ui` rendering, themes/animation, CJK
  text/IME, gestures/multi-touch/wheel, explicit tab index, accessibility, real
  hardware/DMA (0006). The adapter does not depend on `bevy_window`: the host
  forwards the logical cursor (`set_ui_pointer_position` / `queue_ui_event`),
  raw `MouseMotion` is not used, and there is no automatic window-focus-loss
  handling (a host can call `clear_ui_pointer_position`).
- Bevy is used only for App/Plugin/Schedule/ECS/resources/observers/messages
  and `bevy_input` messages; the UI runtime, layout (Taffy 0.14) and software
  rasterizer remain ours and are identical on every host.
  the UI runtime, layout (Taffy 0.14) and software rasterizer remain ours and
  are identical on every host.
- Tests drive `App::update()` headlessly with `bevy_app`/`bevy_ecs`/`bevy_input`
  default features off (single-threaded executor). A full default-feature `bevy` app
  (multi-threaded executor, window, render plugins) and texture upload are not
  built or tested; the non-Send Paint/Present systems rely on Bevy's documented
  main-thread execution for `NonSend` parameters.

## Verification

```bash
cargo test -p ebevy_integration
cargo test -p ebevy_integration --test input
cargo test -p ebevy_interactive
cargo test -p ebevy_dashboard --test host_parity
just check          # fmt-check + clippy + workspace tests + no_std target checks + deps
just deps           # dependency boundary guard
cargo tree -p ebevy_integration -e normal --depth 1
```

`cargo test -p ebevy_integration` runs 51 integration tests: actions 9, bindings
12, handles 7, pipeline 14, shared-view 1 and input 8. See `docs/STATUS.md`,
`docs/plans/0004-bevy-integration.md` and `docs/plans/0005-input-focus.md` for
the exact verified checklists and anything left unchecked.
