pub mod audio_encoder;
pub mod audio_recorder;
pub mod encoder;
#[cfg(target_os = "windows")]
pub mod ffmpeg_encoder;
#[cfg(target_os = "windows")]
pub mod ffmpeg_ffi;
pub mod probe;
#[cfg(not(target_os = "windows"))]
pub mod unix_ffmpeg;
#[cfg(target_os = "windows")]
pub mod video_processor;

#[cfg(target_os = "windows")]
pub use audio_encoder::FfmpegOpusEncoder;
pub use audio_encoder::{
    AudioEncodeConfig, AudioEncodeStats, AudioEncoder, DEFAULT_MONO_OPUS_BITRATE_BPS,
    DEFAULT_STEREO_OPUS_BITRATE_BPS, OPUS_SAMPLE_RATE,
};
pub use audio_recorder::{spawn_track_worker, AudioTrackHandle, DualAudioConfig};
#[cfg(target_os = "windows")]
pub use audio_recorder::{DualAudioRecorder, DualAudioStartOutcome};
pub use encoder::{
    compute_bitrate_ceiling_bps, compute_gop_frames, compute_gop_us, evaluate_throughput_budget,
    fallback_chain, validate_dimensions, AudioMuxConfig, ChromaFormat, CodecKind, ContainerFormat,
    EncodeConfig, EncodeError, EncodeStats, EncoderBackend, GpuVendor, QualityMode,
    ThroughputAdvisory, VideoEncoder, DEFAULT_GOP_SECONDS, DEFAULT_PRISTINE_CQ,
    DEFAULT_STANDARD_CQ,
};
pub use probe::{
    compute_hardware_fingerprint, default_profile_cache_path, EncoderBenchmarkResult,
    EncoderCapabilityProfile, ProbeOptions, DEFAULT_PROBE_FRAMES, DEFAULT_PROBE_HEIGHT,
    DEFAULT_PROBE_TIMEOUT_MS, DEFAULT_PROBE_WIDTH, PROFILE_SCHEMA_VERSION,
};
#[cfg(not(target_os = "windows"))]
pub use unix_ffmpeg::FfmpegOpusEncoder;
#[cfg(not(target_os = "windows"))]
pub use unix_ffmpeg::{DualAudioRecorder, DualAudioStartOutcome};

#[cfg(target_os = "windows")]
pub use ffmpeg_encoder::FfmpegVideoEncoder;
#[cfg(target_os = "windows")]
pub use ffmpeg_ffi::{discover_ffmpeg_bin_dir, FfmpegLib};
#[cfg(target_os = "windows")]
pub use probe::{current_hardware_fingerprint, probe_or_load_profile, HardwareEnvironment};
#[cfg(not(target_os = "windows"))]
pub use unix_ffmpeg::{
    discover_ffmpeg_bin_dir, enumerate_hardware_adapters, probe_or_load_profile,
    resolve_ffmpeg_executable, resolve_ffprobe_executable, FfmpegVideoEncoder, HardwareAdapterInfo,
};
#[cfg(target_os = "windows")]
pub use video_processor::{
    bgra_row_to_yuv444_bt709_limited, create_video_d3d11_device, enumerate_hardware_adapters,
    find_dxgi_adapter, D3d11VideoProcessor, HardwareAdapterInfo,
};
