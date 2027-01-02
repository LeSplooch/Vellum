//! Pure-SDF themed surfaces, dividers, focus rings, avatar rings/stacks, and device status badges.
//!
//! Every color, gradient, shadow, sheen, border, radius, and spacing value is driven by
//! [`vellum_theme::Theme`] with zero hardcoded theme hex colors.

use serde::{Deserialize, Serialize};
use vellum_core::{Color, CornerRadii, Rect};
use vellum_render::{
    DrawList, IconId, TextureAtlas, dist_circle_fill, dist_circle_ring, dist_round_rect_fill,
    dist_seg, rasterize_sdf,
};
use vellum_theme::{Elevation, SurfaceStyle, Theme};

/// Maximum number of overlapping circular avatars drawn in a stack.
pub const MAX_AVATAR_STACK: usize = 3;

/// Horizontal advance ratio between adjacent overlapping avatars in a stack (`13/20 = 0.65`).
pub const AVATAR_STACK_STEP_RATIO: f32 = 0.65;

/// Reserved high `IconId::Custom` slots for built-in device silhouette rasterization so they
/// never collide with application-allocated `IconRegistry` IDs (`1, 2, 3, ...`).
const DEVICE_ICON_DESKTOP: IconId = IconId::Custom(0xFFFF_FE00);
const DEVICE_ICON_TABLET: IconId = IconId::Custom(0xFFFF_FE01);
const DEVICE_ICON_MOBILE: IconId = IconId::Custom(0xFFFF_FE02);
const DEVICE_ICON_WEB: IconId = IconId::Custom(0xFFFF_FE03);

/// Renders any [`SurfaceStyle`] directly through the analytical SDF pipeline.
pub fn draw_surface_style(
    dl: &mut DrawList,
    style: &SurfaceStyle,
    rect: Rect,
    radii: impl Into<CornerRadii>,
    inset_well: bool,
) {
    if rect.is_empty() {
        return;
    }
    dl.rect_shadow(
        rect,
        radii,
        style.top,
        style.bottom,
        style.shadow_color,
        style.shadow_offset[0],
        style.shadow_offset[1],
        style.shadow_blur,
        0.0,
        style.sheen_alpha,
        0.0,
        style.border_width,
        style.border_color,
        inset_well,
    );
}

/// Draws a themed spatial panel using `theme.surface_for(elevation)` and `theme.radii.panel`.
pub fn draw_panel(dl: &mut DrawList, theme: &Theme, rect: Rect, elevation: Elevation) {
    draw_panel_with_radii(dl, theme, rect, elevation, theme.radii.panel, None);
}

/// Draws a themed spatial panel with custom corner radii and an optional ambient glow pool.
pub fn draw_panel_with_radii(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    elevation: Elevation,
    radii: impl Into<CornerRadii>,
    glow: Option<Color>,
) {
    if rect.is_empty() {
        return;
    }
    if let Some(g) = glow
        && theme.ambient_effects
        && g.a > 0.001
    {
        dl.ambient_pool(
            rect.inset(-9.0),
            g.with_alpha((g.a * 0.28).min(0.045)),
            0.0,
        );
    }
    let style = theme.surface_for(elevation);
    let inset_well = matches!(elevation, Elevation::Z0Well);
    draw_surface_style(dl, style, rect, radii, inset_well);
}

/// Draws a recessed inset well using `theme.surfaces.z0_well` and the supplied corner radii.
pub fn draw_well(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    radii: impl Into<CornerRadii>,
) {
    draw_surface_style(dl, &theme.surfaces.z0_well, rect, radii, true);
}

/// Draws an elevated content card using `Elevation::Z2Card` and `theme.radii.card`.
pub fn draw_card(dl: &mut DrawList, theme: &Theme, rect: Rect) {
    draw_surface_style(dl, theme.surface_for(Elevation::Z2Card), rect, theme.radii.card, false);
}

/// Draws a themed pill container using `theme.radii.pill` and surface shadow/sheen tokens.
pub fn draw_pill(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    fill_color: Color,
    border_color: Color,
) {
    if rect.is_empty() {
        return;
    }
    let pill_style = &theme.surfaces.pill;
    let radius = theme.radii.pill.min(rect.w.min(rect.h) * 0.5);
    let border_w = if border_color.a > 0.001 {
        pill_style.border_width.max(1.0)
    } else {
        0.0
    };
    dl.rect_shadow(
        rect,
        radius,
        fill_color,
        fill_color,
        pill_style.shadow_color,
        pill_style.shadow_offset[0],
        pill_style.shadow_offset[1],
        pill_style.shadow_blur,
        0.0,
        pill_style.sheen_alpha,
        0.0,
        border_w,
        border_color,
        false,
    );
}

/// Resolves a crisp hairline color suitable for separators across dark, light, studio, and high-contrast themes.
pub(crate) fn theme_hairline_color(theme: &Theme) -> Color {
    if theme.surfaces.z2_card.border_color.a > 0.01 {
        theme.surfaces.z2_card.border_color
    } else {
        theme.palette.ink_dim.with_alpha(0.26)
    }
}

/// Picks the highest-contrast readable ink color from `theme` for text/icons rendered on `bg`.
pub(crate) fn contrasting_ink(theme: &Theme, bg: Color) -> Color {
    let primary_pair = [theme.palette.ink_on_primary, theme.palette.ink_strong];
    let r0 = primary_pair[0].contrast_ratio(bg);
    let r1 = primary_pair[1].contrast_ratio(bg);
    let (mut best, mut best_ratio) = if r0 >= r1 {
        (primary_pair[0], r0)
    } else {
        (primary_pair[1], r1)
    };
    if best_ratio < 4.5 {
        for candidate in [theme.palette.ink, theme.palette.canvas] {
            let ratio = candidate.contrast_ratio(bg);
            if ratio > best_ratio {
                best = candidate;
                best_ratio = ratio;
            }
        }
    }
    best
}

/// Draws a horizontal or vertical hairline divider centered inside `rect`.
pub fn draw_divider(dl: &mut DrawList, theme: &Theme, rect: Rect, vertical: bool) {
    if rect.is_empty() {
        return;
    }
    let color = theme_hairline_color(theme);
    let default_thickness = if theme.scheme.is_high_contrast() {
        theme.surfaces.z2_card.border_width.max(1.5)
    } else {
        1.0
    };
    let line_rect = if vertical {
        let t = default_thickness.min(rect.w);
        Rect::new(rect.x + (rect.w - t) * 0.5, rect.y, t, rect.h)
    } else {
        let t = default_thickness.min(rect.h);
        Rect::new(rect.x, rect.y + (rect.h - t) * 0.5, rect.w, t)
    };
    dl.rect(line_rect, color);
}

/// Draws a full-bleed single-quad volumetric atmospheric depth backdrop (FX Mode 16) scaled
/// gently for light vs dark themes. Automatically stays static under `reduced_motion` and
/// skips cleanly on `HighContrast` or when `ambient_effects` is disabled.
pub fn draw_atmospheric_backdrop(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    time_secs: f32,
    animate: bool,
) {
    let _ = time_secs;
    if rect.is_empty() || theme.scheme.is_high_contrast() || !theme.ambient_effects {
        return;
    }
    let drift = if animate && !theme.reduced_motion {
        1.0
    } else {
        0.0
    };
    let (primary_a, secondary_a, intensity, vignette) = if theme.scheme.is_light() {
        (0.075, 0.055, 0.45, 0.06)
    } else {
        (0.145, 0.105, 0.92, 0.34)
    };
    dl.volumetric_backdrop(
        rect,
        theme.palette.primary.with_alpha(primary_a),
        theme.palette.secondary.with_alpha(secondary_a),
        drift,
        intensity,
        vignette,
    );
}

/// Draws a themed spatial panel layered with an interactive pointer-reactive specular
/// spotlight and edge illumination (FX Mode 17).
pub fn draw_interactive_surface(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    radii: impl Into<CornerRadii>,
    pointer: vellum_core::Point,
    elevation: Elevation,
) {
    let cr: CornerRadii = radii.into();
    draw_panel_with_radii(dl, theme, rect, elevation, cr, None);
    if theme.ambient_effects && !theme.scheme.is_high_contrast() {
        let r = cr
            .top_left
            .max(cr.top_right)
            .max(cr.bottom_right)
            .max(cr.bottom_left)
            .clamp(0.0, rect.w.min(rect.h) * 0.5);
        dl.surface_spotlight(
            rect,
            pointer,
            r,
            theme.palette.primary_soft.with_alpha(if theme.scheme.is_light() {
                0.065
            } else {
                0.09
            }),
            theme.palette.primary_soft.with_alpha(if theme.scheme.is_light() {
                0.34
            } else {
                0.46
            }),
        );
    }
}

/// Draws an accessible keyboard focus outline around `rect` using `theme.palette.focus_ring`.
pub fn draw_focus_ring(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    radii: impl Into<CornerRadii>,
) {
    if rect.is_empty() {
        return;
    }
    let ring_color = theme.palette.focus_ring;
    if ring_color.a <= 0.001 {
        return;
    }
    let outset = 2.0;
    let ring_rect = rect.expand(outset);
    let base: CornerRadii = radii.into();
    let expanded_radii = CornerRadii::new(
        if base.top_left > 0.0 {
            base.top_left + outset
        } else {
            outset
        },
        if base.top_right > 0.0 {
            base.top_right + outset
        } else {
            outset
        },
        if base.bottom_right > 0.0 {
            base.bottom_right + outset
        } else {
            outset
        },
        if base.bottom_left > 0.0 {
            base.bottom_left + outset
        } else {
            outset
        },
    )
    .clamped_to(ring_rect.w, ring_rect.h);
    let border_w = if theme.scheme.is_high_contrast() {
        2.5
    } else {
        2.0
    };
    // Contrasting inner halo separates the focus stroke from both interior and adjacent surfaces.
    let halo_col = if theme.scheme.is_light() {
        theme.palette.card
    } else {
        theme.palette.canvas
    };
    let inner_halo_rect = rect.expand(1.0);
    let inner_halo_radii = CornerRadii::new(
        base.top_left + 1.0,
        base.top_right + 1.0,
        base.bottom_right + 1.0,
        base.bottom_left + 1.0,
    )
    .clamped_to(inner_halo_rect.w, inner_halo_rect.h);
    dl.rect_bordered(
        inner_halo_rect,
        inner_halo_radii,
        halo_col.with_alpha(0.0),
        1.0,
        halo_col.with_alpha(0.88),
    );
    // Match transparent fill RGB to ring_color RGB so SDF border blending has zero dark fringing.
    let clear_fill = ring_color.with_alpha(0.0);
    let (glow_color, glow_blur) = if theme.ambient_effects {
        (ring_color.mul_alpha(0.28), 6.0)
    } else {
        (Color::TRANSPARENT, 0.0)
    };
    dl.rect_shadow(
        ring_rect,
        expanded_radii,
        clear_fill,
        clear_fill,
        glow_color,
        0.0,
        0.0,
        glow_blur,
        0.0,
        0.0,
        0.0,
        border_w,
        ring_color,
        false,
    );
}

/// Semantic presence status indicator for avatars and device badges.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AvatarPresence {
    Online,
    Idle,
    Dnd,
    Offline,
    Custom(Color),
}

impl AvatarPresence {
    /// Resolves this presence state to its semantic color in `theme`.
    pub fn color(self, theme: &Theme) -> Color {
        match self {
            Self::Online => theme.palette.success,
            Self::Idle => theme.palette.warning,
            Self::Dnd => theme.palette.danger,
            Self::Offline => theme.palette.ink_dim,
            Self::Custom(c) => c,
        }
    }
}

/// Configuration for [`draw_avatar_ring`] and [`draw_avatar_with_devices`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AvatarRingConfig {
    /// Optional ambient halo color drawn behind the avatar expanded by 5dp (`rect.inset(-5.0)`).
    pub halo: Option<Color>,
    /// Optional bottom-right presence dot (`0.28 * w` clamped to `8..=12` dp with a 2dp cutout ring).
    pub presence: Option<AvatarPresence>,
    /// Cutout background color separating badges/stacks from the avatar (defaults to `theme.palette.pane`).
    pub cutout_bg: Option<Color>,
    /// Fallback circular fill drawn behind/when the avatar texture is absent (defaults to `theme.palette.elevated`).
    pub fallback_bg: Option<Color>,
    /// Optional rim border width in logical pixels.
    pub border_width: f32,
    /// Optional rim border color (defaults to `theme.palette.primary` when `border_width > 0.0`).
    pub border_color: Option<Color>,
}

impl AvatarRingConfig {
    pub fn with_presence(mut self, presence: AvatarPresence) -> Self {
        self.presence = Some(presence);
        self
    }

    pub fn with_halo(mut self, halo: Color) -> Self {
        self.halo = Some(halo);
        self
    }

    pub fn with_cutout_bg(mut self, cutout_bg: Color) -> Self {
        self.cutout_bg = Some(cutout_bg);
        self
    }

    pub fn with_fallback_bg(mut self, fallback_bg: Color) -> Self {
        self.fallback_bg = Some(fallback_bg);
        self
    }

    pub fn with_border(mut self, width: f32, color: Color) -> Self {
        self.border_width = width;
        self.border_color = Some(color);
        self
    }
}

/// Draws a circular avatar with optional `-5dp` ambient halo, themed fallback fill,
/// atlas cover-cropped image, rim border, and bottom-right presence dot (`0.28 * w` clamped `8..=12`
/// with a crisp `2dp` cutout ring).
pub fn draw_avatar_ring(
    dl: &mut DrawList,
    atlas: &TextureAtlas,
    theme: &Theme,
    image_key: Option<&str>,
    rect: Rect,
    config: &AvatarRingConfig,
) {
    if rect.is_empty() {
        return;
    }
    if let Some(h) = config.halo
        && h.a > 0.001
    {
        dl.ambient_pool(
            rect.inset(-5.0),
            h.with_alpha((h.a * 0.30).min(0.045)),
            0.25,
        );
    }

    let radius = rect.w.min(rect.h) * 0.5;
    let fallback = config.fallback_bg.unwrap_or(theme.palette.elevated);
    let has_image = image_key.is_some_and(|k| !k.is_empty() && atlas.get_named(k).is_some());
    if has_image {
        if let Some(key) = image_key {
            dl.image_cover(atlas, key, rect, radius, Color::WHITE, 1.0);
        }
    } else if fallback.a > 0.001 {
        let border_w = if theme.scheme.is_high_contrast() {
            theme.surfaces.z2_card.border_width.max(1.5)
        } else {
            theme.surfaces.z2_card.border_width
        };
        let border_col = if border_w > 0.0 {
            theme_hairline_color(theme)
        } else {
            Color::TRANSPARENT
        };
        dl.rect_bordered(rect, radius, fallback, border_w, border_col);
    }

    if config.border_width > 0.01 {
        let bc = config.border_color.unwrap_or(theme.palette.primary);
        dl.rect_bordered(rect, radius, bc.with_alpha(0.0), config.border_width, bc);
    }

    if let Some(presence) = config.presence {
        let dot_color = presence.color(theme);
        let cutout_bg = config.cutout_bg.unwrap_or(theme.palette.pane);
        let d = (rect.w * 0.28).clamp(8.0, 12.0);
        let dx = rect.x + rect.w - d + 1.0;
        let dy = rect.y + rect.h - d + 1.0;
        dl.round_rect(
            Rect::new(dx - 2.0, dy - 2.0, d + 4.0, d + 4.0),
            (d + 4.0) * 0.5,
            cutout_bg,
        );
        dl.round_rect(Rect::new(dx, dy, d, d), d * 0.5, dot_color);
    }
}

/// Counts non-empty avatar keys visible in a stack, capped at `min(max_count, MAX_AVATAR_STACK)`.
pub fn avatar_stack_visible_count(avatar_keys: &[&str], max_count: usize) -> usize {
    let cap = max_count.min(MAX_AVATAR_STACK);
    avatar_keys
        .iter()
        .filter(|k| !k.is_empty())
        .take(cap)
        .count()
}

/// Computes the exact horizontal advance step between overlapping avatars in a stack (`STEP_RATIO = 0.65`).
pub fn avatar_stack_step(diameter: f32) -> f32 {
    (diameter * AVATAR_STACK_STEP_RATIO * 2.0).round() * 0.5
}

/// Computes the exact horizontal width consumed by [`draw_avatar_stack`].
pub fn measure_avatar_stack_width(visible_count: usize, diameter: f32) -> f32 {
    if visible_count == 0 {
        return 0.0;
    }
    diameter + (visible_count - 1) as f32 * avatar_stack_step(diameter)
}

/// Draws up to `max_count` (capped at [`MAX_AVATAR_STACK`] = 3) overlapping circular avatars
/// left-to-right in visual order, painted right-to-left in Z-order with crescent cutout separation.
/// Returns the exact horizontal width consumed.
#[allow(clippy::too_many_arguments)]
pub fn draw_avatar_stack(
    dl: &mut DrawList,
    atlas: &TextureAtlas,
    theme: &Theme,
    avatar_keys: &[&str],
    max_count: usize,
    x: f32,
    y: f32,
    diameter: f32,
    cutout_w: f32,
    cutout_bg: Option<Color>,
) -> f32 {
    let fallback_tints = [
        theme.palette.primary.lerp(theme.palette.elevated, 0.55),
        theme.palette.secondary.lerp(theme.palette.elevated, 0.55),
        theme.palette.success.lerp(theme.palette.elevated, 0.55),
    ];
    draw_avatar_stack_with_fallback(
        dl,
        atlas,
        theme,
        avatar_keys,
        max_count,
        x,
        y,
        diameter,
        cutout_w,
        cutout_bg,
        Some(&fallback_tints),
    )
}

/// Like [`draw_avatar_stack`], with explicit control over unloaded-avatar placeholder fills:
/// pass `Some(tints)` to cycle placeholder colors when an avatar key is absent from `atlas`,
/// or `None` to leave unloaded avatar slots transparent (drawing only their cutout ring).
#[allow(clippy::too_many_arguments)]
pub fn draw_avatar_stack_with_fallback(
    dl: &mut DrawList,
    atlas: &TextureAtlas,
    theme: &Theme,
    avatar_keys: &[&str],
    max_count: usize,
    x: f32,
    y: f32,
    diameter: f32,
    cutout_w: f32,
    cutout_bg: Option<Color>,
    fallback_tints: Option<&[Color]>,
) -> f32 {
    let cap = max_count.min(MAX_AVATAR_STACK);
    let mut visible = [""; MAX_AVATAR_STACK];
    let mut n = 0usize;
    for &key in avatar_keys {
        if key.is_empty() {
            continue;
        }
        if n >= cap {
            break;
        }
        visible[n] = key;
        n += 1;
    }
    if n == 0 {
        return 0.0;
    }

    let cutout = cutout_bg.unwrap_or(theme.palette.pane);
    let step = avatar_stack_step(diameter);

    for idx in (0..n).rev() {
        let ax = x + idx as f32 * step;
        let av_rect = Rect::new(ax, y, diameter, diameter);
        // Carve a crisp crescent separation out of the avatar tucked behind on the right.
        if idx + 1 < n && cutout_w > 0.0 {
            let ring_r = av_rect.inset(-cutout_w);
            dl.round_rect(ring_r, ring_r.w * 0.5, cutout);
        }
        let fallback_bg = match fallback_tints {
            Some(tints) if !tints.is_empty() => Some(tints[idx % tints.len()]),
            _ => Some(Color::TRANSPARENT),
        };
        let cfg = AvatarRingConfig {
            cutout_bg: Some(cutout),
            fallback_bg,
            ..AvatarRingConfig::default()
        };
        draw_avatar_ring(dl, atlas, theme, Some(visible[idx]), av_rect, &cfg);
    }

    diameter + (n - 1) as f32 * step
}

/// Device form factors for multi-session presence badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeviceKind {
    Desktop,
    Mobile,
    Tablet,
    Web,
}

impl DeviceKind {
    const fn icon_id(self) -> IconId {
        match self {
            Self::Desktop => DEVICE_ICON_DESKTOP,
            Self::Tablet => DEVICE_ICON_TABLET,
            Self::Mobile => DEVICE_ICON_MOBILE,
            Self::Web => DEVICE_ICON_WEB,
        }
    }

    const fn width_ratio(self) -> f32 {
        match self {
            Self::Desktop => 0.92,
            Self::Tablet => 0.94,
            Self::Mobile => 0.64,
            Self::Web => 0.92,
        }
    }

    fn rasterize(self, size_px: u32) -> Vec<u8> {
        match self {
            Self::Desktop => rasterize_sdf(size_px, true, |x, y| {
                let outer = dist_round_rect_fill(x, y, 1.5, 2.5, 21.0, 13.3, 2.3);
                let inner = dist_round_rect_fill(x, y, 4.7, 5.5, 14.6, 7.3, 0.9);
                let frame = outer.max(-inner);
                let neck = dist_round_rect_fill(x, y, 9.8, 15.0, 4.4, 4.2, 0.6);
                let base = dist_round_rect_fill(x, y, 5.2, 18.6, 13.6, 3.0, 1.3);
                frame.min(neck).min(base)
            }),
            Self::Tablet => rasterize_sdf(size_px, true, |x, y| {
                let body = dist_round_rect_fill(x, y, 1.3, 3.4, 21.4, 17.2, 2.8);
                let screen = dist_round_rect_fill(x, y, 4.2, 6.1, 13.8, 11.8, 0.9);
                let home = dist_circle_fill(x, y, 20.3, 12.0, 0.95);
                body.max(-screen).max(-home)
            }),
            Self::Mobile => rasterize_sdf(size_px, true, |x, y| {
                let body = dist_round_rect_fill(x, y, 5.0, 1.4, 14.0, 21.2, 3.0);
                let screen = dist_round_rect_fill(x, y, 7.8, 4.4, 8.4, 12.6, 0.9);
                let home = dist_circle_fill(x, y, 12.0, 19.8, 0.95);
                body.max(-screen).max(-home)
            }),
            Self::Web => rasterize_sdf(size_px, false, |x, y| {
                let ring = dist_circle_ring(x, y, 12.0, 12.0, 8.8);
                let eq = dist_seg(x, y, 3.5, 12.0, 20.5, 12.0);
                let meridian = dist_seg(x, y, 12.0, 3.5, 12.0, 20.5);
                // Elliptical longitude arc approximation
                let ex = (x - 12.0) * 1.9;
                let ey = y - 12.0;
                let ell = (ex.hypot(ey) - 8.8).abs() * 0.55;
                ring.min(eq).min(meridian).min(ell)
            }),
        }
    }
}

/// Draws a single anti-aliased SDF device icon silhouette cached inside `atlas`.
pub fn draw_device_icon(
    dl: &mut DrawList,
    atlas: &mut TextureAtlas,
    kind: DeviceKind,
    rect: Rect,
    color: Color,
) {
    if rect.is_empty() || color.a <= 0.001 {
        return;
    }
    let size_px = (rect.w.max(rect.h) * dl.scale_factor)
        .round()
        .clamp(8.0, 128.0) as u32;
    let id = kind.icon_id();
    let entry = match atlas.get_icon(id, size_px) {
        Some(e) => e,
        None => {
            let mask = kind.rasterize(size_px);
            match atlas.insert_icon_alpha(id, size_px, &mask) {
                Some(e) => e,
                None => return,
            }
        }
    };
    dl.atlas_quad(rect, entry, color, 0.0, true, 1.0);
}

/// Computes the exact horizontal width consumed by [`draw_device_status_icons`].
pub fn device_status_icons_width(devices: &[DeviceKind], icon_h: f32, has_cutout: bool) -> f32 {
    if devices.is_empty() {
        return 0.0;
    }
    let gap = (icon_h * 0.16).max(1.3);
    let pad_x = if has_cutout {
        (icon_h * 0.18).clamp(1.5, 2.0)
    } else {
        0.0
    };
    let slots_w: f32 = devices.iter().map(|d| icon_h * d.width_ratio()).sum();
    pad_x * 2.0 + slots_w + gap * (devices.len().saturating_sub(1) as f32)
}

/// Draws colored device-status icons side-by-side inside an optional unified rounded cutout pill.
/// Returns the total horizontal width consumed.
#[allow(clippy::too_many_arguments)]
pub fn draw_device_status_icons(
    dl: &mut DrawList,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    x: f32,
    y: f32,
    icon_h: f32,
    devices: &[(DeviceKind, AvatarPresence)],
    cutout_bg: Option<Color>,
) -> f32 {
    if devices.is_empty() || icon_h <= 0.0 {
        return 0.0;
    }
    let gap = (icon_h * 0.16).max(1.3);
    let pad_x = if cutout_bg.is_some() {
        (icon_h * 0.18).clamp(1.5, 2.0)
    } else {
        0.0
    };
    let pad_y = if cutout_bg.is_some() {
        (icon_h * 0.15).clamp(1.2, 1.7)
    } else {
        0.0
    };
    let slots_w: f32 = devices.iter().map(|(d, _)| icon_h * d.width_ratio()).sum();
    let total_w = pad_x * 2.0 + slots_w + gap * (devices.len().saturating_sub(1) as f32);

    if let Some(bg) = cutout_bg {
        let pill_h = icon_h + pad_y * 2.0;
        let r = (pill_h * 0.36).clamp(3.2, 5.2);
        dl.round_rect(Rect::new(x, y - pad_y, total_w, pill_h), r, bg);
    }

    let mut cx = x + pad_x;
    for &(kind, presence) in devices {
        let slot_w = icon_h * kind.width_ratio();
        let icon_rect = Rect::new(cx + (slot_w - icon_h) * 0.5, y, icon_h, icon_h);
        draw_device_icon(dl, atlas, kind, icon_rect, presence.color(theme));
        cx += slot_w + gap;
    }

    total_w
}

/// Draws a circular avatar with separate themed device status badges at its bottom-right
/// (Desktop / Mobile / Web) and top-right (Tablet) corners, each framed by a crisp cutout pill.
#[allow(clippy::too_many_arguments)]
pub fn draw_avatar_with_devices(
    dl: &mut DrawList,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    image_key: Option<&str>,
    rect: Rect,
    config: &AvatarRingConfig,
    devices: &[(DeviceKind, AvatarPresence)],
) {
    if rect.is_empty() {
        return;
    }
    let cutout_bg = config.cutout_bg.unwrap_or(theme.palette.pane);
    let ring_cfg = AvatarRingConfig {
        presence: None,
        cutout_bg: Some(cutout_bg),
        ..*config
    };
    draw_avatar_ring(dl, atlas, theme, image_key, rect, &ring_cfg);

    let icon_h = (rect.w * 0.35).clamp(9.5, 13.5);
    let pad = 1.8;
    let r = 3.6;
    let gap = (icon_h * 0.14).max(1.5);

    let mut bottom_devices = Vec::new();
    let mut tablet_device: Option<AvatarPresence> = None;
    for &(kind, presence) in devices {
        if kind == DeviceKind::Tablet && tablet_device.is_none() {
            tablet_device = Some(presence);
        } else {
            bottom_devices.push((kind, presence));
        }
    }

    if !bottom_devices.is_empty() {
        let pair_y = rect.y + rect.h - (icon_h * 0.86);
        let mut cursor_x = rect.x + rect.w - (icon_h * 1.45) + pad;
        for (kind, presence) in bottom_devices {
            let slot_w = match kind {
                DeviceKind::Desktop => icon_h * 1.05,
                DeviceKind::Mobile => icon_h * 0.78,
                DeviceKind::Web => icon_h * 1.0,
                DeviceKind::Tablet => icon_h * 1.05,
            };
            dl.round_rect(
                Rect::new(
                    cursor_x - pad,
                    pair_y - pad,
                    slot_w + pad * 2.0,
                    icon_h + pad * 2.0,
                ),
                r,
                cutout_bg,
            );
            draw_device_icon(
                dl,
                atlas,
                kind,
                Rect::new(cursor_x + (slot_w - icon_h) * 0.5, pair_y, icon_h, icon_h),
                presence.color(theme),
            );
            cursor_x += slot_w + pad * 2.0 + gap;
        }
    }

    if let Some(tab_presence) = tablet_device {
        let tab_w = icon_h * 1.05;
        let tab_x = rect.x + rect.w - (tab_w * 0.62);
        let tab_y = rect.y - (icon_h * 0.10);
        dl.round_rect(
            Rect::new(
                tab_x - pad,
                tab_y - pad,
                tab_w + pad * 2.0,
                icon_h + pad * 2.0,
            ),
            r,
            cutout_bg,
        );
        draw_device_icon(
            dl,
            atlas,
            DeviceKind::Tablet,
            Rect::new(tab_x + (tab_w - icon_h) * 0.5, tab_y, icon_h, icon_h),
            tab_presence.color(theme),
        );
    }
}
