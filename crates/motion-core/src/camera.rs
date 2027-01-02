use crate::cursor::hash_f32_channels;
use crate::lossless_zoom_limit;
use crate::math::{det_exp_f32, AnalyticalSpringStep};

pub const MIN_AUTO_SEGMENT_US: u64 = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum EasingCurve {
    Linear = 0,
    EaseIn = 1,
    EaseOut = 2,
    #[default]
    EaseInOut = 3,
    CubicOut = 4,
    Spring = 5,
}

impl EasingCurve {
    pub fn from_u8(code: u8) -> Self {
        match code {
            0 => Self::Linear,
            1 => Self::EaseIn,
            2 => Self::EaseOut,
            3 => Self::EaseInOut,
            4 => Self::CubicOut,
            5 => Self::Spring,
            _ => Self::EaseInOut,
        }
    }

    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

#[inline]
pub fn eval_easing_f32(curve: EasingCurve, t: f32) -> f32 {
    let u = t.clamp(0.0, 1.0);
    if u <= 0.0 {
        return 0.0;
    }
    if u >= 1.0 {
        return 1.0;
    }
    match curve {
        EasingCurve::Linear => u,
        EasingCurve::EaseIn => u * u * u,
        EasingCurve::EaseOut | EasingCurve::CubicOut => {
            let inv = 1.0 - u;
            1.0 - inv * inv * inv
        }
        EasingCurve::EaseInOut => u * u * u * (u * (u * 6.0 - 15.0) + 10.0),
        EasingCurve::Spring => {
            const K: f32 = 6.0;
            let e_end = det_exp_f32(-K);
            let denom = 1.0 - (1.0 + K) * e_end;
            let num = 1.0 - (1.0 + K * u) * det_exp_f32(-K * u);
            (num / denom).clamp(0.0, 1.0)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoomEaseSpec {
    pub duration_ms: u32,
    pub curve: EasingCurve,
}

impl Default for ZoomEaseSpec {
    fn default() -> Self {
        Self {
            duration_ms: 550,
            curve: EasingCurve::EaseInOut,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoZoomTriggersSpec {
    pub click: bool,
    pub focus: bool,
    pub caret: bool,
    pub zoom_mark: bool,
}

impl Default for AutoZoomTriggersSpec {
    fn default() -> Self {
        Self {
            click: true,
            focus: true,
            caret: true,
            zoom_mark: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoZoomConfig {
    pub enabled: bool,
    pub triggers: AutoZoomTriggersSpec,
    pub scale: f32,
    pub hold_ms: u32,
    pub min_gap_ms: u32,
    pub ease_in: ZoomEaseSpec,
    pub ease_out: ZoomEaseSpec,

    pub allow_upscaling: bool,
    pub source_width: u32,
    pub source_height: u32,
    pub export_width: u32,
    pub export_height: u32,
    pub default_dead_zone_px: f32,
}

impl Default for AutoZoomConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            triggers: AutoZoomTriggersSpec::default(),
            scale: 1.5,
            hold_ms: 1_200,
            min_gap_ms: 600,
            ease_in: ZoomEaseSpec::default(),
            ease_out: ZoomEaseSpec::default(),
            allow_upscaling: false,
            source_width: 2_560,
            source_height: 1_440,
            export_width: 1_920,
            export_height: 1_080,
            default_dead_zone_px: 48.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum AutoZoomTriggerKind {
    Click = 0,
    Focus = 1,
    Caret = 2,
    ZoomMark = 3,
}

impl AutoZoomTriggerKind {
    pub fn from_u8(code: u8) -> Self {
        match code {
            0 => Self::Click,
            1 => Self::Focus,
            2 => Self::Caret,
            _ => Self::ZoomMark,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoZoomTriggerEvent {
    pub t_us: u64,
    pub kind: AutoZoomTriggerKind,
    pub x: f32,
    pub y: f32,
    pub rect_x: f32,
    pub rect_y: f32,
    pub rect_w: f32,
    pub rect_h: f32,
}

impl AutoZoomTriggerEvent {
    pub fn click(t_us: u64, x: f32, y: f32) -> Self {
        Self {
            t_us,
            kind: AutoZoomTriggerKind::Click,
            x,
            y,
            rect_x: 0.0,
            rect_y: 0.0,
            rect_w: 0.0,
            rect_h: 0.0,
        }
    }

    pub fn zoom_mark(t_us: u64, x: f32, y: f32) -> Self {
        Self {
            t_us,
            kind: AutoZoomTriggerKind::ZoomMark,
            x,
            y,
            rect_x: 0.0,
            rect_y: 0.0,
            rect_w: 0.0,
            rect_h: 0.0,
        }
    }

    pub fn focus_rect(t_us: u64, x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            t_us,
            kind: AutoZoomTriggerKind::Focus,
            x: x + w * 0.5,
            y: y + h * 0.5,
            rect_x: x,
            rect_y: y,
            rect_w: w,
            rect_h: h,
        }
    }

    pub fn caret_rect(t_us: u64, x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            t_us,
            kind: AutoZoomTriggerKind::Caret,
            x: x + w * 0.5,
            y: y + h * 0.5,
            rect_x: x,
            rect_y: y,
            rect_w: w,
            rect_h: h,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CameraZoomOrigin {
    Auto = 0,
    Manual = 1,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CameraZoomTarget {
    FollowCursor { dead_zone_px: f32 },
    FixedRect { x: f32, y: f32, w: f32, h: f32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct CameraZoomSegment {
    pub id: String,
    pub origin: CameraZoomOrigin,
    pub edited: bool,
    pub start_us: u64,
    pub end_us: u64,
    pub scale: f32,
    pub target: CameraZoomTarget,
    pub ease_in: ZoomEaseSpec,
    pub ease_out: ZoomEaseSpec,
}

impl CameraZoomSegment {
    #[inline]
    pub fn is_replaceable_auto(&self) -> bool {
        self.origin == CameraZoomOrigin::Auto && !self.edited
    }
}

#[inline]
pub fn effective_auto_zoom_scale(cfg: AutoZoomConfig) -> f32 {
    let raw = cfg.scale.clamp(1.0, 4.0);
    if cfg.allow_upscaling {
        raw
    } else {
        let z_max = lossless_zoom_limit(
            cfg.source_width,
            cfg.source_height,
            cfg.export_width,
            cfg.export_height,
        ) as f32;
        raw.min(z_max.max(1.0))
    }
}

#[derive(Debug, Clone, Copy)]
struct TriggerCluster {
    start_us: u64,
    end_us: u64,
    has_click: bool,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
    last_rect: Option<(f32, f32, f32, f32)>,
}

pub fn generate_auto_zoom_segments(
    triggers: &[AutoZoomTriggerEvent],
    duration_us: u64,
    cfg: AutoZoomConfig,
) -> Vec<CameraZoomSegment> {
    if !cfg.enabled || duration_us == 0 {
        return Vec::new();
    }
    let scale = effective_auto_zoom_scale(cfg);
    if scale <= 1.0001 {
        return Vec::new();
    }

    let mut filtered: Vec<AutoZoomTriggerEvent> = triggers
        .iter()
        .copied()
        .filter(|ev| {
            ev.t_us <= duration_us
                && match ev.kind {
                    AutoZoomTriggerKind::Click => cfg.triggers.click,
                    AutoZoomTriggerKind::Focus => cfg.triggers.focus,
                    AutoZoomTriggerKind::Caret => cfg.triggers.caret,
                    AutoZoomTriggerKind::ZoomMark => cfg.triggers.zoom_mark,
                }
        })
        .collect();

    if filtered.is_empty() {
        return Vec::new();
    }

    filtered.sort_by_key(|ev| (ev.t_us, ev.kind));

    let ease_in_us = u64::from(cfg.ease_in.duration_ms) * 1_000;
    let ease_out_us = u64::from(cfg.ease_out.duration_ms) * 1_000;
    let hold_us = u64::from(cfg.hold_ms.max(100)) * 1_000;
    let min_gap_us = u64::from(cfg.min_gap_ms) * 1_000;
    let dead_zone = cfg.default_dead_zone_px.max(0.0);

    let mut clusters: Vec<TriggerCluster> = Vec::new();

    for ev in filtered {
        let win_start = ev.t_us.saturating_sub(ease_in_us / 2);
        let win_end = ev
            .t_us
            .saturating_add(hold_us)
            .saturating_add(ease_out_us)
            .min(duration_us);
        if win_end <= win_start {
            continue;
        }
        let rect_opt = if ev.rect_w > 0.0 && ev.rect_h > 0.0 {
            Some((ev.rect_x, ev.rect_y, ev.rect_w, ev.rect_h))
        } else {
            None
        };

        if let Some(last) = clusters.last_mut() {
            if win_start <= last.end_us.saturating_add(min_gap_us) {
                last.end_us = last.end_us.max(win_end);
                last.has_click |= matches!(
                    ev.kind,
                    AutoZoomTriggerKind::Click | AutoZoomTriggerKind::ZoomMark
                );
                last.min_x = last.min_x.min(ev.x);
                last.max_x = last.max_x.max(ev.x);
                last.min_y = last.min_y.min(ev.y);
                last.max_y = last.max_y.max(ev.y);
                if rect_opt.is_some() {
                    last.last_rect = rect_opt;
                }
                continue;
            }
        }

        clusters.push(TriggerCluster {
            start_us: win_start,
            end_us: win_end,
            has_click: matches!(
                ev.kind,
                AutoZoomTriggerKind::Click | AutoZoomTriggerKind::ZoomMark
            ),
            min_x: ev.x,
            max_x: ev.x,
            min_y: ev.y,
            max_y: ev.y,
            last_rect: rect_opt,
        });
    }

    clusters
        .into_iter()
        .map(|c| {
            let dx = c.max_x - c.min_x;
            let dy = c.max_y - c.min_y;
            let spread_sq = dx * dx + dy * dy;
            let target = if !c.has_click && spread_sq <= dead_zone * dead_zone {
                if let Some((rx, ry, rw, rh)) = c.last_rect {
                    CameraZoomTarget::FixedRect {
                        x: rx,
                        y: ry,
                        w: rw,
                        h: rh,
                    }
                } else {
                    CameraZoomTarget::FollowCursor {
                        dead_zone_px: dead_zone,
                    }
                }
            } else {
                CameraZoomTarget::FollowCursor {
                    dead_zone_px: dead_zone,
                }
            };

            CameraZoomSegment {
                id: format!("auto_{}_{}", c.start_us, c.end_us),
                origin: CameraZoomOrigin::Auto,
                edited: false,
                start_us: c.start_us,
                end_us: c.end_us,
                scale,
                target,
                ease_in: cfg.ease_in,
                ease_out: cfg.ease_out,
            }
        })
        .collect()
}

pub fn generate_auto_zoom_segments_avoiding(
    triggers: &[AutoZoomTriggerEvent],
    kept_intervals: &[(u64, u64)],
    duration_us: u64,
    cfg: AutoZoomConfig,
) -> Vec<CameraZoomSegment> {
    let raw = generate_auto_zoom_segments(triggers, duration_us, cfg);
    if kept_intervals.is_empty() || raw.is_empty() {
        return raw;
    }

    let mut kept_sorted: Vec<(u64, u64)> = kept_intervals
        .iter()
        .copied()
        .filter(|(s, e)| e > s)
        .collect();
    kept_sorted.sort_unstable();

    let mut out = Vec::with_capacity(raw.len());
    for seg in raw {
        let mut pieces: Vec<(u64, u64)> = vec![(seg.start_us, seg.end_us)];
        for &(ks, ke) in &kept_sorted {
            let mut next_pieces = Vec::with_capacity(pieces.len());
            for (ps, pe) in pieces {
                if pe <= ks || ps >= ke {
                    next_pieces.push((ps, pe));
                } else {
                    if ps < ks {
                        next_pieces.push((ps, ks));
                    }
                    if pe > ke {
                        next_pieces.push((ke, pe));
                    }
                }
            }
            pieces = next_pieces;
            if pieces.is_empty() {
                break;
            }
        }

        for (ps, pe) in pieces {
            if pe.saturating_sub(ps) >= MIN_AUTO_SEGMENT_US {
                out.push(CameraZoomSegment {
                    id: format!("auto_{ps}_{pe}"),
                    origin: CameraZoomOrigin::Auto,
                    edited: false,
                    start_us: ps,
                    end_us: pe,
                    scale: seg.scale,
                    target: seg.target,
                    ease_in: seg.ease_in,
                    ease_out: seg.ease_out,
                });
            }
        }
    }

    out.sort_by(|a, b| {
        a.start_us
            .cmp(&b.start_us)
            .then_with(|| a.end_us.cmp(&b.end_us))
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

pub fn regenerate_auto_zoom_segments(
    existing: &[CameraZoomSegment],
    triggers: &[AutoZoomTriggerEvent],
    duration_us: u64,
    cfg: AutoZoomConfig,
) -> Vec<CameraZoomSegment> {
    let mut preserved: Vec<CameraZoomSegment> = existing
        .iter()
        .filter(|s| !s.is_replaceable_auto())
        .cloned()
        .collect();
    let kept_intervals: Vec<(u64, u64)> =
        preserved.iter().map(|s| (s.start_us, s.end_us)).collect();

    let generated =
        generate_auto_zoom_segments_avoiding(triggers, &kept_intervals, duration_us, cfg);
    preserved.extend(generated);
    preserved.sort_by(|a, b| {
        a.start_us
            .cmp(&b.start_us)
            .then_with(|| a.end_us.cmp(&b.end_us))
            .then_with(|| a.id.cmp(&b.id))
    });
    preserved
}

#[inline]
fn clamp_center_to_bounds(cx: f32, cy: f32, zoom: f32, src_w: f32, src_h: f32) -> (f32, f32) {
    let z = zoom.max(1.0);
    let half_w = (src_w * 0.5) / z;
    let half_h = (src_h * 0.5) / z;
    let min_x = half_w;
    let max_x = (src_w - half_w).max(min_x);
    let min_y = half_h;
    let max_y = (src_h - half_h).max(min_y);
    (cx.clamp(min_x, max_x), cy.clamp(min_y, max_y))
}

#[allow(clippy::too_many_arguments)]
pub fn bake_camera_tracks_into(
    cursor_x: &[f32],
    cursor_y: &[f32],
    segments: &[CameraZoomSegment],
    source_width: f32,
    source_height: f32,
    camera_omega: f32,
    out_cam_cx: &mut [f32],
    out_cam_cy: &mut [f32],
    out_cam_zoom: &mut [f32],
) {
    let n = cursor_x
        .len()
        .min(cursor_y.len())
        .min(out_cam_cx.len())
        .min(out_cam_cy.len())
        .min(out_cam_zoom.len());
    if n == 0 {
        return;
    }

    let src_w = source_width.max(1.0);
    let src_h = source_height.max(1.0);
    let full_cx = src_w * 0.5;
    let full_cy = src_h * 0.5;

    if segments.is_empty() {
        for ms in 0..n {
            out_cam_cx[ms] = full_cx;
            out_cam_cy[ms] = full_cy;
            out_cam_zoom[ms] = 1.0;
        }
        return;
    }

    const DT: f32 = 0.001;
    let cam_spring = AnalyticalSpringStep::critically_damped(camera_omega.max(0.0), DT);

    let mut sorted_idx: Vec<usize> = (0..segments.len())
        .filter(|&i| segments[i].end_us > segments[i].start_us)
        .collect();
    sorted_idx.sort_by_key(|&i| (segments[i].start_us, segments[i].end_us));

    let mut seg_cursor = 0usize;
    let mut prev_had_follow = false;

    let mut follow_tx = full_cx;
    let mut follow_ty = full_cy;
    let mut follow_x = full_cx;
    let mut follow_y = full_cy;
    let mut follow_vx = 0.0_f32;
    let mut follow_vy = 0.0_f32;

    for ms in 0..n {
        let t_us = (ms as u64) * 1_000;

        while seg_cursor < sorted_idx.len() && segments[sorted_idx[seg_cursor]].end_us <= t_us {
            seg_cursor += 1;
        }

        let mut active_count = 0usize;
        let mut follow_dz: Option<f32> = None;
        let mut scan = seg_cursor;
        while scan < sorted_idx.len() {
            let s = &segments[sorted_idx[scan]];
            if s.start_us > t_us {
                break;
            }
            if t_us < s.end_us {
                active_count += 1;
                if let CameraZoomTarget::FollowCursor { dead_zone_px } = s.target {
                    follow_dz = Some(dead_zone_px);
                }
            }
            scan += 1;
        }

        if active_count == 0 {
            prev_had_follow = false;
            out_cam_cx[ms] = full_cx;
            out_cam_cy[ms] = full_cy;
            out_cam_zoom[ms] = 1.0;
            continue;
        }

        if let Some(dead_zone_px) = follow_dz {
            let cx = cursor_x[ms];
            let cy = cursor_y[ms];
            if !prev_had_follow {
                prev_had_follow = true;
                follow_tx = cx;
                follow_ty = cy;
                follow_x = cx;
                follow_y = cy;
                follow_vx = 0.0;
                follow_vy = 0.0;
            } else {
                let dz = dead_zone_px.max(0.0);
                let dx = cx - follow_tx;
                let dy = cy - follow_ty;
                let dist_sq = dx * dx + dy * dy;
                if dist_sq > dz * dz {
                    if dz <= 0.0 {
                        follow_tx = cx;
                        follow_ty = cy;
                    } else {
                        let dist = dist_sq.sqrt();
                        let shift = (dist - dz) / dist;
                        follow_tx += dx * shift;
                        follow_ty += dy * shift;
                    }
                }
                (follow_x, follow_vx) = cam_spring.advance(follow_x, follow_vx, follow_tx);
                (follow_y, follow_vy) = cam_spring.advance(follow_y, follow_vy, follow_ty);
            }
        } else {
            prev_had_follow = false;
        }

        let mut sum_w = 0.0_f32;
        let mut acc_x = 0.0_f32;
        let mut acc_y = 0.0_f32;
        let mut acc_w = 0.0_f32;
        let mut acc_h = 0.0_f32;
        let mut single_rect = (0.0_f32, 0.0_f32, src_w, src_h);

        let mut scan_eval = seg_cursor;
        while scan_eval < sorted_idx.len() {
            let seg = &segments[sorted_idx[scan_eval]];
            if seg.start_us > t_us {
                break;
            }
            scan_eval += 1;
            if t_us >= seg.end_us {
                continue;
            }

            let seg_dur_us = seg.end_us - seg.start_us;
            let raw_in_us = u64::from(seg.ease_in.duration_ms) * 1_000;
            let raw_out_us = u64::from(seg.ease_out.duration_ms) * 1_000;
            let sum_ease = raw_in_us.saturating_add(raw_out_us);
            let (eff_in_us, eff_out_us) = if sum_ease > seg_dur_us && sum_ease > 0 {
                let scaled_in = (raw_in_us.saturating_mul(seg_dur_us)) / sum_ease;
                (scaled_in, seg_dur_us.saturating_sub(scaled_in))
            } else {
                (raw_in_us, raw_out_us)
            };

            let elapsed_us = t_us - seg.start_us;
            let rem_us = seg.end_us - t_us;
            let env = if eff_in_us > 0 && elapsed_us < eff_in_us {
                let u = (elapsed_us as f32) / (eff_in_us as f32);
                eval_easing_f32(seg.ease_in.curve, u)
            } else if eff_out_us > 0 && rem_us < eff_out_us {
                let u_out = 1.0 - (rem_us as f32) / (eff_out_us as f32);
                1.0 - eval_easing_f32(seg.ease_out.curve, u_out)
            } else {
                1.0
            };

            let seg_scale = seg.scale.max(1.0);
            let tw = src_w / seg_scale;
            let th = src_h / seg_scale;

            let (focus_x, focus_y) = match seg.target {
                CameraZoomTarget::FollowCursor { .. } => (follow_x, follow_y),
                CameraZoomTarget::FixedRect { x, y, w, h } => (x + w * 0.5, y + h * 0.5),
            };

            let (target_cx, target_cy) =
                clamp_center_to_bounds(focus_x, focus_y, seg_scale, src_w, src_h);
            let tx0 = target_cx - tw * 0.5;
            let ty0 = target_cy - th * 0.5;

            let crop_x = tx0 * env;
            let crop_y = ty0 * env;
            let crop_w = src_w + (tw - src_w) * env;
            let crop_h = src_h + (th - src_h) * env;

            if active_count == 1 {
                single_rect = (crop_x, crop_y, crop_w, crop_h);
                break;
            }
            let w = env * env + 1e-6;
            sum_w += w;
            acc_x += crop_x * w;
            acc_y += crop_y * w;
            acc_w += crop_w * w;
            acc_h += crop_h * w;
        }

        let (final_x, final_y, final_w, final_h) = if active_count == 1 {
            single_rect
        } else {
            let inv = 1.0 / sum_w.max(1e-6);
            (acc_x * inv, acc_y * inv, acc_w * inv, acc_h * inv)
        };

        let zoom = (src_w / final_w.max(1.0)).max(1.0);
        let blended_cx = final_x + final_w * 0.5;
        let blended_cy = final_y + final_h * 0.5;
        let (clamped_cx, clamped_cy) =
            clamp_center_to_bounds(blended_cx, blended_cy, zoom, src_w, src_h);

        out_cam_cx[ms] = clamped_cx;
        out_cam_cy[ms] = clamped_cy;
        out_cam_zoom[ms] = zoom;
    }
}

pub fn bake_camera_tracks(
    cursor_x: &[f32],
    cursor_y: &[f32],
    segments: &[CameraZoomSegment],
    source_width: f32,
    source_height: f32,
    camera_omega: f32,
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let n = cursor_x.len().min(cursor_y.len());
    let mut cx = vec![0.0_f32; n];
    let mut cy = vec![0.0_f32; n];
    let mut zoom = vec![1.0_f32; n];
    bake_camera_tracks_into(
        cursor_x,
        cursor_y,
        segments,
        source_width,
        source_height,
        camera_omega,
        &mut cx,
        &mut cy,
        &mut zoom,
    );
    (cx, cy, zoom)
}

pub fn camera_tracks_bit_hash(cam_cx: &[f32], cam_cy: &[f32], cam_zoom: &[f32]) -> u64 {
    hash_f32_channels(&[cam_cx, cam_cy, cam_zoom])
}

#[derive(Debug, Clone)]
pub struct GoldenCameraFixture {
    pub duration_ms: usize,
    pub source_width: u32,
    pub source_height: u32,
    pub export_width: u32,
    pub export_height: u32,
    pub cursor_x: Vec<f32>,
    pub cursor_y: Vec<f32>,
    pub triggers: Vec<AutoZoomTriggerEvent>,
    pub existing_segments: Vec<CameraZoomSegment>,
}

pub fn golden_auto_zoom_fixture() -> GoldenCameraFixture {
    let duration_ms = 12_000usize;
    let source_width = 2_560u32;
    let source_height = 1_440u32;
    let export_width = 1_920u32;
    let export_height = 1_080u32;

    let mut cursor_x = Vec::with_capacity(duration_ms);
    let mut cursor_y = Vec::with_capacity(duration_ms);
    for ms in 0..duration_ms {
        let t = (ms as f32) * 0.001;

        let x = if ms < 3_500 {
            420.0 + (ms as f32) * 0.08
        } else if ms < 7_500 {
            1_840.0 + ((t - 3.5) * 40.0)
        } else {
            2_480.0 - ((t - 7.5) * 60.0)
        };
        let y = if ms < 3_500 {
            300.0 + (ms as f32) * 0.03
        } else if ms < 7_500 {
            920.0
        } else {
            1_380.0
        };
        cursor_x.push(x);
        cursor_y.push(y);
    }

    let triggers = vec![
        AutoZoomTriggerEvent::click(1_000_000, 500.0, 330.0),
        AutoZoomTriggerEvent::click(1_600_000, 560.0, 350.0),
        AutoZoomTriggerEvent::focus_rect(5_000_000, 1_760.0, 880.0, 220.0, 44.0),
        AutoZoomTriggerEvent::caret_rect(8_500_000, 2_420.0, 1_340.0, 4.0, 22.0),
        AutoZoomTriggerEvent::caret_rect(9_100_000, 2_436.0, 1_340.0, 4.0, 22.0),
    ];

    let existing_segments = vec![
        CameraZoomSegment {
            id: "auto_old_stale".to_string(),
            origin: CameraZoomOrigin::Auto,
            edited: false,
            start_us: 500_000,
            end_us: 2_000_000,
            scale: 1.2,
            target: CameraZoomTarget::FollowCursor { dead_zone_px: 48.0 },
            ease_in: ZoomEaseSpec::default(),
            ease_out: ZoomEaseSpec::default(),
        },
        CameraZoomSegment {
            id: "auto_edited_keep".to_string(),
            origin: CameraZoomOrigin::Auto,
            edited: true,
            start_us: 4_800_000,
            end_us: 6_200_000,
            scale: 1.75,
            target: CameraZoomTarget::FixedRect {
                x: 1_700.0,
                y: 850.0,
                w: 240.0,
                h: 60.0,
            },
            ease_in: ZoomEaseSpec {
                duration_ms: 250,
                curve: EasingCurve::Spring,
            },
            ease_out: ZoomEaseSpec {
                duration_ms: 400,
                curve: EasingCurve::CubicOut,
            },
        },
        CameraZoomSegment {
            id: "manual_hero".to_string(),
            origin: CameraZoomOrigin::Manual,
            edited: false,
            start_us: 10_200_000,
            end_us: 11_600_000,
            scale: 2.0,
            target: CameraZoomTarget::FollowCursor { dead_zone_px: 32.0 },
            ease_in: ZoomEaseSpec {
                duration_ms: 300,
                curve: EasingCurve::EaseInOut,
            },
            ease_out: ZoomEaseSpec {
                duration_ms: 300,
                curve: EasingCurve::EaseOut,
            },
        },
    ];

    GoldenCameraFixture {
        duration_ms,
        source_width,
        source_height,
        export_width,
        export_height,
        cursor_x,
        cursor_y,
        triggers,
        existing_segments,
    }
}
