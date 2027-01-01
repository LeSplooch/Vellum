//! Sector 07B (`07B // RUNTIME`): Platform-Hardened Runtime, 6-Target Matrix, Interactive
//! `SurfaceErrorTracker` Circuit Breaker Simulator (with scrollable HUD log!), Interactive
//! 11-Crate Dependency DAG, Cargo Feature Builder, and Copyable Rust Quickstart.

use vellum::prelude::*;

use crate::layout::{
    draw_chip, draw_code_well, draw_room_header, mono_style, readable_accent, readable_muted,
    subtle_border,
};
use crate::state::{
    CRATE_DAG, FEATURE_FLAG_NAMES, HitId, HitTarget, PlatformTarget, ShowcaseWebApp,
    hud_card_scroll_config,
};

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
    let mut y = area.y + if mobile { 12.0 } else { 18.0 };

    y = draw_room_header(
        dl,
        text,
        atlas,
        theme,
        ox,
        y,
        max_w,
        "07B",
        "HARDENED RUNTIME, 6 PLATFORMS & 11 CRATES",
        "Isolated GPU probing (strict Windows GL SetPixelFormat isolation + DX12 FXC), bounded SurfaceErrorTracker circuit breaker, generic Kotlin & Objective-C mobile bridges, and a clean acyclic 11-crate workspace.",
        mobile,
    );

    let gap = 16.0;
    let left_w = if narrow { max_w } else { (max_w - gap) * 0.52 };
    let right_w = if narrow { max_w } else { max_w - gap - left_w };
    let top_h = if mobile { 404.0 } else { 370.0 };

    // Left: 6-Platform GPU Backend & Native Bridge Matrix
    let p_card = Rect::new(ox, y, left_w, top_h);
    let p_in = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        p_card,
        &HudPanelConfig {
            title: "PLATFORMS // 6-TARGET GPU PROBE & OS BRIDGES",
            chamfer: 12.0,
            corner_mask: ChamferMask::TOP_LEFT | ChamferMask::BOTTOM_LEFT,
            left_anchor_bar: true,
            ..Default::default()
        },
    );
    let px = p_in.x;
    let pw = p_in.w;
    let mut py = p_in.y;

    let pcols = if mobile { 3 } else { 6 };
    let pcw = (pw - 6.0 * (pcols as f32 - 1.0)) / pcols as f32;
    for (i, plat) in PlatformTarget::ALL.into_iter().enumerate() {
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            Rect::new(px + (i % pcols) as f32 * (pcw + 6.0), py + (i / pcols) as f32 * 32.0, pcw, 27.0),
            plat.label(),
            None,
            app.selected_platform == plat,
            HitId::PlatformTab(plat),
            false,
        );
    }
    py += 6_usize.div_ceil(pcols) as f32 * 32.0 + 12.0;

    let well = Rect::new(px, py, pw, 128.0);
    dl.chamfer_rect(
        well,
        7.0,
        theme.palette.well.with_alpha(0.92),
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );
    let mut wy = well.y + 12.0;
    let wx = well.x + 14.0;
    let ww = well.w - 28.0;
    text.draw(
        dl,
        atlas,
        "ISOLATED WGPU::INSTANCE PROBE CHAIN",
        wx,
        wy,
        None,
        mono_style(10.8, 600, readable_accent(theme, theme.palette.warning, theme.palette.well)),
    );
    wy += 22.0;

    let probes = app.selected_platform.probes();
    let chain_str = probes.join("  ->  ");
    let (_, ch) = text.measure_wrapped(&chain_str, mono_style(11.8, 600, theme.palette.ink_strong), ww);
    text.draw_wrapped(dl, atlas, &chain_str, wx, wy, ww, mono_style(11.8, 600, theme.palette.ink_strong));
    wy += ch + 14.0;

    text.draw(
        dl,
        atlas,
        &format!("PresentPolicy: {}", app.selected_platform.present_policy()),
        wx,
        wy,
        Some(ww),
        mono_style(10.8, 400, readable_accent(theme, theme.palette.success, theme.palette.well)),
    );

    py += 140.0;
    text.draw_wrapped(
        dl,
        atlas,
        app.selected_platform.bridge_summary(),
        px,
        py,
        pw,
        TextStyle::sans(12.2, readable_muted(theme, theme.palette.card)),
    );

    // Right: Interactive SurfaceErrorTracker Circuit Breaker Simulator (with HUD Scrollbar!)
    let rx = if narrow { ox } else { ox + left_w + gap };
    let ry = if narrow { p_card.y + p_card.h + 16.0 } else { y };
    let rec_card = Rect::new(rx, ry, right_w, top_h);
    let r_in = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        rec_card,
        &HudPanelConfig {
            title: "RECOVERY // SURFACEERRORTRACKER CIRCUIT BREAKER",
            chamfer: 12.0,
            corner_mask: ChamferMask::TOP_RIGHT | ChamferMask::BOTTOM_RIGHT,
            right_anchor_bar: true,
            ..Default::default()
        },
    );

    let rix = r_in.x;
    let riw = r_in.w;
    let mut riy = r_in.y;

    let ibw = (riw - 18.0) / 4.0;
    for (i, (lbl, id)) in [
        ("TIMEOUT", HitId::InjectError("Timeout")),
        ("LOST", HitId::InjectError("Lost")),
        ("OOM", HitId::InjectError("OutOfMemory")),
        ("FRAME OK", HitId::InjectOk),
    ]
    .into_iter()
    .enumerate()
    {
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            Rect::new(rix + i as f32 * (ibw + 6.0), riy, ibw, 30.0),
            lbl,
            None,
            false,
            id,
            false,
        );
    }
    riy += 38.0;

    app.recovery_sim.prune(app.elapsed_secs);
    let cd = app.recovery_sim.cooldown_remaining(app.elapsed_secs);
    let status_bar = format!(
        "ACTION: {} | CONSEC: {} | REINITS: {}/3 (60s) | COOLDOWN: {:.1}s",
        app.recovery_sim.last_action,
        app.recovery_sim.consecutive_errors,
        app.recovery_sim.reinit_times.len(),
        cd
    );
    let status_col = match app.recovery_sim.last_action {
        "CircuitOpenWait" => theme.palette.danger,
        "ReinitGpu" => theme.palette.warning,
        "ReconfigureSurface" => theme.palette.primary_soft,
        _ => theme.palette.success,
    };
    text.draw_wrapped(
        dl,
        atlas,
        &status_bar,
        rix,
        riy,
        riw,
        mono_style(10.8, 600, readable_accent(theme, status_col, theme.palette.card)),
    );
    riy += 34.0;

    // Scrollable event log well with interactive chamfered HUD scrollbar!
    let log_well = Rect::new(rix, riy, riw, 160.0);
    dl.chamfer_rect(
        log_well,
        7.0,
        theme.palette.well.with_alpha(0.92),
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );
    let line_h = 22.0;
    let total_log_h = (app.recovery_sim.log.len() as f32 * line_h + 18.0).max(log_well.h);
    let log_cfg = hud_card_scroll_config();
    let log_lay = ScrollArea::layout(log_well, total_log_h, &log_cfg, &mut app.recovery_log_scroll);
    let log_scroll_y = app.recovery_log_scroll.offset().max(0.0);

    dl.push_clip(log_well.inset_xy(4.0, 4.0));
    let mut ly = log_well.y + 10.0 - log_scroll_y;
    for (i, entry) in app.recovery_sim.log.iter().enumerate() {
        if ly + line_h >= log_well.y && ly <= log_well.bottom() {
            let col = if i == 0 {
                theme.palette.ink_strong
            } else {
                readable_muted(theme, theme.palette.well)
            };
            text.draw(
                dl,
                atlas,
                entry,
                log_well.x + 12.0,
                ly,
                Some(log_well.w - 30.0),
                mono_style(10.8, 400, col),
            );
        }
        ly += line_h;
    }
    dl.pop_clip();

    if log_lay.scrollable {
        app.recovery_log_scroll_layout = Some(log_lay);
        draw_hud_scrollbar(dl, theme, &log_lay, &app.recovery_log_scroll);
    }

    riy += 168.0;
    text.draw(
        dl,
        atlas,
        "Thresholds: Timeout <4 retry / <8 reconfig / >=8 reinit · Lost >=3 · OOM >=2 · 5s cooldown",
        rix,
        riy,
        Some(riw),
        mono_style(10.0, 400, readable_muted(theme, theme.palette.card)),
    );

    y = rec_card.y + rec_card.h + 20.0;

    // Middle: Interactive 11-Crate Acyclic Dependency DAG
    let dag_h = if mobile { 436.0 } else { 338.0 };
    let dag_card = Rect::new(ox, y, max_w, dag_h);
    let d_in = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        dag_card,
        &HudPanelConfig {
            title: "WORKSPACE // 11 ACYCLIC CRATES (CLICK TO INSPECT DEPENDENCIES)",
            chamfer: 12.0,
            corner_mask: ChamferMask::DIAGONAL,
            left_anchor_bar: true,
            ..Default::default()
        },
    );

    let dx = d_in.x;
    let dw = d_in.w;
    let mut dy = d_in.y;

    let sel_crate = CRATE_DAG[app.selected_crate_idx.min(CRATE_DAG.len() - 1)];
    let dcols = if mobile { 2 } else if narrow { 4 } else { 6 };
    let node_w = (dw - 8.0 * (dcols as f32 - 1.0)) / dcols as f32;
    let node_h = 44.0;

    for (i, c) in CRATE_DAG.iter().enumerate() {
        let r = Rect::new(
            dx + (i % dcols) as f32 * (node_w + 8.0),
            dy + (i / dcols) as f32 * (node_h + 8.0),
            node_w,
            node_h,
        );
        let is_sel = i == app.selected_crate_idx;
        let is_dep = sel_crate.deps.contains(&c.name);
        let is_consumer = c.deps.contains(&sel_crate.name);
        let fill = if is_sel {
            theme.palette.card.lerp(theme.palette.warning, 0.28)
        } else if is_dep {
            theme.palette.card.lerp(theme.palette.primary, 0.22)
        } else if is_consumer {
            theme.palette.card.lerp(theme.palette.success, 0.22)
        } else {
            theme.palette.well
        };
        let border = if is_sel {
            theme.palette.warning
        } else if is_dep {
            theme.palette.primary_soft
        } else if is_consumer {
            theme.palette.success
        } else {
            subtle_border(theme)
        };
        dl.chamfer_rect(
            r,
            6.0,
            fill,
            if is_sel || is_dep || is_consumer { 1.4 } else { 1.0 },
            border,
            ChamferMask::DIAGONAL,
        );
        text.draw(
            dl,
            atlas,
            c.name,
            r.x + 10.0,
            r.y + 7.0,
            Some(r.w - 20.0),
            mono_style(
                11.0,
                600,
                if is_sel {
                    readable_accent(theme, theme.palette.warning, fill)
                } else {
                    theme.palette.ink_strong
                },
            ),
        );
        let tag = if c.wasm_clean {
            format!("{} · WASM", c.layer)
        } else {
            format!("{} · Native", c.layer)
        };
        text.draw(
            dl,
            atlas,
            &tag,
            r.x + 10.0,
            r.y + 24.0,
            Some(r.w - 20.0),
            TextStyle::sans(10.2, readable_muted(theme, fill)),
        );
        app.hits.push(HitTarget {
            rect: r,
            id: HitId::CrateNode(i),
            cursor: CursorKind::Pointer,
        });
    }

    let dag_rows = CRATE_DAG.len().div_ceil(dcols);
    dy += dag_rows as f32 * (node_h + 8.0) + 12.0;

    let info_h = (d_in.bottom() - dy).max(118.0);
    let info_well = Rect::new(dx, dy, dw, info_h);
    dl.chamfer_rect(
        info_well,
        7.0,
        theme.palette.well.with_alpha(0.92),
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );
    let i_acc = readable_accent(theme, theme.palette.warning, theme.palette.well);
    let i_ok = readable_accent(theme, theme.palette.success, theme.palette.well);
    let i_mut = readable_muted(theme, theme.palette.well);
    let header_line = format!(
        "{}  [{}]  ·  {}",
        sel_crate.name,
        sel_crate.layer,
        if sel_crate.wasm_clean {
            "WASM-clean (wasm32-unknown-unknown)"
        } else {
            "Native desktop / mobile layer"
        }
    );
    let iw = info_well.w - 28.0;
    text.draw(dl, atlas, &header_line, info_well.x + 14.0, info_well.y + 12.0, Some(iw), mono_style(11.5, 600, i_acc));
    let sum_s = TextStyle::sans(12.2, theme.palette.ink);
    let (_, sum_h) = text.measure_wrapped(sel_crate.summary, sum_s, iw);
    text.draw_wrapped(dl, atlas, sel_crate.summary, info_well.x + 14.0, info_well.y + 34.0, iw, sum_s);
    text.draw_wrapped(
        dl,
        atlas,
        &format!("Key exports: {}", sel_crate.key_types),
        info_well.x + 14.0,
        (info_well.y + 34.0 + sum_h + 8.0).min(info_well.bottom() - 24.0),
        iw,
        mono_style(10.8, 400, if sel_crate.wasm_clean { i_ok } else { i_mut }),
    );

    y = dag_card.y + dag_card.h + 20.0;

    // Bottom: Interactive Cargo Feature Builder + Quickstart
    let q_h = if mobile { 366.0 } else { 264.0 };
    let q_card = Rect::new(ox, y, max_w, q_h);
    let q_in = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        q_card,
        &HudPanelConfig {
            title: "CARGO // FEATURE BUILDER & VERIFICATION COMMANDS",
            chamfer: 12.0,
            corner_mask: ChamferMask::DIAGONAL,
            left_anchor_bar: true,
            ..Default::default()
        },
    );

    let qx = q_in.x;
    let qw = q_in.w;
    let mut qy = q_in.y;

    let fcols = if mobile { 2 } else { 5 };
    let fcw = (qw - 6.0 * (fcols as f32 - 1.0)) / fcols as f32;
    for (i, name) in FEATURE_FLAG_NAMES.into_iter().enumerate() {
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            Rect::new(qx + (i % fcols) as f32 * (fcw + 6.0), qy + (i / fcols) as f32 * 32.0, fcw, 26.0),
            name,
            None,
            app.feature_flags[i],
            HitId::FeatureFlag(i),
            false,
        );
    }
    qy += 10_usize.div_ceil(fcols) as f32 * 32.0 + 12.0;

    let cargo_line = app.build_cargo_toml_line();
    let code_w = if mobile { qw } else { qw - 186.0 };
    draw_code_well(
        dl,
        text,
        atlas,
        theme,
        Rect::new(qx, qy, code_w, 96.0),
        &[
            &cargo_line,
            "cargo run -p vellum --example gallery        # 4-theme switcher + 10k VirtualList",
            "cargo run -p vellum --example studio_mixer   # Custom WGSL stereo spectrum & scope",
            "cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings",
        ],
    );

    let cbtn_r = if mobile {
        Rect::new(qx, qy + 104.0, qw, 36.0)
    } else {
        Rect::new(qx + code_w + 14.0, qy + 28.0, 172.0, 38.0)
    };
    draw_chip(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        cbtn_r,
        "COPY CARGO.TOML",
        Some(CoreIcon::Copy),
        true,
        HitId::CopyCargoToml,
        false,
    );

    (q_card.y + q_card.h + 28.0) - area.y
}
