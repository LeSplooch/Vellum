//! Interactive GPU-accelerated HSV/RGBA color picker widget driven 100% by
//! [`vellum_theme::Theme`], [`vellum_render::TextureAtlas`], and [`vellum_render::DrawList`].
//!
//! Renders:
//! - A 2D Saturation × Value gradient field cached in the atlas and updated only when Hue changes
//! - A 360° Hue spectrum strip cached once in the atlas
//! - An optional Checkerboard + Alpha opacity strip
//! - A live preview bar with checkerboard backdrop, `#RRGGBB` / alpha readout, and WCAG contrast badge
//!
//! Supports both standard rounded Vellum styling and angular 45° chamfered HUD styling.

use serde::{Deserialize, Serialize};
use vellum_core::{Color, Key, MouseButton, NamedKey, Rect, UiEvent};
use vellum_render::{DrawList, TextureAtlas};
use vellum_text::{TextEngine, TextStyle};
use vellum_theme::Theme;

use crate::hud::ChamferMask;
use crate::surface::contrasting_ink;

const SV_TEX_W: u32 = 96;
const SV_TEX_H: u32 = 72;
const HUE_TEX_W: u32 = 180;
const HUE_TEX_H: u32 = 4;
const HUE_ATLAS_KEY: &str = "__vellum_color_picker_hue_bar_v1";

/// Which interactive region of a [`ColorPickerState`] is currently being dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ColorPickerDrag {
    SvField,
    HueBar,
    AlphaBar,
}

/// Persistent interactive state for [`draw_color_picker`] and [`handle_color_picker_event`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColorPickerState {
    /// Hue in degrees (`0.0..360.0`).
    pub hue: f32,
    /// Saturation in `0.0..=1.0`.
    pub sat: f32,
    /// Value / brightness in `0.0..=1.0`.
    pub val: f32,
    /// Opacity in `0.0..=1.0`.
    pub alpha: f32,
    /// Active drag target, if pointer is held down.
    pub active_drag: Option<ColorPickerDrag>,
    /// Unique atlas cache key for this picker's 2D SV gradient field.
    pub atlas_key: String,
    #[serde(skip)]
    cached_hue_q: i32,
}

impl Default for ColorPickerState {
    fn default() -> Self {
        Self::new("default", Color::WHITE)
    }
}

impl ColorPickerState {
    /// Creates a new picker initialized to `color` with an explicit atlas cache key `id`.
    pub fn new(id: impl Into<String>, color: Color) -> Self {
        let (h, s, v) = color.to_hsv();
        Self {
            hue: h,
            sat: s,
            val: v,
            alpha: color.a.clamp(0.0, 1.0),
            active_drag: None,
            atlas_key: format!("__vellum_cp_sv_{}", id.into()),
            cached_hue_q: -1,
        }
    }

    /// Returns the currently selected sRGB [`Color`].
    pub fn color(&self) -> Color {
        Color::from_hsv(self.hue, self.sat, self.val, self.alpha)
    }

    /// Synchronizes the picker's HSVA values from an external sRGB [`Color`], preserving the
    /// previous hue when `color` is achromatic (gray/black/white) so dragging to black or white
    /// does not abruptly jump the hue slider to red.
    pub fn set_color(&mut self, color: Color) {
        let (h, s, v) = color.to_hsv();
        if s > 0.005 && v > 0.005 {
            self.hue = h;
        }
        self.sat = s;
        self.val = v;
        self.alpha = color.a.clamp(0.0, 1.0);
    }

    /// Returns `true` while any region is actively dragged.
    #[inline]
    pub const fn is_dragging(&self) -> bool {
        self.active_drag.is_some()
    }

    /// Cancels any active pointer drag (e.g. on window blur or `PointerCancel`).
    pub fn cancel_drag(&mut self) {
        self.active_drag = None;
    }
}

/// Visual layout and chrome options for [`draw_color_picker`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ColorPickerConfig {
    /// Use 45° chamfered tactical HUD framing instead of rounded corners.
    pub hud_style: bool,
    /// Show the alpha checkerboard + opacity gradient slider.
    pub show_alpha: bool,
    /// Show the bottom swatch + `#RRGGBB` + alpha% + WCAG contrast strip.
    pub show_preview: bool,
    /// Height of the 2D Saturation/Value field in logical dp.
    pub sv_height: f32,
    /// Height of the Hue and Alpha slider strips in logical dp.
    pub bar_height: f32,
}

impl Default for ColorPickerConfig {
    fn default() -> Self {
        Self {
            hud_style: false,
            show_alpha: true,
            show_preview: true,
            sv_height: 148.0,
            bar_height: 18.0,
        }
    }
}

impl ColorPickerConfig {
    /// Space-JARVIS chamfered HUD preset.
    pub const fn hud() -> Self {
        Self {
            hud_style: true,
            show_alpha: true,
            show_preview: true,
            sv_height: 152.0,
            bar_height: 18.0,
        }
    }
}

/// Computed hit-testable sub-rectangles returned by [`draw_color_picker`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ColorPickerLayout {
    pub bounds: Rect,
    pub sv_rect: Rect,
    pub hue_rect: Rect,
    pub alpha_rect: Option<Rect>,
    pub preview_rect: Option<Rect>,
    pub total_height: f32,
}

/// Computes the deterministic layout of a color picker placed at `(x, y)` with width `w`.
pub fn layout_color_picker(
    x: f32,
    y: f32,
    w: f32,
    config: &ColorPickerConfig,
) -> ColorPickerLayout {
    let w = w.max(80.0);
    let sv_h = config.sv_height.clamp(64.0, 320.0);
    let bar_h = config.bar_height.clamp(12.0, 32.0);
    let gap = 10.0;

    let sv_rect = Rect::new(x, y, w, sv_h);
    let hue_rect = Rect::new(x, sv_rect.bottom() + gap, w, bar_h);
    let mut cursor_y = hue_rect.bottom();

    let alpha_rect = if config.show_alpha {
        let r = Rect::new(x, cursor_y + gap, w, bar_h);
        cursor_y = r.bottom();
        Some(r)
    } else {
        None
    };

    let preview_rect = if config.show_preview {
        let r = Rect::new(x, cursor_y + gap, w, 34.0);
        cursor_y = r.bottom();
        Some(r)
    } else {
        None
    };

    let total_height = (cursor_y - y).max(sv_h);
    ColorPickerLayout {
        bounds: Rect::new(x, y, w, total_height),
        sv_rect,
        hue_rect,
        alpha_rect,
        preview_rect,
        total_height,
    }
}

fn ensure_hue_strip(atlas: &mut TextureAtlas) -> Option<vellum_render::AtlasEntry> {
    if let Some(hit) = atlas.get_named(HUE_ATLAS_KEY) {
        return Some(hit);
    }
    let mut rgba = vec![0u8; (HUE_TEX_W * HUE_TEX_H * 4) as usize];
    for x in 0..HUE_TEX_W {
        let h = (x as f32 / (HUE_TEX_W - 1) as f32) * 360.0;
        let px = Color::from_hsv(h, 1.0, 1.0, 1.0).to_rgba8();
        for y in 0..HUE_TEX_H {
            let idx = ((y * HUE_TEX_W + x) * 4) as usize;
            rgba[idx..idx + 4].copy_from_slice(&px);
        }
    }
    atlas.update_or_insert_rgba(HUE_ATLAS_KEY, HUE_TEX_W, HUE_TEX_H, &rgba)
}

fn ensure_sv_field(
    atlas: &mut TextureAtlas,
    state: &mut ColorPickerState,
) -> Option<vellum_render::AtlasEntry> {
    let hue_q = (state.hue.rem_euclid(360.0) * 4.0).round() as i32;
    if state.cached_hue_q == hue_q
        && let Some(hit) = atlas.get_named(&state.atlas_key)
    {
        return Some(hit);
    }
    let mut rgba = vec![0u8; (SV_TEX_W * SV_TEX_H * 4) as usize];
    let h = state.hue.rem_euclid(360.0);
    for y in 0..SV_TEX_H {
        let v = 1.0 - (y as f32 / (SV_TEX_H - 1) as f32);
        for x in 0..SV_TEX_W {
            let s = x as f32 / (SV_TEX_W - 1) as f32;
            let px = Color::from_hsv(h, s, v, 1.0).to_rgba8();
            let idx = ((y * SV_TEX_W + x) * 4) as usize;
            rgba[idx..idx + 4].copy_from_slice(&px);
        }
    }
    let entry = atlas.update_or_insert_rgba(&state.atlas_key, SV_TEX_W, SV_TEX_H, &rgba);
    if entry.is_some() {
        state.cached_hue_q = hue_q;
    }
    entry
}

/// Draws the complete interactive GPU color picker at `(x, y)` with width `w`.
/// Returns its [`ColorPickerLayout`] for pointer hit-testing via [`handle_color_picker_event`].
#[allow(clippy::too_many_arguments)]
pub fn draw_color_picker(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    state: &mut ColorPickerState,
    config: &ColorPickerConfig,
) -> ColorPickerLayout {
    let layout = layout_color_picker(x, y, w, config);
    let current = state.color();
    let border_col = theme.palette.primary.with_alpha(if theme.scheme.is_high_contrast() {
        0.95
    } else {
        0.52
    });
    let active_border = theme.palette.warning;

    // 1. 2D Saturation × Value gradient field
    if let Some(sv_entry) = ensure_sv_field(atlas, state) {
        dl.atlas_quad(layout.sv_rect, sv_entry, Color::WHITE, 0.0, false, 1.0);
    } else {
        dl.rect(layout.sv_rect, current.with_alpha(1.0));
    }
    dl.stroke_rect(
        layout.sv_rect,
        if state.active_drag == Some(ColorPickerDrag::SvField) {
            1.5
        } else {
            1.0
        },
        if state.active_drag == Some(ColorPickerDrag::SvField) {
            active_border
        } else {
            border_col
        },
    );

    // Crosshair reticle inside SV field with dual-ring contrast guarantee
    let rx = layout.sv_rect.x + state.sat.clamp(0.0, 1.0) * layout.sv_rect.w;
    let ry = layout.sv_rect.y + (1.0 - state.val.clamp(0.0, 1.0)) * layout.sv_rect.h;
    dl.push_clip(layout.sv_rect);
    let outer_ring = theme.palette.canvas.with_alpha(0.92);
    let inner_ring = theme.palette.ink_strong;
    dl.circle_outlined(rx, ry, 7.0, current.with_alpha(1.0), 2.5, outer_ring);
    dl.circle_outlined(rx, ry, 5.2, Color::TRANSPARENT, 1.5, inner_ring);
    dl.pop_clip();

    // 2. Rainbow Hue spectrum strip
    if let Some(hue_entry) = ensure_hue_strip(atlas) {
        dl.atlas_quad(layout.hue_rect, hue_entry, Color::WHITE, 0.0, false, 1.0);
    } else {
        dl.rect(
            layout.hue_rect,
            Color::from_hsv(state.hue, 1.0, 1.0, 1.0),
        );
    }
    dl.stroke_rect(
        layout.hue_rect,
        1.0,
        if state.active_drag == Some(ColorPickerDrag::HueBar) {
            active_border
        } else {
            border_col
        },
    );
    let hx = layout.hue_rect.x + (state.hue.rem_euclid(360.0) / 360.0) * layout.hue_rect.w;
    draw_strip_thumb(
        dl,
        theme,
        hx,
        layout.hue_rect,
        Color::from_hsv(state.hue, 1.0, 1.0, 1.0),
        state.active_drag == Some(ColorPickerDrag::HueBar),
    );

    // 3. Optional Alpha opacity bar with checkerboard backdrop + horizontal gradient
    if let Some(alpha_r) = layout.alpha_rect {
        let check_a = theme.palette.well;
        let check_b = theme.palette.elevated;
        dl.checkerboard(alpha_r, 6.0, check_a, check_b);
        let opaque = current.with_alpha(1.0);
        let steps = 16usize;
        let step_w = alpha_r.w / steps as f32;
        for i in 0..steps {
            let t = (i as f32 + 0.5) / steps as f32;
            dl.rect(
                Rect::new(
                    alpha_r.x + i as f32 * step_w,
                    alpha_r.y,
                    step_w + 0.5,
                    alpha_r.h,
                ),
                opaque.with_alpha(t),
            );
        }
        dl.stroke_rect(
            alpha_r,
            1.0,
            if state.active_drag == Some(ColorPickerDrag::AlphaBar) {
                active_border
            } else {
                border_col
            },
        );
        let ax = alpha_r.x + state.alpha.clamp(0.0, 1.0) * alpha_r.w;
        draw_strip_thumb(
            dl,
            theme,
            ax,
            alpha_r,
            current,
            state.active_drag == Some(ColorPickerDrag::AlphaBar),
        );
    }

    // 4. Optional live color preview strip + hex / opacity / WCAG contrast readout
    if let Some(prev_r) = layout.preview_rect {
        let bg = theme.palette.well;
        if config.hud_style {
            dl.chamfer_rect(prev_r, 6.0, bg, 1.0, border_col, ChamferMask::DIAGONAL);
        } else {
            dl.rect_bordered(prev_r, theme.radii.control, bg, 1.0, border_col);
        }

        let sw_r = Rect::new(prev_r.x + 6.0, prev_r.y + 5.0, 44.0, prev_r.h - 10.0);
        dl.checkerboard(sw_r, 5.0, theme.palette.canvas, theme.palette.elevated);
        dl.rect(sw_r, current);
        dl.stroke_rect(sw_r, 1.0, border_col);

        let hex_str = current.to_hex_rgb();
        let pct = (state.alpha.clamp(0.0, 1.0) * 100.0).round() as u32;
        let readout = format!("{hex_str}  {pct}%");
        let st = TextStyle::mono_semibold(theme.sp(11.5), contrasting_ink(theme, bg));
        let (_, th) = text.measure(&readout, st, None);
        text.draw(
            dl,
            atlas,
            &readout,
            sw_r.right() + 10.0,
            prev_r.y + (prev_r.h - th) * 0.5,
            Some((prev_r.w - 118.0).max(40.0)),
            st,
        );

        // WCAG contrast badge against dark canvas backdrop
        let ratio = current.composite_over(theme.palette.canvas).contrast_ratio(theme.palette.canvas);
        let badge_txt = format!("{ratio:.1}:1");
        let badge_col = if ratio >= 4.5 {
            theme.palette.success
        } else if ratio >= 3.0 {
            theme.palette.warning
        } else {
            theme.palette.danger
        };
        let bst = TextStyle::mono_semibold(theme.sp(10.0), badge_col);
        let (bw, bh) = text.measure(&badge_txt, bst, None);
        if prev_r.w >= 170.0 {
            text.draw(
                dl,
                atlas,
                &badge_txt,
                prev_r.right() - bw - 10.0,
                prev_r.y + (prev_r.h - bh) * 0.5,
                None,
                bst,
            );
        }
    }

    layout
}

fn draw_strip_thumb(
    dl: &mut DrawList,
    theme: &Theme,
    cx: f32,
    strip: Rect,
    fill: Color,
    active: bool,
) {
    let clamped_x = cx.clamp(strip.x + 3.0, strip.right() - 3.0);
    let tw = if active { 9.0 } else { 7.0 };
    let th = strip.h + 4.0;
    let r = Rect::new(clamped_x - tw * 0.5, strip.y - 2.0, tw, th);
    let border = if active {
        theme.palette.warning
    } else {
        theme.palette.ink_strong
    };
    dl.rect_bordered(r, 2.0, fill.with_alpha(1.0), 1.6, border);
}

fn update_from_point(state: &mut ColorPickerState, layout: &ColorPickerLayout, x: f32, y: f32) -> bool {
    match state.active_drag {
        Some(ColorPickerDrag::SvField) => {
            let ns = ((x - layout.sv_rect.x) / layout.sv_rect.w.max(1.0)).clamp(0.0, 1.0);
            let nv = (1.0 - (y - layout.sv_rect.y) / layout.sv_rect.h.max(1.0)).clamp(0.0, 1.0);
            let changed = (ns - state.sat).abs() > 1e-4 || (nv - state.val).abs() > 1e-4;
            state.sat = ns;
            state.val = nv;
            changed
        }
        Some(ColorPickerDrag::HueBar) => {
            let nh = (((x - layout.hue_rect.x) / layout.hue_rect.w.max(1.0)).clamp(0.0, 1.0) * 359.5)
                .clamp(0.0, 359.5);
            let changed = (nh - state.hue).abs() > 0.05;
            state.hue = nh;
            changed
        }
        Some(ColorPickerDrag::AlphaBar) => {
            if let Some(alpha_r) = layout.alpha_rect {
                let na = ((x - alpha_r.x) / alpha_r.w.max(1.0)).clamp(0.0, 1.0);
                let changed = (na - state.alpha).abs() > 1e-4;
                state.alpha = na;
                changed
            } else {
                false
            }
        }
        None => false,
    }
}

/// Processes pointer and keyboard [`UiEvent`]s against `layout`.
/// Returns `true` whenever `state`'s color value changed.
pub fn handle_color_picker_event(
    state: &mut ColorPickerState,
    layout: &ColorPickerLayout,
    event: &UiEvent,
) -> bool {
    match *event {
        UiEvent::PointerDown {
            x,
            y,
            button: MouseButton::Left,
        } => {
            if layout.sv_rect.contains(x, y) {
                state.active_drag = Some(ColorPickerDrag::SvField);
                return update_from_point(state, layout, x, y);
            }
            if layout.hue_rect.contains(x, y) {
                state.active_drag = Some(ColorPickerDrag::HueBar);
                return update_from_point(state, layout, x, y);
            }
            if layout.alpha_rect.is_some_and(|r| r.contains(x, y)) {
                state.active_drag = Some(ColorPickerDrag::AlphaBar);
                return update_from_point(state, layout, x, y);
            }
            false
        }
        UiEvent::PointerMove { x, y } if state.active_drag.is_some() => {
            update_from_point(state, layout, x, y)
        }
        UiEvent::PointerUp {
            button: MouseButton::Left,
            ..
        }
        | UiEvent::FocusChanged(false) => {
            state.active_drag = None;
            false
        }
        UiEvent::KeyDown { ref key, mods } => {
            let step = if mods.shift { 0.08 } else { 0.02 };
            match key {
                Key::Named(NamedKey::ArrowLeft) => {
                    state.sat = (state.sat - step).clamp(0.0, 1.0);
                    true
                }
                Key::Named(NamedKey::ArrowRight) => {
                    state.sat = (state.sat + step).clamp(0.0, 1.0);
                    true
                }
                Key::Named(NamedKey::ArrowUp) => {
                    state.val = (state.val + step).clamp(0.0, 1.0);
                    true
                }
                Key::Named(NamedKey::ArrowDown) => {
                    state.val = (state.val - step).clamp(0.0, 1.0);
                    true
                }
                _ => false,
            }
        }
        _ => false,
    }
}
