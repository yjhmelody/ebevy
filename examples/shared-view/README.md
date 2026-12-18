# shared_view

The host-independent view definition used by every 0004 host.

`dashboard_view(&mut UiBuilder)` builds a small status dashboard only through
the plain-Rust builder (`root`, `heading`, `muted`, `panel`, `row`, `button`,
`text`). It returns a `DashboardView` with the `NodeId` of every interesting
node. It knows nothing about Bevy, surfaces, pixel formats, files or
schedules, so the desktop snapshot host (`dashboard`), the RGB565 MCU
simulator (`mcu_sim`) and the headless Bevy test all render the same tree.

```rust,ignore
let mut ui = Ui::new(LogicalSize::new(240.0, 240.0));
let mut builder = UiBuilder::new(&mut ui);
let view = shared_view::dashboard_view(&mut builder)?;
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
