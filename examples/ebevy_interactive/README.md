# interactive (headless settings/control-panel demo)

A runnable, window-free demo of plan 0005: the shared
[`settings_view`](../ebevy_shared_view/src/settings.rs) (an Apply/Reset button row,
a volume slider and a disabled Lock button) is driven by a deterministic
script of pointer and keyboard events. Every step renders through the normal
0003 incremental path and prints its semantic actions, damage plan, flush
count/bytes, layout flag and focus/hover/capture state.

```bash
cargo run -p ebevy_interactive
cargo test -p ebevy_interactive
```

Outputs go to `target/ebevy/interactive/` (override with `EBEVY_OUT_DIR`):

- `interactive-initial.ppm` — first full frame, nothing focused;
- `interactive-applied.ppm` — after Tab ×2 + Enter on Apply (status `Done!`,
  focus ring on Apply);
- `interactive-dragged.ppm` — after the pointer drag moved the slider to 75%
  (slider hovered/focused, bound value label `75%`);
- `interactive-idle.ppm` — the final idle frame (identical pixels; no damage,
  no flush, no layout).

## The script

`ebevy_interactive::run_demo` / `run_demo_observed` (in `src/lib.rs`) drive one
`UiEvent` at a time through `Ui::dispatch_event`, apply the resulting
semantic actions to host state through the 0003 text bindings, then call
`render()` to settle and present:

1. initial frame — full viewport damage, one layout pass;
2. `Tab` focuses the slider → **paint-only** focus ring, damage = slider
   bounds;
3. `ArrowRight` twice → `ValueChanged(slider, 55)` then `60`; the host
   updates the bound `"55%"`/`"60%"` label. Damage = slider ∪ value label,
   no layout, no full-screen repaint;
4. `Tab` to Apply, `Enter` → `Click(apply)`; the host sets status `Done!` and
   the same frame's bound text update is paint-only; `Enter` up releases the
   pressed visual;
5. `Tab` to Reset, `Space` → `Click(reset)`; the host resets the slider to
   50/`"50%"` and status to `Reset`;
6. pointer hover/press on the slider at 50, drag to 75, release →
   `ValueChanged(slider, 75)`, local damage only, capture paired;
7. pointer move/press/release on the disabled Lock button → no action, no
   capture, focus/value unchanged (disabled control is absorbed, not
   activated);
8. `Tab` from the slider to Apply, `Shift+Tab` back, `Escape` clears focus;
9. idle frame → empty damage, zero Surface calls, no layout.

The console prints, per step: actions, damage rectangles, flushed region
count/bytes, whether layout ran, total layout runs, focus/hover/capture ids,
host volume and status text. Two runs of the script produce identical logs
and pixels (no clock, no randomness).

## Host and parity

`InteractiveSession<S: Surface>` is generic over the surface. The binary
uses `ebevy_dashboard::SnapshotSurface` (RGB888, 320×240); `tests/parity.rs` runs
the exact same script on a 240×240 RGB888 snapshot surface and on
`ebevy_mcu_sim::Rgb565Surface` (RGB565) and compares, step by step, the actions,
damage plans, flush counts/bytes, layout flags, focus/hover/capture state and
host state, plus the cumulative flush regions and final quantized pixels.

`InteractiveSession::send` is the external-drive API a non-Bevy host uses
(`Ui::dispatch_event`); the Bevy adapter's `UiSet::Input` does the same thing
through `bevy_input` messages (see `crates/ebevy_integration/tests/input.rs`).
The host is a demo: no window, no GPU upload, no real input hardware and no
CJK/IME/gesture recognition.
