use std::time::Instant;

use vellum_core::{CornerRadii, CursorKind, Key, Modifiers, MouseButton, NamedKey, Point, Rect, Size, UiEvent};
use vellum_render::{CoreIcon, DrawList, IconId, Renderer, TextureAtlas};
use vellum_theme::{Elevation, Theme};
use vellum_widgets::{
    AVATAR_STACK_STEP_RATIO, AvatarPresence, AvatarRingConfig, CONTEXT_MENU_ITEM_HEIGHT,
    CONTEXT_MENU_PADDING, CONTEXT_MENU_SEPARATOR_HEIGHT, CONTEXT_MENU_VIEWPORT_MARGIN,
    CONTEXT_MENU_WIDTH, CheckboxState, ClipboardShortcut, ContextMenuItem, DEFAULT_TOUCH_SLOP,
    DeviceKind, InlineHighlightSpan, MAX_AVATAR_STACK, PopoverPlacement, ScrollAlign, ScrollArea,
    ScrollAreaConfig, ScrollAreaState, SliderConfig, SliderState, SplitPane, SplitPaneConfig,
    SplitPaneState, TextInputAction, TextInputState, ToggleState, TouchScrollRouter,
    TouchTapResult, UNDO_CAPACITY, VirtualList, VirtualListState, avatar_stack_step,
    clamp_popover_rect, device_status_icons_width, draw_avatar_ring, draw_avatar_stack,
    draw_avatar_with_devices, draw_card, draw_checkbox_box, draw_context_menu_surface,
    draw_device_status_icons, draw_divider, draw_focus_ring, draw_modal_backdrop_alpha,
    draw_panel, draw_pill, draw_progress_bar, draw_radio_circle, draw_slider, draw_toggle,
    draw_virtual_list, draw_well, grapheme_boundaries, grapheme_count, handle_slider_event,
    layout_context_menu, measure_avatar_stack_width,
};

fn rgba_at(buf: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let idx = ((y * width + x) * 4) as usize;
    [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]
}

#[test]
fn text_input_state_grapheme_cursor_selection_word_jump_undo_redo_and_utf16_ime() {
    // 1. Grapheme cluster correctness: combining mark, ZWJ family emoji, flag pairs, CRLF.
    let complex = "aé\u{0301}👨‍👩‍👧‍👦🇺🇸🇫🇷\r\nb";
    // Graphemes: "a", "é\u{0301}", "👨‍👩‍👧‍👦", "🇺🇸", "🇫🇷", "\r\n", "b" => 7 graphemes!
    assert_eq!(grapheme_count(complex), 7);
    let bounds = grapheme_boundaries(complex);
    assert_eq!(bounds.len(), 8);
    assert_eq!(&complex[bounds[0]..bounds[1]], "a");
    assert_eq!(&complex[bounds[1]..bounds[2]], "é\u{0301}");
    assert_eq!(&complex[bounds[2]..bounds[3]], "👨‍👩‍👧‍👦");
    assert_eq!(&complex[bounds[3]..bounds[4]], "🇺🇸");
    assert_eq!(&complex[bounds[4]..bounds[5]], "🇫🇷");
    assert_eq!(&complex[bounds[5]..bounds[6]], "\r\n");
    assert_eq!(&complex[bounds[6]..bounds[7]], "b");

    // 2. Grapheme-safe cursor movement, backspace, and forward delete.
    let mut st = TextInputState::new("Type here...");
    st.focused = true;
    st.set_value("Hi 👨‍👩‍👧‍👦 café 🇺🇸🇫🇷!");
    assert_eq!(st.cursor_byte(), st.value.len());

    // Move left over '!' and backspace deletes '🇫🇷' as ONE grapheme (not half a flag!).
    st.move_left(false);
    assert!(st.backspace());
    assert_eq!(st.value, "Hi 👨‍👩‍👧‍👦 café 🇺🇸!");

    // Delete forward removes '!' cleanly.
    assert!(st.delete_forward());
    assert_eq!(st.value, "Hi 👨‍👩‍👧‍👦 café 🇺🇸");

    // Move to just after ZWJ family emoji and backspace removes whole family in one press.
    let after_family = "Hi 👨‍👩‍👧‍👦".len();
    st.set_cursor_byte(after_family, false);
    assert!(st.backspace());
    assert_eq!(st.value, "Hi  café 🇺🇸");

    // 3. Word-jump navigation & selection via handle_event (Ctrl+Left/Right, Ctrl+Shift+Left/Right, Ctrl+Backspace/Delete).
    let mut ed = TextInputState::new("Message");
    ed.focused = true;
    for ch in "hello brave new world".chars() {
        let act = ed.handle_event(
            &UiEvent::TextInput {
                text: ch.to_string(),
            },
            false,
        );
        assert_eq!(act, TextInputAction::Changed);
    }
    assert_eq!(ed.value, "hello brave new world");
    // All single-char typing coalesced into 1 undo snapshot!
    assert_eq!(ed.undo_len(), 1);

    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    let ctrl_shift = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::NONE
    };

    // Ctrl+Shift+Left selects "world".
    ed.handle_event(
        &UiEvent::KeyDown {
            key: Key::Named(NamedKey::ArrowLeft),
            mods: ctrl_shift,
        },
        false,
    );
    assert_eq!(ed.selected_text(), Some("world"));

    // Replace selection with "vellum".
    assert!(ed.replace_selection("vellum"));
    assert_eq!(ed.value, "hello brave new vellum");

    // Ctrl+Backspace deletes "vellum".
    assert_eq!(
        ed.handle_event(
            &UiEvent::KeyDown {
                key: Key::Named(NamedKey::Backspace),
                mods: ctrl,
            },
            false,
        ),
        TextInputAction::Changed
    );
    assert_eq!(ed.value, "hello brave new ");

    // Home, then Ctrl+Right jumps past "hello", then Ctrl+Delete deletes " brave".
    ed.handle_event(
        &UiEvent::KeyDown {
            key: Key::Named(NamedKey::Home),
            mods: Modifiers::NONE,
        },
        false,
    );
    ed.handle_event(
        &UiEvent::KeyDown {
            key: Key::Named(NamedKey::ArrowRight),
            mods: ctrl,
        },
        false,
    );
    assert_eq!(ed.cursor_byte(), "hello".len());
    assert_eq!(
        ed.handle_event(
            &UiEvent::KeyDown {
                key: Key::Named(NamedKey::Delete),
                mods: ctrl,
            },
            false,
        ),
        TextInputAction::Changed
    );
    assert_eq!(ed.value, "hello new ");

    // Double-click selects word, triple-click selects line, drag extends selection.
    ed.set_value("alpha beta\ngamma delta");
    ed.on_pointer_click(7, 2, false);
    assert_eq!(ed.selected_text(), Some("beta"));
    ed.on_pointer_click(14, 3, false);
    assert_eq!(ed.selected_text(), Some("gamma delta"));
    ed.on_pointer_click(0, 1, false);
    ed.on_pointer_drag(5);
    assert_eq!(ed.selected_text(), Some("alpha"));

    // 4. Clipboard shortcuts via handle_event_with_clipboard + ClipboardShortcut detection.
    let copy_ev = UiEvent::KeyDown {
        key: Key::Character("c".into()),
        mods: ctrl,
    };
    assert_eq!(
        TextInputState::clipboard_shortcut(&copy_ev),
        Some(ClipboardShortcut::Copy)
    );
    let mut clip = String::new();
    ed.handle_event_with_clipboard(&copy_ev, false, || None, |s| clip = s);
    assert_eq!(clip, "alpha");

    let cut_ev = UiEvent::KeyDown {
        key: Key::Character("x".into()),
        mods: ctrl,
    };
    assert_eq!(
        ed.handle_event_with_clipboard(&cut_ev, false, || None, |s| clip = s),
        TextInputAction::Changed
    );
    assert_eq!(clip, "alpha");
    assert_eq!(ed.value, " beta\ngamma delta");

    let paste_ev = UiEvent::KeyDown {
        key: Key::Character("v".into()),
        mods: ctrl,
    };
    assert_eq!(
        ed.handle_event_with_clipboard(&paste_ev, false, || Some("ALPHA\nLINE2".into()), |_| {}),
        TextInputAction::Changed
    );
    // Single-line paste strips newlines!
    assert_eq!(ed.value, "ALPHALINE2 beta\ngamma delta");

    // 5. 64-entry undo/redo history cap + Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y.
    let mut hist = TextInputState::new("Undo test");
    hist.focused = true;
    for i in 0..80 {
        hist.replace_selection(&format!("{i}-"));
    }
    assert_eq!(hist.undo_len(), UNDO_CAPACITY);
    let after_80 = hist.value.clone();

    // Ctrl+Z undoes, Ctrl+Shift+Z redoes, Ctrl+Z undoes again, Ctrl+Y redoes.
    assert_eq!(
        hist.handle_event(
            &UiEvent::KeyDown {
                key: Key::Character("z".into()),
                mods: ctrl,
            },
            false,
        ),
        TextInputAction::Changed
    );
    assert_ne!(hist.value, after_80);
    assert!(hist.can_redo());

    assert_eq!(
        hist.handle_event(
            &UiEvent::KeyDown {
                key: Key::Character("z".into()),
                mods: ctrl_shift,
            },
            false,
        ),
        TextInputAction::Changed
    );
    assert_eq!(hist.value, after_80);

    assert!(hist.undo());
    assert_eq!(
        hist.handle_event(
            &UiEvent::KeyDown {
                key: Key::Character("y".into()),
                mods: ctrl,
            },
            false,
        ),
        TextInputAction::Changed
    );
    assert_eq!(hist.value, after_80);

    // 6. Password masking + clipboard redaction.
    let mut pwd = TextInputState::new("Password").with_password(true);
    pwd.focused = true;
    pwd.set_value("s3cr3t🚀");
    assert_eq!(pwd.masked_text(), "•••••••");
    assert_eq!(pwd.display_text(), "•••••••");
    pwd.select_all();
    assert_eq!(pwd.copy_selected(), None);
    assert_eq!(pwd.cut_selected(), None);

    // 7. IME preedit + commit_text + UTF-16 Android/iOS synchronization (with surrogate pairs!).
    let mut ime = TextInputState::new("IME");
    ime.focused = true;
    ime.set_value("Hi 🚀!");
    // "Hi " = 3 UTF-16 units, "🚀" = 2 UTF-16 units (surrogate pair), "!" = 1 => total 6 UTF-16 units.
    assert_eq!(ime.cursor_utf16(), 6);
    ime.sync_from_ime_utf16("Hi 🚀!".into(), 5); // right after 🚀
    assert_eq!(ime.cursor_byte(), "Hi 🚀".len());
    assert_eq!(ime.cursor_utf16(), 5);

    ime.set_preedit("日本".into(), Some((0, 6)));
    assert_eq!(ime.display_text(), "Hi 🚀日本!");
    ime.commit_text("語");
    assert!(ime.preedit.is_none());
    assert_eq!(ime.value, "Hi 🚀語!");

    // 8. Enter / Shift+Enter / Escape + auto-scroll + inline highlights.
    let shift = Modifiers {
        shift: true,
        ..Modifiers::NONE
    };
    assert_eq!(
        ime.handle_event(
            &UiEvent::KeyDown {
                key: Key::Named(NamedKey::Enter),
                mods: Modifiers::NONE,
            },
            false,
        ),
        TextInputAction::Submitted
    );
    assert_eq!(
        ime.handle_event(
            &UiEvent::KeyDown {
                key: Key::Named(NamedKey::Enter),
                mods: shift,
            },
            true,
        ),
        TextInputAction::Changed
    );
    assert!(ime.value.contains('\n'));
    assert_eq!(
        ime.handle_event(
            &UiEvent::KeyDown {
                key: Key::Named(NamedKey::Escape),
                mods: Modifiers::NONE,
            },
            true,
        ),
        TextInputAction::Cancelled
    );

    ime.ensure_cursor_visible(260.0, 140.0, 20.0, 200.0, 100.0, 12.0);
    assert!((ime.scroll_x - 72.0).abs() < 1e-3);
    assert!((ime.scroll_y - 60.0).abs() < 1e-3);

    let theme = Theme::velvet_dark();
    ime.set_highlights(vec![InlineHighlightSpan::new(
        0,
        2,
        theme.palette.primary,
        Some(theme.palette.selection),
    )]);
    assert_eq!(ime.highlights.len(), 1);
}

#[test]
fn virtual_list_handles_100_000_rows_in_o_visible_time() {
    let viewport = Rect::new(20.0, 40.0, 400.0, 500.0);

    // 1. 100,000 fixed-height rows (40dp each, total 4,000,000dp)
    let mut fixed = VirtualListState::uniform(100_000, 40.0).with_overscan(2);
    assert_eq!(fixed.len(), 100_000);
    assert!((fixed.total_height() - 4_000_000.0).abs() < 1e-2);
    fixed.sync_viewport(viewport);

    // At top: 500 / 40 = 12.5 => rows 0..13 visible + 2 overscan below => 0..15 (15 rows!)
    let top_rows: Vec<_> = fixed.visible_rows(viewport).collect();
    assert_eq!(top_rows.len(), 15);
    assert_eq!(top_rows.first().unwrap().index, 0);
    assert_eq!(top_rows.last().unwrap().index, 14);
    assert_eq!(top_rows[0].rect, Rect::new(20.0, 40.0, 400.0, 40.0));
    assert_eq!(top_rows[3].y_in_content, 120.0);
    assert_eq!(top_rows[3].rect, Rect::new(20.0, 160.0, 400.0, 40.0));

    // Jump directly to row 50,000 aligned at Start
    fixed.scroll_to_index(50_000, ScrollAlign::Start);
    assert!((fixed.scroll.offset - 2_000_000.0).abs() < 1e-2);
    let mid_rows: Vec<_> = fixed.visible_rows(viewport).collect();
    // 13 visible (50000..50013) + 2 above + 2 below = 17 rows out of 100,000!
    assert_eq!(mid_rows.len(), 17);
    assert_eq!(mid_rows.first().unwrap().index, 49_998);
    assert_eq!(mid_rows.last().unwrap().index, 50_014);
    let row_50k = mid_rows.iter().find(|r| r.index == 50_000).unwrap();
    assert!((row_50k.rect.y - viewport.y).abs() < 1e-2);
    assert!((row_50k.y_in_content - 2_000_000.0).abs() < 1e-2);

    // Center alignment check
    fixed.scroll_to_index(50_000, ScrollAlign::Center);
    let row_50k_center = fixed
        .visible_rows(viewport)
        .find(|r| r.index == 50_000)
        .unwrap();
    let expected_center_y = viewport.y + (viewport.h - 40.0) * 0.5;
    assert!((row_50k_center.rect.y - expected_center_y).abs() < 1e-2);

    // Verify draw_virtual_list ONLY invokes callback for visible + overscan rows and draws scrollbar
    let theme = Theme::velvet_dark();
    let mut dl = DrawList::new(600.0, 600.0, 1.0);
    let mut drawn_indices = Vec::new();
    let sb_layout = draw_virtual_list(&mut dl, &theme, viewport, &mut fixed, |list, row| {
        drawn_indices.push(row.index);
        list.rect(row.rect, theme.palette.card);
    });
    assert!(drawn_indices.len() <= 20, "must only draw visible+overscan, drew {}", drawn_indices.len());
    assert!(drawn_indices.contains(&50_000));
    assert!(sb_layout.thumb_rect.is_some());

    // 2. 20,000 variable-height rows (heights cycling 28..=92dp with 4dp row gap)
    let var_heights: Vec<f32> = (0..20_000).map(|i| 28.0 + ((i % 9) as f32) * 8.0).collect();
    let expected_sum: f32 = var_heights.iter().sum::<f32>() + (19_999.0 * 4.0);
    let mut variable = VirtualListState::variable(var_heights)
        .with_row_gap(4.0)
        .with_overscan(2);
    assert_eq!(variable.len(), 20_000);
    assert!((variable.total_height() - expected_sum).abs() < 1.0);
    variable.sync_viewport(viewport);

    // Scroll to row 12,345 aligned at End
    variable.scroll_to_index(12_345, ScrollAlign::End);
    let (y_12345, h_12345) = variable.row_metrics(12_345).unwrap();
    let vis_var: Vec<_> = variable.visible_rows(viewport).collect();
    assert!(
        vis_var.len() <= 25,
        "expected O(visible) rows for 20k variable list, got {}",
        vis_var.len()
    );
    let r_target = vis_var.iter().find(|r| r.index == 12_345).unwrap();
    assert!((r_target.y_in_content - y_12345).abs() < 1e-2);
    assert!((r_target.rect.h - h_12345).abs() < 1e-2);
    assert!((r_target.rect.bottom() - viewport.bottom()).abs() < 1e-2);

    // Dynamic height mutation & append stay consistent
    let before_total = variable.total_height();
    variable.set_row_height(12_345, h_12345 + 50.0);
    assert!((variable.total_height() - (before_total + 50.0)).abs() < 1e-1);
    variable.push_row_height(64.0);
    assert_eq!(variable.len(), 20_001);

    // O(visible) timing proof: 1,000 queries across 100k fixed + 20k variable must complete fast.
    let start = Instant::now();
    let mut acc = 0usize;
    for i in 0..1_000usize {
        fixed.scroll.offset = (i as f32) * 3_500.0;
        acc += fixed.visible_rows(viewport).count();
        variable.scroll.offset = (i as f32) * 1_000.0;
        acc += variable.visible_rows(viewport).count();
    }
    let elapsed = start.elapsed();
    assert!(acc > 0);
    assert!(
        elapsed.as_millis() < 250,
        "2,000 virtualized visible_rows queries took {elapsed:?} (expected O(visible) << 250ms)"
    );

    // Event routing check via VirtualList::handle_event
    assert!(!VirtualList::handle_event(
        &UiEvent::PointerMove { x: 100.0, y: 100.0 },
        viewport,
        &mut fixed
    ));
    assert!(VirtualList::handle_event(
        &UiEvent::Scroll { dx: 0.0, dy: 40.0 },
        viewport,
        &mut fixed
    ));
}

#[test]
fn scroll_area_scrollbar_thumb_and_jump_fab_threshold() {
    let viewport = Rect::new(0.0, 0.0, 320.0, 400.0);
    let config = ScrollAreaConfig::default();
    let mut state = ScrollAreaState::from_config(&config);

    // When content fits within viewport, thumb is None and jump FAB is false.
    let fit = ScrollArea::layout(viewport, 300.0, &config, &mut state);
    assert!(!fit.scrollable);
    assert!(fit.thumb_rect.is_none());
    assert!(!fit.show_jump_fab);

    // Overflowing content (2000dp in 400dp viewport): max_offset = 1600dp.
    let layout = ScrollArea::layout(viewport, 2000.0, &config, &mut state);
    assert!(layout.scrollable);
    let thumb = layout.thumb_rect.expect("scrollbar thumb must be present");
    assert!(thumb.h >= config.scrollbar_min_thumb);
    assert!((thumb.y - layout.track_rect.y).abs() < 1e-3);
    // Distance from bottom is 1600 > 96 => show_jump_fab = true.
    assert!(layout.show_jump_fab);

    // Exact 96dp FAB threshold test:
    // At distance_from_bottom == 96.0 -> false; at 96.5 -> true; at 95.5 -> false.
    state.scroll.offset = 1600.0 - 96.0;
    let at_96 = ScrollArea::layout(viewport, 2000.0, &config, &mut state);
    assert!(!at_96.show_jump_fab, "distance == 96.0 must NOT show jump FAB (> 96dp rule)");

    state.scroll.offset = 1600.0 - 96.5;
    let above_96 = ScrollArea::layout(viewport, 2000.0, &config, &mut state);
    assert!(above_96.show_jump_fab, "distance == 96.5 must show jump FAB");

    state.scroll.offset = 1600.0 - 40.0;
    let near_bottom = ScrollArea::layout(viewport, 2000.0, &config, &mut state);
    assert!(!near_bottom.show_jump_fab);

    // Very tall content (50,000dp) clamps thumb height to scrollbar_min_thumb (28dp).
    let huge = ScrollArea::layout(viewport, 50_000.0, &config, &mut state);
    let huge_thumb = huge.thumb_rect.unwrap();
    assert!((huge_thumb.h - config.scrollbar_min_thumb).abs() < 1e-3);

    // Interactive scrollbar drag moves scroll offset cleanly from top to bottom.
    state.scroll_to_top();
    let top_layout = ScrollArea::layout(viewport, 2000.0, &config, &mut state);
    let top_thumb = top_layout.thumb_rect.unwrap();
    assert!(ScrollArea::handle_event(
        &UiEvent::PointerDown {
            x: top_thumb.center().x,
            y: top_thumb.center().y,
            button: MouseButton::Left,
        },
        &top_layout,
        &config,
        &mut state,
    ));
    assert!(state.scrollbar_dragging);
    assert!(ScrollArea::handle_event(
        &UiEvent::PointerMove {
            x: top_thumb.center().x,
            y: top_layout.track_rect.bottom(),
        },
        &top_layout,
        &config,
        &mut state,
    ));
    assert!((state.offset() - 1600.0).abs() < 1.0);
    assert!(ScrollArea::handle_event(
        &UiEvent::PointerUp {
            x: top_thumb.center().x,
            y: top_layout.track_rect.bottom(),
            button: MouseButton::Left,
        },
        &top_layout,
        &config,
        &mut state,
    ));
    assert!(!state.scrollbar_dragging);
}

#[test]
fn split_pane_dragging_respects_min_bounds_and_cursor() {
    let bounds = Rect::new(0.0, 0.0, 1000.0, 600.0);
    let cfg = SplitPaneConfig::horizontal(200.0, 250.0).with_divider_thickness(6.0);
    let mut state = SplitPaneState::new(0.5);

    let r0 = SplitPane::layout(bounds, &cfg, &state);
    assert!((r0.first.w + r0.divider.w + r0.second.w - 1000.0).abs() < 1e-3);
    assert!((r0.first.w - 497.0).abs() < 1e-3);

    // Pointer away from divider => Default cursor.
    let c_away = SplitPane::handle_event(
        &UiEvent::PointerMove { x: 50.0, y: 100.0 },
        bounds,
        &cfg,
        &mut state,
    );
    assert_eq!(c_away, CursorKind::Default);
    assert!(!state.hovered);

    // Hover over divider => ResizeH cursor.
    let div_cx = r0.divider.center().x;
    let c_hover = SplitPane::handle_event(
        &UiEvent::PointerMove {
            x: div_cx,
            y: 200.0,
        },
        bounds,
        &cfg,
        &mut state,
    );
    assert_eq!(c_hover, CursorKind::ResizeH);
    assert!(state.hovered);

    // Start drag on divider and drag far left (x = 10.0): must clamp at min_first (200.0).
    let c_down = SplitPane::handle_event(
        &UiEvent::PointerDown {
            x: div_cx,
            y: 200.0,
            button: MouseButton::Left,
        },
        bounds,
        &cfg,
        &mut state,
    );
    assert_eq!(c_down, CursorKind::ResizeH);
    assert!(state.dragging);

    let c_drag_left = SplitPane::handle_event(
        &UiEvent::PointerMove { x: 10.0, y: 200.0 },
        bounds,
        &cfg,
        &mut state,
    );
    assert_eq!(c_drag_left, CursorKind::ResizeH);
    let r_left = SplitPane::layout(bounds, &cfg, &state);
    assert!((r_left.first.w - 200.0).abs() < 1e-2);
    assert!(r_left.second.w >= 250.0);

    // Drag far right (x = 990.0): must clamp so second pane >= min_second (250.0).
    SplitPane::handle_event(
        &UiEvent::PointerMove {
            x: 990.0,
            y: 200.0,
        },
        bounds,
        &cfg,
        &mut state,
    );
    let r_right = SplitPane::layout(bounds, &cfg, &state);
    assert!((r_right.second.w - 250.0).abs() < 1e-2);
    assert!((r_right.first.w - (1000.0 - 6.0 - 250.0)).abs() < 1e-2);

    // Release pointer away from divider => stops dragging and restores Default cursor.
    let c_up = SplitPane::handle_event(
        &UiEvent::PointerUp {
            x: 20.0,
            y: 200.0,
            button: MouseButton::Left,
        },
        bounds,
        &cfg,
        &mut state,
    );
    assert!(!state.dragging);
    assert_eq!(c_up, CursorKind::Default);

    // Vertical split pane returns ResizeV and enforces vertical min bounds.
    let v_cfg = SplitPaneConfig::vertical(100.0, 150.0).with_collapsible(true);
    let mut v_state = SplitPaneState::new(0.5);
    let vr0 = SplitPane::layout(bounds, &v_cfg, &v_state);
    assert_eq!(
        SplitPane::handle_event(
            &UiEvent::PointerDown {
                x: 300.0,
                y: vr0.divider.center().y,
                button: MouseButton::Left,
            },
            bounds,
            &v_cfg,
            &mut v_state,
        ),
        CursorKind::ResizeV
    );
    // Collapsible mode collapses first pane when dragged past min_first * 0.5 (50dp).
    SplitPane::handle_event(
        &UiEvent::PointerMove { x: 300.0, y: 20.0 },
        bounds,
        &v_cfg,
        &mut v_state,
    );
    let vr_collapsed = SplitPane::layout(bounds, &v_cfg, &v_state);
    assert!(v_state.collapsed_first);
    assert_eq!(vr_collapsed.first.h, 0.0);
}

#[test]
fn popover_and_context_menu_clamp_to_viewport_edges() {
    let viewport = Rect::new(0.0, 0.0, 800.0, 600.0);
    let margin = 8.0;
    let pop_size = Size::new(220.0, 140.0);

    // 1. Anchor near bottom edge with BottomStart flips cleanly above anchor!
    let bottom_anchor = Rect::new(100.0, 540.0, 80.0, 32.0);
    let flipped_up = clamp_popover_rect(
        bottom_anchor,
        pop_size,
        viewport,
        margin,
        PopoverPlacement::BottomStart,
    );
    assert!(flipped_up.bottom() <= bottom_anchor.y);
    assert!(flipped_up.y >= viewport.y + margin);
    assert!(flipped_up.right() <= viewport.right() - margin);

    // 2. Anchor near top edge with TopEnd flips cleanly below anchor!
    let top_anchor = Rect::new(650.0, 12.0, 80.0, 28.0);
    let flipped_down = clamp_popover_rect(
        top_anchor,
        pop_size,
        viewport,
        margin,
        PopoverPlacement::TopEnd,
    );
    assert!(flipped_down.y >= top_anchor.bottom());
    assert!(flipped_down.bottom() <= viewport.bottom() - margin);
    assert!(flipped_down.x >= viewport.x + margin);

    // 3. Anchor near right edge with Right flips to Left!
    let right_anchor = Rect::new(720.0, 200.0, 60.0, 40.0);
    let flipped_left = clamp_popover_rect(
        right_anchor,
        pop_size,
        viewport,
        margin,
        PopoverPlacement::Right,
    );
    assert!(flipped_left.right() <= right_anchor.x);
    assert!(flipped_left.x >= viewport.x + margin);

    // 4. Anchor near left edge with Left flips to Right!
    let left_anchor = Rect::new(16.0, 200.0, 60.0, 40.0);
    let flipped_right = clamp_popover_rect(
        left_anchor,
        pop_size,
        viewport,
        margin,
        PopoverPlacement::Left,
    );
    assert!(flipped_right.x >= left_anchor.right());
    assert!(flipped_right.right() <= viewport.right() - margin);

    // 5. Extreme out-of-bounds anchor still clamps strictly within margins.
    for placement in [
        PopoverPlacement::BottomStart,
        PopoverPlacement::BottomEnd,
        PopoverPlacement::TopStart,
        PopoverPlacement::TopEnd,
        PopoverPlacement::Right,
        PopoverPlacement::Left,
    ] {
        let clamped = clamp_popover_rect(
            Rect::new(900.0, 700.0, 10.0, 10.0),
            pop_size,
            viewport,
            margin,
            placement,
        );
        assert!(clamped.x >= viewport.x + margin - 1e-3);
        assert!(clamped.y >= viewport.y + margin - 1e-3);
        assert!(clamped.right() <= viewport.right() - margin + 1e-3);
        assert!(clamped.bottom() <= viewport.bottom() - margin + 1e-3);
    }

    // 6. Context menu geometry & clamping at bottom-right corner (795, 595).
    let items = vec![
        ContextMenuItem::new("copy", "Copy")
            .with_icon(CoreIcon::Copy)
            .with_shortcut("Ctrl+C"),
        ContextMenuItem::new("edit", "Edit")
            .with_icon(IconId::Core(CoreIcon::Edit))
            .with_separator_after(true),
        ContextMenuItem::new("delete", "Delete")
            .with_icon(CoreIcon::Trash)
            .with_danger(true),
    ];
    let expected_h = CONTEXT_MENU_PADDING * 2.0
        + 3.0 * CONTEXT_MENU_ITEM_HEIGHT
        + CONTEXT_MENU_SEPARATOR_HEIGHT;

    let (menu_rect, item_rects) = layout_context_menu(Point::new(795.0, 595.0), &items, viewport);
    assert_eq!(menu_rect.w, CONTEXT_MENU_WIDTH);
    assert!((menu_rect.h - expected_h).abs() < 1e-3);
    assert!(menu_rect.x >= viewport.x + CONTEXT_MENU_VIEWPORT_MARGIN - 1e-3);
    assert!(menu_rect.y >= viewport.y + CONTEXT_MENU_VIEWPORT_MARGIN - 1e-3);
    assert!(menu_rect.right() <= viewport.right() - CONTEXT_MENU_VIEWPORT_MARGIN + 1e-3);
    assert!(menu_rect.bottom() <= viewport.bottom() - CONTEXT_MENU_VIEWPORT_MARGIN + 1e-3);

    assert_eq!(item_rects.len(), 3);
    assert_eq!(item_rects[0].h, CONTEXT_MENU_ITEM_HEIGHT);
    assert!((item_rects[1].y - item_rects[0].bottom()).abs() < 1e-3);
    assert!((item_rects[2].y - (item_rects[1].bottom() + CONTEXT_MENU_SEPARATOR_HEIGHT)).abs() < 1e-3);
}

#[test]
fn slider_toggle_checkbox_and_avatar_stack_geometry() {
    // Slider drag + step snapping
    let rect = Rect::new(100.0, 20.0, 216.0, 24.0);
    let cfg = SliderConfig::range(0.0, 100.0).with_step(10.0);
    let mut sl = SliderState::new(0.0);
    assert!(handle_slider_event(
        &UiEvent::PointerDown {
            x: 208.0, // exact midpoint of 108..308 usable range
            y: 32.0,
            button: MouseButton::Left,
        },
        rect,
        &cfg,
        &mut sl,
    ));
    assert!((sl.value - 50.0).abs() < 1e-3);
    assert!((sl.normalized(&cfg) - 0.5).abs() < 1e-3);
    assert!(sl.dragging);

    // Drag to far right snaps to 100
    assert!(handle_slider_event(
        &UiEvent::PointerMove { x: 400.0, y: 32.0 },
        rect,
        &cfg,
        &mut sl,
    ));
    assert!((sl.value - 100.0).abs() < 1e-3);

    // Toggle spring settles cleanly
    let mut toggle = ToggleState::new(false);
    toggle.toggle();
    assert!(toggle.on);
    for _ in 0..80 {
        toggle.step(1.0 / 60.0, false);
    }
    assert!((toggle.thumb.value - 1.0).abs() < 0.01);

    // Checkbox tri-state toggle
    let mut cb = CheckboxState::Indeterminate;
    assert!(cb.is_indeterminate());
    cb.toggle();
    assert!(cb.is_checked());
    cb.toggle();
    assert!(!cb.is_checked());

    // Avatar stack cap (MAX = 3, STEP_RATIO = 0.65) and device status width
    assert_eq!(MAX_AVATAR_STACK, 3);
    assert!((AVATAR_STACK_STEP_RATIO - 0.65).abs() < 1e-6);
    assert!((avatar_stack_step(20.0) - 13.0).abs() < 1e-4);
    assert!((measure_avatar_stack_width(3, 20.0) - 46.0).abs() < 1e-4);
    assert!(device_status_icons_width(&[DeviceKind::Desktop, DeviceKind::Mobile], 12.0, true) > 20.0);
}

#[test]
fn headless_gpu_renders_surfaces_and_controls_across_all_4_themes() {
    let mut renderer = Renderer::new_headless(256).expect("Renderer::new_headless failed");
    let mut atlas = TextureAtlas::new(256, 256);

    // Upload a tiny sample avatar image into the atlas to exercise image_cover in draw_avatar_ring.
    let mut avatar_px = vec![0u8; 16 * 16 * 4];
    for px in avatar_px.as_chunks_mut::<4>().0 {
        *px = [180, 140, 220, 255];
    }
    assert!(atlas.insert_named_rgba("user:alice", 16, 16, &avatar_px).is_some());

    let themes = [
        Theme::velvet_dark(),
        Theme::daylight_paper(),
        Theme::obsidian_studio(),
        Theme::high_contrast(),
    ];

    let w = 480u32;
    let h = 360u32;
    let mut rendered_frames: Vec<(&str, Vec<u8>)> = Vec::with_capacity(4);
    let mut sample_panel_pixels: Vec<[u8; 4]> = Vec::with_capacity(4);
    let mut sample_accent_pixels: Vec<[u8; 4]> = Vec::with_capacity(4);

    for theme in &themes {
        let mut dl = DrawList::new(w as f32, h as f32, 1.0);

        // 1. Spatial panels, well, card, pill, divider, focus ring
        draw_panel(&mut dl, theme, Rect::new(16.0, 16.0, 210.0, 160.0), Elevation::Z1Pane);
        draw_well(&mut dl, theme, Rect::new(28.0, 28.0, 186.0, 56.0), theme.radii.well);
        draw_card(&mut dl, theme, Rect::new(28.0, 96.0, 186.0, 68.0));
        draw_pill(
            &mut dl,
            theme,
            Rect::new(244.0, 16.0, 104.0, 28.0),
            theme.palette.primary,
            theme.palette.primary_deep,
        );
        draw_divider(&mut dl, theme, Rect::new(244.0, 54.0, 216.0, 2.0), false);
        draw_divider(&mut dl, theme, Rect::new(234.0, 16.0, 2.0, 160.0), true);
        draw_focus_ring(
            &mut dl,
            theme,
            Rect::new(364.0, 16.0, 96.0, 28.0),
            CornerRadii::all(theme.radii.control),
        );

        // 2. Avatars, avatar stack, device status icons, avatar with devices
        draw_avatar_ring(
            &mut dl,
            &atlas,
            theme,
            Some("user:alice"),
            Rect::new(244.0, 68.0, 40.0, 40.0),
            &AvatarRingConfig::default()
                .with_halo(theme.palette.glow_primary)
                .with_presence(AvatarPresence::Online),
        );
        let stack_w = draw_avatar_stack(
            &mut dl,
            &atlas,
            theme,
            &["user:alice", "user:bob", "user:carol", "user:dave"],
            4,
            304.0,
            76.0,
            24.0,
            2.0,
            None,
        );
        assert!((stack_w - measure_avatar_stack_width(3, 24.0)).abs() < 1e-3);

        draw_device_status_icons(
            &mut dl,
            &mut atlas,
            theme,
            376.0,
            80.0,
            14.0,
            &[
                (DeviceKind::Desktop, AvatarPresence::Online),
                (DeviceKind::Tablet, AvatarPresence::Idle),
                (DeviceKind::Mobile, AvatarPresence::Dnd),
                (DeviceKind::Web, AvatarPresence::Offline),
            ],
            Some(theme.palette.pane),
        );
        draw_avatar_with_devices(
            &mut dl,
            &mut atlas,
            theme,
            Some("user:alice"),
            Rect::new(244.0, 122.0, 40.0, 40.0),
            &AvatarRingConfig::default(),
            &[
                (DeviceKind::Desktop, AvatarPresence::Online),
                (DeviceKind::Mobile, AvatarPresence::Idle),
                (DeviceKind::Tablet, AvatarPresence::Online),
            ],
        );

        // 3. Controls: toggle (off + on), checkbox (unchecked/checked/indeterminate), radio, slider, progress bar
        let toggle_off = ToggleState::new(false);
        let toggle_on = ToggleState::new(true);
        draw_toggle(&mut dl, theme, Rect::new(16.0, 196.0, 48.0, 26.0), &toggle_off, false, false);
        draw_toggle(&mut dl, theme, Rect::new(76.0, 196.0, 48.0, 26.0), &toggle_on, true, false);

        draw_checkbox_box(&mut dl, &mut atlas, theme, Rect::new(140.0, 198.0, 22.0, 22.0), false, false, false, false);
        draw_checkbox_box(&mut dl, &mut atlas, theme, Rect::new(170.0, 198.0, 22.0, 22.0), true, false, false, false);
        draw_checkbox_box(&mut dl, &mut atlas, theme, Rect::new(200.0, 198.0, 22.0, 22.0), false, true, true, false);

        draw_radio_circle(&mut dl, theme, Rect::new(238.0, 198.0, 22.0, 22.0), false, false, false);
        draw_radio_circle(&mut dl, theme, Rect::new(268.0, 198.0, 22.0, 22.0), true, true, false);

        draw_slider(&mut dl, theme, Rect::new(16.0, 238.0, 220.0, 24.0), 0.65, true, false, false);
        draw_progress_bar(&mut dl, theme, Rect::new(16.0, 274.0, 220.0, 10.0), 0.72, None);
        draw_progress_bar(&mut dl, theme, Rect::new(16.0, 294.0, 220.0, 10.0), 0.0, Some(0.45));

        // 4. Scrollbar + split divider + overlay context menu surface + subtle modal strip
        let mut sc_state = ScrollAreaState::new();
        let sc_cfg = ScrollAreaConfig::default();
        let sc_layout = ScrollArea::layout(Rect::new(260.0, 236.0, 16.0, 96.0), 600.0, &sc_cfg, &mut sc_state);
        ScrollArea::draw_scrollbar(&mut dl, theme, &sc_layout, &sc_state);

        let sp_cfg = SplitPaneConfig::horizontal(40.0, 40.0);
        let sp_state = SplitPaneState::new(0.5);
        let sp_rects = SplitPane::layout(Rect::new(288.0, 236.0, 160.0, 96.0), &sp_cfg, &sp_state);
        SplitPane::draw_divider(&mut dl, theme, sp_rects, &sp_state);

        let menu_items = [
            ContextMenuItem::new("a", "Action A").with_separator_after(true),
            ContextMenuItem::new("b", "Delete").with_danger(true),
        ];
        let (m_rect, m_items) = layout_context_menu(Point::new(300.0, 190.0), &menu_items, Rect::new(0.0, 0.0, w as f32, h as f32));
        draw_modal_backdrop_alpha(&mut dl, theme, Rect::new(0.0, 336.0, w as f32, 24.0), 0.6);
        draw_context_menu_surface(&mut dl, theme, m_rect, &m_items, &menu_items, Some(0));

        assert!(!dl.is_empty());

        let rgba = renderer
            .render_headless_rgba(w, h, 1.0, theme.palette.canvas, &dl, &mut atlas, 0.25)
            .expect("headless GPU render failed");
        assert_eq!(rgba.len(), (w * h * 4) as usize);

        // Sample interior of the card (120, 130) and the primary pill (296, 30)
        let card_px = rgba_at(&rgba, w, 120, 130);
        let pill_px = rgba_at(&rgba, w, 296, 30);
        let canvas_px = rgba_at(&rgba, w, 4, 4);

        // Sanity: pixels must be opaque and differ from pure zeroed buffer.
        assert_eq!(card_px[3], 255);
        assert_eq!(pill_px[3], 255);
        assert_ne!(pill_px, canvas_px, "primary pill must contrast against canvas on {}", theme.name);

        sample_panel_pixels.push(card_px);
        sample_accent_pixels.push(pill_px);
        rendered_frames.push((theme.name.as_str(), rgba));
    }

    // Daylight Paper must render bright light surfaces, while Velvet Dark / Obsidian / High Contrast are dark.
    let velvet_card = sample_panel_pixels[0];
    let daylight_card = sample_panel_pixels[1];
    let obsidian_card = sample_panel_pixels[2];
    let hc_card = sample_panel_pixels[3];
    assert!(
        daylight_card[0] > 220 && daylight_card[1] > 220 && daylight_card[2] > 215,
        "Daylight Paper card should be bright warm white, got {daylight_card:?}"
    );
    assert!(
        velvet_card[0] < 70 && velvet_card[2] > velvet_card[1],
        "Velvet Dark card should be dark violet, got {velvet_card:?}"
    );
    assert!(
        obsidian_card[0] < 65 && obsidian_card[1] < 70,
        "Obsidian Studio card should be dark neutral charcoal, got {obsidian_card:?}"
    );
    assert!(
        hc_card[0] < 35 && hc_card[1] < 35,
        "High Contrast card should be ultra-dark, got {hc_card:?}"
    );

    // Every pair of themes must produce distinct primary accents AND distinct rendered framebuffers!
    for i in 0..themes.len() {
        for j in (i + 1)..themes.len() {
            assert_ne!(
                sample_accent_pixels[i], sample_accent_pixels[j],
                "primary accent pixels between {} and {} must be distinct",
                rendered_frames[i].0, rendered_frames[j].0
            );
            assert_ne!(
                rendered_frames[i].1, rendered_frames[j].1,
                "rendered framebuffers for {} and {} must be distinct",
                rendered_frames[i].0, rendered_frames[j].0
            );
        }
    }
}

#[test]
fn scroll_area_mobile_overlay_preset_and_touch_scroll_router_invariants() {
    // 1. Mobile overlay preset: slim 5dp bar, 2dp margin, no rubber-band overshoot.
    let mobile_cfg = ScrollAreaConfig::mobile_overlay();
    assert_eq!(mobile_cfg.scrollbar_width, 5.0);
    assert_eq!(mobile_cfg.scrollbar_margin, 2.0);
    assert!(!mobile_cfg.rubber_band);
    assert!(mobile_cfg.show_scrollbar);

    let mut scroll = ScrollAreaState::from_config(&mobile_cfg);
    let vp = Rect::new(0.0, 0.0, 390.0, 600.0);
    let lay = ScrollArea::layout(vp, 2400.0, &mobile_cfg, &mut scroll);
    assert!(lay.scrollable);
    assert_eq!(lay.track_rect.w, 5.0);
    assert!((lay.track_rect.right() - (vp.right() - 2.0)).abs() < 0.01);

    let mut router: TouchScrollRouter = TouchScrollRouter::new();
    assert_eq!(router.slop(), DEFAULT_TOUCH_SLOP);
    assert!(!router.is_active());

    // 2. Clean tap within slop (<= 8dp): emits Tap without scrolling.
    assert!(matches!(
        router.handle_event(&UiEvent::TouchStart { id: 1, x: 180.0, y: 300.0 }, &mut scroll),
        TouchTapResult::Started { id: 1, .. }
    ));
    assert!(matches!(
        router.handle_event(&UiEvent::TouchMove { id: 1, x: 183.0, y: 296.0 }, &mut scroll),
        TouchTapResult::Pending { id: 1, .. }
    ));
    assert!(!router.is_dragging());
    assert_eq!(scroll.offset(), 0.0);
    let tap = router.handle_event(&UiEvent::TouchEnd { id: 1, x: 183.0, y: 296.0 }, &mut scroll);
    assert_eq!(tap.tap_pos(), Some(Point::new(183.0, 296.0)));
    assert!(!router.is_active());
    assert_eq!(scroll.offset(), 0.0);

    // 3. Multi-touch guard + vertical drag beyond slop + inertial fling on release.
    router.handle_event(&UiEvent::TouchStart { id: 10, x: 200.0, y: 500.0 }, &mut scroll);
    // Secondary finger arriving, moving, and releasing must be ignored completely.
    assert_eq!(
        router.handle_event(&UiEvent::TouchStart { id: 11, x: 90.0, y: 400.0 }, &mut scroll),
        TouchTapResult::Ignored
    );
    assert_eq!(
        router.handle_event(&UiEvent::TouchMove { id: 11, x: 90.0, y: 120.0 }, &mut scroll),
        TouchTapResult::Ignored
    );
    assert_eq!(
        router.handle_event(&UiEvent::TouchEnd { id: 11, x: 90.0, y: 120.0 }, &mut scroll),
        TouchTapResult::Ignored
    );
    assert_eq!(scroll.offset(), 0.0);
    assert_eq!(router.active_id(), Some(10));

    // Primary finger drags up 140dp across 7 samples (20dp/frame) -> scrolls down 1:1.
    for step in 1..=7 {
        let res = router.handle_event(
            &UiEvent::TouchMove {
                id: 10,
                x: 200.0,
                y: 500.0 - step as f32 * 20.0,
            },
            &mut scroll,
        );
        assert!(matches!(res, TouchTapResult::Scrolled { id: 10, .. }));
    }
    assert!(router.is_dragging());
    let after_drag = scroll.offset();
    assert!(
        (after_drag - 140.0).abs() < 0.5,
        "1:1 touch drag must track finger displacement accurately, got {after_drag}"
    );

    // TouchEnd emits EndedDrag (never Tap) and launches MomentumScroll::fling.
    let end_res = router.handle_event(&UiEvent::TouchEnd { id: 10, x: 200.0, y: 360.0 }, &mut scroll);
    match end_res {
        TouchTapResult::EndedDrag {
            id: 10,
            fling_velocity,
            ..
        } => {
            assert!(
                fling_velocity > 400.0,
                "fast upward swipe must produce strong positive fling velocity, got {fling_velocity}"
            );
        }
        other => panic!("expected EndedDrag, got {other:?}"),
    }
    assert_eq!(end_res.tap_pos(), None);

    // Stepping momentum carries scroll further past drag release.
    let mut animating = false;
    for _ in 0..8 {
        animating |= scroll.step(1.0 / 60.0);
    }
    assert!(animating);
    let after_fling = scroll.offset();
    assert!(
        after_fling > after_drag + 25.0,
        "fling must advance offset ({after_drag} -> {after_fling})"
    );
    assert!(scroll.scroll.velocity.abs() > 10.0);

    // 4. TouchStart immediately halts active fling ("touch to stop fling").
    router.handle_event(&UiEvent::TouchStart { id: 20, x: 200.0, y: 300.0 }, &mut scroll);
    assert_eq!(scroll.scroll.velocity, 0.0);

    // 5. TouchCancel aborts cleanly without firing a tap or launching a fling.
    let cancel_res = router.handle_event(&UiEvent::TouchCancel { id: 20 }, &mut scroll);
    assert_eq!(cancel_res, TouchTapResult::Cancelled { id: 20, target: () });
    assert_eq!(cancel_res.tap_pos(), None);
    assert!(!router.is_active());
    assert_eq!(scroll.scroll.velocity, 0.0);

    // 6. Configurable slop + multi-target routing across two scroll containers.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Region {
        Left,
        Right,
    }
    let mut multi: TouchScrollRouter<Region> = TouchScrollRouter::new().with_slop(14.0);
    let mut left = ScrollAreaState::from_config(&mobile_cfg);
    let mut right = ScrollAreaState::from_config(&mobile_cfg);
    ScrollArea::layout(Rect::new(0.0, 0.0, 180.0, 400.0), 1200.0, &mobile_cfg, &mut left);
    ScrollArea::layout(Rect::new(180.0, 0.0, 180.0, 400.0), 1200.0, &mobile_cfg, &mut right);

    let resolve = |p: Point| if p.x < 180.0 { Region::Left } else { Region::Right };
    multi.route_event(
        &UiEvent::TouchStart { id: 30, x: 260.0, y: 300.0 },
        resolve,
        |t| Some(match t { Region::Left => &mut left.scroll, Region::Right => &mut right.scroll }),
    );
    // 10dp move stays Pending under 14dp custom slop.
    let mid = multi.route_event(
        &UiEvent::TouchMove { id: 30, x: 260.0, y: 290.0 },
        resolve,
        |t| Some(match t { Region::Left => &mut left.scroll, Region::Right => &mut right.scroll }),
    );
    assert_eq!(
        mid,
        TouchTapResult::Pending {
            id: 30,
            pos: Point::new(260.0, 290.0),
            target: Region::Right
        }
    );
    // 30dp move exceeds 14dp slop and scrolls ONLY right container.
    let drag = multi.route_event(
        &UiEvent::TouchMove { id: 30, x: 260.0, y: 270.0 },
        resolve,
        |t| Some(match t { Region::Left => &mut left.scroll, Region::Right => &mut right.scroll }),
    );
    assert!(matches!(drag, TouchTapResult::Scrolled { target: Region::Right, .. }));
    assert_eq!(left.offset(), 0.0);
    assert!((right.offset() - 30.0).abs() < 0.5);
}

#[test]
fn focus_ring_leaves_widget_interior_untouched_with_ambient_glow() {
    let mut renderer = Renderer::new_headless(256).expect("Renderer::new_headless failed");
    let mut atlas = TextureAtlas::new(64, 64);
    let mut theme = Theme::velvet_dark();
    theme.ambient_effects = true;

    let w = 280u32;
    let h = 124u32;
    let widget = Rect::new(40.0, 40.0, 200.0, 44.0);
    let radii = CornerRadii::all(22.0);

    let mut base_dl = DrawList::new(w as f32, h as f32, 1.0);
    base_dl.round_rect(widget, 22.0, theme.palette.elevated);
    let base_rgba = renderer
        .render_headless_rgba(w, h, 1.0, theme.palette.canvas, &base_dl, &mut atlas, 0.0)
        .expect("baseline headless render failed");

    let mut ring_dl = DrawList::new(w as f32, h as f32, 1.0);
    ring_dl.round_rect(widget, 22.0, theme.palette.elevated);
    draw_focus_ring(&mut ring_dl, &theme, widget, radii);
    let ring_rgba = renderer
        .render_headless_rgba(w, h, 1.0, theme.palette.canvas, &ring_dl, &mut atlas, 0.0)
        .expect("focus ring headless render failed");

    for (x, y) in [(80, 62), (140, 62), (200, 62)] {
        assert_eq!(
            rgba_at(&ring_rgba, w, x, y),
            rgba_at(&base_rgba, w, x, y),
            "focus ring glow leaked into widget interior at ({x}, {y})"
        );
    }

    let base_stroke = rgba_at(&base_rgba, w, 140, 39);
    let ring_stroke = rgba_at(&ring_rgba, w, 140, 39);
    assert!(
        ring_stroke[0] > base_stroke[0] + 40 && ring_stroke[1] > base_stroke[1] + 30,
        "expected bright focus stroke at (140, 39): base={base_stroke:?} ring={ring_stroke:?}"
    );

    let base_glow = rgba_at(&base_rgba, w, 140, 36);
    let ring_glow = rgba_at(&ring_rgba, w, 140, 36);
    assert!(
        ring_glow[0] > base_glow[0] && ring_glow[1] > base_glow[1],
        "expected outer ambient glow at (140, 36): base={base_glow:?} ring={ring_glow:?}"
    );
}
