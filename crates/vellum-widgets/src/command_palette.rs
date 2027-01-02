//! Keyboard-first Command Palette (`Ctrl+K` / `⌘K`) driven 100% by [`vellum_theme::Theme`].
//!
//! Renders an opaque Z3 elevated shell (`alpha = 1.0`, zero text bleed-through), instant fuzzy
//! substring filtering, animated [`HoverPillTracker`] row highlight, shortcut keycaps, pointer
//! spotlight (FX Mode 17), and a themed empty state when no commands match.

use vellum_anim::SpringF32;
use vellum_core::{Key, MouseButton, NamedKey, Point, Rect, UiEvent};
use vellum_render::{CoreIcon, DrawList, IconRegistry, TextureAtlas};
use vellum_text::{TextEngine, TextStyle};
use vellum_theme::Theme;

use crate::controls::HoverPillTracker;
use crate::scroll::ScrollAreaState;
use crate::states::{EmptyStateConfig, draw_empty_state};
use crate::surface::draw_divider;
use crate::text_input::{TextInputDrawOptions, TextInputStyle, draw_text_input};
use crate::text_input_state::TextInputState;

/// Single executable entry inside a [`CommandPaletteState`] list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandPaletteItem {
    pub id: String,
    pub label: String,
    pub category: String,
    pub shortcut: Option<String>,
    pub icon: Option<CoreIcon>,
    pub keywords: String,
}

impl CommandPaletteItem {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        category: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            category: category.into(),
            shortcut: None,
            icon: None,
            keywords: String::new(),
        }
    }

    pub fn with_shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn with_icon(mut self, icon: CoreIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn with_keywords(mut self, keywords: impl Into<String>) -> Self {
        self.keywords = keywords.into();
        self
    }

    fn matches_query(&self, query_lower: &str) -> bool {
        if query_lower.is_empty() {
            return true;
        }
        let haystack_label = self.label.to_ascii_lowercase();
        let haystack_cat = self.category.to_ascii_lowercase();
        let haystack_kw = self.keywords.to_ascii_lowercase();
        query_lower.split_whitespace().all(|tok| {
            haystack_label.contains(tok)
                || haystack_cat.contains(tok)
                || haystack_kw.contains(tok)
        })
    }
}

/// Interactive state for the pure-Rust Command Palette.
#[derive(Debug, Clone)]
pub struct CommandPaletteState {
    pub open: bool,
    pub query: TextInputState,
    pub selected_idx: usize,
    pub scroll: ScrollAreaState,
    pub hover_pill: HoverPillTracker,
    pub open_anim: SpringF32,
    filtered: Vec<usize>,
}

impl Default for CommandPaletteState {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandPaletteState {
    pub fn new() -> Self {
        let mut query = TextInputState::new("Search commands, rooms, themes…");
        query.focused = false;
        Self {
            open: false,
            query,
            selected_idx: 0,
            scroll: ScrollAreaState::new(),
            hover_pill: HoverPillTracker::new(),
            open_anim: SpringF32::new(0.0, 420.0, 32.0),
            filtered: Vec::new(),
        }
    }

    pub fn open(&mut self, items: &[CommandPaletteItem]) {
        self.open = true;
        self.query.set_value("");
        self.query.focused = true;
        self.selected_idx = 0;
        self.scroll.scroll.offset = 0.0;
        self.scroll.scroll.velocity = 0.0;
        self.hover_pill.reset();
        self.open_anim.set_target(1.0);
        self.refilter(items);
    }

    pub fn close(&mut self) {
        self.open = false;
        self.query.focused = false;
        self.open_anim.set_target(0.0);
    }

    pub fn toggle(&mut self, items: &[CommandPaletteItem]) {
        if self.open {
            self.close();
        } else {
            self.open(items);
        }
    }

    pub fn refilter(&mut self, items: &[CommandPaletteItem]) {
        let q = self.query.value.trim().to_ascii_lowercase();
        self.filtered.clear();
        for (idx, item) in items.iter().enumerate() {
            if item.matches_query(&q) {
                self.filtered.push(idx);
            }
        }
        if self.filtered.is_empty() {
            self.selected_idx = 0;
        } else {
            self.selected_idx = self.selected_idx.min(self.filtered.len() - 1);
        }
    }

    pub fn filtered_indices(&self) -> &[usize] {
        &self.filtered
    }

    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        if reduced_motion {
            self.open_anim.snap(if self.open { 1.0 } else { 0.0 });
            self.hover_pill.y.snap(self.hover_pill.y.target);
            self.hover_pill.h.snap(self.hover_pill.h.target);
            self.hover_pill.alpha.snap(self.hover_pill.alpha.target);
            return false;
        }
        let a = self.open_anim.step(dt, false);
        let b = self.hover_pill.step(dt, false);
        let c = self.scroll.step(dt);
        a || b || c
    }

    pub fn selected_item_index(&self) -> Option<usize> {
        self.filtered.get(self.selected_idx).copied()
    }
}

/// Screen-space geometry emitted by [`draw_command_palette`] for hit-testing.
#[derive(Debug, Clone, Default)]
pub struct CommandPaletteLayout {
    pub panel_rect: Rect,
    pub input_rect: Rect,
    pub list_rect: Rect,
    /// `(original_item_index, row_rect)` for currently visible rows.
    pub row_rects: Vec<(usize, Rect)>,
}

/// Renders the Command Palette overlay strictly on top of all other UI. Returns hit layout.
#[allow(clippy::too_many_arguments)]
pub fn draw_command_palette(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    viewport: Rect,
    items: &[CommandPaletteItem],
    state: &mut CommandPaletteState,
    pointer: Point,
    dt: f32,
) -> CommandPaletteLayout {
    let mut layout = CommandPaletteLayout::default();
    if !state.open || viewport.is_empty() {
        return layout;
    }

    if state.filtered.is_empty() && state.query.value.trim().is_empty() && !items.is_empty() {
        state.refilter(items);
    }

    let anim_t = state.open_anim.value.clamp(0.0, 1.0);
    let alpha = if theme.reduced_motion {
        1.0
    } else {
        anim_t.max(0.85)
    };
    let y_shift = if theme.reduced_motion {
        0.0
    } else {
        (1.0 - anim_t) * -10.0
    };

    // 1. Backdrop scrim
    let scrim = theme.surfaces.overlay.top.mul_alpha(alpha);
    dl.rect(viewport, scrim);

    // 2. Centered opaque Z3 shell (alpha = 1.0 prevents any bleed-through from background text)
    let panel_w = (viewport.w - 32.0).clamp(280.0, 580.0);
    let row_h = 40.0;
    let input_area_h = 54.0;
    let footer_h = 30.0;
    let max_visible_rows = ((viewport.h * 0.50) / row_h).floor().clamp(4.0, 7.0);
    let desired_list_h = if state.filtered.is_empty() {
        156.0
    } else {
        (state.filtered.len() as f32).min(max_visible_rows) * row_h + 12.0
    };
    let panel_h = input_area_h + 1.0 + desired_list_h + 1.0 + footer_h;
    let px = viewport.x + (viewport.w - panel_w) * 0.5;
    let py = (viewport.y + (viewport.h * 0.14) + y_shift)
        .clamp(viewport.y + 16.0, (viewport.bottom() - panel_h - 16.0).max(viewport.y + 16.0));
    let panel_r = Rect::new(px, py, panel_w, panel_h);
    layout.panel_rect = panel_r;

    let mut shell = theme.surfaces.z3_elevated;
    shell.top = shell.top.with_alpha(1.0);
    shell.bottom = shell.bottom.with_alpha(1.0);
    let radius = theme.radii.modal.min(18.0);
    let (shell_border_w, shell_border_col) = if theme.scheme.is_high_contrast() {
        (2.0, shell.border_color.with_alpha(1.0))
    } else if shell.border_color.a > 0.001 {
        (
            shell.border_width.max(1.0),
            shell.border_color.with_alpha(shell.border_color.a.max(0.45)),
        )
    } else {
        (0.0, vellum_core::Color::TRANSPARENT)
    };
    dl.rect_shadow(
        panel_r,
        radius,
        shell.top,
        shell.bottom,
        theme.palette.shadow_deep,
        0.0,
        14.0,
        36.0,
        0.0,
        shell.sheen_alpha,
        0.0,
        shell_border_w,
        shell_border_col,
        false,
    );

    if theme.ambient_effects && !theme.scheme.is_high_contrast() {
        dl.surface_spotlight(
            panel_r,
            pointer,
            radius,
            theme.palette.primary_soft.with_alpha(0.065),
            theme.palette.warning.with_alpha(0.45),
        );
    }

    // 3. Search input row with leading icon and ESC keycap
    let search_ico_r = Rect::new(panel_r.x + 16.0, panel_r.y + (input_area_h - 16.0) * 0.5, 16.0, 16.0);
    dl.icon(
        atlas,
        icons,
        CoreIcon::Search,
        search_ico_r,
        theme.readable_muted(shell.top),
    );
    let esc_st = TextStyle::mono_bold(theme.sp(10.0), theme.readable_muted(shell.top));
    let (ew, eh) = text.measure("ESC", esc_st, None);
    let esc_w = ew + 12.0;
    let esc_h = 22.0;
    let esc_r = Rect::new(
        panel_r.right() - 14.0 - esc_w,
        panel_r.y + (input_area_h - esc_h) * 0.5,
        esc_w,
        esc_h,
    );
    dl.rect_bordered(
        esc_r,
        4.0,
        theme.palette.well,
        1.0,
        theme.palette.ink_dim.with_alpha(0.45),
    );
    text.draw(
        dl,
        atlas,
        "ESC",
        esc_r.x + (esc_w - ew) * 0.5,
        esc_r.y + (esc_h - eh) * 0.5,
        None,
        esc_st,
    );

    let input_r = Rect::new(
        search_ico_r.right() + 10.0,
        panel_r.y + 8.0,
        (esc_r.x - 10.0 - (search_ico_r.right() + 10.0)).max(80.0),
        input_area_h - 16.0,
    );
    layout.input_rect = input_r;
    let input_opts = TextInputDrawOptions::new()
        .with_style(TextInputStyle::Ghost)
        .with_caret_blink_alpha(if state.query.focused { 1.0 } else { 0.0 });
    let _ = draw_text_input(dl, text, atlas, theme, input_r, &mut state.query, &input_opts);

    draw_divider(
        dl,
        theme,
        Rect::new(panel_r.x, panel_r.y + input_area_h, panel_r.w, 1.0),
        false,
    );

    // 4. Filtered command list
    let list_r = Rect::new(
        panel_r.x + 8.0,
        panel_r.y + input_area_h + 1.0 + 6.0,
        panel_r.w - 16.0,
        (desired_list_h - 12.0).max(40.0),
    );
    layout.list_rect = list_r;

    if state.filtered.is_empty() {
        let _ = draw_empty_state(
            dl,
            text,
            atlas,
            icons,
            theme,
            list_r,
            &EmptyStateConfig::new(
                CoreIcon::Search,
                "No matching commands",
                "Try a room number, mood name, or action keyword.",
            )
            .without_panel(),
            false,
        );
    } else {
        let total_content_h = state.filtered.len() as f32 * row_h;
        state.scroll.scroll.content_height = total_content_h;
        state.scroll.scroll.viewport_height = list_r.h;
        // Ensure active row stays visible when navigating with Up/Down keys.
        let sel_top = state.selected_idx as f32 * row_h;
        let sel_bot = sel_top + row_h;
        let max_off = (total_content_h - list_r.h).max(0.0);
        if sel_top < state.scroll.scroll.offset {
            state.scroll.scroll.offset = sel_top.clamp(0.0, max_off);
        } else if sel_bot > state.scroll.scroll.offset + list_r.h {
            state.scroll.scroll.offset = (sel_bot - list_r.h).clamp(0.0, max_off);
        }
        let scroll_off = state.scroll.scroll.offset;

        let active_y = list_r.y + state.selected_idx as f32 * row_h - scroll_off;
        let target_in_view = if active_y + row_h >= list_r.y && active_y <= list_r.bottom() {
            Some(Rect::new(list_r.x, active_y, list_r.w, row_h))
        } else {
            None
        };
        state
            .hover_pill
            .set_target_row(target_in_view, theme.reduced_motion);
        if theme.reduced_motion {
            if let Some(tr) = target_in_view {
                state.hover_pill.y.snap(tr.y);
                state.hover_pill.h.snap(tr.h);
                state.hover_pill.alpha.snap(1.0);
            }
        } else {
            let _ = state.hover_pill.step(dt.max(0.001), false);
        }

        dl.push_clip(list_r);
        let pill_alpha = state.hover_pill.alpha.value.clamp(0.0, 1.0);
        if pill_alpha > 0.01 {
            let pill_r = Rect::new(
                list_r.x,
                state.hover_pill.y.value + 1.0,
                list_r.w,
                (state.hover_pill.h.value - 2.0).max(20.0),
            );
            dl.rect_bordered(
                pill_r,
                theme.radii.control.min(10.0),
                theme.palette.primary.with_alpha(
                    (if theme.scheme.is_light() { 0.14 } else { 0.18 }) * pill_alpha,
                ),
                1.0,
                theme.palette.primary_soft.with_alpha(0.45 * pill_alpha),
            );
        }

        let lbl_base_sz = theme.sp(theme.typography.body_sm);
        let cat_st = TextStyle::mono(
            theme.sp(theme.typography.micro.max(10.0)),
            theme.readable_muted(shell.top),
        );
        let kbd_st = TextStyle::mono_bold(
            theme.sp(10.0),
            theme.readable_accent(theme.palette.warning, theme.palette.well),
        );

        for (pos, &item_idx) in state.filtered.iter().enumerate() {
            let item = &items[item_idx];
            let ry = list_r.y + pos as f32 * row_h - scroll_off;
            if ry + row_h < list_r.y - 2.0 || ry > list_r.bottom() + 2.0 {
                continue;
            }
            let row_r = Rect::new(list_r.x, ry, list_r.w, row_h);
            layout.row_rects.push((item_idx, row_r));

            let is_sel = pos == state.selected_idx;
            let row_fg = if is_sel {
                theme.palette.ink_strong
            } else {
                theme.palette.ink
            };
            let ico_col = if is_sel {
                theme.readable_accent(theme.palette.primary_soft, shell.top)
            } else {
                theme.readable_muted(shell.top)
            };

            let mut text_x = row_r.x + 12.0;
            if let Some(ico) = item.icon {
                let ico_sz = 15.0;
                dl.icon(
                    atlas,
                    icons,
                    ico,
                    Rect::new(text_x, row_r.y + (row_h - ico_sz) * 0.5, ico_sz, ico_sz),
                    ico_col,
                );
                text_x += ico_sz + 10.0;
            }

            // Right-aligned shortcut keycap & category tag
            let mut right_edge = row_r.right() - 10.0;
            if let Some(ref sc) = item.shortcut
                && !sc.is_empty()
            {
                let (sw, sh) = text.measure(sc, kbd_st, None);
                let kw = sw + 12.0;
                let kh = 20.0;
                let kr = Rect::new(right_edge - kw, row_r.y + (row_h - kh) * 0.5, kw, kh);
                dl.rect_bordered(
                    kr,
                    4.0,
                    theme.palette.well,
                    1.0,
                    theme.palette.warning.with_alpha(if is_sel { 0.55 } else { 0.25 }),
                );
                text.draw(dl, atlas, sc, kr.x + 6.0, kr.y + (kh - sh) * 0.5, None, kbd_st);
                right_edge = kr.x - 10.0;
            }

            if !item.category.is_empty() {
                let (cw, ch) = text.measure(&item.category, cat_st, None);
                if right_edge - cw > text_x + 120.0 {
                    text.draw(
                        dl,
                        atlas,
                        &item.category,
                        right_edge - cw,
                        row_r.y + (row_h - ch) * 0.5,
                        None,
                        cat_st,
                    );
                    right_edge -= cw + 12.0;
                }
            }

            let lbl_st = if is_sel {
                TextStyle::sans_semibold(lbl_base_sz, row_fg)
            } else {
                TextStyle::sans_medium(lbl_base_sz, row_fg)
            };
            let max_lbl_w = (right_edge - text_x).max(40.0);
            let (_, lh) = text.measure(&item.label, lbl_st, None);
            text.draw_truncated(
                dl,
                atlas,
                &item.label,
                text_x,
                row_r.y + (row_h - lh) * 0.5,
                max_lbl_w,
                "…",
                lbl_st,
            );
        }
        dl.pop_clip();
    }

    // 5. Quiet keyboard hint footer
    let foot_y = panel_r.bottom() - footer_h;
    draw_divider(dl, theme, Rect::new(panel_r.x, foot_y, panel_r.w, 1.0), false);
    let hint_st = TextStyle::mono(theme.sp(10.0), theme.readable_muted(shell.top));
    let hint = "↑↓ Navigate   ↵ Execute   ESC Dismiss";
    let (_, hh) = text.measure(hint, hint_st, None);
    text.draw(
        dl,
        atlas,
        hint,
        panel_r.x + 14.0,
        foot_y + (footer_h - hh) * 0.5,
        None,
        hint_st,
    );
    let count_lbl = format!("{} / {}", state.filtered.len(), items.len());
    let (cw, ch) = text.measure(&count_lbl, hint_st, None);
    text.draw(
        dl,
        atlas,
        &count_lbl,
        panel_r.right() - 14.0 - cw,
        foot_y + (footer_h - ch) * 0.5,
        None,
        hint_st,
    );

    layout
}

/// Routes a `UiEvent` into an open Command Palette. Returns `Some(original_item_index)` when
/// the user confirms a command via `Enter` or clicking a row.
pub fn handle_command_palette_event(
    event: &UiEvent,
    items: &[CommandPaletteItem],
    state: &mut CommandPaletteState,
    layout: &CommandPaletteLayout,
) -> Option<usize> {
    if !state.open {
        return None;
    }

    match event {
        UiEvent::KeyDown { key, mods } => {
            let primary = mods.ctrl || mods.logo;
            match key {
                Key::Named(NamedKey::Escape) => {
                    state.close();
                    None
                }
                Key::Named(NamedKey::ArrowDown) => {
                    if !state.filtered.is_empty() {
                        state.selected_idx = (state.selected_idx + 1) % state.filtered.len();
                    }
                    None
                }
                Key::Named(NamedKey::ArrowUp) => {
                    if !state.filtered.is_empty() {
                        state.selected_idx =
                            (state.selected_idx + state.filtered.len() - 1) % state.filtered.len();
                    }
                    None
                }
                Key::Named(NamedKey::Enter) => {
                    let chosen = state.selected_item_index();
                    state.close();
                    chosen
                }
                Key::Named(NamedKey::Backspace) => {
                    state.query.backspace();
                    state.selected_idx = 0;
                    state.refilter(items);
                    None
                }
                Key::Named(NamedKey::Delete) => {
                    state.query.delete_forward();
                    state.selected_idx = 0;
                    state.refilter(items);
                    None
                }
                Key::Named(NamedKey::ArrowLeft) => {
                    state.query.move_left_ext(primary, mods.shift);
                    None
                }
                Key::Named(NamedKey::ArrowRight) => {
                    state.query.move_right_ext(primary, mods.shift);
                    None
                }
                Key::Named(NamedKey::Home) => {
                    state.query.move_home_ext(true, mods.shift);
                    None
                }
                Key::Named(NamedKey::End) => {
                    state.query.move_end_ext(true, mods.shift);
                    None
                }
                Key::Character(c) if primary && (c == "a" || c == "A") => {
                    state.query.select_all();
                    None
                }
                Key::Character(c) if !primary && !mods.alt => {
                    state.query.push_text(c);
                    state.selected_idx = 0;
                    state.refilter(items);
                    None
                }
                _ => None,
            }
        }
        UiEvent::TextInput { text: s } => {
            state.query.push_text(s);
            state.selected_idx = 0;
            state.refilter(items);
            None
        }
        UiEvent::PointerMove { x, y } => {
            for (pos, (_, r)) in layout.row_rects.iter().enumerate() {
                if r.contains(*x, *y) {
                    state.selected_idx = pos;
                    break;
                }
            }
            None
        }
        UiEvent::PointerDown {
            x,
            y,
            button: MouseButton::Left,
        } => {
            for &(item_idx, r) in &layout.row_rects {
                if r.contains(*x, *y) {
                    state.close();
                    return Some(item_idx);
                }
            }
            if !layout.panel_rect.is_empty() && !layout.panel_rect.contains(*x, *y) {
                state.close();
            }
            None
        }
        UiEvent::Scroll { dy, .. } => {
            if layout.list_rect.is_empty() {
                return None;
            }
            state.scroll.scroll.scroll_by(-*dy);
            None
        }
        _ => None,
    }
}
