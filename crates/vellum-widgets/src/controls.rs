//! High-level themed interactive controls driven 100% by [`vellum_theme::Theme`]:
//! buttons, checkboxes, radios, segmented controls, labeled progress bars,
//! 270-degree FX radial gauges, tab bars, and viewport-clamped dropdowns.

use serde::{Deserialize, Serialize};
use vellum_anim::{ParticlePool, ParticleShape, SpringF32};
use vellum_core::{Color, CornerRadii, Key, MouseButton, NamedKey, Rect, Size, UiEvent};
use vellum_render::{CoreIcon, DrawList, IconId, IconRegistry, TextureAtlas};
use vellum_text::{TextEngine, TextStyle};
use vellum_theme::{Elevation, Theme};

use crate::badge::{draw_badge, measure_badge};
use crate::control_state::{draw_checkbox_box, draw_progress_bar, draw_radio_circle};
use crate::overlay_geom::{
    CONTEXT_MENU_ITEM_HEIGHT, CONTEXT_MENU_PADDING, CONTEXT_MENU_RADIUS,
    CONTEXT_MENU_VIEWPORT_MARGIN, PopoverPlacement, clamp_popover_rect,
};
use crate::surface::{
    contrasting_ink, draw_divider, draw_focus_ring, draw_panel_with_radii, draw_surface_style,
};

// ---------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------

/// Semantic visual button variants adapting cleanly across dark, light, studio,
/// high-contrast, and custom themes while maintaining exact Velvet Dark parity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ButtonStyle {
    #[default]
    Primary,
    Soft,
    Secondary,
    Success,
    Danger,
    Ghost,
}

/// Interactive state and optional leading/trailing icons for [`draw_button`] and [`draw_button_anim`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ButtonState {
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
    pub disabled: bool,
    pub icon_leading: Option<IconId>,
    pub icon_trailing: Option<IconId>,
}

impl ButtonState {
    pub const fn new() -> Self {
        Self {
            hovered: false,
            pressed: false,
            focused: false,
            disabled: false,
            icon_leading: None,
            icon_trailing: None,
        }
    }

    pub const fn with_hovered(mut self, hovered: bool) -> Self {
        self.hovered = hovered;
        self
    }

    pub const fn with_pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }

    pub const fn with_focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub const fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn with_icon_leading(mut self, icon: impl Into<IconId>) -> Self {
        self.icon_leading = Some(icon.into());
        self
    }

    pub fn with_icon_trailing(mut self, icon: impl Into<IconId>) -> Self {
        self.icon_trailing = Some(icon.into());
        self
    }
}

/// Draws a themed interactive button using binary `state.hovered` / `state.pressed` flags.
#[allow(clippy::too_many_arguments)]
pub fn draw_button(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    label: &str,
    style: ButtonStyle,
    state: &ButtonState,
) {
    draw_button_anim(
        dl,
        text,
        atlas,
        icons,
        theme,
        rect,
        label,
        style,
        state,
        if state.hovered { 1.0 } else { 0.0 },
        if state.pressed { 1.0 } else { 0.0 },
    );
}

/// Draws a themed interactive button with smooth continuous spring `hover_t` (`0..=1`) and
/// `press_t` (`0..=1`) animation factors, matching Velvet tactile lift (`-0.7`), press inset (`0.9`),
/// shadow blur (`11.0 + 3.0 * lift`), top-edge sheen (`0.14` in Velvet Dark), optional leading and
/// trailing [`IconRegistry`] icons, and accessible keyboard focus ring.
#[allow(clippy::too_many_arguments)]
pub fn draw_button_anim(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    label: &str,
    style: ButtonStyle,
    state: &ButtonState,
    hover_t: f32,
    press_t: f32,
) {
    if rect.is_empty() {
        return;
    }

    let disabled = state.disabled;
    let alpha_mul = if disabled { 0.45 } else { 1.0 };
    let ht = if disabled {
        0.0
    } else {
        hover_t.clamp(0.0, 1.0)
    };
    let pt = if disabled {
        0.0
    } else {
        press_t.clamp(0.0, 1.0)
    };
    let lift = (ht * (1.0 - pt * 0.5)).clamp(0.0, 1.0);

    let r = Rect::new(
        rect.x + pt * 0.9,
        rect.y - lift * 0.7 + pt * 1.1,
        (rect.w - pt * 1.8).max(0.0),
        (rect.h - pt * 1.8).max(0.0),
    );
    if r.is_empty() {
        return;
    }

    let is_hc = theme.scheme.is_high_contrast();
    let is_light = theme.scheme.is_light();
    let base_shadow = if is_hc {
        Color::TRANSPARENT
    } else {
        theme
            .palette
            .shadow_deep
            .mul_alpha(if theme.scheme.is_dark() { 0.81 } else { 0.90 })
    };
    let base_blur = if is_hc { 0.0 } else { 11.0 + lift * 3.0 };
    let base_sheen = if is_hc {
        0.0
    } else {
        theme.surfaces.button_primary.sheen_alpha
    };

    let (top, bot, fg, halo, shadow, blur, sheen, border_w, border_col) = match style {
        ButtonStyle::Primary => {
            let p_surf = &theme.surfaces.button_primary;
            let top = p_surf.top.lerp(p_surf.top.lighten(0.08), lift * 0.45);
            let bot = if is_hc {
                p_surf.bottom
            } else {
                theme.palette.primary_deep.lerp(p_surf.bottom, lift * 0.25)
            };
            let fg = theme.palette.ink_on_primary;
            let halo = (theme.ambient_effects && !disabled)
                .then(|| theme.palette.primary.with_alpha(0.012 + lift * 0.020));
            (
                top,
                bot,
                fg,
                halo,
                base_shadow,
                base_blur,
                base_sheen,
                p_surf.border_width,
                p_surf.border_color,
            )
        }
        ButtonStyle::Soft => {
            let rest = &theme.surfaces.button;
            let hov = &theme.surfaces.button_hover;
            let top = rest.top.lerp(hov.top, lift);
            let bot = rest.bottom.lerp(hov.bottom, lift);
            let fg = theme.palette.ink.lerp(theme.palette.ink_strong, lift * 0.5);
            let bw = rest.border_width + (hov.border_width - rest.border_width) * lift;
            let bc = rest.border_color.lerp(hov.border_color, lift);
            (
                top,
                bot,
                fg,
                None,
                base_shadow,
                base_blur,
                base_sheen,
                bw,
                bc,
            )
        }
        ButtonStyle::Secondary => {
            if is_hc {
                let top = theme
                    .surfaces
                    .button
                    .top
                    .lerp(theme.surfaces.button_hover.top, lift);
                let bot = theme
                    .surfaces
                    .button
                    .bottom
                    .lerp(theme.surfaces.button_hover.bottom, lift);
                (
                    top,
                    bot,
                    theme.palette.secondary,
                    None,
                    Color::TRANSPARENT,
                    0.0,
                    0.0,
                    2.0,
                    theme.palette.secondary,
                )
            } else if is_light {
                let top = theme
                    .palette
                    .secondary
                    .with_alpha(0.11 + lift * 0.08)
                    .composite_over(theme.surfaces.button.top);
                let bot = theme
                    .palette
                    .secondary
                    .with_alpha(0.15 + lift * 0.08)
                    .composite_over(theme.surfaces.button.bottom);
                (
                    top,
                    bot,
                    theme.palette.secondary_deep,
                    None,
                    base_shadow,
                    base_blur,
                    base_sheen,
                    theme.surfaces.button.border_width.max(1.0),
                    theme.palette.secondary.with_alpha(0.32 + lift * 0.20),
                )
            } else {
                let top = theme.palette.secondary.with_alpha(0.18 + lift * 0.10);
                let bot = theme.palette.secondary_deep.with_alpha(0.20 + lift * 0.08);
                let fg = theme
                    .palette
                    .secondary
                    .lerp(theme.palette.ink_strong, lift * 0.25);
                let halo = (theme.ambient_effects && !disabled)
                    .then(|| theme.palette.secondary.with_alpha(0.007 + lift * 0.014));
                let bw = theme.surfaces.button.border_width;
                let bc = if bw > 0.0 {
                    theme.palette.secondary.with_alpha(0.34 + lift * 0.20)
                } else {
                    Color::TRANSPARENT
                };
                (
                    top,
                    bot,
                    fg,
                    halo,
                    base_shadow,
                    base_blur,
                    base_sheen,
                    bw,
                    bc,
                )
            }
        }
        ButtonStyle::Success => {
            let s = theme.palette.success;
            let top = if is_hc {
                s
            } else {
                s.lighten(0.05).lerp(s.lighten(0.11), lift * 0.4)
            };
            let bot = if is_hc { s } else { s.darken(0.12) };
            let fg = contrasting_ink(theme, s);
            let halo = (theme.ambient_effects && !disabled)
                .then(|| s.with_alpha(0.012 + lift * 0.018));
            let bw = theme.surfaces.button_primary.border_width;
            let bc = if bw > 0.0 {
                theme.surfaces.button_primary.border_color
            } else {
                Color::TRANSPARENT
            };
            (
                top,
                bot,
                fg,
                halo,
                base_shadow,
                base_blur,
                base_sheen,
                bw,
                bc,
            )
        }
        ButtonStyle::Danger => {
            let ds = theme.palette.danger_surface;
            let lifted_ds = if is_light {
                ds.darken(0.05)
            } else {
                ds.lighten(0.06)
            };
            let top = ds.lerp(lifted_ds, lift);
            let bot = ds;
            let fg = theme.palette.danger;
            let bw = if is_hc {
                2.0
            } else {
                theme.surfaces.button.border_width
            };
            let bc = if bw > 0.0 {
                theme
                    .palette
                    .danger
                    .with_alpha(if is_hc { 1.0 } else { 0.42 + lift * 0.18 })
            } else {
                Color::TRANSPARENT
            };
            (
                top,
                bot,
                fg,
                None,
                base_shadow,
                base_blur,
                base_sheen,
                bw,
                bc,
            )
        }
        ButtonStyle::Ghost => {
            let top = theme.palette.ink.with_alpha(lift * 0.07);
            let bot = theme.palette.ink.with_alpha(lift * 0.04);
            let fg = theme
                .palette
                .ink_muted
                .lerp(theme.palette.ink_strong, lift);
            let (bw, bc) = if is_hc && lift > 0.05 {
                (1.5, theme.palette.ink_muted)
            } else {
                (0.0, Color::TRANSPARENT)
            };
            (
                top,
                bot,
                fg,
                None,
                Color::TRANSPARENT,
                0.0,
                0.0,
                bw,
                bc,
            )
        }
    };

    if let Some(hcol) = halo {
        dl.ambient_pool(r.inset(-5.0), hcol, 0.0);
    }

    let radius = theme.radii.button.min(r.h * 0.5);
    let shadow_oy = if blur > 0.0 {
        4.0 + lift * 1.2 - pt * 1.8
    } else {
        0.0
    };
    dl.rect_shadow(
        r,
        radius,
        top.mul_alpha(alpha_mul),
        bot.mul_alpha(alpha_mul),
        shadow.mul_alpha(alpha_mul),
        0.0,
        shadow_oy,
        blur,
        0.0,
        sheen * alpha_mul,
        0.0,
        border_w,
        border_col.mul_alpha(alpha_mul),
        false,
    );

    if state.focused && !disabled {
        draw_focus_ring(dl, theme, r, CornerRadii::all(radius));
    }

    let fg_eff = fg.mul_alpha(alpha_mul);
    let font_size = theme.sp(if r.w < 86.0 { 10.8 } else { 12.2 });
    let spec = TextStyle::sans_semibold(font_size, fg_eff);
    let (tw, th) = if label.is_empty() {
        (0.0, 0.0)
    } else {
        text.measure(label, spec, None)
    };
    let ico_sz = if r.w < 86.0 { 13.0 } else { 14.5 };
    let gap = if r.w < 86.0 { 4.5 } else { 6.0 };

    let has_lead = state.icon_leading.is_some();
    let has_trail = state.icon_trailing.is_some();
    let has_label = !label.is_empty();

    let mut total_w = 0.0f32;
    if has_lead {
        total_w += ico_sz;
    }
    if has_label {
        if has_lead {
            total_w += gap;
        }
        total_w += tw;
    }
    if has_trail {
        if has_lead || has_label {
            total_w += gap;
        }
        total_w += ico_sz;
    }

    let needs_clip = total_w > r.w - 8.0;
    if needs_clip {
        dl.push_clip(r.inset_xy(4.0, 0.0));
    }

    let mut cx = r.x + ((r.w - total_w) * 0.5).max(4.0);
    if let Some(ic) = state.icon_leading {
        dl.icon(
            atlas,
            icons,
            ic,
            Rect::new(cx, r.y + (r.h - ico_sz) * 0.5, ico_sz, ico_sz),
            fg_eff,
        );
        cx += ico_sz;
        if has_label || has_trail {
            cx += gap;
        }
    }
    if has_label {
        text.draw(dl, atlas, label, cx, r.y + (r.h - th) * 0.5, None, spec);
        cx += tw;
        if has_trail {
            cx += gap;
        }
    }
    if let Some(ic) = state.icon_trailing {
        dl.icon(
            atlas,
            icons,
            ic,
            Rect::new(cx, r.y + (r.h - ico_sz) * 0.5, ico_sz, ico_sz),
            fg_eff,
        );
    }

    if needs_clip {
        dl.pop_clip();
    }
}

/// Extended tactile motion parameters for [`draw_button_playful`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ButtonMotion {
    pub hover_t: f32,
    pub press_t: f32,
    /// Release pop-overshoot recoil offset (`~ -0.2 ..= +0.4`).
    pub recoil: f32,
    /// Optional glint shimmer sweep progress (`0.0..=1.0`, `0.0` disables).
    pub glint_t: f32,
    /// Optional subtle horizontal micro-jitter in logical px (e.g. playful danger hover).
    pub jitter_x: f32,
}

/// Draws a themed button with squash-and-stretch press morph, pop overshoot recoil, optional
/// warm glint sweep, and optional micro-jitter while preserving exact rest-state geometry.
#[allow(clippy::too_many_arguments)]
pub fn draw_button_playful(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    label: &str,
    style: ButtonStyle,
    state: &ButtonState,
    motion: ButtonMotion,
) {
    if rect.is_empty() {
        return;
    }
    let disabled = state.disabled || theme.reduced_motion;
    let morphed = if disabled {
        rect
    } else {
        let pt = motion.press_t.clamp(0.0, 1.0);
        let r = motion.recoil.clamp(-0.25, 0.45);
        let sx = (1.0 + 0.036 * pt + r * 0.10).clamp(0.90, 1.12);
        let sy = (1.0 - 0.068 * pt + r * 0.12).clamp(0.88, 1.14);
        let nw = rect.w * sx;
        let nh = rect.h * sy;
        Rect::new(
            rect.x + (rect.w - nw) * 0.5 + motion.jitter_x.clamp(-2.0, 2.0),
            rect.y + (rect.h - nh) * 0.5,
            nw,
            nh,
        )
    };
    draw_button_anim(
        dl,
        text,
        atlas,
        icons,
        theme,
        morphed,
        label,
        style,
        state,
        motion.hover_t,
        if disabled { 0.0 } else { motion.press_t * 0.35 },
    );
    if !disabled && motion.glint_t > 0.01 && motion.glint_t < 0.99 {
        let radius = theme.radii.button.min(morphed.h * 0.5);
        let glint_col = match style {
            ButtonStyle::Primary | ButtonStyle::Success => Color::WHITE.with_alpha(0.18),
            ButtonStyle::Secondary => theme.palette.secondary.with_alpha(0.16),
            _ => Color::WHITE.with_alpha(0.08),
        };
        dl.pill_shimmer(morphed, radius, motion.glint_t, glint_col);
    }
}

/// Smoothly gliding hover-highlight pill tracker for vertical lists, context menus, and tabs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoverPillTracker {
    pub y: SpringF32,
    pub h: SpringF32,
    pub alpha: SpringF32,
    initialized: bool,
}

impl Default for HoverPillTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl HoverPillTracker {
    pub const fn new() -> Self {
        Self {
            y: SpringF32::new(0.0, 460.0, 32.0),
            h: SpringF32::new(30.0, 460.0, 34.0),
            alpha: SpringF32::new(0.0, 420.0, 32.0),
            initialized: false,
        }
    }

    pub fn reset(&mut self) {
        self.initialized = false;
        self.alpha.snap(0.0);
    }

    /// Updates target row rect `(y, h)` when hovered, or fades cleanly out when `None`.
    pub fn set_target_row(&mut self, row: Option<Rect>, reduced_motion: bool) {
        if let Some(r) = row {
            if !self.initialized || reduced_motion {
                self.y.snap(r.y);
                self.h.snap(r.h);
                self.initialized = true;
            } else {
                self.y.set_target(r.y);
                self.h.set_target(r.h);
            }
            if reduced_motion {
                self.alpha.snap(1.0);
            } else {
                self.alpha.set_target(1.0);
            }
        } else if reduced_motion {
            self.alpha.snap(0.0);
        } else {
            self.alpha.set_target(0.0);
        }
    }

    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        let a = self.y.step(dt, reduced_motion);
        let b = self.h.step(dt, reduced_motion);
        let c = self.alpha.step(dt, reduced_motion);
        if self.alpha.target == 0.0 && self.alpha.value <= 0.005 {
            self.alpha.snap(0.0);
            self.initialized = false;
            return false;
        }
        a || b || c
    }

    /// Returns the interpolated highlight pill rect & opacity when visible.
    pub fn rect_and_alpha(&self, x: f32, w: f32) -> Option<(Rect, f32)> {
        let a = self.alpha.value.clamp(0.0, 1.0);
        if !self.initialized || a <= 0.005 || w <= 0.0 || self.h.value <= 0.0 {
            return None;
        }
        Some((Rect::new(x, self.y.value, w, self.h.value), a))
    }
}

/// Renders all active particles from a [`ParticlePool`] into [`DrawList`] using ultra-cheap
/// batched SDF quads/sparkles and FX rings (zero allocations, early-outs when empty).
pub fn draw_particles(dl: &mut DrawList, pool: &ParticlePool, clip: Option<Rect>) {
    if pool.is_empty() {
        return;
    }
    if let Some(c) = clip {
        dl.push_clip(c);
    }
    for p in pool.active() {
        if p.age < 0.0 {
            continue;
        }
        let a = p.alpha();
        if a <= 0.01 {
            continue;
        }
        let sc = p.scale();
        let sz = (p.size * sc).max(1.0);
        let col = p.color.mul_alpha(a);
        match p.shape {
            ParticleShape::Sparkle => {
                dl.sparkle_diamond(p.x, p.y, sz * 0.65, col, (0.55 + 0.45 * a).min(1.0));
            }
            ParticleShape::Ring => {
                let d = sz * 2.0;
                dl.ripple_ring(Rect::new(p.x - sz, p.y - sz, d, d), p.progress(), col);
            }
            ParticleShape::Dot => {
                dl.round_rect(
                    Rect::new(p.x - sz * 0.5, p.y - sz * 0.5, sz, sz),
                    sz * 0.5,
                    col,
                );
            }
            ParticleShape::Confetti => {
                let aspect = 0.48 + 0.52 * p.rotation.cos().abs();
                let w = sz * 1.15;
                let h = (sz * 0.52 * aspect).max(2.0);
                dl.round_rect(
                    Rect::new(p.x - w * 0.5, p.y - h * 0.5, w, h),
                    h * 0.45,
                    col,
                );
            }
            ParticleShape::Crumb => {
                let w = sz * 0.92;
                let h = sz * 0.72;
                dl.round_rect(
                    Rect::new(p.x - w * 0.5, p.y - h * 0.5, w, h),
                    h * 0.42,
                    col,
                );
            }
        }
    }
    if clip.is_some() {
        dl.pop_clip();
    }
}

// ---------------------------------------------------------------------------
// Labeled Checkbox & Radio
// ---------------------------------------------------------------------------

/// Draws a themed checkbox with optional label, wrapping [`draw_checkbox_box`] and an accessible focus ring.
#[allow(clippy::too_many_arguments)]
pub fn draw_checkbox(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    _icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    label: &str,
    checked: bool,
    indeterminate: bool,
    hovered: bool,
    focused: bool,
    disabled: bool,
) {
    if rect.is_empty() {
        return;
    }
    let side = 18.0_f32.min(rect.h).max(12.0);
    let box_rect = Rect::new(rect.x, rect.y + (rect.h - side) * 0.5, side, side);
    let box_radius = theme.radii.control.min(side * 0.30);

    if focused && !disabled {
        draw_focus_ring(dl, theme, box_rect, CornerRadii::all(box_radius));
    }
    draw_checkbox_box(
        dl,
        atlas,
        theme,
        box_rect,
        checked,
        indeterminate,
        hovered,
        disabled,
    );

    if !label.is_empty() {
        let fg = if disabled {
            theme.palette.ink_dim.mul_alpha(0.55)
        } else if hovered {
            theme.palette.ink_strong
        } else {
            theme.palette.ink
        };
        let spec = TextStyle::sans(theme.sp(theme.typography.body_sm), fg);
        let label_x = box_rect.right() + theme.spacing.sm;
        let avail_w = (rect.right() - label_x).max(0.0);
        if avail_w > 0.0 {
            let (_, th) = text.measure(label, spec, None);
            let ty = rect.y + (rect.h - th) * 0.5;
            text.draw_truncated(dl, atlas, label, label_x, ty, avail_w, "…", spec);
        }
    }
}

/// Draws a themed radio button with optional label, wrapping [`draw_radio_circle`] and an accessible focus ring.
#[allow(clippy::too_many_arguments)]
pub fn draw_radio(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    label: &str,
    selected: bool,
    hovered: bool,
    focused: bool,
    disabled: bool,
) {
    if rect.is_empty() {
        return;
    }
    let d = 18.0_f32.min(rect.h).max(12.0);
    let circle_rect = Rect::new(rect.x, rect.y + (rect.h - d) * 0.5, d, d);

    if focused && !disabled {
        draw_focus_ring(dl, theme, circle_rect, CornerRadii::all(d * 0.5));
    }
    draw_radio_circle(dl, theme, circle_rect, selected, hovered, disabled);

    if !label.is_empty() {
        let fg = if disabled {
            theme.palette.ink_dim.mul_alpha(0.55)
        } else if hovered || selected {
            theme.palette.ink_strong
        } else {
            theme.palette.ink
        };
        let spec = TextStyle::sans(theme.sp(theme.typography.body_sm), fg);
        let label_x = circle_rect.right() + theme.spacing.sm;
        let avail_w = (rect.right() - label_x).max(0.0);
        if avail_w > 0.0 {
            let (_, th) = text.measure(label, spec, None);
            let ty = rect.y + (rect.h - th) * 0.5;
            text.draw_truncated(dl, atlas, label, label_x, ty, avail_w, "…", spec);
        }
    }
}

// ---------------------------------------------------------------------------
// Segmented Control
// ---------------------------------------------------------------------------

/// Draws a segmented pill control with a `z0_well` track and a `3.0px` inset active capsule.
pub fn draw_segmented(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    labels: &[&str],
    active_idx: usize,
) {
    draw_segmented_animated(dl, text, atlas, theme, rect, labels, active_idx as f32);
}

/// Draws a segmented pill control whose active capsule smoothly glides along `active_pos`
/// (`0.0 ..= (labels.len() - 1) as f32`).
pub fn draw_segmented_animated(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    labels: &[&str],
    active_pos: f32,
) {
    draw_segmented_liquid(dl, text, atlas, theme, rect, labels, active_pos, 0.0);
}

/// Renders a segmented pill control whose active capsule glides along `active_pos` and exhibits
/// velocity-driven liquid stretch (leading edge races ahead while trailing edge catches up).
/// Passing `velocity = 0.0` (or enabling `theme.reduced_motion`) renders exact unstretched bounds.
#[allow(clippy::too_many_arguments)]
pub fn draw_segmented_liquid(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    labels: &[&str],
    active_pos: f32,
    velocity: f32,
) {
    if rect.is_empty() {
        return;
    }
    let track_r = theme.radii.pill.min(rect.h * 0.5);
    let well = &theme.surfaces.z0_well;
    dl.rect_shadow(
        rect,
        track_r,
        well.top,
        well.bottom,
        well.shadow_color,
        well.shadow_offset[0],
        well.shadow_offset[1],
        well.shadow_blur.min(rect.h * 0.8),
        0.0,
        0.0,
        0.0,
        well.border_width,
        well.border_color,
        true,
    );

    if labels.is_empty() {
        return;
    }

    let pad = 3.0;
    let inner_w = (rect.w - pad * 2.0).max(0.0);
    let inner_h = (rect.h - pad * 2.0).max(0.0);
    if inner_w <= 0.0 || inner_h <= 0.0 {
        return;
    }

    let seg_w = inner_w / labels.len() as f32;
    let clamped = active_pos.clamp(0.0, (labels.len() - 1) as f32);
    // Asymmetric velocity-driven liquid stretch: leading edge leads, trailing edge trails.
    let speed = if theme.reduced_motion {
        0.0
    } else {
        (velocity.abs() * 0.09).clamp(0.0, 1.0)
    };
    let stretch_w = speed * (seg_w * 0.24).min(22.0);
    let lead_shift = if velocity >= 0.0 {
        -stretch_w * 0.25
    } else {
        -stretch_w * 0.75
    };
    let raw_x = rect.x + pad + clamped * seg_w + lead_shift;
    let pill_w = (seg_w + stretch_w).min(inner_w);
    let pill_x = raw_x.clamp(rect.x + pad, rect.x + pad + (inner_w - pill_w).max(0.0));
    let pill = Rect::new(pill_x, rect.y + pad, pill_w, inner_h);
    let pill_r = theme.radii.pill.min(pill.h * 0.5);
    let cap_style = &theme.surfaces.button_hover;

    dl.rect_shadow(
        pill,
        pill_r,
        cap_style.top,
        cap_style.bottom,
        cap_style.shadow_color,
        cap_style.shadow_offset[0],
        if theme.scheme.is_high_contrast() {
            0.0
        } else {
            cap_style.shadow_offset[1].min(3.0)
        },
        if theme.scheme.is_high_contrast() {
            0.0
        } else {
            cap_style.shadow_blur.min(10.0)
        },
        0.0,
        if theme.scheme.is_dark() && !theme.scheme.is_high_contrast() {
            cap_style.sheen_alpha.max(0.10)
        } else {
            cap_style.sheen_alpha
        },
        0.0,
        cap_style.border_width,
        cap_style.border_color,
        false,
    );

    let active_fg = if theme.palette.primary_soft.meets_wcag_aa(cap_style.top) {
        theme.palette.primary_soft
    } else if theme.palette.primary.meets_wcag_aa(cap_style.top) {
        theme.palette.primary
    } else {
        contrasting_ink(theme, cap_style.top)
    };

    let font_size = theme.sp(11.4);
    for (i, label) in labels.iter().enumerate() {
        let sr = Rect::new(rect.x + pad + i as f32 * seg_w, rect.y + pad, seg_w, inner_h);
        let focus = (1.0 - (clamped - i as f32).abs()).clamp(0.0, 1.0);
        let col = theme.palette.ink_muted.lerp(active_fg, focus);
        let spec = TextStyle::sans_semibold(font_size, col);
        let (tw, th) = text.measure(label, spec, None);
        if tw <= sr.w - 4.0 {
            text.draw(
                dl,
                atlas,
                label,
                sr.x + (sr.w - tw) * 0.5,
                sr.y + (sr.h - th) * 0.5,
                None,
                spec,
            );
        } else {
            text.draw_truncated(
                dl,
                atlas,
                label,
                sr.x + 4.0,
                sr.y + (sr.h - th) * 0.5,
                (sr.w - 8.0).max(0.0),
                "…",
                spec,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Labeled Progress Bar
// ---------------------------------------------------------------------------

/// Draws a themed progress bar with an optional header label and right-aligned percentage readout.
#[allow(clippy::too_many_arguments)]
pub fn draw_progress_bar_labeled(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    progress_01: f32,
    label: Option<&str>,
    show_percentage: bool,
    indeterminate_time: Option<f32>,
) {
    if rect.is_empty() {
        return;
    }
    let has_label = label.is_some_and(|l| !l.is_empty());
    let has_pct = show_percentage && indeterminate_time.is_none();

    if !has_label && !has_pct {
        draw_progress_bar(dl, theme, rect, progress_01, indeterminate_time);
        return;
    }

    let lbl_spec = TextStyle::sans_medium(theme.sp(theme.typography.caption), theme.palette.ink);
    let pct_spec = TextStyle::sans_semibold(
        theme.sp(theme.typography.caption),
        theme.palette.ink_muted,
    );
    let header_h = lbl_spec.effective_line_height();

    let mut pct_w = 0.0f32;
    if has_pct {
        let pct_str = format!("{}%", (progress_01.clamp(0.0, 1.0) * 100.0).round() as u32);
        let (pw, _) = text.measure(&pct_str, pct_spec, None);
        pct_w = pw;
        text.draw(
            dl,
            atlas,
            &pct_str,
            (rect.right() - pw).max(rect.x),
            rect.y,
            None,
            pct_spec,
        );
    }

    if let Some(lbl) = label
        && !lbl.is_empty()
    {
        let max_w = if has_pct {
            (rect.w - pct_w - theme.spacing.sm).max(0.0)
        } else {
            rect.w
        };
        if max_w > 0.0 {
            text.draw_truncated(dl, atlas, lbl, rect.x, rect.y, max_w, "…", lbl_spec);
        }
    }

    let gap = theme.spacing.xs;
    let bar_y = rect.y + header_h + gap;
    let avail_h = (rect.bottom() - bar_y).max(0.0);
    if avail_h > 0.0 {
        let bar_h = avail_h.min(10.0).max(avail_h.min(6.0));
        let bar_rect = Rect::new(rect.x, bar_y, rect.w, bar_h);
        draw_progress_bar(dl, theme, bar_rect, progress_01, indeterminate_time);
    }
}

// ---------------------------------------------------------------------------
// 270-Degree Radial Arc Gauge (FX Mode 2)
// ---------------------------------------------------------------------------

/// Visual configuration for [`draw_radial_gauge_with_config`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadialGaugeConfig {
    /// Arc stroke thickness in logical pixels (Velvet parity default: `10.5`).
    pub thickness: f32,
    /// Center percentage readout font size (Velvet parity default: `30.0`).
    pub value_font_size: f32,
    /// Bottom subtitle font size (Velvet parity default: `11.0`).
    pub subtitle_font_size: f32,
    /// Whether to draw the centered percentage label (`"72%"`).
    pub show_percentage: bool,
    /// Optional explicit gradient start color (overrides `theme.palette.primary_deep`).
    pub accent_start: Option<Color>,
    /// Optional explicit gradient end color (overrides `theme.palette.primary_soft` / `primary`).
    pub accent_end: Option<Color>,
}

impl Default for RadialGaugeConfig {
    fn default() -> Self {
        Self {
            thickness: 10.5,
            value_font_size: 30.0,
            subtitle_font_size: 11.0,
            show_percentage: true,
            accent_start: None,
            accent_end: None,
        }
    }
}

impl RadialGaugeConfig {
    pub fn with_thickness(mut self, thickness: f32) -> Self {
        self.thickness = thickness.max(1.0);
        self
    }

    pub fn with_accent(mut self, accent: Color) -> Self {
        self.accent_end = Some(accent.lighten(0.08));
        self.accent_start = Some(accent.darken(0.10));
        self
    }
}

/// Draws a themed 270-degree GPU FX mode 2 radial arc gauge (`thick = 10.5`, center percentage
/// `30.0`, subtitle `11.0`, matching Velvet parity).
#[allow(clippy::too_many_arguments)]
pub fn draw_radial_gauge(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    pct_01: f32,
    subtitle: &str,
    accent: Option<Color>,
) {
    let mut cfg = RadialGaugeConfig::default();
    if let Some(a) = accent {
        cfg = cfg.with_accent(a);
    }
    draw_radial_gauge_with_config(dl, text, atlas, theme, rect, pct_01, subtitle, &cfg);
}

/// Draws a themed 270-degree GPU FX mode 2 radial arc gauge with explicit [`RadialGaugeConfig`].
#[allow(clippy::too_many_arguments)]
pub fn draw_radial_gauge_with_config(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    pct_01: f32,
    subtitle: &str,
    config: &RadialGaugeConfig,
) {
    if rect.is_empty() {
        return;
    }
    let clamped = pct_01.clamp(0.0, 1.0);
    let default_end = if theme.scheme.is_light() {
        theme.palette.primary
    } else {
        theme.palette.primary_soft
    };
    let color_end = config.accent_end.unwrap_or(default_end);
    let color_start = config.accent_start.unwrap_or(theme.palette.primary_deep);

    if theme.ambient_effects {
        let glow = config.accent_end.unwrap_or(theme.palette.glow_primary);
        dl.ambient_pool(rect.inset(-5.0), glow.with_alpha(0.016), 0.15);
    }

    dl.radial_gauge_with_polarity(
        rect,
        clamped,
        config.thickness,
        color_end,
        color_start,
        theme.scheme.is_light(),
    );

    if config.show_percentage {
        let pct_lbl = format!("{}%", (clamped * 100.0).round() as u32);
        let p_spec =
            TextStyle::sans_semibold(theme.sp(config.value_font_size), theme.palette.ink_strong);
        let (pw, ph) = text.measure(&pct_lbl, p_spec, None);
        text.draw(
            dl,
            atlas,
            &pct_lbl,
            rect.x + (rect.w - pw) * 0.5,
            rect.y + rect.h * 0.5 - ph * 0.52,
            None,
            p_spec,
        );
    }

    if !subtitle.is_empty() {
        let s_spec =
            TextStyle::sans_medium(theme.sp(config.subtitle_font_size), theme.palette.ink_muted);
        let (sw, _) = text.measure(subtitle, s_spec, None);
        text.draw(
            dl,
            atlas,
            subtitle,
            rect.x + (rect.w - sw) * 0.5,
            rect.y + rect.h - 10.0,
            None,
            s_spec,
        );
    }
}

// ---------------------------------------------------------------------------
// 360-Degree Circular Progress Ring (FX Mode 9)
// ---------------------------------------------------------------------------

/// Visual configuration for [`draw_progress_ring_with_config`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProgressRingConfig {
    /// Ring stroke thickness in logical pixels (default: `4.5`).
    pub thickness: f32,
    /// Optional thumb/handle dot radius in logical pixels (`0.0` hides the handle).
    pub handle_radius: f32,
    /// Optional explicit gradient start color (overrides `theme.palette.primary_deep`).
    pub accent_start: Option<Color>,
    /// Optional explicit gradient end color (overrides `theme.palette.primary_soft` / `primary`).
    pub accent_end: Option<Color>,
}

impl Default for ProgressRingConfig {
    fn default() -> Self {
        Self {
            thickness: 4.5,
            handle_radius: 0.0,
            accent_start: None,
            accent_end: None,
        }
    }
}

impl ProgressRingConfig {
    pub fn with_thickness(mut self, thickness: f32) -> Self {
        self.thickness = thickness.max(1.0);
        self
    }

    pub fn with_handle_radius(mut self, handle_radius: f32) -> Self {
        self.handle_radius = handle_radius.max(0.0);
        self
    }

    pub fn with_accent(mut self, accent: Color) -> Self {
        self.accent_end = Some(accent.lighten(0.08));
        self.accent_start = Some(accent.darken(0.10));
        self
    }
}

/// Draws a themed 360-degree GPU FX mode 9 circular progress ring starting at 12 o'clock clockwise.
pub fn draw_progress_ring(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    pct_01: f32,
    accent: Option<Color>,
) {
    let mut cfg = ProgressRingConfig::default();
    if let Some(a) = accent {
        cfg = cfg.with_accent(a);
    }
    draw_progress_ring_with_config(dl, theme, rect, pct_01, &cfg);
}

/// Draws a themed 360-degree GPU FX mode 9 circular progress ring with explicit [`ProgressRingConfig`].
pub fn draw_progress_ring_with_config(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    pct_01: f32,
    config: &ProgressRingConfig,
) {
    if rect.is_empty() {
        return;
    }
    let clamped = if pct_01.is_finite() {
        pct_01.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let default_end = if theme.scheme.is_light() {
        theme.palette.primary
    } else {
        theme.palette.primary_soft
    };
    let color_end = config.accent_end.unwrap_or(default_end);
    let color_start = config.accent_start.unwrap_or(theme.palette.primary_deep);

    dl.progress_ring_with_polarity(
        rect,
        clamped,
        config.thickness,
        config.handle_radius,
        color_end,
        color_start,
        theme.scheme.is_light(),
    );
}

// ---------------------------------------------------------------------------
// Tab Bar
// ---------------------------------------------------------------------------

/// Declarative item description for a themed tab bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabItem {
    pub id: String,
    pub label: String,
    pub icon: Option<IconId>,
    pub badge: Option<String>,
    pub disabled: bool,
}

impl TabItem {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            badge: None,
            disabled: false,
        }
    }

    pub fn with_icon(mut self, icon: impl Into<IconId>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn with_badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Interactive selection, hover, and focus state for a tab bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TabBarState {
    pub active_index: usize,
    pub hovered_index: Option<usize>,
    pub focused_index: Option<usize>,
}

impl TabBarState {
    pub const fn new(active_index: usize) -> Self {
        Self {
            active_index,
            hovered_index: None,
            focused_index: None,
        }
    }
}

/// Computed layout geometry for a tab bar and its active underline indicator.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TabBarLayout {
    pub bar_rect: Rect,
    pub tab_rects: Vec<Rect>,
    pub indicator_rect: Option<Rect>,
}

/// Computes equal-width horizontal tab bounds and active indicator bar geometry inside `rect`.
pub fn layout_tabs(rect: Rect, items: &[TabItem], state: &TabBarState) -> TabBarLayout {
    if rect.is_empty() || items.is_empty() {
        return TabBarLayout {
            bar_rect: rect,
            tab_rects: Vec::new(),
            indicator_rect: None,
        };
    }

    let tab_w = rect.w / items.len() as f32;
    let mut tab_rects = Vec::with_capacity(items.len());
    for i in 0..items.len() {
        tab_rects.push(Rect::new(rect.x + i as f32 * tab_w, rect.y, tab_w, rect.h));
    }

    let active_idx = state.active_index.min(items.len() - 1);
    let active_r = tab_rects[active_idx];
    let ind_inset = (active_r.w * 0.14).clamp(4.0, 14.0);
    let ind_w = (active_r.w - ind_inset * 2.0).max(active_r.w.min(12.0));
    let ind_h = 2.5;
    let indicator_rect = Some(Rect::new(
        active_r.x + (active_r.w - ind_w) * 0.5,
        rect.bottom() - ind_h,
        ind_w,
        ind_h,
    ));

    TabBarLayout {
        bar_rect: rect,
        tab_rects,
        indicator_rect,
    }
}

/// Processes pointer and keyboard events for a tab bar.
/// Returns `Some(new_active_index)` when a tab is activated.
pub fn handle_tabs_event(
    event: &UiEvent,
    layout: &TabBarLayout,
    items: &[TabItem],
    state: &mut TabBarState,
) -> Option<usize> {
    if items.is_empty() || layout.tab_rects.is_empty() {
        return None;
    }

    match event {
        UiEvent::PointerMove { x, y } => {
            state.hovered_index = layout
                .tab_rects
                .iter()
                .enumerate()
                .find(|(i, r)| !items[*i].disabled && r.contains(*x, *y))
                .map(|(i, _)| i);
            None
        }
        UiEvent::PointerDown {
            x,
            y,
            button: MouseButton::Left,
        } => {
            if let Some((idx, _)) = layout
                .tab_rects
                .iter()
                .enumerate()
                .find(|(i, r)| !items[*i].disabled && r.contains(*x, *y))
            {
                state.active_index = idx;
                state.focused_index = Some(idx);
                return Some(idx);
            }
            None
        }
        UiEvent::KeyDown { key, .. } if state.focused_index.is_some() => {
            let cur = state.active_index.min(items.len() - 1);
            let next_enabled = |start: usize, step: isize| -> Option<usize> {
                let len = items.len();
                for offset in 1..=len {
                    let cand = ((start as isize + step * offset as isize).rem_euclid(len as isize))
                        as usize;
                    if !items[cand].disabled {
                        return Some(cand);
                    }
                }
                None
            };
            let target = match key {
                Key::Named(NamedKey::ArrowRight) => next_enabled(cur, 1),
                Key::Named(NamedKey::ArrowLeft) => next_enabled(cur, -1),
                Key::Named(NamedKey::Home) => items.iter().position(|it| !it.disabled),
                Key::Named(NamedKey::End) => items.iter().rposition(|it| !it.disabled),
                _ => None,
            }?;
            if target != state.active_index {
                state.active_index = target;
                state.focused_index = Some(target);
                return Some(target);
            }
            None
        }
        _ => None,
    }
}

/// Draws a themed horizontal tab bar with icons, badges, hover states, focus rings, and an optional
/// animated `active_indicator_x` override. Returns the computed [`TabBarLayout`].
#[allow(clippy::too_many_arguments)]
pub fn draw_tabs(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    items: &[TabItem],
    state: &TabBarState,
    active_indicator_x: Option<f32>,
) -> TabBarLayout {
    let mut layout = layout_tabs(rect, items, state);
    if rect.is_empty() || items.is_empty() {
        return layout;
    }

    // Bottom separator line across the tab strip.
    draw_divider(dl, theme, Rect::new(rect.x, rect.bottom() - 1.0, rect.w, 1.0), false);

    let active_idx = state.active_index.min(items.len() - 1);
    let ico_sz = 14.0;
    let gap = 6.0;

    for (i, (item, &tr)) in items.iter().zip(layout.tab_rects.iter()).enumerate() {
        let is_active = i == active_idx;
        let is_hovered = state.hovered_index == Some(i) && !item.disabled;
        let is_focused = state.focused_index == Some(i) && !item.disabled;

        if is_hovered {
            let hover_rect = tr.inset_xy(3.0, 3.0);
            dl.round_rect(
                hover_rect,
                theme.radii.control.min(8.0),
                theme.palette.ink.with_alpha(0.06),
            );
        }

        if is_focused {
            draw_focus_ring(
                dl,
                theme,
                tr.inset_xy(2.0, 2.0),
                CornerRadii::all(theme.radii.control.min(8.0)),
            );
        }

        let fg = if item.disabled {
            theme.palette.ink_dim.mul_alpha(0.5)
        } else if is_active {
            theme.palette.ink_strong
        } else if is_hovered {
            theme.palette.ink
        } else {
            theme.palette.ink_muted
        };
        let ico_col = if is_active && !item.disabled {
            theme.palette.primary
        } else {
            fg
        };

        let spec = if is_active {
            TextStyle::sans_semibold(theme.sp(theme.typography.body_sm), fg)
        } else {
            TextStyle::sans_medium(theme.sp(theme.typography.body_sm), fg)
        };
        let (tw, th) = if item.label.is_empty() {
            (0.0, 0.0)
        } else {
            text.measure(&item.label, spec, None)
        };
        let badge_sz = item
            .badge
            .as_deref()
            .filter(|b| !b.is_empty())
            .map(|b| measure_badge(text, theme, b));

        let mut content_w = 0.0f32;
        if item.icon.is_some() {
            content_w += ico_sz;
        }
        if !item.label.is_empty() {
            if item.icon.is_some() {
                content_w += gap;
            }
            content_w += tw;
        }
        if let Some(bs) = badge_sz {
            if content_w > 0.0 {
                content_w += gap;
            }
            content_w += bs.width;
        }

        let needs_clip = content_w > tr.w - 8.0;
        if needs_clip {
            dl.push_clip(tr.inset_xy(4.0, 0.0));
        }

        let mut cx = tr.x + ((tr.w - content_w) * 0.5).max(4.0);
        if let Some(ic) = item.icon {
            dl.icon(
                atlas,
                icons,
                ic,
                Rect::new(cx, tr.y + (tr.h - ico_sz) * 0.5, ico_sz, ico_sz),
                ico_col,
            );
            cx += ico_sz;
            if !item.label.is_empty() || badge_sz.is_some() {
                cx += gap;
            }
        }
        if !item.label.is_empty() {
            text.draw(dl, atlas, &item.label, cx, tr.y + (tr.h - th) * 0.5, None, spec);
            cx += tw;
            if badge_sz.is_some() {
                cx += gap;
            }
        }
        if let (Some(b_txt), Some(bs)) = (item.badge.as_deref(), badge_sz) {
            let badge_accent = if is_active {
                Some(theme.palette.primary)
            } else {
                Some(theme.palette.elevated)
            };
            draw_badge(
                dl,
                text,
                atlas,
                theme,
                (cx, tr.y + (tr.h - bs.height) * 0.5),
                b_txt,
                badge_accent,
            );
        }

        if needs_clip {
            dl.pop_clip();
        }
    }

    if let Some(mut ind) = layout.indicator_rect {
        if let Some(override_x) = active_indicator_x {
            let max_x = (rect.right() - ind.w).max(rect.x);
            ind.x = override_x.clamp(rect.x, max_x);
            layout.indicator_rect = Some(ind);
        }
        dl.round_rect(ind, ind.h * 0.5, theme.palette.primary);
    }

    layout
}

// ---------------------------------------------------------------------------
// Dropdown
// ---------------------------------------------------------------------------

/// Declarative option item for a themed dropdown selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropdownOption {
    pub id: String,
    pub label: String,
    pub icon: Option<IconId>,
    pub disabled: bool,
}

impl DropdownOption {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            disabled: false,
        }
    }

    pub fn with_icon(mut self, icon: impl Into<IconId>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Interactive open/selection/hover/focus state for a dropdown control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DropdownState {
    pub open: bool,
    pub selected_index: Option<usize>,
    pub hovered_trigger: bool,
    pub hovered_option: Option<usize>,
    pub focused: bool,
}

impl DropdownState {
    pub const fn new(selected_index: Option<usize>) -> Self {
        Self {
            open: false,
            selected_index,
            hovered_trigger: false,
            hovered_option: None,
            focused: false,
        }
    }
}

/// Computes the viewport-clamped menu rectangle and per-option hit rectangles for a dropdown
/// anchored to `trigger_rect` via [`clamp_popover_rect`].
pub fn layout_dropdown_menu(
    trigger_rect: Rect,
    viewport: Rect,
    options: &[DropdownOption],
) -> (Rect, Vec<Rect>) {
    if options.is_empty() {
        return (Rect::ZERO, Vec::new());
    }
    let margin = CONTEXT_MENU_VIEWPORT_MARGIN;
    let pad = CONTEXT_MENU_PADDING;
    let item_h = CONTEXT_MENU_ITEM_HEIGHT;
    let max_w = (viewport.w - margin * 2.0).max(120.0);
    let menu_w = trigger_rect.w.max(160.0).min(max_w);
    let menu_h = pad * 2.0 + options.len() as f32 * item_h;

    let menu_rect = clamp_popover_rect(
        trigger_rect,
        Size::new(menu_w, menu_h),
        viewport,
        margin,
        PopoverPlacement::BottomStart,
    );

    let mut rects = Vec::with_capacity(options.len());
    let row_w = (menu_rect.w - pad * 2.0).max(0.0);
    for i in 0..options.len() {
        rects.push(Rect::new(
            menu_rect.x + pad,
            menu_rect.y + pad + i as f32 * item_h,
            row_w,
            item_h,
        ));
    }

    (menu_rect, rects)
}

/// Draws a themed dropdown trigger button showing the currently selected option (or `placeholder`)
/// and a trailing chevron icon.
#[allow(clippy::too_many_arguments)]
pub fn draw_dropdown_trigger(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    options: &[DropdownOption],
    state: &DropdownState,
    placeholder: &str,
    disabled: bool,
) {
    if rect.is_empty() {
        return;
    }
    let alpha_mul = if disabled { 0.45 } else { 1.0 };
    let radius = theme.radii.control.min(rect.h * 0.5);

    let base_surf = if (state.hovered_trigger || state.open) && !disabled {
        &theme.surfaces.button_hover
    } else {
        &theme.surfaces.input
    };
    let mut style = *base_surf;
    style.top = style.top.mul_alpha(alpha_mul);
    style.bottom = style.bottom.mul_alpha(alpha_mul);
    style.shadow_color = style.shadow_color.mul_alpha(alpha_mul);
    style.border_color = if state.open && !disabled {
        theme.palette.focus_ring.mul_alpha(alpha_mul)
    } else {
        style.border_color.mul_alpha(alpha_mul)
    };
    if state.open && !disabled {
        style.border_width = style.border_width.max(1.25);
    }

    draw_surface_style(dl, &style, rect, radius, false);

    if (state.focused || state.open) && !disabled {
        draw_focus_ring(dl, theme, rect, CornerRadii::all(radius));
    }

    let selected = state.selected_index.and_then(|i| options.get(i));
    let pad_x = theme.spacing.control_pad_x;
    let chevron_sz = 14.0;
    let chevron_x = rect.right() - pad_x - chevron_sz;
    let chevron_icon = if state.open {
        CoreIcon::ChevronUp
    } else {
        CoreIcon::ChevronDown
    };
    dl.icon(
        atlas,
        icons,
        chevron_icon,
        Rect::new(
            chevron_x,
            rect.y + (rect.h - chevron_sz) * 0.5,
            chevron_sz,
            chevron_sz,
        ),
        theme.palette.ink_muted.mul_alpha(alpha_mul),
    );

    let mut cx = rect.x + pad_x;
    if let Some(opt) = selected {
        if let Some(ic) = opt.icon {
            let ico_sz = 15.0;
            dl.icon(
                atlas,
                icons,
                ic,
                Rect::new(cx, rect.y + (rect.h - ico_sz) * 0.5, ico_sz, ico_sz),
                theme.palette.ink.mul_alpha(alpha_mul),
            );
            cx += ico_sz + theme.spacing.sm;
        }
        let fg = theme.palette.ink.mul_alpha(alpha_mul);
        let spec = TextStyle::sans_medium(theme.sp(theme.typography.body_sm), fg);
        let (_, th) = text.measure(&opt.label, spec, None);
        let max_w = (chevron_x - theme.spacing.sm - cx).max(0.0);
        if max_w > 0.0 {
            text.draw_truncated(
                dl,
                atlas,
                &opt.label,
                cx,
                rect.y + (rect.h - th) * 0.5,
                max_w,
                "…",
                spec,
            );
        }
    } else if !placeholder.is_empty() {
        let fg = theme.palette.ink_dim.mul_alpha(alpha_mul);
        let spec = TextStyle::sans(theme.sp(theme.typography.body_sm), fg);
        let (_, th) = text.measure(placeholder, spec, None);
        let max_w = (chevron_x - theme.spacing.sm - cx).max(0.0);
        if max_w > 0.0 {
            text.draw_truncated(
                dl,
                atlas,
                placeholder,
                cx,
                rect.y + (rect.h - th) * 0.5,
                max_w,
                "…",
                spec,
            );
        }
    }
}

/// Draws the viewport-clamped floating dropdown option menu when `state.open == true`.
/// Returns `(menu_rect, option_rects)` (empty when closed).
#[allow(clippy::too_many_arguments)]
pub fn draw_dropdown_menu(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    trigger_rect: Rect,
    viewport: Rect,
    options: &[DropdownOption],
    state: &DropdownState,
) -> (Rect, Vec<Rect>) {
    if !state.open || options.is_empty() {
        return (Rect::ZERO, Vec::new());
    }

    let (menu_rect, option_rects) = layout_dropdown_menu(trigger_rect, viewport, options);
    let radius = theme.radii.menu.min(CONTEXT_MENU_RADIUS);
    draw_panel_with_radii(
        dl,
        theme,
        menu_rect,
        Elevation::Z3Elevated,
        radius,
        Some(theme.palette.glow_secondary),
    );

    let item_r = theme.radii.control.min(10.0);
    let check_sz = 14.0;

    for (i, (opt, &ir)) in options.iter().zip(option_rects.iter()).enumerate() {
        let is_selected = state.selected_index == Some(i);
        let is_hovered = state.hovered_option == Some(i) && !opt.disabled;

        if is_hovered {
            dl.round_rect(ir, item_r, theme.surfaces.button_hover.top);
        } else if is_selected {
            dl.round_rect(ir, item_r, theme.palette.selection);
        }

        let fg = if opt.disabled {
            theme.palette.ink_dim.mul_alpha(0.5)
        } else if is_selected {
            theme.palette.ink_strong
        } else {
            theme.palette.ink
        };

        let mut cx = ir.x + 10.0;
        if let Some(ic) = opt.icon {
            let ico_sz = 15.0;
            dl.icon(
                atlas,
                icons,
                ic,
                Rect::new(cx, ir.y + (ir.h - ico_sz) * 0.5, ico_sz, ico_sz),
                fg,
            );
            cx += ico_sz + 8.0;
        }

        let check_reserve = if is_selected { check_sz + 14.0 } else { 10.0 };
        let max_label_w = (ir.right() - check_reserve - cx).max(0.0);
        let spec = if is_selected {
            TextStyle::sans_semibold(theme.sp(12.8), fg)
        } else {
            TextStyle::sans(theme.sp(12.8), fg)
        };
        let (_, th) = text.measure(&opt.label, spec, None);
        if max_label_w > 0.0 {
            text.draw_truncated(
                dl,
                atlas,
                &opt.label,
                cx,
                ir.y + (ir.h - th) * 0.5,
                max_label_w,
                "…",
                spec,
            );
        }

        if is_selected {
            dl.icon(
                atlas,
                icons,
                CoreIcon::Check,
                Rect::new(
                    ir.right() - 10.0 - check_sz,
                    ir.y + (ir.h - check_sz) * 0.5,
                    check_sz,
                    check_sz,
                ),
                theme.palette.primary,
            );
        }
    }

    (menu_rect, option_rects)
}

/// Processes pointer and keyboard events for a dropdown trigger and its viewport-clamped popup menu.
/// Returns `Some(selected_index)` when an option is selected.
pub fn handle_dropdown_event(
    event: &UiEvent,
    trigger_rect: Rect,
    viewport: Rect,
    options: &[DropdownOption],
    state: &mut DropdownState,
    disabled: bool,
) -> Option<usize> {
    if disabled || trigger_rect.is_empty() {
        state.open = false;
        state.hovered_trigger = false;
        state.hovered_option = None;
        return None;
    }

    let (menu_rect, option_rects) = if state.open {
        layout_dropdown_menu(trigger_rect, viewport, options)
    } else {
        (Rect::ZERO, Vec::new())
    };

    match event {
        UiEvent::PointerMove { x, y } => {
            state.hovered_trigger = trigger_rect.contains(*x, *y);
            if state.open {
                state.hovered_option = option_rects
                    .iter()
                    .enumerate()
                    .find(|(i, r)| !options[*i].disabled && r.contains(*x, *y))
                    .map(|(i, _)| i);
            } else {
                state.hovered_option = None;
            }
            None
        }
        UiEvent::PointerDown {
            x,
            y,
            button: MouseButton::Left,
        } => {
            if state.open {
                if let Some((idx, _)) = option_rects
                    .iter()
                    .enumerate()
                    .find(|(_, r)| r.contains(*x, *y))
                {
                    if options[idx].disabled {
                        return None;
                    }
                    state.selected_index = Some(idx);
                    state.open = false;
                    state.hovered_option = None;
                    return Some(idx);
                }
                if menu_rect.contains(*x, *y) {
                    return None;
                }
                if trigger_rect.contains(*x, *y) {
                    state.open = false;
                    state.hovered_option = None;
                    return None;
                }
                state.open = false;
                state.hovered_option = None;
                state.focused = false;
                return None;
            }

            if trigger_rect.contains(*x, *y) {
                state.open = !options.is_empty();
                state.focused = true;
                state.hovered_option = state
                    .selected_index
                    .filter(|&i| i < options.len() && !options[i].disabled)
                    .or_else(|| options.iter().position(|o| !o.disabled));
            } else {
                state.focused = false;
            }
            None
        }
        UiEvent::KeyDown { key, .. } => {
            if state.open {
                let step_option = |cur: Option<usize>, step: isize| -> Option<usize> {
                    if options.is_empty() {
                        return None;
                    }
                    let len = options.len();
                    let start = cur.unwrap_or(if step > 0 { len - 1 } else { 0 });
                    for offset in 1..=len {
                        let cand =
                            ((start as isize + step * offset as isize).rem_euclid(len as isize))
                                as usize;
                        if !options[cand].disabled {
                            return Some(cand);
                        }
                    }
                    None
                };

                match key {
                    Key::Named(NamedKey::Escape) => {
                        state.open = false;
                        state.hovered_option = None;
                        None
                    }
                    Key::Named(NamedKey::ArrowDown) => {
                        state.hovered_option = step_option(state.hovered_option, 1);
                        None
                    }
                    Key::Named(NamedKey::ArrowUp) => {
                        state.hovered_option = step_option(state.hovered_option, -1);
                        None
                    }
                    Key::Named(NamedKey::Home) => {
                        state.hovered_option = options.iter().position(|o| !o.disabled);
                        None
                    }
                    Key::Named(NamedKey::End) => {
                        state.hovered_option = options.iter().rposition(|o| !o.disabled);
                        None
                    }
                    Key::Named(NamedKey::Enter | NamedKey::Space) => {
                        if let Some(idx) = state
                            .hovered_option
                            .filter(|&i| i < options.len() && !options[i].disabled)
                        {
                            state.selected_index = Some(idx);
                            state.open = false;
                            state.hovered_option = None;
                            return Some(idx);
                        }
                        state.open = false;
                        None
                    }
                    _ => None,
                }
            } else if state.focused {
                match key {
                    Key::Named(NamedKey::Enter | NamedKey::Space | NamedKey::ArrowDown) => {
                        if !options.is_empty() {
                            state.open = true;
                            state.hovered_option = state
                                .selected_index
                                .filter(|&i| i < options.len() && !options[i].disabled)
                                .or_else(|| options.iter().position(|o| !o.disabled));
                        }
                        None
                    }
                    _ => None,
                }
            } else {
                None
            }
        }
        _ => None,
    }
}
