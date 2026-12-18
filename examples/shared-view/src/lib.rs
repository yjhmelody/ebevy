#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

//! The shared dashboard view: structure, styles, text and action tags only.

pub mod settings;

use embedded_ui_core::{Edges, LayoutStyle, NodeId};
use embedded_ui_render::Color;
use embedded_ui_widgets::{ActionId, UiBuilder, UiError};

pub use settings::{
    ACTION_APPLY, ACTION_LOCKED, ACTION_RESET, ACTION_VOLUME, INITIAL_VOLUME, INITIAL_VOLUME_TEXT,
    STATUS_APPLIED, STATUS_IDLE, STATUS_RESET, SettingsView, VOLUME_MAX, VOLUME_MIN, VOLUME_STEP,
    settings_view,
};

/// Action tag attached to the Refresh button.
pub const ACTION_REFRESH: ActionId = ActionId(1);

/// Initial temperature text (6 characters at 2x bitmap scale).
pub const INITIAL_TEMPERATURE: &str = "25.3 C";
/// Updated temperature text: same character count, so paint-only.
pub const UPDATED_TEMPERATURE: &str = "26.8 C";
/// Initial status text.
pub const INITIAL_STATUS: &str = "Updated now";
/// Updated status text: shorter, so the measured width changes and layout runs.
pub const UPDATED_STATUS: &str = "Updated 2s";

/// The panel fill used by the initial state (matches the default dark theme's
/// surface colour, so binding it initially does not change the widget).
pub const INITIAL_CARD_FILL: Color = Color::rgb(25, 35, 46);
/// A different panel fill for the paint-only update step.
pub const UPDATED_CARD_FILL: Color = Color::rgb(38, 52, 66);

/// The data shown by the shared view. `INITIAL` is the state the view was
/// built for; `UPDATED` exercises a paint-only text change, a paint-only fill
/// change and a layout-changing status text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DashboardState {
    /// Temperature reading (single-line ASCII).
    pub temperature: &'static str,
    /// Status line.
    pub status: &'static str,
    /// Panel fill.
    pub card_fill: Color,
}

impl DashboardState {
    /// The view's built-in initial state.
    pub const INITIAL: Self = Self {
        temperature: INITIAL_TEMPERATURE,
        status: INITIAL_STATUS,
        card_fill: INITIAL_CARD_FILL,
    };

    /// The state applied by the examples and parity tests.
    pub const UPDATED: Self = Self {
        temperature: UPDATED_TEMPERATURE,
        status: UPDATED_STATUS,
        card_fill: UPDATED_CARD_FILL,
    };
}

/// Handles returned by [`dashboard_view`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DashboardView {
    /// Root column, fills the viewport with the theme background.
    pub root: NodeId,
    /// "Status" heading.
    pub heading: NodeId,
    /// "Living room" subtitle.
    pub subtitle: NodeId,
    /// The temperature panel.
    pub card: NodeId,
    /// "TEMPERATURE" caption.
    pub caption: NodeId,
    /// Temperature label.
    pub temperature: NodeId,
    /// Refresh button (tagged with [`ACTION_REFRESH`]).
    pub refresh: NodeId,
    /// Short "OK" badge next to the button.
    pub indicator: NodeId,
    /// "Updated now" status line.
    pub status: NodeId,
}

impl DashboardView {
    /// Every returned node, in tree order. Used by host-parity tests to
    /// compare logical bounds.
    pub fn nodes(&self) -> [NodeId; 9] {
        [
            self.root,
            self.heading,
            self.subtitle,
            self.card,
            self.caption,
            self.temperature,
            self.refresh,
            self.indicator,
            self.status,
        ]
    }
}

/// Build the shared dashboard view on `ui`.
///
/// The layout is designed to fit a 240×240 logical viewport at scale 1 and
/// still look right in a 320×240 desktop snapshot. The root must not exist
/// yet; a failed build is rolled back by the builder.
pub fn dashboard_view(ui: &mut UiBuilder<'_>) -> Result<DashboardView, UiError> {
    let mut heading = None;
    let mut subtitle = None;
    let mut card = None;
    let mut caption = None;
    let mut temperature = None;
    let mut refresh = None;
    let mut indicator = None;
    let mut status = None;

    let root = ui.root(
        LayoutStyle::column()
            .width_percent(100.0)
            .height_percent(100.0)
            .padding(Edges::all(10.0))
            .gap(6.0),
        |ui| {
            heading = Some(ui.heading("Status")?);
            subtitle = Some(ui.muted("Living room")?);
            card = Some(
                ui.panel(
                    LayoutStyle::column()
                        .width_percent(100.0)
                        .padding(Edges::all(8.0))
                        .gap(2.0),
                    |ui| {
                        caption = Some(ui.muted("TEMPERATURE")?);
                        temperature = Some(ui.text(INITIAL_TEMPERATURE)?);
                        Ok(())
                    },
                )?,
            );
            let _controls = ui.row(
                LayoutStyle::row()
                    .gap(8.0)
                    .align_items(embedded_ui_core::AlignItems::Center),
                |ui| {
                    refresh = Some(ui.button_with_action("Refresh", ACTION_REFRESH)?);
                    indicator = Some(ui.muted("OK")?);
                    Ok(())
                },
            )?;
            status = Some(ui.muted(INITIAL_STATUS)?);
            Ok(())
        },
    )?;

    Ok(DashboardView {
        root,
        heading: heading.expect("heading"),
        subtitle: subtitle.expect("subtitle"),
        card: card.expect("card"),
        caption: caption.expect("caption"),
        temperature: temperature.expect("temperature"),
        refresh: refresh.expect("refresh"),
        indicator: indicator.expect("indicator"),
        status: status.expect("status"),
    })
}
