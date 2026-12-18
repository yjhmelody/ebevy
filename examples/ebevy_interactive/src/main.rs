//! Headless interactive settings demo: a shared view with a button and a
//! slider, driven by scripted pointer/key events, with deterministic PPM
//! snapshots and printed damage/flush/layout statistics.

use std::error::Error;
use std::path::PathBuf;

use ebevy_core::LogicalSize;
use ebevy_dashboard::SnapshotSurface;
use ebevy_interactive::{InteractiveSession, format_step, run_demo_observed, write_ppm};
use ebevy_render::{PixelFormat, SurfaceInfo};

const WIDTH: u16 = 320;
const HEIGHT: u16 = 240;

fn main() -> Result<(), Box<dyn Error>> {
    let viewport = LogicalSize::new(f32::from(WIDTH), f32::from(HEIGHT));
    let info = SurfaceInfo::new(viewport, 1.0, PixelFormat::Rgb888);
    let mut session = InteractiveSession::new(viewport, SnapshotSurface::new(info))?;

    let mut captures: Vec<(&'static str, Vec<u8>)> = Vec::new();
    let run = run_demo_observed(&mut session, |name, session| {
        if matches!(
            name,
            "initial frame" | "enter apply" | "drag to 75" | "idle frame"
        ) {
            captures.push((name, session.surface().presented().to_vec()));
        }
    })?;

    for (index, step) in run.steps.iter().enumerate() {
        println!("{}", format_step(index, step));
    }

    let out_dir = std::env::var_os("EBEVY_OUT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/ebevy/interactive"));
    let files = [
        ("initial frame", "interactive-initial.ppm"),
        ("enter apply", "interactive-applied.ppm"),
        ("drag to 75", "interactive-dragged.ppm"),
        ("idle frame", "interactive-idle.ppm"),
    ];
    for (name, file) in files {
        let rgb = captures
            .iter()
            .find(|(step, _)| *step == name)
            .map(|(_, rgb)| rgb.as_slice())
            .ok_or("missing snapshot capture")?;
        let path = out_dir.join(file);
        write_ppm(&path, WIDTH, HEIGHT, rgb)?;
        println!("wrote {}", path.display());
    }
    println!(
        "total layout runs: {}, apply clicks: {}, final volume: {}%, status: {:?}",
        session.ui().layout_runs(),
        session.apply_count(),
        session.volume(),
        session.status_text()
    );
    Ok(())
}
