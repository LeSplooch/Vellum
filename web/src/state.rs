//! Complete reactive application state for the 100% pure-Rust Space-JARVIS MK-IV Vellum showcase.
//!
//! Runs identically on WebGPU/WebGL2 (`wasm32`) and native headless GPU tests (`vellum-test`).

use std::collections::VecDeque;

use vellum::prelude::*;
use vellum::text::TextCacheStats;

/// Maximum character count accepted from a single mobile IME / paste sync.
pub const MAX_IME_INPUT_CHARS: usize = 256;

/// Scrollable region targeted by an active single-finger touch gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TouchScrollTarget {
    Page,
    VList,
    RecoveryLog,
    IdeNotes,
}

/// Standard Space-JARVIS page/table scrollbar geometry.
pub fn hud_scroll_config() -> ScrollAreaConfig {
    ScrollAreaConfig::default()
        .with_rubber_band(false)
        .with_scrollbar_width(8.0)
        .with_scrollbar_margin(4.0)
        .with_scrollbar_min_thumb(30.0)
}

/// Responsive page scrollbar geometry: slim [`ScrollAreaConfig::mobile_overlay`] on narrow phones
/// (`< 600dp`) so the scrollbar never overlaps card borders, and standard HUD geometry on wider screens.
pub fn hud_page_scroll_config(viewport_w: f32) -> ScrollAreaConfig {
    if viewport_w < 600.0 {
        ScrollAreaConfig::mobile_overlay()
    } else {
        hud_scroll_config()
    }
}

/// Compact Space-JARVIS nested panel/card scrollbar geometry.
pub fn hud_card_scroll_config() -> ScrollAreaConfig {
    ScrollAreaConfig::default()
        .with_rubber_band(false)
        .with_scrollbar_width(7.0)
        .with_scrollbar_margin(2.0)
        .with_scrollbar_min_thumb(26.0)
}

/// Top-level interactive sectors of the showcase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Room {
    Overview,
    Apps,
    Shaders,
    Pipeline,
    Themes,
    Widgets,
    System,
}

impl Room {
    pub const ALL: [Self; 7] = [
        Self::Overview,
        Self::Apps,
        Self::Shaders,
        Self::Pipeline,
        Self::Themes,
        Self::Widgets,
        Self::System,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            Self::Overview => "01",
            Self::Apps => "02",
            Self::Shaders => "03",
            Self::Pipeline => "04",
            Self::Themes => "05",
            Self::Widgets => "06",
            Self::System => "07",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Overview => "COCKPIT",
            Self::Apps => "LIVE APPS",
            Self::Shaders => "SHADERS",
            Self::Pipeline => "ENGINE",
            Self::Themes => "THEMES",
            Self::Widgets => "WIDGETS",
            Self::System => "SYSTEM",
        }
    }

    pub const fn compact_label(self) -> &'static str {
        match self {
            Self::Overview => "HUD",
            Self::Apps => "APPS",
            Self::Shaders => "FX-16",
            Self::Pipeline => "GPU",
            Self::Themes => "MOOD",
            Self::Widgets => "UI",
            Self::System => "SYS",
        }
    }

    pub const fn hash_slug(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Apps => "apps",
            Self::Shaders => "shaders",
            Self::Pipeline => "engine",
            Self::Themes => "themes",
            Self::Widgets => "widgets",
            Self::System => "system",
        }
    }

    pub const fn icon(self) -> CoreIcon {
        match self {
            Self::Overview => CoreIcon::Home,
            Self::Apps => CoreIcon::Grid,
            Self::Shaders => CoreIcon::Sun,
            Self::Pipeline => CoreIcon::Layers,
            Self::Themes => CoreIcon::Sliders,
            Self::Widgets => CoreIcon::List,
            Self::System => CoreIcon::Terminal,
        }
    }

    pub fn from_hash(raw: &str) -> Option<Self> {
        let s = raw.trim().trim_start_matches('#').to_ascii_lowercase();
        match s.as_str() {
            "overview" | "cockpit" | "home" | "" => Some(Self::Overview),
            "apps" | "interfaces" | "gallery" | "demos" => Some(Self::Apps),
            "shaders" | "sdf" | "fx" => Some(Self::Shaders),
            "engine" | "pipeline" | "batcher" => Some(Self::Pipeline),
            "themes" | "tokens" | "moods" => Some(Self::Themes),
            "widgets" | "list" | "icons" => Some(Self::Widgets),
            "system" | "motion" | "layout" | "runtime" | "platforms" | "crates" => {
                Some(Self::System)
            }
            _ => None,
        }
    }
}

/// Six radically distinct live interactive interfaces built 100% with Vellum + Custom WGSL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShowcaseAppId {
    Raymarch3D,
    DawMixer,
    FluidSim,
    DaylightFinance,
    NodeGraphCad,
    CodeWorkspace,
}

impl ShowcaseAppId {
    pub const ALL: [Self; 6] = [
        Self::Raymarch3D,
        Self::DawMixer,
        Self::FluidSim,
        Self::DaylightFinance,
        Self::NodeGraphCad,
        Self::CodeWorkspace,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            Self::Raymarch3D => "01",
            Self::DawMixer => "02",
            Self::FluidSim => "03",
            Self::DaylightFinance => "04",
            Self::NodeGraphCad => "05",
            Self::CodeWorkspace => "06",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Raymarch3D => "3D STUDIO",
            Self::DawMixer => "DAW AUDIO",
            Self::FluidSim => "FLUID SIM",
            Self::DaylightFinance => "FINANCE",
            Self::NodeGraphCad => "NODE CAD",
            Self::CodeWorkspace => "CODE IDE",
        }
    }

    pub const fn full_title(self) -> &'static str {
        match self {
            Self::Raymarch3D => "VELLUM SCULPT // Real-Time PBR 3D Raymarched Viewport (WGSL)",
            Self::DawMixer => "VELLUM STUDIO // 5-Stem Web Audio DAW, Sequencer & WGSL FFT",
            Self::FluidSim => "VELLUM FLOW // Interactive Vortex Fluid & ParticlePool Field",
            Self::DaylightFinance => "MERIDIAN DESK // Tactical Streaming Financial Terminal",
            Self::NodeGraphCad => "PRISM GRAPH // Tactical Shader Pipeline Node Graph CAD",
            Self::CodeWorkspace => "VELLUM TRACK // Tactical Code Workspace & HoverPillTracker",
        }
    }

    pub const fn aesthetic_tag(self) -> &'static str {
        match self {
            Self::Raymarch3D => "Mood-synced 3D PBR raymarcher · 3 scenes · 4 materials + HUD",
            Self::DawMixer => "Chamfered DAW console · live Web Audio + 16-step pads + WGSL FFT",
            Self::FluidSim => "Active-mood curl fluid · 8 live vortices + ParticlePool bursts",
            Self::DaylightFinance => "Tactical trading desk · live OHLC hover + Buy/Sell fills + gauges",
            Self::NodeGraphCad => "Tactical dot-grid CAD · draggable nodes · live shader preview",
            Self::CodeWorkspace => "Gliding HoverPillTracker · scrollable HUD notes · live composer",
        }
    }
}

/// Interactive draggable node inside the Blueprint Node Graph CAD app.
#[derive(Debug, Clone)]
pub struct CadNode {
    pub title: &'static str,
    pub subtitle: &'static str,
    pub x: f32,
    pub y: f32,
    pub accent: Color,
    pub bypassed: bool,
    pub param_label: &'static str,
    pub param_choices: &'static [&'static str],
    pub param_idx: usize,
}

impl CadNode {
    pub fn current_val(&self) -> &'static str {
        self.param_choices[self.param_idx % self.param_choices.len()]
    }
}

/// Complete theme catalog: 4 canonical Space-JARVIS MK-IV moods + 4 built-in Vellum themes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemePreset {
    JarvisOverdrive,
    JarvisCalm,
    JarvisAiActive,
    JarvisElevated,
    ObsidianStudio,
    DaylightPaper,
    VelvetDark,
    HighContrast,
}

impl ThemePreset {
    /// The 4 canonical Space-JARVIS MK-IV / Tiberius HUD adaptive moods.
    pub const HUD_MOODS: [Self; 4] = [
        Self::JarvisOverdrive,
        Self::JarvisCalm,
        Self::JarvisAiActive,
        Self::JarvisElevated,
    ];

    /// All 4 built-in Vellum crate theme presets.
    pub const BUILTIN_THEMES: [Self; 4] = [
        Self::ObsidianStudio,
        Self::DaylightPaper,
        Self::VelvetDark,
        Self::HighContrast,
    ];

    /// Full 8-preset catalog available in the Themes & `Theme::lerp` studio.
    pub const ALL: [Self; 8] = [
        Self::JarvisOverdrive,
        Self::JarvisCalm,
        Self::JarvisAiActive,
        Self::JarvisElevated,
        Self::ObsidianStudio,
        Self::DaylightPaper,
        Self::VelvetDark,
        Self::HighContrast,
    ];

    pub const fn is_hud_mood(self) -> bool {
        matches!(
            self,
            Self::JarvisOverdrive
                | Self::JarvisCalm
                | Self::JarvisAiActive
                | Self::JarvisElevated
        )
    }

    pub const fn state_code(self) -> &'static str {
        match self {
            Self::JarvisOverdrive => "OVERDRIVE",
            Self::JarvisCalm => "CALM",
            Self::JarvisAiActive => "AI_ACTIVE",
            Self::JarvisElevated => "ELEVATED",
            Self::ObsidianStudio => "OBSIDIAN",
            Self::DaylightPaper => "DAYLIGHT",
            Self::VelvetDark => "VELVET",
            Self::HighContrast => "AAA_HC",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::JarvisOverdrive => "CRIMSON",
            Self::JarvisCalm => "ICE",
            Self::JarvisAiActive => "VIOLET",
            Self::JarvisElevated => "AMBER",
            Self::ObsidianStudio => "OBSIDIAN",
            Self::DaylightPaper => "PAPER",
            Self::VelvetDark => "VELVET",
            Self::HighContrast => "AAA",
        }
    }

    pub const fn full_label(self) -> &'static str {
        match self {
            Self::JarvisOverdrive => "OVERDRIVE // Crimson Alert",
            Self::JarvisCalm => "CALM // Jarvis Ice",
            Self::JarvisAiActive => "AI_ACTIVE // Cyber Violet",
            Self::JarvisElevated => "ELEVATED // Solar Amber",
            Self::ObsidianStudio => "Obsidian Studio",
            Self::DaylightPaper => "Daylight Paper",
            Self::VelvetDark => "Velvet Dark",
            Self::HighContrast => "High Contrast (AAA)",
        }
    }

    pub const fn fn_name(self) -> &'static str {
        match self {
            Self::JarvisOverdrive => "jarvis_overdrive",
            Self::JarvisCalm => "jarvis_calm",
            Self::JarvisAiActive => "jarvis_ai_active",
            Self::JarvisElevated => "jarvis_elevated",
            Self::ObsidianStudio => "obsidian_studio",
            Self::DaylightPaper => "daylight_paper",
            Self::VelvetDark => "velvet_dark",
            Self::HighContrast => "high_contrast",
        }
    }

    /// Builds a complete Vellum [`Theme`]. All 4 Space-JARVIS moods and 4 built-in themes come
    /// directly from `vellum-theme`.
    pub fn build(self) -> Theme {
        match self {
            Self::JarvisOverdrive => Theme::jarvis_overdrive(),
            Self::JarvisCalm => Theme::jarvis_calm(),
            Self::JarvisAiActive => Theme::jarvis_ai_active(),
            Self::JarvisElevated => Theme::jarvis_elevated(),
            Self::ObsidianStudio => Theme::obsidian_studio(),
            Self::DaylightPaper => Theme::daylight_paper(),
            Self::VelvetDark => Theme::velvet_dark(),
            Self::HighContrast => Theme::high_contrast(),
        }
    }

    /// Cycles cleanly through the 4 Space-JARVIS HUD moods (or snaps back to Crimson from a
    /// built-in theme).
    pub const fn next_hud_mood(self) -> Self {
        match self {
            Self::JarvisOverdrive => Self::JarvisCalm,
            Self::JarvisCalm => Self::JarvisAiActive,
            Self::JarvisAiActive => Self::JarvisElevated,
            _ => Self::JarvisOverdrive,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::JarvisOverdrive => Self::JarvisCalm,
            Self::JarvisCalm => Self::JarvisAiActive,
            Self::JarvisAiActive => Self::JarvisElevated,
            Self::JarvisElevated => Self::ObsidianStudio,
            Self::ObsidianStudio => Self::DaylightPaper,
            Self::DaylightPaper => Self::VelvetDark,
            Self::VelvetDark => Self::HighContrast,
            Self::HighContrast => Self::JarvisOverdrive,
        }
    }
}

/// Shader workbench mode covering all 5 `sdf.wgsl` modes and ALL 18 `fx.wgsl` modes (`0..=17`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderMode {
    SdfBox,
    SdfWell,
    SdfAmbient,
    SdfEmbers,
    SdfCloud,
    FxPool,
    FxSpoiler,
    FxGauge,
    FxRipple,
    FxEmber,
    FxOrb,
    FxCoin,
    FxDie,
    FxStarburst,
    FxProgressRing,
    FxLineSegment,
    FxAreaFill,
    FxChamferRect,
    FxHudGrid,
    FxArcRing,
    FxRadarSweep,
    FxVolumetricBackdrop,
    FxSurfaceSpotlight,
}

impl ShaderMode {
    pub const SDF_MODES: [Self; 5] = [
        Self::SdfBox,
        Self::SdfWell,
        Self::SdfAmbient,
        Self::SdfEmbers,
        Self::SdfCloud,
    ];

    pub const FX_MODES: [Self; 18] = [
        Self::FxPool,
        Self::FxSpoiler,
        Self::FxGauge,
        Self::FxRipple,
        Self::FxEmber,
        Self::FxOrb,
        Self::FxCoin,
        Self::FxDie,
        Self::FxStarburst,
        Self::FxProgressRing,
        Self::FxLineSegment,
        Self::FxAreaFill,
        Self::FxChamferRect,
        Self::FxHudGrid,
        Self::FxArcRing,
        Self::FxRadarSweep,
        Self::FxVolumetricBackdrop,
        Self::FxSurfaceSpotlight,
    ];

    pub const fn short_name(self) -> &'static str {
        match self {
            Self::SdfBox => "00 BOX SDF",
            Self::SdfWell => "01 WELL SDF",
            Self::SdfAmbient => "02 LIGHT POOL",
            Self::SdfEmbers => "03 EMBERS",
            Self::SdfCloud => "04 SILK WAVE",
            Self::FxPool => "00 BLEED POOL",
            Self::FxSpoiler => "01 SPOILER",
            Self::FxGauge => "02 270° GAUGE",
            Self::FxRipple => "03 RIPPLE",
            Self::FxEmber => "04 DUST MOTE",
            Self::FxOrb => "05 DUAL ORB",
            Self::FxCoin => "06 3D COIN",
            Self::FxDie => "07 3D DIE",
            Self::FxStarburst => "08 STARBURST",
            Self::FxProgressRing => "09 360° RING",
            Self::FxLineSegment => "10 VECTOR LINE",
            Self::FxAreaFill => "11 AREA FILL",
            Self::FxChamferRect => "12 CHAMFER",
            Self::FxHudGrid => "13 HUD GRID",
            Self::FxArcRing => "14 ARC RING",
            Self::FxRadarSweep => "15 RADAR",
            Self::FxVolumetricBackdrop => "16 VOLUMETRIC",
            Self::FxSurfaceSpotlight => "17 SPOTLIGHT",
        }
    }

    pub const fn shader_tag(self) -> &'static str {
        match self {
            Self::SdfBox
            | Self::SdfWell
            | Self::SdfAmbient
            | Self::SdfEmbers
            | Self::SdfCloud => "sdf.wgsl",
            _ => "fx.wgsl",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::SdfBox => "Analytical per-corner SDF box packed with pack2x16float (30 <= 31 components), Gaussian outer shadow, optional curved bubble tail, overhead specular sheen, hairline border, and batched micro-FX.",
            Self::SdfWell => "Recessed inset well (mode 1.0) with bounded directional inner edge shadow and fast interior early-out for zero wasted fragment math.",
            Self::SdfAmbient => "Cubic radial ambient light bleed pool (mode 2.0) with vertex-side sinusoidal breathing pulse — smooth atmosphere without banding.",
            Self::SdfEmbers => "18 hashed upward-drifting dust-mote ember sprites (mode 3.0) with gentle lateral sway and squared twinkle curves.",
            Self::SdfCloud => "Starlit Silk Wave cloud bubble (mode 4.0) with 3-harmonic wave lobes, chiffon veil, 4-point diamond starlight sparkles, and 3 volumetric trailing orbs.",
            Self::FxPool => "FX Mode 0 — Radial colored light spill with cubic falloff and vertex-computed breathing pulse.",
            Self::FxSpoiler => "FX Mode 1 — 2-layer organic jitter stardust particle spoiler veil that dissolves cleanly as reveal animates from 0.0 to 1.0. Click or scrub to reveal.",
            Self::FxGauge => "FX Mode 2 — 270-degree analytical radial arc gauge with rounded endcaps, track contrast, gradient sweep, and soft ambient glow.",
            Self::FxRipple => "FX Mode 3 — Expanding radial touch/click ripple ring with Gaussian thickness profile and smooth alpha decay. Click the stage to emit ripples.",
            Self::FxEmber => "FX Mode 4 — Single-quad procedural dust-mote ember with hot specular core and soft exponential halo.",
            Self::FxOrb => "FX Mode 5 — Rotating dual-ring luminous activity orb with counter-rotating harmonic wave modulation.",
            Self::FxCoin => "FX Mode 6 — Real-time raytraced 3D metallic embossed coin with 8-point radiant sun heads, crescent moon tails, 48-groove reeded edge, and sweeping glint. Drag to spin!",
            Self::FxDie => "FX Mode 7 — 28-step raymarched 3D sculpted beveled d6 with carved socketed pips OR faceted crystal icosahedral polyhedron gem. Drag to tumble!",
            Self::FxStarburst => "FX Mode 8 — Theatrical spotlight with dual harmonic god-rays, twin shockwave rings, and impact flash burst. Click Trigger Burst!",
            Self::FxProgressRing => "FX Mode 9 — 360-degree clockwise circular progress ring starting at 12 o'clock with smooth gradient sweep, ambient halo, rounded caps, and optional glowing handle dot.",
            Self::FxLineSegment => "FX Mode 10 — Sub-pixel anti-aliased analytical vector capsule / gradient line segment (`line_segment`, `line_segment_gradient`, `polyline`) powering charts and cockpit brackets.",
            Self::FxAreaFill => "FX Mode 11 — Anti-aliased analytical sloped area trapezoid (`area_trapezoid`) with vertical linear gradient fade powering `draw_area_line_chart` and `draw_sparkline`.",
            Self::FxChamferRect => "FX Mode 12 — Analytical 45-degree chamfered HUD rectangle SDF (`chamfer_rect`) with per-corner bitmask (`TL/TR/BR/BL`), inner edge glow, and crisp border stroke.",
            Self::FxHudGrid => "FX Mode 13 — Single-quad procedural tactical HUD grid (`hud_grid`) with intersection crosshairs, radial atmospheric core glow, and animated holographic scanline sweep.",
            Self::FxArcRing => "FX Mode 14 — Analytical partial orbital arc ring (`arc_ring`) with exact radial endcaps, angular color gradient, and subtle ambient glow for counter-rotating HUD reactors.",
            Self::FxRadarSweep => "FX Mode 15 — Live rotating radar sweep cone (`radar_sweep`) with concentric range rings, axis crosshairs, exponential angular trail decay, and sharp gold leading beam.",
            Self::FxVolumetricBackdrop => "FX Mode 16 — Single-quad volumetric atmospheric depth backdrop (`volumetric_backdrop`) with dual drifting light lobes, optical lens vignette, IGN anti-banding dither, and static 0-FPS idle mode.",
            Self::FxSurfaceSpotlight => "FX Mode 17 — Interactive pointer-reactive specular spotlight & edge illumination (`surface_spotlight`) for rounded and chamfered surfaces with CPU proximity culling.",
        }
    }

    pub const fn is_continuous(self) -> bool {
        matches!(
            self,
            Self::SdfAmbient
                | Self::SdfEmbers
                | Self::SdfCloud
                | Self::FxPool
                | Self::FxSpoiler
                | Self::FxEmber
                | Self::FxOrb
                | Self::FxCoin
                | Self::FxDie
                | Self::FxStarburst
                | Self::FxHudGrid
                | Self::FxArcRing
                | Self::FxRadarSweep
                | Self::FxVolumetricBackdrop
        )
    }
}

/// Interactive platform target selector for the Runtime room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformTarget {
    Linux,
    Windows,
    MacOs,
    Android,
    Ios,
    Wasm,
}

impl PlatformTarget {
    pub const ALL: [Self; 6] = [
        Self::Linux,
        Self::Windows,
        Self::MacOs,
        Self::Android,
        Self::Ios,
        Self::Wasm,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Linux => "LINUX",
            Self::Windows => "WINDOWS",
            Self::MacOs => "MACOS",
            Self::Android => "ANDROID",
            Self::Ios => "IOS",
            Self::Wasm => "WEB/WASM",
        }
    }

    pub const fn probes(self) -> &'static [&'static str] {
        match self {
            Self::Linux => &["Vulkan-hp", "Vulkan-lp", "GL-lp", "Vulkan-sw", "GL-sw"],
            Self::Windows => &[
                "DX12-hp (FXC)",
                "DX12-lp (FXC)",
                "Vulkan-hp",
                "Vulkan-lp",
                "DX12-WARP (FXC)",
                "GL-lp (isolated)",
            ],
            Self::MacOs => &["Metal-hp", "Metal-lp"],
            Self::Android => &["Vulkan-hp", "GL-lp (GLES3)"],
            Self::Ios => &["Metal-hp", "Metal-lp"],
            Self::Wasm => &["WebGPU-hp", "WebGL2 (GL-lp)"],
        }
    }

    pub const fn present_policy(self) -> &'static str {
        match self {
            Self::Linux | Self::MacOs => "Mailbox > FifoRelaxed > Fifo (latency = 1)",
            Self::Windows | Self::Android | Self::Ios | Self::Wasm => {
                "Fifo (latency = 2, compositor-stable)"
            }
        }
    }

    pub const fn bridge_summary(self) -> &'static str {
        match self {
            Self::Linux => "winit (X11/Wayland) · arboard (wayland-data-control) · rfd (xdg-portal) · notify-rust · ksni tray · optional wry webview",
            Self::Windows => "Strict SetPixelFormat GL isolation (GL never shares Instance with DX12/Vulkan) · Dx12Compiler::Fxc · Win32 dark/high-contrast · tray-icon",
            Self::MacOs => "Metal-only surface · arboard · rfd · notify-rust · tray-icon · AppKit color-scheme & reduced-motion integration",
            Self::Android => "android-game-activity + reusable platform/android/VellumBridge.kt bound dynamically via JNI RegisterNatives (zero hardcoded package IDs)",
            Self::Ios => "Metal + reusable platform/ios/VellumIosBridge.m (ARC UIKit / UserNotifications) over clean extern \"C\" ABI (insets, IME, haptics, pickers)",
            Self::Wasm => "Core + Theme + Anim + Layout + Render + Text + Widgets (--no-default-features) running live right now inside this browser tab!",
        }
    }
}

/// Interactive SurfaceErrorTracker mirror matching `crates/vellum-app/src/surface_recovery.rs`.
#[derive(Debug, Clone)]
pub struct RecoverySim {
    pub consecutive_errors: u32,
    pub reinit_times: VecDeque<f64>,
    pub last_action: &'static str,
    pub last_kind: &'static str,
    pub log: VecDeque<String>,
}

impl Default for RecoverySim {
    fn default() -> Self {
        let mut log = VecDeque::new();
        log.push_back("00.0s  Frame OK -> steady state (0 consecutive errors, 0/3 reinits)".into());
        Self {
            consecutive_errors: 0,
            reinit_times: VecDeque::new(),
            last_action: "steady_ok",
            last_kind: "None",
            log,
        }
    }
}

impl RecoverySim {
    pub fn prune(&mut self, now_secs: f64) {
        while let Some(&oldest) = self.reinit_times.front() {
            if now_secs - oldest >= 60.0 {
                self.reinit_times.pop_front();
            } else {
                break;
            }
        }
    }

    pub fn cooldown_remaining(&self, now_secs: f64) -> f64 {
        let Some(&last) = self.reinit_times.back() else {
            return 0.0;
        };
        (5.0 - (now_secs - last)).max(0.0)
    }

    pub fn record_ok(&mut self, now_secs: f64) {
        self.prune(now_secs);
        self.consecutive_errors = 0;
        self.last_kind = "FrameOk";
        self.last_action = "steady_ok";
        self.push_log(format!(
            "{:04.1}s  Frame OK -> consecutive=0 (window {}/3)",
            now_secs % 100.0,
            self.reinit_times.len()
        ));
    }

    pub fn inject(&mut self, kind: &'static str, now_secs: f64) {
        self.prune(now_secs);
        self.consecutive_errors += 1;
        self.last_kind = kind;

        let want_reinit = match kind {
            "Timeout" => self.consecutive_errors >= 8,
            "Lost" | "Outdated" => self.consecutive_errors >= 3,
            _ => self.consecutive_errors >= 2,
        };
        let want_reconfig = match kind {
            "Timeout" => self.consecutive_errors >= 4,
            _ => true,
        };

        let action = if want_reinit {
            if self.cooldown_remaining(now_secs) > 0.0 || self.reinit_times.len() >= 3 {
                "CircuitOpenWait"
            } else {
                self.reinit_times.push_back(now_secs);
                self.consecutive_errors = 0;
                "ReinitGpu"
            }
        } else if want_reconfig {
            "ReconfigureSurface"
        } else {
            "RetryNextFrame"
        };

        self.last_action = action;
        self.push_log(format!(
            "{:04.1}s  {kind:<10} (#{}) -> {action} (reinits {}/3)",
            now_secs % 100.0,
            self.consecutive_errors,
            self.reinit_times.len()
        ));
    }

    fn push_log(&mut self, entry: String) {
        self.log.push_front(entry);
        while self.log.len() > 24 {
            self.log.pop_back();
        }
    }
}

/// Real metadata for all 11 crates in the Vellum workspace DAG (synced to HEAD).
#[derive(Debug, Clone, Copy)]
pub struct CrateInfo {
    pub name: &'static str,
    pub layer: &'static str,
    pub wasm_clean: bool,
    pub deps: &'static [&'static str],
    pub summary: &'static str,
    pub key_types: &'static str,
}

pub const CRATE_DAG: [CrateInfo; 11] = [
    CrateInfo {
        name: "vellum",
        layer: "Umbrella",
        wasm_clean: true,
        deps: &[
            "vellum-app",
            "vellum-widgets",
            "vellum-platform",
            "vellum-text",
            "vellum-layout",
            "vellum-anim",
            "vellum-render",
            "vellum-theme",
            "vellum-core",
        ],
        summary: "Ergonomic prelude re-exports, granular Cargo feature gates, and reusable desktop/headless showcase apps (GalleryApp, StudioMixerApp, DashboardApp).",
        key_types: "vellum::prelude::*, GalleryApp, StudioMixerApp, DashboardApp",
    },
    CrateInfo {
        name: "vellum-app",
        layer: "Runtime",
        wasm_clean: false,
        deps: &["vellum-platform", "vellum-widgets", "vellum-text", "vellum-render", "vellum-theme", "vellum-anim", "vellum-core"],
        summary: "Hardened winit + wgpu runner: isolated GPU probing, SurfaceErrorTracker circuit breaker, StartupFocusGuard, multi-window controls (spawn/close/title/fullscreen/always-on-top/focus), PerfRing, HeadlessRunner.",
        key_types: "VellumApp, AppConfig, WakeProxy, WindowAction, SurfaceErrorTracker, PerfRing, HeadlessRunner",
    },
    CrateInfo {
        name: "vellum-widgets",
        layer: "UI Controls",
        wasm_clean: true,
        deps: &["vellum-text", "vellum-layout", "vellum-anim", "vellum-render", "vellum-theme", "vellum-core"],
        summary: "100% theme-driven widgets: Space-JARVIS HUD primitives (panels, reactor, chamfer buttons, meters, brackets, HUD scrollbar), charts, data_table, kpi_strip, playful squash buttons, liquid segmented pills, 270°/360° gauges, grapheme-safe inputs, SplitPane, animated overlays, and 100k+ row VirtualList.",
        key_types: "draw_hud_panel, draw_hud_reactor, draw_hud_scrollbar, draw_hud_button, draw_area_line_chart, draw_hud_virtual_list, SplitPane",
    },
    CrateInfo {
        name: "vellum-test",
        layer: "Verification",
        wasm_clean: false,
        deps: &["vellum-widgets", "vellum-text", "vellum-render", "vellum-theme", "vellum-core"],
        summary: "Deterministic headless GPU testing harness with pixel-exact diffing, PNG diff writer, synthetic input drivers, and release performance benchmarks.",
        key_types: "HeadlessHarness, PixelDiffReport, assert_rgba_match, BenchRunner",
    },
    CrateInfo {
        name: "vellum-platform",
        layer: "OS Bridges",
        wasm_clean: false,
        deps: &["vellum-core"],
        summary: "Feature-gated clipboard (text/image/files), native dialogs (rfd), notifications, tray, shell dirs, optional WebView, plus dynamic JNI Android & UIKit iOS bridges.",
        key_types: "PlatformError, TrayHandle, ClipboardImage, HapticKind, Insets",
    },
    CrateInfo {
        name: "vellum-text",
        layer: "Typography",
        wasm_clean: true,
        deps: &["vellum-render", "vellum-core"],
        summary: "Pluggable FontConfig/FontRegistry (zero hardcoded fonts), reusable scratch cosmic-text Buffer, zero-clone shaped_cache hits, mono_bold/mono_semibold styles, clip-rect culling, inline sprites, hit-maps.",
        key_types: "TextEngine, FontConfig, FontFaceBytes, TextStyle, SingleLineHitMap, MultilineHitMap",
    },
    CrateInfo {
        name: "vellum-layout",
        layer: "Layout",
        wasm_clean: true,
        deps: &["vellum-core"],
        summary: "Zero-reallocation FlexTree wrapping taffy flexbox + CSS grid, plus adaptive 3-pane desktop / 2-pane tablet / 1-pane mobile shell geometry.",
        key_types: "FlexTree, ShellConfig, ShellRects, compute_shell_rects_configured",
    },
    CrateInfo {
        name: "vellum-anim",
        layer: "Motion",
        wasm_clean: true,
        deps: &["vellum-core"],
        summary: "120 Hz substepped springs (SpringF32/Vec2/Color), SquashSpring, ImpulseSpring, StaggerConfig, ScrollLean/ScrollParallax, bounded ParticlePool, AnimatedPresence, MotionPreset, AnimTelemetry, MomentumScroll, GestureTracker, FrameScheduler.",
        key_types: "SpringVec2, SquashSpring, ImpulseSpring, ParticlePool, StaggerConfig, AnimatedPresence, MotionPreset, AnimTelemetry",
    },
    CrateInfo {
        name: "vellum-render",
        layer: "GPU Engine",
        wasm_clean: true,
        deps: &["vellum-core"],
        summary: "Dense 16B DrawOp SoA DrawList with early transparent/empty culling, sdf.wgsl (30<=31 pack2x16float) + batched micro-FX, tex.wgsl, fx.wgsl (16 analytical modes 0..=15 incl. chamfer_rect, hud_grid, arc_ring, radar_sweep), CustomDrawPass Z-interleaving, flat-scratch SpatialBatcher, 61 SDF CoreIcons.",
        key_types: "Renderer, DrawList, SpatialBatcher, CustomDrawPass, chamfer_rect, hud_grid, arc_ring, radar_sweep, CoreIcon",
    },
    CrateInfo {
        name: "vellum-theme",
        layer: "Design System",
        wasm_clean: true,
        deps: &["vellum-core"],
        summary: "JSON-serializable, Theme::lerp-interpolatable design tokens with 5-tier Elevation, SurfaceStyle, SemanticPalette, Radii/Spacing/Typography/Motion tokens, MotionIntensity scaling, Density, and 4 built-in presets.",
        key_types: "Theme, Elevation, SurfaceStyle, SemanticPalette, MotionIntensity, Density, MotionTokens",
    },
    CrateInfo {
        name: "vellum-core",
        layer: "Foundation",
        wasm_clean: true,
        deps: &[],
        summary: "Pure geometry (Rect, Point, Size, Edges, CornerRadii), sRGB/linear Color + WCAG contrast_ratio, ViewportClass, UiEvent, InputState, FocusManager, and A11yTree.",
        key_types: "Rect, CornerRadii, Color, ColorScheme, UiEvent, FocusManager, A11yTree",
    },
];

/// Interactive clickable regions collected during each frame's `render` pass.
#[derive(Debug, Clone, PartialEq)]
pub enum HitId {
    NavRoom(Room),
    MobileMenuToggle,
    OverlaySurface,
    ThemeQuick(ThemePreset),
    CycleHudMood,
    TelemetryToggle,
    ContinuousFxToggle,
    BatcherToggle,
    CopyQuickstart,
    CopyThemeJson,
    CopyThemeRust,
    CopyCargoToml,
    CopyIconEnum,
    JumpRoom(Room),
    ReactorPulse,
    OpenCommandPalette,
    RetryStateDemo,

    // Overview / 6 Live Interactive Apps
    SelectShowcaseApp(ShowcaseAppId),
    AudioToggle,
    DawBpmStep(i8),
    DawStepPad(usize, usize),
    DawFader(usize),
    DawSolo(usize),
    DawMute(usize),

    RaymarchViewport,
    RaymarchScene(usize),
    RaymarchMat(usize),
    RaymarchSpinToggle,
    RaymarchReset,

    FluidViewport,
    FluidPalette(usize),
    FluidBurst(usize),

    FinanceTimeframe(usize),
    FinanceTxRow(usize),
    FinanceLiveToggle,
    FinanceTrade(bool),

    CadNodeDrag(usize),
    CadNodeBypass(usize),
    CadParamCycle(usize),

    IdeFilter(usize),
    IdeIssueRow(usize),
    IdeCommentInput,
    IdePostComment,

    // Shaders
    ShaderMode(ShaderMode),
    ShaderStage,
    TailDir(i8),
    ToggleDiePoly,
    TriggerStarburst,
    ToggleCloudDots,
    ToggleSpoiler,
    TriggerSdfShimmer,
    ChamferCorner(u8),
    RadarRingStep(i8),
    RegisterSlot(usize),

    // Pipeline
    SpectrumPlayToggle,
    SpectrumStage,

    // Themes
    LerpPresetA(ThemePreset),
    LerpPresetB(ThemePreset),
    LerpAnimateToggle,
    DensityChoice(usize),
    MotionIntensityChoice(MotionIntensity),
    AmbientToggle,
    ReducedMotionToggle,

    // Widgets
    WidgetButton(usize),
    WidgetToggle,
    WidgetCheckA,
    WidgetCheckB,
    WidgetRadio(usize),
    WidgetSegment(usize),
    WidgetOpenDialog,
    WidgetFireToast,
    WidgetDropdownTrigger,
    WidgetSingleInput,
    VListModeUniform,
    VListModeVariable,
    VListJump(usize),
    VListStickyToggle,
    VListFilterInput,
    VListFilterClear,
    VListRow(usize),
    IconFilterInput,
    IconFilterClear,
    IconCell(usize),

    // Motion Choreography
    SpringPreset(usize),
    EaseCurve(usize),
    SpringArena,
    FireBurst,
    MotionPresetChoice(MotionPreset),
    MotionParticleEmit(usize),
    StaggerReplay,
    SquashPad,

    // Runtime
    PlatformTab(PlatformTarget),
    InjectError(&'static str),
    InjectOk,
    CrateNode(usize),
    FeatureFlag(usize),

    // Overlays
    DialogBackdrop,
    DialogAction(usize),
    DialogClose,
}

#[derive(Debug, Clone)]
pub struct HitTarget {
    pub rect: Rect,
    pub id: HitId,
    pub cursor: CursorKind,
}

/// Active continuous slider drag binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderDrag {
    SdfRadiusTL,
    SdfRadiusTR,
    SdfRadiusBR,
    SdfRadiusBL,
    SdfShadowBlur,
    SdfSheen,
    FxSpoilerReveal,
    FxGaugeValue,
    FxRingPct,
    FxRingThick,
    FxRingHandle,
    FxChamferPx,
    FxGridSpacing,
    FxGridGlow,
    FxArcSweep,
    FxArcThick,
    FxRadarTrail,
    FxBackdropIntensity,
    FxBackdropVignette,
    SpectrumGain,
    SpectrumBpm,
    ThemeLerpT,
    WidgetSlider,
    SpringStiffness,
    SpringDamping,
    ShellWidth,
    ShellRightRail,
    RaymarchRoughness,
    FluidTurbulence,
}

/// One active ripple ring inside the Shader Workbench.
#[derive(Debug, Clone, Copy)]
pub struct ActiveRipple {
    pub cx: f32,
    pub cy: f32,
    pub progress: f32,
}

/// Side-effect actions requested by the pure-Rust UI for the WASM host bridge.
#[derive(Debug, Clone)]
pub enum HostCommand {
    CopyText(String),
    SetUrlHash(String),
    AnnounceA11y(String),
    SetThemeColorHex(String),
    SetAudioEnabled(bool),
}

/// Complete state of the Space-JARVIS MK-IV Vellum WASM showcase web application.
pub struct ShowcaseWebApp {
    pub room: Room,
    pub prev_theme: Theme,
    pub target_theme: Theme,
    pub theme_blend: f32,
    pub active_preset: ThemePreset,
    pub density: Density,
    pub motion_intensity: MotionIntensity,
    pub ambient_enabled: bool,
    pub reduced_motion: bool,
    pub continuous_fx: bool,

    // Runtime & Telemetry
    pub gpu_backend_label: String,
    pub gpu_adapter_name: String,
    pub surface_format_label: String,
    pub batching_enabled: bool,
    pub last_batch_stats: BatchStats,
    pub last_drawlist_bytes: usize,
    pub last_drawlist_cap_bytes: usize,
    pub last_uniform_binds: usize,
    pub last_atlas_usage_pct: f32,
    pub last_text_stats: TextCacheStats,
    pub last_fps: f32,
    pub is_idle: bool,
    pub frame_count: u64,
    pub elapsed_secs: f64,
    pub telemetry_open: bool,
    pub mobile_menu_open: bool,

    // Interactive HUD ScrollAreas (page + nested panels)
    pub viewport: Size,
    pub scale_factor: f32,
    pub page_scroll: ScrollAreaState,
    pub page_scroll_layout: Option<ScrollAreaLayout>,
    pub page_content_h: f32,
    pub page_viewport_rect: Rect,
    pub recovery_log_scroll: ScrollAreaState,
    pub recovery_log_scroll_layout: Option<ScrollAreaLayout>,
    pub ide_notes_scroll: ScrollAreaState,
    pub ide_notes_scroll_layout: Option<ScrollAreaLayout>,

    // Pointer / Touch / Interaction
    pub pointer: Point,
    pub pointer_down: bool,
    pub hovered_hit: Option<HitId>,
    pub touch_router: TouchScrollRouter<TouchScrollTarget>,
    pub direct_drag_touch_id: Option<u64>,
    pub active_slider: Option<(SliderDrag, Rect)>,
    pub dragging_shader_3d: bool,
    pub dragging_puck: bool,
    pub last_drag_pos: Point,
    pub hits: Vec<HitTarget>,
    pub overlay_hits: Vec<HitTarget>,
    pub pending_commands: Vec<HostCommand>,

    // Custom WGSL pass handles (3 distinct live CustomDrawPass pipelines!)
    pub spectrum_pass_id: Option<CustomPipelineId>,
    pub raymarch_pass_id: Option<CustomPipelineId>,
    pub fluid_pass_id: Option<CustomPipelineId>,

    // Room 1 & 2: Overview & 6 Live Apps Showcase
    pub active_showcase_app: ShowcaseAppId,

    // Live App 1: DAW Mixer + Editable 16-Step Sequencer + Real Web Audio Synth
    pub daw_faders: [f32; 6],
    pub daw_solo: [bool; 6],
    pub daw_mute: [bool; 6],
    pub daw_pattern: [[bool; 16]; 4],
    pub daw_current_step: usize,
    pub dragging_daw_fader: Option<(usize, Rect)>,
    pub audio_enabled: bool,
    pub live_audio_bands: Option<[f32; 32]>,
    pub live_daw_vu: Option<[f32; 6]>,

    // Live App 2: Real-Time PBR 3D Raymarched Studio Viewport
    pub rm_scene: usize,
    pub rm_mat: usize,
    pub rm_yaw: f32,
    pub rm_pitch: f32,
    pub rm_zoom: f32,
    pub rm_roughness: f32,
    pub rm_spin: bool,
    pub rm_anim_time: f32,
    pub rm_viewport_rect: Rect,
    pub dragging_rm: bool,

    // Live App 3: Interactive Vortex Fluid & ParticlePool Field
    pub fluid_palette: usize,
    pub fluid_turbulence: f32,
    pub fluid_anim_time: f32,
    pub fluid_vortices: [[f32; 4]; 8],
    pub fluid_vortex_head: usize,
    pub fluid_viewport_rect: Rect,
    pub dragging_fluid: bool,
    pub fluid_particles: ParticlePool,

    // Live App 4: Daylight Finance Streaming Terminal
    pub finance_tf: usize,
    pub finance_selected_tx: usize,
    pub finance_live: bool,
    pub finance_tick_acc: f32,
    pub finance_balance: f64,
    pub finance_candles: Vec<(f32, f32, f32, f32)>,
    pub finance_hover_candle: Option<usize>,
    pub finance_plot_rect: Rect,
    pub finance_trades: Vec<(String, &'static str, String, &'static str)>,

    // Live App 5: Blueprint Node Graph CAD + Live Shader Output
    pub cad_nodes: [CadNode; 4],
    pub cad_canvas_rect: Rect,
    pub dragging_cad_node: Option<(usize, Point)>,
    pub cad_selected: usize,

    // Live App 6: Minimalist Code & Issue Workspace + HoverPillTracker + Real Notes
    pub ide_filter: usize,
    pub ide_selected: usize,
    pub ide_comment: TextInputState,
    pub ide_comment_rect: Rect,
    pub ide_comment_hit: TextInputHitMap,
    pub ide_notes: [Vec<String>; 5],
    pub ide_hover_pill: HoverPillTracker,

    // System room sub-tabs (Motion Choreography & Layout | Runtime & 11 Crates)
    pub system_tabs: Vec<TabItem>,
    pub system_tab_state: TabBarState,
    pub system_tab_indicator: SpringF32,
    pub system_tab_layout: TabBarLayout,

    // Room 3: Shaders Workbench (5 SDF + ALL 16 FX modes 0..=15)
    pub shader_mode: ShaderMode,
    pub sdf_radii: [f32; 4],
    pub sdf_shadow_blur: f32,
    pub sdf_sheen: f32,
    pub sdf_tail_dir: i8,
    pub sdf_micro_shimmer: f32,
    pub cloud_show_dots: bool,
    pub fx_spoiler_reveal: f32,
    pub fx_spoiler_target: f32,
    pub fx_gauge_value: f32,
    pub fx_ring_pct: f32,
    pub fx_ring_thickness: f32,
    pub fx_ring_handle: f32,
    pub fx_chamfer_px: f32,
    pub fx_chamfer_mask: u8,
    pub fx_grid_spacing: f32,
    pub fx_grid_glow: f32,
    pub fx_arc_sweep: f32,
    pub fx_arc_thick: f32,
    pub fx_radar_rings: u8,
    pub fx_radar_trail: f32,
    pub fx_backdrop_intensity: f32,
    pub fx_backdrop_vignette: f32,
    pub fx_ripples: Vec<ActiveRipple>,
    pub fx_coin_flip: f32,
    pub fx_coin_tilt: f32,
    pub fx_die_rx: f32,
    pub fx_die_ry: f32,
    pub fx_die_poly: bool,
    pub fx_starburst_prog: f32,
    pub selected_register_slot: usize,
    pub shader_stage_rect: Rect,

    // Room 4: Pipeline & Spectrum
    pub spectrum_playing: bool,
    pub spectrum_gain: f32,
    pub spectrum_bpm: f32,

    // Room 5: Theme::lerp Lab
    pub lerp_preset_a: ThemePreset,
    pub lerp_preset_b: ThemePreset,
    pub lerp_t: f32,
    pub lerp_animating: bool,
    pub lerp_dir: f32,

    // Room 6: Widgets, 100k VirtualList, 61 Icons
    pub widget_tabs: Vec<TabItem>,
    pub widget_tab_state: TabBarState,
    pub widget_tab_indicator: SpringF32,
    pub widget_tab_layout: TabBarLayout,
    pub widget_clicks: u32,
    pub anim_bank: AnimBank,
    pub widget_toggle: ToggleState,
    pub widget_check_a: CheckboxState,
    pub widget_check_b: CheckboxState,
    pub widget_radio: usize,
    pub widget_segment: usize,
    pub widget_segment_anim: SpringF32,
    pub widget_slider_state: SliderState,
    pub widget_dropdown_opts: Vec<DropdownOption>,
    pub widget_dropdown_state: DropdownState,
    pub widget_dropdown_trigger: Rect,
    pub widget_input: TextInputState,
    pub widget_input_rect: Rect,
    pub widget_input_hit: TextInputHitMap,
    pub widget_dialog_open: bool,
    pub dialog_presence: AnimatedPresence,
    pub widget_dialog_rects: DialogRects,
    pub avatar_tex_ids: [u64; 3],

    // 100,000-row VirtualList + SplitPane
    pub vlist_uniform_mode: bool,
    pub vlist_state: VirtualListState,
    pub vlist_viewport_rect: Rect,
    pub vlist_selected_row: Option<usize>,
    pub vlist_hovered_row: Option<usize>,
    pub vlist_filter: TextInputState,
    pub vlist_filter_rect: Rect,
    pub vlist_filter_hit: TextInputHitMap,
    pub vlist_filtered_indices: Vec<usize>,
    pub vlist_sticky_mode: bool,
    pub vlist_split_cfg: SplitPaneConfig,
    pub vlist_split_state: SplitPaneState,
    pub vlist_split_rect: Rect,

    // 61 CoreIcons
    pub icon_filter: TextInputState,
    pub icon_filter_rect: Rect,
    pub icon_filter_hit: TextInputHitMap,
    pub selected_icon_idx: usize,

    // Room 7 (Tab 0): Motion Choreography & Adaptive Layout
    pub motion_preset: MotionPreset,
    pub spring_preset_idx: usize,
    pub spring_stiffness: f32,
    pub spring_damping: f32,
    pub spring_puck: SpringVec2,
    pub spring_arena_rect: Rect,
    pub motion_particles: ParticlePool,
    pub stagger_elapsed: f32,
    pub squash_spring: SquashSpring,
    pub impulse_spring: ImpulseSpring,
    pub ease_idx: usize,
    pub bursts: Vec<FloatingBurst>,
    pub shell_sim_width: f32,
    pub shell_right_rail: f32,

    // Room 7 (Tab 1): Runtime, Platforms, 11-Crate DAG
    pub selected_platform: PlatformTarget,
    pub recovery_sim: RecoverySim,
    pub selected_crate_idx: usize,
    pub feature_flags: [bool; 10],

    // Global Animated Toast (driven by AnimatedPresence!)
    pub toast: Option<(Toast, f32)>,
    pub toast_duration: f32,
    pub toast_presence: AnimatedPresence,

    // Global Command Palette (Ctrl+K / Cmd+K)
    pub command_palette: CommandPaletteState,
    pub command_palette_layout: CommandPaletteLayout,
    pub command_palette_items: Vec<CommandPaletteItem>,
    pub widgets_retry_count: u32,
}

pub const FEATURE_FLAG_NAMES: [&str; 10] = [
    "app",
    "platform",
    "clipboard",
    "dialogs",
    "notifications",
    "tray",
    "webview",
    "android",
    "ios",
    "showcase",
];

pub const MOTION_PRESETS: [(&str, f32, f32); 5] = [
    ("SNAPPY", 420.0, 32.0),
    ("GENTLE", 220.0, 24.0),
    ("BOUNCY", 320.0, 18.0),
    ("MODAL", 380.0, 30.0),
    ("SCROLL", 260.0, 28.0),
];

pub const ALL_EASES: [(&str, Ease); 10] = [
    ("Linear", Ease::Linear),
    ("CubicIn", Ease::CubicIn),
    ("CubicOut", Ease::CubicOut),
    ("CubicInOut", Ease::CubicInOut),
    ("QuintOut", Ease::QuintOut),
    ("QuintInOut", Ease::QuintInOut),
    ("BackOut", Ease::BackOut),
    ("ElasticOut", Ease::ElasticOut),
    ("OutExpo", Ease::OutExpo),
    ("SineInOut", Ease::SineInOut),
];

fn generate_candles(seed: f32) -> Vec<(f32, f32, f32, f32)> {
    let mut out = Vec::with_capacity(28);
    let mut prev = 0.42f32;
    for i in 0..28 {
        let fi = i as f32;
        let open = prev;
        let delta =
            0.11 * (fi * 0.78 + seed * 2.9).sin() + 0.06 * (fi * 1.65 + seed).cos() + 0.008;
        let close = (open + delta).clamp(0.14, 0.88);
        let hi = (open.max(close) + 0.07 * (fi * 2.1 + seed).sin().abs()).min(0.96);
        let lo = (open.min(close) - 0.06 * (fi * 1.7 + seed).cos().abs()).max(0.05);
        out.push((open, hi, lo, close));
        prev = close;
    }
    out
}

impl ShowcaseWebApp {
    pub const VIRTUAL_TOTAL: usize = 100_000;

    pub fn new(initial_room: Room, reduced_motion: bool) -> Self {
        let initial_preset = ThemePreset::JarvisOverdrive;
        let initial_theme = initial_preset.build();
        let mut widget_input = TextInputState::new("Edit live grapheme-safe text…")
            .with_value("Vellum MK-IV GPU UI · 30 <= 31 WGSL");
        if let Some(pos) = widget_input.value.find("GPU UI") {
            widget_input.set_highlights(vec![InlineHighlightSpan::new(
                pos,
                pos + "GPU UI".len(),
                initial_theme.palette.ink_strong,
                Some(initial_theme.palette.selection),
            )]);
        }

        let vlist_filter =
            TextInputState::new("Filter 100,000 rows (e.g. 'sdf', '999', or 'zzz' for empty)…");
        let icon_filter = TextInputState::new("Search 61 CoreIcon SDF glyphs…");
        let ide_comment = TextInputState::new("Add a review note (press Enter or Post)…");

        let daw_pattern = [
            [
                true, false, false, false, true, false, false, false, true, false, false, false,
                true, false, true, false,
            ],
            [
                false, false, false, false, true, false, false, false, false, false, false, false,
                true, false, false, false,
            ],
            [
                false, true, true, true, false, true, false, true, false, true, true, true, false,
                true, false, true,
            ],
            [
                true, false, true, true, false, true, true, false, true, false, true, true, false,
                true, true, false,
            ],
        ];

        let finance_trades = vec![
            ("SOL/USDC".into(), "BUY", "+$48,200".into(), "0.4 ms"),
            ("ETH/USDC".into(), "SELL", "-$19,450".into(), "0.6 ms"),
            ("NVDA-EQ".into(), "BUY", "+$112,800".into(), "0.3 ms"),
            ("US10Y".into(), "HOLD", "+$6,120".into(), "0.5 ms"),
        ];

        let ide_notes: [Vec<String>; 5] = [
            vec![
                "Zero nested Vec<Vec> confirmed across 64-batch spatial lookback.".into(),
                "Headless pixel-diff equivalence verified: max_diff == 0.".into(),
                "FX modes 12-15 (chamfer, hud_grid, arc_ring, radar_sweep) active.".into(),
                "Interactive chamfered HUD scrollbar verified across desktop & mobile.".into(),
            ],
            vec!["VertexOut packed cleanly into 30 <= 31 components via pack2x16float.".into()],
            vec![
                "try_new_async awaits pop_error_scope natively on WebGPU & WebGL2.".into(),
                "Fresh canvas replacement prevents getContext() lock on fallback.".into(),
            ],
            vec!["Non-passive touch engine disambiguates direct drag vs swipe fling.".into()],
            vec!["Dynamic JNI RegisterNatives avoids hardcoded Java package IDs.".into()],
        ];

        let mut app = Self {
            room: initial_room,
            prev_theme: initial_theme.clone(),
            target_theme: initial_theme,
            theme_blend: 1.0,
            active_preset: initial_preset,
            density: Density::Comfortable,
            motion_intensity: if reduced_motion {
                MotionIntensity::Reduced
            } else {
                MotionIntensity::Full
            },
            ambient_enabled: true,
            reduced_motion,
            continuous_fx: !reduced_motion,

            gpu_backend_label: "WebGPU".into(),
            gpu_adapter_name: "Vellum GPU".into(),
            surface_format_label: "Bgra8UnormSrgb".into(),
            batching_enabled: true,
            last_batch_stats: BatchStats::default(),
            last_drawlist_bytes: 0,
            last_drawlist_cap_bytes: 0,
            last_uniform_binds: 1,
            last_atlas_usage_pct: 0.0,
            last_text_stats: TextCacheStats::default(),
            last_fps: 60.0,
            is_idle: false,
            frame_count: 0,
            elapsed_secs: 0.0,
            telemetry_open: false,
            mobile_menu_open: false,

            viewport: Size::new(1440.0, 900.0),
            scale_factor: 1.0,
            page_scroll: ScrollAreaState::top_anchored(),
            page_scroll_layout: None,
            page_content_h: 900.0,
            page_viewport_rect: Rect::ZERO,
            recovery_log_scroll: ScrollAreaState::top_anchored(),
            recovery_log_scroll_layout: None,
            ide_notes_scroll: ScrollAreaState::top_anchored(),
            ide_notes_scroll_layout: None,

            pointer: Point::new(-1000.0, -1000.0),
            pointer_down: false,
            hovered_hit: None,
            touch_router: TouchScrollRouter::new(),
            direct_drag_touch_id: None,
            active_slider: None,
            dragging_shader_3d: false,
            dragging_puck: false,
            last_drag_pos: Point::ZERO,
            hits: Vec::with_capacity(384),
            overlay_hits: Vec::with_capacity(64),
            pending_commands: Vec::new(),

            spectrum_pass_id: None,
            raymarch_pass_id: None,
            fluid_pass_id: None,

            active_showcase_app: ShowcaseAppId::Raymarch3D,

            daw_faders: [0.84, 0.76, 0.68, 0.62, 0.78, 0.90],
            daw_solo: [false; 6],
            daw_mute: [false; 6],
            daw_pattern,
            daw_current_step: 0,
            dragging_daw_fader: None,
            audio_enabled: false,
            live_audio_bands: None,
            live_daw_vu: None,

            rm_scene: 0,
            rm_mat: 2,
            rm_yaw: 0.42,
            rm_pitch: 0.28,
            rm_zoom: 2.68,
            rm_roughness: 0.18,
            rm_spin: true,
            rm_anim_time: 1.4,
            rm_viewport_rect: Rect::ZERO,
            dragging_rm: false,

            fluid_palette: 0,
            fluid_turbulence: 1.05,
            fluid_anim_time: 0.0,
            fluid_vortices: [
                [0.32, 0.44, 0.65, 1.0],
                [0.68, 0.56, 0.65, -1.0],
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
            ],
            fluid_vortex_head: 2,
            fluid_viewport_rect: Rect::ZERO,
            dragging_fluid: false,
            fluid_particles: ParticlePool::new(72),

            finance_tf: 1,
            finance_selected_tx: 0,
            finance_live: false,
            finance_tick_acc: 0.0,
            finance_balance: 2_894_510.18,
            finance_candles: generate_candles(0.55),
            finance_hover_candle: None,
            finance_plot_rect: Rect::ZERO,
            finance_trades,

            cad_nodes: [
                CadNode {
                    title: "Oscillator",
                    subtitle: "Harmonic Wave",
                    x: 0.03,
                    y: 0.08,
                    accent: Color::from_hex(0x52EEFF),
                    bypassed: false,
                    param_label: "Freq",
                    param_choices: &["1.0x", "2.0x", "3.5x"],
                    param_idx: 1,
                },
                CadNode {
                    title: "SDF Mask",
                    subtitle: "pack2x16float",
                    x: 0.03,
                    y: 0.64,
                    accent: Color::from_hex(0xC388FF),
                    bypassed: false,
                    param_label: "Radii",
                    param_choices: &["14/14/6/6", "28/8/28/8", "0/0/0/0"],
                    param_idx: 0,
                },
                CadNode {
                    title: "WGSL Blend",
                    subtitle: "Premul Linear",
                    x: 0.44,
                    y: 0.35,
                    accent: Color::from_hex(0x2FD08C),
                    bypassed: false,
                    param_label: "Mode",
                    param_choices: &["Chroma", "Gold", "Mono"],
                    param_idx: 0,
                },
                CadNode {
                    title: "Swapchain",
                    subtitle: "Live Preview",
                    x: 0.88,
                    y: 0.35,
                    accent: Color::from_hex(0xFFB22E),
                    bypassed: false,
                    param_label: "WGSL",
                    param_choices: &["30 <= 31", "Pre-mul", "60-480Hz"],
                    param_idx: 0,
                },
            ],
            cad_canvas_rect: Rect::ZERO,
            dragging_cad_node: None,
            cad_selected: 2,

            ide_filter: 0,
            ide_selected: 0,
            ide_comment,
            ide_comment_rect: Rect::ZERO,
            ide_comment_hit: TextInputHitMap::default(),
            ide_notes,
            ide_hover_pill: HoverPillTracker::new(),

            system_tabs: vec![
                TabItem::new("motion", "TACTILE CHOREOGRAPHY & SHELL").with_icon(CoreIcon::Play),
                TabItem::new("runtime", "RUNTIME, 6 PLATFORMS & 11 CRATES")
                    .with_icon(CoreIcon::Terminal)
                    .with_badge("11"),
            ],
            system_tab_state: TabBarState::new(0),
            system_tab_indicator: SpringF32::snappy(0.0),
            system_tab_layout: TabBarLayout::default(),

            shader_mode: ShaderMode::FxRadarSweep,
            sdf_radii: [26.0, 12.0, 26.0, 8.0],
            sdf_shadow_blur: 24.0,
            sdf_sheen: 0.09,
            sdf_tail_dir: 0,
            sdf_micro_shimmer: 0.0,
            cloud_show_dots: true,
            fx_spoiler_reveal: 0.0,
            fx_spoiler_target: 0.0,
            fx_gauge_value: 0.76,
            fx_ring_pct: 0.78,
            fx_ring_thickness: 12.0,
            fx_ring_handle: 7.0,
            fx_chamfer_px: 20.0,
            fx_chamfer_mask: ChamferMask::DIAGONAL,
            fx_grid_spacing: 42.0,
            fx_grid_glow: 0.92,
            fx_arc_sweep: 4.15,
            fx_arc_thick: 7.5,
            fx_radar_rings: 4,
            fx_radar_trail: 1.22,
            fx_backdrop_intensity: 0.92,
            fx_backdrop_vignette: 0.34,
            fx_ripples: vec![ActiveRipple {
                cx: 0.5,
                cy: 0.5,
                progress: 0.35,
            }],
            fx_coin_flip: 0.35,
            fx_coin_tilt: 0.22,
            fx_die_rx: 0.52,
            fx_die_ry: 0.78,
            fx_die_poly: false,
            fx_starburst_prog: 0.0,
            selected_register_slot: 7,
            shader_stage_rect: Rect::ZERO,

            spectrum_playing: true,
            spectrum_gain: 0.92,
            spectrum_bpm: 124.0,

            lerp_preset_a: ThemePreset::JarvisOverdrive,
            lerp_preset_b: ThemePreset::JarvisCalm,
            lerp_t: 0.0,
            lerp_animating: false,
            lerp_dir: 1.0,

            widget_tabs: vec![
                TabItem::new("controls", "HUD & PLAYFUL CONTROLS").with_icon(CoreIcon::Sliders),
                TabItem::new("vlist", "100,000-ROW VIRTUALLIST")
                    .with_icon(CoreIcon::List)
                    .with_badge("100K"),
                TabItem::new("icons", "61 COREICONS & TEXTENGINE")
                    .with_icon(CoreIcon::Sparkles)
                    .with_badge("61"),
            ],
            widget_tab_state: TabBarState::new(0),
            widget_tab_indicator: SpringF32::snappy(0.0),
            widget_tab_layout: TabBarLayout::default(),
            widget_clicks: 0,
            anim_bank: AnimBank::new().with_preset(if reduced_motion {
                MotionPreset::Reduced
            } else {
                MotionPreset::CozyChaos
            }),
            widget_toggle: ToggleState::new(true),
            widget_check_a: CheckboxState::Checked,
            widget_check_b: CheckboxState::Indeterminate,
            widget_radio: 0,
            widget_segment: 1,
            widget_segment_anim: SpringF32::snappy(1.0),
            widget_slider_state: SliderState::new(72.0),
            widget_dropdown_opts: vec![
                DropdownOption::new("spatial", "SpatialBatcher (Flat-Scratch)")
                    .with_icon(CoreIcon::Sparkles),
                DropdownOption::new("sdf", "Analytical SDF (pack2x16float)")
                    .with_icon(CoreIcon::Layers),
                DropdownOption::new("fx", "16-Mode Procedural GPU FX (0..=15)")
                    .with_icon(CoreIcon::Sun),
                DropdownOption::new("custom", "Custom WGSL RenderPass")
                    .with_icon(CoreIcon::Terminal),
            ],
            widget_dropdown_state: DropdownState::new(Some(0)),
            widget_dropdown_trigger: Rect::ZERO,
            widget_input,
            widget_input_rect: Rect::ZERO,
            widget_input_hit: TextInputHitMap::default(),
            widget_dialog_open: false,
            dialog_presence: AnimatedPresence::modal(false),
            widget_dialog_rects: DialogRects::default(),
            avatar_tex_ids: [0; 3],

            vlist_uniform_mode: true,
            vlist_state: VirtualListState::uniform(Self::VIRTUAL_TOTAL, 44.0)
                .with_row_gap(5.0)
                .with_scrollbar_config(hud_scroll_config()),
            vlist_viewport_rect: Rect::ZERO,
            vlist_selected_row: Some(3),
            vlist_hovered_row: None,
            vlist_filter,
            vlist_filter_rect: Rect::ZERO,
            vlist_filter_hit: TextInputHitMap::default(),
            vlist_filtered_indices: Vec::new(),
            vlist_sticky_mode: false,
            vlist_split_cfg: SplitPaneConfig::horizontal(240.0, 210.0),
            vlist_split_state: SplitPaneState::new(0.64),
            vlist_split_rect: Rect::ZERO,

            icon_filter,
            icon_filter_rect: Rect::ZERO,
            icon_filter_hit: TextInputHitMap::default(),
            selected_icon_idx: 55,

            motion_preset: if reduced_motion {
                MotionPreset::Reduced
            } else {
                MotionPreset::CozyChaos
            },
            spring_preset_idx: 2,
            spring_stiffness: 320.0,
            spring_damping: 18.0,
            spring_puck: SpringVec2::new(0.5, 0.5, 320.0, 18.0),
            spring_arena_rect: Rect::ZERO,
            motion_particles: ParticlePool::new(96),
            stagger_elapsed: 2.0,
            squash_spring: SquashSpring::playful(),
            impulse_spring: ImpulseSpring::new(0.0, 360.0, 16.0),
            ease_idx: 2,
            bursts: Vec::new(),
            shell_sim_width: 1280.0,
            shell_right_rail: 1.0,

            selected_platform: PlatformTarget::Wasm,
            recovery_sim: RecoverySim::default(),
            selected_crate_idx: 8,
            feature_flags: [true, true, true, true, true, true, false, false, false, false],

            toast: None,
            toast_duration: 3.4,
            toast_presence: AnimatedPresence::toast(false),

            command_palette: CommandPaletteState::new(),
            command_palette_layout: CommandPaletteLayout::default(),
            command_palette_items: Self::build_command_palette_items(),
            widgets_retry_count: 0,
        };
        app.rebuild_vlist_storage();
        app
    }

    fn build_command_palette_items() -> Vec<CommandPaletteItem> {
        let mut items = Vec::with_capacity(28);
        for (i, room) in Room::ALL.into_iter().enumerate() {
            items.push(
                CommandPaletteItem::new(
                    format!("room:{}", room.hash_slug()),
                    format!("Sector {} // {}", room.code(), room.label()),
                    "NAV",
                )
                .with_icon(room.icon())
                .with_shortcut(format!("{}", i + 1))
                .with_keywords(room.hash_slug()),
            );
        }
        for preset in ThemePreset::ALL {
            items.push(
                CommandPaletteItem::new(
                    format!("theme:{}", preset.fn_name()),
                    format!("Theme: {}", preset.full_label()),
                    "MOOD",
                )
                .with_icon(CoreIcon::Sliders)
                .with_keywords(preset.short_label()),
            );
        }
        for app_id in ShowcaseAppId::ALL {
            items.push(
                CommandPaletteItem::new(
                    format!("app:{}", app_id.code()),
                    format!("Open Live App: {}", app_id.short_label()),
                    "APP",
                )
                .with_icon(CoreIcon::Grid)
                .with_keywords(app_id.full_title()),
            );
        }
        items.push(
            CommandPaletteItem::new("fx:16", "Shader Mode 16 // Volumetric Backdrop", "SHADER")
                .with_icon(CoreIcon::Sun)
                .with_keywords("atmosphere depth glow vignette"),
        );
        items.push(
            CommandPaletteItem::new("fx:17", "Shader Mode 17 // Surface Spotlight", "SHADER")
                .with_icon(CoreIcon::Sparkles)
                .with_keywords("pointer specular highlight hover"),
        );
        items.push(
            CommandPaletteItem::new("toggle:fx", "Toggle Live FX / 0-FPS Idle Mode", "ACTION")
                .with_icon(CoreIcon::Play)
                .with_shortcut("M")
                .with_keywords("idle battery motion"),
        );
        items.push(
            CommandPaletteItem::new("toggle:batch", "Toggle SpatialBatcher", "ACTION")
                .with_icon(CoreIcon::Layers)
                .with_shortcut("B")
                .with_keywords("gpu runs performance"),
        );
        items.push(
            CommandPaletteItem::new("copy:cargo", "Copy Vellum Cargo.toml Quickstart", "ACTION")
                .with_icon(CoreIcon::Copy)
                .with_keywords("install dependency rust"),
        );
        items
    }

    pub fn is_hud_animated(&self) -> bool {
        self.continuous_fx && !self.reduced_motion && !self.motion_intensity.is_reduced()
    }

    pub fn is_dragging_any_scrollbar(&self) -> bool {
        self.page_scroll.scrollbar_dragging
            || self.vlist_state.scrollbar_dragging
            || self.recovery_log_scroll.scrollbar_dragging
            || self.ide_notes_scroll.scrollbar_dragging
    }

    pub fn is_hovering_any_scrollbar(&self) -> bool {
        self.page_scroll.scrollbar_hovered
            || self.vlist_state.scrollbar_hovered
            || self.recovery_log_scroll.scrollbar_hovered
            || self.ide_notes_scroll.scrollbar_hovered
    }

    pub fn inject_fluid_vortex(&mut self, uv_x: f32, uv_y: f32, spin_dir: f32) {
        let idx = self.fluid_vortex_head % 8;
        self.fluid_vortices[idx] = [
            uv_x.clamp(0.02, 0.98),
            uv_y.clamp(0.02, 0.98),
            1.0,
            if spin_dir >= 0.0 { 1.0 } else { -1.0 },
        ];
        self.fluid_vortex_head = (idx + 1) % 8;
    }

    pub fn reset_finance_timeframe(&mut self, tf: usize) {
        self.finance_tf = tf.min(3);
        let seeds = [0.25f32, 0.55, 0.85, 1.35];
        self.finance_candles = generate_candles(seeds[self.finance_tf]);
        self.finance_hover_candle = None;
    }

    pub fn execute_finance_trade(&mut self, is_buy: bool) {
        let delta = if is_buy { 25_000.0 } else { -25_000.0 };
        self.finance_balance = (self.finance_balance + delta).max(100_000.0);
        let syms = ["SOL/USDC", "ETH/USDC", "NVDA-EQ", "BTC/USDC"];
        let sym = syms[(self.finance_trades.len()) % syms.len()].to_string();
        let side = if is_buy { "BUY" } else { "SELL" };
        let amt = if is_buy {
            "+$25,000".into()
        } else {
            "-$25,000".into()
        };
        self.finance_trades
            .insert(0, (sym.clone(), side, amt, "0.2 ms"));
        if self.finance_trades.len() > 8 {
            self.finance_trades.truncate(8);
        }
        self.finance_selected_tx = 0;
        if let Some(last) = self.finance_candles.last_mut() {
            let nudge = if is_buy { 0.045 } else { -0.045 };
            last.3 = (last.3 + nudge).clamp(0.10, 0.92);
            last.1 = last.1.max(last.3).min(0.96);
            last.2 = last.2.min(last.3).max(0.05);
        }
        self.push_toast(Toast::success(format!(
            "Filled {side} {sym} $25,000 · 0.2 ms"
        )));
    }

    /// Generates procedural RGBA avatars uploaded to `TextureAtlas` as real external textures.
    pub fn seed_external_avatars(&mut self, atlas: &mut TextureAtlas) {
        let specs = [
            (
                Color::from_hex(0xFFB22E),
                Color::from_hex(0xE0303C),
                Color::from_hex(0xFFE0E2),
            ),
            (
                Color::from_hex(0x52EEFF),
                Color::from_hex(0x14C8E0),
                Color::from_hex(0xE0FAFF),
            ),
            (
                Color::from_hex(0xC388FF),
                Color::from_hex(0x9B4DFF),
                Color::from_hex(0xF0E6FF),
            ),
        ];
        for (i, (c_top, c_bot, accent)) in specs.into_iter().enumerate() {
            let size = 64u32;
            let mut px = vec![0u8; (size * size * 4) as usize];
            let half = size as f32 * 0.5;
            for y in 0..size {
                for x in 0..size {
                    let fx = (x as f32 + 0.5 - half) / half;
                    let fy = (y as f32 + 0.5 - half) / half;
                    let r = fx.hypot(fy);
                    let t = (fy * 0.5 + 0.5).clamp(0.0, 1.0);
                    let mut col = c_top.lerp(c_bot, t);
                    let hi = (1.0 - ((fx + 0.28).hypot(fy + 0.30) * 1.1)).clamp(0.0, 1.0);
                    col = col.lerp(accent, hi * 0.42);
                    let head_d = fx.hypot(fy + 0.16) - 0.27;
                    let body_d = (fx * 0.85).hypot(fy - 0.62) - 0.50;
                    let fg_cov = (0.5 - head_d.min(body_d) * (half * 0.6)).clamp(0.0, 1.0);
                    col = col.lerp(Color::WHITE, fg_cov * 0.85);
                    let edge_aa = (1.0 - ((r - 0.96) * half).clamp(0.0, 1.0)).clamp(0.0, 1.0);
                    let idx = ((y * size + x) * 4) as usize;
                    px[idx] = (col.r.clamp(0.0, 1.0) * 255.0).round() as u8;
                    px[idx + 1] = (col.g.clamp(0.0, 1.0) * 255.0).round() as u8;
                    px[idx + 2] = (col.b.clamp(0.0, 1.0) * 255.0).round() as u8;
                    px[idx + 3] = (edge_aa * 255.0).round() as u8;
                }
            }
            let key = format!("showcase_avatar_{i}");
            let _ = atlas.insert_named_rgba(&key, size, size, &px);
            if let Some((id, _, _)) = atlas.upsert_external_rgba(key, size, size, px) {
                self.avatar_tex_ids[i] = id;
            }
        }
    }

    /// Computes the live interpolated `Theme` for the current frame.
    pub fn current_theme(&self) -> Theme {
        let mut t = if self.room == Room::Themes && self.lerp_t > 0.001 {
            let a = self.lerp_preset_a.build();
            let b = self.lerp_preset_b.build();
            a.lerp(&b, self.lerp_t)
        } else if self.theme_blend >= 0.999 {
            self.target_theme.clone()
        } else {
            let eased = Ease::CubicOut.eval(self.theme_blend);
            self.prev_theme.lerp(&self.target_theme, eased)
        };
        t.density = self.density;
        t.motion = t.motion.scaled_for(self.motion_intensity);
        t.ambient_effects = self.ambient_enabled;
        t.reduced_motion = self.reduced_motion || self.motion_intensity.is_reduced();
        t
    }

    pub fn set_theme_preset(&mut self, preset: ThemePreset) {
        let cur = self.current_theme();
        let next = preset.build();
        self.prev_theme = cur;
        self.target_theme = next.clone();
        self.theme_blend = if self.reduced_motion { 1.0 } else { 0.0 };
        self.active_preset = preset;
        self.density = next.density;
        self.ambient_enabled = preset.is_hud_mood() || next.ambient_effects;
        self.lerp_preset_a = preset;
        self.lerp_preset_b = preset.next();
        self.lerp_t = 0.0;
        self.lerp_animating = false;

        let c = next.palette.canvas;
        let hex = format!(
            "#{:02X}{:02X}{:02X}",
            (c.r * 255.0).round() as u8,
            (c.g * 255.0).round() as u8,
            (c.b * 255.0).round() as u8
        );
        self.pending_commands.push(HostCommand::SetThemeColorHex(hex));
        self.pending_commands.push(HostCommand::AnnounceA11y(format!(
            "Switched theme to {}",
            preset.full_label()
        )));
        self.push_toast(Toast::success(format!(
            "MOOD // {}",
            preset.full_label()
        )));
    }

    pub fn set_room(&mut self, room: Room, update_hash: bool) {
        if self.room != room {
            self.room = room;
            self.page_scroll.scrollbar_dragging = false;
            self.page_scroll.scrollbar_hovered = false;
            self.page_scroll.scroll_to_top();
            self.mobile_menu_open = false;
            self.telemetry_open = false;
            self.widget_dropdown_state.open = false;
            self.unfocus_all_inputs();
            if room == Room::System && self.system_tab_state.active_index == 0 {
                self.stagger_elapsed = 0.0;
            }
            if update_hash {
                self.pending_commands
                    .push(HostCommand::SetUrlHash(room.hash_slug().into()));
            }
            self.pending_commands.push(HostCommand::AnnounceA11y(format!(
                "Navigated to {} // {}",
                room.code(),
                room.label()
            )));
        }
    }

    pub fn set_dialog_open(&mut self, open: bool) {
        self.widget_dialog_open = open;
        self.dialog_presence.set_open(open);
    }

    pub fn push_toast(&mut self, toast: Toast) {
        self.toast_duration = 2.2;
        self.toast = Some((toast.with_bottom_offset(18.0), self.toast_duration));
        self.toast_presence.set_open(true);
    }

    pub fn unfocus_all_inputs(&mut self) {
        self.widget_input.focused = false;
        self.vlist_filter.focused = false;
        self.icon_filter.focused = false;
        self.ide_comment.focused = false;
    }

    pub fn has_focused_input(&self) -> bool {
        self.widget_input.focused
            || self.vlist_filter.focused
            || self.icon_filter.focused
            || self.ide_comment.focused
    }

    /// Returns the current text of whichever text input owns keyboard/IME focus, if any.
    pub fn focused_input_value(&self) -> Option<&str> {
        if self.widget_input.focused {
            Some(self.widget_input.value.as_str())
        } else if self.vlist_filter.focused {
            Some(self.vlist_filter.value.as_str())
        } else if self.icon_filter.focused {
            Some(self.icon_filter.value.as_str())
        } else if self.ide_comment.focused {
            Some(self.ide_comment.value.as_str())
        } else {
            None
        }
    }

    /// Replaces the focused input's value from the mobile soft-keyboard IME bridge, bounding
    /// pasted text to [`MAX_IME_INPUT_CHARS`] characters so huge clipboard pastes stay responsive.
    pub fn set_focused_input_text(&mut self, raw: &str) -> bool {
        let bounded: String = raw
            .chars()
            .filter(|&c| c != '\r' && c != '\n')
            .take(MAX_IME_INPUT_CHARS)
            .collect();
        if self.widget_input.focused {
            if self.widget_input.value == bounded {
                return false;
            }
            self.widget_input.set_value(bounded);
            return true;
        }
        if self.vlist_filter.focused {
            if self.vlist_filter.value == bounded {
                return false;
            }
            self.vlist_filter.set_value(bounded);
            self.rebuild_vlist_storage();
            return true;
        }
        if self.icon_filter.focused {
            if self.icon_filter.value == bounded {
                return false;
            }
            self.icon_filter.set_value(bounded);
            return true;
        }
        if self.ide_comment.focused {
            if self.ide_comment.value == bounded {
                return false;
            }
            self.ide_comment.set_value(bounded);
            return true;
        }
        false
    }

    pub fn rebuild_vlist_storage(&mut self) {
        let q = self.vlist_filter.value.trim().to_ascii_lowercase();
        self.vlist_filtered_indices.clear();
        let count = if q.is_empty() {
            Self::VIRTUAL_TOTAL
        } else {
            let categories = [
                "sdf_rounded_box",
                "tex_glyph_atlas",
                "fx_chamfer_rect",
                "fx_hud_grid",
                "fx_radar_sweep",
                "custom_wgsl_pass",
                "spatial_batch_run",
                "surface_recovery",
            ];
            for i in 0..Self::VIRTUAL_TOTAL {
                let cat = categories[i % categories.len()];
                if cat.contains(&q) || (i + 1).to_string().contains(&q) {
                    self.vlist_filtered_indices.push(i);
                    if self.vlist_filtered_indices.len() >= 10_000 {
                        break;
                    }
                }
            }
            self.vlist_filtered_indices.len()
        };

        let saved_sticky = self.vlist_sticky_mode;
        let sb_cfg = hud_scroll_config().with_sticky_to_bottom(saved_sticky);
        if self.vlist_uniform_mode {
            self.vlist_state = VirtualListState::uniform(count, 44.0)
                .with_row_gap(5.0)
                .with_scrollbar_config(sb_cfg)
                .with_sticky_to_bottom(saved_sticky);
        } else {
            let heights: Vec<f32> = (0..count)
                .map(|i| match i % 4 {
                    0 => 40.0,
                    1 => 56.0,
                    2 => 44.0,
                    _ => 68.0,
                })
                .collect();
            self.vlist_state = VirtualListState::variable(heights)
                .with_row_gap(5.0)
                .with_scrollbar_config(sb_cfg)
                .with_sticky_to_bottom(saved_sticky);
        }
        if count == 0 {
            self.vlist_selected_row = None;
        } else if self.vlist_selected_row.is_none_or(|r| r >= count) {
            self.vlist_selected_row = Some(0);
        }
    }

    pub fn vlist_source_row(&self, visible_idx: usize) -> usize {
        if self.vlist_filter.value.trim().is_empty() {
            visible_idx
        } else {
            self.vlist_filtered_indices
                .get(visible_idx)
                .copied()
                .unwrap_or(visible_idx)
        }
    }

    pub fn build_cargo_toml_line(&self) -> String {
        let mut active = Vec::new();
        for (i, &on) in self.feature_flags.iter().enumerate() {
            if on {
                active.push(FEATURE_FLAG_NAMES[i]);
            }
        }
        if active.is_empty() {
            "vellum = { version = \"0.1\", default-features = false } # WASM-clean core stack".into()
        } else if active == ["app", "platform", "clipboard", "dialogs", "notifications", "tray"] {
            "vellum = \"0.1\" # Full desktop default features".into()
        } else {
            let quoted: Vec<String> = active.iter().map(|f| format!("\"{f}\"")).collect();
            format!(
                "vellum = {{ version = \"0.1\", default-features = false, features = [{}] }}",
                quoted.join(", ")
            )
        }
    }

    /// Returns `true` if another frame should be scheduled immediately (for Zero-Idle `0 FPS`!).
    pub fn step(&mut self, dt: f32) -> bool {
        let dt = dt.clamp(0.0, 0.05);
        self.elapsed_secs += dt as f64;
        let reduced = self.reduced_motion || self.motion_intensity.is_reduced();
        let mut animating = self.is_hud_animated();

        if self.theme_blend < 1.0 {
            self.theme_blend = (self.theme_blend + dt * 3.8).min(1.0);
            animating = true;
        }

        if self.room == Room::Themes && self.lerp_animating && !reduced {
            self.lerp_t += dt * 0.42 * self.lerp_dir;
            if self.lerp_t >= 1.0 {
                self.lerp_t = 1.0;
                self.lerp_dir = -1.0;
            } else if self.lerp_t <= 0.0 {
                self.lerp_t = 0.0;
                self.lerp_dir = 1.0;
            }
            animating = true;
        }

        // Scroll physics (page + nested panels + 100k VirtualList)
        if self.page_scroll.step(dt) {
            animating = true;
        }
        if self.recovery_log_scroll.step(dt) {
            animating = true;
        }
        if self.ide_notes_scroll.step(dt) {
            animating = true;
        }
        if self.room == Room::Widgets
            && self.widget_tab_state.active_index == 1
            && self.vlist_state.step(dt)
        {
            animating = true;
        }

        // Widget springs & AnimatedPresence overlays
        if self.anim_bank.step_all(dt, reduced) {
            animating = true;
        }
        if self.widget_toggle.step(dt, reduced) {
            animating = true;
        }
        if self.widget_segment_anim.step(dt, reduced) {
            animating = true;
        }
        if self.widget_tab_indicator.step(dt, reduced) {
            animating = true;
        }
        if self.system_tab_indicator.step(dt, reduced) {
            animating = true;
        }
        if self
            .dialog_presence
            .step_with_preset(dt, self.motion_preset, reduced)
        {
            animating = true;
        }
        if self.ide_hover_pill.step(dt, reduced) {
            animating = true;
        }

        // Overview & 6 Live Apps motion
        if matches!(self.room, Room::Overview | Room::Apps) {
            match self.active_showcase_app {
                ShowcaseAppId::DawMixer => {
                    if self.spectrum_playing && !reduced {
                        if !self.audio_enabled {
                            let beat_step =
                                ((self.elapsed_secs as f32) * (self.spectrum_bpm / 60.0) * 4.0)
                                    as usize;
                            self.daw_current_step = beat_step % 16;
                        }
                        if self.continuous_fx {
                            animating = true;
                        }
                    }
                }
                ShowcaseAppId::Raymarch3D => {
                    if self.rm_spin && !self.dragging_rm && !reduced && self.continuous_fx {
                        self.rm_anim_time += dt;
                        self.rm_yaw += dt * 0.28;
                        animating = true;
                    }
                }
                ShowcaseAppId::FluidSim => {
                    if !reduced && self.continuous_fx {
                        self.fluid_anim_time += dt;
                        animating = true;
                    }
                    for v in &mut self.fluid_vortices {
                        if v[2] > 0.005 {
                            v[2] = (v[2] - dt * 0.42).max(0.0);
                            animating = true;
                        }
                    }
                    if self.fluid_particles.step(dt, reduced) {
                        animating = true;
                    }
                }
                ShowcaseAppId::DaylightFinance => {
                    if self.finance_live && !reduced && self.continuous_fx {
                        self.finance_tick_acc += dt;
                        if self.finance_tick_acc >= 0.45 {
                            self.finance_tick_acc = 0.0;
                            let t = self.elapsed_secs as f32;
                            let delta = 0.032 * (t * 2.7).sin() + 0.018 * (t * 5.3).cos();
                            if let Some(last) = self.finance_candles.last_mut() {
                                last.3 = (last.3 + delta).clamp(0.14, 0.90);
                                last.1 = last.1.max(last.3).min(0.96);
                                last.2 = last.2.min(last.3).max(0.05);
                            }
                            self.finance_balance += (delta as f64) * 18_500.0;
                        }
                        animating = true;
                    }
                }
                ShowcaseAppId::NodeGraphCad => {
                    if !self.cad_nodes[0].bypassed && !reduced && self.continuous_fx {
                        animating = true;
                    }
                }
                ShowcaseAppId::CodeWorkspace => {}
            }
        }

        // Shader workbench animations
        if self.room == Room::Shaders {
            if self.sdf_micro_shimmer > 0.0 {
                self.sdf_micro_shimmer += dt * 1.45;
                if self.sdf_micro_shimmer >= 1.0 {
                    self.sdf_micro_shimmer = 0.0;
                } else {
                    animating = true;
                }
            }
            if (self.fx_spoiler_reveal - self.fx_spoiler_target).abs() > 0.002 {
                if reduced {
                    self.fx_spoiler_reveal = self.fx_spoiler_target;
                } else {
                    self.fx_spoiler_reveal +=
                        (self.fx_spoiler_target - self.fx_spoiler_reveal) * (dt * 7.0).min(1.0);
                    animating = true;
                }
            }
            if !self.fx_ripples.is_empty() {
                for r in &mut self.fx_ripples {
                    r.progress += dt * 0.72;
                }
                self.fx_ripples.retain(|r| r.progress < 1.0);
                if !self.fx_ripples.is_empty() {
                    animating = true;
                }
            }
            if self.fx_starburst_prog > 0.0 {
                self.fx_starburst_prog += dt * 0.85;
                if self.fx_starburst_prog >= 1.0 {
                    self.fx_starburst_prog = 0.0;
                } else {
                    animating = true;
                }
            }
            if !reduced && !self.dragging_shader_3d && self.continuous_fx {
                if self.shader_mode == ShaderMode::FxCoin {
                    self.fx_coin_flip += 0.9 * dt;
                } else if self.shader_mode == ShaderMode::FxDie {
                    self.fx_die_rx += 0.55 * dt;
                    self.fx_die_ry += 0.82 * dt;
                }
                if self.shader_mode.is_continuous() {
                    animating = true;
                }
            }
        }

        // Pipeline spectrum pass
        if self.room == Room::Pipeline && self.spectrum_playing && self.continuous_fx && !reduced {
            animating = true;
        }

        // System -> Tactile Motion Choreography
        if self.room == Room::System && self.system_tab_state.active_index == 0 {
            self.spring_puck.x.stiffness = self.spring_stiffness;
            self.spring_puck.x.damping = self.spring_damping;
            self.spring_puck.y.stiffness = self.spring_stiffness;
            self.spring_puck.y.damping = self.spring_damping;
            if !self.dragging_puck && self.spring_puck.step(dt, reduced) {
                animating = true;
            }
            if self.motion_particles.step(dt, reduced) {
                animating = true;
            }
            if self.squash_spring.step(dt, reduced) {
                animating = true;
            }
            if self.impulse_spring.step(dt, reduced) {
                animating = true;
            }
            if self.stagger_elapsed < 1.2 {
                self.stagger_elapsed = (self.stagger_elapsed + dt).min(1.2);
                animating = true;
            }
            if FloatingBurst::step_all(&mut self.bursts, dt) {
                animating = true;
            }
        }

        // Keep Web Audio sequencer pumping lookahead notes whenever live sound is playing
        if self.audio_enabled && self.spectrum_playing {
            animating = true;
        }

        // Animated Toast lifecycle (AnimatedPresence smooth enter + exit!)
        if let Some((_, ref mut ttl)) = self.toast {
            *ttl -= dt;
            if *ttl <= 0.0 {
                self.toast_presence.set_open(false);
            } else {
                animating = true;
            }
        }
        if self
            .toast_presence
            .step_with_preset(dt, self.motion_preset, reduced)
        {
            animating = true;
        }
        if !self.toast_presence.should_render() {
            self.toast = None;
        }
        if self.command_palette.step(dt, reduced) {
            animating = true;
        }

        animating
    }
}
