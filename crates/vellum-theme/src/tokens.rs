//! Theme token data structures, elevation surfaces, density/typography/motion scales,
//! and smooth `Theme::lerp` interpolation.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use vellum_core::{Color, ColorScheme};

#[inline]
fn lerpf(a: f32, b: f32, t: f32) -> f32 {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    a + (b - a) * t
}

/// 5-tier spatial Z-elevation hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Elevation {
    /// Outer backdrop canvas.
    Z0Canvas,
    /// Recessed sunken content well with soft inner shadow.
    Z0Well,
    /// Primary navigation / inspector side panes.
    Z1Pane,
    /// Cards, docks, list tiles, and content blocks.
    Z2Card,
    /// Elevated modals, menus, popovers, and floating toolbars.
    Z3Elevated,
}

/// Complete visual specification for a rendered surface (gradient fill, shadow, top sheen, border).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SurfaceStyle {
    pub top: Color,
    pub bottom: Color,
    pub shadow_color: Color,
    pub shadow_offset: [f32; 2],
    pub shadow_blur: f32,
    pub sheen_alpha: f32,
    pub border_width: f32,
    pub border_color: Color,
}

impl SurfaceStyle {
    pub const fn flat(color: Color) -> Self {
        Self {
            top: color,
            bottom: color,
            shadow_color: Color::TRANSPARENT,
            shadow_offset: [0.0, 0.0],
            shadow_blur: 0.0,
            sheen_alpha: 0.0,
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        }
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        Self {
            top: self.top.lerp(other.top, t),
            bottom: self.bottom.lerp(other.bottom, t),
            shadow_color: self.shadow_color.lerp(other.shadow_color, t),
            shadow_offset: [
                lerpf(self.shadow_offset[0], other.shadow_offset[0], t),
                lerpf(self.shadow_offset[1], other.shadow_offset[1], t),
            ],
            shadow_blur: lerpf(self.shadow_blur, other.shadow_blur, t),
            sheen_alpha: lerpf(self.sheen_alpha, other.sheen_alpha, t),
            border_width: lerpf(self.border_width, other.border_width, t),
            border_color: self.border_color.lerp(other.border_color, t),
        }
    }

    pub fn lerp_oklch(&self, other: &Self, t: f32) -> Self {
        Self {
            top: self.top.lerp_oklch(other.top, t),
            bottom: self.bottom.lerp_oklch(other.bottom, t),
            shadow_color: self.shadow_color.lerp_oklch(other.shadow_color, t),
            shadow_offset: [
                lerpf(self.shadow_offset[0], other.shadow_offset[0], t),
                lerpf(self.shadow_offset[1], other.shadow_offset[1], t),
            ],
            shadow_blur: lerpf(self.shadow_blur, other.shadow_blur, t),
            sheen_alpha: lerpf(self.sheen_alpha, other.sheen_alpha, t),
            border_width: lerpf(self.border_width, other.border_width, t),
            border_color: self.border_color.lerp_oklch(other.border_color, t),
        }
    }
}

/// Semantic color palette with arbitrary app-defined `custom_colors` extensions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SemanticPalette {
    pub canvas: Color,
    pub well: Color,
    pub pane: Color,
    pub card: Color,
    pub elevated: Color,

    pub primary: Color,
    pub primary_deep: Color,
    pub primary_soft: Color,
    pub secondary: Color,
    pub secondary_deep: Color,

    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub danger_surface: Color,
    pub info: Color,

    pub ink: Color,
    pub ink_strong: Color,
    pub ink_muted: Color,
    pub ink_dim: Color,
    pub ink_on_primary: Color,

    pub shadow_deep: Color,
    pub shadow_soft: Color,
    pub glow_primary: Color,
    pub glow_secondary: Color,
    pub selection: Color,
    pub focus_ring: Color,

    #[serde(default)]
    pub custom_colors: BTreeMap<String, Color>,
}

impl SemanticPalette {
    /// Looks up an app-registered semantic extension color, falling back to `fallback` if absent.
    pub fn custom_color(&self, key: &str, fallback: Color) -> Color {
        self.custom_colors.get(key).copied().unwrap_or(fallback)
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let mut custom_colors = BTreeMap::new();
        for (k, &a) in &self.custom_colors {
            let b = other.custom_colors.get(k).copied().unwrap_or(a);
            custom_colors.insert(k.clone(), a.lerp(b, t));
        }
        for (k, &b) in &other.custom_colors {
            custom_colors.entry(k.clone()).or_insert_with(|| b);
        }

        Self {
            canvas: self.canvas.lerp(other.canvas, t),
            well: self.well.lerp(other.well, t),
            pane: self.pane.lerp(other.pane, t),
            card: self.card.lerp(other.card, t),
            elevated: self.elevated.lerp(other.elevated, t),

            primary: self.primary.lerp(other.primary, t),
            primary_deep: self.primary_deep.lerp(other.primary_deep, t),
            primary_soft: self.primary_soft.lerp(other.primary_soft, t),
            secondary: self.secondary.lerp(other.secondary, t),
            secondary_deep: self.secondary_deep.lerp(other.secondary_deep, t),

            success: self.success.lerp(other.success, t),
            warning: self.warning.lerp(other.warning, t),
            danger: self.danger.lerp(other.danger, t),
            danger_surface: self.danger_surface.lerp(other.danger_surface, t),
            info: self.info.lerp(other.info, t),

            ink: self.ink.lerp(other.ink, t),
            ink_strong: self.ink_strong.lerp(other.ink_strong, t),
            ink_muted: self.ink_muted.lerp(other.ink_muted, t),
            ink_dim: self.ink_dim.lerp(other.ink_dim, t),
            ink_on_primary: self.ink_on_primary.lerp(other.ink_on_primary, t),

            shadow_deep: self.shadow_deep.lerp(other.shadow_deep, t),
            shadow_soft: self.shadow_soft.lerp(other.shadow_soft, t),
            glow_primary: self.glow_primary.lerp(other.glow_primary, t),
            glow_secondary: self.glow_secondary.lerp(other.glow_secondary, t),
            selection: self.selection.lerp(other.selection, t),
            focus_ring: self.focus_ring.lerp(other.focus_ring, t),

            custom_colors,
        }
    }

    pub fn lerp_oklch(&self, other: &Self, t: f32) -> Self {
        let mut custom_colors = BTreeMap::new();
        for (k, &a) in &self.custom_colors {
            let b = other.custom_colors.get(k).copied().unwrap_or(a);
            custom_colors.insert(k.clone(), a.lerp_oklch(b, t));
        }
        for (k, &b) in &other.custom_colors {
            custom_colors.entry(k.clone()).or_insert_with(|| b);
        }

        Self {
            canvas: self.canvas.lerp_oklch(other.canvas, t),
            well: self.well.lerp_oklch(other.well, t),
            pane: self.pane.lerp_oklch(other.pane, t),
            card: self.card.lerp_oklch(other.card, t),
            elevated: self.elevated.lerp_oklch(other.elevated, t),

            primary: self.primary.lerp_oklch(other.primary, t),
            primary_deep: self.primary_deep.lerp_oklch(other.primary_deep, t),
            primary_soft: self.primary_soft.lerp_oklch(other.primary_soft, t),
            secondary: self.secondary.lerp_oklch(other.secondary, t),
            secondary_deep: self.secondary_deep.lerp_oklch(other.secondary_deep, t),

            success: self.success.lerp_oklch(other.success, t),
            warning: self.warning.lerp_oklch(other.warning, t),
            danger: self.danger.lerp_oklch(other.danger, t),
            danger_surface: self.danger_surface.lerp_oklch(other.danger_surface, t),
            info: self.info.lerp_oklch(other.info, t),

            ink: self.ink.lerp_oklch(other.ink, t),
            ink_strong: self.ink_strong.lerp_oklch(other.ink_strong, t),
            ink_muted: self.ink_muted.lerp_oklch(other.ink_muted, t),
            ink_dim: self.ink_dim.lerp_oklch(other.ink_dim, t),
            ink_on_primary: self.ink_on_primary.lerp_oklch(other.ink_on_primary, t),

            shadow_deep: self.shadow_deep.lerp_oklch(other.shadow_deep, t),
            shadow_soft: self.shadow_soft.lerp_oklch(other.shadow_soft, t),
            glow_primary: self.glow_primary.lerp_oklch(other.glow_primary, t),
            glow_secondary: self.glow_secondary.lerp_oklch(other.glow_secondary, t),
            selection: self.selection.lerp_oklch(other.selection, t),
            focus_ring: self.focus_ring.lerp_oklch(other.focus_ring, t),

            custom_colors,
        }
    }
}

/// Complete surface styling table across all 5 `Elevation` tiers and interactive widget surfaces,
/// eliminating hardcoded hex colors inside widgets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SurfaceTokens {
    pub z0_canvas: SurfaceStyle,
    pub z0_well: SurfaceStyle,
    pub z1_pane: SurfaceStyle,
    pub z2_card: SurfaceStyle,
    pub z3_elevated: SurfaceStyle,

    pub button: SurfaceStyle,
    pub button_hover: SurfaceStyle,
    pub button_primary: SurfaceStyle,
    pub control: SurfaceStyle,
    pub pill: SurfaceStyle,
    pub input: SurfaceStyle,
    pub overlay: SurfaceStyle,
    pub tooltip: SurfaceStyle,
    pub toast: SurfaceStyle,
    pub scrollbar_track: SurfaceStyle,
    pub scrollbar_thumb: SurfaceStyle,
    pub scrollbar_thumb_hover: SurfaceStyle,
}

impl SurfaceTokens {
    pub fn for_elevation(&self, elev: Elevation) -> &SurfaceStyle {
        match elev {
            Elevation::Z0Canvas => &self.z0_canvas,
            Elevation::Z0Well => &self.z0_well,
            Elevation::Z1Pane => &self.z1_pane,
            Elevation::Z2Card => &self.z2_card,
            Elevation::Z3Elevated => &self.z3_elevated,
        }
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        Self {
            z0_canvas: self.z0_canvas.lerp(&other.z0_canvas, t),
            z0_well: self.z0_well.lerp(&other.z0_well, t),
            z1_pane: self.z1_pane.lerp(&other.z1_pane, t),
            z2_card: self.z2_card.lerp(&other.z2_card, t),
            z3_elevated: self.z3_elevated.lerp(&other.z3_elevated, t),
            button: self.button.lerp(&other.button, t),
            button_hover: self.button_hover.lerp(&other.button_hover, t),
            button_primary: self.button_primary.lerp(&other.button_primary, t),
            control: self.control.lerp(&other.control, t),
            pill: self.pill.lerp(&other.pill, t),
            input: self.input.lerp(&other.input, t),
            overlay: self.overlay.lerp(&other.overlay, t),
            tooltip: self.tooltip.lerp(&other.tooltip, t),
            toast: self.toast.lerp(&other.toast, t),
            scrollbar_track: self.scrollbar_track.lerp(&other.scrollbar_track, t),
            scrollbar_thumb: self.scrollbar_thumb.lerp(&other.scrollbar_thumb, t),
            scrollbar_thumb_hover: self
                .scrollbar_thumb_hover
                .lerp(&other.scrollbar_thumb_hover, t),
        }
    }

    pub fn lerp_oklch(&self, other: &Self, t: f32) -> Self {
        Self {
            z0_canvas: self.z0_canvas.lerp_oklch(&other.z0_canvas, t),
            z0_well: self.z0_well.lerp_oklch(&other.z0_well, t),
            z1_pane: self.z1_pane.lerp_oklch(&other.z1_pane, t),
            z2_card: self.z2_card.lerp_oklch(&other.z2_card, t),
            z3_elevated: self.z3_elevated.lerp_oklch(&other.z3_elevated, t),
            button: self.button.lerp_oklch(&other.button, t),
            button_hover: self.button_hover.lerp_oklch(&other.button_hover, t),
            button_primary: self.button_primary.lerp_oklch(&other.button_primary, t),
            control: self.control.lerp_oklch(&other.control, t),
            pill: self.pill.lerp_oklch(&other.pill, t),
            input: self.input.lerp_oklch(&other.input, t),
            overlay: self.overlay.lerp_oklch(&other.overlay, t),
            tooltip: self.tooltip.lerp_oklch(&other.tooltip, t),
            toast: self.toast.lerp_oklch(&other.toast, t),
            scrollbar_track: self.scrollbar_track.lerp_oklch(&other.scrollbar_track, t),
            scrollbar_thumb: self.scrollbar_thumb.lerp_oklch(&other.scrollbar_thumb, t),
            scrollbar_thumb_hover: self
                .scrollbar_thumb_hover
                .lerp_oklch(&other.scrollbar_thumb_hover, t),
        }
    }
}

/// Logical-pixel corner radius tokens.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RadiiTokens {
    pub panel: f32,
    pub card: f32,
    pub well: f32,
    pub pill: f32,
    pub control: f32,
    pub button: f32,
    pub input: f32,
    pub badge: f32,
    pub modal: f32,
    pub menu: f32,
    pub tooltip: f32,
}

impl RadiiTokens {
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        Self {
            panel: lerpf(self.panel, other.panel, t),
            card: lerpf(self.card, other.card, t),
            well: lerpf(self.well, other.well, t),
            pill: lerpf(self.pill, other.pill, t),
            control: lerpf(self.control, other.control, t),
            button: lerpf(self.button, other.button, t),
            input: lerpf(self.input, other.input, t),
            badge: lerpf(self.badge, other.badge, t),
            modal: lerpf(self.modal, other.modal, t),
            menu: lerpf(self.menu, other.menu, t),
            tooltip: lerpf(self.tooltip, other.tooltip, t),
        }
    }
}

/// UI spacing density mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Density {
    Compact,
    #[default]
    Comfortable,
    Spacious,
}

impl Density {
    pub const fn multiplier(self) -> f32 {
        match self {
            Self::Compact => 0.75,
            Self::Comfortable => 1.0,
            Self::Spacious => 1.25,
        }
    }

    pub fn scale(self, value: f32) -> f32 {
        value * self.multiplier()
    }
}

/// Logical-pixel spacing scale and layout rhythm tokens.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpacingTokens {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    pub xxl: f32,
    pub pane_padding: f32,
    pub pane_gap: f32,
    pub card_padding: f32,
    pub row_gap: f32,
    pub row_gap_compact: f32,
    pub control_pad_x: f32,
    pub control_pad_y: f32,
}

impl SpacingTokens {
    pub fn scaled(&self, base: f32, density: Density) -> f32 {
        density.scale(base)
    }

    pub fn row_gap_for(&self, density: Density) -> f32 {
        match density {
            Density::Compact => self.row_gap_compact,
            Density::Comfortable => self.row_gap,
            Density::Spacious => (self.row_gap * 1.35).round(),
        }
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        Self {
            xs: lerpf(self.xs, other.xs, t),
            sm: lerpf(self.sm, other.sm, t),
            md: lerpf(self.md, other.md, t),
            lg: lerpf(self.lg, other.lg, t),
            xl: lerpf(self.xl, other.xl, t),
            xxl: lerpf(self.xxl, other.xxl, t),
            pane_padding: lerpf(self.pane_padding, other.pane_padding, t),
            pane_gap: lerpf(self.pane_gap, other.pane_gap, t),
            card_padding: lerpf(self.card_padding, other.card_padding, t),
            row_gap: lerpf(self.row_gap, other.row_gap, t),
            row_gap_compact: lerpf(self.row_gap_compact, other.row_gap_compact, t),
            control_pad_x: lerpf(self.control_pad_x, other.control_pad_x, t),
            control_pad_y: lerpf(self.control_pad_y, other.control_pad_y, t),
        }
    }
}

/// Type scale tokens in logical pixels and unitless line-height ratios.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TypographyTokens {
    pub display: f32,
    pub h1: f32,
    pub h2: f32,
    pub h3: f32,
    pub body: f32,
    pub body_sm: f32,
    pub caption: f32,
    pub micro: f32,
    pub mono: f32,
    pub line_height_tight: f32,
    pub line_height_body: f32,
    pub line_height_relaxed: f32,
    pub line_height_mono: f32,
}

impl TypographyTokens {
    pub fn scaled(&self, base: f32, font_scale: f32) -> f32 {
        base * font_scale.clamp(0.75, 2.0)
    }

    pub fn line_height_px(&self, font_size: f32, ratio: f32, font_scale: f32) -> f32 {
        self.scaled(font_size, font_scale) * ratio
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        Self {
            display: lerpf(self.display, other.display, t),
            h1: lerpf(self.h1, other.h1, t),
            h2: lerpf(self.h2, other.h2, t),
            h3: lerpf(self.h3, other.h3, t),
            body: lerpf(self.body, other.body, t),
            body_sm: lerpf(self.body_sm, other.body_sm, t),
            caption: lerpf(self.caption, other.caption, t),
            micro: lerpf(self.micro, other.micro, t),
            mono: lerpf(self.mono, other.mono, t),
            line_height_tight: lerpf(self.line_height_tight, other.line_height_tight, t),
            line_height_body: lerpf(self.line_height_body, other.line_height_body, t),
            line_height_relaxed: lerpf(self.line_height_relaxed, other.line_height_relaxed, t),
            line_height_mono: lerpf(self.line_height_mono, other.line_height_mono, t),
        }
    }
}

/// Damped harmonic spring parameters (`stiffness`, `damping`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpringParams {
    pub stiffness: f32,
    pub damping: f32,
}

impl SpringParams {
    pub const fn new(stiffness: f32, damping: f32) -> Self {
        Self { stiffness, damping }
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        Self {
            stiffness: lerpf(self.stiffness, other.stiffness, t),
            damping: lerpf(self.damping, other.damping, t),
        }
    }
}

/// Coarse user-selectable motion intensity level for scaling [`MotionTokens`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MotionIntensity {
    /// Full expressive spring motion with overshoot, staggers, and micro-particles.
    #[default]
    Full,
    /// Snappy, critically-damped motion without overshoot wobble or particles.
    Gentle,
    /// Reduced-motion accessibility mode: snap transitions immediately with zero idle ticks.
    Reduced,
}

impl MotionIntensity {
    #[inline]
    pub const fn is_reduced(self) -> bool {
        matches!(self, Self::Reduced)
    }

    #[inline]
    pub const fn overshoot_scale(self) -> f32 {
        match self {
            Self::Full => 1.0,
            Self::Gentle => 0.25,
            Self::Reduced => 0.0,
        }
    }

    #[inline]
    pub const fn stagger_scale(self) -> f32 {
        match self {
            Self::Full => 1.0,
            Self::Gentle => 0.55,
            Self::Reduced => 0.0,
        }
    }

    #[inline]
    pub const fn particles_enabled(self) -> bool {
        matches!(self, Self::Full)
    }
}

/// Spring motion presets for tactile UI choreography.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MotionTokens {
    pub snappy: SpringParams,
    pub gentle: SpringParams,
    pub bouncy: SpringParams,
    pub modal: SpringParams,
    pub scroll: SpringParams,
}

impl Default for MotionTokens {
    fn default() -> Self {
        Self {
            snappy: SpringParams::new(420.0, 32.0),
            gentle: SpringParams::new(220.0, 24.0),
            bouncy: SpringParams::new(320.0, 18.0),
            modal: SpringParams::new(380.0, 30.0),
            scroll: SpringParams::new(260.0, 28.0),
        }
    }
}

impl MotionTokens {
    /// Returns default motion tokens calibrated for `intensity`.
    pub fn for_intensity(intensity: MotionIntensity) -> Self {
        Self::default().scaled_for(intensity)
    }

    /// Scales these motion tokens cleanly for `intensity` (`Full` keeps balanced/lively springs,
    /// `Gentle` increases damping to suppress wobble, `Reduced` maximizes stiffness for instant settle).
    pub fn scaled_for(&self, intensity: MotionIntensity) -> Self {
        let scale = |p: SpringParams, ks: f32, ds: f32| {
            SpringParams::new(p.stiffness * ks, p.damping * ds)
        };
        match intensity {
            MotionIntensity::Full => *self,
            MotionIntensity::Gentle => Self {
                snappy: scale(self.snappy, 1.12, 1.18),
                gentle: scale(self.gentle, 1.12, 1.16),
                bouncy: scale(self.bouncy, 1.18, 1.45),
                modal: scale(self.modal, 1.12, 1.22),
                scroll: scale(self.scroll, 1.08, 1.14),
            },
            MotionIntensity::Reduced => Self {
                snappy: scale(self.snappy, 2.0, 2.0),
                gentle: scale(self.gentle, 2.0, 2.0),
                bouncy: scale(self.bouncy, 2.0, 2.5),
                modal: scale(self.modal, 2.0, 2.0),
                scroll: scale(self.scroll, 2.0, 2.0),
            },
        }
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        Self {
            snappy: self.snappy.lerp(&other.snappy, t),
            gentle: self.gentle.lerp(&other.gentle, t),
            bouncy: self.bouncy.lerp(&other.bouncy, t),
            modal: self.modal.lerp(&other.modal, t),
            scroll: self.scroll.lerp(&other.scroll, t),
        }
    }
}

/// Complete, JSON-serializable, smoothly interpolatable Vellum UI theme.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub scheme: ColorScheme,
    pub palette: SemanticPalette,
    pub surfaces: SurfaceTokens,
    pub radii: RadiiTokens,
    pub spacing: SpacingTokens,
    pub typography: TypographyTokens,
    pub motion: MotionTokens,
    pub density: Density,
    pub font_scale: f32,
    pub reduced_motion: bool,
    pub ambient_effects: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Self::jarvis_overdrive()
    }
}

impl Theme {
    /// Returns the built-in preset matching an OS `ColorScheme`.
    pub fn for_scheme(scheme: ColorScheme) -> Self {
        match scheme {
            ColorScheme::Dark => Self::jarvis_overdrive(),
            ColorScheme::Light => Self::daylight_paper(),
            ColorScheme::HighContrast => Self::high_contrast(),
        }
    }

    pub fn surface_for(&self, elev: Elevation) -> &SurfaceStyle {
        self.surfaces.for_elevation(elev)
    }

    pub fn surface_color(&self, elev: Elevation) -> Color {
        match elev {
            Elevation::Z0Canvas => self.palette.canvas,
            Elevation::Z0Well => self.palette.well,
            Elevation::Z1Pane => self.palette.pane,
            Elevation::Z2Card => self.palette.card,
            Elevation::Z3Elevated => self.palette.elevated,
        }
    }

    pub fn surface_gradient(&self, elev: Elevation) -> (Color, Color) {
        let s = self.surface_for(elev);
        (s.top, s.bottom)
    }

    /// Scales a base logical font size by `self.font_scale`.
    pub fn sp(&self, base: f32) -> f32 {
        self.typography.scaled(base, self.font_scale)
    }

    /// Returns the effective vertical row gap for the current `Density`.
    pub fn row_gap(&self) -> f32 {
        self.spacing.row_gap_for(self.density)
    }

    /// Ensures `fg` achieves at least `min_ratio` WCAG contrast against `bg` (automatically
    /// raised to `7.0:1` when `self.scheme` is `HighContrast`).
    pub fn ensure_contrast(&self, fg: Color, bg: Color, min_ratio: f32) -> Color {
        let ratio = if self.scheme.is_high_contrast() {
            min_ratio.max(7.0)
        } else {
            min_ratio
        };
        fg.ensure_contrast(bg, ratio)
    }

    /// Returns a muted foreground ink guaranteed readable on `bg` (`>= 4.5:1`, or `7.0:1` AAA on
    /// `HighContrast`).
    pub fn readable_muted(&self, bg: Color) -> Color {
        self.ensure_contrast(self.palette.ink_muted, bg, 4.5)
    }

    /// Returns an accent foreground color guaranteed readable on `bg` (`>= 4.5:1`, or `7.0:1` AAA
    /// on `HighContrast`) while preserving accent hue via OKLCH lightness adjustment.
    pub fn readable_accent(&self, accent: Color, bg: Color) -> Color {
        self.ensure_contrast(accent, bg, 4.5)
    }

    /// Perceptually smooth OKLCH theme interpolation between `self` and `other`.
    pub fn lerp_oklch(&self, other: &Self, t: f32) -> Self {
        let k = t.clamp(0.0, 1.0);
        let pick_other = k >= 0.5;
        Self {
            name: if pick_other {
                other.name.clone()
            } else {
                self.name.clone()
            },
            scheme: if pick_other { other.scheme } else { self.scheme },
            palette: self.palette.lerp_oklch(&other.palette, k),
            surfaces: self.surfaces.lerp_oklch(&other.surfaces, k),
            radii: self.radii.lerp(&other.radii, k),
            spacing: self.spacing.lerp(&other.spacing, k),
            typography: self.typography.lerp(&other.typography, k),
            motion: self.motion.lerp(&other.motion, k),
            density: if pick_other {
                other.density
            } else {
                self.density
            },
            font_scale: lerpf(self.font_scale, other.font_scale, k),
            reduced_motion: if pick_other {
                other.reduced_motion
            } else {
                self.reduced_motion
            },
            ambient_effects: if pick_other {
                other.ambient_effects
            } else {
                self.ambient_effects
            },
        }
    }

    /// Smoothly interpolates every continuous visual token between `self` and `other`
    /// for live theme transitions (e.g. animated dark <-> light switching).
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let k = t.clamp(0.0, 1.0);
        let pick_other = k >= 0.5;
        Self {
            name: if pick_other {
                other.name.clone()
            } else {
                self.name.clone()
            },
            scheme: if pick_other { other.scheme } else { self.scheme },
            palette: self.palette.lerp(&other.palette, k),
            surfaces: self.surfaces.lerp(&other.surfaces, k),
            radii: self.radii.lerp(&other.radii, k),
            spacing: self.spacing.lerp(&other.spacing, k),
            typography: self.typography.lerp(&other.typography, k),
            motion: self.motion.lerp(&other.motion, k),
            density: if pick_other {
                other.density
            } else {
                self.density
            },
            font_scale: lerpf(self.font_scale, other.font_scale, k),
            reduced_motion: if pick_other {
                other.reduced_motion
            } else {
                self.reduced_motion
            },
            ambient_effects: if pick_other {
                other.ambient_effects
            } else {
                self.ambient_effects
            },
        }
    }
}
