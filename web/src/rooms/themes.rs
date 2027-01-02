//! Sector 05 (`05 // THEMES`): Space-JARVIS Moods, Built-in Vellum Presets & Live `Theme::lerp` Studio.
//!
//! - Cross-fade ANY two of 8 presets (4 Tiberius Space-JARVIS HUD moods: OVERDRIVE Crimson,
//!   CALM Ice, AI_ACTIVE Violet, ELEVATED Amber + 4 built-in Vellum crate themes: Obsidian Studio,
//!   Daylight Paper, Velvet Dark, High Contrast AAA) mutating the LIVE app frame-by-frame
//! - 5-Tier Spatial Elevation Stack with exact hex readouts and live WCAG `Color::contrast_ratio`
//! - Density, MotionIntensity, Ambient Glow, Reduced Motion, and serde JSON / Rust snippet copy

use vellum::prelude::*;

use crate::layout::{
    draw_chip, draw_code_well, draw_labeled_slider, draw_room_header, mono_style, readable_accent,
    readable_muted, subtle_border,
};
use crate::state::{HitId, HitTarget, ShowcaseWebApp, SliderDrag, ThemePreset};

fn hex_str(c: Color) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        (c.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.b.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    area: Rect,
) -> f32 {
    let narrow = area.w < 920.0;
    let mobile = area.w < 580.0;
    let pad = if mobile { 12.0 } else { 24.0 };
    let max_w = (area.w - pad * 2.0).min(1320.0);
    let ox = area.x + (area.w - max_w) * 0.5;
    let mut y = area.y + if mobile { 14.0 } else { 20.0 };

    y = draw_room_header(
        dl,
        text,
        atlas,
        theme,
        ox,
        y,
        max_w,
        "05",
        "ADAPTIVE MOODS, TOKENS & LIVE THEME::LERP",
        "Every surface gradient, chamfer accent, corner radius, spacing step, and spring preset lives in plain JSON-serializable data — cross-fade all 4 Space-JARVIS moods and all 4 built-in Vellum themes live.",
        mobile,
    );

    let gap = 16.0;
    let left_w = if narrow { max_w } else { (max_w - gap) * 0.55 };
    let right_w = if narrow { max_w } else { max_w - gap - left_w };
    let top_h = if mobile { 488.0 } else { 442.0 };

    // Left: Live 8-Preset Theme::lerp Cross-Fader
    let lerp_card = Rect::new(ox, y, left_w, top_h);
    let l_inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        lerp_card,
        &HudPanelConfig {
            title: "LERP // LIVE THEME::LERP(A, B, T) MORPH ENGINE",
            chamfer: 12.0,
            corner_mask: ChamferMask::TOP_LEFT | ChamferMask::BOTTOM_LEFT,
            left_anchor_bar: true,
            ..Default::default()
        },
    );
    let lx = l_inner.x;
    let lw = l_inner.w;
    let mut ly = l_inner.y;

    let pcols = if mobile { 2usize } else { 4usize };
    let pw = (lw - 6.0 * (pcols as f32 - 1.0)) / pcols as f32;

    let preset_a_hdr = if mobile {
        "FROM PRESET A (T = 0.00)"
    } else {
        "FROM PRESET A (T = 0.00 · 4 HUD MOODS + 4 BUILT-IN THEMES)"
    };
    ly = draw_hud_wrapped_text(
        dl,
        text,
        atlas,
        preset_a_hdr,
        lx,
        ly,
        lw,
        mono_style(10.0, 600, readable_muted(theme, theme.palette.card)),
        5.0,
    );
    for (i, p) in ThemePreset::ALL.into_iter().enumerate() {
        let r = Rect::new(
            lx + (i % pcols) as f32 * (pw + 6.0),
            ly + (i / pcols) as f32 * 32.0,
            pw,
            27.0,
        );
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            r,
            p.short_label(),
            None,
            app.lerp_preset_a == p,
            HitId::LerpPresetA(p),
            false,
        );
    }
    ly += ThemePreset::ALL.len().div_ceil(pcols) as f32 * 32.0 + 8.0;

    text.draw(
        dl,
        atlas,
        "TO PRESET B (T = 1.00)",
        lx,
        ly,
        None,
        mono_style(10.0, 600, readable_muted(theme, theme.palette.card)),
    );
    ly += 16.0;
    for (i, p) in ThemePreset::ALL.into_iter().enumerate() {
        let r = Rect::new(
            lx + (i % pcols) as f32 * (pw + 6.0),
            ly + (i / pcols) as f32 * 32.0,
            pw,
            27.0,
        );
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            r,
            p.short_label(),
            None,
            app.lerp_preset_b == p,
            HitId::LerpPresetB(p),
            false,
        );
    }
    ly += ThemePreset::ALL.len().div_ceil(pcols) as f32 * 32.0 + 10.0;

    let sl_r = draw_labeled_slider(
        dl,
        text,
        atlas,
        theme,
        Rect::new(lx, ly, lw, 42.0),
        "Interpolation Blend Factor (scrub to morph entire UI live)",
        &format!("t = {:.2}", app.lerp_t),
        app.lerp_t,
        0.0,
        1.0,
        app.active_slider.map(|(k, _)| k) == Some(SliderDrag::ThemeLerpT),
    );
    app.hits.push(HitTarget {
        rect: sl_r.inset_xy(-4.0, -4.0),
        id: HitId::RegisterSlot(110),
        cursor: CursorKind::Pointer,
    });
    ly += 50.0;

    let anim_btn = Rect::new(lx, ly, (lw * 0.56).min(224.0), 34.0);
    draw_chip(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        anim_btn,
        if app.lerp_animating {
            "PAUSE CROSS-FADE"
        } else {
            "ANIMATE THEME::LERP"
        },
        Some(if app.lerp_animating {
            CoreIcon::Pause
        } else {
            CoreIcon::Play
        }),
        true,
        HitId::LerpAnimateToggle,
        false,
    );

    let tok_x = anim_btn.right() + 12.0;
    let tok_w = (lx + lw - tok_x).max(0.0);
    if tok_w > 110.0 {
        let tok_txt = format!(
            "card_r {:.0}px · btn_r {:.0}px\npane_gap {:.0}px · sheen {:.2}",
            theme.radii.card,
            theme.radii.button,
            theme.spacing.pane_gap,
            theme.surfaces.z2_card.sheen_alpha
        );
        text.draw_wrapped(
            dl,
            atlas,
            &tok_txt,
            tok_x,
            ly + 2.0,
            tok_w,
            mono_style(10.5, 400, readable_muted(theme, theme.palette.card)),
        );
    }

    // Right: Density, MotionIntensity, Accessibility & Export
    let rx_card = if narrow { ox } else { ox + left_w + gap };
    let ry_card = if narrow { lerp_card.y + lerp_card.h + 16.0 } else { y };
    let ctrl_card = Rect::new(rx_card, ry_card, right_w, top_h);
    let r_inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        ctrl_card,
        &HudPanelConfig {
            title: "TOKENS // DENSITY, MOTION & SERDE EXPORT",
            chamfer: 12.0,
            corner_mask: ChamferMask::TOP_RIGHT | ChamferMask::BOTTOM_RIGHT,
            right_anchor_bar: true,
            ..Default::default()
        },
    );

    let cx = r_inner.x;
    let cw = r_inner.w;
    let mut cy = r_inner.y;

    text.draw(
        dl,
        atlas,
        "SPACING DENSITY MULTIPLIER",
        cx,
        cy,
        None,
        mono_style(10.2, 600, readable_muted(theme, theme.palette.card)),
    );
    cy += 18.0;
    let dw = (cw - 12.0) / 3.0;
    for (i, (lbl, d)) in [
        ("COMPACT 0.75×", Density::Compact),
        ("COMFORT 1.0×", Density::Comfortable),
        ("SPACIOUS 1.25×", Density::Spacious),
    ]
    .into_iter()
    .enumerate()
    {
        let r = Rect::new(cx + i as f32 * (dw + 6.0), cy, dw, 30.0);
        draw_chip(
            app, dl, text, atlas, icons, theme, r, lbl, None, app.density == d,
            HitId::DensityChoice(i), false,
        );
    }
    cy += 42.0;

    let mi_lbl = format!(
        "MOTION INTENSITY · SNAPPY {:.0}/{:.0} · BOUNCY {:.0}/{:.0}",
        theme.motion.snappy.stiffness,
        theme.motion.snappy.damping,
        theme.motion.bouncy.stiffness,
        theme.motion.bouncy.damping
    );
    text.draw(
        dl,
        atlas,
        &mi_lbl,
        cx,
        cy,
        Some(cw),
        mono_style(
            10.2,
            600,
            readable_accent(theme, theme.palette.warning, theme.palette.card),
        ),
    );
    cy += 18.0;
    for (i, (lbl, mi)) in [
        ("FULL", MotionIntensity::Full),
        ("GENTLE", MotionIntensity::Gentle),
        ("REDUCED", MotionIntensity::Reduced),
    ]
    .into_iter()
    .enumerate()
    {
        let r = Rect::new(cx + i as f32 * (dw + 6.0), cy, dw, 30.0);
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            r,
            lbl,
            None,
            app.motion_intensity == mi,
            HitId::MotionIntensityChoice(mi),
            false,
        );
    }
    cy += 42.0;

    let half = (cw - 8.0) * 0.5;
    draw_chip(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        Rect::new(cx, cy, half, 32.0),
        if app.ambient_enabled {
            "HUD GLOW: ON"
        } else {
            "HUD GLOW: OFF"
        },
        Some(CoreIcon::Sun),
        app.ambient_enabled,
        HitId::AmbientToggle,
        false,
    );
    draw_chip(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        Rect::new(cx + half + 8.0, cy, half, 32.0),
        if app.reduced_motion {
            "REDUCED MOTION: ON"
        } else {
            "REDUCED MOTION: OFF"
        },
        Some(CoreIcon::Eye),
        app.reduced_motion,
        HitId::ReducedMotionToggle,
        false,
    );
    cy += 44.0;

    let code_r = Rect::new(cx, cy, cw, 82.0);
    let code_line = format!(
        "let t = Theme::{}().lerp(&Theme::{}(), {:.2});",
        app.lerp_preset_a.fn_name(),
        app.lerp_preset_b.fn_name(),
        app.lerp_t
    );
    draw_code_well(
        dl,
        text,
        atlas,
        theme,
        code_r,
        &[
            "use vellum::prelude::*;",
            &code_line,
            "let json = serde_json::to_string_pretty(&t)?;",
        ],
    );
    cy += 94.0;

    draw_chip(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        Rect::new(cx, cy, half, 34.0),
        "COPY THEME JSON",
        Some(CoreIcon::Copy),
        false,
        HitId::CopyThemeJson,
        false,
    );
    draw_chip(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        Rect::new(cx + half + 8.0, cy, half, 34.0),
        "COPY RUST CODE",
        Some(CoreIcon::Terminal),
        false,
        HitId::CopyThemeRust,
        false,
    );

    y = ctrl_card.y + ctrl_card.h + 20.0;

    // --- 5-TIER SPATIAL ELEVATION STACK + LIVE WCAG CONTRAST AUDIT ---
    let stack_h = if mobile { 420.0 } else { 254.0 };
    let stack_card = Rect::new(ox, y, max_w, stack_h);
    let s_inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        stack_card,
        &HudPanelConfig {
            title: "ELEVATION // 5-TIER SPATIAL HIERARCHY & LIVE WCAG CONTRAST",
            chamfer: 12.0,
            corner_mask: ChamferMask::DIAGONAL,
            left_anchor_bar: true,
            ..Default::default()
        },
    );

    let sx = s_inner.x;
    let sw = s_inner.w;
    let sy = s_inner.y + 4.0;

    let tiers: [(Elevation, &str, &str); 5] = [
        (Elevation::Z0Canvas, "Z0Canvas", "Outer backdrop"),
        (Elevation::Z0Well, "Z0Well", "Inset sunken well"),
        (Elevation::Z1Pane, "Z1Pane", "Navigation rail"),
        (Elevation::Z2Card, "Z2Card", "Content blocks"),
        (Elevation::Z3Elevated, "Z3Elevated", "Modals & menus"),
    ];

    if !mobile {
        let tw = (sw - 40.0) / 5.0;
        for (i, (elev, name, role)) in tiers.into_iter().enumerate() {
            let r = Rect::new(sx + i as f32 * (tw + 10.0), sy, tw, 178.0);
            let bg = theme.surface_color(elev);
            dl.chamfer_rect(
                r,
                8.0,
                bg,
                1.0,
                if elev == Elevation::Z3Elevated {
                    theme.palette.warning.with_alpha(0.75)
                } else {
                    subtle_border(theme)
                },
                ChamferMask::DIAGONAL,
            );
            let style = theme.surface_for(elev);
            let ink_ratio = theme.palette.ink.contrast_ratio(bg);
            let pri_ratio = theme.palette.primary.contrast_ratio(bg);
            let grade = if ink_ratio >= 7.0 {
                "AAA"
            } else if ink_ratio >= 4.5 {
                "AA"
            } else {
                "LOW"
            };

            let tx = r.x + 12.0;
            text.draw(dl, atlas, name, tx, r.y + 12.0, None, TextStyle::sans_bold(13.5, theme.palette.ink_strong));
            text.draw(dl, atlas, role, tx, r.y + 32.0, Some(r.w - 24.0), TextStyle::sans(11.5, readable_muted(theme, bg)));
            text.draw(
                dl,
                atlas,
                &hex_str(bg),
                tx,
                r.y + 60.0,
                None,
                mono_style(12.0, 600, readable_accent(theme, theme.palette.warning, bg)),
            );
            text.draw(
                dl,
                atlas,
                &format!("blur {:.0} · sheen {:.2}", style.shadow_blur, style.sheen_alpha),
                tx,
                r.y + 82.0,
                Some(r.w - 24.0),
                mono_style(10.2, 400, readable_muted(theme, bg)),
            );
            text.draw(
                dl,
                atlas,
                &format!("ink {:.1}:1 ({grade})", ink_ratio),
                tx,
                r.y + 112.0,
                None,
                mono_style(11.2, 600, readable_accent(theme, theme.palette.success, bg)),
            );
            text.draw(
                dl,
                atlas,
                &format!("accent {:.1}:1", pri_ratio),
                tx,
                r.y + 134.0,
                None,
                mono_style(10.8, 400, readable_muted(theme, bg)),
            );
        }
    } else {
        for (i, (elev, name, role)) in tiers.into_iter().enumerate() {
            let r = Rect::new(sx, sy + i as f32 * 68.0, sw, 60.0);
            let bg = theme.surface_color(elev);
            dl.chamfer_rect(r, 6.0, bg, 1.0, subtle_border(theme), ChamferMask::DIAGONAL);
            let ratio = theme.palette.ink.contrast_ratio(bg);
            text.draw(dl, atlas, &format!("{name} · {role}"), r.x + 12.0, r.y + 10.0, None, TextStyle::sans_bold(12.5, theme.palette.ink_strong));
            text.draw(
                dl,
                atlas,
                &format!("{} · ink contrast {:.1}:1", hex_str(bg), ratio),
                r.x + 12.0,
                r.y + 32.0,
                None,
                mono_style(11.0, 600, readable_accent(theme, theme.palette.warning, bg)),
            );
        }
    }

    (stack_card.y + stack_card.h + 28.0) - area.y
}
