use crate::app_state::{
    build_first_run_guidance, pause_recording_blocking, resume_recording_blocking,
    start_recording_blocking, stop_recording_blocking, updater_pubkey_configured,
    validate_reveal_folder_path, AppState, CaptureSourcesSnapshot, EncoderProfileSummary,
    FirstRunGuidance, PreflightRequest, SettingsResponse, UpdateCheckResult,
};
use crate::debug_viewer;
use crate::export_manager;
use crate::hotkey::{AppSettings, CapturePreferences};
use crate::preflight::{build_preflight_report, query_available_disk_bytes, PreflightReport};
use crate::project_store;
use crate::proxy;
use crate::session::{
    CompletedRecording, RecordingStatusPayload, StartRecordingRequest, StartTargetRequest,
};
use crate::windows::{
    apply_capture_exclusion, begin_native_window_drag, clamp_capture_window_height,
    finish_region_selection, handle_capture_bar_close, layout_recording_pill, move_window_by_delta,
    open_editor_window_blocking, open_region_overlay_blocking,
    open_telemetry_debug_viewer_blocking, restore_main_window, VibrancyMode, CAPTURE_WINDOW_WIDTH,
    MAIN_WINDOW_LABEL, RECORDING_PILL_LABEL, REGION_OVERLAY_LABEL,
};
use capture_win::{
    enumerate_audio_devices, enumerate_displays, enumerate_windows, inspect_window_availability,
    inspect_window_security, monitor_for_single_monitor_region, AudioCaptureKind, RectPx,
};
use std::path::Path;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_updater::UpdaterExt;

async fn run_blocking<T: Send + 'static>(
    task_name: &'static str,
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("{task_name} task failed: {e}"))?
}

#[tauri::command]
pub(crate) fn health_check() -> &'static str {
    "ok"
}

#[tauri::command]
pub(crate) fn vibrancy_mode(
    window: WebviewWindow,
    state: tauri::State<'_, AppState>,
) -> VibrancyMode {
    match window.label() {
        MAIN_WINDOW_LABEL | RECORDING_PILL_LABEL | REGION_OVERLAY_LABEL => VibrancyMode::None,
        _ => state.framed_vibrancy(),
    }
}

#[tauri::command]
pub(crate) fn resize_capture_window(window: WebviewWindow, height: f64) -> Result<(), String> {
    let clamped = clamp_capture_window_height(height);
    window
        .set_size(tauri::LogicalSize::new(CAPTURE_WINDOW_WIDTH, clamped))
        .map_err(|e| format!("failed to resize capture window: {e}"))
}

#[tauri::command]
pub(crate) fn minimize_capture_window(window: WebviewWindow) -> Result<(), String> {
    window
        .minimize()
        .map_err(|e| format!("failed to minimize capture window: {e}"))
}

#[tauri::command]
pub(crate) fn close_capture_window(app: AppHandle) {
    handle_capture_bar_close(&app);
}

#[tauri::command]
pub(crate) fn show_capture_bar(app: AppHandle) {
    restore_main_window(&app);
}

#[tauri::command]
pub(crate) fn start_window_drag(window: WebviewWindow) -> Result<bool, String> {
    begin_native_window_drag(&window)
}

#[tauri::command]
pub(crate) fn move_window_by(window: WebviewWindow, dx: f64, dy: f64) -> Result<(), String> {
    move_window_by_delta(&window, dx, dy)
}

#[tauri::command]
pub(crate) async fn quit_app(app: AppHandle) {
    let app_for_stop = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        if let Some(st) = app_for_stop.try_state::<AppState>() {
            st.stop_recording_if_active();
        }
    })
    .await;
    app.exit(0);
}

#[tauri::command]
pub(crate) fn list_capture_sources() -> Result<CaptureSourcesSnapshot, String> {
    let displays = enumerate_displays()?;
    let windows = enumerate_windows().unwrap_or_default();
    let mic_devices = enumerate_audio_devices(AudioCaptureKind::Microphone).unwrap_or_default();
    let system_devices =
        enumerate_audio_devices(AudioCaptureKind::SystemLoopback).unwrap_or_default();
    Ok(CaptureSourcesSnapshot {
        displays,
        windows,
        mic_devices,
        system_devices,
    })
}

#[tauri::command]
pub(crate) fn get_encoder_profile(state: tauri::State<'_, AppState>) -> EncoderProfileSummary {
    let guard = state
        .encoder_profile
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    match guard.as_ref() {
        None => EncoderProfileSummary {
            ready: false,
            best_standard_backend: None,
            best_standard_fps_1080p: None,
            pristine_available: false,
        },
        Some(profile) => {
            let best = profile.best_standard();
            EncoderProfileSummary {
                ready: true,
                best_standard_backend: best.map(|b| b.backend.ffmpeg_name().to_string()),
                best_standard_fps_1080p: best.map(|b| b.measured_fps),
                pristine_available: profile.best_pristine().is_some(),
            }
        }
    }
}

#[tauri::command]
pub(crate) fn check_preflight(
    req: PreflightRequest,
    state: tauri::State<'_, AppState>,
) -> Result<PreflightReport, String> {
    let recordings_dir = state.recordings_dir();
    let free_bytes = query_available_disk_bytes(&recordings_dir).unwrap_or(u64::MAX);

    let displays = enumerate_displays().unwrap_or_default();
    let windows = if matches!(req.target, StartTargetRequest::Window { .. }) {
        enumerate_windows().unwrap_or_default()
    } else {
        Vec::new()
    };

    let (target_display, width, height, window_sec, window_avail) = match &req.target {
        StartTargetRequest::Display { display_id } => {
            let d = displays
                .iter()
                .find(|d| d.id.eq_ignore_ascii_case(display_id))
                .or_else(|| displays.first());
            let (w, h) = d
                .map(|d| (d.bounds_px.width, d.bounds_px.height))
                .unwrap_or((1920, 1080));
            (d, w, h, None, None)
        }
        StartTargetRequest::Window { hwnd } => {
            let win = windows.iter().find(|w| w.hwnd == *hwnd);
            let d = win
                .and_then(|w| w.monitor_id.as_deref())
                .and_then(|mid| displays.iter().find(|d| d.id.eq_ignore_ascii_case(mid)))
                .or_else(|| displays.first());
            let (w, h) = win
                .map(|w| (w.bounds_px.width, w.bounds_px.height))
                .unwrap_or((1920, 1080));
            (
                d,
                w,
                h,
                Some(inspect_window_security(*hwnd)),
                Some(inspect_window_availability(*hwnd)),
            )
        }
        StartTargetRequest::Region { rect_px } => {
            let d =
                monitor_for_single_monitor_region(&displays, *rect_px).or_else(|| displays.first());
            (d, rect_px.width.max(16), rect_px.height.max(16), None, None)
        }
    };

    let native_fps = target_display
        .map(|d| d.refresh_hz.as_hz().max(60.0))
        .unwrap_or(60.0);
    let target_fps = req.fps_cap.unwrap_or(native_fps).max(1.0);

    let profile_guard = state
        .encoder_profile
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let report = build_preflight_report(
        free_bytes,
        width,
        height,
        target_fps,
        req.quality_mode,
        req.record_mic || req.record_system,
        target_display,
        window_sec,
        window_avail,
        profile_guard.as_ref(),
    );
    Ok(report)
}

#[tauri::command]
pub(crate) fn get_settings(state: tauri::State<'_, AppState>) -> SettingsResponse {
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let hotkey_error = state.hotkey_error.lock().ok().and_then(|e| e.clone());
    SettingsResponse {
        settings,
        hotkey_error,
    }
}

#[tauri::command]
pub(crate) fn update_settings(
    app: AppHandle,
    next: AppSettings,
    state: tauri::State<'_, AppState>,
) -> Result<SettingsResponse, String> {
    state.apply_settings_update(&app, next)
}

#[tauri::command]
pub(crate) fn update_capture_preferences(
    prefs: CapturePreferences,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let updated = state.mutate_settings(|guard| guard.capture_prefs = prefs)?;
    updated.save(&state.settings_path)
}

#[tauri::command]
pub(crate) async fn open_region_overlay(
    app: AppHandle,
    display_id: Option<String>,
    initial_rect_px: Option<RectPx>,
) -> Result<(), String> {
    run_blocking("region overlay", move || {
        open_region_overlay_blocking(&app, display_id, initial_rect_px)
    })
    .await
}

#[tauri::command]
pub(crate) fn confirm_region_selection(app: AppHandle, rect_px: RectPx) -> Result<(), String> {
    finish_region_selection(&app, Some(rect_px));
    Ok(())
}

#[tauri::command]
pub(crate) fn cancel_region_selection(app: AppHandle) -> Result<(), String> {
    finish_region_selection(&app, None);
    Ok(())
}

#[tauri::command]
pub(crate) async fn start_recording(
    app: AppHandle,
    req: StartRecordingRequest,
) -> Result<RecordingStatusPayload, String> {
    run_blocking("start recording", move || {
        start_recording_blocking(&app, req)
    })
    .await
}

#[tauri::command]
pub(crate) async fn pause_recording(app: AppHandle) -> Result<RecordingStatusPayload, String> {
    run_blocking("pause recording", move || pause_recording_blocking(&app)).await
}

#[tauri::command]
pub(crate) async fn resume_recording(app: AppHandle) -> Result<RecordingStatusPayload, String> {
    run_blocking("resume recording", move || resume_recording_blocking(&app)).await
}

#[tauri::command]
pub(crate) fn mark_zoom_moment(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<u64, String> {
    let elapsed_us = state.recorder.mark_zoom_moment()?;
    let elapsed_ms = elapsed_us / 1_000;
    let _ = app.emit(
        "recording-zoom-marked",
        serde_json::json!({ "elapsed_ms": elapsed_ms }),
    );
    Ok(elapsed_ms)
}

#[tauri::command]
pub(crate) async fn stop_recording(app: AppHandle) -> Result<CompletedRecording, String> {
    run_blocking("stop recording", move || stop_recording_blocking(&app)).await
}

#[tauri::command]
pub(crate) fn get_recording_status(state: tauri::State<'_, AppState>) -> RecordingStatusPayload {
    state.recorder.status()
}

#[tauri::command]
pub(crate) fn set_debug_stats_overlay(
    app: AppHandle,
    visible: bool,
    state: tauri::State<'_, AppState>,
) -> Result<bool, String> {
    let updated = state.mutate_settings(|guard| guard.show_debug_stats = visible)?;
    let _ = updated.save(&state.settings_path);
    if let Some(pill) = app.get_webview_window(RECORDING_PILL_LABEL) {
        layout_recording_pill(&pill, visible);
        let _ = apply_capture_exclusion(&pill);
    }
    let _ = app.emit("recorder://debug-stats-changed", visible);
    Ok(visible)
}

#[tauri::command]
pub(crate) fn list_recordings(
    state: tauri::State<'_, AppState>,
) -> Vec<debug_viewer::RecordingFolderSummary> {
    debug_viewer::list_recent_recordings(&state.recordings_dir(), 30)
}

#[tauri::command]
pub(crate) fn load_telemetry_debug_session(
    folder: String,
    state: tauri::State<'_, AppState>,
) -> Result<debug_viewer::TelemetryDebugSession, String> {
    debug_viewer::load_debug_session(
        Path::new(&folder),
        &state.recordings_dir(),
        &state.media_registry,
    )
}

#[tauri::command]
pub(crate) async fn open_telemetry_debug_viewer(
    app: AppHandle,
    folder: Option<String>,
) -> Result<(), String> {
    run_blocking("open telemetry debug viewer", move || {
        open_telemetry_debug_viewer_blocking(&app, folder)
    })
    .await
}

#[tauri::command]
pub(crate) fn list_projects(
    state: tauri::State<'_, AppState>,
) -> Vec<project_store::ProjectSummary> {
    project_store::list_projects(&state.recordings_dir(), 30)
}

#[tauri::command]
pub(crate) async fn list_library_projects(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<project_store::ProjectSummary>, String> {
    let recordings_dir = state.recordings_dir();
    let registry = std::sync::Arc::clone(&state.media_registry);
    run_blocking("list library projects", move || {
        Ok(project_store::list_library_projects(
            &recordings_dir,
            &registry,
            200,
        ))
    })
    .await
}

#[tauri::command]
pub(crate) fn load_project_by_path(
    project_path: String,
    state: tauri::State<'_, AppState>,
) -> Result<project_store::EditorProjectWorkspace, String> {
    project_store::open_project_by_path(
        Path::new(&project_path),
        &state.recordings_dir(),
        &state.media_registry,
    )
}

#[tauri::command]
pub(crate) fn duplicate_editor_project(
    project_path: String,
    new_name: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<project_store::ProjectSummary, String> {
    project_store::duplicate_project(
        Path::new(&project_path),
        new_name.as_deref(),
        &state.recordings_dir(),
    )
}

#[tauri::command]
pub(crate) fn rename_editor_project(
    project_path: String,
    new_name: String,
    state: tauri::State<'_, AppState>,
) -> Result<project_store::ProjectSummary, String> {
    project_store::rename_project(Path::new(&project_path), &new_name, &state.recordings_dir())
}

#[tauri::command]
pub(crate) fn delete_editor_project(
    project_path: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    project_store::delete_project(Path::new(&project_path), &state.recordings_dir())
}

#[tauri::command]
pub(crate) fn relink_editor_project(
    project_path: String,
    recording_folder: String,
    state: tauri::State<'_, AppState>,
) -> Result<project_store::ProjectSummary, String> {
    project_store::relink_project_recording(
        Path::new(&project_path),
        Path::new(&recording_folder),
        &state.recordings_dir(),
    )
}

#[tauri::command]
pub(crate) async fn import_external_video(
    source_path: String,
    state: tauri::State<'_, AppState>,
) -> Result<project_store::EditorProjectWorkspace, String> {
    let recordings_dir = state.recordings_dir();
    let registry = std::sync::Arc::clone(&state.media_registry);
    run_blocking("import external video", move || {
        project_store::import_external_video(Path::new(&source_path), &recordings_dir, &registry)
    })
    .await
}

#[tauri::command]
pub(crate) async fn import_external_video_bytes(
    file_name: String,
    bytes: Vec<u8>,
    state: tauri::State<'_, AppState>,
) -> Result<project_store::EditorProjectWorkspace, String> {
    let recordings_dir = state.recordings_dir();
    let registry = std::sync::Arc::clone(&state.media_registry);
    run_blocking("import external video bytes", move || {
        project_store::import_external_video_bytes(&file_name, &bytes, &recordings_dir, &registry)
    })
    .await
}

#[tauri::command]
pub(crate) fn load_editor_project(
    recording_folder: String,
    state: tauri::State<'_, AppState>,
) -> Result<project_store::EditorProjectWorkspace, String> {
    project_store::open_or_create_project(
        Path::new(&recording_folder),
        &state.recordings_dir(),
        &state.media_registry,
    )
}

#[tauri::command]
pub(crate) fn save_editor_project(
    project_path: String,
    project: telemetry_format::ProjectFile,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    project_store::save_project_file(Path::new(&project_path), &project, &state.recordings_dir())
}

#[tauri::command]
pub(crate) async fn open_editor_window(
    app: AppHandle,
    recording_folder: Option<String>,
) -> Result<(), String> {
    run_blocking("open editor", move || {
        open_editor_window_blocking(&app, recording_folder)
    })
    .await
}

#[tauri::command]
pub(crate) fn load_preview_index(
    recording_folder: String,
    use_proxy: Option<bool>,
    state: tauri::State<'_, AppState>,
) -> Result<debug_viewer::PreviewIndexPayload, String> {
    debug_viewer::load_preview_index(
        Path::new(&recording_folder),
        &state.recordings_dir(),
        use_proxy.unwrap_or(false),
        &state.media_registry,
        &state.proxy_manager,
    )
}

#[tauri::command]
pub(crate) fn ensure_preview_proxy(
    app: AppHandle,
    recording_folder: String,
    state: tauri::State<'_, AppState>,
) -> Result<proxy::ProxyStatus, String> {
    let recordings_dir = state.recordings_dir();
    let app_clone = app.clone();
    state.proxy_manager.ensure_background(
        Path::new(&recording_folder),
        &recordings_dir,
        move |ev| {
            let _ = app_clone.emit("recorder://proxy-status", ev);
        },
    )
}

#[tauri::command]
pub(crate) fn get_preview_proxy_status(
    recording_folder: String,
    state: tauri::State<'_, AppState>,
) -> proxy::ProxyStatus {
    state
        .proxy_manager
        .status(Path::new(&recording_folder), &state.recordings_dir())
}

#[tauri::command]
pub(crate) fn register_background_image(
    path: String,
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    debug_viewer::register_background_image_file(Path::new(&path), &state.media_registry)
}

#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct WebcamAssetInfo {
    pub path: String,
    pub media_url: String,
}

#[tauri::command]
pub(crate) fn register_webcam_video(
    path: String,
    state: tauri::State<'_, AppState>,
) -> Result<WebcamAssetInfo, String> {
    let canonical = Path::new(&path)
        .canonicalize()
        .map_err(|e| format!("invalid webcam video path: {e}"))?;
    if !canonical.is_file() {
        return Err("webcam path is not a file".to_string());
    }
    let ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "mp4" | "webm" | "mov") {
        return Err(format!(
            "unsupported webcam video format '.{ext}' (expected mp4, webm, or mov)"
        ));
    }
    let tok = state.media_registry.register_video(canonical.clone());
    Ok(WebcamAssetInfo {
        path: canonical.to_string_lossy().into_owned(),
        media_url: debug_viewer::media_url_for_token(&tok),
    })
}

#[tauri::command]
pub(crate) async fn save_webcam_recording(
    recording_folder: String,
    bytes: Vec<u8>,
    width: u32,
    height: u32,
    start_us: u64,
    state: tauri::State<'_, AppState>,
) -> Result<WebcamAssetInfo, String> {
    let recordings_dir = state.recordings_dir();
    let registry = std::sync::Arc::clone(&state.media_registry);
    run_blocking("save webcam recording", move || {
        let valid = validate_reveal_folder_path(Path::new(&recording_folder), &recordings_dir)?;
        let out_path = valid.join("webcam.webm");
        std::fs::write(&out_path, &bytes)
            .map_err(|e| format!("failed to write webcam.webm: {e}"))?;
        let manifest_path = valid.join("recording.json");
        let mut manifest = telemetry_format::RecordingManifest::read_from_file(&manifest_path)
            .map_err(|e| format!("failed to read recording.json: {e}"))?;
        manifest.webcam = Some(telemetry_format::WebcamTrackMetadata {
            file: "webcam.webm".to_string(),
            width: width.max(16),
            height: height.max(16),
            start_us,
            device_name: None,
        });
        manifest
            .write_to_file(&manifest_path)
            .map_err(|e| format!("failed to update recording.json: {e}"))?;
        let canon = out_path.canonicalize().unwrap_or(out_path);
        let tok = registry.register_video(canon.clone());
        Ok(WebcamAssetInfo {
            path: canon.to_string_lossy().into_owned(),
            media_url: debug_viewer::media_url_for_token(&tok),
        })
    })
    .await
}

#[tauri::command]
pub(crate) fn emit_shortcut_cap(
    label: String,
    state: tauri::State<'_, AppState>,
) -> Result<u64, String> {
    let trimmed = label.trim();
    let upper = trimmed.to_ascii_uppercase();
    let is_special = upper == "ESC"
        || (upper.starts_with('F')
            && upper.len() <= 3
            && upper[1..]
                .parse::<u8>()
                .is_ok_and(|n| (1..=12).contains(&n)));
    if trimmed.is_empty() || (!trimmed.contains('+') && !is_special) {
        return Err("only modifier shortcuts or Esc/F1-F12 keys are allowed".to_string());
    }
    state.recorder.emit_shortcut_cap(trimmed.to_string())
}

#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct DesktopWallpaperInfo {
    pub path: String,
    pub media_url: String,
}

fn discover_desktop_wallpaper_path() -> Result<std::path::PathBuf, String> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(home) = std::env::var("HOME") {
            let omarchy_bg = std::path::PathBuf::from(home)
                .join(".config")
                .join("omarchy")
                .join("current")
                .join("background");
            if let Ok(resolved) = std::fs::canonicalize(&omarchy_bg) {
                if resolved.is_file() {
                    return Ok(resolved);
                }
            }
        }
        for key in ["picture-uri-dark", "picture-uri"] {
            if let Ok(out) = std::process::Command::new("gsettings")
                .args(["get", "org.gnome.desktop.background", key])
                .output()
            {
                if out.status.success() {
                    let raw = String::from_utf8_lossy(&out.stdout)
                        .trim()
                        .trim_matches('\'')
                        .trim_matches('"')
                        .to_string();
                    let stripped = raw.strip_prefix("file://").unwrap_or(&raw);
                    let path = std::path::PathBuf::from(stripped);
                    if path.is_file() {
                        return Ok(path);
                    }
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("osascript")
            .args([
                "-e",
                "tell application \"System Events\" to get POSIX path of (get picture of current desktop)",
            ])
            .output()
        {
            if out.status.success() {
                let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let path = std::path::PathBuf::from(raw);
                if path.is_file() {
                    return Ok(path);
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = std::process::Command::new("reg")
            .args(["query", "HKCU\\Control Panel\\Desktop", "/v", "WallPaper"])
            .output()
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                for line in text.lines() {
                    if let Some((_, rest)) = line.split_once("REG_SZ") {
                        let path = std::path::PathBuf::from(rest.trim());
                        if path.is_file() {
                            return Ok(path);
                        }
                    }
                }
            }
        }
    }
    Err("could not locate the current desktop wallpaper".to_string())
}

#[tauri::command]
pub(crate) fn get_desktop_wallpaper(
    state: tauri::State<'_, AppState>,
) -> Result<DesktopWallpaperInfo, String> {
    let path = discover_desktop_wallpaper_path()?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
        return Err(format!(
            "unsupported wallpaper image format '.{ext}' (expected png, jpg, or webp)"
        ));
    }
    let media_url = debug_viewer::register_background_image_file(&path, &state.media_registry)?;
    Ok(DesktopWallpaperInfo {
        path: path.to_string_lossy().into_owned(),
        media_url,
    })
}

#[tauri::command]
pub(crate) fn start_export(
    app: AppHandle,
    req: export_manager::StartExportRequest,
    state: tauri::State<'_, AppState>,
) -> Result<export_manager::ExportJobStatus, String> {
    let recordings_dir = state.recordings_dir();
    let app_clone = app.clone();
    state
        .export_manager
        .start(req, &recordings_dir, move |status| {
            let _ = app_clone.emit("recorder://export-status", status);
        })
}

#[tauri::command]
pub(crate) fn cancel_export(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<export_manager::ExportJobStatus, String> {
    let app_clone = app.clone();
    state.export_manager.cancel(move |status| {
        let _ = app_clone.emit("recorder://export-status", status);
    })
}

#[tauri::command]
pub(crate) fn get_export_status(
    state: tauri::State<'_, AppState>,
) -> export_manager::ExportJobStatus {
    state.export_manager.status()
}

#[tauri::command]
pub(crate) fn reveal_export_output(
    path: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let valid = state
        .export_manager
        .validate_reveal_path(Path::new(&path), &state.recordings_dir())?;
    #[cfg(target_os = "windows")]
    {
        let display_path = export_manager::format_path_for_explorer(&valid);
        let mut cmd = std::process::Command::new("explorer.exe");
        if valid.is_file() {
            cmd.arg(format!("/select,{display_path}"));
        } else {
            cmd.arg(&display_path);
        }
        cmd.spawn()
            .map_err(|e| format!("failed to launch Explorer: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("open");
        if valid.is_file() {
            cmd.arg("-R").arg(&valid);
        } else {
            cmd.arg(&valid);
        }
        cmd.spawn()
            .map_err(|e| format!("failed to launch Finder: {e}"))?;
    }
    #[cfg(target_os = "linux")]
    {
        let target = if valid.is_file() {
            valid.parent().unwrap_or(&valid)
        } else {
            valid.as_path()
        };
        std::process::Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map_err(|e| format!("failed to open file manager: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn reveal_recording_folder(
    path: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let valid = validate_reveal_folder_path(Path::new(&path), &state.recordings_dir())?;
    #[cfg(target_os = "windows")]
    {
        let display_path = export_manager::format_path_for_explorer(&valid);
        std::process::Command::new("explorer.exe")
            .arg(&display_path)
            .spawn()
            .map_err(|e| format!("failed to launch Explorer: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&valid)
            .spawn()
            .map_err(|e| format!("failed to launch Finder: {e}"))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&valid)
            .spawn()
            .map_err(|e| format!("failed to open file manager: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn load_audio_waveforms(
    recording_folder: String,
    bucket_count: Option<usize>,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<export::AudioWaveformPeaks>, String> {
    let recordings_dir = state.recordings_dir();
    run_blocking("load audio waveforms", move || {
        let valid = validate_reveal_folder_path(Path::new(&recording_folder), &recordings_dir)?;
        let manifest_path = valid.join("recording.json");
        let manifest = telemetry_format::RecordingManifest::read_from_file(&manifest_path)
            .map_err(|e| format!("failed to read recording.json: {e}"))?;
        let buckets = bucket_count.unwrap_or(600);
        let mut peaks = Vec::new();
        for meta in &manifest.audio_tracks {
            let track_path = valid.join(&meta.file);
            if !track_path.is_file() {
                continue;
            }
            if let Ok(decoded) = export::decode_audio_file_48k(&track_path) {
                if !decoded.samples.is_empty() {
                    peaks.push(export::compute_waveform_peaks(
                        &decoded.samples,
                        decoded.channels,
                        meta.kind,
                        meta.start_us,
                        buckets,
                    ));
                }
            }
        }
        Ok(peaks)
    })
    .await
}

#[tauri::command]
pub(crate) async fn detect_audio_silences(
    recording_folder: String,
    track_kind: Option<telemetry_format::AudioTrackKind>,
    threshold_db: Option<f32>,
    min_silence_ms: Option<u64>,
    padding_ms: Option<u64>,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<export::SilenceRange>, String> {
    let recordings_dir = state.recordings_dir();
    run_blocking("detect audio silences", move || {
        let valid = validate_reveal_folder_path(Path::new(&recording_folder), &recordings_dir)?;
        let manifest_path = valid.join("recording.json");
        let manifest = telemetry_format::RecordingManifest::read_from_file(&manifest_path)
            .map_err(|e| format!("failed to read recording.json: {e}"))?;
        let preferred = track_kind.unwrap_or(telemetry_format::AudioTrackKind::Mic);
        let selected = manifest
            .audio_tracks
            .iter()
            .find(|t| t.kind == preferred)
            .or_else(|| {
                manifest
                    .audio_tracks
                    .iter()
                    .find(|t| t.kind == telemetry_format::AudioTrackKind::Mic)
            })
            .or_else(|| {
                manifest
                    .audio_tracks
                    .iter()
                    .find(|t| t.kind == telemetry_format::AudioTrackKind::System)
            });
        let Some(meta) = selected else {
            return Ok(Vec::new());
        };
        let track_path = valid.join(&meta.file);
        if !track_path.is_file() {
            return Ok(Vec::new());
        }
        let decoded = export::decode_audio_file_48k(&track_path)
            .map_err(|e| format!("failed to decode audio track: {e}"))?;
        Ok(export::detect_silence_ranges(
            &decoded.samples,
            decoded.channels,
            meta.start_us,
            threshold_db.unwrap_or(-38.0),
            min_silence_ms.unwrap_or(600),
            padding_ms.unwrap_or(80),
        ))
    })
    .await
}

#[tauri::command]
pub(crate) fn list_caption_models() -> export::CaptionModelsResponse {
    export::list_caption_models(&export::default_models_dir())
}

#[tauri::command]
pub(crate) async fn download_caption_model(
    model_id: String,
) -> Result<export::CaptionModelsResponse, String> {
    run_blocking("download caption model", move || {
        let spec = export::find_caption_model_spec(&model_id)
            .ok_or_else(|| format!("unknown caption model '{model_id}'"))?;
        let models_dir = export::default_models_dir();
        std::fs::create_dir_all(&models_dir)
            .map_err(|e| format!("failed to create models directory: {e}"))?;
        let target = models_dir.join(spec.filename);
        if target.is_file() {
            return Ok(export::list_caption_models(&models_dir));
        }
        let part = models_dir.join(format!("{}.part", spec.filename));
        let status = std::process::Command::new("curl")
            .args(["-fSL", "--retry", "2", "-o"])
            .arg(&part)
            .arg(spec.url)
            .status()
            .map_err(|e| format!("failed to launch curl for model download: {e}"))?;
        if !status.success() {
            let _ = std::fs::remove_file(&part);
            return Err(format!(
                "model download failed with exit status {status} (check network access)"
            ));
        }
        if let Err(err) = std::fs::rename(&part, &target) {
            let _ = std::fs::remove_file(&part);
            return Err(format!("failed to finalize downloaded model: {err}"));
        }
        Ok(export::list_caption_models(&models_dir))
    })
    .await
}

#[tauri::command]
pub(crate) async fn transcribe_recording_captions(
    recording_folder: String,
    model_id: Option<String>,
    track_kind: Option<telemetry_format::AudioTrackKind>,
    state: tauri::State<'_, AppState>,
) -> Result<export::OfflineTranscriptionResult, String> {
    let recordings_dir = state.recordings_dir();
    run_blocking("transcribe recording captions", move || {
        let valid = validate_reveal_folder_path(Path::new(&recording_folder), &recordings_dir)?;
        let manifest_path = valid.join("recording.json");
        let manifest = telemetry_format::RecordingManifest::read_from_file(&manifest_path)
            .map_err(|e| format!("failed to read recording.json: {e}"))?;
        let preferred = track_kind.unwrap_or(telemetry_format::AudioTrackKind::Mic);
        let selected = manifest
            .audio_tracks
            .iter()
            .find(|t| t.kind == preferred)
            .or_else(|| {
                manifest
                    .audio_tracks
                    .iter()
                    .find(|t| t.kind == telemetry_format::AudioTrackKind::Mic)
            })
            .or_else(|| {
                manifest
                    .audio_tracks
                    .iter()
                    .find(|t| t.kind == telemetry_format::AudioTrackKind::System)
            });
        let Some(meta) = selected else {
            return Ok(export::OfflineTranscriptionResult {
                engine: "none".to_string(),
                segments: Vec::new(),
                note: Some("Recording has no audio tracks to transcribe.".to_string()),
            });
        };
        let track_path = valid.join(&meta.file);
        if !track_path.is_file() {
            return Ok(export::OfflineTranscriptionResult {
                engine: "none".to_string(),
                segments: Vec::new(),
                note: Some("Audio track file is missing.".to_string()),
            });
        }
        let decoded = export::decode_audio_file_48k(&track_path)
            .map_err(|e| format!("failed to decode audio track: {e}"))?;
        let chosen_model = model_id.unwrap_or_else(|| "tiny.en".to_string());
        export::transcribe_audio_offline(
            &decoded.samples,
            decoded.channels,
            meta.start_us,
            &export::default_models_dir(),
            &chosen_model,
        )
    })
    .await
}

#[tauri::command]
pub(crate) fn export_captions_file(
    recording_folder: String,
    format: String,
    segments: Vec<telemetry_format::CaptionSegment>,
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    let valid = validate_reveal_folder_path(Path::new(&recording_folder), &state.recordings_dir())?;
    let (filename, contents) = match format.trim().to_ascii_lowercase().as_str() {
        "vtt" | "webvtt" => ("captions.vtt", export::format_captions_vtt(&segments)),
        _ => ("captions.srt", export::format_captions_srt(&segments)),
    };
    let out_path = valid.join(filename);
    std::fs::write(&out_path, contents).map_err(|e| format!("failed to write {filename}: {e}"))?;
    Ok(out_path.to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) fn get_first_run_guidance(app: AppHandle) -> FirstRunGuidance {
    build_first_run_guidance(updater_pubkey_configured(app.config()))
}

#[tauri::command]
pub(crate) fn dismiss_first_run_guidance(
    state: tauri::State<'_, AppState>,
) -> Result<AppSettings, String> {
    let updated = state.mutate_settings(|guard| guard.first_run_completed = true)?;
    updated.save(&state.settings_path)?;
    Ok(updated)
}

#[tauri::command]
pub(crate) fn open_windows_mic_settings() -> Result<(), String> {
    open_permission_settings("microphone".to_string())
}

#[tauri::command]
pub(crate) fn open_permission_settings(kind: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let _ = kind;
        std::process::Command::new("explorer.exe")
            .arg("ms-settings:privacy-microphone")
            .spawn()
            .map_err(|e| format!("failed to open Windows Microphone settings: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        let url = match kind.as_str() {
            "screen" | "screen_recording" => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
            }
            "accessibility" | "input" => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
            }
            _ => "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone",
        };
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("failed to open macOS System Settings: {e}"))?;
    }
    #[cfg(target_os = "linux")]
    {
        let _ = kind;
        let launched = std::process::Command::new("gnome-control-center")
            .arg("sound")
            .spawn()
            .or_else(|_| std::process::Command::new("pavucontrol").spawn());
        if let Err(e) = launched {
            return Err(format!("could not open system audio settings: {e}"));
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn check_for_updates(app: AppHandle) -> Result<UpdateCheckResult, String> {
    if !updater_pubkey_configured(app.config()) {
        return Ok(UpdateCheckResult {
            configured: false,
            available: false,
            version: None,
            message: "Auto-updater signing key is configured on official signed releases."
                .to_string(),
        });
    }
    let updater = app
        .updater()
        .map_err(|e| format!("failed to initialize updater: {e}"))?;
    match updater.check().await {
        Ok(Some(update)) => Ok(UpdateCheckResult {
            configured: true,
            available: true,
            version: Some(update.version.clone()),
            message: format!("Acuta {} is available.", update.version),
        }),
        Ok(None) => Ok(UpdateCheckResult {
            configured: true,
            available: false,
            version: None,
            message: format!("Acuta {} is up to date.", env!("CARGO_PKG_VERSION")),
        }),
        Err(err) => Err(format!("update check failed: {err}")),
    }
}
