//! Pure state-machine text input engine with zero rendering dependencies.
//!
//! Features:
//! - Grapheme-safe cursor and selection tracking (ZWJ emoji, combining marks, skin tones,
//!   regional-indicator flags, and CRLF pairs)
//! - Word-jump navigation and deletion (`Ctrl+Left/Right`, `Ctrl+Shift+Left/Right`,
//!   `Ctrl+Backspace`, `Ctrl+Delete`)
//! - Selection helpers including pointer click/drag and double/triple-click word/line selection
//! - 64-entry undo/redo history with typing coalescing
//! - Password masking helpers
//! - IME preedit composition and UTF-16 Android/iOS IME synchronization
//! - Horizontal & vertical caret auto-scroll bookkeeping
//! - Inline highlight spans

use serde::{Deserialize, Serialize};
use vellum_core::{Color, Key, NamedKey, UiEvent};

/// Maximum number of snapshots retained in [`TextInputState`]'s undo stack.
pub const UNDO_CAPACITY: usize = 64;

/// Colored inline syntax/mention/match highlight span over byte range `byte_start..byte_end`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InlineHighlightSpan {
    pub byte_start: usize,
    pub byte_end: usize,
    pub color: Color,
    pub background: Option<Color>,
}

impl InlineHighlightSpan {
    pub const fn new(
        byte_start: usize,
        byte_end: usize,
        color: Color,
        background: Option<Color>,
    ) -> Self {
        Self {
            byte_start,
            byte_end,
            color,
            background,
        }
    }
}

/// High-level semantic outcome emitted by [`TextInputState::handle_event`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TextInputAction {
    Changed,
    Submitted,
    Cancelled,
    #[default]
    None,
}

/// Clipboard shortcut detected from a keyboard event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClipboardShortcut {
    Copy,
    Cut,
    Paste,
}

fn is_extend_or_modifier(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x0300..=0x036F      // Combining Diacritical Marks
            | 0x1AB0..=0x1AFF // Combining Diacritical Marks Extended
            | 0x1DC0..=0x1DFF // Combining Diacritical Marks Supplement
            | 0x20D0..=0x20FF // Combining Diacritical Marks for Symbols (incl. 0x20E3 keycap)
            | 0xFE00..=0xFE0F // Variation Selectors (VS1..VS16)
            | 0xFE20..=0xFE2F // Combining Half Marks
            | 0x1F3FB..=0x1F3FF // Emoji Fitzpatrick skin-tone modifiers
            | 0xE0020..=0xE007F // Tag characters (subdivision flags)
            | 0xE0100..=0xE01EF // Variation Selectors Supplement
    )
}

fn is_regional_indicator(c: char) -> bool {
    matches!(c as u32, 0x1F1E6..=0x1F1FF)
}

/// Clamps `byte_idx` downward to a valid UTF-8 scalar boundary in `s`.
pub fn floor_char_boundary(s: &str, byte_idx: usize) -> usize {
    let mut safe = byte_idx.min(s.len());
    while safe > 0 && !s.is_char_boundary(safe) {
        safe -= 1;
    }
    safe
}

/// Returns the byte start of the extended grapheme cluster immediately before `cursor_byte`.
///
/// Handles CRLF (`\r\n`), combining marks, variation selectors, Fitzpatrick skin-tone modifiers,
/// ZWJ emoji sequences (`👨‍👩‍👧‍👦`, `👩‍💻`, `🏳️‍🌈`), and regional-indicator flag pairs (`🇺🇸🇫🇷`).
pub fn prev_grapheme_boundary(s: &str, cursor_byte: usize) -> usize {
    let safe = floor_char_boundary(s, cursor_byte);
    let prefix = &s[..safe];
    let mut chars = prefix.char_indices().rev();
    let Some((mut start, last)) = chars.next() else {
        return 0;
    };

    // CRLF is a single grapheme cluster (UAX #29 GB3).
    if last == '\n' {
        if let Some((cr_idx, '\r')) = chars.next() {
            return cr_idx;
        }
        return start;
    }

    // Regional Indicator flag pairs (UAX #29 GB12/GB13): pair from the start of the RI run.
    if is_regional_indicator(last) {
        let mut count = 1usize;
        let mut immediate_prev = start;
        for (i, c) in chars {
            if is_regional_indicator(c) {
                if count == 1 {
                    immediate_prev = i;
                }
                count += 1;
            } else {
                break;
            }
        }
        return if count.is_multiple_of(2) {
            immediate_prev
        } else {
            start
        };
    }

    // Combining marks / modifiers / variation selectors / ZWJ emoji chains.
    let mut need_base = is_extend_or_modifier(last) || last == '\u{200D}';
    for (i, prev) in chars {
        if prev == '\u{200D}' {
            // Joined via ZWJ: consume the joiner and pull in its preceding base/modifiers.
            start = i;
            need_base = true;
            continue;
        }
        if need_base {
            start = i;
            need_base = is_extend_or_modifier(prev);
            continue;
        }
        break;
    }
    start
}

/// Returns all grapheme cluster byte boundaries in `s`, ordered ascending from `0` to `s.len()`.
pub fn grapheme_boundaries(s: &str) -> Vec<usize> {
    let mut rev_bounds = vec![s.len()];
    let mut cur = s.len();
    while cur > 0 {
        let prev = prev_grapheme_boundary(s, cur);
        if prev >= cur {
            break;
        }
        rev_bounds.push(prev);
        cur = prev;
    }
    rev_bounds.reverse();
    rev_bounds
}

/// Returns the byte end of the grapheme cluster at or immediately after `cursor_byte`.
pub fn next_grapheme_boundary(s: &str, cursor_byte: usize) -> usize {
    let safe = floor_char_boundary(s, cursor_byte);
    if safe >= s.len() {
        return s.len();
    }
    let bounds = grapheme_boundaries(s);
    for &b in &bounds {
        if b > safe {
            return b;
        }
    }
    s.len()
}

/// Counts extended grapheme clusters in `s`.
pub fn grapheme_count(s: &str) -> usize {
    grapheme_boundaries(s).len().saturating_sub(1)
}

/// Converts a UTF-16 code-unit offset into a valid UTF-8 byte offset in `s`.
pub fn utf16_to_utf8_byte(s: &str, utf16_idx: usize) -> usize {
    let mut u16_acc = 0usize;
    for (bi, ch) in s.char_indices() {
        if u16_acc >= utf16_idx {
            return bi;
        }
        u16_acc += ch.len_utf16();
        if u16_acc > utf16_idx {
            return bi + ch.len_utf8();
        }
    }
    s.len()
}

/// Converts a UTF-8 byte offset into a UTF-16 code-unit offset in `s`.
pub fn utf8_to_utf16_units(s: &str, byte_idx: usize) -> usize {
    let safe = floor_char_boundary(s, byte_idx);
    s[..safe].chars().map(char::len_utf16).sum()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct UndoSnapshot {
    value: String,
    cursor_from_end: usize,
    selection_anchor_from_end: Option<usize>,
}

/// Pure, rendering-independent text input state machine.
#[derive(Debug, Clone)]
pub struct TextInputState {
    pub value: String,
    pub placeholder: String,
    pub focused: bool,
    pub password: bool,
    /// Active IME preedit composition `(text, optional_selection_byte_range_within_preedit)`.
    pub preedit: Option<(String, Option<(usize, usize)>)>,
    pub cursor_blink: f32,
    pub selected_all: bool,
    /// Caret offset measured in grapheme steps back from the end of `value` (`0` = end).
    /// Immune to stale indices if external code mutates `value` directly.
    pub cursor_from_end: usize,
    /// Anchor offset in grapheme steps back from the end when selecting a partial range.
    pub selection_anchor_from_end: Option<usize>,
    /// Preserved horizontal X (relative to text origin) during Up/Down multiline navigation.
    pub desired_x: Option<f32>,
    /// Horizontal viewport auto-scroll offset in logical pixels.
    pub scroll_x: f32,
    /// Vertical viewport auto-scroll offset in logical pixels.
    pub scroll_y: f32,
    /// Optional inline colored highlight spans over `value`.
    pub highlights: Vec<InlineHighlightSpan>,
    /// When `true` (default), plain `Enter` submits even in multiline inputs while `Shift+Enter`
    /// inserts `'\n'`. When `false`, plain `Enter` inserts `'\n'` and `Ctrl/Cmd+Enter` submits.
    pub submit_on_enter: bool,
    undo_stack: Vec<UndoSnapshot>,
    redo_stack: Vec<UndoSnapshot>,
    last_edit_was_typing: bool,
}

impl Default for TextInputState {
    fn default() -> Self {
        Self {
            value: String::new(),
            placeholder: String::new(),
            focused: false,
            password: false,
            preedit: None,
            cursor_blink: 0.0,
            selected_all: false,
            cursor_from_end: 0,
            selection_anchor_from_end: None,
            desired_x: None,
            scroll_x: 0.0,
            scroll_y: 0.0,
            highlights: Vec::new(),
            submit_on_enter: true,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_edit_was_typing: false,
        }
    }
}

impl TextInputState {
    pub fn new(placeholder: impl Into<String>) -> Self {
        Self {
            placeholder: placeholder.into(),
            ..Self::default()
        }
    }

    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.set_value(value);
        self
    }

    pub fn with_password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    pub fn with_submit_on_enter(mut self, submit_on_enter: bool) -> Self {
        self.submit_on_enter = submit_on_enter;
        self
    }

    /// Returns the active IME preedit slice if present.
    pub fn preedit_text(&self) -> &str {
        self.preedit.as_ref().map_or("", |(s, _)| s.as_str())
    }

    /// Sets or clears IME preedit composition text and optional caret/highlight range.
    pub fn set_preedit(&mut self, text: String, range: Option<(usize, usize)>) {
        if text.is_empty() {
            self.preedit = None;
        } else {
            self.preedit = Some((text, range));
        }
        self.cursor_blink = 0.0;
    }

    /// Clears any in-progress IME preedit composition.
    pub fn clear_preedit(&mut self) {
        self.preedit = None;
    }

    /// Commits IME text (clearing any active preedit) and inserts it at the caret.
    pub fn commit_text(&mut self, text: &str) {
        self.preedit = None;
        if !text.is_empty() {
            self.push_text(text);
        }
    }

    /// Returns a bullet-masked string (`•` per grapheme cluster) representing `self.value`.
    pub fn masked_text(&self) -> String {
        "•".repeat(grapheme_count(&self.value))
    }

    /// Returns the visual display text (password-masked when `self.password == true`,
    /// with any active IME preedit spliced at the caret).
    pub fn display_text(&self) -> String {
        let preedit = self.preedit_text();
        if self.value.is_empty() && preedit.is_empty() {
            return String::new();
        }
        let base = if self.password {
            self.masked_text()
        } else {
            self.value.clone()
        };
        if preedit.is_empty() {
            return base;
        }
        let byte_idx = self.display_cursor_byte_in(&base);
        format!("{}{}{}", &base[..byte_idx], preedit, &base[byte_idx..])
    }

    fn display_cursor_byte_in(&self, base_shown: &str) -> usize {
        if self.password {
            let bounds: Vec<usize> = base_shown
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(base_shown.len()))
                .collect();
            let max_steps = bounds.len().saturating_sub(1);
            let idx = max_steps.saturating_sub(self.cursor_from_end.min(max_steps));
            return bounds.get(idx).copied().unwrap_or(base_shown.len());
        }
        self.cursor_byte()
    }

    /// Byte offset of the caret inside `shown` (as returned by [`Self::display_text`]).
    pub fn display_cursor_byte(&self, shown: &str) -> usize {
        let preedit_len = self.preedit_text().len();
        let preedit_caret = self
            .preedit
            .as_ref()
            .and_then(|(s, r)| r.map(|(_, end)| floor_char_boundary(s, end)))
            .unwrap_or(preedit_len);
        let base_len = shown.len().saturating_sub(preedit_len);
        let base_pos = if self.password {
            let max_steps = grapheme_count(&self.value);
            let grapheme_idx = max_steps.saturating_sub(self.cursor_from_end.min(max_steps));
            (grapheme_idx * "•".len()).min(base_len)
        } else {
            self.cursor_byte().min(base_len)
        };
        (base_pos + preedit_caret).min(shown.len())
    }

    /// Returns a grapheme- and char-boundary-safe byte offset for the caret inside `self.value`.
    pub fn cursor_byte(&self) -> usize {
        self.byte_from_end_steps(self.cursor_from_end)
    }

    fn byte_from_end_steps(&self, from_end: usize) -> usize {
        if from_end == 0 || self.value.is_empty() {
            return self.value.len();
        }
        let bounds = grapheme_boundaries(&self.value);
        let max_steps = bounds.len().saturating_sub(1);
        let idx = max_steps.saturating_sub(from_end.min(max_steps));
        bounds[idx]
    }

    fn steps_from_end_at_byte(&self, byte_idx: usize) -> usize {
        let bounds = grapheme_boundaries(&self.value);
        let max_steps = bounds.len().saturating_sub(1);
        let target = byte_idx.min(self.value.len());
        let mut best_pos = 0usize;
        for (i, &b) in bounds.iter().enumerate() {
            if b <= target {
                best_pos = i;
            } else {
                break;
            }
        }
        max_steps.saturating_sub(best_pos)
    }

    fn push_undo(&mut self, coalescable_typing: bool) {
        if coalescable_typing && self.last_edit_was_typing && !self.undo_stack.is_empty() {
            self.redo_stack.clear();
            return;
        }
        self.undo_stack.push(UndoSnapshot {
            value: self.value.clone(),
            cursor_from_end: self.cursor_from_end,
            selection_anchor_from_end: self.selection_anchor_from_end,
        });
        if self.undo_stack.len() > UNDO_CAPACITY {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.last_edit_was_typing = coalescable_typing;
    }

    /// Returns the ordered `(start_byte, end_byte)` selection range inside `self.value`, if non-empty.
    pub fn selection_bytes(&self) -> Option<(usize, usize)> {
        if self.value.is_empty() {
            return None;
        }
        if self.selected_all {
            return Some((0, self.value.len()));
        }
        let anchor = self.selection_anchor_from_end?;
        if anchor == self.cursor_from_end {
            return None;
        }
        let a = self.byte_from_end_steps(anchor);
        let b = self.byte_from_end_steps(self.cursor_from_end);
        let (lo, hi) = (a.min(b), a.max(b));
        (lo < hi).then_some((lo, hi))
    }

    pub fn has_selection(&self) -> bool {
        self.selection_bytes().is_some()
    }

    pub fn selected_text(&self) -> Option<&str> {
        let (a, b) = self.selection_bytes()?;
        self.value.get(a..b)
    }

    /// Maps the current selection into byte offsets inside `shown` (from [`Self::display_text`]).
    pub fn display_selection_bytes(&self, shown: &str) -> Option<(usize, usize)> {
        let (a, b) = self.selection_bytes()?;
        if self.password {
            let ga = grapheme_count(&self.value[..a]);
            let gb = grapheme_count(&self.value[..b]);
            let dlen = "•".len();
            let lo = (ga * dlen).min(shown.len());
            let hi = (gb * dlen).min(shown.len());
            return (lo < hi).then_some((lo, hi));
        }
        let cur = self.cursor_byte();
        let shift = self.preedit_text().len();
        let map = |x: usize| {
            if shift > 0 && x >= cur {
                (x + shift).min(shown.len())
            } else {
                x.min(shown.len())
            }
        };
        let (lo, hi) = (map(a), map(b));
        (lo < hi).then_some((lo, hi))
    }

    pub fn select_all(&mut self) {
        if self.value.is_empty() {
            return;
        }
        self.selected_all = true;
        self.selection_anchor_from_end = Some(grapheme_count(&self.value));
        self.cursor_from_end = 0;
        self.desired_x = None;
        self.cursor_blink = 0.0;
    }

    pub fn clear_selection(&mut self) {
        self.selected_all = false;
        self.selection_anchor_from_end = None;
    }

    fn refresh_selected_all(&mut self) {
        self.selected_all = false;
        self.selected_all = self
            .selection_bytes()
            .is_some_and(|(a, b)| a == 0 && b == self.value.len());
    }

    pub fn set_cursor_byte(&mut self, byte_idx: usize, extend_selection: bool) {
        let new_from_end = self.steps_from_end_at_byte(byte_idx);
        if extend_selection {
            if self.selection_anchor_from_end.is_none() {
                if self.selected_all {
                    self.selection_anchor_from_end = Some(grapheme_count(&self.value));
                } else {
                    self.selection_anchor_from_end = Some(self.cursor_from_end);
                }
            }
            self.cursor_from_end = new_from_end;
            self.refresh_selected_all();
            if self.selection_anchor_from_end == Some(self.cursor_from_end) {
                self.selection_anchor_from_end = None;
                self.selected_all = false;
            }
        } else {
            self.cursor_from_end = new_from_end;
            self.clear_selection();
        }
        self.desired_x = None;
        self.cursor_blink = 0.0;
    }

    pub fn set_selection_bytes(&mut self, start_byte: usize, end_byte: usize) {
        let s = self.steps_from_end_at_byte(start_byte);
        let e = self.steps_from_end_at_byte(end_byte);
        if s == e {
            self.cursor_from_end = e;
            self.clear_selection();
        } else {
            self.selection_anchor_from_end = Some(s);
            self.cursor_from_end = e;
            self.refresh_selected_all();
        }
        self.desired_x = None;
        self.cursor_blink = 0.0;
    }

    /// Computes word boundaries `(start, end)` around `byte_idx` (alphanumeric/`_`, whitespace, or punctuation runs).
    pub fn word_bounds_at_byte(&self, byte_idx: usize) -> (usize, usize) {
        if self.value.is_empty() {
            return (0, 0);
        }
        let mut safe = floor_char_boundary(&self.value, byte_idx);
        if safe >= self.value.len() {
            safe = prev_grapheme_boundary(&self.value, self.value.len());
        }
        let Some(ch) = self.value[safe..].chars().next() else {
            return (0, 0);
        };
        let class = |c: char| -> u8 {
            if c.is_whitespace() {
                0
            } else if c.is_alphanumeric() || c == '_' {
                1
            } else {
                2
            }
        };
        let target_cls = class(ch);
        let mut start = safe;
        for (i, c) in self.value[..safe].char_indices().rev() {
            if class(c) == target_cls {
                start = i;
            } else {
                break;
            }
        }
        let mut end = safe + ch.len_utf8();
        for (i, c) in self.value[end..].char_indices() {
            if class(c) == target_cls {
                end = safe + ch.len_utf8() + i + c.len_utf8();
            } else {
                break;
            }
        }
        (start, end)
    }

    pub fn select_word_at_byte(&mut self, byte_idx: usize) -> (usize, usize) {
        let (a, b) = self.word_bounds_at_byte(byte_idx);
        self.set_selection_bytes(a, b);
        (a, b)
    }

    pub fn line_bounds_at_byte(&self, byte_idx: usize) -> (usize, usize) {
        let safe = floor_char_boundary(&self.value, byte_idx);
        let start = self.value[..safe].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let end = self.value[safe..]
            .find('\n')
            .map(|i| safe + i)
            .unwrap_or(self.value.len());
        (start, end)
    }

    pub fn select_line_at_byte(&mut self, byte_idx: usize) -> (usize, usize) {
        let (a, b) = self.line_bounds_at_byte(byte_idx);
        self.set_selection_bytes(a, b);
        (a, b)
    }

    /// Pointer click helper: single click positions/extends caret, double click selects word,
    /// triple+ click selects the entire line.
    pub fn on_pointer_click(&mut self, byte_idx: usize, click_count: u8, shift: bool) {
        self.focused = true;
        match click_count {
            0 | 1 => self.set_cursor_byte(byte_idx, shift),
            2 => {
                self.select_word_at_byte(byte_idx);
            }
            _ => {
                self.select_line_at_byte(byte_idx);
            }
        }
    }

    /// Pointer drag helper: extends selection from the existing anchor to `byte_idx`.
    pub fn on_pointer_drag(&mut self, byte_idx: usize) {
        self.set_cursor_byte(byte_idx, true);
    }

    /// Deletes the active selection without pushing an undo entry (internal/low-level).
    /// Returns `true` if a selection existed and was removed.
    pub fn delete_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection_bytes() else {
            return false;
        };
        self.value.replace_range(a..b, "");
        self.cursor_from_end = self.steps_from_end_at_byte(a);
        self.clear_selection();
        self.desired_x = None;
        self.cursor_blink = 0.0;
        true
    }

    /// Replaces the current selection (or inserts at the caret if no selection) with `replacement`,
    /// recording an undo entry.
    pub fn replace_selection(&mut self, replacement: &str) -> bool {
        if !self.has_selection() && replacement.is_empty() {
            return false;
        }
        self.push_undo(false);
        self.delete_selection();
        let at = self.cursor_byte();
        self.value.insert_str(at, replacement);
        self.desired_x = None;
        self.cursor_blink = 0.0;
        true
    }

    /// Returns the selected text for clipboard copy, or `None` if nothing is selected or `password` is `true`.
    pub fn copy_selected(&self) -> Option<String> {
        if self.password {
            return None;
        }
        self.selected_text().map(str::to_string)
    }

    /// Cuts the selected text for clipboard cut, recording an undo entry.
    /// Returns `None` if nothing is selected or `password` is `true`.
    pub fn cut_selected(&mut self) -> Option<String> {
        if self.password {
            return None;
        }
        let text = self.selected_text()?.to_string();
        self.push_undo(false);
        self.delete_selection();
        Some(text)
    }

    /// Pastes clipboard `text` at the caret (replacing any active selection).
    /// Strips line breaks when `multiline == false`.
    pub fn paste(&mut self, text: &str, multiline: bool) -> bool {
        let cleaned: String = if multiline {
            text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            text.chars()
                .filter(|&c| c != '\n' && c != '\r')
                .collect()
        };
        if cleaned.is_empty() {
            return false;
        }
        self.preedit = None;
        self.replace_selection(&cleaned)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(UndoSnapshot {
            value: self.value.clone(),
            cursor_from_end: self.cursor_from_end,
            selection_anchor_from_end: self.selection_anchor_from_end,
        });
        self.value = prev.value;
        self.cursor_from_end = prev.cursor_from_end;
        self.selection_anchor_from_end = prev.selection_anchor_from_end;
        self.refresh_selected_all();
        self.last_edit_was_typing = false;
        self.desired_x = None;
        self.cursor_blink = 0.0;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(UndoSnapshot {
            value: self.value.clone(),
            cursor_from_end: self.cursor_from_end,
            selection_anchor_from_end: self.selection_anchor_from_end,
        });
        self.value = next.value;
        self.cursor_from_end = next.cursor_from_end;
        self.selection_anchor_from_end = next.selection_anchor_from_end;
        self.refresh_selected_all();
        self.last_edit_was_typing = false;
        self.desired_x = None;
        self.cursor_blink = 0.0;
        true
    }

    pub fn set_value(&mut self, s: impl Into<String>) {
        self.value = s.into();
        self.cursor_from_end = 0;
        self.clear_selection();
        self.desired_x = None;
        self.cursor_blink = 0.0;
    }

    /// Caret position measured in UTF-16 code units (for Android/iOS IME synchronization).
    pub fn cursor_utf16(&self) -> usize {
        utf8_to_utf16_units(&self.value, self.cursor_byte())
    }

    /// Selection (or collapsed caret) measured in UTF-16 code units `(start_utf16, end_utf16)`.
    pub fn selection_utf16_range(&self) -> (usize, usize) {
        if let Some((a, b)) = self.selection_bytes() {
            (
                utf8_to_utf16_units(&self.value, a),
                utf8_to_utf16_units(&self.value, b),
            )
        } else {
            let c = self.cursor_utf16();
            (c, c)
        }
    }

    /// Synchronizes text and collapsed caret position from a UTF-16 Android/iOS IME update.
    pub fn sync_from_ime_utf16(&mut self, text: String, cursor_utf16: usize) {
        self.sync_selection_from_ime_utf16(text, cursor_utf16, cursor_utf16);
    }

    /// Synchronizes text and selection range from a UTF-16 Android/iOS IME update.
    pub fn sync_selection_from_ime_utf16(
        &mut self,
        text: String,
        sel_start_utf16: usize,
        sel_end_utf16: usize,
    ) {
        let changed = self.value != text;
        if changed {
            let coalescable =
                text.len() > self.value.len() && text.len().saturating_sub(self.value.len()) <= 4;
            self.push_undo(coalescable);
            self.value = text;
        }
        let s0 = utf16_to_utf8_byte(&self.value, sel_start_utf16);
        let s1 = utf16_to_utf8_byte(&self.value, sel_end_utf16);
        if s0 == s1 {
            self.cursor_from_end = self.steps_from_end_at_byte(s0);
            self.clear_selection();
        } else {
            self.selection_anchor_from_end = Some(self.steps_from_end_at_byte(s0));
            self.cursor_from_end = self.steps_from_end_at_byte(s1);
            self.refresh_selected_all();
        }
        if changed {
            self.desired_x = None;
        }
        self.cursor_blink = 0.0;
    }

    /// Updates `scroll_x` and `scroll_y` minimally so the caret rectangle stays within the viewport.
    pub fn ensure_cursor_visible(
        &mut self,
        cursor_x: f32,
        cursor_y: f32,
        cursor_line_h: f32,
        viewport_w: f32,
        viewport_h: f32,
        margin_x: f32,
    ) {
        let vw = viewport_w.max(1.0);
        let vh = viewport_h.max(1.0);
        let mx = margin_x.clamp(0.0, vw * 0.45);

        if cursor_x < self.scroll_x + mx {
            self.scroll_x = (cursor_x - mx).max(0.0);
        } else if cursor_x > self.scroll_x + vw - mx {
            self.scroll_x = (cursor_x - (vw - mx)).max(0.0);
        }

        let lh = cursor_line_h.max(1.0);
        if cursor_y < self.scroll_y {
            self.scroll_y = cursor_y.max(0.0);
        } else if cursor_y + lh > self.scroll_y + vh {
            self.scroll_y = (cursor_y + lh - vh).max(0.0);
        }
    }

    pub fn set_highlights(&mut self, spans: Vec<InlineHighlightSpan>) {
        self.highlights = spans;
    }

    pub fn clear_highlights(&mut self) {
        self.highlights.clear();
    }

    /// Inserts `s` at the caret (replacing any active selection) with typing coalescing.
    pub fn push_text(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let single_grapheme_typing =
            grapheme_count(s) == 1 && !s.contains('\n') && !s.contains('\r');
        self.push_undo(single_grapheme_typing && !self.has_selection());
        self.delete_selection();
        let at = self.cursor_byte();
        self.value.insert_str(at, s);
        self.desired_x = None;
        self.cursor_blink = 0.0;
    }

    /// Removes the full extended grapheme cluster immediately before the caret (or active selection).
    pub fn backspace(&mut self) -> bool {
        if self.has_selection() {
            self.push_undo(false);
            self.delete_selection();
            return true;
        }
        let cur = self.cursor_byte();
        if cur == 0 {
            return false;
        }
        self.push_undo(false);
        let prev = prev_grapheme_boundary(&self.value, cur);
        self.value.replace_range(prev..cur, "");
        self.desired_x = None;
        self.cursor_blink = 0.0;
        true
    }

    /// Deletes the preceding whitespace and word before the caret (`Ctrl+Backspace`).
    pub fn backspace_word(&mut self) -> bool {
        if self.has_selection() {
            self.push_undo(false);
            self.delete_selection();
            return true;
        }
        let cur = self.cursor_byte();
        if cur == 0 {
            return false;
        }
        self.push_undo(false);
        let prefix = &self.value[..cur];
        let trimmed_end = prefix.trim_end().len();
        let word_start = prefix[..trimmed_end]
            .rfind(|c: char| c.is_whitespace() || matches!(c, '/' | '-' | '_' | '.' | ',' | ':'))
            .map(|i| {
                let ch = prefix[i..].chars().next().unwrap_or(' ');
                if i + ch.len_utf8() < trimmed_end {
                    i + ch.len_utf8()
                } else {
                    i
                }
            })
            .unwrap_or(0);
        self.value.replace_range(word_start..cur, "");
        self.desired_x = None;
        self.cursor_blink = 0.0;
        true
    }

    /// Deletes the full extended grapheme cluster immediately after the caret (`Delete`).
    pub fn delete_forward(&mut self) -> bool {
        if self.has_selection() {
            self.push_undo(false);
            self.delete_selection();
            return true;
        }
        let cur = self.cursor_byte();
        if cur >= self.value.len() {
            return false;
        }
        self.push_undo(false);
        let next = next_grapheme_boundary(&self.value, cur);
        if next > cur {
            self.value.replace_range(cur..next, "");
            self.cursor_from_end = self.cursor_from_end.saturating_sub(1);
            self.desired_x = None;
            self.cursor_blink = 0.0;
            return true;
        }
        false
    }

    /// Deletes the next word after the caret (`Ctrl+Delete`).
    pub fn delete_word_forward(&mut self) -> bool {
        if self.has_selection() {
            self.push_undo(false);
            self.delete_selection();
            return true;
        }
        let cur = self.cursor_byte();
        if cur >= self.value.len() {
            return false;
        }
        self.push_undo(false);
        let rest = &self.value[cur..];
        let skip_ws = rest.find(|c: char| !c.is_whitespace()).unwrap_or(rest.len());
        let word_end = rest[skip_ws..]
            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '-' | '_' | '.' | ',' | ':'))
            .map(|i| {
                let abs = skip_ws + i;
                if abs == skip_ws {
                    skip_ws + rest[skip_ws..].chars().next().map_or(0, char::len_utf8)
                } else {
                    abs
                }
            })
            .unwrap_or(rest.len());
        let end = cur + word_end;
        self.value.replace_range(cur..end, "");
        self.cursor_from_end = self.steps_from_end_at_byte(cur);
        self.desired_x = None;
        self.cursor_blink = 0.0;
        true
    }

    pub fn move_left(&mut self, by_word: bool) {
        self.move_left_ext(by_word, false);
    }

    pub fn move_left_ext(&mut self, by_word: bool, extend: bool) {
        if !extend
            && let Some((lo, _)) = self.selection_bytes()
        {
            self.cursor_from_end = self.steps_from_end_at_byte(lo);
            self.clear_selection();
            self.desired_x = None;
            self.cursor_blink = 0.0;
            return;
        }
        let max_steps = grapheme_count(&self.value);
        let target_byte = if !by_word {
            let next_steps = (self.cursor_from_end + 1).min(max_steps);
            self.byte_from_end_steps(next_steps)
        } else {
            let cur = self.cursor_byte();
            let prefix = &self.value[..cur];
            let trimmed = prefix.trim_end().len();
            prefix[..trimmed]
                .rfind(char::is_whitespace)
                .map(|i| i + prefix[i..].chars().next().map_or(0, char::len_utf8))
                .unwrap_or(0)
        };
        self.set_cursor_byte(target_byte, extend);
    }

    pub fn move_right(&mut self, by_word: bool) {
        self.move_right_ext(by_word, false);
    }

    pub fn move_right_ext(&mut self, by_word: bool, extend: bool) {
        if !extend
            && let Some((_, hi)) = self.selection_bytes()
        {
            self.cursor_from_end = self.steps_from_end_at_byte(hi);
            self.clear_selection();
            self.desired_x = None;
            self.cursor_blink = 0.0;
            return;
        }
        let target_byte = if !by_word {
            self.byte_from_end_steps(self.cursor_from_end.saturating_sub(1))
        } else {
            let cur = self.cursor_byte();
            let rest = &self.value[cur..];
            let skip_ws = rest.find(|c: char| !c.is_whitespace()).unwrap_or(rest.len());
            let next_ws = rest[skip_ws..]
                .find(char::is_whitespace)
                .map(|i| skip_ws + i)
                .unwrap_or(rest.len());
            cur + next_ws
        };
        self.set_cursor_byte(target_byte, extend);
    }

    pub fn move_home(&mut self) {
        self.move_home_ext(true, false);
    }

    pub fn move_home_ext(&mut self, full_text: bool, extend: bool) {
        let target = if full_text {
            0
        } else {
            self.line_bounds_at_byte(self.cursor_byte()).0
        };
        self.set_cursor_byte(target, extend);
    }

    pub fn move_end(&mut self) {
        self.move_end_ext(true, false);
    }

    pub fn move_end_ext(&mut self, full_text: bool, extend: bool) {
        let target = if full_text {
            self.value.len()
        } else {
            self.line_bounds_at_byte(self.cursor_byte()).1
        };
        self.set_cursor_byte(target, extend);
    }

    pub fn clear(&mut self) {
        self.value.clear();
        self.preedit = None;
        self.clear_selection();
        self.cursor_from_end = 0;
        self.desired_x = None;
        self.scroll_x = 0.0;
        self.scroll_y = 0.0;
        self.cursor_blink = 0.0;
        self.last_edit_was_typing = false;
    }

    /// Detects whether a [`UiEvent`] corresponds to a standard clipboard shortcut (`Ctrl/Cmd + C/X/V`).
    pub fn clipboard_shortcut(event: &UiEvent) -> Option<ClipboardShortcut> {
        let UiEvent::KeyDown { key, mods } = event else {
            return None;
        };
        if !(mods.command() || mods.ctrl) || mods.alt {
            return None;
        }
        match key.as_str() {
            "c" | "C" => Some(ClipboardShortcut::Copy),
            "x" | "X" => Some(ClipboardShortcut::Cut),
            "v" | "V" => Some(ClipboardShortcut::Paste),
            _ => None,
        }
    }

    /// Processes a [`UiEvent`] when `self.focused == true`, without external clipboard hooks.
    ///
    /// Use [`Self::handle_event_with_clipboard`] or [`Self::copy_selected`] / [`Self::cut_selected`] /
    /// [`Self::paste`] to connect platform clipboards.
    pub fn handle_event(&mut self, event: &UiEvent, multiline: bool) -> TextInputAction {
        self.handle_event_with_clipboard(event, multiline, || None, |_| {})
    }

    /// Processes a [`UiEvent`] with caller-supplied clipboard read/write closures.
    pub fn handle_event_with_clipboard<G, S>(
        &mut self,
        event: &UiEvent,
        multiline: bool,
        get_clipboard: G,
        set_clipboard: S,
    ) -> TextInputAction
    where
        G: FnOnce() -> Option<String>,
        S: FnOnce(String),
    {
        if !self.focused {
            return TextInputAction::None;
        }

        match event {
            UiEvent::ImePreedit { text } => {
                self.set_preedit(text.clone(), None);
                TextInputAction::None
            }
            UiEvent::TextInput { text } => {
                let cleaned: String = text
                    .chars()
                    .filter(|&c| {
                        if c == '\n' || c == '\r' {
                            multiline
                        } else {
                            !c.is_control()
                        }
                    })
                    .collect();
                if cleaned.is_empty() {
                    return TextInputAction::None;
                }
                let normalized = if multiline {
                    cleaned.replace("\r\n", "\n").replace('\r', "\n")
                } else {
                    cleaned
                };
                self.commit_text(&normalized);
                TextInputAction::Changed
            }
            UiEvent::KeyDown { key, mods } => {
                let cmd = (mods.command() || mods.ctrl) && !mods.alt;
                if cmd {
                    match key.as_str() {
                        "a" | "A" => {
                            self.select_all();
                            return TextInputAction::None;
                        }
                        "z" | "Z" => {
                            let mutated = if mods.shift { self.redo() } else { self.undo() };
                            return if mutated {
                                TextInputAction::Changed
                            } else {
                                TextInputAction::None
                            };
                        }
                        "y" | "Y" => {
                            return if self.redo() {
                                TextInputAction::Changed
                            } else {
                                TextInputAction::None
                            };
                        }
                        "c" | "C" => {
                            if let Some(copied) = self.copy_selected() {
                                set_clipboard(copied);
                            }
                            return TextInputAction::None;
                        }
                        "x" | "X" => {
                            if let Some(cut) = self.cut_selected() {
                                set_clipboard(cut);
                                return TextInputAction::Changed;
                            }
                            return TextInputAction::None;
                        }
                        "v" | "V" => {
                            if let Some(pasted) = get_clipboard()
                                && self.paste(&pasted, multiline)
                            {
                                return TextInputAction::Changed;
                            }
                            return TextInputAction::None;
                        }
                        _ => {}
                    }
                }

                match key {
                    Key::Named(NamedKey::Backspace) => {
                        let changed = if mods.ctrl || mods.alt {
                            self.backspace_word()
                        } else {
                            self.backspace()
                        };
                        if changed {
                            TextInputAction::Changed
                        } else {
                            TextInputAction::None
                        }
                    }
                    Key::Named(NamedKey::Delete) => {
                        let changed = if mods.ctrl || mods.alt {
                            self.delete_word_forward()
                        } else {
                            self.delete_forward()
                        };
                        if changed {
                            TextInputAction::Changed
                        } else {
                            TextInputAction::None
                        }
                    }
                    Key::Named(NamedKey::ArrowLeft) => {
                        self.move_left_ext(mods.ctrl || mods.alt, mods.shift);
                        TextInputAction::None
                    }
                    Key::Named(NamedKey::ArrowRight) => {
                        self.move_right_ext(mods.ctrl || mods.alt, mods.shift);
                        TextInputAction::None
                    }
                    Key::Named(NamedKey::Home) => {
                        self.move_home_ext(!multiline || cmd, mods.shift);
                        TextInputAction::None
                    }
                    Key::Named(NamedKey::End) => {
                        self.move_end_ext(!multiline || cmd, mods.shift);
                        TextInputAction::None
                    }
                    Key::Named(NamedKey::Enter) => {
                        if !multiline {
                            return TextInputAction::Submitted;
                        }
                        if mods.shift {
                            self.push_text("\n");
                            return TextInputAction::Changed;
                        }
                        if cmd || self.submit_on_enter {
                            return TextInputAction::Submitted;
                        }
                        self.push_text("\n");
                        TextInputAction::Changed
                    }
                    Key::Named(NamedKey::Escape) => {
                        self.clear_preedit();
                        TextInputAction::Cancelled
                    }
                    _ => TextInputAction::None,
                }
            }
            _ => TextInputAction::None,
        }
    }
}
