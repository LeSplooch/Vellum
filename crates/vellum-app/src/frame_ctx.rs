//! Per-phase context objects passed into [`crate::VellumApp`] callbacks:
//! [`InitCtx`], [`EventCtx`], [`BackgroundCtx`], [`FrameCtx`], and the queued
//! multi-window lifecycle action buffer ([`WindowAction`] / [`WindowActionQueue`]).

use std::time::Instant;

use vellum_anim::AnimBank;
use vellum_core::{
    A11yTree, Color, ColorScheme, CursorKind, Edges, FocusManager, InputState, Rect, Size,
    ViewportClass,
};
use vellum_render::{DrawList, IconRegistry, Renderer, TextureAtlas};
use vellum_text::TextEngine;
use vellum_theme::Theme;

use crate::config::{
    OverlayAnchor, OverlayKeyboardMode, OverlayMargins, WakeProxy, WindowId, WindowSpec,
};

/// Queued window or lifecycle action emitted from [`EventCtx`] or [`FrameCtx`].
#[derive(Debug, Clone, PartialEq)]
pub enum WindowAction {
    /// Request creation of an auxiliary OS window bound to the pre-allocated [`WindowId`].
    Spawn { id: WindowId, spec: WindowSpec },
    /// Request closing an existing (or pending) window.
    Close(WindowId),
    /// Request updating a window's titlebar text.
    SetTitle { window_id: WindowId, title: String },
    /// Request toggling OS borderless fullscreen on `window_id`.
    SetFullscreen {
        window_id: WindowId,
        fullscreen: bool,
    },
    /// Request toggling always-on-top window level on `window_id`.
    SetAlwaysOnTop {
        window_id: WindowId,
        always_on_top: bool,
    },
    /// Request focusing and raising `window_id`.
    FocusWindow(WindowId),
    /// Request showing or hiding `window_id` (maps/unmaps overlay surfaces cleanly).
    SetVisible {
        window_id: WindowId,
        visible: bool,
    },
    /// Request resizing `window_id` to a logical size in dp.
    SetSize {
        window_id: WindowId,
        size: Size,
    },
    /// Request positioning `window_id` at logical `(x, y)` coordinates relative to its monitor.
    SetPosition {
        window_id: WindowId,
        x: i32,
        y: i32,
    },
    /// Request updating layer-shell anchor edges and margins on an overlay surface.
    SetOverlayAnchor {
        window_id: WindowId,
        anchor: OverlayAnchor,
        margins: OverlayMargins,
    },
    /// Request setting the pointer input region (`None` = full surface, `Some(vec![])` = full
    /// click-through, `Some(rects)` = partial click-through accepting input only inside `rects`).
    SetInputRegion {
        window_id: WindowId,
        rects: Option<Vec<Rect>>,
    },
    /// Request changing the keyboard interactivity policy on an overlay surface.
    SetOverlayKeyboardMode {
        window_id: WindowId,
        mode: OverlayKeyboardMode,
    },
    /// Request clean termination of the application event loop.
    Exit,
}

/// Deterministic queue for window spawn/close/title/exit requests emitted during
/// event handling or frame rendering.
///
/// Pre-allocates monotonic non-primary [`WindowId`] handles starting at `1` so
/// [`EventCtx::spawn_window`] and [`FrameCtx::spawn_window`] return stable handles
/// immediately before the host event loop creates the underlying native OS window.
#[derive(Debug, Clone)]
pub struct WindowActionQueue {
    next_window_id: u64,
    actions: Vec<WindowAction>,
}

impl Default for WindowActionQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowActionQueue {
    /// Creates an empty action queue whose first spawned window receives `WindowId::new(1)`.
    pub fn new() -> Self {
        Self {
            next_window_id: 1,
            actions: Vec::new(),
        }
    }

    /// Allocates a unique non-primary [`WindowId`] and enqueues [`WindowAction::Spawn`].
    pub fn spawn_window(&mut self, spec: WindowSpec) -> WindowId {
        let id = WindowId::new(self.next_window_id);
        self.next_window_id = self.next_window_id.saturating_add(1).max(1);
        self.actions.push(WindowAction::Spawn { id, spec });
        id
    }

    /// Enqueues [`WindowAction::Close`] for `window_id`.
    pub fn close_window(&mut self, window_id: WindowId) {
        self.actions.push(WindowAction::Close(window_id));
    }

    /// Enqueues [`WindowAction::SetTitle`] for `window_id`.
    pub fn set_window_title(&mut self, window_id: WindowId, title: impl Into<String>) {
        self.actions.push(WindowAction::SetTitle {
            window_id,
            title: title.into(),
        });
    }

    /// Enqueues [`WindowAction::SetFullscreen`] for `window_id`.
    pub fn set_fullscreen(&mut self, window_id: WindowId, fullscreen: bool) {
        self.actions.push(WindowAction::SetFullscreen {
            window_id,
            fullscreen,
        });
    }

    /// Enqueues [`WindowAction::SetAlwaysOnTop`] for `window_id`.
    pub fn set_always_on_top(&mut self, window_id: WindowId, always_on_top: bool) {
        self.actions.push(WindowAction::SetAlwaysOnTop {
            window_id,
            always_on_top,
        });
    }

    /// Enqueues [`WindowAction::FocusWindow`] for `window_id`.
    pub fn focus_window(&mut self, window_id: WindowId) {
        self.actions.push(WindowAction::FocusWindow(window_id));
    }

    /// Enqueues [`WindowAction::SetVisible`] for `window_id`.
    pub fn set_visible(&mut self, window_id: WindowId, visible: bool) {
        self.actions.push(WindowAction::SetVisible {
            window_id,
            visible,
        });
    }

    /// Enqueues [`WindowAction::SetSize`] for `window_id`.
    pub fn set_size(&mut self, window_id: WindowId, size: Size) {
        self.actions.push(WindowAction::SetSize { window_id, size });
    }

    /// Enqueues [`WindowAction::SetPosition`] for `window_id`.
    pub fn set_position(&mut self, window_id: WindowId, x: i32, y: i32) {
        self.actions
            .push(WindowAction::SetPosition { window_id, x, y });
    }

    /// Enqueues [`WindowAction::SetOverlayAnchor`] for `window_id`.
    pub fn set_overlay_anchor(
        &mut self,
        window_id: WindowId,
        anchor: OverlayAnchor,
        margins: OverlayMargins,
    ) {
        self.actions.push(WindowAction::SetOverlayAnchor {
            window_id,
            anchor,
            margins,
        });
    }

    /// Enqueues [`WindowAction::SetInputRegion`] for `window_id`.
    pub fn set_input_region(&mut self, window_id: WindowId, rects: Option<Vec<Rect>>) {
        self.actions
            .push(WindowAction::SetInputRegion { window_id, rects });
    }

    /// Enqueues [`WindowAction::SetOverlayKeyboardMode`] for `window_id`.
    pub fn set_overlay_keyboard_mode(&mut self, window_id: WindowId, mode: OverlayKeyboardMode) {
        self.actions.push(WindowAction::SetOverlayKeyboardMode {
            window_id,
            mode,
        });
    }

    /// Enqueues a pre-built [`WindowAction`], advancing the allocator past any explicit spawn ID.
    pub fn push(&mut self, action: WindowAction) {
        if let WindowAction::Spawn { id, .. } = &action {
            self.next_window_id = self
                .next_window_id
                .max(id.raw().saturating_add(1))
                .max(1);
        }
        self.actions.push(action);
    }

    /// Enqueues a sequence of [`WindowAction`]s in FIFO order.
    pub fn extend(&mut self, actions: impl IntoIterator<Item = WindowAction>) {
        for action in actions {
            self.push(action);
        }
    }

    /// Enqueues [`WindowAction::Exit`].
    pub fn request_exit(&mut self) {
        self.actions.push(WindowAction::Exit);
    }

    /// Returns `true` when no pending actions are queued.
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }

    /// Returns the number of queued actions.
    pub fn len(&self) -> usize {
        self.actions.len()
    }

    /// Inspects queued actions without draining them.
    pub fn actions(&self) -> &[WindowAction] {
        &self.actions
    }

    /// Drains all queued actions in FIFO order while retaining allocated capacity.
    pub fn drain(&mut self) -> Vec<WindowAction> {
        std::mem::take(&mut self.actions)
    }
}

/// One-time initialization context passed to [`crate::VellumApp::init`].
///
/// Exposes mutable access to the live [`Renderer`] (e.g. `renderer.custom_pipelines_mut()`
/// for custom WGSL passes), [`TextureAtlas`], [`TextEngine`], [`IconRegistry`], [`Theme`],
/// and thread-safe [`WakeProxy`].
pub struct InitCtx<'a> {
    pub wake_proxy: &'a WakeProxy,
    pub renderer: &'a mut Renderer,
    pub atlas: &'a mut TextureAtlas,
    pub text: &'a mut TextEngine,
    pub icons: &'a mut IconRegistry,
    pub theme: &'a mut Theme,
}

/// Event-handling context passed to [`crate::VellumApp::on_event`].
pub struct EventCtx<'a> {
    pub window_id: WindowId,
    pub input: &'a mut InputState,
    pub focus: &'a mut FocusManager,
    pub theme: &'a mut Theme,
    pub wake_proxy: &'a WakeProxy,
    monitor_size: Option<Size>,
    redraw_requested: bool,
    actions: &'a mut WindowActionQueue,
}

impl<'a> EventCtx<'a> {
    /// Creates a new [`EventCtx`] bound to `window_id` and `actions`.
    pub fn new(
        window_id: WindowId,
        input: &'a mut InputState,
        focus: &'a mut FocusManager,
        theme: &'a mut Theme,
        wake_proxy: &'a WakeProxy,
        actions: &'a mut WindowActionQueue,
    ) -> Self {
        Self {
            window_id,
            input,
            focus,
            theme,
            wake_proxy,
            monitor_size: None,
            redraw_requested: false,
            actions,
        }
    }

    /// Attaches the active monitor's logical dimensions in dp.
    pub const fn with_monitor_size(mut self, monitor_size: Option<Size>) -> Self {
        self.monitor_size = monitor_size;
        self
    }

    /// Returns the active monitor's logical dimensions in dp when reported by the host.
    pub const fn monitor_size(&self) -> Option<Size> {
        self.monitor_size
    }

    /// Marks the active window dirty so a redraw is scheduled even if `on_event` returns `false`.
    pub fn request_redraw(&mut self) {
        self.redraw_requested = true;
    }

    /// Returns `true` if [`Self::request_redraw`] was called during event dispatch.
    pub const fn redraw_requested(&self) -> bool {
        self.redraw_requested
    }

    /// Queues spawning a secondary/auxiliary OS window described by `spec`.
    pub fn spawn_window(&mut self, spec: WindowSpec) -> WindowId {
        self.actions.spawn_window(spec)
    }

    /// Queues closing `window_id`.
    pub fn close_window(&mut self, window_id: WindowId) {
        self.actions.close_window(window_id);
    }

    /// Queues updating the title of `window_id`.
    pub fn set_window_title(&mut self, window_id: WindowId, title: impl Into<String>) {
        self.actions.set_window_title(window_id, title);
    }

    /// Queues toggling borderless fullscreen on `window_id`.
    pub fn set_fullscreen(&mut self, window_id: WindowId, fullscreen: bool) {
        self.actions.set_fullscreen(window_id, fullscreen);
    }

    /// Queues toggling always-on-top window level on `window_id`.
    pub fn set_always_on_top(&mut self, window_id: WindowId, always_on_top: bool) {
        self.actions.set_always_on_top(window_id, always_on_top);
    }

    /// Queues focusing and raising `window_id`.
    pub fn focus_window(&mut self, window_id: WindowId) {
        self.actions.focus_window(window_id);
    }

    /// Queues showing or hiding `window_id`.
    pub fn set_visible(&mut self, window_id: WindowId, visible: bool) {
        self.actions.set_visible(window_id, visible);
    }

    /// Queues resizing `window_id` to logical `size`.
    pub fn set_size(&mut self, window_id: WindowId, size: Size) {
        self.actions.set_size(window_id, size);
    }

    /// Queues moving `window_id` to logical `(x, y)` coordinates.
    pub fn set_position(&mut self, window_id: WindowId, x: i32, y: i32) {
        self.actions.set_position(window_id, x, y);
    }

    /// Queues updating overlay anchor edges and margins on `window_id`.
    pub fn set_overlay_anchor(
        &mut self,
        window_id: WindowId,
        anchor: OverlayAnchor,
        margins: OverlayMargins,
    ) {
        self.actions.set_overlay_anchor(window_id, anchor, margins);
    }

    /// Queues setting the pointer hit-test input region on `window_id`.
    pub fn set_input_region(&mut self, window_id: WindowId, rects: Option<Vec<Rect>>) {
        self.actions.set_input_region(window_id, rects);
    }

    /// Queues changing the overlay keyboard interactivity mode on `window_id`.
    pub fn set_overlay_keyboard_mode(&mut self, window_id: WindowId, mode: OverlayKeyboardMode) {
        self.actions.set_overlay_keyboard_mode(window_id, mode);
    }

    /// Exposes the underlying [`WindowActionQueue`] for adapter forwarding.
    pub fn actions_mut(&mut self) -> &mut WindowActionQueue {
        self.actions
    }

    /// Requests clean termination of the application event loop.
    pub fn request_exit(&mut self) {
        self.actions.request_exit();
    }
}

/// Lightweight non-GPU context passed to [`crate::VellumApp::update_background`]
/// when the application is suspended, hidden, or unfocused without touching any GPU surface.
pub struct BackgroundCtx<'a> {
    pub wake_proxy: &'a WakeProxy,
    pub time_s: f64,
    pub dt: f32,
    monitor_size: Option<Size>,
    exit_requested: bool,
    redraw_requested: bool,
    actions: Option<&'a mut WindowActionQueue>,
}

impl<'a> BackgroundCtx<'a> {
    /// Creates a new [`BackgroundCtx`] without an attached action queue.
    pub fn new(wake_proxy: &'a WakeProxy, time_s: f64, dt: f32) -> Self {
        Self {
            wake_proxy,
            time_s,
            dt,
            monitor_size: None,
            exit_requested: false,
            redraw_requested: false,
            actions: None,
        }
    }

    /// Creates a [`BackgroundCtx`] wired to a live [`WindowActionQueue`] and optional monitor size
    /// so background ticks can show/hide, resize, or reposition overlay windows.
    pub fn with_actions(
        wake_proxy: &'a WakeProxy,
        time_s: f64,
        dt: f32,
        actions: &'a mut WindowActionQueue,
        monitor_size: Option<Size>,
    ) -> Self {
        Self {
            wake_proxy,
            time_s,
            dt,
            monitor_size,
            exit_requested: false,
            redraw_requested: false,
            actions: Some(actions),
        }
    }

    /// Returns the active monitor's logical size in dp when known by the host runner.
    pub const fn monitor_size(&self) -> Option<Size> {
        self.monitor_size
    }

    /// Marks the active window dirty so a redraw runs when visible.
    pub fn request_redraw(&mut self) {
        self.redraw_requested = true;
    }

    /// Returns `true` if [`Self::request_redraw`] was called.
    pub const fn redraw_requested(&self) -> bool {
        self.redraw_requested
    }

    /// Queues showing or hiding `window_id` from a background update.
    pub fn set_visible(&mut self, window_id: WindowId, visible: bool) {
        if let Some(ref mut q) = self.actions {
            q.set_visible(window_id, visible);
        }
    }

    /// Queues resizing `window_id` from a background update.
    pub fn set_size(&mut self, window_id: WindowId, size: Size) {
        if let Some(ref mut q) = self.actions {
            q.set_size(window_id, size);
        }
    }

    /// Queues positioning `window_id` from a background update.
    pub fn set_position(&mut self, window_id: WindowId, x: i32, y: i32) {
        if let Some(ref mut q) = self.actions {
            q.set_position(window_id, x, y);
        }
    }

    /// Queues updating overlay anchors and margins from a background update.
    pub fn set_overlay_anchor(
        &mut self,
        window_id: WindowId,
        anchor: OverlayAnchor,
        margins: OverlayMargins,
    ) {
        if let Some(ref mut q) = self.actions {
            q.set_overlay_anchor(window_id, anchor, margins);
        }
    }

    /// Queues updating the pointer input region from a background update.
    pub fn set_input_region(&mut self, window_id: WindowId, rects: Option<Vec<Rect>>) {
        if let Some(ref mut q) = self.actions {
            q.set_input_region(window_id, rects);
        }
    }

    /// Requests clean exit of the event loop on the next iteration.
    pub fn request_exit(&mut self) {
        self.exit_requested = true;
        if let Some(ref mut q) = self.actions {
            q.request_exit();
        }
    }

    /// Returns `true` if [`Self::request_exit`] was called.
    pub const fn exit_requested(&self) -> bool {
        self.exit_requested
    }
}

/// Summary of per-frame side-effect requests collected from [`FrameCtx`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameOutput {
    pub cursor: CursorKind,
    pub clear_color: Color,
    pub clear_color_override: Option<Color>,
    pub redraw_requested: bool,
    pub animating: bool,
    pub continuous_fx: bool,
    pub next_redraw_deadline: Option<Instant>,
}

/// Per-frame rendering context passed to [`crate::VellumApp::render`] and
/// [`crate::VellumApp::render_auxiliary_window`].
pub struct FrameCtx<'a> {
    pub window_id: WindowId,
    pub viewport: Size,
    pub scale_factor: f32,
    pub viewport_class: ViewportClass,
    pub insets: Edges,
    pub time_s: f64,
    pub dt: f32,
    pub focused: bool,
    pub system_color_scheme: ColorScheme,
    pub reduced_motion: bool,
    pub draw: &'a mut DrawList,
    pub atlas: &'a mut TextureAtlas,
    pub text: &'a mut TextEngine,
    pub icons: &'a mut IconRegistry,
    pub theme: &'a mut Theme,
    pub input: &'a InputState,
    pub focus: &'a mut FocusManager,
    pub a11y: &'a mut A11yTree,
    pub anim: &'a mut AnimBank,
    pub wake_proxy: &'a WakeProxy,
    monitor_size: Option<Size>,
    cursor: CursorKind,
    clear_color: Option<Color>,
    redraw_requested: bool,
    animating: bool,
    continuous_fx: bool,
    next_redraw_deadline: Option<Instant>,
    actions: &'a mut WindowActionQueue,
    devtools_logs: Vec<(String, String)>,
}

impl<'a> FrameCtx<'a> {
    /// Constructs a [`FrameCtx`] for a single render pass on `window_id`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        window_id: WindowId,
        viewport: Size,
        scale_factor: f32,
        insets: Edges,
        time_s: f64,
        dt: f32,
        focused: bool,
        system_color_scheme: ColorScheme,
        reduced_motion: bool,
        draw: &'a mut DrawList,
        atlas: &'a mut TextureAtlas,
        text: &'a mut TextEngine,
        icons: &'a mut IconRegistry,
        theme: &'a mut Theme,
        input: &'a InputState,
        focus: &'a mut FocusManager,
        a11y: &'a mut A11yTree,
        anim: &'a mut AnimBank,
        wake_proxy: &'a WakeProxy,
        actions: &'a mut WindowActionQueue,
    ) -> Self {
        let viewport_class = ViewportClass::from_width(viewport.width);
        Self {
            window_id,
            viewport,
            scale_factor,
            viewport_class,
            insets,
            time_s,
            dt,
            focused,
            system_color_scheme,
            reduced_motion,
            draw,
            atlas,
            text,
            icons,
            theme,
            input,
            focus,
            a11y,
            anim,
            wake_proxy,
            monitor_size: None,
            cursor: CursorKind::Default,
            clear_color: None,
            redraw_requested: false,
            animating: false,
            continuous_fx: false,
            next_redraw_deadline: None,
            actions,
            devtools_logs: Vec::new(),
        }
    }

    /// Attaches the active monitor's logical dimensions in dp (used by desktop/overlay runners).
    pub const fn with_monitor_size(mut self, monitor_size: Option<Size>) -> Self {
        self.monitor_size = monitor_size;
        self
    }

    /// Returns the active monitor's logical dimensions in dp when reported by the host.
    pub const fn monitor_size(&self) -> Option<Size> {
        self.monitor_size
    }

    /// Returns the full logical viewport rectangle `(0, 0, viewport.width, viewport.height)`.
    pub const fn viewport_rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.viewport.width, self.viewport.height)
    }

    /// Returns the logical safe interactive rectangle inset by `self.insets`.
    pub fn safe_rect(&self) -> Rect {
        let w = (self.viewport.width - self.insets.left - self.insets.right).max(1.0);
        let h = (self.viewport.height - self.insets.top - self.insets.bottom).max(1.0);
        Rect::new(self.insets.left, self.insets.top, w, h)
    }

    /// Sets the desired OS mouse cursor shape for this window.
    pub fn set_cursor(&mut self, cursor: CursorKind) {
        self.cursor = cursor;
    }

    /// Returns the cursor shape currently requested for this frame.
    pub const fn cursor(&self) -> CursorKind {
        self.cursor
    }

    /// Overrides the render pass clear color (defaults to `self.theme.palette.canvas`).
    pub fn set_clear_color(&mut self, color: Color) {
        self.clear_color = Some(color);
    }

    /// Returns the effective clear color (`clear_color` override or `theme.palette.canvas`).
    pub fn clear_color(&self) -> Color {
        self.clear_color.unwrap_or(self.theme.palette.canvas)
    }

    /// Marks the window dirty to schedule another frame immediately.
    pub fn request_redraw(&mut self) {
        self.redraw_requested = true;
    }

    /// Marks the frame as actively animating (paces redraws at the display's refresh interval).
    pub fn request_animation(&mut self) {
        self.animating = true;
    }

    /// Requests gentle continuous ambient FX redraws (paced at `AppConfig::continuous_fx_hz`).
    pub fn request_continuous_fx(&mut self) {
        self.continuous_fx = true;
    }

    /// Schedules an exact wall-clock redraw deadline (e.g. animated image frame boundary or
    /// caret blink). Multiple calls in a single frame retain the earliest deadline.
    pub fn set_next_redraw_deadline(&mut self, deadline: Instant) {
        self.next_redraw_deadline = Some(match self.next_redraw_deadline {
            Some(cur) => cur.min(deadline),
            None => deadline,
        });
    }

    /// Queues spawning an auxiliary window described by `spec`.
    pub fn spawn_window(&mut self, spec: WindowSpec) -> WindowId {
        self.actions.spawn_window(spec)
    }

    /// Queues closing `window_id`.
    pub fn close_window(&mut self, window_id: WindowId) {
        self.actions.close_window(window_id);
    }

    /// Requests clean termination of the application event loop.
    pub fn request_exit(&mut self) {
        self.actions.request_exit();
    }

    /// Queues updating the title of the current window (`self.window_id`).
    pub fn set_window_title(&mut self, title: &str) {
        self.actions.set_window_title(self.window_id, title);
    }

    /// Queues updating the title of a specific `window_id`.
    pub fn set_window_title_for(&mut self, window_id: WindowId, title: impl Into<String>) {
        self.actions.set_window_title(window_id, title);
    }

    /// Queues toggling borderless fullscreen on `window_id`.
    pub fn set_fullscreen(&mut self, window_id: WindowId, fullscreen: bool) {
        self.actions.set_fullscreen(window_id, fullscreen);
    }

    /// Queues toggling always-on-top window level on `window_id`.
    pub fn set_always_on_top(&mut self, window_id: WindowId, always_on_top: bool) {
        self.actions.set_always_on_top(window_id, always_on_top);
    }

    /// Queues focusing and raising `window_id`.
    pub fn focus_window(&mut self, window_id: WindowId) {
        self.actions.focus_window(window_id);
    }

    /// Queues showing or hiding `window_id`.
    pub fn set_visible(&mut self, window_id: WindowId, visible: bool) {
        self.actions.set_visible(window_id, visible);
    }

    /// Queues resizing `window_id` to logical `size`.
    pub fn set_size(&mut self, window_id: WindowId, size: Size) {
        self.actions.set_size(window_id, size);
    }

    /// Queues positioning `window_id` at logical `(x, y)` coordinates.
    pub fn set_position(&mut self, window_id: WindowId, x: i32, y: i32) {
        self.actions.set_position(window_id, x, y);
    }

    /// Queues updating overlay anchor edges and margins on `window_id`.
    pub fn set_overlay_anchor(
        &mut self,
        window_id: WindowId,
        anchor: OverlayAnchor,
        margins: OverlayMargins,
    ) {
        self.actions.set_overlay_anchor(window_id, anchor, margins);
    }

    /// Queues setting the pointer hit-test input region on `window_id`.
    pub fn set_input_region(&mut self, window_id: WindowId, rects: Option<Vec<Rect>>) {
        self.actions.set_input_region(window_id, rects);
    }

    /// Queues changing the overlay keyboard interactivity mode on `window_id`.
    pub fn set_overlay_keyboard_mode(&mut self, window_id: WindowId, mode: OverlayKeyboardMode) {
        self.actions.set_overlay_keyboard_mode(window_id, mode);
    }

    /// Exposes the underlying [`WindowActionQueue`] for adapter forwarding.
    pub fn actions_mut(&mut self) -> &mut WindowActionQueue {
        self.actions
    }

    /// Emits a structured log message (`level`: e.g. `"info"`, `"warn"`, `"error"`) into the
    /// Vellum DevTools bidirectional inbox (`vellum_inbox`). Zero allocation when never called.
    pub fn devtools_log(&mut self, level: impl Into<String>, message: impl Into<String>) {
        self.devtools_logs.push((level.into(), message.into()));
    }

    /// Drains any DevTools log messages emitted during this frame.
    pub fn take_devtools_logs(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.devtools_logs)
    }

    /// Extracts the collected per-frame output state for the host runner.
    pub fn output(&self) -> FrameOutput {
        FrameOutput {
            cursor: self.cursor,
            clear_color: self.clear_color(),
            clear_color_override: self.clear_color,
            redraw_requested: self.redraw_requested,
            animating: self.animating,
            continuous_fx: self.continuous_fx,
            next_redraw_deadline: self.next_redraw_deadline,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_action_queue_enqueues_fullscreen_always_on_top_and_focus_in_fifo_order() {
        let mut q = WindowActionQueue::new();
        assert!(q.is_empty());
        let aux = q.spawn_window(WindowSpec::new("Popout", Size::new(960.0, 540.0)));
        assert_eq!(aux, WindowId::new(1));
        q.set_window_title(aux, "Vellum — Stream");
        q.set_fullscreen(WindowId::PRIMARY, true);
        q.set_fullscreen(aux, true);
        q.set_always_on_top(aux, true);
        q.focus_window(aux);
        q.set_always_on_top(aux, false);
        q.set_fullscreen(aux, false);
        q.close_window(aux);
        assert_eq!(q.len(), 9);

        let drained = q.drain();
        assert!(q.is_empty());
        assert!(matches!(drained[0], WindowAction::Spawn { id, .. } if id == aux));
        assert_eq!(
            drained[1],
            WindowAction::SetTitle {
                window_id: aux,
                title: "Vellum — Stream".into(),
            }
        );
        assert_eq!(
            drained[2],
            WindowAction::SetFullscreen {
                window_id: WindowId::PRIMARY,
                fullscreen: true,
            }
        );
        assert_eq!(
            drained[3],
            WindowAction::SetFullscreen {
                window_id: aux,
                fullscreen: true,
            }
        );
        assert_eq!(
            drained[4],
            WindowAction::SetAlwaysOnTop {
                window_id: aux,
                always_on_top: true,
            }
        );
        assert_eq!(drained[5], WindowAction::FocusWindow(aux));
        assert_eq!(
            drained[6],
            WindowAction::SetAlwaysOnTop {
                window_id: aux,
                always_on_top: false,
            }
        );
        assert_eq!(
            drained[7],
            WindowAction::SetFullscreen {
                window_id: aux,
                fullscreen: false,
            }
        );
        assert_eq!(drained[8], WindowAction::Close(aux));
    }

    #[test]
    fn window_action_queue_push_and_extend_avoid_spawn_id_collisions() {
        let mut q = WindowActionQueue::new();
        q.push(WindowAction::Spawn {
            id: WindowId::new(5),
            spec: WindowSpec::new("External", Size::new(640.0, 360.0)),
        });
        let next = q.spawn_window(WindowSpec::new("Next", Size::new(640.0, 360.0)));
        assert_eq!(next, WindowId::new(6));

        q.extend([
            WindowAction::SetFullscreen {
                window_id: next,
                fullscreen: true,
            },
            WindowAction::SetAlwaysOnTop {
                window_id: next,
                always_on_top: true,
            },
            WindowAction::FocusWindow(next),
        ]);
        assert_eq!(q.len(), 5);
        assert_eq!(q.actions()[4], WindowAction::FocusWindow(next));
    }

    #[test]
    fn overlay_actions_and_background_ctx_enqueue_visibility_anchor_size_and_input_region() {
        let wake = WakeProxy::noop();
        let mut q = WindowActionQueue::new();
        {
            let mut bg = BackgroundCtx::with_actions(
                &wake,
                1.5,
                0.016,
                &mut q,
                Some(Size::new(2560.0, 1440.0)),
            );
            assert_eq!(bg.monitor_size(), Some(Size::new(2560.0, 1440.0)));
            bg.set_visible(WindowId::PRIMARY, true);
            bg.set_size(WindowId::PRIMARY, Size::new(410.0, 620.0));
            bg.set_position(WindowId::PRIMARY, 120, 48);
            bg.set_overlay_anchor(
                WindowId::PRIMARY,
                OverlayAnchor::TOP_LEFT,
                OverlayMargins::new(12, 0, 0, 12),
            );
            bg.set_input_region(
                WindowId::PRIMARY,
                Some(vec![Rect::new(0.0, 0.0, 410.0, 42.0)]),
            );
            bg.request_redraw();
            assert!(bg.redraw_requested());
            assert!(!bg.exit_requested());
        }
        let actions = q.drain();
        assert_eq!(actions.len(), 5);
        assert_eq!(
            actions[0],
            WindowAction::SetVisible {
                window_id: WindowId::PRIMARY,
                visible: true,
            }
        );
        assert_eq!(
            actions[1],
            WindowAction::SetSize {
                window_id: WindowId::PRIMARY,
                size: Size::new(410.0, 620.0),
            }
        );
        assert_eq!(
            actions[2],
            WindowAction::SetPosition {
                window_id: WindowId::PRIMARY,
                x: 120,
                y: 48,
            }
        );
        assert_eq!(
            actions[3],
            WindowAction::SetOverlayAnchor {
                window_id: WindowId::PRIMARY,
                anchor: OverlayAnchor::TOP_LEFT,
                margins: OverlayMargins::new(12, 0, 0, 12),
            }
        );
        assert_eq!(
            actions[4],
            WindowAction::SetInputRegion {
                window_id: WindowId::PRIMARY,
                rects: Some(vec![Rect::new(0.0, 0.0, 410.0, 42.0)]),
            }
        );
    }
}
