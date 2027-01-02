// Vellum Spatial Depth — Instanced Analytical SDF + Per-Corner Radii + Soft Area Shadows
// + Unified Bubble Tail + Starlit Silk Wave Cloud Bubble
//
// Modes (sheen_params.w):
//   0.0 = Standard rounded box (+ outer Gaussian shadow, optional tail, top sheen, hairline border)
//   1.0 = Recessed inset well (+ soft inner shadow)
//   2.0 = Ambient light bleed pool (cubic radial falloff + vertex-side pulse)
//   3.0 = Discrete candlelit dust-mote ember sprite
//   4.0 = Starlit Silk Wave cloud bubble (+ 3 volumetric pearl trailing orbs)

struct Uniforms {
    viewport: vec2<f32>,
    time: f32,
    scale: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct InstanceIn {
    @location(0) rect: vec4<f32>,          // x, y, w, h (physical px)
    @location(1) radii: vec4<f32>,         // tl, tr, br, bl (or cloud [scale, seed, motion, show_dots])
    @location(2) color_top: vec4<f32>,     // linear RGBA
    @location(3) color_bot: vec4<f32>,     // linear RGBA
    @location(4) shadow_color: vec4<f32>,  // soft drop shadow OR colored ambient glow (linear RGBA)
    @location(5) shadow_params: vec4<f32>, // offset_x, offset_y, blur, spread
    @location(6) sheen_params: vec4<f32>,  // top_sheen_alpha, tail_dir (-1/0/+1), border_w, mode
    @location(7) border_color: vec4<f32>,  // linear RGBA
    @location(8) clip_rect: vec4<f32>,     // x, y, w, h (physical px)
};

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_and_half: vec4<f32>, // xy = local pos centered at rect center, zw = half_size
    @location(1) color_top: vec4<f32>,
    @location(2) color_bot: vec4<f32>,
    @location(3) shadow_color: vec4<f32>,
    @location(4) shadow_params: vec4<f32>,
    @location(5) sheen_params: vec4<f32>,
    @location(6) border_color: vec4<f32>,
    // Packed f16x4 radii [tl, tr, br, bl] (or cloud [scale, seed, 0, 0]) in 2 components
    // so total inter-stage components stay at 30 <= 31 (WebGL2 / GLES3 downlevel limit).
    @location(7) @interpolate(flat) packed_radii: vec2<u32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstanceIn) -> VertexOut {
    // Tight asymmetric quad expansion: zero outer shadow pad when no outer shadow or inset well.
    let blur = inst.shadow_params.z;
    let spread = inst.shadow_params.w;
    let ox = inst.shadow_params.x;
    let oy = inst.shadow_params.y;
    let tail_dir = inst.sheen_params.y;
    let mode = inst.sheen_params.w;
    let is_cloud = mode > 3.5;
    let is_fx_quad = mode > 1.5 && !is_cloud;
    let has_outer_shadow = !is_fx_quad && inst.shadow_color.a > 0.001 && (mode < 0.5 || is_cloud) && blur > 0.5;
    let sh_pad = select(0.0, blur * 2.15 + max(spread, 0.0), has_outer_shadow);
    let tail_l = select(0.0, 14.0, !is_fx_quad && !is_cloud && tail_dir < -0.5);
    let tail_r = select(0.0, 14.0, !is_fx_quad && !is_cloud && tail_dir > 0.5);
    let cloud_s = max(inst.radii.x, 0.5);
    let cloud_lobe_pad = 20.0 * cloud_s;
    let cloud_dot_x = select(0.0, 28.0 * cloud_s, inst.radii.w > 0.5);
    let cloud_dot_b = select(0.0, 26.0 * cloud_s, inst.radii.w > 0.5);
    let cloud_l = select(0.0, max(cloud_lobe_pad, select(0.0, cloud_dot_x, tail_dir < -0.5)), is_cloud);
    let cloud_r = select(0.0, max(cloud_lobe_pad, select(0.0, cloud_dot_x, tail_dir > 0.5)), is_cloud);
    let cloud_t = select(0.0, cloud_lobe_pad, is_cloud);
    let cloud_b = select(0.0, max(cloud_lobe_pad, cloud_dot_b), is_cloud);
    let base_pad = select(2.0, 0.0, is_fx_quad);
    let pad_l = select(0.0, max(0.0, sh_pad - ox), has_outer_shadow) + tail_l + cloud_l + base_pad;
    let pad_r = select(0.0, max(0.0, sh_pad + ox), has_outer_shadow) + tail_r + cloud_r + base_pad;
    let pad_t = select(0.0, max(0.0, sh_pad - oy), has_outer_shadow) + cloud_t + base_pad;
    let pad_b = select(0.0, max(0.0, sh_pad + oy), has_outer_shadow) + cloud_b + base_pad;

    let c = vec2<f32>(
        select(0.0, 1.0, vid == 1u || vid == 3u || vid == 4u),
        select(0.0, 1.0, vid == 2u || vid == 4u || vid == 5u),
    );
    let min_p = inst.rect.xy - vec2<f32>(pad_l, pad_t);
    let max_p = inst.rect.xy + inst.rect.zw + vec2<f32>(pad_r, pad_b);
    let clip_min = inst.clip_rect.xy;
    let clip_max = inst.clip_rect.xy + max(inst.clip_rect.zw, vec2<f32>(0.0));
    let c_min = max(min_p, clip_min);
    let c_max = min(max_p, clip_max);
    let visible = c_max.x > c_min.x && c_max.y > c_min.y;
    let wp = select(c_min, mix(c_min, c_max, c), visible);

    let ndc = vec2<f32>(
        (wp.x / u.viewport.x) * 2.0 - 1.0,
        1.0 - (wp.y / u.viewport.y) * 2.0,
    );

    let half_size = inst.rect.zw * 0.5;
    let center = inst.rect.xy + half_size;
    let packed_mode = select(mode, 4.0 + inst.radii.z + 2.0 * inst.radii.w, is_cloud);
    var out: VertexOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local_and_half = vec4<f32>(wp - center, half_size);
    out.color_top = inst.color_top;
    out.color_bot = inst.color_bot;
    out.shadow_color = inst.shadow_color;
    out.shadow_params = inst.shadow_params;
    out.sheen_params = vec4<f32>(inst.sheen_params.xyz, packed_mode);
    out.border_color = inst.border_color;
    let safe_radii = select(
        clamp(inst.radii, vec4<f32>(0.0), vec4<f32>(16384.0)),
        vec4<f32>(
            clamp(inst.radii.x, 0.0, 64.0),
            clamp(inst.radii.y, -16384.0, 16384.0),
            0.0,
            0.0,
        ),
        is_cloud,
    );
    out.packed_radii = vec2<u32>(
        pack2x16float(safe_radii.xy),
        pack2x16float(safe_radii.zw),
    );
    return out;
}

// Per-corner rounded box SDF (radii: x=tl, y=tr, z=br, w=bl) in screen space (+x right, +y down).
fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r_in: vec4<f32>) -> f32 {
    let r = max(r_in, vec4<f32>(0.0));
    let r_right = select(r.y, r.z, p.y > 0.0);
    let r_left = select(r.x, r.w, p.y > 0.0);
    let rad = min(select(r_left, r_right, p.x > 0.0), min(b.x, b.y));
    let q = abs(p) - b + vec2<f32>(rad);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - rad;
}

// Smooth curved bubble tail merged into the body with zero seam.
// Uses exact perpendicular-bisector circle tangent to (0, -h) and (w, 0) for a silky concave arc.
fn sd_bubble_tail(local_p: vec2<f32>, half_size: vec2<f32>, scale: f32, dir_sign: f32) -> f32 {
    let corner_x = half_size.x * dir_sign;
    let dx = (local_p.x - corner_x) * dir_sign;
    let dy = local_p.y - half_size.y; // 0 at bottom edge, negative upward

    let h = 15.0 * scale;
    let w = 9.5 * scale;
    let q = vec2<f32>(dx, dy);

    // Bounding box overlapping inside bubble by 3.5*scale so union has zero seam
    let d_bot = q.y;
    let d_inner = -(q.x + 3.5 * scale);
    let d_top = -(q.y + h);
    let d_right = q.x - w;
    let wedge = max(max(d_bot, d_top), max(d_inner, d_right));

    // Exact circle passing through p0=(0, -h) and p1=(w, 0), center on upper-right side
    let chord_len = length(vec2<f32>(w, h));
    let r_scoop = max(1.18 * chord_len, 0.55 * chord_len);
    let mid = vec2<f32>(0.5 * w, -0.5 * h);
    let normal = vec2<f32>(h, -w) / chord_len;
    let dist_center = sqrt(max(r_scoop * r_scoop - 0.25 * chord_len * chord_len, 0.0));
    let sc = mid + normal * dist_center;
    let d_scoop = r_scoop - length(q - sc);

    return max(wedge, d_scoop) - 0.35 * scale;
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}

fn sd_shape(p: vec2<f32>, half_size: vec2<f32>, radii: vec4<f32>, tail_dir: f32) -> f32 {
    var r = radii;
    if (tail_dir < -0.5) {
        r.w = 2.0;
    } else if (tail_dir > 0.5) {
        r.z = 2.0;
    }
    let d_box = sd_rounded_box(p, half_size, r);
    if (abs(tail_dir) < 0.5) {
        return d_box;
    }
    let tail_scale = clamp(half_size.y / 22.0, 0.78, 1.15);
    let d_tail = sd_bubble_tail(p, half_size, tail_scale, tail_dir);
    return smin(d_box, d_tail, 1.4);
}

fn over_pm(dst: vec4<f32>, src_rgb: vec3<f32>, src_a: f32) -> vec4<f32> {
    let a = clamp(src_a, 0.0, 1.0);
    return vec4<f32>(
        src_rgb * a + dst.rgb * (1.0 - a),
        a + dst.a * (1.0 - a),
    );
}

// Smooth C-infinity low-frequency silk wave targeting 2-3 broad undulations per wide edge
// and 1-1.5 along tall edges — asymmetric shaping lets crests billow outward freely while keeping
// inward troughs gently bounded (~2.65*s max) so nested content never collides with the glowing rim.
fn silk_wave_disp(
    p: vec2<f32>,
    half_size: vec2<f32>,
    s: f32,
    seed: f32,
    t_anim: f32,
    phase_off: f32,
) -> f32 {
    let cycles_x = clamp(half_size.x / (68.0 * s), 0.85, 2.4);
    let cycles_y = clamp(half_size.y / (54.0 * s), 0.65, 1.8);
    let nx = p.x / max(half_size.x, 1.0);
    let ny = p.y / max(half_size.y, 1.0);
    let u1 = nx * cycles_x * 3.14159265 + ny * 0.85 + t_anim * 0.52 + seed * 1.17 + phase_off;
    let u2 = nx * cycles_x * 1.72 - ny * cycles_y * 2.15 - t_anim * 0.37 + seed * 2.31 - phase_off * 0.72;
    let u3 = ny * cycles_y * 3.14159265 + nx * 1.12 + t_anim * 0.44 + seed * 0.63 + phase_off * 1.25;
    let wave = 0.54 * sin(u1) + 0.30 * cos(u2) + 0.24 * sin(u3);
    let shaped = wave * (0.92 + 0.20 * tanh(wave * 1.6));
    let amp = min(3.6 * s, min(half_size.x, half_size.y) * 0.115);
    return shaped * amp;
}

fn silk_base_box(p: vec2<f32>, half_size: vec2<f32>, s: f32) -> f32 {
    let inset = min(3.5 * s, min(half_size.x, half_size.y) * 0.16);
    let sb = max(half_size - vec2<f32>(inset), vec2<f32>(6.0 * s));
    let sr = min(20.0 * s, min(sb.x, sb.y) * 0.84);
    return sd_rounded_box(p, sb, vec4<f32>(sr));
}

// Crisp jewel-like 4-point diamond starlight sparkle with tight soft core.
fn star4_sparkle(dp: vec2<f32>, radius: f32) -> f32 {
    let r = max(radius, 0.5);
    let a = abs(dp) / r;
    let spike_h = exp(-a.x * 3.1 - a.y * 20.0);
    let spike_v = exp(-a.y * 3.1 - a.x * 20.0);
    let core = exp(-dot(a, a) * 9.5);
    let halo = exp(-dot(a, a) * 2.4) * 0.16;
    return clamp(max(max(spike_h, spike_v) * 0.95, core) + halo, 0.0, 1.0);
}

// Composites one volumetric pearl-lit trailing orb onto `out_in` (premultiplied).
fn composite_pearl_orb(
    out_in: vec4<f32>,
    p: vec2<f32>,
    center: vec2<f32>,
    r: f32,
    s: f32,
    color_bot_rgb: vec3<f32>,
    accent: vec3<f32>,
    border_alpha: f32,
) -> vec4<f32> {
    var out = out_in;
    let dp = p - center;
    let dist = length(dp) - r;
    let halo_a = exp(-max(dist, 0.0) / (r * 0.82 + 1.4 * s)) * 0.28 * border_alpha;
    if (halo_a > 0.002) {
        out = over_pm(out, accent, halo_a);
    }
    let orb_cov = 1.0 - smoothstep(-0.75, 0.75, dist);
    if (orb_cov > 0.001) {
        let n = dp / max(r, 0.001);
        let spec_pt = n - vec2<f32>(-0.30, -0.34);
        let spec = exp(-dot(spec_pt, spec_pt) * 7.0);
        let rim = smoothstep(0.42, 1.0, length(n));
        var orb_rgb = mix(color_bot_rgb, accent, 0.62 + 0.24 * rim);
        orb_rgb = mix(orb_rgb, vec3<f32>(1.0, 0.99, 0.96), spec * 0.92 + rim * 0.26);
        out = over_pm(out, orb_rgb, orb_cov * 0.98);
    }
    return out;
}

// Starlit Silk Wave cloud bubble + 3 volumetric pearl-lit trailing orbs.
fn render_starlit_silk_wave(
    in: VertexOut,
    p: vec2<f32>,
    half_size: vec2<f32>,
    s: f32,
    tail_dir: f32,
    seed: f32,
    t_anim: f32,
    show_dots: bool,
) -> vec4<f32> {
    let d_box = silk_base_box(p, half_size, s);
    let w_body = silk_wave_disp(p, half_size, s, seed, t_anim, 0.0);
    let w_veil = silk_wave_disp(p, half_size, s, seed, t_anim * 0.86, 1.45) * 1.24;
    let w_wisp = silk_wave_disp(p, half_size, s, seed, -t_anim * 0.72, 2.85) * 1.42;

    let d_body = d_box - w_body;
    let d_veil = (d_box - 1.3 * s) - w_veil;
    let d_wisp = (d_box + 4.8 * s) - w_wisp;

    let accent = in.border_color.rgb;
    let pearl = mix(accent, vec3<f32>(1.0, 0.975, 0.945), 0.50);
    let blur = in.shadow_params.z;
    let spread = in.shadow_params.w;

    // 1. Soft dark drop shadow beneath silk body
    var out = vec4<f32>(0.0);
    if (in.shadow_color.a > 0.001 && blur > 0.0) {
        let sp = p - in.shadow_params.xy;
        let d_sh_box = silk_base_box(sp, half_size + vec2<f32>(spread), s);
        let d_sh = d_sh_box - silk_wave_disp(sp, half_size, s, seed, t_anim, 0.0);
        let sh_a = soft_shadow(d_sh, blur) * in.shadow_color.a;
        out = vec4<f32>(in.shadow_color.rgb * sh_a, sh_a);
    }

    // 2. Soft luminous silk ambient aura
    let aura_a = exp(-max(d_body, 0.0) / (8.4 * s)) * 0.12 * in.border_color.a;
    out = over_pm(out, mix(accent, pearl, 0.14), aura_a);

    // 3. Soft smoky chiffon drape around `d_veil`
    let veil_line = exp(-abs(d_veil) / (4.8 * s)) * 0.09;
    let veil_wash = smoothstep(1.6 * s, -4.0 * s, d_veil) * 0.055;
    let veil_a = (veil_line + veil_wash) * in.border_color.a;
    out = over_pm(out, mix(accent, pearl, 0.36), veil_a);

    // 4. Translucent billowing chiffon-silk volume inside `d_body`
    let aa = 2.5 * s;
    let fill_cov = 1.0 - smoothstep(-aa * 0.7, aa * 0.7, d_body);
    if (fill_cov > 0.001) {
        let gy = clamp((p.y + half_size.y) / max(half_size.y * 2.0, 1.0), 0.0, 1.0);
        let nx = p.x / max(half_size.x, 1.0);
        let ny = p.y / max(half_size.y, 1.0);
        let center_r = clamp(length(vec2<f32>(nx * 0.86, ny)), 0.0, 1.0);
        var body = mix(in.color_top, in.color_bot, gy);
        let silk_depth = 1.0 + 0.025 * sin(nx * 2.1 + ny * 1.4 + t_anim * 0.35 + seed);
        let core_lift = mix(1.035, 0.955, center_r * center_r * 0.70);
        body = vec4<f32>(body.rgb * core_lift * silk_depth, body.a);

        // Soft, restrained inward silk haze hugging the outer perimeter
        let inner_glow = pow(smoothstep(-15.0 * s, -0.5 * s, d_body), 2.5);
        let top_bias = mix(0.06, 0.125, 1.0 - gy);
        body = vec4<f32>(
            mix(body.rgb, mix(accent, pearl, 0.16), inner_glow * top_bias),
            body.a,
        );

        // Delicate atmospheric edge wisp along the outer silk fold
        let edge_mask = smoothstep(-8.5 * s, -1.2 * s, d_body);
        let wisp_band = exp(-pow(d_wisp / (4.6 * s), 2.0)) * edge_mask * 0.075;
        body = vec4<f32>(
            mix(body.rgb, mix(accent, pearl, 0.34), wisp_band * in.border_color.a),
            body.a,
        );

        // Velvety silk rim shimmer
        let rim_shimmer = 0.86 + 0.14 * sin(nx * 2.4 - ny * 1.8 - t_anim * 0.65 + seed);
        let rim_band = exp(-pow((d_body + 1.0 * s) / (3.2 * s), 2.0));
        let rim_a = clamp(rim_band * 0.22 * in.border_color.a * rim_shimmer, 0.0, 1.0);
        body = vec4<f32>(
            mix(body.rgb, mix(accent, pearl, 0.22), rim_a),
            max(body.a, rim_a * 0.72),
        );

        out = over_pm(out, body.rgb, body.a * fill_cov);
    }

    // 5. Six deterministic outer-perimeter starlight dust motes with smooth rim fade
    let star_mask = smoothstep(0.9 * s, 3.6 * s, d_body);
    if (star_mask > 0.002) {
        let dir = select(-1.0, 1.0, tail_dir > 0.0);
        let drift_x = sin(t_anim * 0.42 + seed) * 1.1 * s;
        let drift_y = cos(t_anim * 0.36 + seed) * 1.0 * s;

        let s1_pos = vec2<f32>(dir * (half_size.x - 16.0 * s) + drift_x * 0.8, -(half_size.y + 8.5 * s) + drift_y);
        let s2_pos = vec2<f32>(-dir * (half_size.x + 8.5 * s) - drift_x, -half_size.y * 0.22 + drift_y * 0.8);
        let s3_pos = vec2<f32>(dir * (half_size.x + 8.8 * s) + drift_x * 0.6, half_size.y * 0.44 - drift_y * 0.6);

        let tw1 = 0.56 + 0.44 * sin(t_anim * 1.35 + seed * 1.7 + 0.4);
        let tw2 = 0.50 + 0.50 * sin(t_anim * 1.12 + seed * 2.3 + 2.1);
        let tw3 = 0.54 + 0.46 * sin(t_anim * 1.52 + seed * 0.9 + 4.0);

        let m1_pos = vec2<f32>(dir * (half_size.x - 5.0 * s) - drift_x * 0.5, -(half_size.y + 11.2 * s));
        let m2_pos = vec2<f32>(-dir * (half_size.x - 14.0 * s) + drift_x * 0.6, half_size.y + 8.0 * s);
        let m3_pos = vec2<f32>(dir * (half_size.x + 11.5 * s), -half_size.y * 0.52 + drift_y * 0.7);

        let sp_a = (star4_sparkle(p - s1_pos, 5.4 * s) * tw1
            + star4_sparkle(p - s2_pos, 4.6 * s) * tw2
            + star4_sparkle(p - s3_pos, 3.8 * s) * tw3) * 0.98;

        let mote1 = exp(-dot(p - m1_pos, p - m1_pos) / max(2.1 * s * s, 0.4)) * (0.52 + 0.42 * tw2);
        let mote2 = exp(-dot(p - m2_pos, p - m2_pos) / max(1.8 * s * s, 0.4)) * (0.46 + 0.38 * tw3);
        let mote3 = exp(-dot(p - m3_pos, p - m3_pos) / max(1.5 * s * s, 0.4)) * (0.42 + 0.36 * tw1);

        let star_a = clamp(sp_a + mote1 + mote2 + mote3, 0.0, 1.0) * star_mask * in.border_color.a;
        if (star_a > 0.002) {
            out = over_pm(out, mix(accent, vec3<f32>(1.0, 0.99, 0.96), 0.76), star_a);
        }
    }

    // 6. Volumetric pearl-lit descending trailing orbs toward tail side
    if (show_dots) {
        let dir = select(-1.0, 1.0, tail_dir > 0.0);
        let bob1 = 0.85 * sin(t_anim * 0.90 + seed) * s;
        let bob2 = 0.80 * sin(t_anim * 0.90 + seed - 0.95) * s;
        let bob3 = 0.70 * sin(t_anim * 0.90 + seed - 1.90) * s;

        let c0 = vec2<f32>(dir * (half_size.x - 1.5 * s), half_size.y + 8.5 * s + bob1);
        let c1 = vec2<f32>(dir * (half_size.x + 10.0 * s), half_size.y + 13.0 * s + bob2);
        let c2 = vec2<f32>(dir * (half_size.x + 18.0 * s), half_size.y + 15.5 * s + bob3);
        let r0 = (4.8 + 0.28 * sin(t_anim * 0.82 + seed)) * s;
        let r1 = (3.2 + 0.22 * sin(t_anim * 0.82 + seed - 0.95)) * s;
        let r2 = (2.0 + 0.16 * sin(t_anim * 0.82 + seed - 1.90)) * s;

        out = composite_pearl_orb(out, p, c0, r0, s, in.color_bot.rgb, accent, in.border_color.a);
        out = composite_pearl_orb(out, p, c1, r1, s, in.color_bot.rgb, accent, in.border_color.a);
        out = composite_pearl_orb(out, p, c2, r2, s, in.color_bot.rgb, accent, in.border_color.a);

        // Two subtle crisp micro-star pinpoints near orbs 1 & 2
        let ms1 = c0 + vec2<f32>(dir * 8.4 * s, -4.4 * s);
        let ms2 = c1 + vec2<f32>(dir * 6.8 * s, 4.6 * s);
        let mt1 = 0.48 + 0.52 * sin(t_anim * 1.4 + seed + 1.2);
        let mt2 = 0.48 + 0.52 * sin(t_anim * 1.6 + seed + 3.1);
        let ms_a = (star4_sparkle(p - ms1, 2.9 * s) * mt1 + star4_sparkle(p - ms2, 2.3 * s) * mt2) * 0.88 * in.border_color.a;
        if (ms_a > 0.002) {
            out = over_pm(out, mix(accent, vec3<f32>(1.0, 0.99, 0.96), 0.82), ms_a);
        }
    }

    if (out.a < 0.001) {
        return vec4<f32>(0.0);
    }
    return out;
}

// Velvety bounded Gaussian shadow falloff: subtle outside rim, reaches exact 0.0 inside quad.
fn soft_shadow(dist: f32, blur: f32) -> f32 {
    if (blur <= 0.5) {
        return select(0.0, 1.0, dist < 0.0);
    }
    if (dist <= 0.0) {
        let inner = clamp(-dist / (blur * 0.5), 0.0, 1.0);
        return mix(0.42, 0.90, inner);
    }
    let norm = dist / max(blur * 2.1, 0.001);
    if (norm >= 1.0) {
        return 0.0;
    }
    let g = exp(-norm * norm * 4.4);
    let window = 1.0 - smoothstep(0.66, 1.0, norm);
    return 0.42 * g * window;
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

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let p = in.local_and_half.xy;
    let half_size = in.local_and_half.zw;
    let mode = in.sheen_params.w;
    if (mode > 1.5 && mode < 3.5) {
        let q = p / max(half_size, vec2<f32>(0.5));
        if (mode < 2.5) {
            // Ambient light bleed pool (cubic radial falloff + vertex-side pulse in sheen_params.x)
            let f = max(1.0 - length(q), 0.0);
            let a = f * f * f * in.color_top.a * in.sheen_params.x;
            if (a < 0.001) { return vec4<f32>(0.0); }
            return vec4<f32>(dither_linear(in.color_top.rgb * a, in.pos.xy), a);
        } else {
            // Discrete candlelit dust-mote ember sprite (twinkle in sheen_params.x)
            let r2 = dot(q, q);
            let speck = exp(-r2 * 14.0);
            let halo = exp(-r2 * 3.8) * 0.16;
            let ea = (speck + halo) * in.sheen_params.x * in.color_top.a * 0.85;
            if (ea < 0.001) { return vec4<f32>(0.0); }
            return vec4<f32>(in.color_top.rgb * ea, min(ea, 1.0));
        }
    }

    let radii_or_cloud = vec4<f32>(
        unpack2x16float(in.packed_radii.x),
        unpack2x16float(in.packed_radii.y),
    );

    let is_cloud = mode > 3.5;
    let tail_dir = in.sheen_params.y;
    if (is_cloud) {
        let cloud_s = max(radii_or_cloud.x, 0.5);
        let cloud_seed = radii_or_cloud.y;
        let cloud_flags = mode - 4.0;
        let cloud_show_dots = cloud_flags >= 1.5;
        let cloud_motion = select(0.0, 1.0, (cloud_flags - select(0.0, 2.0, cloud_show_dots)) > 0.5);
        let t_anim = u.time * cloud_motion;
        return render_starlit_silk_wave(in, p, half_size, cloud_s, tail_dir, cloud_seed, t_anim, cloud_show_dots);
    }

    // True per-corner radii [tl, tr, br, bl] (100% pixel-identical for uniform radii).
    let radii = radii_or_cloud;
    let inset_flag = in.sheen_params.w;

    let d = sd_shape(p, half_size, radii, tail_dir);
    let aa = 1.0;
    let fill_cov = 1.0 - smoothstep(-aa * 0.65, aa * 0.65, d);

    // Gradient fill across vertical height
    let gy = clamp((p.y + half_size.y) / max(half_size.y * 2.0, 1.0), 0.0, 1.0);
    let is_gradient = length(in.color_top.rgb - in.color_bot.rgb) > 0.002;
    var body = mix(in.color_top, in.color_bot, gy);
    if (is_gradient) {
        body = vec4<f32>(dither_linear(body.rgb, in.pos.xy), body.a);
    }

    // Tapered top-edge ambient sheen (Velvet Z-plane overhead specular kiss)
    let sheen_alpha = in.sheen_params.x;
    if (sheen_alpha > 0.001 && fill_cov > 0.0) {
        let top_dist = p.y + half_size.y;
        let nx = abs(p.x / max(half_size.x, 1.0));
        let edge_taper = 1.0 - smoothstep(0.55, 1.02, nx);
        let top_band = exp(-max(top_dist, 0.0) * 0.72) * smoothstep(-2.8, 0.0, d) * mix(0.35, 1.0, edge_taper);
        body = vec4<f32>(
            mix(body.rgb, vec3<f32>(1.0, 0.96, 1.0), clamp(top_band * sheen_alpha, 0.0, 1.0)),
            body.a,
        );
    }

    // Optional hairline border (zero for borderless Z-planes; used for focus rings / pills)
    let border_w = in.sheen_params.z;
    if (border_w > 0.01 && in.border_color.a > 0.001) {
        let b_cov = smoothstep(-border_w - aa, -border_w + aa * 0.25, d) * fill_cov;
        body = vec4<f32>(
            mix(body.rgb, in.border_color.rgb, b_cov * in.border_color.a),
            max(body.a, b_cov * in.border_color.a),
        );
    }

    // Opaque interior early-out skips outer shadow SDF evaluation completely.
    let src_a = body.a * fill_cov;
    if (inset_flag < 0.5 && src_a >= 0.999) {
        return vec4<f32>(body.rgb, 1.0);
    }

    // Drop shadow OR inset well shadow
    let blur = in.shadow_params.z;
    let spread = in.shadow_params.w;
    var out_rgb = vec3<f32>(0.0);
    var out_a = 0.0;

    if (inset_flag > 0.5 && in.shadow_color.a > 0.001) {
        let inner_bound = -(blur + spread + length(in.shadow_params.xy) + 2.0);
        if (d < inner_bound) {
            out_a = src_a;
            out_rgb = body.rgb * out_a;
        } else {
            // Recessed velvet well: darken inside edges along offset
            let sp = p - in.shadow_params.xy;
            let d_in = sd_shape(sp, half_size - vec2<f32>(spread), radii, tail_dir);
            let inner_sh = smoothstep(-blur, 0.0, d_in) * fill_cov * in.shadow_color.a;
            let well_rgb = mix(body.rgb, in.shadow_color.rgb, inner_sh);
            out_a = src_a;
            out_rgb = well_rgb * out_a;
        }
    } else {
        // Outer soft area shadow / colored ambient light bleed
        if (in.shadow_color.a > 0.001 && blur > 0.0) {
            let sp = p - in.shadow_params.xy;
            let d_sh = sd_shape(sp, half_size + vec2<f32>(spread), radii, tail_dir);
            var sh_a = soft_shadow(d_sh, blur) * in.shadow_color.a;
            // Hollow stroked outlines (e.g. draw_focus_ring) emit outer glow only outside
            // the stroke, never tinting the transparent interior over widgets underneath.
            let is_hollow_outline = max(in.color_top.a, in.color_bot.a) < 0.001 && border_w > 0.01;
            if (is_hollow_outline) {
                sh_a *= smoothstep(-border_w * 0.5, 0.5, d);
            }
            out_rgb = in.shadow_color.rgb * sh_a;
            out_a = sh_a;
        }
        // Premultiplied source-over composite of body atop shadow
        let src_rgb = body.rgb * src_a;
        out_rgb = src_rgb + out_rgb * (1.0 - src_a);
        out_a = src_a + out_a * (1.0 - src_a);
    }

    if (out_a < 0.001) {
        return vec4<f32>(0.0);
    }
    let has_shadow_dither = in.shadow_color.a > 0.001 && in.shadow_params.z > 0.5 && out_a > 0.002 && out_a < 0.995;
    if (has_shadow_dither) {
        out_rgb = dither_linear(out_rgb, in.pos.xy);
    }
    return vec4<f32>(out_rgb, out_a);
}
