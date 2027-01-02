//! Reusable Space-HUD Workbench & Live Checklist Primitives for Vellum.
//!
//! Designed for dual-audience clarity: crisp `Display` HUD chrome (`TextStyle::display_bold`),
//! ultra-legible humanist `Sans` body prose (`TextStyle::prose`, 14–15px, 1.50 line-height),
//! and `Mono` tabular code/diff telemetry (`TextStyle::mono`).
//!
//! Includes:
//! - [`draw_hud_checklist`] — Animated live checklist / to-do board with compact collapsed bar,
//!   progress ring + segmented meter, pulsing active rail, spring checkmark completion sweep, and
//!   optional technical detail line.
//! - [`draw_hud_tab_bar`] — Animated segmented command tab bar with sliding accent pill, live
//!   badge counts, and keyboard-focus highlight.
//! - [`draw_hud_diff_viewer`] & [`parse_unified_diff`] — Structured unified diff / code block
//!   viewer with line-number gutter, `+` / `-` tinted rails, hunk headers, and `+/-` badge pills.
//! - [`draw_hud_kv_grid`] & [`draw_hud_inspector_row`] — Responsive key-value telemetry grid and
//!   expandable structured inspector row.
//! - [`draw_hud_preview_banner`] — Subtle holo-pill preview-mode indicator bar with exit action.

use std::f32::consts::{FRAC_PI_2, TAU};

use vellum_core::{Color, Point, Rect};
use vellum_render::{CoreIcon, DrawList, IconId, IconRegistry, TextureAtlas};
use vellum_text::{TextEngine, TextStyle};
use vellum_theme::Theme;

use crate::hud::{
    ChamferMask, HudMeterConfig, draw_hud_badge_fitted, draw_hud_meter, fit_hud_single_line,
};
use crate::surface::contrasting_ink;

fn readable_accent(theme: &Theme, candidate: Color, bg: Color) -> Color {
    let min_ratio = if theme.scheme.is_high_contrast() {
        7.0
    } else {
        4.5
    };
    if candidate.contrast_ratio(bg) >= min_ratio {
        return candidate;
    }
    if theme.palette.primary_soft.contrast_ratio(bg) >= min_ratio {
        return theme.palette.primary_soft;
    }
    contrasting_ink(theme, bg)
}

// ============================================================================
// 1. Animated Live Checklist / To-Do Progress Widget
// ============================================================================

/// Execution status of a single checklist item inside [`draw_hud_checklist`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudChecklistStatus {
    Pending,
    InProgress,
    Done,
    Skipped,
    Failed,
}

/// One step rendered inside [`draw_hud_checklist`].
#[derive(Debug, Clone, Copy)]
pub struct HudChecklistItem<'a> {
    pub label: &'a str,
    /// Optional secondary detail line (rendered only when [`HudChecklistConfig::show_details`] is true).
    pub detail: Option<&'a str>,
    pub status: HudChecklistStatus,
    /// Optional `0.0..=1.0` completion sweep animation progress when recently ticked `Done`.
    pub completion_pulse_t: Option<f32>,
}

impl<'a> HudChecklistItem<'a> {
    pub const fn new(label: &'a str, status: HudChecklistStatus) -> Self {
        Self {
            label,
            detail: None,
            status,
            completion_pulse_t: None,
        }
    }

    pub const fn with_detail(mut self, detail: Option<&'a str>) -> Self {
        self.detail = detail;
        self
    }

    pub const fn with_completion_pulse(mut self, t: Option<f32>) -> Self {
        self.completion_pulse_t = t;
        self
    }
}

/// Configuration for [`draw_hud_checklist`].
#[derive(Debug, Clone, Copy)]
pub struct HudChecklistConfig<'a> {
    pub title: &'a str,
    /// Optional plain-English summary line (e.g. `"3 of 5 done — testing the new layout"`).
    /// When `None`, auto-synthesizes `"X of Y done"`.
    pub status_line: Option<&'a str>,
    /// Renders a sleek single-line collapsible summary bar instead of the expanded list.
    pub compact: bool,
    /// Whether to display each item's optional `detail` line beneath `label`.
    pub show_details: bool,
    /// Whether the header displays a collapse/expand affordance returning `toggle_rect`.
    pub collapsible: bool,
    pub toggle_hovered: bool,
    /// Comfortable reading font size for checklist item labels (defaults to `14.5`).
    pub label_font_size: f32,
    pub time_secs: f32,
    pub animate: bool,
    pub accent_override: Option<Color>,
    pub highlight_override: Option<Color>,
}

impl<'a> Default for HudChecklistConfig<'a> {
    fn default() -> Self {
        Self {
            title: "PROGRESS",
            status_line: None,
            compact: false,
            show_details: false,
            collapsible: false,
            toggle_hovered: false,
            label_font_size: 14.5,
            time_secs: 0.0,
            animate: true,
            accent_override: None,
            highlight_override: None,
        }
    }
}

/// Computed layout & hit rectangles returned by [`draw_hud_checklist`].
#[derive(Debug, Clone, PartialEq)]
pub struct HudChecklistLayout {
    pub outer_rect: Rect,
    pub toggle_rect: Option<Rect>,
    pub item_rects: Vec<Rect>,
    pub total_height: f32,
}

/// Draws a subtle left-to-right celebratory accent sweep across `rect` when a checklist item
/// transitions to `Done` (`progress_01` in `0.0..=1.0`). Respects `reduced_motion` cleanly.
pub fn draw_hud_completion_pulse(
    dl: &mut DrawList,
    rect: Rect,
    color: Color,
    progress_01: f32,
    reduced_motion: bool,
) {
    if reduced_motion || rect.is_empty() {
        return;
    }
    let p = progress_01.clamp(0.0, 1.0);
    if p <= 0.005 || p >= 0.995 {
        return;
    }
    let env = (p * std::f32::consts::PI).sin().clamp(0.0, 1.0);
    let sweep_w = (rect.w * 0.42).clamp(32.0, 140.0);
    let sx = rect.x - sweep_w + p * (rect.w + sweep_w);
    dl.push_clip(rect);
    dl.rect_gradient(
        Rect::new(sx, rect.y, sweep_w, rect.h),
        0.0,
        color.with_alpha(0.0),
        color.with_alpha(0.16 * env),
    );
    dl.rect(
        Rect::new(rect.x, rect.y + 3.0, 3.0, (rect.h - 6.0).max(4.0)),
        color.with_alpha(0.85 * env),
    );
    dl.pop_clip();
}

/// Draws an ultra-readable, animated live checklist / to-do board in either expanded board mode
/// or compact single-line pinned progress bar mode.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_checklist(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    items: &[HudChecklistItem<'_>],
    config: &HudChecklistConfig<'_>,
) -> HudChecklistLayout {
    if w < 80.0 {
        return HudChecklistLayout {
            outer_rect: Rect::ZERO,
            toggle_rect: None,
            item_rects: Vec::new(),
            total_height: 0.0,
        };
    }

    let accent = config.accent_override.unwrap_or(theme.palette.primary);
    let gold = config.highlight_override.unwrap_or(theme.palette.warning);
    let surface = theme
        .palette
        .card
        .with_alpha(if theme.scheme.is_dark() { 0.96 } else { 0.98 });
    let total = items.len();
    let done_count = items
        .iter()
        .filter(|i| i.status == HudChecklistStatus::Done)
        .count();
    let active_item = items
        .iter()
        .find(|i| i.status == HudChecklistStatus::InProgress);
    let has_failed = items
        .iter()
        .any(|i| i.status == HudChecklistStatus::Failed);
    let progress_01 = if total == 0 {
        0.0
    } else {
        (done_count as f32 + if active_item.is_some() { 0.35 } else { 0.0 }) / total as f32
    }
    .clamp(0.0, 1.0);

    let ring_accent = if has_failed {
        theme.palette.danger
    } else if total > 0 && done_count == total {
        theme.palette.success
    } else if active_item.is_some() {
        accent
    } else {
        gold
    };

    let auto_status = if total == 0 {
        "No steps yet".to_string()
    } else if let Some(act) = active_item {
        format!("{done_count} of {total} done — {}", act.label)
    } else if done_count == total {
        format!("All {total} steps completed")
    } else if has_failed {
        format!("{done_count} of {total} done — paused on an issue")
    } else {
        format!("{done_count} of {total} done")
    };
    let status_text = config.status_line.unwrap_or(&auto_status);

    // Compact single-line pinned progress bar mode
    if config.compact {
        let bar_h = 42.0;
        let outer = Rect::new(x, y, w, bar_h);
        dl.chamfer_rect(
            outer,
            7.0,
            surface,
            1.0,
            ring_accent.with_alpha(if config.toggle_hovered { 0.72 } else { 0.40 }),
            ChamferMask::DIAGONAL,
        );
        dl.rect(
            Rect::new(outer.x, outer.y + 7.0, 2.5, (bar_h - 14.0).max(4.0)),
            ring_accent,
        );

        let pad_x = 14.0;
        // Mini ring
        let rsz = 22.0;
        let ring_r = Rect::new(x + pad_x, y + (bar_h - rsz) * 0.5, rsz, rsz);
        dl.arc_ring(
            ring_r,
            -FRAC_PI_2,
            TAU,
            2.4,
            theme.palette.well,
            theme.palette.well,
        );
        if progress_01 > 0.01 {
            dl.arc_ring(
                ring_r,
                -FRAC_PI_2,
                TAU * progress_01,
                2.6,
                ring_accent,
                gold.lerp(ring_accent, 0.5),
            );
        }
        let pct_lbl = format!("{done_count}/{total}");
        let cnt_st = TextStyle::mono_semibold(theme.sp(10.5), readable_accent(theme, ring_accent, surface));
        let (cw, ch) = text.measure(&pct_lbl, cnt_st, None);
        let cnt_x = ring_r.right() + 10.0;
        text.draw(dl, atlas, &pct_lbl, cnt_x, y + (bar_h - ch) * 0.5, None, cnt_st);

        let right_reserve = if config.collapsible { 36.0 } else { 14.0 };
        let meter_w = if w >= 420.0 { 96.0 } else { 0.0 };
        let status_x = cnt_x + cw + 12.0;
        let status_max_w = (outer.right() - right_reserve - meter_w - status_x - 10.0).max(40.0);
        let st_spec = TextStyle::sans_medium(theme.sp(13.0), theme.palette.ink_strong);
        let disp = text.truncate_to_width(status_text, st_spec, status_max_w, "…");
        let (_, sth) = text.measure(&disp, st_spec, None);
        text.draw(
            dl,
            atlas,
            &disp,
            status_x,
            y + (bar_h - sth) * 0.5,
            None,
            st_spec,
        );

        if meter_w > 0.0 {
            let mut mcfg = HudMeterConfig::from_theme(theme);
            mcfg.segments = total.clamp(4, 12);
            mcfg.active_color = ring_accent;
            mcfg.peak_color = gold;
            draw_hud_meter(
                dl,
                Rect::new(
                    outer.right() - right_reserve - meter_w - 6.0,
                    y + (bar_h - 10.0) * 0.5,
                    meter_w,
                    10.0,
                ),
                progress_01,
                &mcfg,
            );
        }

        let toggle_rect = if config.collapsible {
            let tr = Rect::new(outer.right() - 32.0, y + (bar_h - 24.0) * 0.5, 24.0, 24.0);
            dl.icon(
                atlas,
                icons,
                IconId::Core(CoreIcon::ChevronDown),
                tr.inset(5.0),
                theme.palette.ink_muted,
            );
            Some(outer)
        } else {
            None
        };

        return HudChecklistLayout {
            outer_rect: outer,
            toggle_rect,
            item_rects: Vec::new(),
            total_height: bar_h,
        };
    }

    // Expanded Live To-Do Board
    let pad_x = 18.0;
    let pad_y = 14.0;
    let inner_w = (w - pad_x * 2.0).max(60.0);

    // Pre-measure header & rows so we paint the crisp obsidian container cleanly in one pass.
    let ring_sz = 38.0;
    let hdr_text_x = x + pad_x + ring_sz + 14.0;
    let collapse_reserve = if config.collapsible { 34.0 } else { 0.0 };
    let hdr_text_w = (x + w - pad_x - collapse_reserve - hdr_text_x).max(60.0);

    let title_st = TextStyle::display_bold(
        theme.sp(11.0),
        readable_accent(theme, ring_accent, surface),
    )
    .with_letter_spacing(1.3);
    let status_st = TextStyle::sans_semibold(theme.sp(14.5), theme.palette.ink_strong)
        .with_line_height(theme.sp(14.5) * 1.42);
    let (_, title_h) = if config.title.is_empty() {
        (0.0, 0.0)
    } else {
        text.measure(config.title, title_st, None)
    };
    let (_, status_h) = text.measure_wrapped(status_text, status_st, hdr_text_w);
    let hdr_content_h = (title_h + if title_h > 0.0 { 3.0 } else { 0.0 } + status_h).max(ring_sz);
    let meter_h = 10.0;
    let header_block_h = hdr_content_h + 10.0 + meter_h + 12.0;

    let label_st_base = TextStyle::prose(theme.sp(config.label_font_size), theme.palette.ink_strong);
    let detail_st_base = TextStyle::mono(theme.sp(11.5), theme.palette.ink_muted)
        .with_line_height(theme.sp(11.5) * 1.42);

    let row_gap = 6.0;
    let row_pad_y = 9.0;
    let row_pad_x = 12.0;
    let icon_col_w = 28.0;
    let prose_measure = (inner_w - row_pad_x * 2.0 - icon_col_w).clamp(80.0, 660.0);

    let mut row_heights = Vec::with_capacity(items.len());
    for item in items {
        let (_, lh) = text.measure_wrapped(item.label, label_st_base, prose_measure);
        let dh = if config.show_details
            && let Some(det) = item.detail.map(str::trim).filter(|s| !s.is_empty())
        {
            let (_, h) = text.measure_wrapped(det, detail_st_base, prose_measure);
            h + 4.0
        } else {
            0.0
        };
        row_heights.push((row_pad_y * 2.0 + lh + dh).max(38.0));
    }

    let rows_total_h = if row_heights.is_empty() {
        44.0
    } else {
        row_heights.iter().sum::<f32>() + row_gap * (row_heights.len().saturating_sub(1) as f32)
    };
    let total_h = pad_y + header_block_h + rows_total_h + pad_y;
    let outer = Rect::new(x, y, w, total_h);

    // Matte obsidian container with razor-sharp 1px hairline
    dl.chamfer_rect(
        outer,
        10.0,
        surface,
        1.0,
        ring_accent.with_alpha(if theme.scheme.is_high_contrast() { 0.92 } else { 0.36 }),
        ChamferMask::DIAGONAL,
    );
    dl.rect(
        Rect::new(outer.x + 16.0, outer.y - 1.0, (outer.w * 0.14).clamp(32.0, 68.0), 2.5),
        gold,
    );

    // Progress Ring
    let ring_r = Rect::new(
        x + pad_x,
        y + pad_y + (hdr_content_h - ring_sz) * 0.5,
        ring_sz,
        ring_sz,
    );
    dl.round_rect(ring_r, ring_sz * 0.5, theme.palette.well);
    dl.arc_ring(
        ring_r,
        -FRAC_PI_2,
        TAU,
        3.0,
        ring_accent.with_alpha(0.18),
        ring_accent.with_alpha(0.18),
    );
    if progress_01 > 0.01 {
        dl.arc_ring(
            ring_r,
            -FRAC_PI_2,
            TAU * progress_01,
            3.2,
            ring_accent,
            gold,
        );
    }
    let frac_lbl = if total == 0 {
        "—".to_string()
    } else {
        format!("{done_count}/{total}")
    };
    let frac_st = TextStyle::mono_bold(theme.sp(10.0), theme.palette.ink_strong);
    let (fw, fh) = text.measure(&frac_lbl, frac_st, None);
    text.draw(
        dl,
        atlas,
        &frac_lbl,
        ring_r.x + (ring_r.w - fw) * 0.5,
        ring_r.y + (ring_r.h - fh) * 0.5,
        None,
        frac_st,
    );

    // Header title + plain-English status line
    let mut hy = y + pad_y;
    if !config.title.is_empty() {
        text.draw(dl, atlas, config.title, hdr_text_x, hy, Some(hdr_text_w), title_st);
        hy += title_h + 3.0;
    }
    text.draw_wrapped(dl, atlas, status_text, hdr_text_x, hy, hdr_text_w, status_st);

    // Optional Collapse toggle in top-right of header
    let toggle_rect = if config.collapsible {
        let tr = Rect::new(outer.right() - pad_x - 28.0, y + pad_y, 28.0, 28.0);
        dl.chamfer_rect(
            tr,
            5.0,
            if config.toggle_hovered {
                theme.palette.elevated
            } else {
                theme.palette.well
            },
            1.0,
            accent.with_alpha(if config.toggle_hovered { 0.65 } else { 0.30 }),
            ChamferMask::DIAGONAL,
        );
        dl.icon(
            atlas,
            icons,
            IconId::Core(CoreIcon::ChevronUp),
            tr.inset(6.0),
            theme.palette.ink_strong,
        );
        Some(tr)
    } else {
        None
    };

    // Segmented progress meter across full inner width
    let meter_y = y + pad_y + hdr_content_h + 10.0;
    let mut mcfg = HudMeterConfig::from_theme(theme);
    mcfg.segments = total.clamp(4, 16);
    mcfg.active_color = ring_accent;
    mcfg.peak_color = gold;
    draw_hud_meter(dl, Rect::new(x + pad_x, meter_y, inner_w, meter_h), progress_01, &mcfg);

    let mut cy = meter_y + meter_h + 12.0;
    let mut item_rects = Vec::with_capacity(items.len());

    if items.is_empty() {
        let empty_st = TextStyle::prose(theme.sp(13.5), theme.palette.ink_muted);
        text.draw_wrapped(
            dl,
            atlas,
            "Steps will appear here live as work progresses.",
            x + pad_x,
            cy + 6.0,
            inner_w,
            empty_st,
        );
    } else {
        for (item, &rh) in items.iter().zip(row_heights.iter()) {
            let row_r = Rect::new(x + pad_x, cy, inner_w, rh);
            item_rects.push(row_r);

            let (row_bg, row_border, icon_col, text_col, strike) = match item.status {
                HudChecklistStatus::Done => (
                    theme.palette.well.lerp(theme.palette.success, 0.06),
                    theme.palette.success.with_alpha(0.24),
                    theme.palette.success,
                    theme.palette.ink_muted,
                    false,
                ),
                HudChecklistStatus::InProgress => (
                    theme.palette.elevated.lerp(accent, 0.12),
                    accent.with_alpha(0.62),
                    accent,
                    theme.palette.ink_strong,
                    false,
                ),
                HudChecklistStatus::Failed => (
                    theme.palette.well.lerp(theme.palette.danger, 0.12),
                    theme.palette.danger.with_alpha(0.55),
                    theme.palette.danger,
                    theme.palette.ink_strong,
                    false,
                ),
                HudChecklistStatus::Skipped => (
                    theme.palette.well.with_alpha(0.70),
                    theme.palette.ink_dim.with_alpha(0.22),
                    theme.palette.ink_dim,
                    theme.palette.ink_muted,
                    true,
                ),
                HudChecklistStatus::Pending => (
                    theme.palette.well.with_alpha(0.82),
                    theme.palette.primary.with_alpha(0.16),
                    theme.palette.ink_dim,
                    theme.palette.ink,
                    false,
                ),
            };

            dl.chamfer_rect(row_r, 6.0, row_bg, 1.0, row_border, ChamferMask::DIAGONAL);

            // Subtle pulsing left rail ONLY on actively running items
            if item.status == HudChecklistStatus::InProgress {
                let pulse = if config.animate {
                    0.55 + 0.45 * (config.time_secs * 3.4).sin()
                } else {
                    1.0
                };
                dl.rect(
                    Rect::new(row_r.x, row_r.y + 5.0, 3.0, (row_r.h - 10.0).max(4.0)),
                    accent.with_alpha(0.55 + 0.45 * pulse),
                );
            }

            if let Some(pt) = item.completion_pulse_t {
                draw_hud_completion_pulse(dl, row_r, theme.palette.success, pt, !config.animate);
            }

            // Status glyph / ring indicator
            let ind_sz = 18.0;
            let ind_r = Rect::new(
                row_r.x + row_pad_x,
                row_r.y + row_pad_y + 1.0,
                ind_sz,
                ind_sz,
            );
            match item.status {
                HudChecklistStatus::Done => {
                    dl.round_rect(ind_r, ind_sz * 0.5, theme.palette.success.with_alpha(0.20));
                    dl.arc_ring(
                        ind_r,
                        0.0,
                        TAU,
                        1.4,
                        theme.palette.success,
                        theme.palette.success,
                    );
                    dl.icon(
                        atlas,
                        icons,
                        IconId::Core(CoreIcon::Check),
                        ind_r.inset(3.5),
                        theme.palette.success,
                    );
                }
                HudChecklistStatus::InProgress => {
                    let pulse = if config.animate {
                        0.5 + 0.5 * (config.time_secs * 4.0).sin()
                    } else {
                        0.8
                    };
                    dl.round_rect(
                        ind_r.inset(-2.0),
                        (ind_sz + 4.0) * 0.5,
                        accent.with_alpha(0.14 + 0.14 * pulse),
                    );
                    let start = if config.animate {
                        config.time_secs * 2.2
                    } else {
                        -FRAC_PI_2
                    };
                    dl.arc_ring(ind_r, start, TAU * 0.72, 2.0, accent, gold);
                    let dot = 6.0;
                    dl.round_rect(
                        Rect::new(
                            ind_r.x + (ind_sz - dot) * 0.5,
                            ind_r.y + (ind_sz - dot) * 0.5,
                            dot,
                            dot,
                        ),
                        dot * 0.5,
                        gold,
                    );
                }
                HudChecklistStatus::Failed => {
                    dl.round_rect(ind_r, ind_sz * 0.5, theme.palette.danger.with_alpha(0.22));
                    dl.icon(
                        atlas,
                        icons,
                        IconId::Core(CoreIcon::Error),
                        ind_r.inset(3.0),
                        theme.palette.danger,
                    );
                }
                HudChecklistStatus::Skipped => {
                    dl.round_rect(ind_r, ind_sz * 0.5, theme.palette.well);
                    dl.rect(
                        Rect::new(ind_r.x + 4.5, ind_r.y + ind_sz * 0.5 - 1.0, ind_sz - 9.0, 2.0),
                        icon_col,
                    );
                }
                HudChecklistStatus::Pending => {
                    dl.arc_ring(
                        ind_r,
                        0.0,
                        TAU,
                        1.5,
                        theme.palette.ink_dim.with_alpha(0.65),
                        theme.palette.ink_dim.with_alpha(0.65),
                    );
                }
            }

            // Readable humanist sans label + optional mono detail
            let tx = row_r.x + row_pad_x + icon_col_w;
            let mut ty = row_r.y + row_pad_y;
            let lbl_st = TextStyle {
                color: text_col,
                weight: if item.status == HudChecklistStatus::InProgress {
                    600
                } else {
                    400
                },
                strikethrough: strike,
                ..label_st_base
            };
            let (_, lh) = text.draw_wrapped(dl, atlas, item.label, tx, ty, prose_measure, lbl_st);
            ty += lh;

            if config.show_details
                && let Some(det) = item.detail.map(str::trim).filter(|s| !s.is_empty())
            {
                ty += 4.0;
                text.draw_wrapped(dl, atlas, det, tx, ty, prose_measure, detail_st_base);
            }

            cy += rh + row_gap;
        }
    }

    HudChecklistLayout {
        outer_rect: outer,
        toggle_rect,
        item_rects,
        total_height: total_h,
    }
}

// ============================================================================
// 2. Animated Segmented Command Tab Bar
// ============================================================================

/// One tab entry in [`draw_hud_tab_bar`].
#[derive(Debug, Clone, Copy)]
pub struct HudTabItem<'a> {
    pub label: &'a str,
    pub badge: Option<&'a str>,
    pub badge_accent: Option<Color>,
    pub icon: Option<CoreIcon>,
    pub active: bool,
    pub hovered: bool,
    pub focused: bool,
}

impl<'a> HudTabItem<'a> {
    pub const fn new(label: &'a str, active: bool) -> Self {
        Self {
            label,
            badge: None,
            badge_accent: None,
            icon: None,
            active,
            hovered: false,
            focused: false,
        }
    }

    pub const fn with_badge(mut self, badge: Option<&'a str>, accent: Option<Color>) -> Self {
        self.badge = badge;
        self.badge_accent = accent;
        self
    }

    pub const fn with_hovered(mut self, hovered: bool) -> Self {
        self.hovered = hovered;
        self
    }

    pub const fn with_focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }
}

/// Configuration for [`draw_hud_tab_bar`].
#[derive(Debug, Clone, Copy)]
pub struct HudTabBarConfig {
    pub height: f32,
    pub gap: f32,
    pub chamfer: f32,
    pub font_size: f32,
    pub letter_spacing: f32,
    /// Optional spring-interpolated continuous active index (`0.0..=(len-1)`) for sliding indicator.
    pub active_slide_index: Option<f32>,
    pub reduced_motion: bool,
    pub accent_override: Option<Color>,
    pub highlight_override: Option<Color>,
}

impl Default for HudTabBarConfig {
    fn default() -> Self {
        Self {
            height: 36.0,
            gap: 4.0,
            chamfer: 6.0,
            font_size: 10.4,
            letter_spacing: 0.9,
            active_slide_index: None,
            reduced_motion: false,
            accent_override: None,
            highlight_override: None,
        }
    }
}

/// Computed hit rectangles for [`draw_hud_tab_bar`].
#[derive(Debug, Clone, PartialEq)]
pub struct HudTabBarLayout {
    pub tab_rects: Vec<Rect>,
    pub total_height: f32,
}

/// Draws a chamfered segmented command tab bar with a sliding active accent pill, badge counts,
/// and accessible focus ring support.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_tab_bar(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    items: &[HudTabItem<'_>],
    config: &HudTabBarConfig,
) -> HudTabBarLayout {
    if items.is_empty() || rect.w < 48.0 {
        return HudTabBarLayout {
            tab_rects: Vec::new(),
            total_height: 0.0,
        };
    }

    let h = config.height.max(28.0);
    let accent = config.accent_override.unwrap_or(theme.palette.primary);
    let gold = config.highlight_override.unwrap_or(theme.palette.warning);
    let bar_r = Rect::new(rect.x, rect.y, rect.w, h);

    // Outer obsidian tray
    dl.chamfer_rect(
        bar_r,
        config.chamfer,
        theme.palette.well.with_alpha(0.95),
        1.0,
        accent.with_alpha(0.30),
        ChamferMask::DIAGONAL,
    );

    let pad = 3.0;
    let gap = config.gap.max(2.0);
    let inner_w = (bar_r.w - pad * 2.0 - gap * (items.len().saturating_sub(1) as f32)).max(24.0);
    let tab_w = inner_w / items.len() as f32;
    let tab_h = (h - pad * 2.0).max(20.0);

    let mut tab_rects = Vec::with_capacity(items.len());
    let mut active_idx = None;
    for (i, item) in items.iter().enumerate() {
        let tr = Rect::new(bar_r.x + pad + i as f32 * (tab_w + gap), bar_r.y + pad, tab_w, tab_h);
        tab_rects.push(tr);
        if item.active {
            active_idx = Some(i);
        }
    }

    // Animated sliding active plate
    if let Some(aidx) = active_idx {
        let slide = if config.reduced_motion {
            aidx as f32
        } else {
            config
                .active_slide_index
                .unwrap_or(aidx as f32)
                .clamp(0.0, (items.len() - 1) as f32)
        };
        let sx = bar_r.x + pad + slide * (tab_w + gap);
        let pill_r = Rect::new(sx, bar_r.y + pad, tab_w, tab_h);
        dl.chamfer_rect(
            pill_r,
            (config.chamfer - 1.5).max(3.0),
            theme.palette.card.lerp(gold, 0.18),
            1.2,
            gold.with_alpha(0.86),
            ChamferMask::DIAGONAL,
        );
        let ind_w = (pill_r.w - 14.0).max(12.0);
        dl.rect(
            Rect::new(pill_r.x + (pill_r.w - ind_w) * 0.5, pill_r.bottom() - 2.5, ind_w, 2.5),
            gold,
        );
    }

    for (item, &tr) in items.iter().zip(tab_rects.iter()) {
        if !item.active && item.hovered {
            dl.chamfer_rect(
                tr,
                (config.chamfer - 1.5).max(3.0),
                theme.palette.card.lerp(accent, 0.10),
                1.0,
                accent.with_alpha(0.32),
                ChamferMask::DIAGONAL,
            );
        }
        if item.focused {
            dl.chamfer_rect(
                tr.inset(-1.0),
                config.chamfer,
                Color::TRANSPARENT,
                1.5,
                theme.palette.primary_soft,
                ChamferMask::DIAGONAL,
            );
        }

        let fg = if item.active || item.hovered {
            theme.palette.ink_strong
        } else {
            theme.palette.ink_muted
        };
        let base_st = TextStyle::display_bold(theme.sp(config.font_size), fg)
            .with_letter_spacing(config.letter_spacing);

        let badge_str = item.badge.map(str::trim).filter(|s| !s.is_empty());
        let badge_st = TextStyle::mono_bold(theme.sp(9.0), theme.palette.ink_strong);
        let (bw, bh) = if let Some(b) = badge_str {
            let (w0, h0) = text.measure(b, badge_st, None);
            ((w0 + 10.0).max(18.0), (h0 + 4.0).max(16.0))
        } else {
            (0.0, 0.0)
        };
        let icon_w = if item.icon.is_some() { 15.0 } else { 0.0 };
        let avail_lbl_w = (tr.w - 12.0 - icon_w - if bw > 0.0 { bw + 5.0 } else { 0.0 }).max(18.0);
        let (disp, fitted_st) =
            fit_hud_single_line(text, item.label, base_st, avail_lbl_w, theme.sp(8.0));
        let (lw, lh) = text.measure(&disp, fitted_st, None);
        let total_content_w = icon_w + lw + if bw > 0.0 { bw + 5.0 } else { 0.0 };
        let mut cx = tr.x + ((tr.w - total_content_w) * 0.5).max(5.0);

        dl.push_clip(tr);
        if let Some(ic) = item.icon {
            let isz = 12.0;
            dl.icon(
                atlas,
                icons,
                IconId::Core(ic),
                Rect::new(cx, tr.y + (tr.h - isz) * 0.5, isz, isz),
                fg,
            );
            cx += icon_w;
        }
        text.draw(dl, atlas, &disp, cx, tr.y + (tr.h - lh) * 0.5, None, fitted_st);
        cx += lw;

        if let Some(b) = badge_str
            && cx + bw <= tr.right() - 2.0
        {
            let b_col = item.badge_accent.unwrap_or(if item.active { gold } else { accent });
            let br = Rect::new(cx + 5.0, tr.y + (tr.h - bh) * 0.5, bw, bh);
            let b_bg = theme.palette.well.lerp(b_col, 0.24);
            dl.chamfer_rect(br, 3.5, b_bg, 1.0, b_col.with_alpha(0.65), ChamferMask::DIAGONAL);
            let b_fg = readable_accent(theme, b_col, b_bg);
            let b_draw_st = TextStyle { color: b_fg, ..badge_st };
            let (tw0, th0) = text.measure(b, b_draw_st, None);
            text.draw(
                dl,
                atlas,
                b,
                br.x + (br.w - tw0) * 0.5,
                br.y + (br.h - th0) * 0.5,
                None,
                b_draw_st,
            );
        }
        dl.pop_clip();
    }

    HudTabBarLayout {
        tab_rects,
        total_height: h,
    }
}

// ============================================================================
// 3. Structured Diff / Code Block Viewer
// ============================================================================

/// Semantic kind of a single line inside [`draw_hud_diff_viewer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudDiffLineKind {
    Context,
    Added,
    Removed,
    Hunk,
    Header,
    Plain,
}

/// Borrowed diff line for zero-copy rendering in [`draw_hud_diff_viewer`].
#[derive(Debug, Clone, Copy)]
pub struct HudDiffLine<'a> {
    pub kind: HudDiffLineKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub text: &'a str,
}

/// Owned parsed diff line returned by [`parse_unified_diff`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HudDiffLineOwned {
    pub kind: HudDiffLineKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub text: String,
}

impl HudDiffLineOwned {
    pub fn as_borrowed(&self) -> HudDiffLine<'_> {
        HudDiffLine {
            kind: self.kind,
            old_line: self.old_line,
            new_line: self.new_line,
            text: &self.text,
        }
    }
}

fn parse_hunk_start(hunk_line: &str) -> (Option<u32>, Option<u32>) {
    // Matches `@@ -12,4 +15,7 @@`
    let mut old_n = None;
    let mut new_n = None;
    for tok in hunk_line.split_whitespace() {
        if let Some(rest) = tok.strip_prefix('-')
            && old_n.is_none()
        {
            old_n = rest.split(',').next().and_then(|s| s.parse::<u32>().ok());
        } else if let Some(rest) = tok.strip_prefix('+')
            && new_n.is_none()
        {
            new_n = rest.split(',').next().and_then(|s| s.parse::<u32>().ok());
        }
    }
    (old_n, new_n)
}

/// Parses a unified diff or plain code snippet into structured [`HudDiffLineOwned`] records with
/// accurate old/new line numbers.
pub fn parse_unified_diff(raw: &str) -> Vec<HudDiffLineOwned> {
    let mut out = Vec::new();
    let mut old_cur: Option<u32> = None;
    let mut new_cur: Option<u32> = None;
    let looks_like_diff = raw.lines().any(|l| {
        l.starts_with("@@ ")
            || l.starts_with("diff --git ")
            || l.starts_with("--- ")
            || l.starts_with("+++ ")
    });

    for (idx, line) in raw.lines().enumerate() {
        if !looks_like_diff {
            out.push(HudDiffLineOwned {
                kind: HudDiffLineKind::Plain,
                old_line: None,
                new_line: Some((idx + 1) as u32),
                text: line.to_string(),
            });
            continue;
        }
        if line.starts_with("@@") {
            let (o, n) = parse_hunk_start(line);
            old_cur = o;
            new_cur = n;
            out.push(HudDiffLineOwned {
                kind: HudDiffLineKind::Hunk,
                old_line: None,
                new_line: None,
                text: line.to_string(),
            });
        } else if line.starts_with("diff --git")
            || line.starts_with("index ")
            || line.starts_with("--- ")
            || line.starts_with("+++ ")
        {
            out.push(HudDiffLineOwned {
                kind: HudDiffLineKind::Header,
                old_line: None,
                new_line: None,
                text: line.to_string(),
            });
        } else if line.starts_with('+') {
            let n = new_cur;
            if let Some(ref mut v) = new_cur {
                *v = v.saturating_add(1);
            }
            out.push(HudDiffLineOwned {
                kind: HudDiffLineKind::Added,
                old_line: None,
                new_line: n,
                text: line.to_string(),
            });
        } else if line.starts_with('-') {
            let o = old_cur;
            if let Some(ref mut v) = old_cur {
                *v = v.saturating_add(1);
            }
            out.push(HudDiffLineOwned {
                kind: HudDiffLineKind::Removed,
                old_line: o,
                new_line: None,
                text: line.to_string(),
            });
        } else {
            let o = old_cur;
            let n = new_cur;
            if let Some(ref mut v) = old_cur {
                *v = v.saturating_add(1);
            }
            if let Some(ref mut v) = new_cur {
                *v = v.saturating_add(1);
            }
            out.push(HudDiffLineOwned {
                kind: HudDiffLineKind::Context,
                old_line: o,
                new_line: n,
                text: line.to_string(),
            });
        }
    }
    out
}

/// Configuration for [`draw_hud_diff_viewer`].
#[derive(Debug, Clone, Copy)]
pub struct HudDiffViewerConfig<'a> {
    pub file_path: Option<&'a str>,
    pub additions: Option<u32>,
    pub deletions: Option<u32>,
    pub font_size: f32,
    pub max_lines: Option<usize>,
    pub show_line_numbers: bool,
    pub accent_override: Option<Color>,
}

impl<'a> Default for HudDiffViewerConfig<'a> {
    fn default() -> Self {
        Self {
            file_path: None,
            additions: None,
            deletions: None,
            font_size: 12.0,
            max_lines: Some(120),
            show_line_numbers: true,
            accent_override: None,
        }
    }
}

/// Geometry summary returned by [`draw_hud_diff_viewer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudDiffViewerLayout {
    pub outer_rect: Rect,
    pub total_height: f32,
    pub lines_rendered: usize,
    pub truncated: bool,
}

/// Renders a structured unified diff or code block inside a matte obsidian chamfered frame with
/// line-number gutter, `+`/`-` tinted rails, hunk bars, and tabular `Mono` typography.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_diff_viewer(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    lines: &[HudDiffLine<'_>],
    config: &HudDiffViewerConfig<'_>,
) -> HudDiffViewerLayout {
    if w < 100.0 {
        return HudDiffViewerLayout {
            outer_rect: Rect::ZERO,
            total_height: 0.0,
            lines_rendered: 0,
            truncated: false,
        };
    }

    let accent = config.accent_override.unwrap_or(theme.palette.primary);
    let cap = config.max_lines.unwrap_or(usize::MAX);
    let visible_n = lines.len().min(cap);
    let truncated = lines.len() > visible_n;

    let has_hdr = config.file_path.is_some()
        || config.additions.is_some()
        || config.deletions.is_some();
    let hdr_h = if has_hdr { 34.0 } else { 0.0 };
    let line_h = (theme.sp(config.font_size) * 1.52).max(18.0);
    let footer_h = if truncated { 24.0 } else { 0.0 };
    let body_h = if visible_n == 0 {
        36.0
    } else {
        visible_n as f32 * line_h + 8.0
    };
    let total_h = hdr_h + body_h + footer_h;
    let outer = Rect::new(x, y, w, total_h);

    dl.chamfer_rect(
        outer,
        8.0,
        theme.palette.well.with_alpha(0.98),
        1.0,
        accent.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );

    let mut cy = y;
    if has_hdr {
        let hdr_r = Rect::new(x, y, w, hdr_h);
        dl.rect(
            Rect::new(x + 1.0, y + 1.0, (w - 2.0).max(1.0), hdr_h - 1.0),
            theme.palette.card.with_alpha(0.95),
        );
        dl.rect(
            Rect::new(x + 1.0, y + hdr_h - 1.0, (w - 2.0).max(1.0), 1.0),
            accent.with_alpha(0.28),
        );

        let mut rx = hdr_r.right() - 10.0;
        if let Some(dels) = config.deletions {
            let lbl = format!("-{dels}");
            let st = TextStyle::mono_bold(theme.sp(10.0), theme.palette.danger);
            let (lw, _) = text.measure(&lbl, st, None);
            let bw = (lw + 18.0).max(36.0);
            rx -= bw;
            draw_hud_badge_fitted(
                dl,
                text,
                atlas,
                icons,
                theme,
                Point::new(rx, y + (hdr_h - 22.0) * 0.5),
                &lbl,
                theme.palette.danger,
                None,
                bw,
            );
            rx -= 6.0;
        }
        if let Some(adds) = config.additions {
            let lbl = format!("+{adds}");
            let st = TextStyle::mono_bold(theme.sp(10.0), theme.palette.success);
            let (lw, _) = text.measure(&lbl, st, None);
            let bw = (lw + 18.0).max(36.0);
            rx -= bw;
            draw_hud_badge_fitted(
                dl,
                text,
                atlas,
                icons,
                theme,
                Point::new(rx, y + (hdr_h - 22.0) * 0.5),
                &lbl,
                theme.palette.success,
                None,
                bw,
            );
            rx -= 8.0;
        }
        if let Some(path) = config.file_path {
            let path_st = TextStyle::mono_semibold(theme.sp(11.5), theme.palette.ink_strong);
            let max_pw = (rx - (x + 12.0)).max(40.0);
            let disp = text.truncate_to_width(path, path_st, max_pw, "…");
            let (_, ph) = text.measure(&disp, path_st, None);
            text.draw(
                dl,
                atlas,
                &disp,
                x + 12.0,
                y + (hdr_h - ph) * 0.5,
                None,
                path_st,
            );
        }
        cy += hdr_h;
    }

    let gutter_w = if config.show_line_numbers { 54.0 } else { 10.0 };
    let code_x = x + gutter_w + 8.0;
    let code_w = (w - gutter_w - 16.0).max(40.0);
    let num_st = TextStyle::mono(theme.sp((config.font_size - 1.5).max(9.0)), theme.palette.ink_dim);
    let base_code_st = TextStyle::mono(theme.sp(config.font_size), theme.palette.ink);

    dl.push_clip(Rect::new(x + 1.0, cy, (w - 2.0).max(1.0), body_h));
    if visible_n == 0 {
        let empty_st = TextStyle::mono(theme.sp(11.5), theme.palette.ink_muted);
        text.draw(dl, atlas, "(empty diff)", x + 14.0, cy + 10.0, Some(w - 28.0), empty_st);
    } else {
        cy += 4.0;
        for line in lines.iter().take(visible_n) {
            let row_r = Rect::new(x + 1.0, cy, (w - 2.0).max(1.0), line_h);
            let (bg, rail, fg) = match line.kind {
                HudDiffLineKind::Added => (
                    theme.palette.well.lerp(theme.palette.success, 0.14),
                    Some(theme.palette.success),
                    theme.palette.ink_strong,
                ),
                HudDiffLineKind::Removed => (
                    theme.palette.well.lerp(theme.palette.danger, 0.16),
                    Some(theme.palette.danger),
                    theme.palette.ink_strong,
                ),
                HudDiffLineKind::Hunk => (
                    theme.palette.card.lerp(theme.palette.info, 0.16),
                    Some(theme.palette.info),
                    readable_accent(theme, theme.palette.info, theme.palette.card),
                ),
                HudDiffLineKind::Header => (
                    theme.palette.card.with_alpha(0.65),
                    None,
                    theme.palette.ink_muted,
                ),
                HudDiffLineKind::Context | HudDiffLineKind::Plain => {
                    (Color::TRANSPARENT, None, theme.palette.ink)
                }
            };
            if bg.a > 0.001 {
                dl.rect(row_r, bg);
            }
            if let Some(rc) = rail {
                dl.rect(Rect::new(row_r.x, row_r.y, 3.0, row_r.h), rc);
            }

            if config.show_line_numbers {
                let num_str = match (line.old_line, line.new_line) {
                    (Some(o), Some(n)) => format!("{o:>3} {n:>3}"),
                    (Some(o), None) => format!("{o:>3}    "),
                    (None, Some(n)) => format!("    {n:>3}"),
                    (None, None) => String::new(),
                };
                if !num_str.is_empty() {
                    let (_, nh) = text.measure(&num_str, num_st, None);
                    text.draw(
                        dl,
                        atlas,
                        &num_str,
                        x + 6.0,
                        cy + (line_h - nh) * 0.5,
                        Some(gutter_w - 6.0),
                        num_st,
                    );
                }
            }

            let st = TextStyle { color: fg, ..base_code_st };
            let disp = text.truncate_to_width(line.text, st, code_w, "…");
            let (_, th) = text.measure(&disp, st, None);
            text.draw(dl, atlas, &disp, code_x, cy + (line_h - th) * 0.5, None, st);
            cy += line_h;
        }
    }
    dl.pop_clip();

    if truncated {
        let rem = lines.len().saturating_sub(visible_n);
        let note = format!("… {rem} more line{} hidden", if rem == 1 { "" } else { "s" });
        let foot_st = TextStyle::mono(theme.sp(10.5), theme.palette.ink_muted);
        text.draw(
            dl,
            atlas,
            &note,
            x + 12.0,
            outer.bottom() - footer_h + 4.0,
            Some(w - 24.0),
            foot_st,
        );
    }

    HudDiffViewerLayout {
        outer_rect: outer,
        total_height: total_h,
        lines_rendered: visible_n,
        truncated,
    }
}

// ============================================================================
// 4. Responsive Key-Value Telemetry Grid & Expandable Inspector Row
// ============================================================================

/// One telemetry key/value cell inside [`draw_hud_kv_grid`].
#[derive(Debug, Clone, Copy)]
pub struct HudKvItem<'a> {
    pub label: &'a str,
    pub value: &'a str,
    pub value_mono: bool,
    pub accent: Option<Color>,
    pub status_dot: Option<Color>,
}

impl<'a> HudKvItem<'a> {
    pub const fn new(label: &'a str, value: &'a str) -> Self {
        Self {
            label,
            value,
            value_mono: true,
            accent: None,
            status_dot: None,
        }
    }

    pub const fn with_mono(mut self, mono: bool) -> Self {
        self.value_mono = mono;
        self
    }

    pub const fn with_accent(mut self, accent: Color) -> Self {
        self.accent = Some(accent);
        self
    }

    pub const fn with_status_dot(mut self, color: Color) -> Self {
        self.status_dot = Some(color);
        self
    }
}

/// Configuration for [`draw_hud_kv_grid`].
#[derive(Debug, Clone, Copy)]
pub struct HudKvGridConfig {
    pub min_col_width: f32,
    pub max_cols: usize,
    pub gap_x: f32,
    pub gap_y: f32,
    pub row_height: f32,
    pub accent_override: Option<Color>,
}

impl Default for HudKvGridConfig {
    fn default() -> Self {
        Self {
            min_col_width: 150.0,
            max_cols: 4,
            gap_x: 8.0,
            gap_y: 8.0,
            row_height: 50.0,
            accent_override: None,
        }
    }
}

/// Draws a responsive multi-column key-value telemetry grid inside `w` starting at `(x, y)`.
/// Returns the total rendered height.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_kv_grid(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    items: &[HudKvItem<'_>],
    config: &HudKvGridConfig,
) -> f32 {
    if items.is_empty() || w < 60.0 {
        return 0.0;
    }
    let gap_x = config.gap_x.max(4.0);
    let gap_y = config.gap_y.max(4.0);
    let cols = (((w + gap_x) / (config.min_col_width.max(90.0) + gap_x)).floor() as usize)
        .clamp(1, config.max_cols.max(1));
    let col_w = ((w - gap_x * (cols.saturating_sub(1) as f32)) / cols as f32).max(60.0);
    let rh = config.row_height.max(40.0);
    let default_acc = config.accent_override.unwrap_or(theme.palette.primary);

    let rows = items.len().div_ceil(cols);
    for (idx, item) in items.iter().enumerate() {
        let r = idx / cols;
        let c = idx % cols;
        let cell = Rect::new(
            x + c as f32 * (col_w + gap_x),
            y + r as f32 * (rh + gap_y),
            col_w,
            rh,
        );
        let acc = item.accent.unwrap_or(default_acc);
        let bg = theme.palette.well.with_alpha(0.95);
        dl.chamfer_rect(cell, 5.0, bg, 1.0, acc.with_alpha(0.26), ChamferMask::DIAGONAL);

        let pad_x = 10.0;
        let lbl_st = TextStyle::display_bold(theme.sp(9.0), theme.palette.ink_muted)
            .with_letter_spacing(1.0);
        let lbl_disp = text.truncate_to_width(item.label, lbl_st, (cell.w - pad_x * 2.0).max(20.0), "…");
        text.draw(dl, atlas, &lbl_disp, cell.x + pad_x, cell.y + 7.0, None, lbl_st);

        let mut vx = cell.x + pad_x;
        let vy = cell.y + 23.0;
        if let Some(dot) = item.status_dot {
            dl.round_rect(Rect::new(vx, vy + 5.0, 6.0, 6.0), 3.0, dot);
            vx += 11.0;
        }
        let val_col = item
            .accent
            .map(|c| readable_accent(theme, c, bg))
            .unwrap_or(theme.palette.ink_strong);
        let val_st = if item.value_mono {
            TextStyle::mono_semibold(theme.sp(12.2), val_col)
        } else {
            TextStyle::sans_semibold(theme.sp(13.0), val_col)
        };
        let max_vw = (cell.right() - vx - pad_x).max(20.0);
        let val_disp = text.truncate_to_width(item.value, val_st, max_vw, "…");
        text.draw(dl, atlas, &val_disp, vx, vy, None, val_st);
    }

    rows as f32 * rh + (rows.saturating_sub(1) as f32) * gap_y
}

/// Horizontal inner padding used by [`draw_hud_inspector_row`] and
/// [`draw_hud_inspector_row_custom`].
pub const HUD_INSPECTOR_ROW_PAD_X: f32 = 12.0;

/// Returns the usable inner body width for a chamfered inspector row of outer width `row_width`.
#[inline]
pub fn hud_inspector_row_body_width(row_width: f32) -> f32 {
    (row_width - HUD_INSPECTOR_ROW_PAD_X * 2.0).max(40.0)
}

/// Geometry returned by [`draw_hud_inspector_row_custom`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudInspectorRowLayout {
    /// Clickable header strip rectangle (height `40.0` when rendered).
    pub header_rect: Rect,
    /// Visible clipped body region inside the chamfered frame (empty when collapsed).
    pub body_clip_rect: Rect,
    /// Total rendered outer height (`header + visible body`).
    pub total_height: f32,
    /// `true` when `max_body_height` capped the body below its full measured height.
    pub overflowed: bool,
}

/// Configuration for [`draw_hud_inspector_row_custom`], where the caller measures and renders
/// arbitrary rich content (formatted markdown, code blocks, structured rows) inside the body.
#[derive(Debug, Clone, Copy)]
pub struct HudInspectorRowCustomConfig<'a> {
    pub kind_label: &'a str,
    pub kind_color: Color,
    pub title: &'a str,
    pub meta: Option<&'a str>,
    pub badge_right: Option<&'a str>,
    pub badge_right_color: Option<Color>,
    pub has_body: bool,
    /// Optional cap on visible body height in logical dp. `None` (default) renders the full body
    /// without silent truncation; `Some(cap)` caps the body and renders an overflow fade indicator.
    pub max_body_height: Option<f32>,
    pub open_t: f32,
    pub hovered: bool,
}

impl<'a> Default for HudInspectorRowCustomConfig<'a> {
    fn default() -> Self {
        Self {
            kind_label: "",
            kind_color: Color::WHITE,
            title: "",
            meta: None,
            badge_right: None,
            badge_right_color: None,
            has_body: true,
            max_body_height: None,
            open_t: 0.0,
            hovered: false,
        }
    }
}

/// Configuration for [`draw_hud_inspector_row`].
#[derive(Debug, Clone, Copy)]
pub struct HudInspectorRowConfig<'a> {
    pub kind_label: &'a str,
    pub kind_color: Color,
    pub title: &'a str,
    pub meta: Option<&'a str>,
    pub badge_right: Option<&'a str>,
    pub badge_right_color: Option<Color>,
    pub body: &'a str,
    pub body_mono: bool,
    /// Optional cap on visible body height in logical dp. Defaults to `None` (uncapped inside
    /// scroll views) so long logs and replies are never silently chopped mid-sentence.
    pub max_body_height: Option<f32>,
    pub open_t: f32,
    pub hovered: bool,
}

impl<'a> Default for HudInspectorRowConfig<'a> {
    fn default() -> Self {
        Self {
            kind_label: "",
            kind_color: Color::WHITE,
            title: "",
            meta: None,
            badge_right: None,
            badge_right_color: None,
            body: "",
            body_mono: false,
            max_body_height: None,
            open_t: 0.0,
            hovered: false,
        }
    }
}

/// Draws a structured, expandable inspector row with custom caller-rendered body content.
///
/// Pass `body_content_height` pre-measured for [`hud_inspector_row_body_width`]`(w)`. When the row
/// is open (`open_t > 0`), `draw_body` is invoked inside a strict body clip rect with
/// `(dl, text, atlas, body_rect, alpha)` where `body_rect` is the padded interior origin/size and
/// `alpha` is `open_t.clamp(0.0, 1.0)`.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_inspector_row_custom(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    body_content_height: f32,
    config: &HudInspectorRowCustomConfig<'_>,
    draw_body: impl FnOnce(&mut DrawList, &mut TextEngine, &mut TextureAtlas, Rect, f32),
) -> HudInspectorRowLayout {
    if w < 100.0 {
        return HudInspectorRowLayout {
            header_rect: Rect::ZERO,
            body_clip_rect: Rect::ZERO,
            total_height: 0.0,
            overflowed: false,
        };
    }
    let t = config.open_t.clamp(0.0, 1.0);
    let has_body = config.has_body && body_content_height > 0.0;
    let hdr_h = 40.0;
    let pad_x = HUD_INSPECTOR_ROW_PAD_X;
    let body_w = hud_inspector_row_body_width(w);

    let raw_bh = body_content_height.max(0.0);
    let (capped_bh, overflowed) = match config.max_body_height {
        Some(cap) if cap.is_finite() => {
            let eff_cap = cap.max(24.0);
            if raw_bh > eff_cap + 0.5 {
                (eff_cap, true)
            } else {
                (raw_bh, false)
            }
        }
        _ => (raw_bh, false),
    };
    let full_body_h = if has_body { capped_bh + 18.0 } else { 0.0 };
    let vis_body_h = full_body_h * t;
    let total_h = hdr_h + vis_body_h;
    let outer = Rect::new(x, y, w, total_h);

    let bg = if config.hovered {
        theme.palette.card.lerp(config.kind_color, 0.09)
    } else {
        theme.palette.card.with_alpha(0.95)
    };
    let border = if t > 0.2 || config.hovered {
        config.kind_color.with_alpha(0.62)
    } else {
        theme.palette.primary.with_alpha(0.24)
    };
    dl.chamfer_rect(outer, 6.0, bg, 1.0, border, ChamferMask::DIAGONAL);
    dl.rect(
        Rect::new(outer.x, outer.y + 6.0, 2.5, (total_h - 12.0).max(4.0)),
        config.kind_color,
    );

    // Kind pill
    let kind_r = draw_hud_badge_fitted(
        dl,
        text,
        atlas,
        icons,
        theme,
        Point::new(x + pad_x, y + (hdr_h - 22.0) * 0.5),
        config.kind_label,
        config.kind_color,
        None,
        88.0,
    );

    let mut right_x = x + w - pad_x;
    if has_body {
        let chev = if t >= 0.5 {
            CoreIcon::ChevronUp
        } else {
            CoreIcon::ChevronDown
        };
        dl.icon(
            atlas,
            icons,
            IconId::Core(chev),
            Rect::new(right_x - 14.0, y + (hdr_h - 14.0) * 0.5, 14.0, 14.0),
            theme.palette.ink_muted,
        );
        right_x -= 20.0;
    }
    if let Some(meta) = config.meta.filter(|s| !s.is_empty()) {
        let mst = TextStyle::mono(theme.sp(10.0), theme.palette.ink_muted);
        let (mw, mh) = text.measure(meta, mst, None);
        if right_x - mw > kind_r.right() + 80.0 {
            right_x -= mw;
            text.draw(dl, atlas, meta, right_x, y + (hdr_h - mh) * 0.5, None, mst);
            right_x -= 10.0;
        }
    }
    if let Some(br) = config.badge_right.filter(|s| !s.is_empty()) {
        let bcol = config.badge_right_color.unwrap_or(theme.palette.primary_soft);
        let bst = TextStyle::display_bold(theme.sp(9.5), bcol);
        let (bw0, _) = text.measure(br, bst, None);
        let bw = (bw0 + 38.0).min(136.0);
        if right_x - bw > kind_r.right() + 60.0 {
            right_x -= bw;
            draw_hud_badge_fitted(
                dl,
                text,
                atlas,
                icons,
                theme,
                Point::new(right_x, y + (hdr_h - 22.0) * 0.5),
                br,
                bcol,
                None,
                bw,
            );
            right_x -= 8.0;
        }
    }

    let title_x = kind_r.right() + 10.0;
    let title_w = (right_x - title_x).max(32.0);
    let title_st = TextStyle::sans_semibold(theme.sp(13.5), theme.palette.ink_strong);
    let disp_title = text.truncate_to_width(config.title, title_st, title_w, "…");
    let (_, th) = text.measure(&disp_title, title_st, None);
    text.draw(
        dl,
        atlas,
        &disp_title,
        title_x,
        y + (hdr_h - th) * 0.5,
        None,
        title_st,
    );

    let body_clip = if has_body && vis_body_h > 1.0 {
        dl.rect(
            Rect::new(x + pad_x, y + hdr_h, (w - pad_x * 2.0).max(4.0), 1.0),
            config.kind_color.with_alpha(0.24 * t),
        );
        let clip_r = Rect::new(
            x + 1.0,
            y + hdr_h + 1.0,
            (w - 2.0).max(1.0),
            (vis_body_h - 1.0).max(0.0),
        );
        dl.push_clip(clip_r);
        let body_rect = Rect::new(x + pad_x, y + hdr_h + 9.0, body_w, capped_bh);
        draw_body(dl, text, atlas, body_rect, t);

        if overflowed && vis_body_h > 26.0 {
            let fade_h = 28.0_f32.min(clip_r.h);
            let fade_y = clip_r.bottom() - fade_h;
            dl.rect_gradient(
                Rect::new(clip_r.x, fade_y, clip_r.w, fade_h),
                0.0,
                bg.with_alpha(0.0),
                bg.with_alpha(0.96 * t),
            );
            let hint = "… truncated";
            let hst = TextStyle::mono_semibold(
                theme.sp(9.5),
                readable_accent(theme, config.kind_color, bg).mul_alpha(t),
            );
            let (hw, hh) = text.measure(hint, hst, None);
            text.draw(
                dl,
                atlas,
                hint,
                clip_r.right() - pad_x - hw,
                clip_r.bottom() - hh - 4.0,
                None,
                hst,
            );
        }
        dl.pop_clip();
        clip_r
    } else {
        Rect::ZERO
    };

    HudInspectorRowLayout {
        header_rect: Rect::new(x, y, w, hdr_h),
        body_clip_rect: body_clip,
        total_height: total_h,
        overflowed,
    }
}

/// Draws a structured, expandable inspector row (for tool calls, commands, thoughts, or notes)
/// with a kind pill, readable title, metadata timestamp, optional right badge, and animated body.
/// Returns `(header_rect, total_height)`.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_inspector_row(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    config: &HudInspectorRowConfig<'_>,
) -> (Rect, f32) {
    if w < 100.0 {
        return (Rect::ZERO, 0.0);
    }
    let has_body = !config.body.trim().is_empty();
    let body_st = if config.body_mono {
        TextStyle::mono(theme.sp(11.8), theme.palette.ink).with_line_height(theme.sp(11.8) * 1.46)
    } else {
        TextStyle::prose(theme.sp(13.8), theme.palette.ink)
    };
    let body_w = hud_inspector_row_body_width(w);
    let measured_bh = if has_body {
        text.measure_wrapped(config.body, body_st, body_w).1
    } else {
        0.0
    };
    let lay = draw_hud_inspector_row_custom(
        dl,
        text,
        atlas,
        icons,
        theme,
        x,
        y,
        w,
        measured_bh,
        &HudInspectorRowCustomConfig {
            kind_label: config.kind_label,
            kind_color: config.kind_color,
            title: config.title,
            meta: config.meta,
            badge_right: config.badge_right,
            badge_right_color: config.badge_right_color,
            has_body,
            max_body_height: config.max_body_height,
            open_t: config.open_t,
            hovered: config.hovered,
        },
        |dl, text, atlas, body_rect, alpha| {
            let anim_st = TextStyle {
                color: body_st.color.mul_alpha(alpha),
                ..body_st
            };
            text.draw_wrapped(
                dl,
                atlas,
                config.body,
                body_rect.x,
                body_rect.y,
                body_rect.w,
                anim_st,
            );
        },
    );
    (lay.header_rect, lay.total_height)
}

// ============================================================================
// 5. Preview Mode Indicator Bar
// ============================================================================

/// Configuration for [`draw_hud_preview_banner`].
#[derive(Debug, Clone, Copy)]
pub struct HudPreviewBannerConfig<'a> {
    pub badge: &'a str,
    pub message: &'a str,
    pub exit_label: &'a str,
    pub exit_hovered: bool,
    pub accent_override: Option<Color>,
}

impl<'a> Default for HudPreviewBannerConfig<'a> {
    fn default() -> Self {
        Self {
            badge: "PREVIEW MODE",
            message: "Viewing the simplified audience layout",
            exit_label: "EXIT PREVIEW",
            exit_hovered: false,
            accent_override: None,
        }
    }
}

/// Hit rectangles returned by [`draw_hud_preview_banner`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudPreviewBannerLayout {
    pub banner_rect: Rect,
    pub exit_button: Rect,
    pub total_height: f32,
}

/// Draws a subtle, unmistakable holo-pill preview-mode indicator bar with a one-click exit button.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_preview_banner(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    config: &HudPreviewBannerConfig<'_>,
) -> HudPreviewBannerLayout {
    if w < 120.0 {
        return HudPreviewBannerLayout {
            banner_rect: Rect::ZERO,
            exit_button: Rect::ZERO,
            total_height: 0.0,
        };
    }

    let accent = config.accent_override.unwrap_or(theme.palette.warning);
    let h = 38.0;
    let banner_rect = Rect::new(x, y, w, h);
    let bg = theme.palette.card.lerp(accent, 0.14);
    dl.chamfer_rect(banner_rect, 7.0, bg, 1.2, accent.with_alpha(0.75), ChamferMask::DIAGONAL);

    let badge_r = draw_hud_badge_fitted(
        dl,
        text,
        atlas,
        icons,
        theme,
        Point::new(x + 10.0, y + (h - 22.0) * 0.5),
        config.badge,
        accent,
        Some(CoreIcon::Info),
        (w * 0.45).clamp(96.0, 210.0),
    );

    let exit_st = TextStyle::display_bold(theme.sp(9.6), theme.palette.ink_strong).with_letter_spacing(0.9);
    let (ew, eh) = text.measure(config.exit_label, exit_st, None);
    let btn_w = (ew + 22.0).clamp(84.0, 150.0);
    let btn_h = 26.0;
    let exit_button = Rect::new(
        banner_rect.right() - btn_w - 8.0,
        y + (h - btn_h) * 0.5,
        btn_w,
        btn_h,
    );
    let btn_bg = if config.exit_hovered {
        theme.palette.card.lerp(accent, 0.34)
    } else {
        theme.palette.well.lerp(accent, 0.18)
    };
    dl.chamfer_rect(exit_button, 5.0, btn_bg, 1.0, accent, ChamferMask::DIAGONAL);
    let btn_fg = contrasting_ink(theme, btn_bg);
    text.draw(
        dl,
        atlas,
        config.exit_label,
        exit_button.x + (exit_button.w - ew) * 0.5,
        exit_button.y + (exit_button.h - eh) * 0.5,
        None,
        TextStyle { color: btn_fg, ..exit_st },
    );

    let msg_x = badge_r.right() + 10.0;
    let msg_w = (exit_button.x - msg_x - 10.0).max(0.0);
    if msg_w >= 60.0 && !config.message.is_empty() {
        let mst = TextStyle::sans_medium(theme.sp(12.5), theme.palette.ink);
        let disp = text.truncate_to_width(config.message, mst, msg_w, "…");
        let (_, mh) = text.measure(&disp, mst, None);
        text.draw(dl, atlas, &disp, msg_x, y + (h - mh) * 0.5, None, mst);
    }

    HudPreviewBannerLayout {
        banner_rect,
        exit_button,
        total_height: h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checklist_renders_expanded_and_compact_at_desktop_and_mobile() {
        let mut text = TextEngine::default();
        let mut atlas = TextureAtlas::new(512, 512);
        let icons = IconRegistry::new();
        let theme = Theme::jarvis_calm();
        let items = [
            HudChecklistItem::new("Design clean dual-audience header", HudChecklistStatus::Done)
                .with_detail(Some("Updated apps/corner-native/src/ui/cradle.rs"))
                .with_completion_pulse(Some(0.45)),
            HudChecklistItem::new("Build live To-Do progress board", HudChecklistStatus::InProgress)
                .with_detail(Some("Wiring draw_hud_checklist with spring checkmark")),
            HudChecklistItem::new("Verify readability and contrast", HudChecklistStatus::Pending),
        ];

        for w in [320.0_f32, 760.0] {
            let mut dl = DrawList::new(w, 600.0, 1.0);
            let exp = draw_hud_checklist(
                &mut dl,
                &mut text,
                &mut atlas,
                &icons,
                &theme,
                10.0,
                10.0,
                w - 20.0,
                &items,
                &HudChecklistConfig {
                    collapsible: true,
                    show_details: true,
                    time_secs: 1.5,
                    animate: true,
                    ..HudChecklistConfig::default()
                },
            );
            assert_eq!(exp.item_rects.len(), 3);
            assert!(exp.toggle_rect.is_some());
            assert!(exp.total_height > 160.0);
            for pair in exp.item_rects.windows(2) {
                assert!(pair[0].bottom() <= pair[1].y + 0.5);
            }

            let mut dl_c = DrawList::new(w, 200.0, 1.0);
            let cmp = draw_hud_checklist(
                &mut dl_c,
                &mut text,
                &mut atlas,
                &icons,
                &theme,
                10.0,
                10.0,
                w - 20.0,
                &items,
                &HudChecklistConfig {
                    compact: true,
                    collapsible: true,
                    ..HudChecklistConfig::default()
                },
            );
            assert_eq!(cmp.total_height, 42.0);
            assert!(cmp.toggle_rect.is_some());
        }
    }

    #[test]
    fn tab_bar_lays_out_non_overlapping_tabs_and_respects_reduced_motion() {
        let mut text = TextEngine::default();
        let mut atlas = TextureAtlas::new(512, 512);
        let icons = IconRegistry::new();
        let theme = Theme::jarvis_ai_active();
        let items = [
            HudTabItem::new("LIVE STREAM", true).with_badge(Some("12"), None),
            HudTabItem::new("DIFF & FILES", false).with_badge(Some("3"), Some(theme.palette.success)),
            HudTabItem::new("T3 THREAD", false),
            HudTabItem::new("DISCUSSION", false),
            HudTabItem::new("CONTROLS", false),
        ];

        for (w, rm) in [(360.0_f32, true), (900.0_f32, false)] {
            let mut dl = DrawList::new(w, 120.0, 1.0);
            let lay = draw_hud_tab_bar(
                &mut dl,
                &mut text,
                &mut atlas,
                &icons,
                &theme,
                Rect::new(8.0, 8.0, w - 16.0, 38.0),
                &items,
                &HudTabBarConfig {
                    height: 38.0,
                    active_slide_index: Some(0.5),
                    reduced_motion: rm,
                    ..HudTabBarConfig::default()
                },
            );
            assert_eq!(lay.tab_rects.len(), 5);
            for pair in lay.tab_rects.windows(2) {
                assert!(pair[0].right() <= pair[1].x + 0.5);
            }
        }
    }

    #[test]
    fn unified_diff_parser_and_viewer_handle_hunks_and_line_numbers() {
        let sample = "\
diff --git a/src/lib.rs b/src/lib.rs
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -10,3 +10,4 @@
 fn hello() {
-    old_call();
+    new_call();
+    extra_call();
 }";
        let owned = parse_unified_diff(sample);
        assert_eq!(owned[0].kind, HudDiffLineKind::Header);
        assert_eq!(owned[3].kind, HudDiffLineKind::Hunk);
        assert_eq!(owned[4].old_line, Some(10));
        assert_eq!(owned[4].new_line, Some(10));
        assert_eq!(owned[5].kind, HudDiffLineKind::Removed);
        assert_eq!(owned[5].old_line, Some(11));
        assert_eq!(owned[6].kind, HudDiffLineKind::Added);
        assert_eq!(owned[6].new_line, Some(11));
        assert_eq!(owned[7].new_line, Some(12));

        let borrowed: Vec<HudDiffLine<'_>> = owned.iter().map(HudDiffLineOwned::as_borrowed).collect();
        let mut text = TextEngine::default();
        let mut atlas = TextureAtlas::new(512, 512);
        let icons = IconRegistry::new();
        let theme = Theme::jarvis_calm();
        let mut dl = DrawList::new(800.0, 400.0, 1.0);
        let lay = draw_hud_diff_viewer(
            &mut dl,
            &mut text,
            &mut atlas,
            &icons,
            &theme,
            10.0,
            10.0,
            780.0,
            &borrowed,
            &HudDiffViewerConfig {
                file_path: Some("src/lib.rs"),
                additions: Some(2),
                deletions: Some(1),
                ..HudDiffViewerConfig::default()
            },
        );
        assert_eq!(lay.lines_rendered, borrowed.len());
        assert!(!lay.truncated);
        assert!(lay.total_height > 150.0);
    }

    #[test]
    fn kv_grid_inspector_row_and_preview_banner_render_cleanly() {
        let mut text = TextEngine::default();
        let mut atlas = TextureAtlas::new(512, 512);
        let icons = IconRegistry::new();
        let theme = Theme::jarvis_elevated();
        let mut dl = DrawList::new(800.0, 600.0, 1.0);

        let kv_h = draw_hud_kv_grid(
            &mut dl,
            &mut text,
            &mut atlas,
            &theme,
            10.0,
            10.0,
            760.0,
            &[
                HudKvItem::new("MODEL", "gemini-4-neon").with_status_dot(theme.palette.success),
                HudKvItem::new("BRANCH", "cp/cp-bd7bc0569c"),
                HudKvItem::new("RUNS", "3"),
                HudKvItem::new("ITEMS", "142"),
            ],
            &HudKvGridConfig::default(),
        );
        assert!(kv_h >= 48.0);

        let (hdr, row_h) = draw_hud_inspector_row(
            &mut dl,
            &mut text,
            &mut atlas,
            &icons,
            &theme,
            10.0,
            80.0,
            760.0,
            &HudInspectorRowConfig {
                kind_label: "CMD",
                kind_color: theme.palette.info,
                title: "cargo test --workspace",
                meta: Some("2m ago"),
                badge_right: Some("PASS"),
                badge_right_color: Some(theme.palette.success),
                body: "running 42 tests\ntest result: ok. 42 passed; 0 failed",
                body_mono: true,
                max_body_height: None,
                open_t: 1.0,
                hovered: false,
            },
        );
        assert_eq!(hdr.h, 40.0);
        assert!(row_h > 65.0);

        // Long body (>420px tall) renders uncapped by default and caps cleanly with overflow fade when configured.
        let long_body = (0..45)
            .map(|i| format!("Line {i:02}: detailed build log output spanning well past 420px"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut dl_long = DrawList::new(800.0, 2000.0, 1.0);
        let (_, uncapped_h) = draw_hud_inspector_row(
            &mut dl_long,
            &mut text,
            &mut atlas,
            &icons,
            &theme,
            10.0,
            10.0,
            760.0,
            &HudInspectorRowConfig {
                kind_label: "T3 AGENT",
                kind_color: theme.palette.primary,
                title: "Long reply",
                body: &long_body,
                body_mono: false,
                max_body_height: None,
                open_t: 1.0,
                ..HudInspectorRowConfig::default()
            },
        );
        assert!(
            uncapped_h > 600.0,
            "uncapped inspector row must not silently clip at 420px, got {uncapped_h}"
        );

        let mut dl_cap = DrawList::new(800.0, 600.0, 1.0);
        let mut callback_rect = Rect::ZERO;
        let mut callback_alpha = 0.0_f32;
        let custom_cap = draw_hud_inspector_row_custom(
            &mut dl_cap,
            &mut text,
            &mut atlas,
            &icons,
            &theme,
            10.0,
            10.0,
            760.0,
            720.0,
            &HudInspectorRowCustomConfig {
                kind_label: "NOTE",
                kind_color: theme.palette.primary_soft,
                title: "Custom capped body",
                has_body: true,
                max_body_height: Some(160.0),
                open_t: 1.0,
                ..HudInspectorRowCustomConfig::default()
            },
            |_dl, _t, _a, rect, alpha| {
                callback_rect = rect;
                callback_alpha = alpha;
            },
        );
        assert!(custom_cap.overflowed);
        assert!((custom_cap.total_height - (40.0 + 160.0 + 18.0)).abs() < 0.01);
        assert!((callback_rect.w - hud_inspector_row_body_width(760.0)).abs() < 0.01);
        assert!((callback_rect.h - 160.0).abs() < 0.01);
        assert!((callback_alpha - 1.0).abs() < 0.001);
        assert!(custom_cap.body_clip_rect.h > 150.0);

        let mut dl_half = DrawList::new(800.0, 600.0, 1.0);
        let custom_half = draw_hud_inspector_row_custom(
            &mut dl_half,
            &mut text,
            &mut atlas,
            &icons,
            &theme,
            10.0,
            10.0,
            760.0,
            520.0,
            &HudInspectorRowCustomConfig {
                kind_label: "T3 AGENT",
                kind_color: theme.palette.primary,
                title: "Custom uncapped body",
                has_body: true,
                max_body_height: None,
                open_t: 0.5,
                ..HudInspectorRowCustomConfig::default()
            },
            |_dl, _t, _a, _rect, alpha| {
                assert!((alpha - 0.5).abs() < 0.001);
            },
        );
        assert!(!custom_half.overflowed);
        assert!((custom_half.total_height - (40.0 + (520.0 + 18.0) * 0.5)).abs() < 0.01);

        let prev = draw_hud_preview_banner(
            &mut dl,
            &mut text,
            &mut atlas,
            &icons,
            &theme,
            10.0,
            200.0,
            760.0,
            &HudPreviewBannerConfig {
                badge: "PREVIEWING POTAT'S VIEW",
                message: "Showing her simplified live To-Do experience",
                exit_label: "BUILDER VIEW",
                exit_hovered: true,
                accent_override: None,
            },
        );
        assert_eq!(prev.total_height, 38.0);
        assert!(prev.exit_button.w >= 84.0);
    }
}
