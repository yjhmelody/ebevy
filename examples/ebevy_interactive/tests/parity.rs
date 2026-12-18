//! Desktop (RGB888) vs MCU-sim (RGB565) parity for the scripted interactive
//! settings demo: identical actions, bounds, damage/flush plans, layout flags,
//! input state and host state per step, and quantized pixels at the end.

use ebevy_core::{LogicalSize, PhysicalRect};
use ebevy_dashboard::SnapshotSurface;
use ebevy_interactive::{InteractiveSession, run_demo};
use ebevy_mcu_sim::Rgb565Surface;
use ebevy_render::{PixelFormat, SurfaceInfo};

const WIDTH: u16 = 240;
const HEIGHT: u16 = 240;

fn viewport() -> LogicalSize {
    LogicalSize::new(f32::from(WIDTH), f32::from(HEIGHT))
}

type DesktopSession = InteractiveSession<SnapshotSurface>;
type McuSession = InteractiveSession<Rgb565Surface>;

fn desktop() -> DesktopSession {
    let info = SurfaceInfo::new(viewport(), 1.0, PixelFormat::Rgb888);
    InteractiveSession::new(viewport(), SnapshotSurface::new(info)).expect("desktop session")
}

fn mcu() -> McuSession {
    let info = SurfaceInfo::new(viewport(), 1.0, PixelFormat::Rgb565);
    InteractiveSession::new(viewport(), Rgb565Surface::new(info)).expect("mcu session")
}

fn assert_pixels_match(desktop: &DesktopSession, mcu: &McuSession, step_name: &str) {
    let rgb = desktop.surface().presented();
    let raw = mcu.surface().screen_rgb565();
    assert_eq!(rgb.len(), usize::from(WIDTH) * usize::from(HEIGHT) * 3);
    assert_eq!(raw.len(), usize::from(WIDTH) * usize::from(HEIGHT) * 2);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let off = (usize::from(y) * usize::from(WIDTH) + usize::from(x)) * 3;
            let (r, g, b) = (rgb[off], rgb[off + 1], rgb[off + 2]);
            // Standard 5-6-5 quantization; RGB565 is the only legitimate
            // difference between the two surfaces.
            let expected = (u16::from(r >> 3) << 11) | (u16::from(g >> 2) << 5) | u16::from(b >> 3);
            let off2 = (usize::from(y) * usize::from(WIDTH) + usize::from(x)) * 2;
            let actual = u16::from_le_bytes([raw[off2], raw[off2 + 1]]);
            assert_eq!(
                actual, expected,
                "step {step_name}: pixel ({x}, {y}) differs: desktop RGB888 ({r},{g},{b}) quantizes to {expected:#06x}, mcu-sim RGB565 is {actual:#06x}"
            );
        }
    }
}

#[test]
fn desktop_and_ebevy_mcu_sim_agree_on_the_scripted_interactive_demo() {
    let mut desktop = desktop();
    let mut mcu = mcu();
    let desktop_run = run_demo(&mut desktop).expect("desktop demo");
    let mcu_run = run_demo(&mut mcu).expect("mcu demo");

    assert_eq!(desktop_run.view, mcu_run.view);
    assert_eq!(desktop_run.steps.len(), mcu_run.steps.len());
    assert_eq!(desktop_run.steps.len(), 21);

    for (index, (a, b)) in desktop_run
        .steps
        .iter()
        .zip(mcu_run.steps.iter())
        .enumerate()
    {
        assert_eq!(a.name, b.name, "step {index} name");
        assert_eq!(a.actions, b.actions, "step {index} {} actions", a.name);
        assert_eq!(a.damage, b.damage, "step {index} {} damage", a.name);
        assert_eq!(
            a.flushed_regions, b.flushed_regions,
            "step {index} {} flush count",
            a.name
        );
        // Byte counts legitimately differ by pixel width (3 vs 2 bytes per
        // pixel); the number of flushed pixels must be identical.
        assert_eq!(
            a.flushed_bytes / PixelFormat::Rgb888.bytes_per_pixel(),
            b.flushed_bytes / PixelFormat::Rgb565.bytes_per_pixel(),
            "step {index} {} flushed pixels",
            a.name
        );
        assert_eq!(
            a.layout_ran, b.layout_ran,
            "step {index} {} layout flag",
            a.name
        );
        assert_eq!(
            a.layout_runs, b.layout_runs,
            "step {index} {} layout runs",
            a.name
        );
        assert_eq!(a.focus, b.focus, "step {index} {} focus", a.name);
        assert_eq!(a.hover, b.hover, "step {index} {} hover", a.name);
        assert_eq!(a.capture, b.capture, "step {index} {} capture", a.name);
        assert_eq!(a.volume, b.volume, "step {index} {} volume", a.name);
        assert_eq!(a.status, b.status, "step {index} {} status", a.name);
    }

    // Logical bounds of every returned node are identical.
    for node in desktop_run.view.nodes() {
        let a = desktop.ui().bounds(node);
        let b = mcu.ui().bounds(node);
        assert!(a.is_some(), "desktop node {node:?} has no bounds");
        assert_eq!(a, b, "logical bounds differ for node {node:?}");
    }

    // The cumulative flush plan (and therefore each step's flush plan) is
    // identical on both hosts.
    let desktop_flushes: Vec<PhysicalRect> = desktop.surface().flushes().to_vec();
    let mcu_flushes: Vec<PhysicalRect> = mcu.surface().flushes().to_vec();
    assert_eq!(desktop_flushes, mcu_flushes);
    assert!(
        desktop_flushes.len() > 20,
        "the script should exercise many local flushes, got {}",
        desktop_flushes.len()
    );
    assert_eq!(desktop.ui().layout_runs(), 1);
    assert_eq!(mcu.ui().layout_runs(), 1);

    // Final pixels: RGB888 vs RGB565 quantized are the only difference.
    assert_pixels_match(&desktop, &mcu, "final frame");
    // The demo must not have regressed to full-screen damage after the first
    // frame: at least one late step must have a small damage rectangle.
    let late_drag = &desktop_run.steps[12];
    assert_eq!(late_drag.name, "drag to 75");
    assert!(
        late_drag
            .damage
            .iter()
            .all(|rect| rect.area() < u64::from(WIDTH) * u64::from(HEIGHT)),
        "drag damage must be local: {:?}",
        late_drag.damage
    );
}
