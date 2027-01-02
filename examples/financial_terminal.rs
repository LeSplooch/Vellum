//! Vellum Streaming Market & Orderbook Terminal (Analytical GPU Charts + Data Table).
//!
//! Demonstrates:
//! - Multi-series analytical GPU area/line charts (FX Modes 10 & 11) with hover crosshair
//! - Tufte-disciplined `draw_kpi_strip` with embedded GPU sparklines
//! - Sortable, virtualized 2,500-row execution tape (`draw_table_header`, `draw_table_row`,
//!   `draw_status_pill`, `VirtualList`)
//! - Zero-based `draw_horizontal_bar_chart` depth visualization
//! - Interactive theme switching across `Daylight Paper` (light), `Obsidian Studio`, `Jarvis Calm`,
//!   and `Jarvis Overdrive` (`1`–`4`)
//!
//! Run with:
//! `cargo run -p vellum --example financial_terminal`

use vellum::prelude::*;

const SYMBOLS: [&str; 4] = ["VLM-USD", "GPU-IDX", "WASM-PERP", "RUST-FUT"];
const THEME_LABELS: [&str; 4] = ["DAYLIGHT", "OBSIDIAN", "CALM ICE", "OVERDRIVE"];

#[derive(Clone)]
struct FillRow {
    id: String,
    symbol: &'static str,
    side: &'static str,
    price: f32,
    qty: f32,
    latency_ms: f32,
    tone: SeverityTone,
    status: &'static str,
}

struct FinancialTerminalApp {
    symbol_idx: usize,
    theme_idx: usize,
    streaming: bool,
    sim_time: f32,
    pointer: Point,
    sort_col: usize,
    sort_dir: SortDirection,
    rows: Vec<FillRow>,
    order_indices: Vec<usize>,
    table_list: VirtualListState,
    table_rect: Rect,
    table_layout: Option<ScrollAreaLayout>,
    header_col_rects: Vec<Rect>,
    selected_row: usize,
    symbol_rects: [Rect; 4],
    theme_rects: [Rect; 4],
    buy_rect: Rect,
    sell_rect: Rect,
    buy_squash: SquashSpring,
    sell_squash: SquashSpring,
    toast_msg: Option<(String, ToastKind, f32)>,
    fills_executed: u32,
}

impl FinancialTerminalApp {
    fn new() -> Self {
        let mut rows = Vec::with_capacity(2_500);
        let bases = [184.40_f32, 942.15, 48.72, 312.80];
        for i in 0..2_500 {
            let sym_i = i % 4;
            let wave = (i as f32 * 0.31).sin() * 2.4 + (i as f32 * 0.13).cos() * 1.1;
            let price = (bases[sym_i] + wave).max(1.0);
            let qty = 12.0 + ((i * 37) % 480) as f32;
            let latency_ms = 0.24 + ((i * 19) % 140) as f32 * 0.01;
            let (tone, status) = if latency_ms > 1.35 {
                (SeverityTone::Warning, "REROUTED")
            } else if i % 23 == 0 {
                (SeverityTone::Info, "PARTIAL")
            } else {
                (SeverityTone::Ok, "FILLED")
            };
            rows.push(FillRow {
                id: format!("ORD-{:05}", 90_000 - i),
                symbol: SYMBOLS[sym_i],
                side: if i % 2 == 0 { "BUY" } else { "SELL" },
                price,
                qty,
                latency_ms,
                tone,
                status,
            });
        }
        let order_indices: Vec<usize> = (0..rows.len()).collect();
        Self {
            symbol_idx: 0,
            theme_idx: 1,
            streaming: true,
            sim_time: 1.8,
            pointer: Point::new(-1.0, -1.0),
            sort_col: 0,
            sort_dir: SortDirection::Descending,
            rows,
            order_indices,
            table_list: VirtualListState::uniform(2_500, 32.0),
            table_rect: Rect::ZERO,
            table_layout: None,
            header_col_rects: Vec::new(),
            selected_row: 0,
            symbol_rects: [Rect::ZERO; 4],
            theme_rects: [Rect::ZERO; 4],
            buy_rect: Rect::ZERO,
            sell_rect: Rect::ZERO,
            buy_squash: SquashSpring::default(),
            sell_squash: SquashSpring::default(),
            toast_msg: None,
            fills_executed: 0,
        }
    }

    fn active_theme(&self) -> Theme {
        match self.theme_idx % 4 {
            0 => Theme::daylight_paper(),
            1 => Theme::obsidian_studio(),
            2 => Theme::jarvis_calm(),
            _ => Theme::jarvis_overdrive(),
        }
    }

    fn resort(&mut self) {
        let rows = &self.rows;
        let col = self.sort_col;
        let asc = self.sort_dir == SortDirection::Ascending;
        self.order_indices.sort_by(|&a, &b| {
            let ra = &rows[a];
            let rb = &rows[b];
            let ord = match col {
                0 => ra.id.cmp(&rb.id),
                1 => ra.symbol.cmp(rb.symbol),
                2 => ra.price.total_cmp(&rb.price),
                3 => ra.qty.total_cmp(&rb.qty),
                4 => ra.latency_ms.total_cmp(&rb.latency_ms),
                _ => ra.status.cmp(rb.status),
            };
            if asc { ord } else { ord.reverse() }
        });
    }

    fn series_data(&self) -> (Vec<f32>, Vec<f32>, f32, f32) {
        let base = [184.4_f32, 942.1, 48.7, 312.8][self.symbol_idx];
        let amp = [8.5_f32, 26.0, 3.2, 14.0][self.symbol_idx];
        let mut price = Vec::with_capacity(64);
        let mut ema = Vec::with_capacity(64);
        let mut running = base;
        for i in 0..64 {
            let x = i as f32 * 0.19 + self.sim_time * 0.45 + self.symbol_idx as f32 * 1.3;
            let p = base
                + amp * 0.55 * x.sin()
                + amp * 0.28 * (x * 2.1).cos()
                + (i as f32 / 64.0) * amp * 0.42;
            running = running * 0.84 + p * 0.16;
            price.push(p);
            ema.push(running);
        }
        let last = *price.last().unwrap_or(&base);
        let first = *price.first().unwrap_or(&base);
        let pct = ((last - first) / first.max(1.0)) * 100.0;
        (price, ema, last, pct)
    }

    fn execute_order(&mut self, side: &'static str) {
        let (_, _, last, _) = self.series_data();
        self.fills_executed += 1;
        let msg = format!(
            "{side} 25 {} @ ${last:.2} filled in 0.38 ms",
            SYMBOLS[self.symbol_idx]
        );
        self.toast_msg = Some((
            msg,
            if side == "BUY" {
                ToastKind::Success
            } else {
                ToastKind::Info
            },
            3.2,
        ));
    }
}

impl VellumApp for FinancialTerminalApp {
    fn init(&mut self, ctx: &mut InitCtx<'_>) {
        *ctx.theme = self.active_theme();
    }

    fn on_event(&mut self, event: UiEvent, ctx: &mut EventCtx<'_>) -> bool {
        if VirtualList::handle_event(&event, self.table_rect, &mut self.table_list) {
            return true;
        }
        let cols = table_columns();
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
                for (i, r) in self.symbol_rects.iter().enumerate() {
                    if r.contains(x, y) {
                        self.symbol_idx = i;
                        return true;
                    }
                }
                for (i, r) in self.theme_rects.iter().enumerate() {
                    if r.contains(x, y) {
                        self.theme_idx = i;
                        return true;
                    }
                }
                if let Some(col_i) =
                    hit_test_table_header(&self.header_col_rects, &cols, Point::new(x, y))
                {
                    if self.sort_col == col_i {
                        self.sort_dir = self.sort_dir.toggle();
                    } else {
                        self.sort_col = col_i;
                        self.sort_dir = SortDirection::Descending;
                    }
                    self.resort();
                    return true;
                }
                if self.buy_rect.contains(x, y) {
                    self.buy_squash.set_pressed(true, false);
                    return true;
                }
                if self.sell_rect.contains(x, y) {
                    self.sell_squash.set_pressed(true, false);
                    return true;
                }
                if self.table_rect.contains(x, y) {
                    let rel_y = (y - self.table_rect.y) + self.table_list.scroll.offset;
                    let row = (rel_y / 32.0).floor().max(0.0) as usize;
                    if row < self.order_indices.len() {
                        self.selected_row = row;
                        return true;
                    }
                }
                false
            }
            UiEvent::PointerUp {
                x,
                y,
                button: MouseButton::Left,
            } => {
                if self.buy_rect.contains(x, y) {
                    self.execute_order("BUY");
                } else if self.sell_rect.contains(x, y) {
                    self.execute_order("SELL");
                }
                self.buy_squash.set_pressed(false, false);
                self.sell_squash.set_pressed(false, false);
                true
            }
            UiEvent::KeyDown { key, .. } => match key {
                Key::Character(ref s) if s == "1" => {
                    self.theme_idx = 0;
                    true
                }
                Key::Character(ref s) if s == "2" => {
                    self.theme_idx = 1;
                    true
                }
                Key::Character(ref s) if s == "3" => {
                    self.theme_idx = 2;
                    true
                }
                Key::Character(ref s) if s == "4" => {
                    self.theme_idx = 3;
                    true
                }
                Key::Named(NamedKey::Space) => {
                    self.streaming = !self.streaming;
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
        if self.streaming && !ctx.reduced_motion {
            self.sim_time += dt;
            ctx.request_animation();
        }
        if self.buy_squash.step(dt, ctx.reduced_motion)
            || self.sell_squash.step(dt, ctx.reduced_motion)
        {
            ctx.request_animation();
        }
        if self.table_list.step(dt) {
            ctx.request_animation();
        }
        if let Some((_, _, ttl)) = &mut self.toast_msg {
            *ttl -= dt;
            if *ttl <= 0.0 {
                self.toast_msg = None;
            } else {
                ctx.request_animation();
            }
        }

        let theme = self.active_theme();
        *ctx.theme = theme.clone();
        ctx.set_clear_color(theme.palette.canvas);

        let safe = ctx.safe_rect();
        let pad = 16.0;

        // Atmospheric volumetric depth backdrop (FX Mode 16)
        draw_atmospheric_backdrop(ctx.draw, &theme, safe, self.sim_time, self.streaming);

        // 1. Header Bar (Ticker Switcher + Freshness Badge + Theme Switcher)
        let hdr = Rect::new(safe.x + pad, safe.y + 12.0, safe.w - pad * 2.0, 44.0);
        draw_panel(ctx.draw, &theme, hdr, Elevation::Z1Pane);

        let title_st = TextStyle::sans_bold(theme.sp(14.5), theme.palette.ink_strong);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "VELLUM // MARKET TERMINAL",
            hdr.x + 14.0,
            hdr.y + 13.0,
            None,
            title_st,
        );

        let mut sx = hdr.x + 250.0;
        let mut any_hover = false;
        for (i, sym) in SYMBOLS.iter().enumerate() {
            self.symbol_rects[i] = Rect::new(sx, hdr.y + 7.0, 92.0, 30.0);
            let hovered = self.symbol_rects[i].contains(self.pointer.x, self.pointer.y);
            any_hover |= hovered;
            let state = ButtonState::new().with_hovered(hovered);
            draw_button(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                ctx.icons,
                &theme,
                self.symbol_rects[i],
                sym,
                if self.symbol_idx == i {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Soft
                },
                &state,
            );
            sx += 98.0;
        }
        let freshness = if self.streaming {
            FreshnessState::Live
        } else {
            FreshnessState::Stale
        };
        let _ = draw_freshness_badge(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            Point::new(sx + 6.0, hdr.y + 11.0),
            freshness,
            if self.streaming { Some("0.4s") } else { Some("PAUSED") },
        );

        let mut tx = hdr.right() - 12.0;
        for i in (0..4).rev() {
            tx -= 88.0;
            self.theme_rects[i] = Rect::new(tx, hdr.y + 7.0, 88.0, 30.0);
            let hovered = self.theme_rects[i].contains(self.pointer.x, self.pointer.y);
            any_hover |= hovered;
            let state = ButtonState::new().with_hovered(hovered);
            draw_button(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                ctx.icons,
                &theme,
                self.theme_rects[i],
                THEME_LABELS[i],
                if self.theme_idx == i {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Ghost
                },
                &state,
            );
            tx -= 6.0;
        }

        // 2. Dense Tufte KPI Strip with Embedded Sparklines
        let (price_series, ema_series, last_price, pct_change) = self.series_data();
        let kpi_rect = Rect::new(hdr.x, hdr.bottom() + 12.0, hdr.w, 76.0);
        let price_str = format!("${last_price:.2}");
        let delta_str = format!("{pct_change:+.2}%  (64-bar window)");
        let vol_spark: Vec<f32> = (0..20)
            .map(|i| 40.0 + 25.0 * (i as f32 * 0.45 + self.sim_time).sin().abs())
            .collect();
        let lat_spark: Vec<f32> = (0..20)
            .map(|i| 0.35 + 0.14 * (i as f32 * 0.6 + self.sim_time * 1.4).cos())
            .collect();
        let fill_str = format!("{} fills", 2_500 + self.fills_executed);
        let kpis = [
            KpiItem {
                label: SYMBOLS[self.symbol_idx],
                value: &price_str,
                context: &delta_str,
                tone: if pct_change >= 0.0 {
                    SeverityTone::Ok
                } else {
                    SeverityTone::Critical
                },
                sparkline: Some(&price_series[price_series.len() - 20..]),
            },
            KpiItem {
                label: "24H NOTIONAL",
                value: "$482.6M",
                context: "+14.8% vs 7d median",
                tone: SeverityTone::Info,
                sparkline: Some(&vol_spark),
            },
            KpiItem {
                label: "FILL LATENCY P99",
                value: "0.42 ms",
                context: "GPU batcher zero-alloc",
                tone: SeverityTone::Ok,
                sparkline: Some(&lat_spark),
            },
            KpiItem {
                label: "EXECUTION TAPE",
                value: &fill_str,
                context: "O(visible) virtual rows",
                tone: SeverityTone::Warning,
                sparkline: None,
            },
        ];
        draw_kpi_strip(ctx.draw, ctx.text, ctx.atlas, &theme, kpi_rect, &kpis);

        // 3. Main Analytical Body (Left: Area Chart + Sortable Virtual Table, Right: Depth + Ticket)
        let body_y = kpi_rect.bottom() + 12.0;
        let body_h = (safe.bottom() - body_y - pad).max(260.0);
        let left_w = (hdr.w * 0.65).max(420.0);
        let right_w = (hdr.w - left_w - 14.0).max(260.0);

        let chart_h = (body_h * 0.48).clamp(170.0, 290.0);
        let chart_card = Rect::new(hdr.x, body_y, left_w, chart_h);
        draw_card(ctx.draw, &theme, chart_card);
        let head_st = TextStyle::sans_bold(theme.sp(12.0), theme.palette.ink_strong);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &format!(
                "{} — Analytical GPU Area & 20-EMA (FX Modes 10 & 11)",
                SYMBOLS[self.symbol_idx]
            ),
            chart_card.x + 14.0,
            chart_card.y + 10.0,
            None,
            head_st,
        );
        let chart_plot = Rect::new(
            chart_card.x + 12.0,
            chart_card.y + 32.0,
            chart_card.w - 24.0,
            (chart_card.h - 44.0).max(80.0),
        );
        let series = [
            ChartSeries::new("MARK", &price_series, theme.palette.primary).with_area(true),
            ChartSeries::new("EMA20", &ema_series, theme.palette.warning),
        ];
        draw_area_line_chart(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            chart_plot,
            &series,
            &AreaLineChartConfig {
                unit_prefix: "$",
                decimals: 2,
                zero_baseline: false,
                x_labels: &["-60m", "-45m", "-30m", "-15m", "LIVE"],
                hover_pointer: Some(self.pointer),
                ..Default::default()
            },
        );

        // Sortable 2,500-row virtualized execution table
        let tbl_card = Rect::new(
            hdr.x,
            chart_card.bottom() + 12.0,
            left_w,
            (body_y + body_h - chart_card.bottom() - 12.0).max(140.0),
        );
        draw_card(ctx.draw, &theme, tbl_card);
        let cols = table_columns();
        let th_rect = Rect::new(tbl_card.x + 1.0, tbl_card.y + 1.0, tbl_card.w - 2.0, 32.0);
        self.header_col_rects = draw_table_header(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            th_rect,
            &cols,
            Some(cols[self.sort_col].id),
            self.sort_dir,
            Some(self.pointer),
        );

        self.table_rect = Rect::new(
            tbl_card.x + 1.0,
            th_rect.bottom(),
            tbl_card.w - 2.0,
            (tbl_card.bottom() - th_rect.bottom() - 2.0).max(60.0),
        );
        let rows = &self.rows;
        let order = &self.order_indices;
        let selected = self.selected_row;
        let pointer = self.pointer;
        let text = &mut *ctx.text;
        let atlas = &mut *ctx.atlas;
        let icons = &*ctx.icons;

        let lay = draw_virtual_list(
            ctx.draw,
            &theme,
            self.table_rect,
            &mut self.table_list,
            |dl, vrow| {
                let item = &rows[order[vrow.index]];
                let p_str = format!("${:.2}", item.price);
                let q_str = format!("{:.0}", item.qty);
                let l_str = format!("{:.2} ms", item.latency_ms);
                let cells = [
                    TableCell::mono(&item.id).with_muted(true),
                    TableCell::text(item.symbol).with_bold(true),
                    TableCell::mono(&p_str).with_color(if item.side == "BUY" {
                        theme.palette.success
                    } else {
                        theme.palette.danger
                    }),
                    TableCell::mono(&q_str),
                    TableCell::mono(&l_str).with_muted(true),
                    TableCell::badge(item.status, item.tone),
                ];
                draw_table_row(
                    dl,
                    text,
                    atlas,
                    icons,
                    &theme,
                    vrow.rect,
                    &cols,
                    &cells,
                    &TableRowStyle {
                        hovered: vrow.rect.contains(pointer.x, pointer.y),
                        selected: vrow.index == selected,
                        focused: false,
                        zebra: true,
                        row_index: vrow.index,
                    },
                );
            },
        );
        self.table_layout = Some(lay);

        // Right Column: Liquidity Horizontal Bar Chart + Interactive Order Ticket
        let depth_card = Rect::new(chart_card.right() + 14.0, body_y, right_w, chart_h);
        draw_card(ctx.draw, &theme, depth_card);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "Venue Depth & Liquidity (GPU Bars)",
            depth_card.x + 14.0,
            depth_card.y + 10.0,
            None,
            head_st,
        );
        let depth_items = [
            BarChartItem {
                label: "Primary Lit",
                value: 92.4,
                value_text: "$92.4M",
                secondary_text: None,
                color: theme.palette.primary,
            },
            BarChartItem {
                label: "Cross-Margin",
                value: 74.8,
                value_text: "$74.8M",
                secondary_text: None,
                color: theme.palette.success,
            },
            BarChartItem {
                label: "Dark Midpoint",
                value: 58.1,
                value_text: "$58.1M",
                secondary_text: None,
                color: theme.palette.info,
            },
            BarChartItem {
                label: "RFQ Block",
                value: 41.6,
                value_text: "$41.6M",
                secondary_text: None,
                color: theme.palette.warning,
            },
            BarChartItem {
                label: "Synthetic Perp",
                value: 28.9,
                value_text: "$28.9M",
                secondary_text: None,
                color: theme.palette.primary_soft,
            },
        ];
        draw_horizontal_bar_chart(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            Rect::new(
                depth_card.x + 12.0,
                depth_card.y + 38.0,
                depth_card.w - 24.0,
                (depth_card.h - 50.0).max(80.0),
            ),
            &depth_items,
            &HorizontalBarChartConfig {
                label_width: 112.0,
                value_width: 68.0,
                hover_pointer: Some(self.pointer),
                ..Default::default()
            },
        );

        let ticket_card = Rect::new(
            depth_card.x,
            depth_card.bottom() + 12.0,
            right_w,
            (body_y + body_h - depth_card.bottom() - 12.0).max(140.0),
        );
        draw_card(ctx.draw, &theme, ticket_card);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &format!("Instant Ticket — {}", SYMBOLS[self.symbol_idx]),
            ticket_card.x + 14.0,
            ticket_card.y + 12.0,
            None,
            head_st,
        );
        let note_st = TextStyle::mono(theme.sp(11.0), theme.palette.ink_muted);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &format!("MARK: ${last_price:.2}  ·  QTY: 25  ·  ROUTE: SMART"),
            ticket_card.x + 14.0,
            ticket_card.y + 38.0,
            None,
            note_st,
        );
        let bw = (ticket_card.w - 40.0) * 0.5;
        let by = ticket_card.y + 84.0;
        let bid_ask_st = TextStyle::mono_bold(theme.sp(11.0), theme.palette.ink);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &format!(
                "BID ${:.2}   ASK ${:.2}   SPREAD $0.04",
                last_price - 0.02,
                last_price + 0.02
            ),
            ticket_card.x + 14.0,
            ticket_card.y + 58.0,
            None,
            bid_ask_st,
        );
        self.buy_rect = Rect::new(ticket_card.x + 14.0, by, bw, 40.0);
        self.sell_rect = Rect::new(self.buy_rect.right() + 12.0, by, bw, 40.0);

        let bh = self.buy_rect.contains(self.pointer.x, self.pointer.y);
        let sh = self.sell_rect.contains(self.pointer.x, self.pointer.y);
        any_hover |= bh || sh;
        draw_button_playful(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            self.buy_rect,
            "BUY MARKET",
            ButtonStyle::Primary,
            &ButtonState::new().with_hovered(bh),
            ButtonMotion {
                hover_t: if bh { 1.0 } else { 0.0 },
                press_t: self.buy_squash.press.value,
                recoil: self.buy_squash.recoil.offset(),
                ..Default::default()
            },
        );
        draw_button_playful(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            self.sell_rect,
            "SELL MARKET",
            ButtonStyle::Danger,
            &ButtonState::new().with_hovered(sh),
            ButtonMotion {
                hover_t: if sh { 1.0 } else { 0.0 },
                press_t: self.sell_squash.press.value,
                recoil: self.sell_squash.recoil.offset(),
                ..Default::default()
            },
        );

        let hint_st = TextStyle::sans(theme.sp(10.8), theme.palette.ink_muted);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            "Click headers to sort · Keys 1–4 switch themes · Space pauses live feed",
            ticket_card.x + 14.0,
            ticket_card.bottom() - 26.0,
            Some(ticket_card.w - 28.0),
            hint_st,
        );

        if let Some((msg, kind, _)) = &self.toast_msg {
            let toast = Toast::new(msg.clone(), *kind);
            draw_toast(ctx.draw, ctx.text, ctx.atlas, &theme, safe, &toast);
        }

        if any_hover {
            ctx.set_cursor(CursorKind::Pointer);
        }
    }
}

fn table_columns() -> [TableColumn<'static>; 6] {
    [
        TableColumn::left("id", "ORDER ID", 1.1, 86.0),
        TableColumn::left("symbol", "SYMBOL", 1.0, 82.0),
        TableColumn::right("price", "PRICE", 1.0, 78.0),
        TableColumn::right("qty", "QTY", 0.7, 56.0),
        TableColumn::right("lat", "LATENCY", 0.9, 72.0),
        TableColumn::left("status", "STATUS", 1.0, 88.0),
    ]
}

fn main() -> Result<(), AppError> {
    let config = AppConfig::new("Vellum — Streaming Market Terminal")
        .with_initial_size(Size::new(1280.0, 760.0));
    run_desktop(config, FinancialTerminalApp::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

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
    fn financial_terminal_renders_dark_and_light_headlessly() {
        let cfg = AppConfig::new("Financial Terminal Test")
            .with_initial_size(Size::new(1280.0, 760.0))
            .with_atlas_size(1024);
        let mut runner = HeadlessRunner::new(cfg, FinancialTerminalApp::new(), WakeProxy::noop())
            .expect("runner");
        let t0 = Instant::now();
        for (theme_idx, slug) in [(0, "demo_financial_light"), (2, "demo_financial_terminal")] {
            runner.app.theme_idx = theme_idx;
            runner.dirty = true;
            let frame = runner
                .step_frame(WindowId::PRIMARY, 0.016, t0, true)
                .expect("frame");
            assert!(frame.rendered);
            let rgba = frame.rgba.expect("rgba");
            assert_eq!(rgba.len(), 1280 * 760 * 4);
            if let Ok(dir) = std::env::var("VELLUM_DUMP_MEDIA_DIR")
                && !dir.trim().is_empty()
            {
                dump_ppm(dir.trim(), slug, 1280, 760, &rgba);
            }
        }
    }
}
