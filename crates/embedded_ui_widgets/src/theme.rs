//! A deliberately small, static theme for the v0 widget set.

use embedded_ui_render::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub background: Color,
    pub surface: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub border: Color,
    /// Ring drawn inside a focused button/slider's own bounds (paint-only).
    pub focus_ring: Color,
    /// Text colour of a disabled control.
    pub disabled_text: Color,
    /// Unfilled slider track.
    pub track: Color,
    /// Slider knob.
    pub knob: Color,
}

impl Theme {
    /// The default dark, low-glare theme used by the examples.
    pub const DARK: Self = Self {
        background: Color::rgb(14, 20, 27),
        surface: Color::rgb(25, 35, 46),
        text: Color::rgb(233, 241, 247),
        muted: Color::rgb(148, 167, 181),
        accent: Color::rgb(70, 190, 178),
        accent_text: Color::rgb(6, 27, 26),
        border: Color::rgb(55, 73, 89),
        focus_ring: Color::rgb(250, 204, 21),
        disabled_text: Color::rgb(104, 122, 137),
        track: Color::rgb(55, 73, 89),
        knob: Color::rgb(233, 241, 247),
    };
}

impl Default for Theme {
    fn default() -> Self {
        Self::DARK
    }
}
