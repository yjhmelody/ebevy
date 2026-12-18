//! Host parity: the same shared view, rendered by the desktop snapshot host
//! (RGB888) and the mcu-sim host (240×240 RGB565), must produce identical
//! logical bounds, damage plans and flush plans; the only legitimate
//! difference is the pixel encoding (RGB565 is RGB888 quantized).

use ebevy_core::{LogicalSize, PhysicalRect};
use ebevy_dashboard::DesktopHost;
use ebevy_mcu_sim::McuSimHost;
use ebevy_shared_view::{
    DashboardState, DashboardView, INITIAL_TEMPERATURE, UPDATED_CARD_FILL, UPDATED_STATUS,
    UPDATED_TEMPERATURE,
};

const WIDTH: u16 = 240;
const HEIGHT: u16 = 240;

fn viewport() -> LogicalSize {
    LogicalSize::new(f32::from(WIDTH), f32::from(HEIGHT))
}

fn physical(ui: &ebevy_widgets::Ui, rect: ebevy_core::LogicalRect) -> PhysicalRect {
    PhysicalRect::from_logical(rect, ui.scale(), ui.physical_size()).expect("visible bounds")
}

fn assert_bounds_match(desktop: &DesktopHost, mcu: &McuSimHost, view: &DashboardView, step: &str) {
    for (index, node) in view.nodes().into_iter().enumerate() {
        let a = desktop.ui().bounds(node);
        let b = mcu.ui().bounds(node);
        assert_eq!(a, b, "step {step}: logical bounds differ for node #{index}");
        assert!(a.is_some(), "step {step}: node #{index} has no bounds");
    }
}

fn assert_pixels_match(desktop: &DesktopHost, mcu: &McuSimHost, step: &str) {
    let rgb = desktop.snapshot_rgb();
    let raw = mcu.screen_rgb565();
    assert_eq!(rgb.len(), usize::from(WIDTH) * usize::from(HEIGHT) * 3);
    assert_eq!(raw.len(), usize::from(WIDTH) * usize::from(HEIGHT) * 2);
    let mut compared = 0usize;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let off = (usize::from(y) * usize::from(WIDTH) + usize::from(x)) * 3;
            let (r, g, b) = (rgb[off], rgb[off + 1], rgb[off + 2]);
            // Standard 5-6-5 quantization; this is what the RGB565 renderer
            // stores for the same draw commands.
            let expected = (u16::from(r >> 3) << 11) | (u16::from(g >> 2) << 5) | u16::from(b >> 3);
            let off2 = (usize::from(y) * usize::from(WIDTH) + usize::from(x)) * 2;
            let actual = u16::from_le_bytes([raw[off2], raw[off2 + 1]]);
            assert_eq!(
                actual, expected,
                "step {step}: pixel ({x}, {y}) differs: desktop RGB888 ({r},{g},{b}) quantizes to {expected:#06x}, mcu-sim RGB565 is {actual:#06x}"
            );
            compared += 1;
        }
    }
    assert_eq!(compared, usize::from(WIDTH) * usize::from(HEIGHT));
}

#[test]
fn desktop_and_ebevy_mcu_sim_agree_on_bounds_damage_and_quantized_pixels() {
    let mut desktop = DesktopHost::new(viewport()).expect("desktop host");
    let mut mcu = McuSimHost::new(viewport()).expect("mcu-sim host");
    let view = desktop.view();
    assert_eq!(view, mcu.view());

    let states = [
        ("initial", DashboardState::INITIAL),
        (
            "temperature",
            DashboardState {
                temperature: UPDATED_TEMPERATURE,
                ..DashboardState::INITIAL
            },
        ),
        (
            "fill",
            DashboardState {
                temperature: UPDATED_TEMPERATURE,
                card_fill: UPDATED_CARD_FILL,
                ..DashboardState::INITIAL
            },
        ),
        (
            "status",
            DashboardState {
                temperature: UPDATED_TEMPERATURE,
                card_fill: UPDATED_CARD_FILL,
                status: UPDATED_STATUS,
            },
        ),
    ];

    let mut layout_runs = 0u64;
    let mut previous_status_bounds: Option<PhysicalRect> = None;

    for (step, state) in states {
        desktop.apply(&state).expect("desktop apply");
        mcu.apply(&state).expect("mcu apply");
        desktop.reset_log();
        mcu.reset_log();

        let before_desktop = desktop.ui().layout_runs();
        let before_mcu = mcu.ui().layout_runs();
        let desktop_stats = desktop.render().expect("desktop render");
        let mcu_stats = mcu.render().expect("mcu render");

        // Same damage plan; identical layout decision; same flush regions.
        assert_eq!(
            desktop_stats.damage, mcu_stats.damage,
            "step {step}: damage plans differ"
        );
        assert_eq!(
            desktop_stats.layout_ran, mcu_stats.layout_ran,
            "step {step}: layout decision differs"
        );
        assert_eq!(
            desktop_stats.flushed_regions, mcu_stats.flushed_regions,
            "step {step}: flushed region count differs"
        );
        assert_eq!(
            desktop.flushes(),
            mcu.flushes(),
            "step {step}: flush plans differ"
        );
        // flushed_bytes legitimately differs: 3 bytes/pixel (RGB888) vs 2
        // bytes/pixel (RGB565) for the same regions.
        let total_area: usize = desktop_stats
            .damage
            .iter()
            .map(|r| usize::from(r.width) * usize::from(r.height))
            .sum();
        assert_eq!(desktop_stats.flushed_bytes, total_area * 3);
        assert_eq!(mcu_stats.flushed_bytes, total_area * 2);
        assert!(desktop.ui().damage().is_empty());
        assert!(mcu.ui().damage().is_empty());

        let desktop_runs = desktop.ui().layout_runs() - before_desktop;
        let mcu_runs = mcu.ui().layout_runs() - before_mcu;
        assert_eq!(
            desktop_runs, mcu_runs,
            "step {step}: layout run count differs"
        );
        layout_runs += desktop_runs;

        assert_bounds_match(&desktop, &mcu, &view, step);
        assert_pixels_match(&desktop, &mcu, step);

        match step {
            "initial" => {
                assert_eq!(
                    desktop_stats.damage,
                    vec![PhysicalRect::new(0, 0, WIDTH, HEIGHT)],
                    "initial frame damages the whole viewport"
                );
                assert!(desktop_stats.layout_ran);
                assert_eq!(layout_runs, 1);
            }
            "temperature" => {
                assert!(!desktop_stats.layout_ran, "same-size text is paint-only");
                let label = physical(desktop.ui(), desktop.ui().bounds(view.temperature).unwrap());
                assert_eq!(desktop_stats.damage, vec![label]);
                assert_eq!(layout_runs, 1);
            }
            "fill" => {
                assert!(!desktop_stats.layout_ran, "fill is paint-only");
                let card = physical(desktop.ui(), desktop.ui().bounds(view.card).unwrap());
                assert_eq!(desktop_stats.damage, vec![card]);
                assert_eq!(layout_runs, 1);
            }
            "status" => {
                assert!(desktop_stats.layout_ran, "status width change runs layout");
                assert_eq!(layout_runs, 2);
                let old = previous_status_bounds.expect("captured before");
                let new = physical(desktop.ui(), desktop.ui().bounds(view.status).unwrap());
                let damage = &desktop_stats.damage;
                assert!(
                    damage.iter().any(|r| r.contains(old.x, old.y)),
                    "old status bounds must be inside the damage plan"
                );
                assert!(
                    damage.iter().any(|r| r.contains(new.x, new.y)),
                    "new status bounds must be inside the damage plan"
                );
                assert_ne!(old, new, "the status text actually changed width");
            }
            _ => unreachable!(),
        }
        if step == "fill" {
            previous_status_bounds = Some(physical(
                desktop.ui(),
                desktop.ui().bounds(view.status).unwrap(),
            ));
        }
    }

    assert_eq!(desktop.ui().layout_runs(), 2);
    assert_eq!(mcu.ui().layout_runs(), 2);
    assert_eq!(INITIAL_TEMPERATURE, "25.3 C");

    // The final desktop and mcu-sim snapshots are still pixel-equivalent.
    assert_pixels_match(&desktop, &mcu, "final");
}
