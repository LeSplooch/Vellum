//! Pure-SDF interactive control primitives and state machines driven 100% by `&Theme`:
//! spring toggle switch, checkbox box, radio circle, slider, and progress bar.

use serde::{Deserialize, Serialize};
use vellum_anim::SpringF32;
use vellum_core::{Color, Key, MouseButton, NamedKey, Rect, UiEvent};
use vellum_render::{CoreIcon, DrawList, TextureAtlas};
use vellum_theme::Theme;

use crate::surface::theme_hairline_color;

/// Spring-driven toggle switch state (`SpringF32::snappy`, 3dp thumb padding).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToggleState {
    pub on: bool,
    pub thumb: SpringF32,
}

impl Default for ToggleState {
    fn default() -> Self {
        Self::new(false)
    }
}

impl ToggleState {
    pub fn new(on: bool) -> Self {
        Self {
            on,
            thumb: SpringF32::snappy(if on { 1.0 } else { 0.0 }),
        }
    }

    pub fn set(&mut self, on: bool) {
        self.on = on;
        self.thumb.set_target(if on { 1.0 } else { 0.0 });
    }

    pub fn snap(&mut self, on: bool) {
        self.on = on;
        self.thumb.snap(if on { 1.0 } else { 0.0 });
    }

    pub fn toggle(&mut self) -> bool {
        self.set(!self.on);
        self.on
    }

    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        self.thumb.step(dt, reduced_motion)
    }
}

/// Renders a pure-SDF spring-animated toggle switch driven 100% by `theme`.
pub fn draw_toggle(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    state: &ToggleState,
    hovered: bool,
    disabled: bool,
) {
    if rect.is_empty() {
        return;
    }
    let t = state.thumb.value.clamp(0.0, 1.0);
    let alpha_mul = if disabled { 0.45 } else { 1.0 };

    let off_top = if hovered && !disabled {
        theme.surfaces.button_hover.top
    } else {
        theme.surfaces.control.top
    };
    let off_bot = if hovered && !disabled {
        theme.surfaces.button_hover.bottom
    } else {
        theme.surfaces.control.bottom
    };

    let on_top = if hovered && !disabled {
        theme.palette.primary.lerp(theme.palette.primary_soft, 0.25)
    } else {
        theme.palette.primary
    };
    let on_bot = theme.palette.primary_deep;

    let track_top = off_top.lerp(on_top, t).mul_alpha(alpha_mul);
    let track_bot = off_bot.lerp(on_bot, t).mul_alpha(alpha_mul);

    if t > 0.05 && theme.ambient_effects && !disabled {
        dl.ambient_pool(
            rect.inset(-4.0),
            theme.palette.primary.with_alpha(0.014 * t),
            0.0,
        );
    }

    let border_w = theme.surfaces.control.border_width;
    let border_col = if border_w > 0.0 {
        let off_b = if hovered && !disabled {
            theme.palette.primary
        } else {
            theme.surfaces.control.border_color
        };
        let on_b = if theme.scheme.is_high_contrast() {
            theme.surfaces.button_primary.border_color
        } else {
            theme.palette.primary_deep.mul_alpha(0.5)
        };
        off_b.lerp(on_b, t).mul_alpha(alpha_mul)
    } else {
        Color::TRANSPARENT
    };

    let radius = theme.radii.pill.min(rect.h * 0.5);
    dl.rect_shadow(
        rect,
        radius,
        track_top,
        track_bot,
        theme.palette.shadow_soft.mul_alpha(alpha_mul),
        0.0,
        2.0,
        if theme.scheme.is_high_contrast() {
            0.0
        } else {
            6.0
        },
        0.0,
        if theme.scheme.is_dark() && !theme.scheme.is_high_contrast() {
            0.10 * alpha_mul
        } else {
            0.0
        },
        0.0,
        border_w,
        border_col,
        false,
    );

    let pad = 3.0;
    let d = (rect.h - pad * 2.0).max(2.0);
    let travel = (rect.w - d - pad * 2.0).max(0.0);
    // Elastic rubber capsule stretch proportional to live spring velocity (0.0 at rest / reduced_motion).
    let vel_abs = if theme.reduced_motion {
        0.0
    } else {
        state.thumb.velocity.abs()
    };
    let stretch = (vel_abs * 0.085 * d).min(travel * 0.42).min(d * 0.42);
    let thumb_w = d + stretch;
    let thumb_h = (d - stretch * 0.16).max(d * 0.78);
    let adj_travel = (rect.w - thumb_w - pad * 2.0).max(0.0);
    let tx = rect.x + pad + adj_travel * t;
    let ty = rect.y + (rect.h - thumb_h) * 0.5;
    let thumb_col = if theme.scheme.is_light() {
        theme.palette.elevated
    } else if theme.scheme.is_high_contrast() {
        theme.palette.ink_strong.lerp(theme.palette.ink_on_primary, t)
    } else {
        theme.palette.ink_muted.lerp(theme.palette.ink_strong, t)
    }
    .mul_alpha(alpha_mul);

    let thumb_border_w = if theme.scheme.is_light() || theme.scheme.is_high_contrast() {
        1.0
    } else {
        0.0
    };
    let thumb_border = if thumb_border_w > 0.0 {
        theme_hairline_color(theme).mul_alpha(alpha_mul)
    } else {
        Color::TRANSPARENT
    };

    dl.rect_shadow(
        Rect::new(tx, ty, thumb_w, thumb_h),
        thumb_h * 0.5,
        thumb_col,
        thumb_col,
        theme.palette.shadow_soft.mul_alpha(alpha_mul),
        0.0,
        2.0,
        if theme.scheme.is_high_contrast() {
            0.0
        } else {
            6.0
        },
        0.0,
        if theme.scheme.is_dark() && !theme.scheme.is_high_contrast() {
            0.16 * alpha_mul
        } else {
            0.0
        },
        0.0,
        thumb_border_w,
        thumb_border,
        false,
    );
}

/// Tri-state checkbox value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CheckboxState {
    #[default]
    Unchecked,
    Checked,
    Indeterminate,
}

impl CheckboxState {
    pub const fn is_checked(self) -> bool {
        matches!(self, Self::Checked)
    }

    pub const fn is_indeterminate(self) -> bool {
        matches!(self, Self::Indeterminate)
    }

    pub fn toggle(&mut self) -> Self {
        *self = match *self {
            Self::Unchecked | Self::Indeterminate => Self::Checked,
            Self::Checked => Self::Unchecked,
        };
        *self
    }
}

/// Draws a pure-SDF checkbox box with crisp vector [`CoreIcon::Check`] or [`CoreIcon::Minus`].
#[allow(clippy::too_many_arguments)]
pub fn draw_checkbox_box(
    dl: &mut DrawList,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    checked: bool,
    indeterminate: bool,
    hovered: bool,
    disabled: bool,
) {
    if rect.is_empty() {
        return;
    }
    let active = checked || indeterminate;
    let alpha_mul = if disabled { 0.45 } else { 1.0 };
    let side = rect.w.min(rect.h);
    let box_rect = Rect::new(
        rect.x + (rect.w - side) * 0.5,
        rect.y + (rect.h - side) * 0.5,
        side,
        side,
    );
    let radius = theme.radii.control.min(side * 0.30);

    if active {
        let top = if hovered && !disabled {
            theme.palette.primary.lerp(theme.palette.primary_soft, 0.25)
        } else {
            theme.palette.primary
        }
        .mul_alpha(alpha_mul);
        let bot = theme.palette.primary_deep.mul_alpha(alpha_mul);
        let bw = if theme.scheme.is_high_contrast() {
            theme.surfaces.button_primary.border_width.max(1.5)
        } else {
            0.0
        };
        let bc = if bw > 0.0 {
            theme.surfaces.button_primary.border_color.mul_alpha(alpha_mul)
        } else {
            Color::TRANSPARENT
        };
        dl.rect_shadow(
            box_rect,
            radius,
            top,
            bot,
            theme.palette.shadow_soft.mul_alpha(alpha_mul),
            0.0,
            2.0,
            if theme.scheme.is_high_contrast() {
                0.0
            } else {
                6.0
            },
            0.0,
            theme.surfaces.button_primary.sheen_alpha * alpha_mul,
            0.0,
            bw,
            bc,
            false,
        );

        let icon = if indeterminate {
            CoreIcon::Minus
        } else {
            CoreIcon::Check
        };
        let pad = (side * 0.16).max(2.0);
        let icon_rect = box_rect.inset(pad);
        dl.core_icon(
            atlas,
            icon,
            icon_rect,
            theme.palette.ink_on_primary.mul_alpha(alpha_mul),
        );
    } else {
        let fill_top = if hovered && !disabled {
            theme.surfaces.button_hover.top
        } else {
            theme.surfaces.control.top
        }
        .mul_alpha(alpha_mul);
        let fill_bot = if hovered && !disabled {
            theme.surfaces.button_hover.bottom
        } else {
            theme.surfaces.control.bottom
        }
        .mul_alpha(alpha_mul);

        let border_w = theme.surfaces.control.border_width.max(1.5);
        let border_col = if hovered && !disabled {
            theme.palette.primary
        } else if theme.surfaces.control.border_color.a > 0.01 {
            theme.surfaces.control.border_color
        } else {
            theme.palette.ink_dim.with_alpha(0.55)
        }
        .mul_alpha(alpha_mul);

        dl.rect_shadow(
            box_rect,
            radius,
            fill_top,
            fill_bot,
            Color::TRANSPARENT,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            border_w,
            border_col,
            false,
        );
    }
}

/// Draws a pure-SDF circular radio button driven 100% by `theme`.
pub fn draw_radio_circle(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    selected: bool,
    hovered: bool,
    disabled: bool,
) {
    if rect.is_empty() {
        return;
    }
    let alpha_mul = if disabled { 0.45 } else { 1.0 };
    let d = rect.w.min(rect.h);
    let outer = Rect::new(
        rect.x + (rect.w - d) * 0.5,
        rect.y + (rect.h - d) * 0.5,
        d,
        d,
    );

    let bg = if hovered && !disabled {
        theme.surfaces.button_hover.top
    } else {
        theme.surfaces.control.top
    }
    .mul_alpha(alpha_mul);

    let border_w = if selected || theme.scheme.is_high_contrast() {
        2.0
    } else {
        theme.surfaces.control.border_width.max(1.5)
    };
    let border_col = if selected || (hovered && !disabled) {
        theme.palette.primary
    } else if theme.surfaces.control.border_color.a > 0.01 {
        theme.surfaces.control.border_color
    } else {
        theme.palette.ink_dim.with_alpha(0.55)
    }
    .mul_alpha(alpha_mul);

    dl.rect_bordered(outer, d * 0.5, bg, border_w, border_col);

    if selected {
        let dot_d = (d * 0.44).clamp(4.0, (d - 4.0).max(4.0));
        let dot_rect = Rect::new(
            outer.x + (d - dot_d) * 0.5,
            outer.y + (d - dot_d) * 0.5,
            dot_d,
            dot_d,
        );
        dl.round_rect(dot_rect, dot_d * 0.5, theme.palette.primary.mul_alpha(alpha_mul));
    }
}

/// Configuration for a themed slider control.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SliderConfig {
    pub min: f32,
    pub max: f32,
    pub step: Option<f32>,
    pub track_height: f32,
    pub knob_diameter: f32,
    pub disabled: bool,
}

impl Default for SliderConfig {
    fn default() -> Self {
        Self {
            min: 0.0,
            max: 1.0,
            step: None,
            track_height: 6.0,
            knob_diameter: 16.0,
            disabled: false,
        }
    }
}

impl SliderConfig {
    pub fn range(min: f32, max: f32) -> Self {
        Self {
            min,
            max,
            ..Self::default()
        }
    }

    pub fn with_step(mut self, step: f32) -> Self {
        self.step = (step > 0.0).then_some(step);
        self
    }

    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    fn span(&self) -> f32 {
        (self.max - self.min).abs().max(f32::EPSILON)
    }

    pub fn clamp_and_snap(&self, value: f32) -> f32 {
        let lo = self.min.min(self.max);
        let hi = self.min.max(self.max);
        let mut v = value.clamp(lo, hi);
        if let Some(step) = self.step
            && step > 0.0
        {
            v = lo + ((v - lo) / step).round() * step;
            v = v.clamp(lo, hi);
        }
        v
    }
}

/// Persistent interactive state for a slider control.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct SliderState {
    pub value: f32,
    pub hovered: bool,
    pub dragging: bool,
    active_touch_id: Option<u64>,
}

impl SliderState {
    pub fn new(value: f32) -> Self {
        Self {
            value,
            hovered: false,
            dragging: false,
            active_touch_id: None,
        }
    }

    /// Maps `self.value` into `[0.0, 1.0]` relative to `config.min..=config.max`.
    pub fn normalized(&self, config: &SliderConfig) -> f32 {
        let lo = config.min.min(config.max);
        ((self.value - lo) / config.span()).clamp(0.0, 1.0)
    }

    /// Updates `self.value` from a normalized `0.0..=1.0` fraction. Returns `true` if changed.
    pub fn set_normalized(&mut self, norm: f32, config: &SliderConfig) -> bool {
        let lo = config.min.min(config.max);
        let target = config.clamp_and_snap(lo + norm.clamp(0.0, 1.0) * config.span());
        if (target - self.value).abs() > 1e-6 {
            self.value = target;
            true
        } else {
            false
        }
    }
}

fn pointer_x_to_norm(x: f32, rect: Rect, knob_diameter: f32) -> f32 {
    let half_knob = knob_diameter * 0.5;
    let usable_w = (rect.w - knob_diameter).max(1.0);
    ((x - (rect.x + half_knob)) / usable_w).clamp(0.0, 1.0)
}

/// Processes pointer, touch, and keyboard arrow events for a slider.
/// Returns `true` when `state.value` changed.
pub fn handle_slider_event(
    event: &UiEvent,
    rect: Rect,
    config: &SliderConfig,
    state: &mut SliderState,
) -> bool {
    if config.disabled || rect.is_empty() {
        state.hovered = false;
        state.dragging = false;
        state.active_touch_id = None;
        return false;
    }

    let hit_rect = rect.inset_xy(-4.0, -4.0);
    match event {
        UiEvent::PointerMove { x, y } => {
            state.hovered = hit_rect.contains(*x, *y);
            if state.dragging {
                let norm = pointer_x_to_norm(*x, rect, config.knob_diameter);
                return state.set_normalized(norm, config);
            }
            false
        }
        UiEvent::PointerDown {
            x,
            y,
            button: MouseButton::Left,
        } => {
            if hit_rect.contains(*x, *y) {
                state.dragging = true;
                state.hovered = true;
                let norm = pointer_x_to_norm(*x, rect, config.knob_diameter);
                return state.set_normalized(norm, config);
            }
            false
        }
        UiEvent::PointerUp {
            x,
            y,
            button: MouseButton::Left,
        } => {
            state.dragging = false;
            state.hovered = hit_rect.contains(*x, *y);
            false
        }
        UiEvent::TouchStart { id, x, y } => {
            if hit_rect.contains(*x, *y) && state.active_touch_id.is_none() {
                state.active_touch_id = Some(*id);
                state.dragging = true;
                let norm = pointer_x_to_norm(*x, rect, config.knob_diameter);
                return state.set_normalized(norm, config);
            }
            false
        }
        UiEvent::TouchMove { id, x, .. } => {
            if state.active_touch_id == Some(*id) {
                let norm = pointer_x_to_norm(*x, rect, config.knob_diameter);
                return state.set_normalized(norm, config);
            }
            false
        }
        UiEvent::TouchEnd { id, .. } | UiEvent::TouchCancel { id } => {
            if state.active_touch_id == Some(*id) {
                state.active_touch_id = None;
                state.dragging = false;
            }
            false
        }
        UiEvent::KeyDown { key, mods } if state.hovered || state.dragging => {
            let delta = config
                .step
                .unwrap_or_else(|| config.span() * if mods.shift { 0.1 } else { 0.05 });
            let prev = state.value;
            let next = match key {
                Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowDown) => {
                    config.clamp_and_snap(state.value - delta)
                }
                Key::Named(NamedKey::ArrowRight | NamedKey::ArrowUp) => {
                    config.clamp_and_snap(state.value + delta)
                }
                Key::Named(NamedKey::Home) => config.min.min(config.max),
                Key::Named(NamedKey::End) => config.min.max(config.max),
                _ => return false,
            };
            state.value = next;
            (next - prev).abs() > 1e-6
        }
        _ => false,
    }
}

/// Renders a pure-SDF themed slider (track height `6dp`, knob diameter `16dp`).
#[allow(clippy::too_many_arguments)]
pub fn draw_slider(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    value_01: f32,
    hovered: bool,
    dragging: bool,
    disabled: bool,
) {
    if rect.is_empty() {
        return;
    }
    let frac = value_01.clamp(0.0, 1.0);
    let alpha_mul = if disabled { 0.45 } else { 1.0 };

    let track_h = 6.0_f32.min(rect.h);
    let ty = rect.y + (rect.h - track_h) * 0.5;
    let track_rect = Rect::new(rect.x, ty, rect.w, track_h);
    let track_r = track_h * 0.5;

    let track_bg = theme.surfaces.control.top.mul_alpha(alpha_mul);
    let track_bw = theme.surfaces.control.border_width;
    let track_bc = if track_bw > 0.0 {
        theme.surfaces.control.border_color.mul_alpha(alpha_mul)
    } else {
        Color::TRANSPARENT
    };
    dl.rect_bordered(track_rect, track_r, track_bg, track_bw, track_bc);

    if frac > 0.001 {
        let fill_w = (rect.w * frac).clamp(track_h.min(rect.w), rect.w);
        dl.rect_gradient(
            Rect::new(rect.x, ty, fill_w, track_h),
            track_r,
            theme.palette.primary.mul_alpha(alpha_mul),
            theme.palette.primary_deep.mul_alpha(alpha_mul),
        );
    }

    let knob_base = 16.0_f32;
    let knob = if disabled {
        knob_base
    } else if dragging {
        knob_base + 1.5
    } else if hovered {
        knob_base + 0.75
    } else {
        knob_base
    };
    let kx = rect.x + (rect.w - knob).max(0.0) * frac;
    let ky = rect.y + (rect.h - knob) * 0.5;
    let knob_rect = Rect::new(kx, ky, knob, knob);

    if (hovered || dragging) && theme.ambient_effects && !disabled {
        dl.ambient_pool(
            knob_rect.inset(-6.0),
            theme
                .palette
                .glow_primary
                .mul_alpha(if dragging { 0.85 } else { 0.5 }),
            0.0,
        );
    }

    let knob_fill = if theme.scheme.is_light() {
        theme.palette.elevated
    } else if theme.scheme.is_high_contrast() {
        theme.palette.primary
    } else {
        theme.palette.ink_strong
    }
    .mul_alpha(alpha_mul);

    let knob_bw = if dragging || hovered {
        2.0
    } else if theme.scheme.is_light() || theme.scheme.is_high_contrast() {
        1.5
    } else {
        0.0
    };
    let knob_bc = if dragging || hovered {
        theme.palette.primary
    } else if theme.scheme.is_high_contrast() {
        theme.palette.ink_strong
    } else {
        theme_hairline_color(theme)
    }
    .mul_alpha(alpha_mul);

    dl.rect_shadow(
        knob_rect,
        knob * 0.5,
        knob_fill,
        knob_fill,
        theme.palette.shadow_soft.mul_alpha(alpha_mul),
        0.0,
        2.5,
        if theme.scheme.is_high_contrast() {
            0.0
        } else {
            8.0
        },
        0.0,
        if theme.scheme.is_dark() && !theme.scheme.is_high_contrast() {
            0.16 * alpha_mul
        } else {
            0.0
        },
        0.0,
        knob_bw,
        knob_bc,
        false,
    );
}

/// Renders a pure-SDF determinate or indeterminate progress bar driven 100% by `theme`.
pub fn draw_progress_bar(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    progress_01: f32,
    indeterminate_time: Option<f32>,
) {
    if rect.is_empty() {
        return;
    }
    let radius = theme.radii.pill.min(rect.h * 0.5);
    let track_style = &theme.surfaces.z0_well;
    dl.rect_shadow(
        rect,
        radius,
        track_style.top,
        track_style.bottom,
        track_style.shadow_color,
        track_style.shadow_offset[0],
        track_style.shadow_offset[1],
        track_style.shadow_blur.min(rect.h * 1.5),
        0.0,
        0.0,
        0.0,
        track_style.border_width,
        track_style.border_color,
        true,
    );

    let fill_top = theme.palette.primary;
    let fill_bot = theme.palette.primary_deep;
    let sheen = theme.surfaces.button_primary.sheen_alpha;

    if let Some(time) = indeterminate_time {
        let cycle = (time * 0.85).rem_euclid(1.0);
        // Smooth ease-in-out sweep across the bar with gently breathing pill width.
        let eased = if cycle < 0.5 {
            2.0 * cycle * cycle
        } else {
            1.0 - (-2.0 * cycle + 2.0).powi(2) * 0.5
        };
        let seg_frac = 0.28 + 0.14 * (cycle * std::f32::consts::PI).sin();
        let seg_w = (rect.w * seg_frac).max(rect.h.min(rect.w));
        let seg_x = rect.x - seg_w + (rect.w + seg_w) * eased;
        let seg_rect = Rect::new(seg_x, rect.y, seg_w, rect.h);

        dl.push_clip(rect);
        dl.rect_shadow(
            seg_rect,
            radius,
            fill_top,
            fill_bot,
            Color::TRANSPARENT,
            0.0,
            0.0,
            0.0,
            0.0,
            sheen,
            0.0,
            0.0,
            Color::TRANSPARENT,
            false,
        );
        dl.pop_clip();
    } else {
        let p = progress_01.clamp(0.0, 1.0);
        if p > 0.001 {
            let fill_w = (rect.w * p).clamp(rect.h.min(rect.w), rect.w);
            dl.rect_shadow(
                Rect::new(rect.x, rect.y, fill_w, rect.h),
                radius,
                fill_top,
                fill_bot,
                Color::TRANSPARENT,
                0.0,
                0.0,
                0.0,
                0.0,
                sheen,
                0.0,
                0.0,
                Color::TRANSPARENT,
                false,
            );
        }
    }
}
