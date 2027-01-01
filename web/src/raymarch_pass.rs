//! Custom WGSL [`CustomDrawPass`]: Real-Time PBR 3D Raymarched CAD & Sculpting Viewport
//! interleaved inside Vellum's live `DrawList` with hardware scissor clipping and Z-ordered HUD.
//!
//! Features 3 procedural 3D scenes (Liquid Metaballs, Kinetic Gyroscope, Octa Crystal),
//! 4 PBR materials (Brushed Chrome, Anodized Gold, Iridescent Glass, Sculpt Clay + Contours),
//! soft raymarched shadows, ambient occlusion, studio floor grid, and full drag-to-orbit camera.

use bytemuck::{Pod, Zeroable};
use vellum::prelude::*;

const RAYMARCH_WGSL: &str = r#"
struct RaymarchUniforms {
    rect: vec4<f32>,      // x, y, w, h (physical px)
    vp_time: vec4<f32>,   // vp_w, vp_h, time, anim_t
    camera: vec4<f32>,    // yaw, pitch, zoom, roughness
    modes: vec4<f32>,     // scene_id (0..2), mat_id (0..3), playing, theme_light
    accent_rgb: vec4<f32>,// theme.palette.primary (linear rgb)
    gold_rgb: vec4<f32>,  // theme.palette.warning (linear rgb)
    bg_rgb: vec4<f32>,    // theme.palette.canvas (linear rgb)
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
    let vw = max(u.vp_time.x, 1.0);
    let vh = max(u.vp_time.y, 1.0);
    let ndc = vec2<f32>((wp.x / vw) * 2.0 - 1.0, 1.0 - (wp.y / vh) * 2.0);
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

// Returns vec2(distance, object_id): 1.0 = hero object, 2.0 = studio floor, 3.0 = emissive core
fn map_scene(p: vec3<f32>) -> vec2<f32> {
    let t = u.vp_time.w;
    let scene_id = u.modes.x;
    let floor_d = p.y + 1.18;
    var obj_d = 1e5;
    var core_d = 1e5;

    if (scene_id < 0.5) {
        // Scene 0: Liquid Organic Metaballs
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
        // Scene 1: Precision Machined Kinetic Gyroscope + Glowing Core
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
        // Scene 2: Sculpted Architectural Crystal + Carved Void + Satellites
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
    if (core_d < res.x) {
        res = vec2<f32>(core_d, 3.0);
    }
    if (floor_d < res.x) {
        res = vec2<f32>(floor_d, 2.0);
    }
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
        if (res < 0.02 || t > 5.0) {
            break;
        }
    }
    return clamp(res, 0.05, 1.0);
}

fn studio_env(rd: vec3<f32>, light_mode: f32) -> vec3<f32> {
    let y = clamp(rd.y * 0.5 + 0.5, 0.0, 1.0);
    let acc = u.accent_rgb.xyz;
    let gold = u.gold_rgb.xyz;
    let base_bg = u.bg_rgb.xyz;
    let dark_sky = mix(base_bg * 0.85, base_bg * 1.45 + acc * 0.14, pow(y, 0.72));
    let light_sky = mix(vec3<f32>(0.86, 0.85, 0.83), vec3<f32>(0.97, 0.96, 0.94), pow(y, 0.7));
    var env = mix(dark_sky, light_sky, light_mode);

    // Overhead studio softboxes tinted by active Space-JARVIS gold + primary mood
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
    let look_at = vec3<f32>(0.0, -0.06, 0.0);
    let fwd = normalize(look_at - ro);
    let right = normalize(cross(fwd, vec3<f32>(0.0, 1.0, 0.0)));
    let up = cross(right, fwd);
    let rd = normalize(fwd * 1.68 + right * p.x + up * p.y);

    var bg = studio_env(rd, light_mode) * 0.62;
    let vig = 1.0 - 0.28 * dot(in.uv - vec2<f32>(0.5), in.uv - vec2<f32>(0.5));

    // Raymarch loop (48 steps)
    var t = 0.0;
    var hit_id = 0.0;
    for (var i = 0; i < 48; i = i + 1) {
        let pos = ro + rd * t;
        let res = map_scene(pos);
        if (res.x < 0.0022) {
            hit_id = res.y;
            break;
        }
        t += res.x;
        if (t > 12.0) {
            break;
        }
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
            // Emissive glowing inner core driven by active Space-JARVIS mood + gold
            let pulse = 0.85 + 0.15 * sin(u.vp_time.w * 2.5);
            let core_c = mix(u.gold_rgb.xyz, u.accent_rgb.xyz, smoothstep(0.5, 2.0, mat_id));
            col = core_c * (1.35 + fres * 1.4) * pulse;
        } else if (hit_id > 1.5) {
            // Reflective Space-JARVIS Tactical CAD Grid Floor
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
            let env_r = studio_env(refl, light_mode);
            fc = mix(fc, env_r * 0.55, fres * 0.32);
            let fog = exp(-t * t * 0.022);
            col = mix(bg, fc, fog);
        } else {
            // Hero Object PBR Material
            let diff1 = max(dot(n, l1), 0.0) * sh;
            let diff2 = max(dot(n, l2), 0.0);
            let h1 = normalize(l1 + v);
            let spec_pow = mix(96.0, 12.0, rough);
            let spec1 = pow(max(dot(n, h1), 0.0), spec_pow) * sh;
            let env_r = studio_env(refl, light_mode);

            if (mat_id < 0.5) {
                // 0: Brushed Chrome
                let base = vec3<f32>(0.78, 0.84, 0.94);
                col = base * (0.08 + 0.35 * diff1 + 0.14 * diff2) * ao
                    + env_r * mix(0.88, 0.35, rough) * (0.45 + 0.55 * fres)
                    + vec3<f32>(1.0, 0.98, 1.0) * spec1 * 1.15;
            } else if (mat_id < 1.5) {
                // 1: Anodized Warm Gold
                let base = vec3<f32>(0.98, 0.72, 0.30);
                col = base * (0.10 + 0.48 * diff1 + 0.18 * diff2) * ao
                    + env_r * base * mix(0.85, 0.30, rough) * (0.45 + 0.55 * fres)
                    + vec3<f32>(1.0, 0.90, 0.65) * spec1 * 1.25;
            } else if (mat_id < 2.5) {
                // 2: Iridescent Thin-Film Glass
                let phase = dot(n, v) * 4.5 + u.vp_time.w * 0.45;
                let irid = 0.55 + 0.45 * cos(phase + vec3<f32>(0.0, 2.094, 4.188));
                col = irid * (0.18 + 0.45 * diff1 + 0.25 * diff2) * ao
                    + env_r * mix(irid, vec3<f32>(1.0), 0.4) * (0.35 + 0.75 * fres)
                    + vec3<f32>(1.0) * spec1 * 1.45;
            } else {
                // 3: Tactical HUD Armor + Contour Scanlines (driven by active mood + gold)
                let contour = smoothstep(0.88, 0.97, abs(sin(pos.y * 28.0)));
                let armor = mix(u.accent_rgb.xyz * 0.88, u.gold_rgb.xyz, contour * 0.72);
                col = armor * (0.18 + 0.85 * diff1 + 0.24 * diff2) * ao
                    + vec3<f32>(0.98, 0.94, 0.90) * spec1 * 0.28
                    + u.gold_rgb.xyz * fres * 0.45;
            }
        }
    }

    // Filmic ACES-inspired tone mapping
    col = col * vig;
    col = (col * (2.51 * col + 0.03)) / (col * (2.43 * col + 0.59) + 0.14);
    col = clamp(col, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(col, 1.0);
}
"#;

/// Payload serialized into `DrawList::push_custom` for [`RaymarchViewportPass`].
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct RaymarchPayload {
    pub anim_time: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub roughness: f32,
    pub scene_id: f32,
    pub mat_id: f32,
    pub theme_light: f32,
    pub accent_rgb: [f32; 4],
    pub gold_rgb: [f32; 4],
    pub bg_rgb: [f32; 4],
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

/// Real-time 3D PBR raymarcher registered via `renderer.register_custom_pass`.
pub struct RaymarchViewportPass {
    pipeline: Option<wgpu::RenderPipeline>,
    pipeline_format: Option<wgpu::TextureFormat>,
    uniform_buf: Option<wgpu::Buffer>,
    bind_group: Option<wgpu::BindGroup>,
}

impl Default for RaymarchViewportPass {
    fn default() -> Self {
        Self::new()
    }
}

impl RaymarchViewportPass {
    pub fn new() -> Self {
        Self {
            pipeline: None,
            pipeline_format: None,
            uniform_buf: None,
            bind_group: None,
        }
    }

    fn ensure_pipeline(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        if self.pipeline.is_some() && self.pipeline_format == Some(format) {
            return;
        }
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vellum_web_raymarch_wgsl"),
            source: wgpu::ShaderSource::Wgsl(RAYMARCH_WGSL.into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vellum_web_raymarch_bgl"),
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
            label: Some("vellum_web_raymarch_ubuf"),
            size: std::mem::size_of::<RaymarchUniformsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vellum_web_raymarch_bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vellum_web_raymarch_pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vellum_web_raymarch_pipeline"),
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
        self.pipeline_format = Some(format);
        self.uniform_buf = Some(uniform_buf);
        self.bind_group = Some(bind_group);
    }
}

impl CustomDrawPass for RaymarchViewportPass {
    fn prepare(&mut self, ctx: &CustomPrepareContext<'_>) {
        self.ensure_pipeline(ctx.device, ctx.format);
        let Some(ubuf) = &self.uniform_buf else {
            return;
        };
        let Some(item) = ctx.items.last() else {
            return;
        };
        let p = if item.payload.len() == std::mem::size_of::<RaymarchPayload>() {
            *bytemuck::from_bytes::<RaymarchPayload>(item.payload)
        } else {
            RaymarchPayload {
                anim_time: ctx.time,
                yaw: 0.45,
                pitch: 0.25,
                zoom: 3.15,
                roughness: 0.22,
                scene_id: 0.0,
                mat_id: 0.0,
                theme_light: 0.0,
                accent_rgb: [0.88, 0.19, 0.24, 1.0],
                gold_rgb: [1.0, 0.70, 0.18, 1.0],
                bg_rgb: [0.04, 0.025, 0.035, 1.0],
            }
        };
        let u = RaymarchUniformsGpu {
            rect: item.rect,
            vp_time: [ctx.viewport[0], ctx.viewport[1], ctx.time, p.anim_time],
            camera: [p.yaw, p.pitch, p.zoom, p.roughness],
            modes: [p.scene_id, p.mat_id, 1.0, p.theme_light],
            accent_rgb: p.accent_rgb,
            gold_rgb: p.gold_rgb,
            bg_rgb: p.bg_rgb,
        };
        ctx.queue.write_buffer(ubuf, 0, bytemuck::bytes_of(&u));
    }

    fn draw(&mut self, ctx: &mut CustomDrawContext<'_, '_>) {
        if let (Some(pipeline), Some(bg)) = (&self.pipeline, &self.bind_group) {
            ctx.render_pass.set_pipeline(pipeline);
            ctx.render_pass.set_bind_group(0, bg, &[]);
            ctx.render_pass.draw(0..6, 0..1);
        }
    }
}
