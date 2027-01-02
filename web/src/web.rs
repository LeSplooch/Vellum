//! 100% Pure-Rust WebAssembly runtime for the Space-JARVIS MK-IV Vellum Showcase.
//!
//! Features:
//! - Automatic WebGPU -> WebGL2 fallback with clean canvas replacement
//! - `visibilitychange` 0% background-tab CPU pause + delta timer reset
//! - Window-bound `pointermove` / `pointerup` / `pointercancel` lifecycle so scrollbar, slider,
//!   DAW fader, 3D raymarcher, and CAD node drags track smoothly past canvas edges
//! - Bulletproof non-passive touch swipe/fling vs direct-drag disambiguation + mobile IME bridge

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;
use std::rc::Rc;

use vellum::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::audio::DawAudioEngine;
use crate::fluid_pass::FluidFieldPass;
use crate::fonts::bundled_font_config;
use crate::interaction::{cancel_active_drags, handle_ui_event};
use crate::raymarch_pass::RaymarchViewportPass;
use crate::render_showcase_frame;
use crate::spectrum_pass::SpectrumAnalyzerPass;
use crate::state::{HostCommand, Room, ShowcaseWebApp};

struct WebRuntime {
    window: web_sys::Window,
    canvas: web_sys::HtmlCanvasElement,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    render_format: wgpu::TextureFormat,
    needs_srgb_view: bool,
    renderer: Renderer,
    atlas: TextureAtlas,
    text: TextEngine,
    icons: IconRegistry,
    draw_list: DrawList,
    app: ShowcaseWebApp,

    // Zero-idle rAF scheduler state
    raf_scheduled: bool,
    last_ts_ms: Option<f64>,
    fps_ema: f32,
    raf_closure: Option<Closure<dyn FnMut(f64)>>,
}

impl WebRuntime {
    fn resize_if_needed(&mut self) -> bool {
        let dpr = self.window.device_pixel_ratio().clamp(1.0, 3.0) as f32;
        let rect = self.canvas.get_bounding_client_rect();
        let logical_w = (rect.width() as f32).max(320.0);
        let logical_h = (rect.height() as f32).max(320.0);

        let max_dim = self
            .renderer
            .device()
            .limits()
            .max_texture_dimension_2d
            .min(4096);
        let phys_w = ((logical_w * dpr).round() as u32).clamp(1, max_dim);
        let phys_h = ((logical_h * dpr).round() as u32).clamp(1, max_dim);

        let changed = self.surface_config.width != phys_w
            || self.surface_config.height != phys_h
            || (self.app.scale_factor - dpr).abs() > 0.001
            || (self.app.viewport.width - logical_w).abs() > 0.5
            || (self.app.viewport.height - logical_h).abs() > 0.5;

        if changed {
            self.canvas.set_width(phys_w);
            self.canvas.set_height(phys_h);
            self.surface_config.width = phys_w;
            self.surface_config.height = phys_h;
            self.surface
                .configure(self.renderer.device(), &self.surface_config);
            self.app.viewport = Size::new(logical_w, logical_h);
            self.app.scale_factor = dpr;
        }
        changed
    }

    fn apply_cursor(&self, cursor: CursorKind) {
        let css = match cursor {
            CursorKind::Default => "default",
            CursorKind::Pointer => "pointer",
            CursorKind::Text => "text",
            CursorKind::Grab => "grab",
            CursorKind::Grabbing => "grabbing",
            CursorKind::ResizeH => "ew-resize",
            CursorKind::ResizeV => "ns-resize",
            CursorKind::ResizeNwSe => "nwse-resize",
            CursorKind::ResizeNeSw => "nesw-resize",
            CursorKind::Crosshair => "crosshair",
            CursorKind::NotAllowed => "not-allowed",
            CursorKind::Progress => "progress",
        };
        let _ = self.canvas.style().set_property("cursor", css);
    }

    fn render_frame(
        &mut self,
        ts_ms: f64,
        audio: &Rc<RefCell<DawAudioEngine>>,
    ) -> (bool, Vec<HostCommand>) {
        self.resize_if_needed();

        let dt = if let Some(prev) = self.last_ts_ms {
            let delta = ((ts_ms - prev) / 1000.0).clamp(0.001, 0.05) as f32;
            let inst_fps = 1.0 / delta;
            self.fps_ema = if self.fps_ema <= 0.1 {
                inst_fps
            } else {
                self.fps_ema * 0.85 + inst_fps * 0.15
            };
            delta
        } else {
            1.0 / 60.0
        };
        self.last_ts_ms = Some(ts_ms);
        self.app.last_fps = self.fps_ema;

        // Tick real Web Audio 5-stem synth lookahead & pull live FFT bands + VU levels + active step
        if let Ok(mut eng) = audio.try_borrow_mut() {
            if let Some((bands, vu, step)) = eng.tick(
                dt,
                self.app.spectrum_playing,
                self.app.spectrum_bpm,
                self.app.daw_faders,
                self.app.daw_solo,
                self.app.daw_mute,
                &self.app.daw_pattern,
            ) {
                self.app.live_audio_bands = Some(bands);
                self.app.live_daw_vu = Some(vu);
                self.app.daw_current_step = step;
            } else {
                self.app.live_audio_bands = None;
                self.app.live_daw_vu = None;
            }
            if !eng.is_enabled() && self.app.audio_enabled {
                self.app.audio_enabled = false;
            }
        }

        let wants_more = self.app.step(dt);
        self.app.is_idle = !wants_more;

        let theme = self.app.current_theme();
        let WebRuntime {
            ref mut app,
            ref mut draw_list,
            ref mut text,
            ref mut atlas,
            ref icons,
            ..
        } = *self;
        render_showcase_frame(app, draw_list, text, atlas, icons);

        self.renderer.set_batching_enabled(self.app.batching_enabled);

        match self.surface.get_current_texture() {
            Ok(frame) => {
                let view = if self.needs_srgb_view {
                    frame.texture.create_view(&wgpu::TextureViewDescriptor {
                        format: Some(self.render_format),
                        ..Default::default()
                    })
                } else {
                    frame
                        .texture
                        .create_view(&wgpu::TextureViewDescriptor::default())
                };
                let stats = self.renderer.render_to_view(
                    &view,
                    self.surface_config.width,
                    self.surface_config.height,
                    theme.palette.canvas,
                    self.app.elapsed_secs as f32,
                    &mut self.atlas,
                    &self.draw_list,
                );
                frame.present();

                self.app.last_batch_stats = stats;
                self.app.last_drawlist_bytes = self.draw_list.memory_bytes();
                self.app.last_drawlist_cap_bytes = self.draw_list.allocated_bytes();
                self.app.last_uniform_binds = self.renderer.last_uniform_bind_count();
                self.app.last_atlas_usage_pct = self.atlas.usage_pct();
                self.app.last_text_stats = self.text.cache_stats();
                self.app.frame_count += 1;
            }
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface
                    .configure(self.renderer.device(), &self.surface_config);
                let cmds = std::mem::take(&mut self.app.pending_commands);
                return (true, cmds);
            }
            Err(_) => {}
        }

        let cmds = std::mem::take(&mut self.app.pending_commands);
        (wants_more, cmds)
    }
}

fn is_document_hidden(window: &web_sys::Window) -> bool {
    window.document().map(|d| d.hidden()).unwrap_or(false)
}

fn execute_host_commands(
    window: &web_sys::Window,
    audio: &Rc<RefCell<DawAudioEngine>>,
    cmds: Vec<HostCommand>,
) {
    for cmd in cmds {
        match cmd {
            HostCommand::CopyText(text) => {
                let nav = window.navigator();
                if let Ok(clip_val) = js_sys::Reflect::get(&nav, &JsValue::from_str("clipboard"))
                    && !clip_val.is_undefined()
                    && !clip_val.is_null()
                    && let Ok(clip) = clip_val.dyn_into::<web_sys::Clipboard>()
                {
                    let _ = clip.write_text(&text);
                }
            }
            HostCommand::SetUrlHash(slug) => {
                let target = format!("#{slug}");
                if window.location().hash().ok().as_deref() != Some(target.as_str()) {
                    let _ = window.location().set_hash(&target);
                }
            }
            HostCommand::AnnounceA11y(msg) => {
                if let Some(doc) = window.document()
                    && let Some(el) = doc.get_element_by_id("vellum-a11y-live")
                {
                    el.set_text_content(Some(&msg));
                }
            }
            HostCommand::SetThemeColorHex(hex) => {
                if let Some(doc) = window.document() {
                    if let Some(body) = doc.body() {
                        let _ = body.style().set_property("background", &hex);
                    }
                    if let Ok(Some(meta)) = doc.query_selector("meta[name='theme-color']") {
                        let _ = meta.set_attribute("content", &hex);
                    }
                }
            }
            HostCommand::SetAudioEnabled(enable) => {
                if let Ok(mut eng) = audio.try_borrow_mut() {
                    let _ = eng.set_enabled(enable);
                }
            }
        }
    }
}

fn canvas_logical_pos(
    canvas: &web_sys::HtmlCanvasElement,
    viewport: Size,
    client_x: f64,
    client_y: f64,
) -> (f32, f32) {
    let rect = canvas.get_bounding_client_rect();
    let rw = rect.width().max(1.0);
    let rh = rect.height().max(1.0);
    let x = (((client_x - rect.left()) / rw) * viewport.width as f64) as f32;
    let y = (((client_y - rect.top()) / rh) * viewport.height as f64) as f32;
    (x, y)
}

fn schedule_frame(rt_rc: &Rc<RefCell<WebRuntime>>) {
    let Ok(mut rt) = rt_rc.try_borrow_mut() else {
        return;
    };
    if rt.raf_scheduled || is_document_hidden(&rt.window) {
        return;
    }
    rt.raf_scheduled = true;
    let window = rt.window.clone();
    if let Some(cb) = rt.raf_closure.as_ref() {
        let _ = window.request_animation_frame(cb.as_ref().unchecked_ref());
    }
}

fn non_passive_opts() -> web_sys::AddEventListenerOptions {
    let opts = web_sys::AddEventListenerOptions::new();
    opts.set_passive(false);
    opts
}

fn translate_keyboard_event(e: &web_sys::KeyboardEvent) -> (Key, Modifiers) {
    let alt_graph = e.get_modifier_state("AltGraph");
    let mods = Modifiers {
        shift: e.shift_key(),
        ctrl: e.ctrl_key(),
        alt: e.alt_key() || alt_graph,
        logo: e.meta_key(),
    };
    let k = e.key();
    let key = match k.as_str() {
        "Enter" => Key::Named(NamedKey::Enter),
        "Backspace" => Key::Named(NamedKey::Backspace),
        "Delete" => Key::Named(NamedKey::Delete),
        "Escape" => Key::Named(NamedKey::Escape),
        "Tab" => Key::Named(NamedKey::Tab),
        "ArrowLeft" => Key::Named(NamedKey::ArrowLeft),
        "ArrowRight" => Key::Named(NamedKey::ArrowRight),
        "ArrowUp" => Key::Named(NamedKey::ArrowUp),
        "ArrowDown" => Key::Named(NamedKey::ArrowDown),
        "Home" => Key::Named(NamedKey::Home),
        "End" => Key::Named(NamedKey::End),
        "PageUp" => Key::Named(NamedKey::PageUp),
        "PageDown" => Key::Named(NamedKey::PageDown),
        other if other.chars().count() == 1 => Key::Character(other.to_string()),
        other => Key::Unidentified(other.to_string()),
    };
    (key, mods)
}

#[allow(clippy::type_complexity)]
async fn init_gpu(
    canvas: web_sys::HtmlCanvasElement,
    phys_w: u32,
    phys_h: u32,
) -> Result<
    (
        web_sys::HtmlCanvasElement,
        wgpu::Surface<'static>,
        wgpu::SurfaceConfiguration,
        wgpu::TextureFormat,
        bool,
        Renderer,
        String,
        String,
    ),
    String,
> {
    let has_webgpu = web_sys::window()
        .and_then(|w| js_sys::Reflect::get(&w.navigator(), &JsValue::from_str("gpu")).ok())
        .is_some_and(|v| !v.is_undefined() && !v.is_null());

    let mut attempts: Vec<(&str, wgpu::Backends)> = Vec::new();
    if has_webgpu {
        attempts.push(("WebGPU", wgpu::Backends::BROWSER_WEBGPU));
    }
    attempts.push(("WebGL2", wgpu::Backends::GL));

    let mut active_canvas = canvas;
    let mut touched_canvas = false;
    let mut last_err = String::from("No WebGPU or WebGL2 adapter available");

    for (backend_name, backends) in attempts {
        if touched_canvas
            && let Some(doc) = web_sys::window().and_then(|w| w.document())
            && let Ok(fresh_el) = doc.create_element("canvas")
            && let Ok(fresh) = fresh_el.dyn_into::<web_sys::HtmlCanvasElement>()
        {
            fresh.set_id("vellum-canvas");
            let _ = fresh.set_attribute("tabindex", "0");
            let _ = fresh.set_attribute("role", "application");
            let _ = fresh.set_attribute(
                "aria-label",
                "Vellum MK-IV Pure-Rust and WebAssembly GPU Tactical HUD Showcase",
            );
            fresh.set_width(phys_w);
            fresh.set_height(phys_h);
            if let Some(parent) = active_canvas.parent_node() {
                let _ = parent.replace_child(&fresh, &active_canvas);
                active_canvas = fresh;
            }
        }
        touched_canvas = true;

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends,
            ..Default::default()
        });
        let surface = match instance.create_surface(wgpu::SurfaceTarget::Canvas(active_canvas.clone()))
        {
            Ok(s) => s,
            Err(e) => {
                last_err = format!("{backend_name} surface creation failed: {e}");
                continue;
            }
        };
        let adapter = match instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
        {
            Ok(a) => a,
            Err(e) => {
                last_err = format!("{backend_name} adapter request failed: {e}");
                continue;
            }
        };

        let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        let (device, queue) = match adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("vellum_wasm_device"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::Performance,
                trace: wgpu::Trace::Off,
            })
            .await
        {
            Ok(pair) => pair,
            Err(e) => {
                last_err = format!("{backend_name} device creation failed: {e}");
                continue;
            }
        };

        let caps = surface.get_capabilities(&adapter);
        let srgb_native = caps.formats.iter().copied().find(|f| f.is_srgb());
        let (surface_format, render_format, view_formats, needs_srgb_view) =
            if let Some(sf) = srgb_native {
                (sf, sf, Vec::new(), false)
            } else {
                let base = caps
                    .formats
                    .first()
                    .copied()
                    .unwrap_or(wgpu::TextureFormat::Rgba8Unorm);
                if backend_name == "WebGPU" {
                    let srgb = base.add_srgb_suffix();
                    (base, srgb, vec![srgb], srgb != base)
                } else {
                    (base, base, Vec::new(), false)
                }
            };

        let max_dim = device.limits().max_texture_dimension_2d.min(4096);
        let cfg = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: phys_w.clamp(1, max_dim),
            height: phys_h.clamp(1, max_dim),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats,
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &cfg);

        let atlas_dim = 2048u32.min(max_dim);
        let renderer =
            match Renderer::try_new_async(device, queue, render_format, atlas_dim, atlas_dim).await {
                Ok(r) => r,
                Err(e) => {
                    last_err = format!("{backend_name} renderer init failed: {e}");
                    continue;
                }
            };

        let info = adapter.get_info();
        let adapter_name = if info.name.is_empty() {
            format!("{:?}", info.device_type)
        } else {
            info.name
        };

        return Ok((
            active_canvas,
            surface,
            cfg,
            render_format,
            needs_srgb_view,
            renderer,
            backend_name.to_string(),
            adapter_name,
        ));
    }

    Err(last_err)
}

fn show_boot_error(doc: &web_sys::Document, msg: &str) {
    if let Some(el) = doc.get_element_by_id("vellum-boot-msg") {
        el.set_text_content(Some("Unable to initialize Vellum WebGPU / WebGL2 context."));
    }
    if let Some(el) = doc.get_element_by_id("vellum-boot-error") {
        el.set_text_content(Some(msg));
        if let Ok(he) = el.dyn_into::<web_sys::HtmlElement>() {
            let _ = he.style().set_property("display", "block");
        }
    }
}

fn dismiss_boot_overlay(doc: &web_sys::Document) {
    if let Some(el) = doc.get_element_by_id("vellum-boot") {
        let _ = el.class_list().add_1("ready");
        el.remove();
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();

    wasm_bindgen_futures::spawn_local(async move {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        let Some(canvas_el) = document.get_element_by_id("vellum-canvas") else {
            return;
        };
        let Ok(canvas) = canvas_el.dyn_into::<web_sys::HtmlCanvasElement>() else {
            return;
        };

        let dpr = window.device_pixel_ratio().clamp(1.0, 3.0) as f32;
        let rect = canvas.get_bounding_client_rect();
        let logical_w = (rect.width() as f32).max(320.0);
        let logical_h = (rect.height() as f32).max(320.0);
        let phys_w = (logical_w * dpr).round().max(1.0) as u32;
        let phys_h = (logical_h * dpr).round().max(1.0) as u32;
        canvas.set_width(phys_w);
        canvas.set_height(phys_h);

        let gpu_res = init_gpu(canvas.clone(), phys_w, phys_h).await;
        let (
            canvas,
            surface,
            surface_config,
            render_format,
            needs_srgb_view,
            mut renderer,
            backend_label,
            adapter_name,
        ) = match gpu_res {
            Ok(v) => v,
            Err(e) => {
                show_boot_error(&document, &e);
                return;
            }
        };

        let atlas_dim = 2048u32.min(renderer.device().limits().max_texture_dimension_2d);
        let mut atlas = TextureAtlas::new(atlas_dim, atlas_dim);
        let mut text = TextEngine::new(bundled_font_config());
        text.sprites_mut().set_inline_sentinels_enabled(false);
        let icons = IconRegistry::new();
        let draw_list = DrawList::new(logical_w, logical_h, dpr);

        let spectrum_pass_id = renderer.register_custom_pass(SpectrumAnalyzerPass::new());
        let raymarch_pass_id = renderer.register_custom_pass(RaymarchViewportPass::new());
        let fluid_pass_id = renderer.register_custom_pass(FluidFieldPass::new());

        let reduced_motion = window
            .match_media("(prefers-reduced-motion: reduce)")
            .ok()
            .flatten()
            .map(|m| m.matches())
            .unwrap_or(false);

        let initial_room = window
            .location()
            .hash()
            .ok()
            .and_then(|h| Room::from_hash(&h))
            .unwrap_or(Room::Overview);

        let mut app = ShowcaseWebApp::new(initial_room, reduced_motion);
        app.viewport = Size::new(logical_w, logical_h);
        app.scale_factor = dpr;
        app.gpu_backend_label = backend_label;
        app.gpu_adapter_name = adapter_name;
        app.surface_format_label = format!("{render_format:?}");
        app.spectrum_pass_id = Some(spectrum_pass_id);
        app.raymarch_pass_id = Some(raymarch_pass_id);
        app.fluid_pass_id = Some(fluid_pass_id);
        app.seed_external_avatars(&mut atlas);

        let rt = Rc::new(RefCell::new(WebRuntime {
            window: window.clone(),
            canvas: canvas.clone(),
            surface,
            surface_config,
            render_format,
            needs_srgb_view,
            renderer,
            atlas,
            text,
            icons,
            draw_list,
            app,
            raf_scheduled: false,
            last_ts_ms: None,
            fps_ema: 60.0,
            raf_closure: None,
        }));

        let audio = Rc::new(RefCell::new(DawAudioEngine::new()));

        {
            let rt_raf = Rc::clone(&rt);
            let audio_raf = Rc::clone(&audio);
            let win_raf = window.clone();
            let doc_boot = document.clone();
            let booted = Rc::new(std::cell::Cell::new(false));
            let closure = Closure::wrap(Box::new(move |ts_ms: f64| {
                let (wants_more, cmds) = {
                    let Ok(mut state) = rt_raf.try_borrow_mut() else {
                        return;
                    };
                    state.raf_scheduled = false;
                    state.render_frame(ts_ms, &audio_raf)
                };
                if !cmds.is_empty() {
                    execute_host_commands(&win_raf, &audio_raf, cmds);
                }
                if !booted.get() {
                    booted.set(true);
                    dismiss_boot_overlay(&doc_boot);
                }
                if wants_more && !is_document_hidden(&win_raf) {
                    schedule_frame(&rt_raf);
                } else if let Ok(mut state) = rt_raf.try_borrow_mut() {
                    state.last_ts_ms = None;
                }
            }) as Box<dyn FnMut(f64)>);
            rt.borrow_mut().raf_closure = Some(closure);
        }

        let ime_input = document
            .get_element_by_id("vellum-ime")
            .and_then(|el| el.dyn_into::<web_sys::HtmlInputElement>().ok());
        bind_dom_events(&rt, &audio, &window, &canvas, ime_input);

        schedule_frame(&rt);
    });
}

fn sync_ime_focus(
    ime: &Option<web_sys::HtmlInputElement>,
    canvas: &web_sys::HtmlCanvasElement,
    wants_ime: bool,
    focused_val: Option<&str>,
    is_touch: bool,
) {
    if wants_ime {
        if let Some(el) = ime {
            if let Some(val) = focused_val
                && el.value() != val
            {
                el.set_value(val);
            }
            let _ = el.focus();
        }
    } else {
        if let Some(el) = ime {
            if let Some(val) = focused_val
                && el.value() != val
            {
                el.set_value(val);
            }
            let _ = el.blur();
        }
        if !is_touch {
            let _ = canvas.focus();
        }
    }
}

fn event_target_is_ime(
    e: &web_sys::Event,
    ime: &Option<web_sys::HtmlInputElement>,
) -> bool {
    let Some(el) = ime else {
        return false;
    };
    let Some(target) = e.target() else {
        return false;
    };
    let ime_target: &web_sys::EventTarget = el.as_ref();
    &target == ime_target
}

fn bind_dom_events(
    rt: &Rc<RefCell<WebRuntime>>,
    audio: &Rc<RefCell<DawAudioEngine>>,
    window: &web_sys::Window,
    canvas: &web_sys::HtmlCanvasElement,
    ime_input: Option<web_sys::HtmlInputElement>,
) {
    // 1. Unified Pointer Events (mouse/stylus direct + touch routed to UiEvent::Touch*)
    // Window-bound move/up/cancel so scrollbar, slider, fader, 3D, CAD, and touch swipes track past edges.
    {
        let rt_c = Rc::clone(rt);
        let canvas_c = canvas.clone();
        let cb = Closure::wrap(Box::new(move |e: web_sys::PointerEvent| {
            let is_touch = e.pointer_type() == "touch";
            let dirty = {
                let Ok(mut st) = rt_c.try_borrow_mut() else {
                    return;
                };
                let (x, y) = canvas_logical_pos(
                    &canvas_c,
                    st.app.viewport,
                    e.client_x() as f64,
                    e.client_y() as f64,
                );
                let theme = st.app.current_theme();
                let WebRuntime {
                    ref mut app,
                    ref mut text,
                    ..
                } = *st;
                if is_touch {
                    let id = e.pointer_id().max(0) as u64;
                    handle_ui_event(app, UiEvent::TouchMove { id, x, y }, text, &theme).0
                } else {
                    let (d, cur) =
                        handle_ui_event(app, UiEvent::PointerMove { x, y }, text, &theme);
                    st.apply_cursor(cur);
                    d
                }
            };
            if dirty {
                schedule_frame(&rt_c);
            }
        }) as Box<dyn FnMut(_)>);
        let _ = window.add_event_listener_with_callback("pointermove", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    {
        let rt_c = Rc::clone(rt);
        let audio_c = Rc::clone(audio);
        let win_c = window.clone();
        let canvas_c = canvas.clone();
        let ime_c = ime_input.clone();
        let cb = Closure::wrap(Box::new(move |e: web_sys::PointerEvent| {
            let is_touch = e.pointer_type() == "touch";
            if is_touch && !e.is_primary() {
                return;
            }
            let button = match e.button() {
                0 => MouseButton::Left,
                1 => MouseButton::Middle,
                2 => MouseButton::Right,
                _ => MouseButton::Left,
            };
            let (dirty, cmds, wants_ime, focused_val) = {
                let Ok(mut st) = rt_c.try_borrow_mut() else {
                    return;
                };
                let (x, y) = canvas_logical_pos(
                    &canvas_c,
                    st.app.viewport,
                    e.client_x() as f64,
                    e.client_y() as f64,
                );
                let theme = st.app.current_theme();
                let WebRuntime {
                    ref mut app,
                    ref mut text,
                    ..
                } = *st;
                let d = if is_touch {
                    let id = e.pointer_id().max(0) as u64;
                    handle_ui_event(app, UiEvent::TouchStart { id, x, y }, text, &theme).0
                } else {
                    let (d, cur) =
                        handle_ui_event(app, UiEvent::PointerDown { x, y, button }, text, &theme);
                    st.apply_cursor(cur);
                    d
                };
                let cmds = std::mem::take(&mut st.app.pending_commands);
                let wants_ime = st.app.has_focused_input();
                let focused_val = st.app.focused_input_value().map(str::to_owned);
                (d, cmds, wants_ime, focused_val)
            };
            if !is_touch {
                sync_ime_focus(&ime_c, &canvas_c, wants_ime, focused_val.as_deref(), false);
            }
            if !cmds.is_empty() {
                execute_host_commands(&win_c, &audio_c, cmds);
            }
            if dirty {
                schedule_frame(&rt_c);
            }
        }) as Box<dyn FnMut(_)>);
        let _ = canvas.add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    {
        let rt_c = Rc::clone(rt);
        let audio_c = Rc::clone(audio);
        let win_c = window.clone();
        let canvas_c = canvas.clone();
        let ime_c = ime_input.clone();
        let cb = Closure::wrap(Box::new(move |e: web_sys::PointerEvent| {
            let is_touch = e.pointer_type() == "touch";
            let (dirty, cmds, wants_ime, focused_val) = {
                let Ok(mut st) = rt_c.try_borrow_mut() else {
                    return;
                };
                let (x, y) = canvas_logical_pos(
                    &canvas_c,
                    st.app.viewport,
                    e.client_x() as f64,
                    e.client_y() as f64,
                );
                let theme = st.app.current_theme();
                let WebRuntime {
                    ref mut app,
                    ref mut text,
                    ..
                } = *st;
                let d = if is_touch {
                    let id = e.pointer_id().max(0) as u64;
                    handle_ui_event(app, UiEvent::TouchEnd { id, x, y }, text, &theme).0
                } else {
                    let (d, cur) = handle_ui_event(
                        app,
                        UiEvent::PointerUp {
                            x,
                            y,
                            button: MouseButton::Left,
                        },
                        text,
                        &theme,
                    );
                    st.apply_cursor(cur);
                    d
                };
                let cmds = std::mem::take(&mut st.app.pending_commands);
                let wants_ime = st.app.has_focused_input();
                let focused_val = st.app.focused_input_value().map(str::to_owned);
                (d, cmds, wants_ime, focused_val)
            };
            if is_touch {
                sync_ime_focus(&ime_c, &canvas_c, wants_ime, focused_val.as_deref(), true);
            }
            if !cmds.is_empty() {
                execute_host_commands(&win_c, &audio_c, cmds);
            }
            if dirty {
                schedule_frame(&rt_c);
            }
        }) as Box<dyn FnMut(_)>);
        let _ = window.add_event_listener_with_callback("pointerup", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    {
        let rt_c = Rc::clone(rt);
        let cb = Closure::wrap(Box::new(move |e: web_sys::PointerEvent| {
            let is_touch = e.pointer_type() == "touch";
            let dirty = {
                let Ok(mut st) = rt_c.try_borrow_mut() else {
                    return;
                };
                if is_touch {
                    let id = e.pointer_id().max(0) as u64;
                    let theme = st.app.current_theme();
                    let WebRuntime {
                        ref mut app,
                        ref mut text,
                        ..
                    } = *st;
                    handle_ui_event(app, UiEvent::TouchCancel { id }, text, &theme).0
                } else {
                    cancel_active_drags(&mut st.app);
                    true
                }
            };
            if dirty {
                schedule_frame(&rt_c);
            }
        }) as Box<dyn FnMut(_)>);
        let _ =
            window.add_event_listener_with_callback("pointercancel", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // 2. Wheel scrolling (non-passive so browser never hijacks overscroll)
    {
        let rt_c = Rc::clone(rt);
        let canvas_c = canvas.clone();
        let cb = Closure::wrap(Box::new(move |e: web_sys::WheelEvent| {
            e.prevent_default();
            let dirty = {
                let Ok(mut st) = rt_c.try_borrow_mut() else {
                    return;
                };
                let (x, y) = canvas_logical_pos(
                    &canvas_c,
                    st.app.viewport,
                    e.client_x() as f64,
                    e.client_y() as f64,
                );
                st.app.pointer = Point::new(x, y);
                let mult = match e.delta_mode() {
                    1 => 28.0,
                    2 => st.app.viewport.height,
                    _ => 1.0,
                };
                let dx = e.delta_x() as f32 * mult;
                let dy = -e.delta_y() as f32 * mult;
                let theme = st.app.current_theme();
                let WebRuntime {
                    ref mut app,
                    ref mut text,
                    ..
                } = *st;
                handle_ui_event(app, UiEvent::Scroll { dx, dy }, text, &theme).0
            };
            if dirty {
                schedule_frame(&rt_c);
            }
        }) as Box<dyn FnMut(_)>);
        let _ = canvas.add_event_listener_with_callback_and_add_event_listener_options(
            "wheel",
            cb.as_ref().unchecked_ref(),
            &non_passive_opts(),
        );
        cb.forget();
    }

    // 3. Mobile soft keyboard IME bridge (supports Gboard/iOS swipe-typing, backspace, bounded paste)
    if let Some(ref ime) = ime_input {
        let rt_c = Rc::clone(rt);
        let ime_c = ime.clone();
        let cb = Closure::wrap(Box::new(move |_e: web_sys::InputEvent| {
            let val = ime_c.value();
            let (dirty, clamped_val) = {
                let Ok(mut st) = rt_c.try_borrow_mut() else {
                    return;
                };
                let d = st.app.set_focused_input_text(&val);
                let cur = st.app.focused_input_value().map(str::to_owned);
                (d, cur)
            };
            if let Some(cur) = clamped_val
                && cur != val
            {
                ime_c.set_value(&cur);
            }
            if dirty {
                schedule_frame(&rt_c);
            }
        }) as Box<dyn FnMut(_)>);
        let _ = ime.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // 4. Hardware keyboard (respects IME compose, AltGr dead keys, and #vellum-ime dedupe)
    {
        let rt_c = Rc::clone(rt);
        let audio_c = Rc::clone(audio);
        let win_c = window.clone();
        let canvas_c = canvas.clone();
        let ime_c = ime_input.clone();
        let cb = Closure::wrap(Box::new(move |e: web_sys::KeyboardEvent| {
            if e.is_composing() {
                return;
            }
            let (key, mods) = translate_keyboard_event(&e);
            let from_ime = event_target_is_ime(e.as_ref(), &ime_c);
            // When `#vellum-ime` owns focus, let native input/paste/backspace/delete fire its
            // `input` event cleanly so desktop & Android/iOS soft keyboards never double-type.
            if from_ime {
                let is_native_edit = match &key {
                    Key::Character(_) => !mods.ctrl && !mods.logo,
                    Key::Named(NamedKey::Backspace | NamedKey::Delete) => true,
                    _ => false,
                };
                if is_native_edit || mods.ctrl || mods.logo {
                    return;
                }
            }
            let focused_input = rt_c
                .try_borrow()
                .ok()
                .is_some_and(|st| st.app.has_focused_input());
            if matches!(
                key,
                Key::Named(
                    NamedKey::Backspace
                        | NamedKey::ArrowLeft
                        | NamedKey::ArrowRight
                        | NamedKey::Escape
                        | NamedKey::Enter
                )
            ) && focused_input
            {
                e.prevent_default();
            }
            let (dirty, cmds, wants_ime, focused_val) = {
                let Ok(mut st) = rt_c.try_borrow_mut() else {
                    return;
                };
                let theme = st.app.current_theme();
                let WebRuntime {
                    ref mut app,
                    ref mut text,
                    ..
                } = *st;
                let d = handle_ui_event(app, UiEvent::KeyDown { key, mods }, text, &theme).0;
                let cmds = std::mem::take(&mut st.app.pending_commands);
                let wants_ime = st.app.has_focused_input();
                let focused_val = st.app.focused_input_value().map(str::to_owned);
                (d, cmds, wants_ime, focused_val)
            };
            if from_ime || wants_ime {
                sync_ime_focus(&ime_c, &canvas_c, wants_ime, focused_val.as_deref(), false);
            }
            if !cmds.is_empty() {
                execute_host_commands(&win_c, &audio_c, cmds);
            }
            if dirty {
                schedule_frame(&rt_c);
            }
        }) as Box<dyn FnMut(_)>);
        let _ = window.add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // 5. Window resize, orientation change, and mobile visualViewport resize (soft keyboard / URL bar)
    {
        let rt_c = Rc::clone(rt);
        let cb = Closure::wrap(Box::new(move |_e: web_sys::Event| {
            schedule_frame(&rt_c);
        }) as Box<dyn FnMut(_)>);
        let _ = window.add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
        let _ = window
            .add_event_listener_with_callback("orientationchange", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    if let Ok(vv) = js_sys::Reflect::get(window.as_ref(), &JsValue::from_str("visualViewport"))
        && let Ok(vv_target) = vv.dyn_into::<web_sys::EventTarget>()
    {
        let rt_c = Rc::clone(rt);
        let cb = Closure::wrap(Box::new(move |_e: web_sys::Event| {
            schedule_frame(&rt_c);
        }) as Box<dyn FnMut(_)>);
        let _ = vv_target.add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // 7. Background-tab 0% CPU pause (`visibilitychange`)
    if let Some(document) = window.document() {
        let rt_c = Rc::clone(rt);
        let doc_c = document.clone();
        let cb = Closure::wrap(Box::new(move |_e: web_sys::Event| {
            if doc_c.hidden() {
                if let Ok(mut st) = rt_c.try_borrow_mut() {
                    st.last_ts_ms = None;
                }
                return;
            }
            if let Ok(mut st) = rt_c.try_borrow_mut() {
                st.last_ts_ms = None;
            }
            schedule_frame(&rt_c);
        }) as Box<dyn FnMut(_)>);
        let _ = document
            .add_event_listener_with_callback("visibilitychange", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // 8. Hash navigation
    {
        let rt_c = Rc::clone(rt);
        let win_c = window.clone();
        let cb = Closure::wrap(Box::new(move |_e: web_sys::HashChangeEvent| {
            if let Ok(hash) = win_c.location().hash()
                && let Some(room) = Room::from_hash(&hash)
                && let Ok(mut st) = rt_c.try_borrow_mut()
            {
                st.app.set_room(room, false);
                drop(st);
                schedule_frame(&rt_c);
            }
        }) as Box<dyn FnMut(_)>);
        let _ = window.add_event_listener_with_callback("hashchange", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}
