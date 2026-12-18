//! The layout contract owned by this crate.
//!
//! Taffy is an implementation detail behind `taffy-layout`; callers describe
//! layout with these small, `Copy` types so the engine can change without
//! touching widget or application code.

/// A size value. Percentages use the common 0..=100 range and are converted to
/// Taffy's 0..=1 representation by the adapter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Dimension {
    #[default]
    Auto,
    Px(f32),
    Percent(f32),
}

impl Dimension {
    pub const fn px(value: f32) -> Self {
        Self::Px(value)
    }

    pub const fn percent(value: f32) -> Self {
        Self::Percent(value)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlexDirection {
    #[default]
    Row,
    Column,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlignItems {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JustifyContent {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
}

/// Padding on the four sides of a node, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Edges {
    pub const ZERO: Self = Self {
        left: 0.0,
        right: 0.0,
        top: 0.0,
        bottom: 0.0,
    };

    pub const fn all(value: f32) -> Self {
        Self {
            left: value,
            right: value,
            top: value,
            bottom: value,
        }
    }

    pub const fn symmetric(horizontal: f32, vertical: f32) -> Self {
        Self {
            left: horizontal,
            right: horizontal,
            top: vertical,
            bottom: vertical,
        }
    }
}

/// A small, explicit flexbox subset.
///
/// Deliberately absent in v0: margin, border in layout, absolute positioning,
/// wrapping, grid and block layout. They can be added when a caller needs them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutStyle {
    pub direction: FlexDirection,
    pub width: Dimension,
    pub height: Dimension,
    pub padding: Edges,
    pub gap: f32,
    pub align_items: AlignItems,
    pub justify_content: JustifyContent,
    pub grow: f32,
    pub shrink: f32,
}

impl Default for LayoutStyle {
    fn default() -> Self {
        Self {
            direction: FlexDirection::Row,
            width: Dimension::Auto,
            height: Dimension::Auto,
            padding: Edges::ZERO,
            gap: 0.0,
            align_items: AlignItems::Start,
            justify_content: JustifyContent::Start,
            grow: 0.0,
            shrink: 1.0,
        }
    }
}

impl LayoutStyle {
    pub fn row() -> Self {
        Self::default()
    }

    pub fn column() -> Self {
        Self {
            direction: FlexDirection::Column,
            ..Self::default()
        }
    }

    pub fn width(mut self, value: Dimension) -> Self {
        self.width = value;
        self
    }

    pub fn height(mut self, value: Dimension) -> Self {
        self.height = value;
        self
    }

    pub fn width_px(mut self, px: f32) -> Self {
        self.width = Dimension::px(px);
        self
    }

    pub fn width_percent(mut self, percent: f32) -> Self {
        self.width = Dimension::percent(percent);
        self
    }

    pub fn height_px(mut self, px: f32) -> Self {
        self.height = Dimension::px(px);
        self
    }

    pub fn height_percent(mut self, percent: f32) -> Self {
        self.height = Dimension::percent(percent);
        self
    }

    pub fn padding(mut self, padding: Edges) -> Self {
        self.padding = padding;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn align_items(mut self, align: AlignItems) -> Self {
        self.align_items = align;
        self
    }

    pub fn justify_content(mut self, justify: JustifyContent) -> Self {
        self.justify_content = justify;
        self
    }

    pub fn grow(mut self, grow: f32) -> Self {
        self.grow = grow;
        self
    }

    pub fn shrink(mut self, shrink: f32) -> Self {
        self.shrink = shrink;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builders_keep_other_fields() {
        let style = LayoutStyle::column().padding(Edges::all(8.0)).gap(4.0);
        assert_eq!(style.direction, FlexDirection::Column);
        assert_eq!(style.padding.left, 8.0);
        assert_eq!(style.gap, 4.0);
        assert_eq!(style.shrink, 1.0);
    }
}
