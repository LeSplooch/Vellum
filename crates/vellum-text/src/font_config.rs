//! Pluggable font configuration, bundled face registration, platform-targeted system fallbacks,
//! and per-family weight/italic capability snapping (`FamilyCapabilities`).
//!
//! `vellum-text` ships zero hardcoded application fonts: applications supply bundled TTF/OTF/TTC
//! bytes via [`FontConfig`] / [`FontFaceBytes`] or opt into system font discovery.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use cosmic_text::{Attrs, CacheKeyFlags, Family, Style, Weight, fontdb};

/// Targeted Android system fallback fonts loaded when `load_system_fonts` is enabled on Android,
/// avoiding full `/system/fonts` scans and huge CJK/variable fonts during cold start while
/// keeping UI symbols and fallback glyphs covered.
pub const ANDROID_TARGETED_FONT_PATHS: &[&str] = &[
    "/system/fonts/NotoSansSymbols-Regular-Subsetted.ttf",
    "/system/fonts/NotoSansSymbols-Regular-Subsetted2.ttf",
    "/system/fonts/RobotoStatic-Regular.ttf",
    "/system/fonts/Roboto-Regular.ttf",
];

/// Targeted iOS system fallback fonts loaded when `load_system_fonts` is enabled on iOS.
pub const IOS_TARGETED_FONT_PATHS: &[&str] = &[
    "/System/Library/Fonts/Core/SFUI.ttf",
    "/System/Library/Fonts/CoreAddition/AppleSymbols.ttf",
    "/System/Library/Fonts/Core/Helvetica.ttc",
];

/// Default system color emoji family names checked when no bundled CBDT emoji face is supplied.
pub const SYSTEM_COLOR_EMOJI_FAMILIES: &[&str] = &["Noto Color Emoji", "Apple Color Emoji"];

/// Owned or borrowed font face byte storage supporting zero-copy `&'static [u8]`, `Arc<[u8]>`,
/// `Cow<'static, [u8]>`, and `Vec<u8>` sources.
#[derive(Clone)]
pub enum FontData {
    Static(&'static [u8]),
    Shared(Arc<[u8]>),
    Owned(Vec<u8>),
}

impl FontData {
    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Static(b) => b,
            Self::Shared(a) => a.as_ref(),
            Self::Owned(v) => v.as_slice(),
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.as_bytes().len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.as_bytes().is_empty()
    }

    /// Converts into a `fontdb::Source::Binary` without cloning static or `Arc<[u8]>` buffers.
    pub(crate) fn to_fontdb_source(&self) -> fontdb::Source {
        match self {
            Self::Static(b) => fontdb::Source::Binary(Arc::new(*b)),
            Self::Shared(a) => fontdb::Source::Binary(Arc::new(Arc::clone(a))),
            Self::Owned(v) => fontdb::Source::Binary(Arc::new(v.clone())),
        }
    }
}

impl std::fmt::Debug for FontData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FontData")
            .field("len", &self.len())
            .finish()
    }
}

impl AsRef<[u8]> for FontData {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl From<&'static [u8]> for FontData {
    fn from(bytes: &'static [u8]) -> Self {
        Self::Static(bytes)
    }
}

impl From<Arc<[u8]>> for FontData {
    fn from(bytes: Arc<[u8]>) -> Self {
        Self::Shared(bytes)
    }
}

impl From<Vec<u8>> for FontData {
    fn from(bytes: Vec<u8>) -> Self {
        Self::Owned(bytes)
    }
}

impl From<Cow<'static, [u8]>> for FontData {
    fn from(bytes: Cow<'static, [u8]>) -> Self {
        match bytes {
            Cow::Borrowed(b) => Self::Static(b),
            Cow::Owned(v) => Self::Owned(v),
        }
    }
}

/// Logical font slot registered in [`FontConfig`] and [`FontRegistry`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FontSlot {
    Sans,
    Display,
    Serif,
    Mono,
    Hand,
    Custom(String),
}

/// Lightweight `Copy` font family selector embedded in [`crate::TextStyle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FontFamily {
    #[default]
    Sans,
    /// Display/HUD chrome family (headers, badges, tabs, kickers). Falls back to [`Self::Sans`]
    /// when no dedicated display font or [`FontSlotOverrides::display`] override is configured.
    Display,
    Serif,
    SerifItalic,
    Mono,
    Hand,
    Custom(&'static str),
}

/// Scoped per-slot [`FontFamily`] overrides applied on a [`crate::TextEngine`] without mutating
/// global [`FontRegistry`] defaults or flushing shaping/measurement caches.
///
/// Useful when an application renders a specialized sub-surface (such as a Space-JARVIS HUD deck)
/// in dedicated geometric display & tabular mono fonts while keeping body prose on its readable
/// humanist `Sans` face.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct FontSlotOverrides {
    pub sans: Option<FontFamily>,
    pub display: Option<FontFamily>,
    pub serif: Option<FontFamily>,
    pub mono: Option<FontFamily>,
    pub hand: Option<FontFamily>,
}

impl FontSlotOverrides {
    pub const fn new() -> Self {
        Self {
            sans: None,
            display: None,
            serif: None,
            mono: None,
            hand: None,
        }
    }

    pub const fn with_sans(mut self, family: FontFamily) -> Self {
        self.sans = Some(family);
        self
    }

    pub const fn with_display(mut self, family: FontFamily) -> Self {
        self.display = Some(family);
        self
    }

    pub const fn with_serif(mut self, family: FontFamily) -> Self {
        self.serif = Some(family);
        self
    }

    pub const fn with_mono(mut self, family: FontFamily) -> Self {
        self.mono = Some(family);
        self
    }

    pub const fn with_hand(mut self, family: FontFamily) -> Self {
        self.hand = Some(family);
        self
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.sans.is_none()
            && self.display.is_none()
            && self.serif.is_none()
            && self.mono.is_none()
            && self.hand.is_none()
    }

    #[inline]
    pub const fn resolve_family(&self, family: FontFamily) -> FontFamily {
        match family {
            FontFamily::Sans => match self.sans {
                Some(f) => f,
                None => family,
            },
            FontFamily::Display => match self.display {
                Some(f) => f,
                None => match self.sans {
                    Some(f) => f,
                    None => family,
                },
            },
            FontFamily::Serif => match self.serif {
                Some(f) => f,
                None => family,
            },
            FontFamily::SerifItalic => match self.serif {
                Some(FontFamily::Serif) | None => family,
                Some(f) => f,
            },
            FontFamily::Mono => match self.mono {
                Some(f) => f,
                None => family,
            },
            FontFamily::Hand => match self.hand {
                Some(f) => f,
                None => family,
            },
            FontFamily::Custom(_) => family,
        }
    }

    #[inline]
    pub const fn apply_to_style(&self, mut style: crate::layout_hit::TextStyle) -> crate::layout_hit::TextStyle {
        if self.is_empty() {
            return style;
        }
        if matches!(style.family, FontFamily::SerifItalic) && self.serif.is_some() {
            style.italic = true;
        }
        style.family = self.resolve_family(style.family);
        style
    }
}

impl FontFamily {
    /// Converts this lightweight selector into an owned [`FontSlot`].
    pub fn to_slot(self) -> FontSlot {
        match self {
            Self::Sans => FontSlot::Sans,
            Self::Display => FontSlot::Display,
            Self::Serif | Self::SerifItalic => FontSlot::Serif,
            Self::Mono => FontSlot::Mono,
            Self::Hand => FontSlot::Hand,
            Self::Custom(name) => FontSlot::Custom(name.to_string()),
        }
    }

    /// Computes a deterministic 64-bit hash key for layout/shaping cache keys.
    pub(crate) fn cache_hash(self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mix = |h: &mut u64, bytes: &[u8]| {
            for &b in bytes {
                *h ^= b as u64;
                *h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        match self {
            Self::Sans => mix(&mut h, &[0]),
            Self::Serif => mix(&mut h, &[1]),
            Self::SerifItalic => mix(&mut h, &[2]),
            Self::Mono => mix(&mut h, &[3]),
            Self::Hand => mix(&mut h, &[4]),
            Self::Custom(name) => {
                mix(&mut h, &[5]);
                mix(&mut h, name.as_bytes());
            }
            Self::Display => mix(&mut h, &[6]),
        }
        h
    }
}

/// App-supplied bundled TTF/OTF/TTC font bytes with optional slot binding, alias, or CBDT color
/// emoji role.
#[derive(Debug, Clone)]
pub struct FontFaceBytes {
    /// Raw TTF/OTF/TTC byte data (static slice, `Arc<[u8]>`, `Cow<'static, [u8]>`, or `Vec<u8>`).
    pub data: FontData,
    /// Optional semantic slot (`Sans`, `Serif`, `Mono`, `Hand`, or `Custom(...)`) bound to the
    /// family name extracted from this face.
    pub slot: Option<FontSlot>,
    /// Optional custom family alias mapped to the face's real fontdb family name.
    pub family_alias: Option<String>,
    /// Marks this face as a bundled CBDT color emoji font. When present, any system copy of the
    /// same emoji family (e.g. COLRv1 `Noto Color Emoji`) is removed so it cannot shadow it.
    pub is_color_emoji: bool,
}

impl FontFaceBytes {
    /// Creates a new face registration from any [`FontData`] source (`&'static [u8]`, `Arc<[u8]>`,
    /// `Cow<'static, [u8]>`, or `Vec<u8>`).
    pub fn new(data: impl Into<FontData>) -> Self {
        Self {
            data: data.into(),
            slot: None,
            family_alias: None,
            is_color_emoji: false,
        }
    }

    /// Creates a face registration from a static byte slice (e.g. `include_bytes!`).
    pub fn from_static(bytes: &'static [u8]) -> Self {
        Self::new(FontData::Static(bytes))
    }

    /// Creates a face registration from a shared `Arc<[u8]>` buffer without copying.
    pub fn from_arc(bytes: Arc<[u8]>) -> Self {
        Self::new(FontData::Shared(bytes))
    }

    /// Creates a face registration from a `Cow<'static, [u8]>`.
    pub fn from_cow(bytes: Cow<'static, [u8]>) -> Self {
        Self::new(FontData::from(bytes))
    }

    /// Creates a face registration from an owned `Vec<u8>`.
    pub fn from_vec(bytes: Vec<u8>) -> Self {
        Self::new(FontData::Owned(bytes))
    }

    /// Binds this face's family to a logical [`FontSlot`].
    pub fn with_slot(mut self, slot: FontSlot) -> Self {
        self.slot = Some(slot);
        self
    }

    /// Registers an alias pointing to this face's discovered family name.
    pub fn with_alias(mut self, alias: impl Into<String>) -> Self {
        self.family_alias = Some(alias.into());
        self
    }

    /// Marks this face as a bundled CBDT color emoji font.
    pub fn as_color_emoji(mut self) -> Self {
        self.is_color_emoji = true;
        self
    }
}

/// Complete pluggable font configuration passed to [`crate::TextEngine::new`].
#[derive(Debug, Clone)]
pub struct FontConfig {
    /// Whether to load platform system fonts (desktop full scan; Android/iOS targeted paths).
    /// Defaults to `true`. Set to `false` via [`FontConfig::bundled_only`] for deterministic
    /// headless testing or isolated environments.
    pub load_system_fonts: bool,
    /// BCP-47 locale passed to `cosmic_text::FontSystem` (defaults to `"en-US"`).
    pub locale: String,
    /// Preferred family name for [`FontSlot::Sans`] (falls back to generic sans-serif if unset).
    pub default_sans_name: Option<String>,
    /// Preferred family name for [`FontSlot::Display`] (falls back to [`FontSlot::Sans`] if unset).
    pub default_display_name: Option<String>,
    /// Preferred family name for [`FontSlot::Serif`] (falls back to generic serif if unset).
    pub default_serif_name: Option<String>,
    /// Preferred family name for [`FontSlot::Mono`] (falls back to generic monospace if unset).
    pub default_mono_name: Option<String>,
    /// Preferred family name for [`FontSlot::Hand`] (falls back to generic cursive if unset).
    pub default_hand_name: Option<String>,
    /// App-supplied bundled font faces loaded prior to any system fonts.
    pub bundled_faces: Vec<FontFaceBytes>,
    /// Optional bundled CBDT color emoji font bytes.
    pub color_emoji_bytes: Option<FontData>,
    /// Optional explicit color emoji family name override.
    pub color_emoji_family: Option<String>,
    /// Extra targeted font file paths to load when `load_system_fonts` is enabled.
    pub system_font_paths: Vec<String>,
    /// Case-insensitive family name substrings to skip/remove from scanned system fonts
    /// (bundled faces are never skipped).
    pub skip_family_substrings: Vec<String>,
}

impl Default for FontConfig {
    fn default() -> Self {
        Self::new()
    }
}

impl FontConfig {
    /// Creates a default configuration with system font discovery enabled.
    pub fn new() -> Self {
        Self {
            load_system_fonts: true,
            locale: "en-US".to_string(),
            default_sans_name: None,
            default_display_name: None,
            default_serif_name: None,
            default_mono_name: None,
            default_hand_name: None,
            bundled_faces: Vec::new(),
            color_emoji_bytes: None,
            color_emoji_family: None,
            system_font_paths: Vec::new(),
            skip_family_substrings: Vec::new(),
        }
    }

    /// Creates a deterministic configuration with `load_system_fonts = false` (no system font scan).
    pub fn bundled_only() -> Self {
        Self {
            load_system_fonts: false,
            ..Self::new()
        }
    }

    pub fn with_system_fonts(mut self, enabled: bool) -> Self {
        self.load_system_fonts = enabled;
        self
    }

    pub fn with_locale(mut self, locale: impl Into<String>) -> Self {
        self.locale = locale.into();
        self
    }

    pub fn with_sans_name(mut self, name: impl Into<String>) -> Self {
        self.default_sans_name = Some(name.into());
        self
    }

    pub fn with_display_name(mut self, name: impl Into<String>) -> Self {
        self.default_display_name = Some(name.into());
        self
    }

    pub fn with_serif_name(mut self, name: impl Into<String>) -> Self {
        self.default_serif_name = Some(name.into());
        self
    }

    pub fn with_mono_name(mut self, name: impl Into<String>) -> Self {
        self.default_mono_name = Some(name.into());
        self
    }

    pub fn with_hand_name(mut self, name: impl Into<String>) -> Self {
        self.default_hand_name = Some(name.into());
        self
    }

    /// Appends an app-bundled font face.
    pub fn with_face(mut self, face: FontFaceBytes) -> Self {
        self.bundled_faces.push(face);
        self
    }

    /// Appends bundled font bytes bound directly to a [`FontSlot`].
    pub fn with_slot_bytes(mut self, slot: FontSlot, data: impl Into<FontData>) -> Self {
        self.bundled_faces
            .push(FontFaceBytes::new(data).with_slot(slot));
        self
    }

    /// Supplies a bundled CBDT color emoji font.
    pub fn with_color_emoji_bytes(mut self, data: impl Into<FontData>) -> Self {
        self.color_emoji_bytes = Some(data.into());
        self
    }

    /// Overrides the preferred color emoji family name.
    pub fn with_color_emoji_family(mut self, family: impl Into<String>) -> Self {
        self.color_emoji_family = Some(family.into());
        self
    }

    /// Adds a targeted system font file path to attempt loading when `load_system_fonts` is true.
    pub fn with_system_font_path(mut self, path: impl Into<String>) -> Self {
        self.system_font_paths.push(path.into());
        self
    }

    /// Adds a case-insensitive family substring to exclude from system font scanning.
    pub fn with_skip_family_substring(mut self, substring: impl Into<String>) -> Self {
        self.skip_family_substrings.push(substring.into());
        self
    }
}

/// Resolved style/weight/synthetic-italic selection produced by [`FamilyCapabilities`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedFaceAttrs {
    pub style: Style,
    pub weight: u16,
    pub fake_italic: bool,
}

/// Available normal and italic weights for a single font family inside `fontdb`.
///
/// `cosmic-text` 0.12 filters candidate faces strictly by exact `face.style == attrs.style` and
/// exact `font_weight_diff == 0`. Requesting `Style::Italic` or `Weight(700)` on a family that
/// only ships Regular (400) causes `cosmic-text` to drop the requested family and fall back to an
/// unrelated system font. [`FamilyCapabilities`] snaps weights to the nearest available face and
/// synthesizes italic via [`CacheKeyFlags::FAKE_ITALIC`] when no real italic face exists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FamilyCapabilities {
    pub normal_weights: Vec<u16>,
    pub italic_weights: Vec<u16>,
}

impl FamilyCapabilities {
    /// Inspects `db` for all faces belonging to `family_name` and records sorted weight lists.
    pub fn from_db(db: &fontdb::Database, family_name: &str) -> Self {
        let mut normal_weights = Vec::new();
        let mut italic_weights = Vec::new();
        for face in db.faces() {
            if face.families.iter().any(|(n, _)| n == family_name) {
                let w = face.weight.0;
                match face.style {
                    Style::Normal => {
                        if !normal_weights.contains(&w) {
                            normal_weights.push(w);
                        }
                    }
                    Style::Italic | Style::Oblique => {
                        if !italic_weights.contains(&w) {
                            italic_weights.push(w);
                        }
                    }
                }
            }
        }
        normal_weights.sort_unstable();
        italic_weights.sort_unstable();
        Self {
            normal_weights,
            italic_weights,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.normal_weights.is_empty() && self.italic_weights.is_empty()
    }

    /// Returns the weight in `weights` closest to `target` (tie-breaking toward lighter weight),
    /// or `target` when `weights` is empty.
    pub fn nearest_weight(weights: &[u16], target: u16) -> u16 {
        weights
            .iter()
            .copied()
            .min_by_key(|&w| (w.abs_diff(target), w))
            .unwrap_or(target)
    }

    /// Snaps requested `(want_weight, want_italic)` to a real face present in this family,
    /// enabling `fake_italic` only when synthesizing italic on a `Style::Normal` face.
    pub fn resolve(&self, want_weight: u16, want_italic: bool) -> ResolvedFaceAttrs {
        if want_italic {
            if !self.italic_weights.is_empty() {
                ResolvedFaceAttrs {
                    style: Style::Italic,
                    weight: Self::nearest_weight(&self.italic_weights, want_weight),
                    fake_italic: false,
                }
            } else if !self.normal_weights.is_empty() {
                ResolvedFaceAttrs {
                    style: Style::Normal,
                    weight: Self::nearest_weight(&self.normal_weights, want_weight),
                    fake_italic: true,
                }
            } else {
                ResolvedFaceAttrs {
                    style: Style::Italic,
                    weight: want_weight,
                    fake_italic: false,
                }
            }
        } else if !self.normal_weights.is_empty() {
            ResolvedFaceAttrs {
                style: Style::Normal,
                weight: Self::nearest_weight(&self.normal_weights, want_weight),
                fake_italic: false,
            }
        } else if !self.italic_weights.is_empty() {
            ResolvedFaceAttrs {
                style: Style::Italic,
                weight: Self::nearest_weight(&self.italic_weights, want_weight),
                fake_italic: false,
            }
        } else {
            ResolvedFaceAttrs {
                style: Style::Normal,
                weight: want_weight,
                fake_italic: false,
            }
        }
    }
}

/// Resolved font family bindings, aliases, and [`FamilyCapabilities`] built from [`FontConfig`].
#[derive(Debug, Clone, Default)]
pub struct FontRegistry {
    sans_family: Option<String>,
    display_family: Option<String>,
    serif_family: Option<String>,
    mono_family: Option<String>,
    hand_family: Option<String>,
    emoji_family: Option<String>,
    aliases: HashMap<String, String>,
    capabilities: HashMap<String, FamilyCapabilities>,
    bundled_face_count: usize,
    system_fonts_loaded: bool,
}

fn family_name_of_first_new_face(db: &fontdb::Database, count_before: usize) -> Option<String> {
    db.faces()
        .nth(count_before)
        .and_then(|f| f.families.first().map(|(name, _)| name.clone()))
}

fn db_has_family(db: &fontdb::Database, family_name: &str) -> bool {
    db.faces()
        .any(|f| f.families.iter().any(|(n, _)| n == family_name))
}

fn query_generic_family_name(db: &fontdb::Database, generic: Family<'_>) -> Option<String> {
    let id = db.query(&fontdb::Query {
        families: &[generic],
        ..fontdb::Query::default()
    })?;
    db.face(id)
        .and_then(|f| f.families.first().map(|(name, _)| name.clone()))
}

impl FontRegistry {
    /// Builds a [`FontRegistry`] and populated `fontdb::Database` from `config`.
    pub fn build(config: &FontConfig) -> (Self, fontdb::Database) {
        let mut db = fontdb::Database::new();
        let mut registry = Self {
            system_fonts_loaded: config.load_system_fonts,
            ..Self::default()
        };

        let mut bundled_ids: Vec<fontdb::ID> = Vec::new();
        let mut bundled_emoji_ids: Vec<fontdb::ID> = Vec::new();
        let mut bundled_emoji_families: Vec<String> = Vec::new();

        // 1. Load app-supplied bundled faces first so they take precedence over system fonts.
        for face in &config.bundled_faces {
            if face.data.is_empty() {
                continue;
            }
            let before = db.faces().count();
            db.load_font_source(face.data.to_fontdb_source());
            let new_ids: Vec<fontdb::ID> = db.faces().skip(before).map(|f| f.id).collect();
            if new_ids.is_empty() {
                continue;
            }
            bundled_ids.extend_from_slice(&new_ids);
            registry.bundled_face_count += new_ids.len();

            if let Some(fam) = family_name_of_first_new_face(&db, before) {
                if let Some(ref alias) = face.family_alias {
                    registry.aliases.insert(alias.clone(), fam.clone());
                }
                if let Some(ref slot) = face.slot {
                    registry.bind_slot_if_unset(slot, &fam);
                }
                if face.is_color_emoji {
                    bundled_emoji_ids.extend_from_slice(&new_ids);
                    if !bundled_emoji_families.contains(&fam) {
                        bundled_emoji_families.push(fam.clone());
                    }
                    if registry.emoji_family.is_none() {
                        registry.emoji_family = Some(fam);
                    }
                }
            }
        }

        // 2. Load optional top-level CBDT color emoji face bytes.
        if let Some(ref emoji_data) = config.color_emoji_bytes
            && !emoji_data.is_empty()
        {
            let before = db.faces().count();
            db.load_font_source(emoji_data.to_fontdb_source());
            let new_ids: Vec<fontdb::ID> = db.faces().skip(before).map(|f| f.id).collect();
            if !new_ids.is_empty() {
                bundled_ids.extend_from_slice(&new_ids);
                bundled_emoji_ids.extend_from_slice(&new_ids);
                registry.bundled_face_count += new_ids.len();
                if let Some(fam) = family_name_of_first_new_face(&db, before) {
                    if !bundled_emoji_families.contains(&fam) {
                        bundled_emoji_families.push(fam.clone());
                    }
                    registry.emoji_family = Some(fam);
                }
            }
        }

        // 3. Load system fallback fonts when enabled, using targeted system paths on mobile.
        if config.load_system_fonts {
            #[cfg(all(
                not(target_arch = "wasm32"),
                not(any(target_os = "android", target_os = "ios"))
            ))]
            {
                db.load_system_fonts();
                for path in &config.system_font_paths {
                    let _ = db.load_font_file(path);
                }
            }
            #[cfg(target_os = "android")]
            {
                for path in ANDROID_TARGETED_FONT_PATHS {
                    let _ = db.load_font_file(path);
                }
                for path in &config.system_font_paths {
                    let _ = db.load_font_file(path);
                }
            }
            #[cfg(target_os = "ios")]
            {
                for path in IOS_TARGETED_FONT_PATHS {
                    let _ = db.load_font_file(path);
                }
                for path in &config.system_font_paths {
                    let _ = db.load_font_file(path);
                }
            }

            // Drop unwanted system faces (never dropping app-bundled faces).
            if !config.skip_family_substrings.is_empty() {
                let needles: Vec<String> = config
                    .skip_family_substrings
                    .iter()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_ascii_lowercase())
                    .collect();
                if !needles.is_empty() {
                    let drop_ids: Vec<fontdb::ID> = db
                        .faces()
                        .filter(|f| {
                            !bundled_ids.contains(&f.id)
                                && f.families.iter().any(|(name, _)| {
                                    let low = name.to_ascii_lowercase();
                                    needles.iter().any(|n| low.contains(n))
                                })
                        })
                        .map(|f| f.id)
                        .collect();
                    for id in drop_ids {
                        db.remove_face(id);
                    }
                }
            }
        }

        // 4. Prevent system COLRv1 copies of Noto Color Emoji (or matching bundled emoji family)
        // from shadowing bundled CBDT color emoji faces.
        if !bundled_emoji_ids.is_empty() {
            let shadow_ids: Vec<fontdb::ID> = db
                .faces()
                .filter(|f| {
                    !bundled_emoji_ids.contains(&f.id)
                        && f.families.iter().any(|(name, _)| {
                            name.eq_ignore_ascii_case("Noto Color Emoji")
                                || bundled_emoji_families
                                    .iter()
                                    .any(|bf| name.eq_ignore_ascii_case(bf))
                        })
                })
                .map(|f| f.id)
                .collect();
            for id in shadow_ids {
                db.remove_face(id);
            }
        } else if let Some(ref explicit_emoji) = config.color_emoji_family {
            if db_has_family(&db, explicit_emoji) {
                registry.emoji_family = Some(explicit_emoji.clone());
            }
        } else if registry.emoji_family.is_none() {
            for target in SYSTEM_COLOR_EMOJI_FAMILIES {
                if let Some(found) = db.faces().find_map(|f| {
                    f.families
                        .iter()
                        .find(|(name, _)| name.eq_ignore_ascii_case(target))
                        .map(|(name, _)| name.clone())
                }) {
                    registry.emoji_family = Some(found);
                    break;
                }
            }
        }

        // 5. Resolve configured slot family names (explicit config overrides bundled slot if found).
        registry.sans_family = resolve_slot_name(
            &db,
            config.default_sans_name.as_deref(),
            registry.sans_family.as_deref(),
            &registry.aliases,
            Some(Family::SansSerif),
        );
        registry.display_family = resolve_slot_name(
            &db,
            config.default_display_name.as_deref(),
            registry.display_family.as_deref(),
            &registry.aliases,
            None,
        );
        registry.serif_family = resolve_slot_name(
            &db,
            config.default_serif_name.as_deref(),
            registry.serif_family.as_deref(),
            &registry.aliases,
            Some(Family::Serif),
        );
        registry.mono_family = resolve_slot_name(
            &db,
            config.default_mono_name.as_deref(),
            registry.mono_family.as_deref(),
            &registry.aliases,
            Some(Family::Monospace),
        );
        registry.hand_family = resolve_slot_name(
            &db,
            config.default_hand_name.as_deref(),
            registry.hand_family.as_deref(),
            &registry.aliases,
            Some(Family::Cursive),
        );

        // Configure fontdb generic defaults to match resolved slot families.
        if let Some(ref sans) = registry.sans_family {
            db.set_sans_serif_family(sans);
        }
        if let Some(ref serif) = registry.serif_family {
            db.set_serif_family(serif);
        }
        if let Some(ref mono) = registry.mono_family {
            db.set_monospace_family(mono);
        }
        if let Some(ref hand) = registry.hand_family {
            db.set_cursive_family(hand);
        }

        // 6. Compute FamilyCapabilities for every resolved slot, alias target, and bundled family.
        registry.rebuild_capabilities(&db);

        (registry, db)
    }

    fn bind_slot_if_unset(&mut self, slot: &FontSlot, family_name: &str) {
        match slot {
            FontSlot::Sans => {
                if self.sans_family.is_none() {
                    self.sans_family = Some(family_name.to_string());
                }
            }
            FontSlot::Display => {
                if self.display_family.is_none() {
                    self.display_family = Some(family_name.to_string());
                }
            }
            FontSlot::Serif => {
                if self.serif_family.is_none() {
                    self.serif_family = Some(family_name.to_string());
                }
            }
            FontSlot::Mono => {
                if self.mono_family.is_none() {
                    self.mono_family = Some(family_name.to_string());
                }
            }
            FontSlot::Hand => {
                if self.hand_family.is_none() {
                    self.hand_family = Some(family_name.to_string());
                }
            }
            FontSlot::Custom(alias) => {
                self.aliases
                    .entry(alias.clone())
                    .or_insert_with(|| family_name.to_string());
            }
        }
    }

    fn rebuild_capabilities(&mut self, db: &fontdb::Database) {
        self.capabilities.clear();
        let mut names: Vec<String> = Vec::new();
        for n in [
            &self.sans_family,
            &self.display_family,
            &self.serif_family,
            &self.mono_family,
            &self.hand_family,
            &self.emoji_family,
        ]
        .into_iter()
        .flatten()
        {
            names.push(n.clone());
        }
        for target in self.aliases.values() {
            names.push(target.clone());
        }
        for face in db.faces() {
            if let Some((n, _)) = face.families.first()
                && self.bundled_face_count > 0
                && names.len() < 128
                && !names.contains(n)
            {
                names.push(n.clone());
            }
        }
        for name in names {
            if let std::collections::hash_map::Entry::Vacant(entry) =
                self.capabilities.entry(name)
            {
                let caps = FamilyCapabilities::from_db(db, entry.key());
                if !caps.is_empty() {
                    entry.insert(caps);
                }
            }
        }
    }

    /// Dynamically registers an additional bundled face into `db` and refreshes capabilities.
    pub fn register_face(
        &mut self,
        db: &mut fontdb::Database,
        face: &FontFaceBytes,
    ) -> Option<String> {
        if face.data.is_empty() {
            return None;
        }
        let before = db.faces().count();
        db.load_font_source(face.data.to_fontdb_source());
        let added = db.faces().count().saturating_sub(before);
        if added == 0 {
            return None;
        }
        self.bundled_face_count += added;
        let fam = family_name_of_first_new_face(db, before)?;
        if let Some(ref alias) = face.family_alias {
            self.aliases.insert(alias.clone(), fam.clone());
        }
        if let Some(ref slot) = face.slot {
            match slot {
                FontSlot::Sans => {
                    self.sans_family = Some(fam.clone());
                    db.set_sans_serif_family(&fam);
                }
                FontSlot::Display => {
                    self.display_family = Some(fam.clone());
                }
                FontSlot::Serif => {
                    self.serif_family = Some(fam.clone());
                    db.set_serif_family(&fam);
                }
                FontSlot::Mono => {
                    self.mono_family = Some(fam.clone());
                    db.set_monospace_family(&fam);
                }
                FontSlot::Hand => {
                    self.hand_family = Some(fam.clone());
                    db.set_cursive_family(&fam);
                }
                FontSlot::Custom(alias) => {
                    self.aliases.insert(alias.clone(), fam.clone());
                }
            }
        }
        if face.is_color_emoji {
            self.emoji_family = Some(fam.clone());
        }
        let caps = FamilyCapabilities::from_db(db, &fam);
        if !caps.is_empty() {
            self.capabilities.insert(fam.clone(), caps);
        }
        Some(fam)
    }

    /// Resolves a [`FontFamily`], `weight`, and `italic` flag into `cosmic-text` [`Attrs`] with
    /// exact weight/italic snapping via [`FamilyCapabilities`].
    pub fn resolve_attrs<'a>(
        &'a self,
        family: FontFamily,
        weight: u16,
        italic: bool,
    ) -> Attrs<'a> {
        let want_italic = italic || family == FontFamily::SerifItalic;
        let (resolved_name, generic_fallback): (Option<&'a str>, Family<'a>) = match family {
            FontFamily::Sans => (self.sans_family.as_deref(), Family::SansSerif),
            FontFamily::Display => (
                self.display_family
                    .as_deref()
                    .or(self.sans_family.as_deref()),
                Family::SansSerif,
            ),
            FontFamily::Serif | FontFamily::SerifItalic => {
                (self.serif_family.as_deref(), Family::Serif)
            }
            FontFamily::Mono => (self.mono_family.as_deref(), Family::Monospace),
            FontFamily::Hand => (self.hand_family.as_deref(), Family::Cursive),
            FontFamily::Custom(name) => {
                let mapped = self.aliases.get(name).map(String::as_str).unwrap_or(name);
                if self.capabilities.contains_key(mapped) {
                    (Some(mapped), Family::Name(mapped))
                } else {
                    (None, Family::Name(mapped))
                }
            }
        };

        let (ct_family, resolved) = if let Some(name) = resolved_name {
            let caps = self.capabilities.get(name);
            let res = caps
                .map(|c| c.resolve(weight, want_italic))
                .unwrap_or(ResolvedFaceAttrs {
                    style: if want_italic {
                        Style::Italic
                    } else {
                        Style::Normal
                    },
                    weight,
                    fake_italic: false,
                });
            (Family::Name(name), res)
        } else {
            (
                generic_fallback,
                ResolvedFaceAttrs {
                    style: if want_italic {
                        Style::Italic
                    } else {
                        Style::Normal
                    },
                    weight,
                    fake_italic: false,
                },
            )
        };

        let mut attrs = Attrs::new()
            .family(ct_family)
            .style(resolved.style)
            .weight(Weight(resolved.weight));
        if resolved.fake_italic {
            attrs = attrs.cache_key_flags(CacheKeyFlags::FAKE_ITALIC);
        }
        attrs
    }

    #[inline]
    pub fn sans_family(&self) -> Option<&str> {
        self.sans_family.as_deref()
    }

    #[inline]
    pub fn display_family(&self) -> Option<&str> {
        self.display_family
            .as_deref()
            .or(self.sans_family.as_deref())
    }

    #[inline]
    pub fn serif_family(&self) -> Option<&str> {
        self.serif_family.as_deref()
    }

    #[inline]
    pub fn mono_family(&self) -> Option<&str> {
        self.mono_family.as_deref()
    }

    #[inline]
    pub fn hand_family(&self) -> Option<&str> {
        self.hand_family.as_deref()
    }

    #[inline]
    pub fn emoji_family(&self) -> Option<&str> {
        self.emoji_family.as_deref()
    }

    /// Returns the resolved family name for a [`FontSlot`], if bound.
    pub fn slot_family(&self, slot: &FontSlot) -> Option<&str> {
        match slot {
            FontSlot::Sans => self.sans_family(),
            FontSlot::Display => self.display_family(),
            FontSlot::Serif => self.serif_family(),
            FontSlot::Mono => self.mono_family(),
            FontSlot::Hand => self.hand_family(),
            FontSlot::Custom(name) => self
                .aliases
                .get(name)
                .map(String::as_str)
                .or_else(|| self.capabilities.get_key_value(name).map(|(k, _)| k.as_str())),
        }
    }

    /// Returns the recorded [`FamilyCapabilities`] for a family name or registered alias.
    pub fn capabilities_for(&self, family_or_alias: &str) -> Option<&FamilyCapabilities> {
        let target = self
            .aliases
            .get(family_or_alias)
            .map(String::as_str)
            .unwrap_or(family_or_alias);
        self.capabilities.get(target)
    }

    #[inline]
    pub fn bundled_face_count(&self) -> usize {
        self.bundled_face_count
    }

    #[inline]
    pub fn system_fonts_loaded(&self) -> bool {
        self.system_fonts_loaded
    }
}

fn resolve_slot_name(
    db: &fontdb::Database,
    explicit: Option<&str>,
    bundled: Option<&str>,
    aliases: &HashMap<String, String>,
    generic: Option<Family<'_>>,
) -> Option<String> {
    if let Some(name) = explicit {
        let target = aliases.get(name).map(String::as_str).unwrap_or(name);
        if db_has_family(db, target) {
            return Some(target.to_string());
        }
    }
    if let Some(name) = bundled
        && db_has_family(db, name)
    {
        return Some(name.to_string());
    }
    if let Some(gen_fam) = generic {
        return query_generic_family_name(db, gen_fam);
    }
    None
}
