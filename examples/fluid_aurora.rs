//! Vellum Interactive Curl-Vortex Fluid & Aurora Particle Lab (`CustomDrawPass` + `ParticlePool`).
//!
//! Demonstrates:
//! - Multi-octave domain-warped FBM curl-fluid custom WGSL `CustomDrawPass` with 8 live
//!   pointer-injected spin vortices that swirl and decay smoothly
//! - Vellum `ParticlePool` sparkles & bursts composited in painter's Z-order on top of the fluid
//! - Live turbulence & energy sliders, 4 fluid palettes (`1`–`4`), twin-vortex burst (`B`),
//!   and freeze/resume (`Space`)
//!
//! Run with:
//! `cargo run -p vellum --example fluid_aurora`

use bytemuck::{Pod, Zeroable};
use vellum::prelude::*;

const FLUID_WGSL: &str = r#"
struct FluidUniforms {
    rect: vec4<f32>,
    vp_time: vec4<f32>,
    params: vec4<f32>,
    primary_rgb: vec4<f32>,
    gold_rgb: vec4<f32>,
    bg_rgb: vec4<f32>,
    vortices: array<vec4<f32>, 8>,
};

@group(0) @binding(0) var<uniform> u: FluidUniforms;

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VertexOut {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let c = corners[vid];
    let wp = u.rect.xy + c * u.rect.zw;
    let ndc = vec2<f32>(
        (wp.x / max(u.vp_time.x, 1.0)) * 2.0 - 1.0,
        1.0 - (wp.y / max(u.vp_time.y, 1.0)) * 2.0,
    );
    var out: VertexOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = c;
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

fn fbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var v = 0.0;
    var amp = 0.52;
    let rot = mat2x2<f32>(0.80, -0.60, 0.60, 0.80);
    for (var i = 0; i < 4; i = i + 1) {
        v += amp * noise(p);
        p = rot * p * 2.04 + vec2<f32>(1.7, 9.2);
        amp *= 0.50;
    }
    return v;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let aspect = max(u.rect.z, 1.0) / max(u.rect.w, 1.0);
    let t = u.vp_time.w;
    let pal = u.params.x;
    let turb = clamp(u.params.y, 0.35, 2.2);
    let energy = clamp(u.params.z, 0.4, 1.8);

    var q = vec2<f32>((in.uv.x - 0.5) * aspect, in.uv.y - 0.5);
    var vortex_glow = 0.0;

    for (var i = 0; i < 8; i = i + 1) {
        let v = u.vortices[i];
        let strength = v.z;
        if (strength > 0.005) {
            let vc = vec2<f32>((v.x - 0.5) * aspect, v.y - 0.5);
            let d = q - vc;
            let r2 = dot(d, d);
            let falloff = exp(-r2 * 13.0) * strength;
            let ang = falloff * 2.8 * v.w;
            let ca = cos(ang);
            let sa = sin(ang);
            q = vc + vec2<f32>(d.x * ca - d.y * sa, d.x * sa + d.y * ca);
            vortex_glow += exp(-r2 * 22.0) * strength;
        }
    }

    let p = q * (2.6 * turb);
    let warp1 = vec2<f32>(
        fbm(p + vec2<f32>(t * 0.22, -t * 0.16)),
        fbm(p + vec2<f32>(-t * 0.18 + 5.2, t * 0.24 + 1.3)),
    );
    let warp2 = vec2<f32>(
        fbm(p + 2.4 * warp1 + vec2<f32>(1.7 + t * 0.15, 9.2 - t * 0.12)),
        fbm(p + 2.4 * warp1 + vec2<f32>(8.3 - t * 0.14, 2.8 + t * 0.17)),
    );
    let f = fbm(p + 2.1 * warp2);
    let ridge = pow(clamp(1.0 - abs(f * 2.0 - 1.0), 0.0, 1.0), 2.3) * energy;
    let curl = clamp(length(warp2) * 0.95, 0.0, 1.0);
    let vglow = clamp(vortex_glow, 0.0, 1.0);

    var col = vec3<f32>(0.0);
    if (pal < 0.5) {
        let c0 = u.bg_rgb.xyz * 0.9;
        let c1 = u.primary_rgb.xyz * 0.85;
        let c2 = u.gold_rgb.xyz;
        let c3 = mix(u.primary_rgb.xyz, vec3<f32>(1.0, 0.96, 0.92), 0.58);
        let lines = smoothstep(0.84, 0.97, abs(sin((f + curl) * 18.0)));
        col = mix(c0, c1, smoothstep(0.18, 0.65, f));
        col = mix(col, c2, clamp(ridge * 0.72, 0.0, 1.0));
        col = mix(col, c3, clamp(smoothstep(0.58, 0.98, curl) * 0.42 + vglow * (0.24 + 0.42 * ridge), 0.0, 0.85));
        col += c2 * (lines * 0.22);
    } else if (pal < 1.5) {
        let c0 = vec3<f32>(0.025, 0.045, 0.06);
        let c1 = vec3<f32>(0.06, 0.58, 0.72);
        let c2 = vec3<f32>(0.24, 0.92, 1.00);
        let c3 = vec3<f32>(1.00, 0.72, 0.20);
        col = mix(c0, c1, smoothstep(0.15, 0.62, f));
        col = mix(col, c2, clamp(ridge * 0.76, 0.0, 1.0));
        col = mix(col, c3, clamp(smoothstep(0.62, 0.98, curl) * 0.44 + vglow * (0.24 + 0.42 * ridge), 0.0, 0.88));
    } else if (pal < 2.5) {
        let c0 = vec3<f32>(0.04, 0.025, 0.065);
        let c1 = vec3<f32>(0.50, 0.22, 0.86);
        let c2 = vec3<f32>(0.82, 0.54, 1.00);
        let c3 = vec3<f32>(1.00, 0.76, 0.28);
        let lines = smoothstep(0.84, 0.97, abs(sin((f + curl) * 20.0)));
        col = mix(c0, c1, smoothstep(0.18, 0.65, f));
        col = mix(col, c2, clamp(ridge * 0.68, 0.0, 1.0));
        col += c3 * (lines * 0.34 + vglow * (0.24 + 0.38 * ridge));
    } else {
        let c0 = vec3<f32>(0.055, 0.038, 0.025);
        let c1 = vec3<f32>(0.88, 0.40, 0.12);
        let c2 = vec3<f32>(1.00, 0.72, 0.22);
        let c3 = vec3<f32>(1.00, 0.94, 0.76);
        col = mix(c0, c1, smoothstep(0.18, 0.64, f));
        col = mix(col, c2, clamp(ridge * 0.74, 0.0, 1.0));
        col = mix(col, c3, clamp(smoothstep(0.62, 0.98, curl) * 0.42 + vglow * (0.24 + 0.40 * ridge), 0.0, 0.86));
    }

    let vig = 1.0 - 0.18 * dot(in.uv - vec2<f32>(0.5), in.uv - vec2<f32>(0.5));
    return vec4<f32>(clamp(col * vig, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct FluidPayload {
    anim_time: f32,
    palette_id: f32,
    turbulence: f32,
    energy: f32,
    primary_rgb: [f32; 4],
    gold_rgb: [f32; 4],
    bg_rgb: [f32; 4],
    vortices: [[f32; 4]; 8],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct FluidUniformsGpu {
    rect: [f32; 4],
    vp_time: [f32; 4],
    params: [f32; 4],
    primary_rgb: [f32; 4],
    gold_rgb: [f32; 4],
    bg_rgb: [f32; 4],
    vortices: [[f32; 4]; 8],
}

struct FluidPass {
    pipeline: Option<wgpu::RenderPipeline>,
    format: Option<wgpu::TextureFormat>,
    uniform_buf: Option<wgpu::Buffer>,
    bind_group: Option<wgpu::BindGroup>,
}

impl FluidPass {
    fn new() -> Self {
        Self {
            pipeline: None,
            format: None,
            uniform_buf: None,
            bind_group: None,
        }
    }

    fn ensure_pipeline(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        if self.pipeline.is_some() && self.format == Some(format) {
            return;
        }
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("example_fluid_wgsl"),
            source: wgpu::ShaderSource::Wgsl(FLUID_WGSL.into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("example_fluid_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("example_fluid_ubuf"),
            size: std::mem::size_of::<FluidUniformsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("example_fluid_bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("example_fluid_pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("example_fluid_pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        self.pipeline = Some(pipeline);
        self.format = Some(format);
        self.uniform_buf = Some(uniform_buf);
        self.bind_group = Some(bind_group);
    }
}

impl CustomDrawPass for FluidPass {
    fn prepare(&mut self, ctx: &CustomPrepareContext<'_>) {
        self.ensure_pipeline(ctx.device, ctx.format);
        let (Some(ubuf), Some(item)) = (&self.uniform_buf, ctx.items.last()) else {
            return;
        };
        if item.payload.len() != std::mem::size_of::<FluidPayload>() {
            return;
        }
        let p = *bytemuck::from_bytes::<FluidPayload>(item.payload);
        let gpu = FluidUniformsGpu {
            rect: item.rect,
            vp_time: [ctx.viewport[0], ctx.viewport[1], ctx.time, p.anim_time],
            params: [p.palette_id, p.turbulence, p.energy, 0.0],
            primary_rgb: p.primary_rgb,
            gold_rgb: p.gold_rgb,
            bg_rgb: p.bg_rgb,
            vortices: p.vortices,
        };
        ctx.queue.write_buffer(ubuf, 0, bytemuck::bytes_of(&gpu));
    }

    fn draw(&mut self, ctx: &mut CustomDrawContext<'_, '_>) {
        if let (Some(pipeline), Some(bg)) = (&self.pipeline, &self.bind_group) {
            ctx.render_pass.set_pipeline(pipeline);
            ctx.render_pass.set_bind_group(0, bg, &[]);
            ctx.render_pass.draw(0..6, 0..1);
        }
    }
}

const PALETTES: [&str; 4] = ["CRIMSON CORE", "JARVIS ICE", "CYBER VIOLET", "SOLAR AMBER"];

struct FluidAuroraApp {
    pass_id: Option<CustomPipelineId>,
    palette_idx: usize,
    anim_time: f32,
    playing: bool,
    dragging: bool,
    pointer: Point,
    vortices: [[f32; 4]; 8],
    next_vortex: usize,
    particles: ParticlePool,
    turb_slider: SliderState,
    energy_slider: SliderState,
    canvas_rect: Rect,
    turb_rect: Rect,
    energy_rect: Rect,
    pal_rects: [Rect; 4],
    burst_rect: Rect,
    play_rect: Rect,
}

impl FluidAuroraApp {
    fn new() -> Self {
        let mut app = Self {
            pass_id: None,
            palette_idx: 2,
            anim_time: 2.4,
            playing: true,
            dragging: false,
            pointer: Point::new(-1.0, -1.0),
            vortices: [[0.0; 4]; 8],
            next_vortex: 0,
            particles: ParticlePool::new(220),
            turb_slider: SliderState::new(0.45),
            energy_slider: SliderState::new(0.36),
            canvas_rect: Rect::ZERO,
            turb_rect: Rect::ZERO,
            energy_rect: Rect::ZERO,
            pal_rects: [Rect::ZERO; 4],
            burst_rect: Rect::ZERO,
            play_rect: Rect::ZERO,
        };
        app.vortices[0] = [0.34, 0.44, 0.92, 1.0];
        app.vortices[1] = [0.66, 0.56, 0.92, -1.0];
        app.next_vortex = 2;
        app
    }

    fn active_theme(&self) -> Theme {
        match self.palette_idx % 4 {
            0 => Theme::jarvis_overdrive(),
            1 => Theme::jarvis_calm(),
            2 => Theme::jarvis_ai_active(),
            _ => Theme::jarvis_elevated(),
        }
    }

    fn inject_vortex(&mut self, pos: Point, spin: f32, reduced_motion: bool) {
        if self.canvas_rect.is_empty() {
            return;
        }
        let u = ((pos.x - self.canvas_rect.x) / self.canvas_rect.w).clamp(0.02, 0.98);
        let v = ((pos.y - self.canvas_rect.y) / self.canvas_rect.h).clamp(0.02, 0.98);
        self.vortices[self.next_vortex] = [u, v, 1.0, spin];
        self.next_vortex = (self.next_vortex + 1) % 8;
        let theme = self.active_theme();
        self.particles
            .emit_sparkle_burst(pos.x, pos.y, theme.palette.warning, 14, reduced_motion);
    }

    fn trigger_twin_burst(&mut self, reduced_motion: bool) {
        if self.canvas_rect.is_empty() {
            return;
        }
        let left = Point::new(
            self.canvas_rect.x + self.canvas_rect.w * 0.34,
            self.canvas_rect.y + self.canvas_rect.h * 0.45,
        );
        let right = Point::new(
            self.canvas_rect.x + self.canvas_rect.w * 0.66,
            self.canvas_rect.y + self.canvas_rect.h * 0.55,
        );
        self.inject_vortex(left, 1.0, reduced_motion);
        self.inject_vortex(right, -1.0, reduced_motion);
    }
}

impl VellumApp for FluidAuroraApp {
    fn init(&mut self, ctx: &mut InitCtx<'_>) {
        self.pass_id = Some(ctx.renderer.custom_pipelines_mut().register(FluidPass::new()));
        *ctx.theme = self.active_theme();
    }

    fn on_event(&mut self, event: UiEvent, ctx: &mut EventCtx<'_>) -> bool {
        if handle_slider_event(&event, self.turb_rect, &SliderConfig::default(), &mut self.turb_slider)
            || handle_slider_event(
                &event,
                self.energy_rect,
                &SliderConfig::default(),
                &mut self.energy_slider,
            )
        {
            return true;
        }
        match event {
            UiEvent::PointerMove { x, y } => {
                self.pointer = Point::new(x, y);
                if self.dragging && self.canvas_rect.contains(x, y) {
                    let spin = if self.next_vortex.is_multiple_of(2) {
                        1.0
                    } else {
                        -1.0
                    };
                    self.inject_vortex(Point::new(x, y), spin, false);
                }
                true
            }
            UiEvent::PointerDown {
                x,
                y,
                button: MouseButton::Left,
            } => {
                self.pointer = Point::new(x, y);
                for (i, r) in self.pal_rects.iter().enumerate() {
                    if r.contains(x, y) {
                        self.palette_idx = i;
                        self.trigger_twin_burst(false);
                        return true;
                    }
                }
                if self.burst_rect.contains(x, y) {
                    self.trigger_twin_burst(false);
                    return true;
                }
                if self.play_rect.contains(x, y) {
                    self.playing = !self.playing;
                    return true;
                }
                if self.canvas_rect.contains(x, y) {
                    self.dragging = true;
                    self.inject_vortex(Point::new(x, y), 1.0, false);
                    return true;
                }
                false
            }
            UiEvent::PointerUp {
                button: MouseButton::Left,
                ..
            } => {
                self.dragging = false;
                true
            }
            UiEvent::KeyDown { key, .. } => match key {
                Key::Character(ref s) if s == "1" => {
                    self.palette_idx = 0;
                    true
                }
                Key::Character(ref s) if s == "2" => {
                    self.palette_idx = 1;
                    true
                }
                Key::Character(ref s) if s == "3" => {
                    self.palette_idx = 2;
                    true
                }
                Key::Character(ref s) if s == "4" => {
                    self.palette_idx = 3;
                    true
                }
                Key::Character(ref s) if s.eq_ignore_ascii_case("b") => {
                    self.trigger_twin_burst(false);
                    true
                }
                Key::Named(NamedKey::Space) => {
                    self.playing = !self.playing;
                    true
                }
                Key::Named(NamedKey::Escape) => {
                    ctx.request_exit();
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn render(&mut self, ctx: &mut FrameCtx<'_>) {
        let dt = ctx.dt.clamp(0.001, 0.05);
        if self.playing && !ctx.reduced_motion {
            self.anim_time += dt;
            for v in &mut self.vortices {
                v[2] = (v[2] * (-dt * 0.24).exp()).max(0.0);
            }
            // Keep subtle orbiting twin vortices alive if the user hasn't stirred recently
            if self.vortices.iter().all(|v| v[2] < 0.12) {
                let a = self.anim_time * 0.45;
                self.vortices[0] = [0.5 + 0.22 * a.cos(), 0.5 + 0.18 * a.sin(), 0.72, 1.0];
                self.vortices[1] = [0.5 - 0.22 * a.cos(), 0.5 - 0.18 * a.sin(), 0.72, -1.0];
            }
            ctx.request_animation();
        }
        if self.particles.step(dt, ctx.reduced_motion) {
            ctx.request_animation();
        }

        let theme = self.active_theme();
        *ctx.theme = theme.clone();
        ctx.set_clear_color(theme.palette.canvas);

        let safe = ctx.safe_rect();
        draw_hud_top_rail(
            ctx.draw,
            Rect::new(safe.x, safe.y, safe.w, 3.0),
            theme.palette.primary,
            theme.palette.warning,
            self.anim_time,
            self.playing && !ctx.reduced_motion,
        );

        let pad = 16.0;
        let dock_h = 92.0;
        let panel_rect = Rect::new(
            safe.x + pad,
            safe.y + 14.0,
            (safe.w - pad * 2.0).max(320.0),
            (safe.h - dock_h - 40.0).max(240.0),
        );
        let dock_rect = Rect::new(panel_rect.x, panel_rect.bottom() + 12.0, panel_rect.w, dock_h);

        let inner = draw_hud_panel(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            panel_rect,
            &HudPanelConfig {
                title: "CURL-VORTEX FLUID & AURORA LAB // CLICK OR DRAG TO STIR VORTICES",
                left_anchor_bar: true,
                right_anchor_bar: true,
                ..Default::default()
            },
        );
        self.canvas_rect = inner;

        if let Some(pid) = self.pass_id {
            let payload = FluidPayload {
                anim_time: self.anim_time,
                palette_id: self.palette_idx as f32,
                turbulence: 0.45 + self.turb_slider.value * 1.55,
                energy: 0.55 + self.energy_slider.value * 1.05,
                primary_rgb: theme.palette.primary.to_linear(),
                gold_rgb: theme.palette.warning.to_linear(),
                bg_rgb: theme.palette.canvas.to_linear(),
                vortices: self.vortices,
            };
            ctx.draw.push_clip(inner);
            ctx.draw.push_custom(pid, inner, bytemuck::bytes_of(&payload));
            ctx.draw.pop_clip();
        }

        // Particles + HUD brackets composited on top of live WGSL fluid!
        draw_particles(ctx.draw, &self.particles, Some(inner));
        draw_hud_brackets(
            ctx.draw,
            inner.inset(8.0),
            18.0,
            2.0,
            theme.palette.warning.with_alpha(0.88),
            Some(theme.palette.primary),
        );
        let active_vortices = self.vortices.iter().filter(|v| v[2] > 0.05).count();
        let hud_txt = format!(
            "{}  ·  {} ACTIVE VORTICES  ·  {} PARTICLES",
            PALETTES[self.palette_idx],
            active_vortices,
            self.particles.active().len()
        );
        draw_hud_badge(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            Point::new(inner.x + 18.0, inner.y + 18.0),
            &hud_txt,
            theme.palette.warning,
            Some(CoreIcon::Sparkles),
        );

        // Bottom Chamfered Control Dock
        ctx.draw.chamfer_rect(
            dock_rect,
            10.0,
            theme.palette.card.with_alpha(0.92),
            1.0,
            theme.palette.primary.with_alpha(0.54),
            ChamferMask::DIAGONAL,
        );
        let mut x = dock_rect.x + 16.0;
        let btn_y = dock_rect.y + 30.0;
        let mut any_hover = false;

        let lbl_st = TextStyle::sans_bold(theme.sp(10.0), theme.palette.ink_muted)
            .with_letter_spacing(1.0);
        ctx.text
            .draw(ctx.draw, ctx.atlas, "AURORA PALETTE (1-4)", x, dock_rect.y + 11.0, None, lbl_st);
        for (i, label) in PALETTES.iter().enumerate() {
            self.pal_rects[i] = Rect::new(x, btn_y, 118.0, 34.0);
            let hovered = self.pal_rects[i].contains(self.pointer.x, self.pointer.y);
            any_hover |= hovered;
            draw_hud_button(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                ctx.icons,
                &theme,
                self.pal_rects[i],
                label,
                &HudButtonConfig {
                    active: self.palette_idx == i,
                    hovered,
                    bottom_indicator: true,
                    font_size: 9.8,
                    ..Default::default()
                },
            );
            x += 126.0;
        }

        x += 10.0;
        let slider_w = ((dock_rect.right() - x - 246.0) * 0.5).clamp(110.0, 210.0);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &format!("TURBULENCE ({:.2})", 0.45 + self.turb_slider.value * 1.55),
            x,
            dock_rect.y + 11.0,
            None,
            lbl_st,
        );
        self.turb_rect = Rect::new(x, btn_y + 5.0, slider_w, 24.0);
        draw_slider(
            ctx.draw,
            &theme,
            self.turb_rect,
            self.turb_slider.value,
            self.turb_slider.hovered,
            self.turb_slider.dragging,
            false,
        );

        let ex = x + slider_w + 16.0;
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &format!("ENERGY ({:.2})", 0.55 + self.energy_slider.value * 1.05),
            ex,
            dock_rect.y + 11.0,
            None,
            lbl_st,
        );
        self.energy_rect = Rect::new(ex, btn_y + 5.0, slider_w, 24.0);
        draw_slider(
            ctx.draw,
            &theme,
            self.energy_rect,
            self.energy_slider.value,
            self.energy_slider.hovered,
            self.energy_slider.dragging,
            false,
        );

        self.play_rect = Rect::new(dock_rect.right() - 108.0, btn_y, 92.0, 34.0);
        self.burst_rect = Rect::new(self.play_rect.x - 108.0, btn_y, 100.0, 34.0);
        let bh = self.burst_rect.contains(self.pointer.x, self.pointer.y);
        let ph = self.play_rect.contains(self.pointer.x, self.pointer.y);
        any_hover |= bh || ph;
        draw_hud_button(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            self.burst_rect,
            "BURST (B)",
            &HudButtonConfig {
                hovered: bh,
                icon: Some(CoreIcon::Sparkles),
                accent_override: Some(theme.palette.warning),
                font_size: 10.0,
                ..Default::default()
            },
        );
        draw_hud_button(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            self.play_rect,
            if self.playing { "FREEZE" } else { "FLOW" },
            &HudButtonConfig {
                active: self.playing,
                hovered: ph,
                icon: Some(if self.playing {
                    CoreIcon::Pause
                } else {
                    CoreIcon::Play
                }),
                font_size: 10.0,
                ..Default::default()
            },
        );

        if any_hover || self.canvas_rect.contains(self.pointer.x, self.pointer.y) {
            ctx.set_cursor(CursorKind::Pointer);
        }
    }
}

fn main() -> Result<(), AppError> {
    let config = AppConfig::new("Vellum — Curl-Vortex Fluid & Aurora Lab")
        .with_initial_size(Size::new(1280.0, 760.0));
    run_desktop(config, FluidAuroraApp::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn dump_ppm(dir: &str, name: &str, w: u32, h: u32, rgba: &[u8]) {
        let _ = std::fs::create_dir_all(dir);
        let mut buf = format!("P6\n{w} {h}\n255\n").into_bytes();
        buf.reserve((w * h * 3) as usize);
        for px in rgba.chunks_exact(4) {
            buf.extend_from_slice(&px[..3]);
        }
        let _ = std::fs::write(std::path::Path::new(dir).join(format!("{name}.ppm")), buf);
    }

    #[test]
    fn fluid_aurora_renders_custom_pass_and_particles_headlessly() {
        let cfg = AppConfig::new("Fluid Aurora Test")
            .with_initial_size(Size::new(1280.0, 760.0))
            .with_atlas_size(1024);
        let mut runner =
            HeadlessRunner::new(cfg, FluidAuroraApp::new(), WakeProxy::noop()).expect("runner");
        let t0 = Instant::now();
        let frame = runner
            .step_frame(WindowId::PRIMARY, 0.016, t0, true)
            .expect("frame");
        assert!(frame.rendered);
        assert_eq!(runner.renderer.last_batch_stats().custom_draws, 1);
        let rgba = frame.rgba.expect("rgba");
        assert_eq!(rgba.len(), 1280 * 760 * 4);

        if let Ok(dir) = std::env::var("VELLUM_DUMP_MEDIA_DIR")
            && !dir.trim().is_empty()
        {
            let dir = dir.trim();
            runner.app.trigger_twin_burst(false);
            for f in 0..36u32 {
                if f == 12 {
                    runner.app.palette_idx = 1;
                    runner.app.trigger_twin_burst(false);
                } else if f == 24 {
                    runner.app.palette_idx = 0;
                    runner.app.trigger_twin_burst(false);
                }
                runner.dirty = true;
                let fr = runner
                    .step_frame(
                        WindowId::PRIMARY,
                        0.075,
                        t0 + Duration::from_millis(u64::from(f) * 75),
                        true,
                    )
                    .expect("anim");
                let px = fr.rgba.expect("rgba");
                if f == 3 {
                    dump_ppm(dir, "demo_fluid_aurora", 1280, 760, &px);
                }
                dump_ppm(dir, &format!("fluid_{f:03}"), 1280, 760, &px);
            }
        }
    }
}
