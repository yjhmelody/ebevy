//! Desktop headless snapshot demo: the shared view, rendered to RGB888 PPM
//! snapshots by the same software renderer the embedded path uses.

use std::error::Error;
use std::path::PathBuf;

use ebevy_dashboard::DesktopHost;
use ebevy_shared_view::{
    DashboardState, INITIAL_STATUS, INITIAL_TEMPERATURE, UPDATED_CARD_FILL, UPDATED_STATUS,
    UPDATED_TEMPERATURE,
};

fn main() -> Result<(), Box<dyn Error>> {
    let width = 320.0_f32;
    let height = 240.0_f32;
    let mut host = DesktopHost::new(ebevy_core::LogicalSize::new(width, height))?;
    host.apply(&DashboardState::INITIAL)?;
    let initial = host.render()?;
    println!(
        "initial: {} damage region(s), layout_ran={}, flushed_regions={}",
        initial.damage.len(),
        initial.layout_ran,
        initial.flushed_regions
    );

    let out_dir = std::env::var_os("EBEVY_OUT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/ebevy/dashboard"));
    let initial_path = out_dir.join("dashboard-initial.ppm");
    host.write_ppm(&initial_path)?;

    // Same-size temperature text: paint-only local repaint.
    let temp_state = DashboardState {
        temperature: UPDATED_TEMPERATURE,
        ..DashboardState::INITIAL
    };
    host.apply(&temp_state)?;
    let temperature = host.render()?;
    println!(
        "temperature update (\"{INITIAL_TEMPERATURE}\" -> \"{UPDATED_TEMPERATURE}\"): {} damage region(s) {:?}, layout_ran={}",
        temperature.damage.len(),
        temperature.damage,
        temperature.layout_ran
    );
    let updated_path = out_dir.join("dashboard-updated.ppm");
    host.write_ppm(&updated_path)?;

    // Paint-only panel fill change.
    let fill_state = DashboardState {
        temperature: UPDATED_TEMPERATURE,
        card_fill: UPDATED_CARD_FILL,
        ..DashboardState::INITIAL
    };
    host.apply(&fill_state)?;
    let fill = host.render()?;
    println!(
        "fill update: {} damage region(s) {:?}, layout_ran={}",
        fill.damage.len(),
        fill.damage,
        fill.layout_ran
    );

    // Shorter status text: measured width changes → layout runs and damages
    // the old and new bounds.
    let status_state = DashboardState {
        temperature: UPDATED_TEMPERATURE,
        status: UPDATED_STATUS,
        card_fill: UPDATED_CARD_FILL,
    };
    host.apply(&status_state)?;
    let status = host.render()?;
    println!(
        "status update (\"{INITIAL_STATUS}\" -> \"{UPDATED_STATUS}\"): {} damage region(s), layout_ran={}, layout runs total={}",
        status.damage.len(),
        status.layout_ran,
        host.ui().layout_runs()
    );
    println!("wrote {}", initial_path.display());
    println!("wrote {}", updated_path.display());
    Ok(())
}
