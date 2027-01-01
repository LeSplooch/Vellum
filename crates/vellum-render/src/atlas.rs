//! Shelf-packed 2D RGBA8 texture atlas for glyphs, vector SDF icons, and sprites,
//! plus an LRU-managed external texture store with O(1) dirty generation tracking,
//! alpha-weighted mipmap hints, nearest-neighbor pixel-art mode, and zero-copy `Arc<[u8]>` frames.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io::Cursor;
use std::sync::Arc;

use image::ImageReader;

use crate::icons::IconId;

/// Default square texture atlas dimension in pixels (`2048×2048`).
pub const DEFAULT_ATLAS_SIZE: u32 = 2048;
/// Recommended minimum runtime atlas dimension (`1024`).
pub const MIN_ATLAS_DIM: u32 = 1024;
/// Recommended maximum runtime atlas dimension (`4096`).
pub const MAX_ATLAS_DIM: u32 = 4096;

/// UV rectangle and pixel dimensions of a slot packed inside [`TextureAtlas`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtlasEntry {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub width: u32,
    pub height: u32,
}

impl AtlasEntry {
    #[inline]
    pub const fn uv_array(self) -> [f32; 4] {
        [self.u0, self.v0, self.u1, self.v1]
    }
}

/// Resolved external texture handle + dimensions + full UV rectangle `[0, 0, 1, 1]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExternalUv {
    pub tex_id: u64,
    pub width: u32,
    pub height: u32,
    pub uv: [f32; 4],
}

/// Backend-agnostic cache key identifying a rasterized glyph in [`TextureAtlas`].
///
/// `vellum-text` can construct collision-free keys via [`GlyphKey::new`] or from any
/// `Hash`able font-engine key (such as `cosmic_text::CacheKey`) via [`GlyphKey::from_hash`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GlyphKey {
    pub a: u64,
    pub b: u64,
}

impl GlyphKey {
    /// Constructs a structured glyph key from font, glyph, size, and subpixel flags.
    #[inline]
    pub const fn new(font_id: u64, glyph_id: u32, size_bits: u32, subpixel_flags: u32) -> Self {
        let b = ((glyph_id as u64) << 32)
            | (((size_bits as u64) & 0xFFFF_FFFF) ^ ((subpixel_flags as u64).rotate_left(17)));
        Self { a: font_id, b }
    }

    /// Constructs a simple raw 64-bit glyph key.
    #[inline]
    pub const fn from_raw(raw: u64) -> Self {
        Self { a: raw, b: 0 }
    }

    /// Computes a 128-bit double-hashed key from any `Hash`able type (e.g. `cosmic_text::CacheKey`).
    pub fn from_hash<T: Hash + ?Sized>(value: &T) -> Self {
        let mut h1 = Fnv1aHasher::with_seed(0xcbf2_9ce4_8422_2325);
        value.hash(&mut h1);
        let mut h2 = Fnv1aHasher::with_seed(0x8422_2325_cbf2_9ce4);
        value.hash(&mut h2);
        0x9e37_79b9_7f4a_7c15u64.hash(&mut h2);
        Self {
            a: h1.finish(),
            b: h2.finish(),
        }
    }
}

impl From<u64> for GlyphKey {
    #[inline]
    fn from(raw: u64) -> Self {
        Self::from_raw(raw)
    }
}

struct Fnv1aHasher(u64);

impl Fnv1aHasher {
    const fn with_seed(seed: u64) -> Self {
        Self(seed)
    }
}

impl Hasher for Fnv1aHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

/// Backing pixel storage for external GPU images (owned heap buffer for static photos,
/// zero-copy shared `Arc<[u8]>` for animated frames).
#[derive(Debug, Clone)]
pub enum ExternalPixels {
    Owned(Vec<u8>),
    Shared(Arc<[u8]>),
}

impl ExternalPixels {
    #[inline]
    pub fn as_slice(&self) -> &[u8] {
        match self {
            Self::Owned(v) => v.as_slice(),
            Self::Shared(a) => a.as_ref(),
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }

    #[cfg(test)]
    pub(crate) fn capacity(&self) -> usize {
        match self {
            Self::Owned(v) => v.capacity(),
            Self::Shared(a) => a.len(),
        }
    }
}

impl std::ops::Deref for ExternalPixels {
    type Target = [u8];

    #[inline]
    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

/// Metadata and CPU pixel backing for a standalone high-resolution external GPU texture.
#[derive(Debug, Clone)]
pub struct ExternalImage {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub generation: u64,
    pub rgba: ExternalPixels,
    pub generate_mipmaps: bool,
    pub nearest: bool,
    pub last_touch: u64,
}

#[derive(Debug, Clone, Copy)]
struct Shelf {
    y: u32,
    height: u32,
    cursor_x: u32,
}

/// Shelf-packed CPU-side RGBA8 texture atlas + LRU external image registry.
pub struct TextureAtlas {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub dirty: bool,
    pub overflowed: bool,
    dirty_min_y: u32,
    dirty_max_y: u32,
    shelves: Vec<Shelf>,
    next_shelf_y: u32,
    named_cache: HashMap<String, AtlasEntry>,
    glyph_cache: HashMap<GlyphKey, AtlasEntry>,
    icon_cache: HashMap<(IconId, u32), AtlasEntry>,
    external_images: HashMap<String, ExternalImage>,
    external_by_id: HashMap<u64, String>,
    next_external_id: u64,
    external_touch_seq: u64,
    external_generation: u64,
    external_bytes: usize,
    max_external_bytes: usize,
}

impl Default for TextureAtlas {
    fn default() -> Self {
        Self::new(DEFAULT_ATLAS_SIZE, DEFAULT_ATLAS_SIZE)
    }
}

impl TextureAtlas {
    /// Creates a new shelf-packed texture atlas of `width × height` pixels.
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(16);
        let h = height.max(16);
        let max_external_bytes = if cfg!(target_os = "android") {
            48 * 1024 * 1024
        } else {
            96 * 1024 * 1024
        };
        Self {
            width: w,
            height: h,
            pixels: vec![0u8; (w as usize) * (h as usize) * 4],
            dirty: true,
            overflowed: false,
            dirty_min_y: 0,
            dirty_max_y: h,
            shelves: Vec::with_capacity(16),
            next_shelf_y: 2,
            named_cache: HashMap::new(),
            glyph_cache: HashMap::with_capacity(512),
            icon_cache: HashMap::with_capacity(64),
            external_images: HashMap::new(),
            external_by_id: HashMap::new(),
            next_external_id: 1,
            external_touch_seq: 0,
            external_generation: 0,
            external_bytes: 0,
            max_external_bytes,
        }
    }

    /// Creates a square texture atlas clamped to `MIN_ATLAS_DIM..=MAX_ATLAS_DIM` (`1024..=4096`).
    pub fn with_clamped_size(size: u32) -> Self {
        let dim = size.clamp(MIN_ATLAS_DIM, MAX_ATLAS_DIM);
        Self::new(dim, dim)
    }

    /// Returns `(width, height)` of the packed shelf atlas in pixels.
    #[inline]
    pub const fn atlas_size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Returns the monotonically advancing generation counter for external texture mutations.
    ///
    /// [`crate::Renderer::sync_external_textures`] compares this counter against its last synced
    /// generation to skip external texture scanning in O(1) when unchanged.
    #[inline]
    pub const fn external_generation(&self) -> u64 {
        self.external_generation
    }

    /// Forces the next `sync_external_textures` call to rescan external textures (e.g. after GPU recreate).
    #[inline]
    pub fn mark_external_dirty(&mut self) {
        self.external_generation = self.external_generation.wrapping_add(1);
    }

    #[inline]
    pub fn external_bytes(&self) -> usize {
        self.external_bytes
    }

    #[inline]
    pub fn max_external_bytes(&self) -> usize {
        self.max_external_bytes
    }

    #[inline]
    pub fn set_max_external_bytes(&mut self, max_bytes: usize) {
        self.max_external_bytes = max_bytes;
        self.enforce_external_lru("");
    }

    #[inline]
    pub fn external_count(&self) -> usize {
        self.external_images.len()
    }

    pub fn used_height(&self) -> u32 {
        self.next_shelf_y.min(self.height)
    }

    pub fn usage_pct(&self) -> f32 {
        (self.used_height() as f32 / self.height.max(1) as f32) * 100.0
    }

    pub fn needs_compaction(&self) -> bool {
        self.overflowed || self.usage_pct() >= 94.0
    }

    /// Marks every populated shelf row dirty so a recreated GPU texture re-uploads cleanly on resume.
    pub fn mark_all_used_dirty(&mut self) {
        self.dirty = true;
        self.dirty_min_y = 0;
        self.dirty_max_y = self.used_height().max(1);
    }

    fn mark_dirty_rows(&mut self, oy: u32, h: u32) {
        let end = (oy + h).min(self.height);
        if !self.dirty {
            self.dirty_min_y = oy;
            self.dirty_max_y = end;
            self.dirty = true;
        } else {
            self.dirty_min_y = self.dirty_min_y.min(oy);
            self.dirty_max_y = self.dirty_max_y.max(end);
        }
    }

    pub fn take_dirty_region(&mut self) -> Option<(u32, u32)> {
        if !self.dirty || self.dirty_min_y >= self.dirty_max_y {
            self.dirty = false;
            return None;
        }
        let region = (self.dirty_min_y, self.dirty_max_y);
        self.dirty = false;
        self.dirty_min_y = self.height;
        self.dirty_max_y = 0;
        Some(region)
    }

    /// Clears the shelf-packed atlas (glyphs, icons, named sprites) while preserving external textures.
    pub fn clear(&mut self) {
        self.pixels.fill(0);
        self.shelves.clear();
        self.next_shelf_y = 2;
        self.overflowed = false;
        self.named_cache.clear();
        self.glyph_cache.clear();
        self.icon_cache.clear();
        self.dirty = true;
        self.dirty_min_y = 0;
        self.dirty_max_y = self.height;
    }

    // -----------------------------------------------------------------------
    // Glyph API (consumed by `vellum-text`)
    // -----------------------------------------------------------------------

    /// Looks up a cached glyph's UV entry.
    #[inline]
    pub fn get_glyph_uv(&self, key: impl Into<GlyphKey>) -> Option<AtlasEntry> {
        self.glyph_cache.get(&key.into()).copied()
    }

    /// Alias for [`Self::get_glyph_uv`].
    #[inline]
    pub fn get_glyph(&self, key: impl Into<GlyphKey>) -> Option<AtlasEntry> {
        self.get_glyph_uv(key)
    }

    /// Uploads a single-channel alpha glyph bitmap (`w * h` bytes) into the shelf atlas.
    pub fn upload_glyph_alpha(
        &mut self,
        key: impl Into<GlyphKey>,
        w: u32,
        h: u32,
        mask: &[u8],
    ) -> Option<AtlasEntry> {
        let key = key.into();
        if let Some(hit) = self.glyph_cache.get(&key) {
            return Some(*hit);
        }
        let entry = self.allocate_and_copy_alpha_mask(w, h, mask)?;
        self.glyph_cache.insert(key, entry);
        Some(entry)
    }

    /// Uploads an RGBA8 color glyph bitmap (`w * h * 4` bytes, e.g. color emoji) into the shelf atlas.
    pub fn upload_glyph_rgba(
        &mut self,
        key: impl Into<GlyphKey>,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) -> Option<AtlasEntry> {
        let key = key.into();
        if let Some(hit) = self.glyph_cache.get(&key) {
            return Some(*hit);
        }
        let entry = self.allocate_and_copy(w, h, rgba)?;
        self.glyph_cache.insert(key, entry);
        Some(entry)
    }

    // -----------------------------------------------------------------------
    // Icon API
    // -----------------------------------------------------------------------

    #[inline]
    pub fn get_icon(&self, icon: impl Into<IconId>, size_px: u32) -> Option<AtlasEntry> {
        self.icon_cache.get(&(icon.into(), size_px)).copied()
    }

    pub fn insert_icon_alpha(
        &mut self,
        icon: impl Into<IconId>,
        size_px: u32,
        mask: &[u8],
    ) -> Option<AtlasEntry> {
        let id = icon.into();
        if let Some(hit) = self.icon_cache.get(&(id, size_px)) {
            return Some(*hit);
        }
        let entry = self.allocate_and_copy_alpha_mask(size_px, size_px, mask)?;
        self.icon_cache.insert((id, size_px), entry);
        Some(entry)
    }

    // -----------------------------------------------------------------------
    // Named shelf-atlas entries
    // -----------------------------------------------------------------------

    pub fn get_named(&self, key: &str) -> Option<AtlasEntry> {
        self.named_cache.get(key).copied()
    }

    pub fn insert_named_rgba(
        &mut self,
        key: impl Into<String>,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) -> Option<AtlasEntry> {
        let key = key.into();
        if let Some(hit) = self.named_cache.get(&key) {
            return Some(*hit);
        }
        let entry = self.allocate_and_copy(w, h, rgba)?;
        self.named_cache.insert(key, entry);
        Some(entry)
    }

    /// Updates an existing named RGBA entry in-place when dimensions match (zero atlas leak for live video),
    /// or allocates a new shelf slot if missing or resized.
    pub fn update_or_insert_rgba(
        &mut self,
        key: &str,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) -> Option<AtlasEntry> {
        if w == 0 || h == 0 || rgba.len() < (w as usize).saturating_mul(h as usize).saturating_mul(4)
        {
            return None;
        }
        if let Some(entry) = self.named_cache.get(key).copied()
            && entry.width == w
            && entry.height == h
        {
            let ox = (entry.u0 * self.width as f32).round() as usize;
            let oy = (entry.v0 * self.height as f32).round() as usize;
            let atlas_w = self.width as usize;
            for row in 0..h as usize {
                let src = row * w as usize * 4;
                let dst = ((oy + row) * atlas_w + ox) * 4;
                self.pixels[dst..dst + w as usize * 4]
                    .copy_from_slice(&rgba[src..src + w as usize * 4]);
            }
            self.mark_dirty_rows(oy as u32, h);
            return Some(entry);
        }
        let entry = self.allocate_and_copy(w, h, rgba)?;
        self.named_cache.insert(key.to_string(), entry);
        Some(entry)
    }

    pub fn insert_named_encoded_image(
        &mut self,
        key: impl Into<String>,
        bytes: &[u8],
        max_dim: u32,
    ) -> Option<AtlasEntry> {
        let key = key.into();
        if let Some(hit) = self.named_cache.get(&key) {
            return Some(*hit);
        }
        let img = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?
            .decode()
            .ok()?;
        let resized = if img.width() > max_dim || img.height() > max_dim {
            img.thumbnail(max_dim, max_dim)
        } else {
            img
        };
        let rgba = resized.to_rgba8();
        let entry = self.allocate_and_copy(rgba.width(), rgba.height(), rgba.as_raw())?;
        self.named_cache.insert(key, entry);
        Some(entry)
    }

    pub fn insert_alpha_mask(
        &mut self,
        key: impl Into<String>,
        w: u32,
        h: u32,
        mask: &[u8],
    ) -> Option<AtlasEntry> {
        let key = key.into();
        if let Some(hit) = self.named_cache.get(&key) {
            return Some(*hit);
        }
        let entry = self.allocate_and_copy_alpha_mask(w, h, mask)?;
        self.named_cache.insert(key, entry);
        Some(entry)
    }

    // -----------------------------------------------------------------------
    // External GPU image / sprite API (LRU budgeted, O(1) dirty generation)
    // -----------------------------------------------------------------------

    fn enforce_external_lru(&mut self, keep_key: &str) {
        let mut evicted = false;
        while self.external_bytes > self.max_external_bytes && self.external_images.len() > 2 {
            let victim = self
                .external_images
                .iter()
                .filter(|(k, _)| *k != keep_key)
                .min_by_key(|(_, e)| e.last_touch)
                .map(|(k, e)| (k.clone(), e.id));
            let Some((vk, vid)) = victim else {
                break;
            };
            if let Some(removed) = self.external_images.remove(&vk) {
                self.external_bytes = self.external_bytes.saturating_sub(removed.rgba.len());
                evicted = true;
            }
            self.external_by_id.remove(&vid);
        }
        if evicted {
            self.external_generation = self.external_generation.wrapping_add(1);
        }
    }

    /// Inserts or replaces a standalone high-resolution RGBA image outside the shelf atlas,
    /// with alpha-weighted mipmaps and bilinear filtering.
    pub fn upsert_external_rgba(
        &mut self,
        key: impl Into<String>,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    ) -> Option<(u64, u32, u32)> {
        self.upsert_external_owned(key.into(), width, height, rgba, true, false)
    }

    /// Decodes an encoded image (PNG, JPEG, WebP, GIF) and inserts or replaces it as a
    /// standalone external GPU texture, automatically downscaling proportionally if either
    /// dimension exceeds `max_dim`.
    pub fn upsert_external_encoded_image(
        &mut self,
        key: impl Into<String>,
        bytes: &[u8],
        max_dim: u32,
    ) -> Option<(u64, u32, u32)> {
        let max_dim = max_dim.max(1);
        let img = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?
            .decode()
            .ok()?;
        let resized = if img.width() > max_dim || img.height() > max_dim {
            img.thumbnail(max_dim, max_dim)
        } else {
            img
        };
        let rgba = resized.to_rgba8();
        let (w, h) = (rgba.width(), rgba.height());
        self.upsert_external_rgba(key, w, h, rgba.into_raw())
    }

    /// Inserts or replaces a crisp nearest-neighbor pixel-art RGBA image (zero mipmap blur).
    pub fn upsert_external_pixel_art(
        &mut self,
        key: impl Into<String>,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    ) -> Option<(u64, u32, u32)> {
        self.upsert_external_owned(key.into(), width, height, rgba, false, true)
    }

    fn upsert_external_owned(
        &mut self,
        key: String,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        generate_mipmaps: bool,
        nearest: bool,
    ) -> Option<(u64, u32, u32)> {
        let needed = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))?;
        if width == 0 || height == 0 || rgba.len() < needed {
            return None;
        }
        self.external_touch_seq = self.external_touch_seq.saturating_add(1);
        let touch = self.external_touch_seq;
        let new_bytes = rgba.len();
        let id = if let Some(existing) = self.external_images.get_mut(&key) {
            self.external_bytes = self.external_bytes.saturating_sub(existing.rgba.len());
            existing.width = width;
            existing.height = height;
            existing.generation = existing.generation.saturating_add(1);
            existing.rgba = ExternalPixels::Owned(rgba);
            existing.generate_mipmaps = generate_mipmaps;
            existing.nearest = nearest;
            existing.last_touch = touch;
            existing.id
        } else {
            let id = self.next_external_id;
            self.next_external_id = self.next_external_id.saturating_add(1);
            self.external_by_id.insert(id, key.clone());
            self.external_images.insert(
                key.clone(),
                ExternalImage {
                    id,
                    width,
                    height,
                    generation: 1,
                    rgba: ExternalPixels::Owned(rgba),
                    generate_mipmaps,
                    nearest,
                    last_touch: touch,
                },
            );
            id
        };
        self.external_bytes = self.external_bytes.saturating_add(new_bytes);
        self.external_generation = self.external_generation.wrapping_add(1);
        self.enforce_external_lru(&key);
        Some((id, width, height))
    }

    /// Zero-copy insert or replacement for animated external RGBA frames backed by `Arc<[u8]>`.
    /// Preserves texture slot `id`, bumps generation, and disables mipmaps so the GPU
    /// updates mip 0 in-place without reallocating.
    pub fn upsert_external_arc(
        &mut self,
        key: impl Into<String>,
        width: u32,
        height: u32,
        rgba: Arc<[u8]>,
    ) -> Option<(u64, u32, u32)> {
        let needed = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))?;
        if width == 0 || height == 0 || rgba.len() < needed {
            return None;
        }
        let key = key.into();
        self.external_touch_seq = self.external_touch_seq.saturating_add(1);
        let touch = self.external_touch_seq;
        let new_bytes = rgba.len();
        let id = if let Some(existing) = self.external_images.get_mut(&key) {
            self.external_bytes = self
                .external_bytes
                .saturating_sub(existing.rgba.len())
                .saturating_add(new_bytes);
            existing.width = width;
            existing.height = height;
            existing.generation = existing.generation.saturating_add(1);
            existing.rgba = ExternalPixels::Shared(rgba);
            existing.generate_mipmaps = false;
            existing.last_touch = touch;
            existing.id
        } else {
            let id = self.next_external_id;
            self.next_external_id = self.next_external_id.saturating_add(1);
            self.external_by_id.insert(id, key.clone());
            self.external_images.insert(
                key.clone(),
                ExternalImage {
                    id,
                    width,
                    height,
                    generation: 1,
                    rgba: ExternalPixels::Shared(rgba),
                    generate_mipmaps: false,
                    nearest: false,
                    last_touch: touch,
                },
            );
            self.external_bytes = self.external_bytes.saturating_add(new_bytes);
            id
        };
        self.external_generation = self.external_generation.wrapping_add(1);
        self.enforce_external_lru(&key);
        Some((id, width, height))
    }

    /// Replaces pixels of an existing external RGBA image in-place when dimensions match
    /// (avoiding per-frame heap reallocations for animated frames).
    pub fn replace_external_rgba_pixels(
        &mut self,
        key: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Option<(u64, u32, u32)> {
        let needed = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))?;
        if width == 0 || height == 0 || rgba.len() < needed {
            return None;
        }
        if let Some(existing) = self.external_images.get_mut(key) {
            self.external_touch_seq = self.external_touch_seq.saturating_add(1);
            existing.last_touch = self.external_touch_seq;
            existing.generation = existing.generation.saturating_add(1);
            existing.generate_mipmaps = false;
            if existing.width == width
                && existing.height == height
                && let ExternalPixels::Owned(ref mut buf) = existing.rgba
                && buf.len() == needed
            {
                buf.copy_from_slice(&rgba[..needed]);
                self.external_generation = self.external_generation.wrapping_add(1);
                return Some((existing.id, width, height));
            }
            let old_len = existing.rgba.len();
            existing.width = width;
            existing.height = height;
            existing.rgba = ExternalPixels::Owned(rgba[..needed].to_vec());
            let id = existing.id;
            self.external_bytes = self
                .external_bytes
                .saturating_sub(old_len)
                .saturating_add(needed);
            self.external_generation = self.external_generation.wrapping_add(1);
            self.enforce_external_lru(key);
            return Some((id, width, height));
        }
        self.external_touch_seq = self.external_touch_seq.saturating_add(1);
        let touch = self.external_touch_seq;
        let id = self.next_external_id;
        self.next_external_id = self.next_external_id.saturating_add(1);
        self.external_by_id.insert(id, key.to_string());
        self.external_images.insert(
            key.to_string(),
            ExternalImage {
                id,
                width,
                height,
                generation: 1,
                rgba: ExternalPixels::Owned(rgba[..needed].to_vec()),
                generate_mipmaps: false,
                nearest: false,
                last_touch: touch,
            },
        );
        self.external_bytes = self.external_bytes.saturating_add(needed);
        self.external_generation = self.external_generation.wrapping_add(1);
        self.enforce_external_lru(key);
        Some((id, width, height))
    }

    /// Removes an external texture by key, freeing its RAM budget and scheduling GPU cleanup.
    pub fn remove_external(&mut self, key: &str) -> bool {
        let Some(removed) = self.external_images.remove(key) else {
            return false;
        };
        self.external_by_id.remove(&removed.id);
        self.external_bytes = self.external_bytes.saturating_sub(removed.rgba.len());
        self.external_generation = self.external_generation.wrapping_add(1);
        true
    }

    /// Looks up an external texture's GPU ID, pixel dimensions, and full UV bounds without
    /// mutating LRU state or dirty generation.
    #[inline]
    pub fn get_external_uv(&self, key: &str) -> Option<ExternalUv> {
        self.external_images.get(key).map(|e| ExternalUv {
            tex_id: e.id,
            width: e.width,
            height: e.height,
            uv: [0.0, 0.0, 1.0, 1.0],
        })
    }

    /// Touches an external image's LRU timestamp (does NOT bump `external_generation`).
    pub fn touch_external(&mut self, key: &str) -> Option<(u64, u32, u32)> {
        let img = self.external_images.get_mut(key)?;
        self.external_touch_seq = self.external_touch_seq.saturating_add(1);
        img.last_touch = self.external_touch_seq;
        Some((img.id, img.width, img.height))
    }

    #[inline]
    pub fn peek_external_dims(&self, key: &str) -> Option<(u32, u32)> {
        self.external_images.get(key).map(|e| (e.width, e.height))
    }

    #[inline]
    pub fn has_external_id(&self, id: u64) -> bool {
        self.external_by_id.contains_key(&id)
    }

    pub fn external_entries(&self) -> impl Iterator<Item = &ExternalImage> {
        self.external_images.values()
    }

    // -----------------------------------------------------------------------
    // Shelf packing allocator
    // -----------------------------------------------------------------------

    fn shelf_bucket(h: u32) -> u32 {
        match h {
            1..=16 => 16,
            17..=24 => 24,
            25..=36 => 36,
            37..=48 => 48,
            49..=64 => 64,
            65..=96 => 96,
            97..=128 => 128,
            _ => h,
        }
    }

    fn allocate_slot(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        if w == 0 || h == 0 || w + 4 > self.width || h + 4 > self.height {
            return None;
        }
        let bucket = Self::shelf_bucket(h);
        let max_shelf_h = bucket.max(h.saturating_mul(2));
        let best_idx = self
            .shelves
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.height >= h && s.height <= max_shelf_h && s.cursor_x + w + 2 <= self.width
            })
            .min_by_key(|(_, s)| s.height)
            .map(|(i, _)| i);
        if let Some(idx) = best_idx {
            let s = &mut self.shelves[idx];
            let ox = s.cursor_x;
            let oy = s.y;
            s.cursor_x += w + 2;
            return Some((ox, oy));
        }

        let shelf_h = if self.next_shelf_y + bucket + 2 <= self.height {
            bucket
        } else if self.next_shelf_y + h + 2 <= self.height {
            h
        } else {
            self.overflowed = true;
            return None;
        };
        let oy = self.next_shelf_y;
        self.shelves.push(Shelf {
            y: oy,
            height: shelf_h,
            cursor_x: 2 + w + 2,
        });
        self.next_shelf_y += shelf_h + 2;
        Some((2, oy))
    }

    pub fn allocate_and_copy_alpha_mask(&mut self, w: u32, h: u32, mask: &[u8]) -> Option<AtlasEntry> {
        if mask.len() < (w as usize).saturating_mul(h as usize) {
            return None;
        }
        let (ox, oy) = self.allocate_slot(w, h)?;

        let atlas_w = self.width as usize;
        for row in 0..h as usize {
            let src_start = row * w as usize;
            let dst_start = ((oy as usize + row) * atlas_w + ox as usize) * 4;
            let dst = &mut self.pixels[dst_start..dst_start + w as usize * 4];
            for (px_dst, &a) in dst
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(&mask[src_start..src_start + w as usize])
            {
                *px_dst = [255, 255, 255, a];
            }
        }
        self.mark_dirty_rows(oy, h);

        Some(AtlasEntry {
            u0: ox as f32 / self.width as f32,
            v0: oy as f32 / self.height as f32,
            u1: (ox + w) as f32 / self.width as f32,
            v1: (oy + h) as f32 / self.height as f32,
            width: w,
            height: h,
        })
    }

    pub fn allocate_and_copy(&mut self, w: u32, h: u32, rgba: &[u8]) -> Option<AtlasEntry> {
        if rgba.len() < (w as usize).saturating_mul(h as usize).saturating_mul(4) {
            return None;
        }
        let (ox, oy) = self.allocate_slot(w, h)?;

        let atlas_w = self.width as usize;
        for row in 0..h as usize {
            let src_start = row * w as usize * 4;
            let dst_start = ((oy as usize + row) * atlas_w + ox as usize) * 4;
            self.pixels[dst_start..dst_start + w as usize * 4]
                .copy_from_slice(&rgba[src_start..src_start + w as usize * 4]);
        }
        self.mark_dirty_rows(oy, h);

        Some(AtlasEntry {
            u0: ox as f32 / self.width as f32,
            v0: oy as f32 / self.height as f32,
            u1: (ox + w) as f32 / self.width as f32,
            v1: (oy + h) as f32 / self.height as f32,
            width: w,
            height: h,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::CoreIcon;

    #[test]
    fn atlas_reuploads_all_used_rows_after_renderer_recreate() {
        let mut atlas = TextureAtlas::new(256, 256);
        assert!(
            atlas
                .insert_icon_alpha(CoreIcon::Search, 24, &vec![200u8; 24 * 24])
                .is_some()
        );
        assert!(
            atlas
                .insert_named_rgba("avatar", 32, 32, &vec![255u8; 32 * 32 * 4])
                .is_some()
        );
        let _ = atlas.take_dirty_region();
        assert_eq!(atlas.take_dirty_region(), None);

        atlas.mark_all_used_dirty();
        let region = atlas.take_dirty_region();
        assert_eq!(region, Some((0, atlas.used_height())));
        assert!(atlas.used_height() >= 36);
        assert!(atlas.get_icon(CoreIcon::Search, 24).is_some());
        assert!(atlas.get_named("avatar").is_some());
    }

    #[test]
    fn shelf_bucketing_packs_glyphs_separately_from_large_images() {
        let mut atlas = TextureAtlas::new(512, 512);
        let big = vec![128u8; 256 * 256 * 4];
        assert!(atlas.insert_named_rgba("photo", 256, 256, &big).is_some());
        let glyph = vec![255u8; 24 * 24];
        for i in 0..80u32 {
            assert!(
                atlas.upload_glyph_alpha(i as u64, 24, 24, &glyph).is_some(),
                "glyph {i} must fit cleanly"
            );
        }
        assert!(
            atlas.used_height() <= 390,
            "expected compact height-bucketed shelves <= 390, used={}",
            atlas.used_height()
        );
    }

    #[test]
    fn atlas_overflow_sets_flag_and_clears_cleanly() {
        let mut atlas = TextureAtlas::new(128, 128);
        let block = vec![255u8; 48 * 48];
        let mut filled = false;
        for _ in 0..16 {
            if atlas.allocate_and_copy_alpha_mask(48, 48, &block).is_none() {
                filled = true;
                break;
            }
        }
        assert!(filled);
        assert!(atlas.overflowed && atlas.needs_compaction());

        atlas.clear();
        assert!(!atlas.overflowed && !atlas.needs_compaction());
        assert!(
            atlas
                .allocate_and_copy_alpha_mask(24, 24, &vec![200u8; 24 * 24])
                .is_some()
        );
    }

    #[test]
    fn replace_external_rgba_pixels_reuses_buffer_and_bumps_generation() {
        let mut atlas = TextureAtlas::new(128, 128);
        let frame0 = vec![10u8; 4 * 4 * 4];
        let frame1 = vec![200u8; 4 * 4 * 4];
        let (id0, w0, h0) = atlas
            .replace_external_rgba_pixels("img:anim", 4, 4, &frame0)
            .expect("initial insert");
        assert_eq!((w0, h0), (4, 4));
        let (ptr_before, cap_before, gen0, ext_gen0) = {
            let e = atlas.external_images.get("img:anim").unwrap();
            (
                e.rgba.as_ptr(),
                e.rgba.capacity(),
                e.generation,
                atlas.external_generation(),
            )
        };
        assert_eq!(gen0, 1);

        let (id1, w1, h1) = atlas
            .replace_external_rgba_pixels("img:anim", 4, 4, &frame1)
            .expect("in-place replace");
        assert_eq!((id1, w1, h1), (id0, 4, 4));
        assert!(atlas.external_generation() > ext_gen0);
        let e = atlas.external_images.get("img:anim").unwrap();
        assert_eq!(e.generation, 2);
        assert_eq!(e.rgba.as_ptr(), ptr_before);
        assert_eq!(e.rgba.capacity(), cap_before);
        assert_eq!(&e.rgba[..4], &[200, 200, 200, 200]);
    }

    #[test]
    fn upsert_external_arc_is_zero_copy_and_remove_frees_budget() {
        let mut atlas = TextureAtlas::new(128, 128);
        let f0: Arc<[u8]> = Arc::from(vec![11u8; 4 * 4 * 4]);
        let f1: Arc<[u8]> = Arc::from(vec![222u8; 4 * 4 * 4]);
        let f0_ptr = f0.as_ptr();
        let f1_ptr = f1.as_ptr();

        let (id0, _, _) = atlas
            .upsert_external_arc("anim:shared", 4, 4, Arc::clone(&f0))
            .expect("insert shared");
        assert_eq!(
            atlas.external_images["anim:shared"].rgba.as_slice().as_ptr(),
            f0_ptr
        );
        let (id1, _, _) = atlas
            .upsert_external_arc("anim:shared", 4, 4, Arc::clone(&f1))
            .expect("replace shared");
        assert_eq!(id0, id1);
        assert_eq!(
            atlas.external_images["anim:shared"].rgba.as_slice().as_ptr(),
            f1_ptr
        );
        assert_eq!(atlas.external_bytes(), 64);

        let uv = atlas.get_external_uv("anim:shared").expect("uv");
        assert_eq!(uv.tex_id, id0);
        assert_eq!(uv.uv, [0.0, 0.0, 1.0, 1.0]);

        let gen_before_remove = atlas.external_generation();
        assert!(atlas.remove_external("anim:shared"));
        assert!(!atlas.remove_external("anim:shared"));
        assert_eq!(atlas.external_bytes(), 0);
        assert!(atlas.external_generation() > gen_before_remove);
    }

    #[test]
    fn upsert_external_encoded_image_decodes_and_scales_png() {
        let mut atlas = TextureAtlas::new(128, 128);
        let mut png_bytes = Vec::new();
        let img = image::RgbaImage::from_fn(24, 12, |x, y| {
            image::Rgba([(x * 10) as u8, (y * 20) as u8, 180, 255])
        });
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .expect("encode png");

        let (id, w, h) = atlas
            .upsert_external_encoded_image("bg:test", &png_bytes, 16)
            .expect("decode and upsert external png");
        assert!(id >= 1);
        assert!(w <= 16 && h <= 16 && w > 0 && h > 0);
        assert!(atlas.get_external_uv("bg:test").is_some());
        assert!(
            atlas
                .upsert_external_encoded_image("bg:bad", b"not an image", 16)
                .is_none()
        );
    }
}
