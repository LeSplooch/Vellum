//! Themed pill badges and unread/status counters driven 100% by [`vellum_theme::Theme`].

use vellum_core::{Color, Point, Rect, Size};
use vellum_render::{DrawList, TextureAtlas};
use vellum_text::{TextEngine, TextStyle};
use vellum_theme::Theme;

use crate::surface::contrasting_ink;

/// Horizontal inner padding for pill badges (matching Velvet parity spec: `6.0dp`).
pub const BADGE_PAD_X: f32 = 6.0;
/// Minimum badge width in logical pixels (matching Velvet parity spec: `18.0dp`).
pub const BADGE_MIN_WIDTH: f32 = 18.0;
/// Minimum badge height in logical pixels (matching Velvet parity spec: `16.0dp`).
pub const BADGE_MIN_HEIGHT: f32 = 16.0;

/// Measures the exact bounding [`Size`] of a themed badge for `label`
/// (`9.5` bold micro typography, `pad_x = 6.0`, minimum `18.0 × 16.0`).
pub fn measure_badge(text: &mut TextEngine, theme: &Theme, label: &str) -> Size {
    let font_size = theme.sp(theme.typography.micro);
    let spec = TextStyle::sans_bold(font_size, Color::TRANSPARENT);
    let (tw, th) = if label.is_empty() {
        (0.0, spec.effective_line_height())
    } else {
        text.measure(label, spec, None)
    };
    let w = (tw + BADGE_PAD_X * 2.0).max(BADGE_MIN_WIDTH);
    let h = (th + 3.0).max(BADGE_MIN_HEIGHT);
    Size::new(w, h)
}

/// Draws a themed pill badge anchored at `anchor` (`9.5` bold, `pad_x = 6.0`, min `18.0 × 16.0`).
///
/// When `accent` is `None`, fills with `theme.palette.primary` and `theme.palette.ink_on_primary`.
/// When `accent` is `Some(color)`, automatically selects the highest-contrast theme ink on `color`.
/// Returns the exact drawn badge [`Rect`].
pub fn draw_badge(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    anchor: impl Into<Point>,
    label: &str,
    accent: Option<Color>,
) -> Rect {
    let origin = anchor.into();
    let bg = accent.unwrap_or(theme.palette.primary);
    let fg = match accent {
        Some(col) => contrasting_ink(theme, col),
        None => theme.palette.ink_on_primary,
    };

    let font_size = theme.sp(theme.typography.micro);
    let spec = TextStyle::sans_bold(font_size, fg);
    let (tw, th) = if label.is_empty() {
        (0.0, spec.effective_line_height())
    } else {
        text.measure(label, spec, None)
    };
    let w = (tw + BADGE_PAD_X * 2.0).max(BADGE_MIN_WIDTH);
    let h = (th + 3.0).max(BADGE_MIN_HEIGHT);
    let rect = Rect::new(origin.x, origin.y, w, h);
    let radius = theme.radii.badge.min(h * 0.5);

    if theme.scheme.is_high_contrast() {
        let bw = theme.surfaces.button_primary.border_width.clamp(1.0, 1.5);
        dl.rect_bordered(
            rect,
            radius,
            bg,
            bw,
            theme.surfaces.button_primary.border_color,
        );
    } else {
        dl.round_rect(rect, radius, bg);
    }

    if !label.is_empty() {
        let tx = rect.x + (rect.w - tw) * 0.5;
        let ty = rect.y + (rect.h - th) * 0.5;
        text.draw(dl, atlas, label, tx, ty, None, spec);
    }

    rect
}

/// Draws a themed pill badge centered inside `bounds`, returning the exact drawn badge [`Rect`].
pub fn draw_badge_in_rect(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    bounds: Rect,
    label: &str,
    accent: Option<Color>,
) -> Rect {
    let size = measure_badge(text, theme, label);
    let anchor = Point::new(
        bounds.x + (bounds.w - size.width) * 0.5,
        bounds.y + (bounds.h - size.height) * 0.5,
    );
    draw_badge(dl, text, atlas, theme, anchor, label, accent)
}
