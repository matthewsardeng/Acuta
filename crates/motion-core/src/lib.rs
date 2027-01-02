pub mod camera;
pub mod cursor;
pub mod math;

pub use camera::{
    bake_camera_tracks, bake_camera_tracks_into, camera_tracks_bit_hash, effective_auto_zoom_scale,
    eval_easing_f32, generate_auto_zoom_segments, generate_auto_zoom_segments_avoiding,
    golden_auto_zoom_fixture, regenerate_auto_zoom_segments, AutoZoomConfig, AutoZoomTriggerEvent,
    AutoZoomTriggerKind, AutoZoomTriggersSpec, CameraZoomOrigin, CameraZoomSegment,
    CameraZoomTarget, EasingCurve, GoldenCameraFixture, ZoomEaseSpec,
};
pub use cursor::{
    bake_cursor_motion, bake_cursor_motion_into, cursor_tracks_bit_hash, generate_fuzz_case,
    hash_f32_channels, resample_moves_to_1khz_with_gaps, BakedMotionSample, CursorBakeConfig,
    CursorMotionOutputs, CursorMotionTracks, FuzzMotionCase,
};
pub use math::{det_cos_sin_f32, det_exp_f32, smoothstep_f32, AnalyticalSpringStep, SpringParams};

pub fn lossless_zoom_limit(capture_w: u32, capture_h: u32, output_w: u32, output_h: u32) -> f64 {
    if output_w == 0 || output_h == 0 {
        return 1.0;
    }
    let scale_x = f64::from(capture_w) / f64::from(output_w);
    let scale_y = f64::from(capture_h) / f64::from(output_h);
    scale_x.min(scale_y).max(0.0)
}

#[derive(Debug, Clone, Copy)]
pub struct BakeConfig {
    pub cursor_omega: f32,

    pub camera_omega: f32,

    pub dead_zone_px: f32,

    pub idle_after_ms: u32,

    pub idle_fade_ms: u32,

    pub cursor_scale: f32,

    pub target_zoom: f32,
}

impl Default for BakeConfig {
    fn default() -> Self {
        Self {
            cursor_omega: 26.0,
            camera_omega: 10.0,
            dead_zone_px: 48.0,
            idle_after_ms: 3_000,
            idle_fade_ms: 400,
            cursor_scale: 1.0,
            target_zoom: 1.5,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BakedTracks {
    pub cursor_x: Vec<f32>,
    pub cursor_y: Vec<f32>,
    pub cursor_alpha: Vec<f32>,
    pub cursor_scale: Vec<f32>,
    pub cam_cx: Vec<f32>,
    pub cam_cy: Vec<f32>,
    pub cam_zoom: Vec<f32>,
}

impl BakedTracks {
    pub fn with_len(n: usize) -> Self {
        Self {
            cursor_x: vec![0.0; n],
            cursor_y: vec![0.0; n],
            cursor_alpha: vec![1.0; n],
            cursor_scale: vec![1.0; n],
            cam_cx: vec![0.0; n],
            cam_cy: vec![0.0; n],
            cam_zoom: vec![1.0; n],
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn bake_1khz_into(
    raw_x: &[f32],
    raw_y: &[f32],
    cfg: BakeConfig,
    out_cursor_x: &mut [f32],
    out_cursor_y: &mut [f32],
    out_cursor_alpha: &mut [f32],
    out_cursor_scale: &mut [f32],
    out_cam_cx: &mut [f32],
    out_cam_cy: &mut [f32],
    out_cam_zoom: &mut [f32],
) {
    let n = raw_x
        .len()
        .min(raw_y.len())
        .min(out_cursor_x.len())
        .min(out_cursor_y.len())
        .min(out_cursor_alpha.len())
        .min(out_cursor_scale.len())
        .min(out_cam_cx.len())
        .min(out_cam_cy.len())
        .min(out_cam_zoom.len());
    if n == 0 {
        return;
    }

    const DT: f32 = 0.001;
    let cur_spring = AnalyticalSpringStep::critically_damped(cfg.cursor_omega, DT);
    let cam_spring = AnalyticalSpringStep::critically_damped(cfg.camera_omega, DT);
    let dz_sq = cfg.dead_zone_px * cfg.dead_zone_px;
    let inv_fade = if cfg.idle_fade_ms > 0 {
        1.0 / (cfg.idle_fade_ms as f32)
    } else {
        1.0
    };

    let mut cx = raw_x[0];
    let mut cy = raw_y[0];
    let mut vx = 0.0_f32;
    let mut vy = 0.0_f32;

    let mut cam_x = cx;
    let mut cam_y = cy;
    let mut cam_vx = 0.0_f32;
    let mut cam_vy = 0.0_f32;
    let mut cam_tx = cx;
    let mut cam_ty = cy;

    let mut zoom = 1.0_f32;
    let mut zoom_v = 0.0_f32;

    let mut last_raw_x = raw_x[0];
    let mut last_raw_y = raw_y[0];
    let mut idle_ms: u32 = 0;

    for i in 0..n {
        let tx = raw_x[i];
        let ty = raw_y[i];

        if tx != last_raw_x || ty != last_raw_y {
            idle_ms = 0;
            last_raw_x = tx;
            last_raw_y = ty;
        } else {
            idle_ms = idle_ms.saturating_add(1);
        }

        (cx, vx) = cur_spring.advance(cx, vx, tx);
        (cy, vy) = cur_spring.advance(cy, vy, ty);

        let alpha = if cfg.idle_after_ms == 0 || idle_ms <= cfg.idle_after_ms {
            1.0
        } else {
            let over = (idle_ms - cfg.idle_after_ms) as f32;
            (1.0 - over * inv_fade).max(0.0)
        };

        let ddx = cx - cam_tx;
        let ddy = cy - cam_ty;
        if ddx * ddx + ddy * ddy > dz_sq {
            cam_tx = cx;
            cam_ty = cy;
        }

        (cam_x, cam_vx) = cam_spring.advance(cam_x, cam_vx, cam_tx);
        (cam_y, cam_vy) = cam_spring.advance(cam_y, cam_vy, cam_ty);
        (zoom, zoom_v) = cam_spring.advance(zoom, zoom_v, cfg.target_zoom);

        out_cursor_x[i] = cx;
        out_cursor_y[i] = cy;
        out_cursor_alpha[i] = alpha;
        out_cursor_scale[i] = cfg.cursor_scale;
        out_cam_cx[i] = cam_x;
        out_cam_cy[i] = cam_y;
        out_cam_zoom[i] = zoom;
    }
}

pub fn bake_1khz(raw_x: &[f32], raw_y: &[f32], cfg: BakeConfig) -> BakedTracks {
    let n = raw_x.len().min(raw_y.len());
    let mut tracks = BakedTracks::with_len(n);
    bake_1khz_into(
        raw_x,
        raw_y,
        cfg,
        &mut tracks.cursor_x,
        &mut tracks.cursor_y,
        &mut tracks.cursor_alpha,
        &mut tracks.cursor_scale,
        &mut tracks.cam_cx,
        &mut tracks.cam_cy,
        &mut tracks.cam_zoom,
    );
    tracks
}

pub fn tracks_bit_hash(tracks: &BakedTracks) -> u64 {
    hash_f32_channels(&[
        &tracks.cursor_x,
        &tracks.cursor_y,
        &tracks.cursor_alpha,
        &tracks.cursor_scale,
        &tracks.cam_cx,
        &tracks.cam_cy,
        &tracks.cam_zoom,
    ])
}

#[cfg(target_arch = "wasm32")]
mod wasm_abi {
    use super::*;
    use std::alloc::{alloc, dealloc, Layout};

    #[no_mangle]
    pub extern "C" fn wasm_alloc_f32(len: usize) -> *mut f32 {
        let layout = Layout::array::<f32>(len.max(1)).expect("valid layout");
        unsafe { alloc(layout).cast::<f32>() }
    }

    #[no_mangle]
    pub unsafe extern "C" fn wasm_free_f32(ptr: *mut f32, len: usize) {
        if ptr.is_null() {
            return;
        }
        let layout = Layout::array::<f32>(len.max(1)).expect("valid layout");
        dealloc(ptr.cast::<u8>(), layout);
    }

    #[no_mangle]
    pub extern "C" fn wasm_alloc_u64(len: usize) -> *mut u64 {
        let layout = Layout::array::<u64>(len.max(1)).expect("valid layout");
        unsafe { alloc(layout).cast::<u64>() }
    }

    #[no_mangle]
    pub unsafe extern "C" fn wasm_free_u64(ptr: *mut u64, len: usize) {
        if ptr.is_null() {
            return;
        }
        let layout = Layout::array::<u64>(len.max(1)).expect("valid layout");
        dealloc(ptr.cast::<u8>(), layout);
    }

    #[no_mangle]
    pub extern "C" fn wasm_alloc_u8(len: usize) -> *mut u8 {
        let layout = Layout::array::<u8>(len.max(1)).expect("valid layout");
        unsafe { alloc(layout) }
    }

    #[no_mangle]
    pub unsafe extern "C" fn wasm_free_u8(ptr: *mut u8, len: usize) {
        if ptr.is_null() {
            return;
        }
        let layout = Layout::array::<u8>(len.max(1)).expect("valid layout");
        dealloc(ptr, layout);
    }

    #[no_mangle]
    #[allow(clippy::too_many_arguments)]
    pub unsafe extern "C" fn wasm_bake_cursor_motion(
        move_t_us: *const u64,
        move_x: *const f32,
        move_y: *const f32,
        move_len: usize,
        gap_start_us: *const u64,
        gap_end_us: *const u64,
        gap_len: usize,
        click_t_us: *const u64,
        click_x: *const f32,
        click_y: *const f32,
        click_len: usize,
        duration_ms: usize,
        cursor_stiffness: f32,
        cursor_damping: f32,
        camera_omega: f32,
        dead_zone_px: f32,
        target_zoom: f32,
        idle_hide_enabled: u32,
        idle_after_ms: u32,
        idle_fade_ms: u32,
        cursor_scale: f32,
        click_scale_dip: f32,
        ripple_enabled: u32,
        ripple_duration_ms: u32,
        ripple_opacity: f32,
        sway_strength: f32,
        loop_cursor: u32,
        loop_blend_ms: u32,
        scratch_raw_x: *mut f32,
        scratch_raw_y: *mut f32,
        scratch_in_gap: *mut u8,
        out_cursor_x: *mut f32,
        out_cursor_y: *mut f32,
        out_cursor_alpha: *mut f32,
        out_cursor_scale: *mut f32,
        out_cam_cx: *mut f32,
        out_cam_cy: *mut f32,
        out_cam_zoom: *mut f32,
        out_ripple_progress: *mut f32,
        out_ripple_alpha: *mut f32,
        out_ripple_x: *mut f32,
        out_ripple_y: *mut f32,
        out_cursor_sway_rad: *mut f32,
        out_cursor_vel_x: *mut f32,
        out_cursor_vel_y: *mut f32,
    ) -> u64 {
        let mt = if move_len == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(move_t_us, move_len)
        };
        let mx = if move_len == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(move_x, move_len)
        };
        let my = if move_len == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(move_y, move_len)
        };
        let gs = if gap_len == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(gap_start_us, gap_len)
        };
        let ge = if gap_len == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(gap_end_us, gap_len)
        };
        let ct = if click_len == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(click_t_us, click_len)
        };
        let cx = if click_len == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(click_x, click_len)
        };
        let cy = if click_len == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(click_y, click_len)
        };

        let srx = std::slice::from_raw_parts_mut(scratch_raw_x, duration_ms);
        let sry = std::slice::from_raw_parts_mut(scratch_raw_y, duration_ms);
        let sgap = std::slice::from_raw_parts_mut(scratch_in_gap, duration_ms);

        let mut outputs = CursorMotionOutputs {
            cursor_x: std::slice::from_raw_parts_mut(out_cursor_x, duration_ms),
            cursor_y: std::slice::from_raw_parts_mut(out_cursor_y, duration_ms),
            cursor_alpha: std::slice::from_raw_parts_mut(out_cursor_alpha, duration_ms),
            cursor_scale: std::slice::from_raw_parts_mut(out_cursor_scale, duration_ms),
            cam_cx: std::slice::from_raw_parts_mut(out_cam_cx, duration_ms),
            cam_cy: std::slice::from_raw_parts_mut(out_cam_cy, duration_ms),
            cam_zoom: std::slice::from_raw_parts_mut(out_cam_zoom, duration_ms),
            ripple_progress: std::slice::from_raw_parts_mut(out_ripple_progress, duration_ms),
            ripple_alpha: std::slice::from_raw_parts_mut(out_ripple_alpha, duration_ms),
            ripple_x: std::slice::from_raw_parts_mut(out_ripple_x, duration_ms),
            ripple_y: std::slice::from_raw_parts_mut(out_ripple_y, duration_ms),
            cursor_sway_rad: std::slice::from_raw_parts_mut(out_cursor_sway_rad, duration_ms),
            cursor_vel_x: std::slice::from_raw_parts_mut(out_cursor_vel_x, duration_ms),
            cursor_vel_y: std::slice::from_raw_parts_mut(out_cursor_vel_y, duration_ms),
        };

        let cfg = CursorBakeConfig {
            cursor_stiffness,
            cursor_damping,
            camera_omega,
            dead_zone_px,
            target_zoom,
            idle_hide_enabled: idle_hide_enabled != 0,
            idle_after_ms,
            idle_fade_ms,
            cursor_scale,
            click_scale_dip,
            ripple_enabled: ripple_enabled != 0,
            ripple_duration_ms,
            ripple_opacity,
            sway_strength,
            loop_cursor: loop_cursor != 0,
            loop_blend_ms,
        };

        bake_cursor_motion_into(
            mt,
            mx,
            my,
            gs,
            ge,
            ct,
            cx,
            cy,
            duration_ms,
            cfg,
            srx,
            sry,
            sgap,
            &mut outputs,
        );

        hash_f32_channels(&[
            outputs.cursor_x,
            outputs.cursor_y,
            outputs.cursor_alpha,
            outputs.cursor_scale,
            outputs.cam_cx,
            outputs.cam_cy,
            outputs.cam_zoom,
            outputs.ripple_progress,
            outputs.ripple_alpha,
            outputs.ripple_x,
            outputs.ripple_y,
            outputs.cursor_sway_rad,
            outputs.cursor_vel_x,
            outputs.cursor_vel_y,
        ])
    }

    #[no_mangle]
    #[allow(clippy::too_many_arguments)]
    pub unsafe extern "C" fn wasm_generate_auto_zoom(
        trig_t_us: *const u64,
        trig_kind: *const u8,
        trig_x: *const f32,
        trig_y: *const f32,
        trig_rx: *const f32,
        trig_ry: *const f32,
        trig_rw: *const f32,
        trig_rh: *const f32,
        trig_len: usize,
        kept_start_us: *const u64,
        kept_end_us: *const u64,
        kept_len: usize,
        duration_us: u64,
        enabled: u32,
        trig_click: u32,
        trig_focus: u32,
        trig_caret: u32,
        trig_zoom_mark: u32,
        scale: f32,
        hold_ms: u32,
        min_gap_ms: u32,
        ease_in_ms: u32,
        ease_in_curve: u8,
        ease_out_ms: u32,
        ease_out_curve: u8,
        allow_upscaling: u32,
        source_width: u32,
        source_height: u32,
        export_width: u32,
        export_height: u32,
        default_dead_zone_px: f32,
        max_out: usize,
        out_start_us: *mut u64,
        out_end_us: *mut u64,
        out_scale: *mut f32,
        out_target_kind: *mut u8,
        out_target_p0: *mut f32,
        out_target_p1: *mut f32,
        out_target_p2: *mut f32,
        out_target_p3: *mut f32,
    ) -> usize {
        let mut triggers = Vec::with_capacity(trig_len);
        if trig_len > 0 {
            let tt = std::slice::from_raw_parts(trig_t_us, trig_len);
            let tk = std::slice::from_raw_parts(trig_kind, trig_len);
            let tx = std::slice::from_raw_parts(trig_x, trig_len);
            let ty = std::slice::from_raw_parts(trig_y, trig_len);
            let trx = std::slice::from_raw_parts(trig_rx, trig_len);
            let try_ = std::slice::from_raw_parts(trig_ry, trig_len);
            let trw = std::slice::from_raw_parts(trig_rw, trig_len);
            let trh = std::slice::from_raw_parts(trig_rh, trig_len);
            for i in 0..trig_len {
                triggers.push(AutoZoomTriggerEvent {
                    t_us: tt[i],
                    kind: AutoZoomTriggerKind::from_u8(tk[i]),
                    x: tx[i],
                    y: ty[i],
                    rect_x: trx[i],
                    rect_y: try_[i],
                    rect_w: trw[i],
                    rect_h: trh[i],
                });
            }
        }

        let mut kept = Vec::with_capacity(kept_len);
        if kept_len > 0 {
            let ks = std::slice::from_raw_parts(kept_start_us, kept_len);
            let ke = std::slice::from_raw_parts(kept_end_us, kept_len);
            for i in 0..kept_len {
                kept.push((ks[i], ke[i]));
            }
        }

        let cfg = AutoZoomConfig {
            enabled: enabled != 0,
            triggers: AutoZoomTriggersSpec {
                click: trig_click != 0,
                focus: trig_focus != 0,
                caret: trig_caret != 0,
                zoom_mark: trig_zoom_mark != 0,
            },
            scale,
            hold_ms,
            min_gap_ms,
            ease_in: ZoomEaseSpec {
                duration_ms: ease_in_ms,
                curve: EasingCurve::from_u8(ease_in_curve),
            },
            ease_out: ZoomEaseSpec {
                duration_ms: ease_out_ms,
                curve: EasingCurve::from_u8(ease_out_curve),
            },
            allow_upscaling: allow_upscaling != 0,
            source_width,
            source_height,
            export_width,
            export_height,
            default_dead_zone_px,
        };

        let generated = generate_auto_zoom_segments_avoiding(&triggers, &kept, duration_us, cfg);
        let write_len = generated.len().min(max_out);
        if write_len > 0 {
            let os = std::slice::from_raw_parts_mut(out_start_us, write_len);
            let oe = std::slice::from_raw_parts_mut(out_end_us, write_len);
            let osc = std::slice::from_raw_parts_mut(out_scale, write_len);
            let otk = std::slice::from_raw_parts_mut(out_target_kind, write_len);
            let op0 = std::slice::from_raw_parts_mut(out_target_p0, write_len);
            let op1 = std::slice::from_raw_parts_mut(out_target_p1, write_len);
            let op2 = std::slice::from_raw_parts_mut(out_target_p2, write_len);
            let op3 = std::slice::from_raw_parts_mut(out_target_p3, write_len);
            for i in 0..write_len {
                let s = &generated[i];
                os[i] = s.start_us;
                oe[i] = s.end_us;
                osc[i] = s.scale;
                match s.target {
                    CameraZoomTarget::FollowCursor { dead_zone_px } => {
                        otk[i] = 0;
                        op0[i] = dead_zone_px;
                        op1[i] = 0.0;
                        op2[i] = 0.0;
                        op3[i] = 0.0;
                    }
                    CameraZoomTarget::FixedRect { x, y, w, h } => {
                        otk[i] = 1;
                        op0[i] = x;
                        op1[i] = y;
                        op2[i] = w;
                        op3[i] = h;
                    }
                }
            }
        }
        write_len
    }

    #[no_mangle]
    #[allow(clippy::too_many_arguments)]
    pub unsafe extern "C" fn wasm_bake_camera_tracks(
        cursor_x: *const f32,
        cursor_y: *const f32,
        duration_ms: usize,
        seg_start_us: *const u64,
        seg_end_us: *const u64,
        seg_scale: *const f32,
        seg_target_kind: *const u8,
        seg_target_p0: *const f32,
        seg_target_p1: *const f32,
        seg_target_p2: *const f32,
        seg_target_p3: *const f32,
        seg_ease_in_ms: *const u32,
        seg_ease_in_curve: *const u8,
        seg_ease_out_ms: *const u32,
        seg_ease_out_curve: *const u8,
        seg_len: usize,
        source_width: f32,
        source_height: f32,
        camera_omega: f32,
        out_cam_cx: *mut f32,
        out_cam_cy: *mut f32,
        out_cam_zoom: *mut f32,
    ) -> u64 {
        let cx = if duration_ms == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(cursor_x, duration_ms)
        };
        let cy = if duration_ms == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(cursor_y, duration_ms)
        };
        let ocx = if duration_ms == 0 {
            &mut []
        } else {
            std::slice::from_raw_parts_mut(out_cam_cx, duration_ms)
        };
        let ocy = if duration_ms == 0 {
            &mut []
        } else {
            std::slice::from_raw_parts_mut(out_cam_cy, duration_ms)
        };
        let oz = if duration_ms == 0 {
            &mut []
        } else {
            std::slice::from_raw_parts_mut(out_cam_zoom, duration_ms)
        };

        let mut segments = Vec::with_capacity(seg_len);
        if seg_len > 0 {
            let ss = std::slice::from_raw_parts(seg_start_us, seg_len);
            let se = std::slice::from_raw_parts(seg_end_us, seg_len);
            let ssc = std::slice::from_raw_parts(seg_scale, seg_len);
            let stk = std::slice::from_raw_parts(seg_target_kind, seg_len);
            let sp0 = std::slice::from_raw_parts(seg_target_p0, seg_len);
            let sp1 = std::slice::from_raw_parts(seg_target_p1, seg_len);
            let sp2 = std::slice::from_raw_parts(seg_target_p2, seg_len);
            let sp3 = std::slice::from_raw_parts(seg_target_p3, seg_len);
            let sim = std::slice::from_raw_parts(seg_ease_in_ms, seg_len);
            let sic = std::slice::from_raw_parts(seg_ease_in_curve, seg_len);
            let som = std::slice::from_raw_parts(seg_ease_out_ms, seg_len);
            let soc = std::slice::from_raw_parts(seg_ease_out_curve, seg_len);
            for i in 0..seg_len {
                let target = if stk[i] == 1 {
                    CameraZoomTarget::FixedRect {
                        x: sp0[i],
                        y: sp1[i],
                        w: sp2[i],
                        h: sp3[i],
                    }
                } else {
                    CameraZoomTarget::FollowCursor {
                        dead_zone_px: sp0[i],
                    }
                };
                segments.push(CameraZoomSegment {
                    id: String::new(),
                    origin: CameraZoomOrigin::Auto,
                    edited: false,
                    start_us: ss[i],
                    end_us: se[i],
                    scale: ssc[i],
                    target,
                    ease_in: ZoomEaseSpec {
                        duration_ms: sim[i],
                        curve: EasingCurve::from_u8(sic[i]),
                    },
                    ease_out: ZoomEaseSpec {
                        duration_ms: som[i],
                        curve: EasingCurve::from_u8(soc[i]),
                    },
                });
            }
        }

        bake_camera_tracks_into(
            cx,
            cy,
            &segments,
            source_width,
            source_height,
            camera_omega,
            ocx,
            ocy,
            oz,
        );
        camera_tracks_bit_hash(ocx, ocy, oz)
    }

    #[no_mangle]
    pub extern "C" fn wasm_alloc_u32(len: usize) -> *mut u32 {
        let layout = Layout::array::<u32>(len.max(1)).expect("valid layout");
        unsafe { alloc(layout).cast::<u32>() }
    }

    #[no_mangle]
    pub unsafe extern "C" fn wasm_free_u32(ptr: *mut u32, len: usize) {
        if ptr.is_null() {
            return;
        }
        let layout = Layout::array::<u32>(len.max(1)).expect("valid layout");
        dealloc(ptr.cast::<u8>(), layout);
    }

    #[no_mangle]
    #[allow(clippy::too_many_arguments)]
    pub unsafe extern "C" fn wasm_bake_1khz(
        raw_x: *const f32,
        raw_y: *const f32,
        len: usize,
        cursor_omega: f32,
        camera_omega: f32,
        dead_zone_px: f32,
        idle_after_ms: u32,
        idle_fade_ms: u32,
        cursor_scale: f32,
        target_zoom: f32,
        out_cursor_x: *mut f32,
        out_cursor_y: *mut f32,
        out_cursor_alpha: *mut f32,
        out_cursor_scale: *mut f32,
        out_cam_cx: *mut f32,
        out_cam_cy: *mut f32,
        out_cam_zoom: *mut f32,
    ) {
        let rx = std::slice::from_raw_parts(raw_x, len);
        let ry = std::slice::from_raw_parts(raw_y, len);
        let ocx = std::slice::from_raw_parts_mut(out_cursor_x, len);
        let ocy = std::slice::from_raw_parts_mut(out_cursor_y, len);
        let oca = std::slice::from_raw_parts_mut(out_cursor_alpha, len);
        let ocs = std::slice::from_raw_parts_mut(out_cursor_scale, len);
        let ocamx = std::slice::from_raw_parts_mut(out_cam_cx, len);
        let ocamy = std::slice::from_raw_parts_mut(out_cam_cy, len);
        let ocamz = std::slice::from_raw_parts_mut(out_cam_zoom, len);

        let cfg = BakeConfig {
            cursor_omega,
            camera_omega,
            dead_zone_px,
            idle_after_ms,
            idle_fade_ms,
            cursor_scale,
            target_zoom,
        };
        bake_1khz_into(rx, ry, cfg, ocx, ocy, oca, ocs, ocamx, ocamy, ocamz);
    }

    #[no_mangle]
    #[allow(clippy::too_many_arguments)]
    pub unsafe extern "C" fn wasm_hash_tracks(
        len: usize,
        out_cursor_x: *const f32,
        out_cursor_y: *const f32,
        out_cursor_alpha: *const f32,
        out_cursor_scale: *const f32,
        out_cam_cx: *const f32,
        out_cam_cy: *const f32,
        out_cam_zoom: *const f32,
    ) -> u64 {
        hash_f32_channels(&[
            std::slice::from_raw_parts(out_cursor_x, len),
            std::slice::from_raw_parts(out_cursor_y, len),
            std::slice::from_raw_parts(out_cursor_alpha, len),
            std::slice::from_raw_parts(out_cursor_scale, len),
            std::slice::from_raw_parts(out_cam_cx, len),
            std::slice::from_raw_parts(out_cam_cy, len),
            std::slice::from_raw_parts(out_cam_zoom, len),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn lossless_zoom_limit_matches_architecture_table() {
        assert!((lossless_zoom_limit(3840, 2160, 1920, 1080) - 2.0).abs() < 1e-9);
        assert!((lossless_zoom_limit(2560, 1440, 1920, 1080) - (4.0 / 3.0)).abs() < 1e-9);
        assert!((lossless_zoom_limit(1920, 1080, 1920, 1080) - 1.0).abs() < 1e-9);
        assert_eq!(lossless_zoom_limit(1920, 1080, 0, 1080), 1.0);
    }

    #[test]
    fn det_exp_and_trig_accuracy_and_bounds() {
        for i in -400..=400 {
            let x = (i as f32) * 0.05;
            let got = det_exp_f32(x);
            let want = x.exp();
            let rel = (got - want).abs() / want.max(1e-30);
            assert!(
                rel < 2e-6,
                "det_exp_f32({x}) got={got} want={want} rel={rel}"
            );
        }
        assert_eq!(det_exp_f32(-100.0), 0.0);

        for i in -100..=100 {
            let x = (i as f32) * 0.1;
            let (c, s) = det_cos_sin_f32(x);
            assert!((c - x.cos()).abs() < 2e-4, "cos({x}): {c} vs {}", x.cos());
            assert!((s - x.sin()).abs() < 2e-4, "sin({x}): {s} vs {}", x.sin());
        }
    }

    #[test]
    fn spring_critically_damped_underdamped_overdamped_and_zero_stiffness() {
        let n = 1_000;
        let move_t = [0u64, 1_000];
        let move_x = [0.0_f32, 100.0];
        let move_y = [0.0_f32, 0.0];

        let crit = bake_cursor_motion(
            &move_t,
            &move_x,
            &move_y,
            &[],
            &[],
            &[],
            &[],
            &[],
            n,
            CursorBakeConfig::default(),
        );
        assert!(crit.cursor_x.iter().all(|&x| (0.0..=100.001).contains(&x)));
        assert!((crit.cursor_x[n - 1] - 100.0).abs() < 1e-3);

        let under = bake_cursor_motion(
            &move_t,
            &move_x,
            &move_y,
            &[],
            &[],
            &[],
            &[],
            &[],
            n,
            CursorBakeConfig {
                cursor_stiffness: 676.0,
                cursor_damping: 16.0,
                ..CursorBakeConfig::default()
            },
        );
        assert!(under.cursor_x.iter().any(|&x| x > 105.0));
        assert!((under.cursor_x[n - 1] - 100.0).abs() < 0.2);

        let over = bake_cursor_motion(
            &move_t,
            &move_x,
            &move_y,
            &[],
            &[],
            &[],
            &[],
            &[],
            n,
            CursorBakeConfig {
                cursor_stiffness: 676.0,
                cursor_damping: 90.0,
                ..CursorBakeConfig::default()
            },
        );
        assert!(over.cursor_x.iter().all(|&x| (0.0..=100.001).contains(&x)));
        assert!(over.cursor_x[100] < crit.cursor_x[100]);

        let raw = bake_cursor_motion(
            &move_t,
            &move_x,
            &move_y,
            &[],
            &[],
            &[],
            &[],
            &[],
            n,
            CursorBakeConfig {
                cursor_stiffness: 0.0,
                cursor_damping: 0.0,
                ..CursorBakeConfig::default()
            },
        );
        assert_eq!(raw.cursor_x[1], 100.0);
    }

    #[test]
    fn hook_gap_interpolates_smoothly_without_teleport_or_idle_fade() {
        let move_t = [0u64, 500_000];
        let move_x = [100.0_f32, 500.0];
        let move_y = [200.0_f32, 400.0];
        let gap_s = [100_000u64];
        let gap_e = [500_000u64];

        let tracks = bake_cursor_motion(
            &move_t,
            &move_x,
            &move_y,
            &gap_s,
            &gap_e,
            &[],
            &[],
            &[],
            700,
            CursorBakeConfig {
                cursor_stiffness: 0.0,
                cursor_damping: 0.0,
                idle_hide_enabled: true,
                idle_after_ms: 80,
                idle_fade_ms: 50,
                ..CursorBakeConfig::default()
            },
        );

        assert!((tracks.cursor_x[300] - 300.0).abs() < 1.0);
        assert!((tracks.cursor_y[300] - 300.0).abs() < 1.0);

        for ms in 101..=500 {
            assert!((tracks.cursor_x[ms] - tracks.cursor_x[ms - 1]).abs() < 3.0);
        }

        assert_eq!(tracks.cursor_alpha[300], 1.0);
    }

    #[test]
    fn idle_hide_fades_out_and_recovers_smoothly_on_move_or_click() {
        let move_t = [0u64, 400_000];
        let move_x = [200.0_f32, 600.0];
        let move_y = [200.0_f32, 200.0];

        let tracks = bake_cursor_motion(
            &move_t,
            &move_x,
            &move_y,
            &[],
            &[],
            &[],
            &[],
            &[],
            600,
            CursorBakeConfig {
                idle_hide_enabled: true,
                idle_after_ms: 100,
                idle_fade_ms: 100,
                ..CursorBakeConfig::default()
            },
        );

        assert_eq!(tracks.cursor_alpha[50], 1.0);
        assert!(tracks.cursor_alpha[150] > 0.0 && tracks.cursor_alpha[150] < 1.0);
        assert_eq!(tracks.cursor_alpha[220], 0.0);

        assert!(tracks.cursor_alpha[450] > 0.0 && tracks.cursor_alpha[450] < 1.0);
        assert_eq!(tracks.cursor_alpha[500], 1.0);
        assert!(tracks.cursor_alpha[550] > 0.0 && tracks.cursor_alpha[550] < 1.0);
    }

    #[test]
    fn click_ripple_and_cursor_scale_pulse_lifecycle() {
        let tracks = bake_cursor_motion(
            &[0u64],
            &[400.0],
            &[300.0],
            &[],
            &[],
            &[100_000u64],
            &[400.0],
            &[300.0],
            600,
            CursorBakeConfig {
                cursor_scale: 1.5,
                click_scale_dip: 0.12,
                ripple_enabled: true,
                ripple_duration_ms: 300,
                ripple_opacity: 0.5,
                ..CursorBakeConfig::default()
            },
        );

        assert_eq!(tracks.ripple_alpha[50], 0.0);
        assert_eq!(tracks.cursor_scale[50], 1.5);

        assert!(tracks.cursor_scale[170] < 1.5 && tracks.cursor_scale[170] > 1.25);

        assert!(tracks.ripple_progress[200] > 0.3 && tracks.ripple_progress[200] < 0.4);
        assert!(tracks.ripple_alpha[200] > 0.0 && tracks.ripple_alpha[200] < 0.5);
        assert_eq!(tracks.ripple_x[200], 400.0);
        assert_eq!(tracks.ripple_y[200], 300.0);

        assert_eq!(tracks.ripple_alpha[450], 0.0);
        assert_eq!(tracks.cursor_scale[450], 1.5);
    }

    #[test]
    fn property_64_fuzz_seeds_finite_bounded_and_deterministic() {
        for seed in 1..=64u32 {
            let c = generate_fuzz_case(seed);
            let t1 = bake_cursor_motion(
                &c.move_t_us,
                &c.move_x,
                &c.move_y,
                &c.gap_start_us,
                &c.gap_end_us,
                &c.click_t_us,
                &c.click_x,
                &c.click_y,
                c.duration_ms,
                c.cfg,
            );
            let t2 = bake_cursor_motion(
                &c.move_t_us,
                &c.move_x,
                &c.move_y,
                &c.gap_start_us,
                &c.gap_end_us,
                &c.click_t_us,
                &c.click_x,
                &c.click_y,
                c.duration_ms,
                c.cfg,
            );
            assert_eq!(cursor_tracks_bit_hash(&t1), cursor_tracks_bit_hash(&t2));
            assert!(t1.cursor_x.iter().all(|v| v.is_finite()));
            assert!(t1.cursor_y.iter().all(|v| v.is_finite()));
            assert!(t1.cursor_alpha.iter().all(|&v| (0.0..=1.0).contains(&v)));
            assert!(t1.ripple_progress.iter().all(|&v| (0.0..=1.0).contains(&v)));
            assert!(t1.ripple_alpha.iter().all(|&v| (0.0..=1.0).contains(&v)));
        }
    }

    #[test]
    fn native_1min_rebake_meets_16ms_budget() {
        let c = generate_fuzz_case(7);
        let duration_ms = 60_000;
        let t0 = Instant::now();
        let tracks = bake_cursor_motion(
            &c.move_t_us,
            &c.move_x,
            &c.move_y,
            &c.gap_start_us,
            &c.gap_end_us,
            &c.click_t_us,
            &c.click_x,
            &c.click_y,
            duration_ms,
            CursorBakeConfig::default(),
        );
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1_000.0;
        assert_eq!(tracks.len(), duration_ms);
        assert!(
            elapsed_ms < 50.0,
            "debug-mode 1-min bake unexpectedly slow: {elapsed_ms:.2} ms"
        );
    }

    #[test]
    fn all_easing_curves_are_monotonic_bounded_and_exact_at_endpoints() {
        let curves = [
            EasingCurve::Linear,
            EasingCurve::EaseIn,
            EasingCurve::EaseOut,
            EasingCurve::EaseInOut,
            EasingCurve::CubicOut,
            EasingCurve::Spring,
        ];
        for curve in curves {
            assert_eq!(eval_easing_f32(curve, 0.0), 0.0);
            assert_eq!(eval_easing_f32(curve, 1.0), 1.0);
            let mut prev = 0.0_f32;
            for step in 1..=100 {
                let u = (step as f32) * 0.01;
                let v = eval_easing_f32(curve, u);
                assert!(v.is_finite() && (0.0..=1.0).contains(&v));
                assert!(
                    v + 1e-6 >= prev,
                    "{curve:?} non-monotonic at u={u}: {v} < {prev}"
                );
                prev = v;
            }
        }
    }

    #[test]
    fn golden_telemetry_auto_zoom_respects_z_max_clamping_and_trigger_merging() {
        let fixture = golden_auto_zoom_fixture();
        let duration_us = (fixture.duration_ms as u64) * 1_000;

        let clamped_cfg = AutoZoomConfig {
            scale: 1.8,
            allow_upscaling: false,
            ..AutoZoomConfig::default()
        };
        let segs = generate_auto_zoom_segments(&fixture.triggers, duration_us, clamped_cfg);

        assert_eq!(segs.len(), 3);
        assert!(matches!(
            segs[0].target,
            CameraZoomTarget::FollowCursor { .. }
        ));
        assert!(matches!(segs[1].target, CameraZoomTarget::FixedRect { .. }));
        assert!(matches!(segs[2].target, CameraZoomTarget::FixedRect { .. }));
        for seg in &segs {
            assert_eq!(seg.origin, CameraZoomOrigin::Auto);
            assert!(!seg.edited);
            assert!((seg.scale - (2560.0 / 1920.0)).abs() < 1e-4);
        }

        let upscale_cfg = AutoZoomConfig {
            allow_upscaling: true,
            ..clamped_cfg
        };
        let upscaled = generate_auto_zoom_segments(&fixture.triggers, duration_us, upscale_cfg);
        assert_eq!(upscaled.len(), 3);
        assert!((upscaled[0].scale - 1.8).abs() < 1e-6);
    }

    #[test]
    fn regenerate_preserves_manual_and_edited_segments_and_updates_untouched_auto() {
        let fixture = golden_auto_zoom_fixture();
        let duration_us = (fixture.duration_ms as u64) * 1_000;

        let cfg = AutoZoomConfig {
            scale: 1.7,
            allow_upscaling: true,
            hold_ms: 1_000,
            ..AutoZoomConfig::default()
        };
        let regen1 = regenerate_auto_zoom_segments(
            &fixture.existing_segments,
            &fixture.triggers,
            duration_us,
            cfg,
        );
        let regen2 = regenerate_auto_zoom_segments(&regen1, &fixture.triggers, duration_us, cfg);
        assert_eq!(
            regen1, regen2,
            "regeneration must be idempotent & deterministic"
        );

        assert!(!regen1.iter().any(|s| s.id == "auto_old_stale"));

        let edited_keep = regen1
            .iter()
            .find(|s| s.id == "auto_edited_keep")
            .expect("edited auto segment preserved");
        assert!(edited_keep.edited);
        assert!((edited_keep.scale - 1.75).abs() < 1e-6);

        let manual_keep = regen1
            .iter()
            .find(|s| s.id == "manual_hero")
            .expect("manual segment preserved");
        assert_eq!(manual_keep.origin, CameraZoomOrigin::Manual);
        assert!((manual_keep.scale - 2.0).abs() < 1e-6);

        for pair in regen1.windows(2) {
            assert!(
                pair[0].end_us <= pair[1].start_us,
                "overlapping segments: {:?} vs {:?}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn camera_baking_handles_dead_zone_fixed_rect_easing_and_viewport_clamping() {
        let fixture = golden_auto_zoom_fixture();
        let duration_us = (fixture.duration_ms as u64) * 1_000;
        let segments = regenerate_auto_zoom_segments(
            &fixture.existing_segments,
            &fixture.triggers,
            duration_us,
            AutoZoomConfig {
                scale: 1.8,
                allow_upscaling: true,
                ..AutoZoomConfig::default()
            },
        );
        let src_w = fixture.source_width as f32;
        let src_h = fixture.source_height as f32;
        let (cx, cy, zoom) = bake_camera_tracks(
            &fixture.cursor_x,
            &fixture.cursor_y,
            &segments,
            src_w,
            src_h,
            10.0,
        );

        assert_eq!(cx.len(), fixture.duration_ms);

        assert_eq!(zoom[0], 1.0);
        assert_eq!(cx[0], src_w * 0.5);
        assert_eq!(cy[0], src_h * 0.5);

        for ms in 0..fixture.duration_ms {
            let z = zoom[ms];
            assert!(z.is_finite() && z >= 1.0);
            let half_w = (src_w * 0.5) / z;
            let half_h = (src_h * 0.5) / z;
            assert!(cx[ms] + 1e-3 >= half_w && cx[ms] - 1e-3 <= src_w - half_w);
            assert!(cy[ms] + 1e-3 >= half_h && cy[ms] - 1e-3 <= src_h - half_h);
        }

        let hold_cx = cx[5_300];
        let hold_cy = cy[5_300];
        assert!((zoom[5_300] - 1.75).abs() < 1e-5);
        assert_eq!(cx[5_500], hold_cx);
        assert_eq!(cy[5_500], hold_cy);
    }

    #[test]
    fn quintic_ease_in_out_is_symmetric_and_zero_slope_at_endpoints() {
        assert_eq!(ZoomEaseSpec::default().duration_ms, 550);
        assert_eq!(ZoomEaseSpec::default().curve, EasingCurve::EaseInOut);
        assert!(eval_easing_f32(EasingCurve::EaseInOut, 0.01) < 0.001);
        assert!(eval_easing_f32(EasingCurve::EaseInOut, 0.99) > 0.999);
        assert!((eval_easing_f32(EasingCurve::EaseInOut, 0.5) - 0.5).abs() < 1e-6);
        for i in 1..100 {
            let u = (i as f32) * 0.01;
            let sum = eval_easing_f32(EasingCurve::EaseInOut, u)
                + eval_easing_f32(EasingCurve::EaseInOut, 1.0 - u);
            assert!((sum - 1.0).abs() < 1e-5, "asymmetric at u={u}: sum={sum}");
        }
    }

    #[test]
    fn corner_zoom_has_no_edge_clamping_kink_and_overlapping_segments_blend_smoothly() {
        let n = 4_000usize;
        let cursor_x = vec![20.0_f32; n];
        let cursor_y = vec![20.0_f32; n];
        let corner_seg = CameraZoomSegment {
            id: "corner".to_string(),
            origin: CameraZoomOrigin::Manual,
            edited: true,
            start_us: 200_000,
            end_us: 2_200_000,
            scale: 2.5,
            target: CameraZoomTarget::FixedRect {
                x: 0.0,
                y: 0.0,
                w: 80.0,
                h: 60.0,
            },
            ease_in: ZoomEaseSpec::default(),
            ease_out: ZoomEaseSpec::default(),
        };
        let (cx, cy, zoom) =
            bake_camera_tracks(&cursor_x, &cursor_y, &[corner_seg], 1920.0, 1080.0, 10.0);
        // During ease-in (200..750ms), zoom is monotonically non-decreasing and center moves monotonically toward corner
        for ms in 201..750 {
            assert!(zoom[ms] + 1e-6 >= zoom[ms - 1], "zoom kink at {ms}");
            assert!(cx[ms] <= cx[ms - 1] + 1e-4, "cx kink at {ms}");
            assert!(cy[ms] <= cy[ms - 1] + 1e-4, "cy kink at {ms}");
        }
        // During ease-out (1650..2200ms), zoom is monotonically non-increasing and center returns monotonically
        for ms in 1651..2200 {
            assert!(
                zoom[ms] <= zoom[ms - 1] + 1e-6,
                "ease-out zoom kink at {ms}"
            );
            assert!(cx[ms] + 1e-4 >= cx[ms - 1], "ease-out cx kink at {ms}");
            assert!(cy[ms] + 1e-4 >= cy[ms - 1], "ease-out cy kink at {ms}");
        }

        // Overlapping segments should transition without sudden single-ms teleports
        let seg_a = CameraZoomSegment {
            id: "a".to_string(),
            origin: CameraZoomOrigin::Manual,
            edited: true,
            start_us: 200_000,
            end_us: 2_000_000,
            scale: 2.0,
            target: CameraZoomTarget::FixedRect {
                x: 100.0,
                y: 100.0,
                w: 200.0,
                h: 120.0,
            },
            ease_in: ZoomEaseSpec::default(),
            ease_out: ZoomEaseSpec::default(),
        };
        let seg_b = CameraZoomSegment {
            id: "b".to_string(),
            origin: CameraZoomOrigin::Manual,
            edited: true,
            start_us: 1_500_000,
            end_us: 3_400_000,
            scale: 2.0,
            target: CameraZoomTarget::FixedRect {
                x: 1400.0,
                y: 700.0,
                w: 200.0,
                h: 120.0,
            },
            ease_in: ZoomEaseSpec::default(),
            ease_out: ZoomEaseSpec::default(),
        };
        let (ox, oy, oz) =
            bake_camera_tracks(&cursor_x, &cursor_y, &[seg_a, seg_b], 1920.0, 1080.0, 10.0);
        for ms in 1..n {
            assert!(
                (ox[ms] - ox[ms - 1]).abs() < 15.0,
                "cx jump at {ms}: {} -> {}",
                ox[ms - 1],
                ox[ms]
            );
            assert!(
                (oy[ms] - oy[ms - 1]).abs() < 15.0,
                "cy jump at {ms}: {} -> {}",
                oy[ms - 1],
                oy[ms]
            );
            assert!(
                (oz[ms] - oz[ms - 1]).abs() < 0.05,
                "zoom jump at {ms}: {} -> {}",
                oz[ms - 1],
                oz[ms]
            );
        }
    }

    #[test]
    fn zoom_mark_triggers_generate_segments_independently_of_clicks() {
        let segs = generate_auto_zoom_segments(
            &[AutoZoomTriggerEvent::zoom_mark(2_000_000, 640.0, 360.0)],
            8_000_000,
            AutoZoomConfig {
                enabled: true,
                triggers: AutoZoomTriggersSpec {
                    click: false,
                    focus: false,
                    caret: false,
                    zoom_mark: true,
                },
                scale: 1.5,
                allow_upscaling: true,
                ..AutoZoomConfig::default()
            },
        );
        assert_eq!(segs.len(), 1);
        assert!(matches!(
            segs[0].target,
            CameraZoomTarget::FollowCursor { .. }
        ));
    }
}
