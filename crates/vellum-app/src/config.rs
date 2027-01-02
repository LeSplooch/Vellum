//! Application configuration, multi-window descriptors, custom event-loop messages,
//! and thread-safe [`WakeProxy`] handles for waking a sleeping Vellum runner.

use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vellum_core::{ColorScheme, Rect, Size};
use vellum_text::FontConfig;
use winit::event_loop::EventLoopProxy;

/// Default logical initial window dimensions.
pub const DEFAULT_INITIAL_SIZE: Size = Size::new(1280.0, 760.0);
/// Default logical minimum window dimensions.
pub const DEFAULT_MIN_SIZE: Size = Size::new(360.0, 560.0);
/// Default square texture atlas dimension in pixels.
pub const DEFAULT_ATLAS_SIZE: u32 = 2048;
/// Default ambient/continuous FX pacing cadence in Hertz.
pub const DEFAULT_CONTINUOUS_FX_HZ: f32 = 30.0;

/// Top-level configuration for launching a Vellum application.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Window title displayed in the OS titlebar and taskbar.
    pub title: String,
    /// Initial logical window size `(width, height)` in dp.
    pub initial_size: Size,
    /// Optional minimum logical window size `(width, height)` in dp.
    pub min_size: Option<Size>,
    /// Optional maximum logical window size `(width, height)` in dp.
    pub max_size: Option<Size>,
    /// Whether the user can resize the primary window.
    pub resizable: bool,
    /// Whether OS window decorations (titlebar and borders) are enabled.
    pub decorations: bool,
    /// Whether the swapchain and OS window allow alpha transparency.
    pub transparent: bool,
    /// Optional window icon encoded as `(width, height, rgba8_pixels)`.
    pub icon_rgba: Option<(u32, u32, Vec<u8>)>,
    /// Launch desktop windows inactive and minimized (used for background relaunches).
    pub start_unfocused: bool,
    /// Requested square texture atlas dimension in pixels (clamped to device limits at init).
    pub atlas_size: u32,
    /// When `true`, multi-touch pinch gestures (2+ simultaneous fingers) are suppressed.
    pub suppress_pinch_zoom: bool,
    /// When `true`, unchanged idle frames are skipped (`ControlFlow::Wait`, 0 FPS idle).
    pub dirty_frame_skip: bool,
    /// Cadence in Hz used while `continuous_fx` is active (defaults to `30.0` Hz).
    pub continuous_fx_hz: f32,
    /// Enables auxiliary/secondary window spawning via [`WindowSpec`].
    pub multi_window: bool,
    /// Pluggable font discovery, bundled face, and fallback configuration for [`vellum_text::TextEngine`].
    #[serde(skip)]
    pub font_config: FontConfig,
    /// Embedded Vellum DevTools & MCP live bridge configuration (off by default unless
    /// explicitly enabled or `VELLUM_DEVTOOLS=1` is set in the environment).
    #[cfg(feature = "devtools")]
    #[serde(default)]
    pub devtools: vellum_devtools::DevtoolsConfig,
}

fn font_config_eq(a: &FontConfig, b: &FontConfig) -> bool {
    a.load_system_fonts == b.load_system_fonts
        && a.locale == b.locale
        && a.default_sans_name == b.default_sans_name
        && a.default_serif_name == b.default_serif_name
        && a.default_mono_name == b.default_mono_name
        && a.default_hand_name == b.default_hand_name
        && a.color_emoji_family == b.color_emoji_family
        && a.system_font_paths == b.system_font_paths
        && a.skip_family_substrings == b.skip_family_substrings
        && a.color_emoji_bytes.as_ref().map(|d| d.as_bytes())
            == b.color_emoji_bytes.as_ref().map(|d| d.as_bytes())
        && a.bundled_faces.len() == b.bundled_faces.len()
        && a.bundled_faces
            .iter()
            .zip(b.bundled_faces.iter())
            .all(|(fa, fb)| {
                fa.data.as_bytes() == fb.data.as_bytes()
                    && fa.slot == fb.slot
                    && fa.family_alias == fb.family_alias
                    && fa.is_color_emoji == fb.is_color_emoji
            })
}

impl PartialEq for AppConfig {
    fn eq(&self, other: &Self) -> bool {
        self.title == other.title
            && self.initial_size == other.initial_size
            && self.min_size == other.min_size
            && self.max_size == other.max_size
            && self.resizable == other.resizable
            && self.decorations == other.decorations
            && self.transparent == other.transparent
            && self.icon_rgba == other.icon_rgba
            && self.start_unfocused == other.start_unfocused
            && self.atlas_size == other.atlas_size
            && self.suppress_pinch_zoom == other.suppress_pinch_zoom
            && self.dirty_frame_skip == other.dirty_frame_skip
            && self.continuous_fx_hz == other.continuous_fx_hz
            && self.multi_window == other.multi_window
            && font_config_eq(&self.font_config, &other.font_config)
            && {
                #[cfg(feature = "devtools")]
                {
                    self.devtools == other.devtools
                }
                #[cfg(not(feature = "devtools"))]
                {
                    true
                }
            }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            title: String::from("Vellum App"),
            initial_size: DEFAULT_INITIAL_SIZE,
            min_size: Some(DEFAULT_MIN_SIZE),
            max_size: None,
            resizable: true,
            decorations: true,
            transparent: false,
            icon_rgba: None,
            start_unfocused: false,
            atlas_size: DEFAULT_ATLAS_SIZE,
            suppress_pinch_zoom: false,
            dirty_frame_skip: true,
            continuous_fx_hz: DEFAULT_CONTINUOUS_FX_HZ,
            multi_window: false,
            font_config: FontConfig::default(),
            #[cfg(feature = "devtools")]
            devtools: vellum_devtools::DevtoolsConfig::default(),
        }
    }
}

impl AppConfig {
    /// Creates an [`AppConfig`] with the given window `title` and framework defaults.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// Sets the window title.
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Sets the initial logical window size.
    pub fn with_initial_size(mut self, size: impl Into<Size>) -> Self {
        self.initial_size = size.into();
        self
    }

    /// Sets the optional minimum logical window size.
    pub fn with_min_size(mut self, min_size: Option<Size>) -> Self {
        self.min_size = min_size;
        self
    }

    /// Sets the optional maximum logical window size.
    pub fn with_max_size(mut self, max_size: Option<Size>) -> Self {
        self.max_size = max_size;
        self
    }

    /// Configures whether the primary window is resizable.
    pub fn with_resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Configures whether OS window decorations are shown.
    pub fn with_decorations(mut self, decorations: bool) -> Self {
        self.decorations = decorations;
        self
    }

    /// Configures whether the window surface requests transparency.
    pub fn with_transparent(mut self, transparent: bool) -> Self {
        self.transparent = transparent;
        self
    }

    /// Sets the RGBA8 window icon as `(width, height, rgba_bytes)`.
    pub fn with_icon_rgba(mut self, width: u32, height: u32, rgba: Vec<u8>) -> Self {
        self.icon_rgba = Some((width, height, rgba));
        self
    }

    /// Launches the desktop window unfocused and minimized under [`crate::StartupFocusGuard`].
    pub fn with_start_unfocused(mut self, start_unfocused: bool) -> Self {
        self.start_unfocused = start_unfocused;
        self
    }

    /// Sets the requested square texture atlas size in pixels.
    pub fn with_atlas_size(mut self, atlas_size: u32) -> Self {
        self.atlas_size = atlas_size;
        self
    }

    /// Configures multi-touch pinch-zoom suppression.
    pub fn with_suppress_pinch_zoom(mut self, suppress: bool) -> Self {
        self.suppress_pinch_zoom = suppress;
        self
    }

    /// Configures zero-idle dirty-frame skipping.
    pub fn with_dirty_frame_skip(mut self, skip: bool) -> Self {
        self.dirty_frame_skip = skip;
        self
    }

    /// Sets the continuous ambient FX pacing frequency in Hz.
    pub fn with_continuous_fx_hz(mut self, hz: f32) -> Self {
        self.continuous_fx_hz = if hz.is_finite() && hz > 0.0 {
            hz.clamp(1.0, 240.0)
        } else {
            DEFAULT_CONTINUOUS_FX_HZ
        };
        self
    }

    /// Enables or disables multi-window support.
    pub fn with_multi_window(mut self, multi_window: bool) -> Self {
        self.multi_window = multi_window;
        self
    }

    /// Configures font discovery, bundled font faces, and fallbacks for [`vellum_text::TextEngine`].
    pub fn with_font_config(mut self, font_config: FontConfig) -> Self {
        self.font_config = font_config;
        self
    }

    /// Configures the embedded authenticated Vellum DevTools loopback bridge & `F12` HUD overlay.
    #[cfg(feature = "devtools")]
    pub fn with_devtools(mut self, devtools: vellum_devtools::DevtoolsConfig) -> Self {
        self.devtools = devtools;
        self
    }

    /// Returns the icon dimensions and pixel slice only if `width > 0`, `height > 0`,
    /// and `rgba.len() == width * height * 4`.
    pub fn validated_icon_rgba(&self) -> Option<(u32, u32, &[u8])> {
        let (w, h, rgba) = self.icon_rgba.as_ref()?;
        if *w == 0 || *h == 0 {
            return None;
        }
        let expected = (*w as usize).checked_mul(*h as usize)?.checked_mul(4)?;
        (rgba.len() == expected).then_some((*w, *h, rgba.as_slice()))
    }

    /// Builds a [`WindowSpec`] describing the primary window from this application config.
    pub fn primary_window_spec(&self) -> WindowSpec {
        WindowSpec {
            title: self.title.clone(),
            size: self.initial_size,
            min_size: self.min_size,
            max_size: self.max_size,
            resizable: self.resizable,
            decorations: self.decorations,
            transparent: self.transparent,
        }
    }
}

/// Lightweight, serializable Vellum window handle wrapper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub struct WindowId(u64);

impl WindowId {
    /// Canonical handle for the primary application window.
    pub const PRIMARY: Self = Self(0);

    /// Wraps a raw numeric window handle.
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Returns the underlying raw numeric identifier.
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// Returns `true` when this handle refers to [`WindowId::PRIMARY`].
    pub const fn is_primary(self) -> bool {
        self.0 == Self::PRIMARY.0
    }
}

impl From<u64> for WindowId {
    fn from(raw: u64) -> Self {
        Self(raw)
    }
}

impl From<WindowId> for u64 {
    fn from(id: WindowId) -> Self {
        id.0
    }
}

impl From<winit::window::WindowId> for WindowId {
    fn from(id: winit::window::WindowId) -> Self {
        Self(u64::from(id))
    }
}

impl fmt::Display for WindowId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WindowId({})", self.0)
    }
}

/// Specification for spawning an auxiliary or secondary native window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowSpec {
    /// Title shown in the window titlebar and OS window switcher.
    pub title: String,
    /// Initial logical size `(width, height)` in dp.
    pub size: Size,
    /// Optional minimum logical size in dp.
    pub min_size: Option<Size>,
    /// Optional maximum logical size in dp.
    pub max_size: Option<Size>,
    /// Whether the window can be resized by the user.
    pub resizable: bool,
    /// Whether native OS window decorations are shown.
    pub decorations: bool,
    /// Whether the window requests transparent compositing.
    pub transparent: bool,
}

impl Default for WindowSpec {
    fn default() -> Self {
        Self {
            title: String::from("Vellum Window"),
            size: Size::new(640.0, 480.0),
            min_size: None,
            max_size: None,
            resizable: true,
            decorations: true,
            transparent: false,
        }
    }
}

impl WindowSpec {
    /// Creates a [`WindowSpec`] with the given `title` and logical `size`.
    pub fn new(title: impl Into<String>, size: impl Into<Size>) -> Self {
        Self {
            title: title.into(),
            size: size.into(),
            ..Self::default()
        }
    }

    /// Sets the window title.
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Sets the initial logical window size.
    pub fn with_size(mut self, size: impl Into<Size>) -> Self {
        self.size = size.into();
        self
    }

    /// Sets the optional minimum logical window size.
    pub fn with_min_size(mut self, min_size: Option<Size>) -> Self {
        self.min_size = min_size;
        self
    }

    /// Sets the optional maximum logical window size.
    pub fn with_max_size(mut self, max_size: Option<Size>) -> Self {
        self.max_size = max_size;
        self
    }

    /// Sets whether the window is resizable.
    pub fn with_resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Sets whether OS decorations are displayed.
    pub fn with_decorations(mut self, decorations: bool) -> Self {
        self.decorations = decorations;
        self
    }

    /// Sets whether transparent compositing is enabled.
    pub fn with_transparent(mut self, transparent: bool) -> Self {
        self.transparent = transparent;
        self
    }
}

/// Layer-shell z-layer for desktop overlay surfaces (`zwlr_layer_shell_v1` on Wayland,
/// always-on-top window level fallback elsewhere).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum OverlayLayer {
    Background,
    Bottom,
    Top,
    #[default]
    Overlay,
}

/// Keyboard focus policy for overlay surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum OverlayKeyboardMode {
    /// Never steals keyboard focus from the underlying application or game.
    #[default]
    None,
    /// Accepts keyboard input when clicked or focused on demand.
    OnDemand,
    /// Exclusive keyboard grab (reserved for lockscreens / command launchers).
    Exclusive,
}

/// Edge-anchoring flags for desktop overlay surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OverlayAnchor {
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
}

impl OverlayAnchor {
    pub const NONE: Self = Self {
        top: false,
        bottom: false,
        left: false,
        right: false,
    };
    pub const TOP_LEFT: Self = Self {
        top: true,
        bottom: false,
        left: true,
        right: false,
    };
    pub const TOP_RIGHT: Self = Self {
        top: true,
        bottom: false,
        left: false,
        right: true,
    };
    pub const BOTTOM_LEFT: Self = Self {
        top: false,
        bottom: true,
        left: true,
        right: false,
    };
    pub const BOTTOM_RIGHT: Self = Self {
        top: false,
        bottom: true,
        left: false,
        right: true,
    };
    pub const LEFT_FULL: Self = Self {
        top: true,
        bottom: true,
        left: true,
        right: false,
    };
    pub const RIGHT_FULL: Self = Self {
        top: true,
        bottom: true,
        left: false,
        right: true,
    };
}

impl Default for OverlayAnchor {
    fn default() -> Self {
        Self::TOP_RIGHT
    }
}

/// Logical-pixel margins from anchored monitor edges for desktop overlay surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct OverlayMargins {
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub left: i32,
}

impl OverlayMargins {
    pub const ZERO: Self = Self {
        top: 0,
        right: 0,
        bottom: 0,
        left: 0,
    };

    pub const fn new(top: i32, right: i32, bottom: i32, left: i32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    pub const fn uniform(px: i32) -> Self {
        Self {
            top: px,
            right: px,
            bottom: px,
            left: px,
        }
    }
}

/// Configuration for floating desktop HUDs and native Wayland `zwlr_layer_shell_v1` overlays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlaySurfaceConfig {
    /// Compositor namespace identifying the overlay surface.
    pub namespace: String,
    /// Target compositor layer (`Overlay` floats above fullscreen apps/games).
    pub layer: OverlayLayer,
    /// Anchored monitor edges.
    pub anchor: OverlayAnchor,
    /// Logical margins from the anchored edges.
    pub margins: OverlayMargins,
    /// Keyboard focus interactivity mode (defaults to [`OverlayKeyboardMode::None`]).
    pub keyboard_mode: OverlayKeyboardMode,
    /// Wayland exclusive zone (`-1` ignores panels and floats over fullscreen windows).
    pub exclusive_zone: i32,
    /// Whether the overlay surface should map immediately at startup.
    pub initial_visible: bool,
    /// Optional interactive input region in surface-local logical coordinates.
    /// `None` accepts pointer input everywhere; `Some(vec![])` is full click-through;
    /// `Some(rects)` restricts pointer hit-testing to those rectangles.
    pub input_region: Option<Vec<Rect>>,
}

impl Default for OverlaySurfaceConfig {
    fn default() -> Self {
        Self {
            namespace: String::from("vellum-overlay"),
            layer: OverlayLayer::Overlay,
            anchor: OverlayAnchor::TOP_RIGHT,
            margins: OverlayMargins::new(12, 12, 0, 0),
            keyboard_mode: OverlayKeyboardMode::None,
            exclusive_zone: -1,
            initial_visible: true,
            input_region: None,
        }
    }
}

impl OverlaySurfaceConfig {
    /// Creates an [`OverlaySurfaceConfig`] with the given compositor `namespace`.
    pub fn new(namespace: impl Into<String>) -> Self {
        Self {
            namespace: namespace.into(),
            ..Self::default()
        }
    }

    pub fn with_layer(mut self, layer: OverlayLayer) -> Self {
        self.layer = layer;
        self
    }

    pub fn with_anchor(mut self, anchor: OverlayAnchor) -> Self {
        self.anchor = anchor;
        self
    }

    pub fn with_margins(mut self, margins: OverlayMargins) -> Self {
        self.margins = margins;
        self
    }

    pub fn with_keyboard_mode(mut self, mode: OverlayKeyboardMode) -> Self {
        self.keyboard_mode = mode;
        self
    }

    pub fn with_exclusive_zone(mut self, zone: i32) -> Self {
        self.exclusive_zone = zone;
        self
    }

    pub fn with_initial_visible(mut self, visible: bool) -> Self {
        self.initial_visible = visible;
        self
    }

    pub fn with_input_region(mut self, region: Option<Vec<Rect>>) -> Self {
        self.input_region = region;
        self
    }
}

/// Custom user events delivered through `winit`'s `EventLoopProxy<AppUserEvent>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AppUserEvent {
    /// General wakeup signaling that async/background state changed and a frame may be needed.
    Wake,
    /// Platform OS theme / color-scheme changed externally (e.g. mobile bridge or system watcher).
    PlatformColorSchemeChanged(ColorScheme),
    /// Android safe-area or soft-keyboard insets changed asynchronously from JNI.
    AndroidInsetsChanged,
    /// Application-defined opaque event identifier.
    Custom(u64),
}

type WakeCallback = Arc<dyn Fn(AppUserEvent) + Send + Sync>;

#[derive(Clone)]
enum WakeInner {
    Noop,
    Winit(EventLoopProxy<AppUserEvent>),
    Callback(WakeCallback),
}

/// Thread-safe handle allowing background tasks (network, timers, audio meters, mobile bridges)
/// to wake the sleeping UI event loop with zero polling overhead.
#[derive(Clone)]
pub struct WakeProxy {
    inner: WakeInner,
}

impl Default for WakeProxy {
    fn default() -> Self {
        Self::noop()
    }
}

impl fmt::Debug for WakeProxy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.inner {
            WakeInner::Noop => f.write_str("WakeProxy::Noop"),
            WakeInner::Winit(_) => f.write_str("WakeProxy::Winit(..)"),
            WakeInner::Callback(_) => f.write_str("WakeProxy::Callback(..)"),
        }
    }
}

impl WakeProxy {
    /// Creates a no-op [`WakeProxy`] suitable for headless unit tests and offline rendering.
    pub fn noop() -> Self {
        Self {
            inner: WakeInner::Noop,
        }
    }

    /// Wraps a live `winit` [`EventLoopProxy`] targeting [`AppUserEvent`].
    pub fn from_proxy(proxy: EventLoopProxy<AppUserEvent>) -> Self {
        Self {
            inner: WakeInner::Winit(proxy),
        }
    }

    /// Wraps an arbitrary thread-safe callback (useful for headless integration tests and custom hosts).
    pub fn from_callback(callback: WakeCallback) -> Self {
        Self {
            inner: WakeInner::Callback(callback),
        }
    }

    /// Returns `true` when this proxy was constructed via [`WakeProxy::noop`].
    pub fn is_noop(&self) -> bool {
        matches!(self.inner, WakeInner::Noop)
    }

    /// Dispatches an arbitrary [`AppUserEvent`]. Returns `true` if delivered to an active target.
    pub fn send(&self, event: AppUserEvent) -> bool {
        match &self.inner {
            WakeInner::Noop => false,
            WakeInner::Winit(proxy) => proxy.send_event(event).is_ok(),
            WakeInner::Callback(cb) => {
                cb(event);
                true
            }
        }
    }

    /// Wakes the UI event loop by sending [`AppUserEvent::Wake`].
    pub fn wake(&self) {
        let _ = self.send(AppUserEvent::Wake);
    }

    /// Notifies the UI event loop that the OS color scheme changed.
    pub fn notify_theme_changed(&self, scheme: ColorScheme) {
        let _ = self.send(AppUserEvent::PlatformColorSchemeChanged(scheme));
    }

    /// Notifies the UI event loop that Android safe-area or keyboard insets changed.
    pub fn notify_android_insets_changed(&self) {
        let _ = self.send(AppUserEvent::AndroidInsetsChanged);
    }

    /// Dispatches an application-defined [`AppUserEvent::Custom`] identifier.
    pub fn send_custom(&self, id: u64) {
        let _ = self.send(AppUserEvent::Custom(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn assert_send_sync_clone<T: Send + Sync + Clone + 'static>() {}

    #[test]
    fn app_config_defaults_and_fluent_builders() {
        let def = AppConfig::default();
        assert_eq!(def.title, "Vellum App");
        assert_eq!(def.initial_size, DEFAULT_INITIAL_SIZE);
        assert_eq!(def.min_size, Some(DEFAULT_MIN_SIZE));
        assert_eq!(def.max_size, None);
        assert!(def.resizable);
        assert!(def.decorations);
        assert!(!def.transparent);
        assert!(def.icon_rgba.is_none());
        assert!(!def.start_unfocused);
        assert_eq!(def.atlas_size, 2048);
        assert!(!def.suppress_pinch_zoom);
        assert!(def.dirty_frame_skip);
        assert_eq!(def.continuous_fx_hz, 30.0);
        assert!(!def.multi_window);

        let rgba = vec![255u8; 2 * 2 * 4];
        let cfg = AppConfig::new("Studio")
            .with_initial_size(Size::new(1440.0, 900.0))
            .with_min_size(Some(Size::new(400.0, 300.0)))
            .with_max_size(Some(Size::new(3840.0, 2160.0)))
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_icon_rgba(2, 2, rgba.clone())
            .with_start_unfocused(true)
            .with_atlas_size(4096)
            .with_suppress_pinch_zoom(true)
            .with_dirty_frame_skip(false)
            .with_continuous_fx_hz(60.0)
            .with_multi_window(true);

        assert_eq!(cfg.title, "Studio");
        assert_eq!(cfg.initial_size, Size::new(1440.0, 900.0));
        assert_eq!(cfg.min_size, Some(Size::new(400.0, 300.0)));
        assert_eq!(cfg.max_size, Some(Size::new(3840.0, 2160.0)));
        assert!(!cfg.resizable);
        assert!(!cfg.decorations);
        assert!(cfg.transparent);
        assert_eq!(cfg.validated_icon_rgba(), Some((2, 2, rgba.as_slice())));
        assert!(cfg.start_unfocused);
        assert_eq!(cfg.atlas_size, 4096);
        assert!(cfg.suppress_pinch_zoom);
        assert!(!cfg.dirty_frame_skip);
        assert_eq!(cfg.continuous_fx_hz, 60.0);
        assert!(cfg.multi_window);

        // Invalid icon lengths and zero dimensions are rejected cleanly.
        let bad_icon = AppConfig::default().with_icon_rgba(4, 4, vec![0; 10]);
        assert!(bad_icon.validated_icon_rgba().is_none());
        let zero_icon = AppConfig::default().with_icon_rgba(0, 4, vec![]);
        assert!(zero_icon.validated_icon_rgba().is_none());

        // Invalid continuous FX rates fall back to 30 Hz and extreme rates clamp.
        assert_eq!(AppConfig::default().with_continuous_fx_hz(0.0).continuous_fx_hz, 30.0);
        assert_eq!(AppConfig::default().with_continuous_fx_hz(f32::NAN).continuous_fx_hz, 30.0);
        assert_eq!(AppConfig::default().with_continuous_fx_hz(999.0).continuous_fx_hz, 240.0);

        let primary = cfg.primary_window_spec();
        assert_eq!(primary.title, "Studio");
        assert_eq!(primary.size, Size::new(1440.0, 900.0));
        assert!(!primary.decorations);
        assert!(primary.transparent);

        // JSON serde round-trip preserves all config fields cleanly.
        let json = serde_json::to_string(&cfg).unwrap();
        let round: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(round, cfg);
    }

    #[test]
    fn app_config_with_font_config_builder_and_equality() {
        let def = AppConfig::default();
        assert!(def.font_config.load_system_fonts);
        assert_eq!(def.font_config.locale, "en-US");
        assert!(def.font_config.bundled_faces.is_empty());

        let custom_fonts = FontConfig::bundled_only()
            .with_locale("fr-FR")
            .with_sans_name("Inter")
            .with_mono_name("JetBrains Mono")
            .with_face(
                vellum_text::FontFaceBytes::from_static(b"fake-font-bytes")
                    .with_slot(vellum_text::FontSlot::Sans),
            );
        let cfg = AppConfig::new("Typography Studio")
            .with_font_config(custom_fonts)
            .with_atlas_size(4096)
            .with_multi_window(true);

        assert_eq!(cfg.title, "Typography Studio");
        assert!(!cfg.font_config.load_system_fonts);
        assert_eq!(cfg.font_config.locale, "fr-FR");
        assert_eq!(cfg.font_config.default_sans_name.as_deref(), Some("Inter"));
        assert_eq!(
            cfg.font_config.default_mono_name.as_deref(),
            Some("JetBrains Mono")
        );
        assert_eq!(cfg.font_config.bundled_faces.len(), 1);
        assert_ne!(cfg, AppConfig::new("Typography Studio").with_atlas_size(4096).with_multi_window(true));
        assert_eq!(cfg.clone(), cfg);
    }

    #[test]
    fn window_id_and_window_spec_builders() {
        assert!(WindowId::PRIMARY.is_primary());
        assert_eq!(WindowId::PRIMARY.raw(), 0);
        let aux = WindowId::new(42);
        assert!(!aux.is_primary());
        assert_eq!(u64::from(aux), 42);
        assert_eq!(WindowId::from(42u64), aux);
        assert_eq!(aux.to_string(), "WindowId(42)");
        let dummy_winit = winit::window::WindowId::dummy();
        assert_eq!(WindowId::from(dummy_winit).raw(), u64::from(dummy_winit));

        let spec = WindowSpec::new("Inspector", Size::new(420.0, 680.0))
            .with_min_size(Some(Size::new(300.0, 400.0)))
            .with_max_size(Some(Size::new(800.0, 1200.0)))
            .with_resizable(true)
            .with_decorations(false)
            .with_transparent(true);
        assert_eq!(spec.title, "Inspector");
        assert_eq!(spec.size, Size::new(420.0, 680.0));
        assert_eq!(spec.min_size, Some(Size::new(300.0, 400.0)));
        assert_eq!(spec.max_size, Some(Size::new(800.0, 1200.0)));
        assert!(spec.resizable);
        assert!(!spec.decorations);
        assert!(spec.transparent);

        let json = serde_json::to_string(&spec).unwrap();
        let round: WindowSpec = serde_json::from_str(&json).unwrap();
        assert_eq!(round, spec);
    }

    #[test]
    fn wake_proxy_is_thread_safe_and_dispatches_events() {
        assert_send_sync_clone::<WakeProxy>();

        let noop = WakeProxy::noop();
        assert!(noop.is_noop());
        assert!(!noop.send(AppUserEvent::Wake));
        noop.wake();
        noop.notify_theme_changed(ColorScheme::Light);

        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = Arc::clone(&seen);
        let proxy = WakeProxy::from_callback(Arc::new(move |ev| {
            seen_clone.lock().unwrap().push(ev);
        }));
        assert!(!proxy.is_noop());

        let proxy_thread = proxy.clone();
        std::thread::spawn(move || {
            proxy_thread.wake();
            proxy_thread.notify_theme_changed(ColorScheme::HighContrast);
            proxy_thread.notify_android_insets_changed();
            proxy_thread.send_custom(77);
        })
        .join()
        .unwrap();

        let events = seen.lock().unwrap().clone();
        assert_eq!(
            events,
            vec![
                AppUserEvent::Wake,
                AppUserEvent::PlatformColorSchemeChanged(ColorScheme::HighContrast),
                AppUserEvent::AndroidInsetsChanged,
                AppUserEvent::Custom(77),
            ]
        );
    }
}
