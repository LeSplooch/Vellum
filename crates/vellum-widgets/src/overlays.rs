//! Full themed overlay widgets driven 100% by [`vellum_theme::Theme`]:
//! modal dialogs, context menus with icons & shortcut hints, viewport-clamped tooltips,
//! status toasts, and elevated popovers.

use serde::{Deserialize, Serialize};
use vellum_anim::{AnimatedPresence, StaggerConfig};
use vellum_core::{Color, Point, Rect, Size};
use vellum_render::{CoreIcon, DrawList, IconId, IconRegistry, TextureAtlas};
use vellum_text::{TextEngine, TextStyle};
use vellum_theme::{Elevation, Theme};

use crate::controls::{ButtonState, ButtonStyle, HoverPillTracker, draw_button};
use crate::overlay_geom::{
    CONTEXT_MENU_VIEWPORT_MARGIN, ContextMenuItem, PopoverPlacement,
    clamp_popover_rect_with_offset, draw_context_menu_surface, draw_modal_backdrop_alpha,
    layout_context_menu,
};
use crate::surface::{contrasting_ink, draw_panel_with_radii, draw_surface_style};

// ---------------------------------------------------------------------------
// Modal Dialog
// ---------------------------------------------------------------------------

/// Action button entry inside a [`DialogConfig`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogAction {
    pub id: String,
    pub label: String,
    pub style: ButtonStyle,
}

impl DialogAction {
    pub fn new(id: impl Into<String>, label: impl Into<String>, style: ButtonStyle) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            style,
        }
    }
}

/// Declarative configuration for a centered modal dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct DialogConfig {
    pub title: String,
    pub body: String,
    pub actions: Vec<DialogAction>,
    pub width: f32,
    pub max_width: f32,
    pub min_height: f32,
    pub backdrop_alpha: f32,
    pub show_close_button: bool,
    pub icon: Option<IconId>,
}

impl Default for DialogConfig {
    fn default() -> Self {
        Self {
            title: String::new(),
            body: String::new(),
            actions: Vec::new(),
            width: 420.0,
            max_width: 520.0,
            min_height: 168.0,
            backdrop_alpha: 1.0,
            show_close_button: true,
            icon: None,
        }
    }
}

impl DialogConfig {
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            ..Self::default()
        }
    }

    pub fn with_actions(mut self, actions: Vec<DialogAction>) -> Self {
        self.actions = actions;
        self
    }

    pub fn with_action(mut self, action: DialogAction) -> Self {
        self.actions.push(action);
        self
    }

    pub fn with_width(mut self, width: f32) -> Self {
        self.width = width.max(200.0);
        self
    }

    pub fn with_icon(mut self, icon: impl Into<IconId>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn with_close_button(mut self, show: bool) -> Self {
        self.show_close_button = show;
        self
    }

    pub fn with_backdrop_alpha(mut self, alpha: f32) -> Self {
        self.backdrop_alpha = alpha.clamp(0.0, 1.0);
        self
    }
}

/// Hit-testable regions computed by [`layout_dialog`] and [`draw_dialog`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DialogRects {
    pub backdrop: Rect,
    pub panel: Rect,
    pub header: Rect,
    pub body: Rect,
    pub close_button: Option<Rect>,
    pub action_rects: Vec<Rect>,
}

fn layout_dialog_with_body_height(
    viewport: Rect,
    config: &DialogConfig,
    measured_body_h: f32,
) -> DialogRects {
    let margin = 16.0;
    let pad = 20.0;
    let avail_w = (viewport.w - margin * 2.0).max(200.0);
    let avail_h = (viewport.h - margin * 2.0).max(120.0);
    let panel_w = config.width.min(config.max_width).min(avail_w);

    let header_h = 34.0;
    let footer_h = if config.actions.is_empty() { 0.0 } else { 52.0 };
    let body_gap = if config.body.is_empty() { 0.0 } else { 10.0 };
    let raw_h = pad * 2.0 + header_h + body_gap + measured_body_h + footer_h;
    let panel_h = raw_h.max(config.min_height).min(avail_h);

    let panel = Rect::new(
        viewport.x + (viewport.w - panel_w) * 0.5,
        viewport.y + (viewport.h - panel_h) * 0.5,
        panel_w,
        panel_h,
    );

    let close_button = config
        .show_close_button
        .then(|| Rect::new(panel.right() - pad - 28.0, panel.y + pad, 28.0, 28.0));

    let header_w = (panel.w - pad * 2.0 - if close_button.is_some() { 36.0 } else { 0.0 }).max(40.0);
    let header = Rect::new(panel.x + pad, panel.y + pad, header_w, header_h);

    let body_y = header.bottom() + body_gap;
    let body_h = (panel.bottom() - pad - footer_h - body_y).max(0.0);
    let body = Rect::new(panel.x + pad, body_y, (panel.w - pad * 2.0).max(40.0), body_h);

    let mut action_rects = Vec::with_capacity(config.actions.len());
    if !config.actions.is_empty() {
        let btn_h = 36.0;
        let btn_gap = 10.0;
        let btn_y = panel.bottom() - pad - btn_h;
        let max_row_w = (panel.w - pad * 2.0).max(80.0);

        let mut widths: Vec<f32> = config
            .actions
            .iter()
            .map(|a| (a.label.chars().count() as f32 * 8.2 + 34.0).clamp(84.0, 168.0))
            .collect();
        let total_gaps = btn_gap * config.actions.len().saturating_sub(1) as f32;
        let total_w: f32 = widths.iter().sum::<f32>() + total_gaps;
        if total_w > max_row_w {
            let even_w = ((max_row_w - total_gaps) / config.actions.len() as f32).max(44.0);
            widths.fill(even_w);
        }

        let final_total: f32 = widths.iter().sum::<f32>() + total_gaps;
        let mut cx = panel.right() - pad - final_total;
        for w in widths {
            action_rects.push(Rect::new(cx, btn_y, w, btn_h));
            cx += w + btn_gap;
        }
    }

    DialogRects {
        backdrop: viewport,
        panel,
        header,
        body,
        close_button,
        action_rects,
    }
}

/// Computes deterministic centered modal dialog geometry inside `viewport` without requiring a
/// [`TextEngine`].
pub fn layout_dialog(viewport: Rect, config: &DialogConfig) -> DialogRects {
    let est_body_w = (config.width.min(config.max_width) - 40.0).max(120.0);
    let est_chars_per_line = (est_body_w / 7.2).max(16.0);
    let est_lines: f32 = if config.body.is_empty() {
        0.0
    } else {
        config
            .body
            .split('\n')
            .map(|line| ((line.chars().count().max(1) as f32) / est_chars_per_line).ceil())
            .sum::<f32>()
            .max(1.0)
    };
    let est_body_h = est_lines * 19.0;
    layout_dialog_with_body_height(viewport, config, est_body_h)
}

/// Renders a themed modal dialog (backdrop, elevated Z3 surface, optional icon & close button,
/// wrapped body text, and action buttons) and returns its hit-testable [`DialogRects`].
#[allow(clippy::too_many_arguments)]
pub fn draw_dialog(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    viewport: Rect,
    config: &DialogConfig,
    hovered_action: Option<usize>,
) -> DialogRects {
    if viewport.is_empty() {
        return DialogRects::default();
    }

    draw_modal_backdrop_alpha(dl, theme, viewport, config.backdrop_alpha);

    let body_spec = TextStyle::sans(theme.sp(theme.typography.body), theme.palette.ink_muted);
    let margin = 16.0;
    let pad = 20.0;
    let avail_w = (viewport.w - margin * 2.0).max(200.0);
    let panel_w = config.width.min(config.max_width).min(avail_w);
    let body_w = (panel_w - pad * 2.0).max(40.0);

    let measured_body_h = if config.body.is_empty() {
        0.0
    } else {
        text.measure(&config.body, body_spec, Some(body_w)).1
    };

    let rects = layout_dialog_with_body_height(viewport, config, measured_body_h);

    draw_panel_with_radii(
        dl,
        theme,
        rects.panel,
        Elevation::Z3Elevated,
        theme.radii.modal,
        Some(theme.palette.glow_primary),
    );

    // Header: optional icon + title
    let mut title_x = rects.header.x;
    if let Some(ic) = config.icon {
        let ico_sz = 20.0;
        dl.icon(
            atlas,
            icons,
            ic,
            Rect::new(
                title_x,
                rects.header.y + (rects.header.h - ico_sz) * 0.5,
                ico_sz,
                ico_sz,
            ),
            theme.palette.primary,
        );
        title_x += ico_sz + 10.0;
    }

    if !config.title.is_empty() {
        let title_spec =
            TextStyle::sans_bold(theme.sp(theme.typography.h2), theme.palette.ink_strong);
        let (_, th) = text.measure(&config.title, title_spec, None);
        let max_title_w = (rects.header.right() - title_x).max(20.0);
        text.draw_truncated(
            dl,
            atlas,
            &config.title,
            title_x,
            rects.header.y + (rects.header.h - th) * 0.5,
            max_title_w,
            "…",
            title_spec,
        );
    }

    // Optional close button
    if let Some(cb) = rects.close_button {
        dl.round_rect(cb, cb.h * 0.5, theme.palette.ink.with_alpha(0.06));
        dl.icon(
            atlas,
            icons,
            CoreIcon::Close,
            cb.inset(7.0),
            theme.palette.ink_muted,
        );
    }

    // Wrapped body copy clipped to body bounds
    if !config.body.is_empty() && !rects.body.is_empty() {
        dl.push_clip(rects.body);
        text.draw(
            dl,
            atlas,
            &config.body,
            rects.body.x,
            rects.body.y,
            Some(rects.body.w),
            body_spec,
        );
        dl.pop_clip();
    }

    // Footer action buttons
    for (i, (action, &ar)) in config
        .actions
        .iter()
        .zip(rects.action_rects.iter())
        .enumerate()
    {
        let btn_state = ButtonState::new().with_hovered(hovered_action == Some(i));
        draw_button(
            dl,
            text,
            atlas,
            icons,
            theme,
            ar,
            &action.label,
            action.style,
            &btn_state,
        );
    }

    rects
}

/// Renders a modal dialog wrapped with smooth [`AnimatedPresence`] enter/exit spring motion
/// (backdrop fade + subtle elastic scale & rise). Returns empty rects when fully hidden.
#[allow(clippy::too_many_arguments)]
pub fn draw_dialog_animated(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    viewport: Rect,
    config: &DialogConfig,
    hovered_action: Option<usize>,
    presence: &AnimatedPresence,
) -> DialogRects {
    if !presence.should_render() || viewport.is_empty() {
        return DialogRects::default();
    }
    let mut cfg = config.clone();
    cfg.backdrop_alpha *= presence.alpha();
    let start_idx = dl.len();
    let rects = draw_dialog(dl, text, atlas, icons, theme, viewport, &cfg, hovered_action);
    dl.animate_range(
        start_idx,
        presence.alpha(),
        0.0,
        presence.slide_y(16.0),
        presence.scale(0.94),
        (viewport.x + viewport.w * 0.5, viewport.y + viewport.h * 0.5),
    );
    rects
}

// ---------------------------------------------------------------------------
// Context Menu
// ---------------------------------------------------------------------------

/// Draws a full viewport-clamped themed context menu anchored at `anchor`, rendering the elevated
/// surface, group separators, hover highlight, leading icons, labels, shortcut hints, and danger
/// tinting. Returns `(menu_rect, item_rects)`.
#[allow(clippy::too_many_arguments)]
pub fn draw_context_menu(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    anchor: Point,
    viewport: Rect,
    items: &[ContextMenuItem],
    hovered_index: Option<usize>,
) -> (Rect, Vec<Rect>) {
    if items.is_empty() {
        return (Rect::ZERO, Vec::new());
    }

    let (menu_rect, item_rects) = layout_context_menu(anchor, items, viewport);
    draw_context_menu_surface(dl, theme, menu_rect, &item_rects, items, hovered_index);

    let label_size = theme.sp(12.8);
    let shortcut_size = theme.sp(theme.typography.caption);

    for (item, &ir) in items.iter().zip(item_rects.iter()) {
        let fg = if item.disabled {
            theme.palette.ink_dim.mul_alpha(0.50)
        } else if item.danger {
            theme.palette.danger
        } else {
            theme.palette.ink
        };

        if let Some(ic) = item.icon {
            let ico_sz = 15.0;
            dl.icon(
                atlas,
                icons,
                ic,
                Rect::new(ir.x + 10.0, ir.y + (ir.h - ico_sz) * 0.5, ico_sz, ico_sz),
                fg,
            );
        }

        let mut shortcut_reserve = 0.0f32;
        if let Some(ref sc) = item.shortcut
            && !sc.is_empty()
        {
            let sc_col = if item.disabled {
                theme.palette.ink_dim.mul_alpha(0.45)
            } else {
                theme.palette.ink_dim
            };
            let sc_spec = TextStyle::sans_medium(shortcut_size, sc_col);
            let (sw, sh) = text.measure(sc, sc_spec, None);
            let sx = (ir.right() - 10.0 - sw).max(ir.x + 40.0);
            text.draw(dl, atlas, sc, sx, ir.y + (ir.h - sh) * 0.5, None, sc_spec);
            shortcut_reserve = sw + 10.0;
        }

        let label_x = ir.x + if item.icon.is_some() { 34.0 } else { 12.0 };
        let max_label_w = (ir.right() - 10.0 - shortcut_reserve - label_x).max(16.0);
        let spec = TextStyle::sans(label_size, fg);
        let (_, th) = text.measure(&item.label, spec, None);
        text.draw_truncated(
            dl,
            atlas,
            &item.label,
            label_x,
            ir.y + (ir.h - th) * 0.5,
            max_label_w,
            "…",
            spec,
        );
    }

    (menu_rect, item_rects)
}

/// Renders an animated context menu with [`AnimatedPresence`] pop-in/out, a gliding
/// [`HoverPillTracker`] row highlight, staggered row entrance via [`StaggerConfig`],
/// and a subtle icon hover hop.
#[allow(clippy::too_many_arguments)]
pub fn draw_context_menu_animated(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    anchor: Point,
    viewport: Rect,
    items: &[ContextMenuItem],
    hovered_index: Option<usize>,
    presence: &AnimatedPresence,
    hover_pill: Option<&HoverPillTracker>,
    stagger: Option<(StaggerConfig, f32)>,
) -> (Rect, Vec<Rect>) {
    if items.is_empty() || !presence.should_render() {
        return (Rect::ZERO, Vec::new());
    }
    let start_idx = dl.len();
    let (menu_rect, item_rects) = layout_context_menu(anchor, items, viewport);
    let draw_static_hover = if hover_pill.is_some() { None } else { hovered_index };
    draw_context_menu_surface(dl, theme, menu_rect, &item_rects, items, draw_static_hover);

    if let Some(tracker) = hover_pill
        && let Some((pill_r, alpha)) = tracker.rect_and_alpha(menu_rect.x + 6.0, (menu_rect.w - 12.0).max(0.0))
    {
        let danger = hovered_index
            .and_then(|i| items.get(i))
            .is_some_and(|it| it.danger && !it.disabled);
        let fill = if danger {
            theme.palette.danger_surface
        } else {
            theme.surfaces.button_hover.top
        }
        .mul_alpha(alpha);
        let item_r = theme.radii.control.min(10.0);
        dl.round_rect(pill_r, item_r, fill);
    }

    let label_size = theme.sp(12.8);
    let shortcut_size = theme.sp(theme.typography.caption);
    for (i, (item, &ir)) in items.iter().zip(item_rects.iter()).enumerate() {
        let row_start = dl.len();
        let is_hov = hovered_index == Some(i) && !item.disabled;
        let fg = if item.disabled {
            theme.palette.ink_dim.mul_alpha(0.50)
        } else if item.danger {
            theme.palette.danger
        } else {
            theme.palette.ink
        };

        if let Some(ic) = item.icon {
            let ico_sz = 15.0;
            let hop_y = if is_hov && !theme.reduced_motion { -1.2 } else { 0.0 };
            dl.icon(
                atlas,
                icons,
                ic,
                Rect::new(ir.x + 10.0, ir.y + (ir.h - ico_sz) * 0.5 + hop_y, ico_sz, ico_sz),
                fg,
            );
        }

        let mut shortcut_reserve = 0.0f32;
        if let Some(ref sc) = item.shortcut
            && !sc.is_empty()
        {
            let sc_col = if item.disabled {
                theme.palette.ink_dim.mul_alpha(0.45)
            } else {
                theme.palette.ink_dim
            };
            let sc_spec = TextStyle::sans_medium(shortcut_size, sc_col);
            let (sw, sh) = text.measure(sc, sc_spec, None);
            let sx = (ir.right() - 10.0 - sw).max(ir.x + 40.0);
            text.draw(dl, atlas, sc, sx, ir.y + (ir.h - sh) * 0.5, None, sc_spec);
            shortcut_reserve = sw + 10.0;
        }

        let label_x = ir.x + if item.icon.is_some() { 34.0 } else { 12.0 }
            + if is_hov && !theme.reduced_motion { 1.5 } else { 0.0 };
        let max_label_w = (ir.right() - 10.0 - shortcut_reserve - label_x).max(16.0);
        let spec = TextStyle::sans(label_size, fg);
        let (_, th) = text.measure(&item.label, spec, None);
        text.draw_truncated(
            dl,
            atlas,
            &item.label,
            label_x,
            ir.y + (ir.h - th) * 0.5,
            max_label_w,
            "…",
            spec,
        );

        if let Some((cfg, elapsed)) = stagger {
            let p = cfg.eased(i, elapsed, theme.reduced_motion);
            if p < 0.995 {
                dl.animate_range(
                    row_start,
                    p.clamp(0.0, 1.0),
                    (1.0 - p) * -6.0,
                    (1.0 - p) * 4.0,
                    1.0,
                    (ir.x, ir.y + ir.h * 0.5),
                );
            }
        }
    }

    dl.animate_range(
        start_idx,
        presence.alpha(),
        0.0,
        presence.slide_y(10.0),
        presence.scale(0.92),
        (anchor.x, anchor.y),
    );
    (menu_rect, item_rects)
}

// ---------------------------------------------------------------------------
// Tooltip
// ---------------------------------------------------------------------------

/// Visual and layout configuration for [`draw_tooltip_with_config`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TooltipConfig {
    pub max_width: f32,
    pub pad_x: f32,
    pub pad_y: f32,
    pub offset: f32,
    pub viewport_margin: f32,
    pub font_size: Option<f32>,
}

impl Default for TooltipConfig {
    fn default() -> Self {
        Self {
            max_width: 260.0,
            pad_x: 10.0,
            pad_y: 6.0,
            offset: 6.0,
            viewport_margin: CONTEXT_MENU_VIEWPORT_MARGIN,
            font_size: None,
        }
    }
}

/// Draws a viewport-clamped themed tooltip anchored to `anchor` using `theme.surfaces.tooltip`.
/// Returns the exact clamped tooltip [`Rect`].
#[allow(clippy::too_many_arguments)]
pub fn draw_tooltip(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    anchor: Rect,
    viewport: Rect,
    label: &str,
    preferred: PopoverPlacement,
) -> Rect {
    draw_tooltip_with_config(
        dl,
        text,
        atlas,
        theme,
        anchor,
        viewport,
        label,
        preferred,
        &TooltipConfig::default(),
    )
}

/// Draws a viewport-clamped themed tooltip with explicit [`TooltipConfig`].
#[allow(clippy::too_many_arguments)]
pub fn draw_tooltip_with_config(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    anchor: Rect,
    viewport: Rect,
    label: &str,
    preferred: PopoverPlacement,
    config: &TooltipConfig,
) -> Rect {
    if label.is_empty() || viewport.is_empty() {
        return Rect::ZERO;
    }

    let style = &theme.surfaces.tooltip;
    // Automatically pick high-contrast ink against `tooltip.top` (e.g. white text on dark tooltip in Daylight Paper).
    let fg = contrasting_ink(theme, style.top);
    let font_size = config
        .font_size
        .unwrap_or_else(|| theme.sp(theme.typography.caption));
    let spec = TextStyle::sans_medium(font_size, fg);
    let max_text_w = (config.max_width - config.pad_x * 2.0)
        .min((viewport.w - config.viewport_margin * 2.0 - config.pad_x * 2.0).max(40.0))
        .max(40.0);

    let (tw, th) = text.measure(label, spec, Some(max_text_w));
    let size = Size::new(tw + config.pad_x * 2.0, th + config.pad_y * 2.0);
    let tip_rect = clamp_popover_rect_with_offset(
        anchor,
        size,
        viewport,
        config.viewport_margin,
        config.offset,
        preferred,
    );

    let radius = theme.radii.tooltip.min(tip_rect.h * 0.5);
    draw_surface_style(dl, style, tip_rect, radius, false);

    text.draw(
        dl,
        atlas,
        label,
        tip_rect.x + config.pad_x,
        tip_rect.y + (tip_rect.h - th) * 0.5,
        Some(max_text_w),
        spec,
    );

    tip_rect
}

// ---------------------------------------------------------------------------
// Toast Notification
// ---------------------------------------------------------------------------

/// Semantic severity variants for [`Toast`] status indicators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ToastKind {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

impl ToastKind {
    /// Resolves this toast severity to its semantic accent color in `theme`.
    pub fn accent(self, theme: &Theme) -> Color {
        match self {
            Self::Info => theme.palette.info,
            Self::Success => theme.palette.success,
            Self::Warning => theme.palette.warning,
            Self::Error => theme.palette.danger,
        }
    }
}

/// Declarative toast notification payload for [`draw_toast`].
#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub message: String,
    pub kind: ToastKind,
    pub title: Option<String>,
    pub bottom_offset: f32,
    pub opacity: f32,
}

impl Toast {
    pub fn new(message: impl Into<String>, kind: ToastKind) -> Self {
        Self {
            message: message.into(),
            kind,
            title: None,
            bottom_offset: 78.0,
            opacity: 1.0,
        }
    }

    pub fn info(message: impl Into<String>) -> Self {
        Self::new(message, ToastKind::Info)
    }

    pub fn success(message: impl Into<String>) -> Self {
        Self::new(message, ToastKind::Success)
    }

    pub fn warning(message: impl Into<String>) -> Self {
        Self::new(message, ToastKind::Warning)
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self::new(message, ToastKind::Error)
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn with_bottom_offset(mut self, offset: f32) -> Self {
        self.bottom_offset = offset.max(8.0);
        self
    }

    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }
}

/// Draws a themed toast notification pill (`w = 160..=400`, `7px` status dot, `theme.surfaces.toast`)
/// centered horizontally near the bottom of `viewport`. Returns the exact drawn toast [`Rect`].
pub fn draw_toast(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    viewport: Rect,
    toast: &Toast,
) -> Rect {
    let opacity = toast.opacity.clamp(0.0, 1.0);
    if viewport.is_empty() || opacity <= 0.001 {
        return Rect::ZERO;
    }

    let accent = toast.kind.accent(theme);
    let max_text_w = 360.0_f32.min((viewport.w - 56.0).max(120.0));
    let has_title = toast.title.as_deref().is_some_and(|t| !t.is_empty());

    let msg_spec = if has_title {
        TextStyle::sans(
            theme.sp(theme.typography.body_sm),
            theme.palette.ink.mul_alpha(opacity),
        )
    } else {
        TextStyle::sans_bold(
            theme.sp(12.5),
            theme.palette.ink_strong.mul_alpha(opacity),
        )
    };
    let title_spec = TextStyle::sans_bold(
        theme.sp(12.5),
        theme.palette.ink_strong.mul_alpha(opacity),
    );

    let (mw, mh) = if toast.message.is_empty() {
        (0.0, msg_spec.effective_line_height())
    } else {
        text.measure(&toast.message, msg_spec, Some(max_text_w))
    };
    let (tw, th) = if let Some(ref title) = toast.title
        && !title.is_empty()
    {
        text.measure(title, title_spec, Some(max_text_w))
    } else {
        (0.0, 0.0)
    };

    let text_w = mw.max(tw);
    let text_h = if has_title { th + 2.0 + mh } else { mh };
    let w = (text_w + 38.0).clamp(160.0, 400.0).min((viewport.w - 16.0).max(160.0));
    let h = text_h + 18.0;

    let rect = Rect::new(
        viewport.x + (viewport.w - w) * 0.5,
        (viewport.bottom() - h - toast.bottom_offset).max(viewport.y + 16.0),
        w,
        h,
    );

    if theme.ambient_effects {
        dl.ambient_pool(rect.inset(-9.0), accent.with_alpha(0.045 * opacity), 0.0);
    }

    let mut surf = theme.surfaces.toast;
    surf.top = surf.top.mul_alpha(opacity);
    surf.bottom = surf.bottom.mul_alpha(opacity);
    surf.shadow_color = surf.shadow_color.mul_alpha(opacity);
    surf.sheen_alpha *= opacity;
    surf.border_color = surf.border_color.mul_alpha(opacity);

    let radius = theme.radii.pill.min(h * 0.5).min(24.0);
    draw_surface_style(dl, &surf, rect, radius, false);

    // Crisp semantic left accent bar on non-pill toasts (e.g. HUD / angular themes) paired with
    // the 7px status dot; full-pill toasts keep pure curve symmetry around the centered dot.
    if radius <= 12.0 {
        let bar_h = (h - 14.0).max(6.0);
        dl.rect_rounded(
            Rect::new(rect.x + 4.0, rect.y + (h - bar_h) * 0.5, 3.0, bar_h),
            1.5,
            accent.mul_alpha(opacity * 0.90),
        );
    }

    // 7px semantic status indicator dot (matching Velvet parity spec).
    let dot_d = 7.0;
    dl.round_rect(
        Rect::new(rect.x + 12.0, rect.y + (h - dot_d) * 0.5, dot_d, dot_d),
        dot_d * 0.5,
        accent.mul_alpha(opacity),
    );

    let text_x = rect.x + 25.0;
    let draw_max_w = (rect.right() - 12.0 - text_x).max(40.0);
    let mut ty = rect.y + (h - text_h) * 0.5;
    if let Some(ref title) = toast.title
        && !title.is_empty()
    {
        text.draw(dl, atlas, title, text_x, ty, Some(draw_max_w), title_spec);
        ty += th + 2.0;
    }
    if !toast.message.is_empty() {
        text.draw(dl, atlas, &toast.message, text_x, ty, Some(draw_max_w), msg_spec);
    }

    rect
}

/// Renders a toast with [`AnimatedPresence`] elastic slide-up enter, subtle shrink/fade exit,
/// and an optional progress burn-down bar (`remaining_01` in `0.0..=1.0`).
#[allow(clippy::too_many_arguments)]
pub fn draw_toast_animated(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    viewport: Rect,
    toast: &Toast,
    presence: &AnimatedPresence,
    remaining_01: Option<f32>,
) -> Rect {
    if !presence.should_render() || viewport.is_empty() {
        return Rect::ZERO;
    }
    let start_idx = dl.len();
    let rect = draw_toast(dl, text, atlas, theme, viewport, toast);
    if let Some(rem) = remaining_01
        && !rect.is_empty()
    {
        let frac = rem.clamp(0.0, 1.0);
        if frac > 0.005 {
            let bar_x = rect.x + 16.0;
            let bar_w = ((rect.w - 32.0).max(0.0)) * frac;
            let bar_y = rect.bottom() - 3.0;
            dl.round_rect(
                Rect::new(bar_x, bar_y, bar_w, 2.0),
                1.0,
                toast.kind.accent(theme).mul_alpha(0.72 * toast.opacity),
            );
        }
    }
    dl.animate_range(
        start_idx,
        presence.alpha(),
        0.0,
        presence.slide_y(16.0),
        presence.scale(0.93),
        (viewport.x + viewport.w * 0.5, viewport.bottom() - toast.bottom_offset),
    );
    rect
}

// ---------------------------------------------------------------------------
// Elevated Popover Container
// ---------------------------------------------------------------------------

/// Layout and visual options for [`draw_popover_with_config`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PopoverConfig {
    pub margin: f32,
    pub offset: f32,
    pub corner_radius: Option<f32>,
    pub glow: Option<Color>,
}

impl Default for PopoverConfig {
    fn default() -> Self {
        Self {
            margin: CONTEXT_MENU_VIEWPORT_MARGIN,
            offset: 6.0,
            corner_radius: None,
            glow: None,
        }
    }
}

/// Draws a viewport-clamped `Elevation::Z3Elevated` popover surface anchored to `anchor`.
/// Returns the clamped popover [`Rect`] for the caller to render inner content into.
pub fn draw_popover(
    dl: &mut DrawList,
    theme: &Theme,
    anchor: Rect,
    size: Size,
    viewport: Rect,
    preferred: PopoverPlacement,
) -> Rect {
    draw_popover_with_config(
        dl,
        theme,
        anchor,
        size,
        viewport,
        preferred,
        &PopoverConfig::default(),
    )
}

/// Draws a viewport-clamped `Elevation::Z3Elevated` popover surface with explicit [`PopoverConfig`].
pub fn draw_popover_with_config(
    dl: &mut DrawList,
    theme: &Theme,
    anchor: Rect,
    size: Size,
    viewport: Rect,
    preferred: PopoverPlacement,
    config: &PopoverConfig,
) -> Rect {
    if size.is_empty() || viewport.is_empty() {
        return Rect::ZERO;
    }

    let pop_rect = clamp_popover_rect_with_offset(
        anchor,
        size,
        viewport,
        config.margin,
        config.offset,
        preferred,
    );
    let radius = config
        .corner_radius
        .unwrap_or(theme.radii.menu)
        .min(pop_rect.w.min(pop_rect.h) * 0.5);
    let glow = config.glow.or(Some(theme.palette.glow_secondary));
    draw_panel_with_radii(dl, theme, pop_rect, Elevation::Z3Elevated, radius, glow);
    pop_rect
}
