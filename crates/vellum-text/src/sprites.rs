//! Pluggable inline sprite, shortcode, and standard Unicode emoji sprite hooks.
//!
//! Zero application or protocol dependencies: applications configure sentinel delimiters, custom
//! sprite parsers, standard emoji lookup hooks, and pre-registered sprite maps while
//! `vellum-text` performs zero-allocation segmentation and deduplicated async missing-sprite
//! request queuing.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Default Unicode Private Use Area start sentinel (compatible with rich-text inline tokens).
pub const DEFAULT_PUA_SENTINEL_START: &str = "\u{E000}";
/// Default Unicode Private Use Area end sentinel.
pub const DEFAULT_PUA_SENTINEL_END: &str = "\u{E001}";
/// Default fallback glyph used when an inline sprite sentinel specifies no fallback text.
pub const DEFAULT_SPRITE_FALLBACK: &str = "😀";

/// Validated sprite reference parsed from an inline sentinel payload.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SpriteKey {
    /// Logical sprite identifier queued into missing-sprite requests if not yet loaded.
    pub id: String,
    /// Lookup key used against [`vellum_render::TextureAtlas`] (named or external texture).
    pub atlas_key: String,
    /// Fallback glyph string shaped for metrics and rendered while the sprite asset loads.
    pub fallback: String,
}

impl SpriteKey {
    /// Creates a [`SpriteKey`] where `atlas_key` equals `id` and `fallback` defaults to `"😀"`.
    pub fn new(id: impl Into<String>) -> Self {
        let id = id.into();
        Self {
            atlas_key: id.clone(),
            id,
            fallback: DEFAULT_SPRITE_FALLBACK.to_string(),
        }
    }

    pub fn with_atlas_key(mut self, atlas_key: impl Into<String>) -> Self {
        self.atlas_key = atlas_key.into();
        self
    }

    pub fn with_fallback(mut self, fallback: impl Into<String>) -> Self {
        let fb = fallback.into();
        self.fallback = if fb.is_empty() {
            DEFAULT_SPRITE_FALLBACK.to_string()
        } else {
            fb
        };
        self
    }
}

/// Backing texture target for a resolved inline sprite or Unicode emoji sprite.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SpriteAsset {
    /// Packed shelf-atlas named RGBA entry (`TextureAtlas::get_named`).
    AtlasNamed {
        request_id: String,
        atlas_key: String,
    },
    /// Standalone external GPU texture (`TextureAtlas::get_external_uv`), falling back to a
    /// named atlas entry with the same key if present.
    External {
        request_id: String,
        atlas_key: String,
    },
}

impl SpriteAsset {
    pub fn atlas_named(request_id: impl Into<String>, atlas_key: impl Into<String>) -> Self {
        Self::AtlasNamed {
            request_id: request_id.into(),
            atlas_key: atlas_key.into(),
        }
    }

    pub fn external(request_id: impl Into<String>, atlas_key: impl Into<String>) -> Self {
        Self::External {
            request_id: request_id.into(),
            atlas_key: atlas_key.into(),
        }
    }

    #[inline]
    pub fn request_id(&self) -> &str {
        match self {
            Self::AtlasNamed { request_id, .. } | Self::External { request_id, .. } => request_id,
        }
    }

    #[inline]
    pub fn atlas_key(&self) -> &str {
        match self {
            Self::AtlasNamed { atlas_key, .. } | Self::External { atlas_key, .. } => atlas_key,
        }
    }

    #[inline]
    pub const fn is_external(&self) -> bool {
        matches!(self, Self::External { .. })
    }
}

/// Pluggable standard Unicode emoji sprite provider.
pub trait SpriteProvider: Send + Sync {
    /// Looks up a standard Unicode emoji cluster (e.g. `"😀"`, `"❤️"`, `"👍🏽"`).
    fn lookup_emoji(&self, emoji: &str) -> Option<SpriteAsset>;
}

impl<F> SpriteProvider for F
where
    F: Fn(&str) -> Option<SpriteAsset> + Send + Sync,
{
    fn lookup_emoji(&self, emoji: &str) -> Option<SpriteAsset> {
        (self)(emoji)
    }
}

/// Closure type for custom inline sentinel payload parsing.
pub type SpriteParserFn = Arc<dyn Fn(&str) -> Option<SpriteKey> + Send + Sync>;

/// Closure type for standard Unicode emoji sprite lookup.
pub type EmojiLookupFn = Arc<dyn Fn(&str) -> Option<SpriteAsset> + Send + Sync>;

/// Built-in zero-allocation parsing strategy used when no custom closure is attached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuiltinSentinelMode {
    /// Colon-delimited shortcodes (`:rocket:`, `:custom_1:`) requiring `[A-Za-z0-9_+-]` with at
    /// least one letter or underscore so timestamps (`12:30:45`) are never mistaken for sprites.
    ColonShortcode,
    /// Structured `<pack>/<item>:<fallback>` payloads inside custom open/close sentinels (such as
    /// `\u{E000}...\u{E001}`), with safe segment validation and an empty-fallback default.
    PackItemFallback,
}

/// Configures how inline sprite sentinels are delimited and validated inside text strings.
#[derive(Clone)]
pub struct SentinelConfig {
    pub open: Cow<'static, str>,
    pub close: Cow<'static, str>,
    builtin: BuiltinSentinelMode,
    custom_parser: Option<SpriteParserFn>,
}

impl std::fmt::Debug for SentinelConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SentinelConfig")
            .field("open", &self.open)
            .field("close", &self.close)
            .field("builtin", &self.builtin)
            .field("has_custom_parser", &self.custom_parser.is_some())
            .finish()
    }
}

impl Default for SentinelConfig {
    fn default() -> Self {
        Self::colon_shortcodes()
    }
}

impl SentinelConfig {
    /// Default `:shortcode:` delimiter configuration (zero-allocation built-in validator).
    pub fn colon_shortcodes() -> Self {
        Self {
            open: Cow::Borrowed(":"),
            close: Cow::Borrowed(":"),
            builtin: BuiltinSentinelMode::ColonShortcode,
            custom_parser: None,
        }
    }

    /// Unicode Private Use Area `\u{E000}<pack>/<item>:<fallback>\u{E001}` configuration matching
    /// structured inline custom-emoji sentinel framing (zero-allocation built-in validator).
    pub fn unicode_pua() -> Self {
        Self {
            open: Cow::Borrowed(DEFAULT_PUA_SENTINEL_START),
            close: Cow::Borrowed(DEFAULT_PUA_SENTINEL_END),
            builtin: BuiltinSentinelMode::PackItemFallback,
            custom_parser: None,
        }
    }

    /// Creates a configuration with custom open/close delimiters and a custom parser/validator.
    pub fn custom<F>(
        open: impl Into<Cow<'static, str>>,
        close: impl Into<Cow<'static, str>>,
        parser: F,
    ) -> Self
    where
        F: Fn(&str) -> Option<SpriteKey> + Send + Sync + 'static,
    {
        Self {
            open: open.into(),
            close: close.into(),
            builtin: BuiltinSentinelMode::ColonShortcode,
            custom_parser: Some(Arc::new(parser)),
        }
    }

    /// Attaches a custom payload parser/validator closure to this delimiter configuration.
    pub fn with_parser<F>(mut self, parser: F) -> Self
    where
        F: Fn(&str) -> Option<SpriteKey> + Send + Sync + 'static,
    {
        self.custom_parser = Some(Arc::new(parser));
        self
    }

    /// Parses a raw payload between `open` and `close`, returning borrowed `(id, atlas_key, fallback)`
    /// with zero heap allocations for built-in modes.
    fn parse_payload<'a>(
        &self,
        payload: &'a str,
    ) -> Option<(Cow<'a, str>, Cow<'a, str>, Cow<'a, str>)> {
        if let Some(ref parser) = self.custom_parser {
            let key = parser(payload)?;
            let fallback = if key.fallback.is_empty() {
                Cow::Borrowed(DEFAULT_SPRITE_FALLBACK)
            } else {
                Cow::Owned(key.fallback)
            };
            return Some((Cow::Owned(key.id), Cow::Owned(key.atlas_key), fallback));
        }
        match self.builtin {
            BuiltinSentinelMode::ColonShortcode => {
                if !is_valid_shortcode(payload) {
                    return None;
                }
                Some((
                    Cow::Borrowed(payload),
                    Cow::Borrowed(payload),
                    Cow::Borrowed(DEFAULT_SPRITE_FALLBACK),
                ))
            }
            BuiltinSentinelMode::PackItemFallback => {
                let (ref_part, fallback_raw) = payload.split_once(':')?;
                let (pack_id, item_id) = ref_part.split_once('/')?;
                if !is_valid_sprite_segment(pack_id)
                    || !is_valid_sprite_segment(item_id)
                    || fallback_raw.contains(self.open.as_ref())
                    || fallback_raw.contains(self.close.as_ref())
                {
                    return None;
                }
                let fallback = if fallback_raw.is_empty() {
                    DEFAULT_SPRITE_FALLBACK
                } else {
                    fallback_raw
                };
                Some((
                    Cow::Borrowed(ref_part),
                    Cow::Borrowed(ref_part),
                    Cow::Borrowed(fallback),
                ))
            }
        }
    }
}

/// Validates a safe alphanumeric/underscore/hyphen sprite identifier segment (1..=64 ASCII bytes,
/// rejecting path traversal characters like `.` or `/`).
pub fn is_valid_sprite_segment(seg: &str) -> bool {
    !seg.is_empty()
        && seg.len() <= 64
        && seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Validates a colon-delimited shortcode (`1..=64` bytes of `[A-Za-z0-9_+-]` containing at least
/// one ASCII letter or `_`, preventing timestamps like `12:30:45` from matching).
pub fn is_valid_shortcode(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 64
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'+')
        && code
            .bytes()
            .any(|b| b.is_ascii_alphabetic() || b == b'_')
}

/// Strips VS16 (`U+FE0F`) without allocating when the input does not contain VS16.
pub fn normalize_emoji_key(s: &str) -> Cow<'_, str> {
    if !s.contains('\u{FE0F}') {
        return Cow::Borrowed(s);
    }
    Cow::Owned(s.chars().filter(|&c| c != '\u{FE0F}').collect())
}

/// One segment yielded by zero-allocation [`segment_text`] iteration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextSegment<'a> {
    /// Contiguous plain text slice borrowed directly from the source string.
    Text(&'a str),
    /// Validated inline sprite token parsed from sentinel delimiters.
    Sprite {
        id: Cow<'a, str>,
        atlas_key: Cow<'a, str>,
        fallback: Cow<'a, str>,
        source_start: usize,
        source_end: usize,
    },
}

/// Zero-allocation iterator splitting input text into runs of [`TextSegment::Text`] and
/// [`TextSegment::Sprite`].
pub struct TextSegmentIter<'a> {
    input: &'a str,
    cursor: usize,
    config: &'a SentinelConfig,
    pending_sprite: Option<TextSegment<'a>>,
}

impl<'a> Iterator for TextSegmentIter<'a> {
    type Item = TextSegment<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(sprite) = self.pending_sprite.take() {
            return Some(sprite);
        }
        if self.cursor >= self.input.len() {
            return None;
        }
        let open = self.config.open.as_ref();
        let close = self.config.close.as_ref();
        if open.is_empty() || close.is_empty() {
            let rest = &self.input[self.cursor..];
            self.cursor = self.input.len();
            return Some(TextSegment::Text(rest));
        }

        let start_cursor = self.cursor;
        let mut scan = start_cursor;
        let same_delim = open == close;

        while let Some(rel_open) = self.input[scan..].find(open) {
            let open_pos = scan + rel_open;
            let body_start = open_pos + open.len();
            let Some(rel_close) = self.input[body_start..].find(close) else {
                // No closing delimiter left; emit remaining text verbatim.
                let rest = &self.input[start_cursor..];
                self.cursor = self.input.len();
                return Some(TextSegment::Text(rest));
            };
            let close_pos = body_start + rel_close;
            let payload = &self.input[body_start..close_pos];

            if let Some((id, atlas_key, fallback)) = self.config.parse_payload(payload) {
                let source_end = close_pos + close.len();
                let sprite = TextSegment::Sprite {
                    id,
                    atlas_key,
                    fallback,
                    source_start: open_pos,
                    source_end,
                };
                self.cursor = source_end;
                if open_pos > start_cursor {
                    self.pending_sprite = Some(sprite);
                    return Some(TextSegment::Text(&self.input[start_cursor..open_pos]));
                }
                return Some(sprite);
            }

            // Invalid payload: when open == close (e.g. `:`), resume scanning AT `close_pos`
            // so `"note: hello :smile:"` still parses `:smile:`. When open != close, preserve
            // the malformed token verbatim and resume after `close`.
            scan = if same_delim {
                close_pos
            } else {
                close_pos + close.len()
            };
        }

        let rest = &self.input[start_cursor..];
        self.cursor = self.input.len();
        Some(TextSegment::Text(rest))
    }
}

/// Segments `input` into plain text slices and inline sprite tokens without heap allocation for
/// plain text or built-in sentinel modes.
pub fn segment_text<'a>(input: &'a str, config: &'a SentinelConfig) -> TextSegmentIter<'a> {
    TextSegmentIter {
        input,
        cursor: 0,
        config,
        pending_sprite: None,
    }
}

/// A validated inline sprite mapped to byte offsets inside [`PreparedText::text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineSpriteSlot {
    pub id: String,
    pub atlas_key: String,
    pub prepared_start: usize,
    pub prepared_end: usize,
}

/// Shaped-ready text after substituting inline sentinel tokens with their fallback glyphs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedText {
    pub text: String,
    pub line_byte_offsets: Vec<usize>,
    pub slots: Vec<InlineSpriteSlot>,
}

impl PreparedText {
    /// Finds the inline sprite slot overlapping `(line_i, glyph_start, glyph_end)` inside `text`.
    pub fn find_slot(&self, line_i: usize, glyph_start: usize, glyph_end: usize) -> Option<usize> {
        let base = self.line_byte_offsets.get(line_i).copied().unwrap_or(0);
        let abs_start = base.saturating_add(glyph_start);
        let abs_end = base.saturating_add(glyph_end);
        self.slots
            .iter()
            .position(|slot| abs_start < slot.prepared_end && abs_end > slot.prepared_start)
    }
}

/// Borrowed-or-prepared text avoiding allocation completely when no inline sprite tokens appear.
pub(crate) enum PreparedShaping<'a> {
    Borrowed(&'a str),
    Owned(PreparedText),
}

impl<'a> PreparedShaping<'a> {
    #[inline]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Borrowed(s) => s,
            Self::Owned(p) => p.text.as_str(),
        }
    }

    #[inline]
    pub fn prepared(&self) -> Option<&PreparedText> {
        match self {
            Self::Borrowed(_) => None,
            Self::Owned(p) => Some(p),
        }
    }
}

/// Pluggable inline sprite & Unicode emoji sprite state owned by [`crate::TextEngine`].
pub struct InlineSpriteState {
    /// Whether inline sentinel parsing (e.g. `:rocket:` or `\u{E000}...\u{E001}`) is enabled.
    pub inline_sentinels_enabled: bool,
    /// Whether standard Unicode emoji sprite substitution (catalog / provider hook) is enabled.
    pub emoji_sprites_enabled: bool,
    sentinel_config: SentinelConfig,
    registered_sprites: HashMap<String, SpriteAsset>,
    emoji_catalog: HashMap<String, SpriteAsset>,
    emoji_provider: Option<Arc<dyn SpriteProvider>>,
    pending_missing: Vec<String>,
    seen_missing: HashSet<String>,
    epoch: u64,
}

impl std::fmt::Debug for InlineSpriteState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InlineSpriteState")
            .field("inline_sentinels_enabled", &self.inline_sentinels_enabled)
            .field("emoji_sprites_enabled", &self.emoji_sprites_enabled)
            .field("sentinel_config", &self.sentinel_config)
            .field("registered_count", &self.registered_sprites.len())
            .field("catalog_count", &self.emoji_catalog.len())
            .field("has_emoji_provider", &self.emoji_provider.is_some())
            .field("pending_missing_count", &self.pending_missing.len())
            .field("epoch", &self.epoch)
            .finish()
    }
}

impl Default for InlineSpriteState {
    fn default() -> Self {
        Self::new()
    }
}

impl InlineSpriteState {
    /// Creates a new [`InlineSpriteState`] with `:shortcode:` sentinels enabled and no hardcoded
    /// emoji catalogs.
    pub fn new() -> Self {
        Self {
            inline_sentinels_enabled: true,
            emoji_sprites_enabled: false,
            sentinel_config: SentinelConfig::default(),
            registered_sprites: HashMap::new(),
            emoji_catalog: HashMap::new(),
            emoji_provider: None,
            pending_missing: Vec::new(),
            seen_missing: HashSet::new(),
            epoch: 1,
        }
    }

    /// Creates a new [`InlineSpriteState`] using a specific [`SentinelConfig`].
    pub fn with_sentinel_config(config: SentinelConfig) -> Self {
        Self {
            sentinel_config: config,
            ..Self::new()
        }
    }

    /// Returns the configuration generation counter used to invalidate stale shaped cache entries.
    #[inline]
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    #[inline]
    pub fn sentinel_config(&self) -> &SentinelConfig {
        &self.sentinel_config
    }

    /// Replaces the inline sentinel delimiter & parser configuration.
    pub fn set_sentinel_config(&mut self, config: SentinelConfig) {
        self.sentinel_config = config;
        self.bump_epoch();
    }

    /// Enables or disables inline sentinel parsing.
    pub fn set_inline_sentinels_enabled(&mut self, enabled: bool) {
        if self.inline_sentinels_enabled != enabled {
            self.inline_sentinels_enabled = enabled;
            self.bump_epoch();
        }
    }

    /// Enables or disables standard Unicode emoji sprite substitution.
    pub fn set_emoji_sprites_enabled(&mut self, enabled: bool) {
        if self.emoji_sprites_enabled != enabled {
            self.emoji_sprites_enabled = enabled;
            self.bump_epoch();
        }
    }

    /// Installs a standard Unicode emoji sprite lookup closure and enables emoji sprites.
    pub fn set_emoji_lookup_hook<F>(&mut self, hook: F)
    where
        F: Fn(&str) -> Option<SpriteAsset> + Send + Sync + 'static,
    {
        self.emoji_provider = Some(Arc::new(hook));
        self.emoji_sprites_enabled = true;
        self.bump_epoch();
    }

    /// Installs a [`SpriteProvider`] implementation (or `None` to clear).
    pub fn set_emoji_provider(&mut self, provider: Option<Arc<dyn SpriteProvider>>) {
        self.emoji_sprites_enabled = provider.is_some() || !self.emoji_catalog.is_empty();
        self.emoji_provider = provider;
        self.bump_epoch();
    }

    /// Populates a normalized Unicode emoji catalog mapping each entry index to an atlas named key
    /// `"{key_prefix}{idx}"` (e.g. `"em:0"`), automatically normalizing VS16 (`U+FE0F`) variants.
    pub fn set_emoji_catalog(&mut self, entries: &[String], key_prefix: &str) {
        self.emoji_catalog.clear();
        self.emoji_catalog.reserve(entries.len() * 2);
        for (idx, emoji) in entries.iter().enumerate() {
            let atlas_key = format!("{key_prefix}{idx}");
            let asset = SpriteAsset::atlas_named(atlas_key.clone(), atlas_key);
            self.emoji_catalog
                .entry(emoji.clone())
                .or_insert_with(|| asset.clone());
            let norm = normalize_emoji_key(emoji);
            if norm.as_ref() != emoji.as_str() {
                self.emoji_catalog.entry(norm.into_owned()).or_insert(asset);
            }
        }
        self.emoji_sprites_enabled = !self.emoji_catalog.is_empty() || self.emoji_provider.is_some();
        self.bump_epoch();
    }

    /// Registers a sprite ID -> [`SpriteAsset`] mapping (atlas named or external texture).
    pub fn register_sprite(&mut self, id: impl Into<String>, asset: SpriteAsset) {
        let id = id.into();
        self.seen_missing.remove(&id);
        self.registered_sprites.insert(id, asset);
    }

    /// Unregisters a previously registered sprite mapping.
    pub fn unregister_sprite(&mut self, id: &str) -> Option<SpriteAsset> {
        self.registered_sprites.remove(id)
    }

    /// Looks up an explicitly registered inline sprite mapping.
    #[inline]
    pub fn get_registered_sprite(&self, id: &str) -> Option<&SpriteAsset> {
        self.registered_sprites.get(id)
    }

    /// Looks up a standard Unicode emoji slice via the custom provider hook or catalog, falling
    /// back to VS16-stripped normalization.
    pub fn lookup_emoji(&self, slice: &str) -> Option<SpriteAsset> {
        if !self.emoji_sprites_enabled {
            return None;
        }
        if let Some(ref provider) = self.emoji_provider {
            if let Some(asset) = provider.lookup_emoji(slice) {
                return Some(asset);
            }
            if slice.contains('\u{FE0F}') {
                let norm = normalize_emoji_key(slice);
                if let Some(asset) = provider.lookup_emoji(norm.as_ref()) {
                    return Some(asset);
                }
            }
        }
        if let Some(asset) = self.emoji_catalog.get(slice) {
            return Some(asset.clone());
        }
        if slice.contains('\u{FE0F}') {
            let norm = normalize_emoji_key(slice);
            if let Some(asset) = self.emoji_catalog.get(norm.as_ref()) {
                return Some(asset.clone());
            }
        }
        None
    }

    /// Records a missing sprite request if it has not already been queued/dispatched.
    ///
    /// Deduplicated across frames so in-flight sprites are never re-requested every frame until
    /// explicitly reset via [`Self::forget_missing_request`] or [`Self::clear_missing_requests`].
    pub fn request_missing(&mut self, id: &str) {
        if id.is_empty() || self.seen_missing.contains(id) {
            return;
        }
        let owned = id.to_string();
        self.seen_missing.insert(owned.clone());
        self.pending_missing.push(owned);
    }

    /// Drains newly discovered missing sprite IDs in deterministic sorted order while retaining
    /// in-flight deduplication so the same missing ID is not re-emitted on subsequent frames.
    pub fn take_missing_requests(&mut self) -> Vec<String> {
        let mut out = std::mem::take(&mut self.pending_missing);
        out.sort();
        out
    }

    /// Removes `id` from the in-flight deduplication set (e.g. after a failed download retry or
    /// when a sprite is evicted from the atlas).
    pub fn forget_missing_request(&mut self, id: &str) {
        self.seen_missing.remove(id);
    }

    /// Clears both pending and in-flight missing-sprite request tracking.
    pub fn clear_missing_requests(&mut self) {
        self.pending_missing.clear();
        self.seen_missing.clear();
    }

    #[inline]
    pub fn pending_missing_count(&self) -> usize {
        self.pending_missing.len()
    }

    /// Zero-allocation segmentation of `input` using the active [`SentinelConfig`].
    pub fn segment<'a>(&'a self, input: &'a str) -> TextSegmentIter<'a> {
        segment_text(input, &self.sentinel_config)
    }

    /// Prepares text for shaping, borrowing `input` with zero allocations when no valid inline
    /// sprite sentinels are present.
    pub(crate) fn prepare_for_shaping<'a>(&self, input: &'a str) -> PreparedShaping<'a> {
        if !self.inline_sentinels_enabled {
            return PreparedShaping::Borrowed(input);
        }
        let open = self.sentinel_config.open.as_ref();
        if open.is_empty() || !input.contains(open) {
            return PreparedShaping::Borrowed(input);
        }

        let mut iter = self.segment(input);
        let mut out = String::new();
        let mut slots = Vec::new();
        let mut any_sprite = false;

        for seg in &mut iter {
            match seg {
                TextSegment::Text(slice) => {
                    if !any_sprite && slice.len() == input.len() {
                        // Fast path: delimiter character appeared (e.g. "12:30"), but no valid
                        // sprite tokens matched -> return borrowed with zero allocation!
                        return PreparedShaping::Borrowed(input);
                    }
                    if out.capacity() == 0 {
                        out.reserve(input.len());
                    }
                    out.push_str(slice);
                }
                TextSegment::Sprite {
                    id,
                    atlas_key,
                    fallback,
                    ..
                } => {
                    if !any_sprite {
                        any_sprite = true;
                        if out.capacity() == 0 {
                            out.reserve(input.len());
                        }
                    }
                    let prepared_start = out.len();
                    out.push_str(fallback.as_ref());
                    let prepared_end = out.len();
                    slots.push(InlineSpriteSlot {
                        id: id.into_owned(),
                        atlas_key: atlas_key.into_owned(),
                        prepared_start,
                        prepared_end,
                    });
                }
            }
        }

        if !any_sprite {
            return PreparedShaping::Borrowed(input);
        }

        let mut line_byte_offsets = Vec::new();
        let mut acc = 0usize;
        for line in out.split('\n') {
            line_byte_offsets.push(acc);
            acc += line.len() + 1;
        }

        PreparedShaping::Owned(PreparedText {
            text: out,
            line_byte_offsets,
            slots,
        })
    }

    fn bump_epoch(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
    }
}

// ---------------------------------------------------------------------------
// Unicode UTS #51 Emoji Span Segmentation
// ---------------------------------------------------------------------------

fn is_default_emoji_presentation(c: char) -> bool {
    let cp = c as u32;
    matches!(
        cp,
        0x1F300..=0x1F5FF
            | 0x1F600..=0x1F64F
            | 0x1F680..=0x1F6FF
            | 0x1F7E0..=0x1F7FF
            | 0x1F900..=0x1F9FF
            | 0x1FA00..=0x1FAFF
            | 0x1F004
            | 0x1F0CF
            | 0x1F18E
            | 0x1F191..=0x1F19A
            | 0x1F201
            | 0x1F21A
            | 0x1F22F
            | 0x1F232..=0x1F236
            | 0x1F238..=0x1F23A
            | 0x1F250..=0x1F251
            | 0x231A..=0x231B
            | 0x23E9..=0x23F3
            | 0x23F8..=0x23FA
            | 0x25FD..=0x25FE
            | 0x2614..=0x2615
            | 0x2648..=0x2653
            | 0x267F
            | 0x2693
            | 0x26A1
            | 0x26AA..=0x26AB
            | 0x26BD..=0x26BE
            | 0x26C4..=0x26C5
            | 0x26CE
            | 0x26D4
            | 0x26EA
            | 0x26F2..=0x26F3
            | 0x26F5
            | 0x26FA
            | 0x26FD
            | 0x2705
            | 0x270A..=0x270B
            | 0x2728
            | 0x274C
            | 0x274E
            | 0x2753..=0x2755
            | 0x2757
            | 0x2764
            | 0x2795..=0x2797
            | 0x27B0
            | 0x27BF
            | 0x2B1B..=0x2B1C
            | 0x2B50
            | 0x2B55
    )
}

fn is_regional_indicator(c: char) -> bool {
    matches!(c as u32, 0x1F1E6..=0x1F1FF)
}

fn is_skin_tone_modifier(c: char) -> bool {
    matches!(c as u32, 0x1F3FB..=0x1F3FF)
}

fn is_tag_char(c: char) -> bool {
    matches!(c as u32, 0xE0020..=0xE007F)
}

fn consume_emoji_modifiers(
    iter: &mut std::iter::Peekable<std::str::CharIndices<'_>>,
    end: &mut usize,
) {
    loop {
        if let Some(&(_, next)) = iter.peek() {
            if next == '\u{FE0F}' || is_skin_tone_modifier(next) || is_tag_char(next) {
                iter.next();
                *end += next.len_utf8();
                continue;
            }
            if next == '\u{200D}' {
                let mut look = iter.clone();
                look.next();
                if let Some(&(_, joined)) = look.peek() {
                    iter.next();
                    *end += next.len_utf8();
                    iter.next();
                    *end += joined.len_utf8();
                    continue;
                }
            }
        }
        break;
    }
}

/// Splits `text` into contiguous `(slice, is_emoji)` spans so color emoji clusters are routed
/// directly to the configured CBDT color emoji family instead of monochrome symbol fallback fonts.
///
/// Handles keycap sequences (`1️⃣`), regional indicator flags (`🇫🇷`), VS16 (`U+FE0F`),
/// Fitzpatrick skin-tone modifiers (`👍🏽`), ZWJ sequences (`👨‍👩‍👧‍👦`), and tag sequences while
/// respecting VS15 (`U+FE0E`) text presentation selectors and leaving UI symbols (`✓ ↵ → ·`)
/// monochrome. Returns `None` when `text` contains no emoji spans.
pub fn split_emoji_spans(text: &str) -> Option<Vec<(&str, bool)>> {
    if text.is_ascii() {
        return None;
    }
    let mut out: Vec<(&str, bool)> = Vec::new();
    let mut any_emoji = false;
    let mut iter = text.char_indices().peekable();
    let mut push_span = |start: usize, end: usize, is_emoji: bool| {
        if start >= end {
            return;
        }
        if is_emoji {
            any_emoji = true;
        }
        if let Some(last) = out.last_mut()
            && last.1 == is_emoji
        {
            let prev_start = last.0.as_ptr() as usize - text.as_ptr() as usize;
            last.0 = &text[prev_start..end];
        } else {
            out.push((&text[start..end], is_emoji));
        }
    };

    while let Some((idx, ch)) = iter.next() {
        let mut end = idx + ch.len_utf8();
        let next1 = iter.peek().map(|&(_, c)| c);
        let next2 = {
            let mut look = iter.clone();
            look.next();
            look.peek().map(|&(_, c)| c)
        };

        // Keycap sequence: [0-9#*] [FE0F]? 20E3
        if matches!(ch, '0'..='9' | '#' | '*')
            && (next1 == Some('\u{20E3}')
                || (next1 == Some('\u{FE0F}') && next2 == Some('\u{20E3}')))
        {
            if next1 == Some('\u{FE0F}') {
                iter.next();
                end += '\u{FE0F}'.len_utf8();
            }
            if let Some((_, k)) = iter.next() {
                end += k.len_utf8();
            }
            push_span(idx, end, true);
            continue;
        }

        // Regional indicator flag pair: e.g. 🇫🇷
        if is_regional_indicator(ch) && next1.is_some_and(is_regional_indicator) {
            if let Some((_, r2)) = iter.next() {
                end += r2.len_utf8();
            }
            push_span(idx, end, true);
            continue;
        }

        // Explicit VS16 emoji presentation override OR Fitzpatrick skin-tone modifier.
        if !ch.is_whitespace()
            && !ch.is_control()
            && (next1 == Some('\u{FE0F}') || next1.is_some_and(is_skin_tone_modifier))
        {
            if let Some((_, m)) = iter.next() {
                end += m.len_utf8();
            }
            consume_emoji_modifiers(&mut iter, &mut end);
            push_span(idx, end, true);
            continue;
        }

        // Default emoji presentation unless explicitly suppressed by VS15 text selector (U+FE0E).
        if is_default_emoji_presentation(ch) && next1 != Some('\u{FE0E}') {
            consume_emoji_modifiers(&mut iter, &mut end);
            push_span(idx, end, true);
            continue;
        }

        push_span(idx, end, false);
    }

    any_emoji.then_some(out)
}
