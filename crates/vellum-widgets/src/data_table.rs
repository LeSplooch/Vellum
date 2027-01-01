//! Dense-data table headers, clipped tabular rows, and Tufte KPI strips driven 100% by
//! [`vellum_theme::Theme`]. Designed to pair directly with [`crate::VirtualList`] for
//! O(visible) 100,000+ row analytical tables and operational consoles.

use serde::{Deserialize, Serialize};
use vellum_core::{Color, Point, Rect};
use vellum_render::{CoreIcon, DrawList, IconId, IconRegistry, TextureAtlas};
use vellum_text::{TextEngine, TextStyle};
use vellum_theme::Theme;

use crate::charts::{SeverityTone, SparklineConfig, draw_sparkline, draw_status_pill, measure_status_pill};
use crate::surface::{draw_divider, draw_focus_ring, draw_well};

/// Horizontal alignment inside a [`TableColumn`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ColumnAlign {
    #[default]
    Left,
    Right,
    Center,
}

/// Active sort direction displayed in a sortable [`TableColumn`] header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SortDirection {
    Ascending,
    Descending,
}

impl SortDirection {
    pub const fn toggle(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }
}

/// Declarative column definition for [`draw_table_header`] and [`draw_table_row`].
#[derive(Debug, Clone, Copy)]
pub struct TableColumn<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub weight: f32,
    pub min_width: f32,
    pub align: ColumnAlign,
    pub sortable: bool,
}

impl<'a> TableColumn<'a> {
    pub const fn left(id: &'a str, label: &'a str, weight: f32, min_width: f32) -> Self {
        Self {
            id,
            label,
            weight,
            min_width,
            align: ColumnAlign::Left,
            sortable: true,
        }
    }

    pub const fn right(id: &'a str, label: &'a str, weight: f32, min_width: f32) -> Self {
        Self {
            id,
            label,
            weight,
            min_width,
            align: ColumnAlign::Right,
            sortable: true,
        }
    }

    pub const fn with_sortable(mut self, sortable: bool) -> Self {
        self.sortable = sortable;
        self
    }
}

/// Computes pixel-aligned column [`Rect`]s inside `row_rect` honoring each column's
/// `min_width` and relative `weight`.
pub fn compute_table_column_rects(
    row_rect: Rect,
    columns: &[TableColumn<'_>],
    pad_x: f32,
) -> Vec<Rect> {
    if columns.is_empty() || row_rect.w <= 0.0 {
        return Vec::new();
    }
    let inner_x = row_rect.x + pad_x;
    let inner_w = (row_rect.w - pad_x * 2.0).max(1.0);
    let min_sum: f32 = columns.iter().map(|c| c.min_width.max(16.0)).sum();
    let weight_sum: f32 = columns.iter().map(|c| c.weight.max(0.01)).sum();

    let mut out = Vec::with_capacity(columns.len());
    let mut x = inner_x;
    if inner_w <= min_sum {
        let scale = inner_w / min_sum.max(1.0);
        for col in columns {
            let w = col.min_width.max(16.0) * scale;
            out.push(Rect::new(x, row_rect.y, w, row_rect.h));
            x += w;
        }
    } else {
        let extra = inner_w - min_sum;
        for col in columns {
            let w = col.min_width.max(16.0) + extra * (col.weight.max(0.01) / weight_sum);
            out.push(Rect::new(x, row_rect.y, w, row_rect.h));
            x += w;
        }
    }
    out
}

/// Hit-tests `pos` against sortable header column rects returned by [`draw_table_header`].
pub fn hit_test_table_header(
    col_rects: &[Rect],
    columns: &[TableColumn<'_>],
    pos: Point,
) -> Option<usize> {
    for (i, (r, col)) in col_rects.iter().zip(columns.iter()).enumerate() {
        if col.sortable && r.contains(pos.x, pos.y) {
            return Some(i);
        }
    }
    None
}

/// Draws a sticky dense-data table header bar with sort arrows and hairline bottom rule.
/// Returns the computed column [`Rect`]s for direct click hit-testing.
#[allow(clippy::too_many_arguments)]
pub fn draw_table_header(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    header_rect: Rect,
    columns: &[TableColumn<'_>],
    sort_col: Option<&str>,
    sort_dir: SortDirection,
    hover_pointer: Option<Point>,
) -> Vec<Rect> {
    if header_rect.is_empty() || columns.is_empty() {
        return Vec::new();
    }
    dl.rect(header_rect, theme.palette.pane);
    draw_divider(
        dl,
        theme,
        Rect::new(header_rect.x, header_rect.bottom() - 1.0, header_rect.w, 1.0),
        false,
    );

    let col_rects = compute_table_column_rects(header_rect, columns, 10.0);
    let font_size = theme.sp(theme.typography.micro.max(10.5));

    for (col, col_r) in columns.iter().zip(col_rects.iter()) {
        let is_active = sort_col == Some(col.id);
        let is_hovered = col.sortable && hover_pointer.is_some_and(|p| col_r.contains(p.x, p.y));
        if is_hovered {
            dl.round_rect(col_r.inset(2.0), 4.0, theme.palette.selection.with_alpha(0.3));
        }

        let ink = if is_active {
            theme.palette.primary
        } else if is_hovered {
            theme.palette.ink_strong
        } else {
            theme.palette.ink_muted
        };
        let style = TextStyle::sans_bold(font_size, ink);
        let (tw, th) = text.measure(col.label, style, None);
        let icon_sz = if is_active { 11.0 } else { 0.0 };
        let icon_gap = if is_active { 3.0 } else { 0.0 };
        let total_w = tw + icon_sz + icon_gap;
        let pad = 6.0;

        let start_x = match col.align {
            ColumnAlign::Left => col_r.x + pad,
            ColumnAlign::Right => (col_r.right() - pad - total_w).max(col_r.x + pad),
            ColumnAlign::Center => (col_r.x + (col_r.w - total_w) * 0.5).max(col_r.x + pad),
        };

        dl.push_clip(*col_r);
        text.draw(
            dl,
            atlas,
            col.label,
            start_x,
            col_r.y + (col_r.h - th) * 0.5,
            None,
            style,
        );
        if is_active {
            let chev = match sort_dir {
                SortDirection::Ascending => CoreIcon::ChevronUp,
                SortDirection::Descending => CoreIcon::ChevronDown,
            };
            let ir = Rect::new(
                start_x + tw + icon_gap,
                col_r.y + (col_r.h - icon_sz) * 0.5,
                icon_sz,
                icon_sz,
            );
            dl.icon(atlas, icons, IconId::Core(chev), ir, ink);
        }
        dl.pop_clip();
    }

    col_rects
}

/// Cell content specification for [`draw_table_row`].
#[derive(Debug, Clone, Copy)]
pub struct TableCell<'a> {
    pub text: &'a str,
    pub subtext: Option<&'a str>,
    pub mono: bool,
    pub bold: bool,
    pub muted: bool,
    pub badge_tone: Option<SeverityTone>,
    pub color_override: Option<Color>,
}

impl<'a> TableCell<'a> {
    pub const fn text(text: &'a str) -> Self {
        Self {
            text,
            subtext: None,
            mono: false,
            bold: false,
            muted: false,
            badge_tone: None,
            color_override: None,
        }
    }

    pub const fn mono(text: &'a str) -> Self {
        Self {
            text,
            subtext: None,
            mono: true,
            bold: false,
            muted: false,
            badge_tone: None,
            color_override: None,
        }
    }

    pub const fn badge(text: &'a str, tone: SeverityTone) -> Self {
        Self {
            text,
            subtext: None,
            mono: false,
            bold: true,
            muted: false,
            badge_tone: Some(tone),
            color_override: None,
        }
    }

    pub const fn with_subtext(mut self, subtext: &'a str) -> Self {
        self.subtext = Some(subtext);
        self
    }

    pub const fn with_bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }

    pub const fn with_muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    pub const fn with_color(mut self, color: Color) -> Self {
        self.color_override = Some(color);
        self
    }
}

/// Visual state for [`draw_table_row`].
#[derive(Debug, Clone, Copy, Default)]
pub struct TableRowStyle {
    pub hovered: bool,
    pub selected: bool,
    pub focused: bool,
    pub zebra: bool,
    pub row_index: usize,
}

/// Draws a single compact, clipped, tabular row aligned with `columns`.
#[allow(clippy::too_many_arguments)]
pub fn draw_table_row(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    row_rect: Rect,
    columns: &[TableColumn<'_>],
    cells: &[TableCell<'_>],
    style: &TableRowStyle,
) {
    if row_rect.is_empty() || columns.is_empty() {
        return;
    }

    if style.selected {
        let sel_alpha = if theme.scheme.is_dark() { 0.24 } else { 0.18 };
        dl.rect(row_rect, theme.palette.primary.with_alpha(sel_alpha));
        dl.rect(
            Rect::new(row_rect.x, row_rect.y + 3.0, 3.0, (row_rect.h - 6.0).max(2.0)),
            theme.palette.primary,
        );
    } else if style.hovered {
        dl.rect(row_rect, theme.palette.selection.with_alpha(0.18));
    } else if style.zebra && style.row_index % 2 == 1 {
        dl.rect(
            row_rect,
            theme.palette.well.with_alpha(if theme.scheme.is_dark() { 0.35 } else { 0.45 }),
        );
    }

    // Subtle hairline separator between rows
    dl.rect(
        Rect::new(row_rect.x + 8.0, row_rect.bottom() - 1.0, (row_rect.w - 16.0).max(0.0), 1.0),
        theme.palette.ink_dim.with_alpha(if theme.scheme.is_dark() { 0.18 } else { 0.14 }),
    );

    if style.focused {
        draw_focus_ring(dl, theme, row_rect.inset(1.0), 4.0);
    }

    let col_rects = compute_table_column_rects(row_rect, columns, 10.0);
    let body_sz = theme.sp(theme.typography.caption.min(12.0));
    let sub_sz = theme.sp(theme.typography.micro.max(9.8));
    let pad = 6.0;

    for ((col, col_r), cell) in columns.iter().zip(col_rects.iter()).zip(cells.iter()) {
        dl.push_clip(*col_r);
        if let Some(tone) = cell.badge_tone {
            let pill_sz = measure_status_pill(text, theme, cell.text);
            let px = match col.align {
                ColumnAlign::Left => col_r.x + pad,
                ColumnAlign::Right => (col_r.right() - pad - pill_sz.width).max(col_r.x + pad),
                ColumnAlign::Center => (col_r.x + (col_r.w - pill_sz.width) * 0.5).max(col_r.x + pad),
            };
            let py = col_r.y + (col_r.h - pill_sz.height) * 0.5;
            draw_status_pill(dl, text, atlas, icons, theme, Point::new(px, py), tone, cell.text);
        } else {
            let fg = cell.color_override.unwrap_or(if cell.muted {
                theme.palette.ink_muted
            } else if cell.bold {
                theme.palette.ink_strong
            } else {
                theme.palette.ink
            });
            let ts = match (cell.mono, cell.bold) {
                (true, true) => TextStyle::mono_bold(body_sz, fg),
                (true, false) => TextStyle::mono(body_sz, fg),
                (false, true) => TextStyle::sans_bold(body_sz, fg),
                (false, false) => TextStyle::sans(body_sz, fg),
            };
            let (tw, th) = text.measure(cell.text, ts, None);
            let tx = match col.align {
                ColumnAlign::Left => col_r.x + pad,
                ColumnAlign::Right => (col_r.right() - pad - tw).max(col_r.x + pad),
                ColumnAlign::Center => (col_r.x + (col_r.w - tw) * 0.5).max(col_r.x + pad),
            };
            if let Some(sub) = cell.subtext {
                let ss = TextStyle::mono(sub_sz, theme.palette.ink_muted);
                let (sw, sh) = text.measure(sub, ss, None);
                let top_y = col_r.y + (col_r.h - (th + sh + 1.0)) * 0.5;
                text.draw(dl, atlas, cell.text, tx, top_y, None, ts);
                let sx = match col.align {
                    ColumnAlign::Left => col_r.x + pad,
                    ColumnAlign::Right => (col_r.right() - pad - sw).max(col_r.x + pad),
                    ColumnAlign::Center => (col_r.x + (col_r.w - sw) * 0.5).max(col_r.x + pad),
                };
                text.draw(dl, atlas, sub, sx, top_y + th + 1.0, None, ss);
            } else {
                text.draw(dl, atlas, cell.text, tx, col_r.y + (col_r.h - th) * 0.5, None, ts);
            }
        }
        dl.pop_clip();
    }
}

// ---------------------------------------------------------------------------
// Tufte-Disciplined Dense KPI Strip (Zero Nested Card Clutter)
// ---------------------------------------------------------------------------

/// One KPI readout inside [`draw_kpi_strip`].
#[derive(Debug, Clone, Copy)]
pub struct KpiItem<'a> {
    pub label: &'a str,
    pub value: &'a str,
    pub context: &'a str,
    pub tone: SeverityTone,
    pub sparkline: Option<&'a [f32]>,
}

/// Draws a unified, high-density KPI strip separated by crisp vertical hairlines inside a
/// single recessed well (high data-ink ratio, tabular numerals, embedded GPU sparklines).
#[allow(clippy::too_many_arguments)]
pub fn draw_kpi_strip(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    items: &[KpiItem<'_>],
) {
    if rect.w < 60.0 || rect.h < 48.0 || items.is_empty() {
        return;
    }

    draw_well(dl, theme, rect, theme.radii.panel);

    let cell_w = rect.w / items.len() as f32;
    let label_st = TextStyle::sans_semibold(theme.sp(theme.typography.micro.max(10.5)), theme.palette.ink_muted);
    let val_st = TextStyle::mono_bold(theme.sp(theme.typography.h2.clamp(17.0, 22.0)), theme.palette.ink_strong);
    let ctx_sz = theme.sp(theme.typography.micro.max(10.0));
    let div_col = theme.palette.ink_dim.with_alpha(if theme.scheme.is_dark() { 0.25 } else { 0.18 });

    for (i, item) in items.iter().enumerate() {
        let cx = rect.x + i as f32 * cell_w;
        let cell_r = Rect::new(cx, rect.y, cell_w, rect.h);
        if i > 0 {
            dl.rect(Rect::new(cx.round(), rect.y + 10.0, 1.0, (rect.h - 20.0).max(2.0)), div_col);
        }

        let pad_x = 14.0;
        let pad_y = 10.0;
        let inner_clip = Rect::new(cx, rect.y, (cell_w - 10.0).max(4.0), rect.h);
        dl.push_clip(inner_clip);

        // Label row + small semantic tone dot on left
        let tone_col = item.tone.accent(theme);
        let dot_y = rect.y + pad_y + 4.0;
        dl.round_rect(Rect::new(cx + pad_x, dot_y, 6.0, 6.0), 3.0, tone_col);
        text.draw(dl, atlas, item.label, cx + pad_x + 11.0, rect.y + pad_y, None, label_st);

        // Primary tabular figure
        let val_y = rect.y + pad_y + 18.0;
        text.draw(dl, atlas, item.value, cx + pad_x, val_y, None, val_st);

        // Context / delta line tinted meaningfully for non-neutral tones
        let ctx_ink = if item.tone == SeverityTone::Neutral {
            theme.palette.ink_muted
        } else if tone_col.contrast_ratio(theme.palette.well) >= 4.0 {
            tone_col
        } else {
            theme.palette.ink
        };
        let ctx_st = TextStyle::mono(ctx_sz, ctx_ink);
        let ctx_y = (rect.bottom() - pad_y - 13.0).max(val_y + 24.0);
        text.draw(dl, atlas, item.context, cx + pad_x, ctx_y, None, ctx_st);

        // Optional compact embedded GPU sparkline on right third of wide cells
        if let Some(vals) = item.sparkline
            && cell_w >= 175.0
            && vals.len() >= 2
        {
            let sw = (cell_w * 0.30).clamp(44.0, 82.0);
            let sh = (rect.h * 0.42).clamp(18.0, 32.0);
            let sr = Rect::new(cell_r.right() - pad_x - sw, rect.y + pad_y + 14.0, sw, sh);
            draw_sparkline(dl, theme, sr, vals, tone_col, &SparklineConfig::default());
        }

        dl.pop_clip();
    }
}
