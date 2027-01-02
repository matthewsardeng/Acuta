pub mod audio;
pub mod captions;
#[cfg(target_os = "windows")]
pub(crate) mod d3d_interop;
#[cfg(target_os = "windows")]
pub mod decoder;
#[cfg(not(target_os = "windows"))]
#[path = "decoder_unix.rs"]
pub mod decoder;
pub mod gif;
pub mod metrics;
pub mod pipeline;
pub mod presets;
pub mod renderer;
pub mod schedule;

pub use audio::{
    compute_waveform_peaks, decode_audio_file_48k, denoise_mic_rnnoise_48k, detect_silence_ranges,
    mix_audio_tracks, mix_audio_tracks_with_speed, prepare_export_audio,
    prepare_export_audio_with_speed, resample_pcm_drift_compensated, resolve_export_drift_ppm,
    us_to_samples_48k, AudioMixTrackInput, AudioWaveformPeaks, DecodedAudioTrack, MixedAudio,
    SilenceRange, CUT_FADE_SAMPLES, EXPORT_AUDIO_CHANNELS, EXPORT_AUDIO_SAMPLE_RATE,
};
pub use captions::{
    default_models_dir, draft_speech_segments_from_audio, find_caption_model_spec,
    format_captions_srt, format_captions_vtt, list_caption_models, parse_srt_or_vtt,
    parse_whisper_json, resolve_whisper_cli_bin, transcribe_audio_offline, write_pcm16_16khz_wav,
    CaptionModelInfo, CaptionModelSpec, CaptionModelsResponse, OfflineTranscriptionResult,
    CAPTION_MODEL_CATALOG,
};

pub use decoder::{DecodedSourceFrame, FfmpegVideoDecoder, SourceChroma};
pub use gif::{
    parse_gif_frame_delays_cs, run_gif_encoder, GifEncodeConfig, GifEncodeResult, GifFrameSchedule,
};
pub use metrics::{
    bgra_to_rgba_tight, compute_rgba_psnr, compute_temporal_shimmer,
    compute_tracked_region_shimmer, crop_bgra_to_rgba, decoded_source_frame_to_rgba,
    delta_e_2000_lab, delta_e_2000_srgb, generate_4k_zoom_fidelity_bgra,
    generate_golden_parity_bgra, mean_patch_rgb, measure_video_ssim_and_vmaf_against_rgba_ref,
    parse_ffmpeg_ssim_and_vmaf, resolve_ffmpeg_executable, srgb_u8_to_lab_d65, FfmpegQualityScores,
    ImagePsnrStats, ParityPatch, ShimmerStats, TrackedRegionShimmerStats,
};
pub use pipeline::{export_project, ExportError, ExportProgress, ExportRequest, ExportStats};
pub use presets::{
    assess_resolution_presets, clamp_gif_dimensions, estimate_export_size_bytes, ExportPresetId,
    ExportPresetSpec, GifFps, ResolutionPreset, ResolutionZoomAssessment, DEFAULT_GIF_MAX_WIDTH,
    DEFAULT_GIF_QUALITY, STANDARD_RESOLUTION_PRESETS,
};
pub use render::UpscaleMode;
pub use renderer::{NativeExportRenderer, RenderedFrame, RING_DEPTH};
pub use schedule::{
    build_timed_spans, normalize_edits, CfrExportSchedule, HasPtsUs, SourceFrameSelector,
    TimedEditSpan,
};
