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
    };
}

impl Default for Theme {
    fn default() -> Self {
        Self::DARK
    }
}
