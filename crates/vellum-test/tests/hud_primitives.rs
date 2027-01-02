use std::f32::consts::FRAC_PI_2;

use vellum_core::{Color, MouseButton, Point, Rect, UiEvent};
use vellum_render::CoreIcon;
use vellum_test::{
    DEFAULT_LAYOUT_TOLERANCE, HeadlessHarness, assert_no_rect_overlaps, assert_rects_in_bounds,
};
use vellum_theme::Theme;
use vellum_widgets::{
    ChamferMask, HudChipItem, HudChipStripConfig, HudDrawerConfig, HudMeterConfig, HudPanelConfig,
    HudReactorConfig, RadarBlip, ScrollArea, ScrollAreaConfig, ScrollAreaState, SortDirection,
    TouchScrollRouter, TouchTapResult, draw_hud_badge, draw_hud_brackets, draw_hud_chip_strip,
    draw_hud_drawer, draw_hud_meter, draw_hud_panel, draw_hud_reactor, draw_hud_scrollbar,
    draw_hud_sort_indicator, draw_hud_top_rail, draw_hud_wrapped_text, fit_hud_single_line,
    measure_hud_badge,
};

#[test]
fn hud_fx_modes_12_to_15_and_widgets_render_cleanly_on_gpu() {
    let mut theme = Theme::obsidian_studio();
    theme.palette.canvas = Color::from_hex(0x0B0709);
    theme.palette.card = Color::from_hex(0x160E11);
    theme.palette.primary = Color::from_hex(0xE0303C);
    theme.palette.primary_soft = Color::from_hex(0xFF5C66);
    theme.palette.warning = Color::from_hex(0xFFB22E);

    let mut harness = HeadlessHarness::with_theme(960, 560, theme.clone());
    let mut badge_w = 0.0_f32;
    let mut inner_rect = Rect::ZERO;

    let frame = harness.render_frame(|f| {
        let dl = &mut *f.draw;
        let text = &mut *f.text;
        let atlas = &mut *f.atlas;
        let icons = &*f.icons;
        let th = &*f.theme;

        // FX mode 13: single-quad tactical grid + core glow + scanline
        dl.hud_grid(
            Rect::new(0.0, 0.0, 960.0, 560.0),
            48.0,
            1.0,
            0.9,
            th.palette.primary,
            th.palette.primary_soft,
        );

        // Top rail with gold anchor cap & sweep
        draw_hud_top_rail(
            dl,
            Rect::new(0.0, 0.0, 960.0, 3.0),
            th.palette.primary,
            th.palette.warning,
            1.8,
            true,
        );

        // Chamfered badge (FX mode 12)
        let sz = measure_hud_badge(text, th, "OVERDRIVE // CRIMSON", true);
        badge_w = sz.width;
        draw_hud_badge(
            dl,
            text,
            atlas,
            icons,
            th,
            Point::new(20.0, 14.0),
            "OVERDRIVE // CRIMSON",
            th.palette.primary,
            Some(CoreIcon::Sparkles),
        );

        // Left chamfered wing panel + segmented meters
        inner_rect = draw_hud_panel(
            dl,
            text,
            atlas,
            th,
            Rect::new(20.0, 58.0, 290.0, 280.0),
            &HudPanelConfig {
                title: "SYS // TELEMETRY",
                corner_mask: ChamferMask::BOTTOM_LEFT | ChamferMask::TOP_RIGHT,
                left_anchor_bar: true,
                ..Default::default()
            },
        );
        let mcfg = HudMeterConfig::from_theme(th);
        draw_hud_meter(dl, Rect::new(inner_rect.x, inner_rect.y + 12.0, 180.0, 12.0), 0.84, &mcfg);
        draw_hud_meter(dl, Rect::new(inner_rect.x, inner_rect.y + 38.0, 180.0, 12.0), 0.42, &mcfg);

        // Central multi-ring orbital reactor + radar sweep (FX modes 14 & 15)
        let blips = [
            RadarBlip {
                label: "CORE-A",
                angle_rad: -FRAC_PI_2 + 0.4,
                radius_norm: 0.65,
                color: th.palette.warning,
                active: true,
            },
            RadarBlip {
                label: "CORE-B",
                angle_rad: 0.8,
                radius_norm: 0.72,
                color: th.palette.primary_soft,
                active: true,
            },
        ];
        draw_hud_reactor(
            dl,
            text,
            atlas,
            th,
            Rect::new(330.0, 58.0, 300.0, 300.0),
            &blips,
            &HudReactorConfig {
                center_title: "MK-IV",
                center_value: "250/250",
                center_sub: "ONLINE",
                time_secs: 2.1,
                animate: true,
                show_radar_sweep: true,
                ..Default::default()
            },
        );

        // Holo-target brackets on right panel
        let right_box = Rect::new(650.0, 58.0, 290.0, 280.0);
        draw_hud_panel(
            dl,
            text,
            atlas,
            th,
            right_box,
            &HudPanelConfig {
                title: "LOCK // TARGET",
                corner_mask: ChamferMask::ALL,
                right_anchor_bar: true,
                ..Default::default()
            },
        );
        draw_hud_brackets(dl, right_box.inset(-4.0), 18.0, 2.0, th.palette.primary_soft, Some(th.palette.warning));

        // Interactive Space-HUD scrollbar rendered inside right panel
        let s_cfg = ScrollAreaConfig::default()
            .with_scrollbar_width(8.0)
            .with_scrollbar_margin(4.0);
        let mut s_state = ScrollAreaState::top_anchored();
        let s_layout = ScrollArea::layout(
            Rect::new(right_box.x + 12.0, right_box.y + 44.0, right_box.w - 24.0, right_box.h - 56.0),
            1200.0,
            &s_cfg,
            &mut s_state,
        );
        draw_hud_scrollbar(dl, th, &s_layout, &s_state);
    });

    assert!(badge_w > 100.0);
    assert!(inner_rect.w > 200.0 && inner_rect.h > 180.0);
    assert!(frame.batch_stats.fx_instances >= 14);
    let non_bg = frame.non_background_pixel_count(theme.palette.canvas, 4);
    assert!(
        non_bg > 50_000,
        "expected substantial rendered HUD pixels, got {non_bg}"
    );

    // Verify interactive drag + track jump on HUD scrollbar layout
    let cfg = ScrollAreaConfig::default()
        .with_scrollbar_width(8.0)
        .with_scrollbar_margin(4.0);
    let mut state = ScrollAreaState::top_anchored();
    let vp = Rect::new(0.0, 0.0, 400.0, 200.0);
    let layout = ScrollArea::layout(vp, 1000.0, &cfg, &mut state);
    assert!(layout.scrollable);
    let thumb = layout.thumb_rect.expect("scrollable thumb");

    // Drag thumb downward by 60px
    assert!(ScrollArea::handle_event(
        &UiEvent::PointerDown {
            x: thumb.x + thumb.w * 0.5,
            y: thumb.y + 6.0,
            button: MouseButton::Left,
        },
        &layout,
        &cfg,
        &mut state,
    ));
    assert!(state.scrollbar_dragging);
    assert!(ScrollArea::handle_event(
        &UiEvent::PointerMove {
            x: thumb.x + thumb.w * 0.5,
            y: thumb.y + 66.0,
        },
        &layout,
        &cfg,
        &mut state,
    ));
    assert!(state.offset() > 250.0);
    assert!(ScrollArea::handle_event(
        &UiEvent::PointerUp {
            x: thumb.x + thumb.w * 0.5,
            y: thumb.y + 66.0,
            button: MouseButton::Left,
        },
        &layout,
        &cfg,
        &mut state,
    ));
    assert!(!state.scrollbar_dragging);
}

#[test]
fn hud_reactor_compact_mobile_fits_hero_value_without_ellipsis() {
    let theme = Theme::jarvis_overdrive();
    let mut text = vellum_text::TextEngine::new(vellum_text::FontConfig::default());
    let mut atlas = vellum_render::TextureAtlas::new(1024, 1024);

    for dim in [180.0_f32, 200.0, 220.0, 250.0] {
        let mut dl = vellum_render::DrawList::new(390.0, 844.0, 1.0);
        let rect = Rect::new(20.0, 20.0, dim, dim);
        draw_hud_reactor(
            &mut dl,
            &mut text,
            &mut atlas,
            &theme,
            rect,
            &[],
            &HudReactorConfig {
                center_title: "",
                center_value: "250/250",
                center_sub: "",
                time_secs: 0.0,
                animate: false,
                show_radar_sweep: false,
                ..Default::default()
            },
        );

        let core_r = (dim * 0.5 - 6.0) * 0.44;
        let max_core_w = (core_r * 1.88).max(60.0);
        let cx = rect.x + rect.w * 0.5;
        let glyph_count = dl.tex_cmds.len();
        assert_eq!(
            glyph_count, 7,
            "compact {dim}px reactor must render all 7 glyphs of \"250/250\" without ellipsis truncation (got {glyph_count})"
        );
        for cmd in &dl.tex_cmds {
            let left = cmd.rect[0];
            let right = cmd.rect[0] + cmd.rect[2];
            assert!(
                left >= cx - max_core_w * 0.5 - 1.5 && right <= cx + max_core_w * 0.5 + 1.5,
                "compact {dim}px reactor glyph [{left:.1}, {right:.1}] escaped core width {max_core_w:.1} around cx={cx:.1}"
            );
        }
    }

    // Extreme overflow still falls back to ellipsis cleanly at the 11.5pt floor.
    let base_st = vellum_text::TextStyle::mono_bold(18.0, theme.palette.ink_strong);
    let (disp, fitted) = fit_hud_single_line(
        &mut text,
        "VERY-LONG-UNFITTABLE-HERO-READOUT-STRING",
        base_st,
        72.0,
        11.5,
    );
    assert!(disp.ends_with('…'));
    assert!((fitted.size - 11.5).abs() < 0.05);
}

#[test]
fn mobile_hud_widgets_wrap_flow_sort_and_opaque_drawer_zero_bleed_through() {
    let theme = Theme::jarvis_overdrive();

    // 1. Compact phone viewports (360x800 and 390x844): chip strip wrapping, sort chevrons,
    //    measured wrapped text flow, and zero-overlap / in-bounds verification.
    for (w, h) in [(360u32, 800u32), (390, 844)] {
        let mut harness = HeadlessHarness::with_theme(w, h, theme.clone());
        let vp = Rect::new(0.0, 0.0, w as f32, h as f32);
        let pad = 12.0;
        let inner_w = w as f32 - pad * 2.0;

        let mut chip_rects: Vec<(String, Rect)> = Vec::new();
        let mut section_rects: Vec<(&str, Rect)> = Vec::new();
        let mut sort_tex_before = 0usize;
        let mut sort_tex_after = 0usize;

        let frame = harness.render_frame(|f| {
            let dl = &mut *f.draw;
            let text = &mut *f.text;
            let atlas = &mut *f.atlas;
            let icons = &*f.icons;
            let th = &*f.theme;

            // Wrapping 9-item filter strip on narrow phone width
            let labels = [
                "ALL", "CORE", "NET", "AUDIO", "SHADERS", "LAYOUT", "TEXT", "WIDGETS", "MOBILE",
            ];
            let items: Vec<HudChipItem<'_>> = labels
                .iter()
                .enumerate()
                .map(|(i, &lbl)| {
                    let item = HudChipItem::new(lbl, i == 0);
                    if i == 0 {
                        item.with_sort_direction(SortDirection::Descending)
                    } else {
                        item
                    }
                })
                .collect();
            let chip_lay = draw_hud_chip_strip(
                dl,
                text,
                atlas,
                icons,
                th,
                Point::new(pad, 16.0),
                inner_w,
                &items,
                &HudChipStripConfig::default(),
            );
            assert_eq!(
                chip_lay.rects.len(),
                labels.len(),
                "chip strip must never drop items on {w}x{h}"
            );
            assert!(
                chip_lay.line_count >= 2,
                "9 chips on {w}px viewport should wrap onto multiple lines"
            );
            for (lbl, r) in labels.iter().zip(chip_lay.rects.iter()) {
                chip_rects.push(((*lbl).to_string(), *r));
            }
            let chip_band = Rect::new(pad, 16.0, inner_w, chip_lay.total_height);
            section_rects.push(("chip_strip", chip_band));

            // Vector sort indicators (CoreIcon::ChevronUp / ChevronDown) — never tofu triangles
            let sort_y = chip_band.bottom() + 12.0;
            sort_tex_before = dl.tex_cmds.len();
            draw_hud_sort_indicator(
                dl,
                atlas,
                icons,
                Rect::new(pad, sort_y, 14.0, 14.0),
                SortDirection::Ascending,
                th.palette.warning,
            );
            draw_hud_sort_indicator(
                dl,
                atlas,
                icons,
                Rect::new(pad + 20.0, sort_y, 14.0, 14.0),
                SortDirection::Descending,
                th.palette.primary_soft,
            );
            sort_tex_after = dl.tex_cmds.len();
            section_rects.push(("sort_row", Rect::new(pad, sort_y, inner_w, 16.0)));

            // Measured wrapped text flow inside narrow panel — long prose + unbroken URL
            let text_y = sort_y + 24.0;
            let body_st = vellum_text::TextStyle::sans(12.0, th.palette.ink);
            let after_prose = draw_hud_wrapped_text(
                dl,
                text,
                atlas,
                "Measured wrapped text flow prevents long mobile inspector copy from colliding with following metrics and dividers even on narrow 360px phone screens.",
                pad,
                text_y,
                inner_w,
                body_st,
                10.0,
            );
            assert!(
                after_prose > text_y + body_st.effective_line_height() * 2.0,
                "long prose on {w}px width must advance y across multiple lines"
            );
            section_rects.push(("wrapped_prose", Rect::new(pad, text_y, inner_w, after_prose - text_y - 10.0)));

            let after_empty = draw_hud_wrapped_text(
                dl,
                text,
                atlas,
                "",
                pad,
                after_prose,
                inner_w,
                body_st,
                10.0,
            );
            assert_eq!(after_empty, after_prose, "empty wrapped text must leave y unchanged");

            // Compact 200px orbital reactor below text section
            let reactor_r = Rect::new((w as f32 - 200.0) * 0.5, after_prose, 200.0, 200.0);
            draw_hud_reactor(
                dl,
                text,
                atlas,
                th,
                reactor_r,
                &[],
                &HudReactorConfig {
                    center_title: "NODES",
                    center_value: "250/250",
                    center_sub: "ONLINE",
                    animate: false,
                    ..Default::default()
                },
            );
            section_rects.push(("compact_reactor", reactor_r));
        });

        assert_eq!(
            sort_tex_after - sort_tex_before,
            2,
            "draw_hud_sort_indicator must emit 2 vector chevron quads"
        );
        assert_rects_in_bounds(
            &format!("mobile_{w}x{h}_chips"),
            &chip_rects,
            vp,
            DEFAULT_LAYOUT_TOLERANCE,
        );
        assert_no_rect_overlaps(
            &format!("mobile_{w}x{h}_chips"),
            &chip_rects,
            DEFAULT_LAYOUT_TOLERANCE,
        );
        assert_rects_in_bounds(
            &format!("mobile_{w}x{h}_sections"),
            &section_rects,
            vp,
            DEFAULT_LAYOUT_TOLERANCE,
        );
        assert_no_rect_overlaps(
            &format!("mobile_{w}x{h}_sections"),
            &section_rects,
            DEFAULT_LAYOUT_TOLERANCE,
        );
        assert!(frame.non_background_pixel_count(theme.palette.canvas, 4) > 5_000);
    }

    // 2. Opaque HUD drawer GPU proof: bright white (#FFFFFF) bar drawn directly underneath the
    //    drawer must produce ZERO linear-sRGB ghost bleed-through inside the drawer interior!
    let mut harness = HeadlessHarness::with_theme(390, 844, theme.clone());
    let drawer_rect = Rect::new(16.0, 72.0, 358.0, 420.0);
    let mut drawer_layout = None;
    let mut drawer_shell_alpha = 0.0_f32;

    let frame = harness.render_frame(|f| {
        let dl = &mut *f.draw;
        let text = &mut *f.text;
        let atlas = &mut *f.atlas;
        let icons = &*f.icons;
        let th = &*f.theme;

        // Paint blinding pure white horizontal stripe across the entire drawer interior region.
        dl.rect(Rect::new(0.0, 220.0, 390.0, 80.0), Color::WHITE);

        let fx_before = dl.fx_cmds.len();
        let lay = draw_hud_drawer(
            dl,
            text,
            atlas,
            icons,
            th,
            Some(Rect::new(0.0, 0.0, 390.0, 844.0)),
            drawer_rect,
            &HudDrawerConfig {
                title: "LOCK // INSPECTOR",
                ..Default::default()
            },
        );
        // The first FX command emitted by draw_hud_drawer is the chamfered shell itself.
        drawer_shell_alpha = dl.fx_cmds[fx_before].color_a[3];
        drawer_layout = Some(lay);
    });

    assert_eq!(
        drawer_shell_alpha, 1.0,
        "draw_hud_drawer shell must enforce alpha = 1.0 to avoid linear-sRGB ghost bleed-through"
    );
    let lay = drawer_layout.expect("drawer layout");
    let close_r = lay.close_button.expect("close button hit rect");
    assert_rects_in_bounds(
        "drawer_parts",
        &[("close_btn", close_r), ("content", lay.content_rect)],
        drawer_rect,
        DEFAULT_LAYOUT_TOLERANCE,
    );
    assert_no_rect_overlaps(
        "drawer_parts",
        &[("close_btn", close_r), ("content", lay.content_rect)],
        DEFAULT_LAYOUT_TOLERANCE,
    );

    // Compare interior pixel directly OVER the pure-white stripe (y=260) against interior pixel
    // over dark canvas (y=360). With alpha = 1.0 they must be identical (zero ghost bleed!).
    let over_white = frame.pixel(195, 260);
    let over_dark = frame.pixel(195, 360);
    assert_eq!(
        over_white, over_dark,
        "opaque HUD drawer must show zero bleed-through over bright white content: over_white={over_white:?} vs over_dark={over_dark:?}"
    );

    // 3. TouchScrollRouter tap-vs-drag & fling verification on 390x844 mobile viewport.
    let mobile_scroll_cfg = ScrollAreaConfig::mobile_overlay();
    let mut mobile_scroll = ScrollAreaState::from_config(&mobile_scroll_cfg);
    ScrollArea::layout(
        Rect::new(0.0, 58.0, 390.0, 786.0),
        2200.0,
        &mobile_scroll_cfg,
        &mut mobile_scroll,
    );
    let mut touch = TouchScrollRouter::new();
    touch.handle_event(&UiEvent::TouchStart { id: 1, x: 195.0, y: 500.0 }, &mut mobile_scroll);
    touch.handle_event(&UiEvent::TouchMove { id: 1, x: 197.0, y: 497.0 }, &mut mobile_scroll);
    assert!(matches!(
        touch.handle_event(&UiEvent::TouchEnd { id: 1, x: 197.0, y: 497.0 }, &mut mobile_scroll),
        TouchTapResult::Tap { .. }
    ));
    assert_eq!(mobile_scroll.offset(), 0.0);

    touch.handle_event(&UiEvent::TouchStart { id: 2, x: 195.0, y: 520.0 }, &mut mobile_scroll);
    for i in 1..=6 {
        touch.handle_event(
            &UiEvent::TouchMove { id: 2, x: 195.0, y: 520.0 - i as f32 * 22.0 },
            &mut mobile_scroll,
        );
    }
    assert!(matches!(
        touch.handle_event(&UiEvent::TouchEnd { id: 2, x: 195.0, y: 388.0 }, &mut mobile_scroll),
        TouchTapResult::EndedDrag { .. }
    ));
    let before_step = mobile_scroll.offset();
    assert!(before_step > 120.0);
    for _ in 0..6 {
        mobile_scroll.step(1.0 / 60.0);
    }
    assert!(mobile_scroll.offset() > before_step + 15.0);
}
