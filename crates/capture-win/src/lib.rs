pub mod audio;
pub mod clock;
pub mod display;
pub mod dpi;
#[cfg(target_os = "windows")]
pub mod dxgi;
#[cfg(target_os = "windows")]
pub mod gdi_window;
#[cfg(target_os = "windows")]
pub mod gpu;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod source;
#[cfg(target_os = "windows")]
pub mod wasapi;
#[cfg(target_os = "windows")]
pub mod wgc;
pub mod window;

pub use audio::{
    pcm_bytes_to_f32_interleaved, qpc_ticks_to_100ns, resolve_packet_qpc_100ns,
    wasapi_qpc_to_relative_us, AudioCaptureConfig, AudioCaptureError, AudioCaptureKind,
    AudioCaptureSource, AudioDeviceInfo, AudioPacket, AudioPcmFormat, AudioStreamFormat,
    AudioSyncAnchor, AudioSyncStats, SyncAction, AUDIO_OUTPUT_SAMPLE_RATE,
};
pub use display::{
    enumerate_displays, merge_supported_refresh_rates, monitor_containing_point,
    monitor_for_single_monitor_region, DisplayInfo, DisplayRefreshRate,
};
pub use dpi::{
    dpi_scale_from_dpi, ensure_per_monitor_dpi_aware_v2, logical_to_physical, physical_to_logical,
    rect_to_monitor_relative, virtual_desktop_to_capture_space, PointDip, PointPx, RectPx,
    STANDARD_DPI,
};
pub use source::{
    compute_crop_box, qpc_delta_to_us, resolve_single_monitor_region, select_backend,
    should_accept_vfr_frame, CaptureBackendKind, CaptureConfig, CaptureError, CaptureMetadata,
    CaptureSource, CaptureStats, CaptureTarget, CapturedFrameView, CropBox, FrameMetadata,
    ResolvedBackend, WIN10_MIN_BUILD, WIN11_MIN_BUILD,
};
pub use window::{
    capture_window_thumbnail, classify_window_availability, enumerate_windows,
    enumerate_windows_with_options, enumerate_windows_with_thumbnails, fit_thumbnail_dimensions,
    get_window_display_affinity, inspect_window_availability, inspect_window_security,
    is_capturable_window_candidate, is_current_process_elevated, set_window_exclude_from_capture,
    WindowAvailability, WindowEnumOptions, WindowFilterCandidate, WindowInfo, WindowSecurityStatus,
    WindowThumbnail, DISPLAY_AFFINITY_EXCLUDE_FROM_CAPTURE, DISPLAY_AFFINITY_MONITOR,
    DISPLAY_AFFINITY_NONE, MIN_CAPTURABLE_WINDOW_PX,
};

#[cfg(not(target_os = "windows"))]
pub use clock::{qpc_freq, qpc_now, windows_build_number, CapturedFrame};
#[cfg(target_os = "windows")]
pub use dxgi::DxgiDuplicationCaptureSource;
#[cfg(target_os = "windows")]
pub use gdi_window::GdiWindowCaptureSource;
#[cfg(target_os = "windows")]
pub use gpu::{qpc_freq, qpc_now, windows_build_number, CapturedFrame, GpuCropper};
#[cfg(target_os = "linux")]
pub use linux::{
    create_capture_source, enumerate_audio_devices, LinuxAudioSource, LinuxCaptureSource,
};
#[cfg(target_os = "macos")]
pub use macos::{
    create_capture_source, enumerate_audio_devices, has_screen_capture_permission,
    request_screen_capture_permission, MacOsAudioSource, MacOsCaptureSource,
};
#[cfg(target_os = "windows")]
pub use wasapi::{ensure_com_mta, enumerate_audio_devices, WasapiAudioSource};
#[cfg(target_os = "windows")]
pub use wgc::WgcCaptureSource;

#[cfg(target_os = "windows")]
pub enum WindowsCaptureSource {
    Wgc(WgcCaptureSource),
    Dxgi(DxgiDuplicationCaptureSource),
    GdiWindow(GdiWindowCaptureSource),
}

#[cfg(target_os = "windows")]
impl WindowsCaptureSource {
    pub fn d3d11_device_and_context(
        &self,
    ) -> Option<(
        windows::Win32::Graphics::Direct3D11::ID3D11Device,
        windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext,
    )> {
        match self {
            Self::Wgc(s) => {
                let dev = s.device().clone();
                let ctx = unsafe { dev.GetImmediateContext() }.ok()?;
                Some((dev, ctx))
            }
            Self::Dxgi(s) => s.d3d11_device_and_context(),
            Self::GdiWindow(s) => s.d3d11_device_and_context(),
        }
    }
}

#[cfg(target_os = "windows")]
impl CaptureSource for WindowsCaptureSource {
    type Frame = CapturedFrame;

    fn start(&mut self) -> Result<(), CaptureError> {
        match self {
            Self::Wgc(s) => s.start(),
            Self::Dxgi(s) => s.start(),
            Self::GdiWindow(s) => s.start(),
        }
    }

    fn stop(&mut self) -> Result<(), CaptureError> {
        match self {
            Self::Wgc(s) => s.stop(),
            Self::Dxgi(s) => s.stop(),
            Self::GdiWindow(s) => s.stop(),
        }
    }

    fn next_frame(
        &mut self,
        timeout: std::time::Duration,
    ) -> Result<Option<Self::Frame>, CaptureError> {
        match self {
            Self::Wgc(s) => s.next_frame(timeout),
            Self::Dxgi(s) => s.next_frame(timeout),
            Self::GdiWindow(s) => s.next_frame(timeout),
        }
    }

    fn metadata(&self) -> &CaptureMetadata {
        match self {
            Self::Wgc(s) => s.metadata(),
            Self::Dxgi(s) => s.metadata(),
            Self::GdiWindow(s) => s.metadata(),
        }
    }

    fn stats(&self) -> CaptureStats {
        match self {
            Self::Wgc(s) => s.stats(),
            Self::Dxgi(s) => s.stats(),
            Self::GdiWindow(s) => s.stats(),
        }
    }
}

#[cfg(target_os = "windows")]
pub fn create_capture_source(config: CaptureConfig) -> Result<WindowsCaptureSource, CaptureError> {
    let os_build = windows_build_number();
    let resolved = select_backend(config.backend, &config.target, os_build)?;

    match resolved {
        ResolvedBackend::Wgc => match WgcCaptureSource::new(config.clone()) {
            Ok(wgc) => Ok(WindowsCaptureSource::Wgc(wgc)),
            Err(CaptureError::BackendUnavailable { .. })
                if config.backend == CaptureBackendKind::Auto
                    && matches!(config.target, CaptureTarget::Window { .. }) =>
            {
                Ok(WindowsCaptureSource::GdiWindow(
                    GdiWindowCaptureSource::new(config)?,
                ))
            }
            Err(err) => Err(err),
        },
        ResolvedBackend::DxgiDesktopDuplication | ResolvedBackend::GdiPrintWindow => {
            match DxgiDuplicationCaptureSource::new(config.clone()) {
                Ok(dxgi) => Ok(WindowsCaptureSource::Dxgi(dxgi)),
                Err(CaptureError::BackendUnavailable { .. })
                    if config.backend == CaptureBackendKind::Auto =>
                {
                    Ok(WindowsCaptureSource::Wgc(WgcCaptureSource::new(config)?))
                }
                Err(err) => Err(err),
            }
        }
        other => Err(CaptureError::BackendUnavailable {
            backend: other,
            reason: format!("{other} is not supported on Windows"),
        }),
    }
}
