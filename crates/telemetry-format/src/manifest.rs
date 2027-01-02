use crate::{write_json_atomic, SCHEMA_VERSION};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioTrackKind {
    System,
    Mic,
}

impl AudioTrackKind {
    pub fn default_filename(self) -> &'static str {
        match self {
            Self::System => "audio_system.opus",
            Self::Mic => "audio_mic.opus",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioDriftDiagnostics {
    pub device_name: String,
    pub device_sample_rate: u32,
    pub device_channels: u16,
    pub estimated_drift_ppm: f64,
    pub max_abs_offset_us: i64,
    pub silence_frames_inserted: u64,
    pub dropped_frames: u64,
    pub discontinuities: u64,
    pub qpc_fallbacks: u64,
    pub total_output_frames: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioTrackMetadata {
    pub kind: AudioTrackKind,
    pub file: String,
    pub sample_rate: u32,
    pub channels: u16,

    pub start_us: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drift_diagnostics: Option<AudioDriftDiagnostics>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingSegment {
    pub start_us: u64,
    pub end_us: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RationalHz {
    pub num: u32,
    pub den: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RectPxManifest {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SizePxManifest {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonitorManifest {
    pub id: String,
    pub bounds_px: RectPxManifest,
    pub dpi_scale: f64,
    pub refresh_hz: RationalHz,
    pub supported_hz: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowManifest {
    pub hwnd_token: String,
    pub title: String,
    pub process: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureTargetKind {
    Display,
    Window,
    Region,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptureTargetManifest {
    pub kind: CaptureTargetKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<MonitorManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop_rect_px: Option<RectPxManifest>,
    pub output_size_px: SizePxManifest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoEncoderTelemetry {
    pub backend: String,
    pub zero_copy_d3d11: bool,
    pub frames_received: u64,
    pub frames_encoded: u64,
    pub capture_dropped_frames: u64,
    pub encoder_dropped_frames: u64,
    pub keyframes_written: u64,
    pub fragments_flushed: u64,
    pub bytes_written: u64,
    pub avg_delivered_fps: f64,
    pub avg_encode_latency_ms: f64,
    pub p95_encode_latency_ms: f64,
    pub max_encode_latency_ms: f64,
    pub clean_shutdown: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoTrackMetadata {
    pub file: String,
    pub codec: String,
    pub chroma: String,
    pub width: u32,
    pub height: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps_cap: Option<f64>,
    pub vfr: bool,
    pub color_space: String,
    pub dropped_frames: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoder_telemetry: Option<VideoEncoderTelemetry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentMetadata {
    pub encoder_used: String,
    pub gpu_name: String,
    pub os_build: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebcamTrackMetadata {
    pub file: String,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub start_us: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordingManifest {
    pub schema_version: u16,
    pub qpc_freq: u64,
    pub t0_qpc: u64,
    #[serde(default)]
    pub segments: Vec<RecordingSegment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<CaptureTargetManifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<VideoTrackMetadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webcam: Option<WebcamTrackMetadata>,
    #[serde(default)]
    pub audio_tracks: Vec<AudioTrackMetadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<EnvironmentMetadata>,
}

impl RecordingManifest {
    pub fn new(qpc_freq: u64, t0_qpc: u64) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            qpc_freq,
            t0_qpc,
            segments: Vec::new(),
            target: None,
            video: None,
            webcam: None,
            audio_tracks: Vec::new(),
            environment: None,
        }
    }

    pub fn upsert_audio_track(&mut self, track: AudioTrackMetadata) {
        if let Some(existing) = self.audio_tracks.iter_mut().find(|t| t.kind == track.kind) {
            *existing = track;
        } else {
            self.audio_tracks.push(track);
        }
    }

    pub fn write_to_file(&self, path: &Path) -> io::Result<()> {
        write_json_atomic(self, path)
    }

    pub fn read_from_file(path: &Path) -> io::Result<Self> {
        let json = std::fs::read_to_string(path)?;
        serde_json::from_str(&json).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_manifest_round_trip_and_architecture_field_names() {
        let mut manifest = RecordingManifest::new(10_000_000, 123_456_789);
        manifest.segments.push(RecordingSegment {
            start_us: 0,
            end_us: 600_000_000,
        });
        manifest.upsert_audio_track(AudioTrackMetadata {
            kind: AudioTrackKind::System,
            file: AudioTrackKind::System.default_filename().to_string(),
            sample_rate: 48_000,
            channels: 2,
            start_us: 4_200,
            drift_diagnostics: Some(AudioDriftDiagnostics {
                device_name: "Speakers".to_string(),
                device_sample_rate: 48_000,
                device_channels: 2,
                estimated_drift_ppm: 12.5,
                max_abs_offset_us: 850,
                silence_frames_inserted: 0,
                dropped_frames: 0,
                discontinuities: 0,
                qpc_fallbacks: 0,
                total_output_frames: 28_800_000,
            }),
        });
        manifest.upsert_audio_track(AudioTrackMetadata {
            kind: AudioTrackKind::Mic,
            file: AudioTrackKind::Mic.default_filename().to_string(),
            sample_rate: 48_000,
            channels: 1,
            start_us: 6_100,
            drift_diagnostics: None,
        });

        let val = serde_json::to_value(&manifest).expect("serialize to value");
        assert_eq!(val["schema_version"], 1);
        assert_eq!(val["qpc_freq"], 10_000_000);
        assert_eq!(val["t0_qpc"], 123_456_789);
        assert_eq!(val["segments"][0]["start_us"], 0);
        assert_eq!(val["segments"][0]["end_us"], 600_000_000);
        assert_eq!(val["audio_tracks"][0]["kind"], "system");
        assert_eq!(val["audio_tracks"][0]["file"], "audio_system.opus");
        assert_eq!(val["audio_tracks"][0]["sample_rate"], 48_000);
        assert_eq!(val["audio_tracks"][0]["channels"], 2);
        assert_eq!(val["audio_tracks"][0]["start_us"], 4_200);
        assert_eq!(val["audio_tracks"][1]["kind"], "mic");
        assert_eq!(val["audio_tracks"][1]["file"], "audio_mic.opus");
        assert!(val["audio_tracks"][1].get("drift_diagnostics").is_none());

        let tmp = std::env::temp_dir().join(format!(
            "recorder_manifest_test_{}.json",
            std::process::id()
        ));
        manifest.write_to_file(&tmp).expect("write manifest");
        let loaded = RecordingManifest::read_from_file(&tmp).expect("read manifest");
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(loaded, manifest);
    }

    #[test]
    fn upsert_audio_track_replaces_existing_kind() {
        let mut manifest = RecordingManifest::new(10_000_000, 1);
        manifest.upsert_audio_track(AudioTrackMetadata {
            kind: AudioTrackKind::System,
            file: "audio_system.opus".to_string(),
            sample_rate: 48_000,
            channels: 2,
            start_us: 100,
            drift_diagnostics: None,
        });
        manifest.upsert_audio_track(AudioTrackMetadata {
            kind: AudioTrackKind::System,
            file: "audio_system.opus".to_string(),
            sample_rate: 48_000,
            channels: 2,
            start_us: 250,
            drift_diagnostics: None,
        });
        assert_eq!(manifest.audio_tracks.len(), 1);
        assert_eq!(manifest.audio_tracks[0].start_us, 250);
    }

    #[test]
    fn video_encoder_telemetry_round_trips_and_overwrites_atomically() {
        let mut manifest = RecordingManifest::new(10_000_000, 42);
        manifest.video = Some(VideoTrackMetadata {
            file: "screen.mp4".to_string(),
            codec: "hevc".to_string(),
            chroma: "4:2:0".to_string(),
            width: 2560,
            height: 1440,
            fps_cap: Some(144.0),
            vfr: true,
            color_space: "bt709_limited".to_string(),
            dropped_frames: 3,
            encoder_telemetry: Some(VideoEncoderTelemetry {
                backend: "hevc_nvenc".to_string(),
                zero_copy_d3d11: true,
                frames_received: 1_200,
                frames_encoded: 1_199,
                capture_dropped_frames: 2,
                encoder_dropped_frames: 1,
                keyframes_written: 24,
                fragments_flushed: 24,
                bytes_written: 48_000_000,
                avg_delivered_fps: 143.6,
                avg_encode_latency_ms: 1.75,
                p95_encode_latency_ms: 2.9,
                max_encode_latency_ms: 4.1,
                clean_shutdown: false,
            }),
        });

        let tmp = std::env::temp_dir().join(format!(
            "recorder_manifest_telemetry_{}.json",
            std::process::id()
        ));

        manifest.write_to_file(&tmp).expect("write checkpoint");

        manifest
            .video
            .as_mut()
            .unwrap()
            .encoder_telemetry
            .as_mut()
            .unwrap()
            .clean_shutdown = true;
        manifest.write_to_file(&tmp).expect("atomic overwrite");

        let loaded = RecordingManifest::read_from_file(&tmp).expect("read manifest");
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(loaded, manifest);
        let telem = loaded
            .video
            .as_ref()
            .unwrap()
            .encoder_telemetry
            .as_ref()
            .unwrap();
        assert!(telem.clean_shutdown);
        assert_eq!(
            telem.capture_dropped_frames + telem.encoder_dropped_frames,
            3
        );
    }

    #[test]
    fn recording_manifest_ignores_unknown_future_fields() {
        let json = r#"{
            "schema_version": 1,
            "qpc_freq": 10000000,
            "t0_qpc": 999,
            "future_section": { "hdr_mode": "pq10" },
            "segments": [{ "start_us": 0, "end_us": 1000, "extra_flag": true }]
        }"#;
        let parsed: RecordingManifest =
            serde_json::from_str(json).expect("forward-compatible recording.json parse");
        assert_eq!(parsed.schema_version, 1);
        assert_eq!(parsed.qpc_freq, 10_000_000);
        assert_eq!(parsed.segments.len(), 1);
    }
}
