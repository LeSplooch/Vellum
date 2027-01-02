//! Reusable showcase applications demonstrating Vellum's full widget library,
//! live `Theme::lerp` switching, custom WGSL `CustomDrawPass` Z-order interleaving,
//! FX mode 2 radial gauges, responsive `compute_shell_rects`, resizable `SplitPane`,
//! and O(visible) 10,000-row `VirtualList` tables.
//!
//! Both the runnable desktop examples (`examples/gallery.rs`, `examples/studio_mixer.rs`,
//! `examples/dashboard.rs`) and headless visual regression tests drive these exact structs.

use std::cmp::Ordering;

use bytemuck::{Pod, Zeroable};

use crate::prelude::*;

// ===========================================================================
// Shared helpers
// ===========================================================================

fn generate_procedural_avatar(size: u32, c_top: Color, c_bot: Color, accent: Color) -> Vec<u8> {
    let mut px = vec![0u8; (size as usize) * (size as usize) * 4];
    let half = size as f32 * 0.5;
    for y in 0..size {
        for x in 0..size {
            let fx = (x as f32 + 0.5 - half) / half;
            let fy = (y as f32 + 0.5 - half) / half;
            let r = fx.hypot(fy);
            let t = (fy * 0.5 + 0.5).clamp(0.0, 1.0);
            let mut col = c_top.lerp(c_bot, t);
            // Soft upper-left specular highlight
            let hi = (1.0 - ((fx + 0.28).hypot(fy + 0.30) * 1.1)).clamp(0.0, 1.0);
            col = col.lerp(accent, hi * 0.42);
            // Subtle stylized silhouette bust inside the circle
            let head_d = fx.hypot(fy + 0.16) - 0.28;
            let body_d = (fx * 0.85).hypot(fy - 0.62) - 0.52;
            let fg_d = head_d.min(body_d);
            let fg_cov = (0.5 - fg_d * (half * 0.6)).clamp(0.0, 1.0);
            col = col.lerp(Color::WHITE.with_alpha(1.0), fg_cov * 0.82);

            let edge_aa = (1.0 - ((r - 0.96) * half).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            let i = ((y * size + x) * 4) as usize;
            px[i] = (col.r.clamp(0.0, 1.0) * 255.0).round() as u8;
            px[i + 1] = (col.g.clamp(0.0, 1.0) * 255.0).round() as u8;
            px[i + 2] = (col.b.clamp(0.0, 1.0) * 255.0).round() as u8;
            px[i + 3] = (edge_aa * 255.0).round() as u8;
        }
    }
    px
}

fn draw_section_label(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    origin: Point,
    title: &str,
    subtitle: Option<&str>,
) -> f32 {
    let h_spec = TextStyle::sans_semibold(theme.sp(theme.typography.h3), theme.palette.ink_strong);
    let (_, hh) = text.measure(title, h_spec, None);
    text.draw(dl, atlas, title, origin.x, origin.y, None, h_spec);
    if let Some(sub) = subtitle {
        let s_spec = TextStyle::sans(theme.sp(theme.typography.caption), theme.palette.ink_muted);
        let (_, sh) = text.measure(sub, s_spec, None);
        text.draw(dl, atlas, sub, origin.x, origin.y + hh + 2.0, None, s_spec);
        hh + 2.0 + sh
    } else {
        hh
    }
}

// ===========================================================================
// 1. GalleryApp — Interactive Widget & Live 4-Theme Switcher Showcase
// ===========================================================================

/// Curated built-in themes exposed in [`GalleryApp`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GalleryThemePreset {
    VelvetDark,
    DaylightPaper,
    ObsidianStudio,
    HighContrast,
}

impl GalleryThemePreset {
    pub const ALL: [Self; 4] = [
        Self::VelvetDark,
        Self::DaylightPaper,
        Self::ObsidianStudio,
        Self::HighContrast,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::VelvetDark => "Velvet Dark",
            Self::DaylightPaper => "Daylight Paper",
            Self::ObsidianStudio => "Obsidian Studio",
            Self::HighContrast => "High Contrast",
        }
    }

    pub const fn tag(self) -> &'static str {
        match self {
            Self::VelvetDark => "Spatial Depth",
            Self::DaylightPaper => "Warm Light",
            Self::ObsidianStudio => "Compact DAW",
            Self::HighContrast => "WCAG AAA",
        }
    }

    pub fn theme(self) -> Theme {
        match self {
            Self::VelvetDark => Theme::velvet_dark(),
            Self::DaylightPaper => Theme::daylight_paper(),
            Self::ObsidianStudio => Theme::obsidian_studio(),
            Self::HighContrast => Theme::high_contrast(),
        }
    }

    pub fn from_theme_name(name: &str) -> Option<Self> {
        match name {
            "Velvet Dark" => Some(Self::VelvetDark),
            "Daylight Paper" => Some(Self::DaylightPaper),
            "Obsidian Studio" => Some(Self::ObsidianStudio),
            "High Contrast" => Some(Self::HighContrast),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct GalleryHitRects {
    viewport: Rect,
    theme_cards: [Rect; 4],
    density_seg: Rect,
    tab_layout: TabBarLayout,
    buttons: [Rect; 6],
    toggle: Rect,
    check_aa: Rect,
    check_sync: Rect,
    radios: [Rect; 3],
    slider: Rect,
    dropdown_trigger: Rect,
    single_input: Rect,
    multi_input: Rect,
    single_hit: TextInputHitMap,
    multi_hit: TextInputHitMap,
    vlist_viewport: Rect,
    vlist_jump_top: Rect,
    vlist_jump_mid: Rect,
    vlist_jump_end: Rect,
    visible_vlist_rows: Vec<(usize, Rect)>,
}

/// Interactive widget gallery and live 4-theme switcher (`Velvet Dark`, `Daylight Paper`,
/// `Obsidian Studio`, `High Contrast`) with smooth `Theme::lerp` transitions and a live
/// 10,000-row [`VirtualList`].
pub struct GalleryApp {
    prev_theme: Theme,
    target_theme: Theme,
    theme_blend: f32,
    active_preset: Option<GalleryThemePreset>,
    density: Density,

    tabs: Vec<TabItem>,
    tab_state: TabBarState,

    hovered_button: Option<usize>,
    pressed_button: Option<usize>,

    ambient_toggle: ToggleState,
    toggle_hovered: bool,
    check_aa: CheckboxState,
    check_aa_hovered: bool,
    check_sync: CheckboxState,
    check_sync_hovered: bool,
    selected_radio: usize,
    hovered_radio: Option<usize>,

    slider_cfg: SliderConfig,
    slider_state: SliderState,

    dropdown_options: Vec<DropdownOption>,
    dropdown_state: DropdownState,

    single_input: TextInputState,
    multi_input: TextInputState,

    vlist_state: VirtualListState,
    selected_vrow: Option<usize>,
    hovered_vrow: Option<usize>,

    toast: Option<Toast>,
    pointer: Point,
    hits: GalleryHitRects,
}

impl Default for GalleryApp {
    fn default() -> Self {
        Self::new()
    }
}

impl GalleryApp {
    pub const VIRTUAL_ROWS: usize = 10_000;

    /// Creates a new [`GalleryApp`] starting in [`Theme::velvet_dark`].
    pub fn new() -> Self {
        Self::with_theme(Theme::velvet_dark())
    }

    /// Creates a [`GalleryApp`] pinned to one of the 4 built-in [`GalleryThemePreset`]s.
    pub fn for_preset(preset: GalleryThemePreset) -> Self {
        Self::with_theme(preset.theme())
    }

    /// Creates a [`GalleryApp`] initialized directly in `theme` (ideal for headless visual tests).
    pub fn with_theme(theme: Theme) -> Self {
        let active_preset = GalleryThemePreset::from_theme_name(&theme.name);
        let density = theme.density;
        let ambient_on = theme.ambient_effects;

        let mut single_input =
            TextInputState::new("Type anything...").with_value("Vellum pure-Rust GPU UI");
        single_input.focused = false;

        let multi_text =
            "Analytical per-corner SDFs, 18-mode GPU FX,\nand O(visible) 10,000-row virtual lists.";
        let mut multi_input = TextInputState::new("Multiline notes...")
            .with_value(multi_text)
            .with_submit_on_enter(false);
        if let Some(pos) = multi_text.find("GPU FX") {
            multi_input.set_highlights(vec![InlineHighlightSpan::new(
                pos,
                pos + "GPU FX".len(),
                theme.palette.ink_strong,
                Some(theme.palette.selection),
            )]);
        }

        let toast_msg = format!("{} · 10,000 virtual rows ready", theme.name);

        Self {
            prev_theme: theme.clone(),
            target_theme: theme,
            theme_blend: 1.0,
            active_preset,
            density,

            tabs: vec![
                TabItem::new("controls", "Controls").with_icon(CoreIcon::Sliders),
                TabItem::new("typography", "Typography").with_icon(CoreIcon::Edit),
                TabItem::new("surfaces", "Surfaces")
                    .with_icon(CoreIcon::Layers)
                    .with_badge("5"),
            ],
            tab_state: TabBarState::new(0),

            hovered_button: None,
            pressed_button: None,

            ambient_toggle: ToggleState::new(ambient_on),
            toggle_hovered: false,
            check_aa: CheckboxState::Checked,
            check_aa_hovered: false,
            check_sync: CheckboxState::Indeterminate,
            check_sync_hovered: false,
            selected_radio: 0,
            hovered_radio: None,

            slider_cfg: SliderConfig::range(0.0, 100.0).with_step(1.0),
            slider_state: SliderState::new(72.0),

            dropdown_options: vec![
                DropdownOption::new("spatial", "Spatial Batcher (Auto)")
                    .with_icon(CoreIcon::Sparkles),
                DropdownOption::new("sdf", "Analytical SDF + 4x Radii")
                    .with_icon(CoreIcon::Layers),
                DropdownOption::new("fx", "10-Mode Procedural FX").with_icon(CoreIcon::Sun),
                DropdownOption::new("custom", "Custom WGSL Pipeline")
                    .with_icon(CoreIcon::Terminal),
            ],
            dropdown_state: DropdownState::new(Some(0)),

            single_input,
            multi_input,

            vlist_state: VirtualListState::uniform(Self::VIRTUAL_ROWS, 44.0).with_row_gap(6.0),
            selected_vrow: Some(2),
            hovered_vrow: None,

            toast: Some(Toast::info(toast_msg).with_bottom_offset(18.0)),
            pointer: Point::ZERO,
            hits: GalleryHitRects::default(),
        }
    }

    /// Recommended desktop [`AppConfig`] for launching [`GalleryApp`].
    pub fn default_config() -> AppConfig {
        AppConfig::new("Vellum — Widget & Theme Gallery")
            .with_initial_size(Size::new(1280.0, 800.0))
            .with_min_size(Some(Size::new(720.0, 560.0)))
    }

    /// Returns the currently active preset, if the theme matches a built-in preset.
    pub const fn active_preset(&self) -> Option<GalleryThemePreset> {
        self.active_preset
    }

    /// Total rows backed by the gallery's [`VirtualList`].
    pub fn virtual_row_count(&self) -> usize {
        self.vlist_state.len()
    }

    /// Smoothly transitions to `preset` via [`Theme::lerp`].
    pub fn set_theme_preset(&mut self, preset: GalleryThemePreset) {
        let current = self.blended_theme();
        let next = preset.theme();
        self.prev_theme = current;
        self.target_theme = next.clone();
        self.theme_blend = 0.0;
        self.active_preset = Some(preset);
        self.density = next.density;
        self.ambient_toggle.set(next.ambient_effects);
        self.toast = Some(
            Toast::success(format!("Theme switched to {}", preset.label()))
                .with_bottom_offset(18.0),
        );
    }

    fn blended_theme(&self) -> Theme {
        let eased = Ease::CubicOut.eval(self.theme_blend);
        let mut t = if self.theme_blend >= 0.999 {
            self.target_theme.clone()
        } else {
            self.prev_theme.lerp(&self.target_theme, eased)
        };
        t.density = self.density;
        t.ambient_effects = self.ambient_toggle.on;
        t
    }

    fn density_index(&self) -> usize {
        match self.density {
            Density::Compact => 0,
            Density::Comfortable => 1,
            Density::Spacious => 2,
        }
    }

    fn set_density_index(&mut self, idx: usize) {
        self.density = match idx {
            0 => Density::Compact,
            2 => Density::Spacious,
            _ => Density::Comfortable,
        };
    }

    fn render_left_pane(&mut self, ctx: &mut FrameCtx<'_>, pane: Rect) {
        let theme = ctx.theme.clone();
        draw_panel(ctx.draw, &theme, pane, Elevation::Z1Pane);

        let pad = theme.spacing.pane_padding.clamp(10.0, 18.0);
        let inner = pane.inset(pad);
        let mut y = inner.y;

        // Brand header + version badge
        let title_spec = TextStyle::sans_bold(theme.sp(theme.typography.h2), theme.palette.ink_strong);
        let (tw, th) = ctx.text.measure("Vellum", title_spec, None);
        ctx.text
            .draw(ctx.draw, ctx.atlas, "Vellum", inner.x, y, None, title_spec);
        let badge_sz = measure_badge(ctx.text, &theme, "v0.1");
        draw_badge(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            Point::new(inner.x + tw + 8.0, y + (th - badge_sz.height) * 0.5),
            "v0.1",
            Some(theme.palette.primary),
        );
        y += th + 2.0;

        let sub_spec = TextStyle::sans(theme.sp(theme.typography.caption), theme.palette.ink_muted);
        let (_, sh) = ctx.text.measure("Pure-Rust GPU UI Gallery", sub_spec, None);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "Pure-Rust GPU UI Gallery",
            inner.x,
            y,
            None,
            sub_spec,
        );
        y += sh + 12.0;

        draw_divider(ctx.draw, &theme, Rect::new(inner.x, y, inner.w, 1.0), false);
        y += 12.0;

        // Live 4-Theme Switcher
        let lbl_h = draw_section_label(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            Point::new(inner.x, y),
            "Themes (Keys 1–4)",
            Some("Smooth Theme::lerp transitions"),
        );
        y += lbl_h + 10.0;

        let card_h = 46.0;
        let card_gap = 8.0;
        for (idx, preset) in GalleryThemePreset::ALL.iter().enumerate() {
            let card_r = Rect::new(inner.x, y, inner.w, card_h);
            self.hits.theme_cards[idx] = card_r;
            let is_active = self.active_preset == Some(*preset);
            let is_hovered = card_r.contains_point(self.pointer);

            let sample_theme = preset.theme();
            let fill = if is_active {
                theme.palette.elevated
            } else if is_hovered {
                theme.surfaces.button_hover.top
            } else {
                theme.palette.card
            };
            let border_w = if is_active {
                2.0
            } else {
                theme.surfaces.z2_card.border_width.max(1.0)
            };
            let border_col = if is_active {
                theme.palette.primary
            } else {
                theme.palette.ink_dim.with_alpha(0.24)
            };
            ctx.draw
                .rect_bordered(card_r, theme.radii.control, fill, border_w, border_col);

            // 3 swatch dots showing preset palette
            let swatches = [
                sample_theme.palette.canvas,
                sample_theme.palette.primary,
                sample_theme.palette.secondary,
            ];
            let dot_d = 10.0;
            let sx = card_r.x + 10.0;
            let sy = card_r.y + (card_r.h - dot_d) * 0.5;
            for (si, sw) in swatches.iter().enumerate() {
                let dr = Rect::new(sx + si as f32 * 13.0, sy, dot_d, dot_d);
                ctx.draw.rect_bordered(
                    dr,
                    dot_d * 0.5,
                    *sw,
                    1.0,
                    theme.palette.ink_dim.with_alpha(0.35),
                );
            }

            let text_x = sx + 44.0;
            let avail_w = (card_r.right() - 10.0 - text_x).max(24.0);
            let name_spec = TextStyle::sans_semibold(
                theme.sp(theme.typography.body_sm),
                if is_active {
                    theme.palette.ink_strong
                } else {
                    theme.palette.ink
                },
            );
            ctx.text.draw_truncated(
                ctx.draw,
                ctx.atlas,
                preset.label(),
                text_x,
                card_r.y + 7.0,
                avail_w,
                "…",
                name_spec,
            );
            let tag_spec = TextStyle::sans(theme.sp(theme.typography.micro), theme.palette.ink_muted);
            ctx.text.draw_truncated(
                ctx.draw,
                ctx.atlas,
                preset.tag(),
                text_x,
                card_r.y + 25.0,
                avail_w,
                "…",
                tag_spec,
            );

            y += card_h + card_gap;
        }

        y += 6.0;
        // Density segmented control
        let d_lbl_h = draw_section_label(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            Point::new(inner.x, y),
            "Spacing Density",
            None,
        );
        y += d_lbl_h + 8.0;

        let seg_r = Rect::new(inner.x, y, inner.w, 34.0);
        self.hits.density_seg = seg_r;
        let seg_pos = ctx.anim.animate(
            AnimBank::key("gallery:density_seg"),
            self.density_index() as f32,
            theme.motion.snappy.stiffness,
            theme.motion.snappy.damping,
        );
        draw_segmented_animated(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            seg_r,
            &["Compact", "Comfort", "Spacious"],
            seg_pos,
        );
        y += 46.0;

        // Avatar stack + multi-device presence card
        if inner.bottom() - y >= 126.0 {
            let av_card = Rect::new(inner.x, y, inner.w, 126.0);
            draw_card(ctx.draw, &theme, av_card);
            let av_in = av_card.inset(12.0);
            let t_spec = TextStyle::sans_semibold(
                theme.sp(theme.typography.body_sm),
                theme.palette.ink_strong,
            );
            ctx.text.draw(
                ctx.draw,
                ctx.atlas,
                "Presence & Avatars",
                av_in.x,
                av_in.y,
                None,
                t_spec,
            );

            let av_y = av_in.y + 26.0;
            let keys = ["gallery_av_1", "gallery_av_2", "gallery_av_3"];
            let stack_w = draw_avatar_stack(
                ctx.draw,
                ctx.atlas,
                &theme,
                &keys,
                3,
                av_in.x,
                av_y + 4.0,
                32.0,
                2.5,
                Some(theme.palette.card),
            );

            let solo_rect = Rect::new(av_in.x + stack_w + 16.0, av_y, 38.0, 38.0);
            let ring_cfg = AvatarRingConfig::default()
                .with_cutout_bg(theme.palette.card)
                .with_halo(theme.palette.glow_primary);
            draw_avatar_with_devices(
                ctx.draw,
                ctx.atlas,
                &theme,
                Some("gallery_av_1"),
                solo_rect,
                &ring_cfg,
                &[
                    (DeviceKind::Desktop, AvatarPresence::Online),
                    (DeviceKind::Mobile, AvatarPresence::Idle),
                ],
            );

            let p_y = av_in.bottom() - 20.0;
            let b1 = draw_badge(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                &theme,
                Point::new(av_in.x, p_y),
                "Online",
                Some(theme.palette.success),
            );
            let b2 = draw_badge(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                &theme,
                Point::new(b1.right() + 6.0, p_y),
                "Idle",
                Some(theme.palette.warning),
            );
            draw_badge(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                &theme,
                Point::new(b2.right() + 6.0, p_y),
                "DND",
                Some(theme.palette.danger),
            );
        }

        // Bottom shell status pill
        let foot_h = 28.0;
        let foot_r = Rect::new(inner.x, inner.bottom() - foot_h, inner.w, foot_h);
        if foot_r.y > y + 134.0 {
            draw_pill(
                ctx.draw,
                &theme,
                foot_r,
                theme.palette.well,
                theme.palette.ink_dim.with_alpha(0.22),
            );
            let class_lbl = match ctx.viewport_class {
                ViewportClass::Desktop => "Desktop Shell · 3-Pane",
                ViewportClass::Tablet => "Tablet Shell · 2-Pane",
                ViewportClass::Mobile => "Mobile Shell · 1-Pane",
            };
            let f_spec = TextStyle::mono(theme.sp(10.5), theme.palette.ink_muted);
            let (fw, fh) = ctx.text.measure(class_lbl, f_spec, None);
            ctx.text.draw(
                ctx.draw,
                ctx.atlas,
                class_lbl,
                foot_r.x + (foot_r.w - fw) * 0.5,
                foot_r.y + (foot_r.h - fh) * 0.5,
                None,
                f_spec,
            );
        }
    }

    fn render_center_well(&mut self, ctx: &mut FrameCtx<'_>, well: Rect) {
        let theme = ctx.theme.clone();
        draw_well(ctx.draw, &theme, well, theme.radii.well);

        let pad = theme.spacing.pane_padding.clamp(10.0, 18.0);
        let inner = well.inset(pad);

        // Top Tabs Bar
        let tab_r = Rect::new(inner.x, inner.y, inner.w, 38.0);
        let tab_target_x = layout_tabs(tab_r, &self.tabs, &self.tab_state)
            .indicator_rect
            .map(|r| r.x)
            .unwrap_or(tab_r.x);
        let tab_ind_x = ctx.anim.animate(
            AnimBank::key("gallery:tab_ind"),
            tab_target_x,
            theme.motion.snappy.stiffness,
            theme.motion.snappy.damping,
        );
        self.hits.tab_layout = draw_tabs(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            tab_r,
            &self.tabs,
            &self.tab_state,
            Some(tab_ind_x),
        );

        let body = Rect::new(
            inner.x,
            tab_r.bottom() + 14.0,
            inner.w,
            (inner.bottom() - (tab_r.bottom() + 14.0)).max(80.0),
        );

        match self.tab_state.active_index {
            1 => self.render_typography_tab(ctx, &theme, body),
            2 => self.render_surfaces_tab(ctx, &theme, body),
            _ => self.render_controls_tab(ctx, &theme, body),
        }
    }

    fn render_controls_tab(&mut self, ctx: &mut FrameCtx<'_>, theme: &Theme, body: Rect) {
        let gap = theme.spacing.md;
        let card_pad = theme.spacing.card_padding.clamp(10.0, 16.0);

        // 1. Buttons Card (all 6 ButtonStyles + spring hover/press)
        let btn_card_h = 148.0;
        let btn_card = Rect::new(body.x, body.y, body.w, btn_card_h);
        draw_card(ctx.draw, theme, btn_card);
        let bc_in = btn_card.inset(card_pad);
        let hdr_h = draw_section_label(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            theme,
            bc_in.origin(),
            "Interactive Buttons",
            Some("All 6 semantic ButtonStyle variants with spring hover & press"),
        );

        let btn_defs: [(&str, ButtonStyle, CoreIcon); 6] = [
            ("Primary", ButtonStyle::Primary, CoreIcon::Sparkles),
            ("Soft", ButtonStyle::Soft, CoreIcon::Sliders),
            ("Secondary", ButtonStyle::Secondary, CoreIcon::Layers),
            ("Success", ButtonStyle::Success, CoreIcon::Check),
            ("Danger", ButtonStyle::Danger, CoreIcon::Trash),
            ("Ghost", ButtonStyle::Ghost, CoreIcon::Settings),
        ];
        let grid_y = bc_in.y + hdr_h + 12.0;
        let b_gap = 10.0;
        let b_w = ((bc_in.w - b_gap * 2.0) / 3.0).max(64.0);
        let b_h = 34.0;
        for (i, (label, style, icon)) in btn_defs.iter().enumerate() {
            let col = i % 3;
            let row = i / 3;
            let br = Rect::new(
                bc_in.x + col as f32 * (b_w + b_gap),
                grid_y + row as f32 * (b_h + 8.0),
                b_w,
                b_h,
            );
            self.hits.buttons[i] = br;
            let hovered = self.hovered_button == Some(i);
            let pressed = self.pressed_button == Some(i);
            let hover_t = ctx.anim.animate(
                AnimBank::key2("gallery:btn_h", label),
                if hovered { 1.0 } else { 0.0 },
                theme.motion.snappy.stiffness,
                theme.motion.snappy.damping,
            );
            let press_t = ctx.anim.animate(
                AnimBank::key2("gallery:btn_p", label),
                if pressed { 1.0 } else { 0.0 },
                theme.motion.snappy.stiffness,
                theme.motion.snappy.damping,
            );
            let st = ButtonState::new()
                .with_hovered(hovered)
                .with_pressed(pressed)
                .with_icon_leading(*icon);
            draw_button_anim(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                ctx.icons,
                theme,
                br,
                label,
                *style,
                &st,
                hover_t,
                press_t,
            );
        }

        // 2. Selection, Range & Dropdown Card
        let ctrl_card_y = btn_card.bottom() + gap;
        let ctrl_card_h = 224.0;
        let ctrl_card = Rect::new(body.x, ctrl_card_y, body.w, ctrl_card_h);
        draw_card(ctx.draw, theme, ctrl_card);
        let cc_in = ctrl_card.inset(card_pad);
        let c_hdr_h = draw_section_label(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            theme,
            cc_in.origin(),
            "Selection, Range & Dropdown",
            None,
        );

        let cols_y = cc_in.y + c_hdr_h + 10.0;
        let left_w = (cc_in.w * 0.47).max(150.0);
        let right_x = cc_in.x + left_w + 18.0;
        let right_w = (cc_in.right() - right_x).max(140.0);

        // Left column: Toggle, 2 Checkboxes, 3 Radios
        let tog_r = Rect::new(cc_in.x, cols_y, 44.0, 24.0);
        self.hits.toggle = Rect::new(cc_in.x, cols_y, left_w, 24.0);
        draw_toggle(
            ctx.draw,
            theme,
            tog_r,
            &self.ambient_toggle,
            self.toggle_hovered,
            false,
        );
        let lbl_spec = TextStyle::sans_medium(theme.sp(theme.typography.body_sm), theme.palette.ink);
        let (_, lh) = ctx.text.measure("Ambient Glow", lbl_spec, None);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "Ambient Glow",
            tog_r.right() + 10.0,
            tog_r.y + (tog_r.h - lh) * 0.5,
            None,
            lbl_spec,
        );

        let chk1_r = Rect::new(cc_in.x, cols_y + 32.0, left_w, 22.0);
        self.hits.check_aa = chk1_r;
        draw_checkbox(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            theme,
            chk1_r,
            "Hardware SDF AA",
            self.check_aa.is_checked(),
            self.check_aa.is_indeterminate(),
            self.check_aa_hovered,
            false,
            false,
        );

        let chk2_r = Rect::new(cc_in.x, cols_y + 60.0, left_w, 22.0);
        self.hits.check_sync = chk2_r;
        draw_checkbox(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            theme,
            chk2_r,
            "Sync Presets (Tri-state)",
            self.check_sync.is_checked(),
            self.check_sync.is_indeterminate(),
            self.check_sync_hovered,
            false,
            false,
        );

        let radio_labels = ["Vulkan Backend", "Metal / DX12", "WebGPU / GLES3"];
        for (i, rlbl) in radio_labels.iter().enumerate() {
            let rr = Rect::new(cc_in.x, cols_y + 92.0 + i as f32 * 24.0, left_w, 20.0);
            self.hits.radios[i] = rr;
            draw_radio(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                theme,
                rr,
                rlbl,
                self.selected_radio == i,
                self.hovered_radio == Some(i),
                false,
                false,
            );
        }

        // Right column: Slider + Progress Bar + Dropdown Trigger
        let s_lbl_spec =
            TextStyle::sans_medium(theme.sp(theme.typography.caption), theme.palette.ink_muted);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "GPU Pipeline Scale",
            right_x,
            cols_y,
            None,
            s_lbl_spec,
        );
        let val_str = format!("{}%", self.slider_state.value.round() as i32);
        let val_spec =
            TextStyle::mono(theme.sp(theme.typography.caption), theme.palette.primary);
        let (vw, _) = ctx.text.measure(&val_str, val_spec, None);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &val_str,
            (right_x + right_w - vw).max(right_x),
            cols_y,
            None,
            val_spec,
        );

        let slider_r = Rect::new(right_x, cols_y + 18.0, right_w, 24.0);
        self.hits.slider = slider_r;
        let norm = self.slider_state.normalized(&self.slider_cfg);
        draw_slider(
            ctx.draw,
            theme,
            slider_r,
            norm,
            self.slider_state.hovered,
            self.slider_state.dragging,
            false,
        );

        let prog_r = Rect::new(right_x, cols_y + 54.0, right_w, 34.0);
        draw_progress_bar_labeled(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            theme,
            prog_r,
            norm,
            Some("Atlas Packing Efficiency"),
            true,
            None,
        );

        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "Active Render Pipeline",
            right_x,
            cols_y + 100.0,
            None,
            s_lbl_spec,
        );
        let dd_r = Rect::new(right_x, cols_y + 118.0, right_w, 36.0);
        self.hits.dropdown_trigger = dd_r;
        draw_dropdown_trigger(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            theme,
            dd_r,
            &self.dropdown_options,
            &self.dropdown_state,
            "Choose pipeline...",
            false,
        );

        // 3. Text Inputs & Semantic Badges Card
        let inp_card_y = ctrl_card.bottom() + gap;
        let inp_card_h = (body.bottom() - inp_card_y - 52.0).max(168.0);
        let inp_card = Rect::new(body.x, inp_card_y, body.w, inp_card_h);
        draw_card(ctx.draw, theme, inp_card);
        let ic_in = inp_card.inset(card_pad);
        let i_hdr_h = draw_section_label(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            theme,
            ic_in.origin(),
            "Text Inputs & Semantic Badges",
            None,
        );

        let single_r = Rect::new(ic_in.x, ic_in.y + i_hdr_h + 8.0, ic_in.w, 36.0);
        self.hits.single_input = single_r;
        let single_opts = TextInputDrawOptions::new()
            .with_style(TextInputStyle::Well)
            .with_caret_blink_alpha(if self.single_input.focused { 1.0 } else { 0.0 });
        self.hits.single_hit = draw_text_input(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            theme,
            single_r,
            &mut self.single_input,
            &single_opts,
        );

        let multi_y = single_r.bottom() + 8.0;
        let multi_h = (ic_in.bottom() - multi_y - 30.0).clamp(54.0, 82.0);
        let multi_r = Rect::new(ic_in.x, multi_y, ic_in.w, multi_h);
        self.hits.multi_input = multi_r;
        let multi_opts = TextInputDrawOptions::new()
            .with_style(TextInputStyle::Elevated)
            .with_caret_blink_alpha(if self.multi_input.focused { 1.0 } else { 0.0 });
        self.hits.multi_hit = draw_text_input_multiline(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            theme,
            multi_r,
            &mut self.multi_input,
            &multi_opts,
        );

        // Badges strip
        let mut bx = ic_in.x;
        let by = multi_r.bottom() + 10.0;
        let badges: [(&str, Option<Color>); 5] = [
            ("Pure Rust", None),
            ("Zero Copy", Some(theme.palette.success)),
            ("WGSL", Some(theme.palette.secondary)),
            ("60–480Hz", Some(theme.palette.warning)),
            ("Cross-Platform", Some(theme.palette.info)),
        ];
        for (lbl, accent) in badges {
            let drawn = draw_badge(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                theme,
                Point::new(bx, by),
                lbl,
                accent,
            );
            bx = drawn.right() + 6.0;
            if bx > ic_in.right() - 40.0 {
                break;
            }
        }
    }

    fn render_typography_tab(&self, ctx: &mut FrameCtx<'_>, theme: &Theme, body: Rect) {
        draw_card(ctx.draw, theme, body);
        let inner = body.inset(18.0);
        let mut y = inner.y;
        let rows: [(&str, TextStyle, &str); 7] = [
            (
                "Display",
                TextStyle::sans_bold(theme.sp(theme.typography.display), theme.palette.ink_strong),
                "Vellum Spatial Depth",
            ),
            (
                "H1",
                TextStyle::sans_bold(theme.sp(theme.typography.h1), theme.palette.ink_strong),
                "Hardware-Accelerated Typography",
            ),
            (
                "H2",
                TextStyle::sans_semibold(theme.sp(theme.typography.h2), theme.palette.ink_strong),
                "Zero-Clone Shaped Cache Hot Path",
            ),
            (
                "H3",
                TextStyle::sans_semibold(theme.sp(theme.typography.h3), theme.palette.ink),
                "Pluggable cosmic-text + swash Engine",
            ),
            (
                "Body",
                TextStyle::sans(theme.sp(theme.typography.body), theme.palette.ink),
                "Clip-culled glyph rasterization with reusable scratch buffers and grapheme-safe selection.",
            ),
            (
                "Caption",
                TextStyle::sans(theme.sp(theme.typography.caption), theme.palette.ink_muted),
                "WCAG-checked semantic ink hierarchy across all 4 built-in themes.",
            ),
            (
                "Mono",
                TextStyle::mono(theme.sp(theme.typography.mono), theme.palette.primary),
                "DrawOp = 16B | SdfInstance = 144B | Inter-stage = 30 <= 31",
            ),
        ];
        for (tag, style, sample) in rows {
            let b = draw_badge(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                theme,
                Point::new(inner.x, y + 4.0),
                tag,
                Some(theme.palette.elevated),
            );
            let tx = b.right() + 12.0;
            let mw = (inner.right() - tx).max(80.0);
            let (_, th) = ctx.text.measure(sample, style, Some(mw));
            ctx.text
                .draw(ctx.draw, ctx.atlas, sample, tx, y, Some(mw), style);
            y += th.max(24.0) + 14.0;
            if y > inner.bottom() - 24.0 {
                break;
            }
        }
    }

    fn render_surfaces_tab(&self, ctx: &mut FrameCtx<'_>, theme: &Theme, body: Rect) {
        let tiers: [(Elevation, &str, &str); 5] = [
            (Elevation::Z0Canvas, "Z0 Canvas", "Outer backdrop canvas"),
            (Elevation::Z0Well, "Z0 Well", "Recessed sunken well (SDF mode 1)"),
            (Elevation::Z1Pane, "Z1 Pane", "Primary navigation & inspector panes"),
            (Elevation::Z2Card, "Z2 Card", "Content cards & list tiles"),
            (Elevation::Z3Elevated, "Z3 Elevated", "Floating dialogs, menus & popovers"),
        ];
        let gap = 12.0;
        let row_h = ((body.h - gap * 4.0) / 5.0).clamp(64.0, 110.0);
        for (i, (elev, title, desc)) in tiers.iter().enumerate() {
            let r = Rect::new(body.x, body.y + i as f32 * (row_h + gap), body.w, row_h);
            draw_panel_with_radii(
                ctx.draw,
                theme,
                r,
                *elev,
                theme.radii.card,
                matches!(elev, Elevation::Z3Elevated).then_some(theme.palette.glow_primary),
            );
            let pad = r.inset(14.0);
            draw_section_label(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                theme,
                pad.origin(),
                title,
                Some(desc),
            );
        }
    }

    fn render_right_pane(&mut self, ctx: &mut FrameCtx<'_>, pane: Rect) {
        let theme = ctx.theme.clone();
        draw_panel(ctx.draw, &theme, pane, Elevation::Z1Pane);

        let pad = theme.spacing.pane_padding.clamp(10.0, 16.0);
        let inner = pane.inset(pad);
        let mut y = inner.y;

        // Header + 10,000 rows badge
        let title_spec = TextStyle::sans_semibold(theme.sp(theme.typography.h3), theme.palette.ink_strong);
        let (tw, th) = ctx.text.measure("Virtual List", title_spec, None);
        ctx.text
            .draw(ctx.draw, ctx.atlas, "Virtual List", inner.x, y, None, title_spec);
        let b_sz = measure_badge(ctx.text, &theme, "10,000");
        draw_badge(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            Point::new(inner.x + tw + 8.0, y + (th - b_sz.height) * 0.5),
            "10,000",
            Some(theme.palette.secondary),
        );
        y += th + 8.0;

        // Quick jump buttons (Top / Mid / End)
        let j_gap = 6.0;
        let j_w = ((inner.w - j_gap * 2.0) / 3.0).max(48.0);
        let j_h = 26.0;
        let jumps = [
            ("Top", Rect::new(inner.x, y, j_w, j_h)),
            ("Mid", Rect::new(inner.x + j_w + j_gap, y, j_w, j_h)),
            ("End", Rect::new(inner.x + (j_w + j_gap) * 2.0, y, j_w, j_h)),
        ];
        self.hits.vlist_jump_top = jumps[0].1;
        self.hits.vlist_jump_mid = jumps[1].1;
        self.hits.vlist_jump_end = jumps[2].1;
        for (lbl, jr) in jumps {
            let st = ButtonState::new().with_hovered(jr.contains_point(self.pointer));
            draw_button(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                ctx.icons,
                &theme,
                jr,
                lbl,
                ButtonStyle::Soft,
                &st,
            );
        }
        y += j_h + 10.0;

        let list_vp = Rect::new(inner.x, y, inner.w, (inner.bottom() - y).max(80.0));
        self.hits.vlist_viewport = list_vp;
        self.hits.visible_vlist_rows.clear();

        let categories = [
            ("SDF Batch", theme.palette.primary),
            ("Atlas Shelf", theme.palette.secondary),
            ("Glyph Cache", theme.palette.success),
            ("FX Shader", theme.palette.info),
            ("Spring Bank", theme.palette.warning),
        ];

        let selected_row = self.selected_vrow;
        let hovered_row = self.hovered_vrow;
        let visible_rows_out = &mut self.hits.visible_vlist_rows;
        let text = &mut *ctx.text;
        let atlas = &mut *ctx.atlas;

        draw_virtual_list(ctx.draw, &theme, list_vp, &mut self.vlist_state, |dl, row| {
            visible_rows_out.push((row.index, row.rect));
            let is_sel = selected_row == Some(row.index);
            let is_hov = hovered_row == Some(row.index);

            let card_r = Rect::new(row.rect.x, row.rect.y, (row.rect.w - 10.0).max(20.0), row.rect.h);
            let fill = if is_sel {
                theme.palette.elevated
            } else if is_hov {
                theme.surfaces.button_hover.top
            } else if row.index % 2 == 0 {
                theme.palette.card
            } else {
                theme.palette.well
            };
            let border_w = if is_sel {
                1.5
            } else {
                theme.surfaces.z2_card.border_width
            };
            let border_col = if is_sel {
                theme.palette.primary
            } else {
                theme.surfaces.z2_card.border_color
            };
            dl.rect_bordered(card_r, theme.radii.control, fill, border_w, border_col);

            let (cat_name, cat_col) = categories[row.index % categories.len()];
            let id_str = format!("#{:05}", row.index + 1);
            let id_spec = TextStyle::mono(theme.sp(10.5), theme.palette.ink_muted);
            text.draw(dl, atlas, &id_str, card_r.x + 10.0, card_r.y + 6.0, None, id_spec);

            let title_str = format!("{cat_name} Node {}", row.index + 1);
            let title_spec = TextStyle::sans_medium(
                theme.sp(12.0),
                if is_sel {
                    theme.palette.ink_strong
                } else {
                    theme.palette.ink
                },
            );
            text.draw_truncated(
                dl,
                atlas,
                &title_str,
                card_r.x + 10.0,
                card_r.y + 22.0,
                (card_r.w - 78.0).max(30.0),
                "…",
                title_spec,
            );

            let status_lbl = if row.index % 7 == 0 { "Hot" } else { "OK" };
            let b_sz = measure_badge(text, &theme, status_lbl);
            draw_badge(
                dl,
                text,
                atlas,
                &theme,
                Point::new(
                    card_r.right() - b_sz.width - 8.0,
                    card_r.y + (card_r.h - b_sz.height) * 0.5,
                ),
                status_lbl,
                Some(cat_col),
            );
        });
    }
}

impl VellumApp for GalleryApp {
    fn init(&mut self, ctx: &mut InitCtx<'_>) {
        *ctx.theme = self.blended_theme();

        let av1 = generate_procedural_avatar(
            64,
            Color::from_hex(0x6C4BF4),
            Color::from_hex(0x2D1E63),
            Color::from_hex(0xFFD07D),
        );
        let av2 = generate_procedural_avatar(
            64,
            Color::from_hex(0x1D8A72),
            Color::from_hex(0x103B3D),
            Color::from_hex(0x9FF0D1),
        );
        let av3 = generate_procedural_avatar(
            64,
            Color::from_hex(0xD95B82),
            Color::from_hex(0x521C3A),
            Color::from_hex(0xFFA7BD),
        );
        let _ = ctx.atlas.insert_named_rgba("gallery_av_1", 64, 64, &av1);
        let _ = ctx.atlas.insert_named_rgba("gallery_av_2", 64, 64, &av2);
        let _ = ctx.atlas.insert_named_rgba("gallery_av_3", 64, 64, &av3);
    }

    fn on_event(&mut self, event: UiEvent, _ctx: &mut EventCtx<'_>) -> bool {
        // 1. Dropdown takes top priority when open
        if let Some(sel) = handle_dropdown_event(
            &event,
            self.hits.dropdown_trigger,
            self.hits.viewport,
            &self.dropdown_options,
            &mut self.dropdown_state,
            false,
        ) {
            self.toast = Some(
                Toast::info(format!("Pipeline: {}", self.dropdown_options[sel].label))
                    .with_bottom_offset(18.0),
            );
            return true;
        }
        if self.dropdown_state.open && matches!(event, UiEvent::PointerDown { .. }) {
            return true;
        }

        // 2. Virtual list scrolling
        if VirtualList::handle_event(&event, self.hits.vlist_viewport, &mut self.vlist_state) {
            return true;
        }

        // 3. Slider drag & keyboard adjustment
        if handle_slider_event(
            &event,
            self.hits.slider,
            &self.slider_cfg,
            &mut self.slider_state,
        ) {
            return true;
        }

        // 4. Tabs
        if handle_tabs_event(&event, &self.hits.tab_layout, &self.tabs, &mut self.tab_state)
            .is_some()
        {
            return true;
        }

        // 5. Focused text inputs
        if self.single_input.focused
            && self.single_input.handle_event(&event, false) != TextInputAction::None
        {
            return true;
        }
        if self.multi_input.focused
            && self.multi_input.handle_event(&event, true) != TextInputAction::None
        {
            return true;
        }

        match event {
            UiEvent::PointerMove { x, y } => {
                self.pointer = Point::new(x, y);
                self.hovered_button = self
                    .hits
                    .buttons
                    .iter()
                    .position(|r| r.contains(x, y));
                self.toggle_hovered = self.hits.toggle.contains(x, y);
                self.check_aa_hovered = self.hits.check_aa.contains(x, y);
                self.check_sync_hovered = self.hits.check_sync.contains(x, y);
                self.hovered_radio = self
                    .hits
                    .radios
                    .iter()
                    .position(|r| r.contains(x, y));
                self.hovered_vrow = self
                    .hits
                    .visible_vlist_rows
                    .iter()
                    .find(|(_, r)| r.contains(x, y))
                    .map(|(idx, _)| *idx);
                true
            }
            UiEvent::PointerDown {
                x,
                y,
                button: MouseButton::Left,
            } => {
                self.pointer = Point::new(x, y);

                // Focus / click text inputs
                if self.hits.single_input.contains(x, y) {
                    let b = self.hits.single_hit.hit_test_xy(x, y);
                    self.single_input.on_pointer_click(b, 1, false);
                    self.multi_input.focused = false;
                    return true;
                } else if self.hits.multi_input.contains(x, y) {
                    let b = self.hits.multi_hit.hit_test_xy(x, y);
                    self.multi_input.on_pointer_click(b, 1, false);
                    self.single_input.focused = false;
                    return true;
                } else {
                    self.single_input.focused = false;
                    self.multi_input.focused = false;
                }

                // Theme preset cards
                for (i, r) in self.hits.theme_cards.iter().enumerate() {
                    if r.contains(x, y) {
                        self.set_theme_preset(GalleryThemePreset::ALL[i]);
                        return true;
                    }
                }

                // Density segmented control
                if self.hits.density_seg.contains(x, y) {
                    let frac =
                        ((x - self.hits.density_seg.x) / self.hits.density_seg.w.max(1.0))
                            .clamp(0.0, 0.999);
                    self.set_density_index((frac * 3.0) as usize);
                    return true;
                }

                // Buttons
                if let Some(bi) = self.hits.buttons.iter().position(|r| r.contains(x, y)) {
                    self.pressed_button = Some(bi);
                    let msgs = [
                        ("Primary action triggered", ToastKind::Success),
                        ("Soft action triggered", ToastKind::Info),
                        ("Secondary action triggered", ToastKind::Info),
                        ("Build verified cleanly", ToastKind::Success),
                        ("Destructive action simulated", ToastKind::Error),
                        ("Ghost action triggered", ToastKind::Warning),
                    ];
                    let (msg, kind) = msgs[bi];
                    self.toast = Some(Toast::new(msg, kind).with_bottom_offset(18.0));
                    return true;
                }

                // Toggle
                if self.hits.toggle.contains(x, y) {
                    self.ambient_toggle.toggle();
                    return true;
                }

                // Checkboxes
                if self.hits.check_aa.contains(x, y) {
                    self.check_aa.toggle();
                    return true;
                }
                if self.hits.check_sync.contains(x, y) {
                    self.check_sync = match self.check_sync {
                        CheckboxState::Unchecked => CheckboxState::Indeterminate,
                        CheckboxState::Indeterminate => CheckboxState::Checked,
                        CheckboxState::Checked => CheckboxState::Unchecked,
                    };
                    return true;
                }

                // Radios
                if let Some(ri) = self.hits.radios.iter().position(|r| r.contains(x, y)) {
                    self.selected_radio = ri;
                    return true;
                }

                // Virtual list jump buttons
                if self.hits.vlist_jump_top.contains(x, y) {
                    self.vlist_state.scroll_to_index(0, ScrollAlign::Start);
                    return true;
                }
                if self.hits.vlist_jump_mid.contains(x, y) {
                    self.vlist_state
                        .scroll_to_index(Self::VIRTUAL_ROWS / 2, ScrollAlign::Center);
                    return true;
                }
                if self.hits.vlist_jump_end.contains(x, y) {
                    self.vlist_state
                        .scroll_to_index(Self::VIRTUAL_ROWS - 1, ScrollAlign::End);
                    return true;
                }

                // Virtual list row selection
                if let Some((idx, _)) = self
                    .hits
                    .visible_vlist_rows
                    .iter()
                    .find(|(_, r)| r.contains(x, y))
                {
                    self.selected_vrow = Some(*idx);
                    self.toast = Some(
                        Toast::info(format!("Selected virtual row #{:05}", idx + 1))
                            .with_bottom_offset(18.0),
                    );
                    return true;
                }
                false
            }
            UiEvent::PointerUp { .. } => {
                self.pressed_button = None;
                true
            }
            UiEvent::KeyDown { key, mods } if mods.none() => match key.as_str() {
                "1" => {
                    self.set_theme_preset(GalleryThemePreset::VelvetDark);
                    true
                }
                "2" => {
                    self.set_theme_preset(GalleryThemePreset::DaylightPaper);
                    true
                }
                "3" => {
                    self.set_theme_preset(GalleryThemePreset::ObsidianStudio);
                    true
                }
                "4" => {
                    self.set_theme_preset(GalleryThemePreset::HighContrast);
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn render(&mut self, ctx: &mut FrameCtx<'_>) {
        // Advance smooth Theme::lerp transition
        let mut animating = false;
        if self.theme_blend < 1.0 {
            if ctx.reduced_motion {
                self.theme_blend = 1.0;
            } else {
                self.theme_blend = (self.theme_blend + ctx.dt / 0.28).min(1.0);
                if self.theme_blend < 1.0 {
                    animating = true;
                }
            }
        }
        if self.ambient_toggle.step(ctx.dt, ctx.reduced_motion) {
            animating = true;
        }
        if self.vlist_state.step(ctx.dt) {
            animating = true;
        }

        let active_theme = self.blended_theme();
        *ctx.theme = active_theme.clone();
        if let Some(span) = self.multi_input.highlights.first_mut() {
            span.color = active_theme.palette.ink_strong;
            span.background = Some(active_theme.palette.selection);
        }
        if animating {
            ctx.request_animation();
        }

        let safe = ctx.safe_rect();
        self.hits.viewport = safe;

        // Volumetric atmospheric depth backdrop (FX Mode 16) + subtle ambient pools
        draw_atmospheric_backdrop(ctx.draw, &active_theme, safe, ctx.time_s as f32, false);
        if active_theme.ambient_effects {
            ctx.draw.ambient_pool(
                Rect::new(safe.x - 60.0, safe.y - 40.0, 420.0, 340.0),
                active_theme.palette.glow_primary.mul_alpha(0.32),
                0.0,
            );
            ctx.draw.ambient_pool(
                Rect::new(safe.right() - 360.0, safe.bottom() - 300.0, 400.0, 320.0),
                active_theme.palette.glow_secondary.mul_alpha(0.28),
                0.5,
            );
        }

        let shell = compute_shell_rects(safe);
        if let Some(left) = shell.left_pane {
            self.render_left_pane(ctx, left);
        }
        self.render_center_well(ctx, shell.center_well);
        if let Some(right) = shell.right_pane {
            self.render_right_pane(ctx, right);
        }

        // Floating toast overlay
        if let Some(ref toast) = self.toast {
            draw_toast(ctx.draw, ctx.text, ctx.atlas, &active_theme, safe, toast);
        }

        // Dropdown popup menu strictly last in Z-order
        if self.dropdown_state.open {
            draw_dropdown_menu(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                ctx.icons,
                &active_theme,
                self.hits.dropdown_trigger,
                safe,
                &self.dropdown_options,
                &self.dropdown_state,
            );
        }

        // Register semantic accessibility tree for screen readers & Vellum DevTools/MCP
        for (i, preset) in GalleryThemePreset::ALL.iter().enumerate() {
            let r = self.hits.theme_cards[i];
            if !r.is_empty() {
                ctx.a11y.push(
                    A11yNode::new(
                        FocusId::from_pair("gallery_theme", preset.label()),
                        A11yRole::Button,
                        preset.label(),
                        r,
                    )
                    .with_checked(self.active_preset() == Some(*preset)),
                );
            }
        }
        if !self.hits.dropdown_trigger.is_empty() {
            ctx.a11y.push(
                A11yNode::new(
                    FocusId::from_str("gallery:pipeline_dropdown"),
                    A11yRole::Button,
                    "Pipeline Selector",
                    self.hits.dropdown_trigger,
                )
                .with_expanded(self.dropdown_state.open),
            );
        }
        if !self.hits.slider.is_empty() {
            ctx.a11y.push(
                A11yNode::new(
                    FocusId::from_str("gallery:slider"),
                    A11yRole::Slider,
                    "Intensity Slider",
                    self.hits.slider,
                )
                .with_value(format!("{:.2}", self.slider_state.value)),
            );
        }
        if !self.hits.single_input.is_empty() {
            ctx.a11y.push(
                A11yNode::new(
                    FocusId::from_str("gallery:single_input"),
                    A11yRole::TextInput,
                    "Single-line Input",
                    self.hits.single_input,
                )
                .with_value(self.single_input.value.clone())
                .with_focused(self.single_input.focused),
            );
        }

        // Interactive cursor feedback
        if self.hits.single_input.contains_point(self.pointer)
            || self.hits.multi_input.contains_point(self.pointer)
        {
            ctx.set_cursor(CursorKind::Text);
        } else if self.hovered_button.is_some()
            || self.toggle_hovered
            || self.check_aa_hovered
            || self.check_sync_hovered
            || self.hovered_radio.is_some()
            || self.hits.theme_cards.iter().any(|r| r.contains_point(self.pointer))
            || self.hits.dropdown_trigger.contains_point(self.pointer)
        {
            ctx.set_cursor(CursorKind::Pointer);
        }
    }

    fn devtools_state(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "app": "GalleryApp",
            "active_preset": self.active_preset().map(|p| p.label()),
            "active_tab": self.tab_state.active_index,
            "slider_value": self.slider_state.value,
            "dropdown_open": self.dropdown_state.open,
            "virtual_rows": self.virtual_row_count(),
            "single_input_text": self.single_input.value,
        }))
    }

    fn on_devtools_command(
        &mut self,
        command: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        match command {
            "set_preset" => {
                let name = args
                    .get("preset")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "set_preset requires string `preset`".to_string())?;
                let preset = match name.to_ascii_lowercase().replace('-', "_").as_str() {
                    "velvet" | "velvet_dark" => GalleryThemePreset::VelvetDark,
                    "daylight" | "daylight_paper" | "light" => GalleryThemePreset::DaylightPaper,
                    "obsidian" | "obsidian_studio" => GalleryThemePreset::ObsidianStudio,
                    "high_contrast" | "hc" => GalleryThemePreset::HighContrast,
                    other => {
                        return Err(format!(
                            "Unknown GalleryApp preset '{other}'. Valid: velvet_dark, daylight_paper, obsidian_studio, high_contrast"
                        ));
                    }
                };
                self.set_theme_preset(preset);
                self.theme_blend = 1.0;
                Ok(serde_json::json!({ "preset": preset.label() }))
            }
            "set_tab" => {
                let idx = args
                    .get("index")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "set_tab requires integer `index`".to_string())?
                    as usize;
                self.tab_state.active_index = idx.min(self.tabs.len().saturating_sub(1));
                Ok(serde_json::json!({ "active_tab": self.tab_state.active_index }))
            }
            other => Err(format!(
                "Unknown GalleryApp command '{other}'. Supported: set_preset, set_tab"
            )),
        }
    }
}

// ===========================================================================
// 2. StudioMixerApp — Compact DAW Mixer + Custom WGSL Spectrum/Scope Pass
// ===========================================================================

const SPECTRUM_WGSL: &str = r#"
struct SpectrumUniforms {
    rect: vec4<f32>,
    vp_time_bpm: vec4<f32>, // viewport_w, viewport_h, time, bpm
    gains: vec4<f32>,       // master_gain, playing, peak_l, peak_r
    bands: array<vec4<f32>, 8>, // 32 logarithmic spectrum bins
};

@group(0) @binding(0) var<uniform> u: SpectrumUniforms;

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VertexOut {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let c = corners[vid];
    let wp = u.rect.xy + c * u.rect.zw;
    let vw = max(u.vp_time_bpm.x, 1.0);
    let vh = max(u.vp_time_bpm.y, 1.0);
    let ndc = vec2<f32>((wp.x / vw) * 2.0 - 1.0, 1.0 - (wp.y / vh) * 2.0);
    var out: VertexOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = c;
    return out;
}

fn read_band(idx: u32) -> f32 {
    let clamped = min(idx, 31u);
    let vec_i = clamped / 4u;
    let lane = clamped % 4u;
    let v = u.bands[vec_i];
    if (lane == 0u) {
        return v.x;
    } else if (lane == 1u) {
        return v.y;
    } else if (lane == 2u) {
        return v.z;
    }
    return v.w;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let time = u.vp_time_bpm.z;
    let gain = clamp(u.gains.x, 0.0, 1.2);
    let playing = u.gains.y;

    // Deep studio analyzer backdrop with subtle radial focus
    var col = mix(vec3<f32>(0.012, 0.016, 0.024), vec3<f32>(0.022, 0.030, 0.048), 1.0 - uv.y);

    // Precision horizontal dB reticle & vertical octave guides
    let h_grid = abs(fract(uv.y * 4.0) - 0.5);
    let v_grid = abs(fract(uv.x * 8.0) - 0.5);
    let grid_h_line = smoothstep(0.475, 0.5, h_grid);
    let grid_v_line = smoothstep(0.485, 0.5, v_grid);
    col += vec3<f32>(0.045, 0.065, 0.10) * max(grid_h_line * 0.45, grid_v_line * 0.28);

    // 32-band segmented LED spectrum analyzer
    let num_bars = 32.0;
    let fx = uv.x * num_bars;
    let bar_idx = u32(clamp(floor(fx), 0.0, 31.0));
    let cell_x = fract(fx);
    let y_up = 1.0 - uv.y; // 0 at bottom, 1 at top

    let level = clamp(read_band(bar_idx) * gain, 0.02, 0.96);
    let in_col = step(0.14, cell_x) * step(cell_x, 0.86);
    let seg_f = fract(y_up * 22.0);
    let in_seg = smoothstep(0.08, 0.22, seg_f) * (1.0 - smoothstep(0.84, 0.95, seg_f));

    if (y_up <= level) {
        // Studio blue -> emerald -> amber -> peak coral ramp
        let c_low = vec3<f32>(0.10, 0.38, 0.92);
        let c_mid = vec3<f32>(0.08, 0.78, 0.48);
        let c_hi  = vec3<f32>(0.96, 0.68, 0.08);
        let c_hot = vec3<f32>(0.98, 0.24, 0.24);
        var bar_col = mix(c_low, c_mid, smoothstep(0.08, 0.52, y_up));
        bar_col = mix(bar_col, c_hi, smoothstep(0.54, 0.78, y_up));
        bar_col = mix(bar_col, c_hot, smoothstep(0.78, 0.92, y_up));

        let mask = in_col * (0.35 + 0.65 * in_seg);
        col = mix(col, bar_col, mask * 0.88);
    }

    // Glowing peak hold cap hovering above each bar
    let peak_y = min(level + 0.032, 0.98);
    let peak_dist = abs(y_up - peak_y);
    let peak_cap = in_col * exp(-peak_dist * 140.0);
    col += vec3<f32>(0.68, 0.88, 1.0) * peak_cap * 0.9;

    // Dual-trace stereo phosphor oscilloscope overlaid across upper/mid viewport
    let low_e = read_band(2u);
    let mid_e = read_band(10u);
    let hi_e  = read_band(22u);
    let phase = time * (2.6 + playing * 3.8);
    let env = sin(uv.x * 3.14159265);
    let amp = (0.10 + 0.20 * clamp(gain, 0.2, 1.0)) * env;

    let wave_l = 0.44
        + amp * (
            sin(uv.x * 12.566 + phase) * (0.45 + 0.55 * low_e)
            + sin(uv.x * 28.0 - phase * 1.45) * (0.28 + 0.45 * mid_e)
            + sin(uv.x * 54.0 + phase * 2.1) * (0.14 + 0.25 * hi_e)
        ) * 0.52;
    let wave_r = 0.48
        + amp * (
            cos(uv.x * 12.566 + phase * 0.96 + 0.7) * (0.42 + 0.52 * low_e)
            + sin(uv.x * 31.0 - phase * 1.32 + 1.2) * (0.26 + 0.42 * mid_e)
            + cos(uv.x * 48.0 + phase * 1.85) * (0.14 + 0.25 * hi_e)
        ) * 0.52;

    let dl = abs(uv.y - wave_l);
    let dr = abs(uv.y - wave_r);
    let glow_l = exp(-dl * 68.0) * 0.95 + exp(-dl * 18.0) * 0.28;
    let glow_r = exp(-dr * 68.0) * 0.85 + exp(-dr * 18.0) * 0.24;

    col += vec3<f32>(0.24, 0.66, 1.0) * glow_l;
    col += vec3<f32>(0.62, 0.44, 1.0) * glow_r;

    // Subtle edge vignette
    let vig = 1.0 - 0.25 * dot(uv - vec2<f32>(0.5), uv - vec2<f32>(0.5));
    col *= vig;

    return vec4<f32>(col, 1.0);
}
"#;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct SpectrumPayload {
    bpm: f32,
    master_gain: f32,
    playing: f32,
    peak_l: f32,
    peak_r: f32,
    _pad: [f32; 3],
    bands: [f32; 32],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct SpectrumUniformsGpu {
    rect: [f32; 4],
    vp_time_bpm: [f32; 4],
    gains: [f32; 4],
    bands: [[f32; 4]; 8],
}

/// Custom WGSL render pass registered on [`CustomPipelineRegistry`] by [`StudioMixerApp`].
///
/// Renders a live GPU-accelerated 32-band segmented LED spectrum analyzer and dual-trace
/// phosphor oscilloscope interleaved in exact painter's Z-order inside Vellum's render pass.
pub struct SpectrumAnalyzerPass {
    pipeline: Option<wgpu::RenderPipeline>,
    pipeline_format: Option<wgpu::TextureFormat>,
    uniform_buf: Option<wgpu::Buffer>,
    bind_group: Option<wgpu::BindGroup>,
}

impl Default for SpectrumAnalyzerPass {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectrumAnalyzerPass {
    pub fn new() -> Self {
        Self {
            pipeline: None,
            pipeline_format: None,
            uniform_buf: None,
            bind_group: None,
        }
    }

    fn ensure_resources(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        if self.pipeline.is_some() && self.pipeline_format == Some(format) {
            return;
        }
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vellum_studio_spectrum_wgsl"),
            source: wgpu::ShaderSource::Wgsl(SPECTRUM_WGSL.into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vellum_studio_spectrum_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vellum_studio_spectrum_ubuf"),
            size: std::mem::size_of::<SpectrumUniformsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vellum_studio_spectrum_bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vellum_studio_spectrum_pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vellum_studio_spectrum_pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        self.pipeline = Some(pipeline);
        self.pipeline_format = Some(format);
        self.uniform_buf = Some(uniform_buf);
        self.bind_group = Some(bind_group);
    }
}

impl CustomDrawPass for SpectrumAnalyzerPass {
    fn prepare(&mut self, ctx: &CustomPrepareContext<'_>) {
        self.ensure_resources(ctx.device, ctx.format);
        let Some(item) = ctx.items.last() else {
            return;
        };
        let Some(ubuf) = self.uniform_buf.as_ref() else {
            return;
        };

        let payload = if item.payload.len() == std::mem::size_of::<SpectrumPayload>() {
            *bytemuck::from_bytes::<SpectrumPayload>(item.payload)
        } else {
            SpectrumPayload::zeroed()
        };

        let mut packed_bands = [[0.0f32; 4]; 8];
        for (i, chunk) in payload.bands.as_chunks::<4>().0.iter().enumerate() {
            packed_bands[i] = *chunk;
        }

        let gpu_u = SpectrumUniformsGpu {
            rect: item.rect,
            vp_time_bpm: [ctx.viewport[0], ctx.viewport[1], ctx.time, payload.bpm],
            gains: [
                payload.master_gain,
                payload.playing,
                payload.peak_l,
                payload.peak_r,
            ],
            bands: packed_bands,
        };
        ctx.queue.write_buffer(ubuf, 0, bytemuck::bytes_of(&gpu_u));
    }

    fn draw(&mut self, ctx: &mut CustomDrawContext<'_, '_>) {
        if let (Some(pipe), Some(bg)) = (self.pipeline.as_ref(), self.bind_group.as_ref()) {
            ctx.render_pass.set_pipeline(pipe);
            ctx.render_pass.set_bind_group(0, bg, &[]);
            ctx.render_pass.draw(0..6, 0..1);
        }
    }
}

#[derive(Debug, Clone)]
struct MixerChannel {
    name: &'static str,
    accent: Color,
    fader: f32, // 0.0..=1.0
    pan: SliderState,
    muted: bool,
    solo: bool,
    armed: bool,
    base_freq_bin: usize,
    peak_l: f32,
    peak_r: f32,
    rms_l: f32,
    rms_r: f32,
}

#[derive(Debug, Clone, Default)]
struct MixerChannelHits {
    pan_rect: Rect,
    mute_btn: Rect,
    solo_btn: Rect,
    arm_btn: Rect,
    fader_rect: Rect,
}

#[derive(Debug, Clone, Default)]
struct MixerHits {
    play_btn: Rect,
    stop_btn: Rect,
    loop_btn: Rect,
    bpm_dec: Rect,
    bpm_inc: Rect,
    master_slider: Rect,
    spectrum_rect: Rect,
    channels: [MixerChannelHits; 8],
}

/// Compact DAW / pro-audio mixer showcase using [`Theme::obsidian_studio`] (`Density::Compact`)
/// and a real GPU-accelerated custom WGSL stereo spectrum analyzer & oscilloscope pass.
pub struct StudioMixerApp {
    theme: Theme,
    spectrum_pipeline: Option<CustomPipelineId>,
    channels: Vec<MixerChannel>,
    pan_cfg: SliderConfig,
    master_cfg: SliderConfig,
    master_fader: SliderState,
    playing: bool,
    looping: bool,
    bpm: f32,
    transport_secs: f64,
    dragging_fader: Option<usize>,
    pointer: Point,
    hits: MixerHits,
}

impl Default for StudioMixerApp {
    fn default() -> Self {
        Self::new()
    }
}

impl StudioMixerApp {
    pub fn new() -> Self {
        let theme = Theme::obsidian_studio();
        let specs: [(&'static str, u32, f32, f32, usize, bool); 8] = [
            ("Kick", 0xF87171, 0.84, 0.0, 2, false),
            ("Snare", 0xFBBF24, 0.78, -0.08, 6, false),
            ("Bass", 0x5CA8FF, 0.80, 0.0, 4, false),
            ("Synth", 0xA78BFA, 0.72, -0.32, 11, false),
            ("Keys", 0x38BDF8, 0.68, 0.28, 15, false),
            ("Guitar", 0x4ADE80, 0.64, -0.45, 18, false),
            ("Vox", 0xF472B6, 0.88, 0.04, 22, true),
            ("FX Bus", 0x2DD4BF, 0.58, 0.16, 27, false),
        ];
        let channels = specs
            .into_iter()
            .map(|(name, hex, fader, pan, bin, armed)| MixerChannel {
                name,
                accent: Color::from_hex(hex),
                fader,
                pan: SliderState::new(pan),
                muted: false,
                solo: false,
                armed,
                base_freq_bin: bin,
                peak_l: fader * 0.75,
                peak_r: fader * 0.72,
                rms_l: fader * 0.55,
                rms_r: fader * 0.53,
            })
            .collect();

        Self {
            theme,
            spectrum_pipeline: None,
            channels,
            pan_cfg: SliderConfig::range(-1.0, 1.0),
            master_cfg: SliderConfig::range(0.0, 1.0),
            master_fader: SliderState::new(0.84),
            playing: true,
            looping: true,
            bpm: 124.0,
            transport_secs: 74.32,
            dragging_fader: None,
            pointer: Point::ZERO,
            hits: MixerHits::default(),
        }
    }

    /// Recommended desktop [`AppConfig`] for launching [`StudioMixerApp`].
    pub fn default_config() -> AppConfig {
        AppConfig::new("Vellum Studio — Audio Mixer & WGSL Analyzer")
            .with_initial_size(Size::new(1280.0, 760.0))
            .with_min_size(Some(Size::new(860.0, 620.0)))
    }

    /// Returns the registered [`CustomPipelineId`] for the custom WGSL spectrum shader pass.
    pub const fn spectrum_pipeline_id(&self) -> Option<CustomPipelineId> {
        self.spectrum_pipeline
    }

    /// Returns the last rendered logical bounding rectangle of the WGSL spectrum well.
    pub const fn last_spectrum_rect(&self) -> Rect {
        self.hits.spectrum_rect
    }

    /// Returns whether transport playback is currently active.
    pub const fn is_playing(&self) -> bool {
        self.playing
    }

    fn channel_audible(&self, idx: usize) -> bool {
        let any_solo = self.channels.iter().any(|c| c.solo);
        let ch = &self.channels[idx];
        if ch.muted {
            return false;
        }
        !any_solo || ch.solo
    }

    fn compute_meters_and_bands(&mut self, t: f32) -> ([f32; 32], f32, f32) {
        let beat_hz = self.bpm / 60.0;
        let beat_phase = t * beat_hz * std::f32::consts::TAU;
        let mut bands = [0.04f32; 32];
        let mut master_l = 0.0f32;
        let mut master_r = 0.0f32;

        for i in 0..self.channels.len() {
            let audible = self.channel_audible(i);
            let ch = &mut self.channels[i];
            let gain = if audible { ch.fader } else { 0.0 };
            let fi = i as f32;
            let pulse = if self.playing {
                let kick = ((beat_phase * (1.0 + (i % 3) as f32 * 0.5) + fi * 0.9).sin() * 0.5
                    + 0.5)
                    .powf(1.6);
                let shimmer = 0.5 + 0.5 * (t * (3.2 + fi * 0.7) + fi * 1.7).sin();
                (0.32 + 0.46 * kick + 0.22 * shimmer).clamp(0.08, 1.0)
            } else {
                0.24 + 0.12 * (fi * 0.85).sin().abs()
            };

            let pan = ch.pan.value.clamp(-1.0, 1.0);
            let l_wt = (1.0 - pan.max(0.0) * 0.55).clamp(0.2, 1.0);
            let r_wt = (1.0 + pan.min(0.0) * 0.55).clamp(0.2, 1.0);
            ch.peak_l = (gain * pulse * l_wt).clamp(0.0, 0.98);
            ch.peak_r = (gain * pulse * r_wt).clamp(0.0, 0.98);
            ch.rms_l = ch.peak_l * 0.74;
            ch.rms_r = ch.peak_r * 0.74;

            master_l = master_l.max(ch.peak_l);
            master_r = master_r.max(ch.peak_r);

            if audible && gain > 0.01 {
                let center = ch.base_freq_bin as f32;
                // Natural spectral tilt: punchy bass, sculpted mids, airy highs
                let weight = 0.56 + 0.24 * (1.0 - (center / 31.0) * 0.55);
                for (b, slot) in bands.iter_mut().enumerate() {
                    let bf = b as f32;
                    let d = (bf - center) / 1.75;
                    let energy = (-d * d * 0.5).exp() * gain * pulse * weight;
                    let harm_d = (bf - (center + 5.5).min(30.0)) / 2.2;
                    let harm = (-harm_d * harm_d * 0.5).exp() * gain * pulse * 0.20;
                    let ripple = 0.03 * (bf * 0.7 + t * 2.4).sin().abs();
                    *slot = (*slot + energy + harm + ripple).min(0.92);
                }
            }
        }

        let mg = self.master_fader.value.clamp(0.0, 1.0);
        ((bands), (master_l * mg).min(0.98), (master_r * mg).min(0.98))
    }

    fn format_db(fader: f32) -> String {
        if fader <= 0.01 {
            "-∞ dB".into()
        } else {
            let db = -48.0 + fader * 54.0;
            format!("{db:+.1} dB")
        }
    }

    fn format_timecode(secs: f64) -> String {
        let total = secs.max(0.0);
        let mins = ((total / 60.0).floor() as u32) % 60;
        let hrs = (total / 3600.0).floor() as u32;
        let s = (total.floor() as u32) % 60;
        let frames = ((total.fract()) * 30.0).floor() as u32;
        format!("{hrs:02}:{mins:02}:{s:02}.{frames:02}")
    }

    fn draw_vu_bar(dl: &mut DrawList, theme: &Theme, rect: Rect, rms: f32, peak: f32) {
        dl.round_rect(rect, 2.5, theme.palette.canvas);
        let segs = 16usize;
        let seg_gap = 1.5;
        let seg_h = ((rect.h - seg_gap * (segs - 1) as f32) / segs as f32).max(2.0);
        for s in 0..segs {
            let frac = (s as f32 + 0.5) / segs as f32;
            let sy = rect.bottom() - (s as f32 + 1.0) * seg_h - s as f32 * seg_gap;
            let sr = Rect::new(rect.x + 1.0, sy, (rect.w - 2.0).max(2.0), seg_h);
            let active_col = if frac > 0.85 {
                theme.palette.danger
            } else if frac > 0.65 {
                theme.palette.warning
            } else {
                theme.palette.success
            };
            let fill = if frac <= rms {
                active_col
            } else if frac <= peak {
                active_col.mul_alpha(0.62)
            } else {
                theme.palette.elevated.mul_alpha(0.32)
            };
            dl.round_rect(sr, 1.5, fill);
        }
    }
}

impl VellumApp for StudioMixerApp {
    fn init(&mut self, ctx: &mut InitCtx<'_>) {
        *ctx.theme = self.theme.clone();
        let pid = ctx
            .renderer
            .custom_pipelines_mut()
            .register(SpectrumAnalyzerPass::new());
        self.spectrum_pipeline = Some(pid);
    }

    fn on_event(&mut self, event: UiEvent, _ctx: &mut EventCtx<'_>) -> bool {
        // Master fader slider
        if handle_slider_event(
            &event,
            self.hits.master_slider,
            &self.master_cfg,
            &mut self.master_fader,
        ) {
            return true;
        }

        // Per-channel pan sliders
        for i in 0..self.channels.len() {
            if handle_slider_event(
                &event,
                self.hits.channels[i].pan_rect,
                &self.pan_cfg,
                &mut self.channels[i].pan,
            ) {
                return true;
            }
        }

        match event {
            UiEvent::PointerMove { x, y } => {
                self.pointer = Point::new(x, y);
                if let Some(ch_idx) = self.dragging_fader {
                    let fr = self.hits.channels[ch_idx].fader_rect;
                    if !fr.is_empty() {
                        let norm = (1.0 - (y - fr.y) / fr.h).clamp(0.0, 1.0);
                        self.channels[ch_idx].fader = norm;
                        return true;
                    }
                }
                true
            }
            UiEvent::PointerDown {
                x,
                y,
                button: MouseButton::Left,
            } => {
                self.pointer = Point::new(x, y);
                if self.hits.play_btn.contains(x, y) {
                    self.playing = !self.playing;
                    return true;
                }
                if self.hits.stop_btn.contains(x, y) {
                    self.playing = false;
                    self.transport_secs = 0.0;
                    return true;
                }
                if self.hits.loop_btn.contains(x, y) {
                    self.looping = !self.looping;
                    return true;
                }
                if self.hits.bpm_dec.contains(x, y) {
                    self.bpm = (self.bpm - 2.0).clamp(60.0, 200.0);
                    return true;
                }
                if self.hits.bpm_inc.contains(x, y) {
                    self.bpm = (self.bpm + 2.0).clamp(60.0, 200.0);
                    return true;
                }

                for (i, ch_hit) in self.hits.channels.iter().enumerate() {
                    if ch_hit.mute_btn.contains(x, y) {
                        self.channels[i].muted = !self.channels[i].muted;
                        return true;
                    }
                    if ch_hit.solo_btn.contains(x, y) {
                        self.channels[i].solo = !self.channels[i].solo;
                        return true;
                    }
                    if ch_hit.arm_btn.contains(x, y) {
                        self.channels[i].armed = !self.channels[i].armed;
                        return true;
                    }
                    if ch_hit.fader_rect.inset_xy(-6.0, -4.0).contains(x, y) {
                        self.dragging_fader = Some(i);
                        let norm = (1.0 - (y - ch_hit.fader_rect.y) / ch_hit.fader_rect.h.max(1.0))
                            .clamp(0.0, 1.0);
                        self.channels[i].fader = norm;
                        return true;
                    }
                }
                false
            }
            UiEvent::PointerUp { .. } => {
                self.dragging_fader = None;
                true
            }
            UiEvent::KeyDown {
                key: Key::Named(NamedKey::Space),
                mods,
            } if mods.none() => {
                self.playing = !self.playing;
                true
            }
            _ => false,
        }
    }

    fn render(&mut self, ctx: &mut FrameCtx<'_>) {
        *ctx.theme = self.theme.clone();
        if self.playing {
            self.transport_secs += ctx.dt as f64;
            ctx.request_continuous_fx();
        }

        let (bands, master_l, master_r) = self.compute_meters_and_bands(ctx.time_s as f32);
        let theme = self.theme.clone();
        let safe = ctx.safe_rect();
        draw_atmospheric_backdrop(ctx.draw, &theme, safe, ctx.time_s as f32, self.playing);
        let pad = theme.spacing.pane_padding;
        let gap = theme.spacing.pane_gap;
        let inner = safe.inset(pad);

        // 1. Top Transport Bar
        let top_h = 52.0;
        let top_bar = Rect::new(inner.x, inner.y, inner.w, top_h);
        draw_panel(ctx.draw, &theme, top_bar, Elevation::Z1Pane);
        let tb_in = top_bar.inset_xy(12.0, 8.0);

        let title_spec = TextStyle::sans_bold(theme.sp(15.0), theme.palette.ink_strong);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "VELLUM STUDIO",
            tb_in.x,
            tb_in.y + 1.0,
            None,
            title_spec,
        );
        let sess_spec = TextStyle::mono(theme.sp(10.5), theme.palette.ink_muted);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "Midnight Tape Master · 48 kHz / 32-bit",
            tb_in.x,
            tb_in.y + 20.0,
            None,
            sess_spec,
        );

        // Transport buttons centered across the top bar (total cluster width = 484px)
        let cx = top_bar.center().x;
        let btn_y = tb_in.y + 3.0;
        let stop_r = Rect::new(cx - 242.0, btn_y, 36.0, 30.0);
        let play_r = Rect::new(stop_r.right() + 6.0, btn_y, 82.0, 30.0);
        let loop_r = Rect::new(play_r.right() + 6.0, btn_y, 64.0, 30.0);
        self.hits.stop_btn = stop_r;
        self.hits.play_btn = play_r;
        self.hits.loop_btn = loop_r;

        draw_button(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            stop_r,
            "",
            ButtonStyle::Soft,
            &ButtonState::new()
                .with_hovered(stop_r.contains_point(self.pointer))
                .with_icon_leading(CoreIcon::Refresh),
        );
        draw_button(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            play_r,
            if self.playing { "Pause" } else { "Play" },
            if self.playing {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Soft
            },
            &ButtonState::new()
                .with_hovered(play_r.contains_point(self.pointer))
                .with_icon_leading(if self.playing {
                    CoreIcon::Pause
                } else {
                    CoreIcon::Play
                }),
        );
        draw_button(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            loop_r,
            "Loop",
            if self.looping {
                ButtonStyle::Secondary
            } else {
                ButtonStyle::Ghost
            },
            &ButtonState::new().with_hovered(loop_r.contains_point(self.pointer)),
        );

        // BPM adjuster + SMPTE Timecode well
        let bpm_dec = Rect::new(loop_r.right() + 14.0, btn_y, 26.0, 30.0);
        let bpm_pill = Rect::new(bpm_dec.right() + 4.0, btn_y, 86.0, 30.0);
        let bpm_inc = Rect::new(bpm_pill.right() + 4.0, btn_y, 26.0, 30.0);
        self.hits.bpm_dec = bpm_dec;
        self.hits.bpm_inc = bpm_inc;

        draw_button(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            bpm_dec,
            "-",
            ButtonStyle::Soft,
            &ButtonState::new().with_hovered(bpm_dec.contains_point(self.pointer)),
        );
        draw_well(ctx.draw, &theme, bpm_pill, theme.radii.control);
        let bpm_str = format!("{:.1} BPM", self.bpm);
        let bpm_spec = TextStyle::mono(theme.sp(11.5), theme.palette.primary);
        let (bw, bh) = ctx.text.measure(&bpm_str, bpm_spec, None);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &bpm_str,
            bpm_pill.x + (bpm_pill.w - bw) * 0.5,
            bpm_pill.y + (bpm_pill.h - bh) * 0.5,
            None,
            bpm_spec,
        );
        draw_button(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            bpm_inc,
            "+",
            ButtonStyle::Soft,
            &ButtonState::new().with_hovered(bpm_inc.contains_point(self.pointer)),
        );

        let tc_r = Rect::new(bpm_inc.right() + 12.0, btn_y, 118.0, 30.0);
        draw_well(ctx.draw, &theme, tc_r, theme.radii.control);
        let tc_str = Self::format_timecode(self.transport_secs);
        let tc_spec = TextStyle::mono(theme.sp(12.5), theme.palette.success);
        let (tcw, tch) = ctx.text.measure(&tc_str, tc_spec, None);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &tc_str,
            tc_r.x + (tc_r.w - tcw) * 0.5,
            tc_r.y + (tc_r.h - tch) * 0.5,
            None,
            tc_spec,
        );

        // Right-side status badges
        let dsp_sz = measure_badge(ctx.text, &theme, "WGSL Pass");
        draw_badge(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            Point::new(tb_in.right() - dsp_sz.width, btn_y + (30.0 - dsp_sz.height) * 0.5),
            "WGSL Pass",
            Some(theme.palette.secondary),
        );

        // 2. Upper Analyzer Deck: Custom WGSL Spectrum/Oscilloscope Well + Master Bus Card
        let deck_y = top_bar.bottom() + gap;
        let deck_h = 194.0;
        let master_w = 276.0_f32.min(inner.w * 0.30);
        let spec_w = (inner.w - master_w - gap).max(240.0);

        let spec_outer = Rect::new(inner.x, deck_y, spec_w, deck_h);
        draw_well(ctx.draw, &theme, spec_outer, theme.radii.well);
        let spec_inner = spec_outer.inset(6.0);
        self.hits.spectrum_rect = spec_inner;

        // Interleave custom WGSL spectrum shader pass strictly inside the well clip rect!
        if let Some(pid) = self.spectrum_pipeline {
            let payload = SpectrumPayload {
                bpm: self.bpm,
                master_gain: self.master_fader.value,
                playing: if self.playing { 1.0 } else { 0.0 },
                peak_l: master_l,
                peak_r: master_r,
                _pad: [0.0; 3],
                bands,
            };
            ctx.draw.push_clip(spec_inner);
            ctx.draw
                .push_custom(pid, spec_inner, bytemuck::bytes_of(&payload));
            ctx.draw.pop_clip();
        }

        // Z-ordered HUD overlays drawn cleanly ON TOP of the custom WGSL shader pass!
        draw_badge(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            Point::new(spec_inner.x + 10.0, spec_inner.y + 8.0),
            "STEREO SPECTRUM + OSCILLOSCOPE · WGSL",
            Some(theme.palette.elevated.with_alpha(0.86)),
        );
        // Subtle dark translucent bottom frequency ruler strip drawn ON TOP of the WGSL pass
        let ruler_h = 20.0;
        let ruler_r = Rect::new(
            spec_inner.x,
            spec_inner.bottom() - ruler_h,
            spec_inner.w,
            ruler_h,
        );
        ctx.draw
            .rect(ruler_r, theme.palette.canvas.with_alpha(0.72));
        let freqs = ["60 Hz", "250 Hz", "1 kHz", "4 kHz", "16 kHz"];
        let freq_spec = TextStyle::mono(theme.sp(9.5), theme.palette.ink);
        for (fi, flbl) in freqs.iter().enumerate() {
            let (fw, fh) = ctx.text.measure(flbl, freq_spec, None);
            let fx = spec_inner.x + 16.0 + (spec_inner.w - 32.0 - fw) * (fi as f32 / 4.0);
            ctx.text.draw(
                ctx.draw,
                ctx.atlas,
                flbl,
                fx,
                ruler_r.y + (ruler_r.h - fh) * 0.5,
                None,
                freq_spec,
            );
        }

        // Master Bus Card with FX mode 2 Radial Loudness Gauge
        let master_card = Rect::new(spec_outer.right() + gap, deck_y, master_w, deck_h);
        draw_card(ctx.draw, &theme, master_card);
        let m_in = master_card.inset(12.0);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "MASTER BUS",
            m_in.x,
            m_in.y,
            None,
            TextStyle::sans_bold(theme.sp(11.5), theme.palette.ink_strong),
        );
        let lufs = -28.0 + ((master_l + master_r) * 0.5) * 18.0;
        let lufs_lbl = format!("{lufs:.1} LUFS");
        let lufs_spec = TextStyle::mono(theme.sp(10.5), theme.palette.primary);
        let (lw, _) = ctx.text.measure(&lufs_lbl, lufs_spec, None);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &lufs_lbl,
            m_in.right() - lw,
            m_in.y,
            None,
            lufs_spec,
        );

        let gauge_sz = 104.0;
        let group_w = gauge_sz + 26.0 + 36.0;
        let group_x = m_in.x + ((m_in.w - group_w) * 0.5).max(0.0);
        let gauge_r = Rect::new(group_x, m_in.y + 22.0, gauge_sz, gauge_sz);
        let loudness_01 = ((master_l + master_r) * 0.5).clamp(0.05, 0.98);
        let gauge_cfg = RadialGaugeConfig {
            thickness: 9.0,
            value_font_size: 22.0,
            subtitle_font_size: 10.0,
            show_percentage: true,
            accent_start: Some(theme.palette.success),
            accent_end: Some(theme.palette.primary),
        };
        draw_radial_gauge_with_config(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            gauge_r,
            loudness_01,
            "HEADROOM",
            &gauge_cfg,
        );

        // Stereo Master VU meters beside the gauge with L/R channel labels
        let vu_x = gauge_r.right() + 26.0;
        let vu_h = 92.0;
        let vu_y = m_in.y + 22.0;
        Self::draw_vu_bar(
            ctx.draw,
            &theme,
            Rect::new(vu_x, vu_y, 15.0, vu_h),
            master_l * 0.78,
            master_l,
        );
        Self::draw_vu_bar(
            ctx.draw,
            &theme,
            Rect::new(vu_x + 21.0, vu_y, 15.0, vu_h),
            master_r * 0.78,
            master_r,
        );
        let lr_spec = TextStyle::mono(theme.sp(9.5), theme.palette.ink_muted);
        ctx.text
            .draw(ctx.draw, ctx.atlas, "L", vu_x + 4.0, vu_y + vu_h + 3.0, None, lr_spec);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "R",
            vu_x + 25.0,
            vu_y + vu_h + 3.0,
            None,
            lr_spec,
        );

        // Master output fader slider along bottom of card
        let ms_r = Rect::new(m_in.x, m_in.bottom() - 24.0, m_in.w, 22.0);
        self.hits.master_slider = ms_r;
        draw_slider(
            ctx.draw,
            &theme,
            ms_r,
            self.master_fader.normalized(&self.master_cfg),
            self.master_fader.hovered,
            self.master_fader.dragging,
            false,
        );

        // 3. Lower 8-Channel Mixer Console
        let console_y = spec_outer.bottom() + gap;
        let console_h = (inner.bottom() - console_y).max(200.0);
        let console_r = Rect::new(inner.x, console_y, inner.w, console_h);
        draw_panel(ctx.draw, &theme, console_r, Elevation::Z1Pane);

        let con_in = console_r.inset(10.0);
        let ch_gap = 8.0;
        let ch_w = ((con_in.w - ch_gap * 7.0) / 8.0).max(80.0);

        for i in 0..self.channels.len() {
            let strip_r = Rect::new(
                con_in.x + i as f32 * (ch_w + ch_gap),
                con_in.y,
                ch_w,
                con_in.h,
            );
            draw_card(ctx.draw, &theme, strip_r);
            let ch = &self.channels[i];

            // Top semantic color accent bar
            ctx.draw.rect_rounded(
                Rect::new(strip_r.x + 1.0, strip_r.y + 1.0, strip_r.w - 2.0, 4.0),
                CornerRadii::top(theme.radii.card),
                ch.accent,
            );

            let s_in = strip_r.inset_xy(8.0, 10.0);
            let num_str = format!("{:02}", i + 1);
            ctx.text.draw(
                ctx.draw,
                ctx.atlas,
                &num_str,
                s_in.x,
                s_in.y,
                None,
                TextStyle::mono(theme.sp(10.0), theme.palette.ink_dim),
            );
            let name_spec = TextStyle::sans_semibold(theme.sp(12.5), theme.palette.ink_strong);
            ctx.text.draw_truncated(
                ctx.draw,
                ctx.atlas,
                ch.name,
                s_in.x + 20.0,
                s_in.y - 1.0,
                (s_in.w - 20.0).max(30.0),
                "…",
                name_spec,
            );

            // Pan control
            let pan_y = s_in.y + 22.0;
            let pan_lbl = if ch.pan.value.abs() < 0.05 {
                "PAN C".into()
            } else if ch.pan.value < 0.0 {
                format!("L{:02}", (-ch.pan.value * 100.0).round() as i32)
            } else {
                format!("R{:02}", (ch.pan.value * 100.0).round() as i32)
            };
            ctx.text.draw(
                ctx.draw,
                ctx.atlas,
                &pan_lbl,
                s_in.x,
                pan_y,
                None,
                TextStyle::mono(theme.sp(9.5), theme.palette.ink_muted),
            );
            let pan_r = Rect::new(s_in.x, pan_y + 13.0, s_in.w, 18.0);
            self.hits.channels[i].pan_rect = pan_r;
            draw_slider(
                ctx.draw,
                &theme,
                pan_r,
                ch.pan.normalized(&self.pan_cfg),
                ch.pan.hovered,
                ch.pan.dragging,
                false,
            );

            // Mute / Solo / Arm buttons
            let msr_y = pan_r.bottom() + 8.0;
            let msr_gap = 4.0;
            let msr_w = ((s_in.w - msr_gap * 2.0) / 3.0).max(20.0);
            let msr_h = 24.0;
            let m_r = Rect::new(s_in.x, msr_y, msr_w, msr_h);
            let s_r = Rect::new(m_r.right() + msr_gap, msr_y, msr_w, msr_h);
            let a_r = Rect::new(s_r.right() + msr_gap, msr_y, msr_w, msr_h);
            self.hits.channels[i].mute_btn = m_r;
            self.hits.channels[i].solo_btn = s_r;
            self.hits.channels[i].arm_btn = a_r;

            let draw_msr = |dl: &mut DrawList,
                            text: &mut TextEngine,
                            atlas: &mut TextureAtlas,
                            r: Rect,
                            lbl: &str,
                            active: bool,
                            active_col: Color| {
                let bg = if active { active_col } else { theme.palette.well };
                let fg = if active {
                    theme.palette.ink_on_primary
                } else {
                    theme.palette.ink_muted
                };
                dl.rect_bordered(
                    r,
                    4.0,
                    bg,
                    1.0,
                    if active {
                        active_col
                    } else {
                        theme.surfaces.control.border_color
                    },
                );
                let sp = TextStyle::sans_bold(theme.sp(10.5), fg);
                let (tw, th) = text.measure(lbl, sp, None);
                text.draw(
                    dl,
                    atlas,
                    lbl,
                    r.x + (r.w - tw) * 0.5,
                    r.y + (r.h - th) * 0.5,
                    None,
                    sp,
                );
            };
            draw_msr(ctx.draw, ctx.text, ctx.atlas, m_r, "M", ch.muted, theme.palette.warning);
            draw_msr(ctx.draw, ctx.text, ctx.atlas, s_r, "S", ch.solo, theme.palette.primary);
            draw_msr(ctx.draw, ctx.text, ctx.atlas, a_r, "R", ch.armed, theme.palette.danger);

            // Vertical Fader + Dual-Bar Stereo Peak/RMS VU Meter (centered in channel strip)
            let well_y = msr_y + msr_h + 10.0;
            let well_h = (s_in.bottom() - well_y - 24.0).max(70.0);
            let bar_w = 13.0_f32.min(((s_in.w * 0.34 - 3.0) * 0.5).max(6.0));
            let meter_pair_w = bar_w * 2.0 + 3.0;
            let fader_w = (s_in.w * 0.44).clamp(36.0, 50.0);
            let inner_gap = 12.0;
            let group_w = fader_w + inner_gap + meter_pair_w;
            let group_x = s_in.x + ((s_in.w - group_w) * 0.5).max(0.0);
            let fader_area = Rect::new(group_x, well_y, fader_w, well_h);
            self.hits.channels[i].fader_rect = fader_area;

            // Recessed vertical fader slot + tick marks
            let slot_x = fader_area.center().x - 3.0;
            draw_well(
                ctx.draw,
                &theme,
                Rect::new(slot_x, fader_area.y, 6.0, fader_area.h),
                3.0,
            );
            for t_i in 0..=4 {
                let ty = fader_area.y + fader_area.h * (t_i as f32 / 4.0);
                ctx.draw.rect(
                    Rect::new(fader_area.x + 2.0, ty, 6.0, 1.0),
                    theme.palette.ink_dim.with_alpha(0.45),
                );
            }
            // Active gain highlight below fader cap
            let cap_h = 20.0;
            let cap_w = (fader_area.w - 4.0).clamp(22.0, 34.0);
            let travel = (fader_area.h - cap_h).max(1.0);
            let cap_y = fader_area.y + (1.0 - ch.fader.clamp(0.0, 1.0)) * travel;
            let fill_y = cap_y + cap_h * 0.5;
            ctx.draw.round_rect(
                Rect::new(slot_x + 1.0, fill_y, 4.0, (fader_area.bottom() - fill_y).max(0.0)),
                2.0,
                ch.accent.mul_alpha(0.75),
            );
            // Tactile fader cap
            let cap_r = Rect::new(fader_area.center().x - cap_w * 0.5, cap_y, cap_w, cap_h);
            ctx.draw.rect_shadow(
                cap_r,
                4.0,
                theme.palette.elevated.lighten(0.08),
                theme.palette.card,
                theme.palette.shadow_deep,
                0.0,
                2.0,
                6.0,
                0.0,
                0.08,
                0.0,
                1.0,
                if self.dragging_fader == Some(i) {
                    theme.palette.primary
                } else {
                    theme.surfaces.z3_elevated.border_color
                },
                false,
            );
            // Center indicator line on fader cap
            ctx.draw.rect(
                Rect::new(cap_r.x + 4.0, cap_r.center().y - 1.0, cap_r.w - 8.0, 2.0),
                ch.accent,
            );

            // Stereo L/R VU meters right next to the fader
            let meter_x = fader_area.right() + inner_gap;
            Self::draw_vu_bar(
                ctx.draw,
                &theme,
                Rect::new(meter_x, well_y, bar_w, well_h),
                ch.rms_l,
                ch.peak_l,
            );
            Self::draw_vu_bar(
                ctx.draw,
                &theme,
                Rect::new(meter_x + bar_w + 3.0, well_y, bar_w, well_h),
                ch.rms_r,
                ch.peak_r,
            );

            // Bottom dB readout
            let db_str = Self::format_db(ch.fader);
            let db_spec = TextStyle::mono(theme.sp(10.5), theme.palette.ink);
            let (dw, dh) = ctx.text.measure(&db_str, db_spec, None);
            ctx.text.draw(
                ctx.draw,
                ctx.atlas,
                &db_str,
                strip_r.x + (strip_r.w - dw) * 0.5,
                s_in.bottom() - dh,
                None,
                db_spec,
            );
        }

        // Semantic accessibility tree for transport controls and master slider
        if !self.hits.play_btn.is_empty() {
            ctx.a11y.push(
                A11yNode::new(
                    FocusId::from_str("mixer:play"),
                    A11yRole::Button,
                    if self.playing { "Pause" } else { "Play" },
                    self.hits.play_btn,
                )
                .with_checked(self.playing),
            );
        }
        if !self.hits.stop_btn.is_empty() {
            ctx.a11y.push(A11yNode::new(
                FocusId::from_str("mixer:stop"),
                A11yRole::Button,
                "Stop",
                self.hits.stop_btn,
            ));
        }
        if !self.hits.loop_btn.is_empty() {
            ctx.a11y.push(
                A11yNode::new(
                    FocusId::from_str("mixer:loop"),
                    A11yRole::Toggle,
                    "Loop",
                    self.hits.loop_btn,
                )
                .with_checked(self.looping),
            );
        }
        if !self.hits.master_slider.is_empty() {
            ctx.a11y.push(
                A11yNode::new(
                    FocusId::from_str("mixer:master_fader"),
                    A11yRole::Slider,
                    "Master Fader",
                    self.hits.master_slider,
                )
                .with_value(format!("{:.2}", self.master_fader.value)),
            );
        }
    }

    fn devtools_state(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "app": "StudioMixerApp",
            "playing": self.playing,
            "looping": self.looping,
            "bpm": self.bpm,
            "transport_secs": self.transport_secs,
            "master_fader": self.master_fader.value,
            "channels": self.channels.len(),
        }))
    }

    fn on_devtools_command(
        &mut self,
        command: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        match command {
            "toggle_play" => {
                self.playing = !self.playing;
                Ok(serde_json::json!({ "playing": self.playing }))
            }
            "set_bpm" => {
                let bpm = args
                    .get("bpm")
                    .and_then(|v| v.as_f64())
                    .ok_or_else(|| "set_bpm requires numeric `bpm`".to_string())?
                    as f32;
                self.bpm = bpm.clamp(40.0, 240.0);
                Ok(serde_json::json!({ "bpm": self.bpm }))
            }
            other => Err(format!(
                "Unknown StudioMixerApp command '{other}'. Supported: toggle_play, set_bpm"
            )),
        }
    }
}

// ===========================================================================
// 3. DashboardApp — Light-Mode Responsive Analytics Dashboard (`Daylight Paper`)
// ===========================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ServiceStatus {
    Healthy,
    Degraded,
    Alert,
}

impl ServiceStatus {
    const fn label(self) -> &'static str {
        match self {
            Self::Healthy => "Healthy",
            Self::Degraded => "Degraded",
            Self::Alert => "Alert",
        }
    }

    const fn sort_rank(self) -> u8 {
        match self {
            Self::Alert => 0,
            Self::Degraded => 1,
            Self::Healthy => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum SortColumn {
    #[default]
    Id,
    Service,
    Region,
    Latency,
    Rps,
    Status,
}

#[derive(Debug, Clone)]
struct TelemetryRow {
    id: u32,
    service: String,
    region: &'static str,
    latency_ms: f32,
    rps: u32,
    status: ServiceStatus,
}

#[derive(Debug, Clone, Default)]
struct DashboardHits {
    viewport: Rect,
    tab_layout: TabBarLayout,
    search_rect: Rect,
    search_hit: TextInputHitMap,
    range_trigger: Rect,
    split_bounds: Rect,
    status_seg: Rect,
    col_headers: [(SortColumn, Rect); 6],
    table_vp: Rect,
    visible_rows: Vec<(usize, Rect)>,
}

/// Crisp light-mode responsive analytics dashboard using [`Theme::daylight_paper`],
/// featuring KPI cards, 3 FX mode 2 radial gauges, a resizable [`SplitPane`], live search
/// filtering, column sorting, and a 10,000-row [`VirtualList`] telemetry table.
pub struct DashboardApp {
    theme: Theme,
    tabs: Vec<TabItem>,
    tab_state: TabBarState,
    search_input: TextInputState,
    range_options: Vec<DropdownOption>,
    range_state: DropdownState,

    split_cfg: SplitPaneConfig,
    split_state: SplitPaneState,

    all_rows: Vec<TelemetryRow>,
    filtered_indices: Vec<usize>,
    status_filter: usize, // 0=All, 1=Healthy, 2=Degraded, 3=Alert
    sort_col: SortColumn,
    sort_asc: bool,
    vlist_state: VirtualListState,
    selected_row_id: Option<u32>,
    hovered_visible_idx: Option<usize>,

    pointer: Point,
    hits: DashboardHits,
}

impl Default for DashboardApp {
    fn default() -> Self {
        Self::new()
    }
}

impl DashboardApp {
    pub const TOTAL_ROWS: usize = 10_000;

    pub fn new() -> Self {
        let services = [
            "auth-gateway",
            "edge-proxy",
            "ledger-core",
            "media-transcode",
            "search-index",
            "billing-sync",
            "realtime-hub",
            "ml-ranker",
            "event-bus",
            "cache-mesh",
        ];
        let regions = [
            "us-east-1",
            "us-west-2",
            "eu-west-1",
            "eu-central-1",
            "ap-northeast-1",
            "ap-south-1",
        ];

        let mut all_rows = Vec::with_capacity(Self::TOTAL_ROWS);
        let mut seed: u32 = 0x51A7_9E3B;
        for i in 0..Self::TOTAL_ROWS {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let svc = services[i % services.len()];
            let shard = (i / services.len()) % 64 + 1;
            let region = regions[(seed as usize >> 8) % regions.len()];
            let status_roll = (seed >> 16) % 100;
            let status = if i == 4 || status_roll < 4 {
                ServiceStatus::Alert
            } else if i == 2 || status_roll < 15 {
                ServiceStatus::Degraded
            } else {
                ServiceStatus::Healthy
            };
            let base_lat = match status {
                ServiceStatus::Healthy => 6.0 + ((seed >> 20) % 260) as f32 * 0.1,
                ServiceStatus::Degraded => 42.0 + ((seed >> 20) % 850) as f32 * 0.1,
                ServiceStatus::Alert => 145.0 + ((seed >> 20) % 1800) as f32 * 0.1,
            };
            let rps = 180 + ((seed >> 4) % 9_400);
            all_rows.push(TelemetryRow {
                id: (i + 1) as u32,
                service: format!("{svc}-{shard:02}"),
                region,
                latency_ms: (base_lat * 10.0).round() * 0.1,
                rps,
                status,
            });
        }
        let filtered_indices: Vec<usize> = (0..Self::TOTAL_ROWS).collect();

        Self {
            theme: Theme::daylight_paper(),
            tabs: vec![
                TabItem::new("overview", "Overview").with_icon(CoreIcon::Grid),
                TabItem::new("services", "Services")
                    .with_icon(CoreIcon::Layers)
                    .with_badge("10k"),
                TabItem::new("incidents", "Incidents")
                    .with_icon(CoreIcon::Warning)
                    .with_badge("3"),
            ],
            tab_state: TabBarState::new(0),
            search_input: TextInputState::new("Filter services or regions..."),
            range_options: vec![
                DropdownOption::new("15m", "Last 15 min"),
                DropdownOption::new("1h", "Last 1 hour"),
                DropdownOption::new("24h", "Last 24 hours"),
                DropdownOption::new("7d", "Last 7 days"),
            ],
            range_state: DropdownState::new(Some(1)),

            split_cfg: SplitPaneConfig::horizontal(280.0, 420.0).with_divider_thickness(8.0),
            split_state: SplitPaneState::new(0.33),

            all_rows,
            filtered_indices,
            status_filter: 0,
            sort_col: SortColumn::Id,
            sort_asc: true,
            vlist_state: VirtualListState::uniform(Self::TOTAL_ROWS, 36.0),
            selected_row_id: Some(1),
            hovered_visible_idx: None,

            pointer: Point::ZERO,
            hits: DashboardHits::default(),
        }
    }

    /// Recommended desktop [`AppConfig`] for launching [`DashboardApp`].
    pub fn default_config() -> AppConfig {
        AppConfig::new("Vellum Analytics — Telemetry Dashboard")
            .with_initial_size(Size::new(1280.0, 800.0))
            .with_min_size(Some(Size::new(840.0, 600.0)))
    }

    /// Total backing rows in the telemetry table.
    pub fn total_row_count(&self) -> usize {
        self.all_rows.len()
    }

    /// Number of rows matching the active search query & status filter.
    pub fn filtered_row_count(&self) -> usize {
        self.filtered_indices.len()
    }

    /// Updates the search query and re-filters/re-sorts the 10,000-row table.
    pub fn set_search_query(&mut self, query: &str) {
        self.search_input.set_value(query);
        self.rebuild_filtered_rows();
    }

    fn rebuild_filtered_rows(&mut self) {
        let needle = self.search_input.value.trim().to_ascii_lowercase();
        let tab_incidents_only = self.tab_state.active_index == 2;
        self.filtered_indices.clear();

        for (idx, row) in self.all_rows.iter().enumerate() {
            if tab_incidents_only && row.status == ServiceStatus::Healthy {
                continue;
            }
            let status_ok = match self.status_filter {
                1 => row.status == ServiceStatus::Healthy,
                2 => row.status == ServiceStatus::Degraded,
                3 => row.status == ServiceStatus::Alert,
                _ => true,
            };
            if !status_ok {
                continue;
            }
            if !needle.is_empty() {
                let svc_match = row.service.to_ascii_lowercase().contains(&needle);
                let reg_match = row.region.contains(&needle);
                let id_match = row.id.to_string().contains(&needle);
                if !svc_match && !reg_match && !id_match {
                    continue;
                }
            }
            self.filtered_indices.push(idx);
        }

        let rows = &self.all_rows;
        let col = self.sort_col;
        let asc = self.sort_asc;
        self.filtered_indices.sort_by(|&a, &b| {
            let ra = &rows[a];
            let rb = &rows[b];
            let ord = match col {
                SortColumn::Id => ra.id.cmp(&rb.id),
                SortColumn::Service => ra.service.cmp(&rb.service),
                SortColumn::Region => ra.region.cmp(rb.region),
                SortColumn::Latency => ra
                    .latency_ms
                    .partial_cmp(&rb.latency_ms)
                    .unwrap_or(Ordering::Equal),
                SortColumn::Rps => ra.rps.cmp(&rb.rps),
                SortColumn::Status => ra.status.sort_rank().cmp(&rb.status.sort_rank()),
            };
            if asc { ord } else { ord.reverse() }
        });

        self.vlist_state
            .set_uniform(self.filtered_indices.len(), 36.0);
        self.vlist_state.scroll.reset_top();
    }

    fn range_metrics(&self) -> (f32, f32, f32, &'static str, &'static str, &'static str) {
        match self.range_state.selected_index.unwrap_or(1) {
            0 => (0.62, 0.78, 0.99, "51.4k", "16.2 ms", "0.05%"),
            2 => (0.74, 0.89, 0.98, "44.8k", "21.8 ms", "0.11%"),
            3 => (0.69, 0.82, 0.99, "42.1k", "19.7 ms", "0.09%"),
            _ => (0.68, 0.84, 0.99, "48.2k", "18.4 ms", "0.08%"),
        }
    }
}

impl VellumApp for DashboardApp {
    fn init(&mut self, ctx: &mut InitCtx<'_>) {
        *ctx.theme = self.theme.clone();
    }

    fn on_event(&mut self, event: UiEvent, _ctx: &mut EventCtx<'_>) -> bool {
        if handle_dropdown_event(
            &event,
            self.hits.range_trigger,
            self.hits.viewport,
            &self.range_options,
            &mut self.range_state,
            false,
        )
        .is_some()
        {
            return true;
        }
        if self.range_state.open && matches!(event, UiEvent::PointerDown { .. }) {
            return true;
        }

        // Resizable split pane divider
        let split_cur = SplitPane::handle_event(
            &event,
            self.hits.split_bounds,
            &self.split_cfg,
            &mut self.split_state,
        );
        if self.split_state.dragging {
            return true;
        }
        let _ = split_cur;

        // Virtual table scrolling
        if VirtualList::handle_event(&event, self.hits.table_vp, &mut self.vlist_state) {
            return true;
        }

        // Top tabs
        if handle_tabs_event(&event, &self.hits.tab_layout, &self.tabs, &mut self.tab_state)
            .is_some()
        {
            self.rebuild_filtered_rows();
            return true;
        }

        // Search input editing
        if self.search_input.focused {
            let act = self.search_input.handle_event(&event, false);
            if act != TextInputAction::None {
                self.rebuild_filtered_rows();
                return true;
            }
        }

        match event {
            UiEvent::PointerMove { x, y } => {
                self.pointer = Point::new(x, y);
                self.hovered_visible_idx = self
                    .hits
                    .visible_rows
                    .iter()
                    .find(|(_, r)| r.contains(x, y))
                    .map(|(idx, _)| *idx);
                true
            }
            UiEvent::PointerDown {
                x,
                y,
                button: MouseButton::Left,
            } => {
                self.pointer = Point::new(x, y);
                if self.hits.search_rect.contains(x, y) {
                    let b = self.hits.search_hit.hit_test_xy(x, y);
                    self.search_input.on_pointer_click(b, 1, false);
                    return true;
                } else {
                    self.search_input.focused = false;
                }

                // Status filter segmented control
                if self.hits.status_seg.contains(x, y) {
                    let frac =
                        ((x - self.hits.status_seg.x) / self.hits.status_seg.w.max(1.0))
                            .clamp(0.0, 0.999);
                    self.status_filter = (frac * 4.0) as usize;
                    self.rebuild_filtered_rows();
                    return true;
                }

                // Sortable column headers
                for (col, rect) in self.hits.col_headers {
                    if rect.contains(x, y) {
                        if self.sort_col == col {
                            self.sort_asc = !self.sort_asc;
                        } else {
                            self.sort_col = col;
                            self.sort_asc = true;
                        }
                        self.rebuild_filtered_rows();
                        return true;
                    }
                }

                // Table row selection
                if let Some((vis_idx, _)) = self
                    .hits
                    .visible_rows
                    .iter()
                    .find(|(_, r)| r.contains(x, y))
                {
                    if let Some(&row_idx) = self.filtered_indices.get(*vis_idx) {
                        self.selected_row_id = Some(self.all_rows[row_idx].id);
                    }
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    fn render(&mut self, ctx: &mut FrameCtx<'_>) {
        *ctx.theme = self.theme.clone();
        if self.vlist_state.step(ctx.dt) {
            ctx.request_animation();
        }

        let theme = self.theme.clone();
        let safe = ctx.safe_rect();
        self.hits.viewport = safe;
        draw_atmospheric_backdrop(ctx.draw, &theme, safe, ctx.time_s as f32, false);
        let pad = 16.0;
        let gap = 14.0;
        let inner = safe.inset(pad);

        // 1. Top Header Bar (Brand + Tabs + Search Input + Time-Range Dropdown)
        let hdr_h = 58.0;
        let hdr_r = Rect::new(inner.x, inner.y, inner.w, hdr_h);
        draw_panel(ctx.draw, &theme, hdr_r, Elevation::Z1Pane);
        let h_in = hdr_r.inset_xy(16.0, 10.0);

        let brand_spec = TextStyle::sans_bold(theme.sp(16.0), theme.palette.ink_strong);
        let (bw, bh) = ctx.text.measure("Vellum Analytics", brand_spec, None);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "Vellum Analytics",
            h_in.x,
            h_in.y + (h_in.h - bh) * 0.5,
            None,
            brand_spec,
        );
        let live_sz = measure_badge(ctx.text, &theme, "Live");
        let live_b = draw_badge(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            Point::new(h_in.x + bw + 8.0, h_in.y + (h_in.h - live_sz.height) * 0.5),
            "Live",
            Some(theme.palette.success),
        );

        let tabs_x = live_b.right() + 20.0;
        let tabs_w = (h_in.w * 0.30).clamp(240.0, 340.0);
        let tabs_r = Rect::new(tabs_x, h_in.y, tabs_w, h_in.h);
        self.hits.tab_layout = draw_tabs(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            tabs_r,
            &self.tabs,
            &self.tab_state,
            None,
        );

        let range_w = 152.0;
        let range_r = Rect::new(h_in.right() - range_w, h_in.y + 1.0, range_w, 36.0);
        self.hits.range_trigger = range_r;
        draw_dropdown_trigger(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            range_r,
            &self.range_options,
            &self.range_state,
            "Range",
            false,
        );

        let search_w = (range_r.x - tabs_r.right() - 28.0).clamp(160.0, 290.0);
        let search_r = Rect::new(range_r.x - search_w - 12.0, h_in.y + 1.0, search_w, 36.0);
        self.hits.search_rect = search_r;
        let search_opts = TextInputDrawOptions::new()
            .with_style(TextInputStyle::Elevated)
            .with_caret_blink_alpha(if self.search_input.focused { 1.0 } else { 0.0 });
        self.hits.search_hit = draw_text_input(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            search_r,
            &mut self.search_input,
            &search_opts,
        );

        // 2. KPI Summary Cards Row
        let (cpu_pct, tput_pct, sla_pct, rps_lbl, p99_lbl, err_lbl) = self.range_metrics();
        let kpi_y = hdr_r.bottom() + gap;
        let kpi_h = 90.0;
        let kpi_w = (inner.w - gap * 3.0) / 4.0;
        let kpis: [(&str, &str, &str, Color); 4] = [
            ("Requests / sec", rps_lbl, "+12.4%", theme.palette.success),
            ("P99 Latency", p99_lbl, "-3.1 ms", theme.palette.success),
            ("Error Rate", err_lbl, "Nominal", theme.palette.info),
            ("Indexed Rows", "10,000", "O(visible)", theme.palette.primary),
        ];
        for (i, (label, value, delta, accent)) in kpis.iter().enumerate() {
            let kr = Rect::new(inner.x + i as f32 * (kpi_w + gap), kpi_y, kpi_w, kpi_h);
            draw_card(ctx.draw, &theme, kr);
            let k_in = kr.inset(14.0);
            ctx.text.draw(
                ctx.draw,
                ctx.atlas,
                label,
                k_in.x,
                k_in.y,
                None,
                TextStyle::sans_medium(theme.sp(theme.typography.caption), theme.palette.ink_muted),
            );
            let val_spec = TextStyle::sans_bold(theme.sp(24.0), theme.palette.ink_strong);
            ctx.text.draw(
                ctx.draw,
                ctx.atlas,
                value,
                k_in.x,
                k_in.y + 24.0,
                None,
                val_spec,
            );
            let d_sz = measure_badge(ctx.text, &theme, delta);
            draw_badge(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                &theme,
                Point::new(k_in.right() - d_sz.width, k_in.bottom() - d_sz.height - 2.0),
                delta,
                Some(*accent),
            );
        }

        // 3. Main Split-Pane Telemetry Area
        let split_y = kpi_y + kpi_h + gap;
        let split_bounds = Rect::new(inner.x, split_y, inner.w, (inner.bottom() - split_y).max(260.0));
        self.hits.split_bounds = split_bounds;
        let split_rects = SplitPane::layout(split_bounds, &self.split_cfg, &self.split_state);

        // Left Pane: 3 Radial Gauges (CPU, Throughput, SLA) + Regional Bars
        draw_panel(ctx.draw, &theme, split_rects.first, Elevation::Z1Pane);
        let l_in = split_rects.first.inset(16.0);
        let l_hdr = draw_section_label(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            l_in.origin(),
            "Cluster Health",
            Some("Live GPU FX Mode 2 Radial Gauges"),
        );

        let g_y = l_in.y + l_hdr + 14.0;
        let g_gap = 18.0;
        let g_sz = ((l_in.w - g_gap) * 0.5).clamp(96.0, 146.0);
        let top_pair_w = g_sz * 2.0 + g_gap;
        let top_pair_x = l_in.x + ((l_in.w - top_pair_w) * 0.5).max(0.0);

        let g1_r = Rect::new(top_pair_x, g_y, g_sz, g_sz);
        let g2_r = Rect::new(top_pair_x + g_sz + g_gap, g_y, g_sz, g_sz);
        let g3_r = Rect::new(l_in.x + (l_in.w - g_sz) * 0.5, g_y + g_sz + 18.0, g_sz, g_sz);

        // FX Mode 2 now handles light/dark track polarity natively inside the shader.
        let mk_cfg = |accent: Color| RadialGaugeConfig {
            thickness: 9.5,
            value_font_size: 24.0,
            subtitle_font_size: 10.5,
            show_percentage: true,
            accent_start: Some(accent.darken(0.08)),
            accent_end: Some(accent.lighten(0.06)),
        };
        for (gr, pct, lbl, accent) in [
            (g1_r, cpu_pct, "CPU LOAD", theme.palette.primary),
            (g2_r, tput_pct, "THROUGHPUT", theme.palette.secondary),
            (g3_r, sla_pct, "SLA UPTIME", theme.palette.success),
        ] {
            draw_radial_gauge_with_config(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                &theme,
                gr,
                pct,
                lbl,
                &mk_cfg(accent),
            );
        }

        // Regional capacity bars below the gauges
        let mut bar_y = g3_r.bottom() + 22.0;
        let regions_bar = [
            ("us-east-1 · 14.2 ms", 0.78),
            ("eu-west-1 · 19.8 ms", 0.64),
            ("ap-northeast-1 · 27.1 ms", 0.52),
        ];
        for (rlbl, pct) in regions_bar {
            if bar_y + 30.0 > l_in.bottom() {
                break;
            }
            draw_progress_bar_labeled(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                &theme,
                Rect::new(l_in.x, bar_y, l_in.w, 28.0),
                pct,
                Some(rlbl),
                true,
                None,
            );
            bar_y += 38.0;
        }

        // Draggable SplitPane Divider
        SplitPane::draw_divider(ctx.draw, &theme, split_rects, &self.split_state);

        // Right Pane: Sortable / Filterable 10,000-Row Virtualized Data Table
        draw_panel(ctx.draw, &theme, split_rects.second, Elevation::Z1Pane);
        let r_in = split_rects.second.inset(16.0);

        // Toolbar: Title + Filtered count badge + Status Segmented Filter
        let t_spec = TextStyle::sans_semibold(theme.sp(theme.typography.h3), theme.palette.ink_strong);
        let (ttw, tth) = ctx.text.measure("Service Telemetry", t_spec, None);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "Service Telemetry",
            r_in.x,
            r_in.y + 5.0,
            None,
            t_spec,
        );
        let count_n = self.filtered_indices.len();
        let count_lbl = if count_n >= 1000 {
            format!("{},{:03} / 10,000", count_n / 1000, count_n % 1000)
        } else {
            format!("{count_n} / 10,000")
        };
        let c_sz = measure_badge(ctx.text, &theme, &count_lbl);
        draw_badge(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            Point::new(r_in.x + ttw + 10.0, r_in.y + 5.0 + (tth - c_sz.height) * 0.5),
            &count_lbl,
            Some(theme.palette.primary_soft),
        );

        let seg_w = 272.0_f32.min((r_in.w - ttw - c_sz.width - 28.0).max(160.0));
        let seg_r = Rect::new(r_in.right() - seg_w, r_in.y, seg_w, 32.0);
        self.hits.status_seg = seg_r;
        let seg_pos = ctx.anim.animate(
            AnimBank::key("dashboard:status_seg"),
            self.status_filter as f32,
            theme.motion.snappy.stiffness,
            theme.motion.snappy.damping,
        );
        draw_segmented_animated(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            seg_r,
            &["All", "Healthy", "Degraded", "Alert"],
            seg_pos,
        );

        // Sortable Column Header Strip
        let hdr_row_y = seg_r.bottom() + 12.0;
        let hdr_row_h = 32.0;
        let table_w = (r_in.w - 10.0).max(200.0);
        let col_fracs: [(SortColumn, &str, f32); 6] = [
            (SortColumn::Id, "ID", 0.10),
            (SortColumn::Service, "Service", 0.27),
            (SortColumn::Region, "Region", 0.20),
            (SortColumn::Latency, "P99", 0.14),
            (SortColumn::Rps, "Req/s", 0.13),
            (SortColumn::Status, "Status", 0.16),
        ];

        ctx.draw
            .round_rect(Rect::new(r_in.x, hdr_row_y, r_in.w, hdr_row_h), 8.0, theme.palette.well);

        let mut cx = r_in.x;
        let mut col_rects = [Rect::ZERO; 6];
        for (i, (col, label, frac)) in col_fracs.iter().enumerate() {
            let cw = table_w * *frac;
            let cr = Rect::new(cx, hdr_row_y, cw, hdr_row_h);
            col_rects[i] = cr;
            self.hits.col_headers[i] = (*col, cr);
            let active = self.sort_col == *col;
            let h_spec = TextStyle::sans_semibold(
                theme.sp(11.5),
                if active {
                    theme.palette.primary
                } else {
                    theme.palette.ink_muted
                },
            );
            let (lw, lh) = ctx.text.measure(label, h_spec, None);
            ctx.text.draw(
                ctx.draw,
                ctx.atlas,
                label,
                cr.x + 8.0,
                cr.y + (cr.h - lh) * 0.5,
                None,
                h_spec,
            );
            if active {
                let ico = if self.sort_asc {
                    CoreIcon::ChevronUp
                } else {
                    CoreIcon::ChevronDown
                };
                ctx.draw.icon(
                    ctx.atlas,
                    ctx.icons,
                    ico,
                    Rect::new(cr.x + 12.0 + lw, cr.y + (cr.h - 12.0) * 0.5, 12.0, 12.0),
                    theme.palette.primary,
                );
            }
            cx += cw;
        }

        // Virtualized 10,000-row Table Body
        let table_vp = Rect::new(
            r_in.x,
            hdr_row_y + hdr_row_h + 4.0,
            r_in.w,
            (r_in.bottom() - (hdr_row_y + hdr_row_h + 4.0)).max(80.0),
        );
        self.hits.table_vp = table_vp;
        self.hits.visible_rows.clear();

        let all_rows = &self.all_rows;
        let filtered = &self.filtered_indices;
        let selected_id = self.selected_row_id;
        let hovered_idx = self.hovered_visible_idx;
        let vis_out = &mut self.hits.visible_rows;
        let text = &mut *ctx.text;
        let atlas = &mut *ctx.atlas;
        let icons = &*ctx.icons;

        draw_virtual_list(ctx.draw, &theme, table_vp, &mut self.vlist_state, |dl, vrow| {
            let Some(&data_idx) = filtered.get(vrow.index) else {
                return;
            };
            let item = &all_rows[data_idx];
            vis_out.push((vrow.index, vrow.rect));

            let is_sel = selected_id == Some(item.id);
            let is_hov = hovered_idx == Some(vrow.index);
            let row_bg = if is_sel {
                theme.palette.selection
            } else if is_hov {
                theme.surfaces.button_hover.top
            } else if vrow.index % 2 == 0 {
                theme.palette.card
            } else {
                theme.palette.pane
            };
            let r_draw = Rect::new(vrow.rect.x, vrow.rect.y, table_w, vrow.rect.h - 1.0);
            dl.round_rect(r_draw, 6.0, row_bg);

            let cy = vrow.rect.y;
            let rh = vrow.rect.h;
            let mono_spec = TextStyle::mono(theme.sp(11.5), theme.palette.ink_muted);
            let body_spec = TextStyle::sans_medium(theme.sp(12.2), theme.palette.ink);

            // Col 0: ID
            let id_s = format!("#{:05}", item.id);
            let (_, ih) = text.measure(&id_s, mono_spec, None);
            text.draw(dl, atlas, &id_s, col_rects[0].x + 8.0, cy + (rh - ih) * 0.5, None, mono_spec);

            // Col 1: Service
            let (_, sh) = text.measure(&item.service, body_spec, None);
            text.draw_truncated(
                dl,
                atlas,
                &item.service,
                col_rects[1].x + 8.0,
                cy + (rh - sh) * 0.5,
                (col_rects[1].w - 14.0).max(20.0),
                "…",
                body_spec,
            );

            // Col 2: Region pill
            let reg_sz = measure_badge(text, &theme, item.region);
            draw_badge(
                dl,
                text,
                atlas,
                &theme,
                Point::new(col_rects[2].x + 6.0, cy + (rh - reg_sz.height) * 0.5),
                item.region,
                Some(theme.palette.well),
            );

            // Col 3: Latency
            let lat_s = format!("{:.1} ms", item.latency_ms);
            let lat_col = if item.latency_ms > 100.0 {
                theme.palette.danger
            } else if item.latency_ms > 40.0 {
                theme.palette.warning
            } else {
                theme.palette.ink
            };
            let lat_spec = TextStyle::mono(theme.sp(11.5), lat_col);
            let (_, lh) = text.measure(&lat_s, lat_spec, None);
            text.draw(dl, atlas, &lat_s, col_rects[3].x + 8.0, cy + (rh - lh) * 0.5, None, lat_spec);

            // Col 4: RPS
            let rps_s = format!("{}", item.rps);
            text.draw(dl, atlas, &rps_s, col_rects[4].x + 8.0, cy + (rh - ih) * 0.5, None, mono_spec);

            // Col 5: Status pill with semantic icon + label (non-color-only channel)
            let st_lbl = item.status.label();
            let st_tone = match item.status {
                ServiceStatus::Healthy => SeverityTone::Ok,
                ServiceStatus::Degraded => SeverityTone::Warning,
                ServiceStatus::Alert => SeverityTone::Critical,
            };
            let st_sz = measure_status_pill(text, &theme, st_lbl);
            draw_status_pill(
                dl,
                text,
                atlas,
                icons,
                &theme,
                Point::new(col_rects[5].x + 8.0, cy + (rh - st_sz.height) * 0.5),
                st_tone,
                st_lbl,
            );
        });

        // 4. Time-Range Dropdown Menu strictly last in Z-order
        if self.range_state.open {
            draw_dropdown_menu(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                ctx.icons,
                &theme,
                self.hits.range_trigger,
                safe,
                &self.range_options,
                &self.range_state,
            );
        }

        // Semantic accessibility tree for Dashboard filters & controls
        if !self.hits.search_rect.is_empty() {
            ctx.a11y.push(
                A11yNode::new(
                    FocusId::from_str("dashboard:search"),
                    A11yRole::TextInput,
                    "Filter Services",
                    self.hits.search_rect,
                )
                .with_value(self.search_input.value.clone())
                .with_focused(self.search_input.focused),
            );
        }
        if !self.hits.range_trigger.is_empty() {
            ctx.a11y.push(
                A11yNode::new(
                    FocusId::from_str("dashboard:time_range"),
                    A11yRole::Button,
                    "Time Range",
                    self.hits.range_trigger,
                )
                .with_expanded(self.range_state.open),
            );
        }

        // Cursor affordance
        if self.split_state.dragging || self.split_state.hovered {
            ctx.set_cursor(CursorKind::ResizeH);
        } else if self.hits.search_rect.contains_point(self.pointer) {
            ctx.set_cursor(CursorKind::Text);
        } else if self.hits.range_trigger.contains_point(self.pointer)
            || self.hits.col_headers.iter().any(|(_, r)| r.contains_point(self.pointer))
        {
            ctx.set_cursor(CursorKind::Pointer);
        }
    }

    fn devtools_state(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "app": "DashboardApp",
            "total_rows": self.total_row_count(),
            "filtered_rows": self.filtered_row_count(),
            "search_query": self.search_input.value,
            "active_tab": self.tab_state.active_index,
            "time_range_open": self.range_state.open,
        }))
    }

    fn on_devtools_command(
        &mut self,
        command: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        match command {
            "set_search" => {
                let q = args
                    .get("query")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                self.set_search_query(q);
                Ok(serde_json::json!({
                    "search_query": q,
                    "filtered_rows": self.filtered_row_count(),
                }))
            }
            other => Err(format!(
                "Unknown DashboardApp command '{other}'. Supported: set_search"
            )),
        }
    }
}
