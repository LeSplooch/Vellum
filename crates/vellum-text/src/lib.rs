//! `vellum-text`: Pure-Rust text shaping, glyph rasterization, pluggable font configuration,
//! inline sprite/emoji hooks, hit-testing, and multiline cursor layout for Vellum.
//!
//! Backed by `cosmic-text` + `swash` with:
//! - Pluggable [`FontConfig`] / [`FontRegistry`] (zero hardcoded application fonts)
//! - [`FamilyCapabilities`] weight & italic snapping (with `FAKE_ITALIC` synthesis)
//! - Pluggable [`InlineSpriteState`] with zero-allocation [`segment_text`] and deduplicated
//!   async missing-sprite requests
//! - Reusable scratch `cosmic_text::Buffer` across cache misses
//! - Zero-clone hot path on `shaped_cache` hits even with emojis & inline sprites
//! - Fast clip-rect early culling before rasterization or glyph emission

pub mod engine;
pub mod font_config;
pub mod layout_hit;
pub mod sprites;

pub use engine::TextEngine;
pub use font_config::{
    ANDROID_TARGETED_FONT_PATHS, FamilyCapabilities, FontConfig, FontData, FontFaceBytes,
    FontFamily, FontRegistry, FontSlot, FontSlotOverrides, IOS_TARGETED_FONT_PATHS,
    ResolvedFaceAttrs, SYSTEM_COLOR_EMOJI_FAMILIES,
};
pub use layout_hit::{
    CapturedTextSpan, MultilineCursorLayout, MultilineHitMap, SingleLineHitMap, SpanRect,
    TextCacheStats, TextHighlight, TextStyle, VisualLineHit,
};
pub use sprites::{
    DEFAULT_PUA_SENTINEL_END, DEFAULT_PUA_SENTINEL_START, DEFAULT_SPRITE_FALLBACK, EmojiLookupFn,
    InlineSpriteSlot, InlineSpriteState, PreparedText, SentinelConfig, SpriteAsset, SpriteKey,
    SpriteParserFn, SpriteProvider, TextSegment, TextSegmentIter, is_valid_shortcode,
    is_valid_sprite_segment, normalize_emoji_key, segment_text, split_emoji_spans,
};
