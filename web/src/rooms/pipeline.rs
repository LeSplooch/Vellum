//! Sector 04 (`04 // ENGINE`): Rendering Engine Internals.
//!
//! - LIVE toggle calling `renderer.set_batching_enabled(true/false)` on the running showcase
//!   with real-time `BatchStats` readout
//! - LIVE `SpectrumAnalyzerPass` Custom WGSL RenderPass interleaved in painter's Z-order inside
//!   a holo-bracketed well with Vellum HUD badges drawn cleanly ON TOP
//! - Dense SoA `DrawList` memory layout with slanted HUD meters + live `TextureAtlas` shelf state

use vellum::prelude::*;

use crate::layout::{
    draw_chip, draw_labeled_slider, draw_room_header, mono_style, readable_accent, readable_muted,
};
use crate::spectrum_pass::{SpectrumAnalyzerPass, SpectrumPayload};
use crate::state::{HitId, HitTarget, ShowcaseWebApp, SliderDrag};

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
        "04",
        "SOA DRAWLIST, SPATIAL BATCHER & CUSTOM WGSL",
        "Toggle Vellum's flat-scratch spatial batcher on THIS LIVE PAGE and watch real GPU draw runs collapse while preserving translucent Z-order and hardware-scissored CustomDrawPass barriers.",
        mobile,
    );

    let gap = 16.0;
    let left_w = if narrow { max_w } else { (max_w - gap) * 0.45 };
    let right_w = if narrow { max_w } else { max_w - gap - left_w };
    let deck_h = if mobile { 404.0 } else { 420.0 };

    // Left: Live SpatialBatcher Card
    let b_card = Rect::new(ox, y, left_w, deck_h);
    let b_inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        b_card,
        &HudPanelConfig {
            title: "BATCHER // LIVE GPU TELEMETRY",
            chamfer: 12.0,
            corner_mask: ChamferMask::TOP_LEFT | ChamferMask::BOTTOM_LEFT,
            left_anchor_bar: true,
            ..Default::default()
        },
    );
    let bx = b_inner.x;
    let bw = b_inner.w;
    let mut by = b_inner.y;

    let b_btn = Rect::new(bx, by, bw, 36.0);
    draw_hud_button(
        dl,
        text,
        atlas,
        icons,
        theme,
        b_btn,
        if app.batching_enabled {
            "SPATIAL BATCHER: ENABLED (CLICK TO DISABLE)"
        } else {
            "SPATIAL BATCHER: SEQUENTIAL (CLICK TO BATCH)"
        },
        &HudButtonConfig {
            chamfer: 7.0,
            active: true,
            hovered: app.hovered_hit == Some(HitId::BatcherToggle),
            accent_override: Some(if app.batching_enabled {
                theme.palette.warning
            } else {
                theme.palette.danger
            }),
            icon: Some(CoreIcon::Layers),
            font_size: 10.5,
            letter_spacing: 0.8,
            bottom_indicator: true,
            ..Default::default()
        },
    );
    app.hits.push(HitTarget {
        rect: b_btn,
        id: HitId::BatcherToggle,
        cursor: CursorKind::Pointer,
    });
    by += 46.0;

    let stats_well = Rect::new(bx, by, bw, 152.0);
    dl.chamfer_rect(
        stats_well,
        8.0,
        theme.palette.well.with_alpha(0.92),
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );
    let st = app.last_batch_stats;
    let acc = readable_accent(theme, theme.palette.primary_soft, theme.palette.well);
    let ok = readable_accent(theme, theme.palette.success, theme.palette.well);
    let muted = readable_muted(theme, theme.palette.well);
    let bind_lbl = if app.last_uniform_binds == 1 { "bind" } else { "binds" };

    let rows: [(&str, String, Color); 6] = [
        (
            "GPU DRAW RUNS (LIVE)",
            format!("{} runs", st.draw_runs),
            if app.batching_enabled { ok } else { theme.palette.danger },
        ),
        (
            "TOTAL PAINTER OPS",
            format!("{} ops ({} B)", st.total_ops, st.total_ops * 16),
            theme.palette.ink_strong,
        ),
        (
            "DRAWLIST ARENA",
            format!(
                "{:.1} KB / {:.1} KB cap",
                app.last_drawlist_bytes as f32 / 1024.0,
                app.last_drawlist_cap_bytes.max(app.last_drawlist_bytes) as f32 / 1024.0
            ),
            ok,
        ),
        (
            "SDF / TEX / FX / WGSL",
            format!(
                "{} / {} / {} / {}",
                st.sdf_instances, st.tex_instances, st.fx_instances, st.custom_draws
            ),
            acc,
        ),
        (
            "UNIFORM BINDINGS",
            format!("{} {bind_lbl} (@group(0))", app.last_uniform_binds),
            theme.palette.ink,
        ),
        (
            "CULLING & BATCHER",
            if mobile {
                "0-alpha · 64-batch flat".into()
            } else {
                "0-alpha culled · 64-batch flat scratch".into()
            },
            muted,
        ),
    ];
    let mut sy = stats_well.y + 10.0;
    for (k, v, col) in rows {
        let ks = TextStyle::sans_bold(10.0, muted).with_letter_spacing(0.7);
        let (kw, _) = text.measure(k, ks, None);
        text.draw(dl, atlas, k, stats_well.x + 12.0, sy, None, ks);
        let vs = mono_style(11.0, 600, col);
        let avail_v = (stats_well.w - 24.0 - kw - 8.0).max(54.0);
        let disp_v = text.truncate_to_width(&v, vs, avail_v, "…");
        let (vw, _) = text.measure(&disp_v, vs, None);
        text.draw(dl, atlas, &disp_v, stats_well.right() - 12.0 - vw, sy, None, vs);
        sy += 22.0;
    }
    by += 162.0;

    let cols_lbl = "Three non-overlapping columns interleaved in painter order collapse into shared instanced draws:";
    let cl_s = TextStyle::sans(11.8, readable_muted(theme, theme.palette.card));
    let (_, clh) = text.measure_wrapped(cols_lbl, cl_s, bw);
    text.draw_wrapped(dl, atlas, cols_lbl, bx, by, bw, cl_s);
    by += clh + 10.0;

    let col_w = (bw - 16.0) / 3.0;
    let col_colors = [theme.palette.primary, theme.palette.warning, theme.palette.success];
    for row in 0..3 {
        for (col, col_color) in col_colors.iter().enumerate() {
            let r = Rect::new(
                bx + col as f32 * (col_w + 8.0),
                by + row as f32 * 18.0,
                col_w,
                13.0,
            );
            dl.chamfer_rect(
                r,
                3.0,
                col_color.with_alpha(0.32 + row as f32 * 0.22),
                1.0,
                col_color.with_alpha(0.7),
                ChamferMask::DIAGONAL,
            );
        }
    }

    // Right: Live Custom WGSL SpectrumAnalyzerPass
    let sp_x = if narrow { ox } else { ox + left_w + gap };
    let sp_y = if narrow { b_card.y + b_card.h + 16.0 } else { y };
    let sp_card = Rect::new(sp_x, sp_y, right_w, deck_h);
    let sp_inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        sp_card,
        &HudPanelConfig {
            title: "CUSTOMDRAWPASS // Z-ORDERED WGSL SPECTRUM + SCOPE",
            chamfer: 12.0,
            corner_mask: ChamferMask::TOP_RIGHT | ChamferMask::BOTTOM_RIGHT,
            right_anchor_bar: true,
            ..Default::default()
        },
    );

    let sx = sp_inner.x;
    let sw = sp_inner.w;
    let mut sy = sp_inner.y;

    let scope_h = 202.0;
    let scope_well = Rect::new(sx, sy, sw, scope_h);
    dl.chamfer_rect(
        scope_well,
        8.0,
        theme.palette.well,
        1.0,
        theme.palette.primary.with_alpha(0.35),
        ChamferMask::DIAGONAL,
    );
    draw_hud_brackets(
        dl,
        scope_well.inset(-2.0),
        12.0,
        1.4,
        theme.palette.primary_soft.with_alpha(0.75),
        Some(theme.palette.warning),
    );

    let inner_scope = scope_well.inset_xy(6.0, 6.0);
    dl.push_clip(inner_scope);
    if let Some(pass_id) = app.spectrum_pass_id {
        let t = app.elapsed_secs as f32;
        let live_bands = if app.audio_enabled && app.spectrum_playing {
            app.live_audio_bands
        } else {
            None
        };
        let payload = SpectrumPayload {
            bpm: app.spectrum_bpm,
            master_gain: if live_bands.is_some() { 1.0 } else { app.spectrum_gain },
            playing: if app.spectrum_playing && !app.reduced_motion { 1.0 } else { 0.0 },
            accent_shift: if app.active_preset.is_hud_mood() { 0.25 } else { 0.85 },
            primary_rgb: [theme.palette.primary.r, theme.palette.primary.g, theme.palette.primary.b, 1.0],
            gold_rgb: [theme.palette.warning.r, theme.palette.warning.g, theme.palette.warning.b, 1.0],
            bg_rgb: [theme.palette.canvas.r, theme.palette.canvas.g, theme.palette.canvas.b, 1.0],
            bands: live_bands.unwrap_or_else(|| {
                SpectrumAnalyzerPass::synthesize_bands(
                    t,
                    app.spectrum_bpm,
                    app.spectrum_playing && !app.reduced_motion,
                )
            }),
        };
        dl.push_custom(pass_id, inner_scope, bytemuck::bytes_of(&payload));
    }
    dl.pop_clip();

    draw_hud_badge(
        dl,
        text,
        atlas,
        icons,
        theme,
        Point::new(inner_scope.x + 10.0, inner_scope.y + 10.0),
        "32-BAND WGSL + DUAL PHOSPHOR SCOPE",
        theme.palette.warning,
        None,
    );
    let freq_bar = Rect::new(inner_scope.x, inner_scope.bottom() - 22.0, inner_scope.w, 22.0);
    dl.rect(freq_bar, Color::from_hex_a(0x090810, 0.78));
    for (i, f_lbl) in ["32 Hz", "125 Hz", "500 Hz", "2 kHz", "8 kHz", "20 kHz"]
        .into_iter()
        .enumerate()
    {
        let fx = freq_bar.x + 10.0 + (freq_bar.w - 64.0) * (i as f32 / 5.0);
        text.draw(
            dl,
            atlas,
            f_lbl,
            fx,
            freq_bar.y + 4.0,
            None,
            mono_style(9.8, 600, Color::from_hex(0xE8ECF4)),
        );
    }
    app.hits.push(HitTarget {
        rect: scope_well,
        id: HitId::SpectrumStage,
        cursor: CursorKind::Pointer,
    });

    sy += scope_h + 14.0;

    let play_w = 108.0;
    let play_r = Rect::new(sx, sy + 6.0, play_w, 34.0);
    draw_chip(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        play_r,
        if app.spectrum_playing { "PLAYING" } else { "PAUSED" },
        Some(if app.spectrum_playing { CoreIcon::Pause } else { CoreIcon::Play }),
        app.spectrum_playing,
        HitId::SpectrumPlayToggle,
        false,
    );

    let rem_w = (sw - play_w - 14.0).max(120.0);
    let half_s = (rem_w - 14.0) * 0.5;
    let gain_r = draw_labeled_slider(
        dl,
        text,
        atlas,
        theme,
        Rect::new(sx + play_w + 14.0, sy, half_s, 42.0),
        "Master Gain",
        &format!("{:.0}%", app.spectrum_gain * 100.0),
        app.spectrum_gain,
        0.15,
        1.20,
        app.active_slider.map(|(k, _)| k) == Some(SliderDrag::SpectrumGain),
    );
    let bpm_r = draw_labeled_slider(
        dl,
        text,
        atlas,
        theme,
        Rect::new(sx + play_w + 14.0 + half_s + 14.0, sy, half_s, 42.0),
        "Tempo",
        &format!("{:.0} BPM", app.spectrum_bpm),
        app.spectrum_bpm,
        72.0,
        174.0,
        app.active_slider.map(|(k, _)| k) == Some(SliderDrag::SpectrumBpm),
    );
    app.hits.push(HitTarget {
        rect: gain_r.inset_xy(-4.0, -4.0),
        id: HitId::RegisterSlot(108),
        cursor: CursorKind::Pointer,
    });
    app.hits.push(HitTarget {
        rect: bpm_r.inset_xy(-4.0, -4.0),
        id: HitId::RegisterSlot(109),
        cursor: CursorKind::Pointer,
    });

    sy += 54.0;
    let pass_note = "3 custom WGSL passes registered in this showcase (Spectrum, 3D PBR Raymarcher, Vortex Fluid). Renderer clamps scissor_rect, invokes CustomDrawPass::draw, and restores state cleanly.";
    text.draw_wrapped(
        dl,
        atlas,
        pass_note,
        sx,
        sy,
        sw,
        TextStyle::sans(11.8, readable_muted(theme, theme.palette.card)),
    );

    y = sp_card.y + sp_card.h + 20.0;

    // --- LOWER: Dense SoA Memory Layout + TextureAtlas Telemetry ---
    let mem_h = if mobile { 274.0 } else { 206.0 };
    let mem_card = Rect::new(ox, y, max_w, mem_h);
    let mem_inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        mem_card,
        &HudPanelConfig {
            title: "MEMORY // DENSE SOA DISPLAY LIST & TEXTURE ATLAS",
            chamfer: 12.0,
            corner_mask: ChamferMask::DIAGONAL,
            left_anchor_bar: true,
            ..Default::default()
        },
    );

    let mx = mem_inner.x;
    let mw = mem_inner.w;
    let my = mem_inner.y + 4.0;

    let structs: [(&str, u32, Color); 5] = [
        ("DrawOp", 16, theme.palette.success),
        ("SdfInstance", 144, theme.palette.primary_soft),
        ("TexInstance", 80, theme.palette.info),
        ("FxInstance", 80, theme.palette.warning),
        ("CustomDrawCmd", 44, theme.palette.primary),
    ];

    let half_mw = if mobile { mw } else { (mw - 24.0) * 0.56 };
    let mut sy2 = my;
    for (name, bytes, accent) in structs {
        let bar_max = (half_mw - 124.0 - 62.0).max(52.0);
        let frac = (bytes as f32 / 144.0).clamp(0.11, 1.0);
        text.draw(
            dl,
            atlas,
            name,
            mx,
            sy2 + 1.0,
            None,
            mono_style(11.5, 600, theme.palette.ink_strong),
        );
        let mcfg = HudMeterConfig {
            segments: 14,
            slant_px: 3.0,
            gap_px: 3.0,
            active_color: accent,
            peak_color: theme.palette.ink_strong,
            inactive_color: theme.palette.primary.with_alpha(0.16),
        };
        draw_hud_meter(dl, Rect::new(mx + 122.0, sy2 + 3.0, bar_max, 12.0), frac, &mcfg);
        let b_lbl = format!("{bytes} B");
        text.draw(
            dl,
            atlas,
            &b_lbl,
            mx + 122.0 + bar_max + 8.0,
            sy2 + 1.0,
            None,
            mono_style(11.5, 600, readable_accent(theme, accent, theme.palette.card)),
        );
        sy2 += 26.0;
    }

    if !mobile {
        let ax = mx + half_mw + 24.0;
        let aw = mw - half_mw - 24.0;
        let atlas_well = Rect::new(ax, my, aw, 132.0);
        dl.chamfer_rect(
            atlas_well,
            8.0,
            theme.palette.well.with_alpha(0.92),
            1.0,
            theme.palette.primary.with_alpha(0.32),
            ChamferMask::DIAGONAL,
        );
        let mut ay = atlas_well.y + 12.0;
        let a_mut = readable_muted(theme, theme.palette.well);
        text.draw(
            dl,
            atlas,
            "TEXTURE ATLAS LIVE SHELF",
            ax + 14.0,
            ay,
            None,
            TextStyle::sans_bold(11.5, theme.palette.ink_strong).with_letter_spacing(0.9),
        );
        ay += 22.0;
        draw_progress_bar_labeled(
            dl,
            text,
            atlas,
            theme,
            Rect::new(ax + 14.0, ay, aw - 28.0, 28.0),
            (app.last_atlas_usage_pct / 100.0).clamp(0.01, 1.0),
            Some("2048×2048 RGBA8 Shelf (auto-compact >= 94%)"),
            true,
            None,
        );
        ay += 38.0;
        let atlas_note = "Partial dirty-row uploads [min_y..max_y) · O(1) external_generation check · 96 MiB desktop / 48 MiB Android LRU · alpha-weighted mipmaps.";
        text.draw_wrapped(dl, atlas, atlas_note, ax + 14.0, ay, aw - 28.0, TextStyle::sans(11.5, a_mut));
    }

    (mem_card.y + mem_card.h + 28.0) - area.y
}
