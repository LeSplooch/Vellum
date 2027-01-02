//! Pure-Rust text shaping, glyph rasterization, caching, hit-testing, and inline-sprite engine.
//!
//! Key performance architecture of `TextEngine`:
//! 1. **Reusable scratch `cosmic_text::Buffer`**: allocated once and reused across every shaping
//!    cache miss and layout/hit-test query (clearing lines prior to metric/wrap changes to avoid
//!    wasted relayout while preserving `Buffer::lines` heap capacity).
//! 2. **Zero-clone hot path on `shaped_cache` hits even with emojis & inline sprites**:
//!    split internal ownership (`caches`, `rasterizer`, `sprites`) lets `draw()` borrow
//!    `&CachedShapedRun` immutably while mutating `sprites`, `rasterizer`, `atlas`, and
//!    `draw_list` — zero `Vec` or `String` clones per frame.
//! 3. **Fast clip-rect early culling**: checks `draw_list.current_clip_rect()` before rasterizing
//!    or emitting any glyphs (both pre-shape geometric culling and exact cached/shaped bbox
//!    culling), incrementing `culled_draws` in [`TextCacheStats`].

use std::collections::HashMap;

use cosmic_text::{
    Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Wrap,
};
use vellum_core::{Color, Rect};
use vellum_render::{AtlasEntry, DrawList, GlyphKey, TextureAtlas};

use crate::font_config::{FontConfig, FontFaceBytes, FontRegistry, FontSlotOverrides};
use crate::layout_hit::{
    CapturedTextSpan, MultilineCursorLayout, MultilineHitMap, SingleLineHitMap, SpanRect,
    TextCacheStats, TextHighlight, TextStyle, VisualLineHit,
};
use crate::sprites::{InlineSpriteState, SpriteAsset, split_emoji_spans};

const CACHE_CAP: usize = 4096;

/// Evicts the older half of `map` in O(N) average time using `select_nth_unstable`, returning the
/// exact number of evicted entries.
fn evict_half<T>(map: &mut HashMap<u64, T>, get_gen: impl Fn(&T) -> u64) -> usize {
    let before = map.len();
    if before == 0 {
        return 0;
    }
    let mut gens: Vec<u64> = map.values().map(&get_gen).collect();
    let mid = gens.len() / 2;
    let (_, &mut cutoff, _) = gens.select_nth_unstable(mid);
    map.retain(|_, v| get_gen(v) >= cutoff);
    if map.len() >= CACHE_CAP {
        map.clear();
    }
    before.saturating_sub(map.len())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WrapKind {
    Word = 0,
    WordOrGlyph = 1,
}

impl WrapKind {
    #[inline]
    const fn to_cosmic(self) -> Wrap {
        match self {
            Self::Word => Wrap::Word,
            Self::WordOrGlyph => Wrap::WordOrGlyph,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LayoutParams {
    family_hash: u64,
    weight: u16,
    italic: bool,
    size_bits: u32,
    lh_bits: u32,
    letter_spacing_bits: u32,
    max_w_bits: u32,
    scale_bits: u32,
    wrap_mode: u8,
    sprites_epoch: u64,
}

impl LayoutParams {
    fn from_style(
        style: TextStyle,
        max_width: Option<f32>,
        scale: f32,
        wrap: WrapKind,
        sprites_epoch: u64,
    ) -> Self {
        let sz = style.effective_size();
        let lh = style.effective_line_height();
        let ls = if style.letter_spacing.is_finite() {
            style.letter_spacing
        } else {
            0.0
        };
        let italic = style.italic || style.family == crate::font_config::FontFamily::SerifItalic;
        Self {
            family_hash: style.family.cache_hash(),
            weight: style.weight,
            italic,
            size_bits: sz.to_bits(),
            lh_bits: lh.to_bits(),
            letter_spacing_bits: ls.to_bits(),
            max_w_bits: max_width.map(f32::to_bits).unwrap_or(u32::MAX),
            scale_bits: scale.to_bits(),
            wrap_mode: wrap as u8,
            sprites_epoch,
        }
    }

    fn hash_with_text(self, text: &str) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mix = |h: &mut u64, bytes: &[u8]| {
            for &b in bytes {
                *h ^= b as u64;
                *h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        mix(&mut h, &self.family_hash.to_le_bytes());
        mix(&mut h, &[u8::from(self.italic), self.wrap_mode]);
        mix(&mut h, &self.weight.to_le_bytes());
        mix(&mut h, &self.size_bits.to_le_bytes());
        mix(&mut h, &self.lh_bits.to_le_bytes());
        mix(&mut h, &self.letter_spacing_bits.to_le_bytes());
        mix(&mut h, &self.max_w_bits.to_le_bytes());
        mix(&mut h, &self.scale_bits.to_le_bytes());
        mix(&mut h, &self.sprites_epoch.to_le_bytes());
        mix(&mut h, text.as_bytes());
        h
    }
}

struct CachedMeasure {
    text: String,
    params: LayoutParams,
    w: f32,
    h: f32,
    last_line_w: f32,
    lines: usize,
    single_line: bool,
    last_used_gen: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CachedSpriteRef {
    None,
    Slot { slot: u16, is_primary: bool },
}

#[derive(Debug, Clone)]
struct CachedSpriteSlot {
    request_id: String,
    atlas_key: String,
    is_external: bool,
}

#[derive(Clone, Copy)]
struct CachedGlyph {
    cache_key: CacheKey,
    glyph_key: GlyphKey,
    off_x_px: i32,
    off_y_px: f32,
    w: u32,
    h: u32,
    is_color: bool,
    has_bitmap: bool,
    sprite: CachedSpriteRef,
}

#[derive(Clone, Copy)]
struct CachedLineMetrics {
    baseline_px: f32,
    width_px: f32,
}

struct CachedShapedRun {
    text: String,
    params: LayoutParams,
    max_w: f32,
    total_h: f32,
    bounds_min_x: f32,
    bounds_min_y: f32,
    bounds_max_x: f32,
    bounds_max_y: f32,
    glyphs: Vec<CachedGlyph>,
    sprite_slots: Vec<CachedSpriteSlot>,
    lines: Vec<CachedLineMetrics>,
    single_line: bool,
    had_tofu: bool,
    last_used_gen: u64,
}

impl CachedShapedRun {
    #[inline]
    fn logical_bounds_at(&self, x: f32, y: f32) -> Rect {
        Rect::new(
            x + self.bounds_min_x,
            y + self.bounds_min_y,
            (self.bounds_max_x - self.bounds_min_x).max(0.0),
            (self.bounds_max_y - self.bounds_min_y).max(0.0),
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SpriteEmitResult {
    Drawn,
    SkipFollowup,
    FallbackToGlyph,
}

/// Disjoint shaping & rasterization state so [`TextEngine::draw`] can hold an immutable borrow
/// into `caches.shaped_cache` while mutating `rasterizer` and `sprites` with zero clones.
struct Rasterizer {
    font_system: FontSystem,
    swash_cache: SwashCache,
    scratch_buffer: Buffer,
    registry: FontRegistry,
    scratch_buffer_reuses: u64,
    scratch_buffer_allocations: u64,
}

impl Rasterizer {
    fn new(config: FontConfig) -> Self {
        let (registry, db) = FontRegistry::build(&config);
        let mut font_system = FontSystem::new_with_locale_and_db(config.locale, db);
        let scratch_buffer = Buffer::new(&mut font_system, Metrics::new(14.0, 20.0));
        Self {
            font_system,
            swash_cache: SwashCache::new(),
            scratch_buffer,
            registry,
            scratch_buffer_reuses: 0,
            scratch_buffer_allocations: 1,
        }
    }

    /// Reuses the single allocated scratch `Buffer` for shaping without allocating a new `Buffer`.
    fn shape_into_scratch(
        &mut self,
        text: &str,
        style: TextStyle,
        metrics: Metrics,
        max_width: Option<f32>,
        wrap: Wrap,
    ) {
        self.scratch_buffer_reuses = self.scratch_buffer_reuses.saturating_add(1);
        // Clear lines before changing wrap/metrics/size so cosmic-text skips relayouting previous
        // text while retaining `scratch_buffer.lines` heap capacity across calls.
        self.scratch_buffer.lines.clear();
        self.scratch_buffer.set_wrap(&mut self.font_system, wrap);
        self.scratch_buffer.set_metrics_and_size(
            &mut self.font_system,
            metrics,
            max_width,
            None,
        );
        let attrs = self
            .registry
            .resolve_attrs(style.family, style.weight, style.italic);
        if let Some(ef) = self.registry.emoji_family()
            && let Some(spans) = split_emoji_spans(text)
        {
            let emoji_attrs = Attrs::new().family(Family::Name(ef));
            self.scratch_buffer.set_rich_text(
                &mut self.font_system,
                spans
                    .into_iter()
                    .map(|(s, is_em)| (s, if is_em { emoji_attrs } else { attrs })),
                attrs,
                Shaping::Advanced,
            );
            return;
        }
        self.scratch_buffer
            .set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
    }

    /// Rasterizes a glyph through `swash` and uploads it into `atlas` as an alpha mask or RGBA
    /// color bitmap. Returns `(entry, is_color, was_atlas_hit)`.
    fn get_or_rasterize_glyph(
        &mut self,
        atlas: &mut TextureAtlas,
        cache_key: CacheKey,
        glyph_key: GlyphKey,
        known_is_color: Option<bool>,
    ) -> Option<(AtlasEntry, bool, bool)> {
        if let Some(entry) = atlas.get_glyph_uv(glyph_key) {
            return Some((entry, known_is_color.unwrap_or(false), true));
        }
        let img = self
            .swash_cache
            .get_image(&mut self.font_system, cache_key)
            .as_ref()?;
        let w = img.placement.width;
        let h = img.placement.height;
        if w == 0 || h == 0 {
            return None;
        }
        let is_color = matches!(img.content, SwashContent::Color);
        let entry = upload_swash_image(atlas, glyph_key, img)?;
        Some((entry, is_color, false))
    }
}

fn upload_swash_image(
    atlas: &mut TextureAtlas,
    glyph_key: GlyphKey,
    img: &cosmic_text::SwashImage,
) -> Option<AtlasEntry> {
    let w = img.placement.width;
    let h = img.placement.height;
    match img.content {
        SwashContent::Mask => atlas.upload_glyph_alpha(glyph_key, w, h, &img.data),
        SwashContent::Color => atlas.upload_glyph_rgba(glyph_key, w, h, &img.data),
        SwashContent::SubpixelMask => {
            let alpha: Vec<u8> = img
                .data
                .as_chunks::<3>()
                .0
                .iter()
                .map(|c| ((c[0] as u16 + c[1] as u16 + c[2] as u16) / 3) as u8)
                .collect();
            atlas.upload_glyph_alpha(glyph_key, w, h, &alpha)
        }
    }
}

fn emit_sprite_if_ready(
    sprites: &mut InlineSpriteState,
    list: &mut DrawList,
    atlas: &mut TextureAtlas,
    rect: Rect,
    alpha: f32,
    sprite_ref: CachedSpriteRef,
    sprite_slots: &[CachedSpriteSlot],
) -> SpriteEmitResult {
    let CachedSpriteRef::Slot { slot, is_primary } = sprite_ref else {
        return SpriteEmitResult::FallbackToGlyph;
    };
    let Some(info) = sprite_slots.get(slot as usize) else {
        return SpriteEmitResult::FallbackToGlyph;
    };

    // Dynamic override: if the app registered a SpriteAsset after shaping, honor it on cache hits.
    let (atlas_key, is_external) = match sprites.get_registered_sprite(&info.request_id) {
        Some(SpriteAsset::External { atlas_key, .. }) => (atlas_key.as_str(), true),
        Some(SpriteAsset::AtlasNamed { atlas_key, .. }) => (atlas_key.as_str(), false),
        None => (info.atlas_key.as_str(), info.is_external),
    };

    let has_external = atlas.peek_external_dims(atlas_key).is_some();
    let named_entry = atlas.get_named(atlas_key);
    let is_resident = has_external || named_entry.is_some();

    if !is_resident {
        sprites.request_missing(&info.request_id);
        return SpriteEmitResult::FallbackToGlyph;
    }
    if !is_primary {
        return SpriteEmitResult::SkipFollowup;
    }

    let side = rect.w.max(rect.h).max(1.0);
    let sq = Rect::new(
        rect.x + (rect.w - side) * 0.5,
        rect.y + (rect.h - side) * 0.5,
        side,
        side,
    );
    let tint = Color::WHITE.with_alpha(alpha);

    if is_external {
        if has_external && list.external_image_full(atlas, atlas_key, sq, 0.0, tint, 1.0) {
            return SpriteEmitResult::Drawn;
        }
        if let Some(entry) = named_entry {
            list.atlas_quad(sq, entry, tint, 0.0, false, 1.0);
            return SpriteEmitResult::Drawn;
        }
    } else {
        if let Some(entry) = named_entry {
            list.atlas_quad(sq, entry, tint, 0.0, false, 1.0);
            return SpriteEmitResult::Drawn;
        }
        if has_external && list.external_image_full(atlas, atlas_key, sq, 0.0, tint, 1.0) {
            return SpriteEmitResult::Drawn;
        }
    }

    SpriteEmitResult::FallbackToGlyph
}

fn emit_decorations(
    list: &mut DrawList,
    lines: &[CachedLineMetrics],
    x: f32,
    y: f32,
    scale: f32,
    style: TextStyle,
) {
    if !style.underline && !style.strikethrough {
        return;
    }
    let sz = style.effective_size();
    let thickness = (sz * 0.065).clamp(1.0, 2.5);
    let underline_off = (sz * 0.14).max(1.5);
    let strike_off = sz * 0.28;
    for line in lines {
        let lw = line.width_px / scale;
        if lw <= 0.0 {
            continue;
        }
        let baseline_y = y + line.baseline_px / scale;
        if style.underline {
            list.rect(
                Rect::new(x, baseline_y + underline_off, lw, thickness),
                style.color,
            );
        }
        if style.strikethrough {
            list.rect(
                Rect::new(x, baseline_y - strike_off, lw, thickness),
                style.color,
            );
        }
    }
}

/// Zero-clone cached run emitter taking disjoint borrows of `hit`, `rasterizer`, and `sprites`.
#[allow(clippy::too_many_arguments)]
fn emit_cached_run(
    hit: &CachedShapedRun,
    rasterizer: &mut Rasterizer,
    sprites: &mut InlineSpriteState,
    list: &mut DrawList,
    atlas: &mut TextureAtlas,
    x: f32,
    y: f32,
    snap_x: f32,
    snap_y: f32,
    scale: f32,
    style: TextStyle,
) -> (u64, u64) {
    let mut glyph_hits = 0u64;
    let mut glyph_misses = 0u64;

    for g in &hit.glyphs {
        let px_x = snap_x + g.off_x_px as f32;
        let px_y = snap_y + g.off_y_px;
        let px_w = g.w as f32;
        let px_h = g.h as f32;

        if g.sprite != CachedSpriteRef::None {
            let rect = Rect::new(px_x / scale, px_y / scale, px_w / scale, px_h / scale);
            match emit_sprite_if_ready(
                sprites,
                list,
                atlas,
                rect,
                style.color.a,
                g.sprite,
                &hit.sprite_slots,
            ) {
                SpriteEmitResult::Drawn | SpriteEmitResult::SkipFollowup => continue,
                SpriteEmitResult::FallbackToGlyph => {}
            }
        }

        if !g.has_bitmap {
            continue;
        }

        let Some((entry, is_color, was_hit)) = rasterizer.get_or_rasterize_glyph(
            atlas,
            g.cache_key,
            g.glyph_key,
            Some(g.is_color),
        ) else {
            continue;
        };
        if was_hit {
            glyph_hits += 1;
        } else {
            glyph_misses += 1;
        }
        list.push_tex_glyph_px(
            [px_x, px_y, px_w, px_h],
            entry.uv_array(),
            style.color,
            is_color,
        );
    }

    emit_decorations(list, &hit.lines, x, y, scale, style);
    (glyph_hits, glyph_misses)
}

struct TextCaches {
    measure_cache: HashMap<u64, CachedMeasure>,
    shaped_cache: HashMap<u64, CachedShapedRun>,
    cache_gen: u64,
    stats: TextCacheStats,
}

impl TextCaches {
    fn new() -> Self {
        Self {
            measure_cache: HashMap::with_capacity(512),
            shaped_cache: HashMap::with_capacity(512),
            cache_gen: 0,
            stats: TextCacheStats::default(),
        }
    }

    fn clear(&mut self) {
        self.measure_cache.clear();
        self.shaped_cache.clear();
    }

    fn next_gen(&mut self) -> u64 {
        self.cache_gen = self.cache_gen.wrapping_add(1);
        self.cache_gen
    }

    #[allow(clippy::too_many_arguments)]
    fn lookup_shaped_key(
        &mut self,
        text: &str,
        params: LayoutParams,
        hash: u64,
        style: TextStyle,
        max_width: Option<f32>,
        scale: f32,
        wrap: WrapKind,
        sprites_epoch: u64,
    ) -> Option<u64> {
        let now_gen = self.cache_gen;
        if let Some(hit) = self.shaped_cache.get_mut(&hash)
            && hit.params == params
            && hit.text == text
        {
            hit.last_used_gen = now_gen;
            return Some(hash);
        }
        if let Some(mw) = max_width {
            let up = LayoutParams::from_style(style, None, scale, wrap, sprites_epoch);
            let uh = up.hash_with_text(text);
            if let Some(hit) = self.shaped_cache.get_mut(&uh)
                && hit.single_line
                && hit.params == up
                && hit.text == text
                && hit.max_w <= mw
            {
                hit.last_used_gen = now_gen;
                return Some(uh);
            }
        }
        None
    }

    fn lookup_measure_dims(
        &self,
        text: &str,
        style: TextStyle,
        max_width: Option<f32>,
        wrap: WrapKind,
        sprites_epoch: u64,
    ) -> Option<(f32, f32)> {
        let mp = LayoutParams::from_style(style, max_width, 1.0, wrap, sprites_epoch);
        let mh = mp.hash_with_text(text);
        if let Some(hit) = self.measure_cache.get(&mh)
            && hit.params == mp
            && hit.text == text
        {
            return Some((hit.w, hit.h));
        }
        if let Some(mw) = max_width {
            let up = LayoutParams::from_style(style, None, 1.0, wrap, sprites_epoch);
            let uh = up.hash_with_text(text);
            if let Some(hit) = self.measure_cache.get(&uh)
                && hit.single_line
                && hit.params == up
                && hit.text == text
                && hit.w <= mw
            {
                return Some((hit.w, hit.h));
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn insert_measure(
        &mut self,
        text: &str,
        style: TextStyle,
        max_width: Option<f32>,
        wrap: WrapKind,
        sprites_epoch: u64,
        w: f32,
        h: f32,
        last_line_w: f32,
        lines: usize,
        single_line: bool,
    ) {
        if self.measure_cache.len() >= CACHE_CAP {
            let evicted = evict_half(&mut self.measure_cache, |v| v.last_used_gen);
            self.stats.evictions = self.stats.evictions.saturating_add(evicted as u64);
        }
        let mp = LayoutParams::from_style(style, max_width, 1.0, wrap, sprites_epoch);
        let mh = mp.hash_with_text(text);
        if !self.measure_cache.contains_key(&mh) {
            self.measure_cache.insert(
                mh,
                CachedMeasure {
                    text: text.to_string(),
                    params: mp,
                    w,
                    h,
                    last_line_w,
                    lines,
                    single_line,
                    last_used_gen: self.cache_gen,
                },
            );
        }
        if single_line && max_width.is_some() {
            let ump = LayoutParams::from_style(style, None, 1.0, wrap, sprites_epoch);
            let umh = ump.hash_with_text(text);
            if !self.measure_cache.contains_key(&umh) {
                self.measure_cache.insert(
                    umh,
                    CachedMeasure {
                        text: text.to_string(),
                        params: ump,
                        w,
                        h,
                        last_line_w,
                        lines,
                        single_line: true,
                        last_used_gen: self.cache_gen,
                    },
                );
            }
        }
    }
}

/// Pure-Rust shaping, rasterization, inline-sprite, and hit-testing engine for Vellum.
pub struct TextEngine {
    rasterizer: Rasterizer,
    caches: TextCaches,
    sprites: InlineSpriteState,
    font_overrides: FontSlotOverrides,
    hot_path_clone_count: u64,
    capture_enabled: bool,
    captured_spans: Vec<CapturedTextSpan>,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new(FontConfig::default())
    }
}

impl TextEngine {
    /// Creates a new [`TextEngine`] configured by `config`.
    pub fn new(config: FontConfig) -> Self {
        Self {
            rasterizer: Rasterizer::new(config),
            caches: TextCaches::new(),
            sprites: InlineSpriteState::new(),
            font_overrides: FontSlotOverrides::new(),
            hot_path_clone_count: 0,
            capture_enabled: false,
            captured_spans: Vec::new(),
        }
    }

    /// Enables or disables opt-in per-frame [`CapturedTextSpan`] recording for DevTools
    /// inspection, text-target clicking, and automated WCAG/truncation/tofu audits.
    ///
    /// Disabled by default (zero runtime allocation overhead when off).
    #[inline]
    pub fn set_capture_enabled(&mut self, enabled: bool) {
        self.capture_enabled = enabled;
        if !enabled {
            self.captured_spans.clear();
        }
    }

    /// Returns `true` when per-frame text span capture is active.
    #[inline]
    pub const fn is_capture_enabled(&self) -> bool {
        self.capture_enabled
    }

    /// Clears captured spans for the start of a new frame while retaining buffer capacity.
    #[inline]
    pub fn clear_captured_spans(&mut self) {
        self.captured_spans.clear();
    }

    /// Borrows all [`CapturedTextSpan`]s recorded during the current/last captured frame.
    #[inline]
    pub fn captured_spans(&self) -> &[CapturedTextSpan] {
        &self.captured_spans
    }

    /// Takes ownership of the captured spans while resetting the internal buffer.
    #[inline]
    pub fn take_captured_spans(&mut self) -> Vec<CapturedTextSpan> {
        std::mem::take(&mut self.captured_spans)
    }

    #[allow(clippy::too_many_arguments)]
    fn record_captured_span(
        &mut self,
        text: &str,
        bounds: Rect,
        clip_rect: Rect,
        style: TextStyle,
        had_tofu: bool,
        wrapped: bool,
        truncated: bool,
    ) {
        let clipped = bounds.x < clip_rect.x - 0.5
            || bounds.y < clip_rect.y - 0.5
            || bounds.right() > clip_rect.right() + 0.5
            || bounds.bottom() > clip_rect.bottom() + 0.5;
        self.captured_spans.push(CapturedTextSpan {
            text: text.to_string(),
            bounds,
            clip_rect,
            clipped,
            font_size: style.effective_size(),
            weight: style.weight,
            italic: style.italic || style.family == crate::font_config::FontFamily::SerifItalic,
            family: font_family_name(style.family),
            color: style.color,
            had_tofu,
            wrapped,
            truncated,
        });
    }

    /// Returns the active scoped [`FontSlotOverrides`].
    #[inline]
    pub fn font_overrides(&self) -> FontSlotOverrides {
        self.font_overrides
    }

    /// Installs scoped [`FontSlotOverrides`] and returns the previous overrides so callers can
    /// restore them deterministically without flushing any shaping or measurement caches.
    #[inline]
    pub fn set_font_overrides(&mut self, overrides: FontSlotOverrides) -> FontSlotOverrides {
        std::mem::replace(&mut self.font_overrides, overrides)
    }

    /// Executes `f` with `overrides` active and restores the previous overrides before returning.
    #[inline]
    pub fn with_font_overrides<R>(
        &mut self,
        overrides: FontSlotOverrides,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let prev = self.set_font_overrides(overrides);
        let out = f(self);
        self.font_overrides = prev;
        out
    }

    /// Creates a deterministic [`TextEngine`] with system font scanning forcibly disabled
    /// (`config.load_system_fonts = false`), ideal for reproducible headless tests.
    pub fn new_bundled_only(mut config: FontConfig) -> Self {
        config.load_system_fonts = false;
        Self::new(config)
    }

    /// Returns the resolved [`FontRegistry`] (slots, aliases, and [`crate::FamilyCapabilities`]).
    #[inline]
    pub fn registry(&self) -> &FontRegistry {
        &self.rasterizer.registry
    }

    /// Dynamically registers an additional bundled font face at runtime and clears stale caches.
    pub fn register_font_face(&mut self, face: &FontFaceBytes) -> Option<String> {
        let fam = self
            .rasterizer
            .registry
            .register_face(self.rasterizer.font_system.db_mut(), face)?;
        self.caches.clear();
        Some(fam)
    }

    /// Immutable access to the underlying `cosmic_text::FontSystem`.
    #[inline]
    pub fn font_system(&self) -> &FontSystem {
        &self.rasterizer.font_system
    }

    /// Mutable access to the underlying `cosmic_text::FontSystem`.
    #[inline]
    pub fn font_system_mut(&mut self) -> &mut FontSystem {
        &mut self.rasterizer.font_system
    }

    /// Immutable access to the pluggable [`InlineSpriteState`].
    #[inline]
    pub fn sprites(&self) -> &InlineSpriteState {
        &self.sprites
    }

    /// Mutable access to the pluggable [`InlineSpriteState`].
    #[inline]
    pub fn sprites_mut(&mut self) -> &mut InlineSpriteState {
        &mut self.sprites
    }

    /// Drains deduplicated async missing-sprite request IDs.
    #[inline]
    pub fn take_missing_sprite_requests(&mut self) -> Vec<String> {
        self.sprites.take_missing_requests()
    }

    /// Returns and resets accumulated cache & culling statistics.
    pub fn take_cache_stats(&mut self) -> TextCacheStats {
        let out = self.caches.stats;
        self.caches.stats = TextCacheStats::default();
        out
    }

    /// Peeks at accumulated cache & culling statistics without resetting counters.
    #[inline]
    pub fn cache_stats(&self) -> TextCacheStats {
        self.caches.stats
    }

    /// Clears all shaping and measurement caches (retaining allocated hash map capacity).
    pub fn clear_caches(&mut self) {
        self.caches.clear();
    }

    /// Total hot-path glyph/sprite `Vec` clones performed on `shaped_cache` hits (always `0`).
    #[inline]
    pub fn hot_path_clone_count(&self) -> u64 {
        self.hot_path_clone_count
    }

    /// Number of times the single scratch `cosmic_text::Buffer` has been reused for shaping.
    #[inline]
    pub fn scratch_buffer_reuses(&self) -> u64 {
        self.rasterizer.scratch_buffer_reuses
    }

    /// Total `cosmic_text::Buffer` instances allocated over this engine's lifetime (always `1`).
    #[inline]
    pub fn scratch_buffer_allocations(&self) -> u64 {
        self.rasterizer.scratch_buffer_allocations
    }

    // -----------------------------------------------------------------------
    // Measurement
    // -----------------------------------------------------------------------

    /// Measures `(width, height)` in logical pixels with `Wrap::Word` when `max_width` is `Some`.
    pub fn measure(&mut self, text: &str, style: TextStyle, max_width: Option<f32>) -> (f32, f32) {
        let (w, h, _, _) = self.measure_lines(text, style, max_width);
        (w, h)
    }

    /// Measures `(width, height)` of wrapped text using `Wrap::WordOrGlyph` matching
    /// [`Self::draw_wrapped`] and [`Self::measure_multiline_cursor`].
    pub fn measure_wrapped(&mut self, text: &str, style: TextStyle, max_width: f32) -> (f32, f32) {
        let mw = max_width.max(24.0);
        let (w, h, _, _) = self.measure_lines_with_wrap(text, style, Some(mw), WrapKind::WordOrGlyph);
        (w, h)
    }

    /// Returns `true` if shaping `text` under `style` (honoring active [`FontSlotOverrides`])
    /// produces any `.notdef` (tofu, `glyph_id == 0`) glyph.
    pub fn has_tofu(&mut self, text: &str, style: TextStyle) -> bool {
        if text.is_empty() {
            return false;
        }
        let style = self.font_overrides.apply_to_style(style);
        let sz = style.effective_size();
        let lh = style.effective_line_height();
        let metrics = Metrics::new(sz, lh);
        self.rasterizer
            .shape_into_scratch(text, style, metrics, None, Wrap::None);
        for run in self.rasterizer.scratch_buffer.layout_runs() {
            for g in run.glyphs {
                if g.glyph_id == 0 {
                    return true;
                }
            }
        }
        false
    }

    /// Returns `(max_w, total_h, last_line_w, line_count)` with full `measure_cache` reuse.
    pub fn measure_lines(
        &mut self,
        text: &str,
        style: TextStyle,
        max_width: Option<f32>,
    ) -> (f32, f32, f32, usize) {
        self.measure_lines_with_wrap(text, style, max_width, WrapKind::Word)
    }

    fn measure_lines_with_wrap(
        &mut self,
        text: &str,
        style: TextStyle,
        max_width: Option<f32>,
        wrap: WrapKind,
    ) -> (f32, f32, f32, usize) {
        let style = self.font_overrides.apply_to_style(style);
        let sz = style.effective_size();
        let lh = style.effective_line_height();
        let now_gen = self.caches.next_gen();
        let sprites_epoch = self.sprites.epoch();
        let params = LayoutParams::from_style(style, max_width, 1.0, wrap, sprites_epoch);
        let hash = params.hash_with_text(text);

        if let Some(hit) = self.caches.measure_cache.get_mut(&hash)
            && hit.params == params
            && hit.text == text
        {
            hit.last_used_gen = now_gen;
            self.caches.stats.shape_hits += 1;
            return (hit.w, hit.h, hit.last_line_w, hit.lines);
        }

        if let Some(mw) = max_width {
            let up = LayoutParams::from_style(style, None, 1.0, wrap, sprites_epoch);
            let uh = up.hash_with_text(text);
            if let Some(hit) = self.caches.measure_cache.get_mut(&uh)
                && hit.single_line
                && hit.params == up
                && hit.text == text
                && hit.w <= mw
            {
                hit.last_used_gen = now_gen;
                self.caches.stats.shape_hits += 1;
                return (hit.w, hit.h, hit.last_line_w, hit.lines);
            }
        }

        self.caches.stats.shape_misses += 1;

        let prepared = self.sprites.prepare_for_shaping(text);
        let metrics = Metrics::new(sz, lh);
        self.rasterizer.shape_into_scratch(
            prepared.as_str(),
            style,
            metrics,
            max_width,
            wrap.to_cosmic(),
        );

        let ls = if style.letter_spacing.is_finite() {
            style.letter_spacing
        } else {
            0.0
        };
        let mut max_w = 0.0f32;
        let mut total_h = 0.0f32;
        let mut last_line_w = 0.0f32;
        let mut lines = 0usize;
        for run in self.rasterizer.scratch_buffer.layout_runs() {
            let extra_ls = if ls != 0.0 {
                (run.glyphs.len().saturating_sub(1) as f32 * ls).max(-run.line_w)
            } else {
                0.0
            };
            let line_w = (run.line_w + extra_ls).max(0.0);
            max_w = max_w.max(line_w);
            total_h = total_h.max(run.line_top + run.line_height);
            last_line_w = line_w.ceil();
            lines += 1;
        }
        let eff_lines = if lines == 0 {
            total_h = lh;
            last_line_w = 0.0;
            1
        } else {
            lines
        };
        let out = (max_w.ceil(), total_h.ceil(), last_line_w, eff_lines);
        let single_line =
            lines <= 1 && !text.contains('\n') && max_width.is_none_or(|mw| out.0 <= mw);

        self.caches.insert_measure(
            text,
            style,
            max_width,
            wrap,
            sprites_epoch,
            out.0,
            out.1,
            out.2,
            out.3,
            single_line,
        );
        out
    }

    /// Measures exact single-space width for `style` without integer-ceiling amplification.
    pub fn measure_space_width(&mut self, style: TextStyle) -> f32 {
        let w4 = self.measure("a    b", style, None).0;
        let w0 = self.measure("ab", style, None).0;
        ((w4 - w0) * 0.25).clamp(2.5, style.effective_size() * 0.75)
    }

    /// Measures exact single-line prefix width preserving trailing spaces using the sentinel delta
    /// `measure("{prefix}|") - measure("|")`.
    pub fn measure_prefix_width(&mut self, text: &str, style: TextStyle, byte_end: usize) -> f32 {
        let safe = clamp_char_boundary(text, byte_end);
        if safe == 0 {
            return 0.0;
        }
        let prefix = &text[..safe];
        let bar_w = self.measure("|", style, None).0;
        let mut combined = String::with_capacity(prefix.len() + 1);
        combined.push_str(prefix);
        combined.push('|');
        let comb_w = self.measure(&combined, style, None).0;
        (comb_w - bar_w).max(0.0)
    }

    /// Convenience alias for [`Self::measure_prefix_width`].
    #[inline]
    pub fn cursor_x_single_line(&mut self, text: &str, style: TextStyle, cursor_byte: usize) -> f32 {
        self.measure_prefix_width(text, style, cursor_byte)
    }

    /// Truncates `text` cleanly at UTF-8 char boundaries with `ellipsis` (e.g. `"…"`) so the
    /// rendered width fits within `max_width`.
    pub fn truncate_to_width(
        &mut self,
        text: &str,
        style: TextStyle,
        max_width: f32,
        ellipsis: &str,
    ) -> String {
        if text.is_empty() || max_width <= 0.0 {
            return String::new();
        }
        if self.measure(text, style, None).0 <= max_width {
            return text.to_string();
        }
        let ell_w = if ellipsis.is_empty() {
            0.0
        } else {
            self.measure(ellipsis, style, None).0
        };
        if ell_w > max_width {
            return String::new();
        }
        let boundaries: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        let mut lo = 0usize;
        let mut hi = boundaries.len();
        let mut best = 0usize;
        let mut candidate = String::with_capacity(text.len() + ellipsis.len());

        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let cut = boundaries.get(mid).copied().unwrap_or(text.len());
            let prefix = text[..cut].trim_end();
            candidate.clear();
            candidate.push_str(prefix);
            candidate.push_str(ellipsis);
            let w = self.measure(&candidate, style, None).0;
            if w <= max_width {
                best = cut;
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let prefix = text[..best].trim_end();
        let mut out = String::with_capacity(prefix.len() + ellipsis.len());
        out.push_str(prefix);
        out.push_str(ellipsis);
        out
    }

    // -----------------------------------------------------------------------
    // Hit-Testing & Cursor Layout
    // -----------------------------------------------------------------------

    /// Builds exact glyph-stop hit-map coordinates for a single-line text input (`Wrap::None`).
    pub fn build_single_line_hit_map(&mut self, text: &str, style: TextStyle) -> SingleLineHitMap {
        let style = self.font_overrides.apply_to_style(style);
        let sz = style.effective_size();
        let lh = style.effective_line_height();
        let ls = if style.letter_spacing.is_finite() {
            style.letter_spacing
        } else {
            0.0
        };
        let mut stops: Vec<(f32, usize)> = vec![(0.0, 0)];
        let mut need_tail_sentinel = false;
        let mut line_w = 0.0f32;

        if !text.is_empty() {
            let metrics = Metrics::new(sz, lh);
            self.rasterizer
                .shape_into_scratch(text, style, metrics, None, Wrap::None);
            if let Some(run) = self.rasterizer.scratch_buffer.layout_runs().next() {
                for (gi, g) in run.glyphs.iter().enumerate() {
                    let shift = gi as f32 * ls;
                    stops.push(((g.x + shift).max(0.0), g.start.min(text.len())));
                    stops.push(((g.x + g.w + shift).max(0.0), g.end.min(text.len())));
                }
                let last_end = run.glyphs.last().map(|g| g.end).unwrap_or(0);
                let extra_ls = (run.glyphs.len().saturating_sub(1) as f32 * ls).max(-run.line_w);
                line_w = (run.line_w + extra_ls).max(0.0);
                if last_end < text.len() {
                    need_tail_sentinel = true;
                } else {
                    stops.push((line_w, text.len()));
                }
            } else {
                need_tail_sentinel = true;
            }
        }

        // Run sentinel measurement AFTER releasing scratch_buffer borrow.
        if need_tail_sentinel {
            let end_x = self.measure_prefix_width(text, style, text.len());
            line_w = line_w.max(end_x);
            stops.push((end_x, text.len()));
        }

        stops.sort_by_key(|&(_, b)| b);
        stops.dedup_by_key(|s| s.1);
        SingleLineHitMap {
            line: VisualLineHit {
                top_y: 0.0,
                bottom_y: lh,
                stops,
            },
            text_len: text.len(),
            width: line_w,
            height: lh,
        }
    }

    /// Builds per-visual-line glyph-stop hit-map coordinates matching [`Self::measure_multiline_cursor`]
    /// and [`Self::draw_wrapped`] (`Wrap::WordOrGlyph` + `Shaping::Advanced`).
    pub fn build_multiline_hit_map(
        &mut self,
        text: &str,
        style: TextStyle,
        max_width: f32,
    ) -> MultilineHitMap {
        let style = self.font_overrides.apply_to_style(style);
        let sz = style.effective_size();
        let lh = style.effective_line_height();
        if text.is_empty() {
            return MultilineHitMap {
                lines: vec![VisualLineHit {
                    top_y: 0.0,
                    bottom_y: lh,
                    stops: vec![(0.0, 0)],
                }],
                text_len: 0,
                width: 0.0,
                height: lh,
            };
        }

        let mw = max_width.max(24.0);
        let ls = if style.letter_spacing.is_finite() {
            style.letter_spacing
        } else {
            0.0
        };
        let metrics = Metrics::new(sz, lh);
        self.rasterizer
            .shape_into_scratch(text, style, metrics, Some(mw), Wrap::WordOrGlyph);

        let lines_vec: Vec<&str> = text.split('\n').collect();
        let mut line_byte_offsets: Vec<usize> = Vec::with_capacity(lines_vec.len());
        let mut acc = 0usize;
        for l in &lines_vec {
            line_byte_offsets.push(acc);
            acc += l.len() + 1;
        }

        let mut out = Vec::new();
        let mut last_bottom = 0.0f32;
        let mut max_w = 0.0f32;
        // Deferred trailing-whitespace sentinel fixups run after scratch_buffer borrow ends.
        let mut trailing_ws_fixups: Vec<(usize, f32, usize, usize)> = Vec::new();

        for run in self.rasterizer.scratch_buffer.layout_runs() {
            let base = line_byte_offsets.get(run.line_i).copied().unwrap_or(0);
            let raw_line = lines_vec.get(run.line_i).copied().unwrap_or("");
            let first_rel = run.glyphs.first().map(|g| g.start).unwrap_or(0);
            let last_rel = run.glyphs.last().map(|g| g.end).unwrap_or(first_rel);
            let extra_ls = (run.glyphs.len().saturating_sub(1) as f32 * ls).max(-run.line_w);
            let line_w = (run.line_w + extra_ls).max(0.0);
            max_w = max_w.max(line_w);

            let mut stops: Vec<(f32, usize)> = Vec::with_capacity(run.glyphs.len() * 2 + 2);
            if run.glyphs.is_empty() {
                stops.push((0.0, base.min(text.len())));
                if !raw_line.is_empty() && raw_line.chars().all(char::is_whitespace) {
                    trailing_ws_fixups.push((
                        out.len(),
                        0.0,
                        base,
                        (base + raw_line.len()).min(text.len()),
                    ));
                }
            } else {
                stops.push((run.glyphs[0].x.max(0.0), (base + first_rel).min(text.len())));
                for (gi, g) in run.glyphs.iter().enumerate() {
                    let shift = gi as f32 * ls;
                    stops.push(((g.x + shift).max(0.0), (base + g.start).min(text.len())));
                    stops.push(((g.x + g.w + shift).max(0.0), (base + g.end).min(text.len())));
                }
                if last_rel < raw_line.len()
                    && raw_line[last_rel..].chars().all(char::is_whitespace)
                {
                    trailing_ws_fixups.push((
                        out.len(),
                        line_w,
                        base + last_rel,
                        (base + raw_line.len()).min(text.len()),
                    ));
                }
            }
            stops.sort_by_key(|&(_, b)| b);
            stops.dedup_by_key(|s| s.1);
            let bottom = run.line_top + run.line_height;
            last_bottom = bottom;
            out.push(VisualLineHit {
                top_y: run.line_top,
                bottom_y: bottom,
                stops,
            });
        }

        // Resolve trailing-whitespace widths cleanly after releasing scratch_buffer.
        for (line_idx, base_line_w, ws_start, ws_end) in trailing_ws_fixups {
            if let Some(ws_slice) = text.get(ws_start..ws_end)
                && !ws_slice.is_empty()
            {
                let sp_w = self.measure_prefix_width(ws_slice, style, ws_slice.len());
                let end_x = (base_line_w + sp_w).min(mw);
                max_w = max_w.max(end_x);
                if let Some(vl) = out.get_mut(line_idx) {
                    vl.stops.push((end_x, ws_end));
                    vl.stops.sort_by_key(|&(_, b)| b);
                    vl.stops.dedup_by_key(|s| s.1);
                }
            }
        }

        if text.ends_with('\n') || out.is_empty() {
            out.push(VisualLineHit {
                top_y: last_bottom,
                bottom_y: last_bottom + lh,
                stops: vec![(0.0, text.len())],
            });
            last_bottom += lh;
        }

        MultilineHitMap {
            lines: out,
            text_len: text.len(),
            width: max_w.ceil(),
            height: last_bottom.max(lh).ceil(),
        }
    }

    /// Shapes wrapped text with `Wrap::WordOrGlyph` + `Shaping::Advanced` and returns both total
    /// bounds and exact caret geometry (preserving trailing spaces and trailing `\n` lines).
    pub fn measure_multiline_cursor(
        &mut self,
        text: &str,
        style: TextStyle,
        max_width: f32,
        cursor_byte: usize,
    ) -> MultilineCursorLayout {
        let style = self.font_overrides.apply_to_style(style);
        let sz = style.effective_size();
        let lh = style.effective_line_height();
        let mw = max_width.max(24.0);
        let safe = clamp_char_boundary(text, cursor_byte);
        if text.is_empty() {
            return MultilineCursorLayout {
                width: 0.0,
                height: lh.ceil(),
                cursor_x: 0.0,
                cursor_y: 0.0,
                cursor_line_h: lh,
                line_count: 1,
            };
        }

        let ls = if style.letter_spacing.is_finite() {
            style.letter_spacing
        } else {
            0.0
        };
        let metrics = Metrics::new(sz, lh);
        self.rasterizer
            .shape_into_scratch(text, style, metrics, Some(mw), Wrap::WordOrGlyph);

        let lines_vec: Vec<&str> = text.split('\n').collect();
        let mut line_byte_offsets: Vec<usize> = Vec::with_capacity(lines_vec.len());
        let mut acc = 0usize;
        for l in &lines_vec {
            line_byte_offsets.push(acc);
            acc += l.len() + 1;
        }

        let mut max_w = 0.0f32;
        let mut total_h = 0.0f32;
        let mut line_count = 0usize;

        let mut cursor_x = 0.0f32;
        let mut cursor_y = 0.0f32;
        let mut cursor_line_h = lh;
        let mut found_cursor = false;

        let mut last_line_top = 0.0f32;
        let mut last_line_w = 0.0f32;
        let mut last_line_h = lh;

        // Deferred trailing-whitespace measurement (avoids nested scratch_buffer borrow).
        let mut pending_ws_cursor: Option<(f32, f32, f32, usize, usize)> = None;

        for run in self.rasterizer.scratch_buffer.layout_runs() {
            line_count += 1;
            let extra_ls = (run.glyphs.len().saturating_sub(1) as f32 * ls).max(-run.line_w);
            let line_w = (run.line_w + extra_ls).max(0.0);
            max_w = max_w.max(line_w);
            total_h = total_h.max(run.line_top + run.line_height);
            last_line_top = run.line_top;
            last_line_w = line_w;
            last_line_h = run.line_height;

            if found_cursor {
                continue;
            }
            let base = line_byte_offsets.get(run.line_i).copied().unwrap_or(0);
            if safe < base {
                cursor_x = 0.0;
                cursor_y = run.line_top;
                cursor_line_h = run.line_height;
                found_cursor = true;
                continue;
            }
            let rel = safe - base;
            let raw_line = lines_vec.get(run.line_i).copied().unwrap_or("");
            if rel > raw_line.len() {
                continue;
            }
            if run.glyphs.is_empty() {
                if rel == 0 {
                    cursor_x = 0.0;
                    cursor_y = run.line_top;
                    cursor_line_h = run.line_height;
                    found_cursor = true;
                } else if raw_line[..rel].chars().all(char::is_whitespace) {
                    pending_ws_cursor =
                        Some((0.0, run.line_top, run.line_height, base, base + rel));
                    found_cursor = true;
                }
                continue;
            }
            let first_start = run.glyphs[0].start;
            let last_end = run.glyphs.last().map(|g| g.end).unwrap_or(first_start);
            if rel >= first_start && rel <= last_end {
                let mut cx = 0.0f32;
                if rel == first_start {
                    cx = run.glyphs[0].x;
                } else {
                    for (gi, g) in run.glyphs.iter().enumerate() {
                        let shift = gi as f32 * ls;
                        if rel >= g.start && rel < g.end {
                            let span = (g.end - g.start).max(1) as f32;
                            cx = g.x + shift + g.w * ((rel - g.start) as f32 / span);
                            break;
                        } else if rel == g.end {
                            cx = g.x + shift + g.w;
                        }
                    }
                }
                cursor_x = cx.clamp(0.0, mw);
                cursor_y = run.line_top;
                cursor_line_h = run.line_height;
                found_cursor = true;
            } else if rel > last_end && rel <= raw_line.len() {
                let after = &raw_line[last_end..rel];
                if !after.is_empty() && after.chars().all(char::is_whitespace) {
                    pending_ws_cursor = Some((
                        line_w,
                        run.line_top,
                        run.line_height,
                        base + last_end,
                        base + rel,
                    ));
                    found_cursor = true;
                }
            }
        }

        // Apply deferred trailing-whitespace measurement now that scratch_buffer is free.
        if let Some((base_line_w, line_top, line_h, ws_start, ws_end)) = pending_ws_cursor
            && let Some(ws_slice) = text.get(ws_start..ws_end)
        {
            let sp_w = self.measure_prefix_width(ws_slice, style, ws_slice.len());
            cursor_x = (base_line_w + sp_w).min(mw);
            cursor_y = line_top;
            cursor_line_h = line_h;
        }

        // Trailing newline adds an empty visual line below the last run returned by cosmic-text.
        if text.ends_with('\n') {
            line_count += 1;
            let new_top = last_line_top + last_line_h;
            total_h = total_h.max(new_top + lh);
            if !found_cursor && safe == text.len() {
                cursor_x = 0.0;
                cursor_y = new_top;
                cursor_line_h = lh;
                found_cursor = true;
            }
        }
        if !found_cursor {
            cursor_x = last_line_w.clamp(0.0, mw);
            cursor_y = last_line_top;
            cursor_line_h = last_line_h;
        }
        if line_count == 0 {
            line_count = 1;
            total_h = lh;
        }

        MultilineCursorLayout {
            width: max_w.ceil(),
            height: total_h.max(lh).ceil(),
            cursor_x,
            cursor_y,
            cursor_line_h,
            line_count,
        }
    }

    /// Computes per-line bounding rectangles for byte ranges inside wrapped text using the exact
    /// same `Wrap::WordOrGlyph` + `Shaping::Advanced` layout as [`Self::draw_wrapped`].
    pub fn measure_wrapped_span_rects(
        &mut self,
        text: &str,
        style: TextStyle,
        max_width: f32,
        byte_spans: &[(usize, usize)],
    ) -> Vec<SpanRect> {
        if text.is_empty() || byte_spans.is_empty() {
            return Vec::new();
        }
        let style = self.font_overrides.apply_to_style(style);
        let sz = style.effective_size();
        let lh = style.effective_line_height();
        let mw = max_width.max(24.0);
        let ls = if style.letter_spacing.is_finite() {
            style.letter_spacing
        } else {
            0.0
        };
        let metrics = Metrics::new(sz, lh);
        self.rasterizer
            .shape_into_scratch(text, style, metrics, Some(mw), Wrap::WordOrGlyph);

        let mut line_byte_offsets: Vec<usize> = Vec::new();
        let mut acc = 0usize;
        for line in text.split('\n') {
            line_byte_offsets.push(acc);
            acc += line.len() + 1;
        }

        let mut out = Vec::new();
        for run in self.rasterizer.scratch_buffer.layout_runs() {
            let base = line_byte_offsets.get(run.line_i).copied().unwrap_or(0);
            for (span_index, &(s_start, s_end)) in byte_spans.iter().enumerate() {
                if s_end <= s_start {
                    continue;
                }
                let mut min_x = f32::INFINITY;
                let mut max_x = f32::NEG_INFINITY;
                for (gi, g) in run.glyphs.iter().enumerate() {
                    let g_start = base + g.start;
                    let g_end = base + g.end;
                    if g_end > s_start && g_start < s_end {
                        let shift = gi as f32 * ls;
                        min_x = min_x.min(g.x + shift);
                        max_x = max_x.max(g.x + shift + g.w);
                    }
                }
                if min_x.is_finite() && max_x > min_x {
                    out.push(SpanRect {
                        span_index,
                        rect: Rect::new(
                            min_x - 2.5,
                            run.line_top,
                            (max_x - min_x) + 5.0,
                            run.line_height,
                        ),
                    });
                }
            }
        }
        out
    }

    // -----------------------------------------------------------------------
    // Drawing (Zero-clone hot path + Fast clip-rect early culling)
    // -----------------------------------------------------------------------

    /// Draws single-line or word-wrapped (`Wrap::Word`) text at logical `(x, y)` into `list`,
    /// returning `(width, height)` in logical pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        list: &mut DrawList,
        atlas: &mut TextureAtlas,
        text: &str,
        x: f32,
        y: f32,
        max_width: Option<f32>,
        style: TextStyle,
    ) -> (f32, f32) {
        self.draw_internal(list, atlas, text, x, y, max_width, style, WrapKind::Word)
    }

    /// Draws wrapped text using `Wrap::WordOrGlyph` matching [`Self::measure_multiline_cursor`]
    /// and [`Self::build_multiline_hit_map`] verbatim.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_wrapped(
        &mut self,
        list: &mut DrawList,
        atlas: &mut TextureAtlas,
        text: &str,
        x: f32,
        y: f32,
        max_width: f32,
        style: TextStyle,
    ) -> (f32, f32) {
        let mw = max_width.max(24.0);
        self.draw_internal(
            list,
            atlas,
            text,
            x,
            y,
            Some(mw),
            style,
            WrapKind::WordOrGlyph,
        )
    }

    /// Truncates `text` with `ellipsis` to fit within `max_width` and draws it at `(x, y)`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_truncated(
        &mut self,
        list: &mut DrawList,
        atlas: &mut TextureAtlas,
        text: &str,
        x: f32,
        y: f32,
        max_width: f32,
        ellipsis: &str,
        style: TextStyle,
    ) -> (f32, f32) {
        let lh = style.effective_line_height();
        if text.is_empty() || max_width <= 0.0 {
            return (0.0, lh);
        }
        let clip = list.current_clip_rect();
        if is_provably_outside_clip(clip, x, y, Some(max_width), style, false) {
            self.caches.stats.culled_draws += 1;
            return (0.0, lh);
        }
        let truncated = self.truncate_to_width(text, style, max_width, ellipsis);
        let was_truncated = truncated != text;
        let ret = self.draw(list, atlas, &truncated, x, y, None, style);
        if self.capture_enabled && was_truncated
            && let Some(last) = self.captured_spans.last_mut()
        {
            last.truncated = true;
        }
        ret
    }

    /// Draws wrapped text (`Wrap::WordOrGlyph`) with per-span foreground color, rounded
    /// background pills, and optional per-span underlines.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_wrapped_with_highlights(
        &mut self,
        list: &mut DrawList,
        atlas: &mut TextureAtlas,
        text: &str,
        x: f32,
        y: f32,
        max_width: f32,
        style: TextStyle,
        highlights: &[TextHighlight],
    ) -> (f32, f32) {
        let style = self.font_overrides.apply_to_style(style);
        let sz = style.effective_size();
        let lh = style.effective_line_height();
        if text.is_empty() {
            return (0.0, lh);
        }
        if highlights.is_empty() {
            return self.draw_wrapped(list, atlas, text, x, y, max_width, style);
        }

        let mw = max_width.max(24.0);
        let clip = list.current_clip_rect();
        if is_provably_outside_clip(clip, x, y, Some(mw), style, text.contains('\n')) {
            self.caches.stats.culled_draws += 1;
            return self
                .caches
                .lookup_measure_dims(text, style, Some(mw), WrapKind::WordOrGlyph, self.sprites.epoch())
                .unwrap_or((0.0, lh));
        }

        let s = list.scale_factor;
        let snap_x = (x * s).round();
        let snap_y = (y * s).round();
        let phys_size = (sz * s).max(4.0);
        let phys_lh = (lh * s).max(phys_size);
        let ls = if style.letter_spacing.is_finite() {
            style.letter_spacing
        } else {
            0.0
        };
        let ls_px = ls * s;

        self.rasterizer.shape_into_scratch(
            text,
            style,
            Metrics::new(phys_size, phys_lh),
            Some(mw * s),
            Wrap::WordOrGlyph,
        );

        // Quick exact layout-bounds clip check BEFORE rasterizing or emitting anything!
        let (max_w, total_h, bbox) = compute_scratch_bounds(&self.rasterizer.scratch_buffer, s, ls_px, lh);
        if !bbox.translate(x, y).intersects(clip) {
            self.caches.stats.culled_draws += 1;
            return (max_w, total_h);
        }

        let mut line_byte_offsets: Vec<usize> = Vec::new();
        let mut acc = 0usize;
        for line in text.split('\n') {
            line_byte_offsets.push(acc);
            acc += line.len() + 1;
        }

        // Pass 1: Emit highlight background pills behind glyphs.
        let mut underline_bars: Vec<(Rect, Color)> = Vec::new();
        let ul_thickness = (sz * 0.065).clamp(1.0, 2.5);
        let ul_offset = (sz * 0.14).max(1.5);
        for run in self.rasterizer.scratch_buffer.layout_runs() {
            let base = line_byte_offsets.get(run.line_i).copied().unwrap_or(0);
            for hl in highlights {
                if hl.byte_end <= hl.byte_start {
                    continue;
                }
                if hl.background.is_none() && !hl.underline {
                    continue;
                }
                let mut min_x = f32::INFINITY;
                let mut max_x = f32::NEG_INFINITY;
                for (gi, g) in run.glyphs.iter().enumerate() {
                    let gs = base + g.start;
                    let ge = base + g.end;
                    if ge > hl.byte_start && gs < hl.byte_end {
                        let shift = gi as f32 * ls_px;
                        min_x = min_x.min((g.x + shift) / s);
                        max_x = max_x.max((g.x + shift + g.w) / s);
                    }
                }
                if min_x.is_finite() && max_x > min_x {
                    if let Some(bg) = hl.background {
                        list.round_rect(
                            Rect::new(
                                x + min_x - 2.0,
                                y + run.line_top / s,
                                (max_x - min_x) + 4.0,
                                run.line_height / s,
                            ),
                            hl.corner_radius,
                            bg,
                        );
                    }
                    if hl.underline {
                        let ul_col = hl.color.unwrap_or(style.color);
                        underline_bars.push((
                            Rect::new(
                                x + min_x,
                                y + run.line_y.round() / s + ul_offset,
                                max_x - min_x,
                                ul_thickness,
                            ),
                            ul_col,
                        ));
                    }
                }
            }
        }

        // Pass 2: Rasterize & emit glyphs with per-span foreground colors.
        let mut lines_meta = Vec::new();
        let mut local_glyph_hits = 0u64;
        let mut local_glyph_misses = 0u64;

        // Collect glyph placements first so we don't alias scratch_buffer while mutating font_system.
        struct HighlightGlyph {
            cache_key: CacheKey,
            glyph_key: GlyphKey,
            physical_x: i32,
            physical_y: i32,
            line_y_px: f32,
            color: Color,
        }
        let mut pending: Vec<HighlightGlyph> = Vec::with_capacity(text.len());
        let mut had_tofu = false;
        for run in self.rasterizer.scratch_buffer.layout_runs() {
            let base = line_byte_offsets.get(run.line_i).copied().unwrap_or(0);
            let line_y_px = run.line_y.round();
            let extra_ls = (run.glyphs.len().saturating_sub(1) as f32 * ls_px).max(-run.line_w);
            lines_meta.push(CachedLineMetrics {
                baseline_px: line_y_px,
                width_px: (run.line_w + extra_ls).max(0.0),
            });
            for (gi, glyph) in run.glyphs.iter().enumerate() {
                if glyph.glyph_id == 0 {
                    had_tofu = true;
                }
                let gs = base + glyph.start;
                let ge = base + glyph.end;
                let mut g_color = style.color;
                for hl in highlights {
                    if let Some(c) = hl.color
                        && hl.byte_end > hl.byte_start
                        && ge > hl.byte_start
                        && gs < hl.byte_end
                    {
                        g_color = c;
                    }
                }
                let shift = gi as f32 * ls_px;
                let physical = glyph.physical((shift, 0.0), 1.0);
                pending.push(HighlightGlyph {
                    cache_key: physical.cache_key,
                    glyph_key: GlyphKey::from_hash(&physical.cache_key),
                    physical_x: physical.x,
                    physical_y: physical.y,
                    line_y_px,
                    color: g_color,
                });
            }
        }

        for pg in pending {
            let Some(img) = self
                .rasterizer
                .swash_cache
                .get_image(&mut self.rasterizer.font_system, pg.cache_key)
            else {
                continue;
            };
            let w = img.placement.width;
            let h = img.placement.height;
            if w == 0 || h == 0 {
                continue;
            }
            let is_color = matches!(img.content, SwashContent::Color);
            let entry = match atlas.get_glyph_uv(pg.glyph_key) {
                Some(e) => {
                    local_glyph_hits += 1;
                    e
                }
                None => {
                    local_glyph_misses += 1;
                    match upload_swash_image(atlas, pg.glyph_key, img) {
                        Some(e) => e,
                        None => continue,
                    }
                }
            };
            let off_x_px = pg.physical_x + img.placement.left;
            let off_y_px = pg.physical_y as f32 + pg.line_y_px - img.placement.top as f32;
            list.push_tex_glyph_px(
                [snap_x + off_x_px as f32, snap_y + off_y_px, w as f32, h as f32],
                entry.uv_array(),
                pg.color,
                is_color,
            );
        }

        self.caches.stats.glyph_hits += local_glyph_hits;
        self.caches.stats.glyph_misses += local_glyph_misses;

        emit_decorations(list, &lines_meta, x, y, s, style);
        for (bar_rect, bar_col) in underline_bars {
            list.rect(bar_rect, bar_col);
        }
        if self.capture_enabled {
            self.record_captured_span(
                text,
                Rect::new(x, y, max_w, total_h),
                clip,
                style,
                had_tofu,
                true,
                false,
            );
        }
        (max_w, total_h)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_internal(
        &mut self,
        list: &mut DrawList,
        atlas: &mut TextureAtlas,
        text: &str,
        x: f32,
        y: f32,
        max_width: Option<f32>,
        style: TextStyle,
        wrap: WrapKind,
    ) -> (f32, f32) {
        let style = self.font_overrides.apply_to_style(style);
        let sz = style.effective_size();
        let lh = style.effective_line_height();
        if text.is_empty() {
            return (0.0, lh);
        }

        let clip = list.current_clip_rect();
        let sprites_epoch = self.sprites.epoch();

        // Tier 1 Fast Clip-Rect Early Culling: if the text anchor / max-width envelope is provably
        // outside the active clip rect, skip hashing, shaping, rasterization, and glyph emission!
        if is_provably_outside_clip(clip, x, y, max_width, style, text.contains('\n')) {
            self.caches.stats.culled_draws += 1;
            return self
                .caches
                .lookup_measure_dims(text, style, max_width, wrap, sprites_epoch)
                .unwrap_or((0.0, lh));
        }

        let _ = self.caches.next_gen();
        let s = list.scale_factor;
        let snap_x = (x * s).round();
        let snap_y = (y * s).round();
        let params = LayoutParams::from_style(style, max_width, s, wrap, sprites_epoch);
        let hash = params.hash_with_text(text);

        // Hot path: shaped_cache hit (ZERO clones even with emojis/sprites!).
        if let Some(hk) = self.caches.lookup_shaped_key(
            text,
            params,
            hash,
            style,
            max_width,
            s,
            wrap,
            sprites_epoch,
        ) {
            let (bounds, ret, had_tofu) = {
                let hit = &self.caches.shaped_cache[&hk];
                (hit.logical_bounds_at(x, y), (hit.max_w, hit.total_h), hit.had_tofu)
            };
            // Tier 2 Clip-Rect Early Culling against exact cached glyph envelope!
            if !bounds.intersects(clip) {
                self.caches.stats.culled_draws += 1;
                return ret;
            }
            self.caches.stats.shape_hits += 1;
            // Disjoint field borrows: `&self.caches.shaped_cache` vs `&mut self.rasterizer` & `&mut self.sprites`!
            let hit = &self.caches.shaped_cache[&hk];
            let (gh, gm) = emit_cached_run(
                hit,
                &mut self.rasterizer,
                &mut self.sprites,
                list,
                atlas,
                x,
                y,
                snap_x,
                snap_y,
                s,
                style,
            );
            self.caches.stats.glyph_hits += gh;
            self.caches.stats.glyph_misses += gm;
            if self.capture_enabled {
                self.record_captured_span(
                    text,
                    Rect::new(x, y, ret.0, ret.1),
                    clip,
                    style,
                    had_tofu,
                    max_width.is_some(),
                    false,
                );
            }
            return ret;
        }

        // Check measure_cache before shaping to cull multi-line offscreen runs without shaping.
        if let Some((cw, ch)) = self
            .caches
            .lookup_measure_dims(text, style, max_width, wrap, sprites_epoch)
        {
            let pad = clip_overhang_pad(style);
            let approx = Rect::new(x - pad, y - pad, cw + pad * 2.0, ch + pad * 2.0);
            if !approx.intersects(clip) {
                self.caches.stats.culled_draws += 1;
                return (cw, ch);
            }
        }

        // Cold path: shape into reusable scratch_buffer (Upgrade 1).
        self.caches.stats.shape_misses += 1;

        let phys_size = (sz * s).max(4.0);
        let phys_lh = (lh * s).max(phys_size);
        let ls = if style.letter_spacing.is_finite() {
            style.letter_spacing
        } else {
            0.0
        };
        let ls_px = ls * s;

        let prepared = self.sprites.prepare_for_shaping(text);
        self.rasterizer.shape_into_scratch(
            prepared.as_str(),
            style,
            Metrics::new(phys_size, phys_lh),
            max_width.map(|w| w * s),
            wrap.to_cosmic(),
        );

        // Compute layout bounds BEFORE rasterizing any glyph so offscreen wrapped text never
        // touches swash or TextureAtlas!
        let (layout_max_w, layout_total_h, layout_bbox) =
            compute_scratch_bounds(&self.rasterizer.scratch_buffer, s, ls_px, lh);
        if !layout_bbox.translate(x, y).intersects(clip) {
            let mut last_line_w = 0.0f32;
            let mut lines = 0usize;
            for run in self.rasterizer.scratch_buffer.layout_runs() {
                let extra_ls = (run.glyphs.len().saturating_sub(1) as f32 * ls_px).max(-run.line_w);
                last_line_w = ((run.line_w + extra_ls).max(0.0) / s).ceil();
                lines += 1;
            }
            let single_line = lines <= 1
                && !text.contains('\n')
                && max_width.is_none_or(|mw| layout_max_w <= mw);
            self.caches.insert_measure(
                text,
                style,
                max_width,
                wrap,
                sprites_epoch,
                layout_max_w.ceil(),
                layout_total_h.ceil(),
                last_line_w,
                lines.max(1),
                single_line,
            );
            self.caches.stats.culled_draws += 1;
            return (layout_max_w, layout_total_h);
        }

        // Pre-populate inline sprite slots from PreparedText (if any).
        let mut sprite_slots: Vec<CachedSpriteSlot> = prepared
            .prepared()
            .map(|p| {
                p.slots
                    .iter()
                    .map(|sl| CachedSpriteSlot {
                        request_id: sl.id.clone(),
                        atlas_key: sl.atlas_key.clone(),
                        is_external: true,
                    })
                    .collect()
            })
            .unwrap_or_default();

        // Collect shaped glyph descriptors from scratch_buffer before mutating font_system/swash.
        struct ShapedGlyphItem {
            cache_key: CacheKey,
            glyph_key: GlyphKey,
            physical_x: i32,
            physical_y: i32,
            glyph_w_px: f32,
            line_top_px: f32,
            line_height_px: f32,
            line_y_px: f32,
            sprite: CachedSpriteRef,
        }

        let mut items: Vec<ShapedGlyphItem> = Vec::with_capacity(prepared.as_str().len());
        let mut cached_lines: Vec<CachedLineMetrics> = Vec::new();
        let mut emitted_custom_slots: Vec<u16> = Vec::new();
        let mut std_emoji_slot_map: HashMap<String, u16> = HashMap::new();
        let mut max_w = 0.0f32;
        let mut total_h = 0.0f32;
        let mut last_line_w = 0.0f32;
        let mut lines = 0usize;
        let mut had_tofu = false;

        for run in self.rasterizer.scratch_buffer.layout_runs() {
            lines += 1;
            let extra_ls = (run.glyphs.len().saturating_sub(1) as f32 * ls_px).max(-run.line_w);
            let line_w_px = (run.line_w + extra_ls).max(0.0);
            max_w = max_w.max(line_w_px / s);
            last_line_w = (line_w_px / s).ceil();
            total_h = total_h.max((run.line_top + run.line_height) / s);
            let line_y_px = run.line_y.round();
            cached_lines.push(CachedLineMetrics {
                baseline_px: line_y_px,
                width_px: line_w_px,
            });

            for (gi, glyph) in run.glyphs.iter().enumerate() {
                let shift = gi as f32 * ls_px;
                // Shape at integer origin (0, 0) so offsets shift cleanly onto any integer (snap_x, snap_y).
                let physical = glyph.physical((shift, 0.0), 1.0);
                let sprite = if let Some(prep) = prepared.prepared()
                    && let Some(slot_idx) = prep.find_slot(run.line_i, glyph.start, glyph.end)
                    && let Ok(slot_u16) = u16::try_from(slot_idx)
                {
                    let is_primary = !emitted_custom_slots.contains(&slot_u16);
                    if is_primary {
                        emitted_custom_slots.push(slot_u16);
                    }
                    CachedSpriteRef::Slot {
                        slot: slot_u16,
                        is_primary,
                    }
                } else if self.sprites.emoji_sprites_enabled
                    && let Some(slice) = run.text.get(glyph.start..glyph.end)
                    && !slice.is_ascii()
                    && let Some(asset) = self.sprites.lookup_emoji(slice)
                {
                    let req_id = asset.request_id().to_string();
                    let slot_u16 = if let Some(&existing) = std_emoji_slot_map.get(&req_id) {
                        existing
                    } else if let Ok(idx) = u16::try_from(sprite_slots.len()) {
                        sprite_slots.push(CachedSpriteSlot {
                            request_id: req_id.clone(),
                            atlas_key: asset.atlas_key().to_string(),
                            is_external: asset.is_external(),
                        });
                        std_emoji_slot_map.insert(req_id, idx);
                        idx
                    } else {
                        u16::MAX
                    };
                    if slot_u16 != u16::MAX {
                        CachedSpriteRef::Slot {
                            slot: slot_u16,
                            is_primary: true,
                        }
                    } else {
                        CachedSpriteRef::None
                    }
                } else {
                    CachedSpriteRef::None
                };

                if glyph.glyph_id == 0 && sprite == CachedSpriteRef::None {
                    had_tofu = true;
                }

                items.push(ShapedGlyphItem {
                    cache_key: physical.cache_key,
                    glyph_key: GlyphKey::from_hash(&physical.cache_key),
                    physical_x: physical.x,
                    physical_y: physical.y,
                    glyph_w_px: glyph.w,
                    line_top_px: run.line_top,
                    line_height_px: run.line_height,
                    line_y_px,
                    sprite,
                });
            }
        }

        // Rasterize, upload, emit, and build CachedShapedRun!
        let mut cached_glyphs: Vec<CachedGlyph> = Vec::with_capacity(items.len());
        let mut any_atlas_miss = false;
        let mut local_glyph_hits = 0u64;
        let mut local_glyph_misses = 0u64;
        let mut bounds_min_x = 0.0f32;
        let mut bounds_min_y = 0.0f32;
        let mut bounds_max_x = max_w;
        let mut bounds_max_y = total_h.max(lh);

        for item in items {
            let swash_opt = self
                .rasterizer
                .swash_cache
                .get_image(&mut self.rasterizer.font_system, item.cache_key);

            let (off_x_px, off_y_px, w, h, is_color, has_bitmap, entry_opt) =
                if let Some(img) = swash_opt
                    && img.placement.width > 0
                    && img.placement.height > 0
                {
                    let w = img.placement.width;
                    let h = img.placement.height;
                    let is_color = matches!(img.content, SwashContent::Color);
                    let entry = match atlas.get_glyph_uv(item.glyph_key) {
                        Some(e) => {
                            local_glyph_hits += 1;
                            Some(e)
                        }
                        None => {
                            local_glyph_misses += 1;
                            match upload_swash_image(atlas, item.glyph_key, img) {
                                Some(e) => Some(e),
                                None => {
                                    any_atlas_miss = true;
                                    None
                                }
                            }
                        }
                    };
                    let off_x_px = item.physical_x + img.placement.left;
                    let off_y_px = item.physical_y as f32 + item.line_y_px - img.placement.top as f32;
                    (off_x_px, off_y_px, w, h, is_color, true, entry)
                } else if item.sprite != CachedSpriteRef::None {
                    // Synthesize a clean square slot for inline sprites even when the fallback
                    // glyph has no bitmap in a Latin-only bundled font.
                    let side = item.glyph_w_px.max(phys_size).round().max(1.0) as u32;
                    let off_x_px = item.physical_x;
                    let off_y_px = item.physical_y as f32
                        + item.line_top_px
                        + (item.line_height_px - side as f32) * 0.5;
                    (off_x_px, off_y_px, side, side, false, false, None)
                } else {
                    continue;
                };

            let gx = off_x_px as f32 / s;
            let gy = off_y_px / s;
            let gw = w as f32 / s;
            let gh = h as f32 / s;
            bounds_min_x = bounds_min_x.min(gx);
            bounds_min_y = bounds_min_y.min(gy);
            bounds_max_x = bounds_max_x.max(gx + gw);
            bounds_max_y = bounds_max_y.max(gy + gh);
            if item.sprite != CachedSpriteRef::None {
                let side = gw.max(gh).max(1.0);
                let sx = gx + (gw - side) * 0.5;
                let sy = gy + (gh - side) * 0.5;
                bounds_min_x = bounds_min_x.min(sx);
                bounds_min_y = bounds_min_y.min(sy);
                bounds_max_x = bounds_max_x.max(sx + side);
                bounds_max_y = bounds_max_y.max(sy + side);
            }

            let drawn_as_sprite = if item.sprite != CachedSpriteRef::None {
                let rect = Rect::new(
                    (snap_x + off_x_px as f32) / s,
                    (snap_y + off_y_px) / s,
                    gw,
                    gh,
                );
                !matches!(
                    emit_sprite_if_ready(
                        &mut self.sprites,
                        list,
                        atlas,
                        rect,
                        style.color.a,
                        item.sprite,
                        &sprite_slots,
                    ),
                    SpriteEmitResult::FallbackToGlyph
                )
            } else {
                false
            };

            if !drawn_as_sprite && let Some(entry) = entry_opt {
                list.push_tex_glyph_px(
                    [snap_x + off_x_px as f32, snap_y + off_y_px, w as f32, h as f32],
                    entry.uv_array(),
                    style.color,
                    is_color,
                );
            }

            if !has_bitmap || entry_opt.is_some() {
                cached_glyphs.push(CachedGlyph {
                    cache_key: item.cache_key,
                    glyph_key: item.glyph_key,
                    off_x_px,
                    off_y_px,
                    w,
                    h,
                    is_color,
                    has_bitmap,
                    sprite: item.sprite,
                });
            }
        }

        emit_decorations(list, &cached_lines, x, y, s, style);

        self.caches.stats.glyph_hits += local_glyph_hits;
        self.caches.stats.glyph_misses += local_glyph_misses;

        let ret = (max_w, total_h.max(lh));
        let single_line =
            lines <= 1 && !text.contains('\n') && max_width.is_none_or(|mw| ret.0 <= mw);

        // Skip caching in shaped_cache if atlas overflow prevented uploading any glyph!
        if !any_atlas_miss {
            if self.caches.shaped_cache.len() >= CACHE_CAP {
                let evicted = evict_half(&mut self.caches.shaped_cache, |v| v.last_used_gen);
                self.caches.stats.evictions =
                    self.caches.stats.evictions.saturating_add(evicted as u64);
            }
            if single_line && max_width.is_some() {
                let up = LayoutParams::from_style(style, None, s, wrap, sprites_epoch);
                let uh = up.hash_with_text(text);
                if !self.caches.shaped_cache.contains_key(&uh) {
                    self.caches.shaped_cache.insert(
                        uh,
                        CachedShapedRun {
                            text: text.to_string(),
                            params: up,
                            max_w: ret.0,
                            total_h: ret.1,
                            bounds_min_x,
                            bounds_min_y,
                            bounds_max_x,
                            bounds_max_y,
                            glyphs: cached_glyphs.clone(),
                            sprite_slots: sprite_slots.clone(),
                            lines: cached_lines.clone(),
                            single_line: true,
                            had_tofu,
                            last_used_gen: self.caches.cache_gen,
                        },
                    );
                }
            }
            if !self.caches.shaped_cache.contains_key(&hash) {
                self.caches.shaped_cache.insert(
                    hash,
                    CachedShapedRun {
                        text: text.to_string(),
                        params,
                        max_w: ret.0,
                        total_h: ret.1,
                        bounds_min_x,
                        bounds_min_y,
                        bounds_max_x,
                        bounds_max_y,
                        glyphs: cached_glyphs,
                        sprite_slots,
                        lines: cached_lines,
                        single_line,
                        had_tofu,
                        last_used_gen: self.caches.cache_gen,
                    },
                );
            }
        }

        // Populate measure_cache so subsequent measure() calls hit directly.
        self.caches.insert_measure(
            text,
            style,
            max_width,
            wrap,
            sprites_epoch,
            ret.0.ceil(),
            ret.1.ceil(),
            last_line_w,
            lines.max(1),
            single_line,
        );

        if self.capture_enabled {
            self.record_captured_span(
                text,
                Rect::new(x, y, ret.0, ret.1),
                clip,
                style,
                had_tofu,
                max_width.is_some(),
                false,
            );
        }

        ret
    }
}

fn font_family_name(family: crate::font_config::FontFamily) -> String {
    match family {
        crate::font_config::FontFamily::Sans => String::from("sans"),
        crate::font_config::FontFamily::Display => String::from("display"),
        crate::font_config::FontFamily::Serif => String::from("serif"),
        crate::font_config::FontFamily::SerifItalic => String::from("serif-italic"),
        crate::font_config::FontFamily::Mono => String::from("mono"),
        crate::font_config::FontFamily::Hand => String::from("hand"),
        crate::font_config::FontFamily::Custom(name) => name.to_string(),
    }
}

#[inline]
fn clamp_char_boundary(text: &str, byte_idx: usize) -> usize {
    let mut safe = byte_idx.min(text.len());
    while safe > 0 && !text.is_char_boundary(safe) {
        safe -= 1;
    }
    safe
}

#[inline]
fn clip_overhang_pad(style: TextStyle) -> f32 {
    let sz = style.effective_size();
    if style.italic {
        (sz * 0.4).min(8.0)
    } else {
        (sz * 0.25).min(4.0)
    }
}

/// Fast O(1) geometric pre-check deciding whether text anchored at `(x, y)` is provably completely
/// outside `clip` without hashing or shaping.
#[inline]
fn is_provably_outside_clip(
    clip: Rect,
    x: f32,
    y: f32,
    max_width: Option<f32>,
    style: TextStyle,
    has_newlines: bool,
) -> bool {
    if clip.is_empty() {
        return true;
    }
    let pad = clip_overhang_pad(style);
    // Clip lies completely to the left of text start or completely above text top.
    if clip.max_x() <= x - pad || clip.max_y() <= y - pad {
        return true;
    }
    // Bounded width lies completely to the left of clip.
    if let Some(mw) = max_width
        && x + mw + pad <= clip.x
    {
        return true;
    }
    // Single-line unwrapped text lies completely above clip.
    max_width.is_none()
        && !has_newlines
        && y + style.effective_line_height() + pad <= clip.y
}

/// Computes exact logical `(max_w, total_h, bounding_rect)` from a shaped scratch buffer without
/// calling `swash` or mutating `TextureAtlas`.
fn compute_scratch_bounds(buf: &Buffer, scale: f32, ls_px: f32, fallback_lh: f32) -> (f32, f32, Rect) {
    let mut max_w = 0.0f32;
    let mut total_h = 0.0f32;
    let mut min_x = 0.0f32;
    let mut min_y = 0.0f32;
    let mut max_x = 0.0f32;
    let mut max_y = 0.0f32;

    for run in buf.layout_runs() {
        let extra_ls = (run.glyphs.len().saturating_sub(1) as f32 * ls_px).max(-run.line_w);
        let lw = (run.line_w + extra_ls).max(0.0) / scale;
        let top = run.line_top / scale;
        let bot = (run.line_top + run.line_height) / scale;
        max_w = max_w.max(lw);
        total_h = total_h.max(bot);
        min_y = min_y.min(top);
        max_y = max_y.max(bot);
        max_x = max_x.max(lw);
        for (gi, g) in run.glyphs.iter().enumerate() {
            let shift = gi as f32 * ls_px;
            min_x = min_x.min((g.x + shift) / scale);
            max_x = max_x.max((g.x + shift + g.w) / scale);
        }
    }
    let h = total_h.max(fallback_lh);
    max_y = max_y.max(h);
    (
        max_w,
        h,
        Rect::new(min_x, min_y, (max_x - min_x).max(0.0), (max_y - min_y).max(0.0)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font_config::{
        ANDROID_TARGETED_FONT_PATHS, FontFamily, FontSlot, IOS_TARGETED_FONT_PATHS,
    };
    use crate::sprites::{
        DEFAULT_PUA_SENTINEL_END, DEFAULT_PUA_SENTINEL_START, SentinelConfig, SpriteKey,
        TextSegment, normalize_emoji_key, segment_text,
    };

    /// Loads a real Regular-only system TTF byte buffer for deterministic `bundled_only` tests
    /// without committing any font files or referencing any application-specific fonts.
    fn load_regular_test_font() -> Vec<u8> {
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
            if let Ok(bytes) = std::fs::read(path)
                && !bytes.is_empty()
            {
                return bytes;
            }
        }
        // Fallback: ask fontdb for any system regular font file on disk.
        let mut db = cosmic_text::fontdb::Database::new();
        db.load_system_fonts();
        for face in db.faces() {
            if face.style == cosmic_text::Style::Normal
                && face.weight == cosmic_text::Weight::NORMAL
                && let cosmic_text::fontdb::Source::File(ref p) = face.source
                && let Ok(bytes) = std::fs::read(p)
                && !bytes.is_empty()
            {
                return bytes;
            }
        }
        panic!("no system TrueType font found on test machine");
    }

    fn load_mono_test_font() -> Option<Vec<u8>> {
        let candidates = [
            "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
            "/usr/share/fonts/Adwaita/AdwaitaMono-Regular.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        ];
        for path in candidates {
            if let Ok(bytes) = std::fs::read(path)
                && !bytes.is_empty()
            {
                return Some(bytes);
            }
        }
        None
    }

    fn test_engine_bundled() -> TextEngine {
        let regular = load_regular_test_font();
        let mut cfg = FontConfig::bundled_only().with_slot_bytes(FontSlot::Sans, regular);
        if let Some(mono) = load_mono_test_font() {
            cfg = cfg.with_slot_bytes(FontSlot::Mono, mono);
        }
        TextEngine::new_bundled_only(cfg)
    }

    #[test]
    fn font_config_bundled_only_and_family_capabilities_snapping() {
        let regular_bytes = load_regular_test_font();
        let cfg = FontConfig::bundled_only()
            .with_face(
                FontFaceBytes::from_vec(regular_bytes)
                    .with_slot(FontSlot::Sans)
                    .with_alias("AppUI"),
            );

        let mut engine = TextEngine::new_bundled_only(cfg);
        assert!(!engine.registry().system_fonts_loaded());
        assert_eq!(engine.registry().bundled_face_count(), 1);
        assert_eq!(engine.font_system().db().faces().count(), 1);

        let sans_name = engine
            .registry()
            .sans_family()
            .expect("bundled sans family must resolve")
            .to_string();
        assert_eq!(
            engine.registry().slot_family(&FontSlot::Custom("AppUI".into())),
            Some(sans_name.as_str())
        );

        let caps = engine
            .registry()
            .capabilities_for(&sans_name)
            .expect("capabilities recorded");
        assert_eq!(caps.normal_weights, vec![400]);
        assert!(caps.italic_weights.is_empty());

        // Requesting Bold (700) on a Regular-only family must snap to 400 (never drop family).
        let bold_attrs = engine.registry().resolve_attrs(FontFamily::Sans, 700, false);
        assert_eq!(bold_attrs.family, Family::Name(&sans_name));
        assert_eq!(bold_attrs.weight, cosmic_text::Weight(400));
        assert_eq!(bold_attrs.style, cosmic_text::Style::Normal);
        assert!(!bold_attrs.cache_key_flags.contains(cosmic_text::CacheKeyFlags::FAKE_ITALIC));

        // Requesting Italic or Bold+Italic on a Regular-only family must snap to Normal + FAKE_ITALIC!
        let italic_attrs = engine.registry().resolve_attrs(FontFamily::Sans, 700, true);
        assert_eq!(italic_attrs.family, Family::Name(&sans_name));
        assert_eq!(italic_attrs.weight, cosmic_text::Weight(400));
        assert_eq!(italic_attrs.style, cosmic_text::Style::Normal);
        assert!(italic_attrs.cache_key_flags.contains(cosmic_text::CacheKeyFlags::FAKE_ITALIC));

        // Verify italic renders distinct slanted glyph pixels compared to upright via FAKE_ITALIC.
        let mut atlas_up = TextureAtlas::new(512, 512);
        let mut atlas_it = TextureAtlas::new(512, 512);
        let mut list_up = DrawList::new(300.0, 80.0, 1.0);
        let mut list_it = DrawList::new(300.0, 80.0, 1.0);
        engine.draw(
            &mut list_up,
            &mut atlas_up,
            "Vellum",
            10.0,
            10.0,
            None,
            TextStyle::sans(18.0, Color::WHITE),
        );
        engine.draw(
            &mut list_it,
            &mut atlas_it,
            "Vellum",
            10.0,
            10.0,
            None,
            TextStyle::sans_bold_italic(18.0, Color::WHITE),
        );
        assert!(!list_up.is_empty());
        assert!(!list_it.is_empty());
        assert_ne!(
            atlas_up.pixels, atlas_it.pixels,
            "FAKE_ITALIC must produce distinct slanted glyph pixels without leaving the family"
        );

        // Verify mobile targeted font fallback lists are preserved.
        assert!(ANDROID_TARGETED_FONT_PATHS.contains(&"/system/fonts/Roboto-Regular.ttf"));
        assert!(IOS_TARGETED_FONT_PATHS.contains(&"/System/Library/Fonts/Core/SFUI.ttf"));

        // Verify unset slots fall back cleanly to generic families without panicking.
        let empty_engine = TextEngine::new_bundled_only(FontConfig::bundled_only());
        assert_eq!(empty_engine.registry().sans_family(), None);
        assert_eq!(
            empty_engine.registry().resolve_attrs(FontFamily::Sans, 400, false).family,
            Family::SansSerif
        );
        assert_eq!(
            empty_engine.registry().resolve_attrs(FontFamily::Mono, 400, false).family,
            Family::Monospace
        );
        assert_eq!(
            empty_engine.registry().resolve_attrs(FontFamily::Hand, 400, false).family,
            Family::Cursive
        );
    }

    #[test]
    fn inline_sprite_segmentation_and_missing_request_dedup() {
        // 1. Default `:shortcode:` segmentation preserves timestamps and colons in prose.
        let cfg = SentinelConfig::colon_shortcodes();
        let segs: Vec<TextSegment<'_>> =
            segment_text("Meet at 12:30:45 note: hello :rocket: and :star_1:!", &cfg).collect();
        assert_eq!(segs.len(), 5, "unexpected segments: {segs:?}");
        assert_eq!(segs[0], TextSegment::Text("Meet at 12:30:45 note: hello "));
        assert!(matches!(
            &segs[1],
            TextSegment::Sprite { id, atlas_key, .. }
            if id.as_ref() == "rocket" && atlas_key.as_ref() == "rocket"
        ));
        assert_eq!(segs[2], TextSegment::Text(" and "));
        assert!(matches!(
            &segs[3],
            TextSegment::Sprite { id, .. } if id.as_ref() == "star_1"
        ));
        assert_eq!(segs[4], TextSegment::Text("!"));

        // Plain text produces a single borrowed segment directly pointing into input.
        let plain = "plain text without sprites";
        let plain_segs: Vec<TextSegment<'_>> = segment_text(plain, &cfg).collect();
        assert_eq!(plain_segs, vec![TextSegment::Text(plain)]);
        if let TextSegment::Text(slice) = plain_segs[0] {
            assert_eq!(slice.as_ptr(), plain.as_ptr());
        }

        // 2. Unicode PUA sentinel config preserves `<pack>/<item>:<fallback>` framing
        //    and leaves malformed segments verbatim.
        let pua = SentinelConfig::unicode_pua();
        let pua_input = format!(
            "hi {s}pack_a/item_1:✨{e} {s}bad/../id:🔥{e} {s}p2/i2:{e}",
            s = DEFAULT_PUA_SENTINEL_START,
            e = DEFAULT_PUA_SENTINEL_END
        );
        let pua_segs: Vec<TextSegment<'_>> = segment_text(&pua_input, &pua).collect();
        let sprite_ids: Vec<&str> = pua_segs
            .iter()
            .filter_map(|seg| match seg {
                TextSegment::Sprite { id, .. } => Some(id.as_ref()),
                _ => None,
            })
            .collect();
        assert_eq!(sprite_ids, vec!["pack_a/item_1", "p2/i2"]);
        assert!(
            pua_segs
                .iter()
                .any(|seg| matches!(seg, TextSegment::Text(t) if t.contains("bad/../id:🔥")))
        );

        // 3. Custom delimiters + custom parser closure + VS16 emoji lookup + missing request dedup!
        let mut state = InlineSpriteState::with_sentinel_config(SentinelConfig::custom(
            "[[",
            "]]",
            |payload| {
                let name = payload.strip_prefix("icon:")?;
                Some(SpriteKey::new(name).with_atlas_key(format!("ic:{name}")).with_fallback("*"))
            },
        ));
        state.set_emoji_catalog(&["❤".to_string(), "👍🏽".to_string()], "em:");
        assert_eq!(normalize_emoji_key("❤️").as_ref(), "❤");
        assert!(state.lookup_emoji("❤️").is_some());
        assert!(state.lookup_emoji("👍🏽").is_some());

        // Deduplicated missing requests: repeated calls within frame AND across frames before
        // upload must NOT re-emit the same missing ID every frame!
        state.request_missing("badge_gold");
        state.request_missing("badge_gold");
        state.request_missing("badge_silver");
        assert_eq!(
            state.take_missing_requests(),
            vec!["badge_gold".to_string(), "badge_silver".to_string()]
        );

        // Frame 2: still missing -> deduplicated (not re-requested every frame!).
        state.request_missing("badge_gold");
        state.request_missing("badge_silver");
        assert!(state.take_missing_requests().is_empty());

        // Explicit retry via forget_missing_request allows re-requesting once.
        state.forget_missing_request("badge_gold");
        state.request_missing("badge_gold");
        assert_eq!(state.take_missing_requests(), vec!["badge_gold".to_string()]);
    }

    #[test]
    fn zero_clone_hot_path_with_text_and_inline_sprites() {
        let mut engine = test_engine_bundled();
        engine.sprites_mut().set_sentinel_config(SentinelConfig::custom(
            ":",
            ":",
            |code| {
                if code == "gem" || code == "spark" {
                    Some(
                        SpriteKey::new(code)
                            .with_atlas_key(format!("sp:{code}"))
                            .with_fallback("O"),
                    )
                } else {
                    None
                }
            },
        ));
        engine.sprites_mut().register_sprite(
            "gem",
            SpriteAsset::external("gem", "sp:gem"),
        );
        engine.sprites_mut().register_sprite(
            "spark",
            SpriteAsset::atlas_named("spark", "sp:spark"),
        );

        let mut atlas = TextureAtlas::new(1024, 1024);
        atlas
            .upsert_external_rgba("sp:gem", 24, 24, vec![255u8; 24 * 24 * 4])
            .unwrap();
        atlas
            .insert_named_rgba("sp:spark", 24, 24, &vec![220u8; 24 * 24 * 4])
            .unwrap();

        let style = TextStyle::sans(16.0, Color::WHITE);
        let sample = "Hello :gem: Vellum :spark:!";

        // First draw: cold shaping miss populates shaped_cache and atlas.
        let mut list1 = DrawList::new(600.0, 120.0, 2.0);
        let size1 = engine.draw(&mut list1, &mut atlas, sample, 12.0, 20.0, None, style);
        let stats1 = engine.take_cache_stats();
        assert_eq!(stats1.shape_misses, 1);
        assert_eq!(stats1.shape_hits, 0);
        assert!(
            list1
                .ops
                .iter()
                .any(|op| op.kind == vellum_render::DrawOpKind::ExternalTex),
            "expected external sprite quad for :gem:"
        );
        assert!(
            list1.tex_cmds.len() >= 10,
            "expected glyphs + inline sprites emitted"
        );

        // Record slice backing pointers of the cached run to prove structural zero-clone reuse.
        let (glyph_ptr_before, slot_ptr_before) = {
            let entry = engine
                .caches
                .shaped_cache
                .values()
                .find(|r| r.text == sample)
                .expect("cached run present");
            assert_eq!(entry.sprite_slots.len(), 2);
            (entry.glyphs.as_ptr(), entry.sprite_slots.as_ptr())
        };

        // Second draw: hot shaped_cache hit with BOTH text AND inline sprites!
        let mut list2 = DrawList::new(600.0, 120.0, 2.0);
        let size2 = engine.draw(&mut list2, &mut atlas, sample, 12.0, 20.0, None, style);
        let stats2 = engine.take_cache_stats();

        assert_eq!(size1, size2);
        assert_eq!(stats2.shape_hits, 1, "2nd draw must hit shaped_cache");
        assert_eq!(stats2.shape_misses, 0, "2nd draw must have 0 shape misses");
        assert_eq!(
            stats2.glyph_misses, 0,
            "2nd draw must have 0 glyph rasterization misses"
        );
        assert!(stats2.glyph_hits > 0, "2nd draw must hit glyph atlas");
        assert_eq!(
            engine.hot_path_clone_count(),
            0,
            "hot path with sprites must perform ZERO glyph/slot Vec clones"
        );
        assert_eq!(
            list1.ops, list2.ops,
            "cached draw must emit identical DrawList ops"
        );
        assert_eq!(
            list1.tex_cmds.len(),
            list2.tex_cmds.len(),
            "cached draw must emit identical TexInstance count"
        );
        for (a, b) in list1.tex_cmds.iter().zip(list2.tex_cmds.iter()) {
            assert_eq!(a.rect, b.rect);
            assert_eq!(a.uv, b.uv);
            assert_eq!(a.tint, b.tint);
            assert_eq!(a.params, b.params);
        }

        let (glyph_ptr_after, slot_ptr_after) = {
            let entry = engine
                .caches
                .shaped_cache
                .values()
                .find(|r| r.text == sample)
                .expect("cached run still present");
            (entry.glyphs.as_ptr(), entry.sprite_slots.as_ptr())
        };
        assert_eq!(glyph_ptr_before, glyph_ptr_after);
        assert_eq!(slot_ptr_before, slot_ptr_after);

        // Even after atlas.clear(), cache hit re-rasterizes glyphs with ZERO Vec clones!
        atlas.clear();
        let mut list3 = DrawList::new(600.0, 120.0, 2.0);
        let size3 = engine.draw(&mut list3, &mut atlas, sample, 12.0, 20.0, None, style);
        assert_eq!(size1, size3);
        assert_eq!(engine.hot_path_clone_count(), 0);
        assert!(!list3.is_empty());
    }

    #[test]
    fn fast_clip_rect_early_culling_skips_offscreen_text() {
        let mut engine = test_engine_bundled();
        let mut atlas = TextureAtlas::new(512, 512);
        let style = TextStyle::sans(16.0, Color::WHITE);

        // Push a clip rect covering (0, 0, 100, 60) and draw offscreen at (300, 200).
        let mut list = DrawList::new(600.0, 400.0, 1.0);
        list.push_clip(Rect::new(0.0, 0.0, 100.0, 60.0));
        engine.draw(&mut list, &mut atlas, "Offscreen headline", 300.0, 200.0, None, style);

        assert!(
            list.is_empty(),
            "offscreen text must emit zero draw commands"
        );
        let stats_off = engine.take_cache_stats();
        assert_eq!(stats_off.culled_draws, 1, "expected culled_draws == 1");
        assert_eq!(
            stats_off.glyph_misses, 0,
            "culled draw must not rasterize any glyphs"
        );

        // Also verify culling when cached text is scrolled above the clip rect!
        list.pop_clip();
        list.push_clip(Rect::new(0.0, 0.0, 400.0, 200.0));
        engine.draw(
            &mut list,
            &mut atlas,
            "Visible inside clip",
            10.0,
            20.0,
            Some(300.0),
            style,
        );
        assert!(
            !list.is_empty(),
            "visible text inside clip must emit glyphs"
        );
        let stats_vis = engine.take_cache_stats();
        assert_eq!(stats_vis.culled_draws, 0);

        // Now push a clip rect strictly BELOW the cached text and draw again at y = 20.0.
        let mut list_scrolled = DrawList::new(600.0, 400.0, 1.0);
        list_scrolled.push_clip(Rect::new(0.0, 250.0, 400.0, 100.0));
        engine.draw(
            &mut list_scrolled,
            &mut atlas,
            "Visible inside clip",
            10.0,
            20.0,
            Some(300.0),
            style,
        );
        assert!(
            list_scrolled.is_empty(),
            "cached text scrolled above clip rect must be culled cleanly"
        );
        let stats_scrolled = engine.take_cache_stats();
        assert_eq!(stats_scrolled.culled_draws, 1);
    }

    #[test]
    fn scratch_buffer_reuse_across_cache_misses() {
        let mut engine = test_engine_bundled();
        let mut atlas = TextureAtlas::new(1024, 1024);
        let mut list = DrawList::new(800.0, 400.0, 1.0);
        let style = TextStyle::sans(14.0, Color::WHITE);

        assert_eq!(engine.scratch_buffer_allocations(), 1);
        assert_eq!(engine.scratch_buffer_reuses(), 0);

        // Trigger 25 distinct shaping cache misses across draw + measure + hit-maps.
        for i in 0..15 {
            let s = format!("Unique cache miss line #{i} with words");
            engine.draw(&mut list, &mut atlas, &s, 10.0, 10.0 + i as f32 * 20.0, Some(220.0), style);
        }
        for i in 0..10 {
            let s = format!("Distinct measure miss #{i}");
            let _ = engine.measure(&s, style, Some(180.0));
        }

        let stats = engine.take_cache_stats();
        assert_eq!(stats.shape_misses, 25);
        assert_eq!(
            engine.scratch_buffer_allocations(),
            1,
            "scratch cosmic_text::Buffer must only ever be allocated once"
        );
        assert_eq!(
            engine.scratch_buffer_reuses(),
            25,
            "every shaping miss must reuse the single scratch Buffer"
        );
    }

    #[test]
    fn visual_line_hit_test_and_multiline_cursor_trailing_spaces_and_newlines() {
        let mut engine = test_engine_bundled();
        let style = TextStyle::sans(15.0, Color::WHITE);

        // 1. measure_space_width returns realistic non-zero space width.
        let sp_w = engine.measure_space_width(style);
        assert!(
            sp_w >= 2.5 && sp_w <= style.size * 0.75,
            "unexpected space width: {sp_w}"
        );

        // 2. measure_prefix_width preserves trailing spaces via sentinel delta.
        let w_plain = engine.measure_prefix_width("Hello", style, 5);
        let w_trailing = engine.measure_prefix_width("Hello   ", style, 8);
        assert!(
            w_trailing > w_plain + sp_w * 2.0,
            "trailing spaces must advance prefix width ({w_trailing} vs {w_plain})"
        );

        // 3. Single-line hit map round-trips click positions to exact byte boundaries.
        let single_map = engine.build_single_line_hit_map("Hello world  ", style);
        assert_eq!(single_map.hit_test(0.0), 0);
        assert_eq!(single_map.hit_test(9999.0), "Hello world  ".len());
        let x_after_hello = single_map.byte_x(5);
        assert!(x_after_hello > 10.0);
        assert_eq!(single_map.hit_test(x_after_hello), 5);

        // 4. measure_lines reports accurate line counts for hard newlines & wrapped text.
        let (mw, mh, last_w, line_count) =
            engine.measure_lines("Line one\nLine two\nThree", style, None);
        assert_eq!(line_count, 3);
        assert!(mw > 20.0 && last_w > 10.0);
        assert!(mh >= style.line_height * 2.5);

        // 5. Multiline cursor layout handles trailing spaces AND trailing `\n`.
        let text_trailing_sp = "Alpha   ";
        let cur_before_sp = engine.measure_multiline_cursor(text_trailing_sp, style, 300.0, 5);
        let cur_after_sp =
            engine.measure_multiline_cursor(text_trailing_sp, style, 300.0, text_trailing_sp.len());
        assert!(
            cur_after_sp.cursor_x > cur_before_sp.cursor_x + sp_w * 1.5,
            "multiline cursor must advance across trailing spaces ({:?} vs {:?})",
            cur_after_sp,
            cur_before_sp
        );

        let text_trailing_nl = "First line\nSecond line\n";
        let cur_end_nl = engine.measure_multiline_cursor(
            text_trailing_nl,
            style,
            300.0,
            text_trailing_nl.len(),
        );
        assert_eq!(cur_end_nl.line_count, 3, "trailing \\n must create line 3");
        assert_eq!(cur_end_nl.cursor_x, 0.0, "caret after trailing \\n sits at x=0");
        assert!(
            cur_end_nl.cursor_y >= style.line_height * 1.8,
            "caret after trailing \\n must sit on line 3 (y={})",
            cur_end_nl.cursor_y
        );

        // 6. MultilineHitMap supports hit-testing & vertical Up/Down navigation across lines.
        let multi_map = engine.build_multiline_hit_map(text_trailing_nl, style, 300.0);
        assert_eq!(multi_map.lines.len(), 3);
        let mid_line1 = multi_map.hit_test(20.0, style.line_height * 0.5);
        let mid_line2 = multi_map.hit_test(20.0, style.line_height * 1.5);
        let end_line3 = multi_map.hit_test(20.0, style.line_height * 2.5);
        assert!(mid_line1 < "First line".len());
        assert!(mid_line2 >= "First line\n".len() && mid_line2 <= "First line\nSecond line".len());
        assert_eq!(end_line3, text_trailing_nl.len());

        let (moved_down, desired_x) = multi_map
            .move_vertical(mid_line1, 1, None)
            .expect("move down");
        assert!(moved_down >= "First line\n".len());
        let (moved_up, _) = multi_map
            .move_vertical(moved_down, -1, Some(desired_x))
            .expect("move up");
        assert!(moved_up <= "First line".len());

        // 7. measure_wrapped_span_rects locates byte ranges across single & wrapped lines.
        let msg = "Check @alice and #vellum across wrapped lines cleanly";
        let s1 = msg.find("@alice").unwrap();
        let e1 = s1 + "@alice".len();
        let s2 = msg.find("#vellum").unwrap();
        let e2 = s2 + "#vellum".len();
        let single_rects = engine.measure_wrapped_span_rects(msg, style, 600.0, &[(s1, e1), (s2, e2)]);
        assert_eq!(single_rects.len(), 2);
        assert_eq!(single_rects[0].span_index, 0);
        assert_eq!(single_rects[1].span_index, 1);
        assert!(single_rects[1].rect.x > single_rects[0].rect.x);

        let wrapped_rects = engine.measure_wrapped_span_rects(msg, style, 110.0, &[(s1, e1), (s2, e2)]);
        let r_alice = wrapped_rects.iter().find(|r| r.span_index == 0).unwrap().rect;
        let r_vellum = wrapped_rects.iter().find(|r| r.span_index == 1).unwrap().rect;
        assert!(
            r_vellum.y > r_alice.y,
            "expected #vellum to wrap below @alice ({r_vellum:?} vs {r_alice:?})"
        );
    }

    #[test]
    fn headless_gpu_renders_text_and_inline_sprites() {
        let mut renderer = vellum_render::Renderer::new_headless(1024)
            .expect("headless wgpu renderer must initialize");
        let mut engine = test_engine_bundled();
        engine.sprites_mut().set_sentinel_config(SentinelConfig::custom(
            ":",
            ":",
            |code| {
                if code == "gold" {
                    Some(
                        SpriteKey::new("gold")
                            .with_atlas_key("sp:gold")
                            .with_fallback("O"),
                    )
                } else {
                    None
                }
            },
        ));
        engine.sprites_mut().register_sprite(
            "gold",
            SpriteAsset::external("gold", "sp:gold"),
        );

        let mut atlas = TextureAtlas::new(1024, 1024);
        // Bright gold opaque sprite (255, 208, 125, 255).
        let mut gold_rgba = Vec::with_capacity(32 * 32 * 4);
        for _ in 0..(32 * 32) {
            gold_rgba.extend_from_slice(&[255, 208, 125, 255]);
        }
        atlas
            .upsert_external_rgba("sp:gold", 32, 32, gold_rgba)
            .unwrap();

        let width = 320u32;
        let height = 96u32;
        let mut list = DrawList::new(width as f32, height as f32, 1.0);
        let style = TextStyle::sans_bold(24.0, Color::WHITE).with_underline(true);
        let (tw, th) = engine.draw(
            &mut list,
            &mut atlas,
            "Vellum :gold: GPU",
            16.0,
            24.0,
            None,
            style,
        );
        assert!(tw > 40.0 && th >= 24.0);
        assert!(!list.is_empty());

        let clear = Color::from_hex(0x0C0A14);
        let pixels = renderer
            .render_headless_rgba(width, height, 1.0, clear, &list, &mut atlas, 0.0)
            .expect("headless render must succeed");
        assert_eq!(pixels.len(), (width * height * 4) as usize);

        let bg = clear.to_rgba8();
        let mut lit_text_pixels = 0usize;
        let mut lit_gold_sprite_pixels = 0usize;
        for px in pixels.as_chunks::<4>().0 {
            let dr = (px[0] as i32 - bg[0] as i32).abs();
            let dg = (px[1] as i32 - bg[1] as i32).abs();
            let db = (px[2] as i32 - bg[2] as i32).abs();
            if dr + dg + db > 60 {
                lit_text_pixels += 1;
            }
            // Gold sprite pixels have high R, high G, and noticeably lower B than white text.
            if px[0] > 220 && px[1] > 180 && px[2] < 160 {
                lit_gold_sprite_pixels += 1;
            }
        }
        assert!(
            lit_text_pixels > 150,
            "expected >150 lit text+sprite pixels on headless GPU target, got {lit_text_pixels}"
        );
        assert!(
            lit_gold_sprite_pixels > 50,
            "expected >50 lit gold inline-sprite pixels on headless GPU target, got {lit_gold_sprite_pixels}"
        );
    }

    #[test]
    fn atlas_overflow_does_not_poison_shaped_cache() {
        let mut engine = test_engine_bundled();
        let mut ref_engine = test_engine_bundled();
        let style = TextStyle::sans_semibold(14.0, Color::WHITE);
        let sample = "Vellum Spatial Depth Telemetry Index Clear 24/80";

        let mut ref_atlas = TextureAtlas::new(512, 512);
        let mut ref_list = DrawList::new(800.0, 200.0, 1.0);
        ref_engine.draw(&mut ref_list, &mut ref_atlas, sample, 10.0, 10.0, None, style);
        let expected_ops = ref_list.ops.len();
        assert!(expected_ops > 20);

        let mut tiny_atlas = TextureAtlas::new(128, 128);
        assert!(
            tiny_atlas
                .insert_named_rgba("fill", 120, 118, &vec![255u8; 120 * 118 * 4])
                .is_some()
        );
        let mut list1 = DrawList::new(800.0, 200.0, 1.0);
        engine.draw(&mut list1, &mut tiny_atlas, sample, 10.0, 10.0, None, style);
        assert!(tiny_atlas.overflowed, "tiny atlas must overflow");
        assert!(list1.ops.len() < expected_ops);

        let mut fresh_atlas = TextureAtlas::new(512, 512);
        let mut list2 = DrawList::new(800.0, 200.0, 1.0);
        engine.draw(&mut list2, &mut fresh_atlas, sample, 10.0, 10.0, None, style);
        assert!(!fresh_atlas.overflowed);
        assert_eq!(
            list2.ops.len(),
            expected_ops,
            "shaped_cache must not retain truncated glyph run after atlas overflow"
        );
    }

    #[test]
    fn single_line_cache_reuses_entries_across_wider_widths_and_truncates() {
        let mut engine = test_engine_bundled();
        let mut atlas = TextureAtlas::new(1024, 1024);
        let mut list = DrawList::new(800.0, 200.0, 1.0);
        let style = TextStyle::sans(14.0, Color::WHITE);
        let sample = "Hello Vellum!";

        let (nat_w, nat_h) = engine.measure(sample, style, Some(440.0));
        let _ = engine.take_cache_stats();
        for i in 0..30 {
            let mw = nat_w + 10.0 + i as f32 * 4.0;
            assert_eq!(engine.measure(sample, style, Some(mw)), (nat_w, nat_h));
        }
        let mstats = engine.take_cache_stats();
        assert_eq!(mstats.shape_misses, 0);
        assert_eq!(mstats.shape_hits, 30);

        engine.draw(&mut list, &mut atlas, sample, 10.0, 10.0, Some(440.0), style);
        let _ = engine.take_cache_stats();
        for i in 0..30 {
            let mw = nat_w + 10.0 + i as f32 * 4.0;
            engine.draw(&mut list, &mut atlas, sample, 10.0, 10.0, Some(mw), style);
        }
        let dstats = engine.take_cache_stats();
        assert_eq!(dstats.shape_misses, 0);
        assert_eq!(dstats.shape_hits, 30);

        // Truncation with ellipsis fits within narrow width.
        let truncated = engine.truncate_to_width(
            "A very long headline that must truncate cleanly",
            style,
            90.0,
            "…",
        );
        assert!(truncated.ends_with('…'));
        assert!(engine.measure(&truncated, style, None).0 <= 90.0);
    }

    #[test]
    fn emoji_span_splitter_preserves_zwj_flags_keycaps_vs15_and_ui_symbols() {
        assert_eq!(
            split_emoji_spans("You choose 😉"),
            Some(vec![("You choose ", false), ("😉", true)])
        );
        assert_eq!(split_emoji_spans("❤️"), Some(vec![("❤️", true)]));
        assert_eq!(split_emoji_spans("❤\u{FE0E}"), None);
        assert_eq!(split_emoji_spans("1️⃣"), Some(vec![("1️⃣", true)]));
        assert_eq!(split_emoji_spans("123 #vellum"), None);
        assert_eq!(split_emoji_spans("🇫🇷"), Some(vec![("🇫🇷", true)]));
        assert_eq!(split_emoji_spans("👍🏽"), Some(vec![("👍🏽", true)]));
        assert_eq!(
            split_emoji_spans("👨\u{200D}👩\u{200D}👧\u{200D}👦"),
            Some(vec![("👨\u{200D}👩\u{200D}👧\u{200D}👦", true)])
        );
        assert_eq!(split_emoji_spans("✓ ↵ → ·"), None);
    }

    #[test]
    fn draw_wrapped_with_highlights_emits_backgrounds_and_colored_glyphs() {
        let mut engine = test_engine_bundled();
        let mut atlas = TextureAtlas::new(1024, 1024);
        let mut list = DrawList::new(400.0, 200.0, 1.0);
        let style = TextStyle::sans(15.0, Color::WHITE);
        let text = "Hello @vellum highlight test";
        let start = text.find("@vellum").unwrap();
        let end = start + "@vellum".len();
        let gold = Color::from_hex(0xFFD07D);
        let bg = Color::from_hex_a(0xFFD07D, 0.2);

        let (w, h) = engine.draw_wrapped_with_highlights(
            &mut list,
            &mut atlas,
            text,
            10.0,
            10.0,
            240.0,
            style,
            &[TextHighlight::colored(start, end, gold, Some(bg)).with_underline(true)],
        );
        assert!(w > 40.0 && h >= style.line_height);
        assert!(
            !list.sdf_cmds.is_empty(),
            "expected SDF highlight background + underline bar"
        );
        assert!(
            list.tex_cmds
                .iter()
                .any(|t| (t.tint[0] - gold.to_linear()[0]).abs() < 1e-3
                    && (t.tint[2] - gold.to_linear()[2]).abs() < 1e-3),
            "expected highlighted glyphs tinted with highlight foreground color"
        );
    }

    #[test]
    fn text_style_constructors_match_parity_line_heights_and_evict_half_works() {
        let s = 16.0f32;
        assert!((TextStyle::sans(s, Color::WHITE).line_height - s * 1.38).abs() < 1e-5);
        assert_eq!(TextStyle::sans(s, Color::WHITE).weight, 400);
        assert!((TextStyle::sans_medium(s, Color::WHITE).line_height - s * 1.36).abs() < 1e-5);
        assert_eq!(TextStyle::sans_medium(s, Color::WHITE).weight, 500);
        assert!((TextStyle::sans_semibold(s, Color::WHITE).line_height - s * 1.35).abs() < 1e-5);
        assert_eq!(TextStyle::sans_semibold(s, Color::WHITE).weight, 600);
        assert!((TextStyle::sans_bold(s, Color::WHITE).line_height - s * 1.34).abs() < 1e-5);
        assert_eq!(TextStyle::sans_bold(s, Color::WHITE).weight, 700);
        assert!((TextStyle::sans_italic(s, Color::WHITE).line_height - s * 1.38).abs() < 1e-5);
        assert!(TextStyle::sans_italic(s, Color::WHITE).italic);
        assert!((TextStyle::sans_bold_italic(s, Color::WHITE).line_height - s * 1.34).abs() < 1e-5);
        assert!(TextStyle::sans_bold_italic(s, Color::WHITE).italic);
        assert_eq!(TextStyle::sans_bold_italic(s, Color::WHITE).weight, 700);
        assert!((TextStyle::serif_italic(s, Color::WHITE).line_height - s * 1.12).abs() < 1e-5);
        assert_eq!(TextStyle::serif_italic(s, Color::WHITE).weight, 500);
        assert!(TextStyle::serif_italic(s, Color::WHITE).italic);
        assert!((TextStyle::mono(s, Color::WHITE).line_height - s * 1.32).abs() < 1e-5);
        assert_eq!(TextStyle::mono(s, Color::WHITE).weight, 400);

        // Verify evict_half drops older half cleanly and returns exact evicted count.
        let mut map: HashMap<u64, u64> = (0..100u64).map(|i| (i, i)).collect();
        let evicted = evict_half(&mut map, |&g| g);
        assert_eq!(evicted, 50);
        assert_eq!(map.len(), 50);
        assert!(map.values().all(|&g| g >= 50));
    }

    #[test]
    fn emoji_lookup_hook_requests_missing_once_then_substitutes_on_cache_hit() {
        let mut engine = test_engine_bundled();
        engine.sprites_mut().set_emoji_lookup_hook(|em| {
            if em == "❤" {
                Some(SpriteAsset::atlas_named("emoji:heart", "em:heart"))
            } else {
                None
            }
        });
        let mut atlas = TextureAtlas::new(512, 512);
        let style = TextStyle::sans(16.0, Color::WHITE);

        // Frame 1: emoji sprite not uploaded yet -> missing request queued once.
        let mut l1 = DrawList::new(300.0, 80.0, 1.0);
        engine.draw(&mut l1, &mut atlas, "Love ❤️", 10.0, 10.0, None, style);
        assert_eq!(
            engine.take_missing_sprite_requests(),
            vec!["emoji:heart".to_string()]
        );

        // Frame 2: cache hit before upload -> deduplicated (no repeated request!).
        let mut l2 = DrawList::new(300.0, 80.0, 1.0);
        engine.draw(&mut l2, &mut atlas, "Love ❤️", 10.0, 10.0, None, style);
        assert!(engine.take_missing_sprite_requests().is_empty());
        assert_eq!(engine.hot_path_clone_count(), 0);

        // Frame 3: sprite uploaded -> cache hit substitutes named atlas sprite UV with 0 clones!
        let entry = atlas
            .insert_named_rgba("em:heart", 24, 24, &vec![255u8; 24 * 24 * 4])
            .unwrap();
        let _ = engine.take_cache_stats();
        let mut l3 = DrawList::new(300.0, 80.0, 1.0);
        engine.draw(&mut l3, &mut atlas, "Love ❤️", 10.0, 10.0, None, style);
        let stats3 = engine.take_cache_stats();
        assert_eq!(stats3.shape_hits, 1);
        assert_eq!(stats3.shape_misses, 0);
        assert_eq!(engine.hot_path_clone_count(), 0);
        assert!(
            l3.tex_cmds.iter().any(|t| t.uv == entry.uv_array() && t.params[1] == 0.0),
            "expected cached draw to substitute standard Unicode emoji sprite UV"
        );
    }

    #[test]
    fn scoped_font_slot_overrides_remap_without_cache_collision_and_restore_cleanly() {
        let mut engine = test_engine_bundled();
        let base_style = TextStyle::sans(14.0, Color::WHITE);
        let overrides = FontSlotOverrides::new()
            .with_sans(FontFamily::Mono)
            .with_mono(FontFamily::Custom("alt-mono"));

        let (w_default, _) = engine.measure("HUD 0123", base_style, None);
        assert!(engine.font_overrides().is_empty());

        let (w_overridden, active_inside) = engine.with_font_overrides(overrides, |eng| {
            let cur = eng.font_overrides();
            let (w, _) = eng.measure("HUD 0123", base_style, None);
            (w, cur)
        });
        assert_eq!(active_inside, overrides);
        assert!(engine.font_overrides().is_empty());

        // Subsequent measurement with original slot still hits its own cache entry cleanly.
        let _ = engine.take_cache_stats();
        let (w_after, _) = engine.measure("HUD 0123", base_style, None);
        assert_eq!(w_default, w_after);
        assert!(w_overridden > 0.0);
        assert_eq!(engine.take_cache_stats().shape_hits, 1);

        // And re-entering the override hits its own distinct cached entry without flushing.
        let _ = engine.take_cache_stats();
        let w_again = engine.with_font_overrides(overrides, |eng| {
            eng.measure("HUD 0123", base_style, None).0
        });
        assert_eq!(w_overridden, w_again);
        assert_eq!(engine.take_cache_stats().shape_hits, 1);
    }
}
