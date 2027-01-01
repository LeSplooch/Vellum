//! 2D logical-pixel geometry primitives: `Point`, `Size`, `Edges`, `CornerRadii`, and `Rect`.

use std::ops::{Add, Sub};

use serde::{Deserialize, Serialize};

/// 2D point in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const ZERO: Self = Self::new(0.0, 0.0);

    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub const fn splat(v: f32) -> Self {
        Self { x: v, y: v }
    }

    pub fn translate(self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy)
    }

    pub fn offset(self, dx: f32, dy: f32) -> Self {
        self.translate(dx, dy)
    }

    pub fn distance(self, other: Self) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        if t <= 0.0 {
            return self;
        }
        if t >= 1.0 {
            return other;
        }
        Self::new(
            self.x + (other.x - self.x) * t,
            self.y + (other.y - self.y) * t,
        )
    }

    pub const fn to_array(self) -> [f32; 2] {
        [self.x, self.y]
    }
}

impl From<(f32, f32)> for Point {
    fn from((x, y): (f32, f32)) -> Self {
        Self { x, y }
    }
}

impl From<[f32; 2]> for Point {
    fn from([x, y]: [f32; 2]) -> Self {
        Self { x, y }
    }
}

impl Add for Point {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Point {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

/// 2D size in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const ZERO: Self = Self::new(0.0, 0.0);

    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }

    pub const fn splat(v: f32) -> Self {
        Self {
            width: v,
            height: v,
        }
    }

    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    pub fn area(self) -> f32 {
        self.width.max(0.0) * self.height.max(0.0)
    }

    pub fn min(self, other: Self) -> Self {
        Self::new(self.width.min(other.width), self.height.min(other.height))
    }

    pub fn max(self, other: Self) -> Self {
        Self::new(self.width.max(other.width), self.height.max(other.height))
    }

    pub fn scale(self, factor: f32) -> Self {
        Self::new(self.width * factor, self.height * factor)
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        if t <= 0.0 {
            return self;
        }
        if t >= 1.0 {
            return other;
        }
        Self::new(
            self.width + (other.width - self.width) * t,
            self.height + (other.height - self.height) * t,
        )
    }

    pub const fn to_array(self) -> [f32; 2] {
        [self.width, self.height]
    }
}

impl From<(f32, f32)> for Size {
    fn from((width, height): (f32, f32)) -> Self {
        Self { width, height }
    }
}

impl From<[f32; 2]> for Size {
    fn from([width, height]: [f32; 2]) -> Self {
        Self { width, height }
    }
}

/// Edge insets (padding, margin, or safe-area) ordered `[top, right, bottom, left]`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    pub const ZERO: Self = Self::all(0.0);

    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    pub const fn all(v: f32) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    pub const fn xy(horizontal: f32, vertical: f32) -> Self {
        Self {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        }
    }

    pub const fn symmetric(horizontal: f32, vertical: f32) -> Self {
        Self::xy(horizontal, vertical)
    }

    pub fn horizontal(self) -> f32 {
        self.left + self.right
    }

    pub fn vertical(self) -> f32 {
        self.top + self.bottom
    }

    pub fn scale(self, factor: f32) -> Self {
        Self::new(
            self.top * factor,
            self.right * factor,
            self.bottom * factor,
            self.left * factor,
        )
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        if t <= 0.0 {
            return self;
        }
        if t >= 1.0 {
            return other;
        }
        Self::new(
            self.top + (other.top - self.top) * t,
            self.right + (other.right - self.right) * t,
            self.bottom + (other.bottom - self.bottom) * t,
            self.left + (other.left - self.left) * t,
        )
    }

    pub const fn to_array(self) -> [f32; 4] {
        [self.top, self.right, self.bottom, self.left]
    }
}

impl From<f32> for Edges {
    fn from(v: f32) -> Self {
        Self::all(v)
    }
}

/// Independent per-corner border radii ordered `[top_left, top_right, bottom_right, bottom_left]`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct CornerRadii {
    pub top_left: f32,
    pub top_right: f32,
    pub bottom_right: f32,
    pub bottom_left: f32,
}

impl CornerRadii {
    pub const ZERO: Self = Self::all(0.0);

    pub const fn new(tl: f32, tr: f32, br: f32, bl: f32) -> Self {
        Self {
            top_left: tl,
            top_right: tr,
            bottom_right: br,
            bottom_left: bl,
        }
    }

    pub const fn all(r: f32) -> Self {
        Self::new(r, r, r, r)
    }

    pub const fn top(r: f32) -> Self {
        Self::new(r, r, 0.0, 0.0)
    }

    pub const fn bottom(r: f32) -> Self {
        Self::new(0.0, 0.0, r, r)
    }

    pub const fn left(r: f32) -> Self {
        Self::new(r, 0.0, 0.0, r)
    }

    pub const fn right(r: f32) -> Self {
        Self::new(0.0, r, r, 0.0)
    }

    pub const fn from_array(radii: [f32; 4]) -> Self {
        Self::new(radii[0], radii[1], radii[2], radii[3])
    }

    pub const fn to_array(self) -> [f32; 4] {
        [
            self.top_left,
            self.top_right,
            self.bottom_right,
            self.bottom_left,
        ]
    }

    pub fn is_uniform(self) -> bool {
        const EPS: f32 = 1e-4;
        (self.top_left - self.top_right).abs() <= EPS
            && (self.top_left - self.bottom_right).abs() <= EPS
            && (self.top_left - self.bottom_left).abs() <= EPS
    }

    pub fn max(self) -> f32 {
        self.top_left
            .max(self.top_right)
            .max(self.bottom_right)
            .max(self.bottom_left)
    }

    pub fn min(self) -> f32 {
        self.top_left
            .min(self.top_right)
            .min(self.bottom_right)
            .min(self.bottom_left)
    }

    /// Proportionally clamps radii to fit a box of dimensions `(w, h)` without overlapping corners
    /// (CSS Backgrounds & Borders Level 3 corner-overlap reduction).
    pub fn clamped_to(self, w: f32, h: f32) -> Self {
        if w <= 0.0 || h <= 0.0 {
            return Self::ZERO;
        }
        let tl = self.top_left.max(0.0);
        let tr = self.top_right.max(0.0);
        let br = self.bottom_right.max(0.0);
        let bl = self.bottom_left.max(0.0);

        let mut factor = 1.0_f32;
        let top_sum = tl + tr;
        if top_sum > 0.0 {
            factor = factor.min(w / top_sum);
        }
        let bottom_sum = bl + br;
        if bottom_sum > 0.0 {
            factor = factor.min(w / bottom_sum);
        }
        let left_sum = tl + bl;
        if left_sum > 0.0 {
            factor = factor.min(h / left_sum);
        }
        let right_sum = tr + br;
        if right_sum > 0.0 {
            factor = factor.min(h / right_sum);
        }

        Self::new(tl * factor, tr * factor, br * factor, bl * factor)
    }

    pub fn scale(self, factor: f32) -> Self {
        Self::new(
            self.top_left * factor,
            self.top_right * factor,
            self.bottom_right * factor,
            self.bottom_left * factor,
        )
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        if t <= 0.0 {
            return self;
        }
        if t >= 1.0 {
            return other;
        }
        Self::new(
            self.top_left + (other.top_left - self.top_left) * t,
            self.top_right + (other.top_right - self.top_right) * t,
            self.bottom_right + (other.bottom_right - self.bottom_right) * t,
            self.bottom_left + (other.bottom_left - self.bottom_left) * t,
        )
    }
}

impl From<f32> for CornerRadii {
    fn from(r: f32) -> Self {
        Self::all(r)
    }
}

impl From<[f32; 4]> for CornerRadii {
    fn from(radii: [f32; 4]) -> Self {
        Self::from_array(radii)
    }
}

impl From<CornerRadii> for [f32; 4] {
    fn from(r: CornerRadii) -> Self {
        r.to_array()
    }
}

/// Axis-aligned rectangle in logical pixels (`x`, `y`, `w`, `h`).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0, 0.0);

    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn from_origin_size(origin: Point, size: Size) -> Self {
        Self::new(origin.x, origin.y, size.width, size.height)
    }

    pub fn from_min_max(min: Point, max: Point) -> Self {
        Self::new(
            min.x,
            min.y,
            (max.x - min.x).max(0.0),
            (max.y - min.y).max(0.0),
        )
    }

    pub const fn origin(&self) -> Point {
        Point::new(self.x, self.y)
    }

    pub const fn size(&self) -> Size {
        Size::new(self.w, self.h)
    }

    pub const fn left(&self) -> f32 {
        self.x
    }

    pub const fn top(&self) -> f32 {
        self.y
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub const fn min_x(&self) -> f32 {
        self.x
    }

    pub const fn min_y(&self) -> f32 {
        self.y
    }

    pub fn max_x(&self) -> f32 {
        self.x + self.w
    }

    pub fn max_y(&self) -> f32 {
        self.y + self.h
    }

    pub fn center(&self) -> Point {
        Point::new(self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }

    pub fn area(&self) -> f32 {
        self.w.max(0.0) * self.h.max(0.0)
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px <= self.x + self.w && py <= self.y + self.h
    }

    pub fn contains_point(&self, p: Point) -> bool {
        self.contains(p.x, p.y)
    }

    pub fn inset(&self, pad: f32) -> Self {
        Self::new(
            self.x + pad,
            self.y + pad,
            (self.w - pad * 2.0).max(0.0),
            (self.h - pad * 2.0).max(0.0),
        )
    }

    pub fn inset_xy(&self, px: f32, py: f32) -> Self {
        Self::new(
            self.x + px,
            self.y + py,
            (self.w - px * 2.0).max(0.0),
            (self.h - py * 2.0).max(0.0),
        )
    }

    pub fn inset_edges(&self, edges: Edges) -> Self {
        Self::new(
            self.x + edges.left,
            self.y + edges.top,
            (self.w - edges.left - edges.right).max(0.0),
            (self.h - edges.top - edges.bottom).max(0.0),
        )
    }

    pub fn shrink(&self, pad: f32) -> Self {
        self.inset(pad)
    }

    pub fn shrink_edges(&self, edges: Edges) -> Self {
        self.inset_edges(edges)
    }

    pub fn expand(&self, pad: f32) -> Self {
        self.inset(-pad)
    }

    pub fn translate(&self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    pub fn intersect(&self, other: Rect) -> Rect {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.w).min(other.x + other.w);
        let y1 = (self.y + self.h).min(other.y + other.h);
        Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }

    pub fn intersects(&self, other: Rect) -> bool {
        !self.intersect(other).is_empty()
    }

    pub fn union(&self, other: Rect) -> Rect {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return *self;
        }
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = self.max_x().max(other.max_x());
        let y1 = self.max_y().max(other.max_y());
        Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }

    pub const fn to_array(&self) -> [f32; 4] {
        [self.x, self.y, self.w, self.h]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_radii_constructors_and_clamping() {
        assert_eq!(CornerRadii::all(12.0).to_array(), [12.0, 12.0, 12.0, 12.0]);
        assert!(CornerRadii::all(12.0).is_uniform());
        assert_eq!(CornerRadii::from(8.0), CornerRadii::all(8.0));

        let top = CornerRadii::top(16.0);
        assert_eq!(top.to_array(), [16.0, 16.0, 0.0, 0.0]);
        assert!(!top.is_uniform());
        assert_eq!(top.max(), 16.0);

        assert_eq!(CornerRadii::bottom(10.0).to_array(), [0.0, 0.0, 10.0, 10.0]);
        assert_eq!(CornerRadii::left(6.0).to_array(), [6.0, 0.0, 0.0, 6.0]);
        assert_eq!(CornerRadii::right(6.0).to_array(), [0.0, 6.0, 6.0, 0.0]);

        // Pill radius clamping: uniform 999dp on a 100x40 box clamps to 20dp all around.
        let pill = CornerRadii::all(999.0).clamped_to(100.0, 40.0);
        for r in pill.to_array() {
            assert!((r - 20.0).abs() < 1e-4, "expected 20.0, got {r}");
        }

        // Proportional non-uniform reduction: [30, 10, 0, 0] on width 20 -> [15, 5, 0, 0].
        let uneven = CornerRadii::new(30.0, 10.0, 0.0, 0.0).clamped_to(20.0, 100.0);
        assert!((uneven.top_left - 15.0).abs() < 1e-4);
        assert!((uneven.top_right - 5.0).abs() < 1e-4);
        assert_eq!(uneven.bottom_right, 0.0);
        assert_eq!(uneven.bottom_left, 0.0);

        // Zero or negative box clamps to zero.
        assert_eq!(CornerRadii::all(12.0).clamped_to(0.0, 40.0), CornerRadii::ZERO);
        assert_eq!(CornerRadii::all(12.0).clamped_to(40.0, -5.0), CornerRadii::ZERO);
    }

    #[test]
    fn rect_operations() {
        let r = Rect::new(10.0, 20.0, 100.0, 60.0);
        assert_eq!(r.center(), Point::new(60.0, 50.0));
        assert!(r.contains(10.0, 20.0));
        assert!(r.contains(110.0, 80.0));
        assert!(!r.contains(111.0, 50.0));

        assert_eq!(r.inset(5.0), Rect::new(15.0, 25.0, 90.0, 50.0));
        assert_eq!(r.shrink(5.0), r.inset(5.0));
        assert_eq!(
            r.inset_edges(Edges::new(4.0, 6.0, 8.0, 2.0)),
            Rect::new(12.0, 24.0, 92.0, 48.0)
        );
        assert_eq!(r.translate(5.0, -10.0), Rect::new(15.0, 10.0, 100.0, 60.0));

        let other = Rect::new(50.0, 40.0, 100.0, 80.0);
        assert_eq!(r.intersect(other), Rect::new(50.0, 40.0, 60.0, 40.0));
        assert_eq!(r.union(other), Rect::new(10.0, 20.0, 140.0, 100.0));
        assert_eq!(Rect::ZERO.union(other), other);
    }
}
