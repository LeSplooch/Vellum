//! Vellum Real-Time 3D PBR Raymarched CAD & Sculpting Viewport (`CustomDrawPass`).
//!
//! Demonstrates:
//! - Interleaving a custom `wgpu::RenderPipeline` WGSL raymarcher at an exact painter Z layer
//!   inside Vellum's `DrawList` with automatic hardware scissor clipping and state restoration
//! - Z-ordered Vellum HUD overlays (`draw_hud_brackets`, 360° FX Mode 9 `draw_progress_ring`,
//!   chamfered camera telemetry badges) composited directly on top of the live 3D shader
//! - Theme-synchronized 3D studio lighting across Space-JARVIS moods + Daylight Paper
//! - Interactive drag-to-orbit camera, mouse-wheel zoom, 3 procedural 3D scenes (`1`–`3`),
//!   4 PBR materials (`Q`/`W`/`E`/`R`), and live surface roughness slider
//!
//! Run with:
//! `cargo run -p vellum --example raymarch_3d`

use bytemuck::{Pod, Zeroable};
use vellum::prelude::*;

const RAYMARCH_WGSL: &str = r#"
struct RaymarchUniforms {
    rect: vec4<f32>,
    vp_time: vec4<f32>,
    camera: vec4<f32>,
    modes: vec4<f32>,
    accent_rgb: vec4<f32>,
    gold_rgb: vec4<f32>,
    bg_rgb: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: RaymarchUniforms;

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

fn rot2(a: f32) -> mat2x2<f32> {
    let c = cos(a);
    let s = sin(a);
    return mat2x2<f32>(c, -s, s, c);
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

fn sd_torus(p: vec3<f32>, t: vec2<f32>) -> f32 {
    let q = vec2<f32>(length(p.xz) - t.x, p.y);
    return length(q) - t.y;
}

fn sd_octahedron(p: vec3<f32>, s: f32) -> f32 {
    let ap = abs(p);
    return (ap.x + ap.y + ap.z - s) * 0.57735027;
}

fn sd_round_box(p: vec3<f32>, b: vec3<f32>, r: f32) -> f32 {
    let q = abs(p) - b;
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0) - r;
}

fn map_scene(p: vec3<f32>) -> vec2<f32> {
    let t = u.vp_time.w;
    let scene_id = u.modes.x;
    let floor_d = p.y + 1.18;
    var obj_d = 1e5;
    var core_d = 1e5;

    if (scene_id < 0.5) {
        let c0 = vec3<f32>(sin(t * 0.9) * 0.62, cos(t * 1.15) * 0.30, cos(t * 0.75) * 0.52);
        let c1 = vec3<f32>(-sin(t * 0.8 + 1.1) * 0.58, sin(t * 1.05 + 0.5) * 0.38, sin(t * 0.65) * 0.55);
        let c2 = vec3<f32>(cos(t * 1.1 + 2.0) * 0.45, -cos(t * 0.85) * 0.34, -sin(t * 0.95 + 1.0) * 0.48);
        let c3 = vec3<f32>(0.0, sin(t * 0.7) * 0.14, 0.0);
        let c4 = vec3<f32>(sin(t * 1.3 + 4.1) * 0.72, cos(t * 0.6 + 1.4) * 0.24, -cos(t * 1.1) * 0.32);

        var d = length(p - c3) - 0.56;
        d = smin(d, length(p - c0) - 0.40, 0.46);
        d = smin(d, length(p - c1) - 0.37, 0.46);
        d = smin(d, length(p - c2) - 0.34, 0.44);
        d = smin(d, length(p - c4) - 0.26, 0.38);
        obj_d = d;
    } else if (scene_id < 1.5) {
        var p1 = p;
        let r1 = rot2(t * 0.55);
        p1 = vec3<f32>(r1 * p1.xy, p1.z);
        let ring1 = sd_torus(p1, vec2<f32>(0.96, 0.085));

        var p2 = p;
        let r2 = rot2(-t * 0.82);
        let p2yz = r2 * p2.yz;
        p2 = vec3<f32>(p2.x, p2yz.x, p2yz.y);
        let ring2 = sd_torus(p2.yxz, vec2<f32>(0.72, 0.075));

        var p3 = p;
        let r3 = rot2(t * 1.15);
        let p3xz = r3 * p3.xz;
        p3 = vec3<f32>(p3xz.x, p3.y, p3xz.y);
        let ring3 = sd_torus(p3.xzy, vec2<f32>(0.48, 0.065));

        obj_d = min(ring1, min(ring2, ring3));
        var pc = p;
        let rc = rot2(t * 0.9);
        let pcxz = rc * pc.xz;
        pc = vec3<f32>(pcxz.x, pc.y, pcxz.y);
        core_d = sd_octahedron(pc, 0.30);
    } else {
        var q = p;
        let r_y = rot2(t * 0.42);
        let qxz = r_y * q.xz;
        q = vec3<f32>(qxz.x, q.y, qxz.y);
        let r_x = rot2(0.45 + sin(t * 0.6) * 0.25);
        let qyz = r_x * q.yz;
        q = vec3<f32>(q.x, qyz.x, qyz.y);

        let outer = max(sd_octahedron(q, 1.05), sd_round_box(q, vec3<f32>(0.64), 0.14));
        let carve = length(q) - (0.64 + 0.06 * sin(t * 1.4));
        let shell = max(outer, -carve);
        let sat0 = length(p - vec3<f32>(cos(t * 1.1) * 1.05, sin(t * 0.8) * 0.32, sin(t * 1.1) * 1.05)) - 0.15;
        let sat1 = length(p - vec3<f32>(cos(t * 1.1 + 3.14159) * 1.05, -sin(t * 0.8) * 0.32, sin(t * 1.1 + 3.14159) * 1.05)) - 0.15;
        obj_d = min(shell, min(sat0, sat1));
        core_d = length(p) - 0.32;
    }

    var res = vec2<f32>(obj_d, 1.0);
    if (core_d < res.x) { res = vec2<f32>(core_d, 3.0); }
    if (floor_d < res.x) { res = vec2<f32>(floor_d, 2.0); }
    return res;
}

fn calc_normal(p: vec3<f32>) -> vec3<f32> {
    let e = vec2<f32>(0.0025, -0.0025);
    return normalize(
        e.xyy * map_scene(p + e.xyy).x +
        e.yyx * map_scene(p + e.yyx).x +
        e.yxy * map_scene(p + e.yxy).x +
        e.xxx * map_scene(p + e.xxx).x
    );
}

fn soft_shadow(ro: vec3<f32>, rd: vec3<f32>) -> f32 {
    var res = 1.0;
    var t = 0.06;
    for (var i = 0; i < 16; i = i + 1) {
        let h = map_scene(ro + rd * t).x;
        res = min(res, 7.5 * h / t);
        t += clamp(h, 0.04, 0.32);
        if (res < 0.02 || t > 5.0) { break; }
    }
    return clamp(res, 0.05, 1.0);
}

fn studio_env(rd: vec3<f32>, light_mode: f32) -> vec3<f32> {
    let y = clamp(rd.y * 0.5 + 0.5, 0.0, 1.0);
    let acc = u.accent_rgb.xyz;
    let gold = u.gold_rgb.xyz;
    let base_bg = u.bg_rgb.xyz;
    let dark_sky = mix(base_bg * 0.85, base_bg * 1.45 + acc * 0.16, pow(y, 0.72));
    let light_sky = mix(vec3<f32>(0.86, 0.85, 0.83), vec3<f32>(0.97, 0.96, 0.94), pow(y, 0.7));
    var env = mix(dark_sky, light_sky, light_mode);
    let box1 = smoothstep(0.72, 0.96, dot(rd, normalize(vec3<f32>(0.55, 0.75, 0.35))));
    let box2 = smoothstep(0.76, 0.98, dot(rd, normalize(vec3<f32>(-0.70, 0.45, -0.55))));
    env += mix(vec3<f32>(1.25, 1.18, 1.08), gold * 1.55, 0.42) * box1;
    env += mix(acc * 1.35, vec3<f32>(1.0, 0.85, 0.90), 0.25) * box2 * 0.88;
    return env;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let aspect = max(u.rect.z, 1.0) / max(u.rect.w, 1.0);
    let p = vec2<f32>((in.uv.x - 0.5) * 2.0 * aspect, (0.5 - in.uv.y) * 2.0);
    let yaw = u.camera.x;
    let pitch = clamp(u.camera.y, 0.04, 1.05);
    let dist = clamp(u.camera.z, 2.2, 4.4);
    let rough = clamp(u.camera.w, 0.06, 0.85);
    let mat_id = u.modes.y;
    let light_mode = u.modes.w;

    let ro = vec3<f32>(
        dist * cos(pitch) * sin(yaw),
        dist * sin(pitch) + 0.16,
        dist * cos(pitch) * cos(yaw),
    );
    let fwd = normalize(vec3<f32>(0.0, -0.06, 0.0) - ro);
    let right = normalize(cross(fwd, vec3<f32>(0.0, 1.0, 0.0)));
    let up = cross(right, fwd);
    let rd = normalize(fwd * 1.68 + right * p.x + up * p.y);

    let bg = studio_env(rd, light_mode) * 0.62;
    let vig = 1.0 - 0.28 * dot(in.uv - vec2<f32>(0.5), in.uv - vec2<f32>(0.5));

    var t = 0.0;
    var hit_id = 0.0;
    for (var i = 0; i < 48; i = i + 1) {
        let res = map_scene(ro + rd * t);
        if (res.x < 0.0022) {
            hit_id = res.y;
            break;
        }
        t += res.x;
        if (t > 12.0) { break; }
    }

    var col = bg;
    if (hit_id > 0.5) {
        let pos = ro + rd * t;
        let n = calc_normal(pos);
        let v = -rd;
        let l1 = normalize(vec3<f32>(0.65, 0.82, 0.45));
        let l2 = normalize(vec3<f32>(-0.75, 0.35, -0.55));
        let refl = reflect(rd, n);
        let fres = pow(1.0 - max(dot(n, v), 0.0), 4.0);
        let sh = soft_shadow(pos + n * 0.015, l1);
        let ao = clamp(0.42 + 0.58 * clamp(map_scene(pos + n * 0.14).x / 0.14, 0.0, 1.0), 0.25, 1.0);

        if (hit_id > 2.5) {
            let pulse = 0.85 + 0.15 * sin(u.vp_time.w * 2.5);
            let core_c = mix(u.gold_rgb.xyz, u.accent_rgb.xyz, smoothstep(0.5, 2.0, mat_id));
            col = core_c * (1.35 + fres * 1.4) * pulse;
        } else if (hit_id > 1.5) {
            let g = abs(fract(pos.xz * 1.6 - 0.5) - 0.5) / max(0.025 + t * 0.012, 0.025);
            let line = 1.0 - min(min(g.x, g.y), 1.0);
            let axis_x = 1.0 - smoothstep(0.0, 0.032, abs(pos.z));
            let axis_z = 1.0 - smoothstep(0.0, 0.032, abs(pos.x));
            let base_floor = mix(u.bg_rgb.xyz * 0.92, vec3<f32>(0.85, 0.84, 0.82), light_mode);
            let grid_col = mix(u.accent_rgb.xyz * 0.72, vec3<f32>(0.42, 0.45, 0.52), light_mode);
            var fc = mix(base_floor, grid_col, line * 0.42);
            fc = mix(fc, u.accent_rgb.xyz * 1.15, axis_x * 0.62);
            fc = mix(fc, u.gold_rgb.xyz * 1.15, axis_z * 0.68);
            fc *= (0.42 + 0.58 * sh) * ao;
            fc = mix(fc, studio_env(refl, light_mode) * 0.55, fres * 0.32);
            col = mix(bg, fc, exp(-t * t * 0.022));
        } else {
            let diff1 = max(dot(n, l1), 0.0) * sh;
            let diff2 = max(dot(n, l2), 0.0);
            let h1 = normalize(l1 + v);
            let spec_pow = mix(96.0, 12.0, rough);
            let spec1 = pow(max(dot(n, h1), 0.0), spec_pow) * sh;
            let env_r = studio_env(refl, light_mode);

            if (mat_id < 0.5) {
                let base = vec3<f32>(0.78, 0.84, 0.94);
                col = base * (0.08 + 0.35 * diff1 + 0.14 * diff2) * ao
                    + env_r * mix(0.88, 0.35, rough) * (0.45 + 0.55 * fres)
                    + vec3<f32>(1.0, 0.98, 1.0) * spec1 * 1.15;
            } else if (mat_id < 1.5) {
                let base = vec3<f32>(0.98, 0.72, 0.30);
                col = base * (0.10 + 0.48 * diff1 + 0.18 * diff2) * ao
                    + env_r * base * mix(0.85, 0.30, rough) * (0.45 + 0.55 * fres)
                    + vec3<f32>(1.0, 0.90, 0.65) * spec1 * 1.25;
            } else if (mat_id < 2.5) {
                let phase = dot(n, v) * 4.5 + u.vp_time.w * 0.45;
                let irid = 0.55 + 0.45 * cos(phase + vec3<f32>(0.0, 2.094, 4.188));
                col = irid * (0.18 + 0.45 * diff1 + 0.25 * diff2) * ao
                    + env_r * mix(irid, vec3<f32>(1.0), 0.4) * (0.35 + 0.75 * fres)
                    + vec3<f32>(1.0) * spec1 * 1.45;
            } else {
                let contour = smoothstep(0.88, 0.97, abs(sin(pos.y * 28.0)));
                let armor = mix(u.accent_rgb.xyz * 0.88, u.gold_rgb.xyz, contour * 0.72);
                col = armor * (0.18 + 0.85 * diff1 + 0.24 * diff2) * ao
                    + vec3<f32>(0.98, 0.94, 0.90) * spec1 * 0.28
                    + u.gold_rgb.xyz * fres * 0.45;
            }
        }
    }

    col = col * vig;
    col = (col * (2.51 * col + 0.03)) / (col * (2.43 * col + 0.59) + 0.14);
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct RaymarchPayload {
    anim_time: f32,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    roughness: f32,
    scene_id: f32,
    mat_id: f32,
    theme_light: f32,
    accent_rgb: [f32; 4],
    gold_rgb: [f32; 4],
    bg_rgb: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct RaymarchUniformsGpu {
    rect: [f32; 4],
    vp_time: [f32; 4],
    camera: [f32; 4],
    modes: [f32; 4],
    accent_rgb: [f32; 4],
    gold_rgb: [f32; 4],
    bg_rgb: [f32; 4],
}

struct RaymarchPass {
    pipeline: Option<wgpu::RenderPipeline>,
    format: Option<wgpu::TextureFormat>,
    uniform_buf: Option<wgpu::Buffer>,
    bind_group: Option<wgpu::BindGroup>,
}

impl RaymarchPass {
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
            label: Some("example_raymarch_wgsl"),
            source: wgpu::ShaderSource::Wgsl(RAYMARCH_WGSL.into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("example_raymarch_bgl"),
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
            label: Some("example_raymarch_ubuf"),
            size: std::mem::size_of::<RaymarchUniformsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("example_raymarch_bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("example_raymarch_pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("example_raymarch_pipeline"),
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

impl CustomDrawPass for RaymarchPass {
    fn prepare(&mut self, ctx: &CustomPrepareContext<'_>) {
        self.ensure_pipeline(ctx.device, ctx.format);
        let (Some(ubuf), Some(item)) = (&self.uniform_buf, ctx.items.last()) else {
            return;
        };
        if item.payload.len() != std::mem::size_of::<RaymarchPayload>() {
            return;
        }
        let p = *bytemuck::from_bytes::<RaymarchPayload>(item.payload);
        let gpu = RaymarchUniformsGpu {
            rect: item.rect,
            vp_time: [ctx.viewport[0], ctx.viewport[1], ctx.time, p.anim_time],
            camera: [p.yaw, p.pitch, p.zoom, p.roughness],
            modes: [p.scene_id, p.mat_id, 1.0, p.theme_light],
            accent_rgb: p.accent_rgb,
            gold_rgb: p.gold_rgb,
            bg_rgb: p.bg_rgb,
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

const SCENES: [&str; 3] = ["METABALLS", "GYROSCOPE", "OCTA CRYSTAL"];
const MATERIALS: [&str; 4] = ["CHROME", "GOLD", "IRIDESCENT", "HUD ARMOR"];
const THEMES: [&str; 4] = ["OVERDRIVE", "CALM ICE", "AI VIOLET", "DAYLIGHT"];

struct RaymarchStudioApp {
    pass_id: Option<CustomPipelineId>,
    scene_idx: usize,
    mat_idx: usize,
    theme_idx: usize,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    anim_time: f32,
    playing: bool,
    orbiting: bool,
    last_ptr: Point,
    pointer: Point,
    rough_slider: SliderState,
    viewport_rect: Rect,
    rough_rect: Rect,
    scene_rects: [Rect; 3],
    mat_rects: [Rect; 4],
    theme_rects: [Rect; 4],
    play_rect: Rect,
}

impl RaymarchStudioApp {
    fn new() -> Self {
        Self {
            pass_id: None,
            scene_idx: 1,
            mat_idx: 1,
            theme_idx: 0,
            yaw: 0.55,
            pitch: 0.30,
            zoom: 3.05,
            anim_time: 1.6,
            playing: true,
            orbiting: false,
            last_ptr: Point::ZERO,
            pointer: Point::new(-1.0, -1.0),
            rough_slider: SliderState::new(0.20),
            viewport_rect: Rect::ZERO,
            rough_rect: Rect::ZERO,
            scene_rects: [Rect::ZERO; 3],
            mat_rects: [Rect::ZERO; 4],
            theme_rects: [Rect::ZERO; 4],
            play_rect: Rect::ZERO,
        }
    }

    fn active_theme(&self) -> Theme {
        match self.theme_idx % 4 {
            0 => Theme::jarvis_overdrive(),
            1 => Theme::jarvis_calm(),
            2 => Theme::jarvis_ai_active(),
            _ => Theme::daylight_paper(),
        }
    }
}

impl VellumApp for RaymarchStudioApp {
    fn init(&mut self, ctx: &mut InitCtx<'_>) {
        self.pass_id = Some(ctx.renderer.custom_pipelines_mut().register(RaymarchPass::new()));
        *ctx.theme = self.active_theme();
    }

    fn on_event(&mut self, event: UiEvent, ctx: &mut EventCtx<'_>) -> bool {
        if handle_slider_event(
            &event,
            self.rough_rect,
            &SliderConfig::default(),
            &mut self.rough_slider,
        ) {
            return true;
        }
        match event {
            UiEvent::PointerMove { x, y } => {
                if self.orbiting {
                    let dx = x - self.last_ptr.x;
                    let dy = y - self.last_ptr.y;
                    self.yaw += dx * 0.0085;
                    self.pitch = (self.pitch + dy * 0.0065).clamp(0.06, 1.02);
                    self.last_ptr = Point::new(x, y);
                }
                self.pointer = Point::new(x, y);
                true
            }
            UiEvent::PointerDown {
                x,
                y,
                button: MouseButton::Left,
            } => {
                self.pointer = Point::new(x, y);
                self.last_ptr = Point::new(x, y);
                if self.viewport_rect.contains(x, y) {
                    self.orbiting = true;
                    return true;
                }
                for (i, r) in self.scene_rects.iter().enumerate() {
                    if r.contains(x, y) {
                        self.scene_idx = i;
                        return true;
                    }
                }
                for (i, r) in self.mat_rects.iter().enumerate() {
                    if r.contains(x, y) {
                        self.mat_idx = i;
                        return true;
                    }
                }
                for (i, r) in self.theme_rects.iter().enumerate() {
                    if r.contains(x, y) {
                        self.theme_idx = i;
                        return true;
                    }
                }
                if self.play_rect.contains(x, y) {
                    self.playing = !self.playing;
                    return true;
                }
                false
            }
            UiEvent::PointerUp {
                button: MouseButton::Left,
                ..
            } => {
                self.orbiting = false;
                true
            }
            UiEvent::Scroll { dy, .. } => {
                if self.viewport_rect.contains(self.pointer.x, self.pointer.y) {
                    self.zoom = (self.zoom - dy * 0.003).clamp(2.2, 4.3);
                    return true;
                }
                false
            }
            UiEvent::KeyDown { key, .. } => match key {
                Key::Character(ref s) if s == "1" => {
                    self.scene_idx = 0;
                    true
                }
                Key::Character(ref s) if s == "2" => {
                    self.scene_idx = 1;
                    true
                }
                Key::Character(ref s) if s == "3" => {
                    self.scene_idx = 2;
                    true
                }
                Key::Character(ref s) if s.eq_ignore_ascii_case("q") => {
                    self.mat_idx = 0;
                    true
                }
                Key::Character(ref s) if s.eq_ignore_ascii_case("w") => {
                    self.mat_idx = 1;
                    true
                }
                Key::Character(ref s) if s.eq_ignore_ascii_case("e") => {
                    self.mat_idx = 2;
                    true
                }
                Key::Character(ref s) if s.eq_ignore_ascii_case("r") => {
                    self.mat_idx = 3;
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
            if !self.orbiting {
                self.yaw += dt * 0.22;
            }
            ctx.request_animation();
        }

        let theme = self.active_theme();
        *ctx.theme = theme.clone();
        ctx.set_clear_color(theme.palette.canvas);

        let safe = ctx.safe_rect();
        ctx.draw.hud_grid(
            safe,
            48.0,
            if self.playing && !ctx.reduced_motion { 0.16 } else { 0.0 },
            0.55,
            theme.palette.primary.with_alpha(0.24),
            theme.palette.warning.with_alpha(0.35),
        );
        draw_hud_top_rail(
            ctx.draw,
            Rect::new(safe.x, safe.y, safe.w, 3.0),
            theme.palette.primary,
            theme.palette.warning,
            self.anim_time,
            self.playing && !ctx.reduced_motion,
        );

        let pad = 16.0;
        let side_w = (safe.w * 0.27).clamp(270.0, 340.0);
        let vp_panel = Rect::new(
            safe.x + pad,
            safe.y + 16.0,
            (safe.w - side_w - pad * 3.0).max(320.0),
            (safe.h - 32.0).max(300.0),
        );
        let side_panel = Rect::new(vp_panel.right() + pad, vp_panel.y, side_w, vp_panel.h);

        // Left: Live 3D PBR Raymarched Viewport + Z-Ordered HUD Overlay
        let vp_inner = draw_hud_panel(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            vp_panel,
            &HudPanelConfig {
                title: "LIVE WGSL PBR RAYMARCHER // DRAG TO ORBIT · SCROLL TO ZOOM",
                left_anchor_bar: true,
                ..Default::default()
            },
        );
        self.viewport_rect = vp_inner;

        if let Some(pid) = self.pass_id {
            let payload = RaymarchPayload {
                anim_time: self.anim_time,
                yaw: self.yaw,
                pitch: self.pitch,
                zoom: self.zoom,
                roughness: 0.06 + self.rough_slider.value * 0.78,
                scene_id: self.scene_idx as f32,
                mat_id: self.mat_idx as f32,
                theme_light: if theme.scheme.is_light() { 1.0 } else { 0.0 },
                accent_rgb: theme.palette.primary.to_linear(),
                gold_rgb: theme.palette.warning.to_linear(),
                bg_rgb: theme.palette.canvas.to_linear(),
            };
            ctx.draw.push_clip(vp_inner);
            ctx.draw.push_custom(pid, vp_inner, bytemuck::bytes_of(&payload));
            ctx.draw.pop_clip();
        }

        // Z-Ordered Vellum HUD drawn ON TOP of the live 3D shader!
        draw_hud_brackets(
            ctx.draw,
            vp_inner.inset(8.0),
            18.0,
            2.0,
            theme.palette.warning.with_alpha(0.85),
            Some(theme.palette.primary),
        );
        let cam_label = format!(
            "{} · {} · YAW {:.2} PITCH {:.2} ZOOM {:.2}",
            SCENES[self.scene_idx], MATERIALS[self.mat_idx], self.yaw, self.pitch, self.zoom
        );
        draw_hud_badge(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            Point::new(vp_inner.x + 18.0, vp_inner.y + 18.0),
            &cam_label,
            theme.palette.warning,
            Some(CoreIcon::Sparkles),
        );

        // 360-degree FX Mode 9 Progress Ring showing live surface gloss!
        let ring_r = Rect::new(vp_inner.right() - 86.0, vp_inner.bottom() - 86.0, 66.0, 66.0);
        ctx.draw.round_rect(ring_r.inset(-6.0), 39.0, theme.palette.canvas.with_alpha(0.68));
        let gloss = 1.0 - self.rough_slider.value;
        draw_progress_ring(ctx.draw, &theme, ring_r, gloss, Some(theme.palette.warning));
        let g_txt = format!("{:.0}%", gloss * 100.0);
        let g_st = TextStyle::mono_bold(theme.sp(11.5), theme.palette.ink_strong);
        let (gw, gh) = ctx.text.measure(&g_txt, g_st, None);
        ctx.text.draw(
            ctx.draw,
            ctx.atlas,
            &g_txt,
            ring_r.center().x - gw * 0.5,
            ring_r.center().y - gh * 0.5,
            None,
            g_st,
        );

        // Right: Inspector & Controls
        let side_inner = draw_hud_panel(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            &theme,
            side_panel,
            &HudPanelConfig {
                title: "3D STUDIO INSPECTOR",
                right_anchor_bar: true,
                ..Default::default()
            },
        );
        let sec_st = TextStyle::sans_bold(theme.sp(10.5), theme.palette.ink_muted)
            .with_letter_spacing(1.1);
        let mut y = side_inner.y + 4.0;
        let mut any_hover = false;

        ctx.text
            .draw(ctx.draw, ctx.atlas, "PROCEDURAL 3D SCENE (1-3)", side_inner.x, y, None, sec_st);
        y += 22.0;
        for (i, name) in SCENES.iter().enumerate() {
            self.scene_rects[i] = Rect::new(side_inner.x, y, side_inner.w, 32.0);
            let hovered = self.scene_rects[i].contains(self.pointer.x, self.pointer.y);
            any_hover |= hovered;
            draw_hud_button(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                ctx.icons,
                &theme,
                self.scene_rects[i],
                name,
                &HudButtonConfig {
                    active: self.scene_idx == i,
                    hovered,
                    bottom_indicator: true,
                    ..Default::default()
                },
            );
            y += 38.0;
        }

        y += 10.0;
        ctx.text
            .draw(ctx.draw, ctx.atlas, "PBR MATERIAL (Q/W/E/R)", side_inner.x, y, None, sec_st);
        y += 22.0;
        let half_w = (side_inner.w - 8.0) * 0.5;
        for (i, name) in MATERIALS.iter().enumerate() {
            let col = i % 2;
            let row = i / 2;
            self.mat_rects[i] = Rect::new(
                side_inner.x + col as f32 * (half_w + 8.0),
                y + row as f32 * 38.0,
                half_w,
                32.0,
            );
            let hovered = self.mat_rects[i].contains(self.pointer.x, self.pointer.y);
            any_hover |= hovered;
            draw_hud_button(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                ctx.icons,
                &theme,
                self.mat_rects[i],
                name,
                &HudButtonConfig {
                    active: self.mat_idx == i,
                    hovered,
                    font_size: 10.0,
                    ..Default::default()
                },
            );
        }
        y += 88.0;

        let rough_lbl = format!("SURFACE ROUGHNESS  ({:.2})", 0.06 + self.rough_slider.value * 0.78);
        ctx.text
            .draw(ctx.draw, ctx.atlas, &rough_lbl, side_inner.x, y, None, sec_st);
        y += 22.0;
        self.rough_rect = Rect::new(side_inner.x, y, side_inner.w, 24.0);
        draw_slider(
            ctx.draw,
            &theme,
            self.rough_rect,
            self.rough_slider.value,
            self.rough_slider.hovered,
            self.rough_slider.dragging,
            false,
        );
        y += 40.0;

        ctx.text
            .draw(ctx.draw, ctx.atlas, "STUDIO LIGHTING THEME", side_inner.x, y, None, sec_st);
        y += 22.0;
        for (i, name) in THEMES.iter().enumerate() {
            let col = i % 2;
            let row = i / 2;
            self.theme_rects[i] = Rect::new(
                side_inner.x + col as f32 * (half_w + 8.0),
                y + row as f32 * 38.0,
                half_w,
                32.0,
            );
            let hovered = self.theme_rects[i].contains(self.pointer.x, self.pointer.y);
            any_hover |= hovered;
            draw_hud_button(
                ctx.draw,
                ctx.text,
                ctx.atlas,
                ctx.icons,
                &theme,
                self.theme_rects[i],
                name,
                &HudButtonConfig {
                    active: self.theme_idx == i,
                    hovered,
                    font_size: 10.0,
                    ..Default::default()
                },
            );
        }
        y += 92.0;

        self.play_rect = Rect::new(side_inner.x, y, side_inner.w, 34.0);
        let play_hover = self.play_rect.contains(self.pointer.x, self.pointer.y);
        any_hover |= play_hover;
        draw_hud_button(
            ctx.draw,
            ctx.text,
            ctx.atlas,
            ctx.icons,
            &theme,
            self.play_rect,
            if self.playing {
                "PAUSE ORBIT (SPACE)"
            } else {
                "RESUME ORBIT (SPACE)"
            },
            &HudButtonConfig {
                active: self.playing,
                hovered: play_hover,
                icon: Some(if self.playing {
                    CoreIcon::Pause
                } else {
                    CoreIcon::Play
                }),
                accent_override: Some(theme.palette.warning),
                ..Default::default()
            },
        );

        if self.orbiting {
            ctx.set_cursor(CursorKind::Grabbing);
        } else if self.viewport_rect.contains(self.pointer.x, self.pointer.y) {
            ctx.set_cursor(CursorKind::Grab);
        } else if any_hover {
            ctx.set_cursor(CursorKind::Pointer);
        }
    }
}

fn main() -> Result<(), AppError> {
    let config = AppConfig::new("Vellum — 3D PBR Raymarcher (CustomDrawPass)")
        .with_initial_size(Size::new(1280.0, 760.0));
    run_desktop(config, RaymarchStudioApp::new())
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
    fn raymarch_3d_interleaves_custom_wgsl_pass_headlessly() {
        let cfg = AppConfig::new("Raymarch 3D Test")
            .with_initial_size(Size::new(1280.0, 760.0))
            .with_atlas_size(1024);
        let mut runner =
            HeadlessRunner::new(cfg, RaymarchStudioApp::new(), WakeProxy::noop()).expect("runner");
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
            dump_ppm(dir, "demo_raymarch_3d", 1280, 760, &rgba);
            for f in 0..36u32 {
                if f == 18 {
                    runner.app.scene_idx = 2;
                    runner.app.mat_idx = 2;
                    runner.app.theme_idx = 1;
                }
                runner.dirty = true;
                let fr = runner
                    .step_frame(
                        WindowId::PRIMARY,
                        0.08,
                        t0 + Duration::from_millis(u64::from(f) * 80),
                        true,
                    )
                    .expect("anim");
                dump_ppm(
                    dir,
                    &format!("raymarch_{f:03}"),
                    1280,
                    760,
                    &fr.rgba.expect("rgba"),
                );
            }
        }
    }
}
