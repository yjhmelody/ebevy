# dashboard (desktop host)

The desktop / headless-snapshot host for the shared dashboard view. It owns
only host concerns: an RGB888 `FrameBuffer`, a `SnapshotSurface` that copies
each `PixelWindow` row into a committed display snapshot, the 0003 revision
bindings for the view's handles, and PPM output.

```bash
cargo run -p ebevy_dashboard                 # 320x240, writes PPM snapshots
cargo test -p ebevy_dashboard --test host_parity   # desktop vs mcu-sim parity
```

Outputs go to `target/ebevy/dashboard/` (override with `EBEVY_OUT_DIR`):
`dashboard-initial.ppm` and `dashboard-updated.ppm`.

`src/lib.rs` exposes `DesktopHost` (`new`, `apply(&DashboardState)`, `render`,
`snapshot_rgb`, `flushes`, `last_stats`), so the parity test in
`tests/host_parity.rs` can drive the same layout/damage path without writing
files. The view itself is `ebevy_shared_view::dashboard_view`; nothing here copies
layout, styles or text.
