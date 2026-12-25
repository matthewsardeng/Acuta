use std::path::{Path, PathBuf};
use std::process::Command;

pub fn delta_e_2000_srgb(rgb1: [u8; 3], rgb2: [u8; 3]) -> f64 {
    let lab1 = srgb_u8_to_lab_d65(rgb1);
    let lab2 = srgb_u8_to_lab_d65(rgb2);
    delta_e_2000_lab(lab1, lab2)
}

pub fn srgb_u8_to_lab_d65(rgb: [u8; 3]) -> [f64; 3] {
    let srgb_to_lin = |v: u8| -> f64 {
        let c = f64::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let r = srgb_to_lin(rgb[0]);
    let g = srgb_to_lin(rgb[1]);
    let b = srgb_to_lin(rgb[2]);

    let x = 0.4124564 * r + 0.3575761 * g + 0.1804375 * b;
    let y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
    let z = 0.0193339 * r + 0.1191920 * g + 0.9503041 * b;

    const XN: f64 = 0.95047;
    const YN: f64 = 1.00000;
    const ZN: f64 = 1.08883;

    let f = |t: f64| -> f64 {
        const DELTA: f64 = 6.0 / 29.0;
        const DELTA3: f64 = DELTA * DELTA * DELTA;
        if t > DELTA3 {
            t.cbrt()
        } else {
            t / (3.0 * DELTA * DELTA) + 4.0 / 29.0
        }
    };

    let fx = f(x / XN);
    let fy = f(y / YN);
    let fz = f(z / ZN);
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

pub fn delta_e_2000_lab(lab1: [f64; 3], lab2: [f64; 3]) -> f64 {
    let (l1, a1, b1) = (lab1[0], lab1[1], lab1[2]);
    let (l2, a2, b2) = (lab2[0], lab2[1], lab2[2]);

    let c1 = a1.hypot(b1);
    let c2 = a2.hypot(b2);
    let c_bar = 0.5 * (c1 + c2);
    let c_bar7 = c_bar.powi(7);
    let g = 0.5 * (1.0 - (c_bar7 / (c_bar7 + 25.0_f64.powi(7))).sqrt());

    let a1p = (1.0 + g) * a1;
    let a2p = (1.0 + g) * a2;
    let c1p = a1p.hypot(b1);
    let c2p = a2p.hypot(b2);

    let hp_deg = |ap: f64, b: f64| -> f64 {
        if ap.abs() < 1e-12 && b.abs() < 1e-12 {
            0.0
        } else {
            let deg = b.atan2(ap).to_degrees();
            if deg < 0.0 {
                deg + 360.0
            } else {
                deg
            }
        }
    };
    let h1p = hp_deg(a1p, b1);
    let h2p = hp_deg(a2p, b2);

    let dlp = l2 - l1;
    let dcp = c2p - c1p;

    let dhp = if c1p * c2p == 0.0 {
        0.0
    } else {
        let diff = h2p - h1p;
        if diff.abs() <= 180.0 {
            diff
        } else if diff > 180.0 {
            diff - 360.0
        } else {
            diff + 360.0
        }
    };
    let d_big_hp = 2.0 * (c1p * c2p).sqrt() * (0.5 * dhp).to_radians().sin();

    let l_bar_p = 0.5 * (l1 + l2);
    let c_bar_p = 0.5 * (c1p + c2p);
    let h_bar_p = if c1p * c2p == 0.0 {
        h1p + h2p
    } else if (h1p - h2p).abs() <= 180.0 {
        0.5 * (h1p + h2p)
    } else if h1p + h2p < 360.0 {
        0.5 * (h1p + h2p + 360.0)
    } else {
        0.5 * (h1p + h2p - 360.0)
    };

    let t = 1.0 - 0.17 * (h_bar_p - 30.0).to_radians().cos()
        + 0.24 * (2.0 * h_bar_p).to_radians().cos()
        + 0.32 * (3.0 * h_bar_p + 6.0).to_radians().cos()
        - 0.20 * (4.0 * h_bar_p - 63.0).to_radians().cos();

    let d_theta = 30.0 * (-(((h_bar_p - 275.0) / 25.0).powi(2))).exp();
    let c_bar_p7 = c_bar_p.powi(7);
    let r_c = 2.0 * (c_bar_p7 / (c_bar_p7 + 25.0_f64.powi(7))).sqrt();

    let l_minus_50_sq = (l_bar_p - 50.0).powi(2);
    let s_l = 1.0 + (0.015 * l_minus_50_sq) / (20.0 + l_minus_50_sq).sqrt();
    let s_c = 1.0 + 0.045 * c_bar_p;
    let s_h = 1.0 + 0.015 * c_bar_p * t;
    let r_t = -(2.0 * d_theta).to_radians().sin() * r_c;

    let tl = dlp / s_l;
    let tc = dcp / s_c;
    let th = d_big_hp / s_h;
    (tl * tl + tc * tc + th * th + r_t * tc * th)
        .max(0.0)
        .sqrt()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImagePsnrStats {
    pub psnr_db: f64,
    pub mse: f64,
    pub max_abs_err: u8,
}

pub fn compute_rgba_psnr(
    a: &[u8],
    a_stride: usize,
    b: &[u8],
    b_stride: usize,
    width: u32,
    height: u32,
) -> ImagePsnrStats {
    let w = width as usize;
    let h = height as usize;
    let mut sse = 0.0f64;
    let mut max_err = 0u8;
    for y in 0..h {
        let ra = &a[y * a_stride..y * a_stride + w * 4];
        let rb = &b[y * b_stride..y * b_stride + w * 4];
        for x in 0..w {
            let off = x * 4;
            for c in 0..3 {
                let diff = ra[off + c].abs_diff(rb[off + c]);
                if diff > max_err {
                    max_err = diff;
                }
                sse += f64::from(diff) * f64::from(diff);
            }
        }
    }
    let count = (w * h * 3).max(1) as f64;
    let mse = sse / count;
    let psnr_db = if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * ((255.0 * 255.0) / mse).log10()
    };
    ImagePsnrStats {
        psnr_db,
        mse,
        max_abs_err: max_err,
    }
}

pub fn bgra_to_rgba_tight(bgra: &[u8], row_pitch: u32, width: u32, height: u32) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let pitch = row_pitch as usize;
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        let src_row = &bgra[y * pitch..y * pitch + w * 4];
        let dst_row = &mut out[y * w * 4..(y + 1) * w * 4];
        for x in 0..w {
            let i = x * 4;
            dst_row[i] = src_row[i + 2];
            dst_row[i + 1] = src_row[i + 1];
            dst_row[i + 2] = src_row[i];
            dst_row[i + 3] = 255;
        }
    }
    out
}

pub fn decoded_source_frame_to_rgba(frame: &crate::decoder::DecodedSourceFrame) -> Vec<u8> {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let mut rgba = vec![0u8; w * h * 4];
    let is_444 = frame.chroma == crate::decoder::SourceChroma::Yuv444;
    let uv_w = if is_444 { w } else { w.div_ceil(2) };
    let uv_h = if is_444 { h } else { h.div_ceil(2) };

    for y in 0..h {
        for x in 0..w {
            let y_val = f64::from(frame.y_plane[y * w + x]) / 255.0;
            let (cb_val, cr_val) = if is_444 {
                let idx = (y * w + x) * 2;
                (
                    f64::from(frame.uv_plane[idx]) / 255.0,
                    f64::from(frame.uv_plane[idx + 1]) / 255.0,
                )
            } else {
                let fx = ((x as f64 + 0.5) * 0.5 - 0.5).clamp(0.0, (uv_w - 1) as f64);
                let fy = ((y as f64 + 0.5) * 0.5 - 0.5).clamp(0.0, (uv_h - 1) as f64);
                let x0 = fx.floor() as usize;
                let y0 = fy.floor() as usize;
                let x1 = (x0 + 1).min(uv_w - 1);
                let y1 = (y0 + 1).min(uv_h - 1);
                let wx = fx - x0 as f64;
                let wy = fy - y0 as f64;
                let sample = |sx: usize, sy: usize, ch: usize| -> f64 {
                    f64::from(frame.uv_plane[(sy * uv_w + sx) * 2 + ch]) / 255.0
                };
                let bilerp = |ch: usize| -> f64 {
                    let top = sample(x0, y0, ch) * (1.0 - wx) + sample(x1, y0, ch) * wx;
                    let bot = sample(x0, y1, ch) * (1.0 - wx) + sample(x1, y1, ch) * wx;
                    top * (1.0 - wy) + bot * wy
                };
                (bilerp(0), bilerp(1))
            };

            let y_l = (y_val - 16.0 / 255.0) * (255.0 / 219.0);
            let cb = (cb_val - 128.0 / 255.0) * (255.0 / 224.0);
            let cr = (cr_val - 128.0 / 255.0) * (255.0 / 224.0);
            let r = (y_l + 1.5748 * cr).clamp(0.0, 1.0);
            let g = (y_l - 0.187324 * cb - 0.468124 * cr).clamp(0.0, 1.0);
            let b = (y_l + 1.8556 * cb).clamp(0.0, 1.0);

            let out = (y * w + x) * 4;
            rgba[out] = (r * 255.0).round() as u8;
            rgba[out + 1] = (g * 255.0).round() as u8;
            rgba[out + 2] = (b * 255.0).round() as u8;
            rgba[out + 3] = 255;
        }
    }
    rgba
}

pub fn mean_patch_rgb(rgba: &[u8], img_w: u32, x: u32, y: u32, w: u32, h: u32) -> [u8; 3] {
    let mut sum = [0.0f64; 3];
    let mut count = 0.0f64;
    for py in y..y + h {
        for px in x..x + w {
            let idx = ((py * img_w + px) * 4) as usize;
            sum[0] += f64::from(rgba[idx]);
            sum[1] += f64::from(rgba[idx + 1]);
            sum[2] += f64::from(rgba[idx + 2]);
            count += 1.0;
        }
    }
    let n = count.max(1.0);
    [
        (sum[0] / n).round().clamp(0.0, 255.0) as u8,
        (sum[1] / n).round().clamp(0.0, 255.0) as u8,
        (sum[2] / n).round().clamp(0.0, 255.0) as u8,
    ]
}

#[derive(Debug, Clone, Copy)]
pub struct ParityPatch {
    pub name: &'static str,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

pub fn generate_golden_parity_bgra(width: u32, height: u32) -> (Vec<u8>, Vec<ParityPatch>) {
    let mut bgra = vec![0u8; (width * height * 4) as usize];
    let set_rgb = |buf: &mut [u8], x: u32, y: u32, rgb: [u8; 3]| {
        if x < width && y < height {
            let i = ((y * width + x) * 4) as usize;
            buf[i] = rgb[2];
            buf[i + 1] = rgb[1];
            buf[i + 2] = rgb[0];
            buf[i + 3] = 255;
        }
    };

    let bar_colors: [(&'static str, [u8; 3]); 8] = [
        ("bar_white", [235, 235, 235]),
        ("bar_yellow", [220, 200, 48]),
        ("bar_cyan", [48, 200, 210]),
        ("bar_green", [56, 185, 84]),
        ("bar_magenta", [198, 64, 182]),
        ("bar_red", [214, 54, 54]),
        ("bar_blue", [52, 98, 214]),
        ("bar_dark", [24, 24, 28]),
    ];
    let bar_h = (height * 45) / 100;
    let bar_w = width / 8;
    let mut patches = Vec::new();
    for (idx, (name, rgb)) in bar_colors.iter().enumerate() {
        let x0 = idx as u32 * bar_w;
        let x1 = if idx == 7 { width } else { x0 + bar_w };
        for y in 0..bar_h {
            for x in x0..x1 {
                set_rgb(&mut bgra, x, y, *rgb);
            }
        }
        let inset_x = (x1 - x0) / 4;
        let inset_y = bar_h / 4;
        patches.push(ParityPatch {
            name,
            x: x0 + inset_x,
            y: inset_y,
            w: (x1 - x0 - 2 * inset_x).max(4),
            h: (bar_h - 2 * inset_y).max(4),
        });
    }

    let ramp_y0 = bar_h;
    let ramp_h = (height * 30) / 100;
    let step_w = width / 16;
    let ramp_names: [&'static str; 16] = [
        "gray_00", "gray_01", "gray_02", "gray_03", "gray_04", "gray_05", "gray_06", "gray_07",
        "gray_08", "gray_09", "gray_10", "gray_11", "gray_12", "gray_13", "gray_14", "gray_15",
    ];
    for (idx, name) in ramp_names.iter().enumerate() {
        let v = (16 + (idx as u32 * 224) / 15) as u8;
        let x0 = idx as u32 * step_w;
        let x1 = if idx == 15 { width } else { x0 + step_w };
        for y in ramp_y0..ramp_y0 + ramp_h {
            for x in x0..x1 {
                set_rgb(&mut bgra, x, y, [v, v, v]);
            }
        }
        let inset_x = (x1 - x0) / 4;
        let inset_y = ramp_h / 4;
        patches.push(ParityPatch {
            name,
            x: x0 + inset_x,
            y: ramp_y0 + inset_y,
            w: (x1 - x0 - 2 * inset_x).max(4),
            h: (ramp_h - 2 * inset_y).max(4),
        });
    }

    let ui_y0 = ramp_y0 + ramp_h;
    for y in ui_y0..height {
        for x in 0..width {
            set_rgb(&mut bgra, x, y, [18, 18, 22]);
        }
    }
    draw_bitmap_text(
        &mut bgra,
        width,
        height,
        32,
        ui_y0 + 24,
        2,
        "RECORDER BT709 COLOUR PARITY TEST 0123456789",
        [244, 244, 246],
    );
    draw_bitmap_text(
        &mut bgra,
        width,
        height,
        32,
        ui_y0 + 54,
        2,
        "SHARP UP TO 2.00X  DELTA E 2000 < 1.0",
        [180, 180, 188],
    );
    patches.push(ParityPatch {
        name: "ui_backdrop",
        x: width / 2,
        y: ui_y0 + (height - ui_y0) / 2,
        w: width / 4,
        h: ((height - ui_y0) / 3).max(4),
    });

    (bgra, patches)
}

pub fn generate_4k_zoom_fidelity_bgra(width: u32, height: u32) -> Vec<u8> {
    let mut bgra = vec![0u8; (width * height * 4) as usize];
    let set_rgb = |buf: &mut [u8], x: u32, y: u32, rgb: [u8; 3]| {
        if x < width && y < height {
            let i = ((y * width + x) * 4) as usize;
            buf[i] = rgb[2];
            buf[i + 1] = rgb[1];
            buf[i + 2] = rgb[0];
            buf[i + 3] = 255;
        }
    };

    for y in 0..height {
        let row_grid = y % 32 == 0;
        for x in 0..width {
            let rgb = if row_grid || x % 32 == 0 {
                [60, 63, 72]
            } else {
                [18, 19, 22]
            };
            set_rgb(&mut bgra, x, y, rgb);
        }
    }

    let cx0 = width / 4;
    let cy0 = height / 4;

    let cb_x0 = cx0 + 160;
    let cb_y0 = cy0 + 140;
    for y in cb_y0..(cb_y0 + 256).min(height) {
        for x in cb_x0..(cb_x0 + 256).min(width) {
            let v = if ((x + y) & 1) == 1 { 236 } else { 20 };
            set_rgb(&mut bgra, x, y, [v, v, v]);
        }
    }

    let text_x = cx0 + 520;
    let mut text_y = cy0 + 160;
    let syntax_lines: [(&str, [u8; 3]); 10] = [
        ("PUB FN COMPUTE COMPOSITOR UNIFORMS", [86, 156, 214]),
        ("LET Z MAX = CAPTURE PX / OUTPUT PX", [156, 220, 254]),
        ("SHARP UP TO 2.00X NO BLUR ZOOM TEST", [220, 220, 170]),
        ("STATIC ONE TO ONE POINT SAMPLING", [78, 201, 176]),
        ("// ZERO CHAINED RESAMPLING INVARIANT", [106, 153, 85]),
        ("ASSERT PSNR >= 45 DB AND VMAF >= 95", [244, 244, 246]),
        ("CLEAR TYPE 9PT UI TEXT CHECK 0123456", [232, 234, 237]),
        ("BT709 LIMITED COLOUR CONTRACT PASS 0", [214, 157, 133]),
        ("CONST ALPHA = 1.0; RETURN OUTPUT RGB", [197, 134, 192]),
        ("RECORDER NATIVE WGPU EXPORT PIPELINE", [240, 240, 244]),
    ];
    for (line, color) in syntax_lines {
        draw_bitmap_text(&mut bgra, width, height, text_x, text_y, 2, line, color);
        draw_bitmap_text(
            &mut bgra,
            width,
            height,
            text_x,
            text_y + 20,
            1,
            line,
            color,
        );
        text_y += 42;
    }

    let card_x0 = cx0 + 160;
    let card_y0 = cy0 + 480;
    let card_w = (width / 2).saturating_sub(320).min(1280);
    let card_h = 360u32;
    for dy in 0..card_h {
        for dx in 0..card_w {
            let is_border = dx == 0 || dy == 0 || dx + 1 == card_w || dy + 1 == card_h;
            let rgb = if is_border {
                [210, 214, 224]
            } else {
                let r = (24 + (dx * 48) / card_w.max(1)) as u8;
                let g = (28 + (dy * 52) / card_h.max(1)) as u8;
                let b = (36 + ((dx + dy) * 40) / (card_w + card_h).max(1)) as u8;
                [r, g, b]
            };
            set_rgb(&mut bgra, card_x0 + dx, card_y0 + dy, rgb);
        }
    }

    for step in 0..card_h.saturating_sub(32) {
        let px = card_x0 + 32 + step * 2;
        let py = card_y0 + 16 + step;
        for w_off in 0..2 {
            set_rgb(&mut bgra, px + w_off, py, [242, 244, 248]);
        }
    }

    draw_bitmap_text(
        &mut bgra,
        width,
        height,
        card_x0 + 40,
        card_y0 + 40,
        2,
        "ANIMATED ZOOM SHIMMER VERIFICATION REGION",
        [244, 244, 246],
    );
    draw_bitmap_text(
        &mut bgra,
        width,
        height,
        card_x0 + 40,
        card_y0 + 80,
        2,
        "MIP + CATMULL-ROM PREVENTS TEXT FLICKER",
        [180, 215, 250],
    );

    bgra
}

pub fn crop_bgra_to_rgba(
    src_bgra: &[u8],
    src_w: u32,
    crop_x: u32,
    crop_y: u32,
    crop_w: u32,
    crop_h: u32,
) -> Vec<u8> {
    let mut out = vec![0u8; (crop_w * crop_h * 4) as usize];
    for y in 0..crop_h {
        for x in 0..crop_w {
            let si = (((crop_y + y) * src_w + (crop_x + x)) * 4) as usize;
            let di = ((y * crop_w + x) * 4) as usize;
            out[di] = src_bgra[si + 2];
            out[di + 1] = src_bgra[si + 1];
            out[di + 2] = src_bgra[si];
            out[di + 3] = 255;
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShimmerStats {
    pub frame_count: usize,

    pub mean_step_luma_diff: f64,

    pub max_step_luma_diff: f64,

    pub mean_temporal_flicker: f64,

    pub max_temporal_flicker: f64,
}

pub fn compute_temporal_shimmer(
    frames_rgba: &[Vec<u8>],
    width: u32,
    roi_x: u32,
    roi_y: u32,
    roi_w: u32,
    roi_h: u32,
) -> ShimmerStats {
    if frames_rgba.len() < 2 {
        return ShimmerStats {
            frame_count: frames_rgba.len(),
            mean_step_luma_diff: 0.0,
            max_step_luma_diff: 0.0,
            mean_temporal_flicker: 0.0,
            max_temporal_flicker: 0.0,
        };
    }

    let luma = |buf: &[u8], x: u32, y: u32| -> f64 {
        let i = ((y * width + x) * 4) as usize;
        0.2126 * f64::from(buf[i]) + 0.7152 * f64::from(buf[i + 1]) + 0.0722 * f64::from(buf[i + 2])
    };

    let roi_pixels = f64::from((roi_w * roi_h).max(1));
    let mut step_sum = 0.0;
    let mut max_step = 0.0f64;
    for t in 1..frames_rgba.len() {
        let mut diff_acc = 0.0;
        for y in roi_y..roi_y + roi_h {
            for x in roi_x..roi_x + roi_w {
                diff_acc += (luma(&frames_rgba[t], x, y) - luma(&frames_rgba[t - 1], x, y)).abs();
            }
        }
        let step_mean = diff_acc / roi_pixels;
        step_sum += step_mean;
        max_step = max_step.max(step_mean);
    }

    let mut flicker_sum = 0.0;
    let mut max_flicker = 0.0f64;
    let flicker_steps = frames_rgba.len().saturating_sub(2);
    for t in 1..frames_rgba.len().saturating_sub(1) {
        let mut f_acc = 0.0;
        for y in roi_y..roi_y + roi_h {
            for x in roi_x..roi_x + roi_w {
                let l_prev = luma(&frames_rgba[t - 1], x, y);
                let l_curr = luma(&frames_rgba[t], x, y);
                let l_next = luma(&frames_rgba[t + 1], x, y);

                f_acc += (l_next - 2.0 * l_curr + l_prev).abs();
            }
        }
        let mean_f = f_acc / roi_pixels;
        flicker_sum += mean_f;
        max_flicker = max_flicker.max(mean_f);
    }

    ShimmerStats {
        frame_count: frames_rgba.len(),
        mean_step_luma_diff: step_sum / (frames_rgba.len() - 1) as f64,
        max_step_luma_diff: max_step,
        mean_temporal_flicker: if flicker_steps > 0 {
            flicker_sum / flicker_steps as f64
        } else {
            0.0
        },
        max_temporal_flicker: max_flicker,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackedRegionShimmerStats {
    pub frame_count: usize,

    pub mean_luma_step: f64,

    pub max_luma_step: f64,

    pub mean_luma_flicker: f64,

    pub max_luma_flicker: f64,
}

#[allow(clippy::too_many_arguments)]
pub fn compute_tracked_region_shimmer(
    frames_rgba: &[Vec<u8>],
    zoom_per_frame: &[f64],
    src_w: u32,
    src_h: u32,
    out_w: u32,
    out_h: u32,
    src_roi: (u32, u32, u32, u32),
) -> TrackedRegionShimmerStats {
    let n = frames_rgba.len().min(zoom_per_frame.len());
    if n < 3 {
        return TrackedRegionShimmerStats {
            frame_count: n,
            mean_luma_step: 0.0,
            max_luma_step: 0.0,
            mean_luma_flicker: 0.0,
            max_luma_flicker: 0.0,
        };
    }

    let (rx, ry, rw, rh) = src_roi;
    let mut mean_lumas = Vec::with_capacity(n);
    for t in 0..n {
        let zoom = zoom_per_frame[t].max(1.0);
        let vis_w = f64::from(src_w) / zoom;
        let vis_h = f64::from(src_h) / zoom;
        let crop_x = (f64::from(src_w) - vis_w) * 0.5;
        let crop_y = (f64::from(src_h) - vis_h) * 0.5;

        let ox0 = (((f64::from(rx) - crop_x) / vis_w) * f64::from(out_w))
            .round()
            .clamp(0.0, f64::from(out_w - 1)) as u32;
        let oy0 = (((f64::from(ry) - crop_y) / vis_h) * f64::from(out_h))
            .round()
            .clamp(0.0, f64::from(out_h - 1)) as u32;
        let ox1 = (((f64::from(rx + rw) - crop_x) / vis_w) * f64::from(out_w))
            .round()
            .clamp(f64::from(ox0 + 1), f64::from(out_w)) as u32;
        let oy1 = (((f64::from(ry + rh) - crop_y) / vis_h) * f64::from(out_h))
            .round()
            .clamp(f64::from(oy0 + 1), f64::from(out_h)) as u32;

        let buf = &frames_rgba[t];
        let mut sum = 0.0f64;
        let mut cnt = 0.0f64;
        for y in oy0..oy1 {
            for x in ox0..ox1 {
                let i = ((y * out_w + x) * 4) as usize;
                sum += 0.2126 * f64::from(buf[i])
                    + 0.7152 * f64::from(buf[i + 1])
                    + 0.0722 * f64::from(buf[i + 2]);
                cnt += 1.0;
            }
        }
        mean_lumas.push(sum / cnt.max(1.0));
    }

    let mut step_sum = 0.0;
    let mut max_step = 0.0f64;
    for t in 1..n {
        let d = (mean_lumas[t] - mean_lumas[t - 1]).abs();
        step_sum += d;
        max_step = max_step.max(d);
    }

    let mut flk_sum = 0.0;
    let mut max_flk = 0.0f64;
    for t in 1..n - 1 {
        let f = (mean_lumas[t + 1] - 2.0 * mean_lumas[t] + mean_lumas[t - 1]).abs();
        flk_sum += f;
        max_flk = max_flk.max(f);
    }

    TrackedRegionShimmerStats {
        frame_count: n,
        mean_luma_step: step_sum / (n - 1) as f64,
        max_luma_step: max_step,
        mean_luma_flicker: flk_sum / (n - 2) as f64,
        max_luma_flicker: max_flk,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FfmpegQualityScores {
    pub ssim_all: f64,
    pub vmaf_score: f64,
}

pub fn resolve_ffmpeg_executable() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(dir) = encode::discover_ffmpeg_bin_dir() {
            let candidate = dir.join("ffmpeg.exe");
            if candidate.is_file() {
                return candidate;
            }
        }
        PathBuf::from("ffmpeg.exe")
    }
    #[cfg(not(target_os = "windows"))]
    {
        PathBuf::from("ffmpeg")
    }
}

pub fn parse_ffmpeg_ssim_and_vmaf(stderr: &str) -> Result<FfmpegQualityScores, String> {
    let mut ssim_all = None;
    let mut vmaf_score = None;
    for line in stderr.lines() {
        if let Some(pos) = line.find("All:") {
            let rest = &line[pos + 4..];
            let token = rest
                .split(|c: char| c.is_whitespace() || c == '(')
                .next()
                .unwrap_or("");
            if let Ok(v) = token.parse::<f64>() {
                ssim_all = Some(v);
            }
        }
        if let Some(pos) = line.find("VMAF score:") {
            let rest = line[pos + "VMAF score:".len()..].trim();
            let token = rest.split_whitespace().next().unwrap_or("");
            if let Ok(v) = token.parse::<f64>() {
                vmaf_score = Some(v);
            }
        }
    }
    match (ssim_all, vmaf_score) {
        (Some(s), Some(v)) => Ok(FfmpegQualityScores {
            ssim_all: s,
            vmaf_score: v,
        }),
        _ => Err(format!(
            "failed to parse SSIM/VMAF from ffmpeg stderr (ssim={ssim_all:?}, vmaf={vmaf_score:?}): {stderr}"
        )),
    }
}

pub fn measure_video_ssim_and_vmaf_against_rgba_ref(
    distorted_video: &Path,
    ref_rgba_path: &Path,
    width: u32,
    height: u32,
    fps: u32,
    frame_count: u64,
) -> Result<FfmpegQualityScores, String> {
    let ffmpeg = resolve_ffmpeg_executable();
    let size_arg = format!("{width}x{height}");
    let fps_arg = fps.to_string();
    let frames_arg = frame_count.max(1).to_string();

    let filter_complex = concat!(
        "[0:v]setpts=PTS-STARTPTS,format=yuv444p,split=2[dist_s][dist_v];",
        "[1:v]setpts=PTS-STARTPTS,scale=out_color_matrix=bt709:out_range=tv,format=yuv444p,split=2[ref_s][ref_v];",
        "[dist_s][ref_s]ssim[out_s];",
        "[dist_v][ref_v]libvmaf[out_v]"
    );

    let out = Command::new(&ffmpeg)
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(distorted_video)
        .args([
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s:v",
            &size_arg,
            "-r",
            &fps_arg,
            "-stream_loop",
            "-1",
            "-i",
        ])
        .arg(ref_rgba_path)
        .args([
            "-frames:v",
            &frames_arg,
            "-filter_complex",
            filter_complex,
            "-map",
            "[out_s]",
            "-map",
            "[out_v]",
            "-f",
            "null",
            "-",
        ])
        .output()
        .map_err(|e| format!("failed to run ffmpeg ({}): {e}", ffmpeg.display()))?;

    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Err(format!("ffmpeg ssim/libvmaf failed: {stderr}"));
    }
    parse_ffmpeg_ssim_and_vmaf(&stderr)
}

#[allow(clippy::too_many_arguments)]
fn draw_bitmap_text(
    bgra: &mut [u8],
    img_w: u32,
    img_h: u32,
    x0: u32,
    y0: u32,
    scale: u32,
    text: &str,
    rgb: [u8; 3],
) {
    let mut cursor_x = x0;
    let s = scale.max(1);
    for ch in text.chars() {
        let glyph = glyph_5x7(ch.to_ascii_uppercase());
        for (row_idx, &bits) in glyph.iter().enumerate() {
            for col_idx in 0..5u32 {
                if (bits & (1 << (4 - col_idx))) != 0 {
                    for sy in 0..s {
                        for sx in 0..s {
                            let px = cursor_x + col_idx * s + sx;
                            let py = y0 + (row_idx as u32) * s + sy;
                            if px < img_w && py < img_h {
                                let i = ((py * img_w + px) * 4) as usize;
                                bgra[i] = rgb[2];
                                bgra[i + 1] = rgb[1];
                                bgra[i + 2] = rgb[0];
                                bgra[i + 3] = 255;
                            }
                        }
                    }
                }
            }
        }
        cursor_x = cursor_x.saturating_add(6 * s);
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x0E, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        '<' => [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02],
        '>' => [0x08, 0x04, 0x02, 0x01, 0x02, 0x04, 0x08],
        ';' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x08],
        _ => [0x00; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ciede2000_matches_sharma_2005_reference_pairs() {
        let cases: [([f64; 3], [f64; 3], f64); 5] = [
            ([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485], 2.0425),
            ([50.0, 3.1571, -77.2803], [50.0, 0.0, -82.7485], 2.8615),
            ([50.0, 2.8361, -74.0200], [50.0, 0.0, -82.7485], 3.4412),
            ([50.0, -1.3802, -84.2814], [50.0, 0.0, -82.7485], 1.0000),
            ([50.0, -1.1848, -84.8006], [50.0, 0.0, -82.7485], 1.0000),
        ];
        for (a, b, expected) in cases {
            let got = delta_e_2000_lab(a, b);
            assert!(
                (got - expected).abs() < 1e-4,
                "CIEDE2000 mismatch for {a:?} vs {b:?}: got={got}, expected={expected}"
            );
        }
        assert_eq!(delta_e_2000_srgb([128, 128, 128], [128, 128, 128]), 0.0);

        assert!(delta_e_2000_srgb([128, 128, 128], [129, 129, 129]) < 0.6);
    }

    #[test]
    fn parse_ffmpeg_ssim_and_vmaf_extracts_exact_scores() {
        let sample = "\
[Parsed_ssim_4 @ 000001] SSIM Y:0.996123 (24.114) U:0.998001 (26.992) V:0.997888 (26.753) All:0.996725 (24.848)
[Parsed_libvmaf_5 @ 000002] VMAF score: 97.842105
";
        let scores = parse_ffmpeg_ssim_and_vmaf(sample).expect("parse scores");
        assert!((scores.ssim_all - 0.996725).abs() < 1e-6);
        assert!((scores.vmaf_score - 97.842105).abs() < 1e-6);
    }

    #[test]
    fn temporal_shimmer_separates_smooth_motion_from_alternating_flicker() {
        let make_frame = |v: u8| vec![v; 16 * 16 * 4];

        let smooth = vec![
            make_frame(100),
            make_frame(110),
            make_frame(120),
            make_frame(130),
        ];
        let smooth_stats = compute_temporal_shimmer(&smooth, 16, 0, 0, 16, 16);
        assert!(smooth_stats.mean_temporal_flicker < 1e-6);

        let flicker = vec![
            make_frame(100),
            make_frame(140),
            make_frame(100),
            make_frame(140),
        ];
        let flicker_stats = compute_temporal_shimmer(&flicker, 16, 0, 0, 16, 16);
        assert!(flicker_stats.mean_temporal_flicker > 70.0);
    }
}
