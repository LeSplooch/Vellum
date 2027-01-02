// Vellum textured quad shader for glyphs, vector SDF icons, rounded avatars, photos, sprites & emojis.

struct Uniforms {
    viewport: vec2<f32>,
    time: f32,
    scale: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var atlas_tex: texture_2d<f32>;
@group(1) @binding(1) var atlas_samp: sampler;

struct InstanceIn {
    @location(0) rect: vec4<f32>,      // x, y, w, h (physical px)
    @location(1) uv: vec4<f32>,        // u0, v0, u1, v1
    @location(2) tint: vec4<f32>,      // linear RGBA tint (applied to alpha mask or multiplied)
    @location(3) params: vec4<f32>,    // corner_radius, mode (0=rgba, 1=alpha_mask), opacity, edge_feather_px
    @location(4) clip_rect: vec4<f32>, // x, y, w, h (physical px)
};

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) world_pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) rect: vec4<f32>,
    @location(3) tint: vec4<f32>,
    @location(4) params: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstanceIn) -> VertexOut {
    let c = vec2<f32>(
        select(0.0, 1.0, vid == 1u || vid == 3u || vid == 4u),
        select(0.0, 1.0, vid == 2u || vid == 4u || vid == 5u),
    );
    let min_p = inst.rect.xy;
    let max_p = inst.rect.xy + inst.rect.zw;
    let clip_min = inst.clip_rect.xy;
    let clip_max = inst.clip_rect.xy + max(inst.clip_rect.zw, vec2<f32>(0.0));
    let c_min = max(min_p, clip_min);
    let c_max = min(max_p, clip_max);
    let visible = c_max.x > c_min.x && c_max.y > c_min.y;
    let wp = select(c_min, mix(c_min, c_max, c), visible);
    let frac = (wp - inst.rect.xy) / max(inst.rect.zw, vec2<f32>(1.0));
    let ndc = vec2<f32>(
        (wp.x / u.viewport.x) * 2.0 - 1.0,
        1.0 - (wp.y / u.viewport.y) * 2.0,
    );
    var out: VertexOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.world_pos = wp;
    out.uv = mix(inst.uv.xy, inst.uv.zw, frac);
    out.rect = inst.rect;
    out.tint = inst.tint;
    out.params = inst.params;
    return out;
}

fn sd_round_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let rad = min(max(r, 0.0), min(b.x, b.y));
    let q = abs(p) - b + vec2<f32>(rad);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - rad;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    var mask = 1.0;
    let radius = in.params.x;
    let feather = in.params.w;
    if (radius > 0.01 || feather > 0.01) {
        let half_s = in.rect.zw * 0.5;
        let p = in.world_pos - (in.rect.xy + half_s);
        let d = sd_round_box(p, half_s, radius);
        let aa = max(1.0, feather);
        mask = 1.0 - smoothstep(-aa * 0.65, aa * 0.65, d);
    }

    let sample = textureSample(atlas_tex, atlas_samp, in.uv);
    let mode = in.params.y;
    let opacity = in.params.z;

    var out_rgba: vec4<f32>;
    if (mode > 0.5) {
        // Alpha-mask mode (monochrome glyph / SDF icon tinted sharply by in.tint).
        // Polarity-aware optical gamma gives dark-on-light stems crisp weight (0.68) while
        // preserving classic velvety weight (0.80) for light glyphs and icons on dark surfaces.
        let fg_luma = dot(in.tint.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        let optical_gamma = mix(0.68, 0.80, smoothstep(0.04, 0.45, fg_luma));
        let cov = pow(clamp(sample.a, 0.0, 1.0), optical_gamma);
        let a = cov * in.tint.a * opacity * mask;
        out_rgba = vec4<f32>(in.tint.rgb * a, a);
    } else {
        // Full RGBA image mode (avatars, photos, banners, color emojis, stickers)
        let a = sample.a * in.tint.a * opacity * mask;
        out_rgba = vec4<f32>(sample.rgb * in.tint.rgb * a, a);
    }
    if (out_rgba.a < 0.001) {
        return vec4<f32>(0.0);
    }
    return out_rgba;
}
