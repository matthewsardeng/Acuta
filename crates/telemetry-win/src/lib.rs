pub mod cursor;
pub mod focus;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod ring;
pub mod watchdog;
#[cfg(target_os = "windows")]
pub mod win32;

pub use cursor::{
    compose_color_cursor_rgba, compose_monochrome_cursor_rgba, encode_rgba_png,
    map_win32_cursor_id, sha256_hex, CursorBitmap, CursorChange, CursorHandleState,
    CursorShapeTracker, CursorSnapshotProvider,
};
#[cfg(target_os = "windows")]
pub use cursor::{extract_win32_hcursor, query_win32_cursor_state, WinCursorProvider};
pub use focus::{
    map_msaa_role, map_uia_control_type, rect_from_ltrb, BoundedDropOldestQueue,
    FocusTelemetryConfig, FocusTelemetryEvent, FocusThrottle, ProcessCircuitBreaker,
    TimedFocusEvent, WindowBoundsDeduplicator,
};
#[cfg(target_os = "windows")]
pub use focus::{
    query_caret_rect, query_msaa_focus_rect, query_window_bounds, FocusTelemetryWorker,
};
pub use ring::{SpscRing, DEFAULT_RING_CAPACITY};
pub use watchdog::{
    decode_ll_mouse_message, decode_raw_mouse_buttons, qpc_delta_to_ns, qpc_delta_to_us,
    ButtonBackupDeduplicator, CallbackHistogram, CallbackTimingStats, EventSource,
    PendingBackupButton, RawEventKind, RawMouseEvent, WatchdogConfig, WatchdogDecision,
    WatchdogState, RAW_INPUT_DEDUP_WINDOW_US, RAW_MOUSE_BUTTON_MASK,
};
#[cfg(target_os = "windows")]
pub use win32::{qpc_freq, qpc_now, query_cursor_pos, CursorPosProvider, WinInputRecorder};
#[cfg(target_os = "windows")]
pub type PlatformInputRecorder = WinInputRecorder;
#[cfg(target_os = "linux")]
pub use linux::{qpc_freq, qpc_now, LinuxInputRecorder};
#[cfg(target_os = "linux")]
pub type PlatformInputRecorder = LinuxInputRecorder;
#[cfg(target_os = "macos")]
pub use macos::{qpc_freq, qpc_now, MacOsInputRecorder};
#[cfg(target_os = "macos")]
pub type PlatformInputRecorder = MacOsInputRecorder;

use std::fmt;
use std::io;
use std::path::PathBuf;
use std::time::Duration;
use telemetry_format::{Marker, TelemetryError};

pub const DEFAULT_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(1);

pub const DEFAULT_CURSOR_POLL_INTERVAL: Duration = Duration::from_millis(16);

#[derive(Debug)]
pub enum InputRecorderError {
    AlreadyRunning,
    NotRunning,
    HookInstallFailed(String),
    RawInputInitFailed(String),
    Io(io::Error),
    Telemetry(TelemetryError),
    Platform(String),
}

impl fmt::Display for InputRecorderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRunning => write!(f, "input telemetry recorder is already running"),
            Self::NotRunning => write!(f, "input telemetry recorder is not running"),
            Self::HookInstallFailed(msg) => write!(f, "mouse hook installation failed: {msg}"),
            Self::RawInputInitFailed(msg) => write!(f, "raw input registration failed: {msg}"),
            Self::Io(err) => write!(f, "telemetry I/O error: {err}"),
            Self::Telemetry(err) => write!(f, "telemetry format error: {err}"),
            Self::Platform(msg) => write!(f, "platform input recorder error: {msg}"),
        }
    }
}

impl std::error::Error for InputRecorderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Telemetry(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for InputRecorderError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<TelemetryError> for InputRecorderError {
    fn from(value: TelemetryError) -> Self {
        Self::Telemetry(value)
    }
}

#[derive(Debug, Clone)]
pub struct InputRecorderConfig {
    pub output_path: PathBuf,

    pub qpc_freq: u64,

    pub t0_qpc: u64,

    pub heartbeat_interval: Duration,

    pub watchdog: WatchdogConfig,

    pub enable_raw_input_backup: bool,

    pub cursors_dir: Option<PathBuf>,

    pub enable_cursor_shape_capture: bool,

    pub cursor_poll_interval: Duration,

    pub enable_focus_telemetry: bool,

    pub focus: FocusTelemetryConfig,
}

impl InputRecorderConfig {
    pub fn new(output_path: impl Into<PathBuf>, qpc_freq: u64, t0_qpc: u64) -> Self {
        Self {
            output_path: output_path.into(),
            qpc_freq,
            t0_qpc,
            heartbeat_interval: DEFAULT_HEARTBEAT_INTERVAL,
            watchdog: WatchdogConfig::default(),
            enable_raw_input_backup: true,
            cursors_dir: None,
            enable_cursor_shape_capture: true,
            cursor_poll_interval: DEFAULT_CURSOR_POLL_INTERVAL,
            enable_focus_telemetry: true,
            focus: FocusTelemetryConfig::default(),
        }
    }

    pub fn resolved_cursors_dir(&self) -> PathBuf {
        if let Some(ref dir) = self.cursors_dir {
            dir.clone()
        } else {
            self.output_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| p.join("cursors"))
                .unwrap_or_else(|| PathBuf::from("cursors"))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InputRecorderStats {
    pub hook_events_captured: u64,
    pub move_records_written: u64,
    pub button_records_written: u64,
    pub raw_input_backup_buttons: u64,
    pub watchdog_fallback_moves: u64,
    pub cursor_shape_defs_written: u64,
    pub cursor_shapes_written: u64,
    pub cursor_pngs_written: u64,
    pub window_bounds_written: u64,
    pub focus_rects_written: u64,
    pub msaa_fallback_focus_rects: u64,
    pub caret_rects_written: u64,
    pub focus_queue_drops: u64,
    pub uia_circuit_breaker_trips: u64,
    pub markers_written: u64,
    pub heartbeats_written: u64,
    pub ring_drops: u64,
    pub hook_gaps: u64,
    pub hook_reinstall_attempts: u64,
    pub hook_reinstall_successes: u64,
    pub hook_reinstall_failures: u64,
    pub raw_input_active: bool,
    pub callback_timing: CallbackTimingStats,
}

pub trait InputRecorder {
    fn start(&mut self) -> Result<(), InputRecorderError>;

    fn stop(&mut self) -> Result<InputRecorderStats, InputRecorderError>;

    fn emit_marker(&self, marker: Marker) -> Result<(), InputRecorderError>;

    fn is_running(&self) -> bool;

    fn stats(&self) -> InputRecorderStats;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use telemetry_format::MarkerKind;

    struct NoopRecorder {
        running: bool,
        markers: std::sync::Mutex<Vec<Marker>>,
    }

    impl InputRecorder for NoopRecorder {
        fn start(&mut self) -> Result<(), InputRecorderError> {
            if self.running {
                return Err(InputRecorderError::AlreadyRunning);
            }
            self.running = true;
            Ok(())
        }

        fn stop(&mut self) -> Result<InputRecorderStats, InputRecorderError> {
            if !self.running {
                return Err(InputRecorderError::NotRunning);
            }
            self.running = false;
            Ok(self.stats())
        }

        fn emit_marker(&self, marker: Marker) -> Result<(), InputRecorderError> {
            if !self.running {
                return Err(InputRecorderError::NotRunning);
            }
            self.markers.lock().unwrap().push(marker);
            Ok(())
        }

        fn is_running(&self) -> bool {
            self.running
        }

        fn stats(&self) -> InputRecorderStats {
            InputRecorderStats {
                markers_written: self.markers.lock().unwrap().len() as u64,
                ..Default::default()
            }
        }
    }

    #[test]
    fn input_recorder_trait_lifecycle_and_markers() {
        let mut r = NoopRecorder {
            running: false,
            markers: std::sync::Mutex::new(Vec::new()),
        };
        assert!(!r.is_running());
        assert!(matches!(r.stop(), Err(InputRecorderError::NotRunning)));

        r.start().unwrap();
        assert!(r.is_running());
        assert!(matches!(r.start(), Err(InputRecorderError::AlreadyRunning)));

        r.emit_marker(Marker {
            kind: MarkerKind::Pause,
            metadata: BTreeMap::new(),
        })
        .unwrap();
        let stats = r.stop().unwrap();
        assert!(!r.is_running());
        assert_eq!(stats.markers_written, 1);
    }
}
