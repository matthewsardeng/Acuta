use super::diagnostics::DiagnosticsAccumulator;
use super::target::even_floor;
use crate::preflight::{query_available_disk_bytes, DISK_CRITICAL_BYTES};
use capture_win::{
    create_capture_source, qpc_delta_to_us, qpc_freq, qpc_now, CaptureConfig, CaptureError,
    CaptureSource, CapturedFrameView,
};
#[cfg(not(target_os = "windows"))]
use encode::{EncodeConfig, EncodeStats, FfmpegVideoEncoder, QualityMode};
#[cfg(target_os = "windows")]
use encode::{EncodeConfig, EncodeStats, FfmpegVideoEncoder, QualityMode, VideoEncoder};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use telemetry_format::RecordingManifest;

pub(super) fn elapsed_us(t0_qpc: u64, freq: u64) -> u64 {
    qpc_delta_to_us(qpc_now().saturating_sub(t0_qpc as i64), freq)
}

pub(super) struct VideoWorkerConfig {
    pub cap_cfg: CaptureConfig,
    pub folder: PathBuf,
    pub video_path: PathBuf,
    pub fps_cap: Option<f64>,
    pub default_fps: f64,
    pub quality_mode: QualityMode,
    pub adapter_luid: Option<(i32, u32)>,
    pub stop_flag: Arc<AtomicBool>,
    pub paused_flag: Arc<AtomicBool>,
    pub auto_stop_reason: Arc<Mutex<Option<String>>>,
    pub diagnostics: Arc<Mutex<DiagnosticsAccumulator>>,
    pub checkpoint_manifest: Arc<Mutex<Option<RecordingManifest>>>,
}

#[derive(Debug)]
pub(super) struct VideoWorkerInit {
    pub qpc_freq: u64,
    pub t0_qpc: u64,
    pub enc_w: u32,
    pub enc_h: u32,
    pub codec: String,
    pub chroma: String,
    pub encoder_used: String,
}

pub(super) struct VideoWorkerSummary {
    pub encode_stats: EncodeStats,
    pub capture_dropped_frames: u64,
    pub auto_stop_reason: Option<String>,
}

fn flush_manifest_checkpoint(
    diagnostics: &Mutex<DiagnosticsAccumulator>,
    checkpoint_manifest: &Mutex<Option<RecordingManifest>>,
    manifest_path: &Path,
    now_us: u64,
    cap_dropped: u64,
    enc_stats: EncodeStats,
) {
    let telemetry = diagnostics.lock().ok().map(|mut d| {
        d.sync_idle(now_us, cap_dropped, enc_stats);
        d.to_manifest_telemetry(now_us, false)
    });
    if let (Some(telem), Ok(mut m_guard)) = (telemetry, checkpoint_manifest.lock()) {
        if let Some(ref mut m) = *m_guard {
            if let Some(ref mut v) = m.video {
                v.dropped_frames = telem
                    .capture_dropped_frames
                    .saturating_add(telem.encoder_dropped_frames);
                v.encoder_telemetry = Some(telem);
            }
            let _ = m.write_to_file(manifest_path);
        }
    }
}

pub(super) fn spawn_video_worker(
    cfg: VideoWorkerConfig,
) -> Result<
    (
        JoinHandle<Result<VideoWorkerSummary, String>>,
        VideoWorkerInit,
    ),
    String,
> {
    let (init_tx, init_rx) = std::sync::mpsc::channel::<Result<VideoWorkerInit, String>>();

    let video_thread = thread::Builder::new()
        .name("recorder-video".to_string())
        .spawn(move || -> Result<VideoWorkerSummary, String> {
            let mut source = match create_capture_source(cfg.cap_cfg) {
                Ok(s) => s,
                Err(e) => {
                    let msg = format!("capture init: {e}");
                    let _ = init_tx.send(Err(msg.clone()));
                    return Err(msg);
                }
            };
            if let Err(e) = source.start() {
                let msg = format!("capture start failed: {e}");
                let _ = init_tx.send(Err(msg.clone()));
                return Err(msg);
            }

            let cap_meta = source.metadata().clone();
            let enc_w = even_floor(cap_meta.output_width);
            let enc_h = even_floor(cap_meta.output_height);
            let target_fps = cfg.fps_cap.unwrap_or(cfg.default_fps).max(1.0);

            let mut enc_cfg = match cfg.quality_mode {
                QualityMode::Standard => {
                    EncodeConfig::standard(enc_w, enc_h, target_fps, cfg.video_path)
                }
                QualityMode::Pristine => {
                    EncodeConfig::pristine(enc_w, enc_h, target_fps, cfg.video_path)
                }
            };
            enc_cfg.adapter_luid = cfg.adapter_luid;

            let capture_device = {
                #[cfg(target_os = "windows")]
                {
                    source.d3d11_device_and_context()
                }
                #[cfg(not(target_os = "windows"))]
                {
                    None
                }
            };
            let mut encoder = match FfmpegVideoEncoder::open(enc_cfg, capture_device) {
                Ok(enc) => enc,
                Err(err) => {
                    let _ = source.stop();
                    let msg = format!("video encoder init failed: {err}");
                    let _ = init_tx.send(Err(msg.clone()));
                    return Err(msg);
                }
            };

            let initial_enc_stats = encoder.stats();
            let worker_qpc_freq = cap_meta.qpc_freq.max(qpc_freq());
            let worker_t0_qpc = cap_meta.t0_qpc;
            if let Ok(mut d) = cfg.diagnostics.lock() {
                *d = DiagnosticsAccumulator::new(
                    encoder.backend().ffmpeg_name(),
                    initial_enc_stats.zero_copy_d3d11,
                    target_fps,
                );
            }

            let init_info = VideoWorkerInit {
                qpc_freq: worker_qpc_freq,
                t0_qpc: worker_t0_qpc,
                enc_w,
                enc_h,
                codec: encoder.codec().as_str().to_string(),
                chroma: encoder.chroma().as_str().to_string(),
                encoder_used: encoder.backend().ffmpeg_name().to_string(),
            };
            if init_tx.send(Ok(init_info)).is_err() {
                let _ = source.stop();
                let _ = encoder.finish();
                return Err("session aborted during startup".to_string());
            }

            let manifest_path = cfg.folder.join("recording.json");
            let mut last_flush = Instant::now();
            let mut last_disk_check = Instant::now();
            let mut auto_reason: Option<String> = None;

            while !cfg.stop_flag.load(Ordering::Acquire) {
                match source.next_frame(Duration::from_millis(25)) {
                    Ok(Some(frame)) => {
                        if cfg.paused_flag.load(Ordering::Acquire) {
                            continue;
                        }
                        let meta = frame.metadata();
                        let enc_start = Instant::now();
                        #[cfg(target_os = "windows")]
                        let enc_res = encoder.encode_frame(frame.texture(), meta.timestamp_us);
                        #[cfg(not(target_os = "windows"))]
                        let enc_res = encoder.encode_bgra_bytes(
                            frame.bgra_bytes(),
                            frame.row_pitch(),
                            meta.timestamp_us,
                        );
                        if let Err(err) = enc_res {
                            if let Ok(mut d) = cfg.diagnostics.lock() {
                                d.record_encoder_drop(
                                    meta.timestamp_us,
                                    source.stats().frames_dropped,
                                );
                            }
                            auto_reason = Some(format!("encoder error: {err}"));
                            break;
                        }
                        let encode_latency_ms = enc_start.elapsed().as_secs_f64() * 1_000.0;
                        let cap_dropped = source.stats().frames_dropped;
                        let enc_stats = encoder.stats();
                        if let Ok(mut d) = cfg.diagnostics.lock() {
                            d.record_encoded_frame(
                                meta.timestamp_us,
                                encode_latency_ms,
                                cap_dropped,
                                enc_stats,
                            );
                        }
                    }
                    Ok(None) => {
                        let now_us = elapsed_us(worker_t0_qpc, worker_qpc_freq);
                        let cap_dropped = source.stats().frames_dropped;
                        let enc_stats = encoder.stats();
                        if let Ok(mut d) = cfg.diagnostics.lock() {
                            d.sync_idle(now_us, cap_dropped, enc_stats);
                        }
                    }
                    Err(CaptureError::TargetClosed) => {
                        auto_reason = Some("Target window was closed.".to_string());
                        break;
                    }
                    Err(err) => {
                        auto_reason = Some(format!("capture stopped: {err}"));
                        break;
                    }
                }

                if last_flush.elapsed() >= Duration::from_secs(1) {
                    last_flush = Instant::now();
                    let _ = encoder.flush_fragment();
                    flush_manifest_checkpoint(
                        &cfg.diagnostics,
                        &cfg.checkpoint_manifest,
                        &manifest_path,
                        elapsed_us(worker_t0_qpc, worker_qpc_freq),
                        source.stats().frames_dropped,
                        encoder.stats(),
                    );
                }

                if last_disk_check.elapsed() >= Duration::from_secs(5) {
                    last_disk_check = Instant::now();
                    if let Ok(free) = query_available_disk_bytes(&cfg.folder) {
                        if free < DISK_CRITICAL_BYTES {
                            auto_reason = Some(
                                "Recording stopped automatically: disk free space reached critical reserve."
                                    .to_string(),
                            );
                            break;
                        }
                    }
                }
            }

            if let Some(ref reason) = auto_reason {
                if let Ok(mut slot) = cfg.auto_stop_reason.lock() {
                    *slot = Some(reason.clone());
                }
            }

            let cap_stats = source.stats();
            let _ = source.stop();
            let encode_stats = encoder
                .finish()
                .map_err(|e| format!("video encoder finish failed: {e}"))?;

            let end_us = elapsed_us(worker_t0_qpc, worker_qpc_freq);
            if let Ok(mut d) = cfg.diagnostics.lock() {
                d.sync_idle(end_us, cap_stats.frames_dropped, encode_stats);
            }

            Ok(VideoWorkerSummary {
                encode_stats,
                capture_dropped_frames: cap_stats.frames_dropped,
                auto_stop_reason: auto_reason,
            })
        })
        .map_err(|e| format!("failed to spawn video worker: {e}"))?;

    match init_rx.recv() {
        Ok(Ok(info)) => Ok((video_thread, info)),
        Ok(Err(err)) => {
            let _ = video_thread.join();
            Err(err)
        }
        Err(_) => {
            let _ = video_thread.join();
            Err("video worker exited before completing initialization".to_string())
        }
    }
}
