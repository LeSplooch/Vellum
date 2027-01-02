//! Semantic typography helpers and measure-clamped prose rendering driven by [`vellum_theme::Theme`].
//!
//! Enforces comfortable reading measures (`45–75 ch` via [`PROSE_MAX_MEASURE_DP`]) and consistent
//! typographic hierarchy across dark, light, studio, HUD, and high-contrast themes.

use vellum_core::{Color, Rect};
use vellum_render::{DrawList, TextureAtlas};
use vellum_text::{TextEngine, TextStyle};
use vellum_theme::Theme;

/// Maximum comfortable line width (logical dp) for wrapped prose paragraphs (~65–72 ch at 14dp).
pub const PROSE_MAX_MEASURE_DP: f32 = 640.0;

/// Hero display text style (`theme.typography.display`, bold, tight tracking/leading).
pub fn style_display(theme: &Theme, color: Option<Color>) -> TextStyle {
    let size = theme.sp(theme.typography.display);
    TextStyle::sans_bold(size, color.unwrap_or(theme.palette.ink_strong))
        .with_line_height(size * theme.typography.line_height_tight)
        .with_letter_spacing(-0.4)
}

/// Primary page heading style (`theme.typography.h1`, bold).
pub fn style_h1(theme: &Theme, color: Option<Color>) -> TextStyle {
    let size = theme.sp(theme.typography.h1);
    TextStyle::sans_bold(size, color.unwrap_or(theme.palette.ink_strong))
        .with_line_height(size * theme.typography.line_height_tight)
        .with_letter_spacing(-0.2)
}

/// Section heading style (`theme.typography.h2`, semibold).
pub fn style_h2(theme: &Theme, color: Option<Color>) -> TextStyle {
    let size = theme.sp(theme.typography.h2);
    TextStyle::sans_semibold(size, color.unwrap_or(theme.palette.ink_strong))
        .with_line_height(size * theme.typography.line_height_tight)
}

/// Card/subsection heading style (`theme.typography.h3`, semibold).
pub fn style_h3(theme: &Theme, color: Option<Color>) -> TextStyle {
    let size = theme.sp(theme.typography.h3);
    TextStyle::sans_semibold(size, color.unwrap_or(theme.palette.ink_strong))
        .with_line_height(size * theme.typography.line_height_tight)
}

/// Default body copy style (`theme.typography.body`, comfortable reading leading).
pub fn style_body(theme: &Theme, color: Option<Color>) -> TextStyle {
    let size = theme.sp(theme.typography.body);
    TextStyle::sans(size, color.unwrap_or(theme.palette.ink))
        .with_line_height(size * theme.typography.line_height_body)
}

/// Secondary/compact body copy style (`theme.typography.body_sm`).
pub fn style_body_sm(theme: &Theme, color: Option<Color>) -> TextStyle {
    let size = theme.sp(theme.typography.body_sm);
    TextStyle::sans(size, color.unwrap_or(theme.palette.ink))
        .with_line_height(size * theme.typography.line_height_body)
}

/// Supporting caption style (`theme.typography.caption`, muted contrast-safe ink).
pub fn style_caption(theme: &Theme, color: Option<Color>) -> TextStyle {
    let size = theme.sp(theme.typography.caption);
    TextStyle::sans_medium(size, color.unwrap_or(theme.palette.ink_muted))
        .with_line_height(size * theme.typography.line_height_body)
}

/// Micro metadata / badge style (`theme.typography.micro`, readable floor).
pub fn style_micro(theme: &Theme, color: Option<Color>) -> TextStyle {
    let size = theme.sp(theme.typography.micro);
    TextStyle::sans_medium(size, color.unwrap_or(theme.palette.ink_muted))
        .with_line_height(size * 1.30)
}

/// Tracked uppercase eyebrow / section overline label (`letter_spacing: 1.4`).
pub fn style_overline(theme: &Theme, color: Option<Color>) -> TextStyle {
    let size = theme.sp(theme.typography.micro.max(10.5));
    TextStyle::sans_bold(size, color.unwrap_or(theme.palette.primary_soft))
        .with_line_height(size * 1.25)
        .with_letter_spacing(1.4)
}

/// Monospace code/telemetry style (`theme.typography.mono`).
pub fn style_mono(theme: &Theme, color: Option<Color>) -> TextStyle {
    let size = theme.sp(theme.typography.mono);
    TextStyle::mono(size, color.unwrap_or(theme.palette.ink))
        .with_line_height(size * theme.typography.line_height_mono)
}

/// Bold tabular monospace readout style for KPI metrics and live telemetry numbers.
pub fn style_metric(theme: &Theme, color: Option<Color>) -> TextStyle {
    let size = theme.sp(theme.typography.h1);
    TextStyle::mono_bold(size, color.unwrap_or(theme.palette.ink_strong))
        .with_line_height(size * 1.15)
}

/// Renders wrapped body prose constrained to `rect.w.min(PROSE_MAX_MEASURE_DP)` so long viewports
/// stay effortless to scan. Returns the measured rendered height in logical pixels.
#[allow(clippy::too_many_arguments)]
pub fn draw_prose(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    copy: &str,
    color_override: Option<Color>,
) -> f32 {
    if rect.is_empty() || copy.is_empty() {
        return 0.0;
    }
    let max_w = rect.w.clamp(40.0, PROSE_MAX_MEASURE_DP);
    let fg = color_override
        .unwrap_or(theme.palette.ink)
        .ensure_contrast(theme.palette.card, if theme.scheme.is_high_contrast() { 7.0 } else { 4.5 });
    let style = style_body(theme, Some(fg));
    let (_, h) = text.measure(copy, style, Some(max_w));
    text.draw(dl, atlas, copy, rect.x, rect.y, Some(max_w), style);
    h
}
