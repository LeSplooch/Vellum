//! Pure-Rust GPU data visualization and semantic status widgets driven 100% by
//! [`vellum_theme::Theme`] and Vellum's analytical FX shader modes 10 & 11.
//!
//! Includes:
//! - [`SeverityTone`] & [`draw_status_pill`] (always glyph + label, never color alone)
//! - [`draw_sparkline`] (compact inline GPU vector trend line + gradient area)
//! - [`draw_area_line_chart`] (multi-series analytical GPU area/line chart with labeled axes,
//!   direct end-of-series labels, and interactive hover crosshair readout)
//! - [`draw_horizontal_bar_chart`] (zero-based sorted horizontal comparison bars with direct
//!   left labels, right-aligned tabular figures, and hover hit-testing)

use serde::{Deserialize, Serialize};
use vellum_core::{Color, Point, Rect, Size};
use vellum_render::{CoreIcon, DrawList, IconRegistry, TextureAtlas};
use vellum_text::{TextEngine, TextStyle};
use vellum_theme::Theme;

use crate::surface::{contrasting_ink, draw_well};

// ---------------------------------------------------------------------------
// Ordered Severity Ramp & Accessible Status Pills (glyph + label, never color alone)
// ---------------------------------------------------------------------------

/// Ordered semantic severity ramp mapped strictly from [`vellum_theme::Theme`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
pub enum SeverityTone {
    Critical = 0,
    Warning = 1,
    Info = 2,
    Ok = 3,
    #[default]
    Neutral = 4,
}

impl SeverityTone {
    /// Primary accent color for this tone under `theme`.
    pub fn accent(self, theme: &Theme) -> Color {
        match self {
            Self::Critical => theme.palette.danger,
            Self::Warning => theme.palette.warning,
            Self::Info => theme.palette.info,
            Self::Ok => theme.palette.success,
            Self::Neutral => theme.palette.ink_muted,
        }
    }

    /// Subtle tinted pill background color adapted for dark, light, and high-contrast schemes.
    pub fn pill_bg(self, theme: &Theme) -> Color {
        let base = self.accent(theme);
        if theme.scheme.is_high_contrast() {
            return theme.palette.well;
        }
        let alpha = if theme.scheme.is_dark() { 0.18 } else { 0.14 };
        theme.palette.card.lerp(base, alpha)
    }

    /// Border color ensuring crisp separation across every color scheme.
    pub fn pill_border(self, theme: &Theme) -> Color {
        let base = self.accent(theme);
        if theme.scheme.is_high_contrast() {
            base
        } else {
            base.with_alpha(if theme.scheme.is_dark() { 0.42 } else { 0.36 })
        }
    }

    /// Text/icon foreground ink maintaining high contrast on [`Self::pill_bg`].
    pub fn pill_ink(self, theme: &Theme) -> Color {
        let bg = self.pill_bg(theme);
        let accent = self.accent(theme);
        if accent.contrast_ratio(bg) >= 4.5 {
            accent
        } else {
            contrasting_ink(theme, bg)
        }
    }

    /// Non-color second channel icon paired with every status pill.
    pub const fn icon(self) -> CoreIcon {
        match self {
            Self::Critical => CoreIcon::Error,
            Self::Warning => CoreIcon::Warning,
            Self::Info => CoreIcon::Info,
            Self::Ok => CoreIcon::Check,
            Self::Neutral => CoreIcon::Terminal,
        }
    }
}

/// Measures the exact bounding [`Size`] of a [`draw_status_pill`].
pub fn measure_status_pill(text: &mut TextEngine, theme: &Theme, label: &str) -> Size {
    let font_size = theme.sp(theme.typography.micro.max(10.5));
    let style = TextStyle::sans_bold(font_size, Color::TRANSPARENT);
    let (tw, th) = if label.is_empty() {
        (0.0, style.effective_line_height())
    } else {
        text.measure(label, style, None)
    };
    let icon_sz = (font_size + 1.5).clamp(11.0, 15.0);
    let pad_x = 7.0;
    let gap = if label.is_empty() { 0.0 } else { 4.5 };
    let w = (pad_x * 2.0 + icon_sz + gap + tw).max(22.0);
    let h = (th.max(icon_sz) + 5.0).max(20.0);
    Size::new(w, h)
}

/// Draws a WCAG-compliant semantic status pill combining a crisp vector [`CoreIcon`]
/// with a bold text label (never conveying state by color alone).
#[allow(clippy::too_many_arguments)]
pub fn draw_status_pill(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    anchor: impl Into<Point>,
    tone: SeverityTone,
    label: &str,
) -> Rect {
    let origin = anchor.into();
    let size = measure_status_pill(text, theme, label);
    let rect = Rect::new(origin.x, origin.y, size.width, size.height);
    let radius = theme.radii.badge.min(rect.h * 0.5);

    let bg = tone.pill_bg(theme);
    let border = tone.pill_border(theme);
    let fg = tone.pill_ink(theme);
    let bw = if theme.scheme.is_high_contrast() { 1.5 } else { 1.0 };

    dl.rect_bordered(rect, radius, bg, bw, border);

    let font_size = theme.sp(theme.typography.micro.max(10.5));
    let icon_sz = (font_size + 1.5).clamp(11.0, 15.0);
    let icon_rect = Rect::new(
        rect.x + 7.0,
        rect.y + (rect.h - icon_sz) * 0.5,
        icon_sz,
        icon_sz,
    );
    let icon_id = vellum_render::IconId::Core(tone.icon());
    dl.icon(atlas, icons, icon_id, icon_rect, fg);

    if !label.is_empty() {
        let style = TextStyle::sans_bold(font_size, fg);
        let (_, th) = text.measure(label, style, None);
        let tx = icon_rect.right() + 4.5;
        let ty = rect.y + (rect.h - th) * 0.5;
        text.draw(dl, atlas, label, tx, ty, None, style);
    }

    rect
}

// ---------------------------------------------------------------------------
// Compact Inline GPU Sparkline
// ---------------------------------------------------------------------------

/// Visual configuration for [`draw_sparkline`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SparklineConfig {
    pub stroke_width: f32,
    pub fill_area: bool,
    pub show_end_dot: bool,
    pub zero_baseline: bool,
}

impl Default for SparklineConfig {
    fn default() -> Self {
        Self {
            stroke_width: 1.75,
            fill_area: true,
            show_end_dot: true,
            zero_baseline: false,
        }
    }
}

/// Renders an analytical GPU vector sparkline inside `rect` using Vellum FX modes 10 & 11.
pub fn draw_sparkline(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    values: &[f32],
    color: Color,
    config: &SparklineConfig,
) {
    if rect.w < 4.0 || rect.h < 4.0 || values.is_empty() {
        return;
    }

    let mut min_v = if config.zero_baseline { 0.0_f32 } else { f32::INFINITY };
    let mut max_v = f32::NEG_INFINITY;
    let mut valid_count = 0usize;
    for &v in values {
        if v.is_finite() {
            min_v = min_v.min(v);
            max_v = max_v.max(v);
            valid_count += 1;
        }
    }
    if valid_count == 0 {
        return;
    }
    if (max_v - min_v).abs() < 1e-6 {
        min_v -= 0.5;
        max_v += 0.5;
    }
    let pad_y = (config.stroke_width + 2.0).min(rect.h * 0.25);
    let plot_h = (rect.h - pad_y * 2.0).max(1.0);
    let base_y = rect.bottom() - 1.0;

    if values.len() == 1 {
        let mid_y = rect.y + rect.h * 0.5;
        dl.line_segment(rect.x, mid_y, rect.right(), mid_y, config.stroke_width, color);
        return;
    }

    let step_x = rect.w / (values.len() - 1) as f32;
    let mut prev: Option<(f32, f32)> = None;
    let mut last_pt: Option<(f32, f32)> = None;
    let top_fill = color.with_alpha(if theme.scheme.is_dark() { 0.24 } else { 0.18 });
    let bot_fill = color.with_alpha(0.0);

    dl.push_clip(rect);
    for (i, &raw) in values.iter().enumerate() {
        if !raw.is_finite() {
            prev = None;
            continue;
        }
        let x = rect.x + i as f32 * step_x;
        let norm = ((raw - min_v) / (max_v - min_v)).clamp(0.0, 1.0);
        let y = rect.y + pad_y + (1.0 - norm) * plot_h;
        if let Some((px, py)) = prev {
            if config.fill_area {
                dl.area_trapezoid(px, py, x, y, base_y, top_fill, bot_fill);
            }
            dl.line_segment(px, py, x, y, config.stroke_width, color);
        }
        prev = Some((x, y));
        last_pt = Some((x, y));
    }

    if config.show_end_dot
        && let Some((lx, ly)) = last_pt
    {
        let r = (config.stroke_width * 1.45).clamp(2.2, 4.0);
        dl.round_rect(Rect::new(lx - r, ly - r, r * 2.0, r * 2.0), r, color);
    }
    dl.pop_clip();
}

// ---------------------------------------------------------------------------
// Multi-Series Analytical GPU Area / Line Chart
// ---------------------------------------------------------------------------

/// One time-aligned data series rendered inside [`draw_area_line_chart`].
#[derive(Debug, Clone, Copy)]
pub struct ChartSeries<'a> {
    pub label: &'a str,
    pub values: &'a [f32],
    pub color: Color,
    pub fill_area: bool,
    pub stroke_width: f32,
}

impl<'a> ChartSeries<'a> {
    pub const fn new(label: &'a str, values: &'a [f32], color: Color) -> Self {
        Self {
            label,
            values,
            color,
            fill_area: false,
            stroke_width: 2.0,
        }
    }

    pub const fn with_area(mut self, fill_area: bool) -> Self {
        self.fill_area = fill_area;
        self
    }

    pub const fn with_stroke(mut self, stroke_width: f32) -> Self {
        self.stroke_width = stroke_width;
        self
    }
}

/// Configuration for [`draw_area_line_chart`].
#[derive(Debug, Clone, Copy)]
pub struct AreaLineChartConfig<'a> {
    pub unit_prefix: &'a str,
    pub unit_suffix: &'a str,
    pub decimals: usize,
    pub zero_baseline: bool,
    pub show_grid: bool,
    pub show_direct_labels: bool,
    pub x_labels: &'a [&'a str],
    pub hover_pointer: Option<Point>,
    pub empty_message: &'a str,
}

impl<'a> Default for AreaLineChartConfig<'a> {
    fn default() -> Self {
        Self {
            unit_prefix: "",
            unit_suffix: "",
            decimals: 0,
            zero_baseline: true,
            show_grid: true,
            show_direct_labels: true,
            x_labels: &[],
            hover_pointer: None,
            empty_message: "No telemetry points in selected window",
        }
    }
}

/// Interactive hit-test output returned by [`draw_area_line_chart`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AreaLineChartHit {
    pub plot_rect: Rect,
    pub hovered_index: Option<usize>,
}

fn format_axis_val(val: f32, prefix: &str, suffix: &str, decimals: usize) -> String {
    if !val.is_finite() {
        return "-".to_string();
    }
    if decimals == 0 {
        if val.abs() >= 1_000_000.0 {
            format!("{prefix}{:.1}M{suffix}", val / 1_000_000.0)
        } else if val.abs() >= 10_000.0 {
            format!("{prefix}{:.1}k{suffix}", val / 1_000.0)
        } else {
            format!("{prefix}{:.0}{suffix}", val.round())
        }
    } else {
        format!("{prefix}{val:.decimals$}{suffix}")
    }
}

/// Draws a multi-series analytical GPU area/line chart with labeled Y ticks, subtle gridlines,
/// direct series end labels, and an interactive hover crosshair + readout pill.
#[allow(clippy::too_many_arguments)]
pub fn draw_area_line_chart(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    series: &[ChartSeries<'_>],
    config: &AreaLineChartConfig<'_>,
) -> AreaLineChartHit {
    if rect.w < 60.0 || rect.h < 48.0 {
        return AreaLineChartHit {
            plot_rect: Rect::ZERO,
            hovered_index: None,
        };
    }

    draw_well(dl, theme, rect, theme.radii.well);

    let max_points = series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    let mut min_v = if config.zero_baseline { 0.0_f32 } else { f32::INFINITY };
    let mut max_v = f32::NEG_INFINITY;
    let mut any_finite = false;

    for s in series {
        for &v in s.values {
            if v.is_finite() {
                min_v = min_v.min(v);
                max_v = max_v.max(v);
                any_finite = true;
            }
        }
    }

    let axis_style = TextStyle::mono(theme.sp(theme.typography.micro.max(10.0)), theme.palette.ink_muted);

    if !any_finite || max_points == 0 {
        let empty_style = TextStyle::sans(theme.sp(theme.typography.caption), theme.palette.ink_muted);
        let (ew, eh) = text.measure(config.empty_message, empty_style, None);
        text.draw(
            dl,
            atlas,
            config.empty_message,
            rect.x + (rect.w - ew) * 0.5,
            rect.y + (rect.h - eh) * 0.5,
            None,
            empty_style,
        );
        return AreaLineChartHit {
            plot_rect: rect.inset(12.0),
            hovered_index: None,
        };
    }

    if (max_v - min_v).abs() < 1e-6 {
        if config.zero_baseline && min_v >= 0.0 {
            max_v = (max_v * 1.25).max(1.0);
        } else {
            min_v -= 0.5;
            max_v += 0.5;
        }
    } else {
        // Add 8% top headroom so peak strokes never kiss the top clip boundary.
        max_v += (max_v - min_v) * 0.08;
    }

    let left_pad = 54.0;
    let right_pad = if config.show_direct_labels && series.len() <= 4 {
        76.0
    } else {
        14.0
    };
    let top_pad = 14.0;
    let bottom_pad = 24.0;
    let plot_rect = Rect::new(
        rect.x + left_pad,
        rect.y + top_pad,
        (rect.w - left_pad - right_pad).max(12.0),
        (rect.h - top_pad - bottom_pad).max(12.0),
    );

    // 1. Horizontal gridlines & right-aligned tabular Y ticks
    let tick_count = 3usize;
    let grid_col = theme.palette.ink_dim.with_alpha(if theme.scheme.is_dark() { 0.24 } else { 0.18 });
    for t in 0..=tick_count {
        let frac = t as f32 / tick_count as f32;
        let y = plot_rect.y + (1.0 - frac) * plot_rect.h;
        if config.show_grid {
            dl.rect(Rect::new(plot_rect.x, y.round(), plot_rect.w, 1.0), grid_col);
        }
        let val = min_v + frac * (max_v - min_v);
        let label = format_axis_val(val, config.unit_prefix, config.unit_suffix, config.decimals);
        let (lw, lh) = text.measure(&label, axis_style, None);
        let tx = (plot_rect.x - 8.0 - lw).max(rect.x + 4.0);
        text.draw(dl, atlas, &label, tx, y - lh * 0.5, None, axis_style);
    }

    // 2. X-axis boundary labels (start, mid, end)
    if !config.x_labels.is_empty() {
        let n = config.x_labels.len();
        let indices: Vec<usize> = if n <= 2 {
            (0..n).collect()
        } else {
            vec![0, n / 2, n - 1]
        };
        let label_y = plot_rect.bottom() + 6.0;
        for idx in indices {
            let lbl = config.x_labels[idx];
            if lbl.is_empty() {
                continue;
            }
            let (lw, _) = text.measure(lbl, axis_style, None);
            let frac = if n <= 1 { 0.0 } else { idx as f32 / (n - 1) as f32 };
            let cx = plot_rect.x + frac * plot_rect.w;
            let tx = (cx - lw * 0.5).clamp(plot_rect.x, (plot_rect.right() - lw).max(plot_rect.x));
            text.draw(dl, atlas, lbl, tx, label_y, None, axis_style);
        }
    }

    // 3. Plot area fills first, then crisp GPU polylines
    let base_y = plot_rect.bottom();
    let step_x = if max_points <= 1 {
        0.0
    } else {
        plot_rect.w / (max_points - 1) as f32
    };

    dl.push_clip(plot_rect.expand(2.0));
    for s in series {
        if !s.fill_area || s.values.len() < 2 {
            continue;
        }
        let top_col = s.color.with_alpha(if theme.scheme.is_dark() { 0.22 } else { 0.16 });
        let bot_col = s.color.with_alpha(0.0);
        let mut prev: Option<(f32, f32)> = None;
        for (i, &raw) in s.values.iter().enumerate() {
            if !raw.is_finite() {
                prev = None;
                continue;
            }
            let x = plot_rect.x + i as f32 * step_x;
            let norm = ((raw - min_v) / (max_v - min_v)).clamp(0.0, 1.0);
            let y = plot_rect.y + (1.0 - norm) * plot_rect.h;
            if let Some((px, py)) = prev {
                dl.area_trapezoid(px, py, x, y, base_y, top_col, bot_col);
            }
            prev = Some((x, y));
        }
    }

    let mut end_labels: Vec<(f32, &str, Color)> = Vec::new();
    for s in series {
        let mut prev: Option<(f32, f32)> = None;
        let mut last_pt: Option<(f32, f32)> = None;
        for (i, &raw) in s.values.iter().enumerate() {
            if !raw.is_finite() {
                prev = None;
                continue;
            }
            let x = plot_rect.x + i as f32 * step_x;
            let norm = ((raw - min_v) / (max_v - min_v)).clamp(0.0, 1.0);
            let y = plot_rect.y + (1.0 - norm) * plot_rect.h;
            if let Some((px, py)) = prev {
                dl.line_segment(px, py, x, y, s.stroke_width, s.color);
            } else if s.values.len() == 1 {
                dl.round_rect(Rect::new(x - 3.0, y - 3.0, 6.0, 6.0), 3.0, s.color);
            }
            prev = Some((x, y));
            last_pt = Some((x, y));
        }
        if let Some((_, ly)) = last_pt {
            end_labels.push((ly, s.label, s.color));
        }
    }
    dl.pop_clip();

    // 4. Direct end-of-series labels (collision-resolved vertically)
    if config.show_direct_labels && !end_labels.is_empty() && right_pad >= 40.0 {
        end_labels.sort_by(|a, b| a.0.total_cmp(&b.0));
        let min_gap = 14.0_f32;
        let mut last_y = plot_rect.y - min_gap;
        for (raw_y, label, col) in end_labels {
            let y = raw_y.max(last_y + min_gap).min(plot_rect.bottom() - 6.0);
            last_y = y;
            let ink = if col.contrast_ratio(theme.palette.well) >= 3.0 {
                col
            } else {
                theme.palette.ink
            };
            let st = TextStyle::sans_bold(theme.sp(theme.typography.micro.max(10.0)), ink);
            let (_, lh) = text.measure(label, st, None);
            text.draw(
                dl,
                atlas,
                label,
                plot_rect.right() + 8.0,
                y - lh * 0.5,
                Some((right_pad - 12.0).max(20.0)),
                st,
            );
        }
    }

    // 5. Interactive hover crosshair + value readout pill
    let hovered_index = config.hover_pointer.and_then(|pt| {
        if !plot_rect.contains(pt.x, pt.y) || max_points == 0 {
            return None;
        }
        if max_points == 1 {
            return Some(0);
        }
        let rel = ((pt.x - plot_rect.x) / plot_rect.w).clamp(0.0, 1.0);
        Some(((rel * (max_points - 1) as f32).round() as usize).min(max_points - 1))
    });

    if let Some(hi) = hovered_index {
        let cx = plot_rect.x + hi as f32 * step_x;
        let guide_col = theme.palette.ink_muted.with_alpha(0.55);
        dl.rect(Rect::new(cx.round(), plot_rect.y, 1.0, plot_rect.h), guide_col);

        let mut readout_parts: Vec<String> = Vec::new();
        if let Some(xl) = config.x_labels.get(hi)
            && !xl.is_empty()
        {
            readout_parts.push((*xl).to_string());
        }
        for s in series {
            if let Some(&v) = s.values.get(hi)
                && v.is_finite()
            {
                let norm = ((v - min_v) / (max_v - min_v)).clamp(0.0, 1.0);
                let cy = plot_rect.y + (1.0 - norm) * plot_rect.h;
                dl.round_rect(
                    Rect::new(cx - 4.5, cy - 4.5, 9.0, 9.0),
                    4.5,
                    theme.palette.card,
                );
                dl.round_rect(Rect::new(cx - 3.0, cy - 3.0, 6.0, 6.0), 3.0, s.color);
                let fv = format_axis_val(v, config.unit_prefix, config.unit_suffix, config.decimals);
                readout_parts.push(format!("{}: {fv}", s.label));
            }
        }

        if !readout_parts.is_empty() {
            let readout = readout_parts.join("  ·  ");
            let pill_style = TextStyle::mono(theme.sp(theme.typography.micro.max(10.0)), theme.palette.ink_strong);
            let (rw, rh) = text.measure(&readout, pill_style, None);
            let pw = (rw + 14.0).min(plot_rect.w);
            let ph = rh + 8.0;
            let px = (cx + 10.0).min(plot_rect.right() - pw).max(plot_rect.x);
            let py = plot_rect.y + 4.0;
            dl.rect_bordered(
                Rect::new(px, py, pw, ph),
                6.0,
                theme.palette.elevated,
                1.0,
                theme.surfaces.z3_elevated.border_color,
            );
            text.draw(dl, atlas, &readout, px + 7.0, py + 4.0, Some(pw - 14.0), pill_style);
        }
    }

    AreaLineChartHit {
        plot_rect,
        hovered_index,
    }
}

// ---------------------------------------------------------------------------
// Zero-Based Sorted Horizontal Comparison Bar Chart
// ---------------------------------------------------------------------------

/// One row rendered inside [`draw_horizontal_bar_chart`].
#[derive(Debug, Clone, Copy)]
pub struct BarChartItem<'a> {
    pub label: &'a str,
    pub value: f32,
    pub value_text: &'a str,
    pub secondary_text: Option<&'a str>,
    pub color: Color,
}

/// Visual layout config for [`draw_horizontal_bar_chart`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HorizontalBarChartConfig {
    pub max_value_override: Option<f32>,
    pub row_height: f32,
    pub bar_height: f32,
    pub label_width: f32,
    pub value_width: f32,
    pub hover_pointer: Option<Point>,
}

impl Default for HorizontalBarChartConfig {
    fn default() -> Self {
        Self {
            max_value_override: None,
            row_height: 28.0,
            bar_height: 8.0,
            label_width: 150.0,
            value_width: 82.0,
            hover_pointer: None,
        }
    }
}

/// Draws zero-based horizontal comparison bars with direct left labels, right-aligned tabular
/// values, and hover hit-testing. Returns the hovered item index when `hover_pointer` hits a row.
#[allow(clippy::too_many_arguments)]
pub fn draw_horizontal_bar_chart(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    items: &[BarChartItem<'_>],
    config: &HorizontalBarChartConfig,
) -> Option<usize> {
    if rect.w < 80.0 || rect.h < 20.0 || items.is_empty() {
        return None;
    }

    let max_val = config
        .max_value_override
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or_else(|| {
            items
                .iter()
                .map(|i| if i.value.is_finite() { i.value.max(0.0) } else { 0.0 })
                .fold(0.0_f32, f32::max)
                .max(1.0)
        });

    let label_w = config.label_width.min(rect.w * 0.42);
    let val_w = config.value_width.min(rect.w * 0.28);
    let bar_x = rect.x + label_w + 8.0;
    let bar_w = (rect.w - label_w - val_w - 20.0).max(16.0);
    let row_h = config.row_height.max(20.0);
    let bar_h = config.bar_height.clamp(4.0, row_h * 0.55);

    let label_style = TextStyle::mono(theme.sp(theme.typography.caption.min(11.5)), theme.palette.ink);
    let val_style = TextStyle::mono_bold(theme.sp(theme.typography.caption.min(11.5)), theme.palette.ink_strong);
    let sub_style = TextStyle::mono(theme.sp(theme.typography.micro.max(9.5)), theme.palette.ink_muted);
    let track_col = theme.palette.well;

    let mut hovered_idx = None;
    dl.push_clip(rect);
    for (idx, item) in items.iter().enumerate() {
        let ry = rect.y + idx as f32 * row_h;
        if ry + row_h > rect.bottom() + 2.0 {
            break;
        }
        let row_rect = Rect::new(rect.x, ry, rect.w, row_h);
        let is_hovered = config.hover_pointer.is_some_and(|p| row_rect.contains(p.x, p.y));
        if is_hovered {
            hovered_idx = Some(idx);
            dl.round_rect(row_rect, 5.0, theme.palette.selection.with_alpha(0.35));
        }

        // Left clipped label
        let (_, lh) = text.measure(item.label, label_style, Some(label_w - 6.0));
        dl.push_clip(Rect::new(rect.x + 4.0, ry, label_w - 4.0, row_h));
        text.draw(
            dl,
            atlas,
            item.label,
            rect.x + 4.0,
            ry + (row_h - lh) * 0.5,
            None,
            label_style,
        );
        dl.pop_clip();

        // Zero-based bar track + fill
        let by = ry + (row_h - bar_h) * 0.5;
        let radius = bar_h * 0.5;
        dl.round_rect(Rect::new(bar_x, by, bar_w, bar_h), radius, track_col);
        let pct = if item.value.is_finite() {
            (item.value.max(0.0) / max_val).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let fill_w = (bar_w * pct).max(if item.value > 0.0 { bar_h } else { 0.0 });
        if fill_w > 0.5 {
            dl.round_rect(Rect::new(bar_x, by, fill_w, bar_h), radius, item.color);
        }

        // Right-aligned tabular value (+ optional secondary badge)
        let (vw, vh) = text.measure(item.value_text, val_style, None);
        let vx = (rect.right() - 4.0 - vw).max(bar_x + bar_w + 4.0);
        if let Some(sec) = item.secondary_text {
            let (sw, sh) = text.measure(sec, sub_style, None);
            let top_y = ry + (row_h - (vh + sh - 2.0)) * 0.5;
            text.draw(dl, atlas, item.value_text, vx, top_y, None, val_style);
            let sx = (rect.right() - 4.0 - sw).max(bar_x + bar_w + 4.0);
            text.draw(dl, atlas, sec, sx, top_y + vh - 2.0, None, sub_style);
        } else {
            text.draw(dl, atlas, item.value_text, vx, ry + (row_h - vh) * 0.5, None, val_style);
        }
    }
    dl.pop_clip();
    hovered_idx
}
