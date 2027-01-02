pub mod binary;
pub mod manifest;
pub mod project;
pub mod timeline;

pub use binary::{
    read_recovering, ButtonAction, CaretRect, CursorShapeDef, FileHeader, FocusRect,
    HeartbeatCheckpoint, Marker, MarkerKind, MarkerValue, MouseButton, ReadStopReason, RecordType,
    RecoveredTelemetryLog, SystemCursorKind, TelemetryError, TelemetryPayload, TelemetryReader,
    TelemetryRecord, TelemetryWriter, UiaControlType, WindowBounds, WindowState,
    BUTTON_PAYLOAD_LEN, CURSOR_SHAPE_PAYLOAD_LEN, FILE_HEADER_SIZE, HEARTBEAT_PAYLOAD_LEN,
    MAX_RECORD_PAYLOAD_LEN, MOVE_PAYLOAD_LEN,
};
pub use manifest::{
    AudioDriftDiagnostics, AudioTrackKind, AudioTrackMetadata, CaptureTargetKind,
    CaptureTargetManifest, EnvironmentMetadata, MonitorManifest, RationalHz, RecordingManifest,
    RecordingSegment, RectPxManifest, SizePxManifest, VideoEncoderTelemetry, VideoTrackMetadata,
    WebcamTrackMetadata, WindowManifest,
};
pub use project::{
    format_modifier_shortcut, AnnotationItem, AnnotationKind, AspectRatioPreset,
    AudioProjectSettings, AudioTracksSettings, AutoZoomSettings, AutoZoomTriggers, CaptionPosition,
    CaptionSegment, CaptionSettings, CaptionStyle, CaptionWord, ClickEffectStyle, CursorRenderer,
    CursorSettings, DeviceFrameKind, EasingCurve, EditRange, ExportSettings, FrameBackground,
    FrameSettings, GradientStop, IdleHideSettings, MicAudioSettings, PaddingSides, PrivacyMask,
    PrivacyMaskKind, ProjectFile, RippleSettings, ShadowSettings, ShortcutCapEvent,
    ShortcutHudPosition, ShortcutHudSettings, SourceCrop, SpeedSegment, SpringSettings,
    SystemAudioSettings, WebcamSettings, WebcamShape, WebcamZoomBehavior, ZoomEase, ZoomSegment,
    ZoomSegmentOrigin, ZoomSettings, ZoomTarget,
};
pub use timeline::{
    derive_pointer_gestures, parse_hwnd_token, ActiveClickMarker, CaptureSpacePoint,
    CaptureSpaceRect, CaretRectSnapshot, DerivedGesture, FocusRectSnapshot, PointerGestureKind,
    TelemetryFrameSnapshot, TelemetryTimeline, TimedButton, TimedCaretRect, TimedCursorShape,
    TimedFocusRect, TimedMarker, TimedWindowBounds, WindowBoundsSnapshot, CLICK_MAX_DISTANCE_PX,
    CLICK_MAX_DURATION_US, DEFAULT_CLICK_MARKER_WINDOW_US, WINDOW_INTERP_MAX_GAP_US,
};

use serde::Serialize;
use std::io;
use std::path::Path;

pub const MAGIC: [u8; 4] = *b"CTLM";
pub const SCHEMA_VERSION: u16 = 1;
pub const RECORD_HEADER_SIZE: usize = 12;

pub(crate) fn write_json_atomic<T: Serialize>(value: &T, path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let json = serde_json::to_string_pretty(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordHeader {
    pub record_type: u8,
    pub flags: u8,
    pub len: u16,
    pub t_us: u64,
}

impl RecordHeader {
    pub fn to_le_bytes(self) -> [u8; RECORD_HEADER_SIZE] {
        let mut out = [0u8; RECORD_HEADER_SIZE];
        out[0] = self.record_type;
        out[1] = self.flags;
        out[2..4].copy_from_slice(&self.len.to_le_bytes());
        out[4..12].copy_from_slice(&self.t_us.to_le_bytes());
        out
    }

    pub fn from_le_bytes(bytes: [u8; RECORD_HEADER_SIZE]) -> Self {
        Self {
            record_type: bytes[0],
            flags: bytes[1],
            len: u16::from_le_bytes([bytes[2], bytes[3]]),
            t_us: u64::from_le_bytes([
                bytes[4], bytes[5], bytes[6], bytes[7], bytes[8], bytes[9], bytes[10], bytes[11],
            ]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_header_round_trip_matches_12_byte_wire_layout() {
        let hdr = RecordHeader {
            record_type: 1,
            flags: 0,
            len: 8,
            t_us: 1_234_567_890,
        };
        let encoded = hdr.to_le_bytes();
        assert_eq!(encoded.len(), 12);
        assert_eq!(RecordHeader::from_le_bytes(encoded), hdr);
        assert_eq!(&MAGIC, b"CTLM");
        assert_eq!(SCHEMA_VERSION, 1);
    }
}
