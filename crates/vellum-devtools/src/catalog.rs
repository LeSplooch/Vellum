//! Live, machine-queryable Vellum design system & capabilities catalog generated directly
//! from Vellum's own crates (themes, 18 FX shader modes, 5 SDF modes, 61 CoreIcons, A11yRoles,
//! responsive breakpoints, and widget primitives).

use serde::{Deserialize, Serialize};
use vellum_core::{ColorScheme, ViewportBreakpoints};
use vellum_render::CoreIcon;
use vellum_theme::Theme;

/// Filter selecting which portion of [`VellumCatalog`] to return.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogSection {
    All,
    Themes,
    FxModes,
    SdfModes,
    Icons,
    Widgets,
    Invariants,
}

impl CatalogSection {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "all" => Ok(Self::All),
            "themes" | "theme" => Ok(Self::Themes),
            "fx" | "fx_modes" | "shaders" => Ok(Self::FxModes),
            "sdf" | "sdf_modes" => Ok(Self::SdfModes),
            "icons" | "icon" => Ok(Self::Icons),
            "widgets" | "widget" => Ok(Self::Widgets),
            "invariants" | "rules" => Ok(Self::Invariants),
            other => Err(format!(
                "Unknown catalog section '{other}'. Valid values: all, themes, fx_modes, sdf_modes, icons, widgets, invariants"
            )),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeCatalogEntry {
    pub preset_key: String,
    pub name: String,
    pub is_default: bool,
    pub scheme: ColorScheme,
    pub density: String,
    pub canvas: String,
    pub well: String,
    pub pane: String,
    pub card: String,
    pub elevated: String,
    pub primary: String,
    pub secondary: String,
    pub ink: String,
    pub ink_muted: String,
    pub ink_on_canvas_contrast: f32,
    pub ink_on_card_contrast: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShaderModeEntry {
    pub mode: u32,
    pub name: String,
    pub params: String,
    pub primary_usage: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetGroupEntry {
    pub module: String,
    pub primitives: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VellumCatalog {
    pub framework_version: String,
    pub breakpoints_dp: BreakpointsEntry,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub themes: Vec<ThemeCatalogEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fx_modes: Vec<ShaderModeEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sdf_modes: Vec<ShaderModeEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub core_icons: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub widget_groups: Vec<WidgetGroupEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub invariants: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BreakpointsEntry {
    pub tablet_min_dp: f32,
    pub desktop_min_dp: f32,
}

/// Builds a fresh [`VellumCatalog`] directly from Vellum's live crate definitions.
pub fn build_catalog(section: CatalogSection) -> VellumCatalog {
    let bp = ViewportBreakpoints::default();
    let include = |target: CatalogSection| section == CatalogSection::All || section == target;

    let themes = if include(CatalogSection::Themes) {
        let presets: [(&str, Theme, bool); 8] = [
            ("jarvis_overdrive", Theme::jarvis_overdrive(), true),
            ("jarvis_calm", Theme::jarvis_calm(), false),
            ("jarvis_ai_active", Theme::jarvis_ai_active(), false),
            ("jarvis_elevated", Theme::jarvis_elevated(), false),
            ("velvet_dark", Theme::velvet_dark(), false),
            ("daylight_paper", Theme::daylight_paper(), false),
            ("obsidian_studio", Theme::obsidian_studio(), false),
            ("high_contrast", Theme::high_contrast(), false),
        ];
        presets
            .into_iter()
            .map(|(key, t, is_default)| ThemeCatalogEntry {
                preset_key: key.into(),
                name: t.name.clone(),
                is_default,
                scheme: t.scheme,
                density: format!("{:?}", t.density),
                canvas: t.palette.canvas.to_hex_rgb(),
                well: t.palette.well.to_hex_rgb(),
                pane: t.palette.pane.to_hex_rgb(),
                card: t.palette.card.to_hex_rgb(),
                elevated: t.palette.elevated.to_hex_rgb(),
                primary: t.palette.primary.to_hex_rgb(),
                secondary: t.palette.secondary.to_hex_rgb(),
                ink: t.palette.ink.to_hex_rgb(),
                ink_muted: t.palette.ink_muted.to_hex_rgb(),
                ink_on_canvas_contrast: (t.palette.ink.contrast_ratio(t.palette.canvas) * 100.0)
                    .round()
                    / 100.0,
                ink_on_card_contrast: (t.palette.ink.contrast_ratio(t.palette.card) * 100.0).round()
                    / 100.0,
            })
            .collect()
    } else {
        Vec::new()
    };

    let fx_modes = if include(CatalogSection::FxModes) {
        vec![
            fx(0, "Ambient light bleed pool", "p1=intensity, p2=pulse", "Atmospheric accent spill"),
            fx(1, "2-layer jitter particle spoiler veil", "p1=seed, p2=density", "Animated reveal masks"),
            fx(2, "270° radial arc gauge", "p1=progress(0..1), p2=thickness, p3=polarity", "Dashboard & DAW telemetry gauges"),
            fx(3, "Expanding ripple ring", "p1=progress(0..1), p2=stroke", "Touch / click feedback ripples"),
            fx(4, "Dust-mote ember sprite", "p1=seed, p2=drift", "Ambient particle accents"),
            fx(5, "Rotating dual-ring luminous orb", "p1=speed, p2=glow", "Activity / loading beacons"),
            fx(6, "Raytraced 3D metallic embossed coin", "p1=angle, p2=tilt", "Interactive 3D metallic accents"),
            fx(7, "Raymarched 3D sculpted die", "p1=yaw, p2=pitch, p3=face", "Interactive 3D sculpted accents"),
            fx(8, "Theatrical spotlight & starburst flare", "p1=progress, p2=rays", "Celebratory transitions"),
            fx(9, "360° circular progress ring (12 o'clock CW)", "p1=progress(0..1), p2=thickness, p3=handle_radius", "Progress rings, timers, circular dials"),
            fx(10, "Sub-pixel AA analytical vector line segment", "p1=x1, p2=y1, p3=thickness", "Live charts, sparklines, waveforms, HUD hatches"),
            fx(11, "AA sloped area trapezoid with vertical gradient", "p1=y_left, p2=y_right, p3=bottom", "GPU area charts & sparkline fills"),
            fx(12, "45° chamfered HUD rectangle SDF (per-corner mask)", "p1=chamfer_px, p2=border_px, p3=mask_bits", "Beveled cockpit frames, meters, badges, HUD scrollbars"),
            fx(13, "Procedural tactical HUD grid + core glow + scanline", "p1=cell_px, p2=glow, p3=scanline", "Full-screen tactical HUD backdrops in 1 draw"),
            fx(14, "Partial circular arc ring with wrap-free endcaps", "p1=start_rad, p2=sweep_rad, p3=thickness", "Orbital reactor rings & radial scales"),
            fx(15, "Live rotating radar sweep cone", "p1=angle_rad, p2=rings, p3=cone_rad", "Orbital radar widgets & spatial scanners"),
            fx(16, "Volumetric atmospheric depth backdrop + IGN dither", "p1=drift, p2=vignette, p3=grain", "Single-quad ambient depth canvases"),
            fx(17, "Pointer-reactive specular spotlight & edge glow", "p1=local_px, p2=local_py, p3=radius_or_chamfer", "Tactile card & HUD panel hover lighting"),
        ]
    } else {
        Vec::new()
    };

    let sdf_modes = if include(CatalogSection::SdfModes) {
        vec![
            fx(0, "Rounded box (per-corner radii, gradient, shadow, tail, sheen, border)", "radii=[tl,tr,br,bl]", "Primary panels, cards, buttons, pills, chat bubbles"),
            fx(1, "Recessed inset well with inner shadow", "radii=[tl,tr,br,bl]", "Z0Well sunken inputs, charts, scroll wells"),
            fx(2, "Radial ambient light bleed pool", "pulse in vertex", "Soft surface accent bloom"),
            fx(3, "Candlelit dust-mote ember sprite", "seed params", "Warm floating particle motes"),
            fx(4, "Starlit Silk Wave cloud bubble", "radii=[scale,seed,motion,dots]", "Organic cloud speech/status bubbles"),
        ]
    } else {
        Vec::new()
    };

    let core_icons = if include(CatalogSection::Icons) {
        CoreIcon::ALL.iter().map(|i| format!("{i:?}")).collect()
    } else {
        Vec::new()
    };

    let widget_groups = if include(CatalogSection::Widgets) {
        vec![
            wg("surface", &["draw_panel", "draw_card", "draw_well", "draw_pill", "draw_divider", "draw_focus_ring", "draw_atmospheric_backdrop", "draw_interactive_surface", "draw_avatar_ring", "draw_avatar_stack"]),
            wg("controls", &["draw_button", "draw_button_anim", "draw_checkbox", "draw_radio", "draw_toggle", "draw_slider", "draw_segmented", "draw_tabs", "draw_dropdown_trigger", "draw_dropdown_menu", "draw_progress_bar", "draw_progress_ring", "draw_radial_gauge"]),
            wg("hud", &["draw_hud_top_rail", "draw_hud_panel", "draw_hud_button", "draw_hud_meter", "draw_hud_brackets", "draw_hud_reactor", "draw_hud_badge", "draw_hud_tab_bar", "draw_hud_drawer", "draw_hud_chip_strip", "draw_hud_accordion", "draw_hud_callout", "draw_hud_checklist", "draw_hud_diff_viewer", "draw_hud_inspector_row", "draw_hud_kv_grid", "draw_hud_pipeline_stepper", "draw_hud_portal_overlay", "draw_hud_spotlight", "draw_hud_virtual_list"]),
            wg("text_input", &["TextInputState", "draw_text_input", "draw_text_input_multiline", "draw_composer_pill"]),
            wg("virtual_list & scroll", &["VirtualListState", "VirtualList", "draw_virtual_list_with_scrollbar", "ScrollAreaState", "TouchScrollRouter", "SplitPane"]),
            wg("charts & data_table", &["draw_area_line_chart", "draw_horizontal_bar_chart", "draw_sparkline", "draw_status_pill", "draw_kpi_strip", "draw_table_header", "draw_table_row"]),
            wg("overlays & states", &["draw_dialog", "draw_context_menu", "draw_popover", "draw_tooltip", "draw_toast", "draw_command_palette", "draw_empty_state", "draw_error_state", "draw_skeleton_lines", "draw_freshness_badge", "draw_color_picker"]),
            wg("typography", &["style_display", "style_h1", "style_h2", "style_h3", "style_body", "style_body_sm", "style_caption", "style_mono", "style_metric", "style_overline", "draw_prose"]),
        ]
    } else {
        Vec::new()
    };

    let invariants = if include(CatalogSection::Invariants) {
        vec![
            "Shader inter-stage register budget <= 30 components (hard WebGL2/GLES3 limit = 31) and zero ARM Mali S0032 inline array constructors in GLSL ES 3.00.".into(),
            "Zero hardcoded colors in vellum-widgets — every visual primitive reads from &Theme tokens.".into(),
            "WASM-clean core stack: vellum-core, vellum-theme, vellum-anim, vellum-layout, vellum-render, vellum-text, vellum-widgets compile for wasm32-unknown-unknown with --no-default-features.".into(),
            "Windows GL isolation: never combine wgpu::Backends::GL with DX12 or VULKAN in a single wgpu::Instance.".into(),
            "Default theme (only when no artistic direction is given): Theme::default() == Theme::jarvis_overdrive(); never override an existing product's established theme.".into(),
            "DevTools security: bind strictly to 127.0.0.1:0 with 256-bit OS-random bearer token, constant-time auth check, HTTP-verb rejection, and owner-only manifest permissions.".into(),
        ]
    } else {
        Vec::new()
    };

    VellumCatalog {
        framework_version: env!("CARGO_PKG_VERSION").to_string(),
        breakpoints_dp: BreakpointsEntry {
            tablet_min_dp: bp.tablet_min,
            desktop_min_dp: bp.desktop_min,
        },
        themes,
        fx_modes,
        sdf_modes,
        core_icons,
        widget_groups,
        invariants,
    }
}

fn fx(mode: u32, name: &str, params: &str, usage: &str) -> ShaderModeEntry {
    ShaderModeEntry {
        mode,
        name: name.into(),
        params: params.into(),
        primary_usage: usage.into(),
    }
}

fn wg(module: &str, items: &[&str]) -> WidgetGroupEntry {
    WidgetGroupEntry {
        module: module.into(),
        primitives: items.iter().map(|s| (*s).to_string()).collect(),
    }
}
