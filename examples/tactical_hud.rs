//! Vellum Space-JARVIS MK-IV / Tiberius Tactical Command HUD showcase.
//!
//! Demonstrates:
//! - Smooth `Theme::lerp` transitions across all 4 adaptive Space-JARVIS moods (`1`–`4`)
//! - Analytical GPU FX modes 10–15 (`hud_grid`, `chamfer_rect`, `arc_ring`, `radar_sweep`, lines & area)
//! - Reusable `vellum::widgets::hud::*` primitives (top rail, chamfered panels, slanted meters,
//!   holo-target brackets, orbital radar reactor, chamfered buttons, and HUD scrollbars)
//! - O(visible) 100,000-row virtualized tactical event feed + `ParticlePool` bursts
//! - True 0-FPS idle toggle (`Space`)
//!
//! Run with:
//! `cargo run -p vellum --example tactical_hud`

use std::f32::consts::{FRAC_PI_2, TAU};

use vellum::prelude::*;

const MOOD_NAMES: [&str; 4] = ["OVERDRIVE", "CALM", "AI_ACTIVE", "ELEVATED"];
const ROW_COUNT: usize = 100_000;

struct TacticalHudApp {
    mood_idx: usize,
    from_theme: Theme,
    to_theme: Theme,
    theme_blend: f32,
    anim_time: f32,
    animate: bool,
    pointer: Point,
    mood_rects: [Rect; 4],
    toggle_rect: Rect,
    ping_rect: Rect,
    reactor_rect: Rect,
    feed_rect: Rect,
    feed_scroll: VirtualListState,
    feed_layout: Option<ScrollAreaLayout>,
    selected_row: usize,
    particles: ParticlePool,
    ping_count: u32,
    frame_samples: Vec<f32>,
    batch_samples: Vec<f32>,
    spark_samples: Vec<f32>,
}

impl TacticalHudApp {
    fn new() -> Self {
        let initial = Theme::jarvis_overdrive();
        let mut frame_samples = Vec::with_capacity(48);
        let mut batch_samples = Vec::with_capacity(48);
        let mut spark_samples = Vec::with_capacity(32);
        for i in 0..48 {
            let x = i as f32 * 0.24;
            frame_samples.push(68.0 + 18.0 * x.sin() + 7.0 * (x * 2.3).cos());
            batch_samples.push(44.0 + 14.0 * (x * 0.8 + 1.1).sin() + 5.0 * (x * 1.9).cos());
        }
        for i in 0..32 {
            let x = i as f32 * 0.31;
            spark_samples.push(55.0 + 26.0 * x.sin() + 10.0 * (x * 1.7).cos());
        }
        Self {
            mood_idx: 0,
            from_theme: initial.clone(),
            to_theme: initial,
            theme_blend: 1.0,
            anim_time: 1.4,
            animate: true,
            pointer: Point::new(-1.0, -1.0),
            mood_rects: [Rect::ZERO; 4],
            toggle_rect: Rect::ZERO,
            ping_rect: Rect::ZERO,
            reactor_rect: Rect::ZERO,
            feed_rect: Rect::ZERO,
            feed_scroll: VirtualListState::uniform(ROW_COUNT, 34.0),
            feed_layout: None,
            selected_row: 3,
            particles: ParticlePool::new(160),
            ping_count: 1,
            frame_samples,
            batch_samples,
            spark_samples,
        }
    }

    fn theme_for_mood(idx: usize) -> Theme {
        match idx % 4 {
            0 => Theme::jarvis_overdrive(),
            1 => Theme::jarvis_calm(),
            2 => Theme::jarvis_ai_active(),
            _ => Theme::jarvis_elevated(),
        }
    }

    fn select_mood(&mut self, idx: usize) {
        let next = idx % 4;
        if next == self.mood_idx && self.theme_blend >= 0.999 {
            return;
        }
        self.from_theme = self.current_theme();
        self.to_theme = Self::theme_for_mood(next);
        self.mood_idx = next;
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

    fn trigger_ping(&mut self, origin: Point, reduced_motion: bool) {
        self.ping_count = self.ping_count.saturating_add(1);
        let theme = self.current_theme();
        self.particles
            .emit_sparkle_burst(origin.x, origin.y, theme.palette.warning, 18, reduced_motion);
        self.particles.emit_sparkle_burst(
            origin.x,
            origin.y,
            theme.palette.primary_soft,
            10,
            reduced_motion,
        );
    }
}

impl VellumApp for TacticalHudApp {
    fn init(&mut self, ctx: &mut InitCtx<'_>) {
        *ctx.theme = self.current_theme();
    }

    fn on_event(&mut self, event: UiEvent, ctx: &mut EventCtx<'_>) -> bool {
        if VirtualList::handle_event(&event, self.feed_rect, &mut self.feed_scroll) {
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
                let mood_rects = self.mood_rects;
                for (i, r) in mood_rects.iter().enumerate() {
                    if r.contains(x, y) {
                        self.select_mood(i);
                        self.trigger_ping(r.center(), false);
                        return true;
                    }
                }
                if self.toggle_rect.contains(x, y) {
                    self.animate = !self.animate;
                    return true;
                }
                if self.ping_rect.contains(x, y) {
                    let c = if self.reactor_rect.is_empty() {
                        Point::new(x, y)
                    } else {
                        self.reactor_rect.center()
                    };
                    self.trigger_ping(c, false);
                    return true;
                }
                if self.reactor_rect.contains(x, y) {
                    self.trigger_ping(Point::new(x, y), false);
                    return true;
                }
                if self.feed_rect.contains(x, y) {
                    let rel_y = (y - self.feed_rect.y) + self.feed_scroll.scroll.offset;
                    let idx = (rel_y / 34.0).floor().max(0.0) as usize;
                    if idx < ROW_COUNT {
                        self.selected_row = idx;
                        return true;
                    }
                }
                false
            }
            UiEvent::KeyDown { key, .. } => match key {
                Key::Character(ref s) if s == "1" => {
                    self.select_mood(0);
                    true
                }
                Key::Character(ref s) if s == "2" => {
                    self.select_mood(1);
                    true
                }
                Key::Character(ref s) if s == "3" => {
                    self.select_mood(2);
                    true
                }
                Key::Character(ref s) if s == "4" => {
                    self.select_mood(3);
                    true
                }
                Key::Named(NamedKey::Space) => {
                    self.animate = !self.animate;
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
        if self.animate && !ctx.reduced_motion {
            self.anim_time += dt;
            ctx.request_animation();
        }
        if self.particles.step(dt, ctx.reduced_motion) {
            ctx.request_animation();
        }
        if self.feed_scroll.step(dt) {
            ctx.request_animation();
        }

        let theme = self.current_theme();
        *ctx.theme = theme.clone();
        ctx.set_clear_color(theme.palette.canvas);

        let safe = ctx.safe_rect();
        let t = self.anim_time;

        // 1. Volumetric atmospheric depth backdrop (FX Mode 16) + procedural grid (FX Mode 13) + sweeping gold top rail
        draw_atmospheric_backdrop(
            ctx.draw,
            &theme,
            safe,
            t,
            self.animate && !ctx.reduced_motion,
        );
        ctx.draw.hud_grid(
            safe,
            44.0,
            if self.animate && !ctx.reduced_motion { 0.24 } else { 0.0 },
            0.78,
            theme.palette.primary.with_alpha(0.32),
            theme.palette.warning.with_alpha(0.45),
        );
        draw_hud_top_rail(
            ctx.draw,
            Rect::new(safe.x, safe.y, safe.w, 3.0),
            theme.palette.primary,
            theme.palette.warning,
            t,
            self.animate && !ctx.reduced_motion,
        );

        // 2. Top Command Header Bar
        let pad = 16.0;
        let top_h = 46.0;
        let header = Rect::new(safe.x + pad, safe.y + 12.0, safe.w - pad * 2.0, top_h);
        ctx.draw.chamfer_rect(
            header,
            10.0,
            theme.palette.pane.with_alpha(0.92),
            1.0,
            theme.palette.primary.with_alpha(0.54),
            ChamferMask::DIAGONAL,
        );
        ctx.draw.rect(
            Rect::new(header.x + 16.0, header.y - 1.0, 56.0, 2.5),
            theme.palette.warning,
        );

        let brand_st = TextStyle::sans_bold(theme.sp(15.0), theme.palette.ink_strong)
            .with_letter_spacing(1.8);
        let sub_st = TextStyle::mono(theme.sp(10.5), theme.palette.ink_muted);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "VELLUM // MK-IV TACTICAL HUD",
            header.x + 18.0,
            header.y + 7.0,
            None,
            brand_st,
        );
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &format!(
                "MOOD: {}  ·  KEYS 1-4 SWITCH  ·  SPACE IDLE  ·  100K VIRTUAL ROWS",
                MOOD_NAMES[self.mood_idx]
            ),
            header.x + 18.0,
            header.y + 27.0,
            Some((header.w * 0.48).max(160.0)),
            sub_st,
        );

        // Right-aligned mood & action buttons
        let btn_h = 28.0;
        let btn_y = header.y + (header.h - btn_h) * 0.5;
        let ping_w = 82.0;
        let toggle_w = 96.0;
        let mood_w = 92.0;
        let gap = 8.0;

        self.ping_rect = Rect::new(header.right() - 12.0 - ping_w, btn_y, ping_w, btn_h);
        self.toggle_rect = Rect::new(self.ping_rect.x - gap - toggle_w, btn_y, toggle_w, btn_h);
        let mut cursor_x = self.toggle_rect.x - gap * 1.5;
        for i in (0..4).rev() {
            cursor_x -= mood_w;
            self.mood_rects[i] = Rect::new(cursor_x, btn_y, mood_w, btn_h);
            cursor_x -= gap;
        }

        let mut any_hover = false;
        for (i, label) in MOOD_NAMES.iter().enumerate() {
            let hovered = self.mood_rects[i].contains(self.pointer.x, self.pointer.y);
            any_hover |= hovered;
            draw_hud_button(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                ctx.icons,
                &theme,
                self.mood_rects[i],
                label,
                &HudButtonConfig {
                    active: self.mood_idx == i,
                    hovered,
                    bottom_indicator: true,
                    font_size: 10.0,
                    ..Default::default()
                },
            );
        }

        let toggle_hover = self.toggle_rect.contains(self.pointer.x, self.pointer.y);
        any_hover |= toggle_hover;
        draw_hud_button(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            self.toggle_rect,
            if self.animate { "LIVE FX" } else { "0 FPS" },
            &HudButtonConfig {
                active: self.animate,
                hovered: toggle_hover,
                icon: Some(if self.animate {
                    CoreIcon::Pause
                } else {
                    CoreIcon::Play
                }),
                accent_override: Some(if self.animate {
                    theme.palette.success
                } else {
                    theme.palette.info
                }),
                font_size: 10.0,
                ..Default::default()
            },
        );

        let ping_hover = self.ping_rect.contains(self.pointer.x, self.pointer.y);
        any_hover |= ping_hover;
        draw_hud_button(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            self.ping_rect,
            "PING",
            &HudButtonConfig {
                hovered: ping_hover,
                icon: Some(CoreIcon::Sparkles),
                accent_override: Some(theme.palette.warning),
                font_size: 10.0,
                ..Default::default()
            },
        );

        // 3. Three-Column Tactical Cockpit Grid
        let body_y = header.bottom() + 14.0;
        let body_h = (safe.bottom() - body_y - pad).max(240.0);
        let col_gap = 14.0;
        let total_w = header.w - col_gap * 2.0;
        let left_w = (total_w * 0.27).clamp(240.0, 340.0);
        let right_w = (total_w * 0.31).clamp(260.0, 400.0);
        let center_w = (total_w - left_w - right_w).max(280.0);

        let left_rect = Rect::new(header.x, body_y, left_w, body_h);
        let center_rect = Rect::new(left_rect.right() + col_gap, body_y, center_w, body_h);
        let right_rect = Rect::new(center_rect.right() + col_gap, body_y, right_w, body_h);

        // ── LEFT WING: Telemetry Systems + Chamfered Meters + Badges ──
        let left_inner = draw_hud_panel(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            left_rect,
            &HudPanelConfig {
                title: "ENGINE TELEMETRY",
                left_anchor_bar: true,
                ..Default::default()
            },
        );
        draw_hud_spotlight(ctx.draw, &theme, left_rect, 12.0, self.pointer);
        let meter_cfg = HudMeterConfig::from_theme(&theme);
        let telemetry_rows = [
            ("GPU SHADER BUDGET", "30 / 31 REG", 30.0 / 31.0, theme.palette.warning),
            (
                "BATCH COMPRESSION",
                "94.2%",
                0.86 + 0.08 * (t * 0.9).sin(),
                theme.palette.primary_soft,
            ),
            (
                "ATLAS HEADROOM",
                "78.6%",
                0.76 + 0.06 * (t * 0.6 + 1.2).cos(),
                theme.palette.info,
            ),
            (
                "FRAME STABILITY",
                "99.4%",
                0.92 + 0.05 * (t * 1.1 + 0.5).sin(),
                theme.palette.success,
            ),
        ];

        let mut y = left_inner.y + 4.0;
        let lbl_st = TextStyle::sans_bold(theme.sp(10.5), theme.palette.ink_muted)
            .with_letter_spacing(0.9);
        let val_st = TextStyle::mono_bold(theme.sp(11.0), theme.palette.ink_strong);
        for (name, readout, fill, accent) in telemetry_rows {
            ctx.text.draw(ctx.draw, ctx.atlas, name, left_inner.x, y, None, lbl_st);
            let (vw, _) = ctx.text.measure(readout, val_st, None);
            ctx.text.draw(
                ctx.draw,
                ctx.atlas,
                readout,
                left_inner.right() - vw,
                y,
                None,
                val_st,
            );
            let mrect = Rect::new(left_inner.x, y + 18.0, left_inner.w, 16.0);
            draw_hud_meter(
                ctx.draw,
                mrect,
                fill,
                &HudMeterConfig {
                    active_color: accent,
                    ..meter_cfg
                },
            );
            y += 50.0;
        }

        // Inline GPU Sparkline Panel
        let spark_h = 84.0;
        if y + spark_h + 70.0 < left_inner.bottom() {
            ctx.text.draw(
                ctx.draw,
                ctx.atlas,
                "GPU DRAW PULSE (MS)",
                left_inner.x,
                y + 4.0,
                None,
                lbl_st,
            );
            let sr = Rect::new(left_inner.x, y + 22.0, left_inner.w, spark_h);
            draw_well(ctx.draw, &theme, sr, 6.0);
            let mut live_spark = self.spark_samples.clone();
            for (i, v) in live_spark.iter_mut().enumerate() {
                *v += 6.0 * (t * 2.2 + i as f32 * 0.35).sin();
            }
            draw_sparkline(
                ctx.draw,
                &theme,
                sr.inset(8.0),
                &live_spark,
                theme.palette.warning,
                &SparklineConfig::default(),
            );
            draw_hud_brackets(
                ctx.draw,
                sr,
                10.0,
                1.5,
                theme.palette.primary.with_alpha(0.75),
                Some(theme.palette.warning),
            );
            y = sr.bottom() + 14.0;
        }

        // Tactical Badges at bottom of Left Wing
        let badges = [
            ("WGPU 25", theme.palette.primary, Some(CoreIcon::Layers)),
            ("PURE RUST", theme.palette.warning, Some(CoreIcon::Sparkles)),
            ("GLES3 SAFE", theme.palette.success, Some(CoreIcon::Check)),
            (
                if self.animate { "60-480 HZ" } else { "0 FPS IDLE" },
                theme.palette.info,
                Some(CoreIcon::Terminal),
            ),
        ];
        let mut bx = left_inner.x;
        let mut by = y;
        for (label, col, ic) in badges {
            let sz = measure_hud_badge(ctx.text, &theme, label, ic.is_some());
            if bx + sz.width > left_inner.right() {
                bx = left_inner.x;
                by += sz.height + 8.0;
            }
            if by + sz.height <= left_inner.bottom() {
                let placed = draw_hud_badge(
                    ctx.draw,
                    ctx.text,
                    ctx.atlas,
                    ctx.icons,
                    &theme,
                    Point::new(bx, by),
                    label,
                    col,
                    ic,
                );
                bx = placed.right() + 8.0;
            }
        }

        // ── CENTER STAGE: Orbital Reactor + Multi-Series GPU Area Chart ──
        let reactor_panel_h = (center_rect.h * 0.60).clamp(240.0, 440.0);
        let reactor_panel = Rect::new(center_rect.x, center_rect.y, center_rect.w, reactor_panel_h);
        let reactor_inner = draw_hud_panel(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            reactor_panel,
            &HudPanelConfig {
                title: "ORBITAL REACTOR // FX MODES 14-15 (CLICK TO PING)",
                ..Default::default()
            },
        );
        draw_hud_spotlight(ctx.draw, &theme, reactor_panel, 12.0, self.pointer);
        self.reactor_rect = reactor_inner;
        let blips = [
            RadarBlip {
                label: "SDF",
                angle_rad: t * 0.32 - FRAC_PI_2,
                radius_norm: 0.72,
                color: theme.palette.warning,
                active: true,
            },
            RadarBlip {
                label: "WGSL",
                angle_rad: -t * 0.26 + 1.1,
                radius_norm: 0.56,
                color: theme.palette.primary_soft,
                active: true,
            },
            RadarBlip {
                label: "WASM",
                angle_rad: t * 0.18 + 2.6,
                radius_norm: 0.68,
                color: theme.palette.info,
                active: false,
            },
            RadarBlip {
                label: "ATLAS",
                angle_rad: -t * 0.21 + 4.3,
                radius_norm: 0.44,
                color: theme.palette.success,
                active: false,
            },
            RadarBlip {
                label: "TAFFY",
                angle_rad: t * 0.24 + 5.2,
                radius_norm: 0.80,
                color: theme.palette.primary,
                active: false,
            },
        ];
        let val_str = format!("PINGS:{:02}", self.ping_count);
        draw_hud_reactor(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            reactor_inner.inset(6.0),
            &blips,
            &HudReactorConfig {
                center_title: MOOD_NAMES[self.mood_idx],
                center_value: &val_str,
                center_sub: "16 FX MODES",
                time_secs: t,
                animate: self.animate && !ctx.reduced_motion,
                show_radar_sweep: true,
                ..Default::default()
            },
        );
        draw_hud_brackets(
            ctx.draw,
            reactor_inner.inset(2.0),
            16.0,
            1.5,
            theme.palette.warning.with_alpha(0.75),
            Some(theme.palette.primary),
        );

        // Center Bottom: Analytical GPU Area/Line Chart (FX Modes 10 & 11)
        let chart_panel = Rect::new(
            center_rect.x,
            reactor_panel.bottom() + 14.0,
            center_rect.w,
            (center_rect.bottom() - reactor_panel.bottom() - 14.0).max(120.0),
        );
        let chart_inner = draw_hud_panel(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            chart_panel,
            &HudPanelConfig {
                title: "THROUGHPUT // ANALYTICAL FX 10-11",
                ..Default::default()
            },
        );
        draw_hud_spotlight(ctx.draw, &theme, chart_panel, 12.0, self.pointer);
        let mut live_a = self.frame_samples.clone();
        let mut live_b = self.batch_samples.clone();
        for i in 0..live_a.len() {
            let phase = t * 1.4 + i as f32 * 0.25;
            live_a[i] = (live_a[i] + 5.0 * phase.sin()).clamp(10.0, 99.0);
            live_b[i] = (live_b[i] + 4.0 * (phase * 0.8 + 0.7).cos()).clamp(10.0, 99.0);
        }
        let series = [
            ChartSeries::new("GPU", &live_a, theme.palette.primary_soft).with_area(true),
            ChartSeries::new("BATCH", &live_b, theme.palette.warning).with_area(true),
        ];
        draw_area_line_chart(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            chart_inner,
            &series,
            &AreaLineChartConfig {
                unit_suffix: "%",
                x_labels: &["-48f", "-36f", "-24f", "-12f", "NOW"],
                hover_pointer: Some(self.pointer),
                ..Default::default()
            },
        );

        // ── RIGHT WING: 100,000-Row Virtualized Tactical Feed + HUD Scrollbar ──
        let right_inner = draw_hud_panel(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            right_rect,
            &HudPanelConfig {
                title: "TELEMETRY LOG // 100,000 ROWS",
                right_anchor_bar: true,
                ..Default::default()
            },
        );
        draw_hud_spotlight(ctx.draw, &theme, right_rect, 12.0, self.pointer);
        self.feed_rect = right_inner;
        let selected = self.selected_row;
        let pointer = self.pointer;
        let row_subsystems = ["SDF", "BATCH", "ATLAS", "WGSL", "TEXT", "WASM"];
        let text = &mut *ctx.text;
        let atlas = &mut *ctx.atlas;
        let icons = &*ctx.icons;

        let layout = draw_hud_virtual_list(
            ctx.draw,
            &theme,
            right_inner,
            &mut self.feed_scroll,
            |dl, row| {
                let is_sel = row.index == selected;
                let is_hov = row.rect.contains(pointer.x, pointer.y);
                let fill = if is_sel {
                    theme.palette.primary.with_alpha(0.24)
                } else if is_hov {
                    theme.palette.primary.with_alpha(0.11)
                } else if row.index % 2 == 1 {
                    theme.palette.well.with_alpha(0.42)
                } else {
                    Color::TRANSPARENT
                };
                if fill.a > 0.001 {
                    dl.chamfer_rect(
                        row.rect.inset_xy(2.0, 2.0),
                        4.0,
                        fill,
                        if is_sel { 1.0 } else { 0.0 },
                        theme.palette.warning.with_alpha(0.8),
                        ChamferMask::DIAGONAL,
                    );
                }
                let sub = row_subsystems[row.index % row_subsystems.len()];
                let tone = match row.index % 7 {
                    0 => SeverityTone::Warning,
                    3 => SeverityTone::Info,
                    _ => SeverityTone::Ok,
                };
                let id_str = format!("#{:06}", row.index + 1);
                let ms = 0.14 + ((row.index as f32 * 0.37).sin().abs()) * 0.68;
                let msg = format!("{sub} frame sync {ms:.2}ms");

                let id_st = TextStyle::mono_bold(theme.sp(10.0), theme.palette.warning);
                let msg_st = TextStyle::mono(theme.sp(10.5), theme.palette.ink);
                text.draw(dl, atlas, &id_str, row.rect.x + 8.0, row.rect.y + 9.0, None, id_st);
                text.draw(
                    dl,
                    atlas,
                    &msg,
                    row.rect.x + 70.0,
                    row.rect.y + 9.0,
                    Some((row.rect.w - 138.0).max(40.0)),
                    msg_st,
                );
                let pill_label = match tone {
                    SeverityTone::Warning => "PEAK",
                    SeverityTone::Info => "SYNC",
                    _ => "OK",
                };
                let psz = measure_status_pill(text, &theme, pill_label);
                draw_status_pill(
                    dl,
                    text,
                    atlas,
                    icons,
                    &theme,
                    Point::new(
                        row.rect.right() - 18.0 - psz.width,
                        row.rect.y + (row.rect.h - psz.height) * 0.5,
                    ),
                    tone,
                    pill_label,
                );
            },
        );
        self.feed_layout = Some(layout);

        // 4. Particles rendered on top in painter's Z-order
        draw_particles(ctx.draw, &self.particles, Some(safe));

        // 5. Semantic A11y tree for screen readers & Vellum DevTools/MCP
        for (i, &name) in MOOD_NAMES.iter().enumerate() {
            if !self.mood_rects[i].is_empty() {
                ctx.a11y.push(
                    A11yNode::new(
                        FocusId::from_pair("hud_mood", name),
                        A11yRole::Button,
                        name,
                        self.mood_rects[i],
                    )
                    .with_checked(self.mood_idx == i),
                );
            }
        }
        if !self.toggle_rect.is_empty() {
            ctx.a11y.push(
                A11yNode::new(
                    FocusId::from_str("hud:toggle_animate"),
                    A11yRole::Toggle,
                    if self.animate { "LIVE FX" } else { "IDLE 0-FPS" },
                    self.toggle_rect,
                )
                .with_checked(self.animate),
            );
        }
        if !self.ping_rect.is_empty() {
            ctx.a11y.push(A11yNode::new(
                FocusId::from_str("hud:ping_reactor"),
                A11yRole::Button,
                "PING",
                self.ping_rect,
            ));
        }
        if !self.reactor_rect.is_empty() {
            ctx.a11y.push(A11yNode::new(
                FocusId::from_str("hud:reactor"),
                A11yRole::Region,
                "Orbital Radar Reactor",
                self.reactor_rect,
            ));
        }

        if any_hover || self.reactor_rect.contains(self.pointer.x, self.pointer.y) {
            ctx.set_cursor(CursorKind::Pointer);
        }
        let _ = TAU;
    }

    fn devtools_state(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({
            "app": "TacticalHudApp",
            "mood": MOOD_NAMES[self.mood_idx % 4],
            "mood_idx": self.mood_idx,
            "animate": self.animate,
            "ping_count": self.ping_count,
            "selected_row": self.selected_row,
            "total_feed_rows": ROW_COUNT,
        }))
    }

    fn on_devtools_command(
        &mut self,
        command: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        match command {
            "set_mood" => {
                let idx = if let Some(n) = args.get("index").and_then(|v| v.as_u64()) {
                    (n as usize) % 4
                } else if let Some(s) = args.get("mood").and_then(|v| v.as_str()) {
                    match s.trim().to_ascii_uppercase().as_str() {
                        "OVERDRIVE" => 0,
                        "CALM" => 1,
                        "AI_ACTIVE" => 2,
                        "ELEVATED" => 3,
                        other => {
                            return Err(format!(
                                "Unknown mood '{other}'. Valid: OVERDRIVE, CALM, AI_ACTIVE, ELEVATED"
                            ));
                        }
                    }
                } else {
                    return Err("set_mood requires `mood` or `index`".into());
                };
                self.select_mood(idx);
                self.theme_blend = 1.0;
                Ok(serde_json::json!({ "mood": MOOD_NAMES[idx], "mood_idx": idx }))
            }
            "ping" => {
                let c = self.reactor_rect.center();
                self.trigger_ping(c, false);
                Ok(serde_json::json!({ "ping_count": self.ping_count }))
            }
            "toggle_animate" => {
                self.animate = !self.animate;
                Ok(serde_json::json!({ "animate": self.animate }))
            }
            other => Err(format!(
                "Unknown TacticalHudApp command '{other}'. Supported: set_mood, ping, toggle_animate"
            )),
        }
    }
}

fn main() -> Result<(), AppError> {
    let config = AppConfig::new("Vellum — MK-IV Tactical HUD")
        .with_initial_size(Size::new(1280.0, 760.0));
    run_desktop(config, TacticalHudApp::new())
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
    fn tactical_hud_renders_all_four_moods_headlessly() {
        let cfg = AppConfig::new("Tactical HUD Test")
            .with_initial_size(Size::new(1280.0, 760.0))
            .with_atlas_size(1024);
        let mut runner =
            HeadlessRunner::new(cfg, TacticalHudApp::new(), WakeProxy::noop()).expect("runner");
        let t0 = Instant::now();
        for mood in 0..4 {
            runner.app.select_mood(mood);
            runner.app.theme_blend = 1.0;
            runner.dirty = true;
            let frame = runner
                .step_frame(WindowId::PRIMARY, 0.016, t0, true)
                .expect("frame");
            assert!(frame.rendered);
            let rgba = frame.rgba.expect("rgba");
            assert_eq!(rgba.len(), 1280 * 760 * 4);
            assert!(
                runner.draw_list.len() < 3000,
                "100k virtual rows must stay O(visible)"
            );
            if let Ok(dir) = std::env::var("VELLUM_DUMP_MEDIA_DIR")
                && !dir.trim().is_empty()
                && mood == 0
            {
                dump_ppm(dir.trim(), "demo_tactical_hud", 1280, 760, &rgba);
            }
        }

        if let Ok(dir) = std::env::var("VELLUM_DUMP_MEDIA_DIR")
            && !dir.trim().is_empty()
        {
            let dir = dir.trim();
            runner.app.select_mood(0);
            runner.app.theme_blend = 1.0;
            for f in 0..48u32 {
                match f {
                    10 => runner.app.select_mood(1),
                    22 => runner.app.select_mood(2),
                    34 => runner.app.select_mood(3),
                    42 => runner.app.select_mood(0),
                    _ => {}
                }
                if f == 6 || f == 24 {
                    let c = runner.app.reactor_rect.center();
                    runner.app.trigger_ping(c, false);
                }
                runner.dirty = true;
                let frame = runner
                    .step_frame(
                        WindowId::PRIMARY,
                        0.065,
                        t0 + Duration::from_millis(u64::from(f) * 65),
                        true,
                    )
                    .expect("anim frame");
                dump_ppm(
                    dir,
                    &format!("hero_hud_{f:03}"),
                    1280,
                    760,
                    &frame.rgba.expect("rgba"),
                );
            }
        }
    }
}
