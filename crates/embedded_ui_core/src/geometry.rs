//! Geometry shared by layout, damage tracking and painting.
//!
//! Layout works in logical pixels (`f32`) because that is Taffy's coordinate
//! space. The moment a rectangle is handed to painting or damage tracking it
//! becomes an integer [`PhysicalRect`], keeping the rendering and Surface
//! contracts independent of floating point.

/// A width/height in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LogicalSize {
    pub width: f32,
    pub height: f32,
}

impl LogicalSize {
    pub const ZERO: Self = Self {
        width: 0.0,
        height: 0.0,
    };

    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// A rectangle in logical pixels, with the origin at the top-left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LogicalRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl LogicalRect {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    };

    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[inline]
    pub fn right(self) -> f32 {
        self.x + self.width
    }

    #[inline]
    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    /// Smallest rectangle containing both inputs. Empty inputs contribute no area.
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = self.right().max(other.right());
        let y1 = self.bottom().max(other.bottom());
        Self::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// Overlap of two rectangles, or an empty rectangle at the origin.
    pub fn intersect(self, other: Self) -> Self {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        if x1 <= x0 || y1 <= y0 {
            Self::ZERO
        } else {
            Self::new(x0, y0, x1 - x0, y1 - y0)
        }
    }

    /// Whether `point` lies inside the half-open rectangle
    /// (`x <= point.x < right`, `y <= point.y < bottom`).
    ///
    /// The half-open convention matches [`PhysicalRect::contains`]: the far
    /// edge is not part of the rectangle, so adjacent controls never both
    /// claim the same logical pixel. Empty rectangles contain no point.
    #[inline]
    pub fn contains(self, point: LogicalPoint) -> bool {
        !self.is_empty()
            && point.x >= self.x
            && point.x < self.right()
            && point.y >= self.y
            && point.y < self.bottom()
    }
}

/// A position in logical pixels, with the origin at the top-left.
///
/// Pointer events carry this unit. The host converts physical window pixels to
/// this logical space before feeding the runtime; the runtime never applies
/// the surface `scale` a second time to event coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LogicalPoint {
    pub x: f32,
    pub y: f32,
}

impl LogicalPoint {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// A width/height in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhysicalSize {
    pub width: u16,
    pub height: u16,
}

impl PhysicalSize {
    pub const ZERO: Self = Self {
        width: 0,
        height: 0,
    };

    pub const fn new(width: u16, height: u16) -> Self {
        Self { width, height }
    }
}

/// An integer, top-left-anchored rectangle in physical pixels.
///
/// Width and height are `u16` because display extents in this project are
/// bounded to 65535 pixels; horizontal positions are signed so partially
/// visible rectangles can be represented before clipping.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhysicalRect {
    pub x: i32,
    pub y: i32,
    pub width: u16,
    pub height: u16,
}

impl PhysicalRect {
    pub const EMPTY: Self = Self {
        x: 0,
        y: 0,
        width: 0,
        height: 0,
    };

    pub const fn new(x: i32, y: i32, width: u16, height: u16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[inline]
    pub fn right(self) -> i32 {
        self.x + i32::from(self.width)
    }

    #[inline]
    pub fn bottom(self) -> i32 {
        self.y + i32::from(self.height)
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    #[inline]
    pub fn area(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    #[inline]
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = self.right().max(other.right());
        let y1 = self.bottom().max(other.bottom());
        Self::new(x0, y0, clamp_u16(x1 - x0), clamp_u16(y1 - y0))
    }

    pub fn intersect(self, other: Self) -> Self {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        if x1 <= x0 || y1 <= y0 {
            Self::EMPTY
        } else {
            Self::new(x0, y0, clamp_u16(x1 - x0), clamp_u16(y1 - y0))
        }
    }

    /// Two rectangles overlap (not merely touch).
    #[inline]
    pub fn intersects(self, other: Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    /// Convert a logical rectangle to its enclosing physical pixel rectangle.
    ///
    /// The origin is rounded out (floor) and the far edge is rounded out (ceil)
    /// so antialiasing or fractional layout never drops the last visible pixel.
    /// The result is clipped to `viewport`; fully clipped input yields `None`.
    pub fn from_logical(rect: LogicalRect, scale: f32, viewport: PhysicalSize) -> Option<Self> {
        if !rect.x.is_finite()
            || !rect.y.is_finite()
            || !rect.width.is_finite()
            || !rect.height.is_finite()
            || rect.is_empty()
            || !scale.is_finite()
            || scale <= 0.0
        {
            return None;
        }

        let max_x = i32::from(viewport.width);
        let max_y = i32::from(viewport.height);
        let x0 = floor_i32(rect.x * scale).clamp(0, max_x);
        let y0 = floor_i32(rect.y * scale).clamp(0, max_y);
        let x1 = ceil_i32(rect.right() * scale).clamp(0, max_x);
        let y1 = ceil_i32(rect.bottom() * scale).clamp(0, max_y);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some(Self::new(x0, y0, clamp_u16(x1 - x0), clamp_u16(y1 - y0)))
    }
}

#[inline]
fn clamp_u16(value: i32) -> u16 {
    value.clamp(0, i32::from(u16::MAX)) as u16
}

#[inline]
fn floor_i32(value: f32) -> i32 {
    let truncated = value as i32;
    if (truncated as f32) > value {
        truncated.saturating_sub(1)
    } else {
        truncated
    }
}

#[inline]
fn ceil_i32(value: f32) -> i32 {
    let truncated = value as i32;
    if (truncated as f32) < value {
        truncated.saturating_add(1)
    } else {
        truncated
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_to_physical_rounds_outward_and_clips() {
        let viewport = PhysicalSize::new(100, 80);
        let rect = LogicalRect::new(-2.5, 10.2, 10.0, 4.0);
        let physical = PhysicalRect::from_logical(rect, 1.0, viewport).unwrap();
        assert_eq!(physical, PhysicalRect::new(0, 10, 8, 5));
        assert_eq!(
            PhysicalRect::from_logical(LogicalRect::new(200.0, 0.0, 10.0, 10.0), 1.0, viewport),
            None
        );
    }

    #[test]
    fn physical_union_and_intersection() {
        let a = PhysicalRect::new(0, 0, 10, 10);
        let b = PhysicalRect::new(5, 5, 10, 10);
        assert_eq!(a.union(b), PhysicalRect::new(0, 0, 15, 15));
        assert_eq!(a.intersect(b), PhysicalRect::new(5, 5, 5, 5));
        assert!(a.intersects(b));
        assert!(!a.intersects(PhysicalRect::new(10, 0, 5, 5)));
    }

    #[test]
    fn logical_contains_uses_half_open_bounds() {
        let rect = LogicalRect::new(10.0, 20.0, 30.0, 10.0);
        assert!(rect.contains(LogicalPoint::new(10.0, 20.0)));
        assert!(rect.contains(LogicalPoint::new(39.5, 29.5)));
        assert!(!rect.contains(LogicalPoint::new(40.0, 20.0)));
        assert!(!rect.contains(LogicalPoint::new(10.0, 30.0)));
        assert!(!rect.contains(LogicalPoint::new(9.9, 20.0)));
        assert!(!LogicalRect::ZERO.contains(LogicalPoint::ZERO));
        assert!(!rect.contains(LogicalPoint::new(f32::NAN, 20.0)));
    }
}
