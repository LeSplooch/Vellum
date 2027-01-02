//! Application error types and the primary [`VellumApp`] trait implemented by Vellum applications.

use std::fmt;

use vellum_core::{ColorScheme, UiEvent};
use vellum_render::TextureAtlas;

use crate::backend::{GpuErrorEvent, GpuInitInfo, ResumeTelemetryInfo};
use crate::config::WindowId;
use crate::frame_ctx::{BackgroundCtx, EventCtx, FrameCtx, InitCtx};
use crate::telemetry::FrameTelemetrySnapshot;

/// Error returned by Vellum application entrypoints (`run_desktop`, `run_android`, headless runners).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppError {
    /// Failed initializing or running the native `winit` event loop.
    EventLoop(String),
    /// Failed creating or configuring a native OS window.
    Window(String),
    /// Failed finding or initializing a compatible `wgpu` adapter, device, or renderer pipeline.
    GpuInit(String),
    /// Failed creating or configuring a `wgpu` swapchain surface.
    Surface(String),
    /// Any other uncategorized runtime error.
    Other(String),
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EventLoop(msg) => write!(f, "event loop error: {msg}"),
            Self::Window(msg) => write!(f, "window error: {msg}"),
            Self::GpuInit(msg) => write!(f, "GPU initialization error: {msg}"),
            Self::Surface(msg) => write!(f, "surface error: {msg}"),
            Self::Other(msg) => write!(f, "application error: {msg}"),
        }
    }
}

impl std::error::Error for AppError {}

/// Core trait implemented by every Vellum GUI application.
///
/// Only [`VellumApp::render`] is required; all lifecycle, event, background, multi-window,
/// theme, GPU, and telemetry hooks have sensible defaults.
pub trait VellumApp {
    /// Called once after the GPU renderer, texture atlas, text engine, and icon registry are ready.
    ///
    /// Applications can register custom WGSL render passes via `ctx.renderer.custom_pipelines_mut()`,
    /// custom icons on `ctx.icons`, bundled sprites/fonts on `ctx.text`, or override `ctx.theme`
    /// (defaults to [`vellum_theme::Theme::default()`], i.e. `Theme::jarvis_overdrive()`).
    fn init(&mut self, _ctx: &mut InitCtx<'_>) {}

    /// Handles a normalized [`UiEvent`] for `ctx.window_id`.
    ///
    /// Returning `true` marks the target window dirty and schedules a redraw.
    /// Defaults to `true` so simple apps repaint automatically on user input.
    fn on_event(&mut self, _event: UiEvent, _ctx: &mut EventCtx<'_>) -> bool {
        true
    }

    /// Renders the primary window into `ctx.draw`.
    fn render(&mut self, ctx: &mut FrameCtx<'_>);

    /// Renders an auxiliary window previously created via `spawn_window(WindowSpec)`.
    fn render_auxiliary_window(&mut self, _window_id: WindowId, _ctx: &mut FrameCtx<'_>) {}

    /// Lightweight non-GPU background tick invoked when woken while suspended or unfocused
    /// without touching stale or missing GPU surfaces.
    fn update_background(&mut self, _ctx: &mut BackgroundCtx<'_>) {}

    /// Invoked whenever the host OS color scheme changes (dark / light / high-contrast).
    fn on_theme_changed(&mut self, _scheme: ColorScheme) {}

    /// Invoked whenever a GPU backend initializes (initial startup or after GPU re-init recovery).
    fn on_gpu_init(&mut self, _info: &GpuInitInfo) {}

    /// Invoked on notable GPU or surface recovery events (configure errors, surface loss, reinit).
    fn on_gpu_error(&mut self, _err: &GpuErrorEvent) {}

    /// Invoked after `resumed()` attaches or reuses a surface with timing and atlas upload details.
    fn on_resume_telemetry(&mut self, _info: &ResumeTelemetryInfo) {}

    /// Invoked every 15 seconds (and on suspend) with aggregated 256-frame [`FrameTelemetrySnapshot`].
    fn on_telemetry_flush(&mut self, _snapshot: &FrameTelemetrySnapshot) {}

    /// Invoked when the texture atlas compacts or overflows and clears its shelf entries,
    /// allowing the application to re-upload any pinned named atlas sprites if needed.
    fn on_atlas_reset(&mut self, _atlas: &mut TextureAtlas) {}

    /// Invoked when the OS requests closing `window_id` (e.g. clicking the close button).
    ///
    /// Return `true` to allow closing (exiting the app for [`WindowId::PRIMARY`], or closing
    /// the auxiliary window), or `false` to veto the close.
    fn on_close_requested(&mut self, _window_id: WindowId) -> bool {
        true
    }

    /// Invoked after an auxiliary OS window has been closed or destroyed by the OS/user.
    ///
    /// Applications can use this hook to clean up auxiliary window state (for example,
    /// docking a popped-out stream back into the main window).
    fn on_window_closed(&mut self, _window_id: WindowId) {}

    /// Optional structured runtime state exposed to Vellum DevTools & MCP (`vellum_inspect`).
    ///
    /// Return app-specific JSON (active route, selection IDs, connection status, counts, etc.)
    /// so AI coding agents and live inspectors can observe internal UI state without scraping pixels.
    fn devtools_state(&self) -> Option<serde_json::Value> {
        None
    }

    /// Optional domain command handler invoked by Vellum DevTools & MCP (`vellum_act` / `app_command`).
    ///
    /// Ideal for jumping directly to routes, loading fixtures, toggling mock/offline modes,
    /// or triggering diagnostics during interactive AI-assisted development.
    fn on_devtools_command(
        &mut self,
        command: &str,
        _args: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        Err(format!(
            "DevTools app_command '{command}' is not implemented by this VellumApp"
        ))
    }
}
