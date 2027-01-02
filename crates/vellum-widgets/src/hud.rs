//! Pure-Rust GPU Tactical HUD & Cockpit Primitives driven 100% by [`vellum_theme::Theme`]
//! and Vellum's analytical FX shader modes 10, 12, 13, 14, and 15.
//!
//! Includes:
//! - [`ChamferMask`] bitmask constants (`DIAGONAL`, `ALL`, `BOTTOM_LEFT`, `BOTTOM_RIGHT`, `TOP`)
//! - [`HudPanelConfig`] & [`draw_hud_panel`] (chamfered HUD container with accent rail, optional
//!   diagonal header hatch marks `////`, and tracked header title)
//! - [`draw_hud_top_rail`] (full-width top telemetry rail with gold anchor cap & sweeping pulse)
//! - [`measure_hud_badge`] & [`draw_hud_badge`] (chamfered tactical badge with glowing dot/icon)
//! - [`HudMeterConfig`] & [`draw_hud_meter`] (segmented slanted HUD meter cells with glowing active
//!   cells & dim inactive tracks)
//! - [`draw_hud_brackets`] (precision 4-corner holo-target framing brackets)
//! - [`RadarBlip`], [`HudReactorConfig`], & [`draw_hud_reactor`] (multi-ring counter-rotating
//!   orbital reactor + 60-tick radial scale + live radar sweep cone + tracked blips + center readout)

use std::f32::consts::{FRAC_PI_2, TAU};

use vellum_core::{Color, Point, Rect, Size};
use vellum_render::{CoreIcon, DrawList, IconId, IconRegistry, TextureAtlas};
use vellum_text::{TextEngine, TextStyle};
use vellum_theme::Theme;

use crate::charts::SeverityTone;
use crate::data_table::SortDirection;
use crate::scroll::{ScrollAreaLayout, ScrollAreaState};
use crate::surface::contrasting_ink;
use crate::virtual_list::{VirtualListState, VisibleRow, draw_virtual_list_with_scrollbar};

/// Fits single-line HUD text into `max_width` by scaling `base_style.size` smoothly down toward
/// `min_font_size` (preserving proportional `line_height` and `letter_spacing`) before falling
/// back to ellipsis (`"…"`) truncation.
///
/// Prevents compact/mobile readouts (such as `"250/250"` inside a `180–250px` [`draw_hud_reactor`])
/// from truncating unnecessarily when a slight font-size reduction keeps the entire figure crisp.
pub fn fit_hud_single_line(
    text: &mut TextEngine,
    value: &str,
    base_style: TextStyle,
    max_width: f32,
    min_font_size: f32,
) -> (String, TextStyle) {
    if value.is_empty() {
        return (String::new(), base_style);
    }
    let max_w = max_width.max(1.0);
    let floor = min_font_size.max(1.0).min(base_style.size);
    let (raw_w, _) = text.measure(value, base_style, None);
    let mut fitted_style = base_style;

    if raw_w > max_w && base_style.size > floor {
        let scale_style = |from: TextStyle, new_size: f32| -> TextStyle {
            let ratio = new_size / from.size.max(1e-4);
            TextStyle {
                size: new_size,
                line_height: if from.line_height > 0.0 {
                    from.line_height * ratio
                } else {
                    0.0
                },
                letter_spacing: from.letter_spacing * ratio,
                ..from
            }
        };

        let target_size = (base_style.size * (max_w / raw_w) * 0.98).clamp(floor, base_style.size);
        fitted_style = scale_style(base_style, target_size);
        let (scaled_w, _) = text.measure(value, fitted_style, None);
        if scaled_w > max_w && fitted_style.size > floor {
            let refined_size =
                (fitted_style.size * (max_w / scaled_w) * 0.98).clamp(floor, fitted_style.size);
            fitted_style = scale_style(fitted_style, refined_size);
        }
    }

    let disp = text.truncate_to_width(value, fitted_style, max_w, "…");
    (disp, fitted_style)
}

/// Ensures an accent foreground color maintains WCAG contrast on `bg` across both dark and light
/// themes (falling back to `theme.palette.primary`, then `contrasting_ink`).
fn hud_readable_accent(theme: &Theme, candidate: Color, bg: Color) -> Color {
    let min_ratio = if theme.scheme.is_high_contrast() {
        7.0
    } else {
        4.5
    };
    if candidate.contrast_ratio(bg) >= min_ratio {
        return candidate;
    }
    if theme.palette.primary.contrast_ratio(bg) >= min_ratio {
        return theme.palette.primary;
    }
    contrasting_ink(theme, bg)
}

/// Corner bitmask helpers for [`DrawList::chamfer_rect`] and [`draw_hud_panel`].
pub struct ChamferMask;

impl ChamferMask {
    pub const NONE: u8 = 0;
    pub const TOP_LEFT: u8 = 1;
    pub const TOP_RIGHT: u8 = 2;
    pub const BOTTOM_RIGHT: u8 = 4;
    pub const BOTTOM_LEFT: u8 = 8;
    /// Classic diagonal HUD cut (top-left + bottom-right).
    pub const DIAGONAL: u8 = Self::TOP_LEFT | Self::BOTTOM_RIGHT;
    /// All four corners chamfered (octagonal frame).
    pub const ALL: u8 = 0x0F;
    /// Top corners chamfered.
    pub const TOP: u8 = Self::TOP_LEFT | Self::TOP_RIGHT;
    /// Bottom corners chamfered.
    pub const BOTTOM: u8 = Self::BOTTOM_LEFT | Self::BOTTOM_RIGHT;
}

/// Draws a full-width tactical top telemetry rail with an anchored secondary-accent cap on the
/// left and an optional sweeping light pulse (`time_secs`, pass `0.0` for static/reduced-motion).
pub fn draw_hud_top_rail(
    dl: &mut DrawList,
    rect: Rect,
    accent: Color,
    highlight: Color,
    time_secs: f32,
    animate: bool,
) {
    if rect.is_empty() {
        return;
    }
    dl.rect(rect, accent.with_alpha(0.48));
    let cap_w = (rect.w * 0.06).clamp(48.0, 84.0);
    dl.rect(Rect::new(rect.x, rect.y, cap_w, rect.h), highlight);

    if animate && rect.w > 120.0 {
        let phase = (time_secs / 5.2).fract();
        let pulse_w = 72.0;
        let px = rect.x - pulse_w + phase * (rect.w + pulse_w * 2.0);
        dl.push_clip(rect);
        dl.line_segment_gradient(
            px,
            rect.y + rect.h * 0.5,
            px + pulse_w * 0.5,
            rect.y + rect.h * 0.5,
            rect.h,
            highlight.with_alpha(0.0),
            highlight.with_alpha(0.95),
        );
        dl.line_segment_gradient(
            px + pulse_w * 0.5,
            rect.y + rect.h * 0.5,
            px + pulse_w,
            rect.y + rect.h * 0.5,
            rect.h,
            highlight.with_alpha(0.95),
            highlight.with_alpha(0.0),
        );
        dl.pop_clip();
    }
}

/// Configuration for [`draw_hud_panel`].
#[derive(Debug, Clone, Copy)]
pub struct HudPanelConfig<'a> {
    pub title: &'a str,
    pub chamfer: f32,
    pub corner_mask: u8,
    pub border_width: f32,
    pub accent_override: Option<Color>,
    pub highlight_override: Option<Color>,
    pub left_anchor_bar: bool,
    pub right_anchor_bar: bool,
    pub show_header_hatches: bool,
    pub top_cap_bar: bool,
}

impl<'a> Default for HudPanelConfig<'a> {
    fn default() -> Self {
        Self {
            title: "",
            chamfer: 12.0,
            corner_mask: ChamferMask::DIAGONAL,
            border_width: 1.0,
            accent_override: None,
            highlight_override: None,
            left_anchor_bar: false,
            right_anchor_bar: false,
            show_header_hatches: true,
            top_cap_bar: true,
        }
    }
}

/// Draws a chamfered tactical HUD container panel with optional header title, diagonal `////`
/// telemetry hatch ticks, top highlight cap bar, and side anchor stripe. Returns the usable
/// inner content [`Rect`] below the header.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_panel(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    config: &HudPanelConfig<'_>,
) -> Rect {
    if rect.w < 24.0 || rect.h < 24.0 {
        return Rect::ZERO;
    }

    let accent = config.accent_override.unwrap_or(theme.palette.primary);
    let highlight = config.highlight_override.unwrap_or(theme.palette.warning);
    let fill = theme.palette.card.with_alpha(if theme.scheme.is_dark() { 0.92 } else { 0.96 });
    let border = accent.with_alpha(if theme.scheme.is_high_contrast() {
        0.95
    } else if theme.scheme.is_dark() {
        0.36
    } else {
        0.48
    });

    if !theme.scheme.is_high_contrast() {
        dl.rect_shadow(
            rect.inset(1.5),
            config.chamfer * 0.65,
            Color::TRANSPARENT,
            Color::TRANSPARENT,
            theme.palette.shadow_soft.mul_alpha(0.65),
            0.0,
            6.0,
            14.0,
            0.0,
            0.0,
            0.0,
            0.0,
            Color::TRANSPARENT,
            false,
        );
    }

    dl.chamfer_rect(
        rect,
        config.chamfer,
        fill,
        config.border_width,
        border,
        config.corner_mask,
    );

    // Signature gold/amber top-left horizontal highlight cap bar
    if config.top_cap_bar {
        let start_x = if (config.corner_mask & ChamferMask::TOP_LEFT) != 0 {
            rect.x + config.chamfer + 6.0
        } else {
            rect.x + 10.0
        };
        let cap_w = (rect.w * 0.14).clamp(28.0, 64.0);
        dl.rect(Rect::new(start_x, rect.y - 1.0, cap_w, 2.5), highlight);
    }

    // Optional solid side accent stripes (wing cards)
    if config.left_anchor_bar {
        let top_off = if (config.corner_mask & ChamferMask::TOP_LEFT) != 0 {
            config.chamfer + 2.0
        } else {
            2.0
        };
        let bot_off = if (config.corner_mask & ChamferMask::BOTTOM_LEFT) != 0 {
            config.chamfer + 2.0
        } else {
            2.0
        };
        let bar_h = (rect.h - top_off - bot_off).max(4.0);
        dl.rect(Rect::new(rect.x, rect.y + top_off, 2.5, bar_h), accent);
    }
    if config.right_anchor_bar {
        let top_off = if (config.corner_mask & ChamferMask::TOP_RIGHT) != 0 {
            config.chamfer + 2.0
        } else {
            2.0
        };
        let bot_off = if (config.corner_mask & ChamferMask::BOTTOM_RIGHT) != 0 {
            config.chamfer + 2.0
        } else {
            2.0
        };
        let bar_h = (rect.h - top_off - bot_off).max(4.0);
        dl.rect(Rect::new(rect.right() - 2.5, rect.y + top_off, 2.5, bar_h), accent);
    }

    let pad_x = 14.0;
    if config.title.is_empty() {
        return Rect::new(
            rect.x + pad_x,
            rect.y + 10.0,
            (rect.w - pad_x * 2.0).max(1.0),
            (rect.h - 20.0).max(1.0),
        );
    }

    let hdr_h = 32.0;
    let title_x = rect.x + pad_x;
    let title_cand = config.accent_override.unwrap_or(theme.palette.primary_soft);
    let title_col = hud_readable_accent(theme, title_cand, theme.palette.card);
    let title_style = TextStyle::display_bold(theme.sp(11.5), title_col).with_letter_spacing(1.4);
    let has_hatches = config.show_header_hatches && rect.w >= 160.0;
    let hatches_reserve = if has_hatches { 48.0 } else { 0.0 };
    let avail_title_w = (rect.w - pad_x * 2.0 - hatches_reserve).max(40.0);
    let disp_title = text.truncate_to_width(config.title, title_style, avail_title_w, "…");
    let (_, th) = text.measure(&disp_title, title_style, None);
    text.draw(
        dl,
        atlas,
        &disp_title,
        title_x,
        rect.y + (hdr_h - th) * 0.5 + 1.0,
        None,
        title_style,
    );

    // Signature `////` diagonal hatch marks on header right
    if has_hatches {
        let mut hx = rect.right() - pad_x - 38.0;
        let hy_top = rect.y + 11.0;
        let hy_bot = rect.y + 21.0;
        for i in 0..4 {
            let col = if i == 3 {
                highlight
            } else {
                theme.palette.ink.with_alpha(0.68)
            };
            dl.line_segment(hx + 4.0, hy_top, hx, hy_bot, 2.0, col);
            hx += 8.0;
        }
    }

    // Crisp hairline divider under header
    dl.rect(
        Rect::new(rect.x + pad_x, rect.y + hdr_h, (rect.w - pad_x * 2.0).max(1.0), 1.0),
        accent.with_alpha(0.32),
    );

    Rect::new(
        rect.x + pad_x,
        rect.y + hdr_h + 8.0,
        (rect.w - pad_x * 2.0).max(1.0),
        (rect.h - hdr_h - 18.0).max(1.0),
    )
}

/// Handle returned by [`draw_hud_panel_begin`] and consumed by [`draw_hud_panel_end`] to finalize
/// the chamfered panel height and side anchor stripes once variable-height content is laid out.
#[derive(Debug, Clone, Copy)]
pub struct HudPanelSpan {
    fx_idx: Option<usize>,
    x: f32,
    y: f32,
    w: f32,
    chamfer: f32,
    corner_mask: u8,
    left_anchor_bar: bool,
    right_anchor_bar: bool,
    accent: Color,
}

/// Begins a variable-height chamfered Space-HUD container panel at `(x, y)` with width `w`.
///
/// Emits the chamfered background quad, top highlight cap bar, optional tracked uppercase title,
/// diagonal `////` header hatches, and hairline divider in a single pass, returning
/// `(span, content_origin, content_width)`. After drawing the panel's variable-height content,
/// call [`draw_hud_panel_end`] with the final panel height to patch the chamfered quad height and
/// paint optional side anchor stripes.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_panel_begin(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    config: &HudPanelConfig<'_>,
) -> (HudPanelSpan, Point, f32) {
    let accent = config.accent_override.unwrap_or(theme.palette.primary);
    let highlight = config.highlight_override.unwrap_or(theme.palette.warning);
    let pad_x = 14.0;
    let content_w = (w - pad_x * 2.0).max(1.0);

    if w < 24.0 {
        return (
            HudPanelSpan {
                fx_idx: None,
                x,
                y,
                w,
                chamfer: config.chamfer,
                corner_mask: config.corner_mask,
                left_anchor_bar: false,
                right_anchor_bar: false,
                accent,
            },
            Point::new(x + pad_x, y + 10.0),
            content_w,
        );
    }

    let fill = theme
        .palette
        .card
        .with_alpha(if theme.scheme.is_dark() { 0.92 } else { 0.96 });
    let border = accent.with_alpha(if theme.scheme.is_high_contrast() {
        0.95
    } else if theme.scheme.is_dark() {
        0.36
    } else {
        0.48
    });

    let prev_len = dl.fx_cmds.len();
    // Generous placeholder height keeps scrolled tall cards inside the clip frustum until end().
    dl.chamfer_rect(
        Rect::new(x, y, w, 8192.0),
        config.chamfer,
        fill,
        config.border_width,
        border,
        config.corner_mask,
    );
    let fx_idx = (dl.fx_cmds.len() > prev_len).then_some(prev_len);

    if config.top_cap_bar {
        let start_x = if (config.corner_mask & ChamferMask::TOP_LEFT) != 0 {
            x + config.chamfer + 6.0
        } else {
            x + 10.0
        };
        let cap_w = (w * 0.14).clamp(28.0, 64.0);
        dl.rect(Rect::new(start_x, y - 1.0, cap_w, 2.5), highlight);
    }

    let content_y = if config.title.is_empty() {
        y + 10.0
    } else {
        let hdr_h = 30.0;
        let title_x = x + pad_x;
        let title_cand = config.accent_override.unwrap_or(theme.palette.primary_soft);
        let title_col = hud_readable_accent(theme, title_cand, theme.palette.card);
        let title_style = TextStyle::display_bold(theme.sp(11.0), title_col).with_letter_spacing(1.3);
        let (_, th) = text.measure(config.title, title_style, None);
        let max_title_w = if config.show_header_hatches && w >= 160.0 {
            (w - pad_x * 2.0 - 48.0).max(40.0)
        } else {
            (w - pad_x * 2.0).max(40.0)
        };
        let disp = text.truncate_to_width(config.title, title_style, max_title_w, "…");
        text.draw(
            dl,
            atlas,
            &disp,
            title_x,
            y + (hdr_h - th) * 0.5 + 1.0,
            None,
            title_style,
        );

        if config.show_header_hatches && w >= 160.0 {
            let mut hx = x + w - pad_x - 38.0;
            let hy_top = y + 10.0;
            let hy_bot = y + 20.0;
            for i in 0..4 {
                let col = if i == 3 {
                    highlight
                } else {
                    theme.palette.ink.with_alpha(0.68)
                };
                dl.line_segment(hx + 4.0, hy_top, hx, hy_bot, 2.0, col);
                hx += 8.0;
            }
        }

        dl.rect(
            Rect::new(x + pad_x, y + hdr_h, content_w, 1.0),
            accent.with_alpha(0.32),
        );
        y + hdr_h + 8.0
    };

    let span = HudPanelSpan {
        fx_idx,
        x,
        y,
        w,
        chamfer: config.chamfer,
        corner_mask: config.corner_mask,
        left_anchor_bar: config.left_anchor_bar,
        right_anchor_bar: config.right_anchor_bar,
        accent,
    };
    (span, Point::new(x + pad_x, content_y), content_w)
}

/// Finalizes a variable-height chamfered HUD panel opened with [`draw_hud_panel_begin`],
/// updating its chamfered shell height to `final_h` and drawing optional side anchor stripes.
pub fn draw_hud_panel_end(dl: &mut DrawList, span: HudPanelSpan, final_h: f32) -> Rect {
    let h = final_h.max(24.0);
    if let Some(idx) = span.fx_idx
        && let Some(inst) = dl.fx_cmds.get_mut(idx)
    {
        inst.rect[3] = h * dl.scale_factor;
    }

    if span.left_anchor_bar && span.w >= 24.0 {
        let top_off = if (span.corner_mask & ChamferMask::TOP_LEFT) != 0 {
            span.chamfer + 2.0
        } else {
            2.0
        };
        let bot_off = if (span.corner_mask & ChamferMask::BOTTOM_LEFT) != 0 {
            span.chamfer + 2.0
        } else {
            2.0
        };
        let bar_h = (h - top_off - bot_off).max(4.0);
        dl.rect(Rect::new(span.x, span.y + top_off, 2.5, bar_h), span.accent);
    }
    if span.right_anchor_bar && span.w >= 24.0 {
        let top_off = if (span.corner_mask & ChamferMask::TOP_RIGHT) != 0 {
            span.chamfer + 2.0
        } else {
            2.0
        };
        let bot_off = if (span.corner_mask & ChamferMask::BOTTOM_RIGHT) != 0 {
            span.chamfer + 2.0
        } else {
            2.0
        };
        let bar_h = (h - top_off - bot_off).max(4.0);
        dl.rect(
            Rect::new(span.x + span.w - 2.5, span.y + top_off, 2.5, bar_h),
            span.accent,
        );
    }

    Rect::new(span.x, span.y, span.w, h)
}

/// Measures a chamfered [`draw_hud_badge`].
pub fn measure_hud_badge(
    text: &mut TextEngine,
    theme: &Theme,
    label: &str,
    has_icon: bool,
) -> Size {
    let st = TextStyle::display_bold(theme.sp(10.5), Color::TRANSPARENT).with_letter_spacing(1.1);
    let (tw, th) = if label.is_empty() {
        (0.0, st.effective_line_height())
    } else {
        text.measure(label, st, None)
    };
    let lead = if has_icon { 15.0 } else { 11.0 };
    let gap = if label.is_empty() { 0.0 } else { 6.0 };
    let w = (18.0 + lead + gap + tw).max(28.0);
    let h = (th + 9.0).max(23.0);
    Size::new(w, h)
}

/// Draws a chamfered Space-HUD badge with an optional vector icon (or glowing indicator dot)
/// and WCAG-compliant foreground contrast.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_badge(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    anchor: Point,
    label: &str,
    accent: Color,
    icon: Option<CoreIcon>,
) -> Rect {
    let sz = measure_hud_badge(text, theme, label, icon.is_some());
    let rect = Rect::new(anchor.x, anchor.y, sz.width, sz.height);
    let bg = theme.palette.card.lerp(accent, if theme.scheme.is_dark() { 0.16 } else { 0.12 });
    let border = accent.with_alpha(if theme.scheme.is_high_contrast() { 0.95 } else { 0.58 });
    dl.chamfer_rect(rect, 6.0, bg, 1.0, border, ChamferMask::DIAGONAL);

    let fg = if accent.contrast_ratio(bg) >= 4.5 {
        accent
    } else {
        contrasting_ink(theme, bg)
    };

    let lead_x = rect.x + 9.0;
    let text_x = if let Some(ic) = icon {
        let isz = 12.0;
        dl.icon(
            atlas,
            icons,
            IconId::Core(ic),
            Rect::new(lead_x, rect.y + (rect.h - isz) * 0.5, isz, isz),
            fg,
        );
        lead_x + isz + 6.0
    } else {
        let dot_r = 3.2;
        dl.round_rect(
            Rect::new(lead_x, rect.y + rect.h * 0.5 - dot_r, dot_r * 2.0, dot_r * 2.0),
            dot_r,
            accent,
        );
        lead_x + dot_r * 2.0 + 6.0
    };

    if !label.is_empty() {
        let st = TextStyle::display_bold(theme.sp(10.5), fg).with_letter_spacing(1.1);
        let (_, th) = text.measure(label, st, None);
        text.draw(dl, atlas, label, text_x, rect.y + (rect.h - th) * 0.5, None, st);
    }

    rect
}

/// Draws a chamfered Space-HUD badge fitted strictly within `max_width`, smoothly scaling down
/// and truncating the label when space is tight so badges never overflow narrow cards.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_badge_fitted(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    anchor: Point,
    label: &str,
    accent: Color,
    icon: Option<CoreIcon>,
    max_width: f32,
) -> Rect {
    let lead = if icon.is_some() { 15.0 } else { 11.0 };
    let gap = if label.is_empty() { 0.0 } else { 6.0 };
    let chrome_w = 18.0 + lead + gap;
    let max_w = max_width.max(28.0);
    let max_lbl_w = (max_w - chrome_w).max(12.0);
    let base_st = TextStyle::display_bold(theme.sp(10.5), Color::TRANSPARENT).with_letter_spacing(1.1);
    let (disp, fitted_st) = if label.is_empty() {
        (String::new(), base_st)
    } else {
        fit_hud_single_line(text, label, base_st, max_lbl_w, theme.sp(8.6))
    };
    let (tw, th) = if disp.is_empty() {
        (0.0, fitted_st.effective_line_height())
    } else {
        text.measure(&disp, fitted_st, None)
    };
    let w = (chrome_w + tw).clamp(28.0, max_w);
    let h = (th + 9.0).max(23.0);
    let rect = Rect::new(anchor.x, anchor.y, w, h);
    let bg = theme
        .palette
        .card
        .lerp(accent, if theme.scheme.is_dark() { 0.16 } else { 0.12 });
    let border = accent.with_alpha(if theme.scheme.is_high_contrast() {
        0.95
    } else {
        0.58
    });
    dl.chamfer_rect(rect, 6.0, bg, 1.0, border, ChamferMask::DIAGONAL);

    let fg = if accent.contrast_ratio(bg) >= 4.5 {
        accent
    } else {
        contrasting_ink(theme, bg)
    };

    let lead_x = rect.x + 9.0;
    let text_x = if let Some(ic) = icon {
        let isz = 12.0;
        dl.icon(
            atlas,
            icons,
            IconId::Core(ic),
            Rect::new(lead_x, rect.y + (rect.h - isz) * 0.5, isz, isz),
            fg,
        );
        lead_x + isz + 6.0
    } else {
        let dot_r = 3.2;
        dl.round_rect(
            Rect::new(lead_x, rect.y + rect.h * 0.5 - dot_r, dot_r * 2.0, dot_r * 2.0),
            dot_r,
            accent,
        );
        lead_x + dot_r * 2.0 + 6.0
    };

    if !disp.is_empty() {
        let draw_st = TextStyle { color: fg, ..fitted_st };
        let (_, draw_th) = text.measure(&disp, draw_st, None);
        text.draw(
            dl,
            atlas,
            &disp,
            text_x,
            rect.y + (rect.h - draw_th) * 0.5,
            None,
            draw_st,
        );
    }

    rect
}

/// Configuration for [`draw_hud_meter`].
#[derive(Debug, Clone, Copy)]
pub struct HudMeterConfig {
    pub segments: usize,
    pub slant_px: f32,
    pub gap_px: f32,
    pub active_color: Color,
    pub peak_color: Color,
    pub inactive_color: Color,
}

impl HudMeterConfig {
    pub fn from_theme(theme: &Theme) -> Self {
        Self {
            segments: 12,
            slant_px: 3.0,
            gap_px: 3.5,
            active_color: theme.palette.warning,
            peak_color: theme.palette.primary_soft,
            inactive_color: theme.palette.primary.with_alpha(0.18),
        }
    }
}

/// Draws a segmented angular HUD meter (`//////`) with razor-sharp 45° chamfered cells,
/// glowing active bars, and recessed inactive slots.
pub fn draw_hud_meter(
    dl: &mut DrawList,
    rect: Rect,
    fill_01: f32,
    config: &HudMeterConfig,
) {
    let segs = config.segments.clamp(2, 40);
    if rect.w < 16.0 || rect.h < 4.0 {
        return;
    }
    let clamped = if fill_01.is_finite() {
        fill_01.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let lit = (clamped * segs as f32).round() as usize;
    let gap = config.gap_px.max(2.0);
    let total_gap = gap * (segs - 1) as f32;
    let seg_w = ((rect.w - total_gap) / segs as f32).max(3.0);
    let seg_h = (rect.h - 2.0).max(4.0);
    let y_top = rect.y + (rect.h - seg_h) * 0.5;
    let chamfer = if config.slant_px.abs() < 0.25 {
        0.0
    } else {
        (seg_h * 0.34).min(seg_w * 0.44).max(2.0)
    };
    let mask = ChamferMask::TOP_LEFT | ChamferMask::BOTTOM_RIGHT;

    for i in 0..segs {
        let sx = rect.x + i as f32 * (seg_w + gap);
        let seg_r = Rect::new(sx, y_top, seg_w, seg_h);
        let is_lit = i < lit;
        let col = if is_lit {
            if i + 1 == lit && lit >= (segs * 3) / 4 {
                config.peak_color
            } else {
                config.active_color
            }
        } else {
            config.inactive_color
        };

        if chamfer <= 0.5 {
            dl.rect(seg_r, col);
        } else {
            let border = if is_lit {
                col.lighten(0.24).with_alpha(0.75)
            } else {
                col.with_alpha(0.32)
            };
            dl.chamfer_rect(seg_r, chamfer, col, 1.0, border, mask);
        }
    }
}

/// Draws precision 4-corner holo-target brackets around `rect` (accenting active focus or charts).
pub fn draw_hud_brackets(
    dl: &mut DrawList,
    rect: Rect,
    arm_len: f32,
    thickness: f32,
    color: Color,
    corner_dot: Option<Color>,
) {
    if rect.w < 12.0 || rect.h < 12.0 {
        return;
    }
    let len = arm_len.min(rect.w * 0.3).min(rect.h * 0.3).max(4.0);
    let t = thickness.max(1.0);

    // Top-left
    dl.rect(Rect::new(rect.x, rect.y, len, t), color);
    dl.rect(Rect::new(rect.x, rect.y, t, len), color);
    // Top-right
    dl.rect(Rect::new(rect.right() - len, rect.y, len, t), color);
    dl.rect(Rect::new(rect.right() - t, rect.y, t, len), color);
    // Bottom-left
    dl.rect(Rect::new(rect.x, rect.bottom() - t, len, t), color);
    dl.rect(Rect::new(rect.x, rect.bottom() - len, t, len), color);
    // Bottom-right
    dl.rect(Rect::new(rect.right() - len, rect.bottom() - t, len, t), color);
    dl.rect(Rect::new(rect.right() - t, rect.bottom() - len, t, len), color);

    if let Some(dot) = corner_dot {
        let d = (t * 2.0).clamp(3.0, 5.0);
        dl.rect(Rect::new(rect.x - 1.0, rect.y - 1.0, d, d), dot);
        dl.rect(Rect::new(rect.right() - d + 1.0, rect.bottom() - d + 1.0, d, d), dot);
    }
}

/// One live tracked node blip rendered inside [`draw_hud_reactor`].
#[derive(Debug, Clone, Copy)]
pub struct RadarBlip<'a> {
    pub label: &'a str,
    /// Polar angle in radians (`0` = 3 o'clock, `-PI/2` = 12 o'clock).
    pub angle_rad: f32,
    /// Normalized radial distance (`0.18..0.88`).
    pub radius_norm: f32,
    pub color: Color,
    pub active: bool,
}

/// Configuration for [`draw_hud_reactor`].
#[derive(Debug, Clone, Copy)]
pub struct HudReactorConfig<'a> {
    pub center_title: &'a str,
    pub center_value: &'a str,
    pub center_sub: &'a str,
    pub time_secs: f32,
    pub animate: bool,
    pub show_radar_sweep: bool,
    pub accent_override: Option<Color>,
    pub highlight_override: Option<Color>,
}

impl<'a> Default for HudReactorConfig<'a> {
    fn default() -> Self {
        Self {
            center_title: "CORE",
            center_value: "100%",
            center_sub: "ONLINE",
            time_secs: 0.0,
            animate: true,
            show_radar_sweep: true,
            accent_override: None,
            highlight_override: None,
        }
    }
}

/// Draws a multi-ring counter-rotating tactical orbital reactor + 60-tick radial compass +
/// optional live radar sweep cone + tracked node blips + center telemetry readout.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_reactor(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    blips: &[RadarBlip<'_>],
    config: &HudReactorConfig<'_>,
) {
    let dim = rect.w.min(rect.h);
    if dim < 80.0 {
        return;
    }

    let cx = rect.x + rect.w * 0.5;
    let cy = rect.y + rect.h * 0.5;
    let radius = dim * 0.5 - 6.0;
    let accent = config.accent_override.unwrap_or(theme.palette.primary);
    let bright = theme.palette.primary_soft;
    let gold = config.highlight_override.unwrap_or(theme.palette.warning);
    let t = if config.animate { config.time_secs } else { 0.35 };

    // 1. Live radar sweep disc + concentric range circles + gold leading beam (FX Mode 15)
    let radar_r = radius * 0.84;
    let radar_box = Rect::new(cx - radar_r, cy - radar_r, radar_r * 2.0, radar_r * 2.0);
    if config.show_radar_sweep {
        let sweep_ang = t * 0.85 - FRAC_PI_2;
        dl.radar_sweep(
            radar_box,
            sweep_ang,
            1.18,
            3,
            accent.with_alpha(0.75),
            gold.with_alpha(0.92),
        );
    }

    // 2. Precision 60-tick outer compass scale (major ticks every 5th, gold cardinal pointer at 12h)
    let tick_outer = radius;
    for i in 0..60 {
        let ang = (i as f32 / 60.0) * TAU - FRAC_PI_2;
        let is_major = i % 5 == 0;
        let inner = if is_major {
            tick_outer - 8.5
        } else {
            tick_outer - 4.2
        };
        let col = if i == 0 {
            gold
        } else if is_major {
            theme.palette.ink.with_alpha(0.85)
        } else {
            accent.with_alpha(0.52)
        };
        let w = if i == 0 {
            2.2
        } else if is_major {
            1.6
        } else {
            1.0
        };
        let (sa, ca) = ang.sin_cos();
        dl.line_segment(
            cx + ca * inner,
            cy + sa * inner,
            cx + ca * tick_outer,
            cy + sa * tick_outer,
            w,
            col,
        );
    }

    // 3. Outer counter-rotating heavy segmented arcs (FX Mode 14)
    let outer_arc_r = radius * 0.91;
    let outer_box = Rect::new(
        cx - outer_arc_r,
        cy - outer_arc_r,
        outer_arc_r * 2.0,
        outer_arc_r * 2.0,
    );
    let cw = t * 0.28;
    for k in 0..3 {
        let base = cw + k as f32 * (TAU / 3.0);
        dl.arc_ring(
            outer_box,
            base,
            0.92,
            4.5,
            accent.with_alpha(0.35),
            accent.with_alpha(0.88),
        );
    }

    // 4. Inner counter-rotating gold + bright segmented orbital arcs (FX Mode 14)
    let mid_r = radius * 0.68;
    let mid_box = Rect::new(cx - mid_r, cy - mid_r, mid_r * 2.0, mid_r * 2.0);
    let ccw = -t * 0.44;
    dl.arc_ring(mid_box, ccw, 1.35, 3.0, gold.with_alpha(0.45), gold.with_alpha(0.95));
    dl.arc_ring(
        mid_box,
        ccw + std::f32::consts::PI,
        1.15,
        2.5,
        bright.with_alpha(0.35),
        bright.with_alpha(0.82),
    );

    // 5. Inner core ring frame with recessed optical well for crisp center legibility
    let compact = dim < 160.0;
    let core_r = radius * if compact { 0.50 } else { 0.44 };
    let core_box = Rect::new(cx - core_r, cy - core_r, core_r * 2.0, core_r * 2.0);
    dl.round_rect(
        core_box,
        core_r,
        theme.palette.well.with_alpha(if compact { 0.90 } else { 0.84 }),
    );
    dl.arc_ring(core_box, 0.0, TAU, 1.6, bright.with_alpha(0.72), bright.with_alpha(0.72));

    // 6. Tracked live subsystem radar blips + concise labels
    let blip_st = TextStyle::mono_semibold(theme.sp(9.5), theme.palette.ink_strong);
    for blip in blips {
        let r = radar_r * blip.radius_norm.clamp(0.46, 0.88);
        let (sa, ca) = blip.angle_rad.sin_cos();
        let bx = cx + ca * r;
        let by = cy + sa * r;
        let dot_r = if blip.active { 4.2 } else { 3.2 };
        if blip.active {
            dl.round_rect(
                Rect::new(bx - dot_r * 2.0, by - dot_r * 2.0, dot_r * 4.0, dot_r * 4.0),
                dot_r * 2.0,
                blip.color.with_alpha(0.24),
            );
        }
        dl.round_rect(
            Rect::new(bx - dot_r, by - dot_r, dot_r * 2.0, dot_r * 2.0),
            dot_r,
            blip.color,
        );
        if !blip.label.is_empty() && dim >= 200.0 {
            let (lw, lh) = text.measure(blip.label, blip_st, None);
            let pad_x = 4.5;
            let pad_y = 2.0;
            let pill_w = lw + pad_x * 2.0;
            let pill_h = lh + pad_y * 2.0;
            let raw_px = if ca >= 0.0 {
                bx + 8.5
            } else {
                bx - 8.5 - pill_w
            };
            let px = raw_px.clamp(rect.x + 2.0, (rect.right() - pill_w - 2.0).max(rect.x + 2.0));
            let py = (by - pill_h * 0.5)
                .clamp(rect.y + 2.0, (rect.bottom() - pill_h - 2.0).max(rect.y + 2.0));
            dl.chamfer_rect(
                Rect::new(px, py, pill_w, pill_h),
                3.0,
                theme.palette.canvas.with_alpha(0.84),
                1.0,
                blip.color.with_alpha(0.45),
                ChamferMask::DIAGONAL,
            );
            text.draw(dl, atlas, blip.label, px + pad_x, py + pad_y, None, blip_st);
        }
    }

    // 7. Center telemetry readout (Title / Hero Value / Sub) — bounded strictly inside core disc
    let title_col = hud_readable_accent(theme, gold, theme.palette.canvas);
    let title_st = TextStyle::display_bold(
        theme.sp(if compact { 8.2 } else { 9.8 }),
        title_col,
    )
    .with_letter_spacing(if compact { 1.0 } else { 1.5 });
    let base_val_size = theme.sp(if compact {
        (dim * 0.125).clamp(13.0, 24.0)
    } else {
        (dim * 0.095).clamp(16.0, 24.0)
    });
    let base_val_st = TextStyle::mono_bold(base_val_size, theme.palette.ink_strong);
    let sub_st = TextStyle::mono(theme.sp(if compact { 8.0 } else { 9.0 }), theme.palette.ink_muted);

    let max_core_w = (core_r * if compact { 1.72 } else { 1.88 }).max(if compact { 44.0 } else { 60.0 });
    let title_disp = text.truncate_to_width(config.center_title, title_st, max_core_w, "…");
    let val_floor = theme.sp(11.5).min(base_val_size);
    let (val_disp, val_st) =
        fit_hud_single_line(text, config.center_value, base_val_st, max_core_w, val_floor);
    let sub_disp = text.truncate_to_width(config.center_sub, sub_st, max_core_w, "…");

    let (tw, th) = text.measure(&title_disp, title_st, None);
    let (vw, vh) = text.measure(&val_disp, val_st, None);
    let (sw, sh) = text.measure(&sub_disp, sub_st, None);
    let row_gap = if compact { 1.0 } else { 2.0 };
    let stack_h = th + vh + sh + row_gap * 2.0;
    let top_y = cy - stack_h * 0.5;

    text.draw(dl, atlas, &title_disp, cx - tw * 0.5, top_y, None, title_st);
    text.draw(dl, atlas, &val_disp, cx - vw * 0.5, top_y + th + row_gap, None, val_st);
    text.draw(dl, atlas, &sub_disp, cx - sw * 0.5, top_y + th + vh + row_gap * 2.0, None, sub_st);
}

/// Layers an interactive pointer-reactive specular spotlight & edge glow (FX Mode 17) tailored
/// to a diagonally chamfered tactical HUD panel (`ChamferMask::DIAGONAL`).
pub fn draw_hud_spotlight(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    chamfer: f32,
    pointer: Point,
) {
    draw_hud_spotlight_masked(dl, theme, rect, chamfer, ChamferMask::DIAGONAL, pointer);
}

/// Layers an interactive pointer-reactive specular spotlight & edge glow (FX Mode 17) tailored
/// to a tactical HUD panel with an arbitrary [`ChamferMask`].
pub fn draw_hud_spotlight_masked(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    chamfer: f32,
    corner_mask: u8,
    pointer: Point,
) {
    if rect.is_empty() || !theme.ambient_effects || theme.scheme.is_high_contrast() {
        return;
    }
    dl.surface_spotlight_chamfered(
        rect,
        pointer,
        chamfer.max(1.0),
        corner_mask,
        theme.palette.primary_soft.with_alpha(if theme.scheme.is_light() {
            0.06
        } else {
            0.085
        }),
        theme.palette.warning.with_alpha(if theme.scheme.is_light() {
            0.38
        } else {
            0.52
        }),
    );
}

/// Draws an interactive, angular Space-HUD scrollbar directly from a Vellum [`ScrollAreaLayout`]
/// and [`ScrollAreaState`].
///
/// Renders a recessed tactical rail with end-cap ticks and a 45° chamfered draggable thumb
/// (`ChamferMask::TOP_LEFT | ChamferMask::BOTTOM_RIGHT`) with hover/drag gold luminescence and
/// subtle center grip notches.
pub fn draw_hud_scrollbar(
    dl: &mut DrawList,
    theme: &Theme,
    layout: &ScrollAreaLayout,
    state: &ScrollAreaState,
) {
    let Some(thumb) = layout.thumb_rect else {
        return;
    };
    let track = layout.track_rect;
    if track.w < 2.0 || track.h < 8.0 {
        return;
    }

    let accent = theme.palette.primary;
    let bright = theme.palette.primary_soft;
    let gold = theme.palette.warning;
    let active = state.scrollbar_dragging;
    let hovered = state.scrollbar_hovered;

    // 1. Recessed rail track with crisp border
    dl.chamfer_rect(
        track,
        (track.w * 0.25).min(2.0),
        theme.palette.well.with_alpha(0.76),
        1.0,
        if active {
            gold.with_alpha(0.65)
        } else if hovered {
            bright.with_alpha(0.48)
        } else {
            accent.with_alpha(0.28)
        },
        ChamferMask::ALL,
    );

    // Subtle top & bottom rail anchor ticks
    let cap_col = if active {
        gold
    } else if hovered {
        bright.with_alpha(0.82)
    } else {
        accent.with_alpha(0.55)
    };
    dl.rect(Rect::new(track.x - 1.0, track.y, track.w + 2.0, 1.5), cap_col);
    dl.rect(
        Rect::new(track.x - 1.0, track.bottom() - 1.5, track.w + 2.0, 1.5),
        cap_col,
    );

    // 2. 45-degree chamfered thumb with hover/drag state highlight
    let (fill, border) = if active {
        (gold, theme.palette.ink_strong.with_alpha(0.9))
    } else if hovered {
        (bright.with_alpha(0.92), gold)
    } else {
        (accent.with_alpha(0.74), bright.with_alpha(0.85))
    };
    let chamfer = (thumb.w * 0.36).clamp(1.5, 3.0);
    dl.chamfer_rect(
        thumb,
        chamfer,
        fill,
        1.0,
        border,
        ChamferMask::TOP_LEFT | ChamferMask::BOTTOM_RIGHT,
    );

    // 3. Center tactile grip notches when thumb is tall enough
    if thumb.h >= 34.0 && thumb.w >= 6.0 {
        let grip_col = if active || hovered {
            theme.palette.canvas.with_alpha(0.72)
        } else {
            theme.palette.canvas.with_alpha(0.52)
        };
        let gx = thumb.x + 2.0;
        let gw = (thumb.w - 4.0).max(2.0);
        let cy = thumb.y + thumb.h * 0.5;
        for dy in [-4.0_f32, 0.0, 4.0] {
            dl.rect(Rect::new(gx, cy + dy - 0.5, gw, 1.2), grip_col);
        }
    }
}

/// Configuration for [`draw_hud_button`] and [`draw_hud_button_anim`].
#[derive(Debug, Clone, Copy)]
pub struct HudButtonConfig {
    pub chamfer: f32,
    pub corner_mask: u8,
    pub active: bool,
    pub hovered: bool,
    pub accent_override: Option<Color>,
    pub icon: Option<CoreIcon>,
    pub font_size: f32,
    pub letter_spacing: f32,
    pub bottom_indicator: bool,
}

impl Default for HudButtonConfig {
    fn default() -> Self {
        Self {
            chamfer: 6.0,
            corner_mask: ChamferMask::DIAGONAL,
            active: false,
            hovered: false,
            accent_override: None,
            icon: None,
            font_size: 11.0,
            letter_spacing: 1.0,
            bottom_indicator: false,
        }
    }
}

/// Draws a chamfered Space-HUD interactive control plate / navigation tab / button with optional
/// leading icon, bottom active bar, and WCAG-verified foreground contrast across all themes.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_button(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    label: &str,
    config: &HudButtonConfig,
) {
    draw_hud_button_anim(
        dl,
        text,
        atlas,
        icons,
        theme,
        rect,
        label,
        config,
        if config.hovered { 1.0 } else { 0.0 },
        0.0,
        false,
    );
}

/// Draws a chamfered Space-HUD interactive button with continuous spring `hover_t` (`0..=1`),
/// `press_t` (`0..=1`) tactile recoil, and `disabled` state dimming.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_button_anim(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    label: &str,
    config: &HudButtonConfig,
    hover_t: f32,
    press_t: f32,
    disabled: bool,
) {
    if rect.w < 8.0 || rect.h < 8.0 {
        return;
    }

    let ht = if disabled { 0.0 } else { hover_t.clamp(0.0, 1.0) };
    let pt = if disabled { 0.0 } else { press_t.clamp(0.0, 1.0) };
    let alpha_mul = if disabled { 0.45 } else { 1.0 };

    // Subtle tactile press inset while preserving hit-target bounds outside
    let r = if pt > 0.01 {
        let inset_x = pt * 0.8;
        let inset_y = pt * 0.9;
        Rect::new(
            rect.x + inset_x,
            rect.y + inset_y,
            (rect.w - inset_x * 2.0).max(4.0),
            (rect.h - inset_y * 2.0).max(4.0),
        )
    } else {
        rect
    };

    let accent = config.accent_override.unwrap_or(if config.active {
        theme.palette.warning
    } else {
        theme.palette.primary
    });
    let base_surface = theme.palette.card;
    let rest_fill = base_surface.with_alpha(if theme.scheme.is_dark() { 0.86 } else { 0.94 });
    let hover_mix = if theme.scheme.is_dark() { 0.16 } else { 0.11 };
    let active_mix = if theme.scheme.is_dark() { 0.25 } else { 0.19 };
    let fill = if config.active {
        base_surface
            .lerp(accent, active_mix + ht * 0.06)
            .mul_alpha(alpha_mul)
    } else {
        rest_fill
            .lerp(base_surface.lerp(accent, hover_mix), ht)
            .mul_alpha(alpha_mul)
    };

    let rest_border = theme.palette.primary.with_alpha(if theme.scheme.is_high_contrast() {
        0.88
    } else if theme.scheme.is_dark() {
        0.38
    } else {
        0.55
    });
    let hover_border = theme.palette.primary_soft.lerp(accent, 0.55);
    let border = if config.active {
        accent.mul_alpha(alpha_mul)
    } else {
        rest_border.lerp(hover_border, ht).mul_alpha(alpha_mul)
    };

    dl.chamfer_rect(
        r,
        config.chamfer,
        fill,
        if config.active {
            1.35
        } else {
            1.0 + ht * 0.3
        },
        border,
        config.corner_mask,
    );

    if config.bottom_indicator && config.active && !disabled {
        let ind_w = (r.w - config.chamfer * 2.0).max(8.0);
        dl.rect(
            Rect::new(r.x + (r.w - ind_w) * 0.5, r.bottom() - 2.5, ind_w, 2.5),
            accent,
        );
    }

    let fg = if config.active || ht > 0.35 {
        hud_readable_accent(theme, accent, fill)
    } else {
        contrasting_ink(theme, fill)
    }
    .mul_alpha(alpha_mul);

    let st = TextStyle::display_bold(theme.sp(config.font_size), fg)
        .with_letter_spacing(config.letter_spacing);
    let icon_sz = (r.h * 0.44).clamp(12.0, 15.0);
    let (tw, th) = if label.is_empty() {
        (0.0, st.effective_line_height())
    } else {
        text.measure(label, st, None)
    };
    let gap = if config.icon.is_some() && !label.is_empty() {
        6.0
    } else {
        0.0
    };
    let total_w = tw + if config.icon.is_some() { icon_sz + gap } else { 0.0 };

    dl.push_clip(r);
    let start_x = r.x + ((r.w - total_w) * 0.5).max(6.0);
    if let Some(ic) = config.icon {
        dl.icon(
            atlas,
            icons,
            IconId::Core(ic),
            Rect::new(start_x, r.y + (r.h - icon_sz) * 0.5, icon_sz, icon_sz),
            fg,
        );
        if !label.is_empty() {
            let max_lw = (r.right() - (start_x + icon_sz + gap) - 5.0).max(16.0);
            let disp = text.truncate_to_width(label, st, max_lw, "…");
            text.draw(
                dl,
                atlas,
                &disp,
                start_x + icon_sz + gap,
                r.y + (r.h - th) * 0.5,
                None,
                st,
            );
        }
    } else if !label.is_empty() {
        let max_lw = (r.w - 10.0).max(16.0);
        let disp = text.truncate_to_width(label, st, max_lw, "…");
        let (dw, _) = text.measure(&disp, st, None);
        text.draw(
            dl,
            atlas,
            &disp,
            r.x + ((r.w - dw) * 0.5).max(5.0),
            r.y + (r.h - th) * 0.5,
            None,
            st,
        );
    }
    dl.pop_clip();
}

/// Draws a chamfered 3×3 anchor / alignment selector matrix (9 interactive cells ordered
/// row-major: top-left = `0` .. bottom-right = `8`). Returns the 9 cell [`Rect`]s for hit-testing.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_anchor_grid(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    selected_col: usize,
    selected_row: usize,
    hovered_cell: Option<usize>,
    disabled: bool,
) -> [Rect; 9] {
    let mut cells = [Rect::ZERO; 9];
    if rect.w < 48.0 || rect.h < 48.0 {
        return cells;
    }

    let alpha_mul = if disabled { 0.45 } else { 1.0 };
    let accent = theme.palette.primary.mul_alpha(alpha_mul);
    let gold = theme.palette.warning.mul_alpha(alpha_mul);

    dl.chamfer_rect(
        rect,
        6.0,
        theme.palette.well.with_alpha(0.92),
        1.0,
        accent.with_alpha(0.42),
        ChamferMask::DIAGONAL,
    );

    let pad = 6.0;
    let gap = 4.0;
    let cw = ((rect.w - pad * 2.0 - gap * 2.0) / 3.0).max(10.0);
    let ch = ((rect.h - pad * 2.0 - gap * 2.0) / 3.0).max(10.0);

    // Subtle tactical alignment crosshairs connecting the 9 anchor centers
    let c0x = rect.x + pad + cw * 0.5;
    let c2x = rect.x + pad + (cw + gap) * 2.0 + cw * 0.5;
    let c0y = rect.y + pad + ch * 0.5;
    let c2y = rect.y + pad + (ch + gap) * 2.0 + ch * 0.5;
    let mid_x = rect.x + rect.w * 0.5;
    let mid_y = rect.y + rect.h * 0.5;
    let guide_col = accent.with_alpha(0.22);
    dl.line_segment(c0x, mid_y, c2x, mid_y, 1.0, guide_col);
    dl.line_segment(mid_x, c0y, mid_x, c2y, 1.0, guide_col);

    for row in 0..3 {
        for col in 0..3 {
            let idx = row * 3 + col;
            let cr = Rect::new(
                rect.x + pad + col as f32 * (cw + gap),
                rect.y + pad + row as f32 * (ch + gap),
                cw,
                ch,
            );
            cells[idx] = cr;

            let selected = col == selected_col.min(2) && row == selected_row.min(2);
            let hovered = !disabled && hovered_cell == Some(idx);

            let cell_fill = if selected {
                theme.palette.card.lerp(gold, 0.24)
            } else if hovered {
                theme.palette.card.lerp(accent, 0.18)
            } else {
                theme.palette.card.with_alpha(0.65)
            };
            let cell_border = if selected {
                gold
            } else if hovered {
                theme.palette.primary_soft.mul_alpha(alpha_mul)
            } else {
                accent.with_alpha(0.26)
            };

            dl.chamfer_rect(cr, 3.0, cell_fill, 1.0, cell_border, ChamferMask::DIAGONAL);

            let dot_sz = if selected { 7.0 } else if hovered { 5.5 } else { 4.5 };
            let dot_col = if selected {
                gold
            } else if hovered {
                theme.palette.ink_strong.mul_alpha(alpha_mul)
            } else {
                theme.palette.ink_muted.mul_alpha(alpha_mul)
            };
            dl.rect(
                Rect::new(
                    cr.x + (cr.w - dot_sz) * 0.5,
                    cr.y + (cr.h - dot_sz) * 0.5,
                    dot_sz,
                    dot_sz,
                ),
                dot_col,
            );
        }
    }

    cells
}

/// Returns the usable inner body width for [`draw_hud_callout`] and [`draw_hud_callout_custom`].
#[inline]
pub fn hud_callout_content_width(callout_width: f32) -> f32 {
    (callout_width - 14.0 * 2.0 - 22.0).max(40.0)
}

/// Geometry returned by [`draw_hud_callout_custom`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudCalloutLayout {
    pub outer_rect: Rect,
    pub body_rect: Rect,
    pub total_height: f32,
}

/// Draws a chamfered Space-HUD severity callout (info, success, warning, danger) with left accent
/// bar, vector icon, bold title, and a caller-rendered custom body of height `body_height`.
///
/// Pass `body_height` pre-measured at [`hud_callout_content_width`]`(w)`. The `draw_body` callback
/// receives `(dl, text, atlas, body_rect, default_ink)` where `default_ink` has guaranteed WCAG
/// contrast on the callout background.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_callout_custom(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    title: &str,
    body_height: f32,
    tone: SeverityTone,
    draw_body: impl FnOnce(&mut DrawList, &mut TextEngine, &mut TextureAtlas, Rect, Color),
) -> HudCalloutLayout {
    if w < 60.0 {
        return HudCalloutLayout {
            outer_rect: Rect::ZERO,
            body_rect: Rect::ZERO,
            total_height: 0.0,
        };
    }
    let (accent, ic) = match tone {
        SeverityTone::Neutral => (theme.palette.primary, CoreIcon::Info),
        SeverityTone::Info => (theme.palette.info, CoreIcon::Info),
        SeverityTone::Ok => (theme.palette.success, CoreIcon::Check),
        SeverityTone::Warning => (theme.palette.warning, CoreIcon::Warning),
        SeverityTone::Critical => (theme.palette.danger, CoreIcon::Error),
    };
    let bg = theme.palette.card.lerp(accent, if theme.scheme.is_dark() { 0.14 } else { 0.10 });
    let pad_x = 14.0;
    let pad_y = 11.0;
    let text_x = x + pad_x + 22.0;
    let text_w = hud_callout_content_width(w);

    let title_col = hud_readable_accent(theme, accent, bg);
    let title_st = TextStyle::display_bold(theme.sp(12.0), title_col).with_letter_spacing(0.8);
    let default_ink = contrasting_ink(theme, bg);

    let (_, th) = if title.is_empty() {
        (0.0, 0.0)
    } else {
        text.measure_wrapped(title, title_st, text_w)
    };
    let bh = body_height.max(0.0);
    let gap = if !title.is_empty() && bh > 0.0 { 4.0 } else { 0.0 };
    let total_h = (pad_y * 2.0 + th + gap + bh).max(40.0);
    let rect = Rect::new(x, y, w, total_h);

    dl.chamfer_rect(rect, 8.0, bg, 1.0, accent.with_alpha(0.62), ChamferMask::DIAGONAL);
    dl.rect(Rect::new(rect.x, rect.y + 8.0, 3.0, (total_h - 16.0).max(4.0)), accent);

    dl.icon(
        atlas,
        icons,
        IconId::Core(ic),
        Rect::new(x + pad_x, y + pad_y + 1.0, 15.0, 15.0),
        title_col,
    );

    let mut cy = y + pad_y;
    if !title.is_empty() {
        text.draw_wrapped(dl, atlas, title, text_x, cy, text_w, title_st);
        cy += th + gap;
    }
    let body_rect = if bh > 0.0 {
        let br = Rect::new(text_x, cy, text_w, bh);
        draw_body(dl, text, atlas, br, default_ink);
        br
    } else {
        Rect::ZERO
    };

    HudCalloutLayout {
        outer_rect: rect,
        body_rect,
        total_height: total_h,
    }
}

/// Draws a chamfered Space-HUD severity callout (info, success, warning, danger) with left accent
/// bar, vector icon, bold title, and wrapped body copy. Returns the rendered height.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_callout(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    title: &str,
    body: &str,
    tone: SeverityTone,
) -> f32 {
    if w < 60.0 {
        return 0.0;
    }
    let text_w = hud_callout_content_width(w);
    let body_st = TextStyle::prose(theme.sp(13.5), theme.palette.ink_strong);
    let bh = if body.is_empty() {
        0.0
    } else {
        text.measure_wrapped(body, body_st, text_w).1
    };
    draw_hud_callout_custom(
        dl,
        text,
        atlas,
        icons,
        theme,
        x,
        y,
        w,
        title,
        bh,
        tone,
        |dl, text, atlas, body_rect, ink| {
            let st = TextStyle { color: ink, ..body_st };
            text.draw_wrapped(dl, atlas, body, body_rect.x, body_rect.y, body_rect.w, st);
        },
    )
    .total_height
}

/// Returns the usable inner body width for [`draw_hud_accordion`] and
/// [`draw_hud_accordion_custom`].
#[inline]
pub fn hud_accordion_body_width(accordion_width: f32) -> f32 {
    (accordion_width - 14.0 * 2.0).max(40.0)
}

/// Geometry returned by [`draw_hud_accordion_custom`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudAccordionLayout {
    pub header_rect: Rect,
    pub body_clip_rect: Rect,
    pub total_height: f32,
}

/// Draws a spring-animated chamfered HUD accordion with custom caller-rendered body content of
/// height `body_height` (measured at [`hud_accordion_body_width`]`(w)`).
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_accordion_custom(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    title: &str,
    body_height: f32,
    open_t: f32,
    hovered: bool,
    draw_body: impl FnOnce(&mut DrawList, &mut TextEngine, &mut TextureAtlas, Rect, f32),
) -> HudAccordionLayout {
    if w < 60.0 {
        return HudAccordionLayout {
            header_rect: Rect::ZERO,
            body_clip_rect: Rect::ZERO,
            total_height: 0.0,
        };
    }
    let t = open_t.clamp(0.0, 1.0);
    let pad_x = 14.0;
    let title_st = TextStyle::sans_semibold(theme.sp(12.5), theme.palette.ink_strong);
    let title_w = (w - pad_x * 2.0 - 24.0).max(40.0);
    let body_w = hud_accordion_body_width(w);

    let (_, th) = text.measure_wrapped(title, title_st, title_w);
    let hdr_h = (th + 20.0).max(42.0);
    let full_bh = body_height.max(0.0);
    let full_body_area = full_bh + 22.0;
    let vis_body_h = full_body_area * t;
    let total_h = hdr_h + vis_body_h;

    let accent = if t > 0.25 {
        theme.palette.warning
    } else {
        theme.palette.primary
    };
    let bg = if hovered {
        theme.palette.card.lerp(accent, 0.10)
    } else {
        theme.palette.card.with_alpha(if theme.scheme.is_dark() { 0.88 } else { 0.96 })
    };
    let border = if t > 0.25 || hovered {
        accent.with_alpha(0.68)
    } else {
        theme.palette.primary.with_alpha(0.32)
    };

    let outer = Rect::new(x, y, w, total_h);
    dl.chamfer_rect(outer, 7.0, bg, 1.0, border, ChamferMask::DIAGONAL);

    let header_rect = Rect::new(x, y, w, hdr_h);
    text.draw_wrapped(
        dl,
        atlas,
        title,
        x + pad_x,
        y + (hdr_h - th) * 0.5,
        title_w,
        title_st,
    );

    let chev = if t >= 0.5 {
        CoreIcon::ChevronUp
    } else {
        CoreIcon::ChevronDown
    };
    dl.icon(
        atlas,
        icons,
        IconId::Core(chev),
        Rect::new(x + w - pad_x - 14.0, y + (hdr_h - 14.0) * 0.5, 14.0, 14.0),
        hud_readable_accent(theme, accent, bg),
    );

    let body_clip_rect = if vis_body_h > 1.0 {
        dl.rect(
            Rect::new(x + pad_x, y + hdr_h, (w - pad_x * 2.0).max(4.0), 1.0),
            accent.with_alpha(0.28 * t),
        );
        let body_clip = Rect::new(x, y + hdr_h + 1.0, w, (vis_body_h - 1.0).max(0.0));
        dl.push_clip(body_clip);
        let body_rect = Rect::new(
            x + pad_x,
            y + hdr_h + 10.0 - (1.0 - t) * 6.0,
            body_w,
            full_bh,
        );
        draw_body(dl, text, atlas, body_rect, t);
        dl.pop_clip();
        body_clip
    } else {
        Rect::ZERO
    };

    HudAccordionLayout {
        header_rect,
        body_clip_rect,
        total_height: total_h,
    }
}

/// Draws a spring-animated chamfered HUD accordion (expandable disclosure item).
///
/// Pass `open_t` in `0.0..=1.0` (e.g. from a [`vellum_anim::SpringF32`]). Returns
/// `(header_rect, total_height)` so callers can register clicks on `header_rect` and lay out
/// stacked accordions smoothly as they expand and collapse.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_accordion(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    title: &str,
    body: &str,
    open_t: f32,
    hovered: bool,
) -> (Rect, f32) {
    if w < 60.0 {
        return (Rect::ZERO, 0.0);
    }
    let body_st = TextStyle::sans(theme.sp(12.0), theme.palette.ink);
    let body_w = hud_accordion_body_width(w);
    let (_, full_bh) = text.measure_wrapped(body, body_st, body_w);
    let lay = draw_hud_accordion_custom(
        dl,
        text,
        atlas,
        icons,
        theme,
        x,
        y,
        w,
        title,
        full_bh,
        open_t,
        hovered,
        |dl, text, atlas, body_rect, alpha| {
            let animated_st = TextStyle {
                color: body_st.color.mul_alpha(alpha),
                ..body_st
            };
            text.draw_wrapped(
                dl,
                atlas,
                body,
                body_rect.x,
                body_rect.y,
                body_rect.w,
                animated_st,
            );
        },
    );
    (lay.header_rect, lay.total_height)
}

/// Draws a compact chamfered keyboard shortcut keycap (`Ctrl+Z`, `Shift+Arrows`, etc.).
pub fn draw_hud_kbd(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    anchor: Point,
    key_label: &str,
) -> Rect {
    let st = TextStyle::mono_semibold(theme.sp(10.5), theme.palette.ink_strong);
    let (tw, th) = text.measure(key_label, st, None);
    let pad_x = 8.0;
    let pad_y = 4.0;
    let rect = Rect::new(anchor.x, anchor.y, (tw + pad_x * 2.0).max(24.0), (th + pad_y * 2.0).max(22.0));
    dl.chamfer_rect(
        rect,
        4.0,
        theme.palette.well,
        1.0,
        theme.palette.primary.with_alpha(0.50),
        ChamferMask::DIAGONAL,
    );
    text.draw(
        dl,
        atlas,
        key_label,
        rect.x + (rect.w - tw) * 0.5,
        rect.y + (rect.h - th) * 0.5,
        None,
        st,
    );
    rect
}

/// Clips strictly to `viewport`, invokes `draw_row` ONLY for visible + overscan rows,
/// and paints the interactive chamfered Space-HUD scrollbar ([`draw_hud_scrollbar`]).
pub fn draw_hud_virtual_list(
    dl: &mut DrawList,
    theme: &Theme,
    viewport: Rect,
    state: &mut VirtualListState,
    draw_row: impl FnMut(&mut DrawList, VisibleRow),
) -> ScrollAreaLayout {
    draw_virtual_list_with_scrollbar(dl, theme, viewport, state, draw_row, draw_hud_scrollbar)
}

/// One selectable chip inside a wrapping Space-HUD strip ([`layout_hud_chip_strip`] /
/// [`draw_hud_chip_strip`]).
#[derive(Debug, Clone, Copy)]
pub struct HudChipItem<'a> {
    pub label: &'a str,
    pub active: bool,
    pub hovered: bool,
    pub icon: Option<CoreIcon>,
    pub accent_override: Option<Color>,
}

impl<'a> HudChipItem<'a> {
    pub const fn new(label: &'a str, active: bool) -> Self {
        Self {
            label,
            active,
            hovered: false,
            icon: None,
            accent_override: None,
        }
    }

    pub const fn with_hovered(mut self, hovered: bool) -> Self {
        self.hovered = hovered;
        self
    }

    pub const fn with_icon(mut self, icon: CoreIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Attaches a crisp vector sort chevron ([`CoreIcon::ChevronUp`] / [`CoreIcon::ChevronDown`])
    /// instead of missing Unicode triangle glyphs (`▲` / `▼`).
    pub const fn with_sort_direction(mut self, dir: SortDirection) -> Self {
        self.icon = Some(match dir {
            SortDirection::Ascending => CoreIcon::ChevronUp,
            SortDirection::Descending => CoreIcon::ChevronDown,
        });
        self
    }

    pub const fn with_accent(mut self, accent: Color) -> Self {
        self.accent_override = Some(accent);
        self
    }
}

/// Configuration for [`layout_hud_chip_strip`] and [`draw_hud_chip_strip`].
#[derive(Debug, Clone, Copy)]
pub struct HudChipStripConfig {
    pub chip_height: f32,
    pub gap_x: f32,
    pub gap_y: f32,
    pub pad_x: f32,
    pub min_chip_width: f32,
    pub font_size: f32,
    pub letter_spacing: f32,
    pub chamfer: f32,
    pub corner_mask: u8,
}

impl Default for HudChipStripConfig {
    fn default() -> Self {
        Self {
            chip_height: 28.0,
            gap_x: 5.0,
            gap_y: 5.0,
            pad_x: 16.0,
            min_chip_width: 40.0,
            font_size: 10.0,
            letter_spacing: 0.9,
            chamfer: 5.0,
            corner_mask: ChamferMask::DIAGONAL,
        }
    }
}

/// Computed multi-line wrapping geometry returned by [`layout_hud_chip_strip`] and
/// [`draw_hud_chip_strip`].
#[derive(Debug, Clone, PartialEq)]
pub struct HudChipStripLayout {
    /// Per-item hit rectangles in input order (1:1 with `items`, zero dropped items).
    pub rects: Vec<Rect>,
    /// Total occupied height in logical dp (`0.0` when `items` is empty).
    pub total_height: f32,
    /// Number of wrapped lines produced (`0` when `items` is empty).
    pub line_count: usize,
}

/// Computes multi-line wrapping [`Rect`]s for `items` flowing left-to-right within `max_width`
/// starting at `origin`, guaranteeing zero dropped items and zero overlapping chips on narrow
/// mobile viewports.
pub fn layout_hud_chip_strip(
    text: &mut TextEngine,
    theme: &Theme,
    origin: Point,
    max_width: f32,
    items: &[HudChipItem<'_>],
    config: &HudChipStripConfig,
) -> HudChipStripLayout {
    if items.is_empty() {
        return HudChipStripLayout {
            rects: Vec::new(),
            total_height: 0.0,
            line_count: 0,
        };
    }

    let max_w = max_width.max(1.0);
    let chip_h = config.chip_height.max(16.0);
    let gap_x = config.gap_x.max(0.0);
    let gap_y = config.gap_y.max(0.0);
    let pad_x = config.pad_x.max(6.0);
    let min_w = config.min_chip_width.max(16.0);
    let icon_sz = (chip_h * 0.44).clamp(12.0, 15.0);
    let st = TextStyle::display_bold(theme.sp(config.font_size), Color::TRANSPARENT)
        .with_letter_spacing(config.letter_spacing);

    let mut rects = Vec::with_capacity(items.len());
    let mut cx = origin.x;
    let mut cy = origin.y;
    let mut line_count = 1usize;

    for item in items {
        let (tw, _) = if item.label.is_empty() {
            (0.0, 0.0)
        } else {
            text.measure(item.label, st, None)
        };
        let icon_extra = if item.icon.is_some() {
            icon_sz + if item.label.is_empty() { 0.0 } else { 6.0 }
        } else {
            0.0
        };
        let chip_w = (tw + icon_extra + pad_x).max(min_w).min(max_w);
        if cx > origin.x && (cx - origin.x) + chip_w > max_w + 0.01 {
            cx = origin.x;
            cy += chip_h + gap_y;
            line_count += 1;
        }
        rects.push(Rect::new(cx, cy, chip_w, chip_h));
        cx += chip_w + gap_x;
    }

    HudChipStripLayout {
        rects,
        total_height: (cy + chip_h) - origin.y,
        line_count,
    }
}

/// Flows and draws a wrapping strip of chamfered Space-HUD filter/selector chips across as many
/// lines as needed within `max_width`, returning every chip's hit [`Rect`] and total height.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_chip_strip(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    origin: Point,
    max_width: f32,
    items: &[HudChipItem<'_>],
    config: &HudChipStripConfig,
) -> HudChipStripLayout {
    let layout = layout_hud_chip_strip(text, theme, origin, max_width, items, config);
    for (item, &rect) in items.iter().zip(layout.rects.iter()) {
        draw_hud_button(
            dl,
            text,
            atlas,
            icons,
            theme,
            rect,
            item.label,
            &HudButtonConfig {
                chamfer: config.chamfer,
                corner_mask: config.corner_mask,
                active: item.active,
                hovered: item.hovered,
                accent_override: item.accent_override,
                icon: item.icon,
                font_size: config.font_size,
                letter_spacing: config.letter_spacing,
                bottom_indicator: false,
            },
        );
    }
    layout
}

/// Draws a crisp vector sort direction indicator ([`CoreIcon::ChevronUp`] /
/// [`CoreIcon::ChevronDown`]) centered inside `rect`.
///
/// Prefer this helper over raw Unicode triangles (`▲` / `▼`), which are absent from common
/// geometric HUD fonts (including `Oxanium` and `Plus Jakarta Sans`) and render as tofu boxes.
pub fn draw_hud_sort_indicator(
    dl: &mut DrawList,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    rect: Rect,
    direction: SortDirection,
    color: Color,
) {
    if rect.w < 4.0 || rect.h < 4.0 {
        return;
    }
    let sz = rect.w.min(rect.h);
    let icon_rect = Rect::new(
        rect.x + (rect.w - sz) * 0.5,
        rect.y + (rect.h - sz) * 0.5,
        sz,
        sz,
    );
    let glyph = match direction {
        SortDirection::Ascending => CoreIcon::ChevronUp,
        SortDirection::Descending => CoreIcon::ChevronDown,
    };
    dl.icon(atlas, icons, IconId::Core(glyph), icon_rect, color);
}

/// Configuration for [`draw_hud_drawer`].
#[derive(Debug, Clone, Copy)]
pub struct HudDrawerConfig<'a> {
    pub title: &'a str,
    pub chamfer: f32,
    pub corner_mask: u8,
    pub border_width: f32,
    /// Opacity (`0.0..=1.0`) of the darkened scrim painted over `backdrop_rect` behind the drawer.
    /// Set to `0.0` to skip the backdrop scrim. Defaults to `0.62`.
    pub backdrop_alpha: f32,
    /// Paints precision 4-corner holo-target brackets around the drawer shell.
    pub show_brackets: bool,
    /// Paints a chamfered top-right close button (`CoreIcon::Close`) and returns its hit rect.
    pub show_close_button: bool,
    pub close_hovered: bool,
    pub accent_override: Option<Color>,
    pub highlight_override: Option<Color>,
    pub show_header_hatches: bool,
    pub top_cap_bar: bool,
    pub left_anchor_bar: bool,
}

impl<'a> Default for HudDrawerConfig<'a> {
    fn default() -> Self {
        Self {
            title: "",
            chamfer: 12.0,
            corner_mask: ChamferMask::ALL,
            border_width: 1.2,
            backdrop_alpha: 0.62,
            show_brackets: true,
            show_close_button: true,
            close_hovered: false,
            accent_override: None,
            highlight_override: None,
            show_header_hatches: true,
            top_cap_bar: true,
            left_anchor_bar: false,
        }
    }
}

/// Geometry returned by [`draw_hud_drawer`] for hit-testing and inner content layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudDrawerLayout {
    /// Full outer drawer rectangle.
    pub drawer_rect: Rect,
    /// Usable interior content rectangle below the header / close bar.
    pub content_rect: Rect,
    /// Hit rectangle of the top-right close button when [`HudDrawerConfig::show_close_button`] is set.
    pub close_button: Option<Rect>,
}

/// Paints a strictly opaque (`alpha = 1.0`) chamfered Space-HUD overlay drawer / inspector shell
/// over an optional darkened backdrop scrim, with optional holo-target framing brackets, header
/// title, and close button.
///
/// # Linear-sRGB Alpha Trap
///
/// Vellum blends in linear RGBA into an sRGB render target. A seemingly near-opaque surface alpha
/// like `0.96`–`0.97` lets `3%`–`4%` of bright underlying linear text (`1.0`) bleed through, which
/// sRGB gamma encoding amplifies to **`~19%`–`22%` visible sRGB ghosting** (`0.03^(1/2.4) ≈ 0.19`,
/// `0.04^(1/2.4) ≈ 0.22`). This helper always forces `alpha = 1.0` on the drawer shell so overlay
/// panels remain crisp and ghost-free over high-contrast dashboards and bright typography.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_drawer(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    backdrop_rect: Option<Rect>,
    drawer_rect: Rect,
    config: &HudDrawerConfig<'_>,
) -> HudDrawerLayout {
    if drawer_rect.w < 24.0 || drawer_rect.h < 24.0 {
        return HudDrawerLayout {
            drawer_rect,
            content_rect: Rect::ZERO,
            close_button: None,
        };
    }

    if let Some(bg_rect) = backdrop_rect {
        let a = config.backdrop_alpha.clamp(0.0, 1.0);
        if !bg_rect.is_empty() && a > 0.001 {
            dl.rect(bg_rect, theme.palette.canvas.with_alpha(a));
        }
    }

    let accent = config.accent_override.unwrap_or(theme.palette.primary);
    let highlight = config.highlight_override.unwrap_or(theme.palette.warning);
    // Strict `alpha = 1.0` avoids linear-sRGB ghost bleed-through (~19-22% sRGB at alpha=0.96-0.97).
    let fill = theme.palette.elevated.with_alpha(1.0);
    let border = accent.with_alpha(if theme.scheme.is_high_contrast() {
        0.95
    } else if theme.scheme.is_dark() {
        0.74
    } else {
        0.82
    });

    dl.chamfer_rect(
        drawer_rect,
        config.chamfer,
        fill,
        config.border_width,
        border,
        config.corner_mask,
    );

    if config.top_cap_bar {
        let start_x = if (config.corner_mask & ChamferMask::TOP_LEFT) != 0 {
            drawer_rect.x + config.chamfer + 6.0
        } else {
            drawer_rect.x + 10.0
        };
        let cap_w = (drawer_rect.w * 0.14).clamp(28.0, 64.0);
        dl.rect(Rect::new(start_x, drawer_rect.y - 1.0, cap_w, 2.5), highlight);
    }

    if config.left_anchor_bar {
        let top_off = if (config.corner_mask & ChamferMask::TOP_LEFT) != 0 {
            config.chamfer + 2.0
        } else {
            2.0
        };
        let bot_off = if (config.corner_mask & ChamferMask::BOTTOM_LEFT) != 0 {
            config.chamfer + 2.0
        } else {
            2.0
        };
        let bar_h = (drawer_rect.h - top_off - bot_off).max(4.0);
        dl.rect(
            Rect::new(drawer_rect.x, drawer_rect.y + top_off, 2.5, bar_h),
            accent,
        );
    }

    if config.show_brackets {
        draw_hud_brackets(
            dl,
            drawer_rect.inset(-4.0),
            14.0,
            1.6,
            theme.palette.primary_soft,
            Some(highlight),
        );
    }

    let pad_x = 14.0;
    let has_header = !config.title.is_empty() || config.show_close_button;
    let hdr_h = if config.show_close_button { 44.0 } else { 34.0 };

    let close_button = if config.show_close_button {
        let sz = 28.0;
        let close_r = Rect::new(
            drawer_rect.right() - pad_x - sz,
            drawer_rect.y + (hdr_h - sz) * 0.5,
            sz,
            sz,
        );
        let close_bg = if config.close_hovered {
            theme.palette.card.lerp(theme.palette.danger, 0.28).with_alpha(1.0)
        } else {
            theme.palette.card.with_alpha(1.0)
        };
        let close_border = if config.close_hovered {
            theme.palette.danger
        } else {
            accent.with_alpha(0.55)
        };
        dl.chamfer_rect(
            close_r,
            5.0,
            close_bg,
            1.0,
            close_border,
            ChamferMask::DIAGONAL,
        );
        dl.icon(
            atlas,
            icons,
            IconId::Core(CoreIcon::Close),
            Rect::new(close_r.x + 7.0, close_r.y + 7.0, 14.0, 14.0),
            contrasting_ink(theme, close_bg),
        );
        Some(close_r)
    } else {
        None
    };

    if has_header {
        let close_reserve = if close_button.is_some() { 36.0 } else { 0.0 };
        let has_hatches =
            config.show_header_hatches && drawer_rect.w - close_reserve >= 180.0;
        let hatches_reserve = if has_hatches { 44.0 } else { 0.0 };

        if !config.title.is_empty() {
            let title_x = drawer_rect.x + pad_x;
            let title_cand = config.accent_override.unwrap_or(theme.palette.primary_soft);
            let title_col = hud_readable_accent(theme, title_cand, fill);
            let title_style =
                TextStyle::display_bold(theme.sp(11.5), title_col).with_letter_spacing(1.3);
            let avail_title_w =
                (drawer_rect.w - pad_x * 2.0 - close_reserve - hatches_reserve).max(40.0);
            let disp_title =
                text.truncate_to_width(config.title, title_style, avail_title_w, "…");
            let (_, th) = text.measure(&disp_title, title_style, None);
            text.draw(
                dl,
                atlas,
                &disp_title,
                title_x,
                drawer_rect.y + (hdr_h - th) * 0.5 + 1.0,
                None,
                title_style,
            );
        }

        if has_hatches {
            let mut hx = drawer_rect.right() - pad_x - close_reserve - 38.0;
            let hy_top = drawer_rect.y + hdr_h * 0.5 - 5.0;
            let hy_bot = drawer_rect.y + hdr_h * 0.5 + 5.0;
            for i in 0..4 {
                let col = if i == 3 {
                    highlight
                } else {
                    theme.palette.ink.with_alpha(0.68)
                };
                dl.line_segment(hx + 4.0, hy_top, hx, hy_bot, 2.0, col);
                hx += 8.0;
            }
        }

        dl.rect(
            Rect::new(
                drawer_rect.x + pad_x,
                drawer_rect.y + hdr_h,
                (drawer_rect.w - pad_x * 2.0).max(1.0),
                1.0,
            ),
            accent.with_alpha(0.32),
        );
    }

    let content_rect = if has_header {
        Rect::new(
            drawer_rect.x + pad_x,
            drawer_rect.y + hdr_h + 10.0,
            (drawer_rect.w - pad_x * 2.0).max(1.0),
            (drawer_rect.h - hdr_h - 22.0).max(1.0),
        )
    } else {
        Rect::new(
            drawer_rect.x + pad_x,
            drawer_rect.y + 12.0,
            (drawer_rect.w - pad_x * 2.0).max(1.0),
            (drawer_rect.h - 24.0).max(1.0),
        )
    };

    HudDrawerLayout {
        drawer_rect,
        content_rect,
        close_button,
    }
}

/// Measures and draws wrapped text constrained to `max_width` at `(x, y)`, returning the next
/// vertical `y` coordinate (`y + measured_height + gap_after`).
///
/// Uses [`TextEngine::measure_wrapped`] + [`TextEngine::draw_wrapped`] (`Wrap::WordOrGlyph`) so
/// multi-line descriptions and long unbroken tokens (URLs, paths, identifiers) always advance `y`
/// accurately without overlapping following sections in narrow or scrolled panels and inspectors.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_wrapped_text(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    content: &str,
    x: f32,
    y: f32,
    max_width: f32,
    style: TextStyle,
    gap_after: f32,
) -> f32 {
    if content.is_empty() {
        return y;
    }
    let mw = max_width.max(24.0);
    let (_, h) = text.measure_wrapped(content, style, mw);
    text.draw_wrapped(dl, atlas, content, x, y, mw, style);
    y + h.max(style.effective_line_height()) + gap_after.max(0.0)
}

/// Lifecycle state of an individual stage inside [`draw_hud_pipeline_stepper`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudPipelineStageState {
    Pending,
    Active,
    Done,
    Warning,
    Failed,
    Skipped,
}

/// One labeled stage in a horizontal Space-HUD pipeline stepper.
#[derive(Debug, Clone, Copy)]
pub struct HudPipelineStep<'a> {
    pub label: &'a str,
    pub state: HudPipelineStageState,
}

impl<'a> HudPipelineStep<'a> {
    pub const fn new(label: &'a str, state: HudPipelineStageState) -> Self {
        Self { label, state }
    }
}

/// Configuration for [`draw_hud_pipeline_stepper`].
#[derive(Debug, Clone, Copy)]
pub struct HudPipelineConfig {
    pub time_secs: f32,
    pub animate: bool,
    pub compact: bool,
    pub accent_override: Option<Color>,
    pub highlight_override: Option<Color>,
}

impl Default for HudPipelineConfig {
    fn default() -> Self {
        Self {
            time_secs: 0.0,
            animate: true,
            compact: false,
            accent_override: None,
            highlight_override: None,
        }
    }
}

/// Computed stage node rectangles and vertical footprint of [`draw_hud_pipeline_stepper`].
#[derive(Debug, Clone, PartialEq)]
pub struct HudPipelineLayout {
    pub total_height: f32,
    pub node_rects: Vec<Rect>,
}

/// Draws a responsive, chamfered N-stage Space-HUD pipeline stepper (`BRIEF → PENDING → …`)
/// with lit connecting rails, optional animated energy pulse along active connectors, status
/// glyphs, and fitted tracked labels below each node.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud_pipeline_stepper(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    steps: &[HudPipelineStep<'_>],
    config: &HudPipelineConfig,
) -> HudPipelineLayout {
    if steps.is_empty() || rect.w < 48.0 || rect.h < 24.0 {
        return HudPipelineLayout {
            total_height: 0.0,
            node_rects: Vec::new(),
        };
    }

    let n = steps.len();
    let accent = config.accent_override.unwrap_or(theme.palette.primary);
    let highlight = config.highlight_override.unwrap_or(theme.palette.warning);
    let node_sz = if config.compact || rect.w < 300.0 {
        18.0
    } else {
        22.0
    };
    let node_y = rect.y + 3.0;
    let cy = node_y + node_sz * 0.5;
    let col_w = rect.w / n as f32;

    let stage_color = |st: HudPipelineStageState| -> Color {
        match st {
            HudPipelineStageState::Done => theme.palette.success,
            HudPipelineStageState::Active => accent,
            HudPipelineStageState::Warning => highlight,
            HudPipelineStageState::Failed => theme.palette.danger,
            HudPipelineStageState::Skipped | HudPipelineStageState::Pending => {
                theme.palette.ink_dim.with_alpha(0.65)
            }
        }
    };

    let mut centers = Vec::with_capacity(n);
    let mut node_rects = Vec::with_capacity(n);
    for i in 0..n {
        let cx = rect.x + col_w * (i as f32 + 0.5);
        centers.push(cx);
        node_rects.push(Rect::new(cx - node_sz * 0.5, node_y, node_sz, node_sz));
    }

    // 1. Connecting rails between consecutive stage nodes
    for i in 0..n.saturating_sub(1) {
        let x0 = centers[i] + node_sz * 0.5 + 3.0;
        let x1 = centers[i + 1] - node_sz * 0.5 - 3.0;
        if x1 <= x0 + 1.0 {
            continue;
        }
        let left_done = matches!(steps[i].state, HudPipelineStageState::Done);
        let right_state = steps[i + 1].state;
        let lit_col = match right_state {
            HudPipelineStageState::Done => theme.palette.success.with_alpha(0.85),
            HudPipelineStageState::Active => accent.with_alpha(0.85),
            HudPipelineStageState::Warning => highlight.with_alpha(0.85),
            HudPipelineStageState::Failed => theme.palette.danger.with_alpha(0.85),
            _ if left_done => accent.with_alpha(0.45),
            _ => accent.with_alpha(0.18),
        };
        dl.rect(Rect::new(x0, cy - 1.25, x1 - x0, 2.5), lit_col);

        if config.animate && matches!(right_state, HudPipelineStageState::Active | HudPipelineStageState::Warning) {
            let phase = (config.time_secs * 0.9 + i as f32 * 0.25).fract();
            let seg_len = ((x1 - x0) * 0.42).clamp(10.0, 28.0);
            let px = x0 + phase * ((x1 - x0) - seg_len).max(1.0);
            dl.line_segment_gradient(
                px,
                cy,
                px + seg_len,
                cy,
                2.5,
                highlight.with_alpha(0.0),
                highlight.with_alpha(0.95),
            );
        }
    }

    // 2. Stage nodes + fitted labels
    let label_y = node_y + node_sz + 5.0;
    let base_lbl_sz = theme.sp(if config.compact || rect.w < 300.0 { 8.6 } else { 9.5 });
    let mut max_lbl_h = base_lbl_sz * 1.25;

    for (i, step) in steps.iter().enumerate() {
        let nr = node_rects[i];
        let col = stage_color(step.state);
        let is_lit = !matches!(
            step.state,
            HudPipelineStageState::Pending | HudPipelineStageState::Skipped
        );

        if config.animate && matches!(step.state, HudPipelineStageState::Active | HudPipelineStageState::Warning) {
            let pulse = 0.55 + 0.45 * (config.time_secs * 3.8).sin();
            dl.chamfer_rect(
                nr.inset(-3.0),
                5.5,
                col.with_alpha(0.16 * pulse),
                1.0,
                col.with_alpha(0.45 * pulse),
                ChamferMask::DIAGONAL,
            );
        }

        let fill = if is_lit {
            theme.palette.card.lerp(col, 0.28)
        } else {
            theme.palette.well.with_alpha(0.92)
        };
        let border = if is_lit { col } else { accent.with_alpha(0.28) };
        dl.chamfer_rect(nr, 4.5, fill, if is_lit { 1.3 } else { 1.0 }, border, ChamferMask::DIAGONAL);

        let ico_sz = (node_sz * 0.56).clamp(10.0, 13.0);
        let ico_r = Rect::new(
            nr.x + (nr.w - ico_sz) * 0.5,
            nr.y + (nr.h - ico_sz) * 0.5,
            ico_sz,
            ico_sz,
        );
        match step.state {
            HudPipelineStageState::Done => {
                dl.icon(atlas, icons, IconId::Core(CoreIcon::Check), ico_r, col);
            }
            HudPipelineStageState::Failed => {
                dl.icon(atlas, icons, IconId::Core(CoreIcon::Error), ico_r, col);
            }
            HudPipelineStageState::Warning => {
                dl.icon(atlas, icons, IconId::Core(CoreIcon::Warning), ico_r, col);
            }
            HudPipelineStageState::Active => {
                let d = (node_sz * 0.34).clamp(5.0, 7.5);
                dl.chamfer_rect(
                    Rect::new(nr.x + (nr.w - d) * 0.5, nr.y + (nr.h - d) * 0.5, d, d),
                    1.5,
                    highlight,
                    0.0,
                    Color::TRANSPARENT,
                    ChamferMask::ALL,
                );
            }
            HudPipelineStageState::Pending | HudPipelineStageState::Skipped => {
                let d = 4.0;
                dl.rect(
                    Rect::new(nr.x + (nr.w - d) * 0.5, nr.y + (nr.h - d) * 0.5, d, d),
                    col,
                );
            }
        }

        if !step.label.is_empty() {
            let lbl_col = if is_lit {
                hud_readable_accent(theme, col, theme.palette.canvas)
            } else {
                theme.palette.ink_muted
            };
            let is_tight = config.compact || rect.w < 300.0;
            let base_st = TextStyle::display_bold(base_lbl_sz, lbl_col)
                .with_letter_spacing(if is_tight { 0.35 } else { 0.75 });
            let max_lbl_w = (col_w - 4.0).max(24.0);
            let floor_sz = theme.sp(if is_tight { 6.8 } else { 7.8 });
            let (disp, fitted_st) =
                fit_hud_single_line(text, step.label, base_st, max_lbl_w, floor_sz);
            let (lw, lh) = text.measure(&disp, fitted_st, None);
            max_lbl_h = max_lbl_h.max(lh);
            let lx = (centers[i] - lw * 0.5).clamp(rect.x, (rect.right() - lw).max(rect.x));
            text.draw(dl, atlas, &disp, lx, label_y, None, fitted_st);
        }
    }

    HudPipelineLayout {
        total_height: (label_y + max_lbl_h - rect.y).ceil() + 2.0,
        node_rects,
    }
}

/// Direction and normalized progress (`0.0..=1.0`) for [`draw_hud_portal_overlay`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HudPortalPhase {
    /// Entering a HUD stage: `0.0` = start of transition, `1.0` = fully locked in.
    Entering(f32),
    /// Exiting a HUD stage: `0.0` = just leaving HUD, `1.0` = fully back on destination surface.
    Exiting(f32),
}

/// Configuration for [`draw_hud_portal_overlay`].
#[derive(Debug, Clone, Copy)]
pub struct HudPortalConfig {
    pub time_secs: f32,
    pub reduced_motion: bool,
    pub accent_override: Option<Color>,
    pub highlight_override: Option<Color>,
}

impl Default for HudPortalConfig {
    fn default() -> Self {
        Self {
            time_secs: 0.0,
            reduced_motion: false,
            accent_override: None,
            highlight_override: None,
        }
    }
}

/// Draws a purely visual animated Space-JARVIS portal iris / shutter transition overlay
/// (zero hitboxes intercepted).
///
/// - **Entering:** velvet recess vignette -> expanding FX mode 13 `hud_grid` -> sweeping gold
///   top telemetry rail lock -> holo-target `draw_hud_brackets` snapping inward onto the viewport
///   corners -> single crisp vertical scanline pass.
/// - **Exiting:** brackets drift outward while the grid and top rail fade/retract smoothly.
/// - **Reduced motion:** collapses cleanly to a subtle canvas crossfade veil with `scan_speed = 0.0`
///   and zero bracket zoom or scanline sweep.
pub fn draw_hud_portal_overlay(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    phase: HudPortalPhase,
    config: &HudPortalConfig,
) {
    if rect.w < 16.0 || rect.h < 16.0 {
        return;
    }

    let accent = config.accent_override.unwrap_or(theme.palette.primary);
    let bright = theme.palette.primary_soft;
    let gold = config.highlight_override.unwrap_or(theme.palette.warning);

    let (entering, raw_p) = match phase {
        HudPortalPhase::Entering(p) => (true, p),
        HudPortalPhase::Exiting(p) => (false, p),
    };
    let p = if raw_p.is_finite() {
        raw_p.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if p <= 0.001 || p >= 0.999 {
        return;
    }

    dl.push_clip(rect);

    if config.reduced_motion {
        // Gentle low-alpha crossfade veil with zero sweep, zero zoom, and static grid.
        let env = (p * std::f32::consts::PI).sin().clamp(0.0, 1.0);
        dl.rect(rect, theme.palette.canvas.with_alpha(0.24 * env));
        dl.pop_clip();
        return;
    }

    let ease_out = 1.0 - (1.0 - p).powi(3);
    let ease_in_out = p * p * (3.0 - 2.0 * p);

    if entering {
        // 1. Brief velvet recess veil fading out as the HUD locks in
        let recess_a = (1.0 - ease_out).powf(1.3) * 0.42;
        if recess_a > 0.005 {
            dl.rect(rect, theme.palette.canvas.with_alpha(recess_a));
        }

        // 2. Expanding procedural tactical grid burst (FX mode 13)
        let grid_env = (p * std::f32::consts::PI).sin().clamp(0.0, 1.0);
        let grid_scale = 0.65 + 0.35 * ease_out;
        let gw = rect.w * grid_scale;
        let gh = rect.h * grid_scale;
        let grid_r = Rect::new(
            rect.x + (rect.w - gw) * 0.5,
            rect.y + (rect.h - gh) * 0.5,
            gw,
            gh,
        );
        dl.hud_grid(
            grid_r,
            44.0,
            0.0,
            0.35 * grid_env,
            accent.with_alpha(0.22 * grid_env),
            bright.with_alpha(0.18 * grid_env),
        );

        // 3. Sweeping gold top rail locking from center outward across the viewport top
        let rail_w = rect.w * ease_out;
        let rail_r = Rect::new(rect.x + (rect.w - rail_w) * 0.5, rect.y, rail_w, 3.0);
        draw_hud_top_rail(
            dl,
            rail_r,
            accent.with_alpha(0.85 * (1.0 - p * 0.35)),
            gold.with_alpha(0.95 * (1.0 - p * 0.25)),
            config.time_secs,
            true,
        );

        // 4. Four holo-target brackets snapping inward onto the viewport corners
        let bracket_inset = 6.0 - 26.0 * (1.0 - ease_out);
        let bracket_a = ((p / 0.25).min(1.0) * (1.0 - ((p - 0.72) / 0.28).clamp(0.0, 1.0)))
            .clamp(0.0, 1.0);
        if bracket_a > 0.01 {
            draw_hud_brackets(
                dl,
                rect.inset(bracket_inset),
                20.0 + 8.0 * (1.0 - ease_out),
                2.0,
                bright.with_alpha(0.88 * bracket_a),
                Some(gold.with_alpha(0.95 * bracket_a)),
            );
        }

        // 5. Single crisp vertical scanline laser sweep from top to bottom
        let scan_t = ((p - 0.08) / 0.78).clamp(0.0, 1.0);
        if scan_t > 0.005 && scan_t < 0.995 {
            let scan_env = (scan_t * std::f32::consts::PI).sin().clamp(0.0, 1.0);
            let sy = rect.y + ease_in_out * rect.h;
            let trail_h = 34.0;
            dl.rect_gradient(
                Rect::new(rect.x, (sy - trail_h).max(rect.y), rect.w, trail_h.min(sy - rect.y).max(0.0)),
                0.0,
                accent.with_alpha(0.0),
                accent.with_alpha(0.24 * scan_env),
            );
            dl.line_segment(
                rect.x,
                sy,
                rect.right(),
                sy,
                2.0,
                gold.lerp(bright, 0.45).with_alpha(0.90 * scan_env),
            );
        }
    } else {
        // Exiting: brackets drift outward while grid & top rail retract and fade smoothly
        let rem = (1.0 - ease_out).clamp(0.0, 1.0);
        if rem > 0.01 {
            dl.hud_grid(
                rect,
                48.0,
                0.0,
                0.24 * rem,
                accent.with_alpha(0.16 * rem),
                bright.with_alpha(0.12 * rem),
            );

            let rail_w = rect.w * rem;
            if rail_w > 8.0 {
                draw_hud_top_rail(
                    dl,
                    Rect::new(rect.x + (rect.w - rail_w) * 0.5, rect.y, rail_w, 2.5),
                    accent.with_alpha(0.70 * rem),
                    gold.with_alpha(0.82 * rem),
                    config.time_secs,
                    false,
                );
            }

            let out_inset = 6.0 - 28.0 * ease_out;
            draw_hud_brackets(
                dl,
                rect.inset(out_inset),
                18.0,
                1.8,
                bright.with_alpha(0.78 * rem),
                Some(gold.with_alpha(0.85 * rem)),
            );
        }
    }

    dl.pop_clip();
}

pub use crate::hud_workbench::{
    HUD_INSPECTOR_ROW_PAD_X, HudChecklistConfig, HudChecklistItem, HudChecklistLayout,
    HudChecklistStatus, HudDiffLine, HudDiffLineKind, HudDiffLineOwned, HudDiffViewerConfig,
    HudDiffViewerLayout, HudInspectorRowConfig, HudInspectorRowCustomConfig, HudInspectorRowLayout,
    HudKvGridConfig, HudKvItem, HudPreviewBannerConfig, HudPreviewBannerLayout, HudTabBarConfig,
    HudTabBarLayout, HudTabItem, draw_hud_checklist, draw_hud_completion_pulse,
    draw_hud_diff_viewer, draw_hud_inspector_row, draw_hud_inspector_row_custom, draw_hud_kv_grid,
    draw_hud_preview_banner, draw_hud_tab_bar, hud_inspector_row_body_width, parse_unified_diff,
};

#[cfg(test)]
mod hud_stepper_portal_tests {
    use super::*;

    #[test]
    fn pipeline_stepper_lays_out_non_overlapping_nodes_at_desktop_and_mobile() {
        let mut text = TextEngine::default();
        let mut atlas = TextureAtlas::new(512, 512);
        let icons = IconRegistry::new();
        let theme = Theme::jarvis_ai_active();
        let steps = [
            HudPipelineStep::new("BRIEF", HudPipelineStageState::Done),
            HudPipelineStep::new("PENDING", HudPipelineStageState::Done),
            HudPipelineStep::new("LAUNCH", HudPipelineStageState::Done),
            HudPipelineStep::new("RUNNING", HudPipelineStageState::Active),
            HudPipelineStep::new("SHIPPED", HudPipelineStageState::Pending),
        ];

        for width in [260.0_f32, 360.0, 640.0] {
            let mut dl = DrawList::new(width, 200.0, 1.0);
            let layout = draw_hud_pipeline_stepper(
                &mut dl,
                &mut text,
                &mut atlas,
                &icons,
                &theme,
                Rect::new(10.0, 10.0, width - 20.0, 64.0),
                &steps,
                &HudPipelineConfig {
                    time_secs: 1.25,
                    animate: true,
                    compact: width < 320.0,
                    ..HudPipelineConfig::default()
                },
            );
            assert_eq!(layout.node_rects.len(), 5);
            assert!(layout.total_height >= 30.0 && layout.total_height <= 64.0);
            for pair in layout.node_rects.windows(2) {
                assert!(
                    pair[0].right() <= pair[1].x + 0.5,
                    "nodes overlap at width {width}: {:?} vs {:?}",
                    pair[0],
                    pair[1]
                );
            }
            assert!(!dl.fx_cmds.is_empty(), "expected chamfered node FX commands");
        }
    }

    #[test]
    fn portal_overlay_handles_enter_exit_and_reduced_motion() {
        let theme = Theme::jarvis_calm();
        let vp = Rect::new(0.0, 0.0, 1280.0, 800.0);

        let mut dl_enter = DrawList::new(1280.0, 800.0, 1.0);
        draw_hud_portal_overlay(
            &mut dl_enter,
            &theme,
            vp,
            HudPortalPhase::Entering(0.45),
            &HudPortalConfig {
                time_secs: 0.45,
                reduced_motion: false,
                ..HudPortalConfig::default()
            },
        );
        assert!(
            dl_enter.fx_cmds.iter().any(|fx| (fx.params[0] - 13.0).abs() < 0.01),
            "entering portal should emit FX mode 13 hud_grid"
        );
        assert!(
            dl_enter.fx_cmds.iter().any(|fx| (fx.params[0] - 10.0).abs() < 0.01),
            "entering portal should emit scanline pass"
        );

        let mut dl_exit = DrawList::new(1280.0, 800.0, 1.0);
        draw_hud_portal_overlay(
            &mut dl_exit,
            &theme,
            vp,
            HudPortalPhase::Exiting(0.40),
            &HudPortalConfig::default(),
        );
        assert!(!dl_exit.is_empty());

        let mut dl_rm = DrawList::new(1280.0, 800.0, 1.0);
        draw_hud_portal_overlay(
            &mut dl_rm,
            &theme,
            vp,
            HudPortalPhase::Entering(0.50),
            &HudPortalConfig {
                reduced_motion: true,
                ..HudPortalConfig::default()
            },
        );
        assert!(
            dl_rm.fx_cmds.is_empty(),
            "reduced-motion portal must emit only a subtle crossfade veil with no sweep/grid FX"
        );
        assert_eq!(dl_rm.sdf_cmds.len(), 1);
    }

    #[test]
    fn callout_custom_and_accordion_custom_layout_math_matches_chrome() {
        let mut text = TextEngine::default();
        let mut atlas = TextureAtlas::new(512, 512);
        let icons = IconRegistry::new();
        let theme = Theme::jarvis_calm();

        let mut dl = DrawList::new(640.0, 500.0, 1.0);
        let mut body_r = Rect::ZERO;
        let callout = draw_hud_callout_custom(
            &mut dl,
            &mut text,
            &mut atlas,
            &icons,
            &theme,
            16.0,
            20.0,
            520.0,
            "LIVE PROGRESS",
            92.0,
            SeverityTone::Info,
            |_dl, _t, _a, rect, ink| {
                body_r = rect;
                assert!(ink.a > 0.9);
            },
        );
        assert!((body_r.w - hud_callout_content_width(520.0)).abs() < 0.01);
        assert!((body_r.h - 92.0).abs() < 0.01);
        assert!(callout.total_height >= 114.0);
        assert_eq!(callout.outer_rect.w, 520.0);
        assert!((callout.outer_rect.h - callout.total_height).abs() < 0.01);

        let mut dl_acc = DrawList::new(640.0, 500.0, 1.0);
        let closed = draw_hud_accordion_custom(
            &mut dl_acc,
            &mut text,
            &mut atlas,
            &icons,
            &theme,
            16.0,
            160.0,
            520.0,
            "REVISION TIMELINE (3)",
            140.0,
            0.0,
            false,
            |_dl, _t, _a, _rect, _alpha| panic!("closed accordion must not invoke draw_body"),
        );
        assert_eq!(closed.body_clip_rect, Rect::ZERO);
        assert!((closed.total_height - closed.header_rect.h).abs() < 0.01);

        let mut acc_rect = Rect::ZERO;
        let open = draw_hud_accordion_custom(
            &mut dl_acc,
            &mut text,
            &mut atlas,
            &icons,
            &theme,
            16.0,
            220.0,
            520.0,
            "REVISION TIMELINE (3)",
            140.0,
            1.0,
            true,
            |_dl, _t, _a, rect, alpha| {
                acc_rect = rect;
                assert!((alpha - 1.0).abs() < 0.001);
            },
        );
        assert!((acc_rect.w - hud_accordion_body_width(520.0)).abs() < 0.01);
        assert!((acc_rect.h - 140.0).abs() < 0.01);
        assert!((open.total_height - (open.header_rect.h + 140.0 + 22.0)).abs() < 0.01);
        assert!(open.body_clip_rect.h > 150.0);
    }
}
