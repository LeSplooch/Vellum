//! Custom WGSL [`CustomDrawPass`] ported directly from Vellum's `StudioMixerApp`:
//! a real GPU-accelerated 32-band segmented LED spectrum analyzer + dual-trace phosphor
//! oscilloscope interleaved in exact Z-order inside Vellum's live `DrawList`.

use bytemuck::{Pod, Zeroable};
use vellum::prelude::*;

const SPECTRUM_WGSL: &str = r#"
struct SpectrumUniforms {
    rect: vec4<f32>,
    vp_time_bpm: vec4<f32>,
    gains: vec4<f32>,
    primary_rgb: vec4<f32>,
    gold_rgb: vec4<f32>,
    bg_rgb: vec4<f32>,
    bands: array<vec4<f32>, 8>,
};

@group(0) @binding(0) var<uniform> u: SpectrumUniforms;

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
    let vw = max(u.vp_time_bpm.x, 1.0);
    let vh = max(u.vp_time_bpm.y, 1.0);
    let ndc = vec2<f32>((wp.x / vw) * 2.0 - 1.0, 1.0 - (wp.y / vh) * 2.0);
    var out: VertexOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = c;
    return out;
}

fn read_band(idx: u32) -> f32 {
    let clamped = min(idx, 31u);
    let vec_i = clamped / 4u;
    let lane = clamped % 4u;
    let v = u.bands[vec_i];
    if (lane == 0u) {
        return v.x;
    } else if (lane == 1u) {
        return v.y;
    } else if (lane == 2u) {
        return v.z;
    }
    return v.w;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let time = u.vp_time_bpm.z;
    let gain = clamp(u.gains.x, 0.0, 1.25);
    let playing = u.gains.y;
    let accent_shift = u.gains.z;

    let prim = u.primary_rgb.xyz;
    let gold = u.gold_rgb.xyz;
    let bg_base = u.bg_rgb.xyz;

    var col = mix(bg_base * 0.72, bg_base * 1.15 + prim * 0.06, 1.0 - uv.y);

    let h_grid = abs(fract(uv.y * 4.0) - 0.5);
    let v_grid = abs(fract(uv.x * 8.0) - 0.5);
    let grid_h_line = smoothstep(0.475, 0.5, h_grid);
    let grid_v_line = smoothstep(0.485, 0.5, v_grid);
    col += prim * max(grid_h_line * 0.24, grid_v_line * 0.14);

    let num_bars = 32.0;
    let fx = uv.x * num_bars;
    let bar_idx = u32(clamp(floor(fx), 0.0, 31.0));
    let cell_x = fract(fx);
    let y_up = 1.0 - uv.y;

    let level = clamp(read_band(bar_idx) * gain, 0.03, 0.96);
    let in_col = step(0.14, cell_x) * step(cell_x, 0.86);
    let seg_f = fract(y_up * 22.0);
    let in_seg = smoothstep(0.08, 0.22, seg_f) * (1.0 - smoothstep(0.84, 0.95, seg_f));

    if (y_up <= level) {
        let c_low = mix(prim * 0.58, prim * 0.88, accent_shift);
        let c_mid = mix(prim, gold, 0.36);
        let c_hi  = gold;
        let c_hot = mix(gold, vec3<f32>(1.0, 0.95, 0.92), 0.55);
        var bar_col = mix(c_low, c_mid, smoothstep(0.08, 0.50, y_up));
        bar_col = mix(bar_col, c_hi, smoothstep(0.52, 0.78, y_up));
        bar_col = mix(bar_col, c_hot, smoothstep(0.78, 0.94, y_up));

        let mask = in_col * (0.36 + 0.64 * in_seg);
        col = mix(col, bar_col, mask * 0.92);
    }

    let peak_y = min(level + 0.034, 0.98);
    let peak_dist = abs(y_up - peak_y);
    let peak_cap = in_col * exp(-peak_dist * 135.0);
    col += mix(gold, vec3<f32>(1.0, 0.96, 0.86), 0.45) * peak_cap * 0.95;

    let low_e = read_band(2u);
    let mid_e = read_band(10u);
    let hi_e  = read_band(22u);
    let phase = time * (2.6 + playing * 3.8);
    let env = sin(uv.x * 3.14159265);
    let amp = (0.10 + 0.20 * clamp(gain, 0.2, 1.0)) * env;

    let wave_l = 0.43
        + amp * (
            sin(uv.x * 12.566 + phase) * (0.45 + 0.55 * low_e)
            + sin(uv.x * 28.0 - phase * 1.45) * (0.28 + 0.45 * mid_e)
            + sin(uv.x * 54.0 + phase * 2.1) * (0.14 + 0.25 * hi_e)
        ) * 0.52;
    let wave_r = 0.49
        + amp * (
            cos(uv.x * 12.566 + phase * 0.96 + 0.7) * (0.42 + 0.52 * low_e)
            + sin(uv.x * 31.0 - phase * 1.32 + 1.2) * (0.26 + 0.42 * mid_e)
            + cos(uv.x * 48.0 + phase * 1.85) * (0.14 + 0.25 * hi_e)
        ) * 0.52;

    let dl = abs(uv.y - wave_l);
    let dr = abs(uv.y - wave_r);
    let glow_l = exp(-dl * 68.0) * 0.95 + exp(-dl * 18.0) * 0.28;
    let glow_r = exp(-dr * 68.0) * 0.85 + exp(-dr * 18.0) * 0.24;

    col += gold * glow_l;
    col += mix(prim, vec3<f32>(1.0, 0.95, 0.98), 0.32) * glow_r;

    let vig = 1.0 - 0.24 * dot(uv - vec2<f32>(0.5), uv - vec2<f32>(0.5));
    col *= vig;

    return vec4<f32>(col, 1.0);
}
"#;

/// Payload serialized into `DrawList::push_custom` for [`SpectrumAnalyzerPass`].
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct SpectrumPayload {
    pub bpm: f32,
    pub master_gain: f32,
    pub playing: f32,
    pub accent_shift: f32,
    pub primary_rgb: [f32; 4],
    pub gold_rgb: [f32; 4],
    pub bg_rgb: [f32; 4],
    pub bands: [f32; 32],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct SpectrumUniformsGpu {
    rect: [f32; 4],
    vp_time_bpm: [f32; 4],
    gains: [f32; 4],
    primary_rgb: [f32; 4],
    gold_rgb: [f32; 4],
    bg_rgb: [f32; 4],
    bands: [[f32; 4]; 8],
}

/// Real custom WGSL pass registered via `renderer.register_custom_pass`.
pub struct SpectrumAnalyzerPass {
    pipeline: Option<wgpu::RenderPipeline>,
    pipeline_format: Option<wgpu::TextureFormat>,
    uniform_buf: Option<wgpu::Buffer>,
    bind_group: Option<wgpu::BindGroup>,
}

impl Default for SpectrumAnalyzerPass {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectrumAnalyzerPass {
    pub fn new() -> Self {
        Self {
            pipeline: None,
            pipeline_format: None,
            uniform_buf: None,
            bind_group: None,
        }
    }

    /// Synthesizes lively musical 32-band harmonic levels for the spectrum analyzer.
    pub fn synthesize_bands(time: f32, bpm: f32, playing: bool) -> [f32; 32] {
        let mut bands = [0.0f32; 32];
        let beat_hz = (bpm / 60.0).clamp(0.5, 4.0);
        let t = if playing { time } else { 1.35 };
        let kick = ((t * beat_hz * std::f32::consts::TAU).sin() * 0.5 + 0.5).powf(3.0);
        let snare = (((t * beat_hz * 0.5 + 0.25) * std::f32::consts::TAU).sin() * 0.5 + 0.5).powf(4.0);

        for (i, slot) in bands.iter_mut().enumerate() {
            let f = i as f32 / 31.0;
            let low = (1.0 - f * 1.9).clamp(0.0, 1.0) * (0.42 + 0.52 * kick);
            let mid = (1.0 - ((f - 0.36) * 2.8).abs()).clamp(0.0, 1.0)
                * (0.30 + 0.44 * snare + 0.18 * (t * 3.1 + i as f32 * 0.45).sin().abs());
            let hi = ((f - 0.45) * 1.8).clamp(0.0, 1.0)
                * (0.16 + 0.38 * (t * 5.7 + i as f32 * 0.92).cos().abs());
            let ripple = 0.08 * (t * 2.2 + i as f32 * 0.35).sin().abs();
            *slot = (low + mid + hi + ripple).clamp(0.06, 0.95);
        }
        bands
    }

    fn ensure_pipeline(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        if self.pipeline.is_some() && self.pipeline_format == Some(format) {
            return;
        }
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vellum_web_spectrum_wgsl"),
            source: wgpu::ShaderSource::Wgsl(SPECTRUM_WGSL.into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vellum_web_spectrum_bgl"),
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
            label: Some("vellum_web_spectrum_ubuf"),
            size: std::mem::size_of::<SpectrumUniformsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vellum_web_spectrum_bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vellum_web_spectrum_pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vellum_web_spectrum_pipeline"),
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

impl CustomDrawPass for SpectrumAnalyzerPass {
    fn prepare(&mut self, ctx: &CustomPrepareContext<'_>) {
        self.ensure_pipeline(ctx.device, ctx.format);
        let Some(ubuf) = &self.uniform_buf else {
            return;
        };
        let Some(item) = ctx.items.last() else {
            return;
        };
        let payload = if item.payload.len() == std::mem::size_of::<SpectrumPayload>() {
            *bytemuck::from_bytes::<SpectrumPayload>(item.payload)
        } else {
            SpectrumPayload {
                bpm: 124.0,
                master_gain: 0.92,
                playing: 1.0,
                accent_shift: 0.0,
                primary_rgb: [0.88, 0.19, 0.24, 1.0],
                gold_rgb: [1.0, 0.70, 0.18, 1.0],
                bg_rgb: [0.04, 0.025, 0.035, 1.0],
                bands: Self::synthesize_bands(ctx.time, 124.0, true),
            }
        };
        let mut packed = [[0.0f32; 4]; 8];
        for (i, slot) in packed.iter_mut().enumerate() {
            *slot = [
                payload.bands[i * 4],
                payload.bands[i * 4 + 1],
                payload.bands[i * 4 + 2],
                payload.bands[i * 4 + 3],
            ];
        }
        let u = SpectrumUniformsGpu {
            rect: item.rect,
            vp_time_bpm: [ctx.viewport[0], ctx.viewport[1], ctx.time, payload.bpm],
            gains: [payload.master_gain, payload.playing, payload.accent_shift, 0.0],
            primary_rgb: payload.primary_rgb,
            gold_rgb: payload.gold_rgb,
            bg_rgb: payload.bg_rgb,
            bands: packed,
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
