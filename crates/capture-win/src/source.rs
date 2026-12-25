use crate::display::{monitor_for_single_monitor_region, DisplayInfo, DisplayRefreshRate};
use crate::dpi::{rect_to_monitor_relative, PointPx, RectPx};
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;
use std::time::Duration;

pub const WIN10_MIN_BUILD: u32 = 19_041;

pub const WIN11_MIN_BUILD: u32 = 22_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureTarget {
    Display { display_id: String },

    Window { hwnd: isize },

    Region { rect_px: RectPx },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CaptureBackendKind {
    #[default]
    Auto,

    Wgc,

    DxgiDesktopDuplication,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResolvedBackend {
    Wgc,
    DxgiDesktopDuplication,
    GdiPrintWindow,
    ScreenCaptureKit,
    AvFoundation,
    WaylandPipeWire,
    X11Grab,
    GrimWlroots,
}

impl fmt::Display for ResolvedBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wgc => write!(f, "WGC"),
            Self::DxgiDesktopDuplication => write!(f, "DXGI Desktop Duplication"),
            Self::GdiPrintWindow => write!(f, "GDI PrintWindow"),
            Self::ScreenCaptureKit => write!(f, "ScreenCaptureKit"),
            Self::AvFoundation => write!(f, "AVFoundation"),
            Self::WaylandPipeWire => write!(f, "Wayland PipeWire"),
            Self::X11Grab => write!(f, "X11Grab"),
            Self::GrimWlroots => write!(f, "Wayland grim"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureConfig {
    pub target: CaptureTarget,

    pub fps_cap: Option<f64>,

    pub exclude_cursor: bool,

    pub borderless: bool,

    pub backend: CaptureBackendKind,
}

impl CaptureConfig {
    pub fn for_display(display_id: impl Into<String>) -> Self {
        Self {
            target: CaptureTarget::Display {
                display_id: display_id.into(),
            },
            fps_cap: None,
            exclude_cursor: true,
            borderless: true,
            backend: CaptureBackendKind::Auto,
        }
    }

    pub fn for_window(hwnd: isize) -> Self {
        Self {
            target: CaptureTarget::Window { hwnd },
            fps_cap: None,
            exclude_cursor: true,
            borderless: true,
            backend: CaptureBackendKind::Auto,
        }
    }

    pub fn for_region(rect_px: RectPx) -> Self {
        Self {
            target: CaptureTarget::Region { rect_px },
            fps_cap: None,
            exclude_cursor: true,
            borderless: true,
            backend: CaptureBackendKind::Auto,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureMetadata {
    pub backend: ResolvedBackend,
    pub output_width: u32,
    pub output_height: u32,

    pub origin_px: PointPx,

    pub refresh_hz: Option<DisplayRefreshRate>,

    pub qpc_freq: u64,

    pub t0_qpc: u64,

    pub cursor_excluded: bool,

    pub borderless: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameMetadata {
    pub width: u32,

    pub height: u32,

    pub qpc_ticks: i64,

    pub timestamp_us: u64,

    pub sequence: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CaptureStats {
    pub frames_captured: u64,
    pub frames_dropped: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropBox {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl CropBox {
    pub fn width(self) -> u32 {
        self.right.saturating_sub(self.left)
    }

    pub fn height(self) -> u32 {
        self.bottom.saturating_sub(self.top)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    DisplayNotFound(String),
    InvalidWindow(isize),
    WindowClosed(isize),
    WindowMinimized(isize),
    ElevatedWindow,
    InvalidRegion(String),
    RegionSpansMultipleMonitors {
        region: RectPx,
    },
    UnsupportedTarget(String),
    BackendUnavailable {
        backend: ResolvedBackend,
        reason: String,
    },
    DeviceLost(String),
    TargetClosed,
    NotStarted,
    Platform(String),
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DisplayNotFound(id) => write!(f, "display not found: {id}"),
            Self::InvalidWindow(hwnd) => write!(f, "invalid or uncapturable window handle: {hwnd:#x}"),
            Self::WindowClosed(hwnd) => write!(f, "selected window ({hwnd:#x}) was closed"),
            Self::WindowMinimized(_) => {
                write!(f, "selected window is minimized; restore it before recording")
            }
            Self::ElevatedWindow => write!(
                f,
                "selected window is running as Administrator; run Acuta as Administrator to capture it"
            ),
            Self::InvalidRegion(msg) => write!(f, "invalid capture region: {msg}"),
            Self::RegionSpansMultipleMonitors { region } => write!(
                f,
                "capture region {}x{}@({},{}) spans multiple monitors; MVP requires a single-monitor region",
                region.width, region.height, region.x, region.y
            ),
            Self::UnsupportedTarget(msg) => write!(f, "unsupported capture target: {msg}"),
            Self::BackendUnavailable { backend, reason } => {
                write!(f, "{backend} backend unavailable: {reason}")
            }
            Self::DeviceLost(msg) => write!(f, "capture device/session lost: {msg}"),
            Self::TargetClosed => write!(f, "capture target was closed"),
            Self::NotStarted => write!(f, "capture source has not been started"),
            Self::Platform(msg) => write!(f, "platform capture error: {msg}"),
        }
    }
}

impl Error for CaptureError {}

pub trait CapturedFrameView {
    fn metadata(&self) -> FrameMetadata;

    fn width(&self) -> u32 {
        self.metadata().width
    }

    fn height(&self) -> u32 {
        self.metadata().height
    }

    fn timestamp_us(&self) -> u64 {
        self.metadata().timestamp_us
    }
}

pub trait CaptureSource {
    type Frame: CapturedFrameView;

    fn start(&mut self) -> Result<(), CaptureError>;

    fn stop(&mut self) -> Result<(), CaptureError>;

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Self::Frame>, CaptureError>;

    fn metadata(&self) -> &CaptureMetadata;

    fn stats(&self) -> CaptureStats;
}

pub fn select_backend(
    preferred: CaptureBackendKind,
    target: &CaptureTarget,
    os_build: u32,
) -> Result<ResolvedBackend, CaptureError> {
    match preferred {
        CaptureBackendKind::Auto => match target {
            CaptureTarget::Window { .. } => Ok(ResolvedBackend::Wgc),
            CaptureTarget::Display { .. } | CaptureTarget::Region { .. } => {
                if os_build >= WIN11_MIN_BUILD {
                    Ok(ResolvedBackend::Wgc)
                } else {
                    Ok(ResolvedBackend::DxgiDesktopDuplication)
                }
            }
        },
        CaptureBackendKind::Wgc => Ok(ResolvedBackend::Wgc),
        CaptureBackendKind::DxgiDesktopDuplication => match target {
            CaptureTarget::Window { .. } => Err(CaptureError::UnsupportedTarget(
                "DXGI Desktop Duplication supports full-display and single-monitor region capture only; use WGC for window capture".to_string(),
            )),
            CaptureTarget::Display { .. } | CaptureTarget::Region { .. } => {
                Ok(ResolvedBackend::DxgiDesktopDuplication)
            }
        },
    }
}

pub fn resolve_single_monitor_region(
    displays: &[DisplayInfo],
    region: RectPx,
) -> Result<(&DisplayInfo, RectPx), CaptureError> {
    if region.is_empty() {
        return Err(CaptureError::InvalidRegion(
            "region width and height must be non-zero".to_string(),
        ));
    }

    if let Some(display) = monitor_for_single_monitor_region(displays, region) {
        let rel = rect_to_monitor_relative(region, display.bounds_px).ok_or_else(|| {
            CaptureError::InvalidRegion("region failed monitor-relative conversion".to_string())
        })?;
        return Ok((display, rel));
    }

    let intersecting_count = displays
        .iter()
        .filter(|d| d.bounds_px.intersect(region).is_some())
        .count();

    if intersecting_count >= 2 {
        return Err(CaptureError::RegionSpansMultipleMonitors { region });
    }

    Err(CaptureError::InvalidRegion(format!(
        "region {}x{}@({},{}) does not lie completely within any single display",
        region.width, region.height, region.x, region.y
    )))
}

pub fn compute_crop_box(src_w: u32, src_h: u32, crop_rel: RectPx) -> Result<CropBox, CaptureError> {
    if crop_rel.is_empty() {
        return Err(CaptureError::InvalidRegion(
            "crop rectangle width and height must be non-zero".to_string(),
        ));
    }
    if crop_rel.x < 0 || crop_rel.y < 0 {
        return Err(CaptureError::InvalidRegion(format!(
            "crop origin ({},{}) must be non-negative in source-texture coordinates",
            crop_rel.x, crop_rel.y
        )));
    }
    let left = crop_rel.x as u32;
    let top = crop_rel.y as u32;
    let right = left.checked_add(crop_rel.width).ok_or_else(|| {
        CaptureError::InvalidRegion("crop right coordinate overflowed u32".to_string())
    })?;
    let bottom = top.checked_add(crop_rel.height).ok_or_else(|| {
        CaptureError::InvalidRegion("crop bottom coordinate overflowed u32".to_string())
    })?;

    if right > src_w || bottom > src_h {
        return Err(CaptureError::InvalidRegion(format!(
            "crop box ({left},{top})-({right},{bottom}) exceeds source texture {src_w}x{src_h}"
        )));
    }

    Ok(CropBox {
        left,
        top,
        right,
        bottom,
    })
}

pub fn qpc_delta_to_us(delta_ticks: i64, qpc_freq: u64) -> u64 {
    if delta_ticks <= 0 || qpc_freq == 0 {
        return 0;
    }
    let us = (delta_ticks as u128).saturating_mul(1_000_000) / u128::from(qpc_freq);
    u64::try_from(us).unwrap_or(u64::MAX)
}

pub fn should_accept_vfr_frame(
    last_accepted_qpc: Option<i64>,
    now_qpc: i64,
    fps_cap: Option<f64>,
    qpc_freq: u64,
) -> bool {
    let Some(last) = last_accepted_qpc else {
        return true;
    };
    let Some(cap) = fps_cap else {
        return true;
    };
    if !cap.is_finite() || cap <= 0.0 || qpc_freq == 0 {
        return true;
    }
    let elapsed = now_qpc.saturating_sub(last);
    if elapsed < 0 {
        return true;
    }

    let min_interval_ticks = ((qpc_freq as f64) / cap).max(1.0);
    let tolerance_ticks = (qpc_freq as f64) * 0.0005;
    (elapsed as f64) + tolerance_ticks >= min_interval_ticks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_display(id: &str, x: i32, y: i32, width: u32, height: u32) -> DisplayInfo {
        DisplayInfo {
            id: id.to_string(),
            friendly_name: id.to_string(),
            hmonitor: 1,
            adapter_luid: (0, 1),
            is_primary: x == 0 && y == 0,
            bounds_px: RectPx {
                x,
                y,
                width,
                height,
            },
            work_area_px: RectPx {
                x,
                y,
                width,
                height,
            },
            dpi: 96,
            dpi_scale: 1.0,
            refresh_hz: DisplayRefreshRate {
                num: 144_000,
                den: 1_000,
            },
            supported_hz: vec![],
            hdr_active: false,
        }
    }

    #[test]
    fn select_backend_follows_win11_vs_win10_architecture_rules() {
        let disp = CaptureTarget::Display {
            display_id: r"\\.\DISPLAY1".to_string(),
        };
        let win = CaptureTarget::Window { hwnd: 0x1234 };
        let region = CaptureTarget::Region {
            rect_px: RectPx {
                x: 0,
                y: 0,
                width: 640,
                height: 360,
            },
        };

        assert_eq!(
            select_backend(CaptureBackendKind::Auto, &disp, 26_200).unwrap(),
            ResolvedBackend::Wgc
        );
        assert_eq!(
            select_backend(CaptureBackendKind::Auto, &win, 22_000).unwrap(),
            ResolvedBackend::Wgc
        );
        assert_eq!(
            select_backend(CaptureBackendKind::Auto, &region, 22_000).unwrap(),
            ResolvedBackend::Wgc
        );

        assert_eq!(
            select_backend(CaptureBackendKind::Auto, &disp, 19_045).unwrap(),
            ResolvedBackend::DxgiDesktopDuplication
        );
        assert_eq!(
            select_backend(CaptureBackendKind::Auto, &region, 19_041).unwrap(),
            ResolvedBackend::DxgiDesktopDuplication
        );
        assert_eq!(
            select_backend(CaptureBackendKind::Auto, &win, 19_045).unwrap(),
            ResolvedBackend::Wgc
        );

        assert_eq!(
            select_backend(CaptureBackendKind::Wgc, &disp, 19_045).unwrap(),
            ResolvedBackend::Wgc
        );

        assert_eq!(
            select_backend(CaptureBackendKind::DxgiDesktopDuplication, &disp, 26_200).unwrap(),
            ResolvedBackend::DxgiDesktopDuplication
        );
        assert_eq!(
            select_backend(CaptureBackendKind::DxgiDesktopDuplication, &region, 26_200).unwrap(),
            ResolvedBackend::DxgiDesktopDuplication
        );
        assert!(matches!(
            select_backend(CaptureBackendKind::DxgiDesktopDuplication, &win, 26_200),
            Err(CaptureError::UnsupportedTarget(_))
        ));
    }

    #[test]
    fn resolve_single_monitor_region_enforces_mvp_constraint() {
        let displays = vec![
            sample_display(r"\\.\DISPLAY1", 0, 0, 3840, 2160),
            sample_display(r"\\.\DISPLAY2", -2560, 0, 2560, 1440),
        ];

        let inside = RectPx {
            x: -2000,
            y: 120,
            width: 800,
            height: 600,
        };
        let (disp, rel) = resolve_single_monitor_region(&displays, inside).unwrap();
        assert_eq!(disp.id, r"\\.\DISPLAY2");
        assert_eq!(
            rel,
            RectPx {
                x: 560,
                y: 120,
                width: 800,
                height: 600,
            }
        );

        let spanning = RectPx {
            x: -200,
            y: 100,
            width: 600,
            height: 400,
        };
        assert_eq!(
            resolve_single_monitor_region(&displays, spanning),
            Err(CaptureError::RegionSpansMultipleMonitors { region: spanning })
        );

        let empty = RectPx {
            x: 100,
            y: 100,
            width: 0,
            height: 200,
        };
        assert!(matches!(
            resolve_single_monitor_region(&displays, empty),
            Err(CaptureError::InvalidRegion(_))
        ));

        let oob = RectPx {
            x: 3500,
            y: 100,
            width: 500,
            height: 200,
        };
        assert!(matches!(
            resolve_single_monitor_region(&displays, oob),
            Err(CaptureError::InvalidRegion(_))
        ));
    }

    #[test]
    fn compute_crop_box_validates_bounds() {
        let full = compute_crop_box(
            1920,
            1080,
            RectPx {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
        )
        .unwrap();
        assert_eq!(
            full,
            CropBox {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        );
        assert_eq!(full.width(), 1920);
        assert_eq!(full.height(), 1080);

        assert!(matches!(
            compute_crop_box(
                1920,
                1080,
                RectPx {
                    x: -1,
                    y: 0,
                    width: 100,
                    height: 100,
                }
            ),
            Err(CaptureError::InvalidRegion(_))
        ));

        assert!(matches!(
            compute_crop_box(
                1920,
                1080,
                RectPx {
                    x: 1800,
                    y: 0,
                    width: 200,
                    height: 100,
                }
            ),
            Err(CaptureError::InvalidRegion(_))
        ));
    }

    #[test]
    fn qpc_delta_to_us_handles_zero_negative_and_multi_hour_ticks() {
        let freq = 10_000_000u64;
        assert_eq!(qpc_delta_to_us(0, freq), 0);
        assert_eq!(qpc_delta_to_us(-500, freq), 0);
        assert_eq!(qpc_delta_to_us(10_000, 0), 0);
        assert_eq!(qpc_delta_to_us(10_000_000, freq), 1_000_000);

        let ten_hours_ticks: i64 = 10 * 3600 * 10_000_000;
        assert_eq!(qpc_delta_to_us(ten_hours_ticks, freq), 36_000_000_000);
    }

    #[test]
    fn should_accept_vfr_frame_enforces_fps_cap_with_jitter_tolerance() {
        let freq = 10_000_000u64;

        assert!(should_accept_vfr_frame(None, 1_000, Some(60.0), freq));

        assert!(should_accept_vfr_frame(Some(1_000), 1_001, None, freq));

        assert!(!should_accept_vfr_frame(
            Some(100_000),
            150_000,
            Some(60.0),
            freq
        ));

        assert!(should_accept_vfr_frame(
            Some(100_000),
            265_000,
            Some(60.0),
            freq
        ));
    }
}
