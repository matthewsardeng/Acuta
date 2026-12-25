use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;
use std::path::PathBuf;

pub const DEFAULT_GOP_SECONDS: f64 = 0.5;

pub const DEFAULT_STANDARD_CQ: u32 = 20;

pub const DEFAULT_PRISTINE_CQ: u32 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CodecKind {
    Hevc,
    Av1,
    H264,
    Vp9,
}

impl CodecKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hevc => "hevc",
            Self::Av1 => "av1",
            Self::H264 => "h264",
            Self::Vp9 => "vp9",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContainerFormat {
    #[default]
    Mp4,
    Webm,
}

impl ContainerFormat {
    pub fn as_ffmpeg_format(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Webm => "webm",
        }
    }
}

impl fmt::Display for CodecKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChromaFormat {
    Yuv420,
    Yuv444,
}

impl ChromaFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Yuv420 => "4:2:0",
            Self::Yuv444 => "4:4:4",
        }
    }
}

impl fmt::Display for ChromaFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QualityMode {
    #[default]
    Standard,

    Pristine,
}

impl QualityMode {
    pub fn chroma(self) -> ChromaFormat {
        match self {
            Self::Standard => ChromaFormat::Yuv420,
            Self::Pristine => ChromaFormat::Yuv444,
        }
    }

    pub fn default_cq(self) -> u32 {
        match self {
            Self::Standard => DEFAULT_STANDARD_CQ,
            Self::Pristine => DEFAULT_PRISTINE_CQ,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Apple,
    Software,
}

impl GpuVendor {
    pub fn from_pci_vendor_id(vendor_id: u32) -> Option<Self> {
        match vendor_id {
            0x10DE => Some(Self::Nvidia),
            0x1002 | 0x1022 => Some(Self::Amd),
            0x8086 => Some(Self::Intel),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EncoderBackend {
    HevcNvenc,
    HevcAmf,
    HevcQsv,
    HevcVideoToolbox,
    HevcVaapi,
    Av1Nvenc,
    Av1Amf,
    Av1Qsv,
    Av1Vaapi,
    H264Nvenc,
    H264Amf,
    H264Qsv,
    H264VideoToolbox,
    H264Vaapi,
    LibX264,
    LibX265,
    LibVpxVp9,
    LibSvtAv1,
}

impl EncoderBackend {
    pub fn ffmpeg_name(self) -> &'static str {
        match self {
            Self::HevcNvenc => "hevc_nvenc",
            Self::HevcAmf => "hevc_amf",
            Self::HevcQsv => "hevc_qsv",
            Self::HevcVideoToolbox => "hevc_videotoolbox",
            Self::HevcVaapi => "hevc_vaapi",
            Self::Av1Nvenc => "av1_nvenc",
            Self::Av1Amf => "av1_amf",
            Self::Av1Qsv => "av1_qsv",
            Self::Av1Vaapi => "av1_vaapi",
            Self::H264Nvenc => "h264_nvenc",
            Self::H264Amf => "h264_amf",
            Self::H264Qsv => "h264_qsv",
            Self::H264VideoToolbox => "h264_videotoolbox",
            Self::H264Vaapi => "h264_vaapi",
            Self::LibX264 => "libx264",
            Self::LibX265 => "libx265",
            Self::LibVpxVp9 => "libvpx-vp9",
            Self::LibSvtAv1 => "libsvtav1",
        }
    }

    pub fn codec(self) -> CodecKind {
        match self {
            Self::HevcNvenc
            | Self::HevcAmf
            | Self::HevcQsv
            | Self::HevcVideoToolbox
            | Self::HevcVaapi
            | Self::LibX265 => CodecKind::Hevc,
            Self::Av1Nvenc | Self::Av1Amf | Self::Av1Qsv | Self::Av1Vaapi | Self::LibSvtAv1 => {
                CodecKind::Av1
            }
            Self::H264Nvenc
            | Self::H264Amf
            | Self::H264Qsv
            | Self::H264VideoToolbox
            | Self::H264Vaapi
            | Self::LibX264 => CodecKind::H264,
            Self::LibVpxVp9 => CodecKind::Vp9,
        }
    }

    pub fn vendor(self) -> GpuVendor {
        match self {
            Self::HevcNvenc | Self::Av1Nvenc | Self::H264Nvenc => GpuVendor::Nvidia,
            Self::HevcAmf | Self::Av1Amf | Self::H264Amf => GpuVendor::Amd,
            Self::HevcQsv | Self::Av1Qsv | Self::H264Qsv => GpuVendor::Intel,
            Self::HevcVideoToolbox | Self::H264VideoToolbox => GpuVendor::Apple,
            Self::HevcVaapi | Self::Av1Vaapi | Self::H264Vaapi => GpuVendor::Amd,
            Self::LibX264 | Self::LibX265 | Self::LibVpxVp9 | Self::LibSvtAv1 => {
                GpuVendor::Software
            }
        }
    }

    pub fn is_hardware(self) -> bool {
        self.vendor() != GpuVendor::Software
    }

    pub fn supports_d3d11_zero_copy(self, mode: QualityMode) -> bool {
        matches!(mode, QualityMode::Standard)
            && matches!(
                self,
                Self::HevcNvenc
                    | Self::HevcAmf
                    | Self::Av1Nvenc
                    | Self::Av1Amf
                    | Self::H264Nvenc
                    | Self::H264Amf
            )
    }

    pub fn supports_pristine_444(self) -> bool {
        matches!(self, Self::HevcNvenc | Self::LibX264 | Self::LibX265)
    }
}

impl fmt::Display for EncoderBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.ffmpeg_name())
    }
}

pub fn fallback_chain(mode: QualityMode, available_vendors: &[GpuVendor]) -> Vec<EncoderBackend> {
    let has = |v: GpuVendor| available_vendors.contains(&v);
    let mut chain = Vec::new();

    match mode {
        QualityMode::Standard => {
            if has(GpuVendor::Apple) {
                chain.push(EncoderBackend::HevcVideoToolbox);
            }
            if has(GpuVendor::Nvidia) {
                chain.push(EncoderBackend::HevcNvenc);
            }
            if has(GpuVendor::Amd) {
                chain.push(EncoderBackend::HevcAmf);
            }
            if has(GpuVendor::Intel) {
                chain.push(EncoderBackend::HevcQsv);
            }

            if has(GpuVendor::Nvidia) {
                chain.push(EncoderBackend::Av1Nvenc);
            }
            if has(GpuVendor::Amd) {
                chain.push(EncoderBackend::Av1Amf);
            }
            if has(GpuVendor::Intel) {
                chain.push(EncoderBackend::Av1Qsv);
            }

            if has(GpuVendor::Apple) {
                chain.push(EncoderBackend::H264VideoToolbox);
            }
            if has(GpuVendor::Nvidia) {
                chain.push(EncoderBackend::H264Nvenc);
            }
            if has(GpuVendor::Amd) {
                chain.push(EncoderBackend::H264Amf);
            }
            if has(GpuVendor::Intel) {
                chain.push(EncoderBackend::H264Qsv);
            }

            chain.push(EncoderBackend::LibX264);
        }
        QualityMode::Pristine => {
            if has(GpuVendor::Nvidia) {
                chain.push(EncoderBackend::HevcNvenc);
            }
            chain.push(EncoderBackend::LibX265);
        }
    }

    chain
}

pub fn compute_gop_frames(target_fps: f64, gop_seconds: f64) -> u32 {
    let fps = if target_fps.is_finite() && target_fps > 0.0 {
        target_fps
    } else {
        60.0
    };
    let secs = if gop_seconds.is_finite() && gop_seconds > 0.0 {
        gop_seconds
    } else {
        DEFAULT_GOP_SECONDS
    };
    (fps * secs).round().clamp(1.0, 600.0) as u32
}

pub fn compute_gop_us(gop_seconds: f64) -> u64 {
    let secs = if gop_seconds.is_finite() && gop_seconds > 0.0 {
        gop_seconds
    } else {
        DEFAULT_GOP_SECONDS
    };
    (secs * 1_000_000.0).round().max(1.0) as u64
}

pub fn compute_bitrate_ceiling_bps(
    width: u32,
    height: u32,
    target_fps: f64,
    mode: QualityMode,
) -> i64 {
    let fps = if target_fps.is_finite() && target_fps > 0.0 {
        target_fps
    } else {
        60.0
    };
    let bpp = match mode {
        QualityMode::Standard => 0.18,
        QualityMode::Pristine => 0.32,
    };
    let raw = f64::from(width) * f64::from(height) * fps * bpp;
    raw.clamp(8_000_000.0, 300_000_000.0).round() as i64
}

pub fn validate_dimensions(width: u32, height: u32, mode: QualityMode) -> Result<(), EncodeError> {
    if width < 16 || height < 16 {
        return Err(EncodeError::InvalidConfig(format!(
            "encode dimensions {width}x{height} must be at least 16x16"
        )));
    }
    if mode == QualityMode::Standard && (!width.is_multiple_of(2) || !height.is_multiple_of(2)) {
        return Err(EncodeError::InvalidConfig(format!(
            "Standard 4:2:0 encoding requires even dimensions, got {width}x{height}"
        )));
    }
    Ok(())
}

fn default_fragmented() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioMuxConfig {
    pub sample_rate: u32,
    pub channels: u16,
    pub bitrate_bps: u32,
}

impl AudioMuxConfig {
    pub fn for_container(container: ContainerFormat) -> Self {
        let bitrate_bps = match container {
            ContainerFormat::Mp4 => 192_000,
            ContainerFormat::Webm => 128_000,
        };
        Self {
            sample_rate: 48_000,
            channels: 2,
            bitrate_bps,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EncodeConfig {
    pub width: u32,

    pub height: u32,

    pub target_fps: f64,

    pub quality_mode: QualityMode,

    pub cq: Option<u32>,

    pub gop_seconds: f64,

    pub output_path: PathBuf,

    pub adapter_luid: Option<(i32, u32)>,

    pub preferred_backend: Option<EncoderBackend>,

    #[serde(default = "default_fragmented")]
    pub fragmented: bool,

    #[serde(default)]
    pub cfr_fps: Option<u32>,

    #[serde(default)]
    pub container: ContainerFormat,

    #[serde(default)]
    pub offline_quality: bool,

    #[serde(default)]
    pub backend_chain: Option<Vec<EncoderBackend>>,

    #[serde(default)]
    pub audio: Option<AudioMuxConfig>,
}

impl EncodeConfig {
    pub fn standard(width: u32, height: u32, target_fps: f64, output_path: PathBuf) -> Self {
        Self {
            width,
            height,
            target_fps,
            quality_mode: QualityMode::Standard,
            cq: None,
            gop_seconds: DEFAULT_GOP_SECONDS,
            output_path,
            adapter_luid: None,
            preferred_backend: None,
            fragmented: true,
            cfr_fps: None,
            container: ContainerFormat::Mp4,
            offline_quality: false,
            backend_chain: None,
            audio: None,
        }
    }

    pub fn pristine(width: u32, height: u32, target_fps: f64, output_path: PathBuf) -> Self {
        Self {
            width,
            height,
            target_fps,
            quality_mode: QualityMode::Pristine,
            cq: None,
            gop_seconds: DEFAULT_GOP_SECONDS,
            output_path,
            adapter_luid: None,
            preferred_backend: None,
            fragmented: true,
            cfr_fps: None,
            container: ContainerFormat::Mp4,
            offline_quality: false,
            backend_chain: None,
            audio: None,
        }
    }

    pub fn effective_cq(&self) -> u32 {
        self.cq.unwrap_or_else(|| self.quality_mode.default_cq())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncodeStats {
    pub frames_encoded: u64,
    pub keyframes_written: u64,
    pub fragments_flushed: u64,
    pub bytes_written: u64,
    pub backend: EncoderBackend,
    pub codec: CodecKind,
    pub chroma: ChromaFormat,
    pub zero_copy_d3d11: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    FfmpegNotFound(String),
    InvalidConfig(String),
    BackendUnavailable {
        backend: EncoderBackend,
        reason: String,
    },
    NoWorkingEncoder(String),
    D3d11(String),
    Ffmpeg {
        op: &'static str,
        code: i32,
        message: String,
    },
    Io(String),
    Finished,
    ProbeTimeout {
        backend: EncoderBackend,
        timeout_ms: u64,
    },
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FfmpegNotFound(msg) => write!(f, "FFmpeg shared libraries not found: {msg}"),
            Self::InvalidConfig(msg) => write!(f, "invalid encode configuration: {msg}"),
            Self::BackendUnavailable { backend, reason } => {
                write!(f, "encoder backend {backend} unavailable: {reason}")
            }
            Self::NoWorkingEncoder(msg) => write!(f, "no working video encoder available: {msg}"),
            Self::D3d11(msg) => write!(f, "D3D11 video processing error: {msg}"),
            Self::Ffmpeg { op, code, message } => {
                write!(f, "FFmpeg {op} failed (code={code}): {message}")
            }
            Self::Io(msg) => write!(f, "encoder I/O error: {msg}"),
            Self::Finished => write!(f, "encoder session has already been finished"),
            Self::ProbeTimeout {
                backend,
                timeout_ms,
            } => write!(
                f,
                "encoder capability probe for {backend} timed out after {timeout_ms} ms"
            ),
        }
    }
}

impl Error for EncodeError {}

pub trait VideoEncoder {
    type InputFrame: ?Sized;

    fn codec(&self) -> CodecKind;
    fn chroma(&self) -> ChromaFormat;
    fn backend(&self) -> EncoderBackend;

    fn encode_frame(&mut self, frame: &Self::InputFrame, pts_us: u64) -> Result<(), EncodeError>;

    fn flush_fragment(&mut self) -> Result<(), EncodeError>;

    fn finish(&mut self) -> Result<EncodeStats, EncodeError>;

    fn stats(&self) -> EncodeStats;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThroughputAdvisory {
    pub sustainable: bool,
    pub estimated_max_fps: f64,
    pub suggested_fps_cap: Option<u32>,
    pub warning: Option<String>,
}

pub fn evaluate_throughput_budget(
    measured_width: u32,
    measured_height: u32,
    measured_fps: f64,
    requested_width: u32,
    requested_height: u32,
    requested_fps: f64,
) -> ThroughputAdvisory {
    let ref_pixels = f64::from(measured_width.max(1)) * f64::from(measured_height.max(1));
    let req_pixels = f64::from(requested_width.max(1)) * f64::from(requested_height.max(1));
    let estimated_max_fps = (measured_fps * (ref_pixels / req_pixels)).max(0.0);

    let safe_max_fps = estimated_max_fps * 0.85;

    if safe_max_fps >= requested_fps {
        ThroughputAdvisory {
            sustainable: true,
            estimated_max_fps,
            suggested_fps_cap: None,
            warning: None,
        }
    } else {
        let standard_caps = [240u32, 165, 144, 120, 90, 60, 30];
        let suggested = standard_caps
            .into_iter()
            .find(|&cap| f64::from(cap) <= safe_max_fps)
            .unwrap_or_else(|| (safe_max_fps.floor() as u32).max(15));
        ThroughputAdvisory {
            sustainable: false,
            estimated_max_fps,
            suggested_fps_cap: Some(suggested),
            warning: Some(format!(
                "Requested {requested_width}x{requested_height}@{requested_fps:.0} fps exceeds sustainable encoder throughput (~{safe_max_fps:.0} fps); consider capping to {suggested} fps"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_chain_follows_hevc_av1_h264_x264_order() {
        let chain = fallback_chain(
            QualityMode::Standard,
            &[GpuVendor::Nvidia, GpuVendor::Intel],
        );
        assert_eq!(
            chain,
            vec![
                EncoderBackend::HevcNvenc,
                EncoderBackend::HevcQsv,
                EncoderBackend::Av1Nvenc,
                EncoderBackend::Av1Qsv,
                EncoderBackend::H264Nvenc,
                EncoderBackend::H264Qsv,
                EncoderBackend::LibX264,
            ]
        );

        let sw_only = fallback_chain(QualityMode::Standard, &[]);
        assert_eq!(sw_only, vec![EncoderBackend::LibX264]);

        let pristine = fallback_chain(QualityMode::Pristine, &[GpuVendor::Nvidia]);
        assert_eq!(
            pristine,
            vec![EncoderBackend::HevcNvenc, EncoderBackend::LibX265]
        );
    }

    #[test]
    fn gop_and_bitrate_ceiling_scale_properly() {
        assert_eq!(compute_gop_frames(144.0, 0.5), 72);
        assert_eq!(compute_gop_frames(165.0, 0.5), 83);
        assert_eq!(compute_gop_frames(60.0, 0.5), 30);
        assert_eq!(compute_gop_us(0.5), 500_000);

        let b_1080p60 = compute_bitrate_ceiling_bps(1920, 1080, 60.0, QualityMode::Standard);
        let b_1440p144 = compute_bitrate_ceiling_bps(2560, 1440, 144.0, QualityMode::Standard);
        let b_pristine = compute_bitrate_ceiling_bps(2560, 1440, 144.0, QualityMode::Pristine);
        assert!(b_1440p144 > b_1080p60);
        assert!(b_pristine > b_1440p144);
        assert!(b_pristine <= 300_000_000);
    }

    #[test]
    fn validate_dimensions_checks_alignment_and_minimums() {
        assert!(validate_dimensions(1920, 1080, QualityMode::Standard).is_ok());
        assert!(validate_dimensions(1921, 1080, QualityMode::Standard).is_err());
        assert!(validate_dimensions(1921, 1080, QualityMode::Pristine).is_ok());
        assert!(validate_dimensions(8, 8, QualityMode::Standard).is_err());
    }

    #[test]
    fn throughput_advisory_flags_unsustainable_4k240() {
        let ok_1440p144 = evaluate_throughput_budget(2560, 1440, 221.6, 2560, 1440, 144.0);
        assert!(ok_1440p144.sustainable);
        assert!(ok_1440p144.warning.is_none());

        let too_high_4k240 = evaluate_throughput_budget(2560, 1440, 221.6, 3840, 2160, 240.0);
        assert!(!too_high_4k240.sustainable);
        assert_eq!(too_high_4k240.suggested_fps_cap, Some(60));
        assert!(too_high_4k240.warning.is_some());
    }
}
