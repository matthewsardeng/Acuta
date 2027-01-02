mod diagnostics;
mod target;
mod video_worker;

pub use diagnostics::{DiagnosticsAccumulator, LiveDiagnostics};
pub use target::{
    build_dual_audio_config, format_recording_folder_name, validate_window_target_state,
    StartRecordingRequest, StartTargetRequest,
};

use crate::preflight::{query_available_disk_bytes, DISK_CRITICAL_BYTES};
use capture_win::{
    enumerate_displays, enumerate_windows, inspect_window_availability, inspect_window_security,
    windows_build_number, CaptureConfig, CaptureTarget,
};
use encode::DualAudioRecorder;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use target::{
    adapter_name_for_luid, clamp_even_rect, create_unique_recording_folder, resolve_target_metadata,
};
use telemetry_format::{
    EnvironmentMetadata, Marker, MarkerKind, RecordingManifest, RecordingSegment, SizePxManifest,
    VideoTrackMetadata,
};
use telemetry_win::{InputRecorder, InputRecorderConfig, PlatformInputRecorder};
use video_worker::{elapsed_us, spawn_video_worker, VideoWorkerConfig, VideoWorkerSummary};

#[derive(Debug, Clone, Default)]
pub struct SegmentTimeline {
    closed_segments: Vec<RecordingSegment>,
    active_start_us: Option<u64>,
    last_ts_us: u64,
}

impl SegmentTimeline {
    pub fn start(start_us: u64) -> Self {
        Self {
            closed_segments: Vec::new(),
            active_start_us: Some(start_us),
            last_ts_us: start_us,
        }
    }

    pub fn is_paused(&self) -> bool {
        self.active_start_us.is_none()
    }

    pub fn pause(&mut self, now_us: u64) -> bool {
        let Some(start) = self.active_start_us.take() else {
            return false;
        };
        let end = now_us.max(start).max(self.last_ts_us);
        self.last_ts_us = end;
        if end > start {
            self.closed_segments.push(RecordingSegment {
                start_us: start,
                end_us: end,
            });
        }
        true
    }

    pub fn resume(&mut self, now_us: u64) -> bool {
        if self.active_start_us.is_some() {
            return false;
        }
        let start = now_us.max(self.last_ts_us);
        self.last_ts_us = start;
        self.active_start_us = Some(start);
        true
    }

    pub fn finish(&mut self, now_us: u64) -> Vec<RecordingSegment> {
        if let Some(start) = self.active_start_us.take() {
            let end = now_us.max(start).max(self.last_ts_us);
            self.last_ts_us = end;
            if end > start {
                self.closed_segments.push(RecordingSegment {
                    start_us: start,
                    end_us: end,
                });
            }
        }
        self.closed_segments.clone()
    }

    pub fn active_duration_us(&self, now_us: u64) -> u64 {
        let closed: u64 = self
            .closed_segments
            .iter()
            .map(|s| s.end_us.saturating_sub(s.start_us))
            .sum();
        match self.active_start_us {
            Some(start) => closed.saturating_add(now_us.saturating_sub(start)),
            None => closed,
        }
    }

    pub fn segment_count(&self) -> usize {
        self.closed_segments.len() + usize::from(self.active_start_us.is_some())
    }

    pub fn snapshot_segments(&self, now_us: u64) -> Vec<RecordingSegment> {
        let mut out = self.closed_segments.clone();
        if let Some(start) = self.active_start_us {
            let end = now_us.max(start).max(self.last_ts_us);
            if end > start {
                out.push(RecordingSegment {
                    start_us: start,
                    end_us: end,
                });
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecordingPhase {
    Idle,
    Recording,
    Paused,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordingStatusPayload {
    pub phase: RecordingPhase,
    pub elapsed_ms: u64,
    pub segment_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_stop_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostics: Option<LiveDiagnostics>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletedRecording {
    pub folder: String,
    pub manifest_path: String,
    pub video_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry_path: Option<String>,
    pub segments: Vec<RecordingSegment>,
    pub active_duration_ms: u64,
    pub frames_encoded: u64,
    pub dropped_frames: u64,
    pub audio_tracks: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

struct ActiveSession {
    folder: PathBuf,
    qpc_freq: u64,
    t0_qpc: u64,
    timeline: SegmentTimeline,
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    auto_stop_reason: Arc<Mutex<Option<String>>>,
    diagnostics: Arc<Mutex<DiagnosticsAccumulator>>,
    checkpoint_manifest: Arc<Mutex<Option<RecordingManifest>>>,
    video_thread: Option<JoinHandle<Result<VideoWorkerSummary, String>>>,
    audio: Option<DualAudioRecorder>,
    warnings: Vec<String>,
    telemetry: Option<PlatformInputRecorder>,
    manifest: RecordingManifest,
}

impl ActiveSession {
    fn elapsed_us(&self) -> u64 {
        elapsed_us(self.t0_qpc, self.qpc_freq)
    }
}

#[derive(Default)]
pub struct RecordingManager {
    active: Mutex<Option<ActiveSession>>,
}

impl RecordingManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn phase(&self) -> RecordingPhase {
        let guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_ref() {
            None => RecordingPhase::Idle,
            Some(s) if s.timeline.is_paused() => RecordingPhase::Paused,
            Some(_) => RecordingPhase::Recording,
        }
    }

    pub fn status(&self) -> RecordingStatusPayload {
        let guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_ref() {
            None => RecordingStatusPayload {
                phase: RecordingPhase::Idle,
                elapsed_ms: 0,
                segment_count: 0,
                folder: None,
                auto_stop_reason: None,
                warnings: Vec::new(),
                diagnostics: None,
            },
            Some(s) => {
                let now_us = s.elapsed_us();
                let reason = s.auto_stop_reason.lock().ok().and_then(|r| r.clone());
                let diagnostics = s.diagnostics.lock().ok().map(|d| d.snapshot(now_us));
                RecordingStatusPayload {
                    phase: if s.timeline.is_paused() {
                        RecordingPhase::Paused
                    } else {
                        RecordingPhase::Recording
                    },
                    elapsed_ms: s.timeline.active_duration_us(now_us) / 1_000,
                    segment_count: s.timeline.segment_count(),
                    folder: Some(s.folder.to_string_lossy().into_owned()),
                    auto_stop_reason: reason,
                    warnings: s.warnings.clone(),
                    diagnostics,
                }
            }
        }
    }

    pub fn start(
        &self,
        req: StartRecordingRequest,
        recordings_root: &Path,
    ) -> Result<RecordingStatusPayload, String> {
        {
            let guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
            if guard.is_some() {
                return Err("a recording session is already active".to_string());
            }
        }

        if let Ok(free) = query_available_disk_bytes(recordings_root) {
            if free < DISK_CRITICAL_BYTES {
                return Err(format!(
                    "critically low disk space ({} MiB free); free disk space before recording",
                    free / (1024 * 1024)
                ));
            }
        }

        if let StartTargetRequest::Window { hwnd } = req.target {
            validate_window_target_state(
                inspect_window_availability(hwnd),
                inspect_window_security(hwnd),
            )?;
        }

        let displays = enumerate_displays()?;
        let windows = if matches!(req.target, StartTargetRequest::Window { .. }) {
            enumerate_windows().unwrap_or_default()
        } else {
            Vec::new()
        };

        let resolved = resolve_target_metadata(&req.target, &displays, &windows)?;
        let target_window_hwnd = match resolved.capture_target {
            CaptureTarget::Window { hwnd } => Some(hwnd as usize as u64),
            _ => None,
        };
        let mut cap_cfg = match resolved.capture_target {
            CaptureTarget::Display { display_id } => CaptureConfig::for_display(display_id),
            CaptureTarget::Window { hwnd } => CaptureConfig::for_window(hwnd),
            CaptureTarget::Region { rect_px } => {
                CaptureConfig::for_region(clamp_even_rect(rect_px))
            }
        };
        cap_cfg.fps_cap = req.fps_cap;
        cap_cfg.exclude_cursor = !req.include_cursor_for_debug;

        let folder = create_unique_recording_folder(recordings_root)?;
        let video_path = folder.join("screen.mp4");

        let stop_flag = Arc::new(AtomicBool::new(false));
        let paused_flag = Arc::new(AtomicBool::new(false));
        let auto_stop_reason = Arc::new(Mutex::new(None::<String>));
        let diagnostics = Arc::new(Mutex::new(DiagnosticsAccumulator::new(
            "initializing",
            false,
            req.fps_cap.unwrap_or(resolved.default_fps).max(1.0),
        )));
        let checkpoint_manifest = Arc::new(Mutex::new(None::<RecordingManifest>));

        let (video_thread, init) = spawn_video_worker(VideoWorkerConfig {
            cap_cfg,
            folder: folder.clone(),
            video_path,
            fps_cap: req.fps_cap,
            default_fps: resolved.default_fps,
            quality_mode: req.quality_mode,
            adapter_luid: resolved.adapter_luid,
            stop_flag: Arc::clone(&stop_flag),
            paused_flag: Arc::clone(&paused_flag),
            auto_stop_reason: Arc::clone(&auto_stop_reason),
            diagnostics: Arc::clone(&diagnostics),
            checkpoint_manifest: Arc::clone(&checkpoint_manifest),
        })?;

        let freq = init.qpc_freq;
        let t0_qpc = init.t0_qpc;

        let (audio, warnings) = match build_dual_audio_config(&req, &folder, t0_qpc, freq) {
            Some(audio_cfg) => {
                let outcome = DualAudioRecorder::start_best_effort(audio_cfg);
                (outcome.recorder, outcome.warnings)
            }
            None => (None, Vec::new()),
        };

        let telemetry = {
            let mut tel_cfg = InputRecorderConfig::new(folder.join("telemetry.bin"), freq, t0_qpc);
            tel_cfg.focus.target_window_hwnd = target_window_hwnd;
            let mut rec = PlatformInputRecorder::new(tel_cfg);
            rec.start().ok().map(|()| rec)
        };

        let mut manifest = RecordingManifest::new(freq, t0_qpc);
        let mut target_manifest = resolved.target_manifest;
        target_manifest.output_size_px = SizePxManifest {
            width: init.enc_w,
            height: init.enc_h,
        };
        manifest.target = Some(target_manifest);
        let initial_telemetry = diagnostics
            .lock()
            .ok()
            .map(|d| d.to_manifest_telemetry(0, false));
        manifest.video = Some(VideoTrackMetadata {
            file: "screen.mp4".to_string(),
            codec: init.codec,
            chroma: init.chroma,
            width: init.enc_w,
            height: init.enc_h,
            fps_cap: req.fps_cap,
            vfr: true,
            color_space: "bt709_limited".to_string(),
            dropped_frames: 0,
            encoder_telemetry: initial_telemetry,
        });
        manifest.environment = Some(EnvironmentMetadata {
            encoder_used: init.encoder_used,
            gpu_name: adapter_name_for_luid(resolved.adapter_luid),
            os_build: windows_build_number(),
        });

        let _ = manifest.write_to_file(&folder.join("recording.json"));
        if let Ok(mut slot) = checkpoint_manifest.lock() {
            *slot = Some(manifest.clone());
        }

        let session = ActiveSession {
            folder,
            qpc_freq: freq,
            t0_qpc,
            timeline: SegmentTimeline::start(0),
            stop_flag,
            paused_flag,
            auto_stop_reason,
            diagnostics,
            checkpoint_manifest,
            video_thread: Some(video_thread),
            audio,
            warnings,
            telemetry,
            manifest,
        };

        let mut guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(session);
        drop(guard);

        Ok(self.status())
    }

    fn set_paused(&self, pause: bool) -> Result<RecordingStatusPayload, String> {
        {
            let mut guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
            let session = guard.as_mut().ok_or_else(|| {
                if pause {
                    "no active recording to pause".to_string()
                } else {
                    "no active recording to resume".to_string()
                }
            })?;
            let now_us = session.elapsed_us();
            let transitioned = if pause {
                session.timeline.pause(now_us)
            } else {
                session.timeline.resume(now_us)
            };
            if transitioned {
                session.paused_flag.store(pause, Ordering::Release);
                if let Some(ref audio) = session.audio {
                    audio.set_paused(pause);
                }
                if let Some(ref telemetry) = session.telemetry {
                    let _ = telemetry.emit_marker(Marker {
                        kind: if pause {
                            MarkerKind::Pause
                        } else {
                            MarkerKind::Resume
                        },
                        metadata: BTreeMap::new(),
                    });
                }
                if let Ok(mut slot) = session.checkpoint_manifest.lock() {
                    if let Some(ref mut m) = *slot {
                        m.segments = session.timeline.snapshot_segments(now_us);
                        if pause {
                            let _ = m.write_to_file(&session.folder.join("recording.json"));
                        }
                    }
                }
            }
        }
        Ok(self.status())
    }

    pub fn pause(&self) -> Result<RecordingStatusPayload, String> {
        self.set_paused(true)
    }

    pub fn resume(&self) -> Result<RecordingStatusPayload, String> {
        self.set_paused(false)
    }

    pub fn mark_zoom_moment(&self) -> Result<u64, String> {
        let guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        let session = guard
            .as_ref()
            .ok_or_else(|| "no active recording to mark zoom".to_string())?;
        if session.paused_flag.load(Ordering::Acquire) {
            return Err("cannot mark zoom while recording is paused".to_string());
        }
        let now_us = session.elapsed_us();
        let active_us = session.timeline.active_duration_us(now_us);
        if let Some(ref telemetry) = session.telemetry {
            telemetry
                .emit_marker(Marker {
                    kind: MarkerKind::ZoomMark,
                    metadata: BTreeMap::new(),
                })
                .map_err(|e| format!("failed to write zoom mark marker: {e}"))?;
        }
        Ok(active_us)
    }

    pub fn emit_shortcut_cap(&self, label: String) -> Result<u64, String> {
        let trimmed = label.trim();
        if trimmed.is_empty() {
            return Err("shortcut label cannot be empty".to_string());
        }
        let guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        let session = guard
            .as_ref()
            .ok_or_else(|| "no active recording for shortcut cap".to_string())?;
        if session.paused_flag.load(Ordering::Acquire) {
            return Err("cannot emit shortcut cap while recording is paused".to_string());
        }
        let active_us = session.timeline.active_duration_us(session.elapsed_us());
        if let Some(ref telemetry) = session.telemetry {
            let mut metadata = BTreeMap::new();
            metadata.insert(
                "label".to_string(),
                telemetry_format::MarkerValue::Text(trimmed.to_string()),
            );
            telemetry
                .emit_marker(Marker {
                    kind: MarkerKind::ShortcutCap,
                    metadata,
                })
                .map_err(|e| format!("failed to write shortcut cap marker: {e}"))?;
        }
        Ok(active_us)
    }

    pub fn stop(&self) -> Result<CompletedRecording, String> {
        let mut session = {
            let mut guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .take()
                .ok_or_else(|| "no active recording to stop".to_string())?
        };

        let now_us = session.elapsed_us();
        let segments = session.timeline.finish(now_us);
        let active_duration_us = session.timeline.active_duration_us(now_us);
        let active_duration_ms = active_duration_us / 1_000;

        session.stop_flag.store(true, Ordering::Release);

        let has_telemetry = if let Some(mut telemetry) = session.telemetry.take() {
            let _ = telemetry.stop();
            session.folder.join("telemetry.bin").is_file()
        } else {
            false
        };

        let video_summary = match session.video_thread.take() {
            Some(handle) => handle
                .join()
                .map_err(|_| "video recording thread panicked".to_string())??,
            None => return Err("video thread missing".to_string()),
        };

        let final_telemetry = session
            .diagnostics
            .lock()
            .ok()
            .map(|d| d.to_manifest_telemetry(active_duration_us, true));
        let total_dropped_frames = final_telemetry
            .as_ref()
            .map(|t| {
                t.capture_dropped_frames
                    .saturating_add(t.encoder_dropped_frames)
            })
            .unwrap_or(video_summary.capture_dropped_frames);

        session.manifest.segments = segments.clone();
        if let Some(ref mut video) = session.manifest.video {
            video.dropped_frames = total_dropped_frames;
            video.encoder_telemetry = final_telemetry;
        }

        let manifest_path = session.folder.join("recording.json");
        let mut warnings = session.warnings;
        let audio_tracks = if let Some(audio) = session.audio.take() {
            let (tracks, audio_warnings) = audio
                .stop_best_effort_and_record_manifest(&mut session.manifest, Some(&manifest_path))
                .map_err(|e| format!("audio finalize failed: {e}"))?;
            warnings.extend(audio_warnings);
            tracks.len()
        } else {
            session
                .manifest
                .write_to_file(&manifest_path)
                .map_err(|e| format!("write recording.json failed: {e}"))?;
            0
        };

        Ok(CompletedRecording {
            folder: session.folder.to_string_lossy().into_owned(),
            manifest_path: manifest_path.to_string_lossy().into_owned(),
            video_path: session
                .folder
                .join("screen.mp4")
                .to_string_lossy()
                .into_owned(),
            telemetry_path: has_telemetry.then(|| {
                session
                    .folder
                    .join("telemetry.bin")
                    .to_string_lossy()
                    .into_owned()
            }),
            segments,
            active_duration_ms,
            frames_encoded: video_summary.encode_stats.frames_encoded,
            dropped_frames: total_dropped_frames,
            audio_tracks,
            stop_reason: video_summary.auto_stop_reason,
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_timeline_produces_clean_non_overlapping_segments_across_pause_resume() {
        let mut tl = SegmentTimeline::start(0);
        assert!(!tl.is_paused());
        assert_eq!(tl.active_duration_us(5_000_000), 5_000_000);
        assert_eq!(tl.segment_count(), 1);

        assert!(tl.pause(5_000_000));
        assert!(tl.is_paused());
        assert!(!tl.pause(6_000_000));
        assert_eq!(tl.active_duration_us(9_000_000), 5_000_000);

        assert!(tl.resume(10_000_000));
        assert!(!tl.is_paused());
        assert!(!tl.resume(11_000_000));
        assert_eq!(tl.segment_count(), 2);
        assert_eq!(tl.active_duration_us(13_000_000), 8_000_000);

        assert!(tl.pause(14_000_000));
        assert!(tl.resume(20_000_000));
        let segs = tl.finish(25_000_000);
        assert_eq!(
            segs,
            vec![
                RecordingSegment {
                    start_us: 0,
                    end_us: 5_000_000
                },
                RecordingSegment {
                    start_us: 10_000_000,
                    end_us: 14_000_000
                },
                RecordingSegment {
                    start_us: 20_000_000,
                    end_us: 25_000_000
                },
            ]
        );
        assert_eq!(tl.active_duration_us(30_000_000), 14_000_000);
    }

    #[test]
    fn segment_timeline_stop_while_paused_does_not_add_empty_tail_segment() {
        let mut tl = SegmentTimeline::start(1_000);
        assert!(tl.pause(4_000));
        let segs = tl.finish(9_000);
        assert_eq!(
            segs,
            vec![RecordingSegment {
                start_us: 1_000,
                end_us: 4_000
            }]
        );
    }
}
