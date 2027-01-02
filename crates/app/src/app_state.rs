use crate::debug_viewer;
use crate::export_manager;
use crate::hotkey::{
    self, AppSettings, CapturePreferences, GlobalHotkeyManager, HotkeyAction, HotkeyBindings,
};
use crate::proxy;
use crate::session::{
    CompletedRecording, RecordingManager, RecordingPhase, RecordingStatusPayload,
    StartRecordingRequest, StartTargetRequest,
};
use crate::tray;
use crate::windows::{
    hide_recording_pill_and_restore_bar, open_editor_window_blocking, restore_main_window,
    show_recording_pill, VibrancyMode,
};
use capture_win::{
    enumerate_audio_devices, enumerate_displays, inspect_window_availability,
    inspect_window_security, is_current_process_elevated, AudioCaptureKind, AudioDeviceInfo,
    DisplayInfo, WindowAvailability, WindowInfo,
};
use encode::{EncoderCapabilityProfile, QualityMode};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize)]
pub struct CaptureSourcesSnapshot {
    pub displays: Vec<DisplayInfo>,
    pub windows: Vec<WindowInfo>,
    pub mic_devices: Vec<AudioDeviceInfo>,
    pub system_devices: Vec<AudioDeviceInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EncoderProfileSummary {
    pub ready: bool,
    pub best_standard_backend: Option<String>,
    pub best_standard_fps_1080p: Option<f64>,
    pub pristine_available: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SettingsResponse {
    pub settings: AppSettings,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotkey_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FirstRunGuidance {
    pub platform: String,
    pub mic_device_count: usize,
    pub is_elevated: bool,
    pub screen_recording_permitted: bool,
    pub ffmpeg_ready: bool,
    pub updater_configured: bool,
    pub license_spdx: String,
    pub app_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateCheckResult {
    pub configured: bool,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PreflightRequest {
    pub target: StartTargetRequest,
    pub fps_cap: Option<f64>,
    pub record_mic: bool,
    pub record_system: bool,
    #[serde(default)]
    pub quality_mode: QualityMode,
}

pub(crate) struct AppState {
    pub framed_vibrancy: Mutex<VibrancyMode>,
    pub settings_path: PathBuf,
    pub settings: Mutex<AppSettings>,
    pub hotkey: Mutex<Option<GlobalHotkeyManager>>,
    pub hotkey_error: Mutex<Option<String>>,
    pub hotkey_busy: AtomicBool,
    pub encoder_profile: Arc<Mutex<Option<EncoderCapabilityProfile>>>,
    pub recorder: RecordingManager,
    pub media_registry: Arc<debug_viewer::MediaRegistry>,
    pub proxy_manager: Arc<proxy::ProxyManager>,
    pub export_manager: Arc<export_manager::ExportManager>,
    pub tray: Mutex<Option<tray::TrayHandles<tauri::Wry>>>,
}

impl AppState {
    pub(crate) fn recordings_dir(&self) -> PathBuf {
        self.settings
            .lock()
            .map(|s| PathBuf::from(&s.recordings_dir))
            .unwrap_or_else(|_| hotkey::default_recordings_dir())
    }

    pub(crate) fn framed_vibrancy(&self) -> VibrancyMode {
        self.framed_vibrancy
            .lock()
            .map(|m| *m)
            .unwrap_or(VibrancyMode::None)
    }

    pub(crate) fn set_framed_vibrancy(&self, mode: VibrancyMode) {
        if let Ok(mut guard) = self.framed_vibrancy.lock() {
            *guard = mode;
        }
    }

    pub(crate) fn stop_recording_if_active(&self) {
        if self.recorder.phase() != RecordingPhase::Idle {
            let _ = self.recorder.stop();
        }
    }

    pub(crate) fn mutate_settings(
        &self,
        mutate: impl FnOnce(&mut AppSettings),
    ) -> Result<AppSettings, String> {
        let mut guard = self
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?;
        mutate(&mut guard);
        Ok(guard.clone())
    }

    pub(crate) fn start_hotkey_manager(
        app: &AppHandle,
        bindings: HotkeyBindings,
    ) -> (Option<GlobalHotkeyManager>, Option<String>) {
        let h = app.clone();
        match GlobalHotkeyManager::start(bindings, move |action| {
            dispatch_hotkey_action(h.clone(), action);
        }) {
            Ok((mgr, report)) => (Some(mgr), report.combined_error()),
            Err(err) => (None, Some(err)),
        }
    }

    pub(crate) fn apply_settings_update(
        &self,
        app: &AppHandle,
        next: AppSettings,
    ) -> Result<SettingsResponse, String> {
        let clean = next.sanitize()?;
        let bindings = clean.hotkey_bindings()?;
        let prev_bindings = self
            .settings
            .lock()
            .ok()
            .and_then(|s| s.hotkey_bindings().ok());
        let bindings_changed = prev_bindings != Some(bindings);

        let hotkey_res = {
            let mut hk_guard = self
                .hotkey
                .lock()
                .map_err(|_| "hotkey lock poisoned".to_string())?;
            if let Some(ref mgr) = *hk_guard {
                if bindings_changed {
                    mgr.rebind(bindings)
                } else {
                    Ok(())
                }
            } else {
                let (mgr, err) = Self::start_hotkey_manager(app, bindings);
                if let Some(mgr) = mgr {
                    *hk_guard = Some(mgr);
                }
                match err {
                    Some(e) => Err(e),
                    None => Ok(()),
                }
            }
        };

        if let Err(err) = hotkey_res {
            if let Ok(mut e) = self.hotkey_error.lock() {
                *e = Some(err.clone());
            }
            return Err(err);
        }

        let current_hotkey_error = if bindings_changed {
            if let Ok(mut e) = self.hotkey_error.lock() {
                *e = None;
            }
            None
        } else {
            self.hotkey_error.lock().ok().and_then(|e| e.clone())
        };

        clean.save(&self.settings_path)?;
        if let Ok(mut guard) = self.settings.lock() {
            *guard = clean.clone();
        }
        sync_tray(app, self, self.recorder.phase());

        Ok(SettingsResponse {
            settings: clean,
            hotkey_error: current_hotkey_error,
        })
    }
}

pub fn validate_reveal_folder_path(dir: &Path, recordings_root: &Path) -> Result<PathBuf, String> {
    if !dir.is_dir() {
        return Err("recording folder does not exist".to_string());
    }
    let canonical_dir = dir
        .canonicalize()
        .map_err(|e| format!("invalid folder path: {e}"))?;
    let has_manifest = canonical_dir.join("recording.json").is_file();
    let inside_root = recordings_root
        .canonicalize()
        .map(|root| canonical_dir.starts_with(root))
        .unwrap_or(false);
    if !has_manifest && !inside_root {
        return Err("refusing to open path outside recordings directory".to_string());
    }
    Ok(canonical_dir)
}

pub(crate) fn updater_pubkey_configured(config: &tauri::Config) -> bool {
    config
        .plugins
        .0
        .get("updater")
        .and_then(|v| v.get("pubkey"))
        .and_then(|v| v.as_str())
        .is_some_and(|key| !key.trim().is_empty())
}

pub(crate) fn build_first_run_guidance(updater_configured: bool) -> FirstRunGuidance {
    let mic_device_count = enumerate_audio_devices(AudioCaptureKind::Microphone)
        .map(|d| d.len())
        .unwrap_or(0);
    let ffmpeg_ready = encode::discover_ffmpeg_bin_dir().is_ok();
    #[cfg(target_os = "macos")]
    let screen_recording_permitted = capture_win::has_screen_capture_permission();
    #[cfg(not(target_os = "macos"))]
    let screen_recording_permitted = true;
    let platform = if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "windows"
    };

    FirstRunGuidance {
        platform: platform.to_string(),
        mic_device_count,
        is_elevated: is_current_process_elevated(),
        screen_recording_permitted,
        ffmpeg_ready,
        updater_configured,
        license_spdx: "GPL-3.0-only".to_string(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

pub(crate) fn sync_tray(app: &AppHandle, state: &AppState, phase: RecordingPhase) {
    let (hk, pause_hk) = state
        .settings
        .lock()
        .map(|s| (s.global_hotkey.clone(), s.pause_hotkey.clone()))
        .unwrap_or_else(|_| {
            (
                hotkey::DEFAULT_HOTKEY.to_string(),
                hotkey::DEFAULT_PAUSE_HOTKEY.to_string(),
            )
        });
    if let Ok(guard) = state.tray.lock() {
        if let Some(ref handles) = *guard {
            tray::sync_tray_state(handles, phase, &hk, &pause_hk);
        }
    }
    let _ = app.emit("recorder://state-changed", state.recorder.status());
}

pub(crate) fn dispatch_quit_app(app: AppHandle) {
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(st) = app.try_state::<AppState>() {
            st.stop_recording_if_active();
        }
        app.exit(0);
    });
}

pub(crate) fn dispatch_open_editor(app: AppHandle, recording_folder: Option<String>) {
    tauri::async_runtime::spawn_blocking(move || {
        let _ = open_editor_window_blocking(&app, recording_folder);
    });
}

fn resolve_hotkey_start_request(settings: &AppSettings) -> Result<StartRecordingRequest, String> {
    let prefs = &settings.capture_prefs;
    let displays = enumerate_displays()?;
    let primary_display_id = displays
        .first()
        .map(|d| d.id.clone())
        .ok_or_else(|| "no active display found".to_string())?;

    let target = match &prefs.target {
        Some(StartTargetRequest::Display { display_id }) => {
            if displays
                .iter()
                .any(|d| d.id.eq_ignore_ascii_case(display_id))
            {
                StartTargetRequest::Display {
                    display_id: display_id.clone(),
                }
            } else {
                StartTargetRequest::Display {
                    display_id: primary_display_id,
                }
            }
        }
        Some(StartTargetRequest::Window { hwnd }) => {
            if inspect_window_availability(*hwnd) == WindowAvailability::Capturable
                && !inspect_window_security(*hwnd).is_elevated
            {
                StartTargetRequest::Window { hwnd: *hwnd }
            } else {
                StartTargetRequest::Display {
                    display_id: primary_display_id,
                }
            }
        }
        Some(StartTargetRequest::Region { rect_px })
            if rect_px.width >= 16 && rect_px.height >= 16 =>
        {
            StartTargetRequest::Region { rect_px: *rect_px }
        }
        _ => StartTargetRequest::Display {
            display_id: primary_display_id,
        },
    };

    Ok(StartRecordingRequest {
        target,
        fps_cap: prefs.fps_cap,
        record_mic: prefs.record_mic,
        record_system: prefs.record_system,
        mic_device_id: hotkey::normalize_device_id(settings.mic_device_id.clone()),
        system_device_id: hotkey::normalize_device_id(settings.system_device_id.clone()),
        quality_mode: prefs.quality_mode,
        include_cursor_for_debug: false,
    })
}

pub(crate) fn dispatch_hotkey_action(app: AppHandle, action: HotkeyAction) {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        if state
            .hotkey_busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }

        let phase = state.recorder.phase();
        match action {
            HotkeyAction::ToggleRecord => {
                if phase == RecordingPhase::Idle {
                    let snapshot = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
                    let res = resolve_hotkey_start_request(&snapshot)
                        .and_then(|req| start_recording_blocking(&app, req));
                    if let Err(err) = res {
                        let _ = app.emit("recorder://recording-error", err);
                        restore_main_window(&app);
                    }
                } else if let Err(err) = stop_recording_blocking(&app) {
                    let _ = app.emit("recorder://recording-error", err);
                }
            }
            HotkeyAction::TogglePause => match phase {
                RecordingPhase::Recording => {
                    if let Err(err) = pause_recording_blocking(&app) {
                        let _ = app.emit("recorder://recording-error", err);
                    }
                }
                RecordingPhase::Paused => {
                    if let Err(err) = resume_recording_blocking(&app) {
                        let _ = app.emit("recorder://recording-error", err);
                    }
                }
                RecordingPhase::Idle => {}
            },
            HotkeyAction::MarkZoom => {
                if phase == RecordingPhase::Recording {
                    match state.recorder.mark_zoom_moment() {
                        Ok(elapsed_us) => {
                            let _ = app.emit(
                                "recording-zoom-marked",
                                serde_json::json!({ "elapsed_ms": elapsed_us / 1_000 }),
                            );
                        }
                        Err(err) => {
                            let _ = app.emit("recorder://recording-error", err);
                        }
                    }
                }
            }
        }

        state.hotkey_busy.store(false, Ordering::Release);
    });
}

pub(crate) fn start_recording_blocking(
    app: &AppHandle,
    req: StartRecordingRequest,
) -> Result<RecordingStatusPayload, String> {
    let state = app.state::<AppState>();
    let snapshot = state.mutate_settings(|guard| {
        guard.mic_device_id = hotkey::normalize_device_id(req.mic_device_id.clone());
        guard.system_device_id = hotkey::normalize_device_id(req.system_device_id.clone());
        guard.capture_prefs = CapturePreferences {
            target: Some(req.target.clone()),
            fps_cap: req.fps_cap,
            record_mic: req.record_mic,
            record_system: req.record_system,
            quality_mode: req.quality_mode,
        };
    })?;
    let _ = snapshot.save(&state.settings_path);
    let recordings_dir = PathBuf::from(&snapshot.recordings_dir);

    show_recording_pill(app, snapshot.show_debug_stats)?;

    match state.recorder.start(req, &recordings_dir) {
        Ok(status) => {
            sync_tray(app, &state, status.phase);
            Ok(status)
        }
        Err(err) => {
            hide_recording_pill_and_restore_bar(app);
            sync_tray(app, &state, RecordingPhase::Idle);
            Err(err)
        }
    }
}

pub(crate) fn pause_recording_blocking(app: &AppHandle) -> Result<RecordingStatusPayload, String> {
    let state = app.state::<AppState>();
    let status = state.recorder.pause()?;
    sync_tray(app, &state, status.phase);
    Ok(status)
}

pub(crate) fn resume_recording_blocking(app: &AppHandle) -> Result<RecordingStatusPayload, String> {
    let state = app.state::<AppState>();
    let status = state.recorder.resume()?;
    sync_tray(app, &state, status.phase);
    Ok(status)
}

pub(crate) fn stop_recording_blocking(app: &AppHandle) -> Result<CompletedRecording, String> {
    let state = app.state::<AppState>();
    let res = state.recorder.stop();
    hide_recording_pill_and_restore_bar(app);
    sync_tray(app, &state, RecordingPhase::Idle);
    if let Ok(ref completed) = res {
        let _ = app.emit("recorder://recording-completed", completed);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_folder_validation_rejects_outside_paths_and_accepts_manifest_dirs() {
        let base =
            std::env::temp_dir().join(format!("recorder_reveal_test_{}", std::process::id()));
        let rec_dir = base.join("rec_2026-12-04_120000");
        let outside = std::env::temp_dir();
        std::fs::create_dir_all(&rec_dir).expect("create rec_dir");
        std::fs::write(rec_dir.join("recording.json"), "{}").expect("write manifest");

        assert!(validate_reveal_folder_path(&rec_dir, &base).is_ok());
        assert!(validate_reveal_folder_path(&outside, &base).is_err());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn first_run_guidance_reports_gpl_license_and_version() {
        let guidance = build_first_run_guidance(false);
        assert_eq!(guidance.license_spdx, "GPL-3.0-only");
        assert_eq!(guidance.app_version, env!("CARGO_PKG_VERSION"));
        assert!(!guidance.updater_configured);
    }
}
