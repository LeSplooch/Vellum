//! Sector 07A (`07A // MOTION`): Tactile Spring Choreography (`vellum-anim`) & Adaptive 3-Pane
//! Shell (`vellum-layout`).

use vellum::prelude::*;

use crate::layout::{
    draw_chip, draw_labeled_slider, draw_room_header, mono_style, readable_accent, readable_muted,
    subtle_border,
};
use crate::state::{ALL_EASES, HitId, HitTarget, MOTION_PRESETS, ShowcaseWebApp, SliderDrag};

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
        "07A",
        "TACTILE SPRING CHOREOGRAPHY & ADAPTIVE SHELL",
        "Substepped 120 Hz harmonic springs, bounded ParticlePool GPU bursts, SquashSpring & ImpulseSpring pads, StaggerConfig cascades, AnimTelemetry, and adaptive multi-pane shell layout.",
        mobile,
    );

    let gap = 16.0;
    let left_w = if narrow { max_w } else { (max_w - gap) * 0.52 };
    let right_w = if narrow { max_w } else { max_w - gap - left_w };
    let sp_h = if mobile { 596.0 } else { 566.0 };

    // Left: Interactive SpringVec2 + ParticlePool Arena
    let sp_card = Rect::new(ox, y, left_w, sp_h);
    let s_in = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        sp_card,
        &HudPanelConfig {
            title: "SPRINGS // SPRINGVEC2 + PARTICLEPOOL ARENA",
            chamfer: 12.0,
            corner_mask: ChamferMask::TOP_LEFT | ChamferMask::BOTTOM_LEFT,
            left_anchor_bar: true,
            ..Default::default()
        },
    );

    let sx = s_in.x;
    let sw = s_in.w;
    let mut sy = s_in.y;

    let mpw = (sw - 12.0) / 3.0;
    for (i, (lbl, mp)) in [
        ("COZY CHAOS", MotionPreset::CozyChaos),
        ("GENTLE", MotionPreset::Gentle),
        ("REDUCED", MotionPreset::Reduced),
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
            Rect::new(sx + i as f32 * (mpw + 6.0), sy, mpw, 28.0),
            lbl,
            None,
            app.motion_preset == mp,
            HitId::MotionPresetChoice(mp),
            false,
        );
    }
    sy += 34.0;

    let pw = (sw - 24.0) / 5.0;
    for (i, (lbl, _, _)) in MOTION_PRESETS.into_iter().enumerate() {
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            Rect::new(sx + i as f32 * (pw + 6.0), sy, pw, 26.0),
            lbl,
            None,
            app.spring_preset_idx == i,
            HitId::SpringPreset(i),
            false,
        );
    }
    sy += 34.0;

    let arena_h = 216.0;
    let arena = Rect::new(sx, sy, sw, arena_h);
    app.spring_arena_rect = arena;
    dl.chamfer_rect(
        arena,
        8.0,
        theme.palette.well.with_alpha(0.92),
        1.0,
        theme.palette.primary.with_alpha(0.35),
        ChamferMask::DIAGONAL,
    );
    draw_hud_brackets(
        dl,
        arena.inset(4.0),
        12.0,
        1.3,
        theme.palette.primary_soft.with_alpha(0.6),
        Some(theme.palette.warning),
    );

    dl.push_clip(arena);
    let tx = arena.x + app.spring_puck.x.target.clamp(0.08, 0.92) * arena.w;
    let ty = arena.y + app.spring_puck.y.target.clamp(0.12, 0.88) * arena.h;
    dl.rect_bordered(
        Rect::new(tx - 10.0, ty - 10.0, 20.0, 20.0),
        CornerRadii::all(10.0),
        Color::TRANSPARENT,
        1.5,
        theme.palette.warning.with_alpha(0.75),
    );

    let px = arena.x + app.spring_puck.x.value.clamp(0.05, 0.95) * arena.w;
    let py = arena.y + app.spring_puck.y.value.clamp(0.08, 0.92) * arena.h;
    if theme.ambient_effects {
        dl.ambient_pool(
            Rect::new(px - 56.0, py - 56.0, 112.0, 112.0),
            theme.palette.primary.with_alpha(0.32),
            0.0,
        );
    }
    let puck_r = Rect::new(px - 25.0, py - 25.0, 50.0, 50.0);
    dl.chamfer_rect(
        puck_r,
        10.0,
        theme.palette.primary,
        1.6,
        theme.palette.warning,
        ChamferMask::ALL,
    );
    dl.core_icon(
        atlas,
        CoreIcon::Sparkles,
        Rect::new(puck_r.center().x - 10.0, puck_r.center().y - 10.0, 20.0, 20.0),
        theme.palette.ink_on_primary,
    );

    draw_particles(dl, &app.motion_particles, Some(arena));

    for b in &app.bursts {
        let a = b.alpha();
        if a > 0.01 {
            let bs = TextStyle::sans_bold(b.size, b.color.with_alpha(a));
            text.draw(dl, atlas, &b.text, b.x, b.y, None, bs);
        }
    }

    let vel = app.spring_puck.x.velocity.hypot(app.spring_puck.y.velocity);
    let settled = app.spring_puck.x.is_settled() && app.spring_puck.y.is_settled();
    let v_lbl = format!(
        "v = {:.2} · {}",
        vel,
        if settled {
            "SETTLED (0 FPS)"
        } else {
            "INTEGRATING @ 120 HZ SUBSTEP"
        }
    );
    text.draw(
        dl,
        atlas,
        &v_lbl,
        arena.x + 12.0,
        arena.bottom() - 22.0,
        None,
        mono_style(10.5, 600, readable_muted(theme, theme.palette.well)),
    );
    dl.pop_clip();

    app.hits.push(HitTarget {
        rect: arena,
        id: HitId::SpringArena,
        cursor: if app.dragging_puck {
            CursorKind::Grabbing
        } else {
            CursorKind::Grab
        },
    });
    sy += arena_h + 14.0;

    let half = (sw - 14.0) * 0.5;
    let k_r = draw_labeled_slider(
        dl, text, atlas, theme, Rect::new(sx, sy, half, 42.0),
        "Stiffness (k)", &format!("{:.0}", app.spring_stiffness), app.spring_stiffness, 80.0, 700.0,
        app.active_slider.map(|(k, _)| k) == Some(SliderDrag::SpringStiffness),
    );
    let d_r = draw_labeled_slider(
        dl, text, atlas, theme, Rect::new(sx + half + 14.0, sy, half, 42.0),
        "Damping (c)", &format!("{:.0}", app.spring_damping), app.spring_damping, 6.0, 60.0,
        app.active_slider.map(|(k, _)| k) == Some(SliderDrag::SpringDamping),
    );
    app.hits.push(HitTarget {
        rect: k_r.inset_xy(-4.0, -4.0),
        id: HitId::RegisterSlot(112),
        cursor: CursorKind::Pointer,
    });
    app.hits.push(HitTarget {
        rect: d_r.inset_xy(-4.0, -4.0),
        id: HitId::RegisterSlot(113),
        cursor: CursorKind::Pointer,
    });
    sy += 52.0;

    let p_btns: [(&str, HitId); 5] = [
        ("SPARKLES", HitId::MotionParticleEmit(0)),
        ("CONFETTI", HitId::MotionParticleEmit(1)),
        ("CRUMBS", HitId::MotionParticleEmit(2)),
        ("RING POP", HitId::MotionParticleEmit(3)),
        ("TEXT POP", HitId::FireBurst),
    ];
    let pcols = if mobile { 3 } else { 5 };
    let pbw = (sw - 6.0 * (pcols as f32 - 1.0)) / pcols as f32;
    for (i, (lbl, hid)) in p_btns.into_iter().enumerate() {
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            Rect::new(sx + (i % pcols) as f32 * (pbw + 6.0), sy + (i / pcols) as f32 * 34.0, pbw, 28.0),
            lbl,
            None,
            false,
            hid,
            false,
        );
    }
    sy += 5_usize.div_ceil(pcols) as f32 * 34.0 + 6.0;

    let ratio = app.spring_damping / (2.0 * app.spring_stiffness.sqrt());
    let regime = if ratio < 0.95 {
        "Underdamped (springy overshoot)"
    } else if ratio <= 1.05 {
        "Critically damped (fastest settle)"
    } else {
        "Overdamped (smooth exponential)"
    };
    text.draw(
        dl,
        atlas,
        &format!("Damping ratio zeta = {ratio:.2} · {regime}"),
        sx,
        sy,
        Some(sw),
        mono_style(11.0, 400, readable_muted(theme, theme.palette.card)),
    );

    // Right: Adaptive 3-Pane Shell Simulator
    let rx = if narrow { ox } else { ox + left_w + gap };
    let ry = if narrow { sp_card.y + sp_card.h + 16.0 } else { y };
    let sh_card = Rect::new(rx, ry, right_w, sp_h);
    let sh_in = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        sh_card,
        &HudPanelConfig {
            title: "LAYOUT // ADAPTIVE SHELL (COMPUTE_SHELL_RECTS)",
            chamfer: 12.0,
            corner_mask: ChamferMask::TOP_RIGHT | ChamferMask::BOTTOM_RIGHT,
            right_anchor_bar: true,
            ..Default::default()
        },
    );

    let ax = sh_in.x;
    let aw = sh_in.w;
    let mut ay = sh_in.y;

    let w_sl = draw_labeled_slider(
        dl, text, atlas, theme, Rect::new(ax, ay, aw, 42.0),
        "Simulated Viewport Width", &format!("{:.0} px", app.shell_sim_width), app.shell_sim_width, 360.0, 1440.0,
        app.active_slider.map(|(k, _)| k) == Some(SliderDrag::ShellWidth),
    );
    app.hits.push(HitTarget {
        rect: w_sl.inset_xy(-4.0, -4.0),
        id: HitId::RegisterSlot(114),
        cursor: CursorKind::Pointer,
    });
    ay += 50.0;

    let r_sl = draw_labeled_slider(
        dl, text, atlas, theme, Rect::new(ax, ay, aw, 42.0),
        "Desktop right_rail_factor (0.0 -> 1.0)", &format!("{:.2}", app.shell_right_rail), app.shell_right_rail, 0.0, 1.0,
        app.active_slider.map(|(k, _)| k) == Some(SliderDrag::ShellRightRail),
    );
    app.hits.push(HitTarget {
        rect: r_sl.inset_xy(-4.0, -4.0),
        id: HitId::RegisterSlot(115),
        cursor: CursorKind::Pointer,
    });
    ay += 54.0;

    let sim_vp = Rect::new(0.0, 0.0, app.shell_sim_width, 760.0);
    let rects = compute_shell_rects_with_rail(sim_vp, app.shell_right_rail);

    let preview_well = Rect::new(ax, ay, aw, 206.0);
    dl.chamfer_rect(
        preview_well,
        8.0,
        theme.palette.well.with_alpha(0.92),
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );

    let inner = preview_well.inset_xy(14.0, 14.0);
    let scale = (inner.w / sim_vp.w).min(inner.h / sim_vp.h);
    let box_w = sim_vp.w * scale;
    let box_h = sim_vp.h * scale;
    let bx = inner.center().x - box_w * 0.5;
    let by = inner.center().y - box_h * 0.5;
    let map_rect = |r: Rect| Rect::new(bx + r.x * scale, by + r.y * scale, r.w * scale, r.h * scale);

    dl.chamfer_rect(
        Rect::new(bx, by, box_w, box_h),
        6.0,
        theme.palette.canvas,
        1.5,
        subtle_border(theme),
        ChamferMask::ALL,
    );

    if let Some(left) = rects.left_pane {
        let lr = map_rect(left);
        dl.chamfer_rect(lr, 4.0, theme.palette.warning.with_alpha(0.28), 1.0, theme.palette.warning, ChamferMask::DIAGONAL);
        if lr.w > 28.0 {
            text.draw(dl, atlas, "L", lr.center().x - 4.0, lr.center().y - 7.0, None, mono_style(11.0, 600, theme.palette.ink_strong));
        }
    }
    let cr = map_rect(rects.center_well);
    dl.chamfer_rect(cr, 4.0, theme.palette.primary.with_alpha(0.22), 1.4, theme.palette.primary_soft, ChamferMask::DIAGONAL);
    text.draw(dl, atlas, "CENTER WELL", cr.center().x - 38.0, cr.center().y - 7.0, None, mono_style(10.5, 600, theme.palette.ink_strong));

    if let Some(right) = rects.right_pane
        && app.shell_right_rail > 0.05
    {
        let rr = map_rect(right);
        dl.chamfer_rect(
            rr,
            4.0,
            theme.palette.success.with_alpha(0.28 * app.shell_right_rail),
            1.0,
            theme.palette.success,
            ChamferMask::DIAGONAL,
        );
        if rr.w > 28.0 {
            text.draw(dl, atlas, "R", rr.center().x - 4.0, rr.center().y - 7.0, None, mono_style(11.0, 600, theme.palette.ink_strong));
        }
    }

    ay += 218.0;
    let class_lbl = format!(
        "ViewportClass::{:?} · left={} · center={:.0}×{:.0} · right={}",
        rects.class,
        rects.left_pane.map(|r| format!("{:.0}px", r.w)).unwrap_or_else(|| "None".into()),
        rects.center_well.w,
        rects.center_well.h,
        rects.right_pane.map(|r| format!("{:.0}px", r.w)).unwrap_or_else(|| "None".into()),
    );
    text.draw_wrapped(
        dl,
        atlas,
        &class_lbl,
        ax,
        ay,
        aw,
        mono_style(11.2, 600, readable_accent(theme, theme.palette.warning, theme.palette.card)),
    );
    ay += 38.0;

    let flex_note = "Zero-reallocation FlexTree wraps taffy flexbox + CSS Grid while compute_shell_rects handles 3-pane desktop, 2-pane tablet, and 1-pane mobile automatically.";
    text.draw_wrapped(dl, atlas, flex_note, ax, ay, aw, TextStyle::sans(12.0, readable_muted(theme, theme.palette.card)));

    y = sh_card.y + sh_card.h + 20.0;

    // Middle: Tactile Choreography Lab
    let chor_h = if mobile { 344.0 } else { 210.0 };
    let chor_card = Rect::new(ox, y, max_w, chor_h);
    let c_in = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        chor_card,
        &HudPanelConfig {
            title: "CHOREOGRAPHY // SQUASHSPRING, STAGGERCONFIG & ANIMTELEMETRY",
            chamfer: 12.0,
            corner_mask: ChamferMask::DIAGONAL,
            left_anchor_bar: true,
            ..Default::default()
        },
    );

    let cx = c_in.x;
    let cw = c_in.w;
    let cy = c_in.y + 4.0;

    let pad_w = if mobile { cw } else { (cw - 20.0) * 0.36 };
    let stag_x = if mobile { cx } else { cx + pad_w + 20.0 };
    let stag_w = if mobile { cw } else { cw - pad_w - 20.0 };
    let stag_y = if mobile { cy + 124.0 } else { cy };

    let base_pad = Rect::new(cx, cy + 4.0, pad_w, 86.0);
    let morphed = app.squash_spring.morph_rect(base_pad);
    let hop_y = app.impulse_spring.offset().clamp(-1.5, 1.5) * 6.0;
    let drawn_pad = Rect::new(morphed.x, morphed.y - hop_y, morphed.w, morphed.h);
    let pad_hov = app.hovered_hit == Some(HitId::SquashPad);
    dl.chamfer_rect(
        drawn_pad,
        12.0,
        if pad_hov { theme.palette.primary_soft } else { theme.palette.primary },
        1.6,
        theme.palette.warning,
        ChamferMask::DIAGONAL,
    );
    let (sx_sc, sy_sc) = app.squash_spring.scale_xy();
    let pad_t1 = "PRESS & RELEASE TACTILE PAD";
    let ps1 = TextStyle::sans_bold(12.5, theme.palette.ink_on_primary).with_letter_spacing(0.9);
    let (p1w, _) = text.measure(pad_t1, ps1, None);
    text.draw(dl, atlas, pad_t1, drawn_pad.center().x - p1w * 0.5, drawn_pad.center().y - 16.0, None, ps1);
    let pad_t2 = format!("scale {:.2}×{:.2} · impulse {:+.2}", sx_sc, sy_sc, app.impulse_spring.offset());
    let ps2 = mono_style(10.5, 600, theme.palette.ink_on_primary.with_alpha(0.90));
    let (p2w, _) = text.measure(&pad_t2, ps2, None);
    text.draw(dl, atlas, &pad_t2, drawn_pad.center().x - p2w * 0.5, drawn_pad.center().y + 4.0, None, ps2);
    app.hits.push(HitTarget {
        rect: base_pad,
        id: HitId::SquashPad,
        cursor: CursorKind::Pointer,
    });

    let st_hdr_w = (stag_w - 138.0).max(100.0);
    text.draw(
        dl,
        atlas,
        "STAGGERCONFIG::LIST() CASCADE",
        stag_x,
        stag_y + 4.0,
        Some(st_hdr_w),
        TextStyle::sans_bold(11.5, theme.palette.ink_strong).with_letter_spacing(0.8),
    );
    draw_chip(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        Rect::new(stag_x + stag_w - 132.0, stag_y, 132.0, 26.0),
        "REPLAY STAGGER",
        Some(CoreIcon::Refresh),
        false,
        HitId::StaggerReplay,
        false,
    );

    let chip_y = stag_y + 34.0;
    let scfg = StaggerConfig::list().scaled(app.motion_intensity.stagger_scale().max(0.01));
    let reduced = app.reduced_motion || app.motion_intensity.is_reduced();
    let chip_labels = ["01 SDF", "02 FX16", "03 WGSL", "04 BATCH", "05 POOL", "06 IDLE"];
    let scw = (stag_w - 30.0) / 6.0;
    for (i, lbl) in chip_labels.into_iter().enumerate() {
        let p = scfg.eased(i, app.stagger_elapsed, reduced).clamp(0.0, 1.0);
        let slide = (1.0 - p) * 14.0;
        let r = Rect::new(stag_x + i as f32 * (scw + 6.0), chip_y + slide, scw, 32.0);
        let alpha = p.clamp(0.08, 1.0);
        dl.chamfer_rect(
            r,
            5.0,
            theme.palette.well.mul_alpha(alpha),
            1.0,
            theme.palette.primary.with_alpha(0.50 * alpha),
            ChamferMask::DIAGONAL,
        );
        let ls = mono_style(10.0, 600, theme.palette.ink_strong.mul_alpha(alpha));
        let (lw, lh) = text.measure(lbl, ls, None);
        if lw < r.w - 4.0 {
            text.draw(dl, atlas, lbl, r.center().x - lw * 0.5, r.y + (r.h - lh) * 0.5, None, ls);
        }
    }

    let tel = app.anim_bank.telemetry(app.motion_particles.len());
    let tel_y = chip_y + 44.0;
    let tel_well = Rect::new(stag_x, tel_y, stag_w, 40.0);
    dl.chamfer_rect(
        tel_well,
        6.0,
        theme.palette.well.with_alpha(0.92),
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );
    let tel_str = format!(
        "AnimTelemetry: {} active / {} total springs (peak {}, cap {}) · {} particles · {:?}",
        tel.active_springs,
        tel.total_springs,
        tel.peak_springs,
        tel.max_springs_capacity,
        tel.active_particles,
        app.anim_bank.motion_state()
    );
    text.draw_wrapped(
        dl,
        atlas,
        &tel_str,
        tel_well.x + 12.0,
        tel_well.y + 11.0,
        tel_well.w - 24.0,
        mono_style(10.5, 600, readable_accent(theme, theme.palette.success, theme.palette.well)),
    );

    y = chor_card.y + chor_card.h + 20.0;

    // Bottom: 10 Analytical Ease Curves
    let ease_h = if mobile { 276.0 } else { 212.0 };
    let ease_card = Rect::new(ox, y, max_w, ease_h);
    let e_in = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        ease_card,
        &HudPanelConfig {
            title: "EASING // TEN ANALYTICAL CURVES (VELLUM_ANIM::EASE)",
            chamfer: 12.0,
            corner_mask: ChamferMask::DIAGONAL,
            left_anchor_bar: true,
            ..Default::default()
        },
    );

    let ex = e_in.x;
    let ew = e_in.w;
    let mut ey = e_in.y + 2.0;

    let ecols = if mobile { 2 } else { 5 };
    let ecw = (ew - 6.0 * (ecols as f32 - 1.0)) / ecols as f32;
    for (i, (lbl, _)) in ALL_EASES.into_iter().enumerate() {
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            Rect::new(ex + (i % ecols) as f32 * (ecw + 6.0), ey + (i / ecols) as f32 * 32.0, ecw, 26.0),
            lbl,
            None,
            app.ease_idx == i,
            HitId::EaseCurve(i),
            false,
        );
    }
    ey += 10_usize.div_ceil(ecols) as f32 * 32.0 + 10.0;

    let plot_r = Rect::new(ex, ey, ew, 62.0);
    dl.chamfer_rect(
        plot_r,
        6.0,
        theme.palette.well.with_alpha(0.92),
        1.0,
        theme.palette.primary.with_alpha(0.32),
        ChamferMask::DIAGONAL,
    );
    let (_, ease) = ALL_EASES[app.ease_idx.min(ALL_EASES.len() - 1)];
    let steps = 48usize;
    let inner_p = plot_r.inset_xy(14.0, 12.0);
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let v = ease.eval(t).clamp(-0.2, 1.2);
        let dx = inner_p.x + t * inner_p.w;
        let dy = inner_p.y + inner_p.h - ((v + 0.15) / 1.3) * inner_p.h;
        pts.push((dx, dy));
    }
    dl.polyline(&pts, 2.2, theme.palette.primary_soft);
    let play_t = if !app.is_hud_animated() {
        0.5
    } else {
        (app.elapsed_secs as f32 * 0.55) % 1.0
    };
    let play_v = ease.eval(play_t).clamp(-0.2, 1.2);
    let hx = inner_p.x + play_t * inner_p.w;
    let hy = inner_p.y + inner_p.h - ((play_v + 0.15) / 1.3) * inner_p.h;
    dl.round_rect(Rect::new(hx - 5.0, hy - 5.0, 10.0, 10.0), 5.0, theme.palette.warning);

    (ease_card.y + ease_card.h + 28.0) - area.y
}
