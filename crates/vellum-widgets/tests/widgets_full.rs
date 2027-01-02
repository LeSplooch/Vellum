use std::fs;
use std::path::Path;

use vellum_core::{
    Edges, Key, Modifiers, MouseButton, NamedKey, Point, Rect, Size, UiEvent,
};
use vellum_render::{CoreIcon, DrawList, DrawOpKind, IconRegistry, Renderer, TextureAtlas};
use vellum_text::{FontConfig, FontFaceBytes, FontSlot, TextEngine};
use vellum_theme::{Elevation, Theme};
use vellum_widgets::{
    BADGE_MIN_HEIGHT, BADGE_MIN_WIDTH, ButtonState, ButtonStyle, CONTEXT_MENU_VIEWPORT_MARGIN,
    CONTEXT_MENU_WIDTH, ColorPickerConfig, ColorPickerDrag, ColorPickerState, ComposerAction,
    ComposerPillConfig, ContextMenuItem, DialogAction, DialogConfig, DropdownOption, DropdownState,
    HudButtonConfig, HudMeterConfig, HudPanelConfig, HudReactorConfig, InlineHighlightSpan,
    PopoverPlacement, ProgressRingConfig, RadarBlip, RadialGaugeConfig, ScrollAreaConfig,
    SeverityTone, TabBarState, TabItem, TextInputDrawOptions, TextInputState, TextInputStyle,
    Toast, ToastKind, VirtualListState, draw_badge, draw_badge_in_rect, draw_button,
    draw_button_anim, draw_checkbox, draw_color_picker, draw_composer_pill,
    draw_composer_pill_with_actions, draw_context_menu, draw_dialog, draw_dropdown_menu,
    draw_dropdown_trigger, draw_hud_accordion, draw_hud_anchor_grid, draw_hud_button,
    draw_hud_button_anim, draw_hud_callout, draw_hud_kbd, draw_hud_meter, draw_hud_panel,
    draw_hud_panel_begin, draw_hud_panel_end, draw_hud_reactor,
    draw_hud_top_rail, draw_hud_virtual_list, draw_panel, draw_popover, draw_progress_bar_labeled,
    draw_progress_ring, draw_progress_ring_with_config, draw_radial_gauge,
    draw_radial_gauge_with_config, draw_radio, draw_segmented, draw_segmented_animated, draw_tabs,
    draw_text_input, draw_text_input_multiline, draw_toast, draw_tooltip,
    handle_color_picker_event, handle_dropdown_event, handle_tabs_event, layout_dialog,
    layout_tabs, measure_badge, measure_composer_height, measure_text_input_height,
};

fn load_system_test_font() -> Vec<u8> {
    let candidates = [
        "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
        "C:\\Windows\\Fonts\\arial.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = fs::read(path)
            && !bytes.is_empty()
        {
            return bytes;
        }
    }
    panic!("no system TrueType font found for vellum-widgets full test suite");
}

fn test_text_engine() -> TextEngine {
    let font_bytes = load_system_test_font();
    let cfg = FontConfig::bundled_only().with_face(
        FontFaceBytes::from_vec(font_bytes)
            .with_slot(FontSlot::Sans)
            .with_slot(FontSlot::Mono),
    );
    TextEngine::new_bundled_only(cfg)
}

fn rgba_at(buf: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let idx = ((y * width + x) * 4) as usize;
    [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]
}

#[test]
fn badges_buttons_checkboxes_radios_segmented_progress_and_radial_gauge() {
    let mut text = test_text_engine();
    let mut atlas = TextureAtlas::new(512, 512);
    let icons = IconRegistry::new();
    let theme = Theme::velvet_dark();
    let mut dl = DrawList::new(800.0, 600.0, 1.0);

    // 1. Badges: min 18x16, pad_x = 6, custom accent & centered placement.
    let b_short = draw_badge(&mut dl, &mut text, &mut atlas, &theme, Point::new(10.0, 10.0), "3", None);
    assert!(b_short.w >= BADGE_MIN_WIDTH);
    assert!(b_short.h >= BADGE_MIN_HEIGHT);
    assert_eq!(b_short.origin(), Point::new(10.0, 10.0));

    let b_long = draw_badge(
        &mut dl,
        &mut text,
        &mut atlas,
        &theme,
        (40.0, 10.0),
        "99+ NEW",
        Some(theme.palette.danger),
    );
    let expected_sz = measure_badge(&mut text, &theme, "99+ NEW");
    assert!((b_long.w - expected_sz.width).abs() < 1e-3);
    assert!(b_long.w > b_short.w);

    let centered_b = draw_badge_in_rect(
        &mut dl,
        &mut text,
        &mut atlas,
        &theme,
        Rect::new(120.0, 10.0, 60.0, 32.0),
        "OK",
        Some(theme.palette.success),
    );
    assert!((centered_b.center().x - 150.0).abs() < 1e-2);
    assert!((centered_b.center().y - 26.0).abs() < 1e-2);

    // 2. Buttons: all 6 ButtonStyle variants + animated hover/press geometry & Velvet parity.
    let styles = [
        ButtonStyle::Primary,
        ButtonStyle::Soft,
        ButtonStyle::Secondary,
        ButtonStyle::Success,
        ButtonStyle::Danger,
        ButtonStyle::Ghost,
    ];
    for (i, style) in styles.iter().enumerate() {
        let r = Rect::new(16.0 + i as f32 * 124.0, 56.0, 114.0, 36.0);
        let st = ButtonState::new()
            .with_icon_leading(CoreIcon::Sparkles)
            .with_icon_trailing(CoreIcon::ChevronRight)
            .with_focused(i == 0);
        draw_button(&mut dl, &mut text, &mut atlas, &icons, &theme, r, "Action", *style, &st);
    }

    // Verify draw_button_anim exact hover lift (-0.7), press inset (0.9), blur (11+3*lift), sheen (0.14).
    let mut dl_anim = DrawList::new(400.0, 200.0, 1.0);
    let base_rect = Rect::new(40.0, 40.0, 140.0, 38.0);
    let st_plain = ButtonState::new();
    draw_button_anim(
        &mut dl_anim,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        base_rect,
        "Hover",
        ButtonStyle::Soft,
        &st_plain,
        1.0,
        0.0,
    );
    let hov_sdf = dl_anim.sdf_cmds.first().expect("button SDF command");
    assert!((hov_sdf.rect[0] - 40.0).abs() < 1e-3);
    assert!((hov_sdf.rect[1] - (40.0 - 0.7)).abs() < 1e-3, "expected -0.7 hover lift");
    assert!((hov_sdf.shadow_params[2] - 14.0).abs() < 1e-3, "expected 11 + 3*1 blur");
    assert!((hov_sdf.sheen_params[0] - 0.14).abs() < 1e-3, "expected 0.14 sheen in Velvet Dark");

    dl_anim.clear();
    draw_button_anim(
        &mut dl_anim,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        base_rect,
        "Press",
        ButtonStyle::Soft,
        &st_plain,
        0.0,
        1.0,
    );
    let press_sdf = dl_anim.sdf_cmds.first().expect("pressed button SDF command");
    assert!((press_sdf.rect[0] - 40.9).abs() < 1e-3, "expected +0.9 press inset x");
    assert!((press_sdf.rect[2] - (140.0 - 1.8)).abs() < 1e-3, "expected -1.8 press width");

    // Disabled button suppresses animation and renders without panicking.
    let disabled_st = ButtonState::new().with_hovered(true).with_pressed(true).with_disabled(true);
    draw_button(&mut dl, &mut text, &mut atlas, &icons, &theme, Rect::new(16.0, 102.0, 114.0, 36.0), "Disabled", ButtonStyle::Primary, &disabled_st);

    // 3. Checkboxes & Radios
    draw_checkbox(&mut dl, &mut text, &mut atlas, &icons, &theme, Rect::new(16.0, 150.0, 180.0, 24.0), "Enable sync", true, false, false, true, false);
    draw_checkbox(&mut dl, &mut text, &mut atlas, &icons, &theme, Rect::new(206.0, 150.0, 180.0, 24.0), "Partial", false, true, true, false, false);
    draw_radio(&mut dl, &mut text, &mut atlas, &theme, Rect::new(16.0, 182.0, 180.0, 24.0), "Option A", true, false, true, false);
    draw_radio(&mut dl, &mut text, &mut atlas, &theme, Rect::new(206.0, 182.0, 180.0, 24.0), "Option B", false, true, false, false);

    // 4. Segmented control (static + animated)
    let seg_r = Rect::new(16.0, 220.0, 270.0, 34.0);
    draw_segmented(&mut dl, &mut text, &mut atlas, &theme, seg_r, &["Day", "Week", "Month"], 1);
    let mut dl_seg = DrawList::new(400.0, 300.0, 1.0);
    draw_segmented_animated(&mut dl_seg, &mut text, &mut atlas, &theme, seg_r, &["A", "B", "C"], 1.5);
    assert!(dl_seg.sdf_cmds.len() >= 2);
    // Track is inset well (mode 1.0) and capsule is inset by 3.0px!
    assert_eq!(dl_seg.sdf_cmds[0].sheen_params[3], 1.0);
    let cap_rect = dl_seg.sdf_cmds[1].rect;
    let expected_seg_w = (seg_r.w - 6.0) / 3.0;
    assert!((cap_rect[0] - (seg_r.x + 3.0 + 1.5 * expected_seg_w)).abs() < 1e-2);
    assert!((cap_rect[1] - (seg_r.y + 3.0)).abs() < 1e-2);
    assert!((cap_rect[3] - (seg_r.h - 6.0)).abs() < 1e-2);

    // 5. Labeled progress bar
    draw_progress_bar_labeled(
        &mut dl,
        &mut text,
        &mut atlas,
        &theme,
        Rect::new(16.0, 270.0, 240.0, 34.0),
        0.68,
        Some("Indexing workspace"),
        true,
        None,
    );
    draw_progress_bar_labeled(
        &mut dl,
        &mut text,
        &mut atlas,
        &theme,
        Rect::new(280.0, 270.0, 200.0, 34.0),
        0.0,
        Some("Connecting"),
        false,
        Some(0.35),
    );

    // 6. Radial gauge (FX mode 2, thick = 10.5)
    let mut dl_gauge = DrawList::new(300.0, 300.0, 1.0);
    draw_radial_gauge(
        &mut dl_gauge,
        &mut text,
        &mut atlas,
        &theme,
        Rect::new(40.0, 40.0, 140.0, 140.0),
        0.84,
        "HEALTH",
        None,
    );
    let fx = dl_gauge.fx_cmds.first().expect("radial gauge must emit FX command");
    assert_eq!(fx.params[0], 2.0, "must use FX mode 2 (270-degree radial gauge)");
    assert!((fx.params[1] - 0.84).abs() < 1e-4);
    assert!((fx.params[2] - 10.5).abs() < 1e-4, "must use 10.5px thickness");
    assert!(!dl_gauge.tex_cmds.is_empty(), "must draw percentage and subtitle glyphs");

    draw_radial_gauge_with_config(
        &mut dl,
        &mut text,
        &mut atlas,
        &theme,
        Rect::new(500.0, 200.0, 120.0, 120.0),
        0.5,
        "LOAD",
        &RadialGaugeConfig::default().with_accent(theme.palette.secondary),
    );

    // 7. 360-degree progress ring (FX mode 9, optional handle dot)
    let mut dl_ring = DrawList::new(300.0, 300.0, 1.0);
    draw_progress_ring(
        &mut dl_ring,
        &theme,
        Rect::new(20.0, 20.0, 100.0, 100.0),
        0.62,
        None,
    );
    let rfx = dl_ring.fx_cmds.first().expect("progress ring must emit FX command");
    assert_eq!(rfx.params[0], 9.0, "must use FX mode 9 (360-degree progress ring)");
    assert!((rfx.params[1] - 0.62).abs() < 1e-4);
    assert!((rfx.params[2] - 4.5).abs() < 1e-4);
    assert_eq!(rfx.params[3], 0.0);

    draw_progress_ring_with_config(
        &mut dl_ring,
        &theme,
        Rect::new(140.0, 20.0, 100.0, 100.0),
        f32::NAN,
        &ProgressRingConfig::default()
            .with_thickness(5.0)
            .with_handle_radius(4.5)
            .with_accent(theme.palette.secondary),
    );
    let rfx2 = &dl_ring.fx_cmds[1];
    assert_eq!(rfx2.params[0], 9.0);
    assert_eq!(rfx2.params[1], 0.0, "NaN pct must clamp safely to 0.0");
    assert!((rfx2.params[2] - 5.0).abs() < 1e-4);
    assert!((rfx2.params[3] - 4.5).abs() < 1e-4);
}

#[test]
fn tabs_and_dropdown_interaction_keyboard_and_viewport_clamping() {
    let mut text = test_text_engine();
    let mut atlas = TextureAtlas::new(512, 512);
    let icons = IconRegistry::new();
    let theme = Theme::obsidian_studio();
    let viewport = Rect::new(0.0, 0.0, 640.0, 480.0);

    // 1. Tabs: click, disabled skipping, keyboard navigation, animated indicator override.
    let items = vec![
        TabItem::new("overview", "Overview").with_icon(CoreIcon::Home),
        TabItem::new("activity", "Activity").with_badge("5"),
        TabItem::new("locked", "Locked").with_disabled(true),
        TabItem::new("settings", "Settings").with_icon(CoreIcon::Settings),
    ];
    let mut tab_state = TabBarState::new(0);
    let tab_rect = Rect::new(20.0, 20.0, 440.0, 40.0);
    let layout = layout_tabs(tab_rect, &items, &tab_state);
    assert_eq!(layout.tab_rects.len(), 4);
    assert!(layout.indicator_rect.is_some());

    // Clicking disabled tab #2 must NOT switch.
    let disabled_center = layout.tab_rects[2].center();
    assert_eq!(
        handle_tabs_event(
            &UiEvent::PointerDown {
                x: disabled_center.x,
                y: disabled_center.y,
                button: MouseButton::Left,
            },
            &layout,
            &items,
            &mut tab_state,
        ),
        None
    );
    assert_eq!(tab_state.active_index, 0);

    // Clicking tab #1 selects it and focuses keyboard nav.
    let tab1_center = layout.tab_rects[1].center();
    assert_eq!(
        handle_tabs_event(
            &UiEvent::PointerDown {
                x: tab1_center.x,
                y: tab1_center.y,
                button: MouseButton::Left,
            },
            &layout,
            &items,
            &mut tab_state,
        ),
        Some(1)
    );
    assert_eq!(tab_state.active_index, 1);

    // ArrowRight skips disabled tab #2 and lands on #3!
    assert_eq!(
        handle_tabs_event(
            &UiEvent::KeyDown {
                key: Key::Named(NamedKey::ArrowRight),
                mods: Modifiers::NONE,
            },
            &layout,
            &items,
            &mut tab_state,
        ),
        Some(3)
    );
    assert_eq!(tab_state.active_index, 3);

    let mut dl = DrawList::new(viewport.w, viewport.h, 1.0);
    let drawn_layout = draw_tabs(
        &mut dl,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        tab_rect,
        &items,
        &tab_state,
        Some(140.0),
    );
    assert!((drawn_layout.indicator_rect.unwrap().x - 140.0).abs() < 1e-3);

    // 2. Dropdown: open near bottom edge -> flips upward clamped inside viewport, select option!
    let options = vec![
        DropdownOption::new("fast", "Fast").with_icon(CoreIcon::Sparkles),
        DropdownOption::new("balanced", "Balanced"),
        DropdownOption::new("disabled", "Unavailable").with_disabled(true),
        DropdownOption::new("accurate", "Accurate").with_icon(CoreIcon::Check),
    ];
    let trigger = Rect::new(500.0, 430.0, 120.0, 34.0);
    let mut dd_state = DropdownState::new(Some(0));

    // Click trigger to open
    assert_eq!(
        handle_dropdown_event(
            &UiEvent::PointerDown {
                x: trigger.center().x,
                y: trigger.center().y,
                button: MouseButton::Left,
            },
            trigger,
            viewport,
            &options,
            &mut dd_state,
            false,
        ),
        None
    );
    assert!(dd_state.open);

    draw_dropdown_trigger(
        &mut dl,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        trigger,
        &options,
        &dd_state,
        "Choose mode",
        false,
    );
    let (menu_rect, opt_rects) = draw_dropdown_menu(
        &mut dl,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        trigger,
        viewport,
        &options,
        &dd_state,
    );
    assert_eq!(opt_rects.len(), 4);
    // Clamped inside viewport margins and flipped above bottom trigger!
    assert!(menu_rect.bottom() <= trigger.y + 1e-3, "dropdown near bottom edge must flip upward");
    assert!(menu_rect.x >= viewport.x + CONTEXT_MENU_VIEWPORT_MARGIN - 1e-3);
    assert!(menu_rect.right() <= viewport.right() - CONTEXT_MENU_VIEWPORT_MARGIN + 1e-3);
    assert!(menu_rect.y >= viewport.y + CONTEXT_MENU_VIEWPORT_MARGIN - 1e-3);

    // Clicking disabled option #2 does nothing
    let dis_pt = opt_rects[2].center();
    assert_eq!(
        handle_dropdown_event(
            &UiEvent::PointerDown {
                x: dis_pt.x,
                y: dis_pt.y,
                button: MouseButton::Left,
            },
            trigger,
            viewport,
            &options,
            &mut dd_state,
            false,
        ),
        None
    );
    // Clicking option #3 selects it and closes menu
    let opt3_pt = opt_rects[3].center();
    assert_eq!(
        handle_dropdown_event(
            &UiEvent::PointerDown {
                x: opt3_pt.x,
                y: opt3_pt.y,
                button: MouseButton::Left,
            },
            trigger,
            viewport,
            &options,
            &mut dd_state,
            false,
        ),
        Some(3)
    );
    assert_eq!(dd_state.selected_index, Some(3));
    assert!(!dd_state.open);
}

#[test]
fn text_input_single_multiline_highlights_password_ime_hit_map_and_composer_pill() {
    let mut text = test_text_engine();
    let mut atlas = TextureAtlas::new(1024, 1024);
    let icons = IconRegistry::new();
    let theme = Theme::velvet_dark();

    // 1. Single-line input with selection, inline highlights, IME preedit, horizontal scroll & strict clip rect.
    let mut dl = DrawList::new(600.0, 400.0, 1.0);
    let mut single = TextInputState::new("Search files...").with_value(
        "This is a very long single-line search query that overflows horizontally inside the input box",
    );
    single.focused = true;
    single.set_highlights(vec![InlineHighlightSpan::new(
        0,
        4,
        theme.palette.primary,
        Some(theme.palette.selection),
    )]);
    single.set_preedit("日本".into(), Some((0, 6)));

    let single_rect = Rect::new(20.0, 20.0, 220.0, 38.0);
    let opts = TextInputDrawOptions::new().with_caret_blink_alpha(1.0);
    let hm_single = draw_text_input(&mut dl, &mut text, &mut atlas, &theme, single_rect, &mut single, &opts);
    assert!(!hm_single.multiline);
    assert!(single.scroll_x > 0.0, "long single-line input must horizontally auto-scroll");

    // Verify all emitted glyph tex commands carry strict clip rect inside `single_rect`.
    assert!(!dl.tex_cmds.is_empty());
    for tc in &dl.tex_cmds {
        assert!(tc.clip_rect[0] >= single_rect.x);
        assert!(tc.clip_rect[0] + tc.clip_rect[2] <= single_rect.right() + 0.5);
    }

    // Password masking hit-testing remaps cleanly onto original grapheme bytes!
    let mut pwd = TextInputState::new("Password")
        .with_password(true)
        .with_value("a🚀z");
    pwd.focused = true;
    pwd.set_selection_bytes(0, "a🚀".len());
    let mut dl_pwd = DrawList::new(400.0, 120.0, 1.0);
    let hm_pwd = draw_text_input(
        &mut dl_pwd,
        &mut text,
        &mut atlas,
        &theme,
        Rect::new(20.0, 20.0, 240.0, 38.0),
        &mut pwd,
        &opts,
    );
    assert!(hm_pwd.sel_bounds.is_some());
    let end_pt = hm_pwd.byte_pos(pwd.value.len());
    let hit_end = hm_pwd.hit_test(Point::new(end_pt.x + 20.0, end_pt.y + 4.0));
    assert_eq!(hit_end, pwd.value.len());
    let mid_pt = hm_pwd.byte_pos("a".len());
    let hit_mid = hm_pwd.hit_test(Point::new(mid_pt.x, mid_pt.y + 4.0));
    assert!(pwd.value.is_char_boundary(hit_mid));

    // 2. measure_text_input_height + multiline rendering, vertical auto-scroll, selection, highlights, IME & vertical nav!
    let mut multi = TextInputState::new("Write a note...")
        .with_value("First line of text here\nSecond line with @mention\nThird line below\nFourth line at bottom");
    multi.focused = true;
    multi.set_selection_bytes(6, 30); // spans line 1 -> line 2
    multi.set_highlights(vec![InlineHighlightSpan::new(
        41,
        49,
        theme.palette.secondary,
        Some(theme.palette.selection),
    )]);
    multi.set_preedit("かな".into(), None);

    let pad = Edges::xy(14.0, 9.0);
    let h_short = measure_text_input_height(
        &mut text,
        280.0,
        &TextInputState::new("empty"),
        13.0,
        2,
        6,
        pad,
    );
    let h_multi = measure_text_input_height(&mut text, 280.0, &multi, 13.0, 2, 6, pad);
    let h_capped = measure_text_input_height(&mut text, 280.0, &multi, 13.0, 1, 2, pad);
    assert!(h_multi > h_short, "multiline height ({h_multi}) must grow past empty min ({h_short})");
    assert!(h_capped < h_multi, "max_lines=2 ({h_capped}) must clamp below 4-line height ({h_multi})");

    let mut dl_ml = DrawList::new(400.0, 300.0, 1.0);
    // Deliberately short height (56px) so vertical auto-scroll activates with cursor at bottom!
    multi.clear_selection();
    multi.set_cursor_byte(multi.value.len(), false);
    let ml_rect = Rect::new(20.0, 20.0, 280.0, 56.0);
    let hm_scrolled = draw_text_input_multiline(&mut dl_ml, &mut text, &mut atlas, &theme, ml_rect, &mut multi, &opts);
    assert!(multi.scroll_y > 0.0, "caret at bottom of short multiline box must auto-scroll vertically");
    assert!(hm_scrolled.line_count() >= 4);

    // Tall multiline box for exact click hit-test & move_vertical roundtrip
    multi.clear_preedit();
    multi.set_selection_bytes(6, 30);
    let mut dl_ml_tall = DrawList::new(400.0, 300.0, 1.0);
    let hm_ml = draw_text_input_multiline(
        &mut dl_ml_tall,
        &mut text,
        &mut atlas,
        &theme,
        Rect::new(20.0, 20.0, 280.0, 140.0),
        &mut multi,
        &opts,
    );
    assert!(hm_ml.sel_bounds.is_some());
    assert!(hm_ml.sel_bounds.unwrap().h > 24.0, "multi-line selection must span multiple lines");

    let line1_pt = hm_ml.byte_pos(6);
    let hit_line1 = hm_ml.hit_test(Point::new(line1_pt.x + 1.0, line1_pt.y + 4.0));
    assert!(hit_line1 < "First line of text here".len(), "hit on line 1 got {hit_line1}");
    let down_byte = hm_ml.move_vertical(hit_line1, 1);
    assert!(
        down_byte >= "First line of text here\n".len(),
        "move_vertical(+1) from {hit_line1} must reach line 2, got {down_byte}"
    );
    let back_up = hm_ml.move_vertical(down_byte, -1);
    assert!(
        back_up < "First line of text here\n".len(),
        "move_vertical(-1) from {down_byte} must return to line 1, got {back_up}"
    );

    // 3. Composer pill: measure_composer_height, draw_composer_pill, draw_composer_pill_with_actions
    let comp_cfg = ComposerPillConfig::default().with_heights(50.0, 180.0);
    let mut comp_state = TextInputState::new("Write a message...");
    comp_state.focused = true;
    let h_empty = measure_composer_height(&mut text, &theme, 520.0, &comp_state, 1, 2, &comp_cfg);
    assert!((h_empty - 50.0).abs() < 1e-3);

    comp_state.set_value("Line one\nLine two\nLine three\nLine four\nLine five");
    let h_grown = measure_composer_height(&mut text, &theme, 520.0, &comp_state, 1, 2, &comp_cfg);
    assert!(h_grown > 90.0 && h_grown <= 180.0, "expected grown composer height, got {h_grown}");

    let lead = [ComposerAction::new("attach", CoreIcon::Paperclip)];
    let trail = [
        ComposerAction::new("spark", CoreIcon::Sparkles).with_active(true),
        ComposerAction::new("mic", CoreIcon::Mic),
    ];
    let mut dl_comp = DrawList::new(600.0, 260.0, 1.0);
    let cr = draw_composer_pill_with_actions(
        &mut dl_comp,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        Rect::new(20.0, 40.0, 520.0, h_grown),
        &mut comp_state,
        &lead,
        &trail,
        Some("mic"),
        &comp_cfg,
    );
    assert_eq!(cr.leading_actions.len(), 1);
    assert_eq!(cr.trailing_actions.len(), 2);
    assert!(cr.primary_action.is_some());
    assert!(cr.text_area.x >= cr.leading_actions[0].right());
    assert!(cr.text_area.right() <= cr.trailing_actions[0].x);
    assert!(cr.trailing_actions[1].right() <= cr.primary_action.unwrap().x);

    // Simple draw_composer_pill (no side actions)
    let cr_simple = draw_composer_pill(
        &mut dl_comp,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        Rect::new(20.0, 180.0, 420.0, 50.0),
        &mut comp_state,
        &comp_cfg,
    );
    assert!(cr_simple.leading_actions.is_empty());
    assert!(cr_simple.trailing_actions.is_empty());
    assert!(cr_simple.primary_action.is_some());
}

#[test]
fn overlays_dialog_context_menu_tooltip_toast_and_popover() {
    let mut text = test_text_engine();
    let mut atlas = TextureAtlas::new(1024, 1024);
    let icons = IconRegistry::new();
    let theme = Theme::daylight_paper();
    let viewport = Rect::new(0.0, 0.0, 800.0, 600.0);
    let mut dl = DrawList::new(viewport.w, viewport.h, 1.0);

    // 1. Dialog layout & drawing
    let dlg_cfg = DialogConfig::new(
        "Delete workspace?",
        "This action permanently removes local cached files and cannot be undone.",
    )
    .with_icon(CoreIcon::Warning)
    .with_actions(vec![
        DialogAction::new("cancel", "Cancel", ButtonStyle::Soft),
        DialogAction::new("delete", "Delete", ButtonStyle::Danger),
    ]);
    let laid = layout_dialog(viewport, &dlg_cfg);
    assert_eq!(laid.action_rects.len(), 2);
    assert!(laid.close_button.is_some());
    assert!((laid.panel.center().x - viewport.center().x).abs() < 1e-2);
    assert!((laid.panel.center().y - viewport.center().y).abs() < 1e-2);

    let drawn_dlg = draw_dialog(
        &mut dl,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        viewport,
        &dlg_cfg,
        Some(1),
    );
    assert_eq!(drawn_dlg.action_rects.len(), 2);
    assert!(drawn_dlg.action_rects[0].right() < drawn_dlg.action_rects[1].x);

    // 2. Context menu with shortcuts, icons, separators, danger item, clamped near bottom-right corner.
    let menu_items = vec![
        ContextMenuItem::new("copy", "Copy")
            .with_icon(CoreIcon::Copy)
            .with_shortcut("Ctrl+C"),
        ContextMenuItem::new("rename", "Rename")
            .with_icon(CoreIcon::Edit)
            .with_shortcut("F2")
            .with_separator_after(true),
        ContextMenuItem::new("archive", "Archive").with_disabled(true),
        ContextMenuItem::new("delete", "Delete")
            .with_icon(CoreIcon::Trash)
            .with_danger(true),
    ];
    let (menu_rect, item_rects) = draw_context_menu(
        &mut dl,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        Point::new(790.0, 585.0),
        viewport,
        &menu_items,
        Some(3),
    );
    assert_eq!(menu_rect.w, CONTEXT_MENU_WIDTH);
    assert_eq!(item_rects.len(), 4);
    assert!(menu_rect.right() <= viewport.right() - CONTEXT_MENU_VIEWPORT_MARGIN + 1e-3);
    assert!(menu_rect.bottom() <= viewport.bottom() - CONTEXT_MENU_VIEWPORT_MARGIN + 1e-3);

    // 3. Tooltip viewport clamping
    let tip_rect = draw_tooltip(
        &mut dl,
        &mut text,
        &mut atlas,
        &theme,
        Rect::new(760.0, 560.0, 32.0, 28.0),
        viewport,
        "Keyboard shortcut: Ctrl+Shift+P",
        PopoverPlacement::BottomStart,
    );
    assert!(!tip_rect.is_empty());
    assert!(tip_rect.bottom() <= 560.0 + 1e-3, "tooltip near bottom should flip above anchor");
    assert!(tip_rect.right() <= viewport.right() - CONTEXT_MENU_VIEWPORT_MARGIN + 1e-3);

    // 4. Toast: all 4 ToastKinds, width clamped 160..=400, 7px dot
    for kind in [ToastKind::Info, ToastKind::Success, ToastKind::Warning, ToastKind::Error] {
        let mut dl_t = DrawList::new(viewport.w, viewport.h, 1.0);
        let toast = Toast::new("Saved", kind).with_title("Status");
        let tr = draw_toast(&mut dl_t, &mut text, &mut atlas, &theme, viewport, &toast);
        assert!(tr.w >= 160.0 && tr.w <= 400.0, "toast width must clamp to 160..=400, got {}", tr.w);
        assert!(tr.x >= viewport.x && tr.right() <= viewport.right());
        // Verify 7px status dot SDF command exists!
        assert!(
            dl_t.sdf_cmds
                .iter()
                .any(|s| (s.rect[2] - 7.0).abs() < 1e-2 && (s.rect[3] - 7.0).abs() < 1e-2),
            "toast must draw 7px status dot for {kind:?}"
        );
    }

    // 5. Popover viewport clamping & Z3Elevated rendering
    let pop_rect = draw_popover(
        &mut dl,
        &theme,
        Rect::new(750.0, 240.0, 40.0, 36.0),
        Size::new(220.0, 140.0),
        viewport,
        PopoverPlacement::Right,
    );
    assert!(pop_rect.right() <= 750.0 + 1e-3, "Right popover near right edge must flip left");
    assert!(pop_rect.x >= viewport.x + CONTEXT_MENU_VIEWPORT_MARGIN - 1e-3);
}

#[test]
fn headless_gpu_full_widget_showcase_renders_distinctly_across_all_4_themes() {
    let mut renderer = Renderer::new_headless(1024).expect("Renderer::new_headless failed");
    let mut text = test_text_engine();
    let mut atlas = TextureAtlas::new(1024, 1024);
    let icons = IconRegistry::new();

    let themes = [
        Theme::velvet_dark(),
        Theme::daylight_paper(),
        Theme::obsidian_studio(),
        Theme::high_contrast(),
    ];

    let w = 960u32;
    let h = 640u32;
    let viewport = Rect::new(0.0, 0.0, w as f32, h as f32);

    let mut frames: Vec<(&str, Vec<u8>)> = Vec::with_capacity(4);
    let mut panel_samples: Vec<[u8; 4]> = Vec::with_capacity(4);
    let mut primary_btn_samples: Vec<[u8; 4]> = Vec::with_capacity(4);

    for theme in &themes {
        let mut dl = DrawList::new(w as f32, h as f32, 1.0);

        // Backdrop panel
        draw_panel(&mut dl, theme, Rect::new(16.0, 16.0, 928.0, 608.0), Elevation::Z1Pane);

        // Tabs & Badges
        let tab_items = [
            TabItem::new("home", "Home").with_icon(CoreIcon::Home),
            TabItem::new("files", "Files").with_icon(CoreIcon::Folder).with_badge("12"),
            TabItem::new("prefs", "Settings").with_icon(CoreIcon::Settings),
        ];
        let tab_state = TabBarState {
            active_index: 1,
            hovered_index: Some(0),
            focused_index: None,
        };
        draw_tabs(
            &mut dl,
            &mut text,
            &mut atlas,
            &icons,
            theme,
            Rect::new(32.0, 28.0, 420.0, 38.0),
            &tab_items,
            &tab_state,
            None,
        );
        draw_badge(&mut dl, &mut text, &mut atlas, theme, Point::new(470.0, 36.0), "LIVE", Some(theme.palette.success));
        draw_badge(&mut dl, &mut text, &mut atlas, theme, Point::new(528.0, 36.0), "99+", None);

        // All 6 ButtonStyle variants
        let btn_styles = [
            (ButtonStyle::Primary, "Primary"),
            (ButtonStyle::Soft, "Soft"),
            (ButtonStyle::Secondary, "Secondary"),
            (ButtonStyle::Success, "Success"),
            (ButtonStyle::Danger, "Danger"),
            (ButtonStyle::Ghost, "Ghost"),
        ];
        for (i, (style, lbl)) in btn_styles.iter().enumerate() {
            let r = Rect::new(32.0 + i as f32 * 144.0, 84.0, 132.0, 36.0);
            let st = ButtonState::new()
                .with_icon_leading(CoreIcon::Sparkles)
                .with_hovered(i == 1)
                .with_focused(i == 0);
            draw_button(&mut dl, &mut text, &mut atlas, &icons, theme, r, lbl, *style, &st);
        }

        // Checkbox, Radio, Segmented, Labeled Progress Bar, Radial Gauge
        draw_checkbox(&mut dl, &mut text, &mut atlas, &icons, theme, Rect::new(32.0, 138.0, 160.0, 24.0), "Hardware AA", true, false, false, false, false);
        draw_checkbox(&mut dl, &mut text, &mut atlas, &icons, theme, Rect::new(200.0, 138.0, 160.0, 24.0), "Mixed", false, true, true, false, false);
        draw_radio(&mut dl, &mut text, &mut atlas, theme, Rect::new(370.0, 138.0, 140.0, 24.0), "Linear", true, false, false, false);
        draw_radio(&mut dl, &mut text, &mut atlas, theme, Rect::new(510.0, 138.0, 140.0, 24.0), "Smooth", false, false, false, false);

        draw_segmented(&mut dl, &mut text, &mut atlas, theme, Rect::new(32.0, 176.0, 260.0, 34.0), &["Code", "Preview", "Split"], 1);
        draw_progress_bar_labeled(
            &mut dl,
            &mut text,
            &mut atlas,
            theme,
            Rect::new(316.0, 174.0, 240.0, 36.0),
            0.76,
            Some("Compiling shaders"),
            true,
            None,
        );
        draw_radial_gauge(
            &mut dl,
            &mut text,
            &mut atlas,
            theme,
            Rect::new(780.0, 132.0, 130.0, 130.0),
            0.88,
            "SCORE",
            None,
        );

        // Single-line, Multiline, and Composer Pill text inputs
        let mut sl_in = TextInputState::new("Filter...").with_value("vellum::widgets");
        sl_in.focused = true;
        sl_in.set_selection_bytes(0, 6);
        let in_opts = TextInputDrawOptions::new()
            .with_style(TextInputStyle::Well)
            .with_caret_blink_alpha(1.0);
        draw_text_input(&mut dl, &mut text, &mut atlas, theme, Rect::new(32.0, 226.0, 280.0, 38.0), &mut sl_in, &in_opts);

        let mut ml_in = TextInputState::new("Notes...").with_value("Line 1 highlighted\nLine 2 wrapped cleanly");
        ml_in.focused = true;
        ml_in.set_highlights(vec![InlineHighlightSpan::new(
            7,
            18,
            theme.palette.primary,
            Some(theme.palette.selection),
        )]);
        draw_text_input_multiline(&mut dl, &mut text, &mut atlas, theme, Rect::new(330.0, 226.0, 300.0, 82.0), &mut ml_in, &in_opts);

        let mut comp_in = TextInputState::new("Compose...").with_value("Pure Rust GPU widgets!");
        comp_in.focused = true;
        let comp_cfg = ComposerPillConfig::default();
        let lead = [ComposerAction::new("attach", CoreIcon::Paperclip)];
        let trail = [ComposerAction::new("mic", CoreIcon::Mic)];
        draw_composer_pill_with_actions(
            &mut dl,
            &mut text,
            &mut atlas,
            &icons,
            theme,
            Rect::new(32.0, 326.0, 440.0, 52.0),
            &mut comp_in,
            &lead,
            &trail,
            None,
            &comp_cfg,
        );

        // Dropdown (open) + Context Menu + Popover + Tooltip + Toast
        let dd_opts = [
            DropdownOption::new("v", "Velvet Dark").with_icon(CoreIcon::Moon),
            DropdownOption::new("d", "Daylight Paper").with_icon(CoreIcon::Sun),
        ];
        let dd_state = DropdownState {
            open: true,
            selected_index: Some(0),
            hovered_trigger: false,
            hovered_option: Some(1),
            focused: true,
        };
        let dd_trig = Rect::new(32.0, 400.0, 180.0, 36.0);
        draw_dropdown_trigger(&mut dl, &mut text, &mut atlas, &icons, theme, dd_trig, &dd_opts, &dd_state, "Theme", false);
        draw_dropdown_menu(&mut dl, &mut text, &mut atlas, &icons, theme, dd_trig, viewport, &dd_opts, &dd_state);

        let cm_items = [
            ContextMenuItem::new("copy", "Copy").with_icon(CoreIcon::Copy).with_shortcut("Ctrl+C").with_separator_after(true),
            ContextMenuItem::new("del", "Delete").with_icon(CoreIcon::Trash).with_danger(true),
        ];
        draw_context_menu(&mut dl, &mut text, &mut atlas, &icons, theme, Point::new(240.0, 400.0), viewport, &cm_items, Some(0));

        draw_popover(&mut dl, theme, Rect::new(450.0, 400.0, 40.0, 28.0), Size::new(160.0, 88.0), viewport, PopoverPlacement::Right);
        draw_tooltip(&mut dl, &mut text, &mut atlas, theme, Rect::new(720.0, 326.0, 80.0, 28.0), viewport, "Tooltip preview", PopoverPlacement::TopStart);
        draw_toast(&mut dl, &mut text, &mut atlas, theme, viewport, &Toast::success("All widgets rendered cleanly").with_bottom_offset(26.0));

        // Verify SDF, Tex (glyphs + icons), and Fx (radial gauge) ops were all emitted!
        assert!(dl.ops.iter().any(|op| op.kind == DrawOpKind::Sdf));
        assert!(dl.ops.iter().any(|op| op.kind == DrawOpKind::AtlasTex));
        assert!(dl.ops.iter().any(|op| op.kind == DrawOpKind::Fx));

        let rgba = renderer
            .render_headless_rgba(w, h, 1.0, theme.palette.canvas, &dl, &mut atlas, 0.25)
            .expect("headless GPU showcase render failed");
        assert_eq!(rgba.len(), (w * h * 4) as usize);

        // Verify non-empty output (many pixels differ from backdrop canvas)
        let canvas_px = rgba_at(&rgba, w, 4, 4);
        let changed = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| **px != canvas_px)
            .count();
        assert!(changed > 50_000, "expected rich widget pixel coverage on {}, got {changed}", theme.name);

        // Sample interior of pane (700, 32) and primary button (42, 102)
        panel_samples.push(rgba_at(&rgba, w, 700, 32));
        primary_btn_samples.push(rgba_at(&rgba, w, 42, 102));
        frames.push((theme.name.as_str(), rgba));

        // Also render a modal dialog frame on GPU for every theme.
        let mut dl_dlg = DrawList::new(w as f32, h as f32, 1.0);
        let dlg_cfg = DialogConfig::new("Confirm changes", "Apply updated theme tokens across all surfaces?")
            .with_icon(CoreIcon::Info)
            .with_actions(vec![
                DialogAction::new("cancel", "Cancel", ButtonStyle::Soft),
                DialogAction::new("apply", "Apply", ButtonStyle::Primary),
            ]);
        let dlg_rects = draw_dialog(
            &mut dl_dlg,
            &mut text,
            &mut atlas,
            &icons,
            theme,
            viewport,
            &dlg_cfg,
            Some(1),
        );
        let dlg_rgba = renderer
            .render_headless_rgba(w, h, 1.0, theme.palette.canvas, &dl_dlg, &mut atlas, 0.25)
            .expect("headless GPU dialog render failed");
        let center_px = rgba_at(
            &dlg_rgba,
            w,
            dlg_rects.panel.center().x as u32,
            dlg_rects.panel.center().y as u32,
        );
        assert_eq!(center_px[3], 255);
        assert_ne!(center_px, canvas_px, "dialog panel must contrast against backdrop on {}", theme.name);
    }

    // Verify every pair of themes produces distinct primary button pixels and distinct full RGBA framebuffers!
    for i in 0..themes.len() {
        for j in (i + 1)..themes.len() {
            assert_ne!(
                primary_btn_samples[i], primary_btn_samples[j],
                "primary button colors must differ between {} and {}",
                frames[i].0, frames[j].0
            );
            assert_ne!(
                frames[i].1, frames[j].1,
                "showcase frames must differ between {} and {}",
                frames[i].0, frames[j].0
            );
        }
    }
    // Daylight paper panel must be bright light parchment; Velvet dark panel must be dark violet.
    assert!(panel_samples[1][0] > 220 && panel_samples[1][1] > 220);
    assert!(panel_samples[0][0] < 50 && panel_samples[0][2] > panel_samples[0][1]);
}

#[test]
fn zero_hardcoded_hex_or_rgb_colors_in_vellum_widgets_src() {
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf());
    let src_dir = manifest_dir.join("src");
    let forbidden_patterns = [
        "from_hex",
        "from_rgb",
        "from_rgba",
        "from_u32",
        "Color::rgb(",
        "Color::rgba(",
        "Color::BLACK",
        "parse_hex",
        "corner_ui",
        "corner_shared",
    ];

    let mut checked_files = 0usize;
    for entry in fs::read_dir(&src_dir).expect("read crates/vellum-widgets/src") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        checked_files += 1;
        let content = fs::read_to_string(&path).expect("read source file");
        for (line_no, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            for pat in forbidden_patterns {
                assert!(
                    !line.contains(pat),
                    "Forbidden hardcoded color/brand token `{pat}` found in {}:{} -> {}",
                    path.display(),
                    line_no + 1,
                    trimmed
                );
            }
        }
    }
    assert!(
        checked_files >= 10,
        "expected >= 10 source files in vellum-widgets/src, checked {checked_files}"
    );
}

#[test]
fn hud_widgets_and_hud_virtual_list_render_across_dark_and_light_themes() {
    let mut renderer = Renderer::new_headless(1024).expect("headless GPU renderer");
    let mut atlas = TextureAtlas::new(1024, 1024);
    let mut text = test_text_engine();
    let icons = IconRegistry::new();

    for theme in [Theme::obsidian_studio(), Theme::daylight_paper(), Theme::high_contrast()] {
        let mut dl = DrawList::new(640.0, 480.0, 1.0);
        dl.hud_grid(
            Rect::new(0.0, 0.0, 640.0, 480.0),
            48.0,
            0.0,
            0.85,
            theme.palette.primary,
            theme.palette.primary_soft,
        );
        draw_hud_top_rail(
            &mut dl,
            Rect::new(0.0, 0.0, 640.0, 3.0),
            theme.palette.primary,
            theme.palette.warning,
            1.2,
            true,
        );

        let inner = draw_hud_panel(
            &mut dl,
            &mut text,
            &mut atlas,
            &theme,
            Rect::new(16.0, 18.0, 290.0, 220.0),
            &HudPanelConfig {
                title: "CORE // TELEMETRY",
                left_anchor_bar: true,
                ..Default::default()
            },
        );
        assert!(inner.w > 200.0 && inner.h > 100.0);

        draw_hud_button(
            &mut dl,
            &mut text,
            &mut atlas,
            &icons,
            &theme,
            Rect::new(inner.x, inner.y, 132.0, 32.0),
            "ENGAGE",
            &HudButtonConfig {
                active: true,
                icon: Some(CoreIcon::Play),
                bottom_indicator: true,
                ..Default::default()
            },
        );
        draw_hud_meter(
            &mut dl,
            Rect::new(inner.x, inner.y + 44.0, inner.w, 12.0),
            0.72,
            &HudMeterConfig::from_theme(&theme),
        );

        let blips = [
            RadarBlip {
                label: "EDGE-RIGHT",
                angle_rad: 0.0,
                radius_norm: 0.85,
                color: theme.palette.success,
                active: true,
            },
            RadarBlip {
                label: "EDGE-LEFT",
                angle_rad: std::f32::consts::PI,
                radius_norm: 0.85,
                color: theme.palette.info,
                active: false,
            },
        ];
        draw_hud_reactor(
            &mut dl,
            &mut text,
            &mut atlas,
            &theme,
            Rect::new(326.0, 18.0, 294.0, 220.0),
            &blips,
            &HudReactorConfig {
                center_title: "VELLUM // MK-IV",
                center_value: "60 FPS",
                center_sub: "WEBGPU",
                time_secs: 2.0,
                animate: true,
                show_radar_sweep: true,
                ..Default::default()
            },
        );

        let mut vlist = VirtualListState::uniform(200, 28.0)
            .with_row_gap(4.0)
            .with_scrollbar_config(
                ScrollAreaConfig::default()
                    .with_rubber_band(false)
                    .with_scrollbar_width(8.0)
                    .with_scrollbar_margin(3.0),
            );
        let list_vp = Rect::new(16.0, 254.0, 608.0, 206.0);
        let lay = draw_hud_virtual_list(&mut dl, &theme, list_vp, &mut vlist, |dl, row| {
            dl.rect(row.rect, theme.palette.well);
        });
        assert!(lay.scrollable);
        assert!(lay.thumb_rect.is_some());

        let rgba = renderer
            .render_headless_rgba(640, 480, 1.0, theme.palette.canvas, &dl, &mut atlas, 1.5)
            .expect("headless GPU HUD render failed");
        assert_eq!(rgba.len(), 640 * 480 * 4);
    }
}

#[test]
fn color_picker_and_extended_hud_widgets_interact_and_render_cleanly() {
    let mut renderer = Renderer::new_headless(1024).expect("headless renderer");
    let mut atlas = TextureAtlas::new(1024, 1024);
    let mut text = test_text_engine();
    let icons = IconRegistry::new();
    let theme = Theme::jarvis_overdrive();

    let mut cp = ColorPickerState::new("test_cp", vellum_core::Color::from_hex(0x14C8E0));
    let mut dl = DrawList::new(640.0, 520.0, 1.0);

    let cp_lay = draw_color_picker(
        &mut dl,
        &mut text,
        &mut atlas,
        &theme,
        16.0,
        16.0,
        280.0,
        &mut cp,
        &ColorPickerConfig::hud(),
    );
    assert!(cp_lay.alpha_rect.is_some());
    assert!(cp_lay.preview_rect.is_some());

    let sv_target = cp_lay.sv_rect.center();
    assert!(handle_color_picker_event(
        &mut cp,
        &cp_lay,
        &UiEvent::PointerDown {
            x: sv_target.x + 40.0,
            y: sv_target.y - 20.0,
            button: MouseButton::Left,
        },
    ));
    assert_eq!(cp.active_drag, Some(ColorPickerDrag::SvField));
    let _ = handle_color_picker_event(
        &mut cp,
        &cp_lay,
        &UiEvent::PointerUp {
            x: sv_target.x + 40.0,
            y: sv_target.y - 20.0,
            button: MouseButton::Left,
        },
    );
    assert!(!cp.is_dragging());

    let hue_x = cp_lay.hue_rect.x + cp_lay.hue_rect.w * 0.25;
    let hue_y = cp_lay.hue_rect.center().y;
    assert!(handle_color_picker_event(
        &mut cp,
        &cp_lay,
        &UiEvent::PointerDown {
            x: hue_x,
            y: hue_y,
            button: MouseButton::Left,
        },
    ));
    assert!((cp.hue - 90.0).abs() < 4.0);
    cp.cancel_drag();

    if let Some(alpha_r) = cp_lay.alpha_rect {
        assert!(handle_color_picker_event(
            &mut cp,
            &cp_lay,
            &UiEvent::PointerDown {
                x: alpha_r.x + alpha_r.w * 0.5,
                y: alpha_r.center().y,
                button: MouseButton::Left,
            },
        ));
        assert!((cp.alpha - 0.5).abs() < 0.05);
        cp.cancel_drag();
    }

    dl.clear();
    let _ = draw_color_picker(
        &mut dl,
        &mut text,
        &mut atlas,
        &theme,
        16.0,
        16.0,
        280.0,
        &mut cp,
        &ColorPickerConfig::hud(),
    );
    let cells = draw_hud_anchor_grid(
        &mut dl,
        &theme,
        Rect::new(320.0, 16.0, 132.0, 132.0),
        2,
        1,
        Some(4),
        false,
    );
    assert!(cells.iter().all(|r| r.w > 20.0 && r.h > 20.0));

    let callout_h = draw_hud_callout(
        &mut dl,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        320.0,
        164.0,
        300.0,
        "PROFILE SYNC",
        "Backup original configuration before replacing.",
        SeverityTone::Warning,
    );
    assert!(callout_h >= 40.0);

    let (acc_hdr, acc_h_open) = draw_hud_accordion(
        &mut dl,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        320.0,
        164.0 + callout_h + 12.0,
        300.0,
        "Diagnostics FAQ",
        "Verify the active profile directory and file permissions.",
        1.0,
        true,
    );
    assert!(acc_hdr.h >= 40.0 && acc_h_open > acc_hdr.h);

    let kbd_r = draw_hud_kbd(
        &mut dl,
        &mut text,
        &mut atlas,
        &theme,
        Point::new(16.0, 320.0),
        "Ctrl+Z",
    );
    assert!(kbd_r.w > 30.0);

    draw_hud_button_anim(
        &mut dl,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        Rect::new(16.0, 360.0, 180.0, 38.0),
        "DEPLOY",
        &HudButtonConfig {
            icon: Some(CoreIcon::Sparkles),
            ..Default::default()
        },
        0.65,
        0.25,
        false,
    );
    dl.dashed_line(16.0, 420.0, 620.0, 420.0, 1.5, 8.0, 6.0, theme.palette.warning);
    dl.checkerboard(
        Rect::new(16.0, 434.0, 120.0, 32.0),
        8.0,
        theme.palette.well,
        theme.palette.elevated,
    );
    dl.stroke_rect(Rect::new(16.0, 434.0, 120.0, 32.0), 1.0, theme.palette.primary);

    let rgba = renderer
        .render_headless_rgba(640, 520, 1.0, theme.palette.canvas, &dl, &mut atlas, 1.0)
        .expect("headless render of color picker & extended HUD widgets");
    assert_eq!(rgba.len(), 640 * 520 * 4);

    // Variable-height HUD panel begin/end patches chamfer_rect height accurately
    dl.clear();
    let (span, origin, content_w) = draw_hud_panel_begin(
        &mut dl,
        &mut text,
        &mut atlas,
        &theme,
        16.0,
        24.0,
        320.0,
        &HudPanelConfig {
            title: "TELEMETRY // LIVE",
            left_anchor_bar: true,
            ..Default::default()
        },
    );
    assert!(origin.x > 16.0 && origin.y > 48.0);
    assert!((content_w - 292.0).abs() < 0.5);
    let final_rect = draw_hud_panel_end(&mut dl, span, 148.0);
    assert_eq!(final_rect, Rect::new(16.0, 24.0, 320.0, 148.0));
    assert!(
        dl.fx_cmds
            .iter()
            .any(|inst| (inst.params[0] - 12.0).abs() < 0.1 && (inst.rect[3] - 148.0).abs() < 0.5),
        "draw_hud_panel_end must patch chamfer_rect height to final_h"
    );
}

#[test]
fn formidable_primitives_states_typography_and_command_palette() {
    use vellum_widgets::{
        CommandPaletteItem, CommandPaletteState, EmptyStateConfig, ErrorStateConfig,
        FreshnessState, PROSE_MAX_MEASURE_DP, draw_atmospheric_backdrop, draw_command_palette,
        draw_empty_state, draw_error_state, draw_freshness_badge, draw_hud_spotlight,
        draw_interactive_surface, draw_prose, draw_skeleton_lines, handle_command_palette_event,
        style_display, style_overline,
    };

    let mut renderer = Renderer::new_headless(1024).expect("headless renderer");
    let mut atlas = TextureAtlas::new(1024, 1024);
    let mut text = test_text_engine();
    let icons = IconRegistry::new();
    let theme = Theme::jarvis_overdrive();
    let mut dl = DrawList::new(1280.0, 800.0, 1.0);
    let vp = Rect::new(0.0, 0.0, 1280.0, 800.0);

    // Atmospheric backdrop (Mode 16) + interactive surface + HUD spotlight (Mode 17)
    draw_atmospheric_backdrop(&mut dl, &theme, vp, 1.2, true);
    assert!(dl.fx_cmds.iter().any(|inst| (inst.params[0] - 16.0).abs() < 0.1));

    let card_r = Rect::new(24.0, 24.0, 360.0, 180.0);
    draw_interactive_surface(&mut dl, &theme, card_r, 12.0, Point::new(160.0, 90.0), Elevation::Z2Card);
    draw_hud_spotlight(&mut dl, &theme, Rect::new(400.0, 24.0, 320.0, 180.0), 12.0, Point::new(500.0, 90.0));
    assert!(
        dl.fx_cmds
            .iter()
            .filter(|inst| (inst.params[0] - 17.0).abs() < 0.1)
            .count()
            == 2
    );

    // High Contrast disables decorative Mode 16 backdrop cleanly.
    let mut hc_dl = DrawList::new(800.0, 600.0, 1.0);
    draw_atmospheric_backdrop(&mut hc_dl, &Theme::high_contrast(), Rect::new(0.0, 0.0, 800.0, 600.0), 0.0, false);
    assert!(hc_dl.fx_cmds.is_empty());

    // Typography measure clamping & semantic constructors
    assert!(style_display(&theme, None).size > style_overline(&theme, None).size);
    let prose_h = draw_prose(
        &mut dl,
        &mut text,
        &mut atlas,
        &theme,
        Rect::new(24.0, 220.0, 1100.0, 120.0),
        "A long paragraph clamped to a comfortable reading measure across wide desktop viewports so the reader's eye tracks effortlessly from line end back to line start.",
        None,
    );
    assert!(prose_h > 20.0 && PROSE_MAX_MEASURE_DP <= 680.0);

    // States: empty, error, skeleton, cadence-aware freshness badge
    let empty_btn = draw_empty_state(
        &mut dl,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        Rect::new(24.0, 360.0, 340.0, 210.0),
        &EmptyStateConfig::new(CoreIcon::Search, "No results", "Try another query.")
            .with_action("Reset"),
        true,
    );
    assert!(!empty_btn.is_empty());

    let retry_btn = draw_error_state(
        &mut dl,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        Rect::new(380.0, 360.0, 380.0, 180.0),
        &ErrorStateConfig::new("Sync paused", "Remote state is out of date.")
            .with_code("ERR_TIMEOUT")
            .with_recovery("Retry"),
        false,
    );
    assert!(!retry_btn.is_empty());

    draw_skeleton_lines(&mut dl, &theme, Rect::new(780.0, 360.0, 260.0, 120.0), 4, 14.0, 10.0, 0.35);

    assert_eq!(FreshnessState::from_age(0.4, 1.0, true), FreshnessState::Live);
    assert_eq!(FreshnessState::from_age(2.5, 1.0, true), FreshnessState::Aging);
    assert_eq!(FreshnessState::from_age(6.0, 1.0, true), FreshnessState::Stale);
    assert_eq!(FreshnessState::from_age(0.1, 1.0, false), FreshnessState::Disconnected);

    let badge_r = draw_freshness_badge(
        &mut dl,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        Point::new(780.0, 500.0),
        FreshnessState::Live,
        Some("0.4s"),
    );
    assert!(badge_r.w > 40.0 && badge_r.h >= 22.0);

    // Command Palette filtering, keyboard nav, Enter execution, Escape close, and opaque Z3 shell
    let items = vec![
        CommandPaletteItem::new("ov", "Go to Overview", "NAV").with_shortcut("1"),
        CommandPaletteItem::new("sh", "Open Shader Workbench", "NAV").with_shortcut("3"),
        CommandPaletteItem::new("m_ice", "Switch Mood: Calm Ice", "THEME").with_keywords("cyan"),
    ];
    let mut state = CommandPaletteState::new();
    state.open(&items);
    let layout = draw_command_palette(
        &mut dl,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        vp,
        &items,
        &mut state,
        Point::new(640.0, 220.0),
        0.016,
    );
    assert_eq!(layout.row_rects.len(), 3);
    assert!(
        dl.sdf_cmds.iter().any(|s| (s.rect[2] - layout.panel_rect.w).abs() < 1.0
            && (s.rect[3] - layout.panel_rect.h).abs() < 1.0
            && s.color_top[3] >= 0.999),
        "command palette Z3 shell must stay opaque (alpha = 1.0)"
    );

    // Typing "ice" filters down to the Calm Ice item and Enter executes index 2.
    let _ = handle_command_palette_event(
        &UiEvent::TextInput { text: "ice".into() },
        &items,
        &mut state,
        &layout,
    );
    assert_eq!(state.filtered_indices(), &[2]);
    let chosen = handle_command_palette_event(
        &UiEvent::KeyDown {
            key: Key::Named(NamedKey::Enter),
            mods: vellum_core::Modifiers::default(),
        },
        &items,
        &mut state,
        &layout,
    );
    assert_eq!(chosen, Some(2));
    assert!(!state.open);

    // Escape dismisses without executing.
    state.open(&items);
    let esc_res = handle_command_palette_event(
        &UiEvent::KeyDown {
            key: Key::Named(NamedKey::Escape),
            mods: vellum_core::Modifiers::default(),
        },
        &items,
        &mut state,
        &layout,
    );
    assert_eq!(esc_res, None);
    assert!(!state.open);

    // Empty query result still renders cleanly without panicking.
    state.open(&items);
    let _ = handle_command_palette_event(
        &UiEvent::TextInput { text: "zzzznomatch".into() },
        &items,
        &mut state,
        &layout,
    );
    assert!(state.filtered_indices().is_empty());
    let empty_layout = draw_command_palette(
        &mut dl,
        &mut text,
        &mut atlas,
        &icons,
        &theme,
        vp,
        &items,
        &mut state,
        Point::ZERO,
        0.016,
    );
    assert!(empty_layout.row_rects.is_empty());

    let rgba = renderer
        .render_headless_rgba(1280, 800, 1.0, theme.palette.canvas, &dl, &mut atlas, 1.0)
        .expect("headless render of formidable primitives");
    assert_eq!(rgba.len(), 1280 * 800 * 4);
}

#[test]
fn empty_state_without_panel_velvet_palette_borderless_and_fitted_hud_badge() {
    use vellum_widgets::{
        CommandPaletteItem, CommandPaletteState, EmptyStateConfig, draw_command_palette,
        draw_empty_state, draw_hud_badge_fitted,
    };

    let mut text = test_text_engine();
    let mut atlas = TextureAtlas::new(512, 512);
    let icons = IconRegistry::new();
    let velvet = Theme::velvet_dark();
    let vp = Rect::new(0.0, 0.0, 960.0, 640.0);

    // 1. EmptyStateConfig::without_panel() omits outer Z1Pane panel while drawing CTA.
    let mut dl_empty = DrawList::new(vp.w, vp.h, 1.0);
    let r = Rect::new(40.0, 40.0, 360.0, 220.0);
    let btn = draw_empty_state(
        &mut dl_empty,
        &mut text,
        &mut atlas,
        &icons,
        &velvet,
        r,
        &EmptyStateConfig::new(CoreIcon::Info, "Nothing here", "Create an item to begin.")
            .with_action("Create")
            .without_panel(),
        false,
    );
    assert!(!btn.is_empty());
    assert!(
        !dl_empty
            .sdf_cmds
            .iter()
            .any(|s| (s.rect[2] - r.w).abs() < 1.0 && (s.rect[3] - r.h).abs() < 1.0),
        "without_panel() must not emit an outer Z1Pane SDF panel matching rect"
    );

    // 2. CommandPalette on borderless Velvet Dark keeps border_width == 0.0 and alpha == 1.0.
    let items = vec![CommandPaletteItem::new("a", "Jump to #corner", "NAV")];
    let mut state = CommandPaletteState::new();
    state.open(&items);
    let mut dl_pal = DrawList::new(vp.w, vp.h, 1.0);
    let pal_layout = draw_command_palette(
        &mut dl_pal,
        &mut text,
        &mut atlas,
        &icons,
        &velvet,
        vp,
        &items,
        &mut state,
        Point::ZERO,
        0.016,
    );
    let shell_cmd = dl_pal
        .sdf_cmds
        .iter()
        .find(|s| {
            (s.rect[2] - pal_layout.panel_rect.w).abs() < 1.0
                && (s.rect[3] - pal_layout.panel_rect.h).abs() < 1.0
        })
        .expect("expected command palette shell SDF command");
    assert!(shell_cmd.color_top[3] >= 0.999, "palette shell must stay opaque");
    assert!(
        shell_cmd.sheen_params[2] <= 0.001,
        "borderless Velvet Dark palette shell must not synthesize a dark border (got {})",
        shell_cmd.sheen_params[2]
    );

    // 3. draw_hud_badge_fitted clamps badge width cleanly within max_width.
    let jarvis = Theme::jarvis_calm();
    let mut dl_hud = DrawList::new(vp.w, vp.h, 1.0);
    let fitted = draw_hud_badge_fitted(
        &mut dl_hud,
        &mut text,
        &mut atlas,
        &icons,
        &jarvis,
        Point::new(20.0, 20.0),
        "cp-pend-101 · NEEDS GREENLIGHT EXTENDED",
        jarvis.palette.warning,
        None,
        140.0,
    );
    assert!(
        fitted.w <= 140.01,
        "fitted HUD badge must not exceed max_width=140.0 (got {})",
        fitted.w
    );
}
