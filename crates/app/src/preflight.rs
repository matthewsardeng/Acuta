use capture_win::{DisplayInfo, WindowAvailability, WindowSecurityStatus};
use encode::{
    compute_bitrate_ceiling_bps, EncoderCapabilityProfile, QualityMode, ThroughputAdvisory,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DISK_WARN_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const DISK_WARN_MINUTES: f64 = 10.0;

pub const DISK_CRITICAL_BYTES: u64 = 512 * 1024 * 1024;
pub const DISK_CRITICAL_MINUTES: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoticeSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreflightNoticeKind {
    DiskLow,
    DiskCritical,
    HdrSdrTonemap,
    ElevatedWindow,
    DrmProtected,
    WindowUnavailable,
    ThroughputExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreflightNotice {
    pub kind: PreflightNoticeKind,
    pub severity: NoticeSeverity,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_hint: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiskSpaceSeverity {
    Ok,
    Warning,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiskSpaceStatus {
    pub free_bytes: u64,
    pub estimated_mb_per_min: f64,
    pub estimated_minutes_remaining: f64,
    pub severity: DiskSpaceSeverity,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreflightReport {
    pub disk: DiskSpaceStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub throughput: Option<ThroughputAdvisory>,
    pub notices: Vec<PreflightNotice>,

    pub can_start: bool,
}

pub fn estimate_mb_per_min(
    width: u32,
    height: u32,
    target_fps: f64,
    mode: QualityMode,
    include_audio: bool,
) -> f64 {
    let ceiling_bps = compute_bitrate_ceiling_bps(width, height, target_fps, mode) as f64;
    let video_bps = ceiling_bps * 0.45;
    let audio_bps = if include_audio { 256_000.0 } else { 0.0 };
    ((video_bps + audio_bps) / 8.0) * 60.0 / (1024.0 * 1024.0)
}

pub fn evaluate_disk_space(free_bytes: u64, estimated_mb_per_min: f64) -> DiskSpaceStatus {
    let mb_per_min = estimated_mb_per_min.max(1.0);
    let free_mb = (free_bytes as f64) / (1024.0 * 1024.0);
    let estimated_minutes_remaining = free_mb / mb_per_min;

    let severity = if free_bytes < DISK_CRITICAL_BYTES
        || estimated_minutes_remaining < DISK_CRITICAL_MINUTES
    {
        DiskSpaceSeverity::Critical
    } else if free_bytes < DISK_WARN_BYTES || estimated_minutes_remaining < DISK_WARN_MINUTES {
        DiskSpaceSeverity::Warning
    } else {
        DiskSpaceSeverity::Ok
    };

    DiskSpaceStatus {
        free_bytes,
        estimated_mb_per_min: mb_per_min,
        estimated_minutes_remaining,
        severity,
    }
}

#[cfg(target_os = "windows")]
pub fn query_available_disk_bytes(path: &Path) -> Result<u64, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let mut candidate = path;
    while !candidate.exists() {
        match candidate.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => candidate = parent,
            _ => break,
        }
    }

    let wide: Vec<u16> = candidate
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free_available = 0u64;
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free_available), None, None) }
        .map_err(|e| {
            format!(
                "GetDiskFreeSpaceExW failed for '{}': {e}",
                candidate.display()
            )
        })?;
    Ok(free_available)
}

#[cfg(unix)]
pub fn query_available_disk_bytes(path: &Path) -> Result<u64, String> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let mut candidate = path;
    while !candidate.exists() {
        match candidate.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => candidate = parent,
            _ => break,
        }
    }
    let c_path = CString::new(candidate.as_os_str().as_bytes())
        .map_err(|e| format!("invalid path for statvfs: {e}"))?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
    if rc != 0 {
        return Err(format!("statvfs failed for '{}'", candidate.display()));
    }
    #[allow(clippy::unnecessary_cast)]
    let avail = (stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64);
    Ok(avail)
}

#[cfg(not(any(target_os = "windows", unix)))]
pub fn query_available_disk_bytes(_path: &Path) -> Result<u64, String> {
    Ok(10 * 1024 * 1024 * 1024)
}

#[allow(clippy::too_many_arguments)]
pub fn build_preflight_report(
    free_bytes: u64,
    width: u32,
    height: u32,
    target_fps: f64,
    mode: QualityMode,
    include_audio: bool,
    display: Option<&DisplayInfo>,
    window_security: Option<WindowSecurityStatus>,
    window_availability: Option<WindowAvailability>,
    encoder_profile: Option<&EncoderCapabilityProfile>,
) -> PreflightReport {
    let est_mb_per_min = estimate_mb_per_min(width, height, target_fps, mode, include_audio);
    let disk = evaluate_disk_space(free_bytes, est_mb_per_min);
    let throughput = encoder_profile.and_then(|p| p.check_budget(mode, width, height, target_fps));

    let mut notices = Vec::new();
    match disk.severity {
        DiskSpaceSeverity::Critical => notices.push(PreflightNotice {
            kind: PreflightNoticeKind::DiskCritical,
            severity: NoticeSeverity::Critical,
            message: format!(
                "Critically low disk space ({:.1} MiB free, ~{:.0} min remaining). Free space before recording.",
                (disk.free_bytes as f64) / (1024.0 * 1024.0),
                disk.estimated_minutes_remaining.max(0.0),
            ),
            action_hint: Some("Free disk space or change the recordings folder.".to_string()),
        }),
        DiskSpaceSeverity::Warning => notices.push(PreflightNotice {
            kind: PreflightNoticeKind::DiskLow,
            severity: NoticeSeverity::Warning,
            message: format!(
                "Low disk space ({:.2} GiB free, ~{:.0} min estimated at {:.0} MB/min).",
                (disk.free_bytes as f64) / (1024.0 * 1024.0 * 1024.0),
                disk.estimated_minutes_remaining,
                disk.estimated_mb_per_min,
            ),
            action_hint: Some("Recording stops gracefully if disk reaches critical reserve.".to_string()),
        }),
        DiskSpaceSeverity::Ok => {}
    }

    if display.is_some_and(|d| d.hdr_active) {
        notices.push(PreflightNotice {
            kind: PreflightNoticeKind::HdrSdrTonemap,
            severity: NoticeSeverity::Info,
            message: if cfg!(target_os = "windows") {
                "HDR display active - Windows DWM will tone-map capture to SDR (BT.709)."
                    .to_string()
            } else {
                "HDR display active - capture will be tone-mapped to SDR (BT.709).".to_string()
            },
            action_hint: None,
        });
    }

    if let Some(sec) = window_security {
        if sec.is_elevated {
            notices.push(PreflightNotice {
                kind: PreflightNoticeKind::ElevatedWindow,
                severity: NoticeSeverity::Warning,
                message: "Target window is running as Administrator (UIPI active).".to_string(),
                action_hint: Some(
                    "Run Acuta as administrator to capture input over elevated apps.".to_string(),
                ),
            });
        }
        if sec.is_protected {
            notices.push(PreflightNotice {
                kind: PreflightNoticeKind::DrmProtected,
                severity: NoticeSeverity::Warning,
                message:
                    "Target window is display-protected / DRM-restricted and may appear black."
                        .to_string(),
                action_hint: None,
            });
        }
    }

    match window_availability {
        Some(WindowAvailability::Closed) => notices.push(PreflightNotice {
            kind: PreflightNoticeKind::WindowUnavailable,
            severity: NoticeSeverity::Critical,
            message: "Selected window was closed.".to_string(),
            action_hint: Some("Choose another open window.".to_string()),
        }),
        Some(WindowAvailability::Minimized) => notices.push(PreflightNotice {
            kind: PreflightNoticeKind::WindowUnavailable,
            severity: NoticeSeverity::Warning,
            message: "Selected window is minimized and cannot be captured until restored."
                .to_string(),
            action_hint: Some("Restore the window from the taskbar or choose another.".to_string()),
        }),
        Some(WindowAvailability::HiddenOrCloaked) => notices.push(PreflightNotice {
            kind: PreflightNoticeKind::WindowUnavailable,
            severity: NoticeSeverity::Warning,
            message: "Selected window is hidden or on another desktop.".to_string(),
            action_hint: Some("Bring the window into view or choose another.".to_string()),
        }),
        Some(WindowAvailability::Capturable) | None => {}
    }

    if let Some(adv) = throughput.as_ref() {
        if !adv.sustainable {
            if let Some(warning) = &adv.warning {
                notices.push(PreflightNotice {
                    kind: PreflightNoticeKind::ThroughputExceeded,
                    severity: NoticeSeverity::Warning,
                    message: warning.clone(),
                    action_hint: adv
                        .suggested_fps_cap
                        .map(|cap| format!("Cap FPS to {cap} Hz")),
                });
            }
        }
    }

    let window_blocked = matches!(
        window_availability,
        Some(
            WindowAvailability::Closed
                | WindowAvailability::Minimized
                | WindowAvailability::HiddenOrCloaked
        )
    );
    let can_start = disk.severity != DiskSpaceSeverity::Critical && !window_blocked;
    PreflightReport {
        disk,
        throughput,
        notices,
        can_start,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use capture_win::{DisplayRefreshRate, RectPx};
    use encode::{CodecKind, EncoderBackend, EncoderBenchmarkResult, PROFILE_SCHEMA_VERSION};

    #[test]
    fn disk_space_evaluation_triggers_ok_warning_and_critical_cleanly() {
        let ok = evaluate_disk_space(20 * 1024 * 1024 * 1024, 120.0);
        assert_eq!(ok.severity, DiskSpaceSeverity::Ok);

        let warn_bytes = evaluate_disk_space(1500 * 1024 * 1024, 50.0);
        assert_eq!(warn_bytes.severity, DiskSpaceSeverity::Warning);

        let warn_mins = evaluate_disk_space(3 * 1024 * 1024 * 1024, 400.0);
        assert_eq!(warn_mins.severity, DiskSpaceSeverity::Warning);

        let crit = evaluate_disk_space(256 * 1024 * 1024, 100.0);
        assert_eq!(crit.severity, DiskSpaceSeverity::Critical);
    }

    #[test]
    fn preflight_report_surfaces_hdr_elevated_drm_and_throughput_notices() {
        let hdr_display = DisplayInfo {
            id: r"\\.\DISPLAY1".to_string(),
            friendly_name: "OLED HDR".to_string(),
            hmonitor: 1,
            adapter_luid: (0, 1),
            is_primary: true,
            bounds_px: RectPx {
                x: 0,
                y: 0,
                width: 3840,
                height: 2160,
            },
            work_area_px: RectPx {
                x: 0,
                y: 0,
                width: 3840,
                height: 2120,
            },
            dpi: 144,
            dpi_scale: 1.5,
            refresh_hz: DisplayRefreshRate {
                num: 240_000,
                den: 1_000,
            },
            supported_hz: vec![],
            hdr_active: true,
        };
        let profile = EncoderCapabilityProfile {
            schema_version: PROFILE_SCHEMA_VERSION,
            hardware_fingerprint: "test".to_string(),
            ffmpeg_version: "8.0.1".to_string(),
            standard_results: vec![EncoderBenchmarkResult {
                backend: EncoderBackend::HevcNvenc,
                codec: CodecKind::Hevc,
                quality_mode: QualityMode::Standard,
                available: true,
                zero_copy_d3d11: true,
                probe_width: 1920,
                probe_height: 1080,
                measured_fps: 300.0,
                error: None,
            }],
            pristine_results: vec![],
        };
        let sec = WindowSecurityStatus {
            is_elevated: true,
            is_self_elevated: false,
            display_affinity: 0x11,
            is_protected: true,
        };

        let report = build_preflight_report(
            50 * 1024 * 1024 * 1024,
            3840,
            2160,
            240.0,
            QualityMode::Standard,
            true,
            Some(&hdr_display),
            Some(sec),
            Some(WindowAvailability::Capturable),
            Some(&profile),
        );

        assert!(report.can_start);
        let kinds: Vec<PreflightNoticeKind> = report.notices.iter().map(|n| n.kind).collect();
        assert!(kinds.contains(&PreflightNoticeKind::HdrSdrTonemap));
        assert!(kinds.contains(&PreflightNoticeKind::ElevatedWindow));
        assert!(kinds.contains(&PreflightNoticeKind::DrmProtected));
        assert!(kinds.contains(&PreflightNoticeKind::ThroughputExceeded));
        assert_eq!(report.throughput.unwrap().suggested_fps_cap, Some(60));
    }

    #[test]
    fn critical_disk_space_blocks_can_start() {
        let report = build_preflight_report(
            128 * 1024 * 1024,
            1920,
            1080,
            60.0,
            QualityMode::Standard,
            true,
            None,
            None,
            None,
            None,
        );
        assert!(!report.can_start);
        assert!(report
            .notices
            .iter()
            .any(|n| n.kind == PreflightNoticeKind::DiskCritical));
    }

    #[test]
    fn unavailable_window_states_block_can_start_with_clear_notices() {
        for avail in [
            WindowAvailability::Closed,
            WindowAvailability::Minimized,
            WindowAvailability::HiddenOrCloaked,
        ] {
            let report = build_preflight_report(
                50 * 1024 * 1024 * 1024,
                1280,
                720,
                60.0,
                QualityMode::Standard,
                true,
                None,
                None,
                Some(avail),
                None,
            );
            assert!(!report.can_start, "expected can_start=false for {avail:?}");
            assert!(
                report
                    .notices
                    .iter()
                    .any(|n| n.kind == PreflightNoticeKind::WindowUnavailable),
                "expected WindowUnavailable notice for {avail:?}"
            );
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn query_available_disk_bytes_returns_nonzero_for_temp_dir() {
        let non_existent = std::env::temp_dir().join("recorder_nonexistent_subdir_check");
        let bytes = query_available_disk_bytes(&non_existent).expect("disk query");
        assert!(bytes > 0);
    }
}
