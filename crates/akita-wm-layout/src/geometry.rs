//! Screen-space geometry, edge insets, directional axes, and DPI scaling helpers.

use serde::{Deserialize, Serialize};

/// Axis along which a layout split divides space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SplitAxis {
    /// Children are arranged left-to-right (side by side).
    Horizontal,
    /// Children are arranged top-to-bottom (stacked).
    Vertical,
}

impl SplitAxis {
    /// Returns the orthogonal split axis.
    #[must_use]
    pub const fn toggled(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }
}

/// Cardinal direction for focus navigation, swapping, and resizing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    /// Returns the [`SplitAxis`] corresponding to this direction.
    pub const fn axis(self) -> SplitAxis {
        match self {
            Self::Left | Self::Right => SplitAxis::Horizontal,
            Self::Up | Self::Down => SplitAxis::Vertical,
        }
    }

    /// Returns `true` for positive screen-axis directions (`Right` and `Down`).
    pub const fn is_positive(self) -> bool {
        matches!(self, Self::Right | Self::Down)
    }
}

/// Padding or margin insets around the four edges of a rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EdgeInsets {
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub left: i32,
}

impl EdgeInsets {
    /// Creates uniform insets on all four sides.
    pub const fn all(value: i32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    /// Creates insets with explicit values for each edge.
    pub const fn new(top: i32, right: i32, bottom: i32, left: i32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    /// Scales each edge inset by `dpi_scale`.
    #[must_use]
    pub fn scale(self, dpi_scale: f32) -> Self {
        scale_insets(self, dpi_scale)
    }
}

/// Axis-aligned integer pixel rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    /// Creates a new rectangle.
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Right edge X coordinate (`x + width`).
    pub const fn right(self) -> i32 {
        self.x + self.width
    }

    /// Bottom edge Y coordinate (`y + height`).
    pub const fn bottom(self) -> i32 {
        self.y + self.height
    }

    /// Center point `(cx, cy)` of the rectangle.
    pub const fn center(self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }

    /// Returns a new rectangle shrunk by `insets`, clamping width and height to `>= 0`.
    #[must_use]
    pub fn inset(self, insets: EdgeInsets) -> Self {
        let width = (self.width - insets.left - insets.right).max(0);
        let height = (self.height - insets.top - insets.bottom).max(0);
        Self {
            x: self.x + insets.left,
            y: self.y + insets.top,
            width,
            height,
        }
    }

    /// Returns a rectangle of `(target_width, target_height)` centered inside `self`,
    /// clamped so it does not exceed `self`'s dimensions.
    #[must_use]
    pub fn centered_subrect(self, target_width: i32, target_height: i32) -> Self {
        let w = target_width.clamp(0, self.width.max(0));
        let h = target_height.clamp(0, self.height.max(0));
        let x = self.x + (self.width - w) / 2;
        let y = self.y + (self.height - h) / 2;
        Self {
            x,
            y,
            width: w,
            height: h,
        }
    }

    /// Splits `self` along `axis` according to `ratios`, inserting `gap` pixels between adjacent
    /// children.
    pub fn split(self, axis: SplitAxis, ratios: &[f32], gap: i32) -> Vec<Self> {
        let count = ratios.len();
        if count == 0 {
            return Vec::new();
        }
        if count == 1 {
            return vec![self];
        }

        let count_i32 = i32::try_from(count).unwrap_or(i32::MAX);
        let gap = gap.max(0);
        let total_gap = gap.saturating_mul(count_i32 - 1);
        let total_extent = match axis {
            SplitAxis::Horizontal => (self.width - total_gap).max(0),
            SplitAxis::Vertical => (self.height - total_gap).max(0),
        };

        let ratio_sum: f32 = ratios.iter().copied().filter(|r| *r > 0.0).sum();
        let mut cursor = match axis {
            SplitAxis::Horizontal => self.x,
            SplitAxis::Vertical => self.y,
        };
        let mut allocated = 0i32;
        let mut out = Vec::with_capacity(count);

        for (idx, &ratio) in ratios.iter().enumerate() {
            let extent = if idx + 1 == count {
                (total_extent - allocated).max(0)
            } else if ratio_sum > f32::EPSILON {
                let norm = ratio.max(0.0) / ratio_sum;
                let px = (total_extent as f32 * norm).round() as i32;
                px.clamp(0, (total_extent - allocated).max(0))
            } else {
                total_extent / count_i32
            };

            let rect = match axis {
                SplitAxis::Horizontal => Self::new(cursor, self.y, extent, self.height.max(0)),
                SplitAxis::Vertical => Self::new(self.x, cursor, self.width.max(0), extent),
            };
            out.push(rect);
            allocated += extent;
            cursor += extent + gap;
        }

        out
    }
}

/// Scales a pixel value by `dpi_scale` (clamped to a minimum of `0.25`).
pub fn scale_px(px: i32, dpi_scale: f32) -> i32 {
    let factor = if dpi_scale.is_finite() {
        dpi_scale.max(0.25)
    } else {
        1.0
    };
    (px as f32 * factor).round() as i32
}

/// Scales all four edges of `insets` by `dpi_scale`.
pub fn scale_insets(insets: EdgeInsets, dpi_scale: f32) -> EdgeInsets {
    EdgeInsets {
        top: scale_px(insets.top, dpi_scale),
        right: scale_px(insets.right, dpi_scale),
        bottom: scale_px(insets.bottom, dpi_scale),
        left: scale_px(insets.left, dpi_scale),
    }
}

/// Scales a gap value by `dpi_scale` when `scale_with_dpi` is `true`.
pub fn scale_gap(gap: i32, dpi_scale: f32, scale_with_dpi: bool) -> i32 {
    if scale_with_dpi {
        scale_px(gap, dpi_scale)
    } else {
        gap
    }
}
