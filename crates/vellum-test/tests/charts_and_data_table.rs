use vellum_core::{Color, Point, Rect};
use vellum_test::HeadlessHarness;
use vellum_theme::Theme;
use vellum_widgets::{
    AreaLineChartConfig, BarChartItem, ChartSeries, ColumnAlign, HorizontalBarChartConfig, KpiItem,
    SeverityTone, SortDirection, SparklineConfig, TableCell, TableColumn, TableRowStyle,
    compute_table_column_rects, draw_area_line_chart, draw_horizontal_bar_chart, draw_kpi_strip,
    draw_sparkline, draw_status_pill, draw_table_header, draw_table_row, hit_test_table_header,
    measure_status_pill,
};

fn count_non_bg_pixels(rgba: &[u8], bg: Color) -> usize {
    let br = (bg.r.clamp(0.0, 1.0) * 255.0).round() as i32;
    let bg_g = (bg.g.clamp(0.0, 1.0) * 255.0).round() as i32;
    let bb = (bg.b.clamp(0.0, 1.0) * 255.0).round() as i32;
    rgba.as_chunks::<4>()
        .0
        .iter()
        .filter(|px| {
            (px[0] as i32 - br).abs()
                + (px[1] as i32 - bg_g).abs()
                + (px[2] as i32 - bb).abs()
                > 12
        })
        .count()
}

#[test]
fn severity_tone_pills_meet_wcag_aa_across_all_builtin_themes() {
    let themes = [
        ("Velvet Dark", Theme::velvet_dark()),
        ("Daylight Paper", Theme::daylight_paper()),
        ("Obsidian Studio", Theme::obsidian_studio()),
        ("High Contrast", Theme::high_contrast()),
    ];
    let tones = [
        SeverityTone::Critical,
        SeverityTone::Warning,
        SeverityTone::Info,
        SeverityTone::Ok,
        SeverityTone::Neutral,
    ];

    for (name, theme) in &themes {
        for tone in tones {
            let bg = tone.pill_bg(theme);
            let fg = tone.pill_ink(theme);
            let ratio = fg.contrast_ratio(bg);
            assert!(
                ratio >= 4.5,
                "SeverityTone::{tone:?} failed WCAG AA on {name}: contrast={ratio:.2} (fg={fg:?}, bg={bg:?})"
            );
        }
    }
}

#[test]
fn fx_line_segment_and_area_trapezoid_render_cleanly_on_gpu() {
    let mut harness = HeadlessHarness::new(400, 220);
    let theme = Theme::obsidian_studio();
    harness.set_theme(theme.clone());

    let frame = harness.render_frame(|f| {
        let dl = &mut *f.draw;
        let th = &*f.theme;
        // Horizontal, vertical, diagonal, gradient, and degenerate lines (FX mode 10)
        dl.line_segment(20.0, 30.0, 380.0, 30.0, 2.5, th.palette.primary);
        dl.line_segment(40.0, 40.0, 40.0, 190.0, 2.0, th.palette.success);
        dl.line_segment_gradient(
            60.0,
            180.0,
            360.0,
            60.0,
            3.0,
            th.palette.info,
            th.palette.warning,
        );
        // Degenerate zero-length and NaN inputs must be safely ignored without panic
        dl.line_segment(100.0, 100.0, 100.0, 100.0, 2.0, th.palette.danger);
        dl.line_segment(f32::NAN, 10.0, 50.0, 50.0, 2.0, th.palette.danger);

        // Sloped gradient area trapezoids (FX mode 11) + polyline
        let pts = [
            (60.0_f32, 160.0_f32),
            (140.0, 110.0),
            (220.0, 130.0),
            (300.0, 75.0),
            (360.0, 95.0),
        ];
        for seg in pts.windows(2) {
            dl.area_trapezoid(
                seg[0].0,
                seg[0].1,
                seg[1].0,
                seg[1].1,
                195.0,
                th.palette.primary.with_alpha(0.32),
                th.palette.primary.with_alpha(0.0),
            );
        }
        dl.polyline(&pts, 2.25, th.palette.primary);
    });

    assert!(frame.batch_stats.fx_instances >= 8);
    let non_bg = count_non_bg_pixels(&frame.rgba, theme.palette.canvas);
    assert!(
        non_bg > 2_500,
        "expected substantial rendered line + area pixels, got {non_bg}"
    );
}

#[test]
fn charts_and_data_table_render_and_hit_test_across_themes() {
    let themes = [Theme::obsidian_studio(), Theme::daylight_paper()];

    for theme in themes {
        let mut harness = HeadlessHarness::new(960, 640);
        harness.set_theme(theme.clone());

        let columns = [
            TableColumn::left("name", "Endpoint", 2.4, 180.0),
            TableColumn::left("status", "Status", 0.9, 96.0),
            TableColumn::right("latency", "Avg ms", 0.8, 72.0),
            TableColumn::right("revenue", "Revenue", 1.0, 92.0),
        ];

        let mut chart_hit = None;
        let mut bar_hit = None;
        let mut header_hit = None;
        let mut pill_w = 0.0_f32;

        let frame = harness.render_frame(|f| {
            let dl = &mut *f.draw;
            let text = &mut *f.text;
            let atlas = &mut *f.atlas;
            let icons = &*f.icons;
            let th = &*f.theme;
            // 1. KPI strip with embedded sparklines
            let spark_a = [12.0, 15.0, 14.0, 19.0, 24.0, 22.0, 31.0];
            let spark_b = [98.5, 99.1, 99.4, 99.8, 100.0, 100.0];
            let kpis = [
                KpiItem {
                    label: "Throughput",
                    value: "1,428/h",
                    context: "+18.4% vs prior 24h",
                    tone: SeverityTone::Ok,
                    sparkline: Some(&spark_a),
                },
                KpiItem {
                    label: "Reliability",
                    value: "100.0%",
                    context: "250/250 checks green",
                    tone: SeverityTone::Info,
                    sparkline: Some(&spark_b),
                },
                KpiItem {
                    label: "Alerts",
                    value: "1 CRIT",
                    context: "Revenue flat 6 cycles",
                    tone: SeverityTone::Critical,
                    sparkline: None,
                },
            ];
            draw_kpi_strip(dl, text, atlas, th, Rect::new(20.0, 16.0, 920.0, 82.0), &kpis);

            // 2. Multi-series area/line chart with hover crosshair
            let x_labels = ["00:00", "04:00", "08:00", "12:00", "16:00", "20:00"];
            let s1 = [120.0, 180.0, 165.0, 240.0, 310.0, 290.0];
            let s2 = [18.0, 22.0, 25.0, 34.0, 48.0, 52.0];
            let series = [
                ChartSeries::new("Quotes", &s1, th.palette.primary).with_area(true),
                ChartSeries::new("Paid", &s2, th.palette.success).with_stroke(2.2),
            ];
            let chart_rect = Rect::new(20.0, 114.0, 540.0, 210.0);
            let hover_pt = Point::new(chart_rect.x + 260.0, chart_rect.y + 90.0);
            chart_hit = Some(draw_area_line_chart(
                dl,
                text,
                atlas,
                th,
                chart_rect,
                &series,
                &AreaLineChartConfig {
                    unit_prefix: "",
                    unit_suffix: "",
                    decimals: 0,
                    zero_baseline: true,
                    show_grid: true,
                    show_direct_labels: true,
                    x_labels: &x_labels,
                    hover_pointer: Some(hover_pt),
                    empty_message: "No data",
                },
            ));

            // 3. Zero-based horizontal bar chart
            let bars = [
                BarChartItem {
                    label: "/v1/compute/doc-extract",
                    value: 142.0,
                    value_text: "142",
                    secondary_text: Some("4.2% conv"),
                    color: th.palette.primary,
                },
                BarChartItem {
                    label: "/v1/compute/ocr",
                    value: 96.0,
                    value_text: "96",
                    secondary_text: Some("3.1% conv"),
                    color: th.palette.info,
                },
                BarChartItem {
                    label: "/v1/compute/media-probe",
                    value: 64.0,
                    value_text: "64",
                    secondary_text: None,
                    color: th.palette.success,
                },
            ];
            let bar_rect = Rect::new(576.0, 114.0, 364.0, 210.0);
            bar_hit = draw_horizontal_bar_chart(
                dl,
                text,
                atlas,
                th,
                bar_rect,
                &bars,
                &HorizontalBarChartConfig {
                    row_height: 36.0,
                    hover_pointer: Some(Point::new(bar_rect.x + 80.0, bar_rect.y + 44.0)),
                    ..Default::default()
                },
            );

            // 4. Standalone sparkline + status pill measurement
            draw_sparkline(
                dl,
                th,
                Rect::new(576.0, 250.0, 160.0, 32.0),
                &spark_a,
                th.palette.warning,
                &SparklineConfig::default(),
            );
            let pill_sz = measure_status_pill(text, th, "VERIFIED");
            pill_w = pill_sz.width;
            draw_status_pill(
                dl,
                text,
                atlas,
                icons,
                th,
                Point::new(750.0, 254.0),
                SeverityTone::Ok,
                "VERIFIED",
            );

            // 5. Dense data table header + rows
            let hdr_rect = Rect::new(20.0, 344.0, 920.0, 34.0);
            let col_rects = draw_table_header(
                dl,
                text,
                atlas,
                icons,
                th,
                hdr_rect,
                &columns,
                Some("revenue"),
                SortDirection::Descending,
                Some(Point::new(hdr_rect.x + 30.0, hdr_rect.y + 16.0)),
            );
            header_hit = hit_test_table_header(
                &col_rects,
                &columns,
                Point::new(col_rects[0].x + 12.0, col_rects[0].y + 12.0),
            );

            let row_cells = [
                TableCell::mono("compute_doc_extract").with_subtext("/v1/compute/doc-extract").with_bold(true),
                TableCell::badge("PASS", SeverityTone::Ok),
                TableCell::mono("14 ms"),
                TableCell::mono("$0.1400").with_bold(true),
            ];
            draw_table_row(
                dl,
                text,
                atlas,
                icons,
                th,
                Rect::new(20.0, 378.0, 920.0, 44.0),
                &columns,
                &row_cells,
                &TableRowStyle {
                    hovered: false,
                    selected: true,
                    focused: true,
                    zebra: false,
                    row_index: 0,
                },
            );
        });

        assert!(pill_w > 50.0);
        assert!(chart_hit.and_then(|h| h.hovered_index).is_some());
        assert_eq!(bar_hit, Some(1));
        assert_eq!(header_hit, Some(0));

        let non_bg = count_non_bg_pixels(&frame.rgba, theme.palette.canvas);
        assert!(
            non_bg > 20_000,
            "expected rich rendered charts + table pixels, got {non_bg}"
        );
    }
}

#[test]
fn table_column_rects_respect_narrow_and_wide_widths() {
    let cols = [
        TableColumn::left("a", "A", 2.0, 120.0),
        TableColumn {
            id: "b",
            label: "B",
            weight: 1.0,
            min_width: 80.0,
            align: ColumnAlign::Center,
            sortable: false,
        },
        TableColumn::right("c", "C", 1.0, 100.0),
    ];

    // Wide container distributes extra space proportionally
    let wide = compute_table_column_rects(Rect::new(0.0, 0.0, 620.0, 32.0), &cols, 10.0);
    assert_eq!(wide.len(), 3);
    assert!((wide.iter().map(|r| r.w).sum::<f32>() - 600.0).abs() < 0.01);
    assert!(wide[0].w > wide[2].w);

    // Narrow container scales down gracefully without overflowing
    let narrow = compute_table_column_rects(Rect::new(0.0, 0.0, 170.0, 32.0), &cols, 10.0);
    assert_eq!(narrow.len(), 3);
    assert!((narrow.iter().map(|r| r.w).sum::<f32>() - 150.0).abs() < 0.01);
    assert_eq!(
        hit_test_table_header(&narrow, &cols, Point::new(narrow[1].x + 2.0, 16.0)),
        None
    );
}
