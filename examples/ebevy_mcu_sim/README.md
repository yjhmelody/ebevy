# ebevy_mcu_sim (MCU simulator host)

A minimal 240×240 **RGB565** host for the shared dashboard view. It owns the
small-screen concerns: an RGB565 `FrameBuffer`, an `Rgb565Surface` that
copies each flushed `PixelWindow` into a simulated LCD framebuffer (two
little-endian bytes per pixel), the 0003 revision bindings for the view, and
PPM/RGB565 dump output.

```bash
cargo run -p ebevy_mcu_sim
```

Outputs go to `target/ebevy/mcu-sim/` (override with `EBEVY_OUT_DIR`):
`mcu-sim-initial.ppm`, `mcu-sim-updated.ppm` (decoded RGB for viewing) and
`mcu-sim-initial.rgb565`, `mcu-sim-updated.rgb565` (the raw screen bytes).

This host uses partial-window flushes for the damage regions the runtime
reports (the simulated display handles each `PixelWindow`); transfer-buffer
budgets, DMA completion, SPI pacing and real ESP32-S3 parameters belong to
0006. `McuSimHost::surface_rgb565()` exposes the raw screen for the host
parity test in the `ebevy_dashboard` crate; `screen_rgb888()` decodes it for PPM.

The view itself is `ebevy_shared_view::dashboard_view`; this crate contains no
layout, style or text of its own.
