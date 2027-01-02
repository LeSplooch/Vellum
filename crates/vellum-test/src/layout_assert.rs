//! Geometric bounds and non-overlap QA assertions for responsive desktop, tablet, and mobile
//! layouts.

use vellum_core::Rect;

/// Default tolerance in logical dp absorbing minor subpixel rounding (`0.5` dp).
pub const DEFAULT_LAYOUT_TOLERANCE: f32 = 0.5;

/// Violation reported when a labeled rectangle escapes its containing bounds (or contains
/// non-finite coordinates).
#[derive(Debug, Clone, PartialEq)]
pub struct OutOfBoundsViolation {
    pub label: String,
    pub rect: Rect,
    pub bounds: Rect,
}

/// Violation reported when two labeled rectangles overlap by more than `tolerance` on both axes.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlapViolation {
    pub label_a: String,
    pub rect_a: Rect,
    pub label_b: String,
    pub rect_b: Rect,
    pub intersection: Rect,
}

/// Returns the overlapping intersection [`Rect`] when `a` and `b` overlap by strictly more than
/// `tolerance` on **both** horizontal and vertical axes. Adjacent touching edges (`w == 0` or
/// `h == 0`) are not considered overlaps.
pub fn rects_overlap_beyond(a: Rect, b: Rect, tolerance: f32) -> Option<Rect> {
    let tol = tolerance.max(0.0);
    let inter = a.intersect(b);
    if inter.w > tol && inter.h > tol {
        Some(inter)
    } else {
        None
    }
}

/// Collects every labeled [`Rect`] that falls outside `bounds` beyond `tolerance` on any edge
/// (or has non-finite coordinates).
pub fn find_rects_out_of_bounds<S: AsRef<str>>(
    rects: &[(S, Rect)],
    bounds: Rect,
    tolerance: f32,
) -> Vec<OutOfBoundsViolation> {
    let tol = tolerance.max(0.0);
    let mut violations = Vec::new();
    for (label, r) in rects {
        let finite = r.x.is_finite() && r.y.is_finite() && r.w.is_finite() && r.h.is_finite();
        let inside = finite
            && r.x >= bounds.x - tol
            && r.y >= bounds.y - tol
            && r.right() <= bounds.right() + tol
            && r.bottom() <= bounds.bottom() + tol;
        if !inside {
            violations.push(OutOfBoundsViolation {
                label: label.as_ref().to_string(),
                rect: *r,
                bounds,
            });
        }
    }
    violations
}

/// Asserts that every labeled [`Rect`] fits inside `bounds` (within `tolerance` logical dp).
///
/// Panics with a readable summary of all offending rectangles when any item overflows or has
/// non-finite coordinates.
pub fn assert_rects_in_bounds<S: AsRef<str>>(
    context: &str,
    rects: &[(S, Rect)],
    bounds: Rect,
    tolerance: f32,
) {
    let violations = find_rects_out_of_bounds(rects, bounds, tolerance);
    if !violations.is_empty() {
        let details: Vec<String> = violations
            .iter()
            .map(|v| {
                format!(
                    "  - '{}' ({:.1}, {:.1}, {:.1}×{:.1}; right={:.1}, bottom={:.1})",
                    v.label,
                    v.rect.x,
                    v.rect.y,
                    v.rect.w,
                    v.rect.h,
                    v.rect.right(),
                    v.rect.bottom()
                )
            })
            .collect();
        panic!(
            "{context}: {} rect(s) escaped bounds ({:.1}, {:.1}, {:.1}×{:.1}; tol={:.2}):\n{}",
            violations.len(),
            bounds.x,
            bounds.y,
            bounds.w,
            bounds.h,
            tolerance.max(0.0),
            details.join("\n")
        );
    }
}

/// Collects every pair of labeled [`Rect`]s whose intersection exceeds `tolerance` on both axes.
pub fn find_rect_overlaps<S: AsRef<str>>(
    rects: &[(S, Rect)],
    tolerance: f32,
) -> Vec<OverlapViolation> {
    let mut violations = Vec::new();
    for (i, (label_a, rect_a)) in rects.iter().enumerate() {
        for (label_b, rect_b) in &rects[i + 1..] {
            if let Some(intersection) = rects_overlap_beyond(*rect_a, *rect_b, tolerance) {
                violations.push(OverlapViolation {
                    label_a: label_a.as_ref().to_string(),
                    rect_a: *rect_a,
                    label_b: label_b.as_ref().to_string(),
                    rect_b: *rect_b,
                    intersection,
                });
            }
        }
    }
    violations
}

/// Asserts that no two labeled [`Rect`]s overlap beyond `tolerance` on both axes.
///
/// Adjacent touching controls (`a.right() == b.x` or `a.bottom() == b.y`) are allowed.
/// Panics with a readable list of every overlapping pair and its intersection rect.
pub fn assert_no_rect_overlaps<S: AsRef<str>>(
    context: &str,
    rects: &[(S, Rect)],
    tolerance: f32,
) {
    let violations = find_rect_overlaps(rects, tolerance);
    if !violations.is_empty() {
        let details: Vec<String> = violations
            .iter()
            .map(|v| {
                format!(
                    "  - '{}' ({:.1},{:.1} {:.1}×{:.1}) overlaps '{}' ({:.1},{:.1} {:.1}×{:.1}) by {:.1}×{:.1}",
                    v.label_a,
                    v.rect_a.x,
                    v.rect_a.y,
                    v.rect_a.w,
                    v.rect_a.h,
                    v.label_b,
                    v.rect_b.x,
                    v.rect_b.y,
                    v.rect_b.w,
                    v.rect_b.h,
                    v.intersection.w,
                    v.intersection.h
                )
            })
            .collect();
        panic!(
            "{context}: {} overlapping rect pair(s) (tol={:.2}):\n{}",
            violations.len(),
            tolerance.max(0.0),
            details.join("\n")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_check_accepts_contained_and_tolerance_edges() {
        let vp = Rect::new(0.0, 0.0, 390.0, 844.0);
        let items = [
            ("header", Rect::new(0.0, 0.0, 390.0, 58.0)),
            ("subpixel_edge", Rect::new(-0.3, 60.0, 390.6, 40.0)),
            ("footer", Rect::new(12.0, 800.0, 366.0, 44.0)),
        ];
        assert!(find_rects_out_of_bounds(&items, vp, DEFAULT_LAYOUT_TOLERANCE).is_empty());
        assert_rects_in_bounds("mobile_390", &items, vp, DEFAULT_LAYOUT_TOLERANCE);
    }

    #[test]
    fn bounds_check_reports_overflow_and_nan() {
        let vp = Rect::new(0.0, 0.0, 360.0, 800.0);
        let items = [
            ("ok", Rect::new(10.0, 10.0, 100.0, 32.0)),
            ("overflow_right", Rect::new(300.0, 10.0, 80.0, 32.0)),
            ("overflow_top", Rect::new(10.0, -4.0, 50.0, 20.0)),
            ("nan_rect", Rect::new(f32::NAN, 10.0, 20.0, 20.0)),
        ];
        let v = find_rects_out_of_bounds(&items, vp, DEFAULT_LAYOUT_TOLERANCE);
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].label, "overflow_right");
        assert_eq!(v[1].label, "overflow_top");
        assert_eq!(v[2].label, "nan_rect");
    }

    #[test]
    #[should_panic(expected = "overflow_right")]
    fn assert_rects_in_bounds_panics_with_offending_label() {
        let vp = Rect::new(0.0, 0.0, 360.0, 800.0);
        let items = [("overflow_right", Rect::new(340.0, 10.0, 40.0, 28.0))];
        assert_rects_in_bounds("phone_360", &items, vp, DEFAULT_LAYOUT_TOLERANCE);
    }

    #[test]
    fn overlap_check_allows_touching_edges_and_detects_real_collisions() {
        let adjacent = [
            ("a", Rect::new(0.0, 0.0, 100.0, 32.0)),
            ("b", Rect::new(100.0, 0.0, 100.0, 32.0)),
            ("c", Rect::new(0.0, 32.0, 200.0, 32.0)),
        ];
        assert!(find_rect_overlaps(&adjacent, DEFAULT_LAYOUT_TOLERANCE).is_empty());
        assert_no_rect_overlaps("adjacent_grid", &adjacent, DEFAULT_LAYOUT_TOLERANCE);

        let colliding = [
            ("left", Rect::new(10.0, 10.0, 120.0, 32.0)),
            ("right", Rect::new(124.0, 14.0, 120.0, 32.0)),
        ];
        let v = find_rect_overlaps(&colliding, DEFAULT_LAYOUT_TOLERANCE);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].label_a, "left");
        assert_eq!(v[0].label_b, "right");
        assert!((v[0].intersection.w - 6.0).abs() < 0.01);
        assert!((v[0].intersection.h - 28.0).abs() < 0.01);
    }

    #[test]
    #[should_panic(expected = "chip_a")]
    fn assert_no_rect_overlaps_panics_with_colliding_pair() {
        let colliding = [
            (String::from("chip_a"), Rect::new(0.0, 0.0, 60.0, 28.0)),
            (String::from("chip_b"), Rect::new(50.0, 0.0, 60.0, 28.0)),
        ];
        assert_no_rect_overlaps("chip_strip", &colliding, DEFAULT_LAYOUT_TOLERANCE);
    }
}
