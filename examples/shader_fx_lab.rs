//! Vellum Interactive 16-Mode Procedural GPU FX & 5-Mode SDF Museum.
//!
//! Demonstrates EVERY built-in GPU shader mode in `fx.wgsl` (modes 0–15) and `sdf.wgsl`
//! (modes 0–4) simultaneously inside one interactive grid, packed strictly within the
//! `30 <= 31` GLES3 / WebGL2 inter-stage register budget:
//! - Click any FX tile to inspect its exact `DrawList` call and highlight it with HUD brackets
//! - Switch across all 8 built-in themes (`1`–`8`) with live `Theme::lerp` interpolation
//! - Scrub the parameter slider to drive reveals, gauges, ripples, coin flips, and arcs live
//!
//! Run with:
//! `cargo run -p vellum --example shader_fx_lab`

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use vellum::prelude::*;

const FX_MODES: [(&str, &str); 16] = [
    ("00 · AMBIENT BLEED", "dl.fx_ambient_pool(r, accent, phase)"),
    ("01 · SPOILER VEIL", "dl.spoiler_veil(r, reveal, sparkle, bg)"),
    ("02 · 270° GAUGE", "dl.radial_gauge(r, pct, thick, end, start)"),
    ("03 · RIPPLE RING", "dl.ripple_ring(r, progress, accent)"),
    ("04 · DUST EMBERS", "dl.fx_ember(r, twinkle, warning)"),
    ("05 · DUAL-RING ORB", "dl.magic_orb(r, primary, warning)"),
    ("06 · 3D METAL COIN", "dl.coin_3d(r, flip, tilt, glint, gold, accent)"),
    ("07 · 3D SCULPT DIE", "dl.die_3d(r, rx, ry, style, body, accent)"),
    ("08 · STARBURST", "dl.starburst_flare(r, prog, inten, seed, a, b)"),
    ("09 · 360° RING", "dl.progress_ring_with_handle(r, pct, t, h, a, b)"),
    ("10 · VECTOR LINES", "dl.polyline(&pts, width, color)"),
    ("11 · AREA FILL", "dl.area_trapezoid(x0, y0, x1, y1, base, top, bot)"),
    ("12 · 45° CHAMFER", "dl.chamfer_rect(r, ch, fill, bw, border, mask)"),
    ("13 · TACTICAL GRID", "dl.hud_grid(r, spacing, speed, glow, a, b)"),
    ("14 · PARTIAL ARC", "dl.arc_ring(r, start, sweep, thick, a, b)"),
    ("15 · RADAR SWEEP", "dl.radar_sweep(r, angle, trail, rings, a, b)"),
];

const ALL_THEMES: [&str; 8] = [
    "OVERDRIVE",
    "CALM ICE",
    "AI VIOLET",
    "ELEVATED",
    "VELVET",
    "DAYLIGHT",
    "OBSIDIAN",
    "CONTRAST",
];

struct ShaderFxLabApp {
    theme_idx: usize,
    from_theme: Theme,
    to_theme: Theme,
    theme_blend: f32,
    selected_mode: usize,
    anim_time: f32,
    playing: bool,
    pointer: Point,
    param_slider: SliderState,
    tile_rects: [Rect; 16],
    theme_rects: [Rect; 8],
    slider_rect: Rect,
    play_rect: Rect,
}

impl ShaderFxLabApp {
    fn new() -> Self {
        let initial = Theme::jarvis_overdrive();
        Self {
            theme_idx: 0,
            from_theme: initial.clone(),
            to_theme: initial,
            theme_blend: 1.0,
            selected_mode: 15,
            anim_time: 1.8,
            playing: true,
            pointer: Point::new(-1.0, -1.0),
            param_slider: SliderState::new(0.72),
            tile_rects: [Rect::ZERO; 16],
            theme_rects: [Rect::ZERO; 8],
            slider_rect: Rect::ZERO,
            play_rect: Rect::ZERO,
        }
    }

    fn theme_for(idx: usize) -> Theme {
        match idx % 8 {
            0 => Theme::jarvis_overdrive(),
            1 => Theme::jarvis_calm(),
            2 => Theme::jarvis_ai_active(),
            3 => Theme::jarvis_elevated(),
            4 => Theme::velvet_dark(),
            5 => Theme::daylight_paper(),
            6 => Theme::obsidian_studio(),
            _ => Theme::high_contrast(),
        }
    }

    fn select_theme(&mut self, idx: usize) {
        let next = idx % 8;
        self.from_theme = self.current_theme();
        self.to_theme = Self::theme_for(next);
        self.theme_idx = next;
        self.theme_blend = 0.0;
    }

    fn current_theme(&self) -> Theme {
        if self.theme_blend >= 0.999 {
            self.to_theme.clone()
        } else {
            self.from_theme
                .lerp(&self.to_theme, Ease::CubicOut.eval(self.theme_blend))
        }
    }
}

impl VellumApp for ShaderFxLabApp {
    fn init(&mut self, ctx: &mut InitCtx<'_>) {
        *ctx.theme = self.current_theme();
    }

    fn on_event(&mut self, event: UiEvent, ctx: &mut EventCtx<'_>) -> bool {
        if handle_slider_event(
            &event,
            self.slider_rect,
            &SliderConfig::default(),
            &mut self.param_slider,
        ) {
            return true;
        }
        match event {
            UiEvent::PointerMove { x, y } => {
                self.pointer = Point::new(x, y);
                true
            }
            UiEvent::PointerDown {
                x,
                y,
                button: MouseButton::Left,
            } => {
                self.pointer = Point::new(x, y);
                for (i, r) in self.theme_rects.iter().enumerate() {
                    if r.contains(x, y) {
                        self.select_theme(i);
                        return true;
                    }
                }
                if self.play_rect.contains(x, y) {
                    self.playing = !self.playing;
                    return true;
                }
                for (i, r) in self.tile_rects.iter().enumerate() {
                    if r.contains(x, y) {
                        self.selected_mode = i;
                        return true;
                    }
                }
                false
            }
            UiEvent::KeyDown { key, .. } => match key {
                Key::Character(ref s) if s.len() == 1 => {
                    if let Some(d) = s.chars().next().and_then(|c| c.to_digit(10))
                        && (1..=8).contains(&d)
                    {
                        self.select_theme((d - 1) as usize);
                        return true;
                    }
                    false
                }
                Key::Named(NamedKey::Space) => {
                    self.playing = !self.playing;
                    true
                }
                Key::Named(NamedKey::Escape) => {
                    ctx.request_exit();
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn render(&mut self, ctx: &mut FrameCtx<'_>) {
        let dt = ctx.dt.clamp(0.001, 0.05);
        if self.theme_blend < 1.0 {
            self.theme_blend = (self.theme_blend + dt * 3.8).min(1.0);
            ctx.request_animation();
        }
        if self.playing && !ctx.reduced_motion {
            self.anim_time += dt;
            ctx.request_animation();
        }

        let theme = self.current_theme();
        *ctx.theme = theme.clone();
        ctx.set_clear_color(theme.palette.canvas);

        let safe = ctx.safe_rect();
        let t = self.anim_time;
        let param = self.param_slider.value;

        draw_hud_top_rail(
            ctx.draw,
            Rect::new(safe.x, safe.y, safe.w, 3.0),
            theme.palette.primary,
            theme.palette.warning,
            t,
            self.playing && !ctx.reduced_motion,
        );

        let pad = 14.0;
        let hdr = Rect::new(safe.x + pad, safe.y + 10.0, safe.w - pad * 2.0, 50.0);
        ctx.draw.chamfer_rect(
            hdr,
            9.0,
            theme.palette.pane.with_alpha(0.94),
            1.0,
            theme.palette.primary.with_alpha(0.5),
            ChamferMask::DIAGONAL,
        );

        let title_st = TextStyle::sans_bold(theme.sp(14.0), theme.palette.ink_strong)
            .with_letter_spacing(1.4);
        let sub_st = TextStyle::mono(theme.sp(10.0), theme.palette.ink_muted);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "VELLUM // 16-MODE GPU FX + 5-MODE SDF LAB",
            hdr.x + 14.0,
            hdr.y + 7.0,
            None,
            title_st,
        );
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "30 <= 31 INTER-STAGE REGISTERS (GLES3 / WEBGL2 SAFE)  ·  KEYS 1-8 ALL 8 THEMES",
            hdr.x + 14.0,
            hdr.y + 28.0,
            None,
            sub_st,
        );

        let mut any_hover = false;
        self.play_rect = Rect::new(hdr.right() - 88.0, hdr.y + 10.0, 76.0, 30.0);
        let ph = self.play_rect.contains(self.pointer.x, self.pointer.y);
        any_hover |= ph;
        draw_hud_button(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            self.play_rect,
            if self.playing { "LIVE" } else { "IDLE" },
            &HudButtonConfig {
                active: self.playing,
                hovered: ph,
                font_size: 9.8,
                ..Default::default()
            },
        );

        let mut tx = self.play_rect.x - 8.0;
        for i in (0..8).rev() {
            let w = 74.0;
            tx -= w;
            self.theme_rects[i] = Rect::new(tx, hdr.y + 10.0, w, 30.0);
            let h = self.theme_rects[i].contains(self.pointer.x, self.pointer.y);
            any_hover |= h;
            draw_hud_button(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                ctx.icons,
                &theme,
                self.theme_rects[i],
                ALL_THEMES[i],
                &HudButtonConfig {
                    active: self.theme_idx == i,
                    hovered: h,
                    font_size: 8.8,
                    letter_spacing: 0.4,
                    bottom_indicator: true,
                    ..Default::default()
                },
            );
            tx -= 4.0;
        }

        // 4x4 Grid of ALL 16 fx.wgsl modes!
        let footer_h = 46.0;
        let sdf_strip_h = 104.0;
        let grid_y = hdr.bottom() + 10.0;
        let grid_h = (safe.bottom() - grid_y - sdf_strip_h - footer_h - 32.0).max(280.0);
        let gap = 10.0;
        let cell_w = (hdr.w - gap * 3.0) / 4.0;
        let cell_h = (grid_h - gap * 3.0) / 4.0;
        let cap_st = TextStyle::mono_bold(theme.sp(9.6), theme.palette.ink_muted);

        for (i, (mode_label, _)) in FX_MODES.iter().enumerate() {
            let col = i % 4;
            let row = i / 4;
            let r = Rect::new(
                hdr.x + col as f32 * (cell_w + gap),
                grid_y + row as f32 * (cell_h + gap),
                cell_w,
                cell_h,
            );
            self.tile_rects[i] = r;
            let selected = i == self.selected_mode;
            let hovered = r.contains(self.pointer.x, self.pointer.y);
            any_hover |= hovered;

            ctx.draw.chamfer_rect(
                r,
                8.0,
                theme.palette.card.with_alpha(0.92),
                if selected { 1.6 } else { 1.0 },
                if selected {
                    theme.palette.warning
                } else if hovered {
                    theme.palette.primary_soft
                } else {
                    theme.palette.primary.with_alpha(0.36)
                },
                ChamferMask::DIAGONAL,
            );
            ctx.text
                .draw(ctx.draw, ctx.atlas, mode_label, r.x + 10.0, r.y + 6.0, None, cap_st);

            let stage = Rect::new(r.x + 8.0, r.y + 22.0, r.w - 16.0, (r.h - 28.0).max(28.0));
            let sq = stage.w.min(stage.h);
            let sq_r = Rect::new(
                stage.x + (stage.w - sq) * 0.5,
                stage.y + (stage.h - sq) * 0.5,
                sq,
                sq,
            );

            ctx.draw.push_clip(stage);
            match i {
                0 => ctx.draw.fx_ambient_pool(stage, theme.palette.primary, t),
                1 => ctx.draw.spoiler_veil(
                    stage.inset(4.0),
                    (param * 0.65).clamp(0.0, 0.85),
                    theme.palette.warning,
                    theme.palette.well,
                ),
                2 => ctx.draw.radial_gauge(
                    sq_r,
                    param,
                    (sq * 0.12).clamp(4.0, 10.0),
                    theme.palette.warning,
                    theme.palette.primary,
                ),
                3 => {
                    ctx.draw
                        .ripple_ring(sq_r, (t * 0.45).fract(), theme.palette.primary_soft);
                    ctx.draw
                        .ripple_ring(sq_r, (t * 0.45 + 0.5).fract(), theme.palette.warning);
                }
                4 => {
                    for e in 0..7 {
                        let fx = stage.x + ((e as f32 + 0.5) / 7.0) * stage.w;
                        let fy = stage.y
                            + stage.h * (0.25 + 0.5 * ((t * 0.9 + e as f32 * 1.1).sin() * 0.5 + 0.5));
                        let sz = 14.0 + (e % 3) as f32 * 4.0;
                        ctx.draw.fx_ember(
                            Rect::new(fx - sz * 0.5, fy - sz * 0.5, sz, sz),
                            0.55 + 0.45 * (t * 2.5 + e as f32).sin(),
                            if e % 2 == 0 {
                                theme.palette.warning
                            } else {
                                theme.palette.primary_soft
                            },
                        );
                    }
                }
                5 => ctx
                    .draw
                    .magic_orb(sq_r, theme.palette.primary, theme.palette.warning),
                6 => ctx.draw.coin_3d(
                    sq_r,
                    t * 1.1 + param * 0.7 + 0.55,
                    0.22 * (t * 0.8).sin(),
                    0.75,
                    theme.palette.warning,
                    theme.palette.primary,
                ),
                7 => ctx.draw.die_3d(
                    sq_r,
                    t * 0.9 + param * PI,
                    t * 1.25,
                    1.0,
                    theme.palette.primary,
                    theme.palette.warning,
                ),
                8 => ctx.draw.starburst_flare(
                    sq_r,
                    0.35 + 0.35 * (t * 1.2).sin(),
                    0.95,
                    3.7,
                    theme.palette.warning,
                    theme.palette.primary_soft,
                ),
                9 => ctx.draw.progress_ring_with_handle(
                    sq_r.inset(3.0),
                    param,
                    (sq * 0.11).clamp(4.0, 9.0),
                    5.0,
                    theme.palette.warning,
                    theme.palette.primary,
                ),
                10 => {
                    let pts: Vec<(f32, f32)> = (0..18)
                        .map(|k| {
                            let f = k as f32 / 17.0;
                            let x = stage.x + 6.0 + f * (stage.w - 12.0);
                            let y = stage.center().y
                                + (f * TAU + t * 2.0).sin() * (stage.h * 0.32);
                            (x, y)
                        })
                        .collect();
                    ctx.draw.polyline(&pts, 2.4, theme.palette.warning);
                }
                11 => {
                    let base_y = stage.bottom() - 4.0;
                    for k in 0..10 {
                        let f0 = k as f32 / 10.0;
                        let f1 = (k + 1) as f32 / 10.0;
                        let x0 = stage.x + 4.0 + f0 * (stage.w - 8.0);
                        let x1 = stage.x + 4.0 + f1 * (stage.w - 8.0);
                        let y0 = stage.y
                            + stage.h * (0.28 + 0.25 * (f0 * TAU + t * 1.3).sin().abs());
                        let y1 = stage.y
                            + stage.h * (0.28 + 0.25 * (f1 * TAU + t * 1.3).sin().abs());
                        ctx.draw.area_trapezoid(
                            x0,
                            y0,
                            x1,
                            y1,
                            base_y,
                            theme.palette.primary.with_alpha(0.68),
                            theme.palette.primary.with_alpha(0.05),
                        );
                        ctx.draw.line_segment(x0, y0, x1, y1, 2.0, theme.palette.warning);
                    }
                }
                12 => {
                    ctx.draw.chamfer_rect(
                        stage.inset(8.0),
                        12.0,
                        theme.palette.primary.with_alpha(0.24),
                        1.8,
                        theme.palette.warning,
                        ChamferMask::DIAGONAL,
                    );
                }
                13 => ctx.draw.hud_grid(
                    stage.inset(2.0),
                    16.0,
                    if self.playing { 0.45 } else { 0.0 },
                    0.85,
                    theme.palette.primary.with_alpha(0.65),
                    theme.palette.warning,
                ),
                14 => {
                    ctx.draw.arc_ring(
                        sq_r.inset(3.0),
                        t * 0.8 - FRAC_PI_2,
                        TAU * (0.25 + 0.65 * param),
                        5.5,
                        theme.palette.primary,
                        theme.palette.warning,
                    );
                    ctx.draw.arc_ring(
                        sq_r.inset(13.0),
                        -t * 1.1,
                        PI * 1.2,
                        3.5,
                        theme.palette.info,
                        theme.palette.primary_soft,
                    );
                }
                _ => ctx.draw.radar_sweep(
                    sq_r.inset(2.0),
                    t * 1.15 - FRAC_PI_2,
                    1.25,
                    3,
                    theme.palette.primary.with_alpha(0.82),
                    theme.palette.warning,
                ),
            }
            ctx.draw.pop_clip();

            if selected {
                draw_hud_brackets(
                    ctx.draw,
                    r.inset(2.0),
                    10.0,
                    1.8,
                    theme.palette.warning,
                    Some(theme.palette.primary),
                );
            }
        }

        // Bottom 5-Mode SDF Strip
        let sdf_y = grid_y + grid_h + 10.0;
        let sdf_panel = Rect::new(hdr.x, sdf_y, hdr.w, sdf_strip_h);
        let sdf_inner = draw_hud_panel(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            sdf_panel,
            &HudPanelConfig {
                title: "SDF.WGSL — 5 ANALYTICAL MODES (PER-CORNER f16x4 RADII PACKING)",
                ..Default::default()
            },
        );
        let sw = (sdf_inner.w - 40.0) / 5.0;
        let sdf_labels = [
            "PER-CORNER + SHADOW",
            "RECESSED INSET WELL",
            "AMBIENT BLEED POOL",
            "CANDLELIT EMBER",
            "SILK CLOUD BUBBLE",
        ];
        for (i, lbl) in sdf_labels.iter().enumerate() {
            let sr = Rect::new(
                sdf_inner.x + i as f32 * (sw + 10.0),
                sdf_inner.y,
                sw,
                sdf_inner.h,
            );
            let demo = Rect::new(sr.x + 8.0, sr.y + 4.0, sr.w - 16.0, (sr.h - 22.0).max(20.0));
            match i {
                0 => ctx.draw.rect_shadow(
                    demo.inset(4.0),
                    CornerRadii::new(18.0, 4.0, 18.0, 4.0),
                    theme.palette.primary.with_alpha(0.32),
                    theme.palette.card,
                    theme.palette.primary.with_alpha(0.55),
                    0.0,
                    4.0,
                    10.0,
                    0.0,
                    0.18,
                    0.0,
                    1.2,
                    theme.palette.warning,
                    false,
                ),
                1 => ctx.draw.rect_well(
                    demo.inset(4.0),
                    10.0,
                    theme.palette.well,
                    theme.palette.canvas.with_alpha(0.75),
                    3.0,
                    8.0,
                ),
                2 => ctx
                    .draw
                    .ambient_pool(demo, theme.palette.primary, t * 1.1),
                3 => ctx.draw.candle_embers(demo, theme.palette.warning, theme.palette.primary_soft),
                _ => ctx.draw.cloud_bubble(
                    demo.inset(4.0),
                    theme.palette.primary.with_alpha(0.28),
                    theme.palette.card,
                    theme.palette.primary.with_alpha(0.45),
                    0.0,
                    3.0,
                    8.0,
                    0.0,
                    0.16,
                    1.0,
                    1.2,
                    theme.palette.warning.with_alpha(0.75),
                    1.4,
                    true,
                    ctx.reduced_motion,
                ),
            }
            ctx.text
                .draw(ctx.draw, ctx.atlas, lbl, sr.x + 8.0, sr.bottom() - 14.0, None, cap_st);
        }

        // Inspector Footer with Parameter Slider + Selected Rust API Call
        let foot = Rect::new(hdr.x, sdf_panel.bottom() + 8.0, hdr.w, footer_h);
        ctx.draw.chamfer_rect(
            foot,
            8.0,
            theme.palette.pane.with_alpha(0.92),
            1.0,
            theme.palette.primary.with_alpha(0.42),
            ChamferMask::DIAGONAL,
        );
        let code_st = TextStyle::mono_bold(theme.sp(11.5), theme.palette.warning);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &format!("SELECTED: {}  ->  {}", FX_MODES[self.selected_mode].0, FX_MODES[self.selected_mode].1),
            foot.x + 14.0,
            foot.y + 15.0,
            Some((foot.w - 310.0).max(160.0)),
            code_st,
        );
        let sl_x = foot.right() - 220.0;
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &format!("PARAM {:.0}%", param * 100.0),
            sl_x - 72.0,
            foot.y + 16.0,
            None,
            cap_st,
        );
        self.slider_rect = Rect::new(sl_x, foot.y + 11.0, 200.0, 24.0);
        draw_slider(
            ctx.draw,
            &theme,
            self.slider_rect,
            self.param_slider.value,
            self.param_slider.hovered,
            self.param_slider.dragging,
            false,
        );

        if any_hover {
            ctx.set_cursor(CursorKind::Pointer);
        }
    }
}

fn main() -> Result<(), AppError> {
    let config = AppConfig::new("Vellum — 16-Mode GPU FX & 5-Mode SDF Lab")
        .with_initial_size(Size::new(1280.0, 760.0));
    run_desktop(config, ShaderFxLabApp::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn dump_ppm(dir: &str, name: &str, w: u32, h: u32, rgba: &[u8]) {
        let _ = std::fs::create_dir_all(dir);
        let mut buf = format!("P6\n{w} {h}\n255\n").into_bytes();
        buf.reserve((w * h * 3) as usize);
        for px in rgba.chunks_exact(4) {
            buf.extend_from_slice(&px[..3]);
        }
        let _ = std::fs::write(std::path::Path::new(dir).join(format!("{name}.ppm")), buf);
    }

    #[test]
    fn shader_fx_lab_renders_all_16_fx_and_5_sdf_modes_headlessly() {
        let cfg = AppConfig::new("Shader FX Lab Test")
            .with_initial_size(Size::new(1280.0, 760.0))
            .with_atlas_size(1024);
        let mut runner =
            HeadlessRunner::new(cfg, ShaderFxLabApp::new(), WakeProxy::noop()).expect("runner");
        let t0 = Instant::now();
        let frame = runner
            .step_frame(WindowId::PRIMARY, 0.016, t0, true)
            .expect("frame");
        assert!(frame.rendered);
        assert!(runner.renderer.last_batch_stats().fx_instances >= 16);
        let rgba = frame.rgba.expect("rgba");
        assert_eq!(rgba.len(), 1280 * 760 * 4);

        if let Ok(dir) = std::env::var("VELLUM_DUMP_MEDIA_DIR")
            && !dir.trim().is_empty()
        {
            let dir = dir.trim();
            dump_ppm(dir, "demo_shader_fx_lab", 1280, 760, &rgba);
            for f in 0..32u32 {
                runner.dirty = true;
                let fr = runner
                    .step_frame(
                        WindowId::PRIMARY,
                        0.08,
                        t0 + Duration::from_millis(u64::from(f) * 80),
                        true,
                    )
                    .expect("anim");
                dump_ppm(
                    dir,
                    &format!("fxlab_{f:03}"),
                    1280,
                    760,
                    &fr.rgba.expect("rgba"),
                );
            }
        }
    }
}
