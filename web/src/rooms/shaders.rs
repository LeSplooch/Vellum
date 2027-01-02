//! Sector 03 (`03 // SHADERS`): Analytical GPU Shader Workbench.
//!
//! Showcases ALL 5 `sdf.wgsl` modes + batched micro-FX AND ALL 16 `fx.wgsl` procedural GPU modes
//! (`0..=15`, including analytical vector lines, area fills, 45° chamfer HUD rects, single-quad
//! tactical grids, counter-rotating orbital arcs, and live radar sweep cones), plus the `30 <= 31`
//! inter-stage register packing visualizer.

use std::f32::consts::{FRAC_PI_2, TAU};

use vellum::prelude::*;

use crate::layout::{
    display_hud, draw_chip, draw_labeled_slider, draw_room_header, mono_style, readable_accent,
    readable_muted, subtle_border,
};
use crate::state::{HitId, HitTarget, ShaderMode, ShowcaseWebApp, SliderDrag};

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
        "03",
        "ANALYTICAL GPU SHADERS (5 SDF + 18 FX)",
        "Single-pass instanced SDF geometry (5 modes + batched micro-FX) and all 18 analytical GPU FX modes (0..=17) packed strictly within WebGL2 & GLES3's 31-component inter-stage register budget.",
        mobile,
    );

    // Mode Selector Strip: SDF (5) + FX (18)
    let cols = if mobile { 2 } else if narrow { 4 } else { 9 };
    let chip_gap = 6.0;
    let chip_h = 28.0;
    let sdf_cols = if mobile { 2 } else if narrow { 3 } else { 5 };
    let sdf_rows = ShaderMode::SDF_MODES.len().div_ceil(sdf_cols);
    let fx_rows = ShaderMode::FX_MODES.len().div_ceil(cols);
    let sel_h = 54.0
        + 18.0
        + sdf_rows as f32 * (chip_h + chip_gap)
        + 10.0
        + 18.0
        + fx_rows as f32 * (chip_h + chip_gap);

    let sel_rect = Rect::new(ox, y, max_w, sel_h);
    let sel_inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        sel_rect,
        &HudPanelConfig {
            title: "SHADER // MODE SELECTOR MATRIX",
            chamfer: 12.0,
            corner_mask: ChamferMask::DIAGONAL,
            left_anchor_bar: true,
            ..Default::default()
        },
    );

    let mut sy = sel_inner.y;
    let sx = sel_inner.x;
    let sw = sel_inner.w;

    text.draw(
        dl,
        atlas,
        "SDF.WGSL — 5 ANALYTICAL MODES",
        sx,
        sy,
        None,
        mono_style(
            11.0,
            600,
            readable_accent(theme, theme.palette.primary_soft, theme.palette.card),
        ),
    );
    sy += 18.0;
    let sdf_cw = (sw - chip_gap * (sdf_cols as f32 - 1.0)) / sdf_cols as f32;
    for (i, mode) in ShaderMode::SDF_MODES.into_iter().enumerate() {
        let r = Rect::new(
            sx + (i % sdf_cols) as f32 * (sdf_cw + chip_gap),
            sy + (i / sdf_cols) as f32 * (chip_h + chip_gap),
            sdf_cw,
            chip_h,
        );
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            r,
            mode.short_name(),
            None,
            app.shader_mode == mode,
            HitId::ShaderMode(mode),
            false,
        );
    }
    sy += sdf_rows as f32 * (chip_h + chip_gap) + 10.0;

    text.draw(
        dl,
        atlas,
        "FX.WGSL — 18 PROCEDURAL GPU FX MODES (00..17)",
        sx,
        sy,
        None,
        mono_style(
            11.0,
            600,
            readable_accent(theme, theme.palette.warning, theme.palette.card),
        ),
    );
    sy += 18.0;
    let fx_cw = (sw - chip_gap * (cols as f32 - 1.0)) / cols as f32;
    for (i, mode) in ShaderMode::FX_MODES.into_iter().enumerate() {
        let r = Rect::new(
            sx + (i % cols) as f32 * (fx_cw + chip_gap),
            sy + (i / cols) as f32 * (chip_h + chip_gap),
            fx_cw,
            chip_h,
        );
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            r,
            mode.short_name(),
            None,
            app.shader_mode == mode,
            HitId::ShaderMode(mode),
            false,
        );
    }
    y += sel_h + 18.0;

    // --- Main Split Workbench: Left GPU Stage + Right Parameter Inspector ---
    let gap = 16.0;
    let stage_w = if narrow { max_w } else { (max_w - gap) * 0.56 };
    let ctrl_w = if narrow { max_w } else { max_w - gap - stage_w };
    let stage_h = if mobile { 358.0 } else { 430.0 };

    let stage_card = Rect::new(ox, y, stage_w, stage_h);
    let stage_inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        stage_card,
        &HudPanelConfig {
            title: "STAGE // LIVE GPU RENDER TARGET",
            chamfer: 12.0,
            corner_mask: ChamferMask::TOP_LEFT | ChamferMask::BOTTOM_LEFT,
            left_anchor_bar: true,
            ..Default::default()
        },
    );

    let stage_well = stage_inner;
    dl.chamfer_rect(
        stage_well,
        8.0,
        theme.palette.well.with_alpha(0.92),
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );
    draw_hud_brackets(
        dl,
        stage_well.inset(4.0),
        14.0,
        1.4,
        theme.palette.primary_soft.with_alpha(0.65),
        Some(theme.palette.warning),
    );
    app.shader_stage_rect = stage_well;

    // Render live active shader inside the clipped stage well
    dl.push_clip(stage_well);
    let t = if app.is_hud_animated() {
        app.elapsed_secs as f32
    } else {
        0.55
    };
    let center = stage_well.center();

    match app.shader_mode {
        ShaderMode::SdfBox => {
            let bw = (stage_well.w * 0.62).clamp(180.0, 320.0);
            let bh = 160.0;
            let br = Rect::new(center.x - bw * 0.5, center.y - bh * 0.5, bw, bh);
            dl.rect_shadow(
                br,
                CornerRadii::new(
                    app.sdf_radii[0],
                    app.sdf_radii[1],
                    app.sdf_radii[2],
                    app.sdf_radii[3],
                ),
                theme.surfaces.z3_elevated.top,
                theme.surfaces.z2_card.bottom,
                theme.palette.shadow_deep,
                0.0,
                app.sdf_shadow_blur * 0.35,
                app.sdf_shadow_blur,
                0.0,
                app.sdf_sheen,
                app.sdf_tail_dir as f32,
                1.5,
                theme.palette.primary.with_alpha(0.75),
                false,
            );
            let spec_txt = format!(
                "radii: [{:.0}, {:.0}, {:.0}, {:.0}]",
                app.sdf_radii[0], app.sdf_radii[1], app.sdf_radii[2], app.sdf_radii[3]
            );
            let s = mono_style(12.5, 600, theme.palette.ink_strong);
            let (tw, _) = text.measure(&spec_txt, s, None);
            text.draw(
                dl,
                atlas,
                &spec_txt,
                br.center().x - tw * 0.5,
                br.center().y - 16.0,
                None,
                s,
            );
            let sub2 = "pack2x16float(tl, tr, br, bl)";
            let s2 = mono_style(
                11.0,
                400,
                readable_muted(theme, theme.surfaces.z3_elevated.top),
            );
            let (tw2, _) = text.measure(sub2, s2, None);
            text.draw(
                dl,
                atlas,
                sub2,
                br.center().x - tw2 * 0.5,
                br.center().y + 6.0,
                None,
                s2,
            );

            let avg_r =
                (app.sdf_radii[0] + app.sdf_radii[1] + app.sdf_radii[2] + app.sdf_radii[3]) * 0.25;
            if app.sdf_micro_shimmer > 0.01 {
                dl.pill_shimmer(br, avg_r, app.sdf_micro_shimmer, Color::WHITE.with_alpha(0.24));
                let sp = (1.0 - (app.sdf_micro_shimmer - 0.5).abs() * 2.0).clamp(0.0, 1.0);
                dl.sparkle_diamond(br.x + 18.0, br.y + 18.0, 7.0, theme.palette.primary, sp);
                dl.sparkle_diamond(
                    br.right() - 18.0,
                    br.bottom() - 18.0,
                    6.0,
                    theme.palette.warning,
                    sp,
                );
            }
            if app.hovered_hit == Some(HitId::ShaderStage) {
                dl.press_glow(br, theme.palette.primary, 0.32);
            }
        }
        ShaderMode::SdfWell => {
            let bw = (stage_well.w * 0.68).clamp(200.0, 360.0);
            let bh = 172.0;
            let outer = Rect::new(center.x - bw * 0.5, center.y - bh * 0.5, bw, bh);
            draw_panel_with_radii(dl, theme, outer, Elevation::Z2Card, 22.0, None);
            let well = outer.inset_xy(18.0, 18.0);
            dl.rect_well(
                well,
                CornerRadii::new(
                    app.sdf_radii[0].min(36.0),
                    app.sdf_radii[1].min(36.0),
                    app.sdf_radii[2].min(36.0),
                    app.sdf_radii[3].min(36.0),
                ),
                theme.palette.canvas,
                theme.palette.shadow_deep,
                5.0,
                app.sdf_shadow_blur,
            );
            let txt = "Recessed Z0Well · inner Gaussian shadow";
            let s = TextStyle::sans_semibold(13.0, theme.palette.ink);
            let (tw, _) = text.measure(txt, s, None);
            text.draw(dl, atlas, txt, well.center().x - tw * 0.5, well.center().y - 8.0, None, s);
        }
        ShaderMode::SdfAmbient => {
            dl.ambient_pool(
                Rect::new(
                    stage_well.x + 20.0,
                    stage_well.y + 10.0,
                    stage_well.w * 0.72,
                    stage_well.h * 0.85,
                ),
                theme.palette.primary.with_alpha(0.32),
                0.0,
            );
            dl.ambient_pool(
                Rect::new(
                    stage_well.x + stage_well.w * 0.28,
                    stage_well.y + 24.0,
                    stage_well.w * 0.68,
                    stage_well.h * 0.82,
                ),
                theme.palette.warning.with_alpha(0.28),
                0.45,
            );
        }
        ShaderMode::SdfEmbers => {
            dl.ambient_pool(
                stage_well.inset_xy(24.0, 12.0),
                theme.palette.primary.with_alpha(0.18),
                0.1,
            );
            dl.candle_embers(stage_well, theme.palette.primary, theme.palette.warning);
        }
        ShaderMode::SdfCloud => {
            let bw = (stage_well.w * 0.68).clamp(200.0, 340.0);
            let bh = 138.0;
            let br = Rect::new(center.x - bw * 0.5, center.y - bh * 0.5 - 10.0, bw, bh);
            dl.cloud_bubble(
                br,
                theme.surfaces.z3_elevated.top,
                theme.surfaces.z2_card.bottom,
                theme.palette.shadow_deep,
                0.0,
                10.0,
                app.sdf_shadow_blur,
                0.0,
                app.sdf_sheen,
                if app.sdf_tail_dir == 0 {
                    1.0
                } else {
                    app.sdf_tail_dir as f32
                },
                1.5,
                theme.palette.primary,
                2.1,
                app.cloud_show_dots,
                app.reduced_motion,
            );
            let txt = "STARLIT SILK WAVE";
            let s = display_hud(18.0, 700, theme.palette.ink_strong);
            let (tw, _) = text.measure(txt, s, None);
            text.draw(dl, atlas, txt, br.center().x - tw * 0.5, br.center().y - 12.0, None, s);
        }
        ShaderMode::FxPool => {
            dl.fx_ambient_pool(
                stage_well.inset_xy(16.0, 16.0),
                theme.palette.primary.with_alpha(0.36),
                0.15,
            );
            dl.fx_ambient_pool(
                Rect::new(center.x - 140.0, center.y - 110.0, 280.0, 220.0),
                theme.palette.warning.with_alpha(0.30),
                0.62,
            );
        }
        ShaderMode::FxSpoiler => {
            let sr = Rect::new(center.x - 160.0, center.y - 44.0, 320.0, 88.0);
            dl.chamfer_rect(
                sr,
                10.0,
                theme.palette.card,
                1.0,
                theme.palette.primary.with_alpha(0.6),
                ChamferMask::DIAGONAL,
            );
            let secret = "VELLUM-30-OF-31-REGISTERS";
            let s = mono_style(
                15.0,
                600,
                readable_accent(theme, theme.palette.warning, theme.palette.card),
            );
            let (tw, _) = text.measure(secret, s, None);
            text.draw(dl, atlas, secret, sr.center().x - tw * 0.5, sr.center().y - 10.0, None, s);
            dl.spoiler_veil(
                sr.inset_xy(6.0, 6.0),
                app.fx_spoiler_reveal,
                theme.palette.primary_soft,
                theme.surfaces.z3_elevated.top.with_alpha(0.96),
            );
            draw_stage_hint(dl, text, atlas, theme, stage_well, "CLICK STAGE TO DISSOLVE / RESTORE SPOILER VEIL");
        }
        ShaderMode::FxGauge => {
            let sz = stage_well.w.min(stage_well.h) * 0.72;
            let gr = Rect::new(center.x - sz * 0.5, center.y - sz * 0.5, sz, sz);
            let cfg = RadialGaugeConfig {
                thickness: 14.0,
                ..RadialGaugeConfig::default()
            };
            draw_radial_gauge_with_config(
                dl,
                text,
                atlas,
                theme,
                gr,
                app.fx_gauge_value,
                "GPU BUDGET",
                &cfg,
            );
        }
        ShaderMode::FxRipple => {
            for rip in &app.fx_ripples {
                let sz = 220.0;
                let rx = stage_well.x + rip.cx * stage_well.w - sz * 0.5;
                let ry = stage_well.y + rip.cy * stage_well.h - sz * 0.5;
                dl.ripple_ring(Rect::new(rx, ry, sz, sz), rip.progress, theme.palette.primary_soft);
            }
            draw_stage_hint(dl, text, atlas, theme, stage_well, "CLICK ANYWHERE INSIDE WELL TO EMIT RIPPLE RINGS");
        }
        ShaderMode::FxEmber => {
            for i in 0..9 {
                let ang = i as f32 * 0.7 + t * 0.4;
                let r = 46.0 + (i % 3) as f32 * 36.0;
                let ex = center.x + ang.cos() * r;
                let ey = center.y + ang.sin() * r * 0.65;
                let tw = 0.35 + 0.65 * (0.5 + 0.5 * (t * 2.4 + i as f32 * 1.1).sin());
                let col = if i % 2 == 0 {
                    theme.palette.primary_soft
                } else {
                    theme.palette.warning
                };
                dl.fx_ember(Rect::new(ex - 26.0, ey - 26.0, 52.0, 52.0), tw, col);
            }
        }
        ShaderMode::FxOrb => {
            let sz = stage_well.w.min(stage_well.h) * 0.72;
            dl.magic_orb(
                Rect::new(center.x - sz * 0.5, center.y - sz * 0.5, sz, sz),
                theme.palette.primary_soft,
                theme.palette.warning,
            );
        }
        ShaderMode::FxCoin => {
            let sz = stage_well.w.min(stage_well.h) * 0.80;
            dl.coin_3d(
                Rect::new(center.x - sz * 0.5, center.y - sz * 0.5, sz, sz),
                app.fx_coin_flip,
                app.fx_coin_tilt,
                t * 0.7,
                theme.palette.warning,
                theme.palette.primary_soft,
            );
            draw_stage_hint(dl, text, atlas, theme, stage_well, "DRAG TO SPIN 3D RAYTRACED EMBOSSED COIN");
        }
        ShaderMode::FxDie => {
            let sz = stage_well.w.min(stage_well.h) * 0.78;
            let style_roll = if app.fx_die_poly { 10.35 } else { 0.35 };
            dl.die_3d(
                Rect::new(center.x - sz * 0.5, center.y - sz * 0.5, sz, sz),
                app.fx_die_rx,
                app.fx_die_ry,
                style_roll,
                theme.surfaces.z3_elevated.top.lerp(theme.palette.primary_deep, 0.45),
                theme.palette.warning,
            );
            draw_stage_hint(dl, text, atlas, theme, stage_well, "DRAG TO TUMBLE 28-STEP RAYMARCHED SDF");
        }
        ShaderMode::FxStarburst => {
            let sz = stage_well.w.min(stage_well.h) * 0.88;
            dl.starburst_flare(
                Rect::new(center.x - sz * 0.5, center.y - sz * 0.5, sz, sz),
                app.fx_starburst_prog,
                1.0,
                1.4,
                theme.palette.warning,
                theme.palette.primary_soft,
            );
            draw_stage_hint(dl, text, atlas, theme, stage_well, "CLICK STAGE OR PRESS TRIGGER IMPACT BURST");
        }
        ShaderMode::FxProgressRing => {
            let sz = stage_well.w.min(stage_well.h) * 0.72;
            let rr = Rect::new(center.x - sz * 0.5, center.y - sz * 0.5, sz, sz);
            let cfg = ProgressRingConfig::default()
                .with_thickness(app.fx_ring_thickness)
                .with_handle_radius(app.fx_ring_handle);
            draw_progress_ring_with_config(dl, theme, rr, app.fx_ring_pct, &cfg);

            let pct_txt = format!("{:.0}%", app.fx_ring_pct * 100.0);
            let ps = display_hud(30.0, 700, theme.palette.ink_strong);
            let (pw, ph) = text.measure(&pct_txt, ps, None);
            text.draw(dl, atlas, &pct_txt, center.x - pw * 0.5, center.y - ph * 0.5 - 8.0, None, ps);

            let sub_lbl = format!(
                "FX MODE 9 · {:.0}PX RING · {:.0}PX HANDLE",
                app.fx_ring_thickness, app.fx_ring_handle
            );
            let ss = mono_style(10.0, 600, readable_muted(theme, theme.palette.well));
            let (sw, _) = text.measure(&sub_lbl, ss, None);
            text.draw(dl, atlas, &sub_lbl, center.x - sw * 0.5, center.y + ph * 0.35, None, ss);
        }
        ShaderMode::FxLineSegment => {
            // Mode 10: Analytical anti-aliased vector polyline + gradient sweep telemetry
            let plot = stage_well.inset_xy(32.0, 56.0);
            let mut pts_a = Vec::with_capacity(28);
            let mut pts_b = Vec::with_capacity(28);
            for i in 0..28 {
                let u = i as f32 / 27.0;
                let x = plot.x + u * plot.w;
                let y1 = plot.center().y - (u * TAU * 1.5 + t * 1.4).sin() * (plot.h * 0.34);
                let y2 = plot.center().y - (u * TAU * 2.2 - t * 0.9).cos() * (plot.h * 0.22);
                pts_a.push((x, y1));
                pts_b.push((x, y2));
            }
            for pair in pts_a.windows(2) {
                dl.line_segment_gradient(
                    pair[0].0,
                    pair[0].1,
                    pair[1].0,
                    pair[1].1,
                    3.2,
                    theme.palette.primary_soft,
                    theme.palette.warning,
                );
            }
            dl.polyline(&pts_b, 2.0, theme.palette.info.with_alpha(0.85));
            draw_stage_hint(dl, text, atlas, theme, stage_well, "FX MODE 10 · ANALYTICAL AA VECTOR CAPSULES");
        }
        ShaderMode::FxAreaFill => {
            // Mode 11: Analytical sloped area trapezoid telemetry chart
            let plot = stage_well.inset_xy(28.0, 54.0);
            let n = 22usize;
            let mut pts = Vec::with_capacity(n);
            for i in 0..n {
                let u = i as f32 / (n - 1) as f32;
                let x = plot.x + u * plot.w;
                let v = 0.28 + 0.42 * (u * 4.5 + t * 0.7).sin().abs() + 0.18 * (u * 9.0).cos().abs();
                let y = plot.bottom() - v.clamp(0.12, 0.92) * plot.h;
                pts.push((x, y));
            }
            for pair in pts.windows(2) {
                dl.area_trapezoid(
                    pair[0].0,
                    pair[0].1,
                    pair[1].0,
                    pair[1].1,
                    plot.bottom(),
                    theme.palette.primary.with_alpha(0.45),
                    theme.palette.primary.with_alpha(0.02),
                );
                dl.line_segment(
                    pair[0].0,
                    pair[0].1,
                    pair[1].0,
                    pair[1].1,
                    2.6,
                    theme.palette.warning,
                );
            }
            draw_stage_hint(dl, text, atlas, theme, stage_well, "FX MODE 11 · SLOPED AREA TRAPEZOID GRADIENT");
        }
        ShaderMode::FxChamferRect => {
            // Mode 12: Interactive 45° beveled HUD container
            let bw = (stage_well.w * 0.66).clamp(180.0, 340.0);
            let bh = 166.0;
            let br = Rect::new(center.x - bw * 0.5, center.y - bh * 0.5, bw, bh);
            dl.chamfer_rect(
                br,
                app.fx_chamfer_px,
                theme.palette.card.with_alpha(0.92),
                1.8,
                theme.palette.primary_soft,
                app.fx_chamfer_mask,
            );
            dl.rect(
                Rect::new(br.x + app.fx_chamfer_px + 6.0, br.y - 1.0, 56.0, 3.0),
                theme.palette.warning,
            );
            let txt = format!(
                "chamfer: {:.0}px · mask: 0x{:X}",
                app.fx_chamfer_px, app.fx_chamfer_mask
            );
            let st = mono_style(12.5, 600, theme.palette.ink_strong);
            let (tw, _) = text.measure(&txt, st, None);
            text.draw(dl, atlas, &txt, br.center().x - tw * 0.5, br.center().y - 8.0, None, st);
            draw_stage_hint(dl, text, atlas, theme, stage_well, "FX MODE 12 · 45° CHAMFERED HUD SDF");
        }
        ShaderMode::FxHudGrid => {
            // Mode 13: Single-quad tactical HUD grid + atmospheric glow + scanline sweep
            dl.hud_grid(
                stage_well.inset(2.0),
                app.fx_grid_spacing,
                if app.is_hud_animated() { 1.4 } else { 0.0 },
                app.fx_grid_glow,
                theme.palette.primary,
                theme.palette.primary_soft,
            );
            let txt = format!(
                "SINGLE QUAD · {:.0}PX GRID · {:.0}% GLOW",
                app.fx_grid_spacing,
                app.fx_grid_glow * 100.0
            );
            let st = mono_style(12.0, 600, theme.palette.ink_strong);
            let (tw, _) = text.measure(&txt, st, None);
            text.draw(dl, atlas, &txt, center.x - tw * 0.5, center.y - 8.0, None, st);
            draw_stage_hint(dl, text, atlas, theme, stage_well, "FX MODE 13 · SINGLE-QUAD TACTICAL GRID");
        }
        ShaderMode::FxArcRing => {
            // Mode 14: Counter-rotating orbital arc rings
            let sz = stage_well.w.min(stage_well.h) * 0.72;
            let outer = Rect::new(center.x - sz * 0.5, center.y - sz * 0.5, sz, sz);
            let inner_sz = sz * 0.68;
            let inner = Rect::new(center.x - inner_sz * 0.5, center.y - inner_sz * 0.5, inner_sz, inner_sz);
            dl.arc_ring(
                outer,
                t * 0.65 - FRAC_PI_2,
                app.fx_arc_sweep,
                app.fx_arc_thick,
                theme.palette.primary.with_alpha(0.35),
                theme.palette.primary_soft,
            );
            dl.arc_ring(
                inner,
                -t * 0.95,
                (app.fx_arc_sweep * 0.75).clamp(0.6, TAU),
                (app.fx_arc_thick * 0.65).max(2.0),
                theme.palette.warning.with_alpha(0.35),
                theme.palette.warning,
            );
            let txt = format!("{:.0}°", app.fx_arc_sweep.to_degrees());
            let st = display_hud(26.0, 700, theme.palette.ink_strong);
            let (tw, th) = text.measure(&txt, st, None);
            text.draw(dl, atlas, &txt, center.x - tw * 0.5, center.y - th * 0.5, None, st);
            draw_stage_hint(dl, text, atlas, theme, stage_well, "FX MODE 14 · COUNTER-ROTATING ORBITAL ARCS");
        }
        ShaderMode::FxRadarSweep => {
            // Mode 15: Live radar sweep cone + range rings
            let sz = stage_well.w.min(stage_well.h) * 0.76;
            let rr = Rect::new(center.x - sz * 0.5, center.y - sz * 0.5, sz, sz);
            dl.radar_sweep(
                rr,
                t * 1.15 - FRAC_PI_2,
                app.fx_radar_trail,
                app.fx_radar_rings,
                theme.palette.primary_soft.with_alpha(0.85),
                theme.palette.warning,
            );
            draw_stage_hint(dl, text, atlas, theme, stage_well, "FX MODE 15 · LIVE RADAR SWEEP CONE");
        }
        ShaderMode::FxVolumetricBackdrop => {
            // Mode 16: Volumetric atmospheric depth backdrop (dual drifting lobes + vignette + IGN dither)
            dl.volumetric_backdrop(
                stage_well.inset(2.0),
                theme.palette.primary.with_alpha(0.28),
                theme.palette.secondary.with_alpha(0.22),
                if app.is_hud_animated() { 1.4 } else { 0.0 },
                app.fx_backdrop_intensity,
                app.fx_backdrop_vignette,
            );
            let txt = format!(
                "INTENSITY {:.0}% · VIGNETTE {:.0}%",
                app.fx_backdrop_intensity * 100.0,
                app.fx_backdrop_vignette * 100.0
            );
            let st = mono_style(12.0, 600, theme.palette.ink_strong);
            let (tw, _) = text.measure(&txt, st, None);
            text.draw(dl, atlas, &txt, center.x - tw * 0.5, center.y - 8.0, None, st);
            draw_stage_hint(dl, text, atlas, theme, stage_well, "FX MODE 16 · VOLUMETRIC ATMOSPHERIC DEPTH");
        }
        ShaderMode::FxSurfaceSpotlight => {
            // Mode 17: Interactive pointer-reactive twin spotlight cards (rounded + chamfered)
            let cw = ((stage_well.w - 48.0) * 0.5).clamp(130.0, 220.0);
            let ch = 166.0;
            let left_r = Rect::new(center.x - cw - 10.0, center.y - ch * 0.5, cw, ch);
            let right_r = Rect::new(center.x + 10.0, center.y - ch * 0.5, cw, ch);
            draw_interactive_surface(dl, theme, left_r, 14.0, app.pointer, Elevation::Z2Card);
            dl.chamfer_rect(
                right_r,
                14.0,
                theme.palette.card.with_alpha(0.94),
                1.0,
                theme.palette.primary.with_alpha(0.32),
                ChamferMask::DIAGONAL,
            );
            draw_hud_spotlight(dl, theme, right_r, 14.0, app.pointer);

            let ls = mono_style(11.0, 600, theme.palette.ink_strong);
            let (lw1, _) = text.measure("ROUNDED", ls, None);
            let (lw2, _) = text.measure("CHAMFERED", ls, None);
            text.draw(dl, atlas, "ROUNDED", left_r.center().x - lw1 * 0.5, left_r.center().y - 7.0, None, ls);
            text.draw(dl, atlas, "CHAMFERED", right_r.center().x - lw2 * 0.5, right_r.center().y - 7.0, None, ls);
            draw_stage_hint(dl, text, atlas, theme, stage_well, "FX MODE 17 · MOVE POINTER ACROSS CARDS");
        }
    }
    dl.pop_clip();

    draw_hud_badge(
        dl,
        text,
        atlas,
        icons,
        theme,
        Point::new(stage_well.x + 12.0, stage_well.y + 12.0),
        &format!(
            "{} // {}",
            app.shader_mode.shader_tag().to_uppercase(),
            app.shader_mode.short_name()
        ),
        theme.palette.primary_soft,
        None,
    );

    app.hits.push(HitTarget {
        rect: stage_well,
        id: HitId::ShaderStage,
        cursor: match app.shader_mode {
            ShaderMode::FxCoin | ShaderMode::FxDie => CursorKind::Grab,
            ShaderMode::FxSpoiler | ShaderMode::FxRipple | ShaderMode::FxStarburst => {
                CursorKind::Pointer
            }
            _ => CursorKind::Default,
        },
    });

    // --- RIGHT PANEL: Context-Sensitive Live Shader Parameters ---
    let ctrl_x = if narrow { ox } else { ox + stage_w + gap };
    let ctrl_y = if narrow { stage_card.y + stage_card.h + 16.0 } else { y };
    let ctrl_card = Rect::new(ctrl_x, ctrl_y, ctrl_w, stage_h);
    let ctrl_inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        ctrl_card,
        &HudPanelConfig {
            title: "INSPECTOR // LIVE UNIFORM PARAMS",
            chamfer: 12.0,
            corner_mask: ChamferMask::TOP_RIGHT | ChamferMask::BOTTOM_RIGHT,
            right_anchor_bar: true,
            ..Default::default()
        },
    );

    let cx = ctrl_inner.x;
    let cw = ctrl_inner.w;
    let mut cy = ctrl_inner.y;

    text.draw(
        dl,
        atlas,
        app.shader_mode.short_name(),
        cx,
        cy,
        None,
        display_hud(16.0, 700, theme.palette.ink_strong),
    );
    cy += 24.0;

    let desc_s = TextStyle::sans(12.5, readable_muted(theme, theme.palette.card));
    let (_, dh) = text.measure_wrapped(app.shader_mode.description(), desc_s, cw);
    text.draw_wrapped(dl, atlas, app.shader_mode.description(), cx, cy, cw, desc_s);
    cy += dh + 16.0;

    let is_dragging = |kind: SliderDrag| app.active_slider.map(|(k, _)| k) == Some(kind);

    match app.shader_mode {
        ShaderMode::SdfBox => {
            let half = (cw - 14.0) * 0.5;
            let tl_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, half, 42.0),
                "Top-Left", &format!("{:.0} px", app.sdf_radii[0]), app.sdf_radii[0], 0.0, 56.0, is_dragging(SliderDrag::SdfRadiusTL),
            );
            let tr_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx + half + 14.0, cy, half, 42.0),
                "Top-Right", &format!("{:.0} px", app.sdf_radii[1]), app.sdf_radii[1], 0.0, 56.0, is_dragging(SliderDrag::SdfRadiusTR),
            );
            cy += 48.0;
            let bl_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, half, 42.0),
                "Bottom-Left", &format!("{:.0} px", app.sdf_radii[3]), app.sdf_radii[3], 0.0, 56.0, is_dragging(SliderDrag::SdfRadiusBL),
            );
            let br_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx + half + 14.0, cy, half, 42.0),
                "Bottom-Right", &format!("{:.0} px", app.sdf_radii[2]), app.sdf_radii[2], 0.0, 56.0, is_dragging(SliderDrag::SdfRadiusBR),
            );
            cy += 48.0;
            let sh_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, half, 42.0),
                "Shadow Blur", &format!("{:.0} px", app.sdf_shadow_blur), app.sdf_shadow_blur, 0.0, 40.0, is_dragging(SliderDrag::SdfShadowBlur),
            );
            let sn_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx + half + 14.0, cy, half, 42.0),
                "Top Sheen", &format!("{:.2}", app.sdf_sheen), app.sdf_sheen, 0.0, 0.25, is_dragging(SliderDrag::SdfSheen),
            );
            cy += 50.0;

            let tw3 = (cw - 12.0) / 3.0;
            for (i, (lbl, dir)) in [("LEFT (-1)", -1i8), ("NONE (0)", 0), ("RIGHT (+1)", 1)]
                .into_iter()
                .enumerate()
            {
                let r = Rect::new(cx + i as f32 * (tw3 + 6.0), cy, tw3, 28.0);
                draw_chip(
                    app, dl, text, atlas, icons, theme, r, lbl, None, app.sdf_tail_dir == dir,
                    HitId::TailDir(dir), false,
                );
            }
            cy += 34.0;
            let sh_btn = Rect::new(cx, cy, cw, 32.0);
            draw_chip(
                app, dl, text, atlas, icons, theme, sh_btn, "TRIGGER SDF SHIMMER + SPARKLES",
                Some(CoreIcon::Sparkles), app.sdf_micro_shimmer > 0.01, HitId::TriggerSdfShimmer, false,
            );

            for (drag, r) in [
                (SliderDrag::SdfRadiusTL, tl_r),
                (SliderDrag::SdfRadiusTR, tr_r),
                (SliderDrag::SdfRadiusBL, bl_r),
                (SliderDrag::SdfRadiusBR, br_r),
                (SliderDrag::SdfShadowBlur, sh_r),
                (SliderDrag::SdfSheen, sn_r),
            ] {
                register_slider_hit(app, drag, r);
            }
        }
        ShaderMode::SdfWell => {
            let sh_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Inner Shadow Blur", &format!("{:.0} px", app.sdf_shadow_blur), app.sdf_shadow_blur, 4.0, 40.0, is_dragging(SliderDrag::SdfShadowBlur),
            );
            register_slider_hit(app, SliderDrag::SdfShadowBlur, sh_r);
        }
        ShaderMode::SdfCloud => {
            let sh_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Drop Shadow Blur", &format!("{:.0} px", app.sdf_shadow_blur), app.sdf_shadow_blur, 0.0, 40.0, is_dragging(SliderDrag::SdfShadowBlur),
            );
            register_slider_hit(app, SliderDrag::SdfShadowBlur, sh_r);
            cy += 56.0;
            let dots_r = Rect::new(cx, cy, cw, 34.0);
            draw_chip(
                app, dl, text, atlas, icons, theme, dots_r,
                if app.cloud_show_dots { "TRAILING ORBS: ON" } else { "TRAILING ORBS: OFF" },
                Some(CoreIcon::Sparkles), app.cloud_show_dots, HitId::ToggleCloudDots, false,
            );
        }
        ShaderMode::FxSpoiler => {
            let sp_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Dissolve Reveal (p1)", &format!("{:.0}%", app.fx_spoiler_reveal * 100.0), app.fx_spoiler_reveal, 0.0, 1.0, is_dragging(SliderDrag::FxSpoilerReveal),
            );
            register_slider_hit(app, SliderDrag::FxSpoilerReveal, sp_r);
            cy += 56.0;
            let btn_r = Rect::new(cx, cy, cw, 36.0);
            draw_chip(
                app, dl, text, atlas, icons, theme, btn_r,
                if app.fx_spoiler_target > 0.5 { "RESTORE PARTICLE VEIL" } else { "DISSOLVE SPOILER VEIL" },
                Some(if app.fx_spoiler_target > 0.5 { CoreIcon::EyeOff } else { CoreIcon::Eye }),
                true, HitId::ToggleSpoiler, false,
            );
        }
        ShaderMode::FxGauge => {
            let g_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Arc Fill Value (p1)", &format!("{:.0}%", app.fx_gauge_value * 100.0), app.fx_gauge_value, 0.0, 1.0, is_dragging(SliderDrag::FxGaugeValue),
            );
            register_slider_hit(app, SliderDrag::FxGaugeValue, g_r);
        }
        ShaderMode::FxDie => {
            let btn_r = Rect::new(cx, cy, cw, 36.0);
            draw_chip(
                app, dl, text, atlas, icons, theme, btn_r,
                if app.fx_die_poly { "SWITCH TO BEVELED D6 (PIPS)" } else { "SWITCH TO CRYSTAL POLYHEDRON" },
                Some(CoreIcon::Sparkles), true, HitId::ToggleDiePoly, false,
            );
        }
        ShaderMode::FxStarburst => {
            let btn_r = Rect::new(cx, cy, cw, 36.0);
            draw_chip(
                app, dl, text, atlas, icons, theme, btn_r,
                "TRIGGER IMPACT STARBURST", Some(CoreIcon::Sun), true, HitId::TriggerStarburst, false,
            );
        }
        ShaderMode::FxProgressRing => {
            let p_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Ring Progress (p1 · 12h CW)", &format!("{:.0}%", app.fx_ring_pct * 100.0), app.fx_ring_pct, 0.0, 1.0, is_dragging(SliderDrag::FxRingPct),
            );
            cy += 52.0;
            let t_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Stroke Thickness (p2)", &format!("{:.1} px", app.fx_ring_thickness), app.fx_ring_thickness, 2.0, 26.0, is_dragging(SliderDrag::FxRingThick),
            );
            cy += 52.0;
            let h_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Handle Dot Radius (p3)", &format!("{:.1} px", app.fx_ring_handle), app.fx_ring_handle, 0.0, 14.0, is_dragging(SliderDrag::FxRingHandle),
            );
            for (drag, r) in [
                (SliderDrag::FxRingPct, p_r),
                (SliderDrag::FxRingThick, t_r),
                (SliderDrag::FxRingHandle, h_r),
            ] {
                register_slider_hit(app, drag, r);
            }
        }
        ShaderMode::FxChamferRect => {
            let c_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "45° Chamfer Bevel (p1)", &format!("{:.0} px", app.fx_chamfer_px), app.fx_chamfer_px, 0.0, 44.0, is_dragging(SliderDrag::FxChamferPx),
            );
            register_slider_hit(app, SliderDrag::FxChamferPx, c_r);
            cy += 54.0;
            text.draw(dl, atlas, "CORNER BITMASK (P3)", cx, cy, None, mono_style(10.5, 600, readable_muted(theme, theme.palette.card)));
            cy += 18.0;
            let bw = (cw - 18.0) / 4.0;
            for (i, (lbl, bit)) in [
                ("TL (1)", ChamferMask::TOP_LEFT),
                ("TR (2)", ChamferMask::TOP_RIGHT),
                ("BR (4)", ChamferMask::BOTTOM_RIGHT),
                ("BL (8)", ChamferMask::BOTTOM_LEFT),
            ]
            .into_iter()
            .enumerate()
            {
                let r = Rect::new(cx + i as f32 * (bw + 6.0), cy, bw, 30.0);
                let active = (app.fx_chamfer_mask & bit) != 0;
                draw_chip(app, dl, text, atlas, icons, theme, r, lbl, None, active, HitId::ChamferCorner(bit), false);
            }
        }
        ShaderMode::FxHudGrid => {
            let sp_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Grid Cell Spacing (p1)", &format!("{:.0} px", app.fx_grid_spacing), app.fx_grid_spacing, 18.0, 88.0, is_dragging(SliderDrag::FxGridSpacing),
            );
            cy += 52.0;
            let gl_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Atmospheric Core Glow (p3)", &format!("{:.0}%", app.fx_grid_glow * 100.0), app.fx_grid_glow, 0.0, 1.0, is_dragging(SliderDrag::FxGridGlow),
            );
            register_slider_hit(app, SliderDrag::FxGridSpacing, sp_r);
            register_slider_hit(app, SliderDrag::FxGridGlow, gl_r);
        }
        ShaderMode::FxArcRing => {
            let sw_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Arc Sweep Angle (p2)", &format!("{:.0}°", app.fx_arc_sweep.to_degrees()), app.fx_arc_sweep, 0.35, TAU, is_dragging(SliderDrag::FxArcSweep),
            );
            cy += 52.0;
            let th_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Arc Thickness (p3)", &format!("{:.1} px", app.fx_arc_thick), app.fx_arc_thick, 2.0, 22.0, is_dragging(SliderDrag::FxArcThick),
            );
            register_slider_hit(app, SliderDrag::FxArcSweep, sw_r);
            register_slider_hit(app, SliderDrag::FxArcThick, th_r);
        }
        ShaderMode::FxRadarSweep => {
            let tr_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Sweep Trail Cone (p2)", &format!("{:.0}°", app.fx_radar_trail.to_degrees()), app.fx_radar_trail, 0.30, std::f32::consts::PI, is_dragging(SliderDrag::FxRadarTrail),
            );
            register_slider_hit(app, SliderDrag::FxRadarTrail, tr_r);
            cy += 54.0;
            text.draw(
                dl,
                atlas,
                &format!("CONCENTRIC RANGE RINGS: {}", app.fx_radar_rings),
                cx,
                cy,
                None,
                mono_style(11.0, 600, readable_accent(theme, theme.palette.warning, theme.palette.card)),
            );
            cy += 20.0;
            let half = (cw - 8.0) * 0.5;
            draw_chip(app, dl, text, atlas, icons, theme, Rect::new(cx, cy, half, 32.0), "- FEWER RINGS", None, false, HitId::RadarRingStep(-1), false);
            draw_chip(app, dl, text, atlas, icons, theme, Rect::new(cx + half + 8.0, cy, half, 32.0), "+ MORE RINGS", None, false, HitId::RadarRingStep(1), false);
        }
        ShaderMode::FxVolumetricBackdrop => {
            let i_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Lobe Intensity (p2)", &format!("{:.0}%", app.fx_backdrop_intensity * 100.0), app.fx_backdrop_intensity, 0.0, 1.4, is_dragging(SliderDrag::FxBackdropIntensity),
            );
            cy += 52.0;
            let v_r = draw_labeled_slider(
                dl, text, atlas, theme, Rect::new(cx, cy, cw, 44.0),
                "Optical Vignette (p3)", &format!("{:.0}%", app.fx_backdrop_vignette * 100.0), app.fx_backdrop_vignette, 0.0, 0.85, is_dragging(SliderDrag::FxBackdropVignette),
            );
            register_slider_hit(app, SliderDrag::FxBackdropIntensity, i_r);
            register_slider_hit(app, SliderDrag::FxBackdropVignette, v_r);
        }
        _ => {
            let note = "Runs directly inside Vellum's single-pass instanced GPU pipeline with shared @group(0) Uniforms (viewport, time, scale) and premultiplied linear RGBA blending.";
            text.draw_wrapped(dl, atlas, note, cx, cy, cw, TextStyle::sans(12.5, theme.palette.ink));
        }
    }

    y = ctrl_card.y + ctrl_card.h + 20.0;

    // --- 30 <= 31 INTER-STAGE REGISTER PACKING VISUALIZER ---
    let reg_h = if mobile { 210.0 } else { 164.0 };
    let reg_card = Rect::new(ox, y, max_w, reg_h);
    let reg_inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        reg_card,
        &HudPanelConfig {
            title: "GPU // VERTEXOUT REGISTER BUDGET: 30 <= 31 (WEBGL2 / GLES3 SAFE)",
            chamfer: 12.0,
            corner_mask: ChamferMask::DIAGONAL,
            left_anchor_bar: true,
            ..Default::default()
        },
    );

    let rx = reg_inner.x;
    let rw = reg_inner.w;
    let mut ry = reg_inner.y + 4.0;

    let slots: [(&str, &str, u32, &str); 8] = [
        ("@loc(0)", "local_and_half", 4, "vec4<f32> · local pos xy + half_size zw"),
        ("@loc(1)", "color_top", 4, "vec4<f32> · linear top gradient RGBA"),
        ("@loc(2)", "color_bot", 4, "vec4<f32> · linear bottom gradient RGBA"),
        ("@loc(3)", "shadow_color", 4, "vec4<f32> · Gaussian drop shadow / glow RGBA"),
        ("@loc(4)", "shadow_params", 4, "vec4<f32> · ox, oy, blur, spread"),
        ("@loc(5)", "sheen_params", 4, "vec4<f32> · sheen_alpha, tail_dir, border_w, packed_mode"),
        ("@loc(6)", "border_color", 4, "vec4<f32> · hairline border linear RGBA"),
        ("@loc(7)", "packed_radii", 2, "flat vec2<u32> · pack2x16float(tl,tr) + pack2x16float(br,bl) — saves 2 registers!"),
    ];

    let bar_h = 38.0;
    let unit_w = (rw - 24.0) / 31.0;
    let mut bx = rx;
    for (i, (loc, _, comps, _)) in slots.into_iter().enumerate() {
        let seg_w = unit_w * comps as f32 - 3.0;
        let seg_r = Rect::new(bx, ry, seg_w.max(24.0), bar_h);
        let selected = app.selected_register_slot == i;
        let is_packed = i == 7;
        let fill = if is_packed {
            theme.palette.warning
        } else if selected {
            theme.palette.primary
        } else {
            theme.palette.well
        };
        let fg = if is_packed || selected {
            Color::from_hex(0x090708)
        } else {
            theme.palette.ink_strong
        };
        dl.chamfer_rect(
            seg_r,
            4.0,
            fill,
            1.0,
            if selected {
                theme.palette.warning
            } else {
                subtle_border(theme)
            },
            ChamferMask::DIAGONAL,
        );
        let lbl = if seg_w > 84.0 {
            format!("{loc} ({comps})")
        } else if seg_w > 54.0 {
            format!("@{i} ({comps})")
        } else {
            format!("{comps}")
        };
        let ls = mono_style(10.5, 600, fg);
        let (lw, lh) = text.measure(&lbl, ls, None);
        text.draw(dl, atlas, &lbl, seg_r.center().x - lw * 0.5, seg_r.center().y - lh * 0.5, None, ls);
        app.hits.push(HitTarget {
            rect: seg_r,
            id: HitId::RegisterSlot(i),
            cursor: CursorKind::Pointer,
        });
        bx += seg_w + 3.0;
    }

    let spare_r = Rect::new(bx + 2.0, ry, (rx + rw - bx - 2.0).max(16.0), bar_h);
    dl.chamfer_rect(
        spare_r,
        3.0,
        theme.palette.well,
        1.0,
        theme.palette.success,
        ChamferMask::ALL,
    );
    let sp_s = mono_style(10.0, 600, readable_accent(theme, theme.palette.success, theme.palette.well));
    let (spw, sph) = text.measure("1", sp_s, None);
    text.draw(dl, atlas, "1", spare_r.center().x - spw * 0.5, spare_r.center().y - sph * 0.5, None, sp_s);

    ry += bar_h + 12.0;
    let (loc, name, comps, detail) = slots[app.selected_register_slot.min(7)];
    let detail_line = format!("{loc}  {name}  ({comps} components) — {detail}");
    text.draw_wrapped(
        dl,
        atlas,
        &detail_line,
        rx,
        ry,
        rw,
        mono_style(
            11.5,
            600,
            readable_accent(theme, theme.palette.warning, theme.palette.card),
        ),
    );

    (reg_card.y + reg_card.h + 28.0) - area.y
}

fn draw_stage_hint(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    stage_well: Rect,
    hint: &str,
) {
    let hs = mono_style(10.2, 600, readable_muted(theme, theme.palette.well));
    let (hw, _) = text.measure(hint, hs, None);
    text.draw(
        dl,
        atlas,
        hint,
        stage_well.center().x - hw * 0.5,
        stage_well.bottom() - 22.0,
        None,
        hs,
    );
}

fn register_slider_hit(app: &mut ShowcaseWebApp, drag: SliderDrag, rect: Rect) {
    app.hits.push(HitTarget {
        rect: rect.inset_xy(-4.0, -4.0),
        id: match drag {
            SliderDrag::SdfRadiusTL => HitId::RegisterSlot(100),
            SliderDrag::SdfRadiusTR => HitId::RegisterSlot(101),
            SliderDrag::SdfRadiusBR => HitId::RegisterSlot(102),
            SliderDrag::SdfRadiusBL => HitId::RegisterSlot(103),
            SliderDrag::SdfShadowBlur => HitId::RegisterSlot(104),
            SliderDrag::SdfSheen => HitId::RegisterSlot(105),
            SliderDrag::FxSpoilerReveal => HitId::RegisterSlot(106),
            SliderDrag::FxGaugeValue => HitId::RegisterSlot(107),
            SliderDrag::SpectrumGain => HitId::RegisterSlot(108),
            SliderDrag::SpectrumBpm => HitId::RegisterSlot(109),
            SliderDrag::ThemeLerpT => HitId::RegisterSlot(110),
            SliderDrag::WidgetSlider => HitId::RegisterSlot(111),
            SliderDrag::SpringStiffness => HitId::RegisterSlot(112),
            SliderDrag::SpringDamping => HitId::RegisterSlot(113),
            SliderDrag::ShellWidth => HitId::RegisterSlot(114),
            SliderDrag::ShellRightRail => HitId::RegisterSlot(115),
            SliderDrag::FxRingPct => HitId::RegisterSlot(116),
            SliderDrag::FxRingThick => HitId::RegisterSlot(117),
            SliderDrag::FxRingHandle => HitId::RegisterSlot(118),
            SliderDrag::RaymarchRoughness => HitId::RegisterSlot(119),
            SliderDrag::FluidTurbulence => HitId::RegisterSlot(120),
            SliderDrag::FxChamferPx => HitId::RegisterSlot(121),
            SliderDrag::FxGridSpacing => HitId::RegisterSlot(122),
            SliderDrag::FxGridGlow => HitId::RegisterSlot(123),
            SliderDrag::FxArcSweep => HitId::RegisterSlot(124),
            SliderDrag::FxArcThick => HitId::RegisterSlot(125),
            SliderDrag::FxRadarTrail => HitId::RegisterSlot(126),
            SliderDrag::FxBackdropIntensity => HitId::RegisterSlot(127),
            SliderDrag::FxBackdropVignette => HitId::RegisterSlot(128),
        },
        cursor: CursorKind::Pointer,
    });
}
