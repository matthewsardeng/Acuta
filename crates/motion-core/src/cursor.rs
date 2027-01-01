use crate::math::{smoothstep_f32, AnalyticalSpringStep};

const IDLE_MOVE_EPS_SQ: f32 = 0.25;

const CLICK_SCALE_PULSE_MS: u32 = 140;

const MAX_IDLE_WAKE_FADE_MS: u32 = 150;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CursorBakeConfig {
    pub cursor_stiffness: f32,
    pub cursor_damping: f32,
    pub camera_omega: f32,
    pub dead_zone_px: f32,
    pub target_zoom: f32,
    pub idle_hide_enabled: bool,
    pub idle_after_ms: u32,
    pub idle_fade_ms: u32,
    pub cursor_scale: f32,
    pub click_scale_dip: f32,
    pub ripple_enabled: bool,
    pub ripple_duration_ms: u32,
    pub ripple_opacity: f32,
    pub sway_strength: f32,
    pub loop_cursor: bool,
    pub loop_blend_ms: u32,
}

impl Default for CursorBakeConfig {
    fn default() -> Self {
        Self {
            cursor_stiffness: 676.0,
            cursor_damping: 52.0,
            camera_omega: 10.0,
            dead_zone_px: 48.0,
            target_zoom: 1.0,
            idle_hide_enabled: true,
            idle_after_ms: 3_000,
            idle_fade_ms: 400,
            cursor_scale: 1.0,
            click_scale_dip: 0.12,
            ripple_enabled: true,
            ripple_duration_ms: 320,
            ripple_opacity: 0.45,
            sway_strength: 0.0,
            loop_cursor: false,
            loop_blend_ms: 450,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CursorMotionTracks {
    pub cursor_x: Vec<f32>,
    pub cursor_y: Vec<f32>,
    pub cursor_alpha: Vec<f32>,
    pub cursor_scale: Vec<f32>,
    pub cam_cx: Vec<f32>,
    pub cam_cy: Vec<f32>,
    pub cam_zoom: Vec<f32>,
    pub ripple_progress: Vec<f32>,
    pub ripple_alpha: Vec<f32>,
    pub ripple_x: Vec<f32>,
    pub ripple_y: Vec<f32>,
    pub cursor_sway_rad: Vec<f32>,
    pub cursor_vel_x: Vec<f32>,
    pub cursor_vel_y: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BakedMotionSample {
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub cursor_alpha: f32,
    pub cursor_scale: f32,
    pub cam_cx: f32,
    pub cam_cy: f32,
    pub cam_zoom: f32,
    pub ripple_progress: f32,
    pub ripple_alpha: f32,
    pub ripple_x: f32,
    pub ripple_y: f32,
    pub cursor_sway_rad: f32,
    pub cursor_vel_x: f32,
    pub cursor_vel_y: f32,
}

impl CursorMotionTracks {
    pub fn with_len(n: usize) -> Self {
        Self {
            cursor_x: vec![0.0; n],
            cursor_y: vec![0.0; n],
            cursor_alpha: vec![1.0; n],
            cursor_scale: vec![1.0; n],
            cam_cx: vec![0.0; n],
            cam_cy: vec![0.0; n],
            cam_zoom: vec![1.0; n],
            ripple_progress: vec![0.0; n],
            ripple_alpha: vec![0.0; n],
            ripple_x: vec![0.0; n],
            ripple_y: vec![0.0; n],
            cursor_sway_rad: vec![0.0; n],
            cursor_vel_x: vec![0.0; n],
            cursor_vel_y: vec![0.0; n],
        }
    }

    pub fn len(&self) -> usize {
        self.cursor_x.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cursor_x.is_empty()
    }

    pub fn sample_at_us(&self, t_us: u64) -> BakedMotionSample {
        if self.cursor_x.is_empty() {
            return BakedMotionSample::default();
        }
        let idx = ((t_us / 1_000) as usize).min(self.cursor_x.len() - 1);
        BakedMotionSample {
            cursor_x: self.cursor_x[idx],
            cursor_y: self.cursor_y[idx],
            cursor_alpha: self.cursor_alpha[idx],
            cursor_scale: self.cursor_scale[idx],
            cam_cx: self.cam_cx[idx],
            cam_cy: self.cam_cy[idx],
            cam_zoom: self.cam_zoom[idx],
            ripple_progress: self.ripple_progress[idx],
            ripple_alpha: self.ripple_alpha[idx],
            ripple_x: self.ripple_x[idx],
            ripple_y: self.ripple_y[idx],
            cursor_sway_rad: self.cursor_sway_rad[idx],
            cursor_vel_x: self.cursor_vel_x[idx],
            cursor_vel_y: self.cursor_vel_y[idx],
        }
    }
}

pub struct CursorMotionOutputs<'a> {
    pub cursor_x: &'a mut [f32],
    pub cursor_y: &'a mut [f32],
    pub cursor_alpha: &'a mut [f32],
    pub cursor_scale: &'a mut [f32],
    pub cam_cx: &'a mut [f32],
    pub cam_cy: &'a mut [f32],
    pub cam_zoom: &'a mut [f32],
    pub ripple_progress: &'a mut [f32],
    pub ripple_alpha: &'a mut [f32],
    pub ripple_x: &'a mut [f32],
    pub ripple_y: &'a mut [f32],
    pub cursor_sway_rad: &'a mut [f32],
    pub cursor_vel_x: &'a mut [f32],
    pub cursor_vel_y: &'a mut [f32],
}

#[allow(clippy::too_many_arguments)]
pub fn resample_moves_to_1khz_with_gaps(
    move_t_us: &[u64],
    move_x: &[f32],
    move_y: &[f32],
    gap_start_us: &[u64],
    gap_end_us: &[u64],
    duration_ms: usize,
    out_raw_x: &mut [f32],
    out_raw_y: &mut [f32],
    out_in_gap: &mut [u8],
) {
    let n = duration_ms
        .min(out_raw_x.len())
        .min(out_raw_y.len())
        .min(out_in_gap.len());
    if n == 0 {
        return;
    }

    let move_count = move_t_us.len().min(move_x.len()).min(move_y.len());
    if move_count == 0 {
        for i in 0..n {
            out_raw_x[i] = 0.0;
            out_raw_y[i] = 0.0;
            out_in_gap[i] = 0;
        }
        return;
    }

    let mut m_idx = 0usize;
    for ms in 0..n {
        let t_us = (ms as u64) * 1_000;
        while m_idx + 1 < move_count && move_t_us[m_idx + 1] <= t_us {
            m_idx += 1;
        }
        out_raw_x[ms] = move_x[m_idx];
        out_raw_y[ms] = move_y[m_idx];
        out_in_gap[ms] = 0;
    }

    let gap_count = gap_start_us.len().min(gap_end_us.len());
    for g in 0..gap_count {
        let gs = gap_start_us[g];
        let ge = gap_end_us[g];
        if ge <= gs {
            continue;
        }
        let start_ms = ((gs / 1_000) as usize).min(n - 1);
        let end_ms = ((ge.div_ceil(1_000)) as usize).min(n - 1);
        if end_ms <= start_ms {
            continue;
        }

        let x0 = out_raw_x[start_ms];
        let y0 = out_raw_y[start_ms];
        let x1 = out_raw_x[end_ms];
        let y1 = out_raw_y[end_ms];
        let inv_span = 1.0 / ((end_ms - start_ms) as f32);

        for ms in start_ms..=end_ms {
            let u = ((ms - start_ms) as f32) * inv_span;
            let w = smoothstep_f32(u);
            out_raw_x[ms] = x0 + (x1 - x0) * w;
            out_raw_y[ms] = y0 + (y1 - y0) * w;
            out_in_gap[ms] = 1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn bake_cursor_motion_into(
    move_t_us: &[u64],
    move_x: &[f32],
    move_y: &[f32],
    gap_start_us: &[u64],
    gap_end_us: &[u64],
    click_t_us: &[u64],
    click_x: &[f32],
    click_y: &[f32],
    duration_ms: usize,
    cfg: CursorBakeConfig,
    scratch_raw_x: &mut [f32],
    scratch_raw_y: &mut [f32],
    scratch_in_gap: &mut [u8],
    out: &mut CursorMotionOutputs<'_>,
) {
    let n = duration_ms
        .min(scratch_raw_x.len())
        .min(scratch_raw_y.len())
        .min(scratch_in_gap.len())
        .min(out.cursor_x.len())
        .min(out.cursor_y.len())
        .min(out.cursor_alpha.len())
        .min(out.cursor_scale.len())
        .min(out.cam_cx.len())
        .min(out.cam_cy.len())
        .min(out.cam_zoom.len())
        .min(out.ripple_progress.len())
        .min(out.ripple_alpha.len())
        .min(out.ripple_x.len())
        .min(out.ripple_y.len())
        .min(out.cursor_sway_rad.len())
        .min(out.cursor_vel_x.len())
        .min(out.cursor_vel_y.len());
    if n == 0 {
        return;
    }

    resample_moves_to_1khz_with_gaps(
        move_t_us,
        move_x,
        move_y,
        gap_start_us,
        gap_end_us,
        n,
        scratch_raw_x,
        scratch_raw_y,
        scratch_in_gap,
    );

    const DT: f32 = 0.001;
    // Zero-phase forward-backward spring smoothing: running the spring forward then
    // backward with omega_fb = omega * sqrt(2) (stiffness * 2, damping * sqrt(2))
    // preserves the smoothing feel and damping ratio while eliminating causal phase lag
    // so the cursor never trails behind the recorded screen content.
    let cur_spring = AnalyticalSpringStep::new(
        cfg.cursor_stiffness * 2.0,
        cfg.cursor_damping * std::f32::consts::SQRT_2,
        DT,
    );
    let cam_spring = AnalyticalSpringStep::critically_damped(cfg.camera_omega, DT);
    let dz_sq = cfg.dead_zone_px * cfg.dead_zone_px;
    let base_scale = cfg.cursor_scale.max(0.1);
    let click_dip = cfg.click_scale_dip.clamp(0.0, 0.5);
    let wake_fade_ms = cfg.idle_fade_ms.clamp(1, MAX_IDLE_WAKE_FADE_MS);
    let wake_step = 1.0 / (wake_fade_ms as f32);
    let inv_fade_out = if cfg.idle_fade_ms > 0 {
        1.0 / (cfg.idle_fade_ms as f32)
    } else {
        1.0
    };
    let ripple_dur_ms = cfg.ripple_duration_ms.max(1);
    let inv_ripple_dur = 1.0 / (ripple_dur_ms as f32);
    let ripple_opacity = cfg.ripple_opacity.clamp(0.0, 1.0);
    let click_count = click_t_us.len().min(click_x.len()).min(click_y.len());

    // Pass 1 (forward): raw -> out.cursor_x / out.cursor_y
    let mut cx = scratch_raw_x[0];
    let mut cy = scratch_raw_y[0];
    let mut vx = 0.0_f32;
    let mut vy = 0.0_f32;
    for ms in 0..n {
        (cx, vx) = cur_spring.advance(cx, vx, scratch_raw_x[ms]);
        (cy, vy) = cur_spring.advance(cy, vy, scratch_raw_y[ms]);
        out.cursor_x[ms] = cx;
        out.cursor_y[ms] = cy;
    }

    // Pass 2 (backward): cancel causal phase lag symmetrically in place
    cx = out.cursor_x[n - 1];
    cy = out.cursor_y[n - 1];
    vx = 0.0;
    vy = 0.0;
    for ms in (0..n).rev() {
        (cx, vx) = cur_spring.advance(cx, vx, out.cursor_x[ms]);
        (cy, vy) = cur_spring.advance(cy, vy, out.cursor_y[ms]);
        out.cursor_x[ms] = cx;
        out.cursor_y[ms] = cy;
    }

    if cfg.loop_cursor && n > 16 {
        let blend_len = (cfg.loop_blend_ms as usize).clamp(1, (n / 4).max(1));
        let start_x = out.cursor_x[0];
        let start_y = out.cursor_y[0];
        let denom = (blend_len - 1).max(1) as f32;
        for k in 0..blend_len {
            let ms = n - blend_len + k;
            let u = (k as f32) / denom;
            let w = smoothstep_f32(u);
            out.cursor_x[ms] += (start_x - out.cursor_x[ms]) * w;
            out.cursor_y[ms] += (start_y - out.cursor_y[ms]) * w;
        }
    }

    let sway_spring = AnalyticalSpringStep::critically_damped(20.0, DT);
    let sway_gain = cfg.sway_strength.clamp(0.0, 1.0);
    let mut prev_cur_x = out.cursor_x[0];
    let mut prev_cur_y = out.cursor_y[0];
    let mut sm_dx = 0.0_f32;
    let mut sm_dy = 0.0_f32;
    let mut sway_rad = 0.0_f32;
    let mut sway_v = 0.0_f32;
    const VEL_ALPHA: f32 = 0.04;

    let mut cam_x = out.cursor_x[0];
    let mut cam_y = out.cursor_y[0];
    let mut cam_vx = 0.0_f32;
    let mut cam_vy = 0.0_f32;
    let mut cam_tx = cam_x;
    let mut cam_ty = cam_y;
    let mut zoom = 1.0_f32;
    let mut zoom_v = 0.0_f32;

    let mut last_raw_x = scratch_raw_x[0];
    let mut last_raw_y = scratch_raw_y[0];
    let mut idle_ms: u32 = 0;
    let mut alpha = 1.0_f32;

    let mut next_click = 0usize;
    let mut active_click_ms: Option<usize> = None;
    let mut active_click_x = 0.0_f32;
    let mut active_click_y = 0.0_f32;

    for ms in 0..n {
        let t_us = (ms as u64) * 1_000;
        let tx = scratch_raw_x[ms];
        let ty = scratch_raw_y[ms];

        let mut clicked_now = false;
        while next_click < click_count && click_t_us[next_click] <= t_us {
            active_click_ms = Some((click_t_us[next_click] / 1_000) as usize);
            active_click_x = click_x[next_click];
            active_click_y = click_y[next_click];
            next_click += 1;
            clicked_now = true;
        }

        let mdx = tx - last_raw_x;
        let mdy = ty - last_raw_y;
        if mdx * mdx + mdy * mdy > IDLE_MOVE_EPS_SQ || clicked_now || scratch_in_gap[ms] != 0 {
            idle_ms = 0;
            last_raw_x = tx;
            last_raw_y = ty;
        } else {
            idle_ms = idle_ms.saturating_add(1);
        }

        let cur_x = out.cursor_x[ms];
        let cur_y = out.cursor_y[ms];

        if !cfg.idle_hide_enabled || cfg.idle_after_ms == 0 {
            alpha = 1.0;
        } else if idle_ms <= cfg.idle_after_ms {
            if alpha < 1.0 {
                alpha = (alpha + wake_step).min(1.0);
            }
        } else if cfg.idle_fade_ms == 0 {
            alpha = 0.0;
        } else {
            let over = ((idle_ms - cfg.idle_after_ms) as f32) * inv_fade_out;
            alpha = 1.0 - smoothstep_f32(over);
        }

        let mut scale = base_scale;
        let mut rip_prog = 0.0_f32;
        let mut rip_alpha = 0.0_f32;
        let mut rip_x = 0.0_f32;
        let mut rip_y = 0.0_f32;

        if let Some(c_ms) = active_click_ms {
            let age_ms = ms.saturating_sub(c_ms) as u32;
            if age_ms < CLICK_SCALE_PULSE_MS && click_dip > 0.0 {
                let u = (age_ms as f32) / (CLICK_SCALE_PULSE_MS as f32);
                let pulse = 4.0 * u * (1.0 - u);
                scale = base_scale * (1.0 - click_dip * pulse);
            }
            if cfg.ripple_enabled && age_ms < ripple_dur_ms {
                let p = ((age_ms + 1) as f32) * inv_ripple_dur;
                let clamped_p = p.clamp(0.0, 1.0);
                let inv = 1.0 - clamped_p;
                rip_prog = clamped_p;
                rip_alpha = ripple_opacity * inv * inv;
                rip_x = active_click_x;
                rip_y = active_click_y;
            }
        }

        let ddx = cur_x - cam_tx;
        let ddy = cur_y - cam_ty;
        if ddx * ddx + ddy * ddy > dz_sq {
            cam_tx = cur_x;
            cam_ty = cur_y;
        }
        (cam_x, cam_vx) = cam_spring.advance(cam_x, cam_vx, cam_tx);
        (cam_y, cam_vy) = cam_spring.advance(cam_y, cam_vy, cam_ty);
        (zoom, zoom_v) = cam_spring.advance(zoom, zoom_v, cfg.target_zoom);

        let inst_dx = cur_x - prev_cur_x;
        let inst_dy = cur_y - prev_cur_y;
        prev_cur_x = cur_x;
        prev_cur_y = cur_y;
        sm_dx += (inst_dx - sm_dx) * VEL_ALPHA;
        sm_dy += (inst_dy - sm_dy) * VEL_ALPHA;
        let vel_x = sm_dx * 16.666_666;
        let vel_y = sm_dy * 16.666_666;
        let out_sway = if sway_gain <= 1e-5 {
            0.0
        } else {
            let raw_sway = (vel_x * 0.008 * sway_gain).clamp(-0.38, 0.38);
            (sway_rad, sway_v) = sway_spring.advance(sway_rad, sway_v, raw_sway);
            sway_rad.clamp(-0.38, 0.38)
        };

        out.cursor_alpha[ms] = alpha;
        out.cursor_scale[ms] = scale;
        out.cam_cx[ms] = cam_x;
        out.cam_cy[ms] = cam_y;
        out.cam_zoom[ms] = zoom;
        out.ripple_progress[ms] = rip_prog;
        out.ripple_alpha[ms] = rip_alpha;
        out.ripple_x[ms] = rip_x;
        out.ripple_y[ms] = rip_y;
        out.cursor_sway_rad[ms] = out_sway;
        out.cursor_vel_x[ms] = vel_x;
        out.cursor_vel_y[ms] = vel_y;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn bake_cursor_motion(
    move_t_us: &[u64],
    move_x: &[f32],
    move_y: &[f32],
    gap_start_us: &[u64],
    gap_end_us: &[u64],
    click_t_us: &[u64],
    click_x: &[f32],
    click_y: &[f32],
    duration_ms: usize,
    cfg: CursorBakeConfig,
) -> CursorMotionTracks {
    let mut tracks = CursorMotionTracks::with_len(duration_ms);
    let mut scratch_x = vec![0.0_f32; duration_ms];
    let mut scratch_y = vec![0.0_f32; duration_ms];
    let mut scratch_gap = vec![0u8; duration_ms];
    let mut outputs = CursorMotionOutputs {
        cursor_x: &mut tracks.cursor_x,
        cursor_y: &mut tracks.cursor_y,
        cursor_alpha: &mut tracks.cursor_alpha,
        cursor_scale: &mut tracks.cursor_scale,
        cam_cx: &mut tracks.cam_cx,
        cam_cy: &mut tracks.cam_cy,
        cam_zoom: &mut tracks.cam_zoom,
        ripple_progress: &mut tracks.ripple_progress,
        ripple_alpha: &mut tracks.ripple_alpha,
        ripple_x: &mut tracks.ripple_x,
        ripple_y: &mut tracks.ripple_y,
        cursor_sway_rad: &mut tracks.cursor_sway_rad,
        cursor_vel_x: &mut tracks.cursor_vel_x,
        cursor_vel_y: &mut tracks.cursor_vel_y,
    };
    bake_cursor_motion_into(
        move_t_us,
        move_x,
        move_y,
        gap_start_us,
        gap_end_us,
        click_t_us,
        click_x,
        click_y,
        duration_ms,
        cfg,
        &mut scratch_x,
        &mut scratch_y,
        &mut scratch_gap,
        &mut outputs,
    );
    tracks
}

pub fn hash_f32_channels(channels: &[&[f32]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for slice in channels {
        for &v in *slice {
            for b in v.to_bits().to_le_bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    h
}

pub fn cursor_tracks_bit_hash(tracks: &CursorMotionTracks) -> u64 {
    hash_f32_channels(&[
        &tracks.cursor_x,
        &tracks.cursor_y,
        &tracks.cursor_alpha,
        &tracks.cursor_scale,
        &tracks.cam_cx,
        &tracks.cam_cy,
        &tracks.cam_zoom,
        &tracks.ripple_progress,
        &tracks.ripple_alpha,
        &tracks.ripple_x,
        &tracks.ripple_y,
        &tracks.cursor_sway_rad,
        &tracks.cursor_vel_x,
        &tracks.cursor_vel_y,
    ])
}

#[derive(Debug, Clone)]
pub struct FuzzMotionCase {
    pub seed: u32,
    pub duration_ms: usize,
    pub move_t_us: Vec<u64>,
    pub move_x: Vec<f32>,
    pub move_y: Vec<f32>,
    pub gap_start_us: Vec<u64>,
    pub gap_end_us: Vec<u64>,
    pub click_t_us: Vec<u64>,
    pub click_x: Vec<f32>,
    pub click_y: Vec<f32>,
    pub cfg: CursorBakeConfig,
}

pub fn generate_fuzz_case(seed: u32) -> FuzzMotionCase {
    let mut state = seed.wrapping_mul(0x9E37_79B9) ^ 0xA5A5_5A5A;
    let mut next_u32 = || -> u32 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state
    };

    let duration_ms = 2_000 + ((next_u32() >> 16) as usize % 6_000);
    let move_count = 64 + ((next_u32() >> 16) as usize % 192);

    let mut move_t_us = Vec::with_capacity(move_count);
    let mut move_x = Vec::with_capacity(move_count);
    let mut move_y = Vec::with_capacity(move_count);
    let mut cur_t = 0u64;
    let max_t = (duration_ms as u64) * 1_000;
    let mut cur_x = ((next_u32() >> 16) % 1920) as f32;
    let mut cur_y = ((next_u32() >> 16) % 1080) as f32;

    for i in 0..move_count {
        if i > 0 {
            let step = 4_000 + u64::from((next_u32() >> 16) % 60_000);
            cur_t = (cur_t + step).min(max_t);

            if (i / 12) % 3 != 2 {
                cur_x = ((next_u32() >> 16) % 2560) as f32;
                cur_y = ((next_u32() >> 16) % 1440) as f32;
            }
        }
        move_t_us.push(cur_t);
        move_x.push(cur_x);
        move_y.push(cur_y);
    }

    let gap_count = ((next_u32() >> 16) as usize) % 3;
    let mut gap_start_us = Vec::with_capacity(gap_count);
    let mut gap_end_us = Vec::with_capacity(gap_count);
    for g in 0..gap_count {
        let base = ((g as u64 + 1) * max_t) / ((gap_count as u64) + 2);
        let span = 80_000 + u64::from((next_u32() >> 16) % 250_000);
        gap_start_us.push(base);
        gap_end_us.push((base + span).min(max_t));
    }

    let click_count = 1 + (((next_u32() >> 16) as usize) % 6);
    let mut click_t_us = Vec::with_capacity(click_count);
    let mut click_x = Vec::with_capacity(click_count);
    let mut click_y = Vec::with_capacity(click_count);
    for c in 0..click_count {
        let t = ((c as u64 + 1) * max_t) / ((click_count as u64) + 1);
        click_t_us.push(t);
        click_x.push(((next_u32() >> 16) % 2560) as f32);
        click_y.push(((next_u32() >> 16) % 1440) as f32);
    }

    let regime = seed % 4;
    let omega = 12.0 + ((next_u32() >> 16) % 30) as f32;
    let (cursor_stiffness, cursor_damping) = match regime {
        0 => (omega * omega, 2.0 * omega),
        1 => (omega * omega, 1.2 * omega),
        2 => (omega * omega, 3.0 * omega),
        _ => (0.0, 0.0),
    };

    let idle_hide_enabled = (next_u32() & 1) == 0;
    let idle_after_ms = 200 + ((next_u32() >> 16) % 1_500);
    let idle_fade_ms = 50 + ((next_u32() >> 16) % 350);
    let cursor_scale = 0.75 + (((next_u32() >> 16) % 100) as f32) * 0.01;
    let ripple_enabled = (next_u32() & 1) == 0;

    FuzzMotionCase {
        seed,
        duration_ms,
        move_t_us,
        move_x,
        move_y,
        gap_start_us,
        gap_end_us,
        click_t_us,
        click_x,
        click_y,
        cfg: CursorBakeConfig {
            cursor_stiffness,
            cursor_damping,
            camera_omega: 10.0,
            dead_zone_px: 48.0,
            target_zoom: 1.25,
            idle_hide_enabled,
            idle_after_ms,
            idle_fade_ms,
            cursor_scale,
            click_scale_dip: 0.12,
            ripple_enabled,
            ripple_duration_ms: 320,
            ripple_opacity: 0.45,
            sway_strength: if (seed & 1) == 0 { 0.4 } else { 0.0 },
            loop_cursor: seed.is_multiple_of(5),
            loop_blend_ms: 450,
        },
    }
}

#[cfg(test)]
mod zero_phase_tests {
    use super::*;

    #[test]
    fn zero_phase_cursor_smoothing_has_zero_midpoint_lag() {
        let dur_ms = 2_000usize;
        let move_t_us = [0u64, 1_000_000u64, 1_999_000u64];
        let move_x = [100.0f32, 900.0f32, 900.0f32];
        let move_y = [200.0f32, 200.0f32, 200.0f32];
        let cfg = CursorBakeConfig::default();

        let tracks = bake_cursor_motion(
            &move_t_us,
            &move_x,
            &move_y,
            &[],
            &[],
            &[],
            &[],
            &[],
            dur_ms,
            cfg,
        );

        // At the step instant (t = 1000ms), a symmetric zero-phase filter crosses
        // the midpoint (~500px) with near-zero lag instead of trailing ~80ms behind.
        let at_step = tracks.cursor_x[1000];
        assert!(
            (at_step - 500.0).abs() < 25.0,
            "expected near-zero phase lag at step (mid ~500), got {at_step}"
        );
        // Endpoints and plateaus settle cleanly with zero overshoot
        assert!((tracks.cursor_x[100] - 100.0).abs() < 1.0);
        assert!((tracks.cursor_x[1900] - 900.0).abs() < 1.0);
        let max_x = tracks
            .cursor_x
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(max_x <= 900.5, "unexpected overshoot: {max_x}");
    }

    #[test]
    fn loop_cursor_returns_smoothly_to_start_position() {
        let dur_ms = 2_000usize;
        let tracks = bake_cursor_motion(
            &[0u64, 500_000u64],
            &[120.0f32, 980.0f32],
            &[240.0f32, 640.0f32],
            &[],
            &[],
            &[],
            &[],
            &[],
            dur_ms,
            CursorBakeConfig {
                loop_cursor: true,
                loop_blend_ms: 450,
                ..CursorBakeConfig::default()
            },
        );
        assert!((tracks.cursor_x[dur_ms - 1] - tracks.cursor_x[0]).abs() < 1e-3);
        assert!((tracks.cursor_y[dur_ms - 1] - tracks.cursor_y[0]).abs() < 1e-3);
    }

    #[test]
    fn cursor_sway_tracks_horizontal_velocity_and_stays_zero_when_disabled() {
        let move_t = [0u64, 400_000u64, 800_000u64];
        let move_x = [100.0f32, 1200.0f32, 1200.0f32];
        let move_y = [300.0f32, 300.0f32, 300.0f32];

        let disabled = bake_cursor_motion(
            &move_t,
            &move_x,
            &move_y,
            &[],
            &[],
            &[],
            &[],
            &[],
            1_200,
            CursorBakeConfig {
                sway_strength: 0.0,
                ..CursorBakeConfig::default()
            },
        );
        assert!(disabled.cursor_sway_rad.iter().all(|&a| a == 0.0));

        let enabled = bake_cursor_motion(
            &move_t,
            &move_x,
            &move_y,
            &[],
            &[],
            &[],
            &[],
            &[],
            1_200,
            CursorBakeConfig {
                sway_strength: 0.75,
                ..CursorBakeConfig::default()
            },
        );
        let peak = enabled
            .cursor_sway_rad
            .iter()
            .copied()
            .fold(0.0_f32, |acc, v| acc.max(v.abs()));
        assert!(peak > 0.01 && peak <= 0.38, "unexpected sway peak: {peak}");
        assert!(enabled.cursor_vel_x.iter().any(|&v| v > 1.0));
    }

    #[test]
    fn click_bounce_depth_tracks_configured_strength() {
        let gentle = bake_cursor_motion(
            &[0u64],
            &[400.0],
            &[300.0],
            &[],
            &[],
            &[200_000u64],
            &[400.0],
            &[300.0],
            600,
            CursorBakeConfig {
                click_scale_dip: 0.05,
                ..CursorBakeConfig::default()
            },
        );
        let strong = bake_cursor_motion(
            &[0u64],
            &[400.0],
            &[300.0],
            &[],
            &[],
            &[200_000u64],
            &[400.0],
            &[300.0],
            600,
            CursorBakeConfig {
                click_scale_dip: 0.30,
                ..CursorBakeConfig::default()
            },
        );
        assert!(strong.cursor_scale[270] < gentle.cursor_scale[270]);
    }
}
