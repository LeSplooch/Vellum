//! Typography styling, hit-testing maps, multiline cursor layout, highlight spans,
//! and cache telemetry types for `vellum-text`.

use serde::{Deserialize, Serialize};
use vellum_core::{Color, Rect};

use crate::font_config::FontFamily;

/// Typography styling descriptor with calibrated line-height multiplier presets
/// plus decoration (`underline`, `strikethrough`) and `letter_spacing` support.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub family: FontFamily,
    pub size: f32,
    pub line_height: f32,
    pub weight: u16,
    pub italic: bool,
    pub color: Color,
    pub underline: bool,
    pub strikethrough: bool,
    pub letter_spacing: f32,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self::sans(14.0, Color::WHITE)
    }
}

impl TextStyle {
    /// Regular sans-serif (`weight = 400`, `line_height = size * 1.38`).
    pub const fn sans(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Sans,
            size,
            line_height: size * 1.38,
            weight: 400,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Medium sans-serif (`weight = 500`, `line_height = size * 1.36`).
    pub const fn sans_medium(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Sans,
            size,
            line_height: size * 1.36,
            weight: 500,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Semibold sans-serif (`weight = 600`, `line_height = size * 1.35`).
    pub const fn sans_semibold(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Sans,
            size,
            line_height: size * 1.35,
            weight: 600,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Bold sans-serif (`weight = 700`, `line_height = size * 1.34`).
    pub const fn sans_bold(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Sans,
            size,
            line_height: size * 1.34,
            weight: 700,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Italic sans-serif (`weight = 400`, `line_height = size * 1.38`).
    pub const fn sans_italic(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Sans,
            size,
            line_height: size * 1.38,
            weight: 400,
            italic: true,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Bold italic sans-serif (`weight = 700`, `line_height = size * 1.34`).
    pub const fn sans_bold_italic(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Sans,
            size,
            line_height: size * 1.34,
            weight: 700,
            italic: true,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Readable long-form body prose (`Sans`, `weight = 400`, `line_height = size * 1.50`).
    pub const fn prose(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Sans,
            size,
            line_height: size * 1.50,
            weight: 400,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Regular display/HUD chrome slot (`weight = 400`, falls back to `Sans` when unset).
    pub const fn display(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Display,
            size,
            line_height: size * 1.28,
            weight: 400,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Medium display/HUD chrome slot (`weight = 500`, falls back to `Sans` when unset).
    pub const fn display_medium(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Display,
            size,
            line_height: size * 1.28,
            weight: 500,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Semibold display/HUD chrome slot (`weight = 600`, falls back to `Sans` when unset).
    pub const fn display_semibold(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Display,
            size,
            line_height: size * 1.26,
            weight: 600,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Bold display/HUD chrome slot (`weight = 700`, falls back to `Sans` when unset).
    pub const fn display_bold(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Display,
            size,
            line_height: size * 1.24,
            weight: 700,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Upright serif (`weight = 400`, `line_height = size * 1.30`).
    pub const fn serif(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Serif,
            size,
            line_height: size * 1.30,
            weight: 400,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Display serif italic (`weight = 500`, `line_height = size * 1.12`).
    pub const fn serif_italic(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::SerifItalic,
            size,
            line_height: size * 1.12,
            weight: 500,
            italic: true,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Monospace (`weight = 400`, `line_height = size * 1.32`).
    pub const fn mono(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Mono,
            size,
            line_height: size * 1.32,
            weight: 400,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Semibold monospace (`weight = 600`, `line_height = size * 1.32`) for tabular emphasis.
    pub const fn mono_semibold(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Mono,
            size,
            line_height: size * 1.32,
            weight: 600,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Bold monospace (`weight = 700`, `line_height = size * 1.30`) for dense tabular figures.
    pub const fn mono_bold(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Mono,
            size,
            line_height: size * 1.30,
            weight: 700,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Handwriting / cursive slot (`weight = 500`, `line_height = size * 1.28`).
    pub const fn hand(size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Hand,
            size,
            line_height: size * 1.28,
            weight: 500,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    /// Custom registered font family (`weight = 400`, `line_height = size * 1.38`).
    pub const fn custom(family: &'static str, size: f32, color: Color) -> Self {
        Self {
            family: FontFamily::Custom(family),
            size,
            line_height: size * 1.38,
            weight: 400,
            italic: false,
            color,
            underline: false,
            strikethrough: false,
            letter_spacing: 0.0,
        }
    }

    pub const fn with_weight(mut self, weight: u16) -> Self {
        self.weight = weight;
        self
    }

    pub const fn with_italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }

    pub const fn with_line_height(mut self, line_height: f32) -> Self {
        self.line_height = line_height;
        self
    }

    pub const fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub const fn with_underline(mut self, underline: bool) -> Self {
        self.underline = underline;
        self
    }

    pub const fn with_strikethrough(mut self, strikethrough: bool) -> Self {
        self.strikethrough = strikethrough;
        self
    }

    pub const fn with_letter_spacing(mut self, letter_spacing: f32) -> Self {
        self.letter_spacing = letter_spacing;
        self
    }

    /// Effective sanitized font size (`>= 1.0`).
    #[inline]
    pub fn effective_size(self) -> f32 {
        if self.size.is_finite() {
            self.size.max(1.0)
        } else {
            14.0
        }
    }

    /// Effective sanitized line height (`>= effective_size`).
    #[inline]
    pub fn effective_line_height(self) -> f32 {
        let sz = self.effective_size();
        if self.line_height.is_finite() {
            self.line_height.max(sz)
        } else {
            sz * 1.38
        }
    }
}

/// Inline byte-range styling highlight passed to [`crate::TextEngine::draw_wrapped_with_highlights`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextHighlight {
    pub byte_start: usize,
    pub byte_end: usize,
    pub color: Option<Color>,
    pub background: Option<Color>,
    pub underline: bool,
    pub corner_radius: f32,
}

impl TextHighlight {
    /// Creates a background-only highlight span (e.g. text selection or search match).
    pub const fn background(byte_start: usize, byte_end: usize, background: Color) -> Self {
        Self {
            byte_start,
            byte_end,
            color: None,
            background: Some(background),
            underline: false,
            corner_radius: 4.0,
        }
    }

    /// Creates a foreground-colored highlight span (e.g. mention, hashtag, or link).
    pub const fn colored(
        byte_start: usize,
        byte_end: usize,
        color: Color,
        background: Option<Color>,
    ) -> Self {
        Self {
            byte_start,
            byte_end,
            color: Some(color),
            background,
            underline: false,
            corner_radius: 4.0,
        }
    }

    pub const fn with_underline(mut self, underline: bool) -> Self {
        self.underline = underline;
        self
    }

    pub const fn with_corner_radius(mut self, radius: f32) -> Self {
        self.corner_radius = radius;
        self
    }
}

/// Character/grapheme hit-test stops for one visual line in logical coordinates relative to the
/// text origin.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VisualLineHit {
    pub top_y: f32,
    pub bottom_y: f32,
    /// Sorted `(x_rel_px, byte_offset)` stops across this visual line.
    pub stops: Vec<(f32, usize)>,
}

impl VisualLineHit {
    /// Returns the height of this visual line in logical pixels.
    #[inline]
    pub fn height(&self) -> f32 {
        (self.bottom_y - self.top_y).max(0.0)
    }

    /// Returns the first byte offset covered by this visual line.
    #[inline]
    pub fn first_byte(&self) -> usize {
        self.stops.first().map(|s| s.1).unwrap_or(0)
    }

    /// Returns the last byte offset covered by this visual line.
    #[inline]
    pub fn last_byte(&self) -> usize {
        self.stops.last().map(|s| s.1).unwrap_or(0)
    }

    /// Resolves a horizontal offset relative to the text origin to the nearest UTF-8 byte boundary.
    pub fn hit_test_x(&self, rel_x: f32) -> usize {
        if self.stops.is_empty() {
            return 0;
        }
        if self.stops.len() == 1 || rel_x <= self.stops[0].0 {
            return self.stops[0].1;
        }
        for pair in self.stops.windows(2) {
            let (x0, b0) = pair[0];
            let (x1, b1) = pair[1];
            let mid = (x0 + x1) * 0.5;
            if rel_x <= mid {
                return b0;
            }
            if rel_x <= x1 {
                return b1;
            }
        }
        self.stops.last().map(|s| s.1).unwrap_or(0)
    }

    /// Interpolates the horizontal offset (relative to text origin) for a UTF-8 byte offset.
    pub fn x_for_byte(&self, byte_idx: usize) -> f32 {
        if self.stops.is_empty() {
            return 0.0;
        }
        if byte_idx <= self.stops[0].1 {
            return self.stops[0].0;
        }
        for pair in self.stops.windows(2) {
            let (x0, b0) = pair[0];
            let (x1, b1) = pair[1];
            if byte_idx == b0 {
                return x0;
            }
            if byte_idx == b1 {
                return x1;
            }
            if byte_idx > b0 && byte_idx < b1 {
                let t = (byte_idx - b0) as f32 / (b1 - b0).max(1) as f32;
                return x0 + (x1 - x0) * t;
            }
        }
        self.stops.last().map(|s| s.0).unwrap_or(0.0)
    }
}

/// Complete hit-testing map for a single unwrapped line of text (`Wrap::None`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SingleLineHitMap {
    pub line: VisualLineHit,
    pub text_len: usize,
    pub width: f32,
    pub height: f32,
}

impl SingleLineHitMap {
    /// Resolves a horizontal offset relative to text origin to the nearest UTF-8 byte offset.
    #[inline]
    pub fn hit_test(&self, rel_x: f32) -> usize {
        self.line.hit_test_x(rel_x).min(self.text_len)
    }

    /// Returns the horizontal caret X relative to text origin for `byte_idx`.
    #[inline]
    pub fn byte_x(&self, byte_idx: usize) -> f32 {
        self.line.x_for_byte(byte_idx.min(self.text_len))
    }

    /// Returns the sorted `(x_rel_px, byte_offset)` stops on this line.
    #[inline]
    pub fn stops(&self) -> &[(f32, usize)] {
        &self.line.stops
    }
}

/// Complete hit-testing map for wrapped multiline text (`Wrap::WordOrGlyph` + `Shaping::Advanced`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MultilineHitMap {
    pub lines: Vec<VisualLineHit>,
    pub text_len: usize,
    pub width: f32,
    pub height: f32,
}

impl MultilineHitMap {
    /// Resolves a point `(rel_x, rel_y)` relative to text origin to the nearest UTF-8 byte offset.
    pub fn hit_test(&self, rel_x: f32, rel_y: f32) -> usize {
        let Some(first) = self.lines.first() else {
            return self.text_len;
        };
        let last = self.lines.last().unwrap();
        let line = if rel_y <= first.top_y {
            first
        } else if rel_y >= last.bottom_y {
            last
        } else {
            self.lines
                .iter()
                .find(|l| rel_y >= l.top_y && rel_y < l.bottom_y)
                .unwrap_or(last)
        };
        line.hit_test_x(rel_x).min(self.text_len)
    }

    /// Returns `(rel_x, top_y, line_height)` for a UTF-8 byte offset inside the wrapped text.
    pub fn byte_pos(&self, byte_idx: usize) -> (f32, f32, f32) {
        let Some(last) = self.lines.last() else {
            return (0.0, 0.0, 18.0);
        };
        let target = byte_idx.min(self.text_len);
        for line in &self.lines {
            let first_b = line.first_byte();
            let last_b = line.last_byte();
            if target >= first_b && target <= last_b {
                return (line.x_for_byte(target), line.top_y, line.height().max(1.0));
            }
        }
        let x = last.stops.last().map(|s| s.0).unwrap_or(0.0);
        (x, last.top_y, last.height().max(1.0))
    }

    /// Moves a caret vertically by one visual line (`dir < 0` up, `dir > 0` down), preserving
    /// `desired_x` across shorter intermediate lines.
    pub fn move_vertical(
        &self,
        cur_byte: usize,
        dir: i32,
        desired_x: Option<f32>,
    ) -> Option<(usize, f32)> {
        if self.lines.is_empty() {
            return None;
        }
        let target = cur_byte.min(self.text_len);
        let mut line_idx = self.lines.len().saturating_sub(1);
        for (i, line) in self.lines.iter().enumerate() {
            if target >= line.first_byte() && target <= line.last_byte() {
                line_idx = i;
                break;
            }
        }
        let cur_x = self.lines[line_idx].x_for_byte(target);
        let target_x = desired_x.unwrap_or(cur_x);
        if dir < 0 {
            if line_idx == 0 {
                return Some((0, target_x));
            }
            return Some((
                self.lines[line_idx - 1].hit_test_x(target_x).min(self.text_len),
                target_x,
            ));
        }
        if line_idx + 1 >= self.lines.len() {
            return Some((self.text_len, target_x));
        }
        Some((
            self.lines[line_idx + 1].hit_test_x(target_x).min(self.text_len),
            target_x,
        ))
    }
}

/// Measured bounds and exact caret geometry for wrapped multiline text.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MultilineCursorLayout {
    pub width: f32,
    pub height: f32,
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub cursor_line_h: f32,
    pub line_count: usize,
}

/// Visual rectangle corresponding to one byte span on a single wrapped line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpanRect {
    pub span_index: usize,
    pub rect: Rect,
}

/// Opt-in telemetry record captured by [`crate::TextEngine`] during a frame when text
/// introspection is enabled (e.g., by Vellum DevTools or layout/WCAG audits).
///
/// Zero spans are recorded when capture is disabled (the default).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CapturedTextSpan {
    pub text: String,
    pub bounds: Rect,
    pub clip_rect: Rect,
    pub clipped: bool,
    pub font_size: f32,
    pub weight: u16,
    pub italic: bool,
    pub family: String,
    pub color: Color,
    pub had_tofu: bool,
    pub wrapped: bool,
    pub truncated: bool,
}

/// Shaping, glyph rasterization, clip-culling, and eviction counters reported by
/// [`crate::TextEngine::take_cache_stats`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextCacheStats {
    pub shape_hits: u64,
    pub shape_misses: u64,
    pub glyph_hits: u64,
    pub glyph_misses: u64,
    pub culled_draws: u64,
    pub evictions: u64,
}

impl TextCacheStats {
    /// Returns the shaping cache hit ratio in `[0.0, 1.0]`.
    pub fn shape_hit_rate(&self) -> f32 {
        let total = self.shape_hits.saturating_add(self.shape_misses);
        if total == 0 {
            0.0
        } else {
            self.shape_hits as f32 / total as f32
        }
    }

    /// Returns the glyph atlas cache hit ratio in `[0.0, 1.0]`.
    pub fn glyph_hit_rate(&self) -> f32 {
        let total = self.glyph_hits.saturating_add(self.glyph_misses);
        if total == 0 {
            0.0
        } else {
            self.glyph_hits as f32 / total as f32
        }
    }
}
