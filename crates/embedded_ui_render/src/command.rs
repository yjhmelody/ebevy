//! Renderer-agnostic draw commands.
//!
//! A draw list is transient scratch for one damage region. Text commands borrow
//! the widget-owned string; the renderer never needs to clone it.

use embedded_ui_core::PhysicalRect;

use crate::color::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DrawCommand<'a> {
    FillRect {
        rect: PhysicalRect,
        color: Color,
    },
    StrokeRect {
        rect: PhysicalRect,
        color: Color,
        width: u16,
    },
    /// Draw a top-left anchored run of 8x8 bitmap glyphs. `scale` is an integer
    /// pixel multiplier (1 = 8px cell, 2 = 16px cell). Unknown characters are
    /// skipped and measured as one cell wide.
    Text {
        x: i32,
        y: i32,
        text: &'a str,
        color: Color,
        scale: u16,
    },
    PushClip(PhysicalRect),
    PopClip,
}

/// An ordered, transient draw list.
#[derive(Default)]
pub struct DrawList<'a> {
    commands: alloc::vec::Vec<DrawCommand<'a>>,
}

impl<'a> DrawList<'a> {
    pub fn new() -> Self {
        Self {
            commands: alloc::vec::Vec::new(),
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            commands: alloc::vec::Vec::with_capacity(capacity),
        }
    }

    pub fn push(&mut self, command: DrawCommand<'a>) {
        self.commands.push(command);
    }

    pub fn clear(&mut self) {
        self.commands.clear();
    }

    #[inline]
    pub fn as_slice(&self) -> &[DrawCommand<'a>] {
        &self.commands
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}
