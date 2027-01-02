//! Sector 06 (`06 // WIDGETS`): Theme-Driven HUD & Playful Widget Library, O(visible)
//! 100,000-Row `VirtualList` with Interactive Chamfered HUD Scrollbar + `SplitPane`, and 61
//! Pure-SDF `CoreIcon` Studio + `TextEngine` Hot-Path Telemetry.

use vellum::prelude::*;
use vellum::widgets::{grapheme_count, utf8_to_utf16_units};

use crate::layout::{
    draw_chip, draw_labeled_slider, draw_room_header, mono_style, readable_accent, readable_muted,
    subtle_border,
};
use crate::state::{HitId, HitTarget, ShowcaseWebApp, SliderDrag};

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
    let mut y = area.y + if mobile { 14.0 } else { 20.0 };

    y = draw_room_header(
        dl,
        text,
        atlas,
        theme,
        ox,
        y,
        max_w,
        "06",
        "HUD WIDGETS, 100K VIRTUALLIST & 61 SDF ICONS",
        "Every widget is drawn with zero hardcoded colors, grapheme-safe UTF-8/UTF-16 editing, O(visible) 100,000-row indexing with interactive chamfered HUD scrollbars, resizable split panes, and 2×2 supersampled SDF icons.",
        mobile,
    );

    let tab_bar = Rect::new(ox, y, max_w, 44.0);
    dl.chamfer_rect(
        tab_bar,
        8.0,
        theme.palette.card.with_alpha(0.88),
        1.0,
        theme.palette.primary.with_alpha(0.38),
        ChamferMask::DIAGONAL,
    );
    let mobile_tabs;
    let display_tabs: &[TabItem] = if mobile {
        mobile_tabs = vec![
            TabItem::new("hud", "HUD").with_icon(CoreIcon::Sparkles),
            TabItem::new("vlist", "100K LIST").with_icon(CoreIcon::List),
            TabItem::new("icons", "61 ICONS").with_icon(CoreIcon::Star),
        ];
        &mobile_tabs
    } else {
        &app.widget_tabs
    };
    let layout = layout_tabs(tab_bar, display_tabs, &app.widget_tab_state);
    if let Some(ind) = layout.indicator_rect {
        if app.widget_tab_indicator.value <= 0.01 {
            app.widget_tab_indicator.snap(ind.x);
        } else {
            app.widget_tab_indicator.set_target(ind.x);
        }
    }
    let ind_x = layout
        .indicator_rect
        .map(|_| app.widget_tab_indicator.value);
    app.widget_tab_layout = draw_tabs(
        dl,
        text,
        atlas,
        icons,
        theme,
        tab_bar,
        display_tabs,
        &app.widget_tab_state,
        ind_x,
    );
    y += 56.0;

    match app.widget_tab_state.active_index {
        0 => render_controls_tab(app, dl, text, atlas, icons, theme, ox, y, max_w, narrow, mobile) - area.y,
        1 => render_vlist_tab(app, dl, text, atlas, icons, theme, ox, y, max_w, narrow, mobile) - area.y,
        _ => render_icons_tab(app, dl, text, atlas, icons, theme, ox, y, max_w, narrow, mobile) - area.y,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_controls_tab(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    ox: f32,
    y: f32,
    max_w: f32,
    narrow: bool,
    mobile: bool,
) -> f32 {
    let gap = 16.0;
    let col_w = if narrow { max_w } else { (max_w - gap) * 0.5 };
    let left_h = if mobile { 484.0 } else { 464.0 };

    // Left: Playful Squash Buttons, Toggle, Checkboxes, Radios, Segmented, Overlays
    let left_card = Rect::new(ox, y, col_w, left_h);
    let title_l = format!("CONTROLS // PLAYFUL SQUASH & OVERLAYS · {} CLICKS", app.widget_clicks);
    let l_inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        left_card,
        &HudPanelConfig {
            title: &title_l,
            chamfer: 12.0,
            corner_mask: ChamferMask::TOP_LEFT | ChamferMask::BOTTOM_LEFT,
            left_anchor_bar: true,
            ..Default::default()
        },
    );

    let lx = l_inner.x;
    let lw = l_inner.w;
    let mut ly = l_inner.y;

    let btn_specs: [(&str, ButtonStyle, CoreIcon); 6] = [
        ("Primary", ButtonStyle::Primary, CoreIcon::Sparkles),
        ("Soft", ButtonStyle::Soft, CoreIcon::Sliders),
        ("Secondary", ButtonStyle::Secondary, CoreIcon::Layers),
        ("Success", ButtonStyle::Success, CoreIcon::Check),
        ("Danger", ButtonStyle::Danger, CoreIcon::Trash),
        ("Ghost", ButtonStyle::Ghost, CoreIcon::Settings),
    ];
    let bcols = if mobile { 2 } else { 3 };
    let bw = (lw - 8.0 * (bcols as f32 - 1.0)) / bcols as f32;
    for (i, (lbl, style, ic)) in btn_specs.into_iter().enumerate() {
        let r = Rect::new(
            lx + (i % bcols) as f32 * (bw + 8.0),
            ly + (i / bcols) as f32 * 44.0,
            bw,
            36.0,
        );
        let hovered = app.hovered_hit == Some(HitId::WidgetButton(i));
        let pressed = app.pointer_down && hovered;
        let (hover_t, press_t, recoil) =
            app.anim_bank
                .animate_hover_press_squash_u64("wbtn", i as u64, hovered, pressed);
        let glint_t = if hovered && !theme.reduced_motion {
            (app.elapsed_secs as f32 * 0.85 + i as f32 * 0.17) % 1.0
        } else {
            0.0
        };
        let motion = ButtonMotion {
            hover_t,
            press_t,
            recoil,
            glint_t,
            jitter_x: 0.0,
        };
        let st = ButtonState::new()
            .with_hovered(hovered)
            .with_pressed(pressed)
            .with_icon_leading(ic);
        draw_button_playful(dl, text, atlas, icons, theme, r, lbl, style, &st, motion);
        app.hits.push(HitTarget {
            rect: r,
            id: HitId::WidgetButton(i),
            cursor: CursorKind::Pointer,
        });
    }
    ly += 6_usize.div_ceil(bcols) as f32 * 44.0 + 12.0;

    let tog_r = Rect::new(lx, ly, 46.0, 26.0);
    draw_toggle(
        dl,
        theme,
        tog_r,
        &app.widget_toggle,
        app.hovered_hit == Some(HitId::WidgetToggle),
        false,
    );
    text.draw(
        dl,
        atlas,
        if app.widget_toggle.on {
            "SPRING TOGGLE · ON"
        } else {
            "SPRING TOGGLE · OFF"
        },
        tog_r.x + 56.0,
        ly + 4.0,
        None,
        TextStyle::sans_bold(11.5, theme.palette.ink_strong).with_letter_spacing(0.6),
    );
    app.hits.push(HitTarget {
        rect: Rect::new(lx, ly, 220.0, 28.0),
        id: HitId::WidgetToggle,
        cursor: CursorKind::Pointer,
    });
    ly += 38.0;

    let half_w = (lw - 12.0) * 0.5;
    let ck_a = Rect::new(lx, ly, half_w, 26.0);
    draw_checkbox(
        dl,
        text,
        atlas,
        icons,
        theme,
        ck_a,
        "2×2 SDF Antialiasing",
        app.widget_check_a == CheckboxState::Checked,
        app.widget_check_a == CheckboxState::Indeterminate,
        app.hovered_hit == Some(HitId::WidgetCheckA),
        false,
        false,
    );
    app.hits.push(HitTarget {
        rect: ck_a,
        id: HitId::WidgetCheckA,
        cursor: CursorKind::Pointer,
    });

    let ck_b = Rect::new(lx + half_w + 12.0, ly, half_w, 26.0);
    draw_checkbox(
        dl,
        text,
        atlas,
        icons,
        theme,
        ck_b,
        "Tri-State (click)",
        app.widget_check_b == CheckboxState::Checked,
        app.widget_check_b == CheckboxState::Indeterminate,
        app.hovered_hit == Some(HitId::WidgetCheckB),
        false,
        false,
    );
    app.hits.push(HitTarget {
        rect: ck_b,
        id: HitId::WidgetCheckB,
        cursor: CursorKind::Pointer,
    });
    ly += 38.0;

    let rw = (lw - 16.0) / 3.0;
    for (i, lbl) in ["Vulkan", "Metal", "WebGPU"].into_iter().enumerate() {
        let r = Rect::new(lx + i as f32 * (rw + 8.0), ly, rw, 26.0);
        draw_radio(
            dl,
            text,
            atlas,
            theme,
            r,
            lbl,
            app.widget_radio == i,
            app.hovered_hit == Some(HitId::WidgetRadio(i)),
            false,
            false,
        );
        app.hits.push(HitTarget {
            rect: r,
            id: HitId::WidgetRadio(i),
            cursor: CursorKind::Pointer,
        });
    }
    ly += 38.0;

    let seg_r = Rect::new(lx, ly, lw, 34.0);
    draw_segmented_liquid(
        dl,
        text,
        atlas,
        theme,
        seg_r,
        &["60 Hz", "144 Hz", "480 Hz"],
        app.widget_segment_anim.value,
        app.widget_segment_anim.velocity,
    );
    let sw3 = seg_r.w / 3.0;
    for i in 0..3 {
        app.hits.push(HitTarget {
            rect: Rect::new(seg_r.x + i as f32 * sw3, seg_r.y, sw3, seg_r.h),
            id: HitId::WidgetSegment(i),
            cursor: CursorKind::Pointer,
        });
    }
    ly += 48.0;

    // Overlay Triggers: AnimatedPresence Modal Dialog + Status Toast
    let obw = (lw - 10.0) * 0.5;
    draw_chip(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        Rect::new(lx, ly, obw, 36.0),
        "OPEN MODAL DIALOG",
        Some(CoreIcon::Maximize),
        true,
        HitId::WidgetOpenDialog,
        false,
    );
    draw_chip(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        Rect::new(lx + obw + 10.0, ly, obw, 36.0),
        "TRIGGER TOAST",
        Some(CoreIcon::Bell),
        false,
        HitId::WidgetFireToast,
        false,
    );

    // Right: TextInput, Dropdown, Slider -> HUD Meter + 270° FX2 + 360° FX9 + Avatars
    let rx = if narrow { ox } else { ox + col_w + gap };
    let ry = if narrow { left_card.y + left_card.h + 16.0 } else { y };
    let right_card = Rect::new(rx, ry, col_w, left_h);
    let r_inner = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        right_card,
        &HudPanelConfig {
            title: "INPUTS // TEXT, DROPDOWN, GAUGES & AVATARS",
            chamfer: 12.0,
            corner_mask: ChamferMask::TOP_RIGHT | ChamferMask::BOTTOM_RIGHT,
            right_anchor_bar: true,
            ..Default::default()
        },
    );

    let px = r_inner.x;
    let pw = r_inner.w;
    let mut py = r_inner.y;

    let inp_r = Rect::new(px, py, pw, 38.0);
    app.widget_input_rect = inp_r;
    let opts = TextInputDrawOptions::default();
    app.widget_input_hit = draw_text_input(dl, text, atlas, theme, inp_r, &mut app.widget_input, &opts);
    app.hits.push(HitTarget {
        rect: inp_r,
        id: HitId::WidgetSingleInput,
        cursor: CursorKind::Text,
    });
    py += 44.0;

    let u8_len = app.widget_input.value.len();
    let u16_len = utf8_to_utf16_units(&app.widget_input.value, u8_len);
    let g_count = grapheme_count(&app.widget_input.value);
    let meta = format!("UTF-8: {u8_len} B · UTF-16: {u16_len} · Graphemes: {g_count} · Highlight span active");
    text.draw(
        dl,
        atlas,
        &meta,
        px,
        py,
        Some(pw),
        mono_style(10.5, 400, readable_muted(theme, theme.palette.card)),
    );
    py += 24.0;

    let dd_r = Rect::new(px, py, pw, 36.0);
    app.widget_dropdown_trigger = dd_r;
    draw_dropdown_trigger(
        dl,
        text,
        atlas,
        icons,
        theme,
        dd_r,
        &app.widget_dropdown_opts,
        &app.widget_dropdown_state,
        "Select GPU Pipeline…",
        false,
    );
    app.hits.push(HitTarget {
        rect: dd_r,
        id: HitId::WidgetDropdownTrigger,
        cursor: CursorKind::Pointer,
    });
    py += 48.0;

    let gauge_sz = if mobile { 74.0 } else { 90.0 };
    let ring_gap = 10.0;
    let pair_w = gauge_sz * 2.0 + ring_gap;
    let left_sl_w = (pw - pair_w - 14.0).max(120.0);
    let pct_01 = app.widget_slider_state.value / 100.0;
    let sl_r = draw_labeled_slider(
        dl,
        text,
        atlas,
        theme,
        Rect::new(px, py, left_sl_w, 42.0),
        "Slider -> HUD Meter + Rings",
        &format!("{:.0}%", app.widget_slider_state.value),
        app.widget_slider_state.value,
        0.0,
        100.0,
        app.active_slider.map(|(k, _)| k) == Some(SliderDrag::WidgetSlider),
    );
    app.hits.push(HitTarget {
        rect: sl_r.inset_xy(-4.0, -4.0),
        id: HitId::RegisterSlot(111),
        cursor: CursorKind::Pointer,
    });

    // Live 45° slanted HUD meter coupled to the slider!
    draw_hud_meter(
        dl,
        Rect::new(px, py + 56.0, left_sl_w, 14.0),
        pct_01,
        &HudMeterConfig::from_theme(theme),
    );
    text.draw(
        dl,
        atlas,
        "45° CHAMFERED HUD METER (FX MODE 12)",
        px,
        py + 75.0,
        Some(left_sl_w),
        mono_style(9.2, 600, readable_muted(theme, theme.palette.card)),
    );

    let g_rect = Rect::new(px + left_sl_w + 14.0, py, gauge_sz, gauge_sz);
    let g_cfg = RadialGaugeConfig {
        thickness: 8.0,
        value_font_size: if mobile { 15.0 } else { 18.0 },
        subtitle_font_size: 8.2,
        ..RadialGaugeConfig::default()
    };
    draw_radial_gauge_with_config(dl, text, atlas, theme, g_rect, pct_01, "270° FX2", &g_cfg);

    let ring_rect = Rect::new(g_rect.right() + ring_gap, py, gauge_sz, gauge_sz);
    let r_cfg = ProgressRingConfig::default()
        .with_thickness(7.5)
        .with_handle_radius(5.0);
    draw_progress_ring_with_config(dl, theme, ring_rect, pct_01, &r_cfg);
    let r_pct = format!("{:.0}%", app.widget_slider_state.value);
    let r_s = TextStyle::sans_bold(if mobile { 14.0 } else { 16.5 }, theme.palette.ink_strong);
    let (rw, rh) = text.measure(&r_pct, r_s, None);
    text.draw(
        dl,
        atlas,
        &r_pct,
        ring_rect.center().x - rw * 0.5,
        ring_rect.center().y - rh * 0.5 - 7.0,
        None,
        r_s,
    );
    let r_sub = mono_style(8.0, 600, readable_muted(theme, theme.palette.card));
    let (rsw, _) = text.measure("360° FX9", r_sub, None);
    text.draw(
        dl,
        atlas,
        "360° FX9",
        ring_rect.center().x - rsw * 0.5,
        ring_rect.center().y + 9.0,
        None,
        r_sub,
    );
    py += 116.0;

    text.draw(
        dl,
        atlas,
        "EXTERNAL TEXTURE AVATARS, PRESENCE RINGS & DEVICE ICONS",
        px,
        py,
        Some(pw),
        mono_style(10.0, 600, readable_muted(theme, theme.palette.card)),
    );
    py += 22.0;
    let av_keys = ["showcase_avatar_0", "showcase_avatar_1", "showcase_avatar_2"];
    let stack_w =
        draw_avatar_stack(dl, atlas, theme, &av_keys, 3, px, py, 36.0, 2.5, Some(theme.palette.card));
    let ring_r = Rect::new(px + stack_w + 22.0, py - 2.0, 40.0, 40.0);
    let ring_cfg = AvatarRingConfig {
        presence: Some(AvatarPresence::Online),
        cutout_bg: Some(theme.palette.card),
        ..AvatarRingConfig::default()
    };
    draw_avatar_with_devices(
        dl,
        atlas,
        theme,
        Some("showcase_avatar_0"),
        ring_r,
        &ring_cfg,
        &[
            (DeviceKind::Desktop, AvatarPresence::Online),
            (DeviceKind::Mobile, AvatarPresence::Idle),
        ],
    );

    // System States & Command Palette showcase row (full width beneath left/right control cards)
    let states_y = left_card.bottom().max(right_card.bottom()) + 16.0;
    let states_h = if narrow { 430.0 } else { 228.0 };
    let states_panel = Rect::new(ox, states_y, max_w, states_h);
    let s_in = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        states_panel,
        &HudPanelConfig {
            title: "SYSTEM STATES // EMPTY, ERROR, SKELETON, FRESHNESS & CTRL+K PALETTE",
            chamfer: 12.0,
            corner_mask: ChamferMask::DIAGONAL,
            left_anchor_bar: true,
            ..Default::default()
        },
    );
    draw_hud_spotlight(dl, theme, states_panel, 12.0, app.pointer);

    let scols = if narrow { 1usize } else { 3usize };
    let sgap = 12.0;
    let sw = (s_in.w - sgap * (scols as f32 - 1.0)) / scols as f32;
    let sh = if narrow { 116.0 } else { s_in.h - 4.0 };

    // 1. Empty state card
    let r_empty = Rect::new(s_in.x, s_in.y, sw, sh);
    let cmd_btn = draw_empty_state(
        dl,
        text,
        atlas,
        icons,
        theme,
        r_empty,
        &EmptyStateConfig::new(
            CoreIcon::Search,
            "No Active Alerts",
            "All subsystems report nominal telemetry across 18 FX modes.",
        )
        .with_action("Open Ctrl+K Palette"),
        app.hovered_hit == Some(HitId::OpenCommandPalette),
    );
    if !cmd_btn.is_empty() {
        app.hits.push(HitTarget {
            rect: cmd_btn,
            id: HitId::OpenCommandPalette,
            cursor: CursorKind::Pointer,
        });
    }

    // 2. Structured Error recovery card
    let r_err = if narrow {
        Rect::new(s_in.x, r_empty.bottom() + sgap, sw, 134.0)
    } else {
        Rect::new(r_empty.right() + sgap, s_in.y, sw, sh)
    };
    let retry_lbl = if app.widgets_retry_count > 0 {
        "Retry Again"
    } else {
        "Retry Sync"
    };
    let retry_btn = draw_error_state(
        dl,
        text,
        atlas,
        icons,
        theme,
        r_err,
        &ErrorStateConfig::new("Telemetry Feed Paused", "Cached readings are aging behind cadence.")
            .with_code("ERR_FEED_STALE")
            .with_recovery(retry_lbl),
        app.hovered_hit == Some(HitId::RetryStateDemo),
    );
    if !retry_btn.is_empty() {
        app.hits.push(HitTarget {
            rect: retry_btn,
            id: HitId::RetryStateDemo,
            cursor: CursorKind::Pointer,
        });
    }

    // 3. Cadence-aware Freshness badges + loading skeleton
    let r_misc = if narrow {
        Rect::new(s_in.x, r_err.bottom() + sgap, sw, 128.0)
    } else {
        Rect::new(r_err.right() + sgap, s_in.y, sw, sh)
    };
    draw_panel(dl, theme, r_misc, Elevation::Z1Pane);
    let m_in = r_misc.inset(12.0);
    text.draw(
        dl,
        atlas,
        "FRESHNESS & SKELETON",
        m_in.x,
        m_in.y,
        None,
        style_overline(theme, Some(readable_accent(theme, theme.palette.primary_soft, theme.palette.pane))),
    );
    let b1 = draw_freshness_badge(
        dl,
        text,
        atlas,
        icons,
        theme,
        Point::new(m_in.x, m_in.y + 20.0),
        FreshnessState::Live,
        Some("0.4s"),
    );
    let b2 = draw_freshness_badge(
        dl,
        text,
        atlas,
        icons,
        theme,
        Point::new(b1.right() + 6.0, m_in.y + 20.0),
        FreshnessState::Aging,
        Some("2.8s"),
    );
    if b2.right() + 72.0 <= m_in.right() {
        let _ = draw_freshness_badge(
            dl,
            text,
            atlas,
            icons,
            theme,
            Point::new(b2.right() + 6.0, m_in.y + 20.0),
            FreshnessState::Stale,
            None,
        );
    } else {
        let _ = draw_freshness_badge(
            dl,
            text,
            atlas,
            icons,
            theme,
            Point::new(m_in.x, b1.bottom() + 6.0),
            FreshnessState::Stale,
            Some("9.1s"),
        );
    }
    let sk_y = if b2.right() + 72.0 <= m_in.right() {
        b1.bottom() + 18.0
    } else {
        b1.bottom() + 38.0
    };
    draw_skeleton_lines(
        dl,
        theme,
        Rect::new(m_in.x, sk_y, m_in.w, (m_in.bottom() - sk_y).max(24.0)),
        3,
        12.0,
        10.0,
        app.elapsed_secs as f32,
    );

    states_panel.y + states_panel.h + 28.0
}

#[allow(clippy::too_many_arguments)]
fn render_vlist_tab(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    ox: f32,
    y: f32,
    max_w: f32,
    narrow: bool,
    mobile: bool,
) -> f32 {
    let bar_h = if mobile { 150.0 } else { 114.0 };
    let bar = Rect::new(ox, y, max_w, bar_h);
    let bar_in = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        bar,
        &HudPanelConfig {
            title: "VIRTUALLIST // 100,000 ROWS · O(VISIBLE) + HUD SCROLLBAR",
            chamfer: 10.0,
            corner_mask: ChamferMask::DIAGONAL,
            left_anchor_bar: true,
            ..Default::default()
        },
    );

    let bx = bar_in.x;
    let bw = bar_in.w;
    let by = bar_in.y;

    let filter_w = if mobile { bw } else { (bw * 0.42).min(380.0) };
    let fr = Rect::new(bx, by, filter_w, 32.0);
    app.vlist_filter_rect = fr;
    let fopts = TextInputDrawOptions::default();
    app.vlist_filter_hit = draw_text_input(dl, text, atlas, theme, fr, &mut app.vlist_filter, &fopts);
    app.hits.push(HitTarget {
        rect: fr,
        id: HitId::VListFilterInput,
        cursor: CursorKind::Text,
    });

    let mode_x = if mobile { bx } else { bx + filter_w + 10.0 };
    let mode_y = if mobile { by + 38.0 } else { by };
    let mw = if mobile { (bw - 12.0) / 3.0 } else { 134.0 };
    draw_chip(
        app, dl, text, atlas, icons, theme, Rect::new(mode_x, mode_y, mw, 32.0),
        "UNIFORM O(1)", None, app.vlist_uniform_mode, HitId::VListModeUniform, false,
    );
    draw_chip(
        app, dl, text, atlas, icons, theme, Rect::new(mode_x + mw + 6.0, mode_y, mw + 10.0, 32.0),
        "VARIABLE O(LOG N)", None, !app.vlist_uniform_mode, HitId::VListModeVariable, false,
    );
    if !mobile {
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            Rect::new(mode_x + mw * 2.0 + 22.0, mode_y, 132.0, 32.0),
            if app.vlist_sticky_mode {
                "STICKY BOTTOM"
            } else {
                "TOP ANCHORED"
            },
            None,
            app.vlist_sticky_mode,
            HitId::VListStickyToggle,
            false,
        );
    }

    let row2_y = mode_y + 38.0;
    let jumps = [("TOP #1", 0usize), ("MID #50K", 49_999), ("END #100K", 99_999)];
    let mut jx = bx;
    for (lbl, target) in jumps {
        let jw = if mobile { (bw - 12.0) / 3.0 } else { 104.0 };
        draw_chip(
            app, dl, text, atlas, icons, theme, Rect::new(jx, row2_y, jw, 26.0),
            lbl, None, false, HitId::VListJump(target), false,
        );
        jx += jw + 6.0;
    }

    // Compute split-pane viewport ahead of telemetry readout so frame 1 shows exact visible range
    let split_y = y + bar_h + 14.0;
    let split_h = 440.0;
    let split_bounds = Rect::new(ox, split_y, max_w, split_h);
    app.vlist_split_rect = split_bounds;
    let (list_pane, insp_pane) = if narrow {
        (split_bounds, None)
    } else {
        let rects = SplitPane::layout(split_bounds, &app.vlist_split_cfg, &app.vlist_split_state);
        (rects.first, Some(rects.second))
    };
    let list_vp = list_pane.inset_xy(10.0, 10.0);
    app.vlist_viewport_rect = list_vp;

    let total_rows = app.vlist_state.len();
    let vis_range = app.vlist_state.visible_index_range(list_vp);
    let emitted = vis_range.len();
    if !mobile {
        let stat = format!(
            "EMITTED: {} / {} ROWS · RANGE [{}..{}) · {}",
            emitted,
            total_rows,
            vis_range.start,
            vis_range.end,
            if app.vlist_uniform_mode {
                "O(1)"
            } else {
                "O(LOG N)"
            }
        );
        let ss = mono_style(
            11.0,
            600,
            readable_accent(theme, theme.palette.success, theme.palette.card),
        );
        let (sw, _) = text.measure(&stat, ss, None);
        text.draw(dl, atlas, &stat, bx + bw - sw, row2_y + 5.0, None, ss);
    }

    if !narrow {
        let rects = SplitPane::layout(split_bounds, &app.vlist_split_cfg, &app.vlist_split_state);
        SplitPane::draw_divider(dl, theme, rects, &app.vlist_split_state);
    }

    dl.chamfer_rect(
        list_pane,
        10.0,
        theme.palette.card.with_alpha(0.90),
        1.0,
        theme.palette.primary.with_alpha(0.45),
        ChamferMask::TOP_LEFT | ChamferMask::BOTTOM_LEFT,
    );

    if total_rows == 0 {
        let c = list_vp.center();
        dl.core_icon(
            atlas,
            CoreIcon::Search,
            Rect::new(c.x - 18.0, c.y - 60.0, 36.0, 36.0),
            readable_muted(theme, theme.palette.card),
        );
        let msg = format!("NO ROWS MATCH \"{}\"", app.vlist_filter.value.trim());
        let ms = TextStyle::sans_bold(14.5, theme.palette.ink_strong).with_letter_spacing(0.8);
        let (mw, _) = text.measure(&msg, ms, None);
        text.draw(dl, atlas, &msg, c.x - mw * 0.5, c.y - 12.0, None, ms);
        let hint = "Try 'sdf', 'hud', '999', or clear the filter to restore all 100,000 rows.";
        let hs = TextStyle::sans(12.2, readable_muted(theme, theme.palette.card));
        let (hw, _) = text.measure_wrapped(hint, hs, list_vp.w - 48.0);
        text.draw_wrapped(
            dl,
            atlas,
            hint,
            c.x - hw.min(list_vp.w - 48.0) * 0.5,
            c.y + 12.0,
            list_vp.w - 48.0,
            hs,
        );
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            Rect::new(c.x - 74.0, c.y + 48.0, 148.0, 34.0),
            "CLEAR FILTER",
            Some(CoreIcon::Refresh),
            true,
            HitId::VListFilterClear,
            false,
        );
    } else {
        let categories = [
            ("sdf_rounded_box", "144 B", CoreIcon::Layers),
            ("tex_glyph_atlas", "80 B", CoreIcon::Edit),
            ("fx_chamfer_rect", "MODE 12", CoreIcon::Sun),
            ("fx_hud_grid", "MODE 13", CoreIcon::Grid),
            ("fx_radar_sweep", "MODE 15", CoreIcon::Sparkles),
            ("custom_wgsl_pass", "44 B", CoreIcon::Terminal),
            ("spatial_batch_run", "16 B", CoreIcon::Play),
            ("surface_recovery", "5S / 3", CoreIcon::Lock),
        ];

        let mut visible_hits: Vec<(usize, Rect)> = Vec::new();
        let selected = app.vlist_selected_row;
        let hovered = app.vlist_hovered_row;
        let filter_empty = app.vlist_filter.value.trim().is_empty();
        let filtered_ref = &app.vlist_filtered_indices;

        // Uses our newly upstreamed `draw_hud_virtual_list` with interactive 45° chamfered HUD scrollbar!
        draw_hud_virtual_list(dl, theme, list_vp, &mut app.vlist_state, |dl, row| {
            let src_idx = if filter_empty {
                row.index
            } else {
                filtered_ref.get(row.index).copied().unwrap_or(row.index)
            };
            let (cat, meta, ic) = categories[src_idx % categories.len()];
            let is_sel = selected == Some(row.index);
            let is_hov = hovered == Some(row.index);
            let row_r = Rect::new(row.rect.x, row.rect.y, (row.rect.w - 14.0).max(40.0), row.rect.h);
            let fill = if is_sel {
                theme.palette.card.lerp(theme.palette.primary, 0.24)
            } else if is_hov {
                theme.palette.card.lerp(theme.palette.primary, 0.12)
            } else if row.index % 2 == 0 {
                theme.palette.pane.with_alpha(0.85)
            } else {
                theme.palette.well.with_alpha(0.85)
            };
            dl.chamfer_rect(
                row_r,
                5.0,
                fill,
                if is_sel { 1.3 } else { 1.0 },
                if is_sel {
                    theme.palette.warning
                } else {
                    subtle_border(theme)
                },
                ChamferMask::DIAGONAL,
            );
            let ir = Rect::new(row_r.x + 10.0, row_r.y + (row_r.h - 15.0) * 0.5, 15.0, 15.0);
            dl.core_icon(
                atlas,
                ic,
                ir,
                if is_sel {
                    theme.palette.warning
                } else {
                    readable_muted(theme, fill)
                },
            );

            let idx_lbl = format!("#{:06}", src_idx + 1);
            text.draw(
                dl,
                atlas,
                &idx_lbl,
                row_r.x + 32.0,
                row_r.y + (row_r.h - 15.0) * 0.5,
                None,
                mono_style(11.5, 600, readable_accent(theme, theme.palette.warning, fill)),
            );
            text.draw(
                dl,
                atlas,
                cat,
                row_r.x + 102.0,
                row_r.y + (row_r.h - 16.0) * 0.5,
                Some((row_r.w - 180.0).max(40.0)),
                TextStyle::sans_medium(12.5, theme.palette.ink_strong),
            );
            let ms = mono_style(10.5, 600, readable_muted(theme, fill));
            let (mw, _) = text.measure(meta, ms, None);
            text.draw(
                dl,
                atlas,
                meta,
                row_r.right() - 12.0 - mw,
                row_r.y + (row_r.h - 14.0) * 0.5,
                None,
                ms,
            );

            let clipped = row_r.intersect(list_vp);
            if !clipped.is_empty() {
                visible_hits.push((row.index, clipped));
            }
        });

        for (idx, r) in visible_hits {
            app.hits.push(HitTarget {
                rect: r,
                id: HitId::VListRow(idx),
                cursor: CursorKind::Pointer,
            });
        }
    }

    if let Some(insp) = insp_pane {
        let i_in = draw_hud_panel(
            dl,
            text,
            atlas,
            theme,
            insp,
            &HudPanelConfig {
                title: "SPLITPANE // INSPECTOR",
                chamfer: 10.0,
                corner_mask: ChamferMask::TOP_RIGHT | ChamferMask::BOTTOM_RIGHT,
                right_anchor_bar: true,
                ..Default::default()
            },
        );
        let ix = i_in.x;
        let iw = i_in.w;
        let mut iy = i_in.y;

        text.draw_wrapped(
            dl,
            atlas,
            "Drag the vertical divider to resize live. Drag the chamfered HUD scrollbar thumb or scroll with the wheel.",
            ix,
            iy,
            iw,
            TextStyle::sans(12.0, readable_muted(theme, theme.palette.card)),
        );
        iy += 54.0;

        let well = Rect::new(ix, iy, iw, 178.0);
        dl.chamfer_rect(
            well,
            7.0,
            theme.palette.well.with_alpha(0.92),
            1.0,
            theme.palette.primary.with_alpha(0.32),
            ChamferMask::DIAGONAL,
        );
        let sel_idx = app.vlist_selected_row.map(|r| app.vlist_source_row(r));
        let mut wy = well.y + 12.0;
        let acc = readable_accent(theme, theme.palette.warning, theme.palette.well);
        let mut_c = readable_muted(theme, theme.palette.well);

        let info_lines: [(&str, String); 6] = [
            (
                "SELECTED ROW",
                sel_idx
                    .map(|i| format!("#{:06}", i + 1))
                    .unwrap_or_else(|| "NONE".into()),
            ),
            ("DATASET SIZE", format!("{} rows", app.vlist_state.len())),
            ("EMITTED NOW", format!("{} GPU rows", emitted)),
            (
                "INDEX MODE",
                if app.vlist_uniform_mode {
                    "Uniform O(1)".into()
                } else {
                    "Variable O(log N)".into()
                },
            ),
            (
                "SPLIT RATIO",
                format!(
                    "{:.0}% / {:.0}%",
                    app.vlist_split_state.ratio * 100.0,
                    (1.0 - app.vlist_split_state.ratio) * 100.0
                ),
            ),
            ("SCROLL OFFSET", format!("{:.0} px", app.vlist_state.scroll.offset)),
        ];
        for (k, v) in info_lines {
            text.draw(
                dl,
                atlas,
                k,
                well.x + 12.0,
                wy,
                None,
                TextStyle::sans_bold(10.0, mut_c).with_letter_spacing(0.7),
            );
            let vs = mono_style(11.0, 600, acc);
            let (vw, _) = text.measure(&v, vs, None);
            text.draw(dl, atlas, &v, well.right() - 12.0 - vw, wy, None, vs);
            wy += 25.0;
        }
    }

    split_bounds.y + split_bounds.h + 28.0
}

#[allow(clippy::too_many_arguments)]
fn render_icons_tab(
    app: &mut ShowcaseWebApp,
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    ox: f32,
    y: f32,
    max_w: f32,
    narrow: bool,
    mobile: bool,
) -> f32 {
    let gap = 16.0;
    let left_w = if narrow { max_w } else { (max_w - gap) * 0.64 };
    let right_w = if narrow { max_w } else { max_w - gap - left_w };

    let filter_r = Rect::new(ox, y, left_w, 36.0);
    app.icon_filter_rect = filter_r;
    let opts = TextInputDrawOptions::default();
    app.icon_filter_hit = draw_text_input(dl, text, atlas, theme, filter_r, &mut app.icon_filter, &opts);
    app.hits.push(HitTarget {
        rect: filter_r,
        id: HitId::IconFilterInput,
        cursor: CursorKind::Text,
    });

    let q = app.icon_filter.value.trim().to_ascii_lowercase();
    let matches: Vec<(usize, CoreIcon, String)> = CoreIcon::ALL
        .iter()
        .enumerate()
        .filter_map(|(i, &ic)| {
            let name = format!("{ic:?}");
            if q.is_empty() || name.to_ascii_lowercase().contains(&q) {
                Some((i, ic, name))
            } else {
                None
            }
        })
        .collect();

    let grid_y = y + 48.0;
    let cols = if mobile { 4 } else if narrow { 7 } else { 9 };
    let cell_gap = 6.0;
    let cell_sz = ((left_w - 28.0 - cell_gap * (cols as f32 - 1.0)) / cols as f32).clamp(44.0, 68.0);
    let rows = matches.len().max(1).div_ceil(cols).max(3);
    let grid_h = (rows as f32 * (cell_sz + cell_gap) + 56.0).max(290.0);

    let grid_card = Rect::new(ox, grid_y, left_w, grid_h);
    let g_in = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        grid_card,
        &HudPanelConfig {
            title: "SDF GLYPHS // 61 VECTOR COREICONS (2×2 SUPERSAMPLED)",
            chamfer: 10.0,
            corner_mask: ChamferMask::TOP_LEFT | ChamferMask::BOTTOM_LEFT,
            left_anchor_bar: true,
            ..Default::default()
        },
    );

    if matches.is_empty() {
        let c = g_in.center();
        let msg = format!("NO COREICON MATCHES \"{}\"", app.icon_filter.value.trim());
        let ms = TextStyle::sans_bold(14.0, theme.palette.ink_strong).with_letter_spacing(0.7);
        let (mw, _) = text.measure(&msg, ms, None);
        text.draw(dl, atlas, &msg, c.x - mw * 0.5, c.y - 24.0, None, ms);
        draw_chip(
            app,
            dl,
            text,
            atlas,
            icons,
            theme,
            Rect::new(c.x - 68.0, c.y + 8.0, 136.0, 32.0),
            "SHOW ALL 61",
            Some(CoreIcon::Refresh),
            true,
            HitId::IconFilterClear,
            false,
        );
    } else {
        for (slot, (orig_idx, ic, _)) in matches.iter().enumerate() {
            let r = Rect::new(
                g_in.x + (slot % cols) as f32 * (cell_sz + cell_gap),
                g_in.y + (slot / cols) as f32 * (cell_sz + cell_gap),
                cell_sz,
                cell_sz,
            );
            let sel = app.selected_icon_idx == *orig_idx;
            let hov = app.hovered_hit == Some(HitId::IconCell(*orig_idx));
            let fill = if sel {
                theme.palette.card.lerp(theme.palette.warning, 0.25)
            } else if hov {
                theme.palette.card.lerp(theme.palette.primary, 0.16)
            } else {
                theme.palette.well
            };
            let fg = if sel {
                theme.palette.warning
            } else {
                theme.palette.ink_strong
            };
            dl.chamfer_rect(
                r,
                5.0,
                fill,
                if sel { 1.4 } else { 1.0 },
                if sel {
                    theme.palette.warning
                } else if hov {
                    theme.palette.primary_soft
                } else {
                    subtle_border(theme)
                },
                ChamferMask::DIAGONAL,
            );
            let icon_side = 22.0;
            dl.core_icon(
                atlas,
                *ic,
                Rect::new(
                    r.center().x - icon_side * 0.5,
                    r.center().y - icon_side * 0.5,
                    icon_side,
                    icon_side,
                ),
                fg,
            );
            app.hits.push(HitTarget {
                rect: r,
                id: HitId::IconCell(*orig_idx),
                cursor: CursorKind::Pointer,
            });
        }
    }

    let rx = if narrow { ox } else { ox + left_w + gap };
    let ry = if narrow { grid_card.y + grid_card.h + 16.0 } else { y };
    let insp_h = 446.0;
    let insp = Rect::new(rx, ry, right_w, insp_h);
    let i_in = draw_hud_panel(
        dl,
        text,
        atlas,
        theme,
        insp,
        &HudPanelConfig {
            title: "MAGNIFIER // 4× SDF & TEXTENGINE",
            chamfer: 10.0,
            corner_mask: ChamferMask::TOP_RIGHT | ChamferMask::BOTTOM_RIGHT,
            right_anchor_bar: true,
            ..Default::default()
        },
    );

    let ix = i_in.x;
    let iw = i_in.w;
    let mut iy = i_in.y;

    let sel_ic = CoreIcon::ALL[app.selected_icon_idx.min(CoreIcon::ALL.len() - 1)];
    let enum_name = format!("CoreIcon::{sel_ic:?}");
    text.draw(
        dl,
        atlas,
        &enum_name,
        ix,
        iy,
        Some(iw),
        mono_style(13.5, 600, readable_accent(theme, theme.palette.warning, theme.palette.card)),
    );
    iy += 24.0;

    let mag_well = Rect::new(ix, iy, iw, 144.0);
    dl.chamfer_rect(
        mag_well,
        8.0,
        theme.palette.well.with_alpha(0.92),
        1.0,
        theme.palette.primary.with_alpha(0.35),
        ChamferMask::DIAGONAL,
    );
    draw_hud_brackets(
        dl,
        mag_well.inset(5.0),
        12.0,
        1.4,
        theme.palette.primary_soft,
        Some(theme.palette.warning),
    );
    dl.core_icon(
        atlas,
        sel_ic,
        Rect::new(mag_well.center().x - 46.0, mag_well.center().y - 46.0, 92.0, 92.0),
        readable_accent(theme, theme.palette.primary_soft, theme.palette.well),
    );
    iy += 154.0;

    draw_chip(
        app,
        dl,
        text,
        atlas,
        icons,
        theme,
        Rect::new(ix, iy, iw, 34.0),
        &format!("COPY {}", enum_name.to_uppercase()),
        Some(CoreIcon::Copy),
        false,
        HitId::CopyIconEnum,
        false,
    );
    iy += 46.0;

    text.draw(
        dl,
        atlas,
        "TEXTENGINE HOT-PATH TELEMETRY",
        ix,
        iy,
        None,
        mono_style(10.5, 600, readable_muted(theme, theme.palette.card)),
    );
    iy += 20.0;
    let ts = app.last_text_stats;
    let mut_c = readable_muted(theme, theme.palette.card);
    let ok_c = readable_accent(theme, theme.palette.success, theme.palette.card);
    let trows: [(&str, String); 5] = [
        ("shaped_cache hits", format!("{} hits", ts.shape_hits)),
        ("glyph_cache hits", format!("{} hits", ts.glyph_hits)),
        ("Pre-raster culled", format!("{} skipped", ts.culled_draws)),
        ("Hot-path clones", "0 Vec/String clones".into()),
        ("Optical alpha lift", "pow(sample.a, 0.80)".into()),
    ];
    for (k, v) in trows {
        text.draw(dl, atlas, k, ix, iy, None, TextStyle::sans(11.8, mut_c));
        let vs = mono_style(11.0, 600, ok_c);
        let (vw, _) = text.measure(&v, vs, None);
        text.draw(dl, atlas, &v, ix + iw - vw, iy, None, vs);
        iy += 22.0;
    }

    let bottom = (grid_card.y + grid_card.h).max(insp.y + insp.h);
    bottom + 28.0
}
