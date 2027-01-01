use vellum_core::{Point, Rect};
use vellum_layout::compute_shell_rects;
use vellum_render::CoreIcon;
use vellum_text::TextStyle;
use vellum_theme::{Elevation, Theme};
use vellum_test::{BenchConfig, BenchRunner};
use vellum_widgets::{
    ButtonState, ButtonStyle, PopoverPlacement, TabBarState, TabItem, TextInputDrawOptions,
    TextInputState, Toast, ToastKind, ToggleState, VirtualListState, draw_badge, draw_button,
    draw_card, draw_checkbox, draw_panel, draw_progress_bar_labeled, draw_radial_gauge,
    draw_segmented, draw_slider, draw_tabs, draw_text_input, draw_toast, draw_toggle,
    draw_tooltip, draw_virtual_list, draw_well,
};

#[test]
fn vellum_benchmark_suite() {
    let config = BenchConfig::default();
    let mut vlist = VirtualListState::uniform(10_000, 56.0).with_row_gap(6.0);
    let mut search = TextInputState::new("Filter 10,000 events...").with_value("render pipeline");
    let toggle_state = ToggleState::new(true);

    let tabs = [
        TabItem::new("feed", "Activity").with_icon(CoreIcon::Home),
        TabItem::new("metrics", "Metrics")
            .with_icon(CoreIcon::Sparkles)
            .with_badge("12"),
        TabItem::new("logs", "Trace").with_icon(CoreIcon::Settings),
    ];
    let tab_state = TabBarState {
        active_index: 1,
        hovered_index: Some(0),
        focused_index: None,
    };

    let report = BenchRunner::run(
        "Rich Desktop Shell + 10k VirtualList + Widgets + FX",
        config,
        Theme::velvet_dark(),
        |f, frame_idx| {
            let vp = f.viewport_rect();
            let shell = compute_shell_rects(vp);

            // 1. Left navigation pane (Z1Pane + cards + buttons + segmented + toggles)
            if let Some(left) = shell.left_pane {
                draw_panel(f.draw, f.theme, left, Elevation::Z1Pane);

                let heading_style = TextStyle::sans_bold(15.0, f.theme.palette.ink_strong);
                let sub_style = TextStyle::sans(11.5, f.theme.palette.ink_muted);
                f.text.draw(
                    f.draw,
                    f.atlas,
                    "Vellum Workspace",
                    left.x + 16.0,
                    left.y + 16.0,
                    Some(left.w - 32.0),
                    heading_style,
                );
                f.text.draw(
                    f.draw,
                    f.atlas,
                    "Spatial Depth GPU Pipeline",
                    left.x + 16.0,
                    left.y + 38.0,
                    Some(left.w - 32.0),
                    sub_style,
                );

                draw_segmented(
                    f.draw,
                    f.text,
                    f.atlas,
                    f.theme,
                    Rect::new(left.x + 14.0, left.y + 66.0, left.w - 28.0, 32.0),
                    &["All", "Live", "Pinned"],
                    frame_idx % 3,
                );

                let nav_items = [
                    ("Overview", "Active", CoreIcon::Home, true),
                    ("Pipelines", "48", CoreIcon::Sparkles, false),
                    ("Textures", "2048", CoreIcon::Image, false),
                    ("Typography", "Cache", CoreIcon::Edit, false),
                    ("Diagnostics", "OK", CoreIcon::Info, false),
                    ("Settings", "Sync", CoreIcon::Settings, false),
                ];
                for (i, (title, badge_lbl, icon, active)) in nav_items.iter().enumerate() {
                    let row_r = Rect::new(
                        left.x + 14.0,
                        left.y + 112.0 + i as f32 * 54.0,
                        left.w - 28.0,
                        46.0,
                    );
                    draw_card(f.draw, f.theme, row_r);
                    f.draw.icon(
                        f.atlas,
                        f.icons,
                        *icon,
                        Rect::new(row_r.x + 12.0, row_r.y + 15.0, 16.0, 16.0),
                        if *active {
                            f.theme.palette.primary
                        } else {
                            f.theme.palette.ink_muted
                        },
                    );
                    f.text.draw(
                        f.draw,
                        f.atlas,
                        title,
                        row_r.x + 36.0,
                        row_r.y + 13.0,
                        Some(row_r.w - 104.0),
                        TextStyle::sans_medium(13.0, f.theme.palette.ink),
                    );
                    draw_badge(
                        f.draw,
                        f.text,
                        f.atlas,
                        f.theme,
                        Point::new(row_r.right() - 58.0, row_r.y + 14.0),
                        badge_lbl,
                        if *active {
                            Some(f.theme.palette.primary)
                        } else {
                            None
                        },
                    );
                }

                // Controls at bottom of left rail
                let btn_y = left.bottom() - 134.0;
                draw_checkbox(
                    f.draw,
                    f.text,
                    f.atlas,
                    f.icons,
                    f.theme,
                    Rect::new(left.x + 16.0, btn_y - 36.0, left.w - 32.0, 24.0),
                    "Spatial batching",
                    true,
                    false,
                    false,
                    false,
                    false,
                );
                draw_toggle(
                    f.draw,
                    f.theme,
                    Rect::new(left.x + 16.0, btn_y - 6.0, 40.0, 22.0),
                    &toggle_state,
                    false,
                    false,
                );
                f.text.draw(
                    f.draw,
                    f.atlas,
                    "Ambient FX",
                    left.x + 66.0,
                    btn_y - 4.0,
                    None,
                    TextStyle::sans(12.5, f.theme.palette.ink),
                );
                draw_button(
                    f.draw,
                    f.text,
                    f.atlas,
                    f.icons,
                    f.theme,
                    Rect::new(left.x + 14.0, btn_y + 30.0, left.w - 28.0, 36.0),
                    "Run Capture",
                    ButtonStyle::Primary,
                    &ButtonState::new().with_icon_leading(CoreIcon::Sparkles),
                );
                draw_button(
                    f.draw,
                    f.text,
                    f.atlas,
                    f.icons,
                    f.theme,
                    Rect::new(left.x + 14.0, btn_y + 74.0, left.w - 28.0, 34.0),
                    "Reset Cache",
                    ButtonStyle::Soft,
                    &ButtonState::new(),
                );
            }

            // 2. Center recessed well (Ambient FX + Tabs + Search + 10,000-row VirtualList)
            let center = shell.center_well;
            draw_well(f.draw, f.theme, center, f.theme.radii.well);
            f.draw.ambient_pool(
                Rect::new(center.x + 24.0, center.y + 12.0, 280.0, 180.0),
                f.theme.palette.glow_primary,
                0.25,
            );
            f.draw.candle_embers(
                center,
                f.theme.palette.primary.with_alpha(0.18),
                f.theme.palette.secondary.with_alpha(0.14),
            );

            let header_r = Rect::new(center.x + 14.0, center.y + 14.0, center.w - 28.0, 40.0);
            draw_tabs(
                f.draw,
                f.text,
                f.atlas,
                f.icons,
                f.theme,
                Rect::new(header_r.x, header_r.y, header_r.w * 0.56, 38.0),
                &tabs,
                &tab_state,
                None,
            );
            let search_r = Rect::new(
                header_r.x + header_r.w * 0.58,
                header_r.y + 2.0,
                header_r.w * 0.42,
                34.0,
            );
            let _ = draw_text_input(
                f.draw,
                f.text,
                f.atlas,
                f.theme,
                search_r,
                &mut search,
                &TextInputDrawOptions::new(),
            );

            // Scroll smoothly through the 10,000-row virtualized list across benchmark frames.
            let list_vp = Rect::new(
                center.x + 14.0,
                center.y + 66.0,
                center.w - 28.0,
                center.h - 80.0,
            );
            vlist.scroll.offset = (frame_idx as f32 * 18.0) % 240_000.0;
            let text_engine = &mut *f.text;
            let atlas = &mut *f.atlas;
            let icons = &*f.icons;
            let theme = &*f.theme;
            draw_virtual_list(f.draw, theme, list_vp, &mut vlist, |dl, row| {
                let card = Rect::new(row.rect.x, row.rect.y, row.rect.w - 10.0, row.rect.h);
                draw_card(dl, theme, card);

                dl.icon(
                    atlas,
                    icons,
                    if row.index % 2 == 0 {
                        CoreIcon::Sparkles
                    } else {
                        CoreIcon::Check
                    },
                    Rect::new(card.x + 12.0, card.y + 18.0, 18.0, 18.0),
                    if row.index % 3 == 0 {
                        theme.palette.primary
                    } else {
                        theme.palette.secondary
                    },
                );

                let title = format!("Frame Event #{:05} — GPU Batch Pass", row.index);
                let subtitle = format!(
                    "Row {} of 10,000 • instanced SDF + atlas glyph run",
                    row.index + 1
                );
                text_engine.draw(
                    dl,
                    atlas,
                    &title,
                    card.x + 40.0,
                    card.y + 10.0,
                    Some(card.w - 130.0),
                    TextStyle::sans_semibold(13.0, theme.palette.ink_strong),
                );
                text_engine.draw(
                    dl,
                    atlas,
                    &subtitle,
                    card.x + 40.0,
                    card.y + 30.0,
                    Some(card.w - 130.0),
                    TextStyle::sans(11.5, theme.palette.ink_muted),
                );

                let status_label = match row.index % 4 {
                    0 => "OK",
                    1 => "FAST",
                    2 => "GPU",
                    _ => "SYNC",
                };
                let status_color = match row.index % 4 {
                    0 => Some(theme.palette.success),
                    1 => Some(theme.palette.primary),
                    2 => Some(theme.palette.info),
                    _ => Some(theme.palette.secondary),
                };
                draw_badge(
                    dl,
                    text_engine,
                    atlas,
                    theme,
                    Point::new(card.right() - 68.0, card.y + 18.0),
                    status_label,
                    status_color,
                );
            });

            // 3. Right inspector pane (Radial gauges FX mode 2 + progress + slider + text + overlays)
            if let Some(right) = shell.right_pane {
                draw_panel(f.draw, f.theme, right, Elevation::Z1Pane);

                f.text.draw(
                    f.draw,
                    f.atlas,
                    "Telemetry Inspector",
                    right.x + 16.0,
                    right.y + 16.0,
                    Some(right.w - 32.0),
                    TextStyle::sans_bold(14.5, f.theme.palette.ink_strong),
                );

                let gauge_w = (right.w - 40.0) * 0.5;
                draw_radial_gauge(
                    f.draw,
                    f.text,
                    f.atlas,
                    f.theme,
                    Rect::new(right.x + 14.0, right.y + 50.0, gauge_w, gauge_w),
                    0.86,
                    "BATCH",
                    None,
                );
                draw_radial_gauge(
                    f.draw,
                    f.text,
                    f.atlas,
                    f.theme,
                    Rect::new(right.x + 26.0 + gauge_w, right.y + 50.0, gauge_w, gauge_w),
                    0.94,
                    "CACHE",
                    None,
                );

                let bar_y = right.y + 66.0 + gauge_w;
                draw_progress_bar_labeled(
                    f.draw,
                    f.text,
                    f.atlas,
                    f.theme,
                    Rect::new(right.x + 16.0, bar_y, right.w - 32.0, 36.0),
                    0.78,
                    Some("Atlas utilization"),
                    true,
                    None,
                );
                draw_slider(
                    f.draw,
                    f.theme,
                    Rect::new(right.x + 16.0, bar_y + 52.0, right.w - 32.0, 26.0),
                    0.72,
                    false,
                    false,
                    false,
                );

                // Multi-line summary card
                let summary_card = Rect::new(right.x + 14.0, bar_y + 94.0, right.w - 28.0, 140.0);
                draw_card(f.draw, f.theme, summary_card);
                f.text.draw_wrapped(
                    f.draw,
                    f.atlas,
                    "Dense Structure-of-Arrays DrawList keeps 16-byte painter ops separate from \
                     instance payloads while the flat spatial batcher collapses non-overlapping \
                     SDF, atlas glyph, and procedural FX runs cleanly.",
                    summary_card.x + 12.0,
                    summary_card.y + 12.0,
                    summary_card.w - 24.0,
                    TextStyle::sans(12.0, f.theme.palette.ink),
                );

                // Tooltip & Toast overlays
                let anchor = Rect::new(right.x + 20.0, right.bottom() - 120.0, 120.0, 30.0);
                draw_button(
                    f.draw,
                    f.text,
                    f.atlas,
                    f.icons,
                    f.theme,
                    anchor,
                    "Export PNG",
                    ButtonStyle::Secondary,
                    &ButtonState::new().with_hovered(true),
                );
                draw_tooltip(
                    f.draw,
                    f.text,
                    f.atlas,
                    f.theme,
                    anchor,
                    vp,
                    "Write lossless RGBA8 snapshot",
                    PopoverPlacement::TopStart,
                );
            }

            let toast = Toast::new("Headless GPU benchmark active", ToastKind::Success)
                .with_title("Vellum Bench");
            draw_toast(f.draw, f.text, f.atlas, f.theme, vp, &toast);
        },
    );

    println!("\n{}", report.format_summary());

    assert_eq!(report.measured_frames, config.measured_frames);
    assert!(
        report.draw_ops > 200,
        "expected rich UI frame with >200 draw_ops, got {}",
        report.draw_ops
    );
    assert!(
        report.draw_runs < report.draw_ops,
        "spatial batcher must collapse draw_runs ({}) below draw_ops ({})",
        report.draw_runs,
        report.draw_ops
    );
    assert!(
        report.memory_savings_pct > 20.0,
        "expected SoA DrawList savings >20.0%, got {:.2}% (SoA={} B, Legacy={} B)",
        report.memory_savings_pct,
        report.soa_draw_list_bytes,
        report.legacy_enum_draw_list_bytes
    );
    assert!(report.sdf_instances > 0);
    assert!(report.tex_instances > 0);
    assert!(report.fx_instances > 0);
    assert!(report.cpu_p50_ms <= report.cpu_p95_ms && report.cpu_p95_ms <= report.cpu_p99_ms);
    assert!(report.gpu_p50_ms <= report.gpu_p95_ms && report.gpu_p95_ms <= report.gpu_p99_ms);
}
