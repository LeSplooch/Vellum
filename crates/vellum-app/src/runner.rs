//! Native cross-platform `winit` + `wgpu` application runner (`Runner<A: VellumApp>`),
//! multi-window management, warm GPU resume, surface error recovery, dynamic display
//! refresh-rate pacing, dirty-frame skipping, and headless test simulation.

use std::collections::HashMap;
use std::sync::Arc;
#[cfg(any(target_os = "ios", test))]
use std::sync::{Mutex, OnceLock};
#[cfg(target_os = "android")]
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use vellum_anim::{AnimBank, FrameScheduler};
use vellum_core::{
    A11yTree, ColorScheme, CursorKind, Edges, FocusManager, InputState, Size, UiEvent,
};
use vellum_render::{DrawList, IconRegistry, Renderer, TextureAtlas};
use vellum_text::TextEngine;
use vellum_theme::Theme;
use winit::application::ApplicationHandler;
#[cfg(not(target_os = "ios"))]
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, Ime, TouchPhase, WindowEvent};
#[cfg(not(target_os = "ios"))]
use winit::event_loop::ControlFlow;
use winit::event_loop::{ActiveEventLoop, EventLoop};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use winit::window::{Fullscreen, WindowLevel};
#[cfg(not(target_os = "ios"))]
use winit::window::Icon as WinitIcon;
use winit::window::{Window, WindowAttributes, WindowId as WinitWindowId};

use crate::app_trait::{AppError, VellumApp};
use crate::backend::{
    GpuErrorEvent, GpuInitInfo, ResumeTelemetryInfo, TargetOs, backend_candidates_from_env,
    clamp_atlas_dim, configure_surface_checked, required_device_limits, select_present_policy,
    select_surface_format,
};
use crate::config::{
    AppConfig, AppUserEvent, OverlaySurfaceConfig, WakeProxy, WindowId, WindowSpec,
};
#[cfg(feature = "devtools")]
use crate::devtools::{DevtoolsHost, DevtoolsRuntimeView};
#[cfg(target_os = "android")]
use crate::focus_guard::{decide_android_user_event, should_accept_android_focus_event};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::focus_guard::{StartupFocusGuard, initial_desktop_focus};
use crate::frame_ctx::{
    BackgroundCtx, EventCtx, FrameCtx, FrameOutput, InitCtx, WindowAction, WindowActionQueue,
};
#[cfg(not(target_os = "ios"))]
use crate::insets::RedrawDecision;
use crate::insets::{MergedInsets, RedrawSchedule, display_min_frame_interval};
use crate::keymap::{
    WindowEventTranslationCtx, map_cursor, map_modifiers, map_theme, translate_window_event,
};
use crate::surface_recovery::{
    RecoveryAction, ReuseSurfaceDecision, SurfaceErrorKind, SurfaceErrorTracker,
    decide_reused_surface,
};
use crate::telemetry::{FrameSample, PerfRing, TextCacheStats};

// ---------------------------------------------------------------------------
// Android lifecycle & stall-watchdog hooks
// ---------------------------------------------------------------------------

#[cfg(target_os = "android")]
static ANDROID_EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "android")]
static ANDROID_RESUME_SEQ: AtomicU64 = AtomicU64::new(0);

#[cfg(target_os = "android")]
static ANDROID_ACTIVITY_FOREGROUND: AtomicBool = AtomicBool::new(true);

#[cfg(target_os = "android")]
static ANDROID_SURFACE_VALID: AtomicBool = AtomicBool::new(true);

#[cfg(target_os = "android")]
type AndroidResumeProgressHook = fn(i32, u64);

#[cfg(target_os = "android")]
static ANDROID_RESUME_PROGRESS_HOOK: std::sync::OnceLock<AndroidResumeProgressHook> =
    std::sync::OnceLock::new();

/// Registers the Android JNI callback invoked once when native `resumed` runs (`kind = 1`)
/// and once after the first post-resume frame is presented (`kind = 2`).
#[cfg(target_os = "android")]
pub fn set_android_resume_progress_hook(hook: AndroidResumeProgressHook) {
    let _ = ANDROID_RESUME_PROGRESS_HOOK.set(hook);
}

#[cfg(target_os = "android")]
fn notify_android_resume_progress(kind: i32, seq: u64) {
    if let Some(hook) = ANDROID_RESUME_PROGRESS_HOOK.get() {
        hook(kind, seq);
    }
}

/// Signals `run_android`'s `winit` event loop to exit cleanly on the next event iteration
/// so `GameActivity.onDestroy()` never deadlocks.
#[cfg(target_os = "android")]
pub fn request_android_exit() {
    ANDROID_ACTIVITY_FOREGROUND.store(false, Ordering::Release);
    ANDROID_SURFACE_VALID.store(false, Ordering::Release);
    ANDROID_EXIT_REQUESTED.store(true, Ordering::Release);
}

/// Records the latest Android `Activity.onResume()` sequence number and whether the host
/// `SurfaceView` holds a valid `Surface` so the native runner never restores focus onto a
/// stale/invalid surface.
#[cfg(target_os = "android")]
pub fn note_android_activity_resumed(seq: u64, surface_valid: bool) {
    ANDROID_ACTIVITY_FOREGROUND.store(true, Ordering::Release);
    ANDROID_SURFACE_VALID.store(surface_valid, Ordering::Release);
    ANDROID_RESUME_SEQ.store(seq, Ordering::Release);
}

/// Records that Android `Activity.onPause()` / `onStop()` ran so background wakes know
/// the UI is no longer foregrounded.
#[cfg(target_os = "android")]
pub fn note_android_activity_paused() {
    ANDROID_ACTIVITY_FOREGROUND.store(false, Ordering::Release);
}

/// Returns `true` when Android's host Activity is currently in the foreground (always `true`
/// on non-Android platforms).
pub fn is_android_activity_foreground() -> bool {
    #[cfg(target_os = "android")]
    {
        ANDROID_ACTIVITY_FOREGROUND.load(Ordering::Acquire)
    }
    #[cfg(not(target_os = "android"))]
    {
        true
    }
}

// ---------------------------------------------------------------------------
// iOS window-ready hook & native auxiliary UIEvent queue
// ---------------------------------------------------------------------------

#[cfg(target_os = "ios")]
type IosWindowReadyHook = fn(*mut core::ffi::c_void, *mut core::ffi::c_void);

#[cfg(target_os = "ios")]
static IOS_WINDOW_READY_HOOK: OnceLock<IosWindowReadyHook> = OnceLock::new();

#[cfg(any(target_os = "ios", test))]
static IOS_UI_EVENTS: OnceLock<Mutex<Vec<UiEvent>>> = OnceLock::new();

/// Registers a one-time callback invoked on the main thread once the iOS `UIView` and
/// `UIViewController` exist (e.g. to attach `VellumIosBridge.m`).
#[cfg(target_os = "ios")]
pub fn set_ios_window_ready_hook(hook: IosWindowReadyHook) {
    let _ = IOS_WINDOW_READY_HOOK.set(hook);
}

/// Enqueues a native iOS/iPadOS [`UiEvent`] (trackpad scroll, hover, hardware key) to be
/// dispatched on the main [`Runner`] loop.
#[cfg(any(target_os = "ios", test))]
pub fn push_ios_ui_event(ev: UiEvent) {
    let q = IOS_UI_EVENTS.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut g) = q.lock() {
        g.push(ev);
    }
}

#[cfg(any(target_os = "ios", test))]
fn drain_ios_ui_events_queue() -> Vec<UiEvent> {
    let Some(q) = IOS_UI_EVENTS.get() else {
        return Vec::new();
    };
    q.lock()
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Pure scheduling / configuration helpers
// ---------------------------------------------------------------------------

/// Decides whether a render pass should execute or can be skipped cleanly under
/// [`AppConfig::dirty_frame_skip`].
#[allow(clippy::too_many_arguments)]
pub const fn should_render_frame(
    dirty_frame_skip: bool,
    dirty: bool,
    animating: bool,
    continuous_fx: bool,
    forced_redraw: bool,
    has_pending_resize: bool,
    deadline_due: bool,
) -> bool {
    if !dirty_frame_skip {
        return true;
    }
    dirty || animating || continuous_fx || forced_redraw || has_pending_resize || deadline_due
}

/// Selects the appropriate [`wgpu::CompositeAlphaMode`] honoring `transparent`.
pub fn select_alpha_mode(
    available: &[wgpu::CompositeAlphaMode],
    transparent: bool,
) -> Option<wgpu::CompositeAlphaMode> {
    if available.is_empty() {
        return None;
    }
    if transparent {
        available
            .iter()
            .copied()
            .find(|m| {
                matches!(
                    m,
                    wgpu::CompositeAlphaMode::PreMultiplied
                        | wgpu::CompositeAlphaMode::PostMultiplied
                )
            })
            .or_else(|| available.first().copied())
    } else {
        available
            .iter()
            .copied()
            .find(|m| matches!(m, wgpu::CompositeAlphaMode::Opaque))
            .or_else(|| available.first().copied())
    }
}

/// Converts a monitor's reported millihertz rate into a clamped Hz float for [`FrameScheduler`].
pub fn refresh_hz_from_millihertz(refresh_rate_millihertz: Option<u32>) -> f32 {
    match refresh_rate_millihertz.filter(|&mhz| mhz > 0) {
        Some(mhz) => (mhz as f32 / 1000.0).clamp(
            FrameScheduler::MIN_REFRESH_HZ,
            FrameScheduler::MAX_REFRESH_HZ,
        ),
        None => 120.0,
    }
}

// ---------------------------------------------------------------------------
// Warm GPU Context & Per-Window Surface State
// ---------------------------------------------------------------------------

/// Warm GPU context persisted across non-iOS `suspended()` -> `resumed()` transitions so
/// the device, compiled WGSL pipelines, custom passes, texture atlas, icon registry, and
/// shaped text engine survive Android backgrounding without cold re-initialization.
pub struct GpuContext {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub format: wgpu::TextureFormat,
    pub renderer: Renderer,
    pub atlas: TextureAtlas,
    pub icons: IconRegistry,
    pub text: TextEngine,
    pub init_info: GpuInitInfo,
}

/// Live OS window and configured swapchain surface, decoupled from [`GpuContext`] so it
/// can be dropped independently on Android suspend and re-created on resume.
pub struct ActiveSurface {
    pub window: Arc<Window>,
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    pub format: wgpu::TextureFormat,
    pub alpha_mode: wgpu::CompositeAlphaMode,
}

/// Per-window state for secondary/auxiliary windows sharing the primary [`GpuContext`].
struct AuxiliaryWindowState {
    logical_id: WindowId,
    surface: ActiveSurface,
    draw_list: DrawList,
    input: InputState,
    focus: FocusManager,
    a11y: A11yTree,
    scale_factor: f32,
    logical_size: Size,
    pending_resize: Option<(u32, u32)>,
    focused: bool,
    occluded: bool,
    dirty: bool,
    forced_redraw: bool,
    redraw_pending: bool,
    first_frame_rendered: bool,
    last_drawn_at: Instant,
    last_cursor: CursorKind,
    last_title: String,
    animating: bool,
    continuous_fx: bool,
    next_redraw_deadline: Option<Instant>,
}

// ---------------------------------------------------------------------------
// Native Application Runner
// ---------------------------------------------------------------------------

/// Full `winit` + `wgpu` application runner hosting a [`VellumApp`].
pub struct Runner<A: VellumApp> {
    cfg: AppConfig,
    app: A,
    wake: WakeProxy,
    gpu_ctx: Option<GpuContext>,
    active_surface: Option<ActiveSurface>,
    auxiliary_windows: HashMap<WinitWindowId, AuxiliaryWindowState>,
    logical_to_winit: HashMap<WindowId, WinitWindowId>,
    draw_list: DrawList,
    input: InputState,
    focus: FocusManager,
    a11y: A11yTree,
    anim: AnimBank,
    theme: Theme,
    scheduler: FrameScheduler,
    redraw_schedule: RedrawSchedule,
    actions: WindowActionQueue,
    initialized: bool,
    insets_hook_installed: bool,
    first_frame_rendered: bool,
    forced_redraw: bool,
    animating: bool,
    next_redraw_deadline: Option<Instant>,
    window_focused: bool,
    system_color_scheme: ColorScheme,
    reduced_motion: bool,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    focus_guard: StartupFocusGuard,
    #[cfg_attr(target_os = "ios", allow(dead_code))]
    redraw_pending: bool,
    #[cfg(target_os = "ios")]
    ios_needs_draw: bool,
    #[cfg(target_os = "ios")]
    ios_first_frame_drawn: bool,
    #[cfg(target_os = "android")]
    last_ack_resumed_seq: u64,
    #[cfg(target_os = "android")]
    last_ack_frame_seq: u64,
    #[cfg(target_os = "android")]
    android_frame_ack_needed: bool,
    start_time: Instant,
    last_background_tick: Instant,
    min_frame_interval: Duration,
    pending_resize: Option<(u32, u32)>,
    using_mailbox: bool,
    touch_held: bool,
    last_cursor: CursorKind,
    last_title: String,
    scale_factor: f32,
    logical_size: Size,
    perf: PerfRing,
    surface_errors: SurfaceErrorTracker,
    #[cfg(feature = "devtools")]
    devtools: DevtoolsHost,
    fatal_error: Option<AppError>,
}

impl<A: VellumApp> Runner<A> {
    /// Creates a new [`Runner`] ready to execute inside a `winit::event_loop::EventLoop`.
    pub fn new(cfg: AppConfig, app: A, wake: WakeProxy) -> Self {
        let logical_size = Size::new(
            cfg.initial_size.width.max(1.0),
            cfg.initial_size.height.max(1.0),
        );
        let now = Instant::now();
        let system_color_scheme = vellum_platform::system_color_scheme();
        let reduced_motion = vellum_platform::is_system_reduced_motion();
        let theme = Theme {
            reduced_motion,
            ..Theme::default()
        };
        let last_title = cfg.title.clone();
        let input = InputState::new().with_suppress_pinch(cfg.suppress_pinch_zoom);
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let focus_guard = StartupFocusGuard::new(cfg.start_unfocused, now);
        #[cfg(feature = "devtools")]
        let devtools = DevtoolsHost::new(cfg.devtools.clone(), cfg.title.clone(), wake.clone());

        Self {
            cfg,
            app,
            wake,
            gpu_ctx: None,
            active_surface: None,
            auxiliary_windows: HashMap::new(),
            logical_to_winit: HashMap::new(),
            draw_list: DrawList::new(logical_size.width, logical_size.height, 1.0),
            input,
            focus: FocusManager::new(),
            a11y: A11yTree::new(),
            anim: AnimBank::new(),
            theme,
            scheduler: FrameScheduler::new(),
            redraw_schedule: RedrawSchedule::new(now),
            actions: WindowActionQueue::new(),
            initialized: false,
            insets_hook_installed: false,
            first_frame_rendered: false,
            forced_redraw: true,
            animating: false,
            next_redraw_deadline: None,
            window_focused: false,
            system_color_scheme,
            reduced_motion,
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            focus_guard,
            redraw_pending: false,
            #[cfg(target_os = "ios")]
            ios_needs_draw: false,
            #[cfg(target_os = "ios")]
            ios_first_frame_drawn: false,
            #[cfg(target_os = "android")]
            last_ack_resumed_seq: 0,
            #[cfg(target_os = "android")]
            last_ack_frame_seq: 0,
            #[cfg(target_os = "android")]
            android_frame_ack_needed: true,
            start_time: now,
            last_background_tick: now,
            min_frame_interval: display_min_frame_interval(None),
            pending_resize: None,
            using_mailbox: false,
            touch_held: false,
            last_cursor: CursorKind::Default,
            last_title,
            scale_factor: 1.0,
            logical_size,
            perf: PerfRing::new(now),
            surface_errors: SurfaceErrorTracker::new(),
            #[cfg(feature = "devtools")]
            devtools,
            fatal_error: None,
        }
    }

    /// Takes any fatal error captured during the event loop run.
    pub fn take_fatal_error(&mut self) -> Option<AppError> {
        self.fatal_error.take()
    }

    /// Immutable reference to the hosted application.
    pub fn app(&self) -> &A {
        &self.app
    }

    /// Mutable reference to the hosted application.
    pub fn app_mut(&mut self) -> &mut A {
        &mut self.app
    }

    fn window_phys_size(window: &Window) -> winit::dpi::PhysicalSize<u32> {
        #[cfg(target_os = "ios")]
        {
            // On winit iOS, `inner_size()` subtracts `safeAreaInsets` while `Resized`,
            // touches, and wgpu's `CAMetalLayer` use full bounds. Using `outer_size()`
            // prevents double safe-area subtraction and keeps hit-testing 1:1.
            window.outer_size()
        }
        #[cfg(not(target_os = "ios"))]
        {
            window.inner_size()
        }
    }

    fn update_display_refresh_rate(&mut self, window: &Window) {
        let mhz = window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz());
        self.min_frame_interval = display_min_frame_interval(mhz);
        self.scheduler
            .set_refresh_hz(refresh_hz_from_millihertz(mhz));
    }

    fn current_logical_insets(&self) -> Edges {
        MergedInsets::from_platform(
            vellum_platform::safe_area_insets(),
            vellum_platform::keyboard_inset_bottom(),
            self.scale_factor,
        )
        .effective()
    }

    fn install_platform_wake_callbacks(&mut self) {
        if self.insets_hook_installed {
            return;
        }
        let wake_insets = self.wake.clone();
        vellum_platform::set_insets_wake_callback(Some(Arc::new(move || {
            wake_insets.notify_android_insets_changed();
        })));
        #[cfg(target_os = "android")]
        {
            let wake_android = self.wake.clone();
            vellum_platform::android::set_wake_callback(Some(Arc::new(move || {
                wake_android.wake();
            })));
        }
        #[cfg(target_os = "ios")]
        {
            let wake_ios = self.wake.clone();
            vellum_platform::ios::set_wake_callback(Some(Arc::new(move || {
                wake_ios.wake();
            })));
        }
        self.insets_hook_installed = true;
    }

    fn build_window_attributes(&self, spec: &WindowSpec, is_primary: bool) -> WindowAttributes {
        let mut attrs = WindowAttributes::default()
            .with_title(spec.title.clone())
            .with_resizable(spec.resizable)
            .with_decorations(spec.decorations)
            .with_transparent(spec.transparent);

        #[cfg(not(target_os = "ios"))]
        {
            attrs = attrs.with_inner_size(LogicalSize::new(
                spec.size.width.max(1.0) as f64,
                spec.size.height.max(1.0) as f64,
            ));
            if let Some(min) = spec.min_size {
                attrs = attrs.with_min_inner_size(LogicalSize::new(
                    min.width.max(1.0) as f64,
                    min.height.max(1.0) as f64,
                ));
            }
            if let Some(max) = spec.max_size {
                attrs = attrs.with_max_inner_size(LogicalSize::new(
                    max.width.max(1.0) as f64,
                    max.height.max(1.0) as f64,
                ));
            }
            if let Some((w, h, rgba)) = self.cfg.validated_icon_rgba()
                && let Ok(ico) = WinitIcon::from_rgba(rgba.to_vec(), w, h)
            {
                attrs = attrs.with_window_icon(Some(ico));
            }
        }
        #[cfg(target_os = "ios")]
        {
            use winit::platform::ios::{StatusBarStyle, ValidOrientations, WindowAttributesExtIOS};
            attrs = attrs
                .with_preferred_status_bar_style(StatusBarStyle::LightContent)
                .with_valid_orientations(ValidOrientations::LandscapeAndPortrait);
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let _ = is_primary;
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if is_primary && self.cfg.start_unfocused {
            attrs = attrs.with_active(false);
        }
        attrs
    }

    fn request_primary_redraw(&mut self) {
        #[cfg(target_os = "ios")]
        {
            if self.active_surface.is_some() {
                self.ios_needs_draw = true;
            }
        }
        #[cfg(not(target_os = "ios"))]
        if let Some(ref surf) = self.active_surface
            && !self.redraw_pending
        {
            self.redraw_pending = true;
            surf.window.request_redraw();
        }
    }

    fn request_aux_redraw(&mut self, winit_id: WinitWindowId) {
        if let Some(aux) = self.auxiliary_windows.get_mut(&winit_id)
            && !aux.redraw_pending
        {
            aux.redraw_pending = true;
            aux.surface.window.request_redraw();
        }
    }

    #[cfg(target_os = "ios")]
    fn attach_ios_window_hooks(&self) {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Some(hook) = IOS_WINDOW_READY_HOOK.get() else {
            return;
        };
        let Some(ref surf) = self.active_surface else {
            return;
        };
        if let Ok(handle) = surf.window.window_handle()
            && let RawWindowHandle::UiKit(uikit) = handle.as_raw()
        {
            let view_ptr = uikit.ui_view.as_ptr();
            let vc_ptr = uikit
                .ui_view_controller
                .map(|p| p.as_ptr())
                .unwrap_or(core::ptr::null_mut());
            hook(view_ptr, vc_ptr);
        }
    }

    #[cfg(target_os = "ios")]
    fn drain_ios_platform_events(&mut self, event_loop: &ActiveEventLoop) {
        for ev in drain_ios_ui_events_queue() {
            self.dispatch_primary_event(ev, event_loop);
        }
        for inbound in vellum_platform::ios::drain_events() {
            match inbound {
                vellum_platform::ios::IosInboundEvent::ColorSchemeChanged(scheme) => {
                    self.handle_system_theme_changed(scheme, event_loop);
                }
                vellum_platform::ios::IosInboundEvent::InsetsChanged { .. } => {
                    self.forced_redraw = true;
                    self.scheduler.mark_dirty();
                    self.request_primary_redraw();
                }
                _ => {}
            }
        }
    }

    #[cfg(target_os = "android")]
    fn drain_android_platform_events(&mut self, event_loop: &ActiveEventLoop) {
        for inbound in vellum_platform::android::drain_events() {
            match inbound {
                vellum_platform::android::AndroidInboundEvent::BackPressed => {
                    self.dispatch_primary_event(UiEvent::BackRequested, event_loop);
                }
                vellum_platform::android::AndroidInboundEvent::ColorSchemeChanged(scheme) => {
                    self.handle_system_theme_changed(scheme, event_loop);
                }
                vellum_platform::android::AndroidInboundEvent::InsetsChanged { .. } => {
                    self.forced_redraw = true;
                    self.scheduler.mark_dirty();
                    self.request_primary_redraw();
                }
                vellum_platform::android::AndroidInboundEvent::LifecycleResumed => {
                    ANDROID_ACTIVITY_FOREGROUND.store(true, Ordering::Release);
                }
                vellum_platform::android::AndroidInboundEvent::LifecyclePaused => {
                    ANDROID_ACTIVITY_FOREGROUND.store(false, Ordering::Release);
                }
                _ => {}
            }
        }
    }

    fn handle_system_theme_changed(&mut self, scheme: ColorScheme, event_loop: &ActiveEventLoop) {
        self.system_color_scheme = scheme;
        self.app.on_theme_changed(scheme);
        self.dispatch_primary_event(UiEvent::ThemeChanged(scheme), event_loop);
    }

    fn primary_monitor_logical_size(&self) -> Option<Size> {
        let mon = self
            .active_surface
            .as_ref()
            .and_then(|s| s.window.current_monitor().or_else(|| s.window.primary_monitor()))?;
        let phys = mon.size();
        let scale = mon.scale_factor().max(0.5) as f32;
        if phys.width > 0 && phys.height > 0 {
            Some(Size::new(
                phys.width as f32 / scale,
                phys.height as f32 / scale,
            ))
        } else {
            None
        }
    }

    fn run_background_update(&mut self, event_loop: &ActiveEventLoop) {
        if !self.initialized {
            return;
        }
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.last_background_tick)
            .as_secs_f32()
            .clamp(0.0, 0.25);
        self.last_background_tick = now;
        let time_s = now.saturating_duration_since(self.start_time).as_secs_f64();
        let mon_sz = self.primary_monitor_logical_size();
        let (exit_req, redraw_req) = {
            let mut bg = BackgroundCtx::with_actions(
                &self.wake,
                time_s,
                dt,
                &mut self.actions,
                mon_sz,
            );
            self.app.update_background(&mut bg);
            (bg.exit_requested(), bg.redraw_requested())
        };
        if redraw_req {
            self.scheduler.mark_dirty();
            self.request_primary_redraw();
        }
        self.process_window_actions(event_loop);
        if exit_req {
            event_loop.exit();
        }
    }

    fn init_surface(&mut self, event_loop: &ActiveEventLoop) {
        let t_init = Instant::now();
        let spec = self.cfg.primary_window_spec();
        let attrs = self.build_window_attributes(&spec, true);
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.fatal_error = Some(AppError::Window(e.to_string()));
                event_loop.exit();
                return;
            }
        };
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            window.set_ime_allowed(true);
            if self.cfg.start_unfocused {
                window.set_minimized(true);
            }
            self.focus_guard = StartupFocusGuard::new(self.cfg.start_unfocused, Instant::now());
        }

        let scale = (window.scale_factor() as f32).max(0.5);
        let phys = Self::window_phys_size(&window);
        self.scale_factor = scale;
        self.logical_size = Size::new(
            (phys.width as f32 / scale).max(1.0),
            (phys.height as f32 / scale).max(1.0),
        );
        self.update_display_refresh_rate(&window);
        self.pending_resize = None;
        self.reduced_motion = vellum_platform::is_system_reduced_motion();
        self.theme.reduced_motion = self.reduced_motion;
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            self.system_color_scheme = window
                .theme()
                .map(map_theme)
                .unwrap_or_else(vellum_platform::system_color_scheme);
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            self.system_color_scheme = vellum_platform::system_color_scheme();
        }

        // Reuse warm GPU device/pipelines/atlas/text/icons across suspend -> resume when compatible.
        let mut reused = false;
        let mut reuse_failure: Option<(&'static str, String)> = None;
        if let Some(ref ctx) = self.gpu_ctx {
            match ctx.instance.create_surface(window.clone()) {
                Ok(surface) => {
                    let caps = surface.get_capabilities(&ctx.adapter);
                    let format_ok = caps.formats.contains(&ctx.format);
                    let alpha_opt = select_alpha_mode(&caps.alpha_modes, self.cfg.transparent);
                    let alpha_ok = alpha_opt.is_some();
                    if format_ok
                        && let Some(alpha_mode) = alpha_opt
                    {
                        let policy = select_present_policy(&caps.present_modes, TargetOs::current());
                        let config = wgpu::SurfaceConfiguration {
                            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                            format: ctx.format,
                            width: phys.width.max(1),
                            height: phys.height.max(1),
                            present_mode: policy.mode,
                            alpha_mode,
                            view_formats: vec![],
                            desired_maximum_frame_latency: policy.desired_maximum_frame_latency,
                        };
                        let cfg_res = configure_surface_checked(&ctx.device, &surface, &config);
                        match decide_reused_surface(Ok(()), true, true, cfg_res) {
                            ReuseSurfaceDecision::ReuseOk => {
                                self.using_mailbox = policy.is_mailbox();
                                self.active_surface = Some(ActiveSurface {
                                    window: window.clone(),
                                    surface,
                                    config,
                                    format: ctx.format,
                                    alpha_mode,
                                });
                                self.surface_errors.record_success();
                                reused = true;
                            }
                            ReuseSurfaceDecision::DropGpuAndReinit {
                                error_class,
                                detail,
                            } => {
                                reuse_failure = Some((error_class, detail));
                            }
                        }
                    } else if let ReuseSurfaceDecision::DropGpuAndReinit {
                        error_class,
                        detail,
                    } = decide_reused_surface(Ok(()), format_ok, alpha_ok, Ok(()))
                    {
                        reuse_failure = Some((
                            error_class,
                            format!(
                                "{detail} (want={:?}, formats={}, alphas={})",
                                ctx.format,
                                caps.formats.len(),
                                caps.alpha_modes.len()
                            ),
                        ));
                    }
                }
                Err(e) => {
                    if let ReuseSurfaceDecision::DropGpuAndReinit {
                        error_class,
                        detail,
                    } = decide_reused_surface(Err(e.to_string()), false, false, Ok(()))
                    {
                        reuse_failure = Some((error_class, detail));
                    }
                }
            }
        }

        let mut preserved_cpu: Option<(TextureAtlas, IconRegistry, TextEngine)> = None;
        if let Some((error_class, detail)) = reuse_failure {
            eprintln!(
                "[vellum-app] reused GPU surface failed ({error_class}): {detail}; re-initializing GPU"
            );
            let ev = GpuErrorEvent {
                event: "surface_reused_failed",
                is_error: false,
                error_class,
                detail,
                consecutive_errors: 1,
                action: "reinit_gpu",
            };
            #[cfg(feature = "devtools")]
            self.devtools.note_gpu_error(&ev);
            self.app.on_gpu_error(&ev);
            self.active_surface = None;
            if let Some(old_ctx) = self.gpu_ctx.take() {
                preserved_cpu = Some((old_ctx.atlas, old_ctx.icons, old_ctx.text));
            }
        }

        if !reused
            && let Err(err_summary) = self.init_gpu_for_window(window, phys, preserved_cpu)
        {
            self.app.on_gpu_error(&GpuErrorEvent {
                event: "gpu_init_failed",
                is_error: true,
                error_class: "gpu_init",
                detail: err_summary.clone(),
                consecutive_errors: 1,
                action: "abort",
            });
            self.fatal_error = Some(AppError::GpuInit(err_summary));
            event_loop.exit();
            return;
        }

        if !self.initialized
            && let Some(ref mut gpu_ctx) = self.gpu_ctx
        {
            let mut init_ctx = InitCtx {
                wake_proxy: &self.wake,
                renderer: &mut gpu_ctx.renderer,
                atlas: &mut gpu_ctx.atlas,
                text: &mut gpu_ctx.text,
                icons: &mut gpu_ctx.icons,
                theme: &mut self.theme,
            };
            self.app.init(&mut init_ctx);
            self.initialized = true;
        }

        // Guarantee every populated atlas row re-uploads cleanly after resume (and external
        // textures resync if the GPU device was recreated).
        let atlas_rows_uploaded = if let Some(ref mut gpu_ctx) = self.gpu_ctx {
            gpu_ctx.atlas.mark_all_used_dirty();
            if !reused {
                gpu_ctx.atlas.mark_external_dirty();
            }
            gpu_ctx.atlas.used_height()
        } else {
            0
        };

        self.app.on_resume_telemetry(&ResumeTelemetryInfo {
            reused_gpu: reused,
            resume_ms: t_init.elapsed().as_secs_f64() * 1000.0,
            atlas_rows_uploaded,
            viewport_w: self.logical_size.width,
            viewport_h: self.logical_size.height,
            scale_factor: self.scale_factor,
        });

        #[cfg(target_os = "android")]
        {
            ANDROID_SURFACE_VALID.store(true, Ordering::Release);
            let seq = ANDROID_RESUME_SEQ.load(Ordering::Acquire);
            self.last_ack_resumed_seq = seq;
            self.android_frame_ack_needed = true;
            notify_android_resume_progress(1, seq);
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            self.window_focused = true;
        }
        #[cfg(target_os = "ios")]
        {
            self.attach_ios_window_hooks();
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let os_has_focus = self
                .active_surface
                .as_ref()
                .is_some_and(|s| s.window.has_focus());
            self.window_focused = initial_desktop_focus(self.cfg.start_unfocused, os_has_focus);
        }

        self.redraw_pending = false;
        self.forced_redraw = true;
        self.scheduler.mark_dirty();
        self.request_primary_redraw();
    }

    fn init_gpu_for_window(
        &mut self,
        window: Arc<Window>,
        phys: winit::dpi::PhysicalSize<u32>,
        mut preserved_cpu: Option<(TextureAtlas, IconRegistry, TextEngine)>,
    ) -> Result<(), String> {
        let mut errors = Vec::new();
        let candidates = backend_candidates_from_env(TargetOs::current());

        for cand in candidates {
            debug_assert!(
                !cand.violates_gl_isolation(),
                "GL backend must never be mixed with DX12 or Vulkan in a single Instance"
            );
            let desc = cand.instance_descriptor();
            let instance = wgpu::Instance::new(&desc);

            let surface = match instance.create_surface(window.clone()) {
                Ok(s) => s,
                Err(e) => {
                    errors.push(format!("{}: create_surface failed ({e})", cand.name));
                    continue;
                }
            };
            let adapter = match pollster::block_on(instance.request_adapter(
                &wgpu::RequestAdapterOptions {
                    power_preference: cand.power_preference,
                    compatible_surface: Some(&surface),
                    force_fallback_adapter: cand.force_fallback_adapter,
                },
            )) {
                Ok(a) => a,
                Err(e) => {
                    errors.push(format!("{}: request_adapter failed ({e})", cand.name));
                    continue;
                }
            };
            let caps = surface.get_capabilities(&adapter);
            let Some(format) = select_surface_format(&caps.formats) else {
                errors.push(format!("{}: no compatible surface format", cand.name));
                continue;
            };
            let Some(alpha_mode) = select_alpha_mode(&caps.alpha_modes, self.cfg.transparent)
            else {
                errors.push(format!("{}: no compatible alpha mode", cand.name));
                continue;
            };

            let limits = required_device_limits(adapter.limits());
            let (device, queue) = match pollster::block_on(adapter.request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("vellum_device"),
                    required_limits: limits.clone(),
                    ..Default::default()
                },
            )) {
                Ok(pair) => pair,
                Err(e) => {
                    errors.push(format!("{}: request_device failed ({e})", cand.name));
                    continue;
                }
            };
            let cand_name = cand.name;
            device.on_uncaptured_error(Box::new(move |err| {
                eprintln!("[vellum-app][{cand_name}] uncaptured wgpu error: {err}");
            }));

            let policy = select_present_policy(&caps.present_modes, TargetOs::current());
            let config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                width: phys.width.max(1),
                height: phys.height.max(1),
                present_mode: policy.mode,
                alpha_mode,
                view_formats: vec![],
                desired_maximum_frame_latency: policy.desired_maximum_frame_latency,
            };
            if let Err(e) = configure_surface_checked(&device, &surface, &config) {
                errors.push(format!("{}: surface.configure failed ({e})", cand.name));
                continue;
            }

            let atlas_dim = clamp_atlas_dim(self.cfg.atlas_size, limits.max_texture_dimension_2d);
            let renderer = match Renderer::try_new(
                device.clone(),
                queue.clone(),
                format,
                atlas_dim,
                atlas_dim,
            ) {
                Ok(r) => r,
                Err(e) => {
                    errors.push(format!("{}: {e}", cand.name));
                    continue;
                }
            };

            let (mut atlas, icons, text) = match preserved_cpu.take() {
                Some((prev_atlas, prev_icons, prev_text)) => {
                    let atlas = if prev_atlas.width == atlas_dim && prev_atlas.height == atlas_dim {
                        prev_atlas
                    } else {
                        let mut fresh = TextureAtlas::new(atlas_dim, atlas_dim);
                        if self.initialized {
                            self.app.on_atlas_reset(&mut fresh);
                        }
                        fresh
                    };
                    (atlas, prev_icons, prev_text)
                }
                None => (
                    TextureAtlas::new(atlas_dim, atlas_dim),
                    IconRegistry::new(),
                    TextEngine::new(self.cfg.font_config.clone()),
                ),
            };
            atlas.mark_all_used_dirty();
            atlas.mark_external_dirty();

            let ai = adapter.get_info();
            let init_info = GpuInitInfo {
                adapter_name: ai.name,
                backend: format!("{:?}", ai.backend),
                driver: ai.driver,
                device_type: format!("{:?}", ai.device_type),
                format: format!("{format:?}"),
                present_mode: format!("{:?}", policy.mode),
            };

            self.using_mailbox = policy.is_mailbox();
            self.gpu_ctx = Some(GpuContext {
                instance,
                adapter,
                device,
                queue,
                format,
                renderer,
                atlas,
                icons,
                text,
                init_info: init_info.clone(),
            });
            self.active_surface = Some(ActiveSurface {
                window,
                surface,
                config,
                format,
                alpha_mode,
            });
            self.surface_errors.record_success();
            #[cfg(feature = "devtools")]
            self.devtools.note_gpu_init(&init_info);
            self.app.on_gpu_init(&init_info);
            return Ok(());
        }

        Err(errors.join("\n"))
    }

    fn recover_gpu_on_current_window(&mut self, error_class: &'static str, consecutive: u32) {
        let Some(old_surf) = self.active_surface.take() else {
            self.gpu_ctx = None;
            return;
        };
        let window = old_surf.window;
        let phys = Self::window_phys_size(&window);
        // Drop auxiliary and primary surfaces before dropping the GPU device/instance.
        self.auxiliary_windows.clear();
        self.logical_to_winit.clear();
        drop(old_surf.surface);
        let preserved_cpu = self
            .gpu_ctx
            .take()
            .map(|ctx| (ctx.atlas, ctx.icons, ctx.text));

        match self.init_gpu_for_window(window, phys, preserved_cpu) {
            Ok(()) => {
                if let Some(ref mut gpu_ctx) = self.gpu_ctx {
                    gpu_ctx.atlas.mark_all_used_dirty();
                    gpu_ctx.atlas.mark_external_dirty();
                }
                self.forced_redraw = true;
                self.scheduler.mark_dirty();
                self.request_primary_redraw();
            }
            Err(err_summary) => {
                eprintln!("[vellum-app] GPU reinit recovery failed ({error_class}): {err_summary}");
                self.app.on_gpu_error(&GpuErrorEvent {
                    event: "surface_error",
                    is_error: true,
                    error_class,
                    detail: err_summary.chars().take(240).collect(),
                    consecutive_errors: consecutive,
                    action: "reinit_failed",
                });
            }
        }
    }

    fn spawn_auxiliary_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        logical_id: WindowId,
        spec: WindowSpec,
    ) {
        if !self.cfg.multi_window || cfg!(any(target_os = "android", target_os = "ios")) {
            return;
        }
        let Some(ref gpu_ctx) = self.gpu_ctx else {
            return;
        };
        let attrs = self.build_window_attributes(&spec, false);
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                eprintln!("[vellum-app] failed creating auxiliary window {logical_id}: {e}");
                return;
            }
        };
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        window.set_ime_allowed(true);

        let scale = (window.scale_factor() as f32).max(0.5);
        let phys = Self::window_phys_size(&window);
        let logical_size = Size::new(
            (phys.width as f32 / scale).max(1.0),
            (phys.height as f32 / scale).max(1.0),
        );

        let surface = match gpu_ctx.instance.create_surface(window.clone()) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[vellum-app] auxiliary create_surface failed ({logical_id}): {e}");
                return;
            }
        };
        let caps = surface.get_capabilities(&gpu_ctx.adapter);
        if !caps.formats.contains(&gpu_ctx.format) {
            eprintln!(
                "[vellum-app] auxiliary window {logical_id} surface format incompatible with {:?}",
                gpu_ctx.format
            );
            return;
        }
        let Some(alpha_mode) = select_alpha_mode(&caps.alpha_modes, spec.transparent) else {
            return;
        };
        let policy = select_present_policy(&caps.present_modes, TargetOs::current());
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: gpu_ctx.format,
            width: phys.width.max(1),
            height: phys.height.max(1),
            present_mode: policy.mode,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: policy.desired_maximum_frame_latency,
        };
        if let Err(e) = configure_surface_checked(&gpu_ctx.device, &surface, &config) {
            eprintln!("[vellum-app] auxiliary configure_surface failed ({logical_id}): {e}");
            return;
        }

        let winit_id = window.id();
        let focused = {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                window.has_focus()
            }
            #[cfg(any(target_os = "android", target_os = "ios"))]
            {
                true
            }
        };
        window.request_redraw();

        self.logical_to_winit.insert(logical_id, winit_id);
        self.auxiliary_windows.insert(
            winit_id,
            AuxiliaryWindowState {
                logical_id,
                surface: ActiveSurface {
                    window,
                    surface,
                    config,
                    format: gpu_ctx.format,
                    alpha_mode,
                },
                draw_list: DrawList::new(logical_size.width, logical_size.height, scale),
                input: InputState::new().with_suppress_pinch(self.cfg.suppress_pinch_zoom),
                focus: FocusManager::new(),
                a11y: A11yTree::new(),
                scale_factor: scale,
                logical_size,
                pending_resize: None,
                focused,
                occluded: false,
                dirty: true,
                forced_redraw: true,
                redraw_pending: true,
                first_frame_rendered: false,
                last_drawn_at: Instant::now(),
                last_cursor: CursorKind::Default,
                last_title: spec.title,
                animating: false,
                continuous_fx: false,
                next_redraw_deadline: None,
            },
        );
    }

    fn process_window_actions(&mut self, event_loop: &ActiveEventLoop) {
        if self.actions.is_empty() {
            return;
        }
        let actions = self.actions.drain();
        for action in actions {
            match action {
                WindowAction::Spawn { id, spec } => {
                    self.spawn_auxiliary_window(event_loop, id, spec);
                }
                WindowAction::Close(window_id) => {
                    if window_id.is_primary() {
                        event_loop.exit();
                        return;
                    }
                    if let Some(winit_id) = self.logical_to_winit.remove(&window_id) {
                        self.auxiliary_windows.remove(&winit_id);
                        self.forced_redraw = true;
                        self.scheduler.mark_dirty();
                        self.request_primary_redraw();
                    }
                }
                WindowAction::SetTitle { window_id, title } => {
                    if window_id.is_primary() {
                        if title != self.last_title {
                            self.last_title = title.clone();
                            if let Some(ref surf) = self.active_surface {
                                surf.window.set_title(&title);
                            }
                        }
                    } else if let Some(&winit_id) = self.logical_to_winit.get(&window_id)
                        && let Some(aux) = self.auxiliary_windows.get_mut(&winit_id)
                        && title != aux.last_title
                    {
                        aux.last_title = title.clone();
                        aux.surface.window.set_title(&title);
                    }
                }
                WindowAction::SetFullscreen {
                    window_id,
                    fullscreen,
                } => {
                    #[cfg(not(any(target_os = "android", target_os = "ios")))]
                    {
                        let mode = fullscreen.then_some(Fullscreen::Borderless(None));
                        if window_id.is_primary() {
                            if let Some(ref surf) = self.active_surface {
                                surf.window.set_fullscreen(mode);
                                self.forced_redraw = true;
                                self.scheduler.mark_dirty();
                                self.request_primary_redraw();
                            }
                        } else if let Some(&winit_id) = self.logical_to_winit.get(&window_id) {
                            if let Some(aux) = self.auxiliary_windows.get_mut(&winit_id) {
                                aux.surface.window.set_fullscreen(mode);
                                aux.forced_redraw = true;
                                aux.dirty = true;
                            }
                            self.request_aux_redraw(winit_id);
                        }
                    }
                    #[cfg(any(target_os = "android", target_os = "ios"))]
                    let _ = (window_id, fullscreen);
                }
                WindowAction::SetAlwaysOnTop {
                    window_id,
                    always_on_top,
                } => {
                    #[cfg(not(any(target_os = "android", target_os = "ios")))]
                    {
                        let level = if always_on_top {
                            WindowLevel::AlwaysOnTop
                        } else {
                            WindowLevel::Normal
                        };
                        if window_id.is_primary() {
                            if let Some(ref surf) = self.active_surface {
                                surf.window.set_window_level(level);
                            }
                        } else if let Some(&winit_id) = self.logical_to_winit.get(&window_id)
                            && let Some(aux) = self.auxiliary_windows.get(&winit_id)
                        {
                            aux.surface.window.set_window_level(level);
                        }
                    }
                    #[cfg(any(target_os = "android", target_os = "ios"))]
                    let _ = (window_id, always_on_top);
                }
                WindowAction::FocusWindow(window_id) => {
                    #[cfg(not(any(target_os = "android", target_os = "ios")))]
                    {
                        if window_id.is_primary() {
                            if let Some(ref surf) = self.active_surface {
                                surf.window.set_minimized(false);
                                surf.window.focus_window();
                                self.forced_redraw = true;
                                self.scheduler.mark_dirty();
                                self.request_primary_redraw();
                            }
                        } else if let Some(&winit_id) = self.logical_to_winit.get(&window_id) {
                            if let Some(aux) = self.auxiliary_windows.get_mut(&winit_id) {
                                aux.surface.window.set_minimized(false);
                                aux.surface.window.focus_window();
                                aux.forced_redraw = true;
                                aux.dirty = true;
                            }
                            self.request_aux_redraw(winit_id);
                        }
                    }
                    #[cfg(any(target_os = "android", target_os = "ios"))]
                    let _ = window_id;
                }
                WindowAction::SetVisible { window_id, visible } => {
                    #[cfg(not(any(target_os = "android", target_os = "ios")))]
                    {
                        if window_id.is_primary() {
                            if let Some(ref surf) = self.active_surface {
                                surf.window.set_visible(visible);
                                if visible {
                                    self.forced_redraw = true;
                                    self.scheduler.mark_dirty();
                                    self.request_primary_redraw();
                                }
                            }
                        } else if let Some(&winit_id) = self.logical_to_winit.get(&window_id)
                            && let Some(aux) = self.auxiliary_windows.get_mut(&winit_id)
                        {
                            aux.surface.window.set_visible(visible);
                            if visible {
                                aux.forced_redraw = true;
                                aux.dirty = true;
                                self.request_aux_redraw(winit_id);
                            }
                        }
                    }
                    #[cfg(any(target_os = "android", target_os = "ios"))]
                    let _ = (window_id, visible);
                }
                WindowAction::SetSize { window_id, size } => {
                    #[cfg(not(target_os = "ios"))]
                    {
                        let logical = LogicalSize::new(
                            size.width.max(1.0) as f64,
                            size.height.max(1.0) as f64,
                        );
                        if window_id.is_primary() {
                            if let Some(ref surf) = self.active_surface {
                                let _ = surf.window.request_inner_size(logical);
                            }
                        } else if let Some(&winit_id) = self.logical_to_winit.get(&window_id)
                            && let Some(aux) = self.auxiliary_windows.get(&winit_id)
                        {
                            let _ = aux.surface.window.request_inner_size(logical);
                        }
                    }
                    #[cfg(target_os = "ios")]
                    let _ = (window_id, size);
                }
                WindowAction::SetPosition { window_id, x, y } => {
                    #[cfg(not(any(target_os = "android", target_os = "ios")))]
                    {
                        let pos = LogicalPosition::new(x, y);
                        if window_id.is_primary() {
                            if let Some(ref surf) = self.active_surface {
                                surf.window.set_outer_position(pos);
                            }
                        } else if let Some(&winit_id) = self.logical_to_winit.get(&window_id)
                            && let Some(aux) = self.auxiliary_windows.get(&winit_id)
                        {
                            aux.surface.window.set_outer_position(pos);
                        }
                    }
                    #[cfg(any(target_os = "android", target_os = "ios"))]
                    let _ = (window_id, x, y);
                }
                WindowAction::SetOverlayAnchor {
                    window_id,
                    anchor,
                    margins,
                } => {
                    #[cfg(not(any(target_os = "android", target_os = "ios")))]
                    if window_id.is_primary()
                        && let Some(mon) = self.primary_monitor_logical_size()
                        && let Some(ref surf) = self.active_surface
                    {
                        let x = if anchor.left {
                            margins.left
                        } else if anchor.right {
                            (mon.width.round() as i32 - self.logical_size.width.round() as i32
                                - margins.right)
                                .max(0)
                        } else {
                            margins.left
                        };
                        let y = if anchor.top {
                            margins.top
                        } else if anchor.bottom {
                            (mon.height.round() as i32 - self.logical_size.height.round() as i32
                                - margins.bottom)
                                .max(0)
                        } else {
                            margins.top
                        };
                        surf.window.set_outer_position(LogicalPosition::new(x, y));
                    }
                    #[cfg(any(target_os = "android", target_os = "ios"))]
                    let _ = (window_id, anchor, margins);
                }
                WindowAction::SetInputRegion { window_id, rects } => {
                    #[cfg(not(any(target_os = "android", target_os = "ios")))]
                    {
                        let hittest = !matches!(rects.as_deref(), Some([]));
                        if window_id.is_primary() {
                            if let Some(ref surf) = self.active_surface {
                                let _ = surf.window.set_cursor_hittest(hittest);
                            }
                        } else if let Some(&winit_id) = self.logical_to_winit.get(&window_id)
                            && let Some(aux) = self.auxiliary_windows.get(&winit_id)
                        {
                            let _ = aux.surface.window.set_cursor_hittest(hittest);
                        }
                    }
                    #[cfg(any(target_os = "android", target_os = "ios"))]
                    let _ = (window_id, rects);
                }
                WindowAction::SetOverlayKeyboardMode { .. } => {}
                WindowAction::Exit => {
                    event_loop.exit();
                    return;
                }
            }
        }
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn note_user_interaction(
        &mut self,
        pointer_move: Option<(f32, f32)>,
        event_loop: &ActiveEventLoop,
    ) {
        if !self.focus_guard.is_suppressing() {
            return;
        }
        let os_has_focus = self
            .active_surface
            .as_ref()
            .is_some_and(|s| s.window.has_focus());
        let promote = match pointer_move {
            Some((x, y)) => self.focus_guard.on_pointer_move(x, y, os_has_focus),
            None => self.focus_guard.on_user_interaction(os_has_focus),
        };
        if promote && !self.window_focused {
            self.window_focused = true;
            self.dispatch_primary_event(UiEvent::FocusChanged(true), event_loop);
        }
    }

    fn dispatch_primary_event(&mut self, ev: UiEvent, event_loop: &ActiveEventLoop) {
        #[cfg(feature = "devtools")]
        {
            let outcome = self.devtools.intercept_event(&ev);
            if outcome.request_redraw {
                self.forced_redraw = true;
                self.scheduler.mark_dirty();
                self.request_primary_redraw();
            }
            if outcome.consumed {
                return;
            }
        }
        self.input.push(ev.clone());
        self.touch_held = !self.input.active_touches.is_empty();
        let monitor_size = self.primary_monitor_logical_size();
        let mut ctx = EventCtx::new(
            WindowId::PRIMARY,
            &mut self.input,
            &mut self.focus,
            &mut self.theme,
            &self.wake,
            &mut self.actions,
        )
        .with_monitor_size(monitor_size);
        let dirty = self.app.on_event(ev, &mut ctx);
        let requested = ctx.redraw_requested();
        if dirty || requested {
            self.scheduler.mark_dirty();
            self.request_primary_redraw();
        }
        self.process_window_actions(event_loop);
    }

    fn dispatch_auxiliary_event(
        &mut self,
        winit_id: WinitWindowId,
        ev: UiEvent,
        event_loop: &ActiveEventLoop,
    ) {
        let should_redraw = if let Some(aux) = self.auxiliary_windows.get_mut(&winit_id) {
            aux.input.push(ev.clone());
            let mut ctx = EventCtx::new(
                aux.logical_id,
                &mut aux.input,
                &mut aux.focus,
                &mut self.theme,
                &self.wake,
                &mut self.actions,
            );
            let dirty = self.app.on_event(ev, &mut ctx);
            if dirty || ctx.redraw_requested() {
                aux.dirty = true;
                true
            } else {
                false
            }
        } else {
            false
        };
        if should_redraw {
            self.request_aux_redraw(winit_id);
        }
        self.process_window_actions(event_loop);
    }

    fn flush_perf_ring(&mut self, now: Instant) {
        let (used_pct, text_stats) = if let Some(ref mut gpu_ctx) = self.gpu_ctx {
            (
                gpu_ctx.atlas.usage_pct(),
                TextCacheStats::from_engine_stats(gpu_ctx.text.take_cache_stats()),
            )
        } else {
            (0.0, TextCacheStats::default())
        };
        if let Some(snap) = self.perf.flush_snapshot_at(
            now,
            used_pct,
            text_stats,
            self.logical_size.width,
            self.logical_size.height,
            self.scale_factor,
        ) {
            #[cfg(feature = "devtools")]
            self.devtools.note_telemetry_flush(&snap);
            self.app.on_telemetry_flush(&snap);
        }
    }

    #[cfg(feature = "devtools")]
    fn process_pending_devtools(&mut self, event_loop: &ActiveEventLoop) {
        if !self.initialized || !self.devtools.has_pending_requests() || self.gpu_ctx.is_none() {
            return;
        }
        let mut time_s = self.start_time.elapsed().as_secs_f64();
        let dt = self.scheduler.frame_interval_secs();
        let mut insets = self.current_logical_insets();
        let monitor_size = self.primary_monitor_logical_size();
        let Some(ref mut gpu_ctx) = self.gpu_ctx else {
            return;
        };
        let mut rt = DevtoolsRuntimeView {
            app: &mut self.app,
            renderer: &mut gpu_ctx.renderer,
            atlas: &mut gpu_ctx.atlas,
            text: &mut gpu_ctx.text,
            icons: &mut gpu_ctx.icons,
            theme: &mut self.theme,
            draw_list: &mut self.draw_list,
            input: &mut self.input,
            focus: &mut self.focus,
            a11y: &mut self.a11y,
            anim: &mut self.anim,
            wake_proxy: &self.wake,
            actions: &mut self.actions,
            viewport: &mut self.logical_size,
            scale_factor: &mut self.scale_factor,
            insets: &mut insets,
            focused: self.window_focused,
            system_color_scheme: self.system_color_scheme,
            reduced_motion: self.reduced_motion,
            time_s: &mut time_s,
            dt,
            monitor_size,
            last_cursor: &mut self.last_cursor,
        };
        let mutated = self.devtools.process_pending(&mut rt);
        if mutated {
            self.forced_redraw = true;
            self.scheduler.mark_dirty();
            self.request_primary_redraw();
        }
        self.process_window_actions(event_loop);
    }

    fn draw_primary_frame(&mut self, event_loop: &ActiveEventLoop) {
        self.redraw_pending = false;
        #[cfg(target_os = "ios")]
        {
            self.ios_needs_draw = false;
            self.ios_first_frame_drawn = true;
        }

        let now = Instant::now();
        let deadline_due = self.next_redraw_deadline.is_some_and(|dl| now >= dl);
        let must_render = should_render_frame(
            self.cfg.dirty_frame_skip,
            self.scheduler.dirty,
            self.animating,
            self.scheduler.continuous_fx,
            self.forced_redraw || !self.first_frame_rendered,
            self.pending_resize.is_some(),
            deadline_due,
        );
        if !must_render {
            let _ = self.input.drain();
            return;
        }
        self.forced_redraw = false;

        let resize_err: Option<String> = {
            let (Some(gpu_ctx), Some(surf)) =
                (self.gpu_ctx.as_mut(), self.active_surface.as_mut())
            else {
                return;
            };
            if let Some((pw, ph)) = self.pending_resize.take()
                && pw > 0
                && ph > 0
                && (pw != surf.config.width || ph != surf.config.height)
            {
                surf.config.width = pw;
                surf.config.height = ph;
                self.perf.record_resize_configure();
                configure_surface_checked(&gpu_ctx.device, &surf.surface, &surf.config).err()
            } else {
                None
            }
        };
        if let Some(detail) = resize_err {
            let decision = self.surface_errors.on_reconfigure_failed(now);
            let ev = GpuErrorEvent {
                event: "surface_error",
                is_error: true,
                error_class: "resize_configure_error",
                detail,
                consecutive_errors: decision.consecutive_errors,
                action: decision.action.as_str(),
            };
            #[cfg(feature = "devtools")]
            self.devtools.note_gpu_error(&ev);
            self.app.on_gpu_error(&ev);
            if decision.action == RecoveryAction::ReinitGpu {
                self.recover_gpu_on_current_window(
                    "resize_configure_error",
                    decision.consecutive_errors,
                );
            }
            return;
        }

        let t_acq = Instant::now();
        let acquire_res = {
            let Some(surf) = self.active_surface.as_mut() else {
                return;
            };
            surf.surface.get_current_texture()
        };
        let frame = match acquire_res {
            Ok(f) => {
                self.surface_errors.record_success();
                f
            }
            Err(err) => {
                let kind = SurfaceErrorKind::from_wgpu(&err);
                self.perf.record_surface_error(kind);
                let err_now = Instant::now();
                let decision = self.surface_errors.on_error(kind, err_now);
                if decision.emit_telemetry {
                    let ev = GpuErrorEvent {
                        event: "surface_error",
                        is_error: decision.is_error,
                        error_class: kind.error_class(),
                        detail: err.to_string(),
                        consecutive_errors: decision.consecutive_errors,
                        action: decision.action.as_str(),
                    };
                    #[cfg(feature = "devtools")]
                    self.devtools.note_gpu_error(&ev);
                    self.app.on_gpu_error(&ev);
                }
                match decision.action {
                    RecoveryAction::RetryNextFrame => {
                        self.forced_redraw = true;
                        self.request_primary_redraw();
                    }
                    RecoveryAction::ReconfigureSurface => {
                        let reconfig_err = if let (Some(gpu_ctx), Some(surf)) =
                            (self.gpu_ctx.as_mut(), self.active_surface.as_mut())
                        {
                            let phys = Self::window_phys_size(&surf.window);
                            if phys.width > 0 && phys.height > 0 {
                                surf.config.width = phys.width;
                                surf.config.height = phys.height;
                                self.logical_size = Size::new(
                                    (phys.width as f32 / self.scale_factor).max(1.0),
                                    (phys.height as f32 / self.scale_factor).max(1.0),
                                );
                            }
                            if kind == SurfaceErrorKind::Outdated {
                                self.perf.record_resize_configure();
                            }
                            configure_surface_checked(&gpu_ctx.device, &surf.surface, &surf.config)
                                .err()
                        } else {
                            None
                        };
                        if let Some(cfg_detail) = reconfig_err {
                            let esc = self.surface_errors.on_reconfigure_failed(err_now);
                            self.app.on_gpu_error(&GpuErrorEvent {
                                event: "surface_error",
                                is_error: true,
                                error_class: "reconfigure_error",
                                detail: cfg_detail,
                                consecutive_errors: esc.consecutive_errors,
                                action: esc.action.as_str(),
                            });
                            if esc.action == RecoveryAction::ReinitGpu {
                                self.recover_gpu_on_current_window(
                                    "reconfigure_error",
                                    esc.consecutive_errors,
                                );
                            }
                        } else {
                            if kind != SurfaceErrorKind::Outdated
                                && let Some(ref mut gpu_ctx) = self.gpu_ctx
                            {
                                gpu_ctx.atlas.mark_all_used_dirty();
                            }
                            self.forced_redraw = true;
                            self.request_primary_redraw();
                        }
                    }
                    RecoveryAction::ReinitGpu => {
                        self.recover_gpu_on_current_window(
                            kind.error_class(),
                            decision.consecutive_errors,
                        );
                    }
                    RecoveryAction::CircuitOpenWait => {}
                }
                return;
            }
        };

        let acquire_ms = t_acq.elapsed().as_secs_f32() * 1000.0;
        let insets = self.current_logical_insets();
        let monitor_size = self.primary_monitor_logical_size();
        let (Some(gpu_ctx), Some(surf)) = (self.gpu_ctx.as_mut(), self.active_surface.as_mut())
        else {
            return;
        };

        let view = frame.texture.create_view(&Default::default());
        let dt = self.scheduler.begin_frame();
        let time_s = self.start_time.elapsed().as_secs_f64();
        let time_f32 = time_s as f32;
        let anim_bank_active = self.anim.step_all(dt, self.reduced_motion);

        self.a11y.clear();
        self.focus.begin_frame();

        if gpu_ctx.atlas.needs_compaction() {
            gpu_ctx.atlas.clear();
            self.app.on_atlas_reset(&mut gpu_ctx.atlas);
        }

        self.draw_list.reset(
            self.logical_size.width,
            self.logical_size.height,
            self.scale_factor,
        );
        self.draw_list.set_time(time_f32);

        let t_cpu = Instant::now();
        #[cfg(feature = "devtools")]
        let capture_text = self.devtools.needs_live_text_capture();
        #[cfg(feature = "devtools")]
        if capture_text {
            gpu_ctx.text.set_capture_enabled(true);
            gpu_ctx.text.clear_captured_spans();
        }
        #[cfg(feature = "devtools")]
        let (frame_out, frame_logs): (FrameOutput, Vec<(String, String)>) = {
            let mut ctx = FrameCtx::new(
                WindowId::PRIMARY,
                self.logical_size,
                self.scale_factor,
                insets,
                time_s,
                dt,
                self.window_focused,
                self.system_color_scheme,
                self.reduced_motion,
                &mut self.draw_list,
                &mut gpu_ctx.atlas,
                &mut gpu_ctx.text,
                &mut gpu_ctx.icons,
                &mut self.theme,
                &self.input,
                &mut self.focus,
                &mut self.a11y,
                &mut self.anim,
                &self.wake,
                &mut self.actions,
            )
            .with_monitor_size(monitor_size);
            self.app.render(&mut ctx);
            if ctx.atlas.overflowed {
                ctx.atlas.clear();
                self.app.on_atlas_reset(ctx.atlas);
                ctx.draw.reset(
                    self.logical_size.width,
                    self.logical_size.height,
                    self.scale_factor,
                );
                ctx.draw.set_time(time_f32);
                self.app.render(&mut ctx);
            }
            let logs = ctx.take_devtools_logs();
            (ctx.output(), logs)
        };
        #[cfg(not(feature = "devtools"))]
        let frame_out: FrameOutput = {
            let mut ctx = FrameCtx::new(
                WindowId::PRIMARY,
                self.logical_size,
                self.scale_factor,
                insets,
                time_s,
                dt,
                self.window_focused,
                self.system_color_scheme,
                self.reduced_motion,
                &mut self.draw_list,
                &mut gpu_ctx.atlas,
                &mut gpu_ctx.text,
                &mut gpu_ctx.icons,
                &mut self.theme,
                &self.input,
                &mut self.focus,
                &mut self.a11y,
                &mut self.anim,
                &self.wake,
                &mut self.actions,
            )
            .with_monitor_size(monitor_size);
            self.app.render(&mut ctx);
            if ctx.atlas.overflowed {
                ctx.atlas.clear();
                self.app.on_atlas_reset(ctx.atlas);
                ctx.draw.reset(
                    self.logical_size.width,
                    self.logical_size.height,
                    self.scale_factor,
                );
                ctx.draw.set_time(time_f32);
                self.app.render(&mut ctx);
            }
            ctx.output()
        };
        #[cfg(feature = "devtools")]
        {
            let captured = if capture_text {
                let spans = gpu_ctx.text.take_captured_spans();
                gpu_ctx.text.set_capture_enabled(false);
                Some(spans)
            } else {
                None
            };
            self.devtools.push_console_logs(frame_logs);
            self.devtools
                .note_frame_rendered(&self.a11y, captured, frame_out.clear_color);
            if self.devtools.has_visual_overlay() {
                self.devtools.draw_overlay(
                    &mut self.draw_list,
                    &mut gpu_ctx.text,
                    &mut gpu_ctx.atlas,
                    &self.theme,
                    self.logical_size,
                    self.input.pointer_pos(),
                );
            }
        }
        let cpu_ms = t_cpu.elapsed().as_secs_f32() * 1000.0;

        if frame_out.cursor != self.last_cursor {
            self.last_cursor = frame_out.cursor;
            surf.window.set_cursor(map_cursor(frame_out.cursor));
        }

        let t_gpu = Instant::now();
        let batch_stats = gpu_ctx.renderer.render_to_view(
            &view,
            surf.config.width,
            surf.config.height,
            frame_out.clear_color,
            time_f32,
            &mut gpu_ctx.atlas,
            &self.draw_list,
        );
        surf.window.pre_present_notify();
        frame.present();
        let gpu_ms = t_gpu.elapsed().as_secs_f32() * 1000.0;

        #[cfg(target_os = "android")]
        {
            let seq = ANDROID_RESUME_SEQ.load(Ordering::Acquire);
            if self.android_frame_ack_needed || seq > self.last_ack_frame_seq {
                self.android_frame_ack_needed = false;
                self.last_ack_frame_seq = seq;
                notify_android_resume_progress(2, seq);
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if self.focus_guard.on_first_frame_presented()
            && surf.window.is_minimized() != Some(true)
        {
            surf.window.set_minimized(true);
        }

        let post_now = Instant::now();
        self.perf.record_at(
            FrameSample::new(
                cpu_ms,
                gpu_ms,
                acquire_ms,
                batch_stats.total_ops as u32,
                batch_stats.draw_runs as u32,
            ),
            post_now,
        );
        if self.perf.should_flush(post_now) {
            self.flush_perf_ring(post_now);
        }

        self.first_frame_rendered = true;
        self.redraw_schedule.mark_drawn(post_now);
        self.animating = anim_bank_active || frame_out.animating;
        self.scheduler.continuous_fx = frame_out.continuous_fx;
        self.next_redraw_deadline = frame_out.next_redraw_deadline;
        if frame_out.redraw_requested {
            self.scheduler.mark_dirty();
        }
        let _ = self.input.drain();

        self.process_window_actions(event_loop);

        #[cfg(not(target_os = "ios"))]
        if (self.scheduler.dirty || self.animating) && self.window_focused && !self.using_mailbox {
            self.request_primary_redraw();
        }
    }

    fn draw_auxiliary_frame(&mut self, winit_id: WinitWindowId, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let Some(ref mut gpu_ctx) = self.gpu_ctx else {
            return;
        };
        let Some(aux) = self.auxiliary_windows.get_mut(&winit_id) else {
            return;
        };
        aux.redraw_pending = false;
        let deadline_due = aux.next_redraw_deadline.is_some_and(|dl| now >= dl);
        let must_render = should_render_frame(
            self.cfg.dirty_frame_skip,
            aux.dirty,
            aux.animating,
            aux.continuous_fx,
            aux.forced_redraw || !aux.first_frame_rendered,
            aux.pending_resize.is_some(),
            deadline_due,
        );
        if !must_render {
            let _ = aux.input.drain();
            return;
        }
        aux.dirty = false;
        aux.forced_redraw = false;

        if let Some((pw, ph)) = aux.pending_resize.take()
            && pw > 0
            && ph > 0
            && (pw != aux.surface.config.width || ph != aux.surface.config.height)
        {
            aux.surface.config.width = pw;
            aux.surface.config.height = ph;
            if let Err(e) = configure_surface_checked(
                &gpu_ctx.device,
                &aux.surface.surface,
                &aux.surface.config,
            ) {
                eprintln!(
                    "[vellum-app] auxiliary resize configure failed ({}): {e}",
                    aux.logical_id
                );
                return;
            }
        }

        let frame = match aux.surface.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                let phys = Self::window_phys_size(&aux.surface.window);
                if phys.width > 0 && phys.height > 0 {
                    aux.surface.config.width = phys.width;
                    aux.surface.config.height = phys.height;
                    aux.logical_size = Size::new(
                        (phys.width as f32 / aux.scale_factor).max(1.0),
                        (phys.height as f32 / aux.scale_factor).max(1.0),
                    );
                }
                if configure_surface_checked(
                    &gpu_ctx.device,
                    &aux.surface.surface,
                    &aux.surface.config,
                )
                .is_ok()
                {
                    aux.forced_redraw = true;
                    aux.redraw_pending = true;
                    aux.surface.window.request_redraw();
                }
                return;
            }
            Err(_) => return,
        };

        let view = frame.texture.create_view(&Default::default());
        let dt = self.scheduler.frame_interval_secs();
        let time_s = self.start_time.elapsed().as_secs_f64();
        let time_f32 = time_s as f32;

        aux.a11y.clear();
        aux.focus.begin_frame();
        aux.draw_list.reset(
            aux.logical_size.width,
            aux.logical_size.height,
            aux.scale_factor,
        );
        aux.draw_list.set_time(time_f32);

        let frame_out = {
            let mut ctx = FrameCtx::new(
                aux.logical_id,
                aux.logical_size,
                aux.scale_factor,
                Edges::ZERO,
                time_s,
                dt,
                aux.focused,
                self.system_color_scheme,
                self.reduced_motion,
                &mut aux.draw_list,
                &mut gpu_ctx.atlas,
                &mut gpu_ctx.text,
                &mut gpu_ctx.icons,
                &mut self.theme,
                &aux.input,
                &mut aux.focus,
                &mut aux.a11y,
                &mut self.anim,
                &self.wake,
                &mut self.actions,
            );
            self.app.render_auxiliary_window(aux.logical_id, &mut ctx);
            if ctx.atlas.overflowed {
                ctx.atlas.clear();
                self.app.on_atlas_reset(ctx.atlas);
                ctx.draw.reset(
                    aux.logical_size.width,
                    aux.logical_size.height,
                    aux.scale_factor,
                );
                ctx.draw.set_time(time_f32);
                self.app.render_auxiliary_window(aux.logical_id, &mut ctx);
            }
            ctx.output()
        };

        if frame_out.cursor != aux.last_cursor {
            aux.last_cursor = frame_out.cursor;
            aux.surface
                .window
                .set_cursor(map_cursor(frame_out.cursor));
        }

        gpu_ctx.renderer.render_to_view(
            &view,
            aux.surface.config.width,
            aux.surface.config.height,
            frame_out.clear_color,
            time_f32,
            &mut gpu_ctx.atlas,
            &aux.draw_list,
        );
        aux.surface.window.pre_present_notify();
        frame.present();

        aux.first_frame_rendered = true;
        aux.last_drawn_at = Instant::now();
        aux.animating = frame_out.animating;
        aux.continuous_fx = frame_out.continuous_fx;
        aux.next_redraw_deadline = frame_out.next_redraw_deadline;
        if frame_out.redraw_requested {
            aux.dirty = true;
        }
        let _ = aux.input.drain();

        if (aux.dirty || aux.animating) && !aux.occluded && !self.using_mailbox {
            aux.redraw_pending = true;
            aux.surface.window.request_redraw();
        }
        self.process_window_actions(event_loop);
    }

    fn handle_auxiliary_window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        winit_id: WinitWindowId,
        event: WindowEvent,
    ) {
        let Some(logical_id) = self.auxiliary_windows.get(&winit_id).map(|a| a.logical_id) else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                if self.app.on_close_requested(logical_id) {
                    self.logical_to_winit.remove(&logical_id);
                    self.auxiliary_windows.remove(&winit_id);
                    self.app.on_window_closed(logical_id);
                    self.forced_redraw = true;
                    self.scheduler.mark_dirty();
                    self.request_primary_redraw();
                    self.process_window_actions(event_loop);
                }
            }
            WindowEvent::Destroyed => {
                if self.auxiliary_windows.remove(&winit_id).is_some() {
                    self.logical_to_winit.remove(&logical_id);
                    self.app.on_window_closed(logical_id);
                    self.forced_redraw = true;
                    self.scheduler.mark_dirty();
                    self.request_primary_redraw();
                    self.process_window_actions(event_loop);
                }
            }
            WindowEvent::RedrawRequested => {
                self.draw_auxiliary_frame(winit_id, event_loop);
            }
            WindowEvent::Resized(phys) => {
                if phys.width > 0
                    && phys.height > 0
                    && let Some(aux) = self.auxiliary_windows.get_mut(&winit_id)
                {
                    aux.pending_resize = Some((phys.width, phys.height));
                    aux.logical_size = Size::new(
                        (phys.width as f32 / aux.scale_factor).max(1.0),
                        (phys.height as f32 / aux.scale_factor).max(1.0),
                    );
                    aux.forced_redraw = true;
                    let ev = UiEvent::Resized {
                        width: aux.logical_size.width,
                        height: aux.logical_size.height,
                        scale_factor: aux.scale_factor,
                    };
                    self.dispatch_auxiliary_event(winit_id, ev, event_loop);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(aux) = self.auxiliary_windows.get_mut(&winit_id) {
                    aux.scale_factor = (scale_factor as f32).max(0.5);
                    let phys = Self::window_phys_size(&aux.surface.window);
                    if phys.width > 0 && phys.height > 0 {
                        aux.pending_resize = Some((phys.width, phys.height));
                        aux.logical_size = Size::new(
                            (phys.width as f32 / aux.scale_factor).max(1.0),
                            (phys.height as f32 / aux.scale_factor).max(1.0),
                        );
                    }
                    aux.forced_redraw = true;
                    aux.dirty = true;
                }
                self.request_aux_redraw(winit_id);
            }
            WindowEvent::Occluded(occluded) => {
                if let Some(aux) = self.auxiliary_windows.get_mut(&winit_id) {
                    aux.occluded = occluded;
                    if !occluded {
                        aux.forced_redraw = true;
                        aux.dirty = true;
                    }
                }
                if !occluded {
                    self.request_aux_redraw(winit_id);
                }
            }
            WindowEvent::Focused(f) => {
                if let Some(aux) = self.auxiliary_windows.get_mut(&winit_id) {
                    aux.focused = f;
                }
                self.dispatch_auxiliary_event(winit_id, UiEvent::FocusChanged(f), event_loop);
            }
            WindowEvent::ThemeChanged(t) => {
                let scheme = map_theme(t);
                self.system_color_scheme = scheme;
                self.app.on_theme_changed(scheme);
                self.dispatch_auxiliary_event(winit_id, UiEvent::ThemeChanged(scheme), event_loop);
            }
            other => {
                let ctx = if let Some(aux) = self.auxiliary_windows.get_mut(&winit_id) {
                    if let WindowEvent::ModifiersChanged(ref m) = other {
                        aux.input.mods = map_modifiers(m.state());
                    }
                    WindowEventTranslationCtx {
                        scale_factor: aux.scale_factor,
                        pointer_x: aux.input.pointer_x,
                        pointer_y: aux.input.pointer_y,
                        mods: aux.input.mods,
                    }
                } else {
                    return;
                };
                if let Some(ui_ev) = translate_window_event(&other, &ctx) {
                    self.dispatch_auxiliary_event(winit_id, ui_ev, event_loop);
                }
            }
        }
    }
}

impl<A: VellumApp> ApplicationHandler<AppUserEvent> for Runner<A> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.install_platform_wake_callbacks();

        if self.active_surface.is_none() {
            self.init_surface(event_loop);
            if self.initialized && self.fatal_error.is_none() {
                self.dispatch_primary_event(UiEvent::FocusChanged(self.window_focused), event_loop);
            }
            return;
        }

        let t_resume = Instant::now();
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            self.window_focused = true;
        }
        #[cfg(target_os = "ios")]
        {
            if let Some(ref surf) = self.active_surface {
                let phys = Self::window_phys_size(&surf.window);
                if phys.width > 0
                    && phys.height > 0
                    && (phys.width != surf.config.width || phys.height != surf.config.height)
                {
                    self.pending_resize = Some((phys.width, phys.height));
                    self.logical_size = Size::new(
                        (phys.width as f32 / self.scale_factor).max(1.0),
                        (phys.height as f32 / self.scale_factor).max(1.0),
                    );
                }
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let os_has_focus = self
                .active_surface
                .as_ref()
                .is_some_and(|s| s.window.has_focus());
            self.window_focused =
                initial_desktop_focus(self.focus_guard.is_suppressing(), os_has_focus);
        }

        if let Some(ref surf) = self.active_surface {
            let win = surf.window.clone();
            self.update_display_refresh_rate(&win);
        }

        let atlas_rows_uploaded = if let Some(ref mut gpu_ctx) = self.gpu_ctx {
            gpu_ctx.atlas.mark_all_used_dirty();
            gpu_ctx.atlas.used_height()
        } else {
            0
        };

        self.app.on_resume_telemetry(&ResumeTelemetryInfo {
            reused_gpu: self.gpu_ctx.is_some(),
            resume_ms: t_resume.elapsed().as_secs_f64() * 1000.0,
            atlas_rows_uploaded,
            viewport_w: self.logical_size.width,
            viewport_h: self.logical_size.height,
            scale_factor: self.scale_factor,
        });

        #[cfg(target_os = "android")]
        {
            ANDROID_SURFACE_VALID.store(true, Ordering::Release);
            let seq = ANDROID_RESUME_SEQ.load(Ordering::Acquire);
            self.last_ack_resumed_seq = seq;
            self.android_frame_ack_needed = true;
            notify_android_resume_progress(1, seq);
        }

        if self.initialized {
            self.dispatch_primary_event(UiEvent::FocusChanged(self.window_focused), event_loop);
        }
        self.forced_redraw = true;
        self.scheduler.mark_dirty();
        self.request_primary_redraw();
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.flush_perf_ring(Instant::now());
        self.window_focused = false;
        self.redraw_pending = false;
        #[cfg(target_os = "ios")]
        {
            self.ios_needs_draw = false;
        }
        if self.initialized {
            self.dispatch_primary_event(UiEvent::FocusChanged(false), event_loop);
        }
        #[cfg(target_os = "android")]
        {
            ANDROID_SURFACE_VALID.store(false, Ordering::Release);
        }
        // On non-iOS (Android/desktop), drop only the active & auxiliary surfaces while keeping
        // `gpu_ctx` warm in RAM. On iOS, NEVER drop `active_surface`: system alerts fire
        // `Suspended` while `UIWindow`/`CAMetalLayer` stay valid, and dropping would stack UIWindows.
        #[cfg(not(target_os = "ios"))]
        {
            self.active_surface = None;
            self.auxiliary_windows.clear();
            self.logical_to_winit.clear();
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: AppUserEvent) {
        #[cfg(target_os = "android")]
        if ANDROID_EXIT_REQUESTED.load(Ordering::Acquire) {
            self.run_background_update(event_loop);
            self.window_focused = false;
            self.redraw_pending = false;
            self.active_surface = None;
            self.auxiliary_windows.clear();
            self.logical_to_winit.clear();
            event_loop.exit();
            return;
        }

        match event {
            AppUserEvent::PlatformColorSchemeChanged(scheme) => {
                self.handle_system_theme_changed(scheme, event_loop);
            }
            AppUserEvent::AndroidInsetsChanged => {
                self.forced_redraw = true;
                self.scheduler.mark_dirty();
            }
            AppUserEvent::Wake | AppUserEvent::Custom(_) => {}
        }

        #[cfg(feature = "devtools")]
        self.process_pending_devtools(event_loop);

        #[cfg(target_os = "android")]
        {
            self.drain_android_platform_events(event_loop);
            let seq = ANDROID_RESUME_SEQ.load(Ordering::Acquire);
            let activity_fg = ANDROID_ACTIVITY_FOREGROUND.load(Ordering::Acquire);
            let surface_valid = ANDROID_SURFACE_VALID.load(Ordering::Acquire);
            let decision = decide_android_user_event(
                self.initialized,
                self.active_surface.is_some(),
                self.window_focused,
                activity_fg,
                surface_valid,
                seq,
                self.last_ack_resumed_seq,
                self.last_ack_frame_seq,
            );
            if decision.arm_frame_ack {
                self.android_frame_ack_needed = true;
            }
            if decision.ack_resumed_on_existing_surface {
                let was_focused = self.window_focused;
                self.last_ack_resumed_seq = seq;
                self.window_focused = true;
                notify_android_resume_progress(1, seq);
                if self.initialized && !was_focused {
                    self.dispatch_primary_event(UiEvent::FocusChanged(true), event_loop);
                }
            }
            if decision.run_background_update {
                self.run_background_update(event_loop);
            }
            if decision.request_redraw {
                self.scheduler.mark_dirty();
                self.request_primary_redraw();
            }
        }

        #[cfg(target_os = "ios")]
        {
            self.drain_ios_platform_events(event_loop);
        }

        #[cfg(not(target_os = "android"))]
        {
            let wake_aux_ids: Vec<WinitWindowId> = self
                .auxiliary_windows
                .iter_mut()
                .filter_map(|(&wid, aux)| {
                    if !aux.occluded {
                        aux.dirty = true;
                        Some(wid)
                    } else {
                        None
                    }
                })
                .collect();
            for wid in wake_aux_ids {
                self.request_aux_redraw(wid);
            }

            let any_aux_focused = self.auxiliary_windows.values().any(|a| a.focused);
            if (!self.window_focused && !any_aux_focused) || self.active_surface.is_none() {
                self.run_background_update(event_loop);
            } else if self.window_focused {
                self.scheduler.mark_dirty();
                self.request_primary_redraw();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WinitWindowId,
        event: WindowEvent,
    ) {
        if self.auxiliary_windows.contains_key(&window_id) {
            self.handle_auxiliary_window_event(event_loop, window_id, event);
            return;
        }

        // Ignore events for stale windows if active_surface doesn't match.
        if let Some(ref surf) = self.active_surface
            && surf.window.id() != window_id
        {
            return;
        }

        match event {
            WindowEvent::CloseRequested => {
                if self.app.on_close_requested(WindowId::PRIMARY) {
                    event_loop.exit();
                }
            }
            WindowEvent::Moved(_) => {
                if let Some(ref surf) = self.active_surface {
                    let win = surf.window.clone();
                    self.update_display_refresh_rate(&win);
                }
            }
            WindowEvent::Resized(phys) => {
                if phys.width > 0 && phys.height > 0 {
                    self.pending_resize = Some((phys.width, phys.height));
                    self.logical_size = Size::new(
                        (phys.width as f32 / self.scale_factor).max(1.0),
                        (phys.height as f32 / self.scale_factor).max(1.0),
                    );
                    self.forced_redraw = true;
                    let ev = UiEvent::Resized {
                        width: self.logical_size.width,
                        height: self.logical_size.height,
                        scale_factor: self.scale_factor,
                    };
                    self.dispatch_primary_event(ev, event_loop);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = (scale_factor as f32).max(0.5);
                if let Some(ref surf) = self.active_surface {
                    let win = surf.window.clone();
                    let phys = Self::window_phys_size(&win);
                    if phys.width > 0 && phys.height > 0 {
                        self.pending_resize = Some((phys.width, phys.height));
                        self.logical_size = Size::new(
                            (phys.width as f32 / self.scale_factor).max(1.0),
                            (phys.height as f32 / self.scale_factor).max(1.0),
                        );
                    }
                    self.update_display_refresh_rate(&win);
                }
                self.forced_redraw = true;
                self.scheduler.mark_dirty();
                self.request_primary_redraw();
            }
            WindowEvent::Occluded(occluded) => {
                if !occluded {
                    self.forced_redraw = true;
                    self.scheduler.mark_dirty();
                    self.request_primary_redraw();
                }
            }
            WindowEvent::Focused(f) => {
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                {
                    if let Some(effective) = self.focus_guard.on_window_focused(f, Instant::now()) {
                        self.window_focused = effective;
                        self.dispatch_primary_event(UiEvent::FocusChanged(effective), event_loop);
                    } else {
                        self.window_focused = false;
                        if let Some(ref surf) = self.active_surface
                            && surf.window.is_minimized() != Some(true)
                        {
                            surf.window.set_minimized(true);
                        }
                    }
                }
                #[cfg(any(target_os = "android", target_os = "ios"))]
                {
                    #[cfg(target_os = "android")]
                    if !should_accept_android_focus_event(
                        f,
                        self.active_surface.is_some(),
                        ANDROID_ACTIVITY_FOREGROUND.load(Ordering::Acquire),
                        ANDROID_SURFACE_VALID.load(Ordering::Acquire),
                    ) {
                        return;
                    }
                    self.window_focused = f;
                    self.dispatch_primary_event(UiEvent::FocusChanged(f), event_loop);
                    if f {
                        self.forced_redraw = true;
                        self.scheduler.mark_dirty();
                        self.request_primary_redraw();
                    }
                }
            }
            WindowEvent::ThemeChanged(winit_theme) => {
                let scheme = map_theme(winit_theme);
                self.handle_system_theme_changed(scheme, event_loop);
            }
            WindowEvent::RedrawRequested => {
                #[cfg(target_os = "ios")]
                {
                    if self.ios_needs_draw
                        || self.pending_resize.is_some()
                        || !self.ios_first_frame_drawn
                    {
                        self.draw_primary_frame(event_loop);
                    }
                }
                #[cfg(not(target_os = "ios"))]
                {
                    self.draw_primary_frame(event_loop);
                }
            }
            other => {
                // Handle pre-dispatch desktop focus guard & mobile touch tracking.
                match &other {
                    WindowEvent::ModifiersChanged(m) => {
                        self.input.mods = map_modifiers(m.state());
                    }
                    WindowEvent::CursorMoved { position, .. } => {
                        #[cfg(not(any(target_os = "android", target_os = "ios")))]
                        {
                            let x = position.x as f32 / self.scale_factor;
                            let y = position.y as f32 / self.scale_factor;
                            self.note_user_interaction(Some((x, y)), event_loop);
                        }
                        #[cfg(any(target_os = "android", target_os = "ios"))]
                        let _ = position;
                    }
                    WindowEvent::MouseInput {
                        state: ElementState::Pressed,
                        ..
                    }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::Ime(Ime::Commit(_)) => {
                        #[cfg(not(any(target_os = "android", target_os = "ios")))]
                        self.note_user_interaction(None, event_loop);
                    }
                    WindowEvent::KeyboardInput { event: key_ev, .. }
                        if key_ev.state == ElementState::Pressed =>
                    {
                        #[cfg(not(any(target_os = "android", target_os = "ios")))]
                        self.note_user_interaction(None, event_loop);
                    }
                    WindowEvent::Touch(touch) if touch.phase == TouchPhase::Started => {
                        #[cfg(not(any(target_os = "android", target_os = "ios")))]
                        self.note_user_interaction(None, event_loop);
                    }
                    _ => {}
                }

                let tctx = WindowEventTranslationCtx {
                    scale_factor: self.scale_factor,
                    pointer_x: self.input.pointer_x,
                    pointer_y: self.input.pointer_y,
                    mods: self.input.mods,
                };
                if let Some(ui_ev) = translate_window_event(&other, &tctx) {
                    self.dispatch_primary_event(ui_ev, event_loop);
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(feature = "devtools")]
        self.process_pending_devtools(event_loop);
        self.process_window_actions(event_loop);

        let now = Instant::now();
        let fx_interval = RedrawSchedule::continuous_fx_interval(self.cfg.continuous_fx_hz);
        let mut earliest_aux_deadline: Option<Instant> = None;
        let mut consider_aux = |dl: Instant| {
            earliest_aux_deadline = Some(match earliest_aux_deadline {
                Some(cur) => cur.min(dl),
                None => dl,
            });
        };

        // Request redraws for any visible auxiliary windows that need updates and collect future deadlines.
        let mut aux_ids = Vec::new();
        for (&wid, aux) in &self.auxiliary_windows {
            if aux.occluded {
                continue;
            }
            let due = aux.next_redraw_deadline.is_some_and(|dl| now >= dl);
            let fx_due = aux.continuous_fx
                && now.saturating_duration_since(aux.last_drawn_at) >= fx_interval;
            let needs_now = aux.dirty
                || aux.animating
                || aux.forced_redraw
                || aux.pending_resize.is_some()
                || due
                || fx_due;
            if needs_now && !aux.redraw_pending {
                aux_ids.push(wid);
            } else if !needs_now {
                if let Some(dl) = aux.next_redraw_deadline {
                    consider_aux(dl);
                }
                if aux.continuous_fx {
                    consider_aux(aux.last_drawn_at + fx_interval);
                }
            }
        }
        for wid in aux_ids {
            self.request_aux_redraw(wid);
        }

        #[cfg(target_os = "ios")]
        {
            let _ = earliest_aux_deadline;
            self.drain_ios_platform_events(event_loop);
            let now = Instant::now();
            if self.redraw_schedule.ios_should_draw_now(
                now,
                self.window_focused,
                self.active_surface.is_some(),
                self.ios_needs_draw,
                self.pending_resize.is_some(),
                self.scheduler.dirty,
                self.animating,
                self.min_frame_interval,
                self.scheduler.continuous_fx,
                self.cfg.continuous_fx_hz,
                self.next_redraw_deadline,
                self.touch_held,
            ) {
                self.draw_primary_frame(event_loop);
            }
            let post_now = Instant::now();
            let cf = self.redraw_schedule.ios_next_control_flow(
                post_now,
                self.window_focused,
                self.active_surface.is_some(),
                self.ios_needs_draw,
                self.pending_resize.is_some(),
                self.scheduler.dirty,
                self.animating,
                self.min_frame_interval,
                self.scheduler.continuous_fx,
                self.cfg.continuous_fx_hz,
                self.next_redraw_deadline,
                self.touch_held,
            );
            event_loop.set_control_flow(cf);
        }

        #[cfg(not(target_os = "ios"))]
        {
            let decision = self.redraw_schedule.plan_wait(
                now,
                self.window_focused,
                self.active_surface.is_some(),
                self.pending_resize.is_some(),
                self.animating || self.scheduler.dirty || self.forced_redraw,
                self.using_mailbox,
                self.min_frame_interval,
                self.scheduler.continuous_fx,
                self.cfg.continuous_fx_hz,
                self.next_redraw_deadline,
                self.touch_held,
            );
            match decision {
                RedrawDecision::RedrawNow => {
                    self.request_primary_redraw();
                    event_loop.set_control_flow(ControlFlow::Wait);
                }
                RedrawDecision::WaitUntil(next) => {
                    let combined = match earliest_aux_deadline {
                        Some(aux_dl) => next.min(aux_dl),
                        None => next,
                    };
                    event_loop.set_control_flow(ControlFlow::WaitUntil(combined));
                }
                RedrawDecision::Wait => match earliest_aux_deadline {
                    Some(aux_dl) => event_loop.set_control_flow(ControlFlow::WaitUntil(aux_dl)),
                    None => event_loop.set_control_flow(ControlFlow::Wait),
                },
            }
        }
    }
}

impl<A: VellumApp> Drop for Runner<A> {
    fn drop(&mut self) {
        if self.insets_hook_installed {
            vellum_platform::set_insets_wake_callback(None);
            #[cfg(target_os = "android")]
            vellum_platform::android::set_wake_callback(None);
            #[cfg(target_os = "ios")]
            vellum_platform::ios::set_wake_callback(None);
        }
    }
}

// ---------------------------------------------------------------------------
// Public Entrypoints
// ---------------------------------------------------------------------------

/// Runs a [`VellumApp`] as a floating desktop overlay.
///
/// On Linux Wayland compositors advertising `zwlr_layer_shell_v1` (KWin, Hyprland, Sway,
/// wlroots, COSMIC, etc.), launches a native pure-Rust Wayland layer-shell surface with
/// `wgpu` rendering, partial `wl_region` click-through input masks, zero keyboard focus
/// stealing, and warm GPU reuse across hide/show. Falls back cleanly to an undecorated
/// transparent desktop window when layer-shell is unavailable or on non-Wayland platforms.
pub fn run_overlay<A: VellumApp + 'static>(
    config: AppConfig,
    overlay: OverlaySurfaceConfig,
    app: A,
) -> Result<(), AppError> {
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        match crate::wayland_overlay::run_wayland_overlay(config.clone(), overlay.clone(), app) {
            Ok(()) => return Ok(()),
            Err(crate::wayland_overlay::WaylandOverlayFallback::Unavailable { app, reason }) => {
                eprintln!(
                    "[vellum-app] Wayland layer-shell unavailable ({reason}); falling back to desktop window"
                );
                let fallback_cfg = config
                    .with_decorations(false)
                    .with_transparent(true);
                return run_desktop(fallback_cfg, app);
            }
            Err(crate::wayland_overlay::WaylandOverlayFallback::Fatal(err)) => return Err(err),
        }
    }
    let _ = overlay;
    let fallback_cfg = config.with_decorations(false).with_transparent(true);
    run_desktop(fallback_cfg, app)
}

/// Runs a [`VellumApp`] on desktop (Linux, Windows, macOS) or iOS using `winit` + `wgpu`.
pub fn run_desktop<A: VellumApp + 'static>(config: AppConfig, app: A) -> Result<(), AppError> {
    let event_loop = EventLoop::<AppUserEvent>::with_user_event()
        .build()
        .map_err(|e| AppError::EventLoop(e.to_string()))?;
    let wake = WakeProxy::from_proxy(event_loop.create_proxy());
    let mut runner = Runner::new(config, app, wake);
    event_loop
        .run_app(&mut runner)
        .map_err(|e| AppError::EventLoop(e.to_string()))?;
    if let Some(err) = runner.take_fatal_error() {
        return Err(err);
    }
    Ok(())
}

/// Runs a [`VellumApp`] on Android `GameActivity` using `winit` + `wgpu`.
#[cfg(target_os = "android")]
pub fn run_android<A: VellumApp + 'static>(
    android_app: winit::platform::android::activity::AndroidApp,
    config: AppConfig,
    app: A,
) -> Result<(), AppError> {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    ANDROID_EXIT_REQUESTED.store(false, Ordering::Release);
    let event_loop = EventLoop::<AppUserEvent>::with_user_event()
        .with_android_app(android_app)
        .build()
        .map_err(|e| AppError::EventLoop(e.to_string()))?;
    let wake = WakeProxy::from_proxy(event_loop.create_proxy());
    let mut runner = Runner::new(config, app, wake);
    event_loop
        .run_app(&mut runner)
        .map_err(|e| AppError::EventLoop(e.to_string()))?;
    if let Some(err) = runner.take_fatal_error() {
        return Err(err);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Headless Simulation Driver (also available for downstream app UI tests)
// ---------------------------------------------------------------------------

/// Result of a single simulated headless frame in [`HeadlessRunner`].
#[derive(Debug, Clone)]
pub struct HeadlessFrameResult {
    /// `true` when the GPU render pass ran; `false` when skipped via `dirty_frame_skip`.
    pub rendered: bool,
    /// Per-frame output requests captured from [`FrameCtx`].
    pub output: Option<FrameOutput>,
    /// Window actions queued during the frame (`Spawn`, `Close`, `SetTitle`, `Exit`).
    pub actions: Vec<WindowAction>,
    /// Optional rendered RGBA8 framebuffer when GPU readback is enabled.
    pub rgba: Option<Vec<u8>>,
}

/// Deterministic headless harness exercising [`VellumApp`] (`init`, `on_event`, `render`,
/// `render_auxiliary_window`, `update_background`, `on_theme_changed`, `on_telemetry_flush`,
/// `SurfaceErrorTracker`, `PerfRing`, dirty-frame skipping, and multi-window action queues)
/// without needing a display server.
pub struct HeadlessRunner<A: VellumApp> {
    pub config: AppConfig,
    pub app: A,
    pub renderer: Renderer,
    pub atlas: TextureAtlas,
    pub text: TextEngine,
    pub icons: IconRegistry,
    pub theme: Theme,
    pub draw_list: DrawList,
    pub input: InputState,
    pub focus: FocusManager,
    pub a11y: A11yTree,
    pub anim: AnimBank,
    pub wake_proxy: WakeProxy,
    pub actions: WindowActionQueue,
    pub perf: PerfRing,
    pub surface_errors: SurfaceErrorTracker,
    pub viewport: Size,
    pub monitor_size: Option<Size>,
    pub scale_factor: f32,
    pub insets: Edges,
    pub focused: bool,
    pub system_color_scheme: ColorScheme,
    pub reduced_motion: bool,
    pub time_s: f64,
    pub dirty: bool,
    pub forced_redraw: bool,
    pub animating: bool,
    pub continuous_fx: bool,
    pub next_redraw_deadline: Option<Instant>,
    pub first_frame_rendered: bool,
    pub last_cursor: CursorKind,
    #[cfg(feature = "devtools")]
    pub devtools: DevtoolsHost,
}

impl<A: VellumApp> HeadlessRunner<A> {
    /// Creates a headless runner backed by an offscreen `wgpu` [`Renderer`] and calls
    /// [`VellumApp::init`].
    pub fn new(config: AppConfig, mut app: A, wake_proxy: WakeProxy) -> Result<Self, AppError> {
        let atlas_dim = config.atlas_size.clamp(256, 4096);
        let mut renderer =
            Renderer::new_headless(atlas_dim).map_err(AppError::GpuInit)?;
        let mut atlas = TextureAtlas::new(atlas_dim, atlas_dim);
        let mut text = TextEngine::new(config.font_config.clone());
        let mut icons = IconRegistry::new();
        let mut theme = Theme::default();
        let viewport = Size::new(
            config.initial_size.width.max(1.0),
            config.initial_size.height.max(1.0),
        );

        let mut init_ctx = InitCtx {
            wake_proxy: &wake_proxy,
            renderer: &mut renderer,
            atlas: &mut atlas,
            text: &mut text,
            icons: &mut icons,
            theme: &mut theme,
        };
        app.init(&mut init_ctx);

        let input = InputState::new().with_suppress_pinch(config.suppress_pinch_zoom);
        #[cfg(feature = "devtools")]
        let devtools = DevtoolsHost::headless(config.title.clone());
        Ok(Self {
            config,
            app,
            renderer,
            atlas,
            text,
            icons,
            theme,
            draw_list: DrawList::new(viewport.width, viewport.height, 1.0),
            input,
            focus: FocusManager::new(),
            a11y: A11yTree::new(),
            anim: AnimBank::new(),
            wake_proxy,
            actions: WindowActionQueue::new(),
            perf: PerfRing::new_now(),
            surface_errors: SurfaceErrorTracker::new(),
            viewport,
            monitor_size: Some(Size::new(2560.0, 1440.0)),
            scale_factor: 1.0,
            insets: Edges::ZERO,
            focused: true,
            system_color_scheme: ColorScheme::Dark,
            reduced_motion: false,
            time_s: 0.0,
            dirty: true,
            forced_redraw: true,
            animating: false,
            continuous_fx: false,
            next_redraw_deadline: None,
            first_frame_rendered: false,
            last_cursor: CursorKind::Default,
            #[cfg(feature = "devtools")]
            devtools,
        })
    }

    /// Executes a [`vellum_devtools::DevCommand`] directly against this headless runner
    /// (supporting full inspection, annotated screenshots, GPU X-ray pick, semantic actions +
    /// diffs, automated WCAG/layout/tofu/perf audits, live theme patching, viewport matrices,
    /// and repro-to-Rust test codegen).
    #[cfg(feature = "devtools")]
    pub fn handle_devtools_command(
        &mut self,
        cmd: vellum_devtools::DevCommand,
    ) -> Result<vellum_devtools::DevResult, vellum_devtools::DevError> {
        let mut rt = DevtoolsRuntimeView {
            app: &mut self.app,
            renderer: &mut self.renderer,
            atlas: &mut self.atlas,
            text: &mut self.text,
            icons: &mut self.icons,
            theme: &mut self.theme,
            draw_list: &mut self.draw_list,
            input: &mut self.input,
            focus: &mut self.focus,
            a11y: &mut self.a11y,
            anim: &mut self.anim,
            wake_proxy: &self.wake_proxy,
            actions: &mut self.actions,
            viewport: &mut self.viewport,
            scale_factor: &mut self.scale_factor,
            insets: &mut self.insets,
            focused: self.focused,
            system_color_scheme: self.system_color_scheme,
            reduced_motion: self.reduced_motion,
            time_s: &mut self.time_s,
            dt: 1.0 / 60.0,
            monitor_size: self.monitor_size,
            last_cursor: &mut self.last_cursor,
        };
        self.devtools.execute_command(cmd, &mut rt)
    }

    /// Dispatches a [`UiEvent`] to `window_id`, mirroring [`Runner`]'s `ThemeChanged`
    /// hook and dirty-flag handling.
    pub fn dispatch_event(&mut self, window_id: WindowId, event: UiEvent) -> Vec<WindowAction> {
        if let UiEvent::ThemeChanged(scheme) = event {
            self.system_color_scheme = scheme;
            self.app.on_theme_changed(scheme);
        }
        self.input.push(event.clone());
        let mut ctx = EventCtx::new(
            window_id,
            &mut self.input,
            &mut self.focus,
            &mut self.theme,
            &self.wake_proxy,
            &mut self.actions,
        )
        .with_monitor_size(self.monitor_size);
        let dirty = self.app.on_event(event, &mut ctx);
        if dirty || ctx.redraw_requested() {
            self.dirty = true;
        }
        self.actions.drain()
    }

    /// Simulates an OS close request on `window_id`, calling [`VellumApp::on_close_requested`]
    /// and (when allowed for a non-primary window) [`VellumApp::on_window_closed`].
    pub fn simulate_close_requested(&mut self, window_id: WindowId) -> bool {
        let allowed = self.app.on_close_requested(window_id);
        if allowed && !window_id.is_primary() {
            self.app.on_window_closed(window_id);
            self.dirty = true;
            self.forced_redraw = true;
        }
        allowed
    }

    /// Runs [`VellumApp::update_background`] without touching any GPU surface.
    pub fn tick_background(&mut self, dt: f32) -> bool {
        self.time_s += dt.max(0.0) as f64;
        let (exit_req, redraw_req) = {
            let mut bg = BackgroundCtx::with_actions(
                &self.wake_proxy,
                self.time_s,
                dt,
                &mut self.actions,
                self.monitor_size,
            );
            self.app.update_background(&mut bg);
            (bg.exit_requested(), bg.redraw_requested())
        };
        if redraw_req {
            self.dirty = true;
        }
        exit_req
    }

    /// Steps one frame at `now` with delta `dt`, honoring `config.dirty_frame_skip`,
    /// recording telemetry into [`PerfRing`], and optionally reading back RGBA pixels.
    pub fn step_frame(
        &mut self,
        window_id: WindowId,
        dt: f32,
        now: Instant,
        readback_rgba: bool,
    ) -> Result<HeadlessFrameResult, AppError> {
        let deadline_due = self.next_redraw_deadline.is_some_and(|dl| now >= dl);
        let must_render = should_render_frame(
            self.config.dirty_frame_skip,
            self.dirty,
            self.animating,
            self.continuous_fx,
            self.forced_redraw || !self.first_frame_rendered,
            false,
            deadline_due,
        );
        if !must_render {
            let _ = self.input.drain();
            return Ok(HeadlessFrameResult {
                rendered: false,
                output: None,
                actions: Vec::new(),
                rgba: None,
            });
        }

        self.dirty = false;
        self.forced_redraw = false;
        self.time_s += dt.max(0.0) as f64;
        let anim_bank_active = self.anim.step_all(dt, self.reduced_motion);
        self.a11y.clear();
        self.focus.begin_frame();
        self.draw_list
            .reset(self.viewport.width, self.viewport.height, self.scale_factor);
        self.draw_list.set_time(self.time_s as f32);

        let t_cpu = Instant::now();
        let output = {
            let mut ctx = FrameCtx::new(
                window_id,
                self.viewport,
                self.scale_factor,
                self.insets,
                self.time_s,
                dt,
                self.focused,
                self.system_color_scheme,
                self.reduced_motion,
                &mut self.draw_list,
                &mut self.atlas,
                &mut self.text,
                &mut self.icons,
                &mut self.theme,
                &self.input,
                &mut self.focus,
                &mut self.a11y,
                &mut self.anim,
                &self.wake_proxy,
                &mut self.actions,
            )
            .with_monitor_size(self.monitor_size);
            if window_id.is_primary() {
                self.app.render(&mut ctx);
            } else {
                self.app.render_auxiliary_window(window_id, &mut ctx);
            }
            ctx.output()
        };
        let cpu_ms = t_cpu.elapsed().as_secs_f32() * 1000.0;
        self.last_cursor = output.cursor;

        let phys_w = (self.viewport.width * self.scale_factor).round().max(1.0) as u32;
        let phys_h = (self.viewport.height * self.scale_factor).round().max(1.0) as u32;
        let t_gpu = Instant::now();
        let rgba = if readback_rgba {
            let pixels = self
                .renderer
                .render_headless_rgba(
                    phys_w,
                    phys_h,
                    self.scale_factor,
                    output.clear_color,
                    &self.draw_list,
                    &mut self.atlas,
                    self.time_s as f32,
                )
                .map_err(AppError::Surface)?;
            Some(pixels)
        } else {
            let _ = self
                .renderer
                .render_headless_rgba(
                    phys_w,
                    phys_h,
                    self.scale_factor,
                    output.clear_color,
                    &self.draw_list,
                    &mut self.atlas,
                    self.time_s as f32,
                )
                .map_err(AppError::Surface)?;
            None
        };
        let gpu_ms = t_gpu.elapsed().as_secs_f32() * 1000.0;
        let stats = self.renderer.last_batch_stats();

        self.perf.record_at(
            FrameSample::new(
                cpu_ms,
                gpu_ms,
                0.0,
                stats.total_ops as u32,
                stats.draw_runs as u32,
            ),
            now,
        );
        if self.perf.should_flush(now) {
            self.flush_telemetry_at(now);
        }

        self.first_frame_rendered = true;
        self.animating = anim_bank_active || output.animating;
        self.continuous_fx = output.continuous_fx;
        self.next_redraw_deadline = output.next_redraw_deadline;
        if output.redraw_requested {
            self.dirty = true;
        }
        let _ = self.input.drain();

        Ok(HeadlessFrameResult {
            rendered: true,
            output: Some(output),
            actions: self.actions.drain(),
            rgba,
        })
    }

    /// Flushes `PerfRing` telemetry at `now` and delivers the snapshot via
    /// [`VellumApp::on_telemetry_flush`].
    pub fn flush_telemetry_at(&mut self, now: Instant) {
        let text_stats = TextCacheStats::from_engine_stats(self.text.take_cache_stats());
        if let Some(snap) = self.perf.flush_snapshot_at(
            now,
            self.atlas.usage_pct(),
            text_stats,
            self.viewport.width,
            self.viewport.height,
            self.scale_factor,
        ) {
            self.app.on_telemetry_flush(&snap);
        }
    }

    /// Simulates a warm suspend -> resume cycle: marks all used atlas rows dirty, validates
    /// surface reuse via [`decide_reused_surface`], and emits [`VellumApp::on_resume_telemetry`]
    /// or [`VellumApp::on_gpu_error`].
    pub fn simulate_warm_resume(
        &mut self,
        create_res: Result<(), String>,
        format_compatible: bool,
        has_alpha_mode: bool,
        configure_res: Result<(), String>,
    ) -> ReuseSurfaceDecision {
        let decision = decide_reused_surface(
            create_res,
            format_compatible,
            has_alpha_mode,
            configure_res,
        );
        let reused = matches!(decision, ReuseSurfaceDecision::ReuseOk);
        if let ReuseSurfaceDecision::DropGpuAndReinit {
            error_class,
            ref detail,
        } = decision
        {
            self.app.on_gpu_error(&GpuErrorEvent {
                event: "surface_reused_failed",
                is_error: false,
                error_class,
                detail: detail.clone(),
                consecutive_errors: 1,
                action: "reinit_gpu",
            });
            self.atlas.mark_external_dirty();
        }
        self.atlas.mark_all_used_dirty();
        self.forced_redraw = true;
        self.dirty = true;
        self.app.on_resume_telemetry(&ResumeTelemetryInfo {
            reused_gpu: reused,
            resume_ms: 1.2,
            atlas_rows_uploaded: self.atlas.used_height(),
            viewport_w: self.viewport.width,
            viewport_h: self.viewport.height,
            scale_factor: self.scale_factor,
        });
        decision
    }

    /// Simulates a `wgpu::SurfaceError` through [`SurfaceErrorTracker`], forwarding telemetry
    /// to [`VellumApp::on_gpu_error`] and marking the atlas dirty on reconfigure/reinit.
    pub fn simulate_surface_error(
        &mut self,
        kind: SurfaceErrorKind,
        detail: &str,
        now: Instant,
    ) -> RecoveryAction {
        self.perf.record_surface_error(kind);
        let decision = self.surface_errors.on_error(kind, now);
        if decision.emit_telemetry {
            self.app.on_gpu_error(&GpuErrorEvent {
                event: "surface_error",
                is_error: decision.is_error,
                error_class: kind.error_class(),
                detail: detail.to_string(),
                consecutive_errors: decision.consecutive_errors,
                action: decision.action.as_str(),
            });
        }
        match decision.action {
            RecoveryAction::RetryNextFrame => {
                self.forced_redraw = true;
            }
            RecoveryAction::ReconfigureSurface => {
                if kind != SurfaceErrorKind::Outdated {
                    self.atlas.mark_all_used_dirty();
                }
                self.forced_redraw = true;
            }
            RecoveryAction::ReinitGpu => {
                self.atlas.mark_all_used_dirty();
                self.atlas.mark_external_dirty();
                self.forced_redraw = true;
            }
            RecoveryAction::CircuitOpenWait => {}
        }
        decision.action
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use vellum_core::{Color, Rect};
    use vellum_text::{FontConfig, TextStyle};

    use super::*;
    use crate::telemetry::FrameTelemetrySnapshot;

    #[derive(Default)]
    struct TestApp {
        inited: bool,
        events: Vec<(WindowId, UiEvent)>,
        theme_changes: Vec<ColorScheme>,
        render_count: u32,
        aux_render_windows: Vec<WindowId>,
        closed_windows: Vec<WindowId>,
        background_ticks: u32,
        gpu_errors: Vec<GpuErrorEvent>,
        resume_events: Vec<ResumeTelemetryInfo>,
        flushes: Vec<FrameTelemetrySnapshot>,
        spawn_on_next_render: Option<WindowSpec>,
        close_on_next_render: Option<WindowId>,
        title_on_next_render: Option<String>,
        desired_cursor: CursorKind,
        custom_clear: Option<Color>,
        request_anim: bool,
        request_fx: bool,
        deadline: Option<Instant>,
        return_dirty_on_event: bool,
        exit_on_background: bool,
    }

    impl VellumApp for TestApp {
        fn init(&mut self, ctx: &mut InitCtx<'_>) {
            self.inited = true;
            // Verify custom_pipelines_mut() is accessible in InitCtx.
            assert_eq!(ctx.renderer.custom_pipelines_mut().len(), 0);
            // Populate one sprite row so atlas.used_height() > 0 for warm-resume dirty test.
            let px = vec![255u8; 8 * 8 * 4];
            let _ = ctx.atlas.insert_named_rgba("boot_dot", 8, 8, &px);
        }

        fn on_event(&mut self, event: UiEvent, ctx: &mut EventCtx<'_>) -> bool {
            self.events.push((ctx.window_id, event.clone()));
            if matches!(event, UiEvent::BackRequested) {
                ctx.request_exit();
            }
            self.return_dirty_on_event
        }

        fn render(&mut self, ctx: &mut FrameCtx<'_>) {
            self.render_count += 1;
            ctx.set_cursor(self.desired_cursor);
            if let Some(clear) = self.custom_clear {
                ctx.set_clear_color(clear);
            }
            if self.request_anim {
                ctx.request_animation();
            }
            if self.request_fx {
                ctx.request_continuous_fx();
            }
            if let Some(dl) = self.deadline {
                ctx.set_next_redraw_deadline(dl);
            }
            if let Some(spec) = self.spawn_on_next_render.take() {
                let _ = ctx.spawn_window(spec);
            }
            if let Some(wid) = self.close_on_next_render.take() {
                ctx.close_window(wid);
            }
            if let Some(title) = self.title_on_next_render.take() {
                ctx.set_window_title(&title);
            }
            // Exercise draw list + text engine so BatchStats and TextCacheStats populate.
            ctx.draw.rect_rounded(
                Rect::new(8.0, 8.0, 120.0, 40.0),
                8.0,
                ctx.theme.palette.card,
            );
            let _ = ctx.text.measure(
                "Vellum Frame",
                TextStyle::sans(14.0, ctx.theme.palette.ink),
                None,
            );
        }

        fn render_auxiliary_window(&mut self, window_id: WindowId, ctx: &mut FrameCtx<'_>) {
            self.aux_render_windows.push(window_id);
            ctx.draw.rect_rounded(
                Rect::new(4.0, 4.0, 60.0, 30.0),
                6.0,
                ctx.theme.palette.primary,
            );
        }

        fn update_background(&mut self, ctx: &mut BackgroundCtx<'_>) {
            self.background_ticks += 1;
            if self.exit_on_background {
                ctx.request_exit();
            }
        }

        fn on_theme_changed(&mut self, scheme: ColorScheme) {
            self.theme_changes.push(scheme);
        }

        fn on_gpu_error(&mut self, err: &GpuErrorEvent) {
            self.gpu_errors.push(err.clone());
        }

        fn on_resume_telemetry(&mut self, info: &ResumeTelemetryInfo) {
            self.resume_events.push(*info);
        }

        fn on_telemetry_flush(&mut self, snapshot: &FrameTelemetrySnapshot) {
            self.flushes.push(*snapshot);
        }

        fn on_window_closed(&mut self, window_id: WindowId) {
            self.closed_windows.push(window_id);
        }
    }

    #[test]
    fn headless_frame_ctx_dirty_skip_actions_events_and_telemetry() {
        let cfg = AppConfig::new("Headless Test")
            .with_initial_size(Size::new(320.0, 200.0))
            .with_atlas_size(512)
            .with_dirty_frame_skip(true)
            .with_suppress_pinch_zoom(true)
            .with_multi_window(true)
            .with_font_config(FontConfig::default());

        let app = TestApp {
            desired_cursor: CursorKind::Pointer,
            custom_clear: Some(Color::from_hex(0x112233)),
            return_dirty_on_event: false,
            ..Default::default()
        };
        let mut runner =
            HeadlessRunner::new(cfg, app, WakeProxy::noop()).expect("headless GPU runner");
        assert!(runner.app.inited);
        assert!(runner.input.suppress_pinch);

        let t0 = Instant::now();
        runner.perf = PerfRing::new(t0);

        // 1. First frame always renders, propagating cursor, clear color, title, and spawn queue.
        let dl = t0 + Duration::from_millis(50);
        runner.app.deadline = Some(dl);
        runner.app.title_on_next_render = Some("Updated Title".into());
        runner.app.spawn_on_next_render =
            Some(WindowSpec::new("Inspector", Size::new(240.0, 180.0)));

        let f1 = runner
            .step_frame(WindowId::PRIMARY, 0.016, t0, true)
            .expect("frame 1");
        assert!(f1.rendered);
        assert_eq!(runner.app.render_count, 1);
        let out = f1.output.expect("frame 1 output");
        assert_eq!(out.cursor, CursorKind::Pointer);
        assert_eq!(out.clear_color, Color::from_hex(0x112233));
        assert_eq!(out.next_redraw_deadline, Some(dl));
        assert_eq!(runner.last_cursor, CursorKind::Pointer);
        assert_eq!(f1.rgba.as_ref().map(Vec::len), Some(320 * 200 * 4));

        // Verify spawn + set_title actions were queued in exact order with non-primary WindowId.
        assert_eq!(f1.actions.len(), 2);
        let spawned_id = match &f1.actions[0] {
            WindowAction::Spawn { id, spec } => {
                assert!(!id.is_primary());
                assert_eq!(spec.title, "Inspector");
                *id
            }
            other => panic!("expected Spawn action, got {other:?}"),
        };
        assert_eq!(
            f1.actions[1],
            WindowAction::SetTitle {
                window_id: WindowId::PRIMARY,
                title: "Updated Title".into(),
            }
        );

        // 2. Dirty-frame skip: unchanged frame before deadline skips GPU render pass completely!
        runner.app.deadline = None;
        let f2 = runner
            .step_frame(
                WindowId::PRIMARY,
                0.016,
                t0 + Duration::from_millis(16),
                false,
            )
            .expect("frame 2");
        assert!(!f2.rendered);
        assert_eq!(runner.app.render_count, 1);

        // 3. Once deadline arrives, frame renders again!
        let f3 = runner
            .step_frame(
                WindowId::PRIMARY,
                0.016,
                t0 + Duration::from_millis(55),
                false,
            )
            .expect("frame 3");
        assert!(f3.rendered);
        assert_eq!(runner.app.render_count, 2);

        // 4. Auxiliary window render + close queue + ThemeChanged & FileDropped dispatch.
        let drop_path = PathBuf::from("/tmp/vellum-asset.png");
        runner.app.return_dirty_on_event = true;
        let _ = runner.dispatch_event(
            WindowId::PRIMARY,
            UiEvent::ThemeChanged(ColorScheme::Light),
        );
        let _ = runner.dispatch_event(
            WindowId::PRIMARY,
            UiEvent::FileDropped(drop_path.clone()),
        );
        assert_eq!(runner.app.theme_changes, vec![ColorScheme::Light]);
        assert_eq!(runner.system_color_scheme, ColorScheme::Light);
        assert!(
            runner
                .app
                .events
                .contains(&(WindowId::PRIMARY, UiEvent::FileDropped(drop_path)))
        );

        // Render auxiliary window directly.
        runner.dirty = true;
        let aux_res = runner
            .step_frame(spawned_id, 0.016, t0 + Duration::from_millis(70), false)
            .expect("aux frame");
        assert!(aux_res.rendered);
        assert_eq!(runner.app.aux_render_windows, vec![spawned_id]);

        // Queue auxiliary window close via FrameCtx.
        runner.app.close_on_next_render = Some(spawned_id);
        runner.dirty = true;
        let close_res = runner
            .step_frame(
                WindowId::PRIMARY,
                0.016,
                t0 + Duration::from_millis(90),
                false,
            )
            .expect("close frame");
        assert_eq!(close_res.actions, vec![WindowAction::Close(spawned_id)]);

        // 5. Background update runs cleanly without GPU touch & supports request_exit().
        assert!(!runner.tick_background(0.05));
        assert_eq!(runner.app.background_ticks, 1);
        runner.app.exit_on_background = true;
        assert!(runner.tick_background(0.05));
        assert_eq!(runner.app.background_ticks, 2);

        // 6. Telemetry flush converts TextEngine::take_cache_stats() -> PerfRing snapshot.
        runner.flush_telemetry_at(t0 + Duration::from_secs(16));
        assert_eq!(runner.app.flushes.len(), 1);
        let snap = runner.app.flushes[0];
        assert_eq!(snap.frames, 4);
        assert!(snap.cmds_avg >= 1.0);
        assert!(snap.atlas_used_pct > 0.0);
        // Frame 1 measured "Vellum Frame" (miss), frames 3 & 4 hit the measure cache!
        assert!(snap.text_cache.hits >= 1);
        assert!(snap.text_cache.misses >= 1);
    }

    #[test]
    fn warm_gpu_resume_marks_atlas_dirty_and_surface_error_tracker_recovers() {
        let cfg = AppConfig::new("Recovery Test")
            .with_initial_size(Size::new(256.0, 256.0))
            .with_atlas_size(512)
            .with_font_config(FontConfig::default());
        let mut runner =
            HeadlessRunner::new(cfg, TestApp::default(), WakeProxy::noop()).expect("runner");

        let t0 = Instant::now();
        // Present first frame so atlas dirty region drains to None.
        let _ = runner
            .step_frame(WindowId::PRIMARY, 0.016, t0, false)
            .expect("initial frame");
        assert!(runner.atlas.take_dirty_region().is_none());
        assert!(runner.atlas.used_height() > 0);

        // 1. Warm GPU resume succeeds: atlas.mark_all_used_dirty() MUST re-mark populated rows!
        let reused = runner.simulate_warm_resume(Ok(()), true, true, Ok(()));
        assert_eq!(reused, ReuseSurfaceDecision::ReuseOk);
        let dirty_region = runner.atlas.take_dirty_region();
        assert!(
            dirty_region.is_some(),
            "warm resume must mark all used atlas rows dirty"
        );
        assert_eq!(dirty_region.unwrap().0, 0);
        assert_eq!(dirty_region.unwrap().1, runner.atlas.used_height().max(1));
        assert_eq!(runner.app.resume_events.len(), 1);
        assert!(runner.app.resume_events[0].reused_gpu);
        assert!(runner.app.gpu_errors.is_empty());

        // 2. Warm GPU resume fails (format mismatch) -> drops GPU, notifies on_gpu_error, marks atlas + externals dirty.
        let ext_gen_before = runner.atlas.external_generation();
        let mismatch = runner.simulate_warm_resume(Ok(()), false, true, Ok(()));
        assert!(matches!(
            mismatch,
            ReuseSurfaceDecision::DropGpuAndReinit {
                error_class: "format_mismatch",
                ..
            }
        ));
        assert_eq!(runner.app.gpu_errors.len(), 1);
        assert_eq!(runner.app.gpu_errors[0].event, "surface_reused_failed");
        assert_eq!(runner.app.gpu_errors[0].error_class, "format_mismatch");
        assert!(runner.atlas.take_dirty_region().is_some());
        assert_ne!(runner.atlas.external_generation(), ext_gen_before);
        assert!(!runner.app.resume_events[1].reused_gpu);

        // 3. SurfaceErrorTracker escalation: Lost -> Reconfigure -> Reconfigure -> ReinitGpu -> CircuitOpenWait.
        let a1 = runner.simulate_surface_error(SurfaceErrorKind::Lost, "lost 1", t0);
        assert_eq!(a1, RecoveryAction::ReconfigureSurface);
        assert!(runner.atlas.take_dirty_region().is_some());

        let a2 = runner.simulate_surface_error(
            SurfaceErrorKind::Lost,
            "lost 2",
            t0 + Duration::from_millis(16),
        );
        assert_eq!(a2, RecoveryAction::ReconfigureSurface);

        let a3 = runner.simulate_surface_error(
            SurfaceErrorKind::Lost,
            "lost 3",
            t0 + Duration::from_millis(32),
        );
        assert_eq!(a3, RecoveryAction::ReinitGpu);
        assert!(runner.atlas.take_dirty_region().is_some());

        // Immediately hitting another Lost within 5s cooldown trips the circuit breaker.
        let a4 = runner.simulate_surface_error(
            SurfaceErrorKind::Lost,
            "lost 4",
            t0 + Duration::from_millis(48),
        );
        assert_eq!(a4, RecoveryAction::CircuitOpenWait);

        // Verify telemetry error events and PerfRing surface_lost counter match.
        assert!(
            runner
                .app
                .gpu_errors
                .iter()
                .any(|e| e.error_class == "surface_lost" && e.action == "drop_gpu_reinit")
        );
        runner.flush_telemetry_at(t0 + Duration::from_secs(16));
        assert_eq!(runner.app.flushes.last().unwrap().surface_lost, 4);
    }

    #[test]
    fn helpers_select_alpha_mode_refresh_hz_and_dirty_frame_skip() {
        assert!(!should_render_frame(true, false, false, false, false, false, false));
        assert!(should_render_frame(false, false, false, false, false, false, false));
        assert!(should_render_frame(true, true, false, false, false, false, false));
        assert!(should_render_frame(true, false, true, false, false, false, false));
        assert!(should_render_frame(true, false, false, true, false, false, false));
        assert!(should_render_frame(true, false, false, false, true, false, false));
        assert!(should_render_frame(true, false, false, false, false, true, false));
        assert!(should_render_frame(true, false, false, false, false, false, true));

        let modes = [
            wgpu::CompositeAlphaMode::Opaque,
            wgpu::CompositeAlphaMode::PreMultiplied,
        ];
        assert_eq!(
            select_alpha_mode(&modes, false),
            Some(wgpu::CompositeAlphaMode::Opaque)
        );
        assert_eq!(
            select_alpha_mode(&modes, true),
            Some(wgpu::CompositeAlphaMode::PreMultiplied)
        );
        assert_eq!(select_alpha_mode(&[], false), None);

        assert!((refresh_hz_from_millihertz(Some(144_000)) - 144.0).abs() < 1e-4);
        assert!((refresh_hz_from_millihertz(None) - 120.0).abs() < 1e-4);
        assert_eq!(
            refresh_hz_from_millihertz(Some(1_000_000)),
            FrameScheduler::MAX_REFRESH_HZ
        );
        assert_eq!(
            refresh_hz_from_millihertz(Some(10_000)),
            FrameScheduler::MIN_REFRESH_HZ
        );

        // Verify iOS UIEvent queue round-trip and AppError formatting.
        push_ios_ui_event(UiEvent::Scroll { dx: 0.0, dy: 24.0 });
        let drained = drain_ios_ui_events_queue();
        assert_eq!(drained, vec![UiEvent::Scroll { dx: 0.0, dy: 24.0 }]);
        assert!(drain_ios_ui_events_queue().is_empty());

        for (err, needle) in [
            (AppError::EventLoop("boom".into()), "event loop error: boom"),
            (AppError::Window("win".into()), "window error: win"),
            (AppError::GpuInit("no adapter".into()), "GPU initialization error: no adapter"),
            (AppError::Surface("lost".into()), "surface error: lost"),
            (AppError::Other("misc".into()), "application error: misc"),
        ] {
            assert_eq!(err.to_string(), needle);
            let _: &dyn std::error::Error = &err;
        }
    }

    #[test]
    fn frame_ctx_insets_earliest_deadline_and_dirty_frame_skip_disabled() {
        let cfg = AppConfig::new("No Skip")
            .with_initial_size(Size::new(640.0, 480.0))
            .with_atlas_size(512)
            .with_dirty_frame_skip(false)
            .with_font_config(FontConfig::default());
        let mut runner =
            HeadlessRunner::new(cfg, TestApp::default(), WakeProxy::noop()).expect("runner");

        let t0 = Instant::now();
        // With dirty_frame_skip=false, even consecutive clean frames render.
        let r1 = runner
            .step_frame(WindowId::PRIMARY, 0.016, t0, false)
            .expect("r1");
        let r2 = runner
            .step_frame(
                WindowId::PRIMARY,
                0.016,
                t0 + Duration::from_millis(16),
                false,
            )
            .expect("r2");
        assert!(r1.rendered && r2.rendered);
        assert_eq!(runner.app.render_count, 2);

        // Verify FrameCtx safe_rect, viewport_class, and earliest-deadline retention.
        let mut actions = WindowActionQueue::new();
        let mut ctx = FrameCtx::new(
            WindowId::PRIMARY,
            Size::new(390.0, 844.0),
            3.0,
            Edges::new(47.0, 0.0, 310.0, 0.0),
            1.5,
            0.016,
            true,
            ColorScheme::Dark,
            false,
            &mut runner.draw_list,
            &mut runner.atlas,
            &mut runner.text,
            &mut runner.icons,
            &mut runner.theme,
            &runner.input,
            &mut runner.focus,
            &mut runner.a11y,
            &mut runner.anim,
            &runner.wake_proxy,
            &mut actions,
        );
        assert_eq!(ctx.viewport_class, vellum_core::ViewportClass::Mobile);
        assert_eq!(ctx.safe_rect(), Rect::new(0.0, 47.0, 390.0, 487.0));
        let later = t0 + Duration::from_millis(120);
        let earlier = t0 + Duration::from_millis(25);
        ctx.set_next_redraw_deadline(later);
        ctx.set_next_redraw_deadline(earlier);
        assert_eq!(ctx.output().next_redraw_deadline, Some(earlier));
        assert_eq!(ctx.clear_color(), ctx.theme.palette.canvas);
        ctx.set_window_title_for(WindowId::new(9), "Popout");
        ctx.set_fullscreen(WindowId::PRIMARY, true);
        ctx.set_always_on_top(WindowId::new(9), true);
        ctx.focus_window(WindowId::new(9));
        let frame_actions = actions.drain();
        assert_eq!(
            frame_actions,
            vec![
                WindowAction::SetTitle {
                    window_id: WindowId::new(9),
                    title: "Popout".into(),
                },
                WindowAction::SetFullscreen {
                    window_id: WindowId::PRIMARY,
                    fullscreen: true,
                },
                WindowAction::SetAlwaysOnTop {
                    window_id: WindowId::new(9),
                    always_on_top: true,
                },
                WindowAction::FocusWindow(WindowId::new(9)),
            ]
        );

        // EventCtx request_exit, spawn/close, fullscreen, always-on-top, focus & title ordering.
        let mut ev_actions = WindowActionQueue::new();
        let mut ev_ctx = EventCtx::new(
            WindowId::PRIMARY,
            &mut runner.input,
            &mut runner.focus,
            &mut runner.theme,
            &runner.wake_proxy,
            &mut ev_actions,
        );
        let w1 = ev_ctx.spawn_window(WindowSpec::new("Tool", Size::new(200.0, 200.0)));
        let w2 = ev_ctx.spawn_window(WindowSpec::new("Log", Size::new(300.0, 200.0)));
        assert_ne!(w1, w2);
        assert!(!w1.is_primary() && !w2.is_primary());
        ev_ctx.set_window_title(w1, "Tool Live");
        ev_ctx.set_fullscreen(w1, true);
        ev_ctx.set_always_on_top(w1, true);
        ev_ctx.focus_window(w2);
        ev_ctx.close_window(w1);
        ev_ctx.request_redraw();
        ev_ctx.request_exit();
        assert!(ev_ctx.redraw_requested());
        let drained = ev_actions.drain();
        assert_eq!(drained.len(), 8);
        assert!(matches!(drained[0], WindowAction::Spawn { id, .. } if id == w1));
        assert!(matches!(drained[1], WindowAction::Spawn { id, .. } if id == w2));
        assert_eq!(
            drained[2],
            WindowAction::SetTitle {
                window_id: w1,
                title: "Tool Live".into(),
            }
        );
        assert_eq!(
            drained[3],
            WindowAction::SetFullscreen {
                window_id: w1,
                fullscreen: true,
            }
        );
        assert_eq!(
            drained[4],
            WindowAction::SetAlwaysOnTop {
                window_id: w1,
                always_on_top: true,
            }
        );
        assert_eq!(drained[5], WindowAction::FocusWindow(w2));
        assert_eq!(drained[6], WindowAction::Close(w1));
        assert_eq!(drained[7], WindowAction::Exit);

        // Verify VellumApp::on_close_requested and HeadlessRunner::simulate_close_requested.
        assert!(runner.app.on_close_requested(WindowId::PRIMARY));
        assert!(runner.simulate_close_requested(w2));
        assert_eq!(runner.app.closed_windows, vec![w2]);
    }

    #[test]
    fn init_ctx_custom_pipeline_registration_and_platform_insets_wake() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use vellum_render::{CustomDrawContext, CustomDrawPass, CustomPipelineId};

        struct DummyPass;
        impl CustomDrawPass for DummyPass {
            fn draw(&mut self, _ctx: &mut CustomDrawContext<'_, '_>) {}
        }

        struct CustomPipelineApp {
            pipeline_id: Option<CustomPipelineId>,
            veto_close: bool,
        }

        impl VellumApp for CustomPipelineApp {
            fn init(&mut self, ctx: &mut InitCtx<'_>) {
                let id = ctx.renderer.custom_pipelines_mut().register(DummyPass);
                self.pipeline_id = Some(id);
            }

            fn render(&mut self, ctx: &mut FrameCtx<'_>) {
                ctx.request_animation();
                ctx.request_continuous_fx();
            }

            fn on_close_requested(&mut self, _window_id: WindowId) -> bool {
                !self.veto_close
            }
        }

        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_clone = Arc::clone(&wakes);
        let wake_proxy = WakeProxy::from_callback(Arc::new(move |ev| {
            if ev == AppUserEvent::AndroidInsetsChanged {
                wakes_clone.fetch_add(1, Ordering::Relaxed);
            }
        }));
        let wake_for_insets = wake_proxy.clone();
        vellum_platform::set_insets_wake_callback(Some(Arc::new(move || {
            wake_for_insets.notify_android_insets_changed();
        })));
        vellum_platform::set_safe_area_insets(vellum_platform::Insets::ZERO);
        vellum_platform::set_keyboard_inset_bottom(0.0);
        wakes.store(0, Ordering::Relaxed);

        vellum_platform::set_safe_area_insets(vellum_platform::Insets::new(96.0, 0.0, 68.0, 0.0));
        vellum_platform::set_keyboard_inset_bottom(620.0);
        assert_eq!(wakes.load(Ordering::Relaxed), 2);
        let merged = MergedInsets::from_platform(
            vellum_platform::safe_area_insets(),
            vellum_platform::keyboard_inset_bottom(),
            2.0,
        )
        .effective();
        assert_eq!(merged, Edges::new(48.0, 0.0, 310.0, 0.0));

        // Clean up global insets state before assertions.
        vellum_platform::set_insets_wake_callback(None);
        vellum_platform::set_safe_area_insets(vellum_platform::Insets::ZERO);
        vellum_platform::set_keyboard_inset_bottom(0.0);

        let cfg = AppConfig::new("Custom Pipeline")
            .with_initial_size(Size::new(200.0, 120.0))
            .with_atlas_size(256);
        let app = CustomPipelineApp {
            pipeline_id: None,
            veto_close: true,
        };
        let mut runner = HeadlessRunner::new(cfg, app, wake_proxy).expect("runner");
        assert!(runner.app.pipeline_id.is_some());
        assert_eq!(runner.renderer.custom_pipelines().len(), 1);
        assert!(!runner.app.on_close_requested(WindowId::PRIMARY));

        let res = runner
            .step_frame(WindowId::PRIMARY, 0.016, Instant::now(), false)
            .expect("frame");
        let out = res.output.expect("output");
        assert!(out.animating);
        assert!(out.continuous_fx);
        assert!(runner.animating);
        assert!(runner.continuous_fx);
    }
}
