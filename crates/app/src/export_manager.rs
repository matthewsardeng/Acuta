use crate::validate_reveal_folder_path;
use export::{
    clamp_gif_dimensions, export_project, ExportError, ExportPresetId, ExportProgress,
    ExportRequest, ExportStats, GifFps, UpscaleMode, DEFAULT_GIF_MAX_WIDTH,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use telemetry_format::ProjectFile;

const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(100);
const MAX_TRACKED_COMPLETED_PATHS: usize = 32;

#[derive(Debug, Clone, Deserialize)]
pub struct StartExportRequest {
    pub recording_folder: String,
    pub project: ProjectFile,
    pub preset: String,
    pub output_width: Option<u32>,
    pub output_height: Option<u32>,
    pub fps: Option<u32>,
    pub quality: Option<u32>,
    pub gif_max_width: Option<u32>,
    pub file_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportJobPhase {
    Idle,
    Running,
    Cancelling,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportJobStatus {
    pub job_id: u64,
    pub phase: ExportJobPhase,
    pub recording_folder: String,
    pub output_path: String,
    pub output_dir: String,
    pub file_name: String,
    pub preset: String,
    pub preset_label: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub frames_rendered: u64,
    pub frames_encoded: u64,
    pub total_frames: u64,
    pub progress_pct: f64,
    pub elapsed_ms: u64,
    pub eta_ms: Option<u64>,
    pub bytes_written: Option<u64>,
    pub has_audio: bool,
    pub audio_rnnoise_applied: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Default for ExportJobStatus {
    fn default() -> Self {
        Self {
            job_id: 0,
            phase: ExportJobPhase::Idle,
            recording_folder: String::new(),
            output_path: String::new(),
            output_dir: String::new(),
            file_name: String::new(),
            preset: ExportPresetId::Mp4Web.as_str().to_string(),
            preset_label: ExportPresetId::Mp4Web.spec().label.to_string(),
            width: 0,
            height: 0,
            fps: 0,
            frames_rendered: 0,
            frames_encoded: 0,
            total_frames: 0,
            progress_pct: 0.0,
            elapsed_ms: 0,
            eta_ms: None,
            bytes_written: None,
            has_audio: false,
            audio_rnnoise_applied: false,
            error: None,
        }
    }
}

pub fn exports_root(recordings_root: &Path) -> PathBuf {
    recordings_root.join("exports")
}

pub fn sanitize_export_stem(raw: &str) -> String {
    let trimmed = raw.trim();

    let mut out = String::with_capacity(trimmed.len().min(96));
    for ch in trimmed.chars() {
        if out.len() >= 96 {
            break;
        }
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | ' ') {
            out.push(ch);
        } else if ch == '.' {
            out.push('_');
        }
    }
    let clean = out.trim().trim_matches('_');
    if clean.is_empty() {
        "recording_export".to_string()
    } else {
        clean.replace(' ', "_")
    }
}

pub fn resolve_export_output_path(
    recording_dir: &Path,
    recordings_root: &Path,
    preset: ExportPresetId,
    custom_stem: Option<&str>,
) -> Result<PathBuf, String> {
    let out_dir = exports_root(recordings_root);
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("failed to create exports directory: {e}"))?;

    let ext = preset.spec().container_ext;
    let base_stem = match custom_stem.map(str::trim).filter(|s| !s.is_empty()) {
        Some(custom) => sanitize_export_stem(custom),
        None => {
            let rec_name = recording_dir
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "recording".to_string());
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() % 100_000)
                .unwrap_or(0);
            sanitize_export_stem(&format!("{rec_name}_{}_{stamp:05}", preset.as_str()))
        }
    };

    let candidate = out_dir.join(format!("{base_stem}.{ext}"));
    if !candidate.exists() {
        return Ok(candidate);
    }
    for suffix in 2u32..10_000 {
        let next = out_dir.join(format!("{base_stem}_{suffix}.{ext}"));
        if !next.exists() {
            return Ok(next);
        }
    }
    Err("unable to allocate unique export filename".to_string())
}

pub fn compute_eta_ms(frames_done: u64, total_frames: u64, elapsed_ms: u64) -> Option<u64> {
    if total_frames == 0 || frames_done == 0 || elapsed_ms < 200 {
        return None;
    }
    if frames_done >= total_frames {
        return Some(0);
    }
    let remaining = total_frames.saturating_sub(frames_done);
    let eta = ((elapsed_ms as f64) * (remaining as f64) / (frames_done as f64)).round();
    if eta.is_finite() && eta >= 0.0 {
        Some(eta as u64)
    } else {
        None
    }
}

pub fn compute_progress_pct(frames_done: u64, total_frames: u64) -> f64 {
    if total_frames == 0 {
        return 0.0;
    }
    ((frames_done as f64 / total_frames as f64) * 100.0).clamp(0.0, 100.0)
}

pub fn validate_reveal_export_path(
    target: &Path,
    recordings_root: &Path,
    tracked_outputs: &[PathBuf],
) -> Result<PathBuf, String> {
    if !target.exists() {
        return Err("export output path does not exist".to_string());
    }
    let canonical = target
        .canonicalize()
        .map_err(|e| format!("invalid export path: {e}"))?;

    let inside_exports = exports_root(recordings_root)
        .canonicalize()
        .map(|root| canonical.starts_with(root))
        .unwrap_or(false);
    let is_tracked = tracked_outputs.iter().any(|p| {
        p.canonicalize()
            .map(|c| c == canonical || c.parent() == Some(canonical.as_path()))
            .unwrap_or(false)
    });

    if !inside_exports && !is_tracked {
        return Err("refusing to open path outside exports directory".to_string());
    }
    Ok(canonical)
}

pub fn format_path_for_explorer(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        raw.into_owned()
    }
}

fn resolve_effective_dimensions_and_fps(
    preset: ExportPresetId,
    project: &ProjectFile,
    width_override: Option<u32>,
    height_override: Option<u32>,
    fps_override: Option<u32>,
    gif_max_width: Option<u32>,
) -> (u32, u32, u32) {
    let spec = preset.spec();
    let mut w = width_override
        .unwrap_or(project.export.resolution.width)
        .max(16);
    let mut h = height_override
        .unwrap_or(project.export.resolution.height)
        .max(16);
    let req_fps = fps_override.unwrap_or(project.export.fps).max(1);
    if preset == ExportPresetId::Gif {
        let max_w = gif_max_width
            .or(spec.default_max_width)
            .unwrap_or(DEFAULT_GIF_MAX_WIDTH);
        (w, h) = clamp_gif_dimensions(w, h, max_w);
        (w, h, GifFps::from_requested_fps(req_fps).nominal_fps())
    } else {
        (w & !1, h & !1, req_fps)
    }
}

struct ExportManagerInner {
    next_job_id: u64,
    status: ExportJobStatus,
    active_cancel: Option<Arc<AtomicBool>>,
    completed_paths: Vec<PathBuf>,
}

impl Default for ExportManagerInner {
    fn default() -> Self {
        Self {
            next_job_id: 1,
            status: ExportJobStatus::default(),
            active_cancel: None,
            completed_paths: Vec::new(),
        }
    }
}

#[derive(Default)]
pub struct ExportManager {
    inner: Mutex<ExportManagerInner>,
}

impl ExportManager {
    pub fn status(&self) -> ExportJobStatus {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status
            .clone()
    }

    pub fn validate_reveal_path(
        &self,
        target: &Path,
        recordings_root: &Path,
    ) -> Result<PathBuf, String> {
        let tracked = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .completed_paths
            .clone();
        validate_reveal_export_path(target, recordings_root, &tracked)
    }

    pub fn cancel<F>(&self, on_update: F) -> Result<ExportJobStatus, String>
    where
        F: Fn(ExportJobStatus),
    {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(ref flag) = guard.active_cancel else {
                return Err("no export is currently running".to_string());
            };
            flag.store(true, Ordering::SeqCst);
            if guard.status.phase == ExportJobPhase::Running {
                guard.status.phase = ExportJobPhase::Cancelling;
            }
            guard.status.clone()
        };
        on_update(snapshot.clone());
        Ok(snapshot)
    }

    pub fn start<F>(
        self: &Arc<Self>,
        req: StartExportRequest,
        recordings_root: &Path,
        on_update: F,
    ) -> Result<ExportJobStatus, String>
    where
        F: Fn(ExportJobStatus) + Send + Sync + 'static,
    {
        self.start_with_runner(req, recordings_root, on_update, |export_req, on_prog| {
            export_project(export_req, on_prog)
        })
    }

    pub(crate) fn start_with_runner<F, R>(
        self: &Arc<Self>,
        req: StartExportRequest,
        recordings_root: &Path,
        on_update: F,
        runner: R,
    ) -> Result<ExportJobStatus, String>
    where
        F: Fn(ExportJobStatus) + Send + Sync + 'static,
        R: FnOnce(
                &ExportRequest,
                &mut dyn FnMut(ExportProgress),
            ) -> Result<ExportStats, ExportError>
            + Send
            + 'static,
    {
        let valid_dir =
            validate_reveal_folder_path(Path::new(&req.recording_folder), recordings_root)?;
        let preset = ExportPresetId::from_str_id(&req.preset);
        let spec = preset.spec();
        let output_path = resolve_export_output_path(
            &valid_dir,
            recordings_root,
            preset,
            req.file_name.as_deref(),
        )?;
        let (eff_w, eff_h, eff_fps) = resolve_effective_dimensions_and_fps(
            preset,
            &req.project,
            req.output_width,
            req.output_height,
            req.fps,
            req.gif_max_width,
        );

        let cancel_flag = Arc::new(AtomicBool::new(false));
        let output_dir_str = output_path
            .parent()
            .map(format_path_for_explorer)
            .unwrap_or_default();
        let file_name_str = output_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();

        let initial_status = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if matches!(
                guard.status.phase,
                ExportJobPhase::Running | ExportJobPhase::Cancelling
            ) {
                return Err("an export is already in progress".to_string());
            }
            let job_id = guard.next_job_id;
            guard.next_job_id = guard.next_job_id.saturating_add(1);
            guard.active_cancel = Some(Arc::clone(&cancel_flag));
            guard.status = ExportJobStatus {
                job_id,
                phase: ExportJobPhase::Running,
                recording_folder: format_path_for_explorer(&valid_dir),
                output_path: format_path_for_explorer(&output_path),
                output_dir: output_dir_str,
                file_name: file_name_str,
                preset: preset.as_str().to_string(),
                preset_label: spec.label.to_string(),
                width: eff_w,
                height: eff_h,
                fps: eff_fps,
                frames_rendered: 0,
                frames_encoded: 0,
                total_frames: 0,
                progress_pct: 0.0,
                elapsed_ms: 0,
                eta_ms: None,
                bytes_written: None,
                has_audio: false,
                audio_rnnoise_applied: false,
                error: None,
            };
            guard.status.clone()
        };

        let mut export_req =
            ExportRequest::with_preset(valid_dir, req.project.clone(), output_path.clone(), preset);
        export_req.output_width = Some(eff_w);
        export_req.output_height = Some(eff_h);
        export_req.fps = Some(eff_fps);
        if preset == ExportPresetId::Gif {
            export_req.gif_max_width = req.gif_max_width.or(spec.default_max_width);
            if let Some(q) = req.quality {
                export_req.gif_quality = Some(q.clamp(1, 100) as u8);
            }
        } else {
            export_req.cq = req.quality;
        }
        export_req.upscale_mode = if req.project.zoom.auto.allow_upscaling {
            UpscaleMode::Fsr1EasuRcas
        } else {
            UpscaleMode::CatmullRom
        };
        export_req.cancel = Some(Arc::clone(&cancel_flag));

        let on_update = Arc::new(on_update);
        on_update(initial_status.clone());

        let mgr = Arc::clone(self);
        let job_id = initial_status.job_id;
        let on_update_worker = Arc::clone(&on_update);
        std::thread::Builder::new()
            .name(format!("recorder-export-{job_id}"))
            .spawn(move || {
                let mut last_emit = Instant::now() - PROGRESS_EMIT_INTERVAL;
                let mut progress_cb = |prog: ExportProgress| {
                    let now = Instant::now();
                    let is_edge = prog.frames_rendered <= 1
                        || prog.frames_encoded >= prog.total_frames
                        || now.duration_since(last_emit) >= PROGRESS_EMIT_INTERVAL;
                    if !is_edge {
                        return;
                    }
                    last_emit = now;

                    let effective_done = prog
                        .frames_encoded
                        .max(prog.frames_rendered.saturating_sub(3));
                    let pct = compute_progress_pct(effective_done, prog.total_frames);
                    let eta_ms = compute_eta_ms(effective_done, prog.total_frames, prog.elapsed_ms);

                    let snapshot = {
                        let mut guard = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.status.job_id != job_id {
                            return;
                        }
                        guard.status.frames_rendered = prog.frames_rendered;
                        guard.status.frames_encoded = prog.frames_encoded;
                        guard.status.total_frames = prog.total_frames;
                        guard.status.progress_pct = pct;
                        guard.status.elapsed_ms = prog.elapsed_ms;
                        guard.status.eta_ms = eta_ms;
                        guard.status.clone()
                    };
                    on_update_worker(snapshot);
                };

                let result = runner(&export_req, &mut progress_cb);
                if result.is_err() && output_path.exists() {
                    let _ = std::fs::remove_file(&output_path);
                }

                let final_snapshot = {
                    let mut guard = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                    guard.active_cancel = None;
                    match result {
                        Ok(stats) => {
                            guard.status.phase = ExportJobPhase::Completed;
                            guard.status.width = stats.width;
                            guard.status.height = stats.height;
                            guard.status.fps = stats.fps;
                            guard.status.total_frames = stats.total_frames;
                            guard.status.frames_rendered = stats.total_frames;
                            guard.status.frames_encoded = stats.frames_encoded;
                            guard.status.progress_pct = 100.0;
                            guard.status.elapsed_ms = stats.elapsed_ms;
                            guard.status.eta_ms = Some(0);
                            guard.status.bytes_written = Some(stats.bytes_written);
                            guard.status.has_audio = stats.has_audio;
                            guard.status.audio_rnnoise_applied = stats.audio_rnnoise_applied;
                            guard.status.error = None;
                            guard.completed_paths.push(stats.output_path);
                            if guard.completed_paths.len() > MAX_TRACKED_COMPLETED_PATHS {
                                guard.completed_paths.remove(0);
                            }
                        }
                        Err(ExportError::Cancelled) => {
                            guard.status.phase = ExportJobPhase::Cancelled;
                            guard.status.eta_ms = None;
                            guard.status.bytes_written = None;
                            guard.status.error = None;
                        }
                        Err(err) => {
                            guard.status.phase = ExportJobPhase::Failed;
                            guard.status.eta_ms = None;
                            guard.status.bytes_written = None;
                            guard.status.error = Some(err.to_string());
                        }
                    }
                    guard.status.clone()
                };
                on_update_worker(final_snapshot);
            })
            .map_err(|e| {
                let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                guard.active_cancel = None;
                guard.status.phase = ExportJobPhase::Failed;
                guard.status.error = Some(format!("failed to spawn export worker: {e}"));
                format!("failed to spawn export worker: {e}")
            })?;

        Ok(initial_status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "windows")]
    use std::sync::mpsc;

    fn make_temp_recording_root(tag: &str) -> (PathBuf, PathBuf) {
        let root =
            std::env::temp_dir().join(format!("recorder_export_mgr_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let rec = root.join("rec_2026-12-05_demo");
        std::fs::create_dir_all(&rec).expect("create rec");
        std::fs::write(rec.join("recording.json"), "{}").expect("write manifest");
        (root, rec)
    }

    #[test]
    fn sanitize_export_stem_strips_traversal_and_special_chars() {
        assert_eq!(
            sanitize_export_stem("../secret\\clip.mp4"),
            "secretclip_mp4"
        );
        assert_eq!(sanitize_export_stem("My Demo 01"), "My_Demo_01");
        assert_eq!(sanitize_export_stem("   ...   "), "recording_export");
    }

    #[test]
    fn resolve_export_output_path_avoids_collisions_inside_exports_root() {
        let (root, rec) = make_temp_recording_root("collision");
        let first =
            resolve_export_output_path(&rec, &root, ExportPresetId::Mp4Web, Some("demo")).unwrap();
        assert!(first.starts_with(exports_root(&root)));
        assert_eq!(first.file_name().unwrap(), "demo.mp4");
        std::fs::write(&first, b"existing").unwrap();

        let second =
            resolve_export_output_path(&rec, &root, ExportPresetId::Mp4Web, Some("demo")).unwrap();
        assert_eq!(second.file_name().unwrap(), "demo_2.mp4");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn validate_reveal_export_path_blocks_outside_paths() {
        let (root, _rec) = make_temp_recording_root("reveal");
        let exp_dir = exports_root(&root);
        std::fs::create_dir_all(&exp_dir).unwrap();
        let valid_file = exp_dir.join("clip.mp4");
        std::fs::write(&valid_file, b"ok").unwrap();

        let outside_file = std::env::temp_dir().join(format!("outside_{}.txt", std::process::id()));
        std::fs::write(&outside_file, b"nope").unwrap();

        assert!(validate_reveal_export_path(&valid_file, &root, &[]).is_ok());
        assert!(validate_reveal_export_path(&outside_file, &root, &[]).is_err());

        let _ = std::fs::remove_file(&outside_file);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn format_path_for_explorer_strips_windows_verbatim_prefix() {
        assert_eq!(
            format_path_for_explorer(Path::new(r"\\?\C:\Recordings\clip.mp4")),
            r"C:\Recordings\clip.mp4"
        );
        assert_eq!(
            format_path_for_explorer(Path::new(r"\\?\UNC\server\share\clip.mp4")),
            r"\\server\share\clip.mp4"
        );
        assert_eq!(
            format_path_for_explorer(Path::new(r"C:\Videos\clip.mp4")),
            r"C:\Videos\clip.mp4"
        );
    }

    #[test]
    fn eta_and_progress_math_handles_edge_cases() {
        assert_eq!(compute_eta_ms(0, 100, 1000), None);
        assert_eq!(compute_eta_ms(10, 100, 100), None);
        assert_eq!(compute_eta_ms(50, 100, 2000), Some(2000));
        assert_eq!(compute_eta_ms(100, 100, 4000), Some(0));
        assert!((compute_progress_pct(25, 100) - 25.0).abs() < 1e-6);
        assert_eq!(compute_progress_pct(150, 100), 100.0);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn background_export_runs_asynchronously_and_cancel_removes_partial_file() {
        let (root, rec) = make_temp_recording_root("cancel");
        let mgr = Arc::new(ExportManager::default());
        let (ev_tx, ev_rx) = mpsc::channel::<ExportJobStatus>();
        let (started_tx, started_rx) = mpsc::channel::<PathBuf>();

        let req = StartExportRequest {
            recording_folder: rec.to_string_lossy().into_owned(),
            project: ProjectFile::new(rec.to_string_lossy().into_owned()),
            preset: "web".to_string(),
            output_width: Some(1280),
            output_height: Some(720),
            fps: Some(30),
            quality: Some(20),
            gif_max_width: None,
            file_name: Some("partial_test".to_string()),
        };

        let initial = mgr
            .start_with_runner(
                req.clone(),
                &root,
                move |status| {
                    let _ = ev_tx.send(status);
                },
                move |export_req, on_prog| {
                    std::fs::write(&export_req.output_path, b"partial-mp4-bytes").unwrap();
                    let _ = started_tx.send(export_req.output_path.clone());
                    on_prog(ExportProgress {
                        frames_rendered: 10,
                        frames_encoded: 7,
                        total_frames: 100,
                        elapsed_ms: 500,
                    });

                    let flag = export_req.cancel.as_ref().unwrap();
                    let deadline = Instant::now() + Duration::from_secs(5);
                    while !flag.load(Ordering::SeqCst) {
                        if Instant::now() > deadline {
                            return Err(ExportError::Io("timed out waiting for cancel".into()));
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(ExportError::Cancelled)
                },
            )
            .expect("start background export");

        assert_eq!(initial.phase, ExportJobPhase::Running);
        let partial_path = started_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("worker started");
        assert!(
            partial_path.is_file(),
            "partial output should exist before cancel"
        );

        let busy_err =
            mgr.start_with_runner(req, &root, |_| {}, |_, _| Err(ExportError::Cancelled));
        assert!(busy_err.is_err());

        let cancelling = mgr.cancel(|_| {}).expect("cancel active job");
        assert_eq!(cancelling.phase, ExportJobPhase::Cancelling);

        let mut saw_cancelled = false;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Ok(ev) = ev_rx.recv_timeout(Duration::from_millis(100)) {
                if ev.phase == ExportJobPhase::Cancelled {
                    saw_cancelled = true;
                    break;
                }
            }
        }
        assert!(saw_cancelled, "expected Cancelled terminal event");
        assert!(
            !partial_path.exists(),
            "cancelled export must remove partial output file: {}",
            partial_path.display()
        );
        assert_eq!(mgr.status().phase, ExportJobPhase::Cancelled);

        let _ = std::fs::remove_dir_all(&root);
    }
}
