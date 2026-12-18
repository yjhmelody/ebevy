//! Straight-alpha sRGB color used by draw commands and widgets.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const WHITE: Self = Self::rgb(255, 255, 255);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
}

impl Default for Color {
    fn default() -> Self {
        Self::BLACK
    }
}

/// Blend `src` (straight alpha) over an opaque destination RGB triple.
#[inline]
pub fn blend_over(src: Color, dst_r: u8, dst_g: u8, dst_b: u8) -> (u8, u8, u8) {
    if src.a == 255 {
        return (src.r, src.g, src.b);
    }
    if src.a == 0 {
        return (dst_r, dst_g, dst_b);
    }
    let alpha = u16::from(src.a);
    let inv = 255 - alpha;
    let mixed =
        |s: u8, d: u8| -> u8 { ((u16::from(s) * alpha + u16::from(d) * inv + 127) / 255) as u8 };
    (
        mixed(src.r, dst_r),
        mixed(src.g, dst_g),
        mixed(src.b, dst_b),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_source_replaces_destination() {
        let c = Color::rgb(10, 20, 30);
        assert_eq!(blend_over(c, 100, 110, 120), (10, 20, 30));
    }

    #[test]
    fn transparent_source_leaves_destination() {
        assert_eq!(blend_over(Color::TRANSPARENT, 1, 2, 3), (1, 2, 3));
    }

    #[test]
    fn half_alpha_blends() {
        let c = Color::rgba(255, 0, 0, 128);
        assert_eq!(blend_over(c, 0, 0, 0), (128, 0, 0));
    }
}
