//! Software rasterizer for the small v0 draw-command set.

use alloc::vec::Vec;

use embedded_ui_core::{LogicalSize, PhysicalRect};
use font8x8::{BASIC_FONTS, UnicodeFonts};

use crate::color::Color;
use crate::command::DrawCommand;
use crate::target::FrameBuffer;

/// Size of a single-line bitmap text run in logical pixels.
pub fn bitmap_text_size(text: &str, scale: u16) -> LogicalSize {
    let scale = scale.max(1);
    LogicalSize::new(
        text.chars().count() as f32 * 8.0 * f32::from(scale),
        8.0 * f32::from(scale),
    )
}

/// Convert one glyph cell to physical pixels and blend it into the target
/// through the current clip.
fn draw_text(
    target: &mut FrameBuffer,
    x: i32,
    y: i32,
    text: &str,
    color: Color,
    scale: u16,
    clip: PhysicalRect,
) {
    let scale_i = i32::from(scale.max(1));
    let cell = 8 * scale_i;
    let mut cursor = x;
    for ch in text.chars() {
        if let Some(glyph) = BASIC_FONTS.get(ch) {
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..8 {
                    if bits & (1 << col) == 0 {
                        continue;
                    }
                    let rect = PhysicalRect::new(
                        cursor + col * scale_i,
                        y + row as i32 * scale_i,
                        scale_i as u16,
                        scale_i as u16,
                    )
                    .intersect(clip);
                    if !rect.is_empty() {
                        target.fill_rect(rect, color);
                    }
                }
            }
        }
        cursor += cell;
    }
}

/// Rasterize a draw list in order. The default clip is the whole target.
pub fn rasterize(commands: &[DrawCommand<'_>], target: &mut FrameBuffer) {
    let viewport = PhysicalRect::new(0, 0, target.width(), target.height());
    let mut clips: Vec<PhysicalRect> = Vec::new();

    for command in commands {
        match command {
            DrawCommand::PushClip(rect) => {
                let parent = clips.last().copied().unwrap_or(viewport);
                clips.push(parent.intersect(*rect));
            }
            DrawCommand::PopClip => {
                clips.pop();
            }
            DrawCommand::FillRect { rect, color } => {
                let clip = clips.last().copied().unwrap_or(viewport);
                let area = rect.intersect(clip);
                if !area.is_empty() {
                    target.fill_rect(area, *color);
                }
            }
            DrawCommand::StrokeRect { rect, color, width } => {
                let clip = clips.last().copied().unwrap_or(viewport);
                draw_stroke(target, *rect, *color, *width, clip);
            }
            DrawCommand::Text {
                x,
                y,
                text,
                color,
                scale,
            } => {
                let clip = clips.last().copied().unwrap_or(viewport);
                draw_text(target, *x, *y, text, *color, *scale, clip);
            }
        }
    }
}

fn draw_stroke(
    target: &mut FrameBuffer,
    rect: PhysicalRect,
    color: Color,
    width: u16,
    clip: PhysicalRect,
) {
    let width = i32::from(width.min(rect.width).min(rect.height));
    if width <= 0 {
        return;
    }
    let w = i32::from(rect.width);
    let h = i32::from(rect.height);
    let mut put = |x: i32, y: i32, w: i32, h: i32| {
        if w <= 0 || h <= 0 {
            return;
        }
        let area = PhysicalRect::new(x, y, w as u16, h as u16).intersect(clip);
        if !area.is_empty() {
            target.fill_rect(area, color);
        }
    };
    put(rect.x, rect.y, w, width);
    put(rect.x, rect.y + h - width, w, width);
    let inner_h = h - 2 * width;
    if inner_h > 0 {
        put(rect.x, rect.y + width, width, inner_h);
        put(rect.x + w - width, rect.y + width, width, inner_h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::DrawCommand;
    use crate::target::PixelFormat;

    #[test]
    fn clip_restricts_fill() {
        let mut fb = FrameBuffer::new(10, 10, PixelFormat::Rgb888);
        let commands = [
            DrawCommand::PushClip(PhysicalRect::new(2, 2, 4, 4)),
            DrawCommand::FillRect {
                rect: PhysicalRect::new(0, 0, 10, 10),
                color: Color::rgb(255, 0, 0),
            },
            DrawCommand::PopClip,
        ];
        rasterize(&commands, &mut fb);
        assert_eq!(fb.rgb_at(1, 1), Some((0, 0, 0)));
        assert_eq!(fb.rgb_at(2, 2), Some((255, 0, 0)));
        assert_eq!(fb.rgb_at(6, 6), Some((0, 0, 0)));
    }

    #[test]
    fn text_draws_ink_and_skips_unknown() {
        let mut fb = FrameBuffer::new(40, 20, PixelFormat::Rgb888);
        let commands = [DrawCommand::Text {
            x: 0,
            y: 0,
            text: "A?",
            color: Color::WHITE,
            scale: 1,
        }];
        rasterize(&commands, &mut fb);
        let ink = fb
            .as_bytes()
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|px| **px != [0, 0, 0])
            .count();
        assert!(ink > 0);
        assert_eq!(bitmap_text_size("A?", 1), LogicalSize::new(16.0, 8.0));
    }
}
