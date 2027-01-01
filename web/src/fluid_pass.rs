//! Custom WGSL [`CustomDrawPass`]: Real-Time Interactive Vortex Fluid / Aurora Field
//! coupled with 8 live pointer/touch velocity vortices and paired with Vellum's `ParticlePool`.

use bytemuck::{Pod, Zeroable};
use vellum::prelude::*;

const FLUID_WGSL: &str = r#"
struct FluidUniforms {
    rect: vec4<f32>,          // x, y, w, h (physical px)
    vp_time: vec4<f32>,       // vp_w, vp_h, time, anim_t
    params: vec4<f32>,        // palette_id (0..3), turbulence, energy, _pad
    primary_rgb: vec4<f32>,   // active mood primary
    gold_rgb: vec4<f32>,      // signature HUD gold
    bg_rgb: vec4<f32>,        // active mood canvas
    vortices: array<vec4<f32>, 8>, // uv_x, uv_y, strength (0..1), spin_dir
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
    let vw = max(u.vp_time.x, 1.0);
    let vh = max(u.vp_time.y, 1.0);
    let ndc = vec2<f32>((wp.x / vw) * 2.0 - 1.0, 1.0 - (wp.y / vh) * 2.0);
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

    var q = vec2<f32>((in.uv.x - 0.5) * aspect, in.uv.y - 0.5);
    var vortex_glow = 0.0;

    // Apply 8 interactive pointer/touch curl vortices
    for (var i = 0; i < 8; i = i + 1) {
        let v = u.vortices[i];
        let strength = v.z;
        if (strength > 0.005) {
            let vc = vec2<f32>((v.x - 0.5) * aspect, v.y - 0.5);
            let d = q - vc;
            let r2 = dot(d, d);
            let falloff = exp(-r2 * 14.0) * strength;
            let ang = falloff * 2.6 * v.w;
            let ca = cos(ang);
            let sa = sin(ang);
            q = vc + vec2<f32>(d.x * ca - d.y * sa, d.x * sa + d.y * ca);
            vortex_glow += exp(-r2 * 24.0) * strength;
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
    let ridge = pow(clamp(1.0 - abs(f * 2.0 - 1.0), 0.0, 1.0), 2.4);
    let curl = clamp(length(warp2) * 0.95, 0.0, 1.0);

    let vglow = clamp(vortex_glow, 0.0, 1.0);
    var col = vec3<f32>(0.0);
    if (pal < 0.5) {
        // 0: Active Mood Core (tracks live Space-JARVIS primary + signature gold + canvas!)
        let c0 = u.bg_rgb.xyz * 0.9;
        let c1 = u.primary_rgb.xyz * 0.85;
        let c2 = u.gold_rgb.xyz;
        let c3 = mix(u.primary_rgb.xyz, vec3<f32>(1.0, 0.96, 0.92), 0.58);
        let lines = smoothstep(0.84, 0.97, abs(sin((f + curl) * 18.0)));
        col = mix(c0, c1, smoothstep(0.18, 0.65, f));
        col = mix(col, c2, ridge * 0.72);
        col = mix(col, c3, clamp(smoothstep(0.58, 0.98, curl) * 0.42 + vglow * (0.24 + 0.42 * ridge), 0.0, 0.85));
        col += c2 * (lines * 0.22);
    } else if (pal < 1.5) {
        // 1: Jarvis Ice (deep ice canvas -> electric cyan -> gold crests)
        let c0 = vec3<f32>(0.025, 0.045, 0.06);
        let c1 = vec3<f32>(0.06, 0.58, 0.72);
        let c2 = vec3<f32>(0.24, 0.92, 1.00);
        let c3 = vec3<f32>(1.00, 0.72, 0.20);
        col = mix(c0, c1, smoothstep(0.15, 0.62, f));
        col = mix(col, c2, ridge * 0.76);
        col = mix(col, c3, clamp(smoothstep(0.62, 0.98, curl) * 0.44 + vglow * (0.24 + 0.42 * ridge), 0.0, 0.88));
    } else if (pal < 2.5) {
        // 2: Cyber Violet (ultraviolet canvas -> plasma violet -> gold streamlines)
        let c0 = vec3<f32>(0.04, 0.025, 0.065);
        let c1 = vec3<f32>(0.50, 0.22, 0.86);
        let c2 = vec3<f32>(0.82, 0.54, 1.00);
        let c3 = vec3<f32>(1.00, 0.76, 0.28);
        let lines = smoothstep(0.84, 0.97, abs(sin((f + curl) * 20.0)));
        col = mix(c0, c1, smoothstep(0.18, 0.65, f));
        col = mix(col, c2, ridge * 0.68);
        col += c3 * (lines * 0.34 + vglow * (0.24 + 0.38 * ridge));
    } else {
        // 3: Solar Amber (molten bronze -> solar orange -> gold plasma)
        let c0 = vec3<f32>(0.055, 0.038, 0.025);
        let c1 = vec3<f32>(0.88, 0.40, 0.12);
        let c2 = vec3<f32>(1.00, 0.72, 0.22);
        let c3 = vec3<f32>(1.00, 0.94, 0.76);
        col = mix(c0, c1, smoothstep(0.18, 0.64, f));
        col = mix(col, c2, ridge * 0.74);
        col = mix(col, c3, clamp(smoothstep(0.62, 0.98, curl) * 0.42 + vglow * (0.24 + 0.40 * ridge), 0.0, 0.86));
    }

    let vig = 1.0 - 0.18 * dot(in.uv - vec2<f32>(0.5), in.uv - vec2<f32>(0.5));
    col = clamp(col * vig, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(col, 1.0);
}
"#;

/// Payload serialized into `DrawList::push_custom` for [`FluidFieldPass`].
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct FluidPayload {
    pub anim_time: f32,
    pub palette_id: f32,
    pub turbulence: f32,
    pub energy: f32,
    pub primary_rgb: [f32; 4],
    pub gold_rgb: [f32; 4],
    pub bg_rgb: [f32; 4],
    pub vortices: [[f32; 4]; 8],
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

/// Real-time interactive vortex fluid custom WGSL pass.
pub struct FluidFieldPass {
    pipeline: Option<wgpu::RenderPipeline>,
    pipeline_format: Option<wgpu::TextureFormat>,
    uniform_buf: Option<wgpu::Buffer>,
    bind_group: Option<wgpu::BindGroup>,
}

impl Default for FluidFieldPass {
    fn default() -> Self {
        Self::new()
    }
}

impl FluidFieldPass {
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
            label: Some("vellum_web_fluid_wgsl"),
            source: wgpu::ShaderSource::Wgsl(FLUID_WGSL.into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vellum_web_fluid_bgl"),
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
            label: Some("vellum_web_fluid_ubuf"),
            size: std::mem::size_of::<FluidUniformsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vellum_web_fluid_bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vellum_web_fluid_pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vellum_web_fluid_pipeline"),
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

impl CustomDrawPass for FluidFieldPass {
    fn prepare(&mut self, ctx: &CustomPrepareContext<'_>) {
        self.ensure_pipeline(ctx.device, ctx.format);
        let Some(ubuf) = &self.uniform_buf else {
            return;
        };
        let Some(item) = ctx.items.last() else {
            return;
        };
        let p = if item.payload.len() == std::mem::size_of::<FluidPayload>() {
            *bytemuck::from_bytes::<FluidPayload>(item.payload)
        } else {
            FluidPayload {
                anim_time: ctx.time,
                palette_id: 0.0,
                turbulence: 1.0,
                energy: 1.0,
                primary_rgb: [0.88, 0.19, 0.24, 1.0],
                gold_rgb: [1.0, 0.70, 0.18, 1.0],
                bg_rgb: [0.04, 0.025, 0.035, 1.0],
                vortices: [[0.0; 4]; 8],
            }
        };
        let u = FluidUniformsGpu {
            rect: item.rect,
            vp_time: [ctx.viewport[0], ctx.viewport[1], ctx.time, p.anim_time],
            params: [p.palette_id, p.turbulence, p.energy, 0.0],
            primary_rgb: p.primary_rgb,
            gold_rgb: p.gold_rgb,
            bg_rgb: p.bg_rgb,
            vortices: p.vortices,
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
