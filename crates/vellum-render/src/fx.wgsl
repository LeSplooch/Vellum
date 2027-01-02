// Vellum Spatial Depth — 18-Mode Procedural GPU Effects Shader
// Modes (params.x):
//   0 = Ambient Light Bleed Pool (radial colored velvet spill)
//   1 = Shimmering Particle Spoiler Veil (2-layer jitter particles + dissolve)
//   2 = 270-degree Radial Arc Gauge (rounded caps + soft ambient glow + light/dark track polarity)
//   3 = Expanding Ripple Ring
//   4 = Candlelit Embers (discrete dust-mote sprite)
//   5 = Rotating Dual-Ring Luminous Orb
//   6 = Raytraced 3D Metallic Embossed Coin (Heads sun crest / Tails crescent moon + reeded edge)
//   7 = Raymarched 3D Sculpted Die (d6 w/ carved pips & faceted crystal polyhedron)
//   8 = Theatrical Spotlight & Impact Starburst Flare
//   9 = 360-degree Circular Progress Ring (12 o'clock clockwise + optional thumb dot + polarity)
//  10 = Anti-Aliased Analytical Vector Capsule / Line Segment (gradient-capable)
//  11 = Anti-Aliased Analytical Sloped Area Trapezoid (chart fill gradient)
//  12 = Analytical 45-degree Chamfered / Beveled HUD Rect SDF (vertical shade + top bevel sheen)
//  13 = Single-Quad Tactical HUD Grid + Radial Optical Vignette + Scanline Sweep
//  14 = Analytical Technical Partial Circular Arc Ring
//  15 = Live Rotating Radar Sweep Cone + Concentric Range Rings + Crosshairs
//  16 = Volumetric Atmospheric Depth Backdrop (dual drifting light lobes + vignette + IGN dither)
//  17 = Interactive Pointer-Reactive Surface Spotlight (rounded or chamfered specular border & wash)

struct Uniforms {
    viewport: vec2<f32>,
    time: f32,
    scale: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct InstanceIn {
    @location(0) rect: vec4<f32>,      // x, y, w, h (physical px)
    @location(1) color_a: vec4<f32>,   // linear RGBA
    @location(2) color_b: vec4<f32>,   // linear RGBA
    @location(3) params: vec4<f32>,    // kind, p1, p2, p3
    @location(4) clip_rect: vec4<f32>, // x, y, w, h (physical px)
};

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) world_pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) rect: vec4<f32>,
    @location(3) color_a: vec4<f32>,
    @location(4) color_b: vec4<f32>,
    @location(5) params: vec4<f32>,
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
    out.uv = frac;
    out.rect = inst.rect;
    out.color_a = inst.color_a;
    out.color_b = inst.color_b;
    let pulse = 0.92 + 0.08 * sin(u.time * 0.9 + inst.params.y * 6.28);
    let w_val = select(inst.params.w, pulse, inst.params.x < 0.5);
    out.params = vec4<f32>(inst.params.x, inst.params.y, inst.params.z, w_val);
    return out;
}

fn hash21(p_in: vec2<f32>) -> f32 {
    var p = fract(p_in * vec2<f32>(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

// Deterministic Mali-safe Interleaved Gradient Noise (triangular [-1, 1], zero arrays).
fn ign_dither(pos: vec2<f32>) -> f32 {
    let n1 = fract(52.9829189 * fract(dot(pos, vec2<f32>(0.06711056, 0.00583715))));
    let n2 = fract(52.9829189 * fract(dot(pos + vec2<f32>(1.0, 1.0), vec2<f32>(0.06711056, 0.00583715))));
    return n1 - n2;
}

fn dither_linear(rgb: vec3<f32>, pos: vec2<f32>) -> vec3<f32> {
    let luma = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let step_lin = max(0.0003, sqrt(max(luma, 0.0)) * 0.0038);
    return max(rgb + vec3<f32>(ign_dither(pos) * step_lin), vec3<f32>(0.0));
}

fn sd_chamfer_box(p: vec2<f32>, half_sz: vec2<f32>, c_in: f32, mask: i32) -> f32 {
    let c = clamp(c_in, 0.0, min(half_sz.x, half_sz.y));
    let q = abs(p) - half_sz;
    var d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
    let k_diag = 0.70710678;
    let cut_lim = half_sz.x + half_sz.y - c;
    if ((mask & 1) != 0) { d = max(d, ((-p.x - p.y) - cut_lim) * k_diag); }
    if ((mask & 2) != 0) { d = max(d, (( p.x - p.y) - cut_lim) * k_diag); }
    if ((mask & 4) != 0) { d = max(d, (( p.x + p.y) - cut_lim) * k_diag); }
    if ((mask & 8) != 0) { d = max(d, ((-p.x + p.y) - cut_lim) * k_diag); }
    return d;
}

fn sd_round_rect(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let rad = min(r, min(b.x, b.y));
    let q = abs(p) - b + vec2<f32>(rad);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - rad;
}

fn rot_x(v: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3<f32>(v.x, v.y * c - v.z * s, v.y * s + v.z * c);
}

fn rot_y(v: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3<f32>(v.x * c + v.z * s, v.y, -v.x * s + v.z * c);
}

fn rot_z(v: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3<f32>(v.x * c - v.y * s, v.x * s + v.y * c, v.z);
}

fn sd_star4(p: vec2<f32>, r: f32) -> f32 {
    let a = abs(p);
    let s = a.x + a.y;
    let m = min(a.x, a.y);
    return (s * 0.55 + m * 1.15) - r;
}

fn coin_heads_relief(fp: vec2<f32>) -> f32 {
    let r = length(fp);
    let outer_rim = smoothstep(0.60, 0.635, r) * (1.0 - smoothstep(0.70, 0.725, r));
    let ang = atan2(fp.y, fp.x);
    let beads = smoothstep(0.55, 0.85, cos(ang * 32.0)) * smoothstep(0.625, 0.64, r) * (1.0 - smoothstep(0.675, 0.69, r)) * 0.35;
    let inner_ring = smoothstep(0.525, 0.542, r) * (1.0 - smoothstep(0.562, 0.58, r)) * 0.85;
    // Radiant 8-point sun / star crest
    let ray_wave = pow(0.5 + 0.5 * cos(ang * 8.0), 4.0);
    let star_rad = 0.24 + 0.24 * ray_wave;
    let star = (1.0 - smoothstep(star_rad - 0.03, star_rad + 0.015, r)) * 0.92;
    let core_ring = (1.0 - smoothstep(0.14, 0.165, abs(r - 0.18))) * 0.45;
    let crown_core = 1.0 - smoothstep(0.08, 0.105, r);
    let spark = (1.0 - smoothstep(0.0, 0.03, sd_star4(fp, 0.12))) * 0.4;
    return clamp(outer_rim + beads + inner_ring + star * 0.82 + core_ring + crown_core * 0.45 + spark, 0.0, 1.35);
}

fn coin_tails_relief(fp: vec2<f32>) -> f32 {
    let r = length(fp);
    let outer_rim = smoothstep(0.60, 0.635, r) * (1.0 - smoothstep(0.70, 0.725, r));
    let ang = atan2(fp.y, fp.x);
    let beads = smoothstep(0.55, 0.85, cos(ang * 32.0)) * smoothstep(0.625, 0.64, r) * (1.0 - smoothstep(0.675, 0.69, r)) * 0.35;
    let inner_ring = smoothstep(0.525, 0.542, r) * (1.0 - smoothstep(0.562, 0.58, r)) * 0.85;
    // Sculpted crescent moon + four-point stars
    let d_outer = length(fp - vec2<f32>(-0.04, -0.01)) - 0.32;
    let d_cut = length(fp - vec2<f32>(0.10, 0.055)) - 0.275;
    let d_moon = max(d_outer, -d_cut);
    let moon = (1.0 - smoothstep(-0.01, 0.025, d_moon)) * 1.08;
    let st1 = (1.0 - smoothstep(-0.006, 0.014, sd_star4(fp - vec2<f32>(0.18, 0.13), 0.10))) * 1.0;
    let st2 = (1.0 - smoothstep(-0.006, 0.014, sd_star4(fp - vec2<f32>(0.24, -0.06), 0.062))) * 0.85;
    let st3 = (1.0 - smoothstep(-0.006, 0.012, sd_star4(fp - vec2<f32>(0.09, -0.02), 0.048))) * 0.72;
    return clamp(outer_rim + beads + inner_ring + moon + st1 + st2 + st3, 0.0, 1.35);
}

fn pip_spot(uv: vec2<f32>, c: vec2<f32>) -> f32 {
    return length(uv - c) - 0.072;
}

fn d6_pip_sdf(face_id: i32, uv: vec2<f32>) -> f32 {
    let o = 0.21;
    var d = 10.0;
    if (face_id == 1) {
        d = min(d, length(uv) - 0.095);
    } else if (face_id == 2) {
        d = min(d, pip_spot(uv, vec2<f32>(-o, -o)));
        d = min(d, pip_spot(uv, vec2<f32>(o, o)));
    } else if (face_id == 3) {
        d = min(d, pip_spot(uv, vec2<f32>(-o, -o)));
        d = min(d, pip_spot(uv, vec2<f32>(0.0, 0.0)));
        d = min(d, pip_spot(uv, vec2<f32>(o, o)));
    } else if (face_id == 4) {
        d = min(d, pip_spot(uv, vec2<f32>(-o, -o)));
        d = min(d, pip_spot(uv, vec2<f32>(o, -o)));
        d = min(d, pip_spot(uv, vec2<f32>(-o, o)));
        d = min(d, pip_spot(uv, vec2<f32>(o, o)));
    } else if (face_id == 5) {
        d = min(d, pip_spot(uv, vec2<f32>(-o, -o)));
        d = min(d, pip_spot(uv, vec2<f32>(o, -o)));
        d = min(d, pip_spot(uv, vec2<f32>(0.0, 0.0)));
        d = min(d, pip_spot(uv, vec2<f32>(-o, o)));
        d = min(d, pip_spot(uv, vec2<f32>(o, o)));
    } else {
        d = min(d, pip_spot(uv, vec2<f32>(-o, -o)));
        d = min(d, pip_spot(uv, vec2<f32>(-o, 0.0)));
        d = min(d, pip_spot(uv, vec2<f32>(-o, o)));
        d = min(d, pip_spot(uv, vec2<f32>(o, -o)));
        d = min(d, pip_spot(uv, vec2<f32>(o, 0.0)));
        d = min(d, pip_spot(uv, vec2<f32>(o, o)));
    }
    return d;
}

fn d6_face_sample(p: vec3<f32>) -> vec3<f32> {
    let ap = abs(p);
    var face_id = 1;
    var uv = p.xy;
    if (ap.z >= ap.x && ap.z >= ap.y) {
        if (p.z >= 0.0) { face_id = 1; uv = p.xy; }
        else { face_id = 6; uv = vec2<f32>(-p.x, p.y); }
    } else if (ap.x >= ap.y) {
        if (p.x >= 0.0) { face_id = 2; uv = vec2<f32>(-p.z, p.y); }
        else { face_id = 5; uv = vec2<f32>(p.z, p.y); }
    } else {
        if (p.y >= 0.0) { face_id = 3; uv = vec2<f32>(p.x, -p.z); }
        else { face_id = 4; uv = vec2<f32>(p.x, p.z); }
    }
    return vec3<f32>(uv, f32(face_id));
}

fn sd_round_box3(p: vec3<f32>, b: vec3<f32>, r: f32) -> f32 {
    let q = abs(p) - b;
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0) - r;
}

fn sd_poly_gem(p: vec3<f32>) -> f32 {
    // Faceted crystal gem (intersection of symmetric icosahedral/dodecahedral planes)
    let r = 0.56;
    let phi = 0.8506508;
    let psi = 0.5257311;
    var d = dot(abs(p), normalize(vec3<f32>(0.0, 1.0, 0.0))) - r * 1.02;
    d = max(d, dot(abs(p), normalize(vec3<f32>(0.0, 0.0, 1.0))) - r * 0.94);
    d = max(d, dot(abs(p), normalize(vec3<f32>(1.0, 0.0, 0.0))) - r * 1.00);
    d = max(d, dot(abs(p), normalize(vec3<f32>(phi, psi, 0.0))) - r * 0.96);
    d = max(d, dot(abs(p), normalize(vec3<f32>(0.0, phi, psi))) - r * 0.95);
    d = max(d, dot(abs(p), normalize(vec3<f32>(psi, 0.0, phi))) - r * 0.95);
    d = max(d, dot(abs(p), vec3<f32>(0.5773503, 0.5773503, 0.5773503)) - r * 0.93);
    return d - 0.032;
}

fn sd_die(p: vec3<f32>, is_poly: bool) -> f32 {
    if (is_poly) {
        return sd_poly_gem(p);
    }
    return sd_round_box3(p, vec3<f32>(0.42), 0.098);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let kind = i32(round(in.params.x));
    let t = u.time;

    if (kind == 0) {
        // Ambient Light Bleed Pool (cubic radial falloff + vertex-precomputed pulse)
        let p = (in.uv - 0.5) * 2.0;
        let f = max(1.0 - length(p), 0.0);
        let a = f * f * f * in.color_a.a * in.params.w;
        if (a < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(in.color_a.rgb * a, a);
    }

    if (kind == 1) {
        // Shimmering Particle Spoiler Veil (organic stardust jitter + dissolves cleanly as p1: 0 -> 1)
        let reveal = clamp(in.params.y, 0.0, 1.0);
        let half_s = in.rect.zw * 0.5;
        let lp = in.world_pos - (in.rect.xy + half_s);
        let mask_d = sd_round_rect(lp, half_s, min(half_s.y, 8.0));
        let edge_aa = 1.0 - smoothstep(-0.8, 0.8, mask_d);
        let bg_a = (1.0 - reveal) * in.color_b.a * edge_aa;
        var col = in.color_b.rgb * bg_a;
        var alpha = bg_a;

        // Two offset particle layers so dots look organic, never grid-aligned
        var sp_acc = vec3<f32>(0.0);
        var sp_a_acc = 0.0;
        for (var layer = 0; layer < 2; layer = layer + 1) {
            let cell = select(6.4, 9.2, layer == 1);
            let offset_l = select(vec2<f32>(0.0, 0.0), vec2<f32>(3.1, 4.7), layer == 1);
            let pos_l = in.world_pos + offset_l;
            let grid = floor(pos_l / cell);
            let h = hash21(grid + vec2<f32>(f32(layer) * 41.0, 13.7));
            let h2 = hash21(grid + vec2<f32>(17.3, 9.1 + f32(layer) * 29.0));
            let h3 = hash21(grid + vec2<f32>(7.9, 31.4 + f32(layer) * 11.0));
            let jitter = (vec2<f32>(h, h2) - 0.5) * 0.62;
            let drift = vec2<f32>(sin(t * 1.4 + h * 12.0), cos(t * 1.1 + h2 * 10.0)) * (0.12 + reveal * 0.45);
            let local = fract(pos_l / cell) - 0.5 - jitter - drift;
            let radius = mix(0.14, 0.30, h3);
            let sparkle = smoothstep(radius, 0.02, length(local));
            let twinkle = 0.28 + 0.72 * pow(0.5 + 0.5 * sin(t * (2.2 + h * 3.4) + h2 * 6.28), 2.0);
            let life = smoothstep(reveal - 0.25, reveal + 0.05, h3);
            let sp_col = mix(in.color_a.rgb, vec3<f32>(0.85, 0.72, 1.0), h2);
            let sa = sparkle * twinkle * life * (1.0 - reveal * 0.92) * edge_aa * 0.92;
            sp_acc += sp_col * sa;
            sp_a_acc = max(sp_a_acc, sa);
        }
        col = col + sp_acc;
        alpha = max(alpha, sp_a_acc);
        if (alpha < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(col, min(alpha, 1.0));
    }

    if (kind == 2) {
        // 270-degree Radial Arc Gauge: p1 = value 0..1, p2 = thickness px
        let pct = clamp(in.params.y, 0.0, 1.0);
        let thick = max(in.params.z, 4.0);
        let dim = min(in.rect.z, in.rect.w);
        let r_mid = dim * 0.5 - thick * 0.72 - 6.0;
        let p = in.world_pos - (in.rect.xy + in.rect.zw * 0.5);
        let dist = length(p);

        // Angle from bottom-left (~135 deg) clockwise 270 deg to bottom-right (~405 deg)
        let raw_ang = atan2(p.y, p.x); // -pi..pi, 0 = right, pi/2 = down
        var a_norm = raw_ang - 2.3561945; // shift 135 deg to 0
        if (a_norm < 0.0) { a_norm += 6.2831853; }
        let span = 4.712389; // 270 deg
        let in_span = a_norm / span;

        let ring_d = abs(dist - r_mid) - thick * 0.5;
        let aa = 1.0;

        // Track with rounded endcaps
        let start_cap = length(p - vec2<f32>(cos(2.3561945), sin(2.3561945)) * r_mid) - thick * 0.5;
        let end_cap = length(p - vec2<f32>(cos(0.7853982), sin(0.7853982)) * r_mid) - thick * 0.5;
        let d_track = select(min(start_cap, end_cap), ring_d, in_span >= 0.0 && in_span <= 1.0);
        let is_light = in.params.w > 0.5;
        let track_base_a = select(0.16, 0.18, is_light);
        let track_col = select(
            mix(vec3<f32>(0.88, 0.86, 0.94), in.color_a.rgb, 0.14),
            vec3<f32>(0.10, 0.09, 0.13),
            is_light,
        );
        let track_a = (1.0 - smoothstep(-aa, aa, d_track)) * track_base_a;
        let track_rgb = track_col * track_a;

        // Active fill arc with rounded endcaps + soft warm ambient glow (clean premultiplied over)
        let fill_end_ang = 2.3561945 + span * pct;
        let f_end_cap = length(p - vec2<f32>(cos(fill_end_ang), sin(fill_end_ang)) * r_mid) - thick * 0.5;
        let d_fill = select(min(start_cap, f_end_cap), ring_d, in_span >= 0.0 && in_span <= pct);
        let fill_a = (1.0 - smoothstep(-aa, aa, d_fill)) * select(0.0, 1.0, pct > 0.005);
        let glow_norm = clamp(max(d_fill, 0.0) / 7.5, 0.0, 1.0);
        let glow_a = exp(-glow_norm * glow_norm * 4.5) * (1.0 - smoothstep(0.65, 1.0, glow_norm)) * 0.032 * select(0.0, 1.0, pct > 0.005);

        let grad_t = clamp(in_span / max(pct, 0.001), 0.0, 1.0);
        let grad_col = mix(in.color_b.rgb, in.color_a.rgb, grad_t);
        // Premultiplied source-over: track -> glow -> solid fill
        let g_rgb = grad_col * glow_a;
        var out_rgb = g_rgb + track_rgb * (1.0 - glow_a);
        var out_a = glow_a + track_a * (1.0 - glow_a);
        let f_rgb = grad_col * fill_a;
        out_rgb = f_rgb + out_rgb * (1.0 - fill_a);
        out_a = fill_a + out_a * (1.0 - fill_a);
        if (out_a < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(out_rgb, out_a);
    }

    if (kind == 3) {
        // Expanding Ripple Ring: p1 = progress 0..1
        let prog = clamp(in.params.y, 0.0, 1.0);
        let p = (in.uv - 0.5) * 2.0;
        let r = length(p);
        let radius = mix(0.08, 0.96, prog);
        let rd = (r - radius) * 14.0;
        let ring = exp(-(rd * rd));
        let fade = (1.0 - prog);
        let a = ring * fade * in.color_a.a;
        if (a < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(in.color_a.rgb * a, a);
    }

    if (kind == 4) {
        // Discrete candlelit dust-mote sprite (p1 = twinkle brightness 0..1)
        let p = (in.uv - 0.5) * 2.0;
        let r2 = dot(p, p);
        let speck = exp(-r2 * 14.0);
        let halo = exp(-r2 * 3.8) * 0.16;
        let ea = (speck + halo) * in.params.y * in.color_a.a * 0.85;
        if (ea < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(in.color_a.rgb * ea, min(ea, 1.0));
    }

    if (kind == 5) {
        // Rotating Dual-Ring Luminous Orb
        let p = (in.uv - 0.5) * 2.0;
        let r = length(p);
        let ang = atan2(p.y, p.x);
        let core = exp(-r * r * 14.0);
        let d1 = (r - 0.64) * 16.0;
        let d2 = (r - 0.84) * 18.0;
        let r1 = exp(-(d1 * d1)) * (0.5 + 0.5 * sin(ang * 3.0 + t * 2.2));
        let r2 = exp(-(d2 * d2)) * (0.5 + 0.5 * cos(ang * 2.0 - t * 1.7));
        let rgb = in.color_a.rgb * (core * 0.95 + r1 * 0.8) + in.color_b.rgb * (r2 * 0.8 + core * 0.35);
        let a = clamp(core + r1 + r2, 0.0, 1.0) * in.color_a.a;
        if (a < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(rgb * a, a);
    }

    if (kind == 6) {
        // Raytraced 3D Metallic Embossed Coin
        let p = (in.uv - 0.5) * 2.0;
        let flip = in.params.y;
        let tilt = in.params.z;
        let glint = in.params.w;

        let ro0 = vec3<f32>(0.0, 0.0, 3.05);
        let rd0 = normalize(vec3<f32>(p.x, -p.y, -2.25));
        let yaw = sin(tilt * 1.7) * 0.24;
        let roll = tilt * 0.38;
        let ro = rot_x(rot_y(rot_z(ro0, roll), yaw), flip);
        let rd = rot_x(rot_y(rot_z(rd0, roll), yaw), flip);

        let coin_r = 0.72;
        let half_h = 0.088;
        var t_best = 100.0;
        var hit_kind = 0; // 1 = front (+z heads), 2 = back (-z tails), 3 = reeded edge

        // Caps (+half_h and -half_h)
        if (abs(rd.z) > 0.0001) {
            let tf = (half_h - ro.z) / rd.z;
            if (tf > 0.0 && tf < t_best) {
                let hp = ro + rd * tf;
                if (dot(hp.xy, hp.xy) <= coin_r * coin_r) {
                    t_best = tf;
                    hit_kind = 1;
                }
            }
            let tb = (-half_h - ro.z) / rd.z;
            if (tb > 0.0 && tb < t_best) {
                let hp = ro + rd * tb;
                if (dot(hp.xy, hp.xy) <= coin_r * coin_r) {
                    t_best = tb;
                    hit_kind = 2;
                }
            }
        }
        // Cylinder side wall
        let qa = rd.x * rd.x + rd.y * rd.y;
        if (qa > 0.0001) {
            let qb = 2.0 * (ro.x * rd.x + ro.y * rd.y);
            let qc = ro.x * ro.x + ro.y * ro.y - coin_r * coin_r;
            let disc = qb * qb - 4.0 * qa * qc;
            if (disc >= 0.0) {
                let sq = sqrt(disc);
                let t0 = (-qb - sq) / (2.0 * qa);
                if (t0 > 0.0 && t0 < t_best) {
                    let hp = ro + rd * t0;
                    if (abs(hp.z) <= half_h) {
                        t_best = t0;
                        hit_kind = 3;
                    }
                }
            }
        }

        if (hit_kind == 0) {
            return vec4<f32>(0.0);
        }

        let hp = ro + rd * t_best;
        let v_dir = -rd;
        let key_l = normalize(rot_x(rot_y(rot_z(vec3<f32>(-0.55, 0.72, 0.92), roll), yaw), flip));
        let rim_l = normalize(rot_x(rot_y(rot_z(vec3<f32>(0.75, -0.35, 0.60), roll), yaw), flip));
        let fill_l = normalize(rot_x(rot_y(rot_z(vec3<f32>(0.35, 0.55, -0.75), roll), yaw), flip));

        var n = vec3<f32>(0.0, 0.0, 1.0);
        var base_col = in.color_a.rgb;
        var dark_col = in.color_a.rgb * 0.42;
        var spec_col = vec3<f32>(1.0, 0.95, 0.80);
        var alpha = in.color_a.a;
        var relief = 0.0;

        if (hit_kind == 1) {
            let fp = hp.xy;
            let rr = length(fp);
            let e = 0.014;
            let h0 = coin_heads_relief(fp);
            let hx = coin_heads_relief(fp + vec2<f32>(e, 0.0));
            let hy = coin_heads_relief(fp + vec2<f32>(0.0, e));
            relief = h0;
            n = normalize(vec3<f32>((h0 - hx) * 7.2, (h0 - hy) * 7.2, 1.0));
            let brush = 0.94 + 0.06 * sin(rr * 85.0 + fp.x * 16.0);
            base_col = mix(in.color_a.rgb * 0.62, in.color_a.rgb * 1.18, clamp(h0 * 0.75, 0.0, 1.0)) * brush;
            dark_col = in.color_a.rgb * 0.28;
            spec_col = vec3<f32>(1.0, 0.94, 0.72);
            alpha *= smoothstep(coin_r, coin_r - 0.018, rr);
        } else if (hit_kind == 2) {
            let fp = vec2<f32>(-hp.x, hp.y);
            let rr = length(fp);
            let e = 0.014;
            let h0 = coin_tails_relief(fp);
            let hx = coin_tails_relief(fp + vec2<f32>(e, 0.0));
            let hy = coin_tails_relief(fp + vec2<f32>(0.0, e));
            relief = h0;
            n = normalize(vec3<f32>((hx - h0) * 7.2, (h0 - hy) * 7.2, -1.0));
            let brush = 0.93 + 0.07 * sin(rr * 78.0 - fp.y * 14.0);
            base_col = mix(in.color_b.rgb * 0.56, in.color_b.rgb * 1.24, clamp(h0 * 0.78, 0.0, 1.0)) * brush;
            dark_col = in.color_b.rgb * 0.24;
            spec_col = vec3<f32>(0.90, 0.86, 1.0);
            alpha *= smoothstep(coin_r, coin_r - 0.018, rr);
        } else {
            let ang = atan2(hp.y, hp.x);
            let reed = sin(ang * 48.0);
            let tang = vec3<f32>(-hp.y, hp.x, 0.0) / max(length(hp.xy), 0.001);
            let rn = vec3<f32>(hp.x, hp.y, 0.0) / max(length(hp.xy), 0.001);
            n = normalize(rn + tang * reed * 0.42);
            let edge_mix = 0.5 + 0.5 * (hp.z / half_h);
            base_col = mix(in.color_b.rgb * 0.78, in.color_a.rgb * 1.12, edge_mix) * (0.68 + 0.38 * max(reed, -0.3));
            dark_col = vec3<f32>(0.12, 0.08, 0.06);
            spec_col = vec3<f32>(1.0, 0.94, 0.76);
            alpha *= 0.98;
        }

        let ndl_k = max(dot(n, key_l), 0.0);
        let ndl_r = max(dot(n, rim_l), 0.0);
        let ndl_f = max(dot(n, fill_l), 0.0);
        let hk = normalize(key_l + v_dir);
        let hr = normalize(rim_l + v_dir);
        let spec_k = pow(max(dot(n, hk), 0.0), 34.0);
        let spec_r = pow(max(dot(n, hr), 0.0), 20.0);
        let fresnel = pow(1.0 - max(dot(n, v_dir), 0.0), 3.0);

        // Sweeping diagonal metallic sheen
        let sweep_pos = (hp.x * 0.78 + hp.y * 0.62) - (fract(glint * 0.5) * 3.0 - 1.5);
        let sheen = exp(-sweep_pos * sweep_pos * 14.0) * (0.35 + 0.45 * clamp(relief, 0.2, 1.2));

        var col = dark_col * 0.45
            + base_col * (0.28 + 0.88 * ndl_k + 0.22 * ndl_f)
            + spec_col * (spec_k * 1.15 + sheen * 0.85)
            + vec3<f32>(0.76, 0.64, 1.0) * (ndl_r * 0.26 + spec_r * 0.48 + fresnel * 0.38);
        let boost = clamp(glint * 0.14, 0.0, 0.30);
        col = col * (1.0 + boost);
        let a = clamp(alpha, 0.0, 1.0);
        if (a < 0.002) { return vec4<f32>(0.0); }
        return vec4<f32>(col * a, a);
    }

    if (kind == 7) {
        // Raymarched 3D Sculpted Die (d6 beveled cube w/ carved pips OR crystal polyhedron gem)
        let p = (in.uv - 0.5) * 2.0;
        let rx = in.params.y;
        let ry = in.params.z;
        let is_poly = in.params.w >= 5.0;
        let roll_z = select(in.params.w, in.params.w - 10.0, is_poly);

        let ro0 = vec3<f32>(0.0, 0.0, 2.75);
        let rd0 = normalize(vec3<f32>(p.x, -p.y, -2.15));
        let ro = rot_y(rot_x(rot_z(ro0, roll_z), rx), ry);
        let rd = rot_y(rot_x(rot_z(rd0, roll_z), rx), ry);

        var t_ray = 0.0;
        var hit = false;
        var min_d = 10.0;
        for (var i = 0; i < 28; i = i + 1) {
            let pos = ro + rd * t_ray;
            let d = sd_die(pos, is_poly);
            min_d = min(min_d, d);
            if (d < 0.004) {
                hit = true;
                break;
            }
            if (t_ray > 4.6) {
                break;
            }
            t_ray += d;
        }
        if (!hit) {
            return vec4<f32>(0.0);
        }

        let hp = ro + rd * t_ray;
        let e = 0.008;
        let g = vec3<f32>(
            sd_die(hp + vec3<f32>(e, 0.0, 0.0), is_poly) - sd_die(hp - vec3<f32>(e, 0.0, 0.0), is_poly),
            sd_die(hp + vec3<f32>(0.0, e, 0.0), is_poly) - sd_die(hp - vec3<f32>(0.0, e, 0.0), is_poly),
            sd_die(hp + vec3<f32>(0.0, 0.0, e), is_poly) - sd_die(hp - vec3<f32>(0.0, 0.0, e), is_poly),
        );
        var n = normalize(g);
        let v_dir = -rd;
        let key_l = normalize(rot_y(rot_x(rot_z(vec3<f32>(-0.52, 0.78, 0.85), roll_z), rx), ry));
        let rim_l = normalize(rot_y(rot_x(rot_z(vec3<f32>(0.80, -0.35, 0.55), roll_z), rx), ry));

        var base_col = in.color_a.rgb;
        var pip_mask = 0.0;
        var bevel_glow = 0.0;

        if (!is_poly) {
            let fs = d6_face_sample(hp);
            let face_id = i32(round(fs.z));
            let fuv = fs.xy;
            let ap = abs(hp);
            let e_max = max(ap.x, max(ap.y, ap.z));
            let edge_pair = (ap.x + ap.y + ap.z) - e_max - min(ap.x, min(ap.y, ap.z));
            bevel_glow = smoothstep(0.32, 0.44, edge_pair) * smoothstep(0.36, 0.48, e_max);

            let pd = d6_pip_sdf(face_id, fuv);
            let in_flat = smoothstep(0.38, 0.46, e_max);
            pip_mask = (1.0 - smoothstep(-0.014, 0.010, pd)) * in_flat;
            let rim_socket = (1.0 - smoothstep(0.0, 0.025, abs(pd))) * in_flat;
            base_col = mix(in.color_a.rgb, in.color_b.rgb * 1.15, bevel_glow * 0.48);
            if (pip_mask > 0.01) {
                base_col = mix(base_col, in.color_b.rgb * 1.32, pip_mask);
            }
            if (rim_socket > 0.01) {
                n = normalize(n - vec3<f32>(fuv.x, fuv.y, 0.0) * rim_socket * 0.12);
            }
        } else {
            let core_fres = pow(1.0 - max(dot(n, v_dir), 0.0), 2.1);
            let facet_glow = smoothstep(0.18, 0.92, core_fres);
            base_col = mix(in.color_a.rgb * 0.85, in.color_b.rgb * 1.12, facet_glow * 0.62);
            bevel_glow = facet_glow * 0.72;
        }

        let ndl_k = max(dot(n, key_l), 0.0);
        let ndl_r = max(dot(n, rim_l), 0.0);
        let hk = normalize(key_l + v_dir);
        let spec_k = pow(max(dot(n, hk), 0.0), 38.0);
        let fresnel = pow(1.0 - max(dot(n, v_dir), 0.0), 3.0);

        var col = base_col * (0.34 + 0.88 * ndl_k)
            + in.color_b.rgb * (pip_mask * 0.58 + bevel_glow * 0.24 + ndl_r * 0.20)
            + vec3<f32>(1.0, 0.96, 0.88) * (spec_k * 0.95)
            + vec3<f32>(0.78, 0.66, 1.0) * (fresnel * 0.42);
        let a = clamp(in.color_a.a, 0.0, 1.0);
        if (a < 0.002) { return vec4<f32>(0.0); }
        return vec4<f32>(col * a, a);
    }

    if (kind == 8) {
        // kind == 8: Theatrical Spotlight & Impact Starburst Flare
        // params.y = burst_progress (0 = steady spotlight only, >0 = expanding burst), params.z = intensity, params.w = spin_seed
        let p = (in.uv - 0.5) * 2.0;
        let r = length(p);
        let ang = atan2(p.y, p.x);
        let burst = clamp(in.params.y, 0.0, 1.0);
        let intensity = max(in.params.z, 0.0);
        let seed = in.params.w;

        let spot = exp(-r * r * 2.8) * 0.48;
        let ray_a = pow(0.5 + 0.5 * sin(ang * 10.0 + t * 0.75 + seed), 4.0);
        let ray_b = pow(0.5 + 0.5 * cos(ang * 6.0 - t * 0.45 + seed * 1.7), 3.0);
        let rays_falloff = exp(-r * 1.9) * smoothstep(0.0, 0.14, r);
        let rays = (ray_a * 0.65 + ray_b * 0.35) * rays_falloff * (0.14 + 0.42 * (1.0 - burst) * select(0.0, 1.0, burst > 0.001));

        var ring = 0.0;
        var flash = 0.0;
        if (burst > 0.001) {
            let rr = mix(0.08, 0.94, 1.0 - pow(1.0 - burst, 2.2));
            let rd = (r - rr) * 14.0;
            ring = exp(-(rd * rd)) * (1.0 - burst) * 0.85;
            let rr2 = mix(0.04, 0.72, burst);
            let rd2 = (r - rr2) * 18.0;
            ring += exp(-(rd2 * rd2)) * (1.0 - burst) * 0.48;
            flash = exp(-r * r * 8.5) * pow(1.0 - burst, 2.8) * 0.95;
        }

        let mix_t = clamp(0.5 + 0.5 * sin(ang * 3.0 + t * 0.5), 0.0, 1.0);
        let ray_col = mix(in.color_a.rgb, in.color_b.rgb, mix_t);
        let rgb = in.color_a.rgb * (spot + flash) + ray_col * (rays + ring);
        let a = clamp((spot * 0.72 + rays + ring + flash) * intensity, 0.0, 1.0);
        if (a < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(rgb * a, a);
    }

    if (kind == 9) {
        // kind == 9: 360-degree Circular Progress Ring (12 o'clock clockwise)
        // params.y = pct (0..1), params.z = thickness px, params.w = handle_r px (>=0 dark, <-0.5 encodes -(handle_r + 1) light)
        let pct = clamp(in.params.y, 0.0, 1.0);
        let thick = max(in.params.z, 2.0);
        let is_light = in.params.w < -0.5;
        let handle_r = select(max(in.params.w, 0.0), max(abs(in.params.w) - 1.0, 0.0), is_light);
        let dim = min(in.rect.z, in.rect.w);
        let pad = min(5.0 * u.scale, max(dim * 0.12, 1.0));
        let r_mid = max(dim * 0.5 - thick * 0.5 - pad, 1.0);
        let p = in.world_pos - (in.rect.xy + in.rect.zw * 0.5);
        let dist = length(p);
        let aa = 1.0;

        let ring_d = abs(dist - r_mid) - thick * 0.5;
        let track_base_a = select(0.16, 0.18, is_light);
        let track_col = select(
            mix(vec3<f32>(0.88, 0.86, 0.94), in.color_a.rgb, 0.14),
            vec3<f32>(0.10, 0.09, 0.13),
            is_light,
        );
        let track_a = (1.0 - smoothstep(-aa, aa, ring_d)) * track_base_a;
        let track_rgb = track_col * track_a;

        // Clockwise angle starting at 12 o'clock (0, -1) -> 0.0, 3 o'clock (1, 0) -> 0.25, etc.
        var a = atan2(p.x, -p.y);
        if (a < 0.0) { a += 6.2831853; }
        let frac = a / 6.2831853;

        let full_circle = pct >= 0.998;
        let has_fill = pct > 0.002;
        let start_pos = vec2<f32>(0.0, -r_mid);
        let end_ang = pct * 6.2831853;
        let end_pos = vec2<f32>(sin(end_ang), -cos(end_ang)) * r_mid;
        let start_cap = length(p - start_pos) - thick * 0.5;
        let end_cap = length(p - end_pos) - thick * 0.5;
        let in_arc = frac <= pct;
        let d_arc = select(min(start_cap, end_cap), ring_d, in_arc);
        let d_fill = select(d_arc, ring_d, full_circle);

        let arc_grad = select(clamp(frac / max(pct, 0.001), 0.0, 1.0), 0.0, !in_arc && start_cap < end_cap);
        let grad_t = select(arc_grad, frac, full_circle);
        let grad_col = mix(in.color_b.rgb, in.color_a.rgb, grad_t);
        let fill_opacity = clamp(mix(in.color_b.a, in.color_a.a, grad_t), 0.0, 1.0);

        let fill_a = (1.0 - smoothstep(-aa, aa, d_fill)) * select(0.0, 1.0, has_fill) * fill_opacity;
        let glow_norm = clamp(max(d_fill, 0.0) / (7.5 * u.scale), 0.0, 1.0);
        let glow_a = exp(-glow_norm * glow_norm * 4.5) * (1.0 - smoothstep(0.65, 1.0, glow_norm)) * 0.045 * select(0.0, 1.0, has_fill) * fill_opacity;

        let g_rgb = grad_col * glow_a;
        var out_rgb = g_rgb + track_rgb * (1.0 - glow_a);
        var out_a = glow_a + track_a * (1.0 - glow_a);
        let f_rgb = grad_col * fill_a;
        out_rgb = f_rgb + out_rgb * (1.0 - fill_a);
        out_a = fill_a + out_a * (1.0 - fill_a);

        if (handle_r > 0.5) {
            let h_dist = length(p - end_pos);
            let h_op = clamp(in.color_a.a, 0.0, 1.0);
            let halo_a = (1.0 - smoothstep(-aa, aa, h_dist - (handle_r + 2.5 * u.scale))) * 0.28 * h_op;
            let halo_rgb = in.color_a.rgb * halo_a;
            out_rgb = halo_rgb + out_rgb * (1.0 - halo_a);
            out_a = halo_a + out_a * (1.0 - halo_a);
            let dot_a = (1.0 - smoothstep(-aa, aa, h_dist - handle_r)) * h_op;
            let dot_col = mix(in.color_a.rgb, vec3<f32>(1.0, 0.98, 0.94), 0.28);
            let dot_rgb = dot_col * dot_a;
            out_rgb = dot_rgb + out_rgb * (1.0 - dot_a);
            out_a = dot_a + out_a * (1.0 - dot_a);
        }

        if (out_a < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(out_rgb, min(out_a, 1.0));
    }

    if (kind == 10) {
        // kind == 10: Anti-Aliased Analytical Vector Capsule / Line Segment
        // params.y = half_width_px, params.z = pad_px, params.w = flip_y (0 = TL->BR, 1 = BL->TR)
        let half_w = max(in.params.y, 0.5);
        let pad_px = max(in.params.z, 0.5);
        let flip_y = in.params.w > 0.5;
        let size = in.rect.zw;
        let local = in.uv * size;
        let a = select(vec2<f32>(pad_px, pad_px), vec2<f32>(pad_px, size.y - pad_px), flip_y);
        let b = select(vec2<f32>(size.x - pad_px, size.y - pad_px), vec2<f32>(size.x - pad_px, pad_px), flip_y);
        let ab = b - a;
        let ab_len2 = dot(ab, ab);
        let proj = select(clamp(dot(local - a, ab) / ab_len2, 0.0, 1.0), 0.0, ab_len2 < 0.0001);
        let closest = a + ab * proj;
        let dist = length(local - closest) - half_w;
        let aa = 0.75;
        let cov = 1.0 - smoothstep(-aa, aa, dist);
        let col = mix(in.color_a, in.color_b, proj);
        let out_a = cov * clamp(col.a, 0.0, 1.0);
        if (out_a < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(col.rgb * out_a, out_a);
    }

    if (kind == 11) {
        // kind == 11: Anti-Aliased Analytical Sloped Area Trapezoid (chart fill gradient)
        // params.y = y_left_norm (0..1 from top of rect), params.z = y_right_norm (0..1 from top of rect)
        let y_left = clamp(in.params.y, 0.0, 1.0);
        let y_right = clamp(in.params.z, 0.0, 1.0);
        let h = max(in.rect.w, 1.0);
        let y_edge = mix(y_left, y_right, in.uv.x) * h;
        let y_px = in.uv.y * h;
        let d_below = y_px - y_edge;
        let mask = smoothstep(-0.75, 0.75, d_below);
        let span = max(h - y_edge, 1.0);
        let grad_t = clamp(max(d_below, 0.0) / span, 0.0, 1.0);
        let col = mix(in.color_a, in.color_b, grad_t);
        let out_a = mask * clamp(col.a, 0.0, 1.0);
        if (out_a < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(col.rgb * out_a, out_a);
    }

    if (kind == 12) {
        // kind == 12: Analytical 45-degree Chamfered / Beveled HUD Rect SDF
        // params.y = chamfer_px, params.z = border_width_px, params.w = corner bitmask (1=TL, 2=TR, 4=BR, 8=BL)
        let size = in.rect.zw;
        let half_sz = size * 0.5;
        let p = in.uv * size - half_sz;
        let c = clamp(in.params.y, 0.0, min(half_sz.x, half_sz.y));
        let bw = max(in.params.z, 0.0);
        let mask = i32(round(in.params.w));

        let d = sd_chamfer_box(p, half_sz, c, mask);

        let aa = 0.75;
        let fill_cov = 1.0 - smoothstep(-aa, aa, d);
        let inner_cov = 1.0 - smoothstep(-aa, aa, d + bw);
        let border_cov = max(fill_cov - inner_cov, 0.0) * select(0.0, 1.0, bw > 0.05);

        let shade = mix(1.045, 0.945, clamp(in.uv.y, 0.0, 1.0));
        let bg_a = fill_cov * clamp(in.color_a.a, 0.0, 1.0);
        let bg_rgb = in.color_a.rgb * shade * bg_a;
        let top_px = in.uv.y * size.y;
        let top_bevel = exp(-max(top_px, 0.0) * 0.85) * fill_cov * 0.075 * clamp(in.color_b.a, 0.0, 1.0);
        let glow_band = exp(-max(-d, 0.0) / max(16.0 * u.scale, 1.0)) * 0.075 * fill_cov * clamp(in.color_b.a, 0.0, 1.0);
        let brd_a = border_cov * clamp(in.color_b.a, 0.0, 1.0);

        let bevel_rgb = mix(in.color_b.rgb, vec3<f32>(1.0, 0.98, 0.96), 0.35);
        var out_rgb = bg_rgb * (1.0 - glow_band) + in.color_b.rgb * glow_band;
        var out_a = clamp(bg_a * (1.0 - glow_band) + glow_band, 0.0, 1.0);
        out_rgb = bevel_rgb * top_bevel + out_rgb * (1.0 - top_bevel);
        out_a = top_bevel + out_a * (1.0 - top_bevel);
        out_rgb = in.color_b.rgb * brd_a + out_rgb * (1.0 - brd_a);
        out_a = brd_a + out_a * (1.0 - brd_a);
        if (out_a < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(dither_linear(out_rgb, in.pos.xy), min(out_a, 1.0));
    }

    if (kind == 13) {
        // kind == 13: Single-Quad Tactical HUD Grid + Atmospheric Core Glow + Scanline Sweep
        // params.y = grid_spacing_px, params.z = scanline_speed (0 = static), params.w = glow_intensity (0..1)
        let spacing = max(in.params.y, 12.0);
        let scan_speed = max(in.params.z, 0.0);
        let glow_int = clamp(in.params.w, 0.0, 1.0);
        let local = in.uv * in.rect.zw;

        let gx = abs(fract(local.x / spacing + 0.5) - 0.5) * spacing;
        let gy = abs(fract(local.y / spacing + 0.5) - 0.5) * spacing;
        let line_x = 1.0 - smoothstep(0.45, 1.15, gx);
        let line_y = 1.0 - smoothstep(0.45, 1.15, gy);
        let vig_d = length((in.uv - vec2<f32>(0.5, 0.44)) * vec2<f32>(1.18, 1.28));
        let grid_vig = mix(0.24, 1.0, exp(-vig_d * vig_d * 1.4));
        let grid_a = max(line_x, line_y) * 0.062 * grid_vig * clamp(in.color_a.a, 0.0, 1.0);
        let cross_a = (1.0 - smoothstep(0.9, 2.2, length(vec2<f32>(gx, gy)))) * 0.125 * grid_vig * clamp(in.color_b.a, 0.0, 1.0);

        let d_center = length((in.uv - vec2<f32>(0.5, 0.36)) * vec2<f32>(1.15, 1.45));
        let d_top = length((in.uv - vec2<f32>(0.5, 0.0)) * vec2<f32>(1.45, 2.25));
        let glow_a = (exp(-d_center * d_center * 3.2) * 0.14 + exp(-d_top * d_top * 4.4) * 0.11) * glow_int * clamp(in.color_a.a, 0.0, 1.0);

        let scan_y = fract(t * scan_speed * 0.11) * 1.25 - 0.125;
        let scan_d = abs(in.uv.y - scan_y) / 0.065;
        let scan_a = exp(-scan_d * scan_d * 2.5) * 0.045 * select(0.0, 1.0, scan_speed > 0.001) * clamp(in.color_b.a, 0.0, 1.0);

        let rgb = in.color_a.rgb * (grid_a + glow_a) + in.color_b.rgb * (cross_a + scan_a);
        let out_a = clamp(grid_a + glow_a + cross_a + scan_a, 0.0, 1.0);
        if (out_a < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(dither_linear(rgb, in.pos.xy), out_a);
    }

    if (kind == 14) {
        // kind == 14: Analytical Technical Partial Circular Arc Ring (flat radial endcaps)
        // params.y = start_angle_rad, params.z = sweep_angle_rad (0..2pi), params.w = thickness_px
        let start_ang = in.params.y;
        let sweep = clamp(in.params.z, 0.0, 6.2831853);
        let thick = max(in.params.w, 1.0);
        if (sweep < 0.002) { return vec4<f32>(0.0); }

        let p = in.world_pos - (in.rect.xy + in.rect.zw * 0.5);
        let dim = min(in.rect.z, in.rect.w);
        let r_mid = max(dim * 0.5 - thick * 0.5 - 2.0 * u.scale, 1.0);
        let dist = length(p);
        let d_radial = abs(dist - r_mid) - thick * 0.5;

        let half_sweep = sweep * 0.5;
        let mid_ang = start_ang + half_sweep;
        let raw_delta = atan2(p.y, p.x) - mid_ang;
        let d_ang = atan2(sin(raw_delta), cos(raw_delta));
        let ang_dist_px = (abs(d_ang) - half_sweep) * max(dist, 1.0);
        let d_arc = select(max(d_radial, ang_dist_px), d_radial, sweep >= 6.281);

        let aa = 0.85;
        let fill_cov = 1.0 - smoothstep(-aa, aa, d_arc);
        let glow_norm = clamp(max(d_arc, 0.0) / max(6.0 * u.scale, 1.0), 0.0, 1.0);
        let glow_a = exp(-glow_norm * glow_norm * 4.2) * (1.0 - smoothstep(0.6, 1.0, glow_norm)) * 0.12;

        let grad_t = clamp((d_ang + half_sweep) / max(sweep, 0.001), 0.0, 1.0);
        let col = mix(in.color_b, in.color_a, grad_t);
        let op = clamp(col.a, 0.0, 1.0);
        let fa = fill_cov * op;
        let ga = glow_a * op;
        let out_a = clamp(fa + ga * (1.0 - fa), 0.0, 1.0);
        if (out_a < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(col.rgb * out_a, out_a);
    }

    if (kind == 15) {
        // kind == 15: Live Rotating Radar Sweep Cone + Concentric Range Rings + Crosshairs
        // params.y = sweep_angle_rad, params.z = trail_width_rad, params.w = concentric ring_count
        let sweep_ang = in.params.y;
        let trail_rad = clamp(in.params.z, 0.15, 3.14);
        let ring_count = max(round(in.params.w), 1.0);
        let p = in.world_pos - (in.rect.xy + in.rect.zw * 0.5);
        let rad = max(min(in.rect.z, in.rect.w) * 0.5 - 2.0 * u.scale, 1.0);
        let dist = length(p);
        let disc = 1.0 - smoothstep(-0.85, 0.85, dist - rad);
        if (disc < 0.001) { return vec4<f32>(0.0); }

        let ring_step = rad / ring_count;
        let ring_mod = abs(fract(dist / ring_step + 0.5) - 0.5) * ring_step;
        let rings_a = (1.0 - smoothstep(0.45, 1.2, ring_mod)) * 0.22 * disc;
        let outer_a = (1.0 - smoothstep(-0.85, 0.85, abs(dist - rad) - 0.85 * u.scale)) * 0.65;
        let cross_a = max(1.0 - smoothstep(0.4, 1.1, abs(p.x)), 1.0 - smoothstep(0.4, 1.1, abs(p.y))) * 0.14 * disc;

        let ang = atan2(p.y, p.x);
        var behind = sweep_ang - ang;
        behind = behind - floor(behind / 6.2831853) * 6.2831853;
        let trail_t = clamp(1.0 - behind / trail_rad, 0.0, 1.0);
        let wedge_a = pow(trail_t, 2.1) * 0.30 * select(0.0, 1.0, behind <= trail_rad) * disc;

        let ray_dir = vec2<f32>(cos(sweep_ang), sin(sweep_ang));
        let ray_proj = dot(p, ray_dir);
        let ray_perp = abs(p.x * (-ray_dir.y) + p.y * ray_dir.x);
        let ray_a = (1.0 - smoothstep(0.55, 1.55, ray_perp)) * select(0.0, 1.0, ray_proj >= 0.0 && ray_proj <= rad) * 0.92;

        let base_a = clamp((rings_a + outer_a + cross_a + wedge_a) * clamp(in.color_a.a, 0.0, 1.0), 0.0, 1.0);
        let beam_a = clamp(ray_a * clamp(in.color_b.a, 0.0, 1.0), 0.0, 1.0);
        let out_rgb = in.color_b.rgb * beam_a + in.color_a.rgb * base_a * (1.0 - beam_a);
        let out_a = clamp(beam_a + base_a * (1.0 - beam_a), 0.0, 1.0);
        if (out_a < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(dither_linear(out_rgb, in.pos.xy), out_a);
    }

    if (kind == 16) {
        // kind == 16: Volumetric Atmospheric Depth Backdrop
        // params.y = drift_speed (0 = static 0-FPS idle), params.z = intensity (0..1), params.w = vignette (0..1)
        let speed = max(in.params.y, 0.0);
        let intensity = clamp(in.params.z, 0.0, 1.5);
        let vig_strength = clamp(in.params.w, 0.0, 1.0);
        let phase = t * speed;
        let drift_a = vec2<f32>(sin(phase * 0.23) * 0.08, cos(phase * 0.17) * 0.06);
        let drift_b = vec2<f32>(cos(phase * 0.19) * 0.09, sin(phase * 0.14) * 0.07);

        let c_a = vec2<f32>(0.22, 0.18) + drift_a;
        let c_b = vec2<f32>(0.80, 0.78) + drift_b;
        let d_a = length((in.uv - c_a) * vec2<f32>(1.15, 1.45));
        let d_b = length((in.uv - c_b) * vec2<f32>(1.20, 1.40));
        let lobe_a = exp(-d_a * d_a * 2.5) * clamp(in.color_a.a, 0.0, 1.0) * intensity;
        let lobe_b = exp(-d_b * d_b * 2.8) * clamp(in.color_b.a, 0.0, 1.0) * intensity;
        let glow_rgb = in.color_a.rgb * lobe_a + in.color_b.rgb * lobe_b;
        let glow_a = clamp(lobe_a + lobe_b * (1.0 - lobe_a), 0.0, 1.0);

        // Optical edge vignette darkened softly toward corners (zero arrays).
        let vp = (in.uv - vec2<f32>(0.5, 0.46)) * vec2<f32>(1.55, 1.50);
        let vig_a = smoothstep(0.45, 1.45, dot(vp, vp)) * vig_strength;
        let out_rgb = glow_rgb;
        let out_a = clamp(glow_a + vig_a * (1.0 - glow_a), 0.0, 1.0);
        if (out_a < 0.001) { return vec4<f32>(0.0); }
        return vec4<f32>(dither_linear(out_rgb, in.pos.xy), out_a);
    }

    // kind == 17: Interactive Pointer-Reactive Surface Spotlight
    // params.y = pointer_u, params.z = pointer_v, params.w = >=0 rounded radius px,
    // (-1024..0) diagonal chamfer px (mask 5), <=-1024 packed -((mask+1)*1024 + chamfer_px)
    let size = in.rect.zw;
    let half_sz = size * 0.5;
    let p = in.uv * size - half_sz;
    let corner_p = in.params.w;
    var d = 0.0;
    if (corner_p <= -1024.0) {
        let encoded = abs(corner_p);
        let mask_plus_one = floor(encoded / 1024.0);
        let chamfer_px = encoded - mask_plus_one * 1024.0;
        let mask = i32(round(mask_plus_one)) - 1;
        d = sd_chamfer_box(p, half_sz, chamfer_px, mask);
    } else if (corner_p < 0.0) {
        d = sd_chamfer_box(p, half_sz, abs(corner_p), 5);
    } else {
        d = sd_round_rect(p, half_sz, corner_p);
    }
    let aa = 0.85;
    let fill_cov = 1.0 - smoothstep(-aa, aa, d);
    if (fill_cov < 0.001) { return vec4<f32>(0.0); }

    let ptr_local = (vec2<f32>(in.params.y, in.params.z) - 0.5) * size;
    let dist_ptr = length(p - ptr_local);
    let spot_rad = clamp(min(size.x, size.y) * 0.85, 110.0 * u.scale, 280.0 * u.scale);
    if (dist_ptr >= spot_rad * 1.15) { return vec4<f32>(0.0); }

    let falloff = pow(clamp(1.0 - dist_ptr / spot_rad, 0.0, 1.0), 2.1);
    let border_w = max(1.25 * u.scale, 1.0);
    let inner_cov = 1.0 - smoothstep(-aa, aa, d + border_w);
    let border_cov = max(fill_cov - inner_cov, 0.0);

    let wash_a = fill_cov * falloff * clamp(in.color_a.a, 0.0, 1.0);
    let edge_a = border_cov * pow(clamp(1.0 - dist_ptr / (spot_rad * 0.92), 0.0, 1.0), 1.55) * clamp(in.color_b.a, 0.0, 1.0);
    let out_rgb = in.color_b.rgb * edge_a + in.color_a.rgb * wash_a * (1.0 - edge_a);
    let out_a = clamp(edge_a + wash_a * (1.0 - edge_a), 0.0, 1.0);
    if (out_a < 0.001) { return vec4<f32>(0.0); }
    return vec4<f32>(dither_linear(out_rgb, in.pos.xy), out_a);
}
