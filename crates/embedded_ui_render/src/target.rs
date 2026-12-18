//! CPU pixel target and pixel formats.

use alloc::vec;
use alloc::vec::Vec;

use embedded_ui_core::{PhysicalRect, PhysicalSize};

use crate::color::{Color, blend_over};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PixelFormat {
    /// 16-bit 5-6-5, low byte first.
    Rgb565,
    /// 16-bit 5-6-5, high byte first (common for SPI LCDs).
    Rgb565Swapped,
    /// 24-bit 8-8-8.
    Rgb888,
    /// 32-bit 8-8-8-8, straight alpha.
    Rgba8888,
}

impl PixelFormat {
    #[inline]
    pub const fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgb565 | Self::Rgb565Swapped => 2,
            Self::Rgb888 => 3,
            Self::Rgba8888 => 4,
        }
    }
}

/// An owned, row-major pixel target used by the software renderer.
pub struct FrameBuffer {
    width: u16,
    height: u16,
    format: PixelFormat,
    pixels: Vec<u8>,
}

impl FrameBuffer {
    pub fn new(width: u16, height: u16, format: PixelFormat) -> Self {
        let len = usize::from(width) * usize::from(height) * format.bytes_per_pixel();
        Self {
            width,
            height,
            format,
            pixels: vec![0; len],
        }
    }

    #[inline]
    pub fn width(&self) -> u16 {
        self.width
    }

    #[inline]
    pub fn height(&self) -> u16 {
        self.height
    }

    #[inline]
    pub fn size(&self) -> PhysicalSize {
        PhysicalSize::new(self.width, self.height)
    }

    #[inline]
    pub fn format(&self) -> PixelFormat {
        self.format
    }

    #[inline]
    pub fn stride(&self) -> usize {
        usize::from(self.width) * self.format.bytes_per_pixel()
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.pixels
    }

    /// A view of the bytes covered by `region`, including stride metadata.
    /// The view borrows the whole framebuffer, but exposes only rows of the
    /// requested region. Returns `None` for an empty or fully clipped region.
    pub fn window(&self, region: PhysicalRect) -> Option<PixelWindow<'_>> {
        let x0 = region.x.max(0);
        let y0 = region.y.max(0);
        let x1 = region.right().min(i32::from(self.width));
        let y1 = region.bottom().min(i32::from(self.height));
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some(PixelWindow {
            data: &self.pixels,
            stride: self.stride(),
            format: self.format,
            origin_x: x0 as u16,
            origin_y: y0 as u16,
            width: (x1 - x0) as u16,
            height: (y1 - y0) as u16,
            bytes_per_pixel: self.format.bytes_per_pixel(),
        })
    }

    pub fn fill(&mut self, color: Color) {
        let rect = PhysicalRect::new(0, 0, self.width, self.height);
        self.fill_rect(rect, color);
    }

    pub fn fill_rect(&mut self, rect: PhysicalRect, color: Color) {
        let area = PhysicalRect::new(0, 0, self.width, self.height).intersect(rect);
        if area.is_empty() {
            return;
        }
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                self.blend_pixel(x, y, color);
            }
        }
    }

    fn blend_pixel(&mut self, x: i32, y: i32, color: Color) {
        if x < 0 || y < 0 || x >= i32::from(self.width) || y >= i32::from(self.height) {
            return;
        }
        if color.a == 0 {
            return;
        }
        let offset = self.offset(x as usize, y as usize);
        match self.format {
            PixelFormat::Rgba8888 => {
                if color.a == 255 {
                    self.pixels[offset] = color.r;
                    self.pixels[offset + 1] = color.g;
                    self.pixels[offset + 2] = color.b;
                    self.pixels[offset + 3] = 255;
                } else {
                    let (r, g, b) = self.rgb_at_offset(offset);
                    let (r, g, b) = blend_over(color, r, g, b);
                    self.pixels[offset] = r;
                    self.pixels[offset + 1] = g;
                    self.pixels[offset + 2] = b;
                    self.pixels[offset + 3] = 255;
                }
            }
            PixelFormat::Rgb888 => {
                let (r, g, b) = if color.a == 255 {
                    (color.r, color.g, color.b)
                } else {
                    let (r, g, b) = self.rgb_at_offset(offset);
                    blend_over(color, r, g, b)
                };
                self.pixels[offset] = r;
                self.pixels[offset + 1] = g;
                self.pixels[offset + 2] = b;
            }
            PixelFormat::Rgb565 | PixelFormat::Rgb565Swapped => {
                let (r, g, b) = if color.a == 255 {
                    (color.r, color.g, color.b)
                } else {
                    let (r, g, b) = self.rgb_at_offset(offset);
                    blend_over(color, r, g, b)
                };
                let value =
                    (u16::from(r >> 3) << 11) | (u16::from(g >> 2) << 5) | u16::from(b >> 3);
                let bytes = if self.format == PixelFormat::Rgb565Swapped {
                    value.to_be_bytes()
                } else {
                    value.to_le_bytes()
                };
                self.pixels[offset] = bytes[0];
                self.pixels[offset + 1] = bytes[1];
            }
        }
    }

    #[inline]
    fn offset(&self, x: usize, y: usize) -> usize {
        y * self.stride() + x * self.format.bytes_per_pixel()
    }

    fn rgb_at_offset(&self, offset: usize) -> (u8, u8, u8) {
        match self.format {
            PixelFormat::Rgba8888 => (
                self.pixels[offset],
                self.pixels[offset + 1],
                self.pixels[offset + 2],
            ),
            PixelFormat::Rgb888 => (
                self.pixels[offset],
                self.pixels[offset + 1],
                self.pixels[offset + 2],
            ),
            PixelFormat::Rgb565 | PixelFormat::Rgb565Swapped => {
                let bytes = [self.pixels[offset], self.pixels[offset + 1]];
                let value = if self.format == PixelFormat::Rgb565Swapped {
                    u16::from_be_bytes(bytes)
                } else {
                    u16::from_le_bytes(bytes)
                };
                let r = ((value >> 11) & 0x1f) as u8;
                let g = ((value >> 5) & 0x3f) as u8;
                let b = (value & 0x1f) as u8;
                (
                    (r << 3) | (r >> 2),
                    (g << 2) | (g >> 4),
                    (b << 3) | (b >> 2),
                )
            }
        }
    }

    /// Read a pixel as displayed RGB values (for tests and image export).
    pub fn rgb_at(&self, x: u16, y: u16) -> Option<(u8, u8, u8)> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = self.offset(usize::from(x), usize::from(y));
        Some(self.rgb_at_offset(offset))
    }

    /// Convert the whole frame to tightly packed RGB888 for PPM or a texture upload.
    pub fn to_rgb888(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(usize::from(self.width) * usize::from(self.height) * 3);
        for y in 0..self.height {
            for x in 0..self.width {
                if let Some((r, g, b)) = self.rgb_at(x, y) {
                    out.extend_from_slice(&[r, g, b]);
                }
            }
        }
        out
    }
}

/// A borrowed view of one physical region, including its row stride.
///
/// A Surface receives this instead of a raw full-frame buffer plus a rectangle:
/// the origin and stride are part of the contract, so drivers do not have to
/// re-derive them (and are less likely to get byte order or row slicing wrong).
pub struct PixelWindow<'a> {
    data: &'a [u8],
    stride: usize,
    format: PixelFormat,
    origin_x: u16,
    origin_y: u16,
    width: u16,
    height: u16,
    bytes_per_pixel: usize,
}

impl<'a> PixelWindow<'a> {
    #[inline]
    pub fn format(&self) -> PixelFormat {
        self.format
    }

    #[inline]
    pub fn width(&self) -> u16 {
        self.width
    }

    #[inline]
    pub fn height(&self) -> u16 {
        self.height
    }

    #[inline]
    pub fn stride(&self) -> usize {
        self.stride
    }

    /// Origin of this window in target pixels as `(x, y)`.
    #[inline]
    pub fn origin(&self) -> (u16, u16) {
        (self.origin_x, self.origin_y)
    }

    /// Return the row of this window, tightly covering `width` pixels.
    pub fn row(&self, row: u16) -> Option<&'a [u8]> {
        if row >= self.height {
            return None;
        }
        let y = usize::from(self.origin_y) + usize::from(row);
        let start = y
            .checked_mul(self.stride)?
            .checked_add(usize::from(self.origin_x) * self.bytes_per_pixel)?;
        let end = start.checked_add(usize::from(self.width) * self.bytes_per_pixel)?;
        self.data.get(start..end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb565_roundtrip() {
        let mut fb = FrameBuffer::new(2, 1, PixelFormat::Rgb565);
        fb.fill_rect(PhysicalRect::new(0, 0, 1, 1), Color::rgb(255, 0, 0));
        let (r, g, b) = fb.rgb_at(0, 0).unwrap();
        assert_eq!((r, g, b), (255, 0, 0));
        assert_eq!(fb.as_bytes()[0..2], [0x00, 0xF8]);
    }

    #[test]
    fn window_exposes_only_region_rows() {
        let mut fb = FrameBuffer::new(4, 4, PixelFormat::Rgb888);
        fb.fill_rect(PhysicalRect::new(1, 1, 2, 2), Color::rgb(1, 2, 3));
        let window = fb.window(PhysicalRect::new(1, 1, 2, 2)).unwrap();
        assert_eq!(window.width(), 2);
        assert_eq!(window.height(), 2);
        assert_eq!(window.origin(), (1, 1));
        assert_eq!(window.stride(), 12);
        assert_eq!(window.format(), PixelFormat::Rgb888);
        assert_eq!(window.row(0).unwrap(), [1, 2, 3, 1, 2, 3]);
        assert_eq!(window.row(1).unwrap(), [1, 2, 3, 1, 2, 3]);
        assert!(window.row(2).is_none());
    }

    #[test]
    fn alpha_blending_reaches_destination() {
        let mut fb = FrameBuffer::new(1, 1, PixelFormat::Rgb888);
        fb.fill_rect(PhysicalRect::new(0, 0, 1, 1), Color::rgb(0, 0, 0));
        fb.fill_rect(PhysicalRect::new(0, 0, 1, 1), Color::rgba(255, 0, 0, 128));
        assert_eq!(fb.rgb_at(0, 0).unwrap(), (128, 0, 0));
    }
}
