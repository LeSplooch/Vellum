//! Full single-line, multi-line, and pill composer text input rendering driven 100% by
//! [`vellum_theme::Theme`] and [`vellum_text::TextEngine`].

use serde::{Deserialize, Serialize};
use vellum_core::{Color, CornerRadii, Edges, Point, Rect};
use vellum_render::{CoreIcon, DrawList, IconId, IconRegistry, TextureAtlas};
use vellum_text::{
    MultilineHitMap, SingleLineHitMap, TextEngine, TextHighlight, TextStyle, VisualLineHit,
};
use vellum_theme::Theme;

use crate::surface::{draw_focus_ring, draw_surface_style};
use crate::text_input_state::{
    TextInputState, floor_char_boundary, grapheme_boundaries, grapheme_count,
};

// ---------------------------------------------------------------------------
// Hit-Testing Map
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum HitMapInner {
    Single(SingleLineHitMap),
    Multi(MultilineHitMap),
}

impl Default for HitMapInner {
    fn default() -> Self {
        Self::Single(SingleLineHitMap::default())
    }
}

/// Screen-space hit-testing and caret-geometry map returned by [`draw_text_input`],
/// [`draw_text_input_multiline`], and [`draw_composer_pill_with_actions`].
///
/// Wraps [`SingleLineHitMap`] / [`MultilineHitMap`] from `vellum-text` with password-bullet
/// and IME-preedit byte remapping so every returned byte index maps cleanly onto `state.value`.
#[derive(Debug, Clone, Default)]
pub struct TextInputHitMap {
    pub rect: Rect,
    pub text_origin: Point,
    pub multiline: bool,
    pub value_len: usize,
    /// `(screen_x, top_y, line_h)` of the active caret in logical screen coordinates.
    pub caret_pos: (f32, f32, f32),
    pub sel_start_pos: Option<(f32, f32, f32)>,
    pub sel_end_pos: Option<(f32, f32, f32)>,
    pub sel_bounds: Option<Rect>,
    inner: HitMapInner,
}

impl TextInputHitMap {
    /// Resolves a logical screen `point` to the nearest UTF-8 byte boundary in `state.value`.
    pub fn hit_test(&self, point: Point) -> usize {
        let rel_x = point.x - self.text_origin.x;
        let rel_y = point.y - self.text_origin.y;
        match &self.inner {
            HitMapInner::Single(map) => map.hit_test(rel_x).min(self.value_len),
            HitMapInner::Multi(map) => map.hit_test(rel_x, rel_y).min(self.value_len),
        }
    }

    /// Coordinate-pair convenience alias for [`Self::hit_test`].
    #[inline]
    pub fn hit_test_xy(&self, x: f32, y: f32) -> usize {
        self.hit_test(Point::new(x, y))
    }

    /// Returns the logical screen top-left [`Point`] of the caret at `byte_idx`.
    pub fn byte_pos(&self, byte_idx: usize) -> Point {
        let (x, y, _) = self.byte_caret_metrics(byte_idx);
        Point::new(x, y)
    }

    /// Returns `(screen_x, top_y, line_height)` for `byte_idx` in logical screen coordinates.
    pub fn byte_caret_metrics(&self, byte_idx: usize) -> (f32, f32, f32) {
        let target = byte_idx.min(self.value_len);
        match &self.inner {
            HitMapInner::Single(map) => (
                self.text_origin.x + map.byte_x(target),
                self.text_origin.y + map.line.top_y,
                map.height.max(12.0),
            ),
            HitMapInner::Multi(map) => {
                let (rx, ry, lh) = map.byte_pos(target);
                (self.text_origin.x + rx, self.text_origin.y + ry, lh.max(12.0))
            }
        }
    }

    /// Moves a caret vertically by `dir` (`< 0` up, `> 0` down) and returns the new byte offset
    /// in `state.value`. Single-line inputs clamp cleanly to `0` (up) or `value_len` (down).
    pub fn move_vertical(&self, cur_byte: usize, dir: i32) -> usize {
        if let Some((next, _)) = self.move_vertical_with_desired_x(cur_byte, dir, None) {
            return next;
        }
        if dir < 0 {
            0
        } else {
            self.value_len
        }
    }

    /// Moves a caret vertically across visual lines while preserving `desired_x` (relative to text
    /// origin) across shorter intermediate lines.
    pub fn move_vertical_with_desired_x(
        &self,
        cur_byte: usize,
        dir: i32,
        desired_x: Option<f32>,
    ) -> Option<(usize, f32)> {
        match &self.inner {
            HitMapInner::Single(_) => None,
            HitMapInner::Multi(map) => map
                .move_vertical(cur_byte.min(self.value_len), dir, desired_x)
                .map(|(b, x)| (b.min(self.value_len), x)),
        }
    }

    /// Number of visual lines covered by this hit map.
    pub fn line_count(&self) -> usize {
        match &self.inner {
            HitMapInner::Single(_) => 1,
            HitMapInner::Multi(m) => m.lines.len().max(1),
        }
    }

    /// Underlying [`SingleLineHitMap`] when this hit map originated from a single-line input.
    pub fn single_line_map(&self) -> Option<&SingleLineHitMap> {
        match &self.inner {
            HitMapInner::Single(m) => Some(m),
            HitMapInner::Multi(_) => None,
        }
    }

    /// Underlying [`MultilineHitMap`] when this hit map originated from a multiline input.
    pub fn multiline_map(&self) -> Option<&MultilineHitMap> {
        match &self.inner {
            HitMapInner::Single(_) => None,
            HitMapInner::Multi(m) => Some(m),
        }
    }
}

fn remap_visual_line_to_value(line: &mut VisualLineHit, state: &TextInputState) {
    let preedit_len = state.preedit_text().len();
    if state.password {
        let g_bounds = grapheme_boundaries(&state.value);
        let max_g = g_bounds.len().saturating_sub(1);
        let bullet_len = "•".len();
        let cur_g = grapheme_count(&state.value[..state.cursor_byte()]);
        let cur_disp = cur_g * bullet_len;
        for stop in &mut line.stops {
            let unshifted = if preedit_len > 0 && stop.1 > cur_disp {
                if stop.1 <= cur_disp + preedit_len {
                    cur_disp
                } else {
                    stop.1 - preedit_len
                }
            } else {
                stop.1
            };
            let gi = (unshifted / bullet_len).min(max_g);
            stop.1 = g_bounds[gi];
        }
        line.stops.dedup_by_key(|s| s.1);
    } else if preedit_len > 0 {
        let cur = state.cursor_byte();
        for stop in &mut line.stops {
            if stop.1 > cur {
                if stop.1 <= cur + preedit_len {
                    stop.1 = cur;
                } else {
                    stop.1 = (stop.1 - preedit_len).min(state.value.len());
                }
            }
        }
        line.stops.dedup_by_key(|s| s.1);
    }
}

fn display_preedit_range(state: &TextInputState, shown: &str) -> Option<(usize, usize)> {
    let preedit = state.preedit_text();
    if preedit.is_empty() {
        return None;
    }
    let pre_len = preedit.len();
    let base_len = shown.len().saturating_sub(pre_len);
    let start = if state.password {
        let max_steps = grapheme_count(&state.value);
        let g_idx = max_steps.saturating_sub(state.cursor_from_end.min(max_steps));
        (g_idx * "•".len()).min(base_len)
    } else {
        state.cursor_byte().min(base_len)
    };
    let end = (start + pre_len).min(shown.len());
    (end > start).then_some((start, end))
}

fn map_value_byte_to_shown(state: &TextInputState, shown: &str, byte_idx: usize) -> usize {
    let safe = floor_char_boundary(&state.value, byte_idx);
    let cur = state.cursor_byte();
    let shift = state.preedit_text().len();
    if shift > 0 && safe >= cur {
        (safe + shift).min(shown.len())
    } else {
        safe.min(shown.len())
    }
}

// ---------------------------------------------------------------------------
// Text Input Styling & Options
// ---------------------------------------------------------------------------

/// Background surface treatment for text input fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TextInputStyle {
    /// Recessed Z0 well (classic form input).
    #[default]
    Well,
    /// Elevated input surface (`theme.surfaces.input`).
    Elevated,
    /// Transparent / frameless (for embedding inside custom containers like a composer pill).
    Ghost,
}

/// Visual and behavioral drawing options for [`draw_text_input`] and [`draw_text_input_multiline`].
#[derive(Debug, Clone, PartialEq)]
pub struct TextInputDrawOptions {
    pub style: TextInputStyle,
    /// Optional placeholder override (falls back to `state.placeholder` when `None`).
    pub placeholder: Option<String>,
    /// Optional focused override (falls back to `state.focused` when `None`).
    pub focused: Option<bool>,
    pub disabled: bool,
    pub mono: bool,
    /// Base logical font size (`None` = `theme.sp(13.0)`).
    pub font_size: Option<f32>,
    /// Inner logical padding around the text content.
    pub padding: Edges,
    /// Optional corner radius override (`None` = `theme.radii.input`).
    pub corner_radius: Option<f32>,
    /// Draws an accessible focus ring when focused.
    pub show_focus_ring: bool,
    /// Explicit caret opacity (`0.0..=1.0`). When `None`, derived from `state.cursor_blink`.
    pub caret_blink_alpha: Option<f32>,
}

impl Default for TextInputDrawOptions {
    fn default() -> Self {
        Self {
            style: TextInputStyle::Well,
            placeholder: None,
            focused: None,
            disabled: false,
            mono: false,
            font_size: None,
            padding: Edges::xy(14.0, 9.0),
            corner_radius: None,
            show_focus_ring: true,
            caret_blink_alpha: None,
        }
    }
}

impl TextInputDrawOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_style(mut self, style: TextInputStyle) -> Self {
        self.style = style;
        self
    }

    pub fn with_placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    pub fn with_focused(mut self, focused: bool) -> Self {
        self.focused = Some(focused);
        self
    }

    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn with_mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    pub fn with_font_size(mut self, font_size: f32) -> Self {
        self.font_size = Some(font_size);
        self
    }

    pub fn with_padding(mut self, padding: Edges) -> Self {
        self.padding = padding;
        self
    }

    pub fn with_corner_radius(mut self, radius: f32) -> Self {
        self.corner_radius = Some(radius);
        self
    }

    pub fn with_focus_ring(mut self, show: bool) -> Self {
        self.show_focus_ring = show;
        self
    }

    pub fn with_caret_blink_alpha(mut self, alpha: f32) -> Self {
        self.caret_blink_alpha = Some(alpha.clamp(0.0, 1.0));
        self
    }
}

fn draw_input_chrome(
    dl: &mut DrawList,
    theme: &Theme,
    rect: Rect,
    focused: bool,
    opts: &TextInputDrawOptions,
) {
    if opts.style == TextInputStyle::Ghost {
        return;
    }

    let alpha_mul = if opts.disabled { 0.55 } else { 1.0 };
    let radius = opts
        .corner_radius
        .unwrap_or(theme.radii.input)
        .min(rect.w.min(rect.h) * 0.5);

    match opts.style {
        TextInputStyle::Well => {
            let well = &theme.surfaces.z0_well;
            let (shadow_col, shadow_oy, shadow_blur, inset_well) = if focused {
                if theme.ambient_effects {
                    (theme.palette.glow_primary.mul_alpha(0.35), 0.0, 6.0, false)
                } else {
                    (Color::TRANSPARENT, 0.0, 0.0, false)
                }
            } else {
                (
                    well.shadow_color.mul_alpha(0.60 * alpha_mul),
                    well.shadow_offset[1].min(2.0),
                    well.shadow_blur.min(8.0),
                    true,
                )
            };
            let (border_w, border_col) = if focused {
                (
                    well.border_width.max(1.0),
                    theme
                        .palette
                        .focus_ring
                        .mul_alpha(if theme.scheme.is_high_contrast() {
                            1.0
                        } else {
                            0.45
                        }),
                )
            } else {
                (well.border_width, well.border_color.mul_alpha(alpha_mul))
            };
            dl.rect_shadow(
                rect,
                radius,
                well.top.mul_alpha(alpha_mul),
                well.bottom.mul_alpha(alpha_mul),
                shadow_col,
                0.0,
                shadow_oy,
                shadow_blur,
                0.0,
                0.0,
                0.0,
                border_w,
                border_col,
                inset_well,
            );
        }
        TextInputStyle::Elevated => {
            let mut style = theme.surfaces.input;
            style.top = style.top.mul_alpha(alpha_mul);
            style.bottom = style.bottom.mul_alpha(alpha_mul);
            style.shadow_color = style.shadow_color.mul_alpha(alpha_mul);
            if focused {
                style.border_width = style.border_width.max(1.0);
                style.border_color =
                    theme
                        .palette
                        .focus_ring
                        .mul_alpha(if theme.scheme.is_high_contrast() {
                            1.0
                        } else {
                            0.48
                        });
            } else {
                style.border_color = style.border_color.mul_alpha(alpha_mul);
            }
            draw_surface_style(dl, &style, rect, radius, false);
        }
        TextInputStyle::Ghost => {}
    }

    if focused && opts.show_focus_ring {
        draw_focus_ring(dl, theme, rect, CornerRadii::all(radius));
    }
}

fn build_display_highlights(
    state: &TextInputState,
    shown: &str,
) -> Vec<TextHighlight> {
    if state.password || state.highlights.is_empty() || shown.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(state.highlights.len());
    for span in &state.highlights {
        if span.byte_end <= span.byte_start {
            continue;
        }
        let s = map_value_byte_to_shown(state, shown, span.byte_start);
        let e = map_value_byte_to_shown(state, shown, span.byte_end);
        if e > s {
            out.push(TextHighlight::colored(s, e, span.color, span.background));
        }
    }
    out
}

fn resolve_caret_alpha(state: &TextInputState, opts: &TextInputDrawOptions) -> f32 {
    opts.caret_blink_alpha
        .unwrap_or_else(|| if state.cursor_blink.sin() >= -0.1 { 1.0 } else { 0.0 })
        .clamp(0.0, 1.0)
}

// ---------------------------------------------------------------------------
// Single-Line Text Input
// ---------------------------------------------------------------------------

/// Renders a single-line themed text input with horizontal auto-scroll, password masking,
/// selection highlight, inline highlight spans, IME preedit underline, caret, and strict clip rect.
///
/// Updates `state.scroll_x` to keep the caret visible and returns a [`TextInputHitMap`].
pub fn draw_text_input(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    state: &mut TextInputState,
    opts: &TextInputDrawOptions,
) -> TextInputHitMap {
    if rect.is_empty() {
        return TextInputHitMap {
            rect,
            value_len: state.value.len(),
            ..TextInputHitMap::default()
        };
    }

    let focused = opts.focused.unwrap_or(state.focused) && !opts.disabled;
    draw_input_chrome(dl, theme, rect, focused, opts);

    let shown = state.display_text();
    let is_ph = shown.is_empty();
    let fg = if opts.disabled {
        theme.palette.ink_dim.mul_alpha(0.55)
    } else if is_ph {
        theme.palette.ink_dim
    } else {
        theme.palette.ink
    };
    let font_size = opts.font_size.unwrap_or_else(|| theme.sp(13.0));
    let spec = if opts.mono {
        TextStyle::mono(font_size, fg)
    } else {
        TextStyle::sans(font_size, fg)
    };
    let lh = spec.effective_line_height();
    let inner_w = (rect.w - opts.padding.horizontal()).max(16.0);

    let (cursor_x, total_w) = if is_ph {
        (0.0, 0.0)
    } else {
        let cur_b = state.display_cursor_byte(&shown);
        let cx = text.cursor_x_single_line(&shown, spec, cur_b);
        let tw = text.cursor_x_single_line(&shown, spec, shown.len());
        (cx, tw)
    };

    if total_w <= inner_w {
        state.scroll_x = 0.0;
    } else {
        state.ensure_cursor_visible(cursor_x, 0.0, lh, inner_w, rect.h, 8.0);
        let max_scroll = (total_w - inner_w + 8.0).max(0.0);
        state.scroll_x = state.scroll_x.clamp(0.0, max_scroll);
    }

    let text_origin_x = rect.x + opts.padding.left - state.scroll_x;
    let text_origin_y = rect.y + (rect.h - lh) * 0.5;
    let sel_range = if is_ph {
        None
    } else {
        state.display_selection_bytes(&shown)
    };
    let has_sel = sel_range.is_some();

    let clip_pad_l = (opts.padding.left - 2.0).max(2.0);
    let clip_pad_r = (opts.padding.right - 2.0).max(2.0);
    let clip = Rect::new(
        rect.x + clip_pad_l,
        rect.y + 2.0,
        (rect.w - clip_pad_l - clip_pad_r).max(0.0),
        (rect.h - 4.0).max(0.0),
    );
    dl.push_clip(clip);

    let mut sel_bounds: Option<Rect> = None;
    if focused
        && let Some((s0, s1)) = sel_range
    {
        let x0 = text.cursor_x_single_line(&shown, spec, s0);
        let x1 = text.cursor_x_single_line(&shown, spec, s1);
        let sh = (rect.h - 10.0).min(lh + 4.0).max(lh.min(rect.h - 4.0)).max(12.0);
        let sr = Rect::new(
            text_origin_x + x0.min(x1),
            rect.y + (rect.h - sh) * 0.5,
            (x1 - x0).abs().max(2.0),
            sh,
        );
        dl.round_rect(sr, 4.5, theme.palette.selection);
        sel_bounds = Some(sr);
    }

    let highlights = if is_ph {
        Vec::new()
    } else {
        build_display_highlights(state, &shown)
    };
    if is_ph {
        let placeholder_str = opts
            .placeholder
            .as_deref()
            .unwrap_or(state.placeholder.as_str());
        if !placeholder_str.is_empty() {
            text.draw(dl, atlas, placeholder_str, text_origin_x, text_origin_y, None, spec);
        }
    } else if !highlights.is_empty() {
        let single_line_w = (total_w + 128.0).max(inner_w).max(64.0);
        text.draw_wrapped_with_highlights(
            dl,
            atlas,
            &shown,
            text_origin_x,
            text_origin_y,
            single_line_w,
            spec,
            &highlights,
        );
    } else {
        text.draw(dl, atlas, &shown, text_origin_x, text_origin_y, None, spec);
    }

    // IME preedit composition underline (and optional active preedit sub-selection highlight).
    if let Some((pre_start, pre_end)) = display_preedit_range(state, &shown) {
        let px0 = text.cursor_x_single_line(&shown, spec, pre_start);
        let px1 = text.cursor_x_single_line(&shown, spec, pre_end);
        let ul_w = (px1 - px0).abs().max(4.0);
        if let Some((pre_str, Some((sub_s, sub_e)))) = &state.preedit {
            let ss = floor_char_boundary(pre_str, *sub_s);
            let se = floor_char_boundary(pre_str, *sub_e);
            if se > ss {
                let sx0 = text.cursor_x_single_line(&shown, spec, pre_start + ss);
                let sx1 = text.cursor_x_single_line(&shown, spec, pre_start + se);
                dl.round_rect(
                    Rect::new(
                        text_origin_x + sx0.min(sx1),
                        text_origin_y,
                        (sx1 - sx0).abs().max(2.0),
                        lh,
                    ),
                    3.0,
                    theme.palette.selection,
                );
            }
        }
        dl.rect(
            Rect::new(
                text_origin_x + px0.min(px1),
                text_origin_y + lh - 1.5,
                ul_w,
                1.5,
            ),
            theme.palette.primary,
        );
    }

    let caret_alpha = resolve_caret_alpha(state, opts);
    if focused && !has_sel && caret_alpha > 0.01 {
        let cx = text_origin_x + cursor_x;
        let ch = lh.min((rect.h - 10.0).max(12.0)).max(12.0);
        dl.round_rect(
            Rect::new(cx, rect.y + (rect.h - ch) * 0.5, 1.8, ch),
            0.9,
            theme.palette.primary.mul_alpha(caret_alpha),
        );
    }

    dl.pop_clip();

    let mut sl_map = if is_ph {
        SingleLineHitMap {
            line: VisualLineHit {
                top_y: 0.0,
                bottom_y: lh,
                stops: vec![(0.0, 0)],
            },
            text_len: 0,
            width: 0.0,
            height: lh,
        }
    } else {
        let mut m = text.build_single_line_hit_map(&shown, spec);
        remap_visual_line_to_value(&mut m.line, state);
        m.text_len = state.value.len();
        m
    };
    sl_map.text_len = state.value.len();

    let mut hm = TextInputHitMap {
        rect,
        text_origin: Point::new(text_origin_x, text_origin_y),
        multiline: false,
        value_len: state.value.len(),
        caret_pos: (text_origin_x + cursor_x, text_origin_y, lh),
        sel_start_pos: None,
        sel_end_pos: None,
        sel_bounds,
        inner: HitMapInner::Single(sl_map),
    };
    if let Some((a, b)) = state.selection_bytes() {
        hm.sel_start_pos = Some(hm.byte_caret_metrics(a));
        hm.sel_end_pos = Some(hm.byte_caret_metrics(b));
    }
    hm
}

// ---------------------------------------------------------------------------
// Multi-Line Text Input
// ---------------------------------------------------------------------------

/// Measures the adaptive logical height for a wrapped multi-line text input, clamped between
/// `min_lines` and `max_lines` plus `padding.vertical()`.
pub fn measure_text_input_height(
    text: &mut TextEngine,
    width: f32,
    state: &TextInputState,
    font_size: f32,
    min_lines: usize,
    max_lines: usize,
    padding: Edges,
) -> f32 {
    let spec = TextStyle::sans(font_size.max(1.0), Color::TRANSPARENT);
    let lh = spec.effective_line_height();
    let min_l = min_lines.max(1);
    let max_l = max_lines.max(min_l);
    let min_h = min_l as f32 * lh + padding.vertical();
    let max_h = max_l as f32 * lh + padding.vertical();

    let shown = state.display_text();
    if shown.is_empty() {
        return min_h;
    }

    let inner_w = (width - padding.horizontal()).max(24.0);
    let ml = text.measure_multiline_cursor(&shown, spec, inner_w, state.display_cursor_byte(&shown));
    (ml.height + padding.vertical()).clamp(min_h, max_h)
}

/// Renders a wrapped multi-line themed text input with vertical auto-scroll, multi-line selection
/// rectangles, inline highlight spans, IME preedit underline, caret, and strict clip rect.
///
/// Updates `state.scroll_y` to keep the caret visible and returns a [`TextInputHitMap`].
pub fn draw_text_input_multiline(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    theme: &Theme,
    rect: Rect,
    state: &mut TextInputState,
    opts: &TextInputDrawOptions,
) -> TextInputHitMap {
    if rect.is_empty() {
        return TextInputHitMap {
            rect,
            multiline: true,
            value_len: state.value.len(),
            ..TextInputHitMap::default()
        };
    }

    let focused = opts.focused.unwrap_or(state.focused) && !opts.disabled;
    draw_input_chrome(dl, theme, rect, focused, opts);

    let shown = state.display_text();
    let is_ph = shown.is_empty();
    let fg = if opts.disabled {
        theme.palette.ink_dim.mul_alpha(0.55)
    } else if is_ph {
        theme.palette.ink_dim
    } else {
        theme.palette.ink
    };
    let font_size = opts.font_size.unwrap_or_else(|| theme.sp(13.0));
    let spec = if opts.mono {
        TextStyle::mono(font_size, fg)
    } else {
        TextStyle::sans(font_size, fg)
    };
    let lh = spec.effective_line_height();
    let inner_w = (rect.w - opts.padding.horizontal()).max(24.0);
    let inner_h = (rect.h - opts.padding.vertical()).max(lh);

    let cur_b = if is_ph {
        0
    } else {
        state.display_cursor_byte(&shown)
    };
    let ml = text.measure_multiline_cursor(&shown, spec, inner_w, cur_b);

    if ml.height <= inner_h {
        state.scroll_y = 0.0;
    } else {
        state.ensure_cursor_visible(0.0, ml.cursor_y, ml.cursor_line_h, inner_w, inner_h, 0.0);
        let max_scroll = (ml.height - inner_h).max(0.0);
        state.scroll_y = state.scroll_y.clamp(0.0, max_scroll);
    }

    let compact_single_line =
        (is_ph || ml.line_count <= 1) && rect.h <= lh + opts.padding.vertical() + 14.0;
    let base_text_y = rect.y
        + if compact_single_line {
            (rect.h - lh) * 0.5
        } else {
            opts.padding.top
        };
    let text_origin_x = rect.x + opts.padding.left;
    let text_origin_y = base_text_y - state.scroll_y;

    let sel_range = if is_ph {
        None
    } else {
        state.display_selection_bytes(&shown)
    };
    let has_sel = sel_range.is_some();

    let clip_pad_l = (opts.padding.left - 2.0).max(2.0);
    let clip_pad_r = (opts.padding.right - 2.0).max(2.0);
    let clip_pad_t = (opts.padding.top * 0.45).clamp(2.0, 6.0);
    let clip_pad_b = (opts.padding.bottom * 0.45).clamp(2.0, 6.0);
    let clip = Rect::new(
        rect.x + clip_pad_l,
        rect.y + clip_pad_t,
        (rect.w - clip_pad_l - clip_pad_r).max(0.0),
        (rect.h - clip_pad_t - clip_pad_b).max(0.0),
    );
    dl.push_clip(clip);

    let mut sel_bounds: Option<Rect> = None;
    if focused
        && let Some((s0, s1)) = sel_range
    {
        for span in text.measure_wrapped_span_rects(&shown, spec, inner_w, &[(s0, s1)]) {
            let sr = Rect::new(
                text_origin_x + span.rect.x,
                text_origin_y + span.rect.y,
                span.rect.w.max(3.0),
                span.rect.h,
            );
            dl.round_rect(sr, 4.0, theme.palette.selection);
            sel_bounds = Some(match sel_bounds {
                None => sr,
                Some(u) => u.union(sr),
            });
        }
    }

    let highlights = if is_ph {
        Vec::new()
    } else {
        build_display_highlights(state, &shown)
    };

    if is_ph {
        let placeholder_str = opts
            .placeholder
            .as_deref()
            .unwrap_or(state.placeholder.as_str());
        if !placeholder_str.is_empty() {
            text.draw_wrapped(
                dl,
                atlas,
                placeholder_str,
                text_origin_x,
                text_origin_y,
                inner_w,
                spec,
            );
        }
    } else if !highlights.is_empty() {
        text.draw_wrapped_with_highlights(
            dl,
            atlas,
            &shown,
            text_origin_x,
            text_origin_y,
            inner_w,
            spec,
            &highlights,
        );
    } else {
        text.draw_wrapped(dl, atlas, &shown, text_origin_x, text_origin_y, inner_w, spec);
    }

    // IME preedit composition underline on wrapped lines.
    if let Some((pre_start, pre_end)) = display_preedit_range(state, &shown) {
        for span in text.measure_wrapped_span_rects(&shown, spec, inner_w, &[(pre_start, pre_end)])
        {
            dl.rect(
                Rect::new(
                    text_origin_x + span.rect.x + 2.0,
                    text_origin_y + span.rect.bottom() - 1.5,
                    (span.rect.w - 4.0).max(4.0),
                    1.5,
                ),
                theme.palette.primary,
            );
        }
    }

    let caret_alpha = resolve_caret_alpha(state, opts);
    if focused && !has_sel && caret_alpha > 0.01 {
        let cx = text_origin_x + if is_ph { 0.0 } else { ml.cursor_x };
        let ch = ml.cursor_line_h.clamp(14.0, 20.0);
        let cy = text_origin_y + ml.cursor_y + (ml.cursor_line_h - ch) * 0.5;
        dl.round_rect(
            Rect::new(cx, cy, 1.8, ch),
            0.9,
            theme.palette.primary.mul_alpha(caret_alpha),
        );
    }

    dl.pop_clip();

    let mut ml_map = if is_ph {
        MultilineHitMap {
            lines: vec![VisualLineHit {
                top_y: 0.0,
                bottom_y: lh,
                stops: vec![(0.0, 0)],
            }],
            text_len: 0,
            width: 0.0,
            height: lh,
        }
    } else {
        let mut m = text.build_multiline_hit_map(&shown, spec, inner_w);
        for line in &mut m.lines {
            remap_visual_line_to_value(line, state);
        }
        m.text_len = state.value.len();
        m
    };
    ml_map.text_len = state.value.len();

    let mut hm = TextInputHitMap {
        rect,
        text_origin: Point::new(text_origin_x, text_origin_y),
        multiline: true,
        value_len: state.value.len(),
        caret_pos: (
            text_origin_x + if is_ph { 0.0 } else { ml.cursor_x },
            text_origin_y + ml.cursor_y,
            ml.cursor_line_h,
        ),
        sel_start_pos: None,
        sel_end_pos: None,
        sel_bounds,
        inner: HitMapInner::Multi(ml_map),
    };
    if let Some((a, b)) = state.selection_bytes() {
        hm.sel_start_pos = Some(hm.byte_caret_metrics(a));
        hm.sel_end_pos = Some(hm.byte_caret_metrics(b));
    }
    hm
}

// ---------------------------------------------------------------------------
// Growing Pill Composer
// ---------------------------------------------------------------------------

/// Configurable leading or trailing icon action button embedded in a [`ComposerPillConfig`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposerAction {
    pub id: String,
    pub icon: IconId,
    pub active: bool,
    pub disabled: bool,
}

impl ComposerAction {
    pub fn new(id: impl Into<String>, icon: impl Into<IconId>) -> Self {
        Self {
            id: id.into(),
            icon: icon.into(),
            active: false,
            disabled: false,
        }
    }

    pub fn with_active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Visual & layout configuration for a growing pill-shaped multi-line composer.
#[derive(Debug, Clone, PartialEq)]
pub struct ComposerPillConfig {
    pub min_height: f32,
    pub max_height: f32,
    pub font_size: Option<f32>,
    pub action_button_size: f32,
    pub action_gap: f32,
    /// Optional primary action orb icon on the trailing edge (defaults to `CoreIcon::Send`).
    pub primary_action_icon: Option<IconId>,
    pub primary_action_size: f32,
    pub primary_action_enabled: bool,
    pub disabled: bool,
    pub caret_blink_alpha: Option<f32>,
}

impl Default for ComposerPillConfig {
    fn default() -> Self {
        Self {
            min_height: 50.0,
            max_height: 220.0,
            font_size: None,
            action_button_size: 30.0,
            action_gap: 4.0,
            primary_action_icon: Some(IconId::Core(CoreIcon::Send)),
            primary_action_size: 38.0,
            primary_action_enabled: true,
            disabled: false,
            caret_blink_alpha: None,
        }
    }
}

impl ComposerPillConfig {
    pub fn with_heights(mut self, min_height: f32, max_height: f32) -> Self {
        self.min_height = min_height.max(36.0);
        self.max_height = max_height.max(self.min_height);
        self
    }

    pub fn with_primary_icon(mut self, icon: Option<IconId>) -> Self {
        self.primary_action_icon = icon;
        self
    }

    pub fn with_primary_enabled(mut self, enabled: bool) -> Self {
        self.primary_action_enabled = enabled;
        self
    }

    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Interactive hit regions returned by [`draw_composer_pill`] and [`draw_composer_pill_with_actions`].
#[derive(Debug, Clone)]
pub struct ComposerPillRects {
    pub container: Rect,
    pub text_area: Rect,
    pub leading_actions: Vec<Rect>,
    pub trailing_actions: Vec<Rect>,
    pub primary_action: Option<Rect>,
    pub hit_map: TextInputHitMap,
}

fn composer_rails_width(
    leading_count: usize,
    trailing_count: usize,
    config: &ComposerPillConfig,
) -> (f32, f32) {
    let pad_l = 12.0;
    let pad_r = 7.0;
    let btn = config.action_button_size;
    let gap = config.action_gap;

    let lead_w = if leading_count == 0 {
        pad_l
    } else {
        pad_l
            + leading_count as f32 * btn
            + leading_count.saturating_sub(1) as f32 * gap
            + 8.0
    };

    let mut trail_w = pad_r;
    if config.primary_action_icon.is_some() {
        trail_w += config.primary_action_size + 6.0;
    }
    if trailing_count > 0 {
        trail_w += trailing_count as f32 * btn
            + trailing_count.saturating_sub(1) as f32 * gap
            + 8.0;
    } else if config.primary_action_icon.is_none() {
        trail_w = 12.0;
    }

    (lead_w, trail_w)
}

/// Computes the exact adaptive height of a growing pill composer given its outer width,
/// text input state, leading/trailing action counts, and [`ComposerPillConfig`].
pub fn measure_composer_height(
    text: &mut TextEngine,
    theme: &Theme,
    width: f32,
    state: &TextInputState,
    leading_count: usize,
    trailing_count: usize,
    config: &ComposerPillConfig,
) -> f32 {
    let min_h = config.min_height.max(36.0);
    let max_h = config.max_height.max(min_h);
    let shown = state.display_text();
    if shown.is_empty() {
        return min_h;
    }
    let (lead_w, trail_w) = composer_rails_width(leading_count, trailing_count, config);
    let text_w = (width - lead_w - trail_w - 8.0).max(40.0);
    let font_size = config.font_size.unwrap_or_else(|| theme.sp(13.2));
    let spec = TextStyle::sans(font_size, Color::TRANSPARENT);
    let ml = text.measure_multiline_cursor(&shown, spec, text_w, state.display_cursor_byte(&shown));
    (ml.height + 26.0).clamp(min_h, max_h)
}

/// Draws a themed pill-shaped growing multi-line composer with no extra side buttons
/// (retaining only the optional primary submit orb from `config`).
#[allow(clippy::too_many_arguments)]
pub fn draw_composer_pill(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    state: &mut TextInputState,
    config: &ComposerPillConfig,
) -> ComposerPillRects {
    draw_composer_pill_with_actions(dl, text, atlas, icons, theme, rect, state, &[], &[], None, config)
}

/// Draws a themed pill-shaped growing multi-line composer with arbitrary leading and trailing
/// [`ComposerAction`] icon buttons and an optional primary submit orb.
#[allow(clippy::too_many_arguments)]
pub fn draw_composer_pill_with_actions(
    dl: &mut DrawList,
    text: &mut TextEngine,
    atlas: &mut TextureAtlas,
    icons: &IconRegistry,
    theme: &Theme,
    rect: Rect,
    state: &mut TextInputState,
    leading_actions: &[ComposerAction],
    trailing_actions: &[ComposerAction],
    hovered_action_id: Option<&str>,
    config: &ComposerPillConfig,
) -> ComposerPillRects {
    if rect.is_empty() {
        return ComposerPillRects {
            container: rect,
            text_area: Rect::ZERO,
            leading_actions: Vec::new(),
            trailing_actions: Vec::new(),
            primary_action: None,
            hit_map: TextInputHitMap::default(),
        };
    }

    let focused = state.focused && !config.disabled;
    let alpha_mul = if config.disabled { 0.55 } else { 1.0 };
    let cap_radius = theme.radii.pill.min(rect.h * 0.5).min(25.0);

    if focused && theme.ambient_effects {
        dl.ambient_pool(
            rect.inset(-6.0),
            theme.palette.glow_secondary.mul_alpha(0.24),
            0.0,
        );
    }

    let surf = &theme.surfaces.input;
    let (border_w, border_col) = if focused {
        (
            surf.border_width.max(1.0),
            theme
                .palette
                .focus_ring
                .mul_alpha(if theme.scheme.is_high_contrast() {
                    1.0
                } else {
                    0.35
                }),
        )
    } else {
        (surf.border_width, surf.border_color.mul_alpha(alpha_mul))
    };

    dl.rect_shadow(
        rect,
        cap_radius,
        surf.top.mul_alpha(alpha_mul),
        surf.bottom.mul_alpha(alpha_mul),
        surf.shadow_color.mul_alpha(alpha_mul),
        surf.shadow_offset[0],
        surf.shadow_offset[1].max(if theme.scheme.is_high_contrast() {
            0.0
        } else {
            4.0
        }),
        surf.shadow_blur,
        0.0,
        surf.sheen_alpha * alpha_mul,
        0.0,
        border_w,
        border_col,
        false,
    );

    // Anchor buttons to the bottom band so multi-line text grows upward smoothly.
    let anchor_band_center_y = rect.bottom() - (config.min_height * 0.5).min(rect.h * 0.5);
    let btn_sz = config.action_button_size.min(rect.h - 6.0).max(20.0);
    let btn_y = anchor_band_center_y - btn_sz * 0.5;
    let gap = config.action_gap;
    let ico_pad = (btn_sz * 0.22).clamp(4.5, 7.5);

    let draw_action_btn =
        |dl: &mut DrawList, atlas: &mut TextureAtlas, action: &ComposerAction, br: Rect| {
            let act_disabled = config.disabled || action.disabled;
            let is_hov = hovered_action_id == Some(action.id.as_str()) && !act_disabled;
            if action.active {
                dl.rect_bordered(
                    br.inset(1.0),
                    (br.h - 2.0) * 0.5,
                    theme.palette.selection,
                    1.0,
                    theme.palette.primary.mul_alpha(0.55),
                );
            } else if is_hov {
                dl.round_rect(br.inset(1.0), (br.h - 2.0) * 0.5, theme.surfaces.button_hover.top);
            }
            let ic_col = if act_disabled {
                theme.palette.ink_dim.mul_alpha(0.45)
            } else if action.active {
                theme.palette.primary
            } else if is_hov {
                theme.palette.ink_strong
            } else {
                theme.palette.ink_muted
            };
            dl.icon(atlas, icons, action.icon, br.inset(ico_pad), ic_col);
        };

    // Leading action buttons
    let mut lead_rects = Vec::with_capacity(leading_actions.len());
    let mut lx = rect.x + 12.0;
    for action in leading_actions {
        let br = Rect::new(lx, btn_y, btn_sz, btn_sz);
        draw_action_btn(dl, atlas, action, br);
        lead_rects.push(br);
        lx += btn_sz + gap;
    }

    // Trailing primary orb + trailing action buttons (right-to-left placement)
    let mut rx = rect.right() - 7.0;
    let primary_rect = config.primary_action_icon.map(|prim_icon| {
        let p_sz = config.primary_action_size.min(rect.h - 8.0).max(24.0);
        rx -= p_sz;
        let pr = Rect::new(rx, anchor_band_center_y - p_sz * 0.5, p_sz, p_sz);
        let p_enabled = config.primary_action_enabled && !config.disabled;
        let p_alpha = if p_enabled { 1.0 } else { 0.40 };
        if p_enabled && theme.ambient_effects {
            dl.ambient_pool(
                pr.inset(-5.0),
                theme.palette.primary.with_alpha(0.022),
                0.0,
            );
        }
        let p_surf = &theme.surfaces.button_primary;
        dl.rect_shadow(
            pr,
            pr.h * 0.5,
            p_surf.top.mul_alpha(p_alpha),
            theme.palette.primary_deep.lerp(p_surf.bottom, 0.35).mul_alpha(p_alpha),
            theme.palette.shadow_soft.mul_alpha(p_alpha),
            0.0,
            if theme.scheme.is_high_contrast() { 0.0 } else { 3.5 },
            if theme.scheme.is_high_contrast() { 0.0 } else { 10.0 },
            0.0,
            p_surf.sheen_alpha * p_alpha,
            0.0,
            p_surf.border_width,
            p_surf.border_color.mul_alpha(p_alpha),
            false,
        );
        let p_ico_pad = (p_sz * 0.27).clamp(6.0, 11.5);
        dl.icon(
            atlas,
            icons,
            prim_icon,
            pr.inset(p_ico_pad),
            theme.palette.ink_on_primary.mul_alpha(p_alpha),
        );
        rx -= 6.0;
        pr
    });

    let mut trail_rects = vec![Rect::ZERO; trailing_actions.len()];
    for (idx, action) in trailing_actions.iter().enumerate().rev() {
        rx -= btn_sz;
        let br = Rect::new(rx, btn_y, btn_sz, btn_sz);
        draw_action_btn(dl, atlas, action, br);
        trail_rects[idx] = br;
        rx -= gap;
    }

    let text_left = if leading_actions.is_empty() {
        rect.x + 12.0
    } else {
        lx + 4.0
    };
    let text_right = if trailing_actions.is_empty() && primary_rect.is_none() {
        rect.right() - 12.0
    } else {
        rx - 4.0
    };
    let text_area = Rect::new(
        text_left,
        rect.y,
        (text_right - text_left).max(32.0),
        rect.h,
    );

    let font_size = config.font_size.unwrap_or_else(|| theme.sp(13.2));
    let input_opts = TextInputDrawOptions {
        style: TextInputStyle::Ghost,
        placeholder: None,
        focused: Some(focused),
        disabled: config.disabled,
        mono: false,
        font_size: Some(font_size),
        padding: Edges::xy(4.0, 12.0),
        corner_radius: None,
        show_focus_ring: false,
        caret_blink_alpha: config.caret_blink_alpha,
    };
    let hit_map = draw_text_input_multiline(dl, text, atlas, theme, text_area, state, &input_opts);

    ComposerPillRects {
        container: rect,
        text_area,
        leading_actions: lead_rects,
        trailing_actions: trail_rects,
        primary_action: primary_rect,
        hit_map,
    }
}
