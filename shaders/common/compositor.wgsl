struct CompositorUniforms {

    dims: vec4<f32>,

    content_rect: vec4<f32>,

    xform_row0: vec4<f32>,

    xform_row1: vec4<f32>,

    flags: vec4<f32>,

    frame_style: vec4<f32>,

    bg_params: vec4<f32>,

    bg_img_dims: vec4<f32>,

    bg_stop0: vec4<f32>,
    bg_stop1: vec4<f32>,
    bg_stop2: vec4<f32>,
    bg_stop3: vec4<f32>,

    cursor_rect: vec4<f32>,

    cursor_uv: vec4<f32>,

    cursor_style: vec4<f32>,

    ripple_params: vec4<f32>,

    ripple_color: vec4<f32>,

    cursor_motion: vec4<f32>,

    device_frame: vec4<f32>,

    overlay_counts: vec4<f32>,

    mask_rects: array<vec4<f32>, 4>,

    mask_styles: array<vec4<f32>, 4>,

    mask_colors: array<vec4<f32>, 4>,

    annot_geom: array<vec4<f32>, 4>,

    annot_style: array<vec4<f32>, 4>,

    annot_color: array<vec4<f32>, 4>,

    webcam_rect: vec4<f32>,

    webcam_style: vec4<f32>,

    webcam_border: vec4<f32>,
};

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var<uniform> u: CompositorUniforms;
@group(0) @binding(3) var bg_tex: texture_2d<f32>;
@group(0) @binding(4) var cursor_tex: texture_2d<f32>;
@group(0) @binding(5) var overlay_tex: texture_2d<f32>;
@group(0) @binding(6) var webcam_tex: texture_2d<f32>;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_compositor(@builtin(vertex_index) idx: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = positions[idx];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn catmull_rom_weights(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return vec4<f32>(
        -0.5 * t3 + t2 - 0.5 * t,
        1.5 * t3 - 2.5 * t2 + 1.0,
        -1.5 * t3 + 2.0 * t2 + 0.5 * t,
        0.5 * t3 - 0.5 * t2,
    );
}

fn sample_catmull_rom_16tap(uv: vec2<f32>, mip_level: f32) -> vec4<f32> {
    let mip_i = i32(mip_level);
    let tex_size = max(vec2<f32>(textureDimensions(src_tex, mip_i)), vec2<f32>(1.0));
    let inv_size = 1.0 / tex_size;
    let half_texel = 0.5 * inv_size;
    let coord = uv * tex_size - 0.5;
    let base = floor(coord);
    let f = coord - base;

    let wx = catmull_rom_weights(f.x);
    let wy = catmull_rom_weights(f.y);

    var acc = vec4<f32>(0.0);
    for (var j: i32 = -1; j <= 2; j = j + 1) {
        let vy = wy[j + 1];
        let py = clamp((base.y + f32(j) + 0.5) * inv_size.y, half_texel.y, 1.0 - half_texel.y);
        var row = vec4<f32>(0.0);
        for (var i: i32 = -1; i <= 2; i = i + 1) {
            let px = clamp((base.x + f32(i) + 0.5) * inv_size.x, half_texel.x, 1.0 - half_texel.x);
            row = row + textureSampleLevel(src_tex, linear_sampler, vec2<f32>(px, py), mip_level) * wx[i + 1];
        }
        acc = acc + row * vy;
    }
    return max(acc, vec4<f32>(0.0));
}

fn sample_catmull_rom_9tap(uv: vec2<f32>, mip_level: f32) -> vec4<f32> {
    let mip_i = i32(mip_level);
    let tex_size = max(vec2<f32>(textureDimensions(src_tex, mip_i)), vec2<f32>(1.0));
    let inv_size = 1.0 / tex_size;
    let half_texel = 0.5 * inv_size;
    let coord = uv * tex_size - 0.5;
    let base = floor(coord);
    let f = coord - base;

    let wx = catmull_rom_weights(f.x);
    let wy = catmull_rom_weights(f.y);

    let w12_x = wx.y + wx.z;
    let w12_y = wy.y + wy.z;
    let off_x = wx.z / max(w12_x, 1e-6);
    let off_y = wy.z / max(w12_y, 1e-6);

    let u0 = clamp((base.x - 0.5) * inv_size.x, half_texel.x, 1.0 - half_texel.x);
    let u12 = clamp((base.x + 0.5 + off_x) * inv_size.x, half_texel.x, 1.0 - half_texel.x);
    let u3 = clamp((base.x + 2.5) * inv_size.x, half_texel.x, 1.0 - half_texel.x);

    let v0 = clamp((base.y - 0.5) * inv_size.y, half_texel.y, 1.0 - half_texel.y);
    let v12 = clamp((base.y + 0.5 + off_y) * inv_size.y, half_texel.y, 1.0 - half_texel.y);
    let v3 = clamp((base.y + 2.5) * inv_size.y, half_texel.y, 1.0 - half_texel.y);

    let row0 =
        textureSampleLevel(src_tex, linear_sampler, vec2<f32>(u0, v0), mip_level) * wx.x +
        textureSampleLevel(src_tex, linear_sampler, vec2<f32>(u12, v0), mip_level) * w12_x +
        textureSampleLevel(src_tex, linear_sampler, vec2<f32>(u3, v0), mip_level) * wx.w;
    let row12 =
        textureSampleLevel(src_tex, linear_sampler, vec2<f32>(u0, v12), mip_level) * wx.x +
        textureSampleLevel(src_tex, linear_sampler, vec2<f32>(u12, v12), mip_level) * w12_x +
        textureSampleLevel(src_tex, linear_sampler, vec2<f32>(u3, v12), mip_level) * wx.w;
    let row3 =
        textureSampleLevel(src_tex, linear_sampler, vec2<f32>(u0, v3), mip_level) * wx.x +
        textureSampleLevel(src_tex, linear_sampler, vec2<f32>(u12, v3), mip_level) * w12_x +
        textureSampleLevel(src_tex, linear_sampler, vec2<f32>(u3, v3), mip_level) * wx.w;

    return max(row0 * wy.x + row12 * w12_y + row3 * wy.w, vec4<f32>(0.0));
}

fn load_src_clamped(coord: vec2<i32>, max_coord: vec2<i32>) -> vec3<f32> {
    let c = clamp(coord, vec2<i32>(0, 0), max_coord);
    return textureLoad(src_tex, c, 0).rgb;
}

fn fsr_luma(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

struct EasuDirAccum {
    dir: vec2<f32>,
    len: f32,
};

fn fsr_easu_set(
    prev: EasuDirAccum,
    w: f32,
    luma_a: f32,
    luma_b: f32,
    luma_c: f32,
    luma_d: f32,
    luma_e: f32,
) -> EasuDirAccum {
    let dc = luma_d - luma_c;
    let cb = luma_c - luma_b;
    let len_x_denom = max(abs(dc), abs(cb));
    let dir_x = luma_d - luma_b;
    let len_x_norm = clamp(abs(dir_x) / max(len_x_denom, 1e-5), 0.0, 1.0);
    let len_x = len_x_norm * len_x_norm;

    let ec = luma_e - luma_c;
    let ca = luma_c - luma_a;
    let len_y_denom = max(abs(ec), abs(ca));
    let dir_y = luma_e - luma_a;
    let len_y_norm = clamp(abs(dir_y) / max(len_y_denom, 1e-5), 0.0, 1.0);
    let len_y = len_y_norm * len_y_norm;

    var out: EasuDirAccum;
    out.dir = prev.dir + vec2<f32>(dir_x, dir_y) * w;
    out.len = prev.len + (len_x + len_y) * 0.5 * w;
    return out;
}

struct EasuTapAccum {
    color: vec3<f32>,
    weight: f32,
};

fn fsr_easu_tap(
    acc: EasuTapAccum,
    off: vec2<f32>,
    dir: vec2<f32>,
    len2: vec2<f32>,
    lob: f32,
    clmp: f32,
    c: vec3<f32>,
) -> EasuTapAccum {
    let vx = off.x * dir.x + off.y * dir.y;
    let vy = off.x * (-dir.y) + off.y * dir.x;
    let sx = vx * len2.x;
    let sy = vy * len2.y;
    let d2 = min(sx * sx + sy * sy, clmp);
    var wb = (2.0 / 5.0) * d2 - 1.0;
    var wa = lob * d2 - 1.0;
    wb = wb * wb;
    wa = wa * wa;
    wb = (25.0 / 16.0) * wb - (25.0 / 16.0 - 1.0);
    let w = wb * wa;

    var out: EasuTapAccum;
    out.color = acc.color + c * w;
    out.weight = acc.weight + w;
    return out;
}

fn sample_fsr1_easu(src_pos: vec2<f32>) -> vec4<f32> {
    let max_coord = max(vec2<i32>(textureDimensions(src_tex, 0)) - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let pp = src_pos - 0.5;
    let fp = floor(pp);
    let f = pp - fp;
    let base = vec2<i32>(fp);

    let cb = load_src_clamped(base + vec2<i32>(0, -1), max_coord);
    let cc = load_src_clamped(base + vec2<i32>(1, -1), max_coord);
    let ce = load_src_clamped(base + vec2<i32>(-1, 0), max_coord);
    let cf = load_src_clamped(base + vec2<i32>(0, 0), max_coord);
    let cg = load_src_clamped(base + vec2<i32>(1, 0), max_coord);
    let ch = load_src_clamped(base + vec2<i32>(2, 0), max_coord);
    let ci = load_src_clamped(base + vec2<i32>(-1, 1), max_coord);
    let cj = load_src_clamped(base + vec2<i32>(0, 1), max_coord);
    let ck = load_src_clamped(base + vec2<i32>(1, 1), max_coord);
    let cl = load_src_clamped(base + vec2<i32>(2, 1), max_coord);
    let cn = load_src_clamped(base + vec2<i32>(0, 2), max_coord);
    let co = load_src_clamped(base + vec2<i32>(1, 2), max_coord);

    let lb = fsr_luma(cb);
    let lc = fsr_luma(cc);
    let le = fsr_luma(ce);
    let lf = fsr_luma(cf);
    let lg = fsr_luma(cg);
    let lh = fsr_luma(ch);
    let li = fsr_luma(ci);
    let lj = fsr_luma(cj);
    let lk = fsr_luma(ck);
    let ll = fsr_luma(cl);
    let ln = fsr_luma(cn);
    let lo = fsr_luma(co);

    var d_acc = EasuDirAccum(vec2<f32>(0.0, 0.0), 0.0);
    d_acc = fsr_easu_set(d_acc, (1.0 - f.x) * (1.0 - f.y), lb, le, lf, lg, lj);
    d_acc = fsr_easu_set(d_acc, f.x * (1.0 - f.y), lc, lf, lg, lh, lk);
    d_acc = fsr_easu_set(d_acc, (1.0 - f.x) * f.y, lf, li, lj, lk, ln);
    d_acc = fsr_easu_set(d_acc, f.x * f.y, lg, lj, lk, ll, lo);

    let dir_sq = dot(d_acc.dir, d_acc.dir);
    var dir = vec2<f32>(1.0, 0.0);
    if (dir_sq > 1e-8) {
        dir = d_acc.dir * inverseSqrt(dir_sq);
    }

    let len = d_acc.len * d_acc.len;
    let stretch = dot(dir, dir) / max(abs(dir.x), abs(dir.y));
    let len2 = vec2<f32>(1.0 + (stretch - 1.0) * len, 1.0 - 0.5 * len);
    let lob = 0.5 + ((1.0 / 4.0 - 0.04) - 0.5) * len;
    let clmp = 1.0 / lob;

    let min4 = min(min(cf, cg), min(cj, ck));
    let max4 = max(max(cf, cg), max(cj, ck));

    var t_acc = EasuTapAccum(vec3<f32>(0.0), 0.0);
    t_acc = fsr_easu_tap(t_acc, vec2<f32>(0.0, -1.0) - f, dir, len2, lob, clmp, cb);
    t_acc = fsr_easu_tap(t_acc, vec2<f32>(1.0, -1.0) - f, dir, len2, lob, clmp, cc);
    t_acc = fsr_easu_tap(t_acc, vec2<f32>(-1.0, 0.0) - f, dir, len2, lob, clmp, ce);
    t_acc = fsr_easu_tap(t_acc, vec2<f32>(0.0, 0.0) - f, dir, len2, lob, clmp, cf);
    t_acc = fsr_easu_tap(t_acc, vec2<f32>(1.0, 0.0) - f, dir, len2, lob, clmp, cg);
    t_acc = fsr_easu_tap(t_acc, vec2<f32>(2.0, 0.0) - f, dir, len2, lob, clmp, ch);
    t_acc = fsr_easu_tap(t_acc, vec2<f32>(-1.0, 1.0) - f, dir, len2, lob, clmp, ci);
    t_acc = fsr_easu_tap(t_acc, vec2<f32>(0.0, 1.0) - f, dir, len2, lob, clmp, cj);
    t_acc = fsr_easu_tap(t_acc, vec2<f32>(1.0, 1.0) - f, dir, len2, lob, clmp, ck);
    t_acc = fsr_easu_tap(t_acc, vec2<f32>(2.0, 1.0) - f, dir, len2, lob, clmp, cl);
    t_acc = fsr_easu_tap(t_acc, vec2<f32>(0.0, 2.0) - f, dir, len2, lob, clmp, cn);
    t_acc = fsr_easu_tap(t_acc, vec2<f32>(1.0, 2.0) - f, dir, len2, lob, clmp, co);

    let safe_w = select(1.0, t_acc.weight, abs(t_acc.weight) > 1e-5);
    let filtered = clamp(t_acc.color / safe_w, min4, max4);
    return vec4<f32>(max(filtered, vec3<f32>(0.0)), 1.0);
}

fn apply_fsr1_rcas(
    b: vec3<f32>,
    d: vec3<f32>,
    e: vec3<f32>,
    f: vec3<f32>,
    h: vec3<f32>,
    sharpness: f32,
) -> vec3<f32> {
    let lb = fsr_luma(b);
    let ld = fsr_luma(d);
    let le = fsr_luma(e);
    let lf = fsr_luma(f);
    let lh = fsr_luma(h);

    var nz = 0.25 * (lb + ld + lf + lh) - le;
    let l_max = max(max(lb, ld), max(le, max(lf, lh)));
    let l_min = min(min(lb, ld), min(le, min(lf, lh)));
    nz = clamp(abs(nz) / max(l_max - l_min, 1e-4), 0.0, 1.0);
    let noise_atten = 1.0 - 0.5 * nz;

    let mn4 = min(min(b, d), min(f, h));
    let mx4 = max(max(b, d), max(f, h));

    let hit_min = min(mn4, e) / max(4.0 * mx4, vec3<f32>(1e-5));
    let hit_max = (1.0 - max(mx4, e)) / min(4.0 * mn4 - 4.0, vec3<f32>(-1e-5));
    let lobe_rgb = max(-hit_min, hit_max);
    let max_lobe_rgb = max(lobe_rgb.r, max(lobe_rgb.g, lobe_rgb.b));

    let rcas_limit: f32 = 0.25 - (1.0 / 16.0);
    let sharp = clamp(sharpness, 0.0, 1.0);
    let lobe = max(-rcas_limit, min(max_lobe_rgb, 0.0)) * sharp * noise_atten;
    let rcp_l = 1.0 / (4.0 * lobe + 1.0);
    return clamp((lobe * (b + d + f + h) + e) * rcp_l, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn comp_srgb_to_linear_channel(c: f32) -> f32 {
    let x = clamp(c, 0.0, 1.0);
    if (x <= 0.04045) {
        return x / 12.92;
    }
    return pow((x + 0.055) / 1.055, 2.4);
}

fn comp_srgb_to_linear(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        comp_srgb_to_linear_channel(rgb.r),
        comp_srgb_to_linear_channel(rgb.g),
        comp_srgb_to_linear_channel(rgb.b),
    );
}

fn linear_to_srgb_channel(c: f32) -> f32 {
    let x = clamp(c, 0.0, 1.0);
    if (x <= 0.0031308) {
        return x * 12.92;
    }
    return 1.055 * pow(x, 1.0 / 2.4) - 0.055;
}

fn linear_to_srgb(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        linear_to_srgb_channel(rgb.r),
        linear_to_srgb_channel(rgb.g),
        linear_to_srgb_channel(rgb.b),
    );
}

fn eval_background_linear(p: vec2<f32>) -> vec3<f32> {
    let bg_kind = u.bg_params.x;
    if (bg_kind < 0.5) {

        return u.bg_stop0.rgb;
    }

    let out_dims = max(u.dims.zw, vec2<f32>(1.0));
    let uv = p / out_dims;

    if (bg_kind < 1.5) {

        let angle = u.bg_params.y;
        let dir = vec2<f32>(sin(angle), -cos(angle));
        let span = max(abs(dir.x) + abs(dir.y), 1e-5);
        let t = clamp(dot(uv - vec2<f32>(0.5, 0.5), dir) / span + 0.5, 0.0, 1.0);

        let stop_count = u.bg_params.z;
        var col = u.bg_stop0.rgb;
        if (stop_count >= 2.0) {
            let f01 = clamp((t - u.bg_stop0.w) / max(u.bg_stop1.w - u.bg_stop0.w, 1e-5), 0.0, 1.0);
            col = mix(u.bg_stop0.rgb, u.bg_stop1.rgb, f01);
        }
        if (stop_count >= 3.0 && t > u.bg_stop1.w) {
            let f12 = clamp((t - u.bg_stop1.w) / max(u.bg_stop2.w - u.bg_stop1.w, 1e-5), 0.0, 1.0);
            col = mix(col, u.bg_stop2.rgb, f12);
        }
        if (stop_count >= 4.0 && t > u.bg_stop2.w) {
            let f23 = clamp((t - u.bg_stop2.w) / max(u.bg_stop3.w - u.bg_stop2.w, 1e-5), 0.0, 1.0);
            col = mix(col, u.bg_stop3.rgb, f23);
        }
        return col;
    }

    let img_dims = max(u.bg_img_dims.xy, vec2<f32>(1.0));
    let cover_scale = max(out_dims.x / img_dims.x, out_dims.y / img_dims.y);
    let uv_scale = out_dims / (img_dims * cover_scale);
    let bg_uv = clamp((uv - vec2<f32>(0.5, 0.5)) * uv_scale + vec2<f32>(0.5, 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
    let src_per_out = 1.0 / max(cover_scale, 1e-5);
    let bg_mip = clamp(log2(max(src_per_out, 1.0)), 0.0, u.bg_params.w);
    return textureSampleLevel(bg_tex, linear_sampler, bg_uv, bg_mip).rgb;
}

fn sd_rounded_box(p_rel: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let r = clamp(radius, 0.0, min(half_size.x, half_size.y));
    let q = abs(p_rel) - half_size + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn approx_erf2(x_in: vec2<f32>) -> vec2<f32> {
    let s = sign(x_in);
    let a = abs(x_in);
    let p = 1.0 + (0.278393 + (0.230389 + 0.078108 * (a * a)) * a) * a;
    let p2 = p * p;
    return s - s / (p2 * p2);
}

fn rounded_box_shadow_x(x: f32, y_box: f32, sigma: f32, corner: f32, half_size: vec2<f32>) -> f32 {
    let delta = min(half_size.y - corner - abs(y_box), 0.0);
    let curved = half_size.x - corner + sqrt(max(0.0, corner * corner - delta * delta));
    let integral = 0.5 + 0.5 * approx_erf2((vec2<f32>(x, x) + vec2<f32>(-curved, curved)) * (0.70710678 / sigma));
    return integral.y - integral.x;
}

fn eval_rounded_box_shadow(
    p: vec2<f32>,
    c_min: vec2<f32>,
    c_max: vec2<f32>,
    corner: f32,
    blur: f32,
    offset_y: f32,
) -> f32 {
    if (blur <= 0.001) {
        return 0.0;
    }
    let half_size = 0.5 * (c_max - c_min);
    let center = 0.5 * (c_min + c_max) + vec2<f32>(0.0, offset_y);
    let q = p - center;
    let sigma = max(blur * 0.5, 0.5);
    let r = clamp(corner, 0.0, min(half_size.x, half_size.y));

    if (abs(q.x) > half_size.x + 3.5 * sigma || abs(q.y) > half_size.y + 3.5 * sigma) {
        return 0.0;
    }

    let low = q.y - half_size.y;
    let high = q.y + half_size.y;
    let start = clamp(-3.0 * sigma, low, high);
    let end_y = clamp(3.0 * sigma, low, high);
    let step = (end_y - start) * 0.25;
    if (step <= 1e-5) {
        return 0.0;
    }

    var y = start + step * 0.5;
    var acc: f32 = 0.0;
    for (var i: i32 = 0; i < 4; i = i + 1) {
        let g = exp(-(y * y) / (2.0 * sigma * sigma)) / (2.50662827 * sigma);
        acc = acc + rounded_box_shadow_x(q.x, q.y - y, sigma, r, half_size) * g * step;
        y = y + step;
    }
    return clamp(acc, 0.0, 1.0);
}

fn apply_privacy_masks(src_pos: vec2<f32>, base_rgb: vec3<f32>, s_max: f32) -> vec3<f32> {
    let count = min(u32(max(u.overlay_counts.x, 0.0)), 4u);
    if (count == 0u) {
        return base_rgb;
    }
    var rgb = base_rgb;
    let src_dims = max(u.dims.xy, vec2<f32>(1.0));
    let aa_px = max(s_max, 1.0);
    for (var i: u32 = 0u; i < 4u; i = i + 1u) {
        if (i >= count) {
            break;
        }
        let rect = u.mask_rects[i];
        let style = u.mask_styles[i];
        let kind = style.x;
        if (kind < 0.5 || rect.z <= rect.x || rect.w <= rect.y) {
            continue;
        }
        let half_size = 0.5 * (rect.zw - rect.xy);
        let center = rect.xy + half_size;
        let radius = style.z * max(s_max, 0.5);
        let d = sd_rounded_box(src_pos - center, half_size, radius);
        let cov = clamp(0.5 - d / aa_px, 0.0, 1.0);
        if (cov <= 0.0) {
            continue;
        }
        var masked = u.mask_colors[i].rgb;
        if (kind < 1.5) {
            let block = max(style.y, 4.0);
            let snapped = (floor(src_pos / block) + 0.5) * block;
            let m_uv = clamp(snapped / src_dims, vec2<f32>(0.0), vec2<f32>(1.0));
            let mip = clamp(floor(log2(block)), 0.0, u.flags.y);
            masked = textureSampleLevel(src_tex, linear_sampler, m_uv, mip).rgb;
        } else if (kind < 2.5) {
            let sigma = max(style.y * 0.5, 1.0);
            let mip = clamp(log2(sigma), 0.0, u.flags.y);
            let step_uv = vec2<f32>(style.y * 0.45) / src_dims;
            let base_uv = clamp(src_pos / src_dims, vec2<f32>(0.0), vec2<f32>(1.0));
            var acc = vec3<f32>(0.0);
            acc = acc + textureSampleLevel(src_tex, linear_sampler, clamp(base_uv + vec2<f32>(-step_uv.x, -step_uv.y), vec2<f32>(0.0), vec2<f32>(1.0)), mip).rgb * 0.075;
            acc = acc + textureSampleLevel(src_tex, linear_sampler, clamp(base_uv + vec2<f32>(0.0, -step_uv.y), vec2<f32>(0.0), vec2<f32>(1.0)), mip).rgb * 0.125;
            acc = acc + textureSampleLevel(src_tex, linear_sampler, clamp(base_uv + vec2<f32>(step_uv.x, -step_uv.y), vec2<f32>(0.0), vec2<f32>(1.0)), mip).rgb * 0.075;
            acc = acc + textureSampleLevel(src_tex, linear_sampler, clamp(base_uv + vec2<f32>(-step_uv.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), mip).rgb * 0.125;
            acc = acc + textureSampleLevel(src_tex, linear_sampler, base_uv, mip).rgb * 0.200;
            acc = acc + textureSampleLevel(src_tex, linear_sampler, clamp(base_uv + vec2<f32>(step_uv.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), mip).rgb * 0.125;
            acc = acc + textureSampleLevel(src_tex, linear_sampler, clamp(base_uv + vec2<f32>(-step_uv.x, step_uv.y), vec2<f32>(0.0), vec2<f32>(1.0)), mip).rgb * 0.075;
            acc = acc + textureSampleLevel(src_tex, linear_sampler, clamp(base_uv + vec2<f32>(0.0, step_uv.y), vec2<f32>(0.0), vec2<f32>(1.0)), mip).rgb * 0.125;
            acc = acc + textureSampleLevel(src_tex, linear_sampler, clamp(base_uv + vec2<f32>(step_uv.x, step_uv.y), vec2<f32>(0.0), vec2<f32>(1.0)), mip).rgb * 0.075;
            masked = acc;
        }
        rgb = mix(rgb, masked, cov);
    }
    return rgb;
}

fn sd_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let denom = max(dot(ba, ba), 1e-6);
    let h = clamp(dot(pa, ba) / denom, 0.0, 1.0);
    return length(pa - ba * h);
}

fn sd_triangle(p: vec2<f32>, p0: vec2<f32>, p1: vec2<f32>, p2: vec2<f32>) -> f32 {
    let e0 = p1 - p0;
    let e1 = p2 - p1;
    let e2 = p0 - p2;
    let v0 = p - p0;
    let v1 = p - p1;
    let v2 = p - p2;
    let pq0 = v0 - e0 * clamp(dot(v0, e0) / max(dot(e0, e0), 1e-6), 0.0, 1.0);
    let pq1 = v1 - e1 * clamp(dot(v1, e1) / max(dot(e1, e1), 1e-6), 0.0, 1.0);
    let pq2 = v2 - e2 * clamp(dot(v2, e2) / max(dot(e2, e2), 1e-6), 0.0, 1.0);
    let s = sign(e0.x * e2.y - e0.y * e2.x);
    let d0 = vec2<f32>(dot(pq0, pq0), s * (v0.x * e0.y - v0.y * e0.x));
    let d1 = vec2<f32>(dot(pq1, pq1), s * (v1.x * e1.y - v1.y * e1.x));
    let d2 = vec2<f32>(dot(pq2, pq2), s * (v2.x * e2.y - v2.y * e2.x));
    let d = min(min(d0, d1), d2);
    return -sqrt(d.x) * sign(d.y);
}

fn eval_annotations(p: vec2<f32>, color_in: vec3<f32>, content_mask: f32) -> vec3<f32> {
    let count = min(u32(max(u.overlay_counts.y, 0.0)), 4u);
    if (count == 0u || content_mask <= 0.0) {
        return color_in;
    }
    var col = color_in;
    for (var i: u32 = 0u; i < 4u; i = i + 1u) {
        if (i >= count) {
            break;
        }
        let geom = u.annot_geom[i];
        let style = u.annot_style[i];
        let acol = u.annot_color[i];
        let kind = style.x;
        let opacity = acol.w * content_mask;
        if (kind < 0.5 || opacity <= 1e-4) {
            continue;
        }
        if (kind < 1.5) {
            let a = geom.xy;
            let b = geom.zw;
            let dir_raw = b - a;
            let len = length(dir_raw);
            if (len < 2.0) {
                continue;
            }
            let dir = dir_raw / len;
            let perp = vec2<f32>(-dir.y, dir.x);
            let stroke = max(style.y, 2.0);
            let head_len = clamp(stroke * 4.2, 12.0, min(len * 0.6, 36.0));
            let head_half_w = head_len * 0.56;
            let shaft_end = b - dir * (head_len * 0.72);
            let d_shaft = sd_segment(p, a, shaft_end) - stroke * 0.5;
            let d_head = sd_triangle(p, b, b - dir * head_len + perp * head_half_w, b - dir * head_len - perp * head_half_w);
            let d = min(d_shaft, d_head);
            let halo = clamp(0.5 - (d - 1.5), 0.0, 1.0) * 0.45 * opacity;
            col = mix(col, vec3<f32>(0.01, 0.01, 0.012), halo);
            let cov = clamp(0.5 - d, 0.0, 1.0) * opacity;
            col = mix(col, acol.rgb, cov);
        } else if (kind < 2.5) {
            let b_min = min(geom.xy, geom.zw);
            let b_max = max(geom.xy, geom.zw);
            if (b_max.x - b_min.x < 2.0 || b_max.y - b_min.y < 2.0) {
                continue;
            }
            let half_s = 0.5 * (b_max - b_min);
            let center = b_min + half_s;
            let stroke = max(style.y, 2.0);
            let d = sd_rounded_box(p - center, half_s, style.z);
            let fill_cov = clamp(0.5 - d, 0.0, 1.0) * 0.1 * opacity;
            col = mix(col, acol.rgb, fill_cov);
            let ring_d = abs(d) - stroke * 0.5;
            let ring_cov = clamp(0.5 - ring_d, 0.0, 1.0) * opacity;
            col = mix(col, acol.rgb, ring_cov);
        } else if (kind < 3.5) {
            let b_min = min(geom.xy, geom.zw);
            let b_max = max(geom.xy, geom.zw);
            if (b_max.x - b_min.x < 4.0 || b_max.y - b_min.y < 4.0) {
                continue;
            }
            let half_s = 0.5 * (b_max - b_min);
            let center = b_min + half_s;
            let d = sd_rounded_box(p - center, half_s, style.z);
            let fill_cov = clamp(0.5 - d, 0.0, 1.0) * 0.9 * opacity;
            col = mix(col, vec3<f32>(0.015, 0.015, 0.02), fill_cov);
            let border_d = abs(d) - 0.75;
            let border_cov = clamp(0.5 - border_d, 0.0, 1.0) * opacity;
            col = mix(col, acol.rgb, border_cov);
        }
    }
    return col;
}

fn sample_content_linear(out_px: vec2<f32>) -> vec3<f32> {
    let p = out_px + 0.5;
    let src_pos = vec2<f32>(
        u.xform_row0.x * p.x + u.xform_row0.y * p.y + u.xform_row0.z,
        u.xform_row1.x * p.x + u.xform_row1.y * p.y + u.xform_row1.z,
    );

    let sx = u.xform_row0.w;
    let sy = u.xform_row1.w;
    let s_max = max(sx, sy);
    let s_min = min(sx, sy);
    let is_static = u.flags.x > 0.5;
    let is_one_to_one = abs(sx - 1.0) < 1e-4 && abs(sy - 1.0) < 1e-4;

    var rgb: vec3<f32>;
    if (is_static && is_one_to_one) {
        let max_coord = max(vec2<i32>(textureDimensions(src_tex, 0)) - vec2<i32>(1, 1), vec2<i32>(0, 0));
        let src_coord = clamp(vec2<i32>(round(src_pos - 0.5)), vec2<i32>(0, 0), max_coord);
        rgb = textureLoad(src_tex, src_coord, 0).rgb;
    } else if (s_min < 1.0 - 1e-4) {
        if (u.flags.z >= 0.5) {
            rgb = sample_fsr1_easu(src_pos).rgb;
        } else if (is_static) {
            rgb = sample_catmull_rom_16tap(src_pos / u.dims.xy, 0.0).rgb;
        } else {
            rgb = sample_catmull_rom_9tap(src_pos / u.dims.xy, 0.0).rgb;
        }
    } else {
        let mip = clamp(floor(log2(max(s_max, 1.0))), 0.0, u.flags.y);
        if (is_static) {
            rgb = sample_catmull_rom_16tap(src_pos / u.dims.xy, mip).rgb;
        } else {
            rgb = sample_catmull_rom_9tap(src_pos / u.dims.xy, mip).rgb;
        }
    }
    return apply_privacy_masks(src_pos, rgb, s_max);
}

fn eval_click_effect(
    p: vec2<f32>,
    center: vec2<f32>,
    radius: f32,
    alpha: f32,
    progress: f32,
    style_code: f32,
) -> f32 {
    let rel = p - center;
    let dist = length(rel);
    if (style_code < 0.5) {
        let ring_d = abs(dist - radius) - 1.35;
        return clamp(0.5 - ring_d, 0.0, 1.0) * alpha;
    }
    if (style_code < 1.5) {
        let outer_d = abs(dist - radius) - 1.35;
        let outer = clamp(0.5 - outer_d, 0.0, 1.0);
        let inner_r = radius * 0.62;
        let inner_d = abs(dist - inner_r) - 1.1;
        let inner_fade = clamp(progress * 1.4, 0.0, 1.0);
        let inner = clamp(0.5 - inner_d, 0.0, 1.0) * 0.72 * inner_fade;
        return max(outer, inner) * alpha;
    }
    if (style_code < 2.5) {
        let disc = (1.0 - smoothstep(0.0, max(radius, 1.0), dist)) * 0.55;
        let rim_d = abs(dist - radius) - 1.1;
        let rim = clamp(0.5 - rim_d, 0.0, 1.0) * 0.85;
        return max(disc, rim) * alpha;
    }
    let angle = atan2(rel.y, rel.x);
    let sector = 0.78539816;
    let local_a = angle - sector * floor((angle + 0.5 * sector) / sector);
    let arc_dist = abs(local_a) * max(dist, 0.001);
    let r_start = radius * 0.45;
    let r_end = radius * 1.05;
    let radial_in = smoothstep(r_start - 1.0, r_start + 0.5, dist) * (1.0 - smoothstep(r_end - 0.5, r_end + 1.0, dist));
    let width_cov = clamp(0.5 - (arc_dist - 1.6), 0.0, 1.0);
    return radial_in * width_cov * alpha;
}

fn sample_cursor_at(p: vec2<f32>, sway_rad: f32) -> vec4<f32> {
    var sample_p = p;
    if (abs(sway_rad) > 1e-4) {
        let pivot = u.cursor_rect.xy + u.cursor_rect.zw * 0.5;
        let rel = p - pivot;
        let ca = cos(-sway_rad);
        let sa = sin(-sway_rad);
        sample_p = pivot + vec2<f32>(rel.x * ca - rel.y * sa, rel.x * sa + rel.y * ca);
    }
    let local = (sample_p - u.cursor_rect.xy) / u.cursor_rect.zw;
    if (local.x < 0.0 || local.y < 0.0 || local.x > 1.0 || local.y > 1.0) {
        return vec4<f32>(0.0);
    }
    let atlas_uv = u.cursor_uv.xy + local * u.cursor_uv.zw;
    return textureSampleLevel(cursor_tex, linear_sampler, atlas_uv, 0.0);
}

fn sd_rounded_box_bottom(p_rel: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let r = select(0.0, clamp(radius, 0.0, min(half_size.x, half_size.y)), p_rel.y > 0.0);
    let q = abs(p_rel) - half_size + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn eval_device_frame_layer(
    p: vec2<f32>,
    f_min: vec2<f32>,
    f_max: vec2<f32>,
    c_min: vec2<f32>,
    frame_kind: f32,
    chrome_h: f32,
    bezel: f32,
    radius: f32,
) -> vec4<f32> {
    if (frame_kind < 0.5) {
        return vec4<f32>(0.0);
    }
    let f_size = f_max - f_min;
    let f_half = 0.5 * f_size;
    let f_center = f_min + f_half;
    let outer_r = select(radius, max(radius, bezel + 10.0), frame_kind > 3.5);
    let d_outer = sd_rounded_box(p - f_center, f_half, outer_r);
    let cov = clamp(0.5 - d_outer, 0.0, 1.0);
    if (cov <= 0.0) {
        return vec4<f32>(0.0);
    }

    var col = vec3<f32>(0.015, 0.015, 0.02);
    var dot_col = vec3<f32>(0.16, 0.16, 0.19);
    var divider_col = vec3<f32>(0.05, 0.05, 0.06);
    var border_col = vec3<f32>(0.09, 0.09, 0.11);

    if (frame_kind > 1.5 && frame_kind < 2.5) {
        col = vec3<f32>(0.86, 0.86, 0.89);
        dot_col = vec3<f32>(0.50, 0.50, 0.55);
        divider_col = vec3<f32>(0.68, 0.68, 0.73);
        border_col = vec3<f32>(0.58, 0.58, 0.64);
    } else if (frame_kind > 2.5 && frame_kind < 3.5) {
        col = vec3<f32>(0.014, 0.014, 0.019);
        dot_col = vec3<f32>(0.15, 0.15, 0.18);
        divider_col = vec3<f32>(0.045, 0.045, 0.058);
        border_col = vec3<f32>(0.085, 0.085, 0.105);
    } else if (frame_kind > 3.5) {
        col = vec3<f32>(0.008, 0.008, 0.011);
        border_col = vec3<f32>(0.12, 0.12, 0.15);
    }

    if (frame_kind < 3.5 && chrome_h > 2.0 && p.y < c_min.y) {
        let bar_cy = f_min.y + bezel + chrome_h * 0.5;
        let dot_r = clamp(chrome_h * 0.13, 3.0, 5.5);
        let dot_start_x = f_min.x + bezel + chrome_h * 0.55;
        let dot_gap = dot_r * 3.1;
        for (var i: i32 = 0; i < 3; i = i + 1) {
            let dc = vec2<f32>(dot_start_x + f32(i) * dot_gap, bar_cy);
            let dd = length(p - dc) - dot_r;
            let dc_cov = clamp(0.5 - dd, 0.0, 1.0);
            col = mix(col, dot_col, dc_cov);
        }
        if (frame_kind > 2.5) {
            let pill_w = clamp(f_size.x * 0.42, 120.0, 460.0);
            let pill_h = clamp(chrome_h * 0.56, 16.0, 28.0);
            let pill_c = vec2<f32>(f_center.x, bar_cy);
            let pd = sd_rounded_box(p - pill_c, vec2<f32>(pill_w * 0.5, pill_h * 0.5), pill_h * 0.5);
            let p_cov = clamp(0.5 - pd, 0.0, 1.0);
            col = mix(col, vec3<f32>(0.032, 0.032, 0.042), p_cov);
        }
        if (p.y >= c_min.y - 1.0) {
            col = divider_col;
        }
    }

    if (frame_kind > 3.5) {
        let notch_w = clamp(f_size.x * 0.2, 56.0, 120.0);
        let notch_h = clamp(bezel * 0.42, 4.0, 8.0);
        let notch_c = vec2<f32>(f_center.x, f_min.y + bezel * 0.52);
        let nd = sd_rounded_box(p - notch_c, vec2<f32>(notch_w * 0.5, notch_h * 0.5), notch_h * 0.5);
        col = mix(col, vec3<f32>(0.04, 0.04, 0.05), clamp(0.5 - nd, 0.0, 1.0));
    }

    let edge_cov = clamp(1.0 - abs(d_outer + 0.5), 0.0, 1.0);
    col = mix(col, border_col, edge_cov * 0.85);
    return vec4<f32>(col, cov);
}

fn eval_webcam_pip(p: vec2<f32>, color_in: vec3<f32>) -> vec3<f32> {
    let shape = u.webcam_style.x;
    let rect = u.webcam_rect;
    if (shape < 0.5 || rect.z < 4.0 || rect.w < 4.0) {
        return color_in;
    }
    let w_min = rect.xy;
    let w_max = rect.xy + rect.zw;
    let half_s = 0.5 * rect.zw;
    let center = w_min + half_s;
    let radius = u.webcam_style.y;
    var col = color_in;

    let sh_op = u.overlay_counts.w;
    if (sh_op > 1e-4) {
        let sh_cov = eval_rounded_box_shadow(p, w_min, w_max, radius, 26.0, 8.0);
        col = col * (1.0 - clamp(sh_cov * sh_op, 0.0, 1.0));
    }

    let d = sd_rounded_box(p - center, half_s, radius);
    let fill_cov = clamp(0.5 - d, 0.0, 1.0);
    if (fill_cov > 0.0) {
        let local = (p - w_min) / max(rect.zw, vec2<f32>(1.0));
        let tex_dims = max(vec2<f32>(textureDimensions(webcam_tex, 0)), vec2<f32>(1.0));
        let pip_aspect = rect.z / max(rect.w, 1.0);
        let tex_aspect = tex_dims.x / tex_dims.y;
        var uv_scale = vec2<f32>(1.0, 1.0);
        if (tex_aspect > pip_aspect) {
            uv_scale.x = pip_aspect / tex_aspect;
        } else {
            uv_scale.y = tex_aspect / pip_aspect;
        }
        let crop_z = max(u.webcam_style.w, 1.0);
        uv_scale = uv_scale / crop_z;
        let mirror_x = u.webcam_style.z > 0.5;
        let u_coord = select(local.x, 1.0 - local.x, mirror_x);
        let w_uv = clamp((vec2<f32>(u_coord, local.y) - vec2<f32>(0.5)) * uv_scale + vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(1.0));
        let wc_srgb = textureSampleLevel(webcam_tex, linear_sampler, w_uv, 0.0).rgb;
        col = mix(col, comp_srgb_to_linear(wc_srgb), fill_cov);
    }

    let border_w = u.webcam_border.w;
    if (border_w > 0.1) {
        let ring_d = abs(d) - border_w * 0.5;
        let ring_cov = clamp(0.5 - ring_d, 0.0, 1.0);
        col = mix(col, u.webcam_border.rgb, ring_cov);
    }
    return col;
}

fn compose_framed_and_overlays(out_px: vec2<f32>, content_rgb: vec3<f32>, content_mask: f32) -> vec3<f32> {
    let p = out_px + 0.5;
    let c_min = u.content_rect.xy;
    let c_max = u.content_rect.xy + u.content_rect.zw;
    let frame_kind = u.device_frame.x;
    let chrome_h = u.device_frame.y;
    let bezel = u.device_frame.z;
    let f_min = c_min - vec2<f32>(bezel, chrome_h + bezel);
    let f_max = c_max + vec2<f32>(bezel, bezel);
    let outer_r = select(u.frame_style.x, max(u.frame_style.x, bezel + 10.0), frame_kind > 3.5);

    var color: vec3<f32>;
    if (content_mask >= 0.9999) {
        color = content_rgb;
    } else {
        var bg = eval_background_linear(p);
        let shadow_opacity = u.frame_style.z;
        if (shadow_opacity > 1e-4 && u.frame_style.y > 0.001) {
            let shadow_cov = eval_rounded_box_shadow(
                p,
                f_min,
                f_max,
                outer_r,
                u.frame_style.y,
                u.frame_style.w,
            );
            bg = bg * (1.0 - clamp(shadow_cov * shadow_opacity, 0.0, 1.0));
        }
        let frame_layer = eval_device_frame_layer(
            p,
            f_min,
            f_max,
            c_min,
            frame_kind,
            chrome_h,
            bezel,
            u.frame_style.x,
        );
        let base_under_content = mix(bg, frame_layer.rgb, frame_layer.a);
        color = mix(base_under_content, content_rgb, content_mask);
    }

    color = eval_annotations(p, color, content_mask);

    let ripple_alpha = u.ripple_params.w;
    if (ripple_alpha > 1e-4 && u.ripple_params.z > 0.5 && content_mask > 0.0) {
        let cov = eval_click_effect(
            p,
            u.ripple_params.xy,
            u.ripple_params.z,
            ripple_alpha,
            u.cursor_motion.z,
            u.ripple_color.w,
        ) * content_mask;
        color = mix(color, u.ripple_color.rgb, clamp(cov, 0.0, 1.0));
    }

    let cursor_alpha = u.cursor_style.x;
    if (cursor_alpha > 1e-4 && u.cursor_rect.z > 0.5 && u.cursor_rect.w > 0.5) {
        let sway = u.cursor_style.z;
        let blur = u.cursor_style.w;
        let vel = u.cursor_motion.xy;
        var texel = vec4<f32>(0.0);
        if (blur > 1e-4 && length(vel) > 1.5) {
            let span = vel * (blur * 0.65);
            texel = texel + sample_cursor_at(p + span * -0.5, sway) * 0.12;
            texel = texel + sample_cursor_at(p + span * -0.25, sway) * 0.22;
            texel = texel + sample_cursor_at(p, sway) * 0.32;
            texel = texel + sample_cursor_at(p + span * 0.25, sway) * 0.22;
            texel = texel + sample_cursor_at(p + span * 0.5, sway) * 0.12;
        } else {
            texel = sample_cursor_at(p, sway);
        }
        if (texel.a > 1e-4) {
            var srgb_rgb = texel.rgb;
            if (u.cursor_style.y > 0.5) {
                srgb_rgb = clamp(texel.rgb / texel.a, vec3<f32>(0.0), vec3<f32>(1.0));
            }
            let lin_rgb = comp_srgb_to_linear(srgb_rgb);
            let cov = clamp(texel.a * cursor_alpha, 0.0, 1.0);
            color = mix(color, lin_rgb, cov);
        }
    }

    color = eval_webcam_pip(p, color);

    if (u.overlay_counts.z > 0.5) {
        let o_uv = p / max(u.dims.zw, vec2<f32>(1.0));
        let o_tex = textureSampleLevel(overlay_tex, linear_sampler, o_uv, 0.0);
        if (o_tex.a > 1e-4) {
            let o_srgb = clamp(o_tex.rgb / o_tex.a, vec3<f32>(0.0), vec3<f32>(1.0));
            color = mix(color, comp_srgb_to_linear(o_srgb), clamp(o_tex.a, 0.0, 1.0));
        }
    }

    return color;
}

fn eval_content_sdf_mask(out_px: vec2<f32>) -> f32 {
    let c_min = u.content_rect.xy;
    let c_max = u.content_rect.xy + u.content_rect.zw;
    let radius = u.frame_style.x;
    if (radius <= 0.001) {
        let inside = out_px.x >= c_min.x && out_px.y >= c_min.y && out_px.x < c_max.x && out_px.y < c_max.y;
        return select(0.0, 1.0, inside);
    }
    let half_size = 0.5 * u.content_rect.zw;
    let center = c_min + half_size;
    let chrome_h = u.device_frame.y;
    let d = select(
        sd_rounded_box((out_px + 0.5) - center, half_size, radius),
        sd_rounded_box_bottom((out_px + 0.5) - center, half_size, radius),
        chrome_h > 0.5,
    );
    return clamp(0.5 - d, 0.0, 1.0);
}

@fragment
fn fs_compositor(in: VsOut) -> @location(0) vec4<f32> {
    let out_px = floor(in.pos.xy);
    let mask = eval_content_sdf_mask(out_px);
    var content_rgb = vec3<f32>(0.0);
    if (mask > 0.0) {
        content_rgb = sample_content_linear(out_px);
    }
    let linear = compose_framed_and_overlays(out_px, content_rgb, mask);
    return vec4<f32>(linear_to_srgb(linear), 1.0);
}

@fragment
fn fs_compositor_linear(in: VsOut) -> @location(0) vec4<f32> {
    let out_px = floor(in.pos.xy);
    let c_min = u.content_rect.xy;
    let c_max = u.content_rect.xy + u.content_rect.zw;
    if (out_px.x < c_min.x || out_px.y < c_min.y || out_px.x >= c_max.x || out_px.y >= c_max.y) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    return vec4<f32>(sample_content_linear(out_px), 1.0);
}

@fragment
fn fs_rcas(in: VsOut) -> @location(0) vec4<f32> {
    let out_px = floor(in.pos.xy);
    let mask = eval_content_sdf_mask(out_px);
    var content_rgb = vec3<f32>(0.0);
    if (mask > 0.0) {
        let c_min = vec2<i32>(floor(u.content_rect.xy));
        let c_max = max(vec2<i32>(floor(u.content_rect.xy + u.content_rect.zw)) - vec2<i32>(1, 1), c_min);
        let coord = clamp(vec2<i32>(out_px), c_min, c_max);
        let e = textureLoad(src_tex, coord, 0).rgb;
        if (u.flags.w <= 1e-4) {
            content_rgb = e;
        } else {
            let b = textureLoad(src_tex, clamp(coord + vec2<i32>(0, -1), c_min, c_max), 0).rgb;
            let d = textureLoad(src_tex, clamp(coord + vec2<i32>(-1, 0), c_min, c_max), 0).rgb;
            let f = textureLoad(src_tex, clamp(coord + vec2<i32>(1, 0), c_min, c_max), 0).rgb;
            let h = textureLoad(src_tex, clamp(coord + vec2<i32>(0, 1), c_min, c_max), 0).rgb;
            content_rgb = apply_fsr1_rcas(b, d, e, f, h, u.flags.w);
        }
    }
    let linear = compose_framed_and_overlays(out_px, content_rgb, mask);
    return vec4<f32>(linear_to_srgb(linear), 1.0);
}
