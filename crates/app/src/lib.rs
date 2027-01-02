pub mod debug_viewer;
pub mod demux;
pub mod export_manager;
pub mod hotkey;
pub mod preflight;
pub mod project_store;
pub mod proxy;
pub mod session;
pub mod tray;

mod app_state;
mod commands;
mod windows;

pub use app_state::{
    validate_reveal_folder_path, CaptureSourcesSnapshot, EncoderProfileSummary, FirstRunGuidance,
    PreflightRequest, SettingsResponse, UpdateCheckResult,
};
pub use windows::{
    clamp_capture_window_height, VibrancyMode, CAPTURE_WINDOW_DEFAULT_HEIGHT,
    CAPTURE_WINDOW_MAX_HEIGHT, CAPTURE_WINDOW_MIN_HEIGHT, CAPTURE_WINDOW_WIDTH, DEBUG_VIEWER_LABEL,
    EDITOR_WINDOW_LABEL, MAIN_WINDOW_LABEL, RECORDING_PILL_LABEL, REGION_OVERLAY_LABEL,
};

pub(crate) use app_state::{dispatch_hotkey_action, dispatch_open_editor, dispatch_quit_app};

use app_state::AppState;
use encode::{
    default_profile_cache_path, probe_or_load_profile, EncoderCapabilityProfile, ProbeOptions,
};
use hotkey::{default_settings_path, AppSettings};
use session::RecordingManager;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager, WindowEvent};

pub fn run() {
    let media_registry = Arc::new(debug_viewer::MediaRegistry::default());
    let media_for_protocol = Arc::clone(&media_registry);

    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_uri_scheme_protocol("recorder-media", move |_ctx, request| {
            debug_viewer::handle_media_request(&media_for_protocol, &request)
        })
        .setup(move |app| {
            let settings_path = default_settings_path();
            let settings = AppSettings::load(&settings_path);

            let handle = app.handle().clone();
            let (hotkey_mgr, hotkey_err) = match settings.hotkey_bindings() {
                Ok(bindings) => AppState::start_hotkey_manager(&handle, bindings),
                Err(err) => (None, Some(err)),
            };

            let tray_handles =
                tray::build_tray(&handle, &settings.global_hotkey, &settings.pause_hotkey).ok();

            let encoder_profile = Arc::new(Mutex::new(None::<EncoderCapabilityProfile>));
            let profile_slot = Arc::clone(&encoder_profile);
            let app_for_probe = handle.clone();
            std::thread::Builder::new()
                .name("recorder-encoder-probe".to_string())
                .spawn(move || {
                    let cache_path = default_profile_cache_path();
                    let opts = ProbeOptions {
                        stop_after_first_hw_standard: true,
                        ..ProbeOptions::default()
                    };
                    if let Ok(profile) = probe_or_load_profile(&cache_path, opts) {
                        if let Ok(mut guard) = profile_slot.lock() {
                            *guard = Some(profile);
                        }
                        let _ = app_for_probe.emit("recorder://encoder-profile-ready", ());
                    }
                })
                .ok();

            app.manage(AppState {
                framed_vibrancy: Mutex::new(VibrancyMode::None),
                settings_path,
                settings: Mutex::new(settings),
                hotkey: Mutex::new(hotkey_mgr),
                hotkey_error: Mutex::new(hotkey_err),
                hotkey_busy: AtomicBool::new(false),
                encoder_profile,
                recorder: RecordingManager::new(),
                media_registry,
                proxy_manager: Arc::new(proxy::ProxyManager::default()),
                export_manager: Arc::new(export_manager::ExportManager::default()),
                tray: Mutex::new(tray_handles),
            });

            if let Some(main_win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
                let app_handle = app.handle().clone();
                main_win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        if windows::has_other_open_windows_or_activity(
                            &app_handle,
                            MAIN_WINDOW_LABEL,
                        ) {
                            api.prevent_close();
                            if let Some(win) = app_handle.get_webview_window(MAIN_WINDOW_LABEL) {
                                let _ = win.hide();
                            }
                            return;
                        }
                        if let Some(st) = app_handle.try_state::<AppState>() {
                            st.stop_recording_if_active();
                        }
                        app_handle.exit(0);
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::health_check,
            commands::vibrancy_mode,
            commands::resize_capture_window,
            commands::minimize_capture_window,
            commands::close_capture_window,
            commands::show_capture_bar,
            commands::start_window_drag,
            commands::move_window_by,
            commands::quit_app,
            commands::list_capture_sources,
            commands::get_encoder_profile,
            commands::check_preflight,
            commands::get_settings,
            commands::update_settings,
            commands::update_capture_preferences,
            commands::open_region_overlay,
            commands::confirm_region_selection,
            commands::cancel_region_selection,
            commands::start_recording,
            commands::pause_recording,
            commands::resume_recording,
            commands::mark_zoom_moment,
            commands::stop_recording,
            commands::get_recording_status,
            commands::set_debug_stats_overlay,
            commands::list_recordings,
            commands::load_telemetry_debug_session,
            commands::open_telemetry_debug_viewer,
            commands::list_projects,
            commands::list_library_projects,
            commands::load_project_by_path,
            commands::duplicate_editor_project,
            commands::rename_editor_project,
            commands::delete_editor_project,
            commands::relink_editor_project,
            commands::import_external_video,
            commands::import_external_video_bytes,
            commands::load_editor_project,
            commands::save_editor_project,
            commands::open_editor_window,
            commands::load_preview_index,
            commands::ensure_preview_proxy,
            commands::get_preview_proxy_status,
            commands::register_background_image,
            commands::register_webcam_video,
            commands::save_webcam_recording,
            commands::emit_shortcut_cap,
            commands::get_desktop_wallpaper,
            commands::start_export,
            commands::cancel_export,
            commands::get_export_status,
            commands::reveal_export_output,
            commands::reveal_recording_folder,
            commands::load_audio_waveforms,
            commands::detect_audio_silences,
            commands::list_caption_models,
            commands::download_caption_model,
            commands::transcribe_recording_captions,
            commands::export_captions_file,
            commands::get_first_run_guidance,
            commands::dismiss_first_run_guidance,
            commands::open_windows_mic_settings,
            commands::open_permission_settings,
            commands::check_for_updates,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Acuta");
}

#[cfg(test)]
mod tests {
    use super::*;
    use encode::QualityMode;
    use session::StartRecordingRequest;
    use std::path::Path;

    #[test]
    fn health_check_returns_ok() {
        assert_eq!(commands::health_check(), "ok");
    }

    #[test]
    fn windows_manifest_declares_per_monitor_dpi_aware_v2() {
        let manifest = include_str!("../windows-app-manifest.xml");
        assert!(manifest.contains("Microsoft.Windows.Common-Controls"));
        assert!(manifest.contains("true/pm"));
        assert!(manifest.contains("PerMonitorV2"));
    }

    #[test]
    fn tauri_bundle_config_enforces_nsis_msi_gpl_notices_signing_and_updater() {
        let raw = include_str!("../tauri.conf.json");
        let cfg: serde_json::Value = serde_json::from_str(raw).expect("parse tauri.conf.json");

        let bundle = cfg.get("bundle").expect("bundle section");
        assert_eq!(
            bundle.get("license").and_then(|v| v.as_str()),
            Some("GPL-3.0-only")
        );
        let targets: Vec<&str> = bundle
            .get("targets")
            .and_then(|v| v.as_array())
            .expect("bundle.targets array")
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert!(targets.contains(&"nsis"), "must configure NSIS installer");
        assert!(targets.contains(&"msi"), "must configure MSI installer");

        let resources = bundle
            .get("resources")
            .and_then(|v| v.as_object())
            .expect("bundle.resources object");
        for required_dst in [
            "licenses/LICENSE-GPL-3.0.txt",
            "licenses/THIRD_PARTY_NOTICES.md",
            "licenses/SOURCE_OFFER.txt",
        ] {
            assert!(
                resources.values().any(|v| v.as_str() == Some(required_dst)),
                "missing bundled resource destination: {required_dst}"
            );
        }

        let win_cfg: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tauri.windows.conf.json"
        )))
        .expect("valid tauri.windows.conf.json");
        let win_resources = win_cfg
            .pointer("/bundle/resources")
            .and_then(|v| v.as_object())
            .expect("windows bundle.resources object");
        for required_dst in [
            "ffmpeg/bin/avcodec-62.dll",
            "ffmpeg/bin/avformat-62.dll",
            "ffmpeg/bin/avutil-60.dll",
            "ffmpeg/bin/swresample-6.dll",
            "ffmpeg/bin/swscale-9.dll",
            "ffmpeg/bin/avfilter-11.dll",
            "ffmpeg/bin/avdevice-62.dll",
            "ffmpeg/bin/ffmpeg.exe",
            "licenses/LICENSE-GPL-3.0.txt",
            "licenses/THIRD_PARTY_NOTICES.md",
            "licenses/SOURCE_OFFER.txt",
            "licenses/FFMPEG-LICENSE.txt",
            "licenses/FFMPEG-README.txt",
        ] {
            assert!(
                win_resources
                    .values()
                    .any(|v| v.as_str() == Some(required_dst)),
                "missing windows bundled resource destination: {required_dst}"
            );
        }

        let windows = bundle.get("windows").expect("bundle.windows");
        assert_eq!(
            windows.get("digestAlgorithm").and_then(|v| v.as_str()),
            Some("sha256")
        );
        assert!(
            windows
                .get("signCommand")
                .and_then(|v| v.as_str())
                .is_some_and(|s| s.contains("sign-windows.ps1") && s.contains("%1")),
            "must wire sign-windows.ps1 hook"
        );
        assert_eq!(
            windows
                .pointer("/nsis/installMode")
                .and_then(|v| v.as_str()),
            Some("currentUser")
        );
        assert!(
            windows
                .pointer("/wix/upgradeCode")
                .and_then(|v| v.as_str())
                .is_some_and(|u| u.len() == 36),
            "must pin stable WiX upgradeCode GUID"
        );

        let updater = cfg.pointer("/plugins/updater").expect("plugins.updater");
        assert_eq!(
            updater
                .get("requireSignedVersion")
                .and_then(|v| v.as_bool()),
            Some(true)
        );
        let endpoints = updater
            .get("endpoints")
            .and_then(|v| v.as_array())
            .expect("updater endpoints");
        assert!(
            endpoints
                .iter()
                .all(|e| e.as_str().is_some_and(|u| u.starts_with("https://"))),
            "all updater endpoints must use HTTPS"
        );

        let app_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        for rel in [
            "../../LICENSE",
            "../../THIRD_PARTY_NOTICES.md",
            "../../SOURCE_OFFER.txt",
            "../../tools/sign-windows.ps1",
        ] {
            assert!(
                app_dir.join(rel).is_file(),
                "referenced compliance/signing file missing: {rel}"
            );
        }
    }

    #[test]
    fn start_recording_request_deserializes_optional_audio_device_ids() {
        let with_ids = r#"{
            "target": { "kind": "display", "display_id": "\\\\.\\DISPLAY1" },
            "fps_cap": 60,
            "record_mic": true,
            "record_system": true,
            "mic_device_id": "{0.0.1.00000000}.{mic}",
            "system_device_id": "{0.0.0.00000000}.{spk}",
            "quality_mode": "pristine"
        }"#;
        let parsed: StartRecordingRequest =
            serde_json::from_str(with_ids).expect("deserialize StartRecordingRequest with IDs");
        assert_eq!(
            parsed.mic_device_id.as_deref(),
            Some("{0.0.1.00000000}.{mic}")
        );
        assert_eq!(
            parsed.system_device_id.as_deref(),
            Some("{0.0.0.00000000}.{spk}")
        );
        assert_eq!(parsed.quality_mode, QualityMode::Pristine);

        let without_ids = r#"{
            "target": { "kind": "display", "display_id": "\\\\.\\DISPLAY1" },
            "fps_cap": null,
            "record_mic": true,
            "record_system": false
        }"#;
        let fallback: StartRecordingRequest =
            serde_json::from_str(without_ids).expect("deserialize StartRecordingRequest legacy");
        assert_eq!(fallback.mic_device_id, None);
        assert_eq!(fallback.system_device_id, None);
        assert_eq!(fallback.quality_mode, QualityMode::Standard);
    }
}
