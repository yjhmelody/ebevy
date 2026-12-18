//! The shared interactive settings view: a button, a slider and a disabled
//! control, built only through the plain-Rust builder.
//!
//! It is host-independent: the desktop/interactive host, the MCU simulator
//! parity test and a headless Bevy test all build the same tree, drive the
//! same `UiEvent` sequence and read the same `NodeId` handles.

use embedded_ui_core::{AlignItems, Edges, LayoutStyle, NodeId};
use embedded_ui_widgets::{ActionId, SliderSpec, UiBuilder, UiError};

/// Action tag on the Apply button.
pub const ACTION_APPLY: ActionId = ActionId(11);
/// Action tag on the Reset button.
pub const ACTION_RESET: ActionId = ActionId(12);
/// Action tag on the volume slider (`ValueChanged`).
pub const ACTION_VOLUME: ActionId = ActionId(13);
/// Action tag on the disabled Lock button (it never emits).
pub const ACTION_LOCKED: ActionId = ActionId(14);

/// Minimum slider value.
pub const VOLUME_MIN: f32 = 0.0;
/// Maximum slider value.
pub const VOLUME_MAX: f32 = 100.0;
/// Keyboard step and pointer snap grid.
pub const VOLUME_STEP: f32 = 5.0;
/// Initial volume shown by the view.
pub const INITIAL_VOLUME: f32 = 50.0;

/// Initial value label (two digits + `%`, so 5..99 stays paint-only when the
/// string length is unchanged).
pub const INITIAL_VOLUME_TEXT: &str = "50%";
/// Status before any action.
pub const STATUS_IDLE: &str = "Ready";
/// Status after Apply: same length as [`STATUS_IDLE`], so the bound text
/// change is paint-only.
pub const STATUS_APPLIED: &str = "Done!";
/// Status after Reset: same length as the other states.
pub const STATUS_RESET: &str = "Reset";

/// Handles returned by [`settings_view`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsView {
    /// Root column filling the viewport with the theme background.
    pub root: NodeId,
    /// "Settings" heading.
    pub heading: NodeId,
    /// "Audio" subtitle.
    pub subtitle: NodeId,
    /// Panel containing the volume controls.
    pub panel: NodeId,
    /// "Volume" caption.
    pub volume_caption: NodeId,
    /// Text label bound to the current volume (for example `"50%"`).
    pub volume_value: NodeId,
    /// The volume slider (tagged with [`ACTION_VOLUME`]).
    pub slider: NodeId,
    /// Row containing Apply and Reset.
    pub controls: NodeId,
    /// Enabled Apply button (tagged with [`ACTION_APPLY`]).
    pub apply: NodeId,
    /// Enabled Reset button (tagged with [`ACTION_RESET`]).
    pub reset: NodeId,
    /// Disabled Lock button (tagged with [`ACTION_LOCKED`]); it is skipped by
    /// tab order and hit testing never starts a capture on it.
    pub locked: NodeId,
    /// Status text bound to the application state.
    pub status: NodeId,
}

impl SettingsView {
    /// Every returned node, in tree order. Used by parity tests to compare
    /// logical bounds.
    pub fn nodes(&self) -> [NodeId; 12] {
        [
            self.root,
            self.heading,
            self.subtitle,
            self.panel,
            self.volume_caption,
            self.volume_value,
            self.slider,
            self.controls,
            self.apply,
            self.reset,
            self.locked,
            self.status,
        ]
    }
}

/// Build the shared settings view on `ui`.
///
/// The layout is designed for 240×240 and also fits 320×240 at scale 1:
/// heading, subtitle, a panel with the volume caption/value row and a
/// full-width slider, an Apply/Reset row, and a row with the disabled Lock
/// button plus the status text. The root must not exist yet; a failed build is
/// rolled back by the builder.
pub fn settings_view(ui: &mut UiBuilder<'_>) -> Result<SettingsView, UiError> {
    let mut heading = None;
    let mut subtitle = None;
    let mut panel = None;
    let mut volume_caption = None;
    let mut volume_value = None;
    let mut slider = None;
    let mut controls = None;
    let mut apply = None;
    let mut reset = None;
    let mut locked = None;
    let mut status = None;

    let root = ui.root(
        LayoutStyle::column()
            .width_percent(100.0)
            .height_percent(100.0)
            .padding(Edges::all(8.0))
            .gap(6.0),
        |ui| {
            heading = Some(ui.heading("Settings")?);
            subtitle = Some(ui.muted("Audio")?);
            panel = Some(
                ui.panel(
                    LayoutStyle::column()
                        .width_percent(100.0)
                        .padding(Edges::all(8.0))
                        .gap(4.0),
                    |ui| {
                        let _caption = ui.row(
                            LayoutStyle::row().gap(8.0).align_items(AlignItems::Center),
                            |ui| {
                                volume_caption = Some(ui.muted("Volume")?);
                                volume_value = Some(ui.text(INITIAL_VOLUME_TEXT)?);
                                Ok(())
                            },
                        )?;
                        slider = Some(ui.slider_with_action(
                            SliderSpec::new(VOLUME_MIN, VOLUME_MAX, INITIAL_VOLUME, VOLUME_STEP),
                            ACTION_VOLUME,
                        )?);
                        Ok(())
                    },
                )?,
            );
            controls = Some(ui.row(LayoutStyle::row().gap(8.0), |ui| {
                apply = Some(ui.button_with_action("Apply", ACTION_APPLY)?);
                reset = Some(ui.button_with_action("Reset", ACTION_RESET)?);
                Ok(())
            })?);
            let _status_row = ui.row(
                LayoutStyle::row().gap(8.0).align_items(AlignItems::Center),
                |ui| {
                    let lock = ui.button_with_action("Lock", ACTION_LOCKED)?;
                    ui.set_disabled(lock, true)?;
                    locked = Some(lock);
                    status = Some(ui.muted(STATUS_IDLE)?);
                    Ok(())
                },
            )?;
            Ok(())
        },
    )?;

    Ok(SettingsView {
        root,
        heading: heading.expect("heading"),
        subtitle: subtitle.expect("subtitle"),
        panel: panel.expect("panel"),
        volume_caption: volume_caption.expect("volume caption"),
        volume_value: volume_value.expect("volume value"),
        slider: slider.expect("slider"),
        controls: controls.expect("controls"),
        apply: apply.expect("apply"),
        reset: reset.expect("reset"),
        locked: locked.expect("locked"),
        status: status.expect("status"),
    })
}
