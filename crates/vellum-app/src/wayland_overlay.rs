//! Pure-Rust native Linux Wayland `zwlr_layer_shell_v1` + `wgpu` overlay runner.
//!
//! Renders any [`VellumApp`] directly onto a Wayland layer-shell surface (no GTK, no `LD_PRELOAD`)
//! with:
//! - True `Overlay` / `Top` / `Bottom` / `Background` stacking above fullscreen applications
//! - Zero keyboard focus stealing (`OverlayKeyboardMode::None`)
//! - Exact partial click-through masks via `wl_surface::set_input_region`
//! - Dynamic anchor, margin, and size updates without recreating the GPU device
//! - Warm [`GpuContext`] preservation across `SetVisible(false)` -> `SetVisible(true)` transitions
//! - Zero-busy-wait `calloop` dispatch integrated with [`WakeProxy`]

use std::ptr::NonNull;
use std::sync::Arc;
use std::time::{Duration, Instant};

use calloop::channel as calloop_channel;
use calloop::timer::{TimeoutAction, Timer};
use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, Region};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::pointer::{
    BTN_BACK, BTN_EXTRA, BTN_FORWARD, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, BTN_SIDE, CursorIcon,
    PointerEvent, PointerEventKind, PointerHandler, ThemeSpec, ThemedPointer,
};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, delegate_shm, registry_handlers,
};
use vellum_anim::{AnimBank, FrameScheduler};
use vellum_core::{
    A11yTree, ColorScheme, CursorKind, Edges, FocusManager, InputState, MouseButton, Size, UiEvent,
};
use vellum_render::{DrawList, IconRegistry, Renderer, TextureAtlas};
use vellum_text::TextEngine;
use vellum_theme::Theme;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_output, wl_pointer, wl_seat, wl_surface};
use wayland_client::{Connection, Proxy, QueueHandle};

use crate::app_trait::{AppError, VellumApp};
use crate::backend::{
    GpuErrorEvent, GpuInitInfo, TargetOs, backend_candidates_from_env, clamp_atlas_dim,
    configure_surface_checked, required_device_limits, select_present_policy,
    select_surface_format,
};
use crate::config::{
    AppConfig, AppUserEvent, OverlayAnchor, OverlayKeyboardMode, OverlayLayer, OverlayMargins,
    OverlaySurfaceConfig, WakeProxy, WindowId,
};
use crate::frame_ctx::{
    BackgroundCtx, EventCtx, FrameCtx, FrameOutput, InitCtx, WindowAction, WindowActionQueue,
};
use crate::insets::{RedrawSchedule, display_min_frame_interval};
use crate::keymap::LINE_SCROLL_PX;
use crate::runner::{GpuContext, refresh_hz_from_millihertz, select_alpha_mode, should_render_frame};

/// Error returned when launching [`run_wayland_overlay`].
pub enum WaylandOverlayFallback<A> {
    /// Wayland or `zwlr_layer_shell_v1` is not available; caller should fall back to `run_desktop`.
    Unavailable { app: A, reason: String },
    /// Unrecoverable runtime/GPU initialization failure after layer-shell bound successfully.
    Fatal(AppError),
}

fn map_layer(layer: OverlayLayer) -> Layer {
    match layer {
        OverlayLayer::Background => Layer::Background,
        OverlayLayer::Bottom => Layer::Bottom,
        OverlayLayer::Top => Layer::Top,
        OverlayLayer::Overlay => Layer::Overlay,
    }
}

fn map_keyboard_mode(mode: OverlayKeyboardMode) -> KeyboardInteractivity {
    match mode {
        OverlayKeyboardMode::None => KeyboardInteractivity::None,
        OverlayKeyboardMode::OnDemand => KeyboardInteractivity::OnDemand,
        OverlayKeyboardMode::Exclusive => KeyboardInteractivity::Exclusive,
    }
}

fn map_anchor(a: OverlayAnchor) -> Anchor {
    let mut out = Anchor::empty();
    if a.top {
        out |= Anchor::TOP;
    }
    if a.bottom {
        out |= Anchor::BOTTOM;
    }
    if a.left {
        out |= Anchor::LEFT;
    }
    if a.right {
        out |= Anchor::RIGHT;
    }
    out
}

fn map_button(code: u32) -> Option<MouseButton> {
    match code {
        BTN_LEFT => Some(MouseButton::Left),
        BTN_RIGHT => Some(MouseButton::Right),
        BTN_MIDDLE => Some(MouseButton::Middle),
        BTN_SIDE | BTN_BACK => Some(MouseButton::Back),
        BTN_EXTRA | BTN_FORWARD => Some(MouseButton::Forward),
        _ => None,
    }
}

fn map_wayland_cursor(cursor: CursorKind) -> CursorIcon {
    match cursor {
        CursorKind::Default => CursorIcon::Default,
        CursorKind::Pointer => CursorIcon::Pointer,
        CursorKind::Text => CursorIcon::Text,
        CursorKind::Grab => CursorIcon::Grab,
        CursorKind::Grabbing => CursorIcon::Grabbing,
        CursorKind::ResizeH => CursorIcon::EwResize,
        CursorKind::ResizeV => CursorIcon::NsResize,
        CursorKind::ResizeNwSe => CursorIcon::NwseResize,
        CursorKind::ResizeNeSw => CursorIcon::NeswResize,
        CursorKind::Crosshair => CursorIcon::Crosshair,
        CursorKind::NotAllowed => CursorIcon::NotAllowed,
        CursorKind::Progress => CursorIcon::Progress,
    }
}

/// Active mapped layer-shell surface plus its `wgpu` swapchain.
///
/// Field drop order is load-bearing: `wgpu_surface` MUST be declared before `layer_surface`
/// so Rust drops the swapchain before destroying the underlying `wl_surface`.
struct MappedSurface {
    wgpu_surface: Option<wgpu::Surface<'static>>,
    wgpu_config: Option<wgpu::SurfaceConfiguration>,
    layer_surface: LayerSurface,
    configured: bool,
}

struct WaylandOverlayState {
    conn: Connection,
    qh: QueueHandle<Self>,
    registry_state: RegistryState,
    compositor_state: CompositorState,
    layer_shell: LayerShell,
    output_state: OutputState,
    seat_state: SeatState,
    shm: Shm,
    themed_pointer: Option<ThemedPointer>,
    raw_pointer: Option<wl_pointer::WlPointer>,
    active_output: Option<wl_output::WlOutput>,

    cfg: AppConfig,
    overlay: OverlaySurfaceConfig,
    app: Box<dyn VellumApp>,
    wake: WakeProxy,

    gpu_ctx: Option<GpuContext>,
    mapped: Option<MappedSurface>,
    visible: bool,
    initialized: bool,
    exit_requested: bool,
    fatal_error: Option<AppError>,

    draw_list: DrawList,
    input: InputState,
    focus: FocusManager,
    a11y: A11yTree,
    anim: AnimBank,
    theme: Theme,
    scheduler: FrameScheduler,
    actions: WindowActionQueue,

    requested_size: Size,
    logical_size: Size,
    scale_factor: i32,
    first_frame_rendered: bool,
    forced_redraw: bool,
    animating: bool,
    continuous_fx: bool,
    next_redraw_deadline: Option<Instant>,
    last_drawn_at: Instant,
    min_frame_interval: Duration,
    last_cursor: CursorKind,
    system_color_scheme: ColorScheme,
    reduced_motion: bool,
    start_time: Instant,
    last_bg_tick: Instant,
}

impl WaylandOverlayState {
    fn monitor_logical_size(&self) -> Option<Size> {
        let info_to_size = |out: &wl_output::WlOutput| -> Option<Size> {
            let info = self.output_state.info(out)?;
            if let Some((lw, lh)) = info.logical_size
                && lw > 0
                && lh > 0
            {
                return Some(Size::new(lw as f32, lh as f32));
            }
            let scale = info.scale_factor.max(1) as f32;
            info.modes
                .iter()
                .find(|m| m.current)
                .or_else(|| info.modes.first())
                .and_then(|m| {
                    let (pw, ph) = m.dimensions;
                    (pw > 0 && ph > 0).then(|| Size::new(pw as f32 / scale, ph as f32 / scale))
                })
        };

        if let Some(ref out) = self.active_output
            && let Some(sz) = info_to_size(out)
        {
            return Some(sz);
        }
        for out in self.output_state.outputs() {
            if let Some(sz) = info_to_size(&out) {
                return Some(sz);
            }
        }
        None
    }

    fn update_refresh_rate(&mut self) {
        let mhz = self
            .active_output
            .as_ref()
            .and_then(|out| self.output_state.info(out))
            .or_else(|| {
                self.output_state
                    .outputs()
                    .next()
                    .and_then(|out| self.output_state.info(&out))
            })
            .and_then(|info| {
                info.modes
                    .iter()
                    .find(|m| m.current)
                    .or_else(|| info.modes.first())
                    .map(|m| m.refresh_rate)
            })
            .filter(|&r| r > 0)
            .map(|r| r as u32);
        self.min_frame_interval = display_min_frame_interval(mhz);
        self.scheduler
            .set_refresh_hz(refresh_hz_from_millihertz(mhz));
    }

    fn effective_layer_size(&self) -> (u32, u32) {
        let w = if self.overlay.anchor.left && self.overlay.anchor.right {
            0
        } else {
            self.requested_size.width.round().max(1.0) as u32
        };
        let h = if self.overlay.anchor.top && self.overlay.anchor.bottom {
            0
        } else {
            self.requested_size.height.round().max(1.0) as u32
        };
        (w, h)
    }

    fn apply_input_region_to(&self, wl_surface: &wl_surface::WlSurface) {
        match &self.overlay.input_region {
            None => wl_surface.set_input_region(None),
            Some(rects) => {
                if let Ok(region) = Region::new(&self.compositor_state) {
                    for r in rects {
                        let x = r.x.floor() as i32;
                        let y = r.y.floor() as i32;
                        let w = r.w.ceil().max(0.0) as i32;
                        let h = r.h.ceil().max(0.0) as i32;
                        if w > 0 && h > 0 {
                            region.add(x, y, w, h);
                        }
                    }
                    wl_surface.set_input_region(Some(region.wl_region()));
                }
            }
        }
    }

    fn apply_layer_props(&self, layer: &LayerSurface) {
        layer.set_layer(map_layer(self.overlay.layer));
        layer.set_anchor(map_anchor(self.overlay.anchor));
        layer.set_margin(
            self.overlay.margins.top,
            self.overlay.margins.right,
            self.overlay.margins.bottom,
            self.overlay.margins.left,
        );
        layer.set_exclusive_zone(self.overlay.exclusive_zone);
        layer.set_keyboard_interactivity(map_keyboard_mode(self.overlay.keyboard_mode));
        let (rw, rh) = self.effective_layer_size();
        layer.set_size(rw, rh);
        let wl = layer.wl_surface();
        wl.set_buffer_scale(self.scale_factor.max(1));
        self.apply_input_region_to(wl);
        layer.commit();
    }

    fn map_surface(&mut self) {
        if self.mapped.is_some() {
            return;
        }
        let wl_surface = self.compositor_state.create_surface(&self.qh);
        let layer_surface = self.layer_shell.create_layer_surface(
            &self.qh,
            wl_surface,
            map_layer(self.overlay.layer),
            Some(self.overlay.namespace.clone()),
            self.active_output.as_ref(),
        );
        self.apply_layer_props(&layer_surface);
        self.mapped = Some(MappedSurface {
            wgpu_surface: None,
            wgpu_config: None,
            layer_surface,
            configured: false,
        });
        let _ = self.conn.flush();
    }

    fn unmap_surface(&mut self) {
        if let Some(mapped) = self.mapped.take() {
            // Explicit drop order: wgpu::Surface BEFORE LayerSurface/wl_surface.
            drop(mapped.wgpu_surface);
            drop(mapped.layer_surface);
            let _ = self.conn.flush();
        }
        self.first_frame_rendered = false;
    }

    fn raw_handles_for(
        conn: &Connection,
        layer: &LayerSurface,
    ) -> Result<(RawDisplayHandle, RawWindowHandle), String> {
        let disp_ptr = NonNull::new(conn.backend().display_ptr().cast())
            .ok_or_else(|| String::from("Wayland display pointer was null"))?;
        let win_ptr = NonNull::new(layer.wl_surface().id().as_ptr().cast())
            .ok_or_else(|| String::from("Wayland wl_surface pointer was null"))?;
        Ok((
            RawDisplayHandle::Wayland(WaylandDisplayHandle::new(disp_ptr)),
            RawWindowHandle::Wayland(WaylandWindowHandle::new(win_ptr)),
        ))
    }

    fn ensure_gpu_and_surface(&mut self) -> Result<(), String> {
        let phys_w = (self.logical_size.width * self.scale_factor.max(1) as f32)
            .round()
            .max(1.0) as u32;
        let phys_h = (self.logical_size.height * self.scale_factor.max(1) as f32)
            .round()
            .max(1.0) as u32;

        // Already configured? Just resize swapchain if dimensions changed.
        if let (Some(gpu_ctx), Some(mapped)) = (self.gpu_ctx.as_mut(), self.mapped.as_mut())
            && let (Some(surf), Some(cfg)) = (mapped.wgpu_surface.as_ref(), mapped.wgpu_config.as_mut())
        {
            if cfg.width != phys_w || cfg.height != phys_h {
                cfg.width = phys_w;
                cfg.height = phys_h;
                configure_surface_checked(&gpu_ctx.device, surf, cfg)?;
            }
            return Ok(());
        }

        let Some(ref mapped_ref) = self.mapped else {
            return Err(String::from("overlay surface is not mapped"));
        };
        let (raw_display_handle, raw_window_handle) =
            Self::raw_handles_for(&self.conn, &mapped_ref.layer_surface)?;

        // Fast path: reuse warm GpuContext across hide -> show transitions.
        if let Some(ref mut gpu_ctx) = self.gpu_ctx {
            // SAFETY: `raw_display_handle` comes from `self.conn` (alive for runner lifetime)
            // and `raw_window_handle` comes from `mapped.layer_surface` which is dropped strictly
            // after `mapped.wgpu_surface`.
            let surface = unsafe {
                gpu_ctx
                    .instance
                    .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                        raw_display_handle,
                        raw_window_handle,
                    })
                    .map_err(|e| format!("create_surface_unsafe failed: {e}"))?
            };
            let caps = surface.get_capabilities(&gpu_ctx.adapter);
            if caps.formats.contains(&gpu_ctx.format)
                && let Some(alpha_mode) = select_alpha_mode(&caps.alpha_modes, self.cfg.transparent)
            {
                let policy = select_present_policy(&caps.present_modes, TargetOs::Linux);
                let config = wgpu::SurfaceConfiguration {
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    format: gpu_ctx.format,
                    width: phys_w,
                    height: phys_h,
                    present_mode: policy.mode,
                    alpha_mode,
                    view_formats: vec![],
                    desired_maximum_frame_latency: policy.desired_maximum_frame_latency,
                };
                if configure_surface_checked(&gpu_ctx.device, &surface, &config).is_ok() {
                    gpu_ctx.atlas.mark_all_used_dirty();
                    if let Some(ref mut mapped) = self.mapped {
                        mapped.wgpu_surface = Some(surface);
                        mapped.wgpu_config = Some(config);
                    }
                    return Ok(());
                }
            }
            // Fall through to full GPU re-init if surface capabilities changed.
            self.gpu_ctx = None;
        }

        // Cold GPU init using Vellum's isolated backend ordering.
        let mut errors = Vec::new();
        for cand in backend_candidates_from_env(TargetOs::Linux) {
            let instance = wgpu::Instance::new(&cand.instance_descriptor());
            // SAFETY: display & wl_surface handles are valid and outlive `surface`.
            let surface = match unsafe {
                instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_display_handle,
                    raw_window_handle,
                })
            } {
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
            let Some(alpha_mode) = select_alpha_mode(&caps.alpha_modes, self.cfg.transparent) else {
                errors.push(format!("{}: no compatible alpha mode", cand.name));
                continue;
            };
            let limits = required_device_limits(adapter.limits());
            let (device, queue) = match pollster::block_on(adapter.request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("vellum_wayland_overlay_device"),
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
                eprintln!("[vellum-overlay][{cand_name}] uncaptured wgpu error: {err}");
            }));

            let policy = select_present_policy(&caps.present_modes, TargetOs::Linux);
            let config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                width: phys_w,
                height: phys_h,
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
            let mut atlas = TextureAtlas::new(atlas_dim, atlas_dim);
            let icons = IconRegistry::new();
            let text = TextEngine::new(self.cfg.font_config.clone());
            atlas.mark_all_used_dirty();

            let ai = adapter.get_info();
            let init_info = GpuInitInfo {
                adapter_name: ai.name,
                backend: format!("{:?}", ai.backend),
                driver: ai.driver,
                device_type: format!("{:?}", ai.device_type),
                format: format!("{format:?}"),
                present_mode: format!("{:?}", policy.mode),
            };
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
            if let Some(ref mut mapped) = self.mapped {
                mapped.wgpu_surface = Some(surface);
                mapped.wgpu_config = Some(config);
            }
            self.app.on_gpu_init(&init_info);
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
            return Ok(());
        }

        Err(errors.join("\n"))
    }

    fn process_actions(&mut self) {
        if self.actions.is_empty() {
            return;
        }
        let actions = self.actions.drain();
        let mut need_layer_commit = false;

        for action in actions {
            match action {
                WindowAction::Exit | WindowAction::Close(WindowId::PRIMARY) => {
                    self.exit_requested = true;
                    return;
                }
                WindowAction::SetVisible {
                    window_id,
                    visible,
                } if window_id.is_primary() => {
                    if visible != self.visible {
                        self.visible = visible;
                        if visible {
                            self.map_surface();
                            self.forced_redraw = true;
                            self.scheduler.mark_dirty();
                        } else {
                            self.unmap_surface();
                        }
                        need_layer_commit = false;
                    }
                }
                WindowAction::SetSize { window_id, size } if window_id.is_primary() => {
                    let nw = size.width.round().max(1.0);
                    let nh = size.height.round().max(1.0);
                    if (self.requested_size.width - nw).abs() >= 0.5
                        || (self.requested_size.height - nh).abs() >= 0.5
                    {
                        self.requested_size = Size::new(nw, nh);
                        need_layer_commit = true;
                        self.forced_redraw = true;
                        self.scheduler.mark_dirty();
                    }
                }
                WindowAction::SetPosition { window_id, x, y } if window_id.is_primary() => {
                    let anchor = OverlayAnchor {
                        top: true,
                        bottom: self.overlay.anchor.bottom,
                        left: true,
                        right: false,
                    };
                    let margins = OverlayMargins {
                        top: y,
                        right: 0,
                        bottom: self.overlay.margins.bottom,
                        left: x,
                    };
                    if self.overlay.anchor != anchor || self.overlay.margins != margins {
                        self.overlay.anchor = anchor;
                        self.overlay.margins = margins;
                        need_layer_commit = true;
                    }
                }
                WindowAction::SetOverlayAnchor {
                    window_id,
                    anchor,
                    margins,
                } if window_id.is_primary() => {
                    if self.overlay.anchor != anchor || self.overlay.margins != margins {
                        self.overlay.anchor = anchor;
                        self.overlay.margins = margins;
                        need_layer_commit = true;
                        self.forced_redraw = true;
                        self.scheduler.mark_dirty();
                    }
                }
                WindowAction::SetInputRegion { window_id, rects } if window_id.is_primary() => {
                    if self.overlay.input_region != rects {
                        self.overlay.input_region = rects;
                        need_layer_commit = true;
                    }
                }
                WindowAction::SetOverlayKeyboardMode { window_id, mode }
                    if window_id.is_primary() && self.overlay.keyboard_mode != mode =>
                {
                    self.overlay.keyboard_mode = mode;
                    need_layer_commit = true;
                }
                _ => {}
            }
        }

        if need_layer_commit && let Some(ref mapped) = self.mapped {
            self.apply_layer_props(&mapped.layer_surface);
            let _ = self.conn.flush();
        }
    }

    fn run_background_tick(&mut self) {
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.last_bg_tick)
            .as_secs_f32()
            .clamp(0.0, 0.25);
        self.last_bg_tick = now;
        let time_s = now.saturating_duration_since(self.start_time).as_secs_f64();
        let mon = self.monitor_logical_size();
        let (exit_req, redraw_req) = {
            let mut bg =
                BackgroundCtx::with_actions(&self.wake, time_s, dt, &mut self.actions, mon);
            self.app.update_background(&mut bg);
            (bg.exit_requested(), bg.redraw_requested())
        };
        if redraw_req {
            self.scheduler.mark_dirty();
        }
        if exit_req {
            self.exit_requested = true;
        }
        self.process_actions();
    }

    fn dispatch_event(&mut self, ev: UiEvent) {
        self.input.push(ev.clone());
        let mon = self.monitor_logical_size();
        let mut ctx = EventCtx::new(
            WindowId::PRIMARY,
            &mut self.input,
            &mut self.focus,
            &mut self.theme,
            &self.wake,
            &mut self.actions,
        )
        .with_monitor_size(mon);
        let dirty = self.app.on_event(ev, &mut ctx);
        if dirty || ctx.redraw_requested() {
            self.scheduler.mark_dirty();
        }
        self.process_actions();
    }

    fn should_draw_now(&self, now: Instant) -> bool {
        if !self.visible {
            return false;
        }
        let Some(ref mapped) = self.mapped else {
            return false;
        };
        if !mapped.configured {
            return false;
        }
        let deadline_due = self.next_redraw_deadline.is_some_and(|dl| now >= dl);
        let fx_interval = RedrawSchedule::continuous_fx_interval(self.cfg.continuous_fx_hz);
        let fx_due =
            self.continuous_fx && now.saturating_duration_since(self.last_drawn_at) >= fx_interval;
        let anim_due = self.animating
            && now.saturating_duration_since(self.last_drawn_at) >= self.min_frame_interval;
        should_render_frame(
            self.cfg.dirty_frame_skip,
            self.scheduler.dirty,
            anim_due,
            fx_due,
            self.forced_redraw || !self.first_frame_rendered,
            false,
            deadline_due,
        )
    }

    fn draw_frame(&mut self) {
        if !self.visible {
            return;
        }
        if !self.mapped.as_ref().is_some_and(|m| m.configured) {
            return;
        }
        if let Err(err) = self.ensure_gpu_and_surface() {
            self.app.on_gpu_error(&GpuErrorEvent {
                event: "overlay_gpu_init_failed",
                is_error: true,
                error_class: "gpu_init",
                detail: err.clone(),
                consecutive_errors: 1,
                action: "abort",
            });
            self.fatal_error = Some(AppError::GpuInit(err));
            self.exit_requested = true;
            return;
        }

        let acquire = {
            let Some(ref mapped) = self.mapped else {
                return;
            };
            let Some(ref surf) = mapped.wgpu_surface else {
                return;
            };
            surf.get_current_texture()
        };
        let frame = match acquire {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost) => {
                if let (Some(gpu_ctx), Some(mapped)) = (self.gpu_ctx.as_mut(), self.mapped.as_mut())
                    && let (Some(surf), Some(cfg)) =
                        (mapped.wgpu_surface.as_ref(), mapped.wgpu_config.as_ref())
                {
                    let _ = configure_surface_checked(&gpu_ctx.device, surf, cfg);
                    self.forced_redraw = true;
                }
                return;
            }
            Err(_) => return,
        };

        let view = frame.texture.create_view(&Default::default());
        let dt = self.scheduler.begin_frame();
        let time_s = self.start_time.elapsed().as_secs_f64();
        let time_f32 = time_s as f32;
        let anim_bank_active = self.anim.step_all(dt, self.reduced_motion);
        let scale = self.scale_factor.max(1) as f32;
        let mon_size = self.monitor_logical_size();

        self.a11y.clear();
        self.focus.begin_frame();

        let (Some(gpu_ctx), Some(mapped)) = (self.gpu_ctx.as_mut(), self.mapped.as_mut()) else {
            return;
        };
        if gpu_ctx.atlas.needs_compaction() {
            gpu_ctx.atlas.clear();
            self.app.on_atlas_reset(&mut gpu_ctx.atlas);
        }

        self.draw_list
            .reset(self.logical_size.width, self.logical_size.height, scale);
        self.draw_list.set_time(time_f32);

        let frame_out: FrameOutput = {
            let mut ctx = FrameCtx::new(
                WindowId::PRIMARY,
                self.logical_size,
                scale,
                Edges::ZERO,
                time_s,
                dt,
                true,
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
            .with_monitor_size(mon_size);
            self.app.render(&mut ctx);
            if ctx.atlas.overflowed {
                ctx.atlas.clear();
                self.app.on_atlas_reset(ctx.atlas);
                ctx.draw
                    .reset(self.logical_size.width, self.logical_size.height, scale);
                ctx.draw.set_time(time_f32);
                self.app.render(&mut ctx);
            }
            ctx.output()
        };

        if let Some(ref wgpu_cfg) = mapped.wgpu_config {
            gpu_ctx.renderer.render_to_view(
                &view,
                wgpu_cfg.width,
                wgpu_cfg.height,
                frame_out.clear_color,
                time_f32,
                &mut gpu_ctx.atlas,
                &self.draw_list,
            );
        }
        frame.present();

        if frame_out.cursor != self.last_cursor {
            self.last_cursor = frame_out.cursor;
            if let Some(ref tp) = self.themed_pointer {
                let _ = tp.set_cursor(&self.conn, map_wayland_cursor(frame_out.cursor));
            }
        }

        self.forced_redraw = false;
        self.first_frame_rendered = true;
        self.last_drawn_at = Instant::now();
        self.animating = anim_bank_active || frame_out.animating;
        self.continuous_fx = frame_out.continuous_fx;
        self.next_redraw_deadline = frame_out.next_redraw_deadline;
        if frame_out.redraw_requested {
            self.scheduler.mark_dirty();
        }
        let _ = self.input.drain();
        let _ = self.conn.flush();
        self.process_actions();
    }

    fn next_timer_interval(&self) -> TimeoutAction {
        let now = Instant::now();
        if self.visible && self.mapped.as_ref().is_some_and(|m| m.configured) {
            if self.scheduler.dirty || self.forced_redraw {
                return TimeoutAction::ToDuration(Duration::from_millis(4));
            }
            if self.animating {
                return TimeoutAction::ToDuration(self.min_frame_interval);
            }
            if self.continuous_fx {
                return TimeoutAction::ToDuration(RedrawSchedule::continuous_fx_interval(
                    self.cfg.continuous_fx_hz,
                ));
            }
            if let Some(dl) = self.next_redraw_deadline {
                if dl <= now {
                    return TimeoutAction::ToDuration(Duration::from_millis(4));
                }
                return TimeoutAction::ToInstant(dl.min(now + Duration::from_millis(250)));
            }
        }
        TimeoutAction::ToDuration(Duration::from_millis(200))
    }
}

impl CompositorHandler for WaylandOverlayState {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        new_factor: i32,
    ) {
        let is_ours = self
            .mapped
            .as_ref()
            .is_some_and(|m| m.layer_surface.wl_surface() == surface);
        if !is_ours {
            return;
        }
        let next = new_factor.max(1);
        if next != self.scale_factor {
            self.scale_factor = next;
            surface.set_buffer_scale(next);
            self.forced_redraw = true;
            self.scheduler.mark_dirty();
            self.dispatch_event(UiEvent::Resized {
                width: self.logical_size.width,
                height: self.logical_size.height,
                scale_factor: next as f32,
            });
        }
    }

    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
    }

    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        output: &wl_output::WlOutput,
    ) {
        let is_ours = self
            .mapped
            .as_ref()
            .is_some_and(|m| m.layer_surface.wl_surface() == surface);
        if is_ours {
            self.active_output = Some(output.clone());
            self.update_refresh_rate();
        }
    }

    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for WaylandOverlayState {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        if self.active_output.is_none() {
            self.active_output = Some(output);
        }
        self.update_refresh_rate();
    }

    fn update_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
        self.update_refresh_rate();
    }

    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        if self.active_output.as_ref() == Some(&output) {
            self.active_output = None;
        }
    }
}

impl LayerShellHandler for WaylandOverlayState {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, layer: &LayerSurface) {
        if self.mapped.as_ref().is_some_and(|m| &m.layer_surface == layer) {
            self.unmap_surface();
            if self.visible && self.app.on_close_requested(WindowId::PRIMARY) {
                self.exit_requested = true;
            }
        }
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        let is_ours = self
            .mapped
            .as_ref()
            .is_some_and(|m| &m.layer_surface == layer);
        if !is_ours {
            return;
        }
        let w = if configure.new_size.0 > 0 {
            configure.new_size.0 as f32
        } else {
            self.requested_size.width.max(1.0)
        };
        let h = if configure.new_size.1 > 0 {
            configure.new_size.1 as f32
        } else {
            self.requested_size.height.max(1.0)
        };
        let size_changed = (self.logical_size.width - w).abs() >= 0.5
            || (self.logical_size.height - h).abs() >= 0.5;
        self.logical_size = Size::new(w, h);
        if let Some(ref mut mapped) = self.mapped {
            mapped.configured = true;
        }
        self.forced_redraw = true;
        self.scheduler.mark_dirty();
        if size_changed {
            self.dispatch_event(UiEvent::Resized {
                width: w,
                height: h,
                scale_factor: self.scale_factor.max(1) as f32,
            });
        }
    }
}

impl SeatHandler for WaylandOverlayState {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer
            && self.themed_pointer.is_none()
            && self.raw_pointer.is_none()
        {
            let cursor_surface = self.compositor_state.create_surface(qh);
            match self.seat_state.get_pointer_with_theme(
                qh,
                &seat,
                self.shm.wl_shm(),
                cursor_surface,
                ThemeSpec::default(),
            ) {
                Ok(tp) => self.themed_pointer = Some(tp),
                Err(_) => {
                    if let Ok(p) = self.seat_state.get_pointer(qh, &seat) {
                        self.raw_pointer = Some(p);
                    }
                }
            }
        }
    }

    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer {
            self.themed_pointer = None;
            if let Some(p) = self.raw_pointer.take() {
                p.release();
            }
        }
    }

    fn remove_seat(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _seat: wl_seat::WlSeat,
    ) {
    }
}

impl PointerHandler for WaylandOverlayState {
    fn pointer_frame(
        &mut self,
        conn: &Connection,
        _qh: &QueueHandle<Self>,
        _pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for ev in events {
            let is_ours = self
                .mapped
                .as_ref()
                .is_some_and(|m| m.layer_surface.wl_surface() == &ev.surface);
            if !is_ours {
                continue;
            }
            let x = ev.position.0 as f32;
            let y = ev.position.1 as f32;
            match ev.kind {
                PointerEventKind::Enter { .. } => {
                    if let Some(ref tp) = self.themed_pointer {
                        let _ = tp.set_cursor(conn, map_wayland_cursor(self.last_cursor));
                    }
                    self.dispatch_event(UiEvent::PointerMove { x, y });
                }
                PointerEventKind::Leave { .. } => {
                    self.dispatch_event(UiEvent::PointerMove {
                        x: -10_000.0,
                        y: -10_000.0,
                    });
                }
                PointerEventKind::Motion { .. } => {
                    self.dispatch_event(UiEvent::PointerMove { x, y });
                }
                PointerEventKind::Press { button, .. } => {
                    if let Some(btn) = map_button(button) {
                        self.dispatch_event(UiEvent::PointerDown { x, y, button: btn });
                    }
                }
                PointerEventKind::Release { button, .. } => {
                    if let Some(btn) = map_button(button) {
                        self.dispatch_event(UiEvent::PointerUp { x, y, button: btn });
                    }
                }
                PointerEventKind::Axis {
                    horizontal,
                    vertical,
                    ..
                } => {
                    let dx = if horizontal.discrete != 0 {
                        horizontal.discrete as f32 * LINE_SCROLL_PX
                    } else {
                        horizontal.absolute as f32
                    };
                    let dy = if vertical.discrete != 0 {
                        vertical.discrete as f32 * LINE_SCROLL_PX
                    } else {
                        vertical.absolute as f32
                    };
                    if dx.abs() > 1e-4 || dy.abs() > 1e-4 {
                        self.dispatch_event(UiEvent::Scroll { dx, dy });
                    }
                }
            }
        }
    }
}

impl ShmHandler for WaylandOverlayState {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for WaylandOverlayState {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(WaylandOverlayState);
delegate_output!(WaylandOverlayState);
delegate_shm!(WaylandOverlayState);
delegate_seat!(WaylandOverlayState);
delegate_pointer!(WaylandOverlayState);
delegate_layer!(WaylandOverlayState);
delegate_registry!(WaylandOverlayState);

/// Runs a [`VellumApp`] on a native Wayland `zwlr_layer_shell_v1` surface with `wgpu` rendering.
pub fn run_wayland_overlay<A: VellumApp + 'static>(
    config: AppConfig,
    overlay: OverlaySurfaceConfig,
    app: A,
) -> Result<(), WaylandOverlayFallback<A>> {
    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            return Err(WaylandOverlayFallback::Unavailable {
                app,
                reason: format!("Wayland connect failed: {e}"),
            });
        }
    };
    let (globals, event_queue) = match registry_queue_init::<WaylandOverlayState>(&conn) {
        Ok(pair) => pair,
        Err(e) => {
            return Err(WaylandOverlayFallback::Unavailable {
                app,
                reason: format!("Wayland registry init failed: {e}"),
            });
        }
    };
    let qh = event_queue.handle();

    let compositor_state = match CompositorState::bind(&globals, &qh) {
        Ok(c) => c,
        Err(e) => {
            return Err(WaylandOverlayFallback::Unavailable {
                app,
                reason: format!("wl_compositor unavailable: {e}"),
            });
        }
    };
    let layer_shell = match LayerShell::bind(&globals, &qh) {
        Ok(l) => l,
        Err(e) => {
            return Err(WaylandOverlayFallback::Unavailable {
                app,
                reason: format!("zwlr_layer_shell_v1 unavailable: {e}"),
            });
        }
    };
    let shm = match Shm::bind(&globals, &qh) {
        Ok(s) => s,
        Err(e) => {
            return Err(WaylandOverlayFallback::Unavailable {
                app,
                reason: format!("wl_shm unavailable: {e}"),
            });
        }
    };

    let mut event_loop = calloop::EventLoop::<WaylandOverlayState>::try_new()
        .map_err(|e| WaylandOverlayFallback::Fatal(AppError::EventLoop(e.to_string())))?;
    let handle = event_loop.handle();

    let (wake_tx, wake_rx) = calloop_channel::channel::<AppUserEvent>();
    let wake = WakeProxy::from_callback(Arc::new(move |ev| {
        let _ = wake_tx.send(ev);
    }));

    let now = Instant::now();
    let initial_size = Size::new(
        config.initial_size.width.max(1.0),
        config.initial_size.height.max(1.0),
    );
    let system_color_scheme = vellum_platform::system_color_scheme();
    let reduced_motion = vellum_platform::is_system_reduced_motion();
    let theme = Theme {
        reduced_motion,
        ..Theme::default()
    };
    let initial_visible = overlay.initial_visible;

    let mut state = WaylandOverlayState {
        conn: conn.clone(),
        qh: qh.clone(),
        registry_state: RegistryState::new(&globals),
        compositor_state,
        layer_shell,
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        shm,
        themed_pointer: None,
        raw_pointer: None,
        active_output: None,
        cfg: config.clone(),
        overlay,
        app: Box::new(app),
        wake,
        gpu_ctx: None,
        mapped: None,
        visible: initial_visible,
        initialized: false,
        exit_requested: false,
        fatal_error: None,
        draw_list: DrawList::new(initial_size.width, initial_size.height, 1.0),
        input: InputState::new().with_suppress_pinch(config.suppress_pinch_zoom),
        focus: FocusManager::new(),
        a11y: A11yTree::new(),
        anim: AnimBank::new(),
        theme,
        scheduler: FrameScheduler::new(),
        actions: WindowActionQueue::new(),
        requested_size: initial_size,
        logical_size: initial_size,
        scale_factor: 1,
        first_frame_rendered: false,
        forced_redraw: true,
        animating: false,
        continuous_fx: false,
        next_redraw_deadline: None,
        last_drawn_at: now,
        min_frame_interval: display_min_frame_interval(None),
        last_cursor: CursorKind::Default,
        system_color_scheme,
        reduced_motion,
        start_time: now,
        last_bg_tick: now,
    };

    WaylandSource::new(conn, event_queue)
        .insert(handle.clone())
        .map_err(|e| WaylandOverlayFallback::Fatal(AppError::EventLoop(e.to_string())))?;

    handle
        .insert_source(wake_rx, |ev, _, st| {
            if let calloop_channel::Event::Msg(user_ev) = ev {
                match user_ev {
                    AppUserEvent::PlatformColorSchemeChanged(scheme) => {
                        st.system_color_scheme = scheme;
                        st.app.on_theme_changed(scheme);
                        st.dispatch_event(UiEvent::ThemeChanged(scheme));
                    }
                    _ => {
                        st.run_background_tick();
                        if st.visible {
                            st.scheduler.mark_dirty();
                        }
                    }
                }
            }
        })
        .map_err(|e| WaylandOverlayFallback::Fatal(AppError::EventLoop(e.to_string())))?;

    handle
        .insert_source(
            Timer::from_duration(Duration::from_millis(50)),
            |_, _, st| {
                st.run_background_tick();
                st.next_timer_interval()
            },
        )
        .map_err(|e| WaylandOverlayFallback::Fatal(AppError::EventLoop(e.to_string())))?;

    if state.visible {
        state.map_surface();
    }

    while !state.exit_requested {
        if let Err(e) = event_loop.dispatch(None, &mut state) {
            state.unmap_surface();
            return Err(WaylandOverlayFallback::Fatal(AppError::EventLoop(
                e.to_string(),
            )));
        }
        state.process_actions();
        if state.exit_requested {
            break;
        }
        if state.should_draw_now(Instant::now()) {
            state.draw_frame();
        }
    }

    state.unmap_surface();
    if let Some(err) = state.fatal_error.take() {
        return Err(WaylandOverlayFallback::Fatal(err));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_anchor_and_cursor_mappings_cover_all_variants() {
        assert_eq!(map_layer(OverlayLayer::Background), Layer::Background);
        assert_eq!(map_layer(OverlayLayer::Bottom), Layer::Bottom);
        assert_eq!(map_layer(OverlayLayer::Top), Layer::Top);
        assert_eq!(map_layer(OverlayLayer::Overlay), Layer::Overlay);

        assert_eq!(
            map_keyboard_mode(OverlayKeyboardMode::None),
            KeyboardInteractivity::None
        );
        assert_eq!(
            map_keyboard_mode(OverlayKeyboardMode::OnDemand),
            KeyboardInteractivity::OnDemand
        );
        assert_eq!(
            map_keyboard_mode(OverlayKeyboardMode::Exclusive),
            KeyboardInteractivity::Exclusive
        );

        assert_eq!(
            map_anchor(OverlayAnchor::TOP_LEFT),
            Anchor::TOP | Anchor::LEFT
        );
        assert_eq!(
            map_anchor(OverlayAnchor::RIGHT_FULL),
            Anchor::TOP | Anchor::BOTTOM | Anchor::RIGHT
        );
        assert_eq!(map_button(BTN_LEFT), Some(MouseButton::Left));
        assert_eq!(map_button(BTN_RIGHT), Some(MouseButton::Right));
        assert_eq!(map_button(0), None);
        assert_eq!(map_wayland_cursor(CursorKind::Grab), CursorIcon::Grab);
        assert_eq!(
            map_wayland_cursor(CursorKind::ResizeV),
            CursorIcon::NsResize
        );
    }
}
