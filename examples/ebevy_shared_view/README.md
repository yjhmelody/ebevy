# ebevy_shared_view

The host-independent view definitions used by the 0004/0005 hosts.

`dashboard_view(&mut UiBuilder)` builds a small status dashboard only through
the plain-Rust builder (`root`, `heading`, `muted`, `panel`, `row`, `button`,
`text`). It returns a `DashboardView` with the `NodeId` of every interesting
node. It knows nothing about Bevy, surfaces, pixel formats, files or
schedules, so the desktop snapshot host (`ebevy_dashboard`), the RGB565 MCU
simulator (`ebevy_mcu_sim`) and the headless Bevy test all render the same tree.

```rust,ignore
let mut ui = Ui::new(LogicalSize::new(240.0, 240.0));
let mut builder = UiBuilder::new(&mut ui);
let view = ebevy_shared_view::dashboard_view(&mut builder)?;
```

The view is sized for a 240×240 logical viewport (and also fits 320×240):
root column with 10px padding and 6px gaps, a heading, a subtitle, a panel
with the temperature label, a row with the Refresh button and an `OK` badge,
and a status line. The button carries `ACTION_REFRESH` (`ActionId(1)`).

`DashboardState::INITIAL` and `DashboardState::UPDATED` give the hosts one
shared pair of states to exercise: a same-size temperature change, a
paint-only card fill change and a status text change that changes the
measured width and therefore runs layout.

The view only builds structure/styles/initial text. Binding a data source to
the returned handles is host glue: the Bevy test uses
`bind_text_resource`/`bind_fill_resource` (`Changed<Resource>`), while the two
standalone hosts use the 0003 `bind_text`/`update_text` revision table.

No host code lives here; hosts must not copy this view.

## Settings view (0005)

`settings_view(&mut UiBuilder)` builds the interactive settings/control-panel
used by `examples/ebevy_interactive` and the headless Bevy input tests. It returns a
`SettingsView` with 12 `NodeId`s: `root`, `heading` ("Settings"), `subtitle`
("Audio"), `panel`, `volume_caption` ("Volume"), `volume_value` (text bound to
the current percentage), `slider` (full-width horizontal `Slider`, 0..100,
step 5, initial 50), `controls` row, `apply`, `reset`, the disabled `locked`
button and the `status` text.

Action tags: `ACTION_APPLY` (`ActionId(11)`), `ACTION_RESET` (12),
`ACTION_VOLUME` (13, the slider's `ValueChanged` tag) and `ACTION_LOCKED` (14;
never emitted because the button is disabled). Text constants:
`INITIAL_VOLUME_TEXT` ("50%"), `STATUS_IDLE` ("Ready"), `STATUS_APPLIED`
("Done!") and `STATUS_RESET` ("Reset"); the three statuses have the same
length so a bound status change is paint-only.

The layout is designed for 240×240 (and fits 320×240): root column with 8px
padding/6px gaps, heading, subtitle, a panel with the volume caption/value row
and a 20px-high full-width slider, an Apply/Reset row, and a row with the
disabled Lock button plus the status text. Focus order (tree pre-order, enabled
controls only) is slider → Apply → Reset; Lock is skipped.

```rust,ignore
let mut ui = Ui::new(LogicalSize::new(240.0, 240.0));
let mut builder = UiBuilder::new(&mut ui);
let view = ebevy_shared_view::settings_view(&mut builder)?;
```

Hosts keep their own state: the interactive host updates the bound value/status
text from the `ValueChanged`/`Click` actions; the Bevy test does the same with a
Resource and `bind_text_resource`.
