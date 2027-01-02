//! First-class system state primitives: empty states, structured error recovery states,
//! shimmer/static loading skeletons, and cadence-aware data freshness badges.
//!
//! Every visual attribute is driven strictly by [`vellum_theme::Theme`] with non-color icon and
//! text channels so state meaning survives colorblindness and high-contrast modes.

use vellum_core::{Color, Point, Rect};
use vellum_render::{CoreIcon, DrawList, IconRegistry, TextureAtlas};
use vellum_text::{TextEngine, TextStyle};
use vellum_theme::{Elevation, Theme};

use crate::controls::{ButtonState, ButtonStyle, draw_button};
use crate::surface::{draw_panel, draw_well};
use crate::typography::{PROSE_MAX_MEASURE_DP, style_body_sm, style_h3};

/// Content specification for [`draw_empty_state`].
#[derive(Debug, Clone, Copy)]
pub struct EmptyStateConfig<'a> {
    pub icon: CoreIcon,
    pub title: &'a str,
    pub body: &'a str,
    pub action_label: Option<&'a str>,
    pub draw_panel: bool,
}

impl<'a> EmptyStateConfig<'a> {
    pub const fn new(icon: CoreIcon, title: &'a str, body: &'a str) -> Self {
        Self {
            icon,
            title,
            body,
            action_label: None,
            draw_panel: true,
        }
    }

    pub const fn with_action(mut self, label: &'a str) -> Self {
        self.action_label = Some(label);
        self
    }

    /// Renders only the centered emblem, copy, and optional action without drawing a surrounding
    /// `Z1Pane` panel (avoids nested cards inside existing wells, modals, or elevated shells).
    pub const fn without_panel(mut self) -> Self {
        self.draw_panel = false;
        self
    }
}

/// Renders a centered empty state with emblem well, crisp title, measure-clamped body copy, and
/// an optional primary recovery button. Returns the button hit [`Rect`] (`Rect::ZERO` if absent).
#[allow(clippy::too_many_arguments)]
pub fn draw_empty_state(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    config: &EmptyStateConfig<'_>,
    hovered_action: bool,
) -> Rect {
    if rect.w < 60.0 || rect.h < 60.0 {
        return Rect::ZERO;
    }

    if config.draw_panel {
        draw_panel(dl, theme, rect, Elevation::Z1Pane);
    }

    let surface_bg = if config.draw_panel {
        theme.palette.pane
    } else {
        theme.palette.card
    };
    let inner_w = (rect.w - 36.0).min(PROSE_MAX_MEASURE_DP.min(380.0)).max(80.0);
    let cx = rect.center().x;

    let icon_well_sz = 44.0_f32.min((rect.h * 0.24).max(32.0));
    let title_st = style_h3(theme, Some(theme.palette.ink_strong));
    let body_st = style_body_sm(theme, Some(theme.readable_muted(surface_bg)));
    let (tw, th) = text.measure(config.title, title_st, Some(inner_w));
    let (bw, bh) = if config.body.is_empty() {
        (0.0, 0.0)
    } else {
        text.measure(config.body, body_st, Some(inner_w))
    };

    let has_action = config.action_label.is_some_and(|s| !s.is_empty());
    let btn_h = 34.0;
    let total_h = icon_well_sz
        + 12.0
        + th
        + if bh > 0.0 { 6.0 + bh } else { 0.0 }
        + if has_action { 14.0 + btn_h } else { 0.0 };

    let mut y = rect.y + ((rect.h - total_h) * 0.5).max(12.0);
    let well_r = Rect::new(cx - icon_well_sz * 0.5, y, icon_well_sz, icon_well_sz);
    draw_well(dl, theme, well_r, icon_well_sz * 0.5);
    let ico_sz = (icon_well_sz * 0.48).clamp(14.0, 22.0);
    dl.icon(
        atlas,
        icons,
        config.icon,
        Rect::new(cx - ico_sz * 0.5, well_r.center().y - ico_sz * 0.5, ico_sz, ico_sz),
        theme.readable_accent(theme.palette.primary_soft, theme.palette.well),
    );
    y += icon_well_sz + 12.0;

    text.draw(
        dl,
        atlas,
        config.title,
        cx - tw.min(inner_w) * 0.5,
        y,
        Some(inner_w),
        title_st,
    );
    y += th;

    if bh > 0.0 {
        y += 6.0;
        text.draw(
            dl,
            atlas,
            config.body,
            cx - bw.min(inner_w) * 0.5,
            y,
            Some(inner_w),
            body_st,
        );
        y += bh;
    }

    if let Some(label) = config.action_label
        && !label.is_empty()
    {
        y += 14.0;
        let lbl_st = TextStyle::sans_semibold(theme.sp(theme.typography.body_sm), theme.palette.ink_on_primary);
        let (lw, _) = text.measure(label, lbl_st, None);
        let btn_w = (lw + 32.0).clamp(108.0, inner_w);
        let btn_r = Rect::new(cx - btn_w * 0.5, y, btn_w, btn_h);
        if btn_r.bottom() <= rect.bottom() - 6.0 {
            draw_button(
                dl,
                text,
                atlas,
                icons,
                theme,
                btn_r,
                label,
                ButtonStyle::Primary,
                &ButtonState::new().with_hovered(hovered_action),
            );
            return btn_r;
        }
    }

    Rect::ZERO
}

/// Content specification for [`draw_error_state`].
#[derive(Debug, Clone, Copy)]
pub struct ErrorStateConfig<'a> {
    pub title: &'a str,
    pub impact: &'a str,
    pub recovery_label: Option<&'a str>,
    pub detail_code: Option<&'a str>,
}

impl<'a> ErrorStateConfig<'a> {
    pub const fn new(title: &'a str, impact: &'a str) -> Self {
        Self {
            title,
            impact,
            recovery_label: None,
            detail_code: None,
        }
    }

    pub const fn with_recovery(mut self, label: &'a str) -> Self {
        self.recovery_label = Some(label);
        self
    }

    pub const fn with_code(mut self, code: &'a str) -> Self {
        self.detail_code = Some(code);
        self
    }
}

/// Renders a structured problem + impact + recovery error container using
/// `theme.palette.danger_surface`, high-contrast icon cue, and optional retry CTA.
/// Returns the recovery button hit [`Rect`] (`Rect::ZERO` if absent).
#[allow(clippy::too_many_arguments)]
pub fn draw_error_state(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    config: &ErrorStateConfig<'_>,
    hovered_retry: bool,
) -> Rect {
    if rect.w < 100.0 || rect.h < 56.0 {
        return Rect::ZERO;
    }

    let bg = theme.palette.danger_surface;
    let danger_fg = theme.readable_accent(theme.palette.danger, bg);
    let border_w = if theme.scheme.is_high_contrast() { 2.0 } else { 1.0 };
    dl.rect_bordered(
        rect,
        theme.radii.card,
        bg,
        border_w,
        danger_fg.with_alpha(if theme.scheme.is_high_contrast() { 0.95 } else { 0.55 }),
    );
    // Semantic left accent strip reinforces severity alongside the icon.
    let strip_inset = (theme.radii.card * 0.65).clamp(8.0, (rect.h * 0.35).max(8.0));
    dl.rect_rounded(
        Rect::new(
            rect.x + 1.0,
            rect.y + strip_inset,
            3.0,
            (rect.h - strip_inset * 2.0).max(4.0),
        ),
        1.5,
        danger_fg,
    );

    let pad = 16.0;
    let ico_sz = 20.0;
    dl.icon(
        atlas,
        icons,
        CoreIcon::Warning,
        Rect::new(rect.x + pad, rect.y + pad + 1.0, ico_sz, ico_sz),
        danger_fg,
    );

    let text_x = rect.x + pad + ico_sz + 12.0;
    let max_text_w = (rect.right() - pad - text_x).clamp(40.0, PROSE_MAX_MEASURE_DP);
    let title_st = style_h3(theme, Some(theme.ensure_contrast(theme.palette.ink_strong, bg, 4.5)));
    let impact_st = style_body_sm(theme, Some(theme.ensure_contrast(theme.palette.ink, bg, 4.5)));

    let mut y = rect.y + pad;
    let (_, th) = text.measure(config.title, title_st, Some(max_text_w));
    text.draw(dl, atlas, config.title, text_x, y, Some(max_text_w), title_st);
    y += th + 4.0;

    if !config.impact.is_empty() {
        let (_, ih) = text.measure(config.impact, impact_st, Some(max_text_w));
        text.draw(dl, atlas, config.impact, text_x, y, Some(max_text_w), impact_st);
        y += ih + 8.0;
    }

    if let Some(code) = config.detail_code
        && !code.is_empty()
    {
        let code_st = TextStyle::mono(theme.sp(theme.typography.micro), danger_fg);
        let (_, ch) = text.measure(code, code_st, Some(max_text_w));
        text.draw(dl, atlas, code, text_x, y, Some(max_text_w), code_st);
        y += ch + 10.0;
    }

    if let Some(label) = config.recovery_label
        && !label.is_empty()
    {
        let lbl_st = TextStyle::sans_semibold(theme.sp(theme.typography.body_sm), theme.palette.ink);
        let (lw, _) = text.measure(label, lbl_st, None);
        let btn_w = (lw + 30.0).clamp(96.0, max_text_w);
        let btn_h = 32.0;
        let btn_r = Rect::new(text_x, y, btn_w, btn_h);
        if btn_r.bottom() <= rect.bottom() - 8.0 {
            draw_button(
                dl,
                text,
                atlas,
                icons,
                theme,
                btn_r,
                label,
                ButtonStyle::Soft,
                &ButtonState::new()
                    .with_hovered(hovered_retry)
                    .with_icon_leading(CoreIcon::Refresh),
            );
            return btn_r;
        }
    }

    Rect::ZERO
}

/// Renders a single rounded loading skeleton block with a calm shimmer sweep when animations
/// are enabled, or a flat recessed bar under `theme.reduced_motion`.
pub fn draw_skeleton_rect(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    radius: f32,
    phase_secs: f32,
) {
    if rect.is_empty() {
        return;
    }
    let base = theme.palette.well.lerp(theme.palette.elevated, 0.45);
    let r = radius.min(rect.h * 0.5).max(0.0);
    dl.round_rect(rect, r, base);

    if !theme.reduced_motion && theme.ambient_effects && rect.w >= 24.0 {
        let p = (phase_secs * 0.65).rem_euclid(1.0);
        let highlight = theme.palette.ink_muted.with_alpha(if theme.scheme.is_light() {
            0.14
        } else {
            0.11
        });
        dl.pill_shimmer(rect, r, p, highlight);
    }
}

/// Renders `lines` stacked loading skeleton bars with varied natural trailing widths.
pub fn draw_skeleton_lines(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    lines: usize,
    line_h: f32,
    gap: f32,
    phase_secs: f32,
) {
    if rect.is_empty() || lines == 0 || line_h <= 1.0 {
        return;
    }
    let radius = (line_h * 0.35).min(6.0);
    for i in 0..lines {
        let y = rect.y + i as f32 * (line_h + gap);
        if y + line_h > rect.bottom() + 0.5 {
            break;
        }
        let width_frac: f32 = match i % 4 {
            0 => 1.0,
            1 => 0.90,
            2 => 0.95,
            _ => 0.64,
        };
        let frac = if i + 1 == lines && lines > 1 {
            width_frac.min(0.68)
        } else {
            width_frac
        };
        draw_skeleton_rect(
            dl,
            theme,
            Rect::new(rect.x, y, rect.w * frac, line_h),
            radius,
            phase_secs - i as f32 * 0.12,
        );
    }
}

/// Cadence-aware data freshness classification (distinct from mere socket connectivity).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FreshnessState {
    Live,
    Aging,
    Stale,
    Disconnected,
}

impl FreshnessState {
    /// Classifies data freshness by comparing sample age against expected update cadence.
    pub fn from_age(age_secs: f32, cadence_secs: f32, connected: bool) -> Self {
        if !connected {
            return Self::Disconnected;
        }
        let age = age_secs.max(0.0);
        let cadence = cadence_secs.max(0.1);
        if age <= cadence * 1.5 {
            Self::Live
        } else if age <= cadence * 4.0 {
            Self::Aging
        } else {
            Self::Stale
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Live => "LIVE",
            Self::Aging => "AGING",
            Self::Stale => "STALE",
            Self::Disconnected => "OFFLINE",
        }
    }

    pub const fn icon(self) -> CoreIcon {
        match self {
            Self::Live => CoreIcon::Check,
            Self::Aging => CoreIcon::Info,
            Self::Stale => CoreIcon::Warning,
            Self::Disconnected => CoreIcon::Close,
        }
    }

    pub fn color(self, theme: &Theme) -> Color {
        match self {
            Self::Live => theme.palette.success,
            Self::Aging => theme.palette.warning,
            Self::Stale | Self::Disconnected => theme.palette.danger,
        }
    }
}

/// Draws a non-color-only data freshness badge combining a semantic icon, explicit status label
/// (`LIVE` / `AGING` / `STALE` / `OFFLINE`), and optional age readout (e.g. `"0.4s"`).
#[allow(clippy::too_many_arguments)]
pub fn draw_freshness_badge(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    origin: Point,
    state: FreshnessState,
    age_label: Option<&str>,
) -> Rect {
    let accent = state.color(theme);
    let bg = theme.palette.card.lerp(accent, if theme.scheme.is_light() { 0.14 } else { 0.18 });
    let fg = theme.ensure_contrast(accent, bg, 4.5);

    let text_content = match age_label {
        Some(age) if !age.is_empty() => format!("{} · {age}", state.label()),
        _ => state.label().to_string(),
    };
    let spec = TextStyle::mono_bold(theme.sp(theme.typography.micro.max(10.0)), fg)
        .with_letter_spacing(0.6);
    let (tw, th) = text.measure(&text_content, spec, None);
    let ico_sz = 11.0;
    let pad_x = 8.0;
    let h = (th + 8.0).max(22.0);
    let w = pad_x + ico_sz + 5.0 + tw + pad_x;
    let rect = Rect::new(origin.x, origin.y, w, h);

    dl.rect_bordered(
        rect,
        theme.radii.badge.min(h * 0.5),
        bg,
        if theme.scheme.is_high_contrast() { 1.5 } else { 1.0 },
        fg.with_alpha(if theme.scheme.is_high_contrast() { 0.95 } else { 0.42 }),
    );
    dl.icon(
        atlas,
        icons,
        state.icon(),
        Rect::new(rect.x + pad_x, rect.y + (h - ico_sz) * 0.5, ico_sz, ico_sz),
        fg,
    );
    text.draw(
        dl,
        atlas,
        &text_content,
        rect.x + pad_x + ico_sz + 5.0,
        rect.y + (h - th) * 0.5,
        None,
        spec,
    );
    rect
}
