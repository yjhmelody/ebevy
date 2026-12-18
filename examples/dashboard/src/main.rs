use std::error::Error;
use std::fs;
use std::path::PathBuf;

use embedded_ui_core::{AlignItems, Edges, JustifyContent, LayoutStyle, LogicalSize, NodeId};
use embedded_ui_render::{FrameBuffer, PixelFormat};
use embedded_ui_widgets::{Ui, UiError};

struct Dashboard {
    temperature: NodeId,
    status: NodeId,
}

fn build_dashboard(ui: &mut Ui) -> Result<Dashboard, UiError> {
    let root = ui.root(
        LayoutStyle::column()
            .width_percent(100.0)
            .height_percent(100.0)
            .padding(Edges::all(14.0))
            .gap(8.0),
    )?;

    let _heading = ui.heading(root, "Device Status")?;
    let _ = ui.muted(root, "Living room sensor  /  online");

    let card = ui.panel(
        root,
        LayoutStyle::column()
            .width_percent(100.0)
            .padding(Edges::all(12.0))
            .gap(4.0),
    )?;
    let caption = ui.muted(card, "TEMPERATURE")?;
    let temperature = ui.text(card, "25.3 C")?;
    let _ = caption;

    let controls = ui.container(
        root,
        LayoutStyle::row()
            .gap(8.0)
            .align_items(AlignItems::Center)
            .justify_content(JustifyContent::Start),
    )?;
    let _button = ui.button(controls, "Refresh")?;
    let status = ui.muted(controls, "Updated just now")?;

    Ok(Dashboard {
        temperature,
        status,
    })
}

fn write_ppm(path: &PathBuf, target: &FrameBuffer) -> Result<(), Box<dyn Error>> {
    let rgb = target.to_rgb888();
    let header = format!("P6\n{} {}\n255\n", target.width(), target.height());
    let mut out = Vec::with_capacity(header.len() + rgb.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(&rgb);
    fs::write(path, out)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let width = 320;
    let height = 240;

    let mut ui = Ui::new(LogicalSize::new(f32::from(width), f32::from(height)));
    let dashboard = build_dashboard(&mut ui)?;
    let mut target = FrameBuffer::new(width, height, PixelFormat::Rgb888);

    ui.sync()?;
    ui.paint_damage(&mut target);
    println!(
        "initial: {} damage region(s), first layout={} ",
        ui.damage().len(),
        ui.layout_runs()
    );

    let out_dir = std::env::var_os("EBEVY_OUT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/ebevy/dashboard"));
    fs::create_dir_all(&out_dir)?;
    let initial_path = out_dir.join("dashboard-initial.ppm");
    write_ppm(&initial_path, &target)?;

    // A value-only update. The text has the same cell count, so the measured
    // size is unchanged; the next paint is driven only by the paint damage.
    ui.acknowledge_damage();
    ui.set_text(dashboard.temperature, "26.8 C")?;
    let stats = {
        let before = ui.layout_runs();
        ui.sync()?;
        ui.paint_damage(&mut target);
        let after = ui.layout_runs();
        (ui.damage().to_vec(), after - before)
    };
    println!(
        "temperature update: {} damage region(s), layouts ran: {}",
        stats.0.len(),
        stats.1
    );
    let updated_path = out_dir.join("dashboard-updated.ppm");
    write_ppm(&updated_path, &target)?;

    // One more view: a status change with a different length exercises a
    // measurement change and therefore a layout change.
    ui.acknowledge_damage();
    ui.set_text(dashboard.status, "Updated 1 s ago")?;
    ui.sync()?;
    ui.paint_damage(&mut target);
    println!(
        "status update: {} damage region(s), layout runs total: {}",
        ui.damage().len(),
        ui.layout_runs()
    );

    println!("wrote {}", initial_path.display());
    println!("wrote {}", updated_path.display());
    Ok(())
}
