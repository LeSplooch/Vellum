//! Eight built-in curated theme presets:
//! - `Theme::jarvis_overdrive()` (`Theme::default()`): Space-JARVIS MK-IV Overdrive Crimson tactical HUD.
//! - `Theme::jarvis_calm()`: Space-JARVIS MK-IV Calm Jarvis Ice tactical HUD.
//! - `Theme::jarvis_ai_active()`: Space-JARVIS MK-IV Cyber Violet tactical HUD.
//! - `Theme::jarvis_elevated()`: Space-JARVIS MK-IV Solar Amber tactical HUD.
//! - `Theme::velvet_dark()`: Exact 1:1 token match for Velvet Spatial Depth.
//! - `Theme::daylight_paper()`: Crisp warm light parchment theme (WCAG AA+).
//! - `Theme::obsidian_studio()`: Neutral pro-tool/DAW dark charcoal theme with crisp hairlines.
//! - `Theme::high_contrast()`: WCAG AAA accessible high-contrast theme (>= 7.0:1).

use std::collections::BTreeMap;

use vellum_core::{Color, ColorScheme};

use crate::tokens::{
    Density, MotionTokens, RadiiTokens, SemanticPalette, SpacingTokens, SurfaceStyle,
    SurfaceTokens, Theme, TypographyTokens,
};

fn default_typography() -> TypographyTokens {
    TypographyTokens {
        display: 32.0,
        h1: 23.0,
        h2: 18.5,
        h3: 15.0,
        body: 14.0,
        body_sm: 12.5,
        caption: 11.5,
        micro: 10.5,
        mono: 12.5,
        line_height_tight: 1.18,
        line_height_body: 1.46,
        line_height_relaxed: 1.56,
        line_height_mono: 1.38,
    }
}

fn default_spacing() -> SpacingTokens {
    SpacingTokens {
        xs: 4.0,
        sm: 8.0,
        md: 12.0,
        lg: 16.0,
        xl: 24.0,
        xxl: 32.0,
        pane_padding: 16.0,
        pane_gap: 16.0,
        card_padding: 14.0,
        row_gap: 13.0,
        row_gap_compact: 7.0,
        control_pad_x: 12.0,
        control_pad_y: 8.0,
    }
}

impl Theme {
    /// Velvet Spatial Depth dark theme: matte dark-violet 5-tier Z-elevation surfaces
    /// with warm candlelight gold, soft lavender, sage mint, and blush rose ambient accents.
    pub fn velvet_dark() -> Self {
        let mut custom_colors = BTreeMap::new();
        custom_colors.insert("surface_card_alt".into(), Color::from_hex(0x231D38));
        custom_colors.insert("surface_input".into(), Color::from_hex(0x26203E));
        custom_colors.insert("surface_warm".into(), Color::from_hex(0x362926));
        custom_colors.insert("surface_cool".into(), Color::from_hex(0x1D2B32));
        custom_colors.insert("surface_card_alt_top".into(), Color::from_hex(0x27203F));
        custom_colors.insert("surface_card_alt_bot".into(), Color::from_hex(0x1F1A34));
        custom_colors.insert("surface_warm_top".into(), Color::from_hex(0x3D2E29));
        custom_colors.insert("surface_warm_bot".into(), Color::from_hex(0x2F2322));
        custom_colors.insert("glow_success".into(), Color::from_hex_a(0x9FF0D1, 0.14));

        let palette = SemanticPalette {
            canvas: Color::from_hex(0x0C0A14),
            well: Color::from_hex(0x120E1F),
            pane: Color::from_hex(0x171326),
            card: Color::from_hex(0x221C38),
            elevated: Color::from_hex(0x292140),

            primary: Color::from_hex(0xFFD07D),
            primary_deep: Color::from_hex(0xE89F45),
            primary_soft: Color::from_hex(0xFFE5A6),
            secondary: Color::from_hex(0xD9B6FF),
            secondary_deep: Color::from_hex(0x9C70E8),

            success: Color::from_hex(0x9FF0D1),
            warning: Color::from_hex(0xFFD07D),
            danger: Color::from_hex(0xFFA7BD),
            danger_surface: Color::from_hex(0x3A1E2A),
            info: Color::from_hex(0xD9B6FF),

            ink: Color::from_hex(0xF5EFFA),
            ink_strong: Color::from_hex(0xFFF6E6),
            ink_muted: Color::from_hex(0xA294BE),
            ink_dim: Color::from_hex(0x7C6E99),
            ink_on_primary: Color::from_hex(0x1B1324),

            shadow_deep: Color::from_hex_a(0x000000, 0.52),
            shadow_soft: Color::from_hex_a(0x000000, 0.36),
            glow_primary: Color::from_hex_a(0xFFD07D, 0.16),
            glow_secondary: Color::from_hex_a(0xD9B6FF, 0.13),
            selection: Color::from_hex_a(0xFFD07D, 0.24),
            focus_ring: Color::from_hex_a(0xFFD07D, 0.85),

            custom_colors,
        };

        let surfaces = SurfaceTokens {
            z0_canvas: SurfaceStyle::flat(palette.canvas),
            z0_well: SurfaceStyle {
                top: palette.well,
                bottom: palette.well,
                shadow_color: Color::from_hex_a(0x000000, 0.58),
                shadow_offset: [0.0, 4.0],
                shadow_blur: 24.0,
                sheen_alpha: 0.0,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            z1_pane: SurfaceStyle {
                top: Color::from_hex(0x1A152C),
                bottom: Color::from_hex(0x130F21),
                shadow_color: Color::from_hex_a(0x000000, 0.54),
                shadow_offset: [0.0, 10.0],
                shadow_blur: 30.0,
                sheen_alpha: 0.06,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            z2_card: SurfaceStyle {
                top: Color::from_hex(0x261F3E),
                bottom: Color::from_hex(0x1E1832),
                shadow_color: Color::from_hex_a(0x000000, 0.42),
                shadow_offset: [0.0, 7.0],
                shadow_blur: 18.0,
                sheen_alpha: 0.055,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            z3_elevated: SurfaceStyle {
                top: Color::from_hex(0x2E264A),
                bottom: Color::from_hex(0x241D3A),
                shadow_color: Color::from_hex_a(0x000000, 0.42),
                shadow_offset: [0.0, 9.0],
                shadow_blur: 24.0,
                sheen_alpha: 0.085,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            button: SurfaceStyle {
                top: Color::from_hex(0x2B2446),
                bottom: Color::from_hex(0x221C38),
                shadow_color: Color::from_hex_a(0x000000, 0.36),
                shadow_offset: [0.0, 3.0],
                shadow_blur: 10.0,
                sheen_alpha: 0.06,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            button_hover: SurfaceStyle {
                top: Color::from_hex(0x342B54),
                bottom: Color::from_hex(0x292140),
                shadow_color: Color::from_hex_a(0x000000, 0.44),
                shadow_offset: [0.0, 4.0],
                shadow_blur: 12.0,
                sheen_alpha: 0.09,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            button_primary: SurfaceStyle {
                top: Color::from_hex(0xFFE5A6),
                bottom: Color::from_hex(0xFFD07D),
                shadow_color: Color::from_hex_a(0x000000, 0.36),
                shadow_offset: [0.0, 4.0],
                shadow_blur: 12.0,
                sheen_alpha: 0.14,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            control: SurfaceStyle {
                top: Color::from_hex(0x231D38),
                bottom: Color::from_hex(0x1D1730),
                shadow_color: Color::from_hex_a(0x000000, 0.32),
                shadow_offset: [0.0, 2.0],
                shadow_blur: 8.0,
                sheen_alpha: 0.05,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            pill: SurfaceStyle {
                top: Color::from_hex(0x292140),
                bottom: Color::from_hex(0x221C38),
                shadow_color: Color::from_hex_a(0x000000, 0.44),
                shadow_offset: [0.0, 3.5],
                shadow_blur: 10.0,
                sheen_alpha: 0.06,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            input: SurfaceStyle {
                top: Color::from_hex(0x26203E),
                bottom: Color::from_hex(0x221C38),
                shadow_color: Color::from_hex_a(0x000000, 0.36),
                shadow_offset: [0.0, 4.0],
                shadow_blur: 14.0,
                sheen_alpha: 0.06,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            overlay: SurfaceStyle::flat(Color::from_hex_a(0x06040B, 0.72)),
            tooltip: SurfaceStyle {
                top: Color::from_hex(0x2E264A),
                bottom: Color::from_hex(0x241D3A),
                shadow_color: Color::from_hex_a(0x000000, 0.50),
                shadow_offset: [0.0, 6.0],
                shadow_blur: 16.0,
                sheen_alpha: 0.08,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            toast: SurfaceStyle {
                top: Color::from_hex(0x2E264A),
                bottom: Color::from_hex(0x241D3A),
                shadow_color: Color::from_hex_a(0x000000, 0.48),
                shadow_offset: [0.0, 8.0],
                shadow_blur: 20.0,
                sheen_alpha: 0.085,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            scrollbar_track: SurfaceStyle::flat(Color::from_hex_a(0xFFFFFF, 0.03)),
            scrollbar_thumb: SurfaceStyle::flat(Color::from_hex_a(0xA294BE, 0.32)),
            scrollbar_thumb_hover: SurfaceStyle::flat(Color::from_hex_a(0xD9B6FF, 0.55)),
        };

        Self {
            name: "Velvet Dark".into(),
            scheme: ColorScheme::Dark,
            palette,
            surfaces,
            radii: RadiiTokens {
                panel: 24.0,
                card: 18.0,
                well: 24.0,
                pill: 999.0,
                control: 13.0,
                button: 13.0,
                input: 13.0,
                badge: 999.0,
                modal: 22.0,
                menu: 16.0,
                tooltip: 10.0,
            },
            spacing: default_spacing(),
            typography: default_typography(),
            motion: MotionTokens::default(),
            density: Density::Comfortable,
            font_scale: 1.0,
            reduced_motion: false,
            ambient_effects: true,
        }
    }

    /// Crisp warm light parchment theme tuned for daytime legibility (WCAG AA+).
    pub fn daylight_paper() -> Self {
        let hairline = Color::from_hex_a(0x1E1B24, 0.09);
        let hairline_strong = Color::from_hex_a(0x1E1B24, 0.16);

        let palette = SemanticPalette {
            canvas: Color::from_hex(0xEFECE6),
            well: Color::from_hex(0xE7E3DA),
            pane: Color::from_hex(0xF7F5F0),
            card: Color::from_hex(0xFFFFFF),
            elevated: Color::from_hex(0xFFFFFF),

            primary: Color::from_hex(0x9E4B0C),
            primary_deep: Color::from_hex(0x7C3906),
            primary_soft: Color::from_hex(0xF5DFC9),
            secondary: Color::from_hex(0x6639B6),
            secondary_deep: Color::from_hex(0x4E2894),

            success: Color::from_hex(0x146C43),
            warning: Color::from_hex(0x945200),
            danger: Color::from_hex(0xB4233C),
            danger_surface: Color::from_hex(0xFCE8EC),
            info: Color::from_hex(0x1D5FA7),

            ink: Color::from_hex(0x1E1B24),
            ink_strong: Color::from_hex(0x110F16),
            ink_muted: Color::from_hex(0x534D60),
            ink_dim: Color::from_hex(0x665E73),
            ink_on_primary: Color::from_hex(0xFFFFFF),

            shadow_deep: Color::from_hex_a(0x1E1929, 0.14),
            shadow_soft: Color::from_hex_a(0x1E1929, 0.08),
            glow_primary: Color::from_hex_a(0x9E4B0C, 0.10),
            glow_secondary: Color::from_hex_a(0x6639B6, 0.09),
            selection: Color::from_hex_a(0x9E4B0C, 0.18),
            focus_ring: Color::from_hex(0x9E4B0C),

            custom_colors: BTreeMap::new(),
        };

        let surfaces = SurfaceTokens {
            z0_canvas: SurfaceStyle::flat(palette.canvas),
            z0_well: SurfaceStyle {
                top: palette.well,
                bottom: palette.well,
                shadow_color: Color::from_hex_a(0x1E1929, 0.10),
                shadow_offset: [0.0, 2.0],
                shadow_blur: 14.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline,
            },
            z1_pane: SurfaceStyle {
                top: Color::from_hex(0xFAF8F4),
                bottom: Color::from_hex(0xF4F1EA),
                shadow_color: Color::from_hex_a(0x1E1929, 0.10),
                shadow_offset: [0.0, 6.0],
                shadow_blur: 20.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline,
            },
            z2_card: SurfaceStyle {
                top: Color::from_hex(0xFFFFFF),
                bottom: Color::from_hex(0xFCFBF8),
                shadow_color: Color::from_hex_a(0x1E1929, 0.10),
                shadow_offset: [0.0, 4.0],
                shadow_blur: 14.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline,
            },
            z3_elevated: SurfaceStyle {
                top: Color::from_hex(0xFFFFFF),
                bottom: Color::from_hex(0xFFFFFF),
                shadow_color: Color::from_hex_a(0x1E1929, 0.16),
                shadow_offset: [0.0, 10.0],
                shadow_blur: 26.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline_strong,
            },
            button: SurfaceStyle {
                top: Color::from_hex(0xFFFFFF),
                bottom: Color::from_hex(0xF5F2EC),
                shadow_color: Color::from_hex_a(0x1E1929, 0.08),
                shadow_offset: [0.0, 2.0],
                shadow_blur: 6.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline_strong,
            },
            button_hover: SurfaceStyle {
                top: Color::from_hex(0xFFFFFF),
                bottom: Color::from_hex(0xEDE8DF),
                shadow_color: Color::from_hex_a(0x1E1929, 0.12),
                shadow_offset: [0.0, 3.0],
                shadow_blur: 8.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: Color::from_hex_a(0x1E1B24, 0.22),
            },
            button_primary: SurfaceStyle {
                top: Color::from_hex(0xAF5410),
                bottom: Color::from_hex(0x9E4B0C),
                shadow_color: Color::from_hex_a(0x7C3906, 0.24),
                shadow_offset: [0.0, 3.0],
                shadow_blur: 10.0,
                sheen_alpha: 0.08,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            control: SurfaceStyle {
                top: Color::from_hex(0xEFECE6),
                bottom: Color::from_hex(0xEAE6DE),
                shadow_color: Color::TRANSPARENT,
                shadow_offset: [0.0, 0.0],
                shadow_blur: 0.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline,
            },
            pill: SurfaceStyle {
                top: Color::from_hex(0xF3EFE8),
                bottom: Color::from_hex(0xECE7DE),
                shadow_color: Color::from_hex_a(0x1E1929, 0.06),
                shadow_offset: [0.0, 2.0],
                shadow_blur: 6.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline,
            },
            input: SurfaceStyle {
                top: Color::from_hex(0xFFFFFF),
                bottom: Color::from_hex(0xFFFFFF),
                shadow_color: Color::from_hex_a(0x1E1929, 0.06),
                shadow_offset: [0.0, 2.0],
                shadow_blur: 6.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline_strong,
            },
            overlay: SurfaceStyle::flat(Color::from_hex_a(0x110F16, 0.42)),
            tooltip: SurfaceStyle {
                top: Color::from_hex(0x1E1B24),
                bottom: Color::from_hex(0x16141C),
                shadow_color: Color::from_hex_a(0x110F16, 0.24),
                shadow_offset: [0.0, 4.0],
                shadow_blur: 12.0,
                sheen_alpha: 0.0,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            toast: SurfaceStyle {
                top: Color::from_hex(0xFFFFFF),
                bottom: Color::from_hex(0xFAF8F4),
                shadow_color: Color::from_hex_a(0x1E1929, 0.18),
                shadow_offset: [0.0, 8.0],
                shadow_blur: 20.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline_strong,
            },
            scrollbar_track: SurfaceStyle::flat(Color::from_hex_a(0x1E1B24, 0.04)),
            scrollbar_thumb: SurfaceStyle::flat(Color::from_hex_a(0x534D60, 0.30)),
            scrollbar_thumb_hover: SurfaceStyle::flat(Color::from_hex_a(0x534D60, 0.52)),
        };

        Self {
            name: "Daylight Paper".into(),
            scheme: ColorScheme::Light,
            palette,
            surfaces,
            radii: RadiiTokens {
                panel: 20.0,
                card: 14.0,
                well: 20.0,
                pill: 999.0,
                control: 10.0,
                button: 10.0,
                input: 10.0,
                badge: 999.0,
                modal: 18.0,
                menu: 12.0,
                tooltip: 8.0,
            },
            spacing: default_spacing(),
            typography: default_typography(),
            motion: MotionTokens::default(),
            density: Density::Comfortable,
            font_scale: 1.0,
            reduced_motion: false,
            ambient_effects: false,
        }
    }

    /// Neutral pro-tool / DAW / IDE dark theme with cool charcoals, crisp hairlines,
    /// tighter radii, and compact-friendly spacing.
    pub fn obsidian_studio() -> Self {
        let hairline = Color::from_hex_a(0xFFFFFF, 0.08);
        let hairline_strong = Color::from_hex_a(0xFFFFFF, 0.14);

        let palette = SemanticPalette {
            canvas: Color::from_hex(0x0E1014),
            well: Color::from_hex(0x13161C),
            pane: Color::from_hex(0x181C23),
            card: Color::from_hex(0x20252F),
            elevated: Color::from_hex(0x282E3B),

            primary: Color::from_hex(0x5CA8FF),
            primary_deep: Color::from_hex(0x3B82E6),
            primary_soft: Color::from_hex(0x93C5FF),
            secondary: Color::from_hex(0xA78BFA),
            secondary_deep: Color::from_hex(0x7C5CE0),

            success: Color::from_hex(0x4ADE80),
            warning: Color::from_hex(0xFBBF24),
            danger: Color::from_hex(0xF87171),
            danger_surface: Color::from_hex(0x3B1A20),
            info: Color::from_hex(0x38BDF8),

            ink: Color::from_hex(0xE8ECF4),
            ink_strong: Color::from_hex(0xFFFFFF),
            ink_muted: Color::from_hex(0x9BA5B8),
            ink_dim: Color::from_hex(0x768094),
            ink_on_primary: Color::from_hex(0x0B1220),

            shadow_deep: Color::from_hex_a(0x000000, 0.56),
            shadow_soft: Color::from_hex_a(0x000000, 0.34),
            glow_primary: Color::from_hex_a(0x5CA8FF, 0.14),
            glow_secondary: Color::from_hex_a(0xA78BFA, 0.12),
            selection: Color::from_hex_a(0x5CA8FF, 0.24),
            focus_ring: Color::from_hex(0x5CA8FF),

            custom_colors: BTreeMap::new(),
        };

        let surfaces = SurfaceTokens {
            z0_canvas: SurfaceStyle::flat(palette.canvas),
            z0_well: SurfaceStyle {
                top: palette.well,
                bottom: palette.well,
                shadow_color: Color::from_hex_a(0x000000, 0.48),
                shadow_offset: [0.0, 2.0],
                shadow_blur: 14.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline,
            },
            z1_pane: SurfaceStyle {
                top: Color::from_hex(0x1A1E26),
                bottom: Color::from_hex(0x161A21),
                shadow_color: Color::from_hex_a(0x000000, 0.44),
                shadow_offset: [0.0, 6.0],
                shadow_blur: 18.0,
                sheen_alpha: 0.03,
                border_width: 1.0,
                border_color: hairline,
            },
            z2_card: SurfaceStyle {
                top: Color::from_hex(0x222833),
                bottom: Color::from_hex(0x1E232D),
                shadow_color: Color::from_hex_a(0x000000, 0.36),
                shadow_offset: [0.0, 4.0],
                shadow_blur: 12.0,
                sheen_alpha: 0.03,
                border_width: 1.0,
                border_color: hairline,
            },
            z3_elevated: SurfaceStyle {
                top: Color::from_hex(0x2B3240),
                bottom: Color::from_hex(0x252B37),
                shadow_color: Color::from_hex_a(0x000000, 0.52),
                shadow_offset: [0.0, 8.0],
                shadow_blur: 22.0,
                sheen_alpha: 0.04,
                border_width: 1.0,
                border_color: hairline_strong,
            },
            button: SurfaceStyle {
                top: Color::from_hex(0x252B37),
                bottom: Color::from_hex(0x20252F),
                shadow_color: Color::from_hex_a(0x000000, 0.28),
                shadow_offset: [0.0, 2.0],
                shadow_blur: 6.0,
                sheen_alpha: 0.03,
                border_width: 1.0,
                border_color: hairline,
            },
            button_hover: SurfaceStyle {
                top: Color::from_hex(0x2E3645),
                bottom: Color::from_hex(0x282E3B),
                shadow_color: Color::from_hex_a(0x000000, 0.34),
                shadow_offset: [0.0, 2.0],
                shadow_blur: 8.0,
                sheen_alpha: 0.05,
                border_width: 1.0,
                border_color: hairline_strong,
            },
            button_primary: SurfaceStyle {
                top: Color::from_hex(0x6EB3FF),
                bottom: Color::from_hex(0x5CA8FF),
                shadow_color: Color::from_hex_a(0x000000, 0.34),
                shadow_offset: [0.0, 2.0],
                shadow_blur: 8.0,
                sheen_alpha: 0.08,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            control: SurfaceStyle {
                top: Color::from_hex(0x1C2029),
                bottom: Color::from_hex(0x181C23),
                shadow_color: Color::TRANSPARENT,
                shadow_offset: [0.0, 0.0],
                shadow_blur: 0.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline,
            },
            pill: SurfaceStyle {
                top: Color::from_hex(0x242A36),
                bottom: Color::from_hex(0x20252F),
                shadow_color: Color::TRANSPARENT,
                shadow_offset: [0.0, 0.0],
                shadow_blur: 0.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline,
            },
            input: SurfaceStyle {
                top: Color::from_hex(0x13161C),
                bottom: Color::from_hex(0x13161C),
                shadow_color: Color::TRANSPARENT,
                shadow_offset: [0.0, 0.0],
                shadow_blur: 0.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline_strong,
            },
            overlay: SurfaceStyle::flat(Color::from_hex_a(0x06080B, 0.72)),
            tooltip: SurfaceStyle {
                top: Color::from_hex(0x2B3240),
                bottom: Color::from_hex(0x252B37),
                shadow_color: Color::from_hex_a(0x000000, 0.48),
                shadow_offset: [0.0, 4.0],
                shadow_blur: 12.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline_strong,
            },
            toast: SurfaceStyle {
                top: Color::from_hex(0x282E3B),
                bottom: Color::from_hex(0x20252F),
                shadow_color: Color::from_hex_a(0x000000, 0.48),
                shadow_offset: [0.0, 6.0],
                shadow_blur: 16.0,
                sheen_alpha: 0.0,
                border_width: 1.0,
                border_color: hairline_strong,
            },
            scrollbar_track: SurfaceStyle::flat(Color::from_hex_a(0xFFFFFF, 0.03)),
            scrollbar_thumb: SurfaceStyle::flat(Color::from_hex_a(0x9BA5B8, 0.30)),
            scrollbar_thumb_hover: SurfaceStyle::flat(Color::from_hex_a(0x9BA5B8, 0.56)),
        };

        Self {
            name: "Obsidian Studio".into(),
            scheme: ColorScheme::Dark,
            palette,
            surfaces,
            radii: RadiiTokens {
                panel: 10.0,
                card: 8.0,
                well: 8.0,
                pill: 999.0,
                control: 6.0,
                button: 6.0,
                input: 6.0,
                badge: 999.0,
                modal: 10.0,
                menu: 8.0,
                tooltip: 6.0,
            },
            spacing: SpacingTokens {
                xs: 4.0,
                sm: 6.0,
                md: 10.0,
                lg: 12.0,
                xl: 18.0,
                xxl: 24.0,
                pane_padding: 10.0,
                pane_gap: 10.0,
                card_padding: 10.0,
                row_gap: 9.0,
                row_gap_compact: 6.0,
                control_pad_x: 10.0,
                control_pad_y: 6.0,
            },
            typography: default_typography(),
            motion: MotionTokens::default(),
            density: Density::Compact,
            font_scale: 1.0,
            reduced_motion: false,
            ambient_effects: false,
        }
    }

    /// WCAG AAA high-contrast accessible theme (all text and semantic accents >= 7.0:1).
    pub fn high_contrast() -> Self {
        let border = Color::from_hex(0xC8C8E0);
        let border_strong = Color::from_hex(0xFFFFFF);

        let palette = SemanticPalette {
            canvas: Color::from_hex(0x000000),
            well: Color::from_hex(0x050508),
            pane: Color::from_hex(0x0A0A0F),
            card: Color::from_hex(0x111118),
            elevated: Color::from_hex(0x161620),

            primary: Color::from_hex(0xFFE047),
            primary_deep: Color::from_hex(0xFFC400),
            primary_soft: Color::from_hex(0xFFF099),
            secondary: Color::from_hex(0x7CE0FF),
            secondary_deep: Color::from_hex(0x40C8F5),

            success: Color::from_hex(0x7DFF9E),
            warning: Color::from_hex(0xFFE047),
            danger: Color::from_hex(0xFF94A8),
            danger_surface: Color::from_hex(0x3D0A14),
            info: Color::from_hex(0x7CE0FF),

            ink: Color::from_hex(0xFFFFFF),
            ink_strong: Color::from_hex(0xFFFFFF),
            ink_muted: Color::from_hex(0xE0E0F0),
            ink_dim: Color::from_hex(0xC4C4DC),
            ink_on_primary: Color::from_hex(0x000000),

            shadow_deep: Color::from_hex_a(0x000000, 0.85),
            shadow_soft: Color::from_hex_a(0x000000, 0.65),
            glow_primary: Color::from_hex_a(0xFFE047, 0.22),
            glow_secondary: Color::from_hex_a(0x7CE0FF, 0.22),
            selection: Color::from_hex_a(0xFFE047, 0.35),
            focus_ring: Color::from_hex(0xFFE047),

            custom_colors: BTreeMap::new(),
        };

        let boxed = |fill: Color, bw: f32, bc: Color| SurfaceStyle {
            top: fill,
            bottom: fill,
            shadow_color: Color::TRANSPARENT,
            shadow_offset: [0.0, 0.0],
            shadow_blur: 0.0,
            sheen_alpha: 0.0,
            border_width: bw,
            border_color: bc,
        };

        let surfaces = SurfaceTokens {
            z0_canvas: SurfaceStyle::flat(palette.canvas),
            z0_well: boxed(palette.well, 1.5, border),
            z1_pane: boxed(palette.pane, 1.5, border),
            z2_card: boxed(palette.card, 1.5, border),
            z3_elevated: boxed(palette.elevated, 2.0, border_strong),
            button: boxed(palette.card, 1.5, border_strong),
            button_hover: boxed(palette.elevated, 2.0, palette.primary),
            button_primary: boxed(palette.primary, 2.0, border_strong),
            control: boxed(palette.pane, 1.5, border),
            pill: boxed(palette.card, 1.5, border),
            input: boxed(palette.well, 2.0, border_strong),
            overlay: SurfaceStyle::flat(Color::from_hex_a(0x000000, 0.85)),
            tooltip: boxed(palette.elevated, 2.0, border_strong),
            toast: boxed(palette.elevated, 2.0, palette.primary),
            scrollbar_track: SurfaceStyle::flat(palette.well),
            scrollbar_thumb: boxed(border, 1.0, border_strong),
            scrollbar_thumb_hover: boxed(palette.primary, 1.0, border_strong),
        };

        Self {
            name: "High Contrast".into(),
            scheme: ColorScheme::HighContrast,
            palette,
            surfaces,
            radii: RadiiTokens {
                panel: 12.0,
                card: 10.0,
                well: 10.0,
                pill: 999.0,
                control: 8.0,
                button: 8.0,
                input: 8.0,
                badge: 999.0,
                modal: 12.0,
                menu: 10.0,
                tooltip: 6.0,
            },
            spacing: default_spacing(),
            typography: default_typography(),
            motion: MotionTokens::default(),
            density: Density::Comfortable,
            font_scale: 1.0,
            reduced_motion: false,
            ambient_effects: false,
        }
    }

    /// Space-JARVIS MK-IV / Tiberius `OVERDRIVE` Crimson tactical HUD theme (`#E0303C` / `#0B0709`
    /// accented with `#FFB22E` gold).
    pub fn jarvis_overdrive() -> Self {
        build_jarvis_theme(
            "Space-JARVIS Overdrive (Crimson)",
            0x0B0709, 0x110B0D, 0x160E11, 0x0E080A, 0x201216, 0xE0303C, 0xFF5C66, 0x5C1A22,
            0xFFE0E2, 0xB09CA2,
        )
    }

    /// Space-JARVIS MK-IV / Tiberius `CALM` Jarvis Ice tactical HUD theme (`#14C8E0` / `#070B0E`
    /// accented with `#FFB22E` gold).
    pub fn jarvis_calm() -> Self {
        build_jarvis_theme(
            "Space-JARVIS Calm (Ice)",
            0x070B0E, 0x0A1115, 0x0D161B, 0x060B0E, 0x122028, 0x14C8E0, 0x52EEFF, 0x134452,
            0xE0FAFF, 0x8EA6B0,
        )
    }

    /// Space-JARVIS MK-IV / Tiberius `AI_ACTIVE` Cyber Violet tactical HUD theme (`#9B4DFF` / `#0A070F`
    /// accented with `#FFB22E` gold).
    pub fn jarvis_ai_active() -> Self {
        build_jarvis_theme(
            "Space-JARVIS AI Active (Violet)",
            0x0A070F, 0x100B18, 0x140E1D, 0x08050D, 0x1C1329, 0x9B4DFF, 0xC388FF, 0x391C63,
            0xF0E6FF, 0xA192B8,
        )
    }

    /// Space-JARVIS MK-IV / Tiberius `ELEVATED` Solar Amber tactical HUD theme (`#F07824` / `#0E0A07`
    /// accented with `#FFB22E` gold).
    pub fn jarvis_elevated() -> Self {
        build_jarvis_theme(
            "Space-JARVIS Elevated (Amber)",
            0x0E0A07, 0x150E0A, 0x1A120D, 0x0B0805, 0x241810, 0xF07824, 0xFFA34D, 0x5C2D12,
            0xFFF0DF, 0xB59C8A,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn build_jarvis_theme(
    name: &str,
    canvas: u32,
    pane: u32,
    card: u32,
    well: u32,
    elevated: u32,
    primary: u32,
    bright: u32,
    dim: u32,
    pale: u32,
    muted: u32,
) -> Theme {
    let mut theme = Theme::obsidian_studio();
    let p_col = Color::from_hex(primary);
    let b_col = Color::from_hex(bright);
    let d_col = Color::from_hex(dim);
    let gold = Color::from_hex(0xFFB22E);
    let gold_deep = Color::from_hex(0xB87A14);

    theme.name = name.into();
    theme.palette.canvas = Color::from_hex(canvas);
    theme.palette.pane = Color::from_hex(pane);
    theme.palette.card = Color::from_hex(card);
    theme.palette.well = Color::from_hex(well);
    theme.palette.elevated = Color::from_hex(elevated);
    theme.palette.primary = p_col;
    theme.palette.primary_soft = b_col;
    theme.palette.primary_deep = d_col;
    theme.palette.secondary = gold;
    theme.palette.secondary_deep = gold_deep;
    theme.palette.glow_primary = p_col.with_alpha(0.18);
    theme.palette.glow_secondary = gold.with_alpha(0.14);
    theme.palette.ink = Color::from_hex(pale).lerp_oklch(Color::from_hex(0xF6F8FA), 0.35);
    theme.palette.ink_strong = Color::from_hex(pale);
    theme.palette.ink_muted = Color::from_hex(muted).ensure_contrast(theme.palette.elevated, 4.5);
    theme.palette.ink_dim = Color::from_hex(muted)
        .lerp_oklch(theme.palette.elevated, 0.24)
        .ensure_contrast(theme.palette.elevated, 3.8);
    let cta_ink = Color::from_hex(0x070506);
    theme.palette.ink_on_primary = if cta_ink.contrast_ratio(p_col) >= 4.5 {
        cta_ink
    } else {
        Color::from_hex(0xFFF8F8)
    };
    theme.palette.warning = gold;
    theme.palette.success = Color::from_hex(0x2FD08C);
    theme.palette.info = Color::from_hex(0x52EEFF);
    theme.palette.danger = Color::from_hex(0xFF4D5A);
    theme.palette.danger_surface = theme.palette.card.lerp(Color::from_hex(0xFF4D5A), 0.16);
    theme.palette.selection = d_col;
    theme.palette.focus_ring = gold;

    theme.radii.panel = 2.0;
    theme.radii.card = 2.0;
    theme.radii.well = 2.0;
    theme.radii.control = 2.0;
    theme.radii.button = 2.0;
    theme.radii.input = 2.0;
    theme.radii.badge = 2.0;
    theme.radii.modal = 3.0;
    theme.radii.menu = 3.0;
    theme.radii.tooltip = 2.0;

    theme.surfaces.z0_canvas = SurfaceStyle::flat(theme.palette.canvas);
    theme.surfaces.z0_well.top = theme.palette.well;
    theme.surfaces.z0_well.bottom = theme.palette.well;
    theme.surfaces.z0_well.border_color = p_col.with_alpha(0.20);
    theme.surfaces.z0_well.border_width = 1.0;

    theme.surfaces.z1_pane.top = theme.palette.pane.lighten_oklch(0.014);
    theme.surfaces.z1_pane.bottom = theme.palette.pane;
    theme.surfaces.z1_pane.sheen_alpha = 0.035;
    theme.surfaces.z1_pane.border_color = p_col.with_alpha(0.24);
    theme.surfaces.z1_pane.border_width = 1.0;

    theme.surfaces.z2_card.top = theme.palette.card.lighten_oklch(0.018);
    theme.surfaces.z2_card.bottom = theme.palette.card;
    theme.surfaces.z2_card.sheen_alpha = 0.05;
    theme.surfaces.z2_card.border_color = p_col.with_alpha(0.30);
    theme.surfaces.z2_card.border_width = 1.0;

    theme.surfaces.z3_elevated.top = theme.palette.elevated.lighten_oklch(0.022);
    theme.surfaces.z3_elevated.bottom = theme.palette.elevated;
    theme.surfaces.z3_elevated.sheen_alpha = 0.075;
    theme.surfaces.z3_elevated.border_color = gold.with_alpha(0.58);
    theme.surfaces.z3_elevated.border_width = 1.0;

    theme.surfaces.control.top = theme.palette.card;
    theme.surfaces.control.bottom = theme.palette.well;
    theme.surfaces.control.border_color = p_col.with_alpha(0.30);
    theme.surfaces.control.border_width = 1.0;

    theme.surfaces.button.top = theme.palette.card;
    theme.surfaces.button.bottom = theme.palette.well;
    theme.surfaces.button.border_color = p_col.with_alpha(0.30);
    theme.surfaces.button.border_width = 1.0;

    theme.surfaces.button_hover.top = theme.palette.card.lerp(p_col, 0.24);
    theme.surfaces.button_hover.bottom = theme.palette.card.lerp(p_col, 0.14);
    theme.surfaces.button_hover.border_color = b_col.with_alpha(0.78);
    theme.surfaces.button_hover.border_width = 1.0;

    theme.surfaces.button_primary.top = b_col;
    theme.surfaces.button_primary.bottom = p_col;
    theme.surfaces.button_primary.border_color = b_col.with_alpha(0.92);
    theme.surfaces.button_primary.border_width = 1.0;
    theme.surfaces.button_primary.sheen_alpha = 0.14;
    theme.surfaces.button_primary.shadow_color = p_col.with_alpha(0.28);
    theme.surfaces.button_primary.shadow_blur = 14.0;
    theme.surfaces.button_primary.shadow_offset = [0.0, 3.0];

    theme.surfaces.pill.top = theme.palette.card;
    theme.surfaces.pill.bottom = theme.palette.card;
    theme.surfaces.pill.border_color = p_col.with_alpha(0.26);
    theme.surfaces.pill.border_width = 1.0;

    theme.surfaces.input.top = theme.palette.well;
    theme.surfaces.input.bottom = theme.palette.well;
    theme.surfaces.input.border_color = p_col.with_alpha(0.36);
    theme.surfaces.input.border_width = 1.0;

    theme.surfaces.tooltip.top = theme.palette.elevated;
    theme.surfaces.tooltip.bottom = theme.palette.card;
    theme.surfaces.tooltip.border_color = b_col.with_alpha(0.62);
    theme.surfaces.tooltip.border_width = 1.0;

    theme.surfaces.toast.top = theme.palette.elevated;
    theme.surfaces.toast.bottom = theme.palette.card;
    theme.surfaces.toast.border_color = gold.with_alpha(0.68);
    theme.surfaces.toast.border_width = 1.0;

    theme.surfaces.scrollbar_track.top = theme.palette.well.with_alpha(0.75);
    theme.surfaces.scrollbar_track.bottom = theme.palette.well.with_alpha(0.75);
    theme.surfaces.scrollbar_thumb.top = p_col.with_alpha(0.72);
    theme.surfaces.scrollbar_thumb.bottom = p_col.with_alpha(0.72);
    theme.surfaces.scrollbar_thumb_hover.top = gold;
    theme.surfaces.scrollbar_thumb_hover.bottom = gold;

    theme.ambient_effects = true;
    theme
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::Elevation;

    #[test]
    fn velvet_dark_exact_hex_and_surface_parity() {
        let t = Theme::velvet_dark();
        assert_eq!(t.scheme, ColorScheme::Dark);

        // Exact 5-tier surfaces
        assert_eq!(t.palette.canvas, Color::from_hex(0x0C0A14));
        assert_eq!(t.palette.well, Color::from_hex(0x120E1F));
        assert_eq!(t.palette.pane, Color::from_hex(0x171326));
        assert_eq!(t.palette.card, Color::from_hex(0x221C38));
        assert_eq!(t.palette.elevated, Color::from_hex(0x292140));
        assert_eq!(t.palette.danger_surface, Color::from_hex(0x3A1E2A));

        // Exact accents & inks
        assert_eq!(t.palette.primary, Color::from_hex(0xFFD07D));
        assert_eq!(t.palette.primary_deep, Color::from_hex(0xE89F45));
        assert_eq!(t.palette.primary_soft, Color::from_hex(0xFFE5A6));
        assert_eq!(t.palette.secondary, Color::from_hex(0xD9B6FF));
        assert_eq!(t.palette.secondary_deep, Color::from_hex(0x9C70E8));
        assert_eq!(t.palette.success, Color::from_hex(0x9FF0D1));
        assert_eq!(t.palette.danger, Color::from_hex(0xFFA7BD));

        assert_eq!(t.palette.ink, Color::from_hex(0xF5EFFA));
        assert_eq!(t.palette.ink_strong, Color::from_hex(0xFFF6E6));
        assert_eq!(t.palette.ink_muted, Color::from_hex(0xA294BE));
        assert_eq!(t.palette.ink_dim, Color::from_hex(0x7C6E99));
        assert_eq!(t.palette.ink_on_primary, Color::from_hex(0x1B1324));

        // Exact shadows & glows
        assert_eq!(t.palette.shadow_deep, Color::from_hex_a(0x000000, 0.52));
        assert_eq!(t.palette.shadow_soft, Color::from_hex_a(0x000000, 0.36));
        assert_eq!(t.palette.glow_primary, Color::from_hex_a(0xFFD07D, 0.16));
        assert_eq!(t.palette.glow_secondary, Color::from_hex_a(0xD9B6FF, 0.13));

        // Exact elevation gradients, shadows & sheens
        assert_eq!(
            t.surface_gradient(Elevation::Z1Pane),
            (Color::from_hex(0x1A152C), Color::from_hex(0x130F21))
        );
        assert_eq!(
            t.surface_gradient(Elevation::Z2Card),
            (Color::from_hex(0x261F3E), Color::from_hex(0x1E1832))
        );
        assert_eq!(
            t.surface_gradient(Elevation::Z3Elevated),
            (Color::from_hex(0x2E264A), Color::from_hex(0x241D3A))
        );
        assert_eq!(t.surface_for(Elevation::Z1Pane).shadow_blur, 30.0);
        assert_eq!(t.surface_for(Elevation::Z1Pane).shadow_offset, [0.0, 10.0]);
        assert_eq!(t.surface_for(Elevation::Z1Pane).sheen_alpha, 0.06);
        assert_eq!(t.surface_for(Elevation::Z2Card).shadow_blur, 18.0);
        assert_eq!(t.surface_for(Elevation::Z2Card).sheen_alpha, 0.055);
        assert_eq!(t.surface_for(Elevation::Z3Elevated).shadow_blur, 24.0);
        assert_eq!(t.surface_for(Elevation::Z3Elevated).sheen_alpha, 0.085);

        // Exact radii & spacing
        assert_eq!(t.radii.panel, 24.0);
        assert_eq!(t.radii.card, 18.0);
        assert_eq!(t.radii.control, 13.0);
        assert_eq!(t.radii.pill, 999.0);
        assert_eq!(t.row_gap(), 13.0);
        assert_eq!(t.spacing.row_gap_for(Density::Compact), 7.0);

        // Custom color lookup fallback
        assert_eq!(
            t.palette.custom_color("surface_input", Color::BLACK),
            Color::from_hex(0x26203E)
        );
        assert_eq!(
            t.palette.custom_color("missing_key", Color::WHITE),
            Color::WHITE
        );
    }

    #[test]
    fn theme_json_roundtrip_and_lerp() {
        let dark = Theme::velvet_dark();
        let json = serde_json::to_string_pretty(&dark).unwrap();
        let parsed: Theme = serde_json::from_str(&json).unwrap();
        assert_eq!(dark, parsed);

        let light = Theme::daylight_paper();
        let mid = dark.lerp(&light, 0.5);
        assert_eq!(mid.scheme, ColorScheme::Light);
        assert!((mid.radii.panel - 22.0).abs() < 1e-4);
        assert_eq!(mid.palette.canvas, dark.palette.canvas.lerp(light.palette.canvas, 0.5));
        assert_eq!(dark.lerp(&light, 0.0).palette.primary, dark.palette.primary);
        assert_eq!(dark.lerp(&light, 1.0).palette.primary, light.palette.primary);
    }

    #[test]
    fn all_four_presets_meet_wcag_contrast_targets() {
        // 1. Velvet Dark: primary inks >= AA/AAA across every elevation surface.
        let velvet = Theme::velvet_dark();
        for bg in [
            velvet.palette.canvas,
            velvet.palette.well,
            velvet.palette.pane,
            velvet.palette.card,
            velvet.palette.elevated,
        ] {
            assert!(
                velvet.palette.ink.meets_wcag_aaa(bg),
                "velvet ink contrast too low: {}",
                velvet.palette.ink.contrast_ratio(bg)
            );
            assert!(
                velvet.palette.ink_muted.meets_wcag_aa(bg),
                "velvet ink_muted contrast too low on {:?}: {}",
                bg.to_hex(),
                velvet.palette.ink_muted.contrast_ratio(bg)
            );
            assert!(velvet.palette.primary.meets_wcag_aaa(bg));
        }
        assert!(velvet.palette.ink_on_primary.meets_wcag_aaa(velvet.palette.primary));

        // 2. Daylight Paper: WCAG AA+ across all light surfaces and accents.
        let paper = Theme::daylight_paper();
        for bg in [
            paper.palette.canvas,
            paper.palette.well,
            paper.palette.pane,
            paper.palette.card,
            paper.palette.elevated,
        ] {
            assert!(
                paper.palette.ink.meets_wcag_aaa(bg),
                "paper ink contrast: {}",
                paper.palette.ink.contrast_ratio(bg)
            );
            assert!(
                paper.palette.ink_muted.meets_wcag_aa(bg),
                "paper ink_muted contrast on {:?}: {}",
                bg.to_hex(),
                paper.palette.ink_muted.contrast_ratio(bg)
            );
            assert!(
                paper.palette.primary.meets_wcag_aa(bg),
                "paper primary contrast on {:?}: {}",
                bg.to_hex(),
                paper.palette.primary.contrast_ratio(bg)
            );
            assert!(paper.palette.danger.meets_wcag_aa(bg));
            assert!(paper.palette.success.meets_wcag_aa(bg));
        }
        assert!(paper.palette.ink_on_primary.meets_wcag_aa(paper.palette.primary));

        // 3. Obsidian Studio: WCAG AA+ across all dark charcoal surfaces.
        let obsidian = Theme::obsidian_studio();
        for bg in [
            obsidian.palette.canvas,
            obsidian.palette.well,
            obsidian.palette.pane,
            obsidian.palette.card,
            obsidian.palette.elevated,
        ] {
            assert!(obsidian.palette.ink.meets_wcag_aaa(bg));
            assert!(
                obsidian.palette.ink_muted.meets_wcag_aa(bg),
                "obsidian ink_muted contrast on {:?}: {}",
                bg.to_hex(),
                obsidian.palette.ink_muted.contrast_ratio(bg)
            );
            assert!(obsidian.palette.primary.meets_wcag_aa(bg));
        }
        assert!(obsidian.palette.ink_on_primary.meets_wcag_aaa(obsidian.palette.primary));

        // 4. High Contrast: strict WCAG AAA (>= 7.0:1) for ALL inks and semantic accents!
        let hc = Theme::high_contrast();
        for bg in [
            hc.palette.canvas,
            hc.palette.well,
            hc.palette.pane,
            hc.palette.card,
            hc.palette.elevated,
        ] {
            for (name, fg) in [
                ("ink", hc.palette.ink),
                ("ink_strong", hc.palette.ink_strong),
                ("ink_muted", hc.palette.ink_muted),
                ("ink_dim", hc.palette.ink_dim),
                ("primary", hc.palette.primary),
                ("secondary", hc.palette.secondary),
                ("success", hc.palette.success),
                ("warning", hc.palette.warning),
                ("danger", hc.palette.danger),
                ("info", hc.palette.info),
            ] {
                let ratio = fg.contrast_ratio(bg);
                assert!(
                    fg.meets_wcag_aaa(bg),
                    "high_contrast {name} ({}) on {} has ratio {ratio:.2} < 7.0",
                    fg.to_hex(),
                    bg.to_hex()
                );
            }
        }
        assert!(hc.palette.ink_on_primary.meets_wcag_aaa(hc.palette.primary));
    }

    #[test]
    fn jarvis_four_moods_contrast_and_lerp() {
        let moods = [
            Theme::jarvis_overdrive(),
            Theme::jarvis_calm(),
            Theme::jarvis_ai_active(),
            Theme::jarvis_elevated(),
        ];
        for mood in &moods {
            assert_eq!(mood.scheme, ColorScheme::Dark);
            assert_eq!(mood.palette.warning, Color::from_hex(0xFFB22E));
            for bg in [
                mood.palette.canvas,
                mood.palette.well,
                mood.palette.pane,
                mood.palette.card,
                mood.palette.elevated,
            ] {
                assert!(
                    mood.palette.ink.meets_wcag_aaa(bg),
                    "{} ink contrast {:.2}",
                    mood.name,
                    mood.palette.ink.contrast_ratio(bg)
                );
                assert!(
                    mood.palette.ink_muted.meets_wcag_aa(bg),
                    "{} ink_muted contrast {:.2}",
                    mood.name,
                    mood.palette.ink_muted.contrast_ratio(bg)
                );
                assert!(
                    mood.palette.primary_soft.meets_wcag_aa(bg),
                    "{} primary_soft contrast {:.2}",
                    mood.name,
                    mood.palette.primary_soft.contrast_ratio(bg)
                );
                assert!(
                    mood.palette.ink_dim.contrast_ratio(bg) >= 3.5,
                    "{} ink_dim contrast too low on {}: {:.2}",
                    mood.name,
                    bg.to_hex(),
                    mood.palette.ink_dim.contrast_ratio(bg)
                );
            }
            assert!(
                mood.palette
                    .ink_on_primary
                    .meets_wcag_aa(mood.palette.primary),
                "{} ink_on_primary vs primary contrast {:.2}",
                mood.name,
                mood.palette
                    .ink_on_primary
                    .contrast_ratio(mood.palette.primary)
            );
            assert!(
                mood.palette
                    .ink_on_primary
                    .meets_wcag_aa(mood.surfaces.button_primary.top),
                "{} ink_on_primary vs button_primary.top contrast {:.2}",
                mood.name,
                mood.palette
                    .ink_on_primary
                    .contrast_ratio(mood.surfaces.button_primary.top)
            );
            assert!(
                mood.palette
                    .ink_on_primary
                    .meets_wcag_aa(mood.surfaces.button_primary.bottom),
                "{} ink_on_primary vs button_primary.bottom contrast {:.2}",
                mood.name,
                mood.palette
                    .ink_on_primary
                    .contrast_ratio(mood.surfaces.button_primary.bottom)
            );
            let json = serde_json::to_string(mood).expect("serialize jarvis mood");
            let parsed: Theme = serde_json::from_str(&json).expect("deserialize jarvis mood");
            assert_eq!(*mood, parsed);
        }

        let mid = moods[0].lerp(&moods[1], 0.5);
        assert_ne!(mid.palette.primary, moods[0].palette.primary);
        assert_ne!(mid.palette.primary, moods[1].palette.primary);

        let mid_oklch = moods[0].lerp_oklch(&moods[1], 0.5);
        assert_ne!(mid_oklch.palette.primary, moods[0].palette.primary);
        assert_ne!(mid_oklch.palette.primary, moods[1].palette.primary);
    }

    #[test]
    fn all_eight_presets_readable_helpers_and_ink_dim() {
        for preset in [
            Theme::jarvis_overdrive(),
            Theme::jarvis_calm(),
            Theme::jarvis_ai_active(),
            Theme::jarvis_elevated(),
            Theme::velvet_dark(),
            Theme::daylight_paper(),
            Theme::obsidian_studio(),
            Theme::high_contrast(),
        ] {
            let min_ratio = if preset.scheme.is_high_contrast() {
                7.0
            } else {
                4.5
            };
            for bg in [
                preset.palette.canvas,
                preset.palette.well,
                preset.palette.pane,
                preset.palette.card,
                preset.palette.elevated,
            ] {
                assert!(
                    preset.readable_muted(bg).contrast_ratio(bg) >= min_ratio,
                    "{} readable_muted below {min_ratio} on {}",
                    preset.name,
                    bg.to_hex()
                );
                assert!(
                    preset
                        .readable_accent(preset.palette.primary, bg)
                        .contrast_ratio(bg)
                        >= min_ratio,
                    "{} readable_accent below {min_ratio} on {}",
                    preset.name,
                    bg.to_hex()
                );
            }
        }
    }

    #[test]
    fn default_theme_is_jarvis_overdrive() {
        assert_eq!(Theme::default(), Theme::jarvis_overdrive());
        assert_eq!(Theme::for_scheme(ColorScheme::Dark), Theme::jarvis_overdrive());
        assert_eq!(Theme::for_scheme(ColorScheme::Light), Theme::daylight_paper());
        assert_eq!(
            Theme::for_scheme(ColorScheme::HighContrast),
            Theme::high_contrast()
        );
    }
}
