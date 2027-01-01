use std::f32::consts::FRAC_PI_2;

use vellum_core::{Color, MouseButton, Point, Rect, UiEvent};
use vellum_render::CoreIcon;
use vellum_test::HeadlessHarness;
use vellum_theme::Theme;
use vellum_widgets::{
    ChamferMask, HudMeterConfig, HudPanelConfig, HudReactorConfig, RadarBlip, ScrollArea,
    ScrollAreaConfig, ScrollAreaState, draw_hud_badge, draw_hud_brackets, draw_hud_meter,
    draw_hud_panel, draw_hud_reactor, draw_hud_scrollbar, draw_hud_top_rail, measure_hud_badge,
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
