use crate::audio::{prepare_export_audio_with_speed, MixedAudio, EXPORT_AUDIO_SAMPLE_RATE};
#[cfg(target_os = "windows")]
use crate::d3d_interop::{
    D3d11ToD3d12Nv12InputBridge, D3d12OutputProducer, D3d12ToD3d11OutputBridge,
};
#[cfg(target_os = "windows")]
use crate::decoder::SharedDecodeCtx;
use crate::decoder::{DecodedFrameItem, FfmpegVideoDecoder};
use crate::gif::{run_gif_encoder, GifEncodeConfig, GifEncodeResult, GifFrameSchedule};
use crate::presets::{
    clamp_gif_dimensions, ExportPresetId, GifFps, DEFAULT_GIF_MAX_WIDTH, DEFAULT_GIF_QUALITY,
};
use crate::renderer::{NativeExportRenderer, RenderedFrame, RING_DEPTH};
use crate::schedule::{CfrExportSchedule, SourceFrameSelector};
#[cfg(not(target_os = "windows"))]
use encode::{
    AudioMuxConfig, ContainerFormat, EncodeConfig, EncodeError, EncodeStats, EncoderBackend,
    FfmpegVideoEncoder, QualityMode,
};
#[cfg(target_os = "windows")]
use encode::{
    AudioMuxConfig, ContainerFormat, EncodeConfig, EncodeError, EncodeStats, EncoderBackend,
    FfmpegVideoEncoder, QualityMode, VideoEncoder,
};
use motion_core::{
    bake_camera_tracks_into, bake_cursor_motion, CameraZoomOrigin, CameraZoomSegment,
    CameraZoomTarget, CursorBakeConfig, CursorMotionTracks, EasingCurve as MotionEasingCurve,
    ZoomEaseSpec,
};
use render::callout_text::{
    full_overlay_hash, rasterize_full_overlay, CalloutTextPlacement, CaptionBurnInFrame,
    CaptionBurnInStyle, ShortcutCapBadge,
};
use render::cursor_atlas::{select_cursor_bucket_px, VectorCursorKind};
use render::{
    compute_compositor_uniforms, compute_cropped_source_rect, is_camera_static_hold,
    parse_hex_color_linear, resolve_aspect_dimensions, AnnotationKind as RenderAnnotationKind,
    AnnotationOverlayParams, AspectRatioPreset as RenderAspectRatioPreset, BackgroundKind,
    BackgroundParams, ClickEffectStyle as RenderClickEffectStyle, CompositorParams,
    CursorOverlayParams, DeviceFrameKind as RenderDeviceFrameKind, LinearGradientStop,
    PaddingInsets, PrivacyMaskKind as RenderPrivacyMaskKind, PrivacyMaskOverlayParams,
    RippleOverlayParams, ShadowParams, SourceCropNorm, UpscaleMode, WebcamOverlayParams,
    WebcamShape as RenderWebcamShape, WebcamZoomBehavior as RenderWebcamZoomBehavior,
    DEFAULT_RCAS_SHARPNESS, MAX_ANNOTATIONS, MAX_PRIVACY_MASKS,
};
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Instant;
use telemetry_format::{
    read_recovering, AnnotationKind, AspectRatioPreset, ButtonAction, CaptionPosition,
    CaptionStyle, ClickEffectStyle, CursorRenderer, CursorShapeDef, DeviceFrameKind, EasingCurve,
    FrameBackground, MarkerKind, MarkerValue, PrivacyMaskKind, ProjectFile, RecordingManifest,
    ShortcutHudPosition, SystemCursorKind, TelemetryTimeline, WebcamShape, WebcamZoomBehavior,
    ZoomSegment, ZoomSegmentOrigin, ZoomTarget,
};

#[derive(Debug, Clone)]
pub struct ExportRequest {
    pub recording_dir: PathBuf,

    pub project: ProjectFile,

    pub output_path: PathBuf,

    pub preset: ExportPresetId,

    pub output_width: Option<u32>,

    pub output_height: Option<u32>,

    pub fps: Option<u32>,

    pub quality_mode: Option<QualityMode>,

    pub cq: Option<u32>,

    pub preferred_backend: Option<EncoderBackend>,

    pub gif_max_width: Option<u32>,

    pub gif_quality: Option<u8>,

    pub upscale_mode: UpscaleMode,

    pub rcas_sharpness: f32,

    pub cancel: Option<Arc<AtomicBool>>,

    pub force_cpu_hop: bool,
}

impl ExportRequest {
    pub fn new(recording_dir: PathBuf, project: ProjectFile, output_path: PathBuf) -> Self {
        let preset = ExportPresetId::from_str_id(&project.export.preset);
        Self {
            recording_dir,
            project,
            output_path,
            preset,
            output_width: None,
            output_height: None,
            fps: None,
            quality_mode: None,
            cq: None,
            preferred_backend: None,
            gif_max_width: None,
            gif_quality: None,
            upscale_mode: UpscaleMode::CatmullRom,
            rcas_sharpness: DEFAULT_RCAS_SHARPNESS,
            cancel: None,
            force_cpu_hop: false,
        }
    }

    pub fn with_preset(
        recording_dir: PathBuf,
        project: ProjectFile,
        output_path: PathBuf,
        preset: ExportPresetId,
    ) -> Self {
        let mut req = Self::new(recording_dir, project, output_path);
        req.preset = preset;
        req
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportProgress {
    pub frames_rendered: u64,
    pub frames_encoded: u64,
    pub total_frames: u64,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportStats {
    pub output_path: PathBuf,
    pub preset: ExportPresetId,
    pub container: Option<ContainerFormat>,
    pub muted: bool,
    pub looping: bool,
    pub has_audio: bool,
    pub audio_rnnoise_applied: bool,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub total_frames: u64,
    pub frames_encoded: u64,
    pub bytes_written: u64,
    pub source_frames_decoded: u64,
    pub used_d3d11va_decode: bool,

    pub used_zero_copy_decode_interop: bool,

    pub used_zero_copy_encode_interop: bool,
    pub encode: Option<EncodeStats>,
    pub elapsed_ms: u64,
}

#[derive(Debug)]
pub enum ExportError {
    Io(String),
    Manifest(String),
    Schedule(String),
    Decode(String),
    Render(String),
    Encode(EncodeError),
    Cancelled,
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(m) => write!(f, "export I/O error: {m}"),
            Self::Manifest(m) => write!(f, "export manifest error: {m}"),
            Self::Schedule(m) => write!(f, "export schedule error: {m}"),
            Self::Decode(m) => write!(f, "export decode error: {m}"),
            Self::Render(m) => write!(f, "export render error: {m}"),
            Self::Encode(e) => write!(f, "export encode error: {e}"),
            Self::Cancelled => write!(f, "export cancelled"),
        }
    }
}

impl Error for ExportError {}

impl From<EncodeError> for ExportError {
    fn from(e: EncodeError) -> Self {
        Self::Encode(e)
    }
}

struct BakedExportMotion {
    tracks: CursorMotionTracks,
    timeline: Option<TelemetryTimeline>,
}

pub fn export_project<F>(
    req: &ExportRequest,
    mut on_progress: F,
) -> Result<ExportStats, ExportError>
where
    F: FnMut(ExportProgress),
{
    let t_start = Instant::now();
    let res = export_project_inner(req, &mut on_progress, t_start);
    if res.is_err() {
        let _ = std::fs::remove_file(&req.output_path);
    }
    res
}

fn export_project_inner<F>(
    req: &ExportRequest,
    on_progress: &mut F,
    t_start: Instant,
) -> Result<ExportStats, ExportError>
where
    F: FnMut(ExportProgress),
{
    let is_cancelled = || {
        req.cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    };
    if is_cancelled() {
        return Err(ExportError::Cancelled);
    }

    let manifest_path = req.recording_dir.join("recording.json");
    let manifest = RecordingManifest::read_from_file(&manifest_path)
        .map_err(|e| ExportError::Manifest(format!("{}: {e}", manifest_path.display())))?;

    let video_file = manifest
        .video
        .as_ref()
        .map(|v| v.file.as_str())
        .unwrap_or("screen.mp4");
    let video_path = req.recording_dir.join(video_file);
    if !video_path.is_file() {
        return Err(ExportError::Io(format!(
            "source video not found: {}",
            video_path.display()
        )));
    }

    let spec = req.preset.spec();
    let quality_mode = req.quality_mode.unwrap_or(spec.quality_mode);
    let requested_fps = req.fps.unwrap_or(req.project.export.fps).max(1);
    let gif_fps = if req.preset == ExportPresetId::Gif {
        Some(GifFps::from_requested_fps(requested_fps))
    } else {
        None
    };
    let fps = gif_fps.map_or(requested_fps, GifFps::nominal_fps);

    let mut out_w = req
        .output_width
        .unwrap_or(req.project.export.resolution.width)
        .max(16);
    let mut out_h = req
        .output_height
        .unwrap_or(req.project.export.resolution.height)
        .max(16);
    let render_aspect = match req.project.frame.aspect_ratio {
        AspectRatioPreset::Ratio16x9 => RenderAspectRatioPreset::Ratio16x9,
        AspectRatioPreset::Ratio9x16 => RenderAspectRatioPreset::Ratio9x16,
        AspectRatioPreset::Ratio1x1 => RenderAspectRatioPreset::Ratio1x1,
        AspectRatioPreset::Ratio4x5 => RenderAspectRatioPreset::Ratio4x5,
        AspectRatioPreset::Ratio4x3 => RenderAspectRatioPreset::Ratio4x3,
        AspectRatioPreset::Auto | AspectRatioPreset::Unknown => RenderAspectRatioPreset::Auto,
    };
    if req.output_width.is_none() && req.output_height.is_none() {
        (out_w, out_h) = resolve_aspect_dimensions(render_aspect, out_w, out_h);
    }
    let render_crop = SourceCropNorm {
        left: req.project.frame.crop.left as f32,
        top: req.project.frame.crop.top as f32,
        right: req.project.frame.crop.right as f32,
        bottom: req.project.frame.crop.bottom as f32,
    };
    let render_padding_sides = req.project.frame.padding_sides.map(|p| PaddingInsets {
        top: p.top as f32,
        right: p.right as f32,
        bottom: p.bottom as f32,
        left: p.left as f32,
    });
    let render_device_frame = match req.project.frame.device_frame {
        DeviceFrameKind::WindowDark => RenderDeviceFrameKind::WindowDark,
        DeviceFrameKind::WindowLight => RenderDeviceFrameKind::WindowLight,
        DeviceFrameKind::Browser => RenderDeviceFrameKind::Browser,
        DeviceFrameKind::Phone => RenderDeviceFrameKind::Phone,
        DeviceFrameKind::None | DeviceFrameKind::Unknown => RenderDeviceFrameKind::None,
    };
    if req.preset == ExportPresetId::Gif {
        let max_w = req
            .gif_max_width
            .or(spec.default_max_width)
            .unwrap_or(DEFAULT_GIF_MAX_WIDTH);
        (out_w, out_h) = clamp_gif_dimensions(out_w, out_h, max_w);
    } else if quality_mode == QualityMode::Standard {
        out_w &= !1;
        out_h &= !1;
    }

    let bg_image_path = match &req.project.frame.background {
        FrameBackground::Image { path } => {
            let p = PathBuf::from(path);
            if p.is_absolute() {
                Some(p)
            } else {
                Some(req.recording_dir.join(p))
            }
        }
        _ => None,
    };

    let manifest_dims = manifest
        .video
        .as_ref()
        .filter(|v| v.width >= 16 && v.height >= 16)
        .map(|v| (v.width, v.height));

    let has_text_callouts = req
        .project
        .annotations
        .iter()
        .any(|a| a.kind == AnnotationKind::Callout && !a.text.trim().is_empty());
    let has_captions = req.project.captions.enabled
        && req
            .project
            .captions
            .segments
            .iter()
            .any(|s| !s.text.trim().is_empty());
    let has_overlay_tex = has_text_callouts || req.project.shortcut_hud.enabled || has_captions;

    let webcam_path = if req.project.webcam.enabled {
        req.project
            .webcam
            .video_path
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .or_else(|| {
                manifest
                    .webcam
                    .as_ref()
                    .map(|wc| req.recording_dir.join(&wc.file))
                    .filter(|p| p.is_file())
            })
    } else {
        None
    };
    let mut webcam_decoder = webcam_path
        .as_deref()
        .and_then(|p| FfmpegVideoDecoder::open(p).ok())
        .filter(|d| d.width() >= 16 && d.height() >= 16);
    let webcam_dims_opt = webcam_decoder.as_ref().map(|d| (d.width(), d.height()));

    let (mut renderer, decoder, src_w, src_h) = if let Some((mw, mh)) = manifest_dims {
        let mut r = NativeExportRenderer::new_with_overlays(
            mw,
            mh,
            out_w,
            out_h,
            bg_image_path.as_deref(),
            has_overlay_tex,
            webcam_dims_opt,
        )
        .map_err(ExportError::Render)?;
        let dec = FfmpegVideoDecoder::open_with_adapter(&video_path, r.adapter_luid())
            .map_err(|e| ExportError::Decode(e.to_string()))?;
        let dw = dec.width().max(mw);
        let dh = dec.height().max(mh);
        if dw != mw || dh != mh {
            r = NativeExportRenderer::new_with_overlays(
                dw,
                dh,
                out_w,
                out_h,
                bg_image_path.as_deref(),
                has_overlay_tex,
                webcam_dims_opt,
            )
            .map_err(ExportError::Render)?;
        }
        (r, dec, dw, dh)
    } else {
        let dec = FfmpegVideoDecoder::open(&video_path)
            .map_err(|e| ExportError::Decode(e.to_string()))?;
        let dw = dec.width();
        let dh = dec.height();
        if dw == 0 || dh == 0 {
            return Err(ExportError::Decode(
                "source video reported 0x0 dimensions".to_string(),
            ));
        }
        let r = NativeExportRenderer::new_with_overlays(
            dw,
            dh,
            out_w,
            out_h,
            bg_image_path.as_deref(),
            has_overlay_tex,
            webcam_dims_opt,
        )
        .map_err(ExportError::Render)?;
        (r, dec, dw, dh)
    };
    let used_d3d11va_decode = decoder.using_d3d11va();

    let timeline = load_optional_timeline(&req.recording_dir);
    let fallback_duration_us = manifest
        .segments
        .iter()
        .map(|s| s.end_us)
        .max()
        .unwrap_or(0)
        .max(timeline.as_ref().map_or(0, |t| t.duration_us));

    enum OutputSchedule {
        Video(CfrExportSchedule),
        Gif(GifFrameSchedule),
    }
    impl OutputSchedule {
        fn total_frames(&self) -> u64 {
            match self {
                Self::Video(s) => s.total_frames,
                Self::Gif(s) => s.total_frames,
            }
        }
        fn source_time_us_for_frame(&self, frame_idx: u64) -> u64 {
            match self {
                Self::Video(s) => s.source_time_us_for_frame(frame_idx),
                Self::Gif(s) => s.source_time_us_for_frame(frame_idx),
            }
        }
        fn max_source_time_us(&self) -> u64 {
            match self {
                Self::Video(s) => s.max_source_time_us(),
                Self::Gif(s) => s.max_source_time_us(),
            }
        }
    }

    let schedule = match gif_fps {
        Some(gfps) => OutputSchedule::Gif(
            GifFrameSchedule::from_edits_and_speed(
                &req.project.edits,
                &req.project.speed_segments,
                fallback_duration_us,
                gfps,
            )
            .map_err(ExportError::Schedule)?,
        ),
        None => OutputSchedule::Video(
            CfrExportSchedule::from_edits_and_speed(
                &req.project.edits,
                &req.project.speed_segments,
                fallback_duration_us,
                fps,
            )
            .map_err(ExportError::Schedule)?,
        ),
    };
    let max_src_us = schedule
        .max_source_time_us()
        .max(fallback_duration_us)
        .max(1_000);

    if is_cancelled() {
        return Err(ExportError::Cancelled);
    }

    let mixed_audio: Option<MixedAudio> = match &schedule {
        OutputSchedule::Video(cfr_sched) if !spec.muted => {
            let total_audio_frames = ((u128::from(cfr_sched.total_frames)
                * u128::from(EXPORT_AUDIO_SAMPLE_RATE))
                / u128::from(fps)) as usize;
            prepare_export_audio_with_speed(
                &req.recording_dir,
                &manifest,
                &req.project.audio,
                &cfr_sched.timed_spans,
                total_audio_frames,
            )?
        }
        _ => None,
    };
    if is_cancelled() {
        return Err(ExportError::Cancelled);
    }
    let has_audio = mixed_audio.is_some();
    let audio_rnnoise_applied = mixed_audio.as_ref().is_some_and(|a| a.rnnoise_applied);

    let baked = bake_export_motion(timeline, &req.project, &manifest, src_w, src_h, max_src_us);

    let bg_params = build_background_params(
        &req.project.frame.background,
        renderer.background_image_dims(),
    );
    let shadow_params = ShadowParams {
        blur_px: req.project.frame.shadow.blur as f32,
        opacity: req.project.frame.shadow.opacity as f32,
        offset_y_px: req.project.frame.shadow.offset_y as f32,
    };

    #[cfg(target_os = "windows")]
    let (decode_shared_producer, mut decode_shared_consumer) =
        if !req.force_cpu_hop && decoder.using_d3d11va() && renderer.supports_nv12() {
            if let Some((d3d11_dev, d3d11_ctx)) = decoder.d3d11_device() {
                match D3d11ToD3d12Nv12InputBridge::try_new(
                    renderer.device(),
                    renderer.pass0_pipe(),
                    renderer.linear_sampler(),
                    d3d11_dev,
                    d3d11_ctx,
                    src_w,
                    src_h,
                ) {
                    Ok((prod, cons)) => (Some(prod), Some(cons)),
                    Err(_) => (None, None),
                }
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };
    #[cfg(not(target_os = "windows"))]
    let (decode_shared_producer, decode_shared_consumer): (Option<()>, Option<()>) = (None, None);
    let used_zero_copy_decode_interop =
        decode_shared_producer.is_some() && decode_shared_consumer.is_some();

    let (decode_free_tx, decode_free_rx) = mpsc::sync_channel::<(usize, u64)>(RING_DEPTH);
    if used_zero_copy_decode_interop {
        for slot in 0..RING_DEPTH {
            let _ = decode_free_tx.send((slot, 0));
        }
    }

    let (decode_tx, decode_rx) = mpsc::sync_channel::<Result<DecodedFrameItem, String>>(RING_DEPTH);
    let decode_cancel = req.cancel.clone();
    let decode_stop = Arc::new(AtomicBool::new(false));
    let decode_stop_worker = Arc::clone(&decode_stop);
    let decode_stop_us = schedule.max_source_time_us().saturating_add(1_000_000);
    #[cfg(target_os = "windows")]
    let decode_return_tx = decode_free_tx.clone();
    let decode_handle = thread::spawn(move || -> u64 {
        let mut dec = decoder;
        #[cfg(target_os = "windows")]
        let mut producer = decode_shared_producer;
        #[cfg(not(target_os = "windows"))]
        let producer: Option<()> = decode_shared_producer;
        let mut spare_slot: Option<(usize, u64)> = None;
        let mut decoded_count = 0u64;
        loop {
            if decode_stop_worker.load(Ordering::Relaxed)
                || decode_cancel
                    .as_ref()
                    .is_some_and(|f| f.load(Ordering::Relaxed))
            {
                break;
            }
            if producer.is_some() && spare_slot.is_none() {
                match decode_free_rx.recv() {
                    Ok(slot_pair) => spare_slot = Some(slot_pair),
                    Err(_) => break,
                }
                if decode_stop_worker.load(Ordering::Relaxed)
                    || decode_cancel
                        .as_ref()
                        .is_some_and(|f| f.load(Ordering::Relaxed))
                {
                    break;
                }
            }
            #[cfg(target_os = "windows")]
            let next_res = if let Some(ref mut prod) = producer {
                dec.next_frame_or_shared(Some(SharedDecodeCtx {
                    producer: prod,
                    spare_slot: &mut spare_slot,
                    return_tx: &decode_return_tx,
                }))
            } else {
                dec.next_frame_or_shared(None)
            };
            #[cfg(not(target_os = "windows"))]
            let next_res = {
                let _ = &spare_slot;
                dec.next_frame().map(|opt| opt.map(DecodedFrameItem::Cpu))
            };
            match next_res {
                Ok(Some(item)) => {
                    decoded_count += 1;
                    let pts_us = crate::schedule::HasPtsUs::pts_us(&item);
                    let past_end = pts_us > decode_stop_us;
                    if decode_tx.send(Ok(item)).is_err() {
                        break;
                    }
                    if past_end {
                        break;
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    let _ = decode_tx.send(Err(err.to_string()));
                    break;
                }
            }
        }
        decoded_count
    });

    enum EncodeOutcome {
        Video(EncodeStats),
        Gif(GifEncodeResult),
    }
    enum EncodeJobItem {
        Cpu(RenderedFrame),
        #[cfg(target_os = "windows")]
        Shared {
            slot: usize,
            frame_idx: u64,
            render_fence_val: u64,
        },
    }

    let (encode_tx, encode_rx) = mpsc::sync_channel::<EncodeJobItem>(RING_DEPTH);
    let (encode_free_tx, encode_free_rx) = mpsc::sync_channel::<(usize, u64)>(RING_DEPTH);
    let encode_cancel = req.cancel.clone();

    #[cfg(target_os = "windows")]
    let mut output_producer: Option<D3d12OutputProducer> = None;
    #[cfg(not(target_os = "windows"))]
    let output_producer: Option<()> = None;
    let encode_handle = if let Some(gfps) = gif_fps {
        let gif_cfg = GifEncodeConfig {
            width: out_w,
            height: out_h,
            fps: gfps,
            quality: req.gif_quality.unwrap_or(DEFAULT_GIF_QUALITY),
            output_path: req.output_path.clone(),
        };
        let (gif_tx, gif_rx) = mpsc::sync_channel::<RenderedFrame>(RING_DEPTH);
        let gif_cancel = encode_cancel.clone();
        thread::spawn(move || -> Result<EncodeOutcome, ExportError> {
            let forwarder = thread::spawn(move || {
                while let Ok(item) = encode_rx.recv() {
                    #[cfg(target_os = "windows")]
                    if let EncodeJobItem::Cpu(frame) = item {
                        if gif_tx.send(frame).is_err() {
                            break;
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        let EncodeJobItem::Cpu(frame) = item;
                        if gif_tx.send(frame).is_err() {
                            break;
                        }
                    }
                }
            });
            let res = run_gif_encoder(gif_cfg, gif_rx, gif_cancel)
                .map(EncodeOutcome::Gif)
                .map_err(|e| ExportError::Encode(EncodeError::Io(e)));
            let _ = forwarder.join();
            res
        })
    } else {
        let mut enc_cfg = match quality_mode {
            QualityMode::Standard => {
                EncodeConfig::standard(out_w, out_h, f64::from(fps), req.output_path.clone())
            }
            QualityMode::Pristine => {
                EncodeConfig::pristine(out_w, out_h, f64::from(fps), req.output_path.clone())
            }
        };
        enc_cfg.adapter_luid = renderer.adapter_luid();
        enc_cfg.cq = req.cq.or(Some(spec.default_cq));
        enc_cfg.preferred_backend = req.preferred_backend;
        enc_cfg.backend_chain = if spec.backend_chain.is_empty() {
            None
        } else {
            Some(spec.backend_chain.clone())
        };
        enc_cfg.container = spec.container.unwrap_or(ContainerFormat::Mp4);
        enc_cfg.offline_quality = spec.offline_quality;
        enc_cfg.fragmented = false;
        enc_cfg.cfr_fps = Some(fps);
        if mixed_audio.is_some() {
            enc_cfg.audio = Some(AudioMuxConfig::for_container(enc_cfg.container));
        }

        let encoder = FfmpegVideoEncoder::open(enc_cfg, None)?;
        #[cfg(target_os = "windows")]
        let mut output_consumer = if !req.force_cpu_hop
            && encoder.is_zero_copy_d3d11()
            && encoder.adapter_luid() == renderer.adapter_luid()
        {
            match D3d12ToD3d11OutputBridge::try_new(
                renderer.device(),
                encoder.device(),
                encoder.context(),
                out_w,
                out_h,
            ) {
                Ok((prod, cons)) => {
                    output_producer = Some(prod);
                    for slot in 0..RING_DEPTH {
                        let _ = encode_free_tx.send((slot, 0));
                    }
                    Some(cons)
                }
                Err(_) => None,
            }
        } else {
            None
        };

        #[cfg(target_os = "windows")]
        let encode_return_tx = encode_free_tx.clone();
        thread::spawn(move || -> Result<EncodeOutcome, ExportError> {
            let mut encoder = encoder;
            let mut audio_sent_frames = 0usize;
            while let Ok(item) = encode_rx.recv() {
                if encode_cancel
                    .as_ref()
                    .is_some_and(|f| f.load(Ordering::Relaxed))
                {
                    return Err(ExportError::Cancelled);
                }
                let frame_idx = match item {
                    EncodeJobItem::Cpu(frame) => {
                        encoder.encode_bgra_bytes(&frame.bgra, frame.row_pitch, frame.frame_idx)?;
                        frame.frame_idx
                    }
                    #[cfg(target_os = "windows")]
                    EncodeJobItem::Shared {
                        slot,
                        frame_idx,
                        render_fence_val,
                    } => {
                        let cons = output_consumer.as_mut().ok_or_else(|| {
                            ExportError::Render("missing D3D11 shared output consumer".into())
                        })?;
                        cons.wait_rendered(render_fence_val)
                            .map_err(ExportError::Render)?;
                        encoder.encode_frame(cons.texture(slot), frame_idx)?;
                        let enc_val = cons.signal_encoded().map_err(ExportError::Render)?;
                        let _ = encode_return_tx.send((slot, enc_val));
                        frame_idx
                    }
                };
                if let Some(ref audio) = mixed_audio {
                    let ch = usize::from(audio.channels);
                    let total_audio_frames = audio.frame_count();
                    let target_audio_frame =
                        (((u128::from(frame_idx) + 1) * u128::from(audio.sample_rate))
                            / u128::from(fps))
                        .min(total_audio_frames as u128) as usize;
                    if target_audio_frame > audio_sent_frames {
                        let start = audio_sent_frames * ch;
                        let end = target_audio_frame * ch;
                        encoder.encode_audio_interleaved_f32(&audio.samples[start..end])?;
                        audio_sent_frames = target_audio_frame;
                    }
                }
            }
            if encode_cancel
                .as_ref()
                .is_some_and(|f| f.load(Ordering::Relaxed))
            {
                return Err(ExportError::Cancelled);
            }
            if let Some(ref audio) = mixed_audio {
                let ch = usize::from(audio.channels);
                let total_audio_frames = audio.frame_count();
                if audio_sent_frames < total_audio_frames {
                    let start = audio_sent_frames * ch;
                    let end = total_audio_frames * ch;
                    encoder.encode_audio_interleaved_f32(&audio.samples[start..end])?;
                }
            }
            encoder
                .finish()
                .map(EncodeOutcome::Video)
                .map_err(ExportError::from)
        })
    };
    let used_zero_copy_encode_interop = output_producer.is_some();

    let total_frames = schedule.total_frames();
    let mut selector = SourceFrameSelector::<DecodedFrameItem>::new();
    let mut webcam_selector = SourceFrameSelector::<crate::decoder::DecodedSourceFrame>::new();
    let webcam_enabled = webcam_dims_opt.is_some() && req.project.webcam.enabled;
    let webcam_params = WebcamOverlayParams {
        enabled: webcam_enabled,
        shape: match req.project.webcam.shape {
            WebcamShape::Circle | WebcamShape::Unknown => RenderWebcamShape::Circle,
            WebcamShape::RoundedRect => RenderWebcamShape::RoundedRect,
            WebcamShape::Square => RenderWebcamShape::Square,
        },
        pos_x: req.project.webcam.pos_x as f32,
        pos_y: req.project.webcam.pos_y as f32,
        size_ratio: req.project.webcam.size_ratio as f32,
        corner_radius_px: req.project.webcam.corner_radius_px as f32,
        mirror_x: req.project.webcam.mirror_x,
        crop_zoom: req.project.webcam.crop_zoom as f32,
        border_width_px: req.project.webcam.border_width_px as f32,
        border_color_linear: parse_hex_color_linear(&req.project.webcam.border_color),
        shadow_opacity: req.project.webcam.shadow_opacity as f32,
        zoom_behavior: match req.project.webcam.zoom_behavior {
            WebcamZoomBehavior::Keep => RenderWebcamZoomBehavior::Keep,
            WebcamZoomBehavior::Shrink | WebcamZoomBehavior::Unknown => {
                RenderWebcamZoomBehavior::Shrink
            }
            WebcamZoomBehavior::Dodge => RenderWebcamZoomBehavior::Dodge,
        },
        shrink_scale: req.project.webcam.shrink_scale as f32,
    };
    let mut shortcut_timeline: Vec<(u64, u64, String)> = Vec::new();
    if req.project.shortcut_hud.enabled {
        for ev in &req.project.shortcut_hud.events {
            if !ev.label.trim().is_empty() {
                let dur = u64::from(ev.duration_ms.max(200)) * 1_000;
                shortcut_timeline.push((ev.t_us, ev.t_us.saturating_add(dur), ev.label.clone()));
            }
        }
        if let Some(ref tl) = baked.timeline {
            let hold_us = u64::from(req.project.shortcut_hud.hold_ms.max(200)) * 1_000;
            for m in &tl.markers {
                if m.marker.kind == MarkerKind::ShortcutCap {
                    if let Some(MarkerValue::Text(ref label)) = m.marker.metadata.get("label") {
                        if !label.trim().is_empty() {
                            shortcut_timeline.push((
                                m.t_us,
                                m.t_us.saturating_add(hold_us),
                                label.clone(),
                            ));
                        }
                    }
                }
            }
        }
        shortcut_timeline.sort_by_key(|item| item.0);
    }
    let mut decode_err: Option<String> = None;
    let mut frames_rendered = 0u64;
    let mut frames_sent_to_encode = 0u64;
    let mut render_err: Option<ExportError> = None;
    let mut saw_shared_decode_frame = false;
    #[cfg(not(target_os = "windows"))]
    let _ = &mut saw_shared_decode_frame;

    for frame_idx in 0..total_frames {
        if is_cancelled() {
            render_err = Some(ExportError::Cancelled);
            break;
        }

        let src_t_us = schedule.source_time_us_for_frame(frame_idx);
        let selected = selector.select_for(src_t_us, || match decode_rx.recv() {
            Ok(Ok(f)) => Ok(Some(f)),
            Ok(Err(e)) => Err(e),
            Err(_) => Ok(None),
        });

        let (src_item, frame_changed) = match selected {
            Ok(Some(pair)) => pair,
            Ok(None) => {
                render_err = Some(ExportError::Decode(
                    "source video contained zero decodable frames".to_string(),
                ));
                break;
            }
            Err(e) => {
                decode_err = Some(e);
                break;
            }
        };

        if frame_changed {
            match src_item {
                DecodedFrameItem::Cpu(src_frame) => {
                    if let Err(e) = renderer.upload_source_frame(src_frame) {
                        render_err = Some(ExportError::Render(e));
                        break;
                    }
                }
                #[cfg(target_os = "windows")]
                DecodedFrameItem::SharedNv12 { token, .. } => {
                    let Some(ref mut cons) = decode_shared_consumer else {
                        render_err = Some(ExportError::Render(
                            "missing D3D12 shared NV12 input consumer".into(),
                        ));
                        break;
                    };
                    match renderer.upload_shared_nv12_slot(cons, token.slot, token.decode_fence_val)
                    {
                        Ok(pass0_val) => {
                            saw_shared_decode_frame = true;
                            token.release_with_fence(pass0_val);
                        }
                        Err(e) => {
                            render_err = Some(ExportError::Render(e));
                            break;
                        }
                    }
                }
            }
        }

        let sample = baked.tracks.sample_at_us(src_t_us);
        let cam_zoom = sample.cam_zoom.max(1.0);
        let cam_cx_norm = (sample.cam_cx / src_w as f32).clamp(0.0, 1.0);
        let cam_cy_norm = (sample.cam_cy / src_h as f32).clamp(0.0, 1.0);
        let is_static = is_camera_static_hold(
            &baked.tracks.cam_cx,
            &baked.tracks.cam_cy,
            &baked.tracks.cam_zoom,
            src_t_us,
        );

        let (cursor_overlay, vector_bucket, bitmap_key) = resolve_cursor_for_frame(
            &mut renderer,
            &req.recording_dir,
            &req.project,
            baked.timeline.as_ref(),
            src_t_us,
            sample,
            src_w,
            src_h,
            out_w,
            out_h,
            cam_zoom,
        )
        .map_err(ExportError::Render)?;

        let ripple_overlay = if req.project.cursor.ripple.enabled && sample.ripple_alpha > 0.001 {
            let style = match req.project.cursor.ripple.style {
                ClickEffectStyle::DoubleRing => RenderClickEffectStyle::DoubleRing,
                ClickEffectStyle::Spotlight => RenderClickEffectStyle::Spotlight,
                ClickEffectStyle::Burst => RenderClickEffectStyle::Burst,
                ClickEffectStyle::Ripple | ClickEffectStyle::Unknown => {
                    RenderClickEffectStyle::Ripple
                }
            };
            RippleOverlayParams {
                src_x: sample.ripple_x,
                src_y: sample.ripple_y,
                radius_src_px: (req.project.cursor.ripple.radius as f32) * sample.ripple_progress,
                alpha: sample.ripple_alpha,
                style,
                color_linear: parse_hex_color_linear(&req.project.cursor.ripple.color),
                progress: sample.ripple_progress,
            }
        } else {
            RippleOverlayParams::default()
        };

        let mut privacy_masks = [PrivacyMaskOverlayParams::default(); MAX_PRIVACY_MASKS];
        let mut privacy_mask_count = 0u8;
        for m in req
            .project
            .privacy_masks
            .iter()
            .filter(|m| m.start_us <= src_t_us && src_t_us <= m.end_us && m.end_us > m.start_us)
            .take(MAX_PRIVACY_MASKS)
        {
            let kind = match m.kind {
                PrivacyMaskKind::Pixelate | PrivacyMaskKind::Unknown => {
                    RenderPrivacyMaskKind::Pixelate
                }
                PrivacyMaskKind::Blur => RenderPrivacyMaskKind::Blur,
                PrivacyMaskKind::Solid => RenderPrivacyMaskKind::Solid,
            };
            privacy_masks[usize::from(privacy_mask_count)] = PrivacyMaskOverlayParams {
                kind,
                norm_rect: [m.x as f32, m.y as f32, m.width as f32, m.height as f32],
                strength_px: m.strength as f32,
                corner_radius_px: m.corner_radius_px as f32,
                color_linear: parse_hex_color_linear(&m.color),
            };
            privacy_mask_count += 1;
        }

        let mut annotations = [AnnotationOverlayParams::default(); MAX_ANNOTATIONS];
        let mut active_callouts = Vec::new();
        let mut annotation_count = 0u8;
        for a in req
            .project
            .annotations
            .iter()
            .filter(|a| a.start_us <= src_t_us && src_t_us <= a.end_us && a.end_us > a.start_us)
            .take(MAX_ANNOTATIONS)
        {
            let kind = match a.kind {
                AnnotationKind::Arrow | AnnotationKind::Unknown => RenderAnnotationKind::Arrow,
                AnnotationKind::Box => RenderAnnotationKind::Box,
                AnnotationKind::Callout => RenderAnnotationKind::Callout,
            };
            annotations[usize::from(annotation_count)] = AnnotationOverlayParams {
                kind,
                norm_p0: [a.x as f32, a.y as f32],
                norm_p1: [a.x2 as f32, a.y2 as f32],
                stroke_width_px: a.stroke_width_px as f32,
                color_linear: parse_hex_color_linear(&a.color),
                opacity: 1.0,
            };
            if a.kind == AnnotationKind::Callout && !a.text.trim().is_empty() {
                active_callouts.push(a);
            }
            annotation_count += 1;
        }

        let active_badges: Vec<ShortcutCapBadge> = if req.project.shortcut_hud.enabled {
            let (bx, by) = match req.project.shortcut_hud.position {
                ShortcutHudPosition::BottomLeft => (out_w as f32 * 0.16, out_h as f32 * 0.90),
                ShortcutHudPosition::BottomRight => (out_w as f32 * 0.84, out_h as f32 * 0.90),
                ShortcutHudPosition::TopCenter => (out_w as f32 * 0.50, out_h as f32 * 0.10),
                ShortcutHudPosition::BottomCenter | ShortcutHudPosition::Unknown => {
                    (out_w as f32 * 0.50, out_h as f32 * 0.90)
                }
            };
            shortcut_timeline
                .iter()
                .filter(|(s, e, _)| *s <= src_t_us && src_t_us <= *e)
                .rev()
                .take(1)
                .map(|(s, e, label)| {
                    let fade_in = ((src_t_us - s) as f32 / 120_000.0).clamp(0.0, 1.0);
                    let fade_out = ((e - src_t_us) as f32 / 180_000.0).clamp(0.0, 1.0);
                    ShortcutCapBadge {
                        label: label.clone(),
                        x: bx,
                        y: by,
                        font_size_px: req.project.shortcut_hud.font_size_px as f32,
                        opacity: fade_in.min(fade_out),
                    }
                })
                .collect()
        } else {
            Vec::new()
        };

        if webcam_enabled {
            if let Some(ref mut wc_dec) = webcam_decoder {
                let target_wc_us = (src_t_us as i64)
                    .saturating_add(req.project.webcam.start_offset_ms.saturating_mul(1_000))
                    .max(0) as u64;
                if let Ok(Some((wc_frame, changed))) = webcam_selector
                    .select_for(target_wc_us, || {
                        wc_dec.next_frame().map_err(|e| e.to_string())
                    })
                {
                    if changed {
                        let rgba = crate::metrics::decoded_source_frame_to_rgba(wc_frame);
                        let _ = renderer.upload_webcam_rgba(&rgba);
                    }
                }
            }
        }

        let active_caption: Option<CaptionBurnInFrame> = if req.project.captions.enabled {
            req.project
                .captions
                .segments
                .iter()
                .find(|s| {
                    s.start_us <= src_t_us && src_t_us <= s.end_us && !s.text.trim().is_empty()
                })
                .map(|seg| {
                    let (words, active_word_index) = if !seg.words.is_empty() {
                        let words: Vec<String> = seg.words.iter().map(|w| w.text.clone()).collect();
                        let active_idx = seg
                            .words
                            .iter()
                            .position(|w| w.start_us <= src_t_us && src_t_us <= w.end_us);
                        (words, active_idx)
                    } else {
                        let words: Vec<String> = seg
                            .text
                            .split_whitespace()
                            .map(ToString::to_string)
                            .collect();
                        (words, None)
                    };
                    let y = match req.project.captions.position {
                        CaptionPosition::Top => out_h as f32 * 0.12,
                        CaptionPosition::Center => out_h as f32 * 0.50,
                        CaptionPosition::Bottom | CaptionPosition::Unknown => out_h as f32 * 0.84,
                    };
                    let style = match req.project.captions.style {
                        CaptionStyle::Minimal => CaptionBurnInStyle::Minimal,
                        CaptionStyle::HighlightWord | CaptionStyle::Unknown => {
                            CaptionBurnInStyle::HighlightWord
                        }
                        CaptionStyle::Boxed => CaptionBurnInStyle::Boxed,
                    };
                    CaptionBurnInFrame {
                        words,
                        active_word_index,
                        x: out_w as f32 * 0.50,
                        y,
                        max_width: out_w as f32 * 0.80,
                        font_size_px: (req.project.captions.font_size_px as f32
                            * (out_h as f32 / 720.0))
                            .clamp(14.0, 54.0),
                        style,
                    }
                })
        } else {
            None
        };

        let overlay_active =
            !active_callouts.is_empty() || !active_badges.is_empty() || active_caption.is_some();
        let uniforms = compute_compositor_uniforms(CompositorParams {
            src_width: src_w,
            src_height: src_h,
            out_width: out_w,
            out_height: out_h,
            zoom_scale: cam_zoom,
            center_norm_x: cam_cx_norm,
            center_norm_y: cam_cy_norm,
            padding_px: req.project.frame.padding_px as f32,
            padding_sides: render_padding_sides,
            crop: render_crop,
            device_frame: render_device_frame,
            corner_radius_px: req.project.frame.corner_radius_px as f32,
            shadow: shadow_params,
            background: bg_params,
            cursor: cursor_overlay,
            ripple: ripple_overlay,
            privacy_masks,
            privacy_mask_count,
            annotations,
            annotation_count,
            has_callout_overlay_tex: has_overlay_tex && overlay_active,
            webcam: webcam_params,
            is_static,
            max_mip: renderer.max_mip(),
            upscale_mode: req.upscale_mode,
            rcas_sharpness: req.rcas_sharpness,
        });

        if has_overlay_tex {
            let (_, _, eff_w, eff_h) = compute_cropped_source_rect(src_w, src_h, render_crop);
            let font_scale = 0.5
                * (uniforms.content_rect[2] / eff_w.max(1.0)
                    + uniforms.content_rect[3] / eff_h.max(1.0));
            let placements: Vec<CalloutTextPlacement> = active_callouts
                .iter()
                .map(|a| {
                    let (p0x, p0y) = uniforms
                        .map_source_to_output(a.x as f32 * src_w as f32, a.y as f32 * src_h as f32);
                    let (p1x, p1y) = uniforms.map_source_to_output(
                        a.x2 as f32 * src_w as f32,
                        a.y2 as f32 * src_h as f32,
                    );
                    let x = p0x.min(p1x);
                    let y = p0y.min(p1y);
                    CalloutTextPlacement {
                        x,
                        y,
                        width: (p1x - p0x).abs(),
                        height: (p1y - p0y).abs(),
                        font_size_px: (a.font_size_px as f32 * font_scale).clamp(11.0, 54.0),
                        color_hex: a.color.clone(),
                        text: a.text.clone(),
                    }
                })
                .collect();
            let overlay_hash = full_overlay_hash(
                out_w,
                out_h,
                uniforms.content_rect,
                &placements,
                &active_badges,
                active_caption.as_ref(),
            );
            if overlay_hash != renderer.last_overlay_hash() {
                let rgba = rasterize_full_overlay(
                    out_w,
                    out_h,
                    uniforms.content_rect,
                    &placements,
                    &active_badges,
                    active_caption.as_ref(),
                )
                .map_err(ExportError::Render)?;
                renderer
                    .update_callout_overlay(overlay_hash, &rgba)
                    .map_err(ExportError::Render)?;
            }
        }

        #[cfg(target_os = "windows")]
        let submit_shared = output_producer.is_some();
        #[cfg(not(target_os = "windows"))]
        let submit_shared = false;
        let _ = &encode_free_rx;

        #[cfg(target_os = "windows")]
        if let Some(ref mut prod) = output_producer {
            let Ok((slot, prev_encode_val)) = encode_free_rx.recv() else {
                break;
            };
            match renderer.submit_frame_shared(
                prod,
                slot,
                prev_encode_val,
                &uniforms,
                vector_bucket,
                bitmap_key.as_deref(),
            ) {
                Ok(render_fence_val) => {
                    if encode_tx
                        .send(EncodeJobItem::Shared {
                            slot,
                            frame_idx,
                            render_fence_val,
                        })
                        .is_err()
                    {
                        break;
                    }
                    frames_sent_to_encode += 1;
                }
                Err(e) => {
                    render_err = Some(ExportError::Render(e));
                    break;
                }
            }
        }
        if !submit_shared {
            match renderer.submit_frame(frame_idx, &uniforms, vector_bucket, bitmap_key.as_deref())
            {
                Ok(Some(ready_frame)) => {
                    if encode_tx.send(EncodeJobItem::Cpu(ready_frame)).is_err() {
                        break;
                    }
                    frames_sent_to_encode += 1;
                }
                Ok(None) => {}
                Err(e) => {
                    render_err = Some(ExportError::Render(e));
                    break;
                }
            }
        }

        frames_rendered += 1;
        on_progress(ExportProgress {
            frames_rendered,
            frames_encoded: frames_sent_to_encode,
            total_frames,
            elapsed_ms: t_start.elapsed().as_millis() as u64,
        });
    }

    if output_producer.is_none() && render_err.is_none() && decode_err.is_none() {
        match renderer.flush_ring() {
            Ok(tail) => {
                for frame in tail {
                    if encode_tx.send(EncodeJobItem::Cpu(frame)).is_err() {
                        break;
                    }
                    frames_sent_to_encode += 1;
                    on_progress(ExportProgress {
                        frames_rendered,
                        frames_encoded: frames_sent_to_encode,
                        total_frames,
                        elapsed_ms: t_start.elapsed().as_millis() as u64,
                    });
                }
            }
            Err(e) => render_err = Some(ExportError::Render(e)),
        }
    }

    drop(encode_tx);
    drop(encode_free_tx);
    let encode_result = encode_handle
        .join()
        .map_err(|_| ExportError::Encode(EncodeError::Io("encode thread panicked".into())))?;

    decode_stop.store(true, Ordering::Relaxed);
    drop(selector);
    drop(decode_rx);
    drop(decode_free_tx);
    let source_frames_decoded = decode_handle.join().unwrap_or(0);

    renderer.wait_idle();
    #[cfg(target_os = "windows")]
    {
        drop(output_producer);
        drop(decode_shared_consumer);
    }
    drop(renderer);

    if let Some(err) = render_err {
        return Err(err);
    }
    if let Some(err) = decode_err {
        return Err(ExportError::Decode(err));
    }
    if is_cancelled() {
        return Err(ExportError::Cancelled);
    }

    let (frames_encoded, bytes_written, video_encode) = match encode_result? {
        EncodeOutcome::Video(es) => (es.frames_encoded, es.bytes_written, Some(es)),
        EncodeOutcome::Gif(gs) => (gs.frames_encoded, gs.bytes_written, None),
    };
    Ok(ExportStats {
        output_path: req.output_path.clone(),
        preset: req.preset,
        container: spec.container,
        muted: spec.muted,
        looping: spec.looping,
        has_audio,
        audio_rnnoise_applied,
        width: out_w,
        height: out_h,
        fps,
        total_frames,
        frames_encoded,
        bytes_written,
        source_frames_decoded,
        used_d3d11va_decode,
        used_zero_copy_decode_interop: used_zero_copy_decode_interop && saw_shared_decode_frame,
        used_zero_copy_encode_interop,
        encode: video_encode,
        elapsed_ms: t_start.elapsed().as_millis() as u64,
    })
}

fn load_optional_timeline(recording_dir: &Path) -> Option<TelemetryTimeline> {
    let path = recording_dir.join("telemetry.bin");
    if !path.is_file() {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let recovered = read_recovering(std::io::BufReader::new(file)).ok()?;
    Some(TelemetryTimeline::from_recovered(&recovered))
}

fn bake_export_motion(
    timeline: Option<TelemetryTimeline>,
    project: &ProjectFile,
    manifest: &RecordingManifest,
    src_w: u32,
    src_h: u32,
    max_src_us: u64,
) -> BakedExportMotion {
    let duration_ms = ((max_src_us.div_ceil(1_000)) as usize).max(1) + 1;
    let origin = manifest
        .target
        .as_ref()
        .and_then(|t| t.crop_rect_px)
        .map(|r| (f64::from(r.x), f64::from(r.y)))
        .unwrap_or((0.0, 0.0));

    let mut move_t = Vec::new();
    let mut move_x = Vec::new();
    let mut move_y = Vec::new();
    let mut gap_start = Vec::new();
    let mut gap_end = Vec::new();
    let mut click_t = Vec::new();
    let mut click_x = Vec::new();
    let mut click_y = Vec::new();

    if let Some(ref tl) = timeline {
        move_t.reserve(tl.move_t_us.len());
        move_x.reserve(tl.move_x.len());
        move_y.reserve(tl.move_y.len());
        for i in 0..tl.move_t_us.len().min(tl.move_x.len()).min(tl.move_y.len()) {
            move_t.push(tl.move_t_us[i]);
            move_x.push((f64::from(tl.move_x[i]) - origin.0) as f32);
            move_y.push((f64::from(tl.move_y[i]) - origin.1) as f32);
        }

        for btn in &tl.buttons {
            if btn.action == ButtonAction::Down {
                click_t.push(btn.t_us);
                click_x.push((f64::from(btn.x) - origin.0) as f32);
                click_y.push((f64::from(btn.y) - origin.1) as f32);
            }
        }

        let mut open_gap: Option<u64> = None;
        for m in &tl.markers {
            if m.marker.kind == MarkerKind::HookGap {
                if open_gap.is_none() {
                    open_gap = Some(m.t_us);
                } else if let Some(gs) = open_gap.take() {
                    gap_start.push(gs);
                    gap_end.push(m.t_us);
                }
            }
        }
    }

    let cfg = CursorBakeConfig {
        cursor_stiffness: project.cursor.spring.stiffness as f32,
        cursor_damping: project.cursor.spring.damping as f32,
        camera_omega: 10.0,
        dead_zone_px: 48.0,
        target_zoom: 1.0,
        idle_hide_enabled: project.cursor.idle_hide.enabled,
        idle_after_ms: project.cursor.idle_hide.after_ms,
        idle_fade_ms: project.cursor.idle_hide.fade_ms,
        cursor_scale: project.cursor.size as f32,
        click_scale_dip: project.cursor.click_bounce_strength.clamp(0.0, 0.5) as f32,
        ripple_enabled: project.cursor.ripple.enabled,
        ripple_duration_ms: project.cursor.ripple.duration_ms,
        ripple_opacity: project.cursor.ripple.opacity as f32,
        sway_strength: project.cursor.sway_strength.clamp(0.0, 1.0) as f32,
        loop_cursor: project.cursor.loop_cursor,
        loop_blend_ms: 450,
    };

    let mut tracks = bake_cursor_motion(
        &move_t,
        &move_x,
        &move_y,
        &gap_start,
        &gap_end,
        &click_t,
        &click_x,
        &click_y,
        duration_ms,
        cfg,
    );

    let cam_segments: Vec<CameraZoomSegment> = project
        .zoom
        .segments
        .iter()
        .map(convert_zoom_segment)
        .collect();
    bake_camera_tracks_into(
        &tracks.cursor_x,
        &tracks.cursor_y,
        &cam_segments,
        src_w as f32,
        src_h as f32,
        cfg.camera_omega,
        &mut tracks.cam_cx,
        &mut tracks.cam_cy,
        &mut tracks.cam_zoom,
    );

    BakedExportMotion { tracks, timeline }
}

fn convert_easing(curve: EasingCurve) -> MotionEasingCurve {
    match curve {
        EasingCurve::Linear => MotionEasingCurve::Linear,
        EasingCurve::EaseIn => MotionEasingCurve::EaseIn,
        EasingCurve::EaseOut => MotionEasingCurve::EaseOut,
        EasingCurve::EaseInOut | EasingCurve::Unknown => MotionEasingCurve::EaseInOut,
        EasingCurve::CubicOut => MotionEasingCurve::CubicOut,
        EasingCurve::Spring => MotionEasingCurve::Spring,
    }
}

fn convert_zoom_segment(seg: &ZoomSegment) -> CameraZoomSegment {
    CameraZoomSegment {
        id: seg.id.clone(),
        origin: match seg.origin {
            ZoomSegmentOrigin::Auto => CameraZoomOrigin::Auto,
            ZoomSegmentOrigin::Manual => CameraZoomOrigin::Manual,
        },
        edited: seg.edited,
        start_us: seg.start_us,
        end_us: seg.end_us,
        scale: seg.scale as f32,
        target: match seg.target {
            ZoomTarget::FollowCursor { dead_zone } => CameraZoomTarget::FollowCursor {
                dead_zone_px: dead_zone as f32,
            },
            ZoomTarget::FixedRect { rect } => CameraZoomTarget::FixedRect {
                x: rect.x as f32,
                y: rect.y as f32,
                w: rect.width as f32,
                h: rect.height as f32,
            },
        },
        ease_in: ZoomEaseSpec {
            duration_ms: seg.ease_in.duration_ms,
            curve: convert_easing(seg.ease_in.curve),
        },
        ease_out: ZoomEaseSpec {
            duration_ms: seg.ease_out.duration_ms,
            curve: convert_easing(seg.ease_out.curve),
        },
    }
}

fn build_background_params(bg: &FrameBackground, img_dims: (u32, u32, u32)) -> BackgroundParams {
    match bg {
        FrameBackground::Solid { color } => {
            let mut stops = [LinearGradientStop::default(); 4];
            stops[0] = LinearGradientStop {
                rgb: parse_hex_color_linear(color),
                offset: 0.0,
            };
            BackgroundParams {
                kind: BackgroundKind::Solid,
                angle_deg: 0.0,
                stops,
                stop_count: 1,
                image_width: img_dims.0,
                image_height: img_dims.1,
                image_max_mip: img_dims.2,
            }
        }
        FrameBackground::Gradient { angle_deg, stops } => {
            let mut packed = [LinearGradientStop::default(); 4];
            let count = stops.len().clamp(1, 4);
            for (i, s) in stops.iter().take(4).enumerate() {
                packed[i] = LinearGradientStop {
                    rgb: parse_hex_color_linear(&s.color),
                    offset: s.offset as f32,
                };
            }
            BackgroundParams {
                kind: BackgroundKind::Gradient,
                angle_deg: *angle_deg as f32,
                stops: packed,
                stop_count: count as u8,
                image_width: img_dims.0,
                image_height: img_dims.1,
                image_max_mip: img_dims.2,
            }
        }
        FrameBackground::Image { .. } => BackgroundParams {
            kind: BackgroundKind::Image,
            angle_deg: 0.0,
            stops: [LinearGradientStop::default(); 4],
            stop_count: 1,
            image_width: img_dims.0,
            image_height: img_dims.1,
            image_max_mip: img_dims.2,
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_cursor_for_frame(
    renderer: &mut NativeExportRenderer,
    recording_dir: &Path,
    project: &ProjectFile,
    timeline: Option<&TelemetryTimeline>,
    src_t_us: u64,
    sample: motion_core::BakedMotionSample,
    src_w: u32,
    src_h: u32,
    out_w: u32,
    out_h: u32,
    cam_zoom: f32,
) -> Result<(CursorOverlayParams, Option<u32>, Option<String>), String> {
    let Some(tl) = timeline else {
        return Ok((CursorOverlayParams::default(), None, None));
    };
    if tl.move_t_us.is_empty() || sample.cursor_alpha <= 0.001 {
        return Ok((CursorOverlayParams::default(), None, None));
    }

    let (visible, shape_def) = lookup_cursor_shape(tl, src_t_us);
    if !visible {
        return Ok((CursorOverlayParams::default(), None, None));
    }

    let (_, _, eff_w, eff_h) = compute_cropped_source_rect(
        src_w,
        src_h,
        SourceCropNorm {
            left: project.frame.crop.left as f32,
            top: project.frame.crop.top as f32,
            right: project.frame.crop.right as f32,
            bottom: project.frame.crop.bottom as f32,
        },
    );
    let fit_scale = (out_w as f32 / eff_w.max(1.0)).min(out_h as f32 / eff_h.max(1.0));
    let zoom_factor = if project.cursor.keep_size_constant_on_zoom {
        1.0
    } else {
        cam_zoom.max(1.0)
    };
    let effective_px = render::cursor_atlas::VECTOR_CURSOR_VIEWBOX_PX
        * sample.cursor_scale.max(0.1)
        * fit_scale
        * zoom_factor;

    if project.cursor.renderer == CursorRenderer::Bitmap {
        if let Some(def) = shape_def {
            if let Some(ref png_file) = def.png_file {
                let full_path = recording_dir.join(png_file);
                if full_path.is_file() {
                    let choice = renderer.ensure_bitmap_cursor(
                        png_file,
                        &full_path,
                        def.hotspot_x.max(0) as u32,
                        def.hotspot_y.max(0) as u32,
                    )?;
                    return Ok((
                        CursorOverlayParams {
                            src_x: sample.cursor_x,
                            src_y: sample.cursor_y,
                            base_size_src_px: choice.base_size_src_px,
                            scale: sample.cursor_scale,
                            alpha: sample.cursor_alpha,
                            hotspot_norm_x: choice.hotspot_norm_x,
                            hotspot_norm_y: choice.hotspot_norm_y,
                            uv_rect: choice.uv_rect,
                            is_premultiplied: choice.is_premultiplied,
                            keep_size_constant_on_zoom: project.cursor.keep_size_constant_on_zoom,
                            sway_rad: sample.cursor_sway_rad,
                            vel_src_x: sample.cursor_vel_x,
                            vel_src_y: sample.cursor_vel_y,
                            motion_blur_strength: project.cursor.motion_blur_strength as f32,
                        },
                        None,
                        Some(png_file.clone()),
                    ));
                }
            }
        }
    }

    let kind = shape_def
        .and_then(|def| def.system_kind)
        .map(map_system_cursor)
        .unwrap_or(VectorCursorKind::Arrow);
    let bucket_px = select_cursor_bucket_px(effective_px);
    let choice = renderer.ensure_vector_cursor_bucket(bucket_px, kind)?;

    Ok((
        CursorOverlayParams {
            src_x: sample.cursor_x,
            src_y: sample.cursor_y,
            base_size_src_px: choice.base_size_src_px,
            scale: sample.cursor_scale,
            alpha: sample.cursor_alpha,
            hotspot_norm_x: choice.hotspot_norm_x,
            hotspot_norm_y: choice.hotspot_norm_y,
            uv_rect: choice.uv_rect,
            is_premultiplied: choice.is_premultiplied,
            keep_size_constant_on_zoom: project.cursor.keep_size_constant_on_zoom,
            sway_rad: sample.cursor_sway_rad,
            vel_src_x: sample.cursor_vel_x,
            vel_src_y: sample.cursor_vel_y,
            motion_blur_strength: project.cursor.motion_blur_strength as f32,
        },
        Some(bucket_px),
        None,
    ))
}

fn lookup_cursor_shape(tl: &TelemetryTimeline, src_t_us: u64) -> (bool, Option<&CursorShapeDef>) {
    if tl.cursor_shapes.is_empty() {
        return (true, None);
    }
    let idx = tl.cursor_shapes.partition_point(|s| s.t_us <= src_t_us);
    if idx == 0 {
        let first = &tl.cursor_shapes[0];
        return (first.visible, tl.cursor_shape_defs.get(&first.shape_id));
    }
    let cur = &tl.cursor_shapes[idx - 1];
    (cur.visible, tl.cursor_shape_defs.get(&cur.shape_id))
}

fn map_system_cursor(kind: SystemCursorKind) -> VectorCursorKind {
    match kind {
        SystemCursorKind::Arrow => VectorCursorKind::Arrow,
        SystemCursorKind::Ibeam => VectorCursorKind::Ibeam,
        SystemCursorKind::Hand => VectorCursorKind::Hand,
        SystemCursorKind::Wait => VectorCursorKind::Wait,
        SystemCursorKind::ResizeNs => VectorCursorKind::ResizeNs,
        SystemCursorKind::ResizeEw => VectorCursorKind::ResizeEw,
        SystemCursorKind::ResizeNesw => VectorCursorKind::ResizeNesw,
        SystemCursorKind::ResizeNwse => VectorCursorKind::ResizeNwse,
        SystemCursorKind::Crosshair => VectorCursorKind::Crosshair,
        SystemCursorKind::NotAllowed => VectorCursorKind::NotAllowed,
        SystemCursorKind::Move => VectorCursorKind::Move,
        SystemCursorKind::Unknown => VectorCursorKind::Arrow,
    }
}
