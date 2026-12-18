//! MCU simulator demo: the shared view on a 240×240 RGB565 screen.

use std::error::Error;
use std::path::PathBuf;

use ebevy_mcu_sim::{McuSimHost, SCREEN_SIZE};
use ebevy_shared_view::{DashboardState, UPDATED_CARD_FILL, UPDATED_STATUS, UPDATED_TEMPERATURE};

fn main() -> Result<(), Box<dyn Error>> {
    let mut host = McuSimHost::new(SCREEN_SIZE)?;
    host.apply(&DashboardState::INITIAL)?;
    let initial = host.render()?;
    println!(
        "mcu-sim initial: {} damage region(s), layout_ran={}, bytes written={}",
        initial.damage.len(),
        initial.layout_ran,
        host.surface().bytes_written()
    );

    let out_dir = std::env::var_os("EBEVY_OUT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/ebevy/mcu-sim"));
    let initial_ppm = out_dir.join("mcu-sim-initial.ppm");
    let initial_raw = out_dir.join("mcu-sim-initial.rgb565");
    host.write_ppm(&initial_ppm)?;
    host.write_rgb565(&initial_raw)?;

    let temp_state = DashboardState {
        temperature: UPDATED_TEMPERATURE,
        ..DashboardState::INITIAL
    };
    host.apply(&temp_state)?;
    let temperature = host.render()?;
    println!(
        "mcu-sim temperature update: {} damage region(s) {:?}, layout_ran={}, bytes written={}",
        temperature.damage.len(),
        temperature.damage,
        temperature.layout_ran,
        host.surface().bytes_written()
    );
    let updated_ppm = out_dir.join("mcu-sim-updated.ppm");
    let updated_raw = out_dir.join("mcu-sim-updated.rgb565");
    host.write_ppm(&updated_ppm)?;
    host.write_rgb565(&updated_raw)?;

    let fill_state = DashboardState {
        temperature: UPDATED_TEMPERATURE,
        card_fill: UPDATED_CARD_FILL,
        ..DashboardState::INITIAL
    };
    host.apply(&fill_state)?;
    let fill = host.render()?;
    println!(
        "mcu-sim fill update: {} damage region(s) {:?}, layout_ran={}",
        fill.damage.len(),
        fill.damage,
        fill.layout_ran
    );

    let status_state = DashboardState {
        temperature: UPDATED_TEMPERATURE,
        status: UPDATED_STATUS,
        card_fill: UPDATED_CARD_FILL,
    };
    host.apply(&status_state)?;
    let status = host.render()?;
    println!(
        "mcu-sim status update: {} damage region(s), layout_ran={}, layout runs total={}",
        status.damage.len(),
        status.layout_ran,
        host.ui().layout_runs()
    );

    println!("wrote {}", initial_ppm.display());
    println!("wrote {}", initial_raw.display());
    println!("wrote {}", updated_ppm.display());
    println!("wrote {}", updated_raw.display());
    Ok(())
}
