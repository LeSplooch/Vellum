//! `vellum-app`: platform-hardened application runtime, lifecycle runner, and GPU recovery
//! core for the Vellum pure-Rust GPU UI framework.
//!
//! Provides both the complete native `winit` + `wgpu` application runner ([`Runner`],
//! [`VellumApp`], [`run_desktop`], `run_android`) and its deterministically tested building blocks:
//! - [`app_trait`]: [`VellumApp`] trait and [`AppError`].
//! - [`frame_ctx`]: [`InitCtx`], [`EventCtx`], [`BackgroundCtx`], [`FrameCtx`], [`FrameOutput`],
//!   [`WindowAction`], and [`WindowActionQueue`].
//! - [`runner`]: [`Runner`], [`GpuContext`], [`ActiveSurface`], [`HeadlessRunner`],
//!   [`HeadlessFrameResult`], [`run_desktop`], and Android/iOS lifecycle hooks.
//! - [`config`]: [`AppConfig`], [`WindowId`], [`WindowSpec`], [`AppUserEvent`], and [`WakeProxy`].
//! - [`focus_guard`]: [`StartupFocusGuard`] for unfocused desktop relaunches + Android focus gating.
//! - [`surface_recovery`]: [`SurfaceErrorTracker`] escalation and 5s / 3-per-60s circuit breaker.
//! - [`backend`]: isolated GPU backend ordering (GL never mixed with DX12/Vulkan), present policy,
//!   atlas clamping, and error-scoped `configure_surface_checked`.
//! - [`telemetry`]: 256-frame [`PerfRing`], [`FrameSample`], [`TextCacheStats`], and
//!   [`FrameTelemetrySnapshot`].
//! - [`insets`]: [`MergedInsets`], dynamic [`display_min_frame_interval`], and zero-idle [`RedrawSchedule`].
//! - [`keymap`]: `winit` -> [`vellum_core::UiEvent`] translation preserving dead-key + Space,
//!   AZERTY AltGr, native file drag-and-drop, and OS `ThemeChanged`.

pub mod app_trait;
pub mod backend;
pub mod config;
#[cfg(feature = "devtools")]
pub mod devtools;
pub mod focus_guard;
pub mod frame_ctx;
pub mod insets;
pub mod keymap;
pub mod runner;
pub mod surface_recovery;
pub mod telemetry;
#[cfg(target_os = "linux")]
pub mod wayland_overlay;

pub use app_trait::{AppError, VellumApp};
pub use backend::{
    GpuBackendAttempt, GpuErrorEvent, GpuInitInfo, PresentPolicy, ResumeTelemetryInfo, TargetOs,
    backend_candidates, backend_candidates_from_env, clamp_atlas_dim, configure_surface_checked,
    required_device_limits, select_present_mode, select_present_policy, select_surface_format,
};
pub use config::{
    AppConfig, AppUserEvent, DEFAULT_ATLAS_SIZE, DEFAULT_CONTINUOUS_FX_HZ, DEFAULT_INITIAL_SIZE,
    DEFAULT_MIN_SIZE, OverlayAnchor, OverlayKeyboardMode, OverlayLayer, OverlayMargins,
    OverlaySurfaceConfig, WakeProxy, WindowId, WindowSpec,
};
#[cfg(feature = "devtools")]
pub use devtools::{DevtoolsHost, DevtoolsRuntimeView, InterceptOutcome};
#[cfg(feature = "devtools")]
pub use vellum_devtools::DevtoolsConfig;
pub use focus_guard::{
    AndroidUserEventDecision, DELIBERATE_POINTER_MOVE_PX, STARTUP_FOCUS_GUARD_WINDOW,
    StartupFocusGuard, decide_android_user_event, initial_desktop_focus,
    should_accept_android_focus_event,
};
pub use frame_ctx::{
    BackgroundCtx, EventCtx, FrameCtx, FrameOutput, InitCtx, WindowAction, WindowActionQueue,
};
pub use insets::{
    FALLBACK_FRAME_INTERVAL, MAX_FRAME_INTERVAL, MIN_FRAME_INTERVAL, MergedInsets, RedrawDecision,
    RedrawSchedule, display_min_frame_interval, merge_physical_insets_px,
    merge_safe_and_keyboard_insets,
};
pub use keymap::{
    LINE_SCROLL_PX, WindowEventTranslationCtx, map_cursor, map_logical_key, map_modifiers,
    map_mouse_button, map_named_key, map_scroll_delta, map_theme, map_touch_event,
    scale_physical_position, scale_physical_size, translate_key_event, translate_key_input,
    translate_window_event,
};
#[cfg(target_os = "android")]
pub use runner::{
    note_android_activity_paused, note_android_activity_resumed, request_android_exit, run_android,
    set_android_resume_progress_hook,
};
#[cfg(target_os = "ios")]
pub use runner::{push_ios_ui_event, set_ios_window_ready_hook};
pub use runner::{
    ActiveSurface, GpuContext, HeadlessFrameResult, HeadlessRunner, Runner,
    is_android_activity_foreground, refresh_hz_from_millihertz, run_desktop, run_overlay,
    select_alpha_mode, should_render_frame,
};
pub use surface_recovery::{
    RecoveryAction, ReuseSurfaceDecision, SurfaceErrorDecision, SurfaceErrorKind,
    SurfaceErrorTracker, decide_reused_surface,
};
pub use telemetry::{FrameSample, FrameTelemetrySnapshot, PerfRing, TextCacheStats};
pub use vellum_text::FontConfig;
