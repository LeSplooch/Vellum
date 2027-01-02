//! Offscreen headless GPU testing harness for rendering raw Vellum draw frames and driving
//! complete [`vellum_app::VellumApp`] lifecycles with deterministic pixel readback.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::Instant;

use image::{ImageFormat, ImageReader, RgbaImage};
use vellum_anim::AnimBank;
use vellum_app::{
    EventCtx, FrameCtx, InitCtx, VellumApp, WakeProxy, WindowAction, WindowActionQueue, WindowId,
};
use vellum_core::{
    A11yTree, Color, ColorScheme, Edges, FocusManager, InputState, Rect, Size, UiEvent,
};
use vellum_render::{BatchStats, DEFAULT_ATLAS_SIZE, DrawList, IconRegistry, Renderer, TextureAtlas};
use vellum_text::{FontConfig, TextEngine};
use vellum_theme::Theme;

/// Result of rendering a single frame via [`HeadlessHarness::render_frame`] or
/// [`HeadlessHarness::render_app`].
#[derive(Debug, Clone)]
pub struct RenderedFrame {
    /// Physical framebuffer width in pixels.
    pub width: u32,
    /// Physical framebuffer height in pixels.
    pub height: u32,
    /// Straight RGBA8 sRGB pixels (`width * height * 4` bytes, row-major top-to-bottom).
    pub rgba: Vec<u8>,
    /// CPU layout and display-list recording duration in milliseconds.
    pub cpu_ms: f64,
    /// GPU render pass + offscreen readback duration in milliseconds.
    pub gpu_ms: f64,
    /// Batching statistics reported by [`Renderer::last_batch_stats`].
    pub batch_stats: BatchStats,
    /// Live byte footprint of the recorded Structure-of-Arrays [`DrawList`].
    pub draw_list_bytes: usize,
    /// Total number of painter-order operations recorded in the [`DrawList`].
    pub draw_ops: usize,
}

impl RenderedFrame {
    /// Combined CPU + GPU frame duration in milliseconds.
    #[inline]
    pub fn total_ms(&self) -> f64 {
        self.cpu_ms + self.gpu_ms
    }

    /// Reads the RGBA8 pixel at `(x, y)`.
    ///
    /// # Panics
    /// Panics if `x >= self.width` or `y >= self.height`.
    #[inline]
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        assert!(
            x < self.width && y < self.height,
            "pixel ({x}, {y}) out of bounds for {}x{} frame",
            self.width,
            self.height
        );
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        [
            self.rgba[idx],
            self.rgba[idx + 1],
            self.rgba[idx + 2],
            self.rgba[idx + 3],
        ]
    }

    /// Counts pixels whose RGBA channels differ from `bg` by more than `tolerance` on any channel.
    pub fn non_background_pixel_count(&self, bg: Color, tolerance: u8) -> usize {
        let [br, bg_g, bb, ba] = bg.to_rgba8();
        self.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| {
                px[0].abs_diff(br) > tolerance
                    || px[1].abs_diff(bg_g) > tolerance
                    || px[2].abs_diff(bb) > tolerance
                    || px[3].abs_diff(ba) > tolerance
            })
            .count()
    }

    /// Computes the mean `[R, G, B]` channel values across all pixels in `0.0..=255.0`.
    pub fn mean_rgb(&self) -> [f32; 3] {
        let pixel_count = (self.width as usize).saturating_mul(self.height as usize);
        if pixel_count == 0 || self.rgba.len() < pixel_count * 4 {
            return [0.0, 0.0, 0.0];
        }
        let mut r_sum = 0u64;
        let mut g_sum = 0u64;
        let mut b_sum = 0u64;
        for px in self.rgba.as_chunks::<4>().0 {
            r_sum += u64::from(px[0]);
            g_sum += u64::from(px[1]);
            b_sum += u64::from(px[2]);
        }
        let denom = pixel_count as f64;
        [
            (r_sum as f64 / denom) as f32,
            (g_sum as f64 / denom) as f32,
            (b_sum as f64 / denom) as f32,
        ]
    }

    /// Saves this frame's RGBA pixels as a PNG image at `path`.
    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<(), String> {
        save_png(path, self.width, self.height, &self.rgba)
    }
}

/// Per-frame mutable context yielded to closures passed into [`HeadlessHarness::render_frame`].
pub struct HarnessFrame<'a> {
    pub viewport: Size,
    pub scale_factor: f32,
    pub insets: Edges,
    pub time_s: f64,
    pub dt: f32,
    pub draw: &'a mut DrawList,
    pub atlas: &'a mut TextureAtlas,
    pub text: &'a mut TextEngine,
    pub icons: &'a mut IconRegistry,
    pub theme: &'a mut Theme,
    pub input: &'a mut InputState,
    pub focus: &'a mut FocusManager,
    pub a11y: &'a mut A11yTree,
    pub anim: &'a mut AnimBank,
    clear_color: Option<Color>,
}

impl<'a> HarnessFrame<'a> {
    /// Full logical viewport rectangle `(0, 0, viewport.width, viewport.height)`.
    #[inline]
    pub const fn viewport_rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.viewport.width, self.viewport.height)
    }

    /// Safe interactive rectangle inset by `self.insets`.
    #[inline]
    pub fn safe_rect(&self) -> Rect {
        let w = (self.viewport.width - self.insets.left - self.insets.right).max(1.0);
        let h = (self.viewport.height - self.insets.top - self.insets.bottom).max(1.0);
        Rect::new(self.insets.left, self.insets.top, w, h)
    }

    /// Overrides the render pass clear color (defaults to `self.theme.palette.canvas`).
    #[inline]
    pub fn set_clear_color(&mut self, color: Color) {
        self.clear_color = Some(color);
    }

    /// Returns the effective clear color for this frame.
    #[inline]
    pub fn clear_color(&self) -> Color {
        self.clear_color.unwrap_or(self.theme.palette.canvas)
    }
}

/// Self-contained offscreen GPU rendering and testing harness for Vellum.
pub struct HeadlessHarness {
    renderer: Renderer,
    atlas: TextureAtlas,
    icons: IconRegistry,
    text: TextEngine,
    theme: Theme,
    draw_list: DrawList,
    input: InputState,
    focus: FocusManager,
    a11y: A11yTree,
    anim: AnimBank,
    viewport: Size,
    scale_factor: f32,
    time_s: f64,
    last_dt: f32,
    insets: Edges,
    focused: bool,
    system_color_scheme: ColorScheme,
    wake_proxy: WakeProxy,
    actions: WindowActionQueue,
    last_actions: Vec<WindowAction>,
    initialized_apps: HashSet<(usize, &'static str)>,
}

impl HeadlessHarness {
    /// Creates a headless harness at logical `width × height`, scale `1.0`,
    /// [`Theme::default()`] ([`Theme::jarvis_overdrive()`]), and system font discovery enabled.
    pub fn new(width: u32, height: u32) -> Self {
        Self::with_theme(width, height, Theme::default())
    }

    /// Creates a headless harness at logical `width × height` with `theme`, scale `1.0`,
    /// and system font discovery enabled.
    pub fn with_theme(width: u32, height: u32, theme: Theme) -> Self {
        Self::with_config(width, height, 1.0, theme, FontConfig::default())
    }

    /// Creates a headless harness with explicit logical size, scale factor, theme, and
    /// [`FontConfig`].
    pub fn with_config(
        width: u32,
        height: u32,
        scale: f32,
        theme: Theme,
        font_config: FontConfig,
    ) -> Self {
        Self::try_with_config(width, height, scale, theme, font_config)
            .expect("HeadlessHarness initialization failed")
    }

    /// Fallible variant of [`Self::with_config`] allowing callers to handle missing GPU adapters.
    pub fn try_with_config(
        width: u32,
        height: u32,
        scale: f32,
        theme: Theme,
        font_config: FontConfig,
    ) -> Result<Self, String> {
        Self::try_with_config_and_atlas(
            width,
            height,
            scale,
            theme,
            font_config,
            DEFAULT_ATLAS_SIZE,
        )
    }

    /// Fallible constructor with an explicit square texture atlas size.
    pub fn try_with_config_and_atlas(
        width: u32,
        height: u32,
        scale: f32,
        theme: Theme,
        font_config: FontConfig,
        atlas_size: u32,
    ) -> Result<Self, String> {
        let atlas_dim = atlas_size.clamp(256, 4096);
        let renderer = Renderer::new_headless(atlas_dim)?;
        let atlas = TextureAtlas::new(atlas_dim, atlas_dim);
        let icons = IconRegistry::new();
        let text = TextEngine::new(font_config);
        let viewport = Size::new(width.max(1) as f32, height.max(1) as f32);
        let scale_factor = if scale.is_finite() && scale > 0.0 {
            scale.max(0.1)
        } else {
            1.0
        };
        let system_color_scheme = theme.scheme;
        let draw_list = DrawList::new(viewport.width, viewport.height, scale_factor);

        Ok(Self {
            renderer,
            atlas,
            icons,
            text,
            theme,
            draw_list,
            input: InputState::new(),
            focus: FocusManager::new(),
            a11y: A11yTree::new(),
            anim: AnimBank::new(),
            viewport,
            scale_factor,
            time_s: 0.0,
            last_dt: 1.0 / 60.0,
            insets: Edges::ZERO,
            focused: true,
            system_color_scheme,
            wake_proxy: WakeProxy::noop(),
            actions: WindowActionQueue::new(),
            last_actions: Vec::new(),
            initialized_apps: HashSet::new(),
        })
    }

    /// Replaces the active [`Theme`] and updates the harness's color scheme accordingly.
    pub fn set_theme(&mut self, theme: Theme) {
        self.system_color_scheme = theme.scheme;
        self.theme = theme;
    }

    /// Updates logical viewport dimensions and display scale factor.
    pub fn resize(&mut self, width: u32, height: u32, scale: f32) {
        self.viewport = Size::new(width.max(1) as f32, height.max(1) as f32);
        if scale.is_finite() && scale > 0.0 {
            self.scale_factor = scale.max(0.1);
        }
    }

    /// Advances virtual clock time by `dt_s` seconds and steps all active springs in [`AnimBank`].
    pub fn advance_time(&mut self, dt_s: f32) {
        let dt = if dt_s.is_finite() {
            dt_s.max(0.0)
        } else {
            0.0
        };
        self.time_s += f64::from(dt);
        self.last_dt = dt;
        let _ = self.anim.step_all(dt, self.theme.reduced_motion);
    }

    /// Returns the physical pixel `(width, height)` produced for the current viewport and scale.
    #[inline]
    pub fn physical_size(&self) -> (u32, u32) {
        let w = (self.viewport.width * self.scale_factor)
            .round()
            .max(1.0) as u32;
        let h = (self.viewport.height * self.scale_factor)
            .round()
            .max(1.0) as u32;
        (w, h)
    }

    #[inline]
    pub fn viewport(&self) -> Size {
        self.viewport
    }

    #[inline]
    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    #[inline]
    pub fn time_s(&self) -> f64 {
        self.time_s
    }

    #[inline]
    pub fn insets(&self) -> Edges {
        self.insets
    }

    #[inline]
    pub fn set_insets(&mut self, insets: Edges) {
        self.insets = insets;
    }

    #[inline]
    pub fn renderer(&self) -> &Renderer {
        &self.renderer
    }

    /// Mutable access to the GPU [`Renderer`] (e.g. for registering custom WGSL render passes).
    #[inline]
    pub fn renderer_mut(&mut self) -> &mut Renderer {
        &mut self.renderer
    }

    #[inline]
    pub fn atlas(&self) -> &TextureAtlas {
        &self.atlas
    }

    #[inline]
    pub fn atlas_mut(&mut self) -> &mut TextureAtlas {
        &mut self.atlas
    }

    #[inline]
    pub fn icons(&self) -> &IconRegistry {
        &self.icons
    }

    #[inline]
    pub fn icons_mut(&mut self) -> &mut IconRegistry {
        &mut self.icons
    }

    #[inline]
    pub fn text(&self) -> &TextEngine {
        &self.text
    }

    #[inline]
    pub fn text_mut(&mut self) -> &mut TextEngine {
        &mut self.text
    }

    #[inline]
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    #[inline]
    pub fn theme_mut(&mut self) -> &mut Theme {
        &mut self.theme
    }

    #[inline]
    pub fn input(&self) -> &InputState {
        &self.input
    }

    #[inline]
    pub fn input_mut(&mut self) -> &mut InputState {
        &mut self.input
    }

    #[inline]
    pub fn focus(&self) -> &FocusManager {
        &self.focus
    }

    #[inline]
    pub fn focus_mut(&mut self) -> &mut FocusManager {
        &mut self.focus
    }

    #[inline]
    pub fn a11y(&self) -> &A11yTree {
        &self.a11y
    }

    #[inline]
    pub fn anim(&self) -> &AnimBank {
        &self.anim
    }

    #[inline]
    pub fn anim_mut(&mut self) -> &mut AnimBank {
        &mut self.anim
    }

    /// Window actions queued during the most recent [`Self::render_app`] invocation.
    #[inline]
    pub fn last_actions(&self) -> &[WindowAction] {
        &self.last_actions
    }

    /// Clears tracked `VellumApp::init` registrations so the next [`Self::render_app`] call
    /// invokes [`VellumApp::init`] again.
    pub fn reset_app_init(&mut self) {
        self.initialized_apps.clear();
    }

    /// Records a single frame via `f`, renders it offscreen on the GPU via
    /// [`Renderer::render_headless_rgba`], and returns the pixels and timing/batching metrics.
    pub fn render_frame(&mut self, f: impl FnOnce(&mut HarnessFrame<'_>)) -> RenderedFrame {
        self.a11y.clear();
        self.focus.begin_frame();
        self.draw_list
            .reset(self.viewport.width, self.viewport.height, self.scale_factor);
        self.draw_list.set_time(self.time_s as f32);

        let t_cpu = Instant::now();
        let clear_color = {
            let mut frame = HarnessFrame {
                viewport: self.viewport,
                scale_factor: self.scale_factor,
                insets: self.insets,
                time_s: self.time_s,
                dt: self.last_dt,
                draw: &mut self.draw_list,
                atlas: &mut self.atlas,
                text: &mut self.text,
                icons: &mut self.icons,
                theme: &mut self.theme,
                input: &mut self.input,
                focus: &mut self.focus,
                a11y: &mut self.a11y,
                anim: &mut self.anim,
                clear_color: None,
            };
            f(&mut frame);
            frame.clear_color()
        };
        let cpu_ms = t_cpu.elapsed().as_secs_f64() * 1000.0;

        self.submit_headless(clear_color, cpu_ms)
    }

    /// Drives a [`VellumApp`] through `init` (once on first call for that app instance),
    /// dispatches every event in `events` via [`VellumApp::on_event`], renders via
    /// [`VellumApp::render`], and reads back the rendered RGBA8 pixels.
    pub fn render_app<A: VellumApp>(
        &mut self,
        app: &mut A,
        events: &[UiEvent],
    ) -> RenderedFrame {
        let app_key = (app as *const A as usize, std::any::type_name::<A>());
        if self.initialized_apps.insert(app_key) {
            let mut init_ctx = InitCtx {
                wake_proxy: &self.wake_proxy,
                renderer: &mut self.renderer,
                atlas: &mut self.atlas,
                text: &mut self.text,
                icons: &mut self.icons,
                theme: &mut self.theme,
            };
            app.init(&mut init_ctx);
        }

        for ev in events {
            match ev {
                UiEvent::ThemeChanged(scheme) => {
                    self.system_color_scheme = *scheme;
                    app.on_theme_changed(*scheme);
                }
                UiEvent::FocusChanged(focused) => {
                    self.focused = *focused;
                }
                UiEvent::Resized {
                    width,
                    height,
                    scale_factor,
                } if *width > 0.0 && *height > 0.0 => {
                    self.viewport = Size::new(*width, *height);
                    if scale_factor.is_finite() && *scale_factor > 0.0 {
                        self.scale_factor = scale_factor.max(0.1);
                    }
                }
                _ => {}
            }
            self.input.push(ev.clone());
            let mut event_ctx = EventCtx::new(
                WindowId::PRIMARY,
                &mut self.input,
                &mut self.focus,
                &mut self.theme,
                &self.wake_proxy,
                &mut self.actions,
            );
            let _ = app.on_event(ev.clone(), &mut event_ctx);
        }

        self.a11y.clear();
        self.focus.begin_frame();
        self.draw_list
            .reset(self.viewport.width, self.viewport.height, self.scale_factor);
        self.draw_list.set_time(self.time_s as f32);

        let t_cpu = Instant::now();
        let output = {
            let mut ctx = FrameCtx::new(
                WindowId::PRIMARY,
                self.viewport,
                self.scale_factor,
                self.insets,
                self.time_s,
                self.last_dt,
                self.focused,
                self.system_color_scheme,
                self.theme.reduced_motion,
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
            );
            app.render(&mut ctx);
            if ctx.atlas.overflowed {
                ctx.atlas.clear();
                app.on_atlas_reset(ctx.atlas);
                ctx.draw
                    .reset(self.viewport.width, self.viewport.height, self.scale_factor);
                ctx.draw.set_time(self.time_s as f32);
                app.render(&mut ctx);
            }
            ctx.output()
        };
        let cpu_ms = t_cpu.elapsed().as_secs_f64() * 1000.0;

        let _ = self.input.drain();
        self.last_actions = self.actions.drain();

        self.submit_headless(output.clear_color, cpu_ms)
    }

    fn submit_headless(&mut self, clear_color: Color, cpu_ms: f64) -> RenderedFrame {
        let (phys_w, phys_h) = self.physical_size();
        let draw_list_bytes = self.draw_list.memory_bytes();
        let draw_ops = self.draw_list.len();

        let t_gpu = Instant::now();
        let rgba = self
            .renderer
            .render_headless_rgba(
                phys_w,
                phys_h,
                self.scale_factor,
                clear_color,
                &self.draw_list,
                &mut self.atlas,
                self.time_s as f32,
            )
            .expect("Renderer::render_headless_rgba failed");
        let gpu_ms = t_gpu.elapsed().as_secs_f64() * 1000.0;
        let batch_stats = self.renderer.last_batch_stats();

        RenderedFrame {
            width: phys_w,
            height: phys_h,
            rgba,
            cpu_ms,
            gpu_ms,
            batch_stats,
            draw_list_bytes,
            draw_ops,
        }
    }
}

/// Encodes straight RGBA8 pixels (`width * height * 4` bytes) to a PNG file at `path`,
/// creating parent directories automatically if needed.
pub fn save_png(
    path: impl AsRef<Path>,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| format!("PNG dimensions overflow: {width}x{height}"))?;
    if rgba.len() != expected {
        return Err(format!(
            "RGBA buffer length mismatch for {width}x{height}: expected {expected} bytes, got {}",
            rgba.len()
        ));
    }
    let path = path.as_ref();
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating parent directory {}: {e}", parent.display()))?;
    }
    let img = RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| format!("Invalid RGBA image buffer for {width}x{height}"))?;
    img.save_with_format(path, ImageFormat::Png)
        .map_err(|e| format!("Failed writing PNG {}: {e}", path.display()))
}

/// Loads a PNG image from `path` and returns `(width, height, rgba_bytes)` as straight RGBA8.
pub fn load_png(path: impl AsRef<Path>) -> Result<(u32, u32, Vec<u8>), String> {
    let path = path.as_ref();
    let reader = ImageReader::open(path)
        .map_err(|e| format!("Failed opening PNG {}: {e}", path.display()))?
        .with_guessed_format()
        .map_err(|e| format!("Failed detecting image format for {}: {e}", path.display()))?;
    let decoded = reader
        .decode()
        .map_err(|e| format!("Failed decoding PNG {}: {e}", path.display()))?;
    let rgba = decoded.to_rgba8();
    Ok((rgba.width(), rgba.height(), rgba.into_raw()))
}
