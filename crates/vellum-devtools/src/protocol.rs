//! Versioned, additive-safe DevTools wire protocol shared between live `vellum-app`
//! bridges, headless sandboxes, `vellum-mcp`, and CLI clients.

use std::fmt;

use serde::{Deserialize, Serialize};
use vellum_core::{A11yNode, Color, ColorScheme, CursorKind, Edges, FocusId, Modifiers, Rect, Size, UiEvent, ViewportClass};
use vellum_text::CapturedTextSpan;
use vellum_theme::{Density, Theme};

/// Wire protocol major version for compatibility checks.
pub const PROTOCOL_VERSION: u32 = 1;

/// Maximum wire line size (32 MiB — accommodates lossless 4K base64 PNG responses while
/// bounding memory allocation against malformed peers).
pub const MAX_WIRE_LINE_BYTES: usize = 32 * 1024 * 1024;

/// Configuration controlling embedded Vellum DevTools in `vellum-app`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevtoolsConfig {
    /// Explicitly enable the authenticated loopback DevTools bridge regardless of env vars.
    pub enabled: bool,
    /// When `true` (default), also enable automatically when `VELLUM_DEVTOOLS` is set to
    /// `"1"`, `"true"`, `"yes"`, or `"on"`.
    pub auto_from_env: bool,
    /// Optional human-friendly session name (also overridden by `VELLUM_DEVTOOLS_SESSION`).
    pub session_name: Option<String>,
    /// Allow toggling the in-app DevTools HUD overlay via `F12` or `Ctrl+Shift+I` while
    /// DevTools is active.
    pub hotkey_enabled: bool,
}

impl Default for DevtoolsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_from_env: true,
            session_name: None,
            hotkey_enabled: true,
        }
    }
}

impl DevtoolsConfig {
    /// Explicitly enables DevTools regardless of environment variables.
    pub fn enabled() -> Self {
        Self {
            enabled: true,
            ..Self::default()
        }
    }

    /// Disables DevTools completely (ignoring `VELLUM_DEVTOOLS`).
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            auto_from_env: false,
            session_name: None,
            hotkey_enabled: false,
        }
    }

    /// Attaches a custom session name for easier identification in multi-app setups.
    pub fn with_session_name(mut self, name: impl Into<String>) -> Self {
        self.session_name = Some(name.into());
        self
    }

    /// Controls whether the in-app `F12` / `Ctrl+Shift+I` HUD overlay hotkey is active.
    pub fn with_hotkey_enabled(mut self, enabled: bool) -> Self {
        self.hotkey_enabled = enabled;
        self
    }

    /// Resolves whether DevTools should start for the current process.
    pub fn should_start(&self) -> bool {
        if self.enabled {
            return true;
        }
        if !self.auto_from_env {
            return false;
        }
        env_truthy("VELLUM_DEVTOOLS")
    }

    /// Returns the effective optional session name (`VELLUM_DEVTOOLS_SESSION` overrides config).
    pub fn effective_session_name(&self) -> Option<String> {
        std::env::var("VELLUM_DEVTOOLS_SESSION")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.session_name.clone())
    }
}

/// Returns `true` if environment variable `key` is set to a truthy value (`1`, `true`, `yes`, `on`).
pub fn env_truthy(key: &str) -> bool {
    std::env::var(key).ok().is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

/// On-disk session discovery manifest written to a user-private runtime directory.
/// Contains the secret per-process bearer `token`; NEVER expose `SessionManifest` directly
/// to untrusted outputs — project to [`SessionSummary`] instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionManifest {
    pub session_id: String,
    pub pid: u32,
    pub app_title: String,
    pub addr: String,
    pub token: String,
    pub protocol_version: u32,
    pub started_at_unix_ms: u64,
    #[serde(default)]
    pub workspace_hint: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

impl SessionManifest {
    /// Projects this manifest into a redaction-safe [`SessionSummary`] omitting the bearer token.
    pub fn to_summary(&self) -> SessionSummary {
        SessionSummary {
            session_id: self.session_id.clone(),
            pid: self.pid,
            app_title: self.app_title.clone(),
            addr: self.addr.clone(),
            protocol_version: self.protocol_version,
            started_at_unix_ms: self.started_at_unix_ms,
            workspace_hint: self.workspace_hint.clone(),
            capabilities: self.capabilities.clone(),
            kind: SessionKind::LiveApp,
        }
    }
}

/// Distinguishes a live native Vellum app from an in-process headless showcase sandbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    #[default]
    LiveApp,
    HeadlessSandbox,
}

/// Redaction-safe summary of a reachable Vellum DevTools session (never contains auth tokens).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    pub session_id: String,
    pub pid: u32,
    pub app_title: String,
    pub addr: String,
    pub protocol_version: u32,
    pub started_at_unix_ms: u64,
    #[serde(default)]
    pub workspace_hint: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub kind: SessionKind,
}

/// Authenticated client-to-server request envelope over loopback NDJSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WireRequest {
    pub id: u64,
    pub token: String,
    pub command: DevCommand,
}

/// Server-to-client response envelope over loopback NDJSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WireResponse {
    pub id: u64,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<DevResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<DevError>,
}

impl WireResponse {
    pub fn ok(id: u64, result: DevResult) -> Self {
        Self {
            id,
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: u64, error: DevError) -> Self {
        Self {
            id,
            ok: false,
            result: None,
            error: Some(error),
        }
    }
}

/// Structured machine-readable error with retryability and actionable caller guidance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl DevError {
    pub fn new(
        code: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
        hint: Option<String>,
    ) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            retryable,
            hint,
        }
    }

    pub fn unauthorized() -> Self {
        Self::new(
            "unauthorized",
            "Missing or invalid DevTools session token",
            false,
            Some("Re-discover the active session manifest and send its current token.".into()),
        )
    }

    pub fn invalid_argument(msg: impl Into<String>, hint: Option<String>) -> Self {
        Self::new("invalid_argument", msg, false, hint)
    }

    pub fn internal(msg: impl Into<String>) -> Self {
        Self::new("internal_error", msg, true, None)
    }

    pub fn unavailable(msg: impl Into<String>, hint: Option<String>) -> Self {
        Self::new("unavailable", msg, true, hint)
    }
}

impl fmt::Display for DevError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)?;
        if let Some(ref hint) = self.hint {
            write!(f, " (hint: {hint})")?;
        }
        Ok(())
    }
}

impl std::error::Error for DevError {}

/// Every command supported across the Vellum DevTools bridge.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DevCommand {
    Ping,
    Inspect {
        #[serde(default)]
        include_draw_ops: bool,
        #[serde(default = "default_true")]
        include_text: bool,
        #[serde(default = "default_true")]
        include_a11y: bool,
        #[serde(default = "default_true")]
        include_app_state: bool,
        #[serde(default)]
        max_draw_ops: Option<usize>,
    },
    Screenshot {
        #[serde(default)]
        annotate: bool,
        #[serde(default)]
        region: Option<Rect>,
        #[serde(default)]
        max_dim: Option<u32>,
    },
    Pick {
        x: f32,
        y: f32,
    },
    Act {
        steps: Vec<ActionStep>,
        #[serde(default = "default_settle_frames")]
        settle_frames: u32,
        #[serde(default = "default_true")]
        capture_diff: bool,
    },
    Audit {
        #[serde(default = "default_true")]
        check_contrast: bool,
        #[serde(default = "default_true")]
        check_layout: bool,
        #[serde(default = "default_true")]
        check_tofu: bool,
        #[serde(default = "default_true")]
        check_touch_targets: bool,
        #[serde(default = "default_true")]
        check_a11y: bool,
        #[serde(default = "default_true")]
        check_perf: bool,
    },
    GetTheme,
    SetThemePreset {
        preset: String,
    },
    PatchTheme {
        patch: serde_json::Value,
    },
    SetHighlights {
        highlights: Vec<HighlightOverlay>,
        #[serde(default)]
        ttl_secs: Option<f32>,
    },
    ClearHighlights,
    ToggleOverlay {
        #[serde(default)]
        visible: Option<bool>,
        #[serde(default)]
        inspect_mode: Option<bool>,
    },
    ViewportMatrix {
        viewports: Vec<ViewportSpec>,
        #[serde(default = "default_true")]
        audit: bool,
        #[serde(default)]
        capture_screenshots: bool,
        #[serde(default)]
        annotate: bool,
    },
    RecordControl {
        action: RecordAction,
        #[serde(default)]
        test_name: Option<String>,
    },
    DrainEvents {
        #[serde(default)]
        since_seq: Option<u64>,
        #[serde(default)]
        limit: Option<usize>,
    },
    Telemetry,
    AppCommand {
        name: String,
        #[serde(default)]
        args: serde_json::Value,
    },
}

const fn default_true() -> bool {
    true
}

const fn default_settle_frames() -> u32 {
    1
}

/// Discriminated response payloads returned by [`DevCommand`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DevResult {
    Pong(SessionSummary),
    Inspection(Box<FrameInspection>),
    Screenshot(Box<ScreenshotResult>),
    Pick(Box<PickResult>),
    Act(Box<ActionDiff>),
    Audit(Box<AuditReport>),
    Theme(Box<ThemePatchResult>),
    HighlightsAck { active_count: usize },
    OverlayAck { visible: bool, inspect_mode: bool },
    ViewportMatrix(Box<ViewportMatrixResult>),
    Record(Box<RecordResult>),
    Events { events: Vec<DevEvent>, latest_seq: u64 },
    Telemetry(Box<TelemetryReport>),
    AppCommandResult { value: serde_json::Value },
}

/// Single interactive UI step inside [`DevCommand::Act`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ActionStep {
    Click {
        x: f32,
        y: f32,
    },
    /// Click the center of a semantic target resolved by `#N` annotation mark, A11y label,
    /// A11y `FocusId` numeric/string hash, or captured rendered text substring.
    ClickTarget {
        query: String,
    },
    RightClick {
        x: f32,
        y: f32,
    },
    DoubleClick {
        x: f32,
        y: f32,
    },
    Hover {
        x: f32,
        y: f32,
    },
    Drag {
        from_x: f32,
        from_y: f32,
        to_x: f32,
        to_y: f32,
        #[serde(default = "default_drag_steps")]
        steps: usize,
    },
    Scroll {
        #[serde(default)]
        x: Option<f32>,
        #[serde(default)]
        y: Option<f32>,
        dx: f32,
        dy: f32,
    },
    TypeText {
        text: String,
    },
    PressKey {
        key: String,
        #[serde(default)]
        mods: Modifiers,
    },
    Focus {
        query: String,
    },
    Resize {
        width: f32,
        height: f32,
        #[serde(default)]
        scale_factor: Option<f32>,
    },
    SetInsets {
        top: f32,
        right: f32,
        bottom: f32,
        left: f32,
    },
    WaitFrames {
        #[serde(default = "default_settle_frames")]
        count: u32,
    },
    AdvanceTime {
        dt_s: f32,
    },
    AppCommand {
        name: String,
        #[serde(default)]
        args: serde_json::Value,
    },
}

const fn default_drag_steps() -> usize {
    8
}

/// Complete inspection snapshot of a rendered Vellum frame.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameInspection {
    pub app_title: String,
    pub frame_number: u64,
    pub time_s: f64,
    pub viewport: Size,
    pub scale_factor: f32,
    pub viewport_class: ViewportClass,
    pub insets: Edges,
    pub focused_window: bool,
    pub system_color_scheme: ColorScheme,
    pub reduced_motion: bool,
    pub cursor: CursorKind,
    pub theme: ThemeSummary,
    pub focus: FocusSummary,
    pub a11y_nodes: Vec<A11yNode>,
    pub a11y_roots: Vec<FocusId>,
    pub captured_text: Vec<CapturedTextSpan>,
    pub draw_summary: DrawSummary,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub draw_ops: Vec<DrawOpSummary>,
    pub batch: BatchSummary,
    pub atlas: AtlasSummary,
    pub text_cache: TextCacheSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_state: Option<serde_json::Value>,
    pub pending_human_pins: usize,
    pub overlay_visible: bool,
    pub inspect_mode: bool,
    pub recording: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeSummary {
    pub name: String,
    pub scheme: ColorScheme,
    pub density: Density,
    pub canvas_hex: String,
    pub card_hex: String,
    pub primary_hex: String,
    pub ink_hex: String,
    pub ink_muted_hex: String,
}

impl ThemeSummary {
    pub fn from_theme(theme: &Theme) -> Self {
        Self {
            name: theme.name.clone(),
            scheme: theme.scheme,
            density: theme.density,
            canvas_hex: theme.palette.canvas.to_hex_rgb(),
            card_hex: theme.palette.card.to_hex_rgb(),
            primary_hex: theme.palette.primary.to_hex_rgb(),
            ink_hex: theme.palette.ink.to_hex_rgb(),
            ink_muted_hex: theme.palette.ink_muted.to_hex_rgb(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FocusSummary {
    pub focused: Option<FocusId>,
    pub focused_label: Option<String>,
    pub focus_visible: bool,
    pub focusable_count: usize,
    pub focusable_order: Vec<FocusId>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DrawSummary {
    pub total_ops: usize,
    pub sdf_count: usize,
    pub tex_count: usize,
    pub fx_count: usize,
    pub custom_count: usize,
    pub draw_list_bytes: usize,
    pub allocated_bytes: usize,
    pub fx_modes_used: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawOpSummary {
    pub op_index: usize,
    pub kind: String,
    pub rect: Rect,
    pub clip_rect: Rect,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_hex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_hex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BatchSummary {
    pub total_ops: usize,
    pub draw_runs: usize,
    pub sdf_instances: usize,
    pub tex_instances: usize,
    pub fx_instances: usize,
    pub custom_draws: usize,
    pub batch_ratio: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AtlasSummary {
    pub width: u32,
    pub height: u32,
    pub used_height: u32,
    pub usage_pct: f32,
    pub external_count: usize,
    pub external_bytes: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextCacheSummary {
    pub shape_hits: u64,
    pub shape_misses: u64,
    pub glyph_hits: u64,
    pub glyph_misses: u64,
    pub culled_draws: u64,
    pub evictions: u64,
    pub hit_rate: f32,
}

/// Numbered Set-of-Marks annotation label painted on an annotated screenshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnnotationMark {
    pub mark: usize,
    pub kind: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus_id: Option<FocusId>,
    pub bounds: Rect,
}

/// Encoded PNG screenshot returned from a live or sandboxed Vellum window.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenshotResult {
    pub width: u32,
    pub height: u32,
    pub logical_size: Size,
    pub scale_factor: f32,
    pub png_base64: String,
    pub mean_rgb: [f32; 3],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<AnnotationMark>,
}

/// GPU X-Ray hit-inspection result at a logical `(x, y)` coordinate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PickResult {
    pub logical_x: f32,
    pub logical_y: f32,
    pub physical_x: u32,
    pub physical_y: u32,
    pub pixel_rgba: [u8; 4],
    pub pixel_hex: String,
    pub a11y_hits: Vec<A11yNode>,
    pub text_hits: Vec<CapturedTextSpan>,
    pub draw_hits: Vec<DrawOpSummary>,
}

/// Diff returned after executing [`DevCommand::Act`], telling the AI immediately what changed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionDiff {
    pub executed_steps: usize,
    pub resolved_targets: Vec<String>,
    pub focus_before: Option<FocusId>,
    pub focus_after: Option<FocusId>,
    pub cursor_after: CursorKind,
    pub added_text: Vec<String>,
    pub removed_text: Vec<String>,
    pub a11y_count_before: usize,
    pub a11y_count_after: usize,
    pub changed_a11y_labels: Vec<String>,
    pub pixel_changed_ratio: Option<f64>,
    pub theme_name_after: String,
    pub viewport_after: Size,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub app_command_results: Vec<serde_json::Value>,
}

/// AI-driven visual callout drawn directly on the live Vellum window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HighlightOverlay {
    pub rect: Rect,
    pub label: String,
    /// Optional tone hint: `"primary"`, `"warning"`, `"danger"`, `"success"`, `"info"`.
    #[serde(default)]
    pub tone: Option<String>,
}

/// Responsive viewport target for [`DevCommand::ViewportMatrix`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewportSpec {
    pub name: String,
    pub width: f32,
    pub height: f32,
    #[serde(default = "default_scale")]
    pub scale_factor: f32,
    #[serde(default)]
    pub insets: Option<Edges>,
}

const fn default_scale() -> f32 {
    1.0
}

impl ViewportSpec {
    pub fn standard_responsive_set() -> Vec<Self> {
        vec![
            Self {
                name: "mobile_compact".into(),
                width: 360.0,
                height: 800.0,
                scale_factor: 1.0,
                insets: None,
            },
            Self {
                name: "tablet_medium".into(),
                width: 768.0,
                height: 1024.0,
                scale_factor: 1.0,
                insets: None,
            },
            Self {
                name: "desktop_expanded".into(),
                width: 1280.0,
                height: 800.0,
                scale_factor: 1.0,
                insets: None,
            },
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewportMatrixEntry {
    pub spec: ViewportSpec,
    pub viewport_class: ViewportClass,
    pub a11y_count: usize,
    pub text_count: usize,
    pub draw_ops: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit: Option<AuditReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<ScreenshotResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewportMatrixResult {
    pub entries: Vec<ViewportMatrixEntry>,
    pub restored_viewport: Size,
    pub restored_scale_factor: f32,
}

/// Recording control verb for [`DevCommand::RecordControl`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordAction {
    Start,
    Stop,
    Status,
    Clear,
}

/// Single captured interaction event in the repro recorder.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordedEvent {
    pub offset_ms: u64,
    pub event: UiEvent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_hint: Option<String>,
}

/// Result of [`DevCommand::RecordControl`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordResult {
    pub recording: bool,
    pub event_count: usize,
    pub viewport: Size,
    pub scale_factor: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<RecordedEvent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generated_rust_test: Option<String>,
}

/// Human-in-app pinned element feedback delivered to the AI harness.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumanPinEvent {
    pub x: f32,
    pub y: f32,
    pub note: String,
    pub rect: Rect,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a11y_node: Option<A11yNode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_span: Option<CapturedTextSpan>,
    pub pixel_hex: String,
}

/// Bidirectional event pushed from a Vellum app into its DevTools inbox.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DevEvent {
    HumanPin {
        seq: u64,
        timestamp_ms: u64,
        pin: Box<HumanPinEvent>,
    },
    ConsoleLog {
        seq: u64,
        timestamp_ms: u64,
        level: String,
        message: String,
    },
    GpuError {
        seq: u64,
        timestamp_ms: u64,
        error_class: String,
        detail: String,
        action: String,
    },
    TelemetryAlert {
        seq: u64,
        timestamp_ms: u64,
        alert: String,
        detail: String,
    },
    ThemeChanged {
        seq: u64,
        timestamp_ms: u64,
        theme_name: String,
    },
}

impl DevEvent {
    pub const fn seq(&self) -> u64 {
        match self {
            Self::HumanPin { seq, .. }
            | Self::ConsoleLog { seq, .. }
            | Self::GpuError { seq, .. }
            | Self::TelemetryAlert { seq, .. }
            | Self::ThemeChanged { seq, .. } => *seq,
        }
    }
}

/// Deep GPU & frame profiling report returned by [`DevCommand::Telemetry`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryReport {
    pub app_title: String,
    pub frame_count: u64,
    pub uptime_secs: f64,
    pub viewport: Size,
    pub scale_factor: f32,
    pub batch: BatchSummary,
    pub draw: DrawSummary,
    pub atlas: AtlasSummary,
    pub text_cache: TextCacheSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu_adapter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu_backend: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub present_mode: Option<String>,
    pub cpu_p50_ms: f32,
    pub cpu_p95_ms: f32,
    pub cpu_max_ms: f32,
    pub gpu_p50_ms: f32,
    pub gpu_p95_ms: f32,
    pub gpu_max_ms: f32,
    pub jank_16ms: u32,
    pub jank_33ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditCategory {
    LayoutOverflow,
    Overlap,
    Contrast,
    TofuGlyph,
    TextClipping,
    TouchTarget,
    Accessibility,
    Performance,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuditFinding {
    pub severity: AuditSeverity,
    pub category: AuditCategory,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rect: Option<Rect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditReport {
    pub score: u8,
    pub errors: usize,
    pub warnings: usize,
    pub infos: usize,
    pub viewport: Size,
    pub viewport_class: ViewportClass,
    pub checked_text_spans: usize,
    pub checked_a11y_nodes: usize,
    pub findings: Vec<AuditFinding>,
}

/// Summary of pixel comparison between a baseline snapshot and a new frame.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PixelDiffSummary {
    pub baseline_name: String,
    pub width: u32,
    pub height: u32,
    pub total_pixels: usize,
    pub mismatched_pixels: usize,
    pub mismatch_ratio: f64,
    pub max_channel_delta: u8,
    pub mean_abs_error: f64,
    pub psnr_db: f64,
    pub passed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff_png_base64: Option<String>,
}

/// Response from `GetTheme`, `SetThemePreset`, and `PatchTheme`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemePatchResult {
    pub summary: ThemeSummary,
    pub theme: Theme,
    pub rust_snippet: String,
}

/// WGSL/WebGL2/Mali validation diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShaderDiagnostic {
    pub severity: AuditSeverity,
    pub rule: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShaderEntryBudget {
    pub entry_point: String,
    pub inter_stage_components: u32,
    pub recommended_limit: u32,
    pub hard_webgl2_limit: u32,
    pub within_budget: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShaderCheckReport {
    pub shader_name: String,
    pub valid_wgsl: bool,
    pub valid_webgl2_glsl: bool,
    pub mali_s0032_safe: bool,
    pub within_component_budget: bool,
    pub entry_budgets: Vec<ShaderEntryBudget>,
    pub diagnostics: Vec<ShaderDiagnostic>,
}

/// Resolves one of Vellum's 8 built-in theme presets by flexible case/separator-insensitive name.
pub fn apply_theme_preset(name: &str) -> Result<Theme, String> {
    let norm = name
        .trim()
        .to_ascii_lowercase()
        .replace(['-', ' '], "_");
    match norm.as_str() {
        "jarvis_overdrive" | "overdrive" | "default" => Ok(Theme::jarvis_overdrive()),
        "jarvis_calm" | "calm" => Ok(Theme::jarvis_calm()),
        "jarvis_ai_active" | "ai_active" | "ai" => Ok(Theme::jarvis_ai_active()),
        "jarvis_elevated" | "elevated" => Ok(Theme::jarvis_elevated()),
        "velvet_dark" | "velvet" => Ok(Theme::velvet_dark()),
        "daylight_paper" | "daylight" | "light" => Ok(Theme::daylight_paper()),
        "obsidian_studio" | "obsidian" | "studio" => Ok(Theme::obsidian_studio()),
        "high_contrast" | "hc" | "aaa" => Ok(Theme::high_contrast()),
        _ => Err(format!(
            "Unknown theme preset '{name}'. Valid presets: jarvis_overdrive, jarvis_calm, \
             jarvis_ai_active, jarvis_elevated, velvet_dark, daylight_paper, obsidian_studio, high_contrast"
        )),
    }
}

/// Recursively merges a JSON patch into a [`Theme`], accepting CSS hex strings (`"#RRGGBB"` /
/// `"#RRGGBBAA"`) for any [`Color`] field in addition to native `{r, g, b, a}` objects.
pub fn apply_theme_patch(base: &Theme, patch: &serde_json::Value) -> Result<Theme, String> {
    let mut base_val =
        serde_json::to_value(base).map_err(|e| format!("Failed serializing theme: {e}"))?;
    merge_json_with_hex_colors(&mut base_val, patch)?;
    serde_json::from_value(base_val).map_err(|e| {
        format!(
            "Patched theme is invalid: {e}. Tip: color fields accept \"#RRGGBB\", \"#RRGGBBAA\", \
             or {{\"r\":0..1,\"g\":0..1,\"b\":0..1,\"a\":0..1}}."
        )
    })
}

fn is_color_object(val: &serde_json::Value) -> bool {
    val.as_object().is_some_and(|obj| {
        obj.len() == 4
            && obj.contains_key("r")
            && obj.contains_key("g")
            && obj.contains_key("b")
            && obj.contains_key("a")
    })
}

fn merge_json_with_hex_colors(
    dst: &mut serde_json::Value,
    src: &serde_json::Value,
) -> Result<(), String> {
    if let Some(hex_str) = src.as_str()
        && is_color_object(dst)
    {
        let parsed = Color::parse_hex(hex_str)
            .map_err(|e| format!("Invalid hex color '{hex_str}': {e}"))?;
        *dst = serde_json::to_value(parsed).map_err(|e| e.to_string())?;
        return Ok(());
    }
    match (dst, src) {
        (serde_json::Value::Object(d_map), serde_json::Value::Object(s_map)) => {
            for (k, v) in s_map {
                if let Some(existing) = d_map.get_mut(k) {
                    merge_json_with_hex_colors(existing, v)?;
                } else if let Some(hex_str) = v.as_str()
                    && hex_str.starts_with('#')
                {
                    let parsed = Color::parse_hex(hex_str)
                        .map_err(|e| format!("Invalid hex color '{hex_str}' for '{k}': {e}"))?;
                    d_map.insert(k.clone(), serde_json::to_value(parsed).map_err(|e| e.to_string())?);
                } else {
                    d_map.insert(k.clone(), v.clone());
                }
            }
            Ok(())
        }
        (dst_slot, src_val) => {
            *dst_slot = src_val.clone();
            Ok(())
        }
    }
}

/// Generates a compact Rust snippet reproducing the active theme's key customized palette tokens.
pub fn theme_to_rust_snippet(theme: &Theme) -> String {
    format!(
        "// Active Vellum Theme: {} ({:?}, {:?})\n\
         let mut theme = Theme::default();\n\
         theme.name = {:?}.into();\n\
         theme.palette.canvas = Color::parse_hex({:?}).unwrap();\n\
         theme.palette.well = Color::parse_hex({:?}).unwrap();\n\
         theme.palette.pane = Color::parse_hex({:?}).unwrap();\n\
         theme.palette.card = Color::parse_hex({:?}).unwrap();\n\
         theme.palette.elevated = Color::parse_hex({:?}).unwrap();\n\
         theme.palette.primary = Color::parse_hex({:?}).unwrap();\n\
         theme.palette.secondary = Color::parse_hex({:?}).unwrap();\n\
         theme.palette.ink = Color::parse_hex({:?}).unwrap();\n\
         theme.palette.ink_muted = Color::parse_hex({:?}).unwrap();",
        theme.name,
        theme.scheme,
        theme.density,
        theme.name,
        theme.palette.canvas.to_hex_rgba(),
        theme.palette.well.to_hex_rgba(),
        theme.palette.pane.to_hex_rgba(),
        theme.palette.card.to_hex_rgba(),
        theme.palette.elevated.to_hex_rgba(),
        theme.palette.primary.to_hex_rgba(),
        theme.palette.secondary.to_hex_rgba(),
        theme.palette.ink.to_hex_rgba(),
        theme.palette.ink_muted.to_hex_rgba(),
    )
}
