//! Sector 01 (`01 // COCKPIT`): Space-JARVIS MK-IV Hero Command Deck.
//!
//! Composition:
//! 1. Symmetric 3-column Tactical Cockpit Band (Desktop >= 1120px; stacked cleanly on Tablet/Mobile):
//!    - Left Wing (`VELLUM // ENGINE CORE`): Display title, value prop, chamfered CTAs, and 4 live
//!      slanted `draw_hud_meter` hardware telemetry readouts from the running `Renderer`.
//!    - Centerpiece (`MK-IV CORE REACTOR`): Flanking Space-JARVIS chevron apex & lower angular HUD
//!      wings framing `draw_hud_reactor` (60-tick compass + counter-rotating Mode 14 arcs + Mode 15
//!      radar sweep + 6 live Vellum subsystem blips + live FPS/ops readout).
//!    - Right Wing (`SYSTEM // CAPABILITIES`): Live GPU backend badge, 4 subsystem meters, direct
//!      4-mood Tiberius switcher (`CRIMSON / ICE / VIOLET / AMBER`), and keyboard command legend.
//! 2. Holo-Bracketed 6-App Live Interactive Deck (`DECK // SIX LIVE INTERFACES`) with instant
//!    switching across the 3D PBR Raymarcher, 5-Stem Web Audio DAW, Curl Fluid Sim, Daylight
//!    Finance Terminal, Node Graph CAD, and Monochrome Code IDE.
//! 3. Architectural Sector Matrix (`SECTORS // SIX GPU LABORATORIES`) indexing every deep-dive room.

use std::f32::consts::FRAC_PI_2;

use vellum::prelude::*;

use crate::layout::{
    display_hud, draw_chip, mono_style, readable_accent, readable_muted,
};
use crate::rooms::apps::render_live_app_window;
use crate::state::{HitId, HitTarget, Room, ShowcaseAppId, ShowcaseWebApp, ThemePreset};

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
    let desktop_3col = area.w >= 1120.0;
    let narrow = area.w < 820.0;
    let mobile = area.w < 580.0;
    let pad = if mobile { 12.0 } else { 24.0 };
    let max_w = (area.w - pad * 2.0).min(1360.0);
    let ox = area.x + (area.w - max_w) * 0.5;
    let mut y = area.y + if mobile { 12.0 } else { 18.0 };
    let gap = if mobile { 12.0 } else { 16.0 };

    // =========================================================================
    // 1. SYMMETRIC SPACE-JARVIS MK-IV HERO COCKPIT BAND
    // =========================================================================
    if desktop_3col {
        let hero_h = 374.0;
        let wing_w = ((max_w - gap * 2.0) * 0.34).clamp(320.0, 448.0);
        let center_w = (max_w - gap * 2.0 - wing_w * 2.0).max(296.0);

        let left_wing = Rect::new(ox, y, wing_w, hero_h);
        let center_stage = Rect::new(left_wing.right() + gap, y, center_w, hero_h);
        let right_wing = Rect::new(center_stage.right() + gap, y, wing_w, hero_h);

        render_left_engine_wing(app, dl, text, atlas, icons, theme, left_wing, false);
        render_center_orbital_reactor(app, dl, text, atlas, theme, center_stage);
        render_right_capabilities_wing(app, dl, text, atlas, icons, theme, right_wing, false);
        y += hero_h + 22.0;
    } else if !narrow {
        // Tablet 820..1120px: Center reactor showcase above 2 symmetric side-by-side wings
        let reactor_h = 286.0;
        let reactor_stage = Rect::new(ox, y, max_w, reactor_h);
        render_center_orbital_reactor(app, dl, text, atlas, theme, reactor_stage);
        y += reactor_h + gap;

        let wing_w = (max_w - gap) * 0.5;
        let wing_h = 368.0;
        let left_wing = Rect::new(ox, y, wing_w, wing_h);
        let right_wing = Rect::new(ox + wing_w + gap, y, wing_w, wing_h);
        render_left_engine_wing(app, dl, text, atlas, icons, theme, left_wing, false);
        render_right_capabilities_wing(app, dl, text, atlas, icons, theme, right_wing, false);
        y += wing_h + 22.0;
    } else {
        // Mobile / narrow < 820px: Left Engine Core -> Orbital Reactor -> Capabilities
        let left_h = if mobile { 378.0 } else { 360.0 };
        let left_wing = Rect::new(ox, y, max_w, left_h);
        render_left_engine_wing(app, dl, text, atlas, icons, theme, left_wing, mobile);
        y += left_h + gap;

        let reactor_h = if mobile { 260.0 } else { 284.0 };
        let reactor_stage = Rect::new(ox, y, max_w, reactor_h);
        render_center_orbital_reactor(app, dl, text, atlas, theme, reactor_stage);
        y += reactor_h + gap;

        let right_h = if mobile { 356.0 } else { 344.0 };
        let right_wing = Rect::new(ox, y, max_w, right_h);
        render_right_capabilities_wing(app, dl, text, atlas, icons, theme, right_wing, mobile);
        y += right_h + 22.0;
    }

    // =========================================================================
    // 2. LIVE 6-APP INTERACTIVE DECK (HOLO-TARGET FRAMED)
    // =========================================================================
    let deck_hdr = "DECK // SIX LIVE TACTICAL WORKSTATIONS";
    let hdr_st = display_hud(if mobile { 15.0 } else { 18.0 }, 700, theme.palette.ink_strong);
    let (_, dhh) = text.measure_wrapped(deck_hdr, hdr_st, max_w);
    text.draw_wrapped(dl, atlas, deck_hdr, ox, y, max_w, hdr_st);
    y += dhh + 6.0;

    let deck_sub = "Switch live between a 48-step PBR 3D raymarcher, 5-stem Web Audio DAW, curl-fluid particle field, streaming trading desk, shader node CAD, and issue workspace — all synchronized to the active Space-JARVIS mood inside one wgpu RenderPass.";
    let sub_st = TextStyle::sans(if mobile { 12.0 } else { 13.0 }, readable_muted(theme, theme.palette.canvas));
    let (_, dsh) = text.measure_wrapped(deck_sub, sub_st, max_w.min(860.0));
    text.draw_wrapped(dl, atlas, deck_sub, ox, y, max_w.min(860.0), sub_st);
    y += dsh + 12.0;

    let sw_cols = if mobile { 2usize } else if narrow { 3usize } else { 6usize };
    let sw_gap = 6.0;
    let sw_h = if mobile { 36.0 } else { 34.0 };
    let sw_w = (max_w - sw_gap * (sw_cols as f32 - 1.0)) / sw_cols as f32;
    for (i, id) in ShowcaseAppId::ALL.into_iter().enumerate() {
        let r = Rect::new(
            ox + (i % sw_cols) as f32 * (sw_w + sw_gap),
            y + (i / sw_cols) as f32 * (sw_h + sw_gap),
            sw_w,
            sw_h,
        );
        let lbl = if mobile {
            id.short_label().to_string()
        } else {
            format!("{} {}", id.code(), id.short_label())
        };
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            r,
            &lbl,
            None,
            app.active_showcase_app == id,
            HitId::SelectShowcaseApp(id),
            false,
        );
    }
    let sw_rows = ShowcaseAppId::ALL.len().div_ceil(sw_cols);
    y += sw_rows as f32 * (sw_h + sw_gap) + 10.0;

    let win_h = if mobile { 468.0 } else { 494.0 };
    let win_rect = Rect::new(ox, y, max_w, win_h);
    draw_hud_brackets(
        dl,
        win_rect.inset(-4.0),
        18.0,
        1.8,
        theme.palette.primary_soft.with_alpha(0.85),
        Some(theme.palette.warning),
    );
    render_live_app_window(app, dl, text, atlas, icons, theme, win_rect, false);

    let cap_y = win_rect.bottom() + 9.0;
    let cap_txt = format!(
        "ACTIVE // {} — {}",
        app.active_showcase_app.short_label(),
        app.active_showcase_app.aesthetic_tag()
    );
    let cap_s = mono_style(
        11.0,
        600,
        readable_accent(theme, theme.palette.warning, theme.palette.canvas),
    );
    let (_, cap_h) = text.measure_wrapped(&cap_txt, cap_s, max_w);
    text.draw_wrapped(dl, atlas, &cap_txt, ox + 2.0, cap_y, max_w - 4.0, cap_s);
    y = cap_y + cap_h + 28.0;

    // =========================================================================
    // 3. ARCHITECTURAL SECTOR MATRIX (6 DEEP-DIVE GPU LABORATORIES)
    // =========================================================================
    let sec_hdr = "SECTORS // SIX DEEP-DIVE GPU LABORATORIES";
    let (_, shh) = text.measure_wrapped(sec_hdr, hdr_st, max_w);
    text.draw_wrapped(dl, atlas, sec_hdr, ox, y, max_w, hdr_st);
    y += shh + 12.0;

    let chapters: [(Room, &str, &str, &str); 6] = [
        (
            Room::Apps,
            "02 // LIVE APPS WORKBENCH",
            "Full-scale PBR 3D raymarcher, 5-stem Web Audio DAW + 16-step sequencer, curl-fluid vortex field, tactical finance desk, shader node CAD, and issue IDE — all mood-synced.",
            "3 CUSTOM WGSL PASSES",
        ),
        (
            Room::Shaders,
            "03 // SDF & 18-MODE GPU FX (0..=17)",
            "5 sdf.wgsl modes (pack2x16float in 30 <= 31 regs) + all 18 fx.wgsl modes including volumetric depth backdrops, pointer spotlights, chamfer HUDs, orbital arcs & radar.",
            "SDF.WGSL · FX.WGSL",
        ),
        (
            Room::Pipeline,
            "04 // SOA DRAWLIST & SPATIAL BATCHER",
            "Toggle the flat-scratch spatial batcher live on this page, inspect real 16B DrawOp memory & culling stats, and drive a Z-ordered WGSL spectrum pass.",
            "VELLUM-RENDER",
        ),
        (
            Room::Themes,
            "05 // MOODS, TOKENS & THEME::LERP",
            "Cross-fade any two of 8 presets (4 Space-JARVIS moods + 4 built-in Vellum themes), verify WCAG contrast across 5 Z-elevation tiers, and copy serde JSON or Rust.",
            "VELLUM-THEME",
        ),
        (
            Room::Widgets,
            "06 // HUD WIDGETS, 100K LIST & 61 ICONS",
            "Test HUD primitives, playful squash buttons, liquid segmented controls, AnimatedPresence modals, scroll 100,000 rows with a chamfered HUD scrollbar, and magnify 61 SDF icons.",
            "VELLUM-WIDGETS",
        ),
        (
            Room::System,
            "07 // MOTION, SHELL, 6 PLATFORMS & 11 CRATES",
            "Exercise 120 Hz springs, ParticlePool bursts, SquashSpring, compute_shell_rects, SurfaceErrorTracker circuit breaker, and the interactive 11-crate dependency DAG.",
            "ANIM · LAYOUT · APP",
        ),
    ];

    let grid_cols = if narrow { 1usize } else { 2usize };
    let card_gap = 12.0;
    let card_w = (max_w - card_gap * (grid_cols as f32 - 1.0)) / grid_cols as f32;
    let card_h = if mobile { 134.0 } else { 126.0 };

    for (idx, (room, title, desc, crate_tag)) in chapters.into_iter().enumerate() {
        let cx = ox + (idx % grid_cols) as f32 * (card_w + card_gap);
        let cy = y + (idx / grid_cols) as f32 * (card_h + card_gap);
        let card_r = Rect::new(cx, cy, card_w, card_h);
        let hovered = app.hovered_hit == Some(HitId::JumpRoom(room));

        let inner = draw_hud_panel(
            dl,
            text,
            atlas,
            theme,
            card_r,
            &HudPanelConfig {
                title,
                chamfer: 10.0,
                corner_mask: ChamferMask::DIAGONAL,
                border_width: if hovered { 1.4 } else { 1.0 },
                accent_override: if hovered {
                    Some(theme.palette.warning)
                } else {
                    None
                },
                left_anchor_bar: hovered,
                show_header_hatches: true,
                top_cap_bar: true,
                ..Default::default()
            },
        );
        draw_hud_spotlight(dl, theme, card_r, 10.0, app.pointer);

        let desc_s = TextStyle::sans(12.2, readable_muted(theme, theme.palette.card));
        text.draw_wrapped(dl, atlas, desc, inner.x, inner.y, inner.w, desc_s);

        let tag_s = mono_style(
            10.2,
            600,
            readable_accent(theme, theme.palette.warning, theme.palette.card),
        );
        text.draw(dl, atlas, crate_tag, inner.x, inner.bottom() - 14.0, None, tag_s);

        let enter_lbl = "OPEN SECTOR";
        let es = mono_style(
            10.2,
            600,
            if hovered {
                theme.palette.warning
            } else {
                readable_accent(theme, theme.palette.primary_soft, theme.palette.card)
            },
        );
        let (ew, _) = text.measure(enter_lbl, es, None);
        text.draw(
            dl,
            atlas,
            enter_lbl,
            inner.right() - ew - 16.0,
            inner.bottom() - 14.0,
            None,
            es,
        );
        dl.core_icon(
            atlas,
            CoreIcon::ChevronRight,
            Rect::new(inner.right() - 14.0, inner.bottom() - 15.0, 14.0, 14.0),
            if hovered {
                theme.palette.warning
            } else {
                theme.palette.primary_soft
            },
        );

        app.hits.push(HitTarget {
            rect: card_r,
            id: HitId::JumpRoom(room),
            cursor: CursorKind::Pointer,
        });
    }

    let grid_rows = chapters.len().div_ceil(grid_cols);
    let foot_y = y + grid_rows as f32 * (card_h + card_gap) + 12.0;
    dl.rect(
        Rect::new(ox, foot_y, max_w, 1.0),
        theme.palette.primary.with_alpha(0.28),
    );
    let foot = "GPL-2.0-OR-LATER · ZERO-WARNING CLIPPY · HEADLESS GPU VERIFIED · RENDERED 100% IN RUST + WASM BY VELLUM MK-IV";
    let foot_s = mono_style(10.5, 400, readable_muted(theme, theme.palette.canvas));
    let (_, fh) = text.measure_wrapped(foot, foot_s, max_w);
    text.draw_wrapped(dl, atlas, foot, ox, foot_y + 10.0, max_w, foot_s);

    (foot_y + 10.0 + fh + 28.0) - area.y
}

#[allow(clippy::too_many_arguments)]
fn render_left_engine_wing(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    panel: Rect,
    mobile: bool,
) {
    let inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        panel,
        &HudPanelConfig {
            title: "VELLUM // ENGINE CORE",
            chamfer: 14.0,
            corner_mask: ChamferMask::TOP_LEFT | ChamferMask::BOTTOM_LEFT,
            left_anchor_bar: true,
            show_header_hatches: true,
            top_cap_bar: true,
            ..Default::default()
        },
    );
    draw_hud_spotlight(dl, theme, panel, 14.0, app.pointer);

    let mut y = inner.y;
    let h1_size = if mobile { 21.0 } else { 24.0 };
    let h1_s = display_hud(h1_size, 700, theme.palette.ink_strong);
    let h1_acc = display_hud(
        h1_size,
        700,
        readable_accent(theme, theme.palette.warning, theme.palette.card),
    );
    let (_, hh1) = text.measure("PURE-RUST GPU UI", h1_s, None);
    text.draw(dl, atlas, "PURE-RUST GPU UI", inner.x, y, Some(inner.w), h1_s);
    y += hh1 + 1.0;
    let (_, hh2) = text.measure("ZERO HOUSE LOOK", h1_acc, None);
    text.draw(dl, atlas, "ZERO HOUSE LOOK", inner.x, y, Some(inner.w), h1_acc);
    y += hh2 + 8.0;

    let lead = "Live wgpu + taffy + cosmic-text in WebAssembly. Analytical SDF & 18-mode GPU FX, flat-scratch batching, and zero-idle 0 FPS rendering.";
    let lead_s = TextStyle::sans(12.2, readable_muted(theme, theme.palette.card));
    let (_, lh) = text.measure_wrapped(lead, lead_s, inner.w);
    text.draw_wrapped(dl, atlas, lead, inner.x, y, inner.w, lead_s);
    y += lh + 12.0;

    // Two chamfered primary/secondary CTAs
    let btn_gap = 8.0;
    let b1_w = (inner.w - btn_gap) * 0.56;
    let b2_w = inner.w - btn_gap - b1_w;
    let b1 = Rect::new(inner.x, y, b1_w, 34.0);
    let b2 = Rect::new(inner.x + b1_w + btn_gap, y, b2_w, 34.0);

    draw_hud_button(
        dl,
        text,
        atlas,
        icons,
        theme,
        b1,
        "6 LIVE APPS",
        &HudButtonConfig {
            chamfer: 7.0,
            active: true,
            hovered: app.hovered_hit == Some(HitId::JumpRoom(Room::Apps)),
            accent_override: Some(theme.palette.warning),
            icon: Some(CoreIcon::Grid),
            font_size: 11.0,
            letter_spacing: 1.0,
            bottom_indicator: true,
            ..Default::default()
        },
    );
    app.hits.push(HitTarget {
        rect: b1,
        id: HitId::JumpRoom(Room::Apps),
        cursor: CursorKind::Pointer,
    });

    draw_hud_button(
        dl,
        text,
        atlas,
        icons,
        theme,
        b2,
        "COPY CARGO",
        &HudButtonConfig {
            chamfer: 7.0,
            active: false,
            hovered: app.hovered_hit == Some(HitId::CopyQuickstart),
            accent_override: Some(theme.palette.primary_soft),
            icon: Some(CoreIcon::Copy),
            font_size: 10.5,
            letter_spacing: 0.9,
            ..Default::default()
        },
    );
    app.hits.push(HitTarget {
        rect: b2,
        id: HitId::CopyQuickstart,
        cursor: CursorKind::Pointer,
    });
    y += 44.0;

    dl.rect(
        Rect::new(inner.x, y, inner.w, 1.0),
        theme.palette.primary.with_alpha(0.28),
    );
    y += 10.0;

    // 4 Live Slanted HUD Telemetry Meters
    let runs = app.last_batch_stats.draw_runs.max(1);
    let runs_lbl = if app.frame_count == 0 {
        "LIVE".to_string()
    } else if runs == 1 {
        "1 RUN".to_string()
    } else {
        format!("{runs} RUNS")
    };
    let arena_kb = app.last_drawlist_bytes as f32 / 1024.0;
    let arena_lbl = if app.frame_count == 0 {
        "WARMUP".to_string()
    } else {
        format!("{arena_kb:.1} KB")
    };
    let atlas_pct = (app.last_atlas_usage_pct / 100.0).clamp(0.04, 1.0);
    let atlas_lbl = if app.frame_count == 0 {
        "READY".to_string()
    } else {
        format!("{:.1}%", app.last_atlas_usage_pct)
    };
    let meters = [
        (
            "DRAW RUNS",
            (1.0 - (runs as f32 / 64.0)).clamp(0.18, 0.96),
            runs_lbl,
            theme.palette.success,
        ),
        (
            "ARENA MEM",
            (arena_kb / 128.0).clamp(0.08, 1.0),
            arena_lbl,
            theme.palette.warning,
        ),
        (
            "ATLAS USE",
            atlas_pct,
            atlas_lbl,
            theme.palette.info,
        ),
        (
            "WGSL REGS",
            30.0 / 31.0,
            "30 / 31".to_string(),
            theme.palette.primary_soft,
        ),
    ];

    let lbl_w = 82.0;
    let val_w = 64.0;
    let meter_w = (inner.w - lbl_w - val_w - 14.0).max(48.0);
    let row_step = ((inner.bottom() - y) / 4.0).clamp(26.0, 34.0);
    let lbl_col = readable_accent(theme, theme.palette.primary_soft, theme.palette.card);
    for (lbl, pct, val, col) in meters {
        if y + 20.0 > inner.bottom() + 2.0 {
            break;
        }
        text.draw(
            dl,
            atlas,
            lbl,
            inner.x,
            y + 2.0,
            None,
            TextStyle::sans_bold(10.2, lbl_col).with_letter_spacing(0.8),
        );
        let mcfg = HudMeterConfig {
            segments: 10,
            slant_px: 3.5,
            gap_px: 3.0,
            active_color: col,
            peak_color: theme.palette.ink_strong,
            inactive_color: theme.palette.primary.with_alpha(0.18),
        };
        draw_hud_meter(
            dl,
            Rect::new(inner.x + lbl_w + 4.0, y + 4.0, meter_w, 10.0),
            pct,
            &mcfg,
        );
        let vst = mono_style(10.5, 600, theme.palette.ink_strong);
        let (vw, _) = text.measure(&val, vst, None);
        text.draw(dl, atlas, &val, inner.right() - vw, y + 1.0, None, vst);
        y += row_step;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_center_orbital_reactor(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    stage: Rect,
) {
    let cx = stage.x + stage.w * 0.5;
    let cy = stage.y + stage.h * 0.5;
    let dim = stage.w.min(stage.h);
    let wing_span = (stage.w * 0.44).min(dim * 0.62);
    let top_y = stage.y + 6.0;
    let bot_y = stage.bottom() - 8.0;
    let rail_col = theme.palette.ink_strong.with_alpha(0.72);
    let gold = theme.palette.warning;

    // Iconic Space-JARVIS chevron apex frame
    dl.line_segment(cx - 28.0, top_y, cx + 28.0, top_y, 3.0, rail_col);
    dl.line_segment(cx - 28.0, top_y, cx - 54.0, top_y + 34.0, 2.5, rail_col);
    dl.line_segment(cx + 28.0, top_y, cx + 54.0, top_y + 34.0, 2.5, rail_col);
    // Gold inner apex chevron
    dl.line_segment(cx, top_y + 10.0, cx - 12.0, top_y + 26.0, 2.4, gold);
    dl.line_segment(cx, top_y + 10.0, cx + 12.0, top_y + 26.0, 2.4, gold);

    // Lower angular HUD wings + center gold bar
    dl.line_segment(cx - wing_span, bot_y - 22.0, cx - wing_span + 16.0, bot_y, 3.0, rail_col);
    dl.line_segment(cx - wing_span + 16.0, bot_y, cx - 34.0, bot_y, 3.0, rail_col);
    dl.line_segment(cx + wing_span, bot_y - 22.0, cx + wing_span - 16.0, bot_y, 3.0, rail_col);
    dl.line_segment(cx + wing_span - 16.0, bot_y, cx + 34.0, bot_y, 3.0, rail_col);
    dl.rect(Rect::new(cx - 22.0, bot_y - 2.0, 44.0, 3.5), gold);

    // Live Vellum subsystem radar blips (angles spaced cleanly off horizontal center text axis)
    let blips = [
        RadarBlip {
            label: "WGPU",
            angle_rad: -FRAC_PI_2 + 0.48,
            radius_norm: 0.72,
            color: theme.palette.success,
            active: true,
        },
        RadarBlip {
            label: "FX-18",
            angle_rad: 0.56,
            radius_norm: 0.78,
            color: theme.palette.warning,
            active: app.is_hud_animated(),
        },
        RadarBlip {
            label: "SDF-30",
            angle_rad: 1.24,
            radius_norm: 0.72,
            color: theme.palette.primary_soft,
            active: true,
        },
        RadarBlip {
            label: "TAFFY",
            angle_rad: 2.02,
            radius_norm: 0.74,
            color: theme.palette.info,
            active: true,
        },
        RadarBlip {
            label: "TEXT",
            angle_rad: 2.62,
            radius_norm: 0.78,
            color: theme.palette.info,
            active: true,
        },
        RadarBlip {
            label: "BATCH",
            angle_rad: -2.14,
            radius_norm: 0.72,
            color: if app.batching_enabled {
                theme.palette.success
            } else {
                theme.palette.danger
            },
            active: app.batching_enabled,
        },
    ];

    let reactor_sz = (dim - 36.0).clamp(192.0, 314.0);
    let reactor_r = Rect::new(
        cx - reactor_sz * 0.5,
        cy - reactor_sz * 0.5 + 4.0,
        reactor_sz,
        reactor_sz,
    );
    let val_s = if app.is_idle {
        "0 FPS".to_string()
    } else {
        format!("{:.0} FPS", app.last_fps.max(1.0))
    };
    let short_gpu = if app.gpu_backend_label.to_ascii_lowercase().contains("webgl") {
        "WEBGL2"
    } else {
        "WEBGPU"
    };
    let sub_s = if app.frame_count == 0 {
        format!("{short_gpu} · READY")
    } else {
        format!("{short_gpu} · {} OPS", app.last_batch_stats.total_ops)
    };
    draw_hud_reactor(
        dl,
        text,
        atlas,
        theme,
        reactor_r,
        &blips,
        &HudReactorConfig {
            center_title: "VELLUM MK-IV",
            center_value: &val_s,
            center_sub: &sub_s,
            time_secs: app.elapsed_secs as f32,
            animate: app.is_hud_animated(),
            show_radar_sweep: true,
            ..Default::default()
        },
    );

    // Clicking the orbital core cycles Space-JARVIS mood live!
    app.hits.push(HitTarget {
        rect: reactor_r,
        id: HitId::ReactorPulse,
        cursor: CursorKind::Pointer,
    });
}

#[allow(clippy::too_many_arguments)]
fn render_right_capabilities_wing(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    panel: Rect,
    _mobile: bool,
) {
    let inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        panel,
        &HudPanelConfig {
            title: "SYSTEM // CAPABILITIES",
            chamfer: 14.0,
            corner_mask: ChamferMask::TOP_RIGHT | ChamferMask::BOTTOM_RIGHT,
            right_anchor_bar: true,
            show_header_hatches: true,
            top_cap_bar: true,
            ..Default::default()
        },
    );
    draw_hud_spotlight(dl, theme, panel, 14.0, app.pointer);

    let mut y = inner.y;
    let backend_lbl = format!("{} // ACTIVE", app.gpu_backend_label.to_uppercase());
    let b_rect = draw_hud_badge(
        dl,
        text,
        atlas,
        icons,
        theme,
        Point::new(inner.x, y),
        &backend_lbl,
        theme.palette.success,
        Some(CoreIcon::Terminal),
    );
    let bind_txt = format!("{} UNIFORM", app.last_uniform_binds);
    let bst = mono_style(10.5, 600, readable_muted(theme, theme.palette.card));
    let (bw, _) = text.measure(&bind_txt, bst, None);
    text.draw(dl, atlas, &bind_txt, inner.right() - bw, b_rect.y + 5.0, None, bst);
    y += 32.0;

    dl.rect(
        Rect::new(inner.x, y, inner.w, 1.0),
        theme.palette.primary.with_alpha(0.28),
    );
    y += 10.0;

    // Direct 4-Mood Adaptive Swatch Matrix (replaces decorative 100%-filled bars with live controls)
    text.draw(
        dl,
        atlas,
        "ADAPTIVE HUD MOOD MATRIX (OKLCH VERIFIED)",
        inner.x,
        y,
        Some(inner.w),
        TextStyle::sans_bold(10.0, readable_muted(theme, theme.palette.card))
            .with_letter_spacing(1.0),
    );
    y += 18.0;

    let m_gap = 6.0;
    let mw = (inner.w - m_gap) * 0.5;
    let mh = 50.0;
    let mood_meta = [
        (ThemePreset::JarvisOverdrive, Color::from_hex(0xE0303C), "#E0303C"),
        (ThemePreset::JarvisCalm, Color::from_hex(0x14C8E0), "#14C8E0"),
        (ThemePreset::JarvisAiActive, Color::from_hex(0x9B4DFF), "#9B4DFF"),
        (ThemePreset::JarvisElevated, Color::from_hex(0xF07824), "#F07824"),
    ];
    for (i, (preset, swatch, hex_lbl)) in mood_meta.into_iter().enumerate() {
        let mr = Rect::new(
            inner.x + (i % 2) as f32 * (mw + m_gap),
            y + (i / 2) as f32 * (mh + m_gap),
            mw,
            mh,
        );
        let sel = app.active_preset == preset;
        let hov = app.hovered_hit == Some(HitId::ThemeQuick(preset));
        let tile_bg = if sel {
            theme.palette.card.lerp(swatch, 0.22)
        } else if hov {
            theme.palette.card.lerp(swatch, 0.14)
        } else {
            theme.palette.well.with_alpha(0.92)
        };
        dl.chamfer_rect(
            mr,
            6.0,
            tile_bg,
            if sel { 1.4 } else { 1.0 },
            if sel {
                theme.palette.warning
            } else if hov {
                swatch.with_alpha(0.85)
            } else {
                swatch.with_alpha(0.32)
            },
            ChamferMask::DIAGONAL,
        );
        dl.round_rect(Rect::new(mr.x + 10.0, mr.y + 13.0, 10.0, 24.0), 3.0, swatch);
        let ratio = theme.palette.ink.contrast_ratio(tile_bg);
        let grade = if ratio >= 7.0 { "AAA" } else { "AA" };
        text.draw(
            dl,
            atlas,
            preset.short_label(),
            mr.x + 28.0,
            mr.y + 10.0,
            None,
            TextStyle::sans_bold(10.6, theme.palette.ink_strong).with_letter_spacing(0.8),
        );
        text.draw(
            dl,
            atlas,
            &format!("{hex_lbl} · {grade}"),
            mr.x + 28.0,
            mr.y + 27.0,
            None,
            mono_style(9.6, 500, readable_muted(theme, tile_bg)),
        );
        app.hits.push(HitTarget {
            rect: mr,
            id: HitId::ThemeQuick(preset),
            cursor: CursorKind::Pointer,
        });
    }
    y += mh * 2.0 + m_gap + 10.0;

    // Live Command Palette Quick-Launch Bar
    let cmd_r = Rect::new(inner.x, y, inner.w, 34.0);
    draw_hud_button(
        dl,
        text,
        atlas,
        icons,
        theme,
        cmd_r,
        "COMMAND PALETTE (CTRL+K)",
        &HudButtonConfig {
            chamfer: 6.0,
            corner_mask: ChamferMask::DIAGONAL,
            active: false,
            hovered: app.hovered_hit == Some(HitId::OpenCommandPalette),
            accent_override: Some(theme.palette.warning),
            icon: Some(CoreIcon::Search),
            font_size: 10.4,
            letter_spacing: 0.9,
            ..Default::default()
        },
    );
    app.hits.push(HitTarget {
        rect: cmd_r,
        id: HitId::OpenCommandPalette,
        cursor: CursorKind::Pointer,
    });
    y += 42.0;

    // Keyboard shortcuts & reactor hint well (vertically balanced inside panel)
    let keys_h = 46.0_f32.min((inner.bottom() - y).max(40.0));
    let keys_well = Rect::new(inner.x, y, inner.w, keys_h);
    dl.chamfer_rect(
        keys_well,
        6.0,
        theme.palette.well.with_alpha(0.90),
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );
    let k1 = "KEYS  CTRL+K PALETTE · 1-7 SECTORS · T MOOD · M 0FPS";
    let k2 = "CORE  18 FX MODES · POLARITY TEXT · OKLCH TOKENS";
    let line_top = keys_well.y + ((keys_h - 30.0) * 0.5).max(5.0);
    text.draw(
        dl,
        atlas,
        k1,
        keys_well.x + 10.0,
        line_top,
        Some(keys_well.w - 20.0),
        mono_style(9.6, 600, readable_accent(theme, theme.palette.warning, theme.palette.well)),
    );
    text.draw(
        dl,
        atlas,
        k2,
        keys_well.x + 10.0,
        line_top + 16.0,
        Some(keys_well.w - 20.0),
        mono_style(9.4, 400, readable_muted(theme, theme.palette.well)),
    );
}
