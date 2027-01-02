use crate::schedule::TimedEditSpan;
use nnnoiseless::DenoiseState;
use serde::{Deserialize, Serialize};
use telemetry_format::{AudioTrackKind, AudioTrackMetadata, EditRange};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioWaveformPeaks {
    pub kind: AudioTrackKind,
    pub start_us: u64,
    pub duration_us: u64,
    pub bucket_count: usize,
    pub peaks: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SilenceRange {
    pub start_us: u64,
    pub end_us: u64,
}

pub fn compute_waveform_peaks(
    samples_48k: &[f32],
    channels: u16,
    kind: AudioTrackKind,
    start_us: u64,
    bucket_count: usize,
) -> AudioWaveformPeaks {
    let ch = usize::from(channels);
    let safe_buckets = bucket_count.clamp(16, 2048);
    if ch == 0 || samples_48k.len() < ch {
        return AudioWaveformPeaks {
            kind,
            start_us,
            duration_us: 0,
            bucket_count: safe_buckets,
            peaks: vec![0.0; safe_buckets],
        };
    }
    let total_frames = samples_48k.len() / ch;
    let duration_us =
        ((total_frames as u128 * 1_000_000) / u128::from(EXPORT_AUDIO_SAMPLE_RATE)) as u64;
    let mut peaks = vec![0.0f32; safe_buckets];

    for (b, slot) in peaks.iter_mut().enumerate() {
        let f_start = ((b as u128 * total_frames as u128) / safe_buckets as u128) as usize;
        let f_end = (((b + 1) as u128 * total_frames as u128) / safe_buckets as u128) as usize;
        let end = f_end.max(f_start + 1).min(total_frames);
        let mut peak = 0.0f32;
        for f in f_start..end {
            let base = f * ch;
            for c in 0..ch {
                let v = samples_48k[base + c].abs();
                if v > peak {
                    peak = v;
                }
            }
        }
        *slot = peak.clamp(0.0, 1.0);
    }

    AudioWaveformPeaks {
        kind,
        start_us,
        duration_us,
        bucket_count: safe_buckets,
        peaks,
    }
}

pub fn detect_silence_ranges(
    samples_48k: &[f32],
    channels: u16,
    start_us: u64,
    threshold_db: f32,
    min_silence_ms: u64,
    padding_ms: u64,
) -> Vec<SilenceRange> {
    const WINDOW_FRAMES: usize = 480; // 10 ms at 48 kHz
    let ch = usize::from(channels);
    if ch == 0 || samples_48k.len() < ch {
        return Vec::new();
    }
    let total_frames = samples_48k.len() / ch;
    if total_frames == 0 {
        return Vec::new();
    }
    let min_us = min_silence_ms.saturating_mul(1_000);
    let pad_us = padding_ms.saturating_mul(1_000);
    let mut out = Vec::new();
    let mut run_start_frame: Option<usize> = None;

    let frames_to_us = |frames: usize| -> u64 {
        start_us.saturating_add(
            ((frames as u128 * 1_000_000) / u128::from(EXPORT_AUDIO_SAMPLE_RATE)) as u64,
        )
    };

    let mut frame_idx = 0usize;
    while frame_idx < total_frames {
        let win_end = (frame_idx + WINDOW_FRAMES).min(total_frames);
        let win_frames = win_end - frame_idx;
        let mut sum_sq = 0.0f64;
        for f in frame_idx..win_end {
            let base = f * ch;
            for c in 0..ch {
                let s = f64::from(samples_48k[base + c]);
                sum_sq += s * s;
            }
        }
        let rms = (sum_sq / (win_frames * ch) as f64).sqrt() as f32;
        let db = 20.0 * rms.max(1e-9).log10();
        let is_silent = db < threshold_db;

        match (is_silent, run_start_frame) {
            (true, None) => run_start_frame = Some(frame_idx),
            (false, Some(start_f)) => {
                let raw_start = frames_to_us(start_f);
                let raw_end = frames_to_us(frame_idx);
                if raw_end.saturating_sub(raw_start) >= min_us {
                    let s = raw_start.saturating_add(pad_us);
                    let e = raw_end.saturating_sub(pad_us);
                    if e > s {
                        out.push(SilenceRange {
                            start_us: s,
                            end_us: e,
                        });
                    }
                }
                run_start_frame = None;
            }
            _ => {}
        }
        frame_idx = win_end;
    }

    if let Some(start_f) = run_start_frame {
        let raw_start = frames_to_us(start_f);
        let raw_end = frames_to_us(total_frames);
        if raw_end.saturating_sub(raw_start) >= min_us {
            let s = raw_start.saturating_add(pad_us);
            let e = raw_end.saturating_sub(pad_us);
            if e > s {
                out.push(SilenceRange {
                    start_us: s,
                    end_us: e,
                });
            }
        }
    }

    out
}

#[inline]
fn sample_cubic_catmull_rom(
    samples: &[f32],
    ch: usize,
    track_frames: usize,
    pos: f64,
) -> (f32, f32) {
    if track_frames == 0 {
        return (0.0, 0.0);
    }
    let last_idx = (track_frames - 1) as isize;
    let base = pos.floor() as isize;
    let t = (pos - base as f64) as f32;
    let i0 = (base - 1).clamp(0, last_idx) as usize;
    let i1 = base.clamp(0, last_idx) as usize;
    let i2 = (base + 1).clamp(0, last_idx) as usize;
    let i3 = (base + 2).clamp(0, last_idx) as usize;
    let t2 = t * t;
    let t3 = t2 * t;
    let interp = |c: usize| -> f32 {
        let p0 = samples[i0 * ch + c];
        let p1 = samples[i1 * ch + c];
        let p2 = samples[i2 * ch + c];
        let p3 = samples[i3 * ch + c];
        0.5 * ((2.0 * p1)
            + (-p0 + p2) * t
            + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
            + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
    };
    if ch == 1 {
        let v = interp(0);
        (v, v)
    } else {
        (interp(0), interp(1))
    }
}

pub const EXPORT_AUDIO_SAMPLE_RATE: u32 = 48_000;

pub const EXPORT_AUDIO_CHANNELS: u16 = 2;

pub const CUT_FADE_SAMPLES: usize = 240;

const RNNOISE_SCALE: f32 = 32_768.0;

#[derive(Debug, Clone)]
pub struct DecodedAudioTrack {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

impl DecodedAudioTrack {
    pub fn frame_count(&self) -> usize {
        self.samples
            .len()
            .checked_div(usize::from(self.channels))
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone)]
pub struct AudioMixTrackInput {
    pub kind: AudioTrackKind,

    pub start_us: u64,
    pub channels: u16,

    pub samples_48k: Vec<f32>,

    pub volume: f32,
    pub muted: bool,

    pub drift_ppm: f64,
}

#[derive(Debug, Clone)]
pub struct MixedAudio {
    pub sample_rate: u32,
    pub channels: u16,

    pub samples: Vec<f32>,
    pub active_tracks: usize,
    pub rnnoise_applied: bool,
}

impl MixedAudio {
    pub fn frame_count(&self) -> usize {
        self.samples
            .len()
            .checked_div(usize::from(self.channels))
            .unwrap_or(0)
    }
}

#[inline]
pub fn us_to_samples_48k(us: u64) -> usize {
    ((u128::from(us) * u128::from(EXPORT_AUDIO_SAMPLE_RATE) + 500_000) / 1_000_000) as usize
}

pub fn resolve_export_drift_ppm(meta: &AudioTrackMetadata) -> f64 {
    let Some(ref diag) = meta.drift_diagnostics else {
        return 0.0;
    };
    if diag.total_output_frames > 0 {
        return 0.0;
    }
    if diag.estimated_drift_ppm.is_finite() && diag.estimated_drift_ppm.abs() > 0.5 {
        diag.estimated_drift_ppm.clamp(-5_000.0, 5_000.0)
    } else {
        0.0
    }
}

pub fn resample_pcm_drift_compensated(
    samples: &[f32],
    channels: u16,
    in_rate: u32,
    out_rate: u32,
    drift_ppm: f64,
) -> Vec<f32> {
    let ch = usize::from(channels);
    if samples.is_empty() || ch == 0 || in_rate == 0 || out_rate == 0 {
        return Vec::new();
    }
    let in_frames = samples.len() / ch;
    if in_frames == 0 {
        return Vec::new();
    }
    let safe_drift = if drift_ppm.is_finite() {
        drift_ppm.clamp(-5_000.0, 5_000.0)
    } else {
        0.0
    };
    if in_rate == out_rate && safe_drift.abs() < 0.1 {
        return samples[..in_frames * ch].to_vec();
    }

    let step = (f64::from(in_rate) / f64::from(out_rate)) * (1.0 + safe_drift / 1_000_000.0);
    if !step.is_finite() || step <= 0.0 {
        return samples[..in_frames * ch].to_vec();
    }
    let out_frames = ((in_frames as f64) / step).round().max(1.0) as usize;
    let mut out = vec![0.0f32; out_frames * ch];
    let last_idx = (in_frames - 1) as isize;

    for o in 0..out_frames {
        let src_pos = (o as f64) * step;
        let base = src_pos.floor() as isize;
        let t = (src_pos - base as f64) as f32;
        let i0 = (base - 1).clamp(0, last_idx) as usize;
        let i1 = base.clamp(0, last_idx) as usize;
        let i2 = (base + 1).clamp(0, last_idx) as usize;
        let i3 = (base + 2).clamp(0, last_idx) as usize;

        let t2 = t * t;
        let t3 = t2 * t;
        for c in 0..ch {
            let p0 = samples[i0 * ch + c];
            let p1 = samples[i1 * ch + c];
            let p2 = samples[i2 * ch + c];
            let p3 = samples[i3 * ch + c];
            out[o * ch + c] = 0.5
                * ((2.0 * p1)
                    + (-p0 + p2) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                    + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3);
        }
    }
    out
}

pub fn denoise_mic_rnnoise_48k(samples: &[f32], channels: u16) -> Vec<f32> {
    let ch = usize::from(channels);
    if samples.is_empty() || ch == 0 {
        return Vec::new();
    }
    let frames = samples.len() / ch;
    if frames == 0 {
        return Vec::new();
    }

    let mut out = vec![0.0f32; frames * ch];
    let inv_scale = 1.0 / RNNOISE_SCALE;
    let total_chunks = frames.div_ceil(DenoiseState::FRAME_SIZE);

    for c in 0..ch {
        let mut state = DenoiseState::new();
        let mut in_buf = [0.0f32; DenoiseState::FRAME_SIZE];
        let mut out_buf = [0.0f32; DenoiseState::FRAME_SIZE];
        let mut written_frames = 0usize;

        for chunk_idx in 0..=total_chunks {
            if chunk_idx < total_chunks {
                let start = chunk_idx * DenoiseState::FRAME_SIZE;
                for (i, slot) in in_buf.iter_mut().enumerate() {
                    let src_frame = start + i;
                    *slot = if src_frame < frames {
                        (samples[src_frame * ch + c] * RNNOISE_SCALE).clamp(-32_768.0, 32_767.0)
                    } else {
                        0.0
                    };
                }
            } else {
                in_buf.fill(0.0);
            }

            let _vad = state.process_frame(&mut out_buf, &in_buf);

            if chunk_idx == 0 {
                continue;
            }
            let remaining = frames.saturating_sub(written_frames);
            let to_copy = remaining.min(DenoiseState::FRAME_SIZE);
            for (i, &val) in out_buf.iter().take(to_copy).enumerate() {
                out[(written_frames + i) * ch + c] = (val * inv_scale).clamp(-1.0, 1.0);
            }
            written_frames += to_copy;
        }
    }

    out
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    const KNEE: f32 = 0.95;
    const HEADROOM: f32 = 0.05;
    let abs = x.abs();
    if abs <= KNEE {
        x
    } else {
        x.signum() * (KNEE + HEADROOM * ((abs - KNEE) / HEADROOM).tanh())
    }
}

pub fn mix_audio_tracks(
    tracks: &[AudioMixTrackInput],
    edits: &[EditRange],
    total_output_frames: usize,
    denoise_mic_rnnoise: bool,
) -> MixedAudio {
    let spans: Vec<TimedEditSpan> = edits.iter().copied().map(TimedEditSpan::unity).collect();
    mix_audio_tracks_with_speed(tracks, &spans, total_output_frames, denoise_mic_rnnoise)
}

pub fn mix_audio_tracks_with_speed(
    tracks: &[AudioMixTrackInput],
    spans: &[TimedEditSpan],
    total_output_frames: usize,
    denoise_mic_rnnoise: bool,
) -> MixedAudio {
    let mut prepared: Vec<(AudioTrackKind, u64, u16, f32, Vec<f32>)> = Vec::new();
    let mut rnnoise_applied = false;

    for track in tracks {
        if track.muted || !track.volume.is_finite() || track.volume <= 0.0 {
            continue;
        }
        let ch = track.channels;
        if ch == 0 || track.samples_48k.len() < usize::from(ch) {
            continue;
        }

        let resampled = if track.drift_ppm.abs() >= 0.1 {
            resample_pcm_drift_compensated(
                &track.samples_48k,
                ch,
                EXPORT_AUDIO_SAMPLE_RATE,
                EXPORT_AUDIO_SAMPLE_RATE,
                track.drift_ppm,
            )
        } else {
            track.samples_48k.clone()
        };

        let processed = if track.kind == AudioTrackKind::Mic && denoise_mic_rnnoise {
            rnnoise_applied = true;
            denoise_mic_rnnoise_48k(&resampled, ch)
        } else {
            resampled
        };

        prepared.push((track.kind, track.start_us, ch, track.volume, processed));
    }

    let active_tracks = prepared.len();
    let mut out = vec![0.0f32; total_output_frames * usize::from(EXPORT_AUDIO_CHANNELS)];
    if active_tracks == 0 || total_output_frames == 0 || spans.is_empty() {
        return MixedAudio {
            sample_rate: EXPORT_AUDIO_SAMPLE_RATE,
            channels: EXPORT_AUDIO_CHANNELS,
            samples: out,
            active_tracks,
            rnnoise_applied,
        };
    }

    let max_audio_end_us: u64 = prepared
        .iter()
        .map(|(_, start_us, ch, _, samples)| {
            let frames = samples.len() / usize::from(*ch);
            let dur_us =
                ((frames as u128 * 1_000_000) / u128::from(EXPORT_AUDIO_SAMPLE_RATE)) as u64;
            start_us.saturating_add(dur_us)
        })
        .max()
        .unwrap_or(0);

    let mut cum_out_us = 0u64;
    for (span_idx, span) in spans.iter().enumerate() {
        let out_len_us = span.out_duration_us;
        if out_len_us == 0 || span.src_out_us <= span.src_in_us {
            continue;
        }
        let start_out = us_to_samples_48k(cum_out_us).min(total_output_frames);
        let end_out =
            us_to_samples_48k(cum_out_us.saturating_add(out_len_us)).min(total_output_frames);
        cum_out_us = cum_out_us.saturating_add(out_len_us);

        let span_frames = end_out.saturating_sub(start_out);
        if span_frames == 0 {
            continue;
        }

        let needs_fade_in = if span_idx == 0 {
            span.src_in_us > 0
        } else {
            spans[span_idx - 1].src_out_us != span.src_in_us
        };
        let needs_fade_out = if span_idx + 1 == spans.len() {
            max_audio_end_us > span.src_out_us.saturating_add(5_000)
        } else {
            span.src_out_us != spans[span_idx + 1].src_in_us
        };

        let max_fade = span_frames / 4;
        let fade_in_len = if needs_fade_in {
            CUT_FADE_SAMPLES.min(max_fade)
        } else {
            0
        };
        let fade_out_len = if needs_fade_out {
            CUT_FADE_SAMPLES.min(max_fade)
        } else {
            0
        };

        let span_src_start_frames = us_to_samples_48k(span.src_in_us);
        let is_unity_rate = (span.rate - 1.0).abs() < 1e-4;

        for local_f in 0..span_frames {
            let mut env = 1.0f32;
            if fade_in_len > 0 && local_f < fade_in_len {
                let phase = (local_f as f32 + 0.5) / (fade_in_len as f32);
                env *= 0.5 * (1.0 - (std::f32::consts::PI * phase).cos());
            }
            if fade_out_len > 0 && local_f + fade_out_len >= span_frames {
                let tail_pos = local_f - (span_frames - fade_out_len);
                let phase = (tail_pos as f32 + 0.5) / (fade_out_len as f32);
                env *= 0.5 * (1.0 + (std::f32::consts::PI * phase).cos());
            }

            let src_pos_f64 = if is_unity_rate {
                (span_src_start_frames + local_f) as f64
            } else {
                span_src_start_frames as f64 + (local_f as f64) * span.rate
            };
            let src_frame_int = span_src_start_frames + local_f;
            let mut sum_l = 0.0f32;
            let mut sum_r = 0.0f32;

            for (_, start_us, ch, volume, samples) in &prepared {
                let track_start_frame = us_to_samples_48k(*start_us);
                let ch_usize = usize::from(*ch);
                let track_frames = samples.len() / ch_usize;
                let gain = *volume * env;
                if is_unity_rate {
                    if src_frame_int < track_start_frame {
                        continue;
                    }
                    let idx = src_frame_int - track_start_frame;
                    if idx >= track_frames {
                        continue;
                    }
                    if ch_usize == 1 {
                        let s = samples[idx] * gain;
                        sum_l += s;
                        sum_r += s;
                    } else {
                        sum_l += samples[idx * ch_usize] * gain;
                        sum_r += samples[idx * ch_usize + 1] * gain;
                    }
                } else {
                    let rel_pos = src_pos_f64 - track_start_frame as f64;
                    if rel_pos < 0.0 || rel_pos >= track_frames as f64 {
                        continue;
                    }
                    let (sl, sr) =
                        sample_cubic_catmull_rom(samples, ch_usize, track_frames, rel_pos);
                    sum_l += sl * gain;
                    sum_r += sr * gain;
                }
            }

            let out_idx = (start_out + local_f) * 2;
            out[out_idx] = soft_limit(sum_l);
            out[out_idx + 1] = soft_limit(sum_r);
        }
    }

    MixedAudio {
        sample_rate: EXPORT_AUDIO_SAMPLE_RATE,
        channels: EXPORT_AUDIO_CHANNELS,
        samples: out,
        active_tracks,
        rnnoise_applied,
    }
}

#[cfg(target_os = "windows")]
mod windows_decode {
    use super::*;
    use encode::ffmpeg_ffi::{
        offsets, read_field, AVChannelLayout, AVCodec, AVCodecContext, AVCodecParameters,
        AVFormatContext, AVFrame, AVPacket, AVStream, FfmpegLib, SwrContext, AVERROR_EAGAIN,
        AVERROR_EOF, AVMEDIA_TYPE_AUDIO, AV_SAMPLE_FMT_FLT,
    };
    use encode::EncodeError;
    use std::ffi::{c_int, c_uint, c_void, CString};
    use std::path::Path;
    use std::ptr;
    use telemetry_format::{AudioProjectSettings, RecordingManifest};

    struct AudioDecodeHandles {
        ff: &'static FfmpegLib,
        fmt_ctx: *mut AVFormatContext,
        codec_ctx: *mut AVCodecContext,
        swr: *mut SwrContext,
        frame: *mut AVFrame,
        pkt: *mut AVPacket,
        out_ch_layout: AVChannelLayout,
        in_ch_layout: AVChannelLayout,
    }

    impl Drop for AudioDecodeHandles {
        fn drop(&mut self) {
            let ff = self.ff;
            unsafe {
                if !self.pkt.is_null() {
                    (ff.av_packet_free)(&mut self.pkt);
                }
                if !self.frame.is_null() {
                    (ff.av_frame_free)(&mut self.frame);
                }
                if !self.swr.is_null() {
                    (ff.swr_free)(&mut self.swr);
                }
                if !self.codec_ctx.is_null() {
                    (ff.avcodec_free_context)(&mut self.codec_ctx);
                }
                if !self.fmt_ctx.is_null() {
                    (ff.avformat_close_input)(&mut self.fmt_ctx);
                }
                (ff.av_channel_layout_uninit)(&mut self.out_ch_layout);
                (ff.av_channel_layout_uninit)(&mut self.in_ch_layout);
            }
        }
    }

    pub fn decode_audio_file_48k(path: &Path) -> Result<DecodedAudioTrack, EncodeError> {
        let ff = FfmpegLib::load()?;
        let path_str = path
            .to_str()
            .ok_or_else(|| EncodeError::InvalidConfig("non-UTF8 audio path".into()))?;
        let c_path =
            CString::new(path_str).map_err(|e| EncodeError::InvalidConfig(e.to_string()))?;

        let mut h = AudioDecodeHandles {
            ff,
            fmt_ctx: ptr::null_mut(),
            codec_ctx: ptr::null_mut(),
            swr: ptr::null_mut(),
            frame: ptr::null_mut(),
            pkt: ptr::null_mut(),
            out_ch_layout: AVChannelLayout::default(),
            in_ch_layout: AVChannelLayout::default(),
        };

        unsafe {
            let ret = (ff.avformat_open_input)(
                &mut h.fmt_ctx,
                c_path.as_ptr(),
                ptr::null(),
                ptr::null_mut(),
            );
            ff.check("avformat_open_input(audio)", ret)?;
            ff.check(
                "avformat_find_stream_info(audio)",
                (ff.avformat_find_stream_info)(h.fmt_ctx, ptr::null_mut()),
            )?;

            let mut decoder: *const AVCodec = ptr::null();
            let stream_idx =
                (ff.av_find_best_stream)(h.fmt_ctx, AVMEDIA_TYPE_AUDIO, -1, -1, &mut decoder, 0);
            if stream_idx < 0 || decoder.is_null() {
                return Err(EncodeError::Ffmpeg {
                    op: "av_find_best_stream(audio)",
                    code: stream_idx,
                    message: ff.err_string(stream_idx),
                });
            }

            let fmt_ptr = h.fmt_ctx.cast::<c_void>();
            let nb_streams: c_uint = read_field(fmt_ptr, offsets::AVFORMATCTX_NB_STREAMS);
            let streams: *mut *mut AVStream = read_field(fmt_ptr, offsets::AVFORMATCTX_STREAMS);
            if streams.is_null() || (stream_idx as u32) >= nb_streams {
                return Err(EncodeError::Ffmpeg {
                    op: "avformat_streams(audio)",
                    code: -22,
                    message: "audio stream index out of bounds".into(),
                });
            }
            let stream: *mut AVStream = *streams.add(stream_idx as usize);
            let codecpar: *const AVCodecParameters =
                read_field(stream.cast::<c_void>(), offsets::AVSTREAM_CODECPAR);

            h.codec_ctx = (ff.avcodec_alloc_context3)(decoder);
            if h.codec_ctx.is_null() {
                return Err(EncodeError::Ffmpeg {
                    op: "avcodec_alloc_context3(audio_dec)",
                    code: -12,
                    message: "failed to allocate audio decoder context".into(),
                });
            }
            ff.check(
                "avcodec_parameters_to_context(audio_dec)",
                (ff.avcodec_parameters_to_context)(h.codec_ctx, codecpar),
            )?;
            ff.check(
                "avcodec_open2(audio_dec)",
                (ff.avcodec_open2)(h.codec_ctx, decoder, ptr::null_mut()),
            )?;

            let ctx_ptr = h.codec_ctx.cast::<c_void>();
            let in_rate: c_int = read_field(ctx_ptr, offsets::AVCODECCTX_SAMPLE_RATE);
            let in_fmt: c_int = read_field(ctx_ptr, offsets::AVCODECCTX_SAMPLE_FMT);
            let ctx_ch_ptr = ctx_ptr
                .cast::<u8>()
                .add(offsets::AVCODECCTX_CH_LAYOUT)
                .cast::<AVChannelLayout>();
            ff.check(
                "av_channel_layout_copy(audio_dec_in)",
                (ff.av_channel_layout_copy)(&mut h.in_ch_layout, ctx_ch_ptr),
            )?;
            let in_channels = h.in_ch_layout.nb_channels.max(1);
            let out_channels: u16 = if in_channels <= 1 { 1 } else { 2 };
            (ff.av_channel_layout_default)(&mut h.out_ch_layout, c_int::from(out_channels));

            ff.check(
                "swr_alloc_set_opts2(audio_dec)",
                (ff.swr_alloc_set_opts2)(
                    &mut h.swr,
                    &h.out_ch_layout,
                    AV_SAMPLE_FMT_FLT,
                    EXPORT_AUDIO_SAMPLE_RATE as c_int,
                    &h.in_ch_layout,
                    in_fmt,
                    in_rate.max(8_000),
                    0,
                    ptr::null_mut(),
                ),
            )?;
            ff.check("swr_init(audio_dec)", (ff.swr_init)(h.swr))?;

            h.frame = (ff.av_frame_alloc)();
            h.pkt = (ff.av_packet_alloc)();
            if h.frame.is_null() || h.pkt.is_null() {
                return Err(EncodeError::Ffmpeg {
                    op: "av_frame_alloc/av_packet_alloc(audio_dec)",
                    code: -12,
                    message: "failed to allocate audio decode frame/packet".into(),
                });
            }

            let mut pcm_out: Vec<f32> = Vec::new();
            let mut scratch: Vec<f32> = Vec::new();
            let out_ch_usize = usize::from(out_channels);

            let mut drain_decoded_frames =
                |handles: &mut AudioDecodeHandles| -> Result<(), EncodeError> {
                    loop {
                        let r = (ff.avcodec_receive_frame)(handles.codec_ctx, handles.frame);
                        if r == AVERROR_EAGAIN || r == AVERROR_EOF {
                            break;
                        }
                        ff.check("avcodec_receive_frame(audio)", r)?;

                        let fptr = handles.frame.cast::<c_void>();
                        let nb_samples: c_int = read_field(fptr, offsets::AVFRAME_NB_SAMPLES);
                        if nb_samples > 0 {
                            let out_cap = ((ff.swr_get_out_samples)(handles.swr, nb_samples)
                                .max(nb_samples)
                                as usize)
                                + 64;
                            scratch.resize(out_cap * out_ch_usize, 0.0);
                            let out_ptr = scratch.as_mut_ptr().cast::<u8>();
                            let data: [*const u8; 8] = read_field(fptr, offsets::AVFRAME_DATA);
                            let converted = (ff.swr_convert)(
                                handles.swr,
                                &out_ptr as *const *mut u8,
                                out_cap as c_int,
                                data.as_ptr(),
                                nb_samples,
                            );
                            ff.check("swr_convert(audio_dec)", converted)?;
                            let n = converted as usize;
                            pcm_out.extend_from_slice(&scratch[..n * out_ch_usize]);
                        }
                        (ff.av_frame_unref)(handles.frame);
                    }
                    Ok(())
                };

            loop {
                let read_ret = (ff.av_read_frame)(h.fmt_ctx, h.pkt);
                if read_ret == AVERROR_EOF {
                    let sret = (ff.avcodec_send_packet)(h.codec_ctx, ptr::null());
                    if sret != AVERROR_EOF {
                        ff.check("avcodec_send_packet(audio_flush)", sret)?;
                    }
                    drain_decoded_frames(&mut h)?;
                    break;
                }
                ff.check("av_read_frame(audio)", read_ret)?;

                let pkt_stream: c_int =
                    read_field(h.pkt.cast::<c_void>(), offsets::AVPACKET_STREAM_INDEX);
                if pkt_stream != stream_idx {
                    (ff.av_packet_unref)(h.pkt);
                    continue;
                }
                let sret = (ff.avcodec_send_packet)(h.codec_ctx, h.pkt);
                (ff.av_packet_unref)(h.pkt);
                if sret != AVERROR_EAGAIN {
                    ff.check("avcodec_send_packet(audio)", sret)?;
                }
                drain_decoded_frames(&mut h)?;
            }

            let flush_cap = ((ff.swr_get_out_samples)(h.swr, 0).max(64) as usize) + 64;
            scratch.resize(flush_cap * out_ch_usize, 0.0);
            let out_ptr = scratch.as_mut_ptr().cast::<u8>();
            let flushed = (ff.swr_convert)(
                h.swr,
                &out_ptr as *const *mut u8,
                flush_cap as c_int,
                ptr::null(),
                0,
            );
            if flushed > 0 {
                let n = flushed as usize;
                pcm_out.extend_from_slice(&scratch[..n * out_ch_usize]);
            }

            Ok(DecodedAudioTrack {
                sample_rate: EXPORT_AUDIO_SAMPLE_RATE,
                channels: out_channels,
                samples: pcm_out,
            })
        }
    }

    pub fn prepare_export_audio(
        recording_dir: &Path,
        manifest: &RecordingManifest,
        audio_settings: &AudioProjectSettings,
        edits: &[EditRange],
        total_output_frames: usize,
    ) -> Result<Option<MixedAudio>, EncodeError> {
        let spans: Vec<TimedEditSpan> = edits.iter().copied().map(TimedEditSpan::unity).collect();
        prepare_export_audio_with_speed(
            recording_dir,
            manifest,
            audio_settings,
            &spans,
            total_output_frames,
        )
    }

    pub fn prepare_export_audio_with_speed(
        recording_dir: &Path,
        manifest: &RecordingManifest,
        audio_settings: &AudioProjectSettings,
        spans: &[TimedEditSpan],
        total_output_frames: usize,
    ) -> Result<Option<MixedAudio>, EncodeError> {
        if manifest.audio_tracks.is_empty() || total_output_frames == 0 || spans.is_empty() {
            return Ok(None);
        }

        let mut inputs = Vec::new();
        for meta in &manifest.audio_tracks {
            let (volume, muted) = match meta.kind {
                AudioTrackKind::System => (
                    audio_settings.tracks.system.volume as f32,
                    audio_settings.tracks.system.muted,
                ),
                AudioTrackKind::Mic => (
                    audio_settings.tracks.mic.volume as f32,
                    audio_settings.tracks.mic.muted,
                ),
            };
            if muted || !volume.is_finite() || volume <= 0.0 {
                continue;
            }
            let track_path = recording_dir.join(&meta.file);
            if !track_path.is_file() {
                continue;
            }
            let decoded = decode_audio_file_48k(&track_path)?;
            if decoded.samples.is_empty() {
                continue;
            }
            inputs.push(AudioMixTrackInput {
                kind: meta.kind,
                start_us: meta.start_us,
                channels: decoded.channels,
                samples_48k: decoded.samples,
                volume,
                muted: false,
                drift_ppm: resolve_export_drift_ppm(meta),
            });
        }

        if inputs.is_empty() {
            return Ok(None);
        }

        let mixed = mix_audio_tracks_with_speed(
            &inputs,
            spans,
            total_output_frames,
            audio_settings.tracks.mic.denoise_rnnoise,
        );
        if mixed.active_tracks == 0 {
            Ok(None)
        } else {
            Ok(Some(mixed))
        }
    }
}

#[cfg(target_os = "windows")]
pub use windows_decode::{
    decode_audio_file_48k, prepare_export_audio, prepare_export_audio_with_speed,
};

#[cfg(not(target_os = "windows"))]
mod unix_decode {
    use super::*;
    use encode::{resolve_ffmpeg_executable, EncodeError};
    use std::path::Path;
    use std::process::{Command, Stdio};
    use telemetry_format::AudioProjectSettings;
    use telemetry_format::{AudioTrackKind, RecordingManifest};

    pub fn decode_audio_file_48k(path: &Path) -> Result<DecodedAudioTrack, EncodeError> {
        let output = Command::new(resolve_ffmpeg_executable())
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-i",
                &path.to_string_lossy(),
                "-f",
                "f32le",
                "-ar",
                &EXPORT_AUDIO_SAMPLE_RATE.to_string(),
                "-ac",
                &EXPORT_AUDIO_CHANNELS.to_string(),
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| EncodeError::Io(format!("failed to launch ffmpeg audio decode: {e}")))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(EncodeError::Ffmpeg {
                op: "audio_decode",
                code: output.status.code().unwrap_or(-1),
                message: stderr.trim().to_string(),
            });
        }
        let mut samples = Vec::with_capacity(output.stdout.len() / 4);
        for chunk in output.stdout.as_chunks::<4>().0 {
            samples.push(f32::from_le_bytes(*chunk));
        }
        Ok(DecodedAudioTrack {
            sample_rate: EXPORT_AUDIO_SAMPLE_RATE,
            channels: EXPORT_AUDIO_CHANNELS,
            samples,
        })
    }

    pub fn prepare_export_audio(
        recording_dir: &Path,
        manifest: &RecordingManifest,
        audio_settings: &AudioProjectSettings,
        edits: &[EditRange],
        total_output_frames: usize,
    ) -> Result<Option<MixedAudio>, EncodeError> {
        let spans: Vec<TimedEditSpan> = edits.iter().copied().map(TimedEditSpan::unity).collect();
        prepare_export_audio_with_speed(
            recording_dir,
            manifest,
            audio_settings,
            &spans,
            total_output_frames,
        )
    }

    pub fn prepare_export_audio_with_speed(
        recording_dir: &Path,
        manifest: &RecordingManifest,
        audio_settings: &AudioProjectSettings,
        spans: &[TimedEditSpan],
        total_output_frames: usize,
    ) -> Result<Option<MixedAudio>, EncodeError> {
        if manifest.audio_tracks.is_empty() || total_output_frames == 0 || spans.is_empty() {
            return Ok(None);
        }

        let mut inputs = Vec::new();
        for meta in &manifest.audio_tracks {
            let (volume, muted) = match meta.kind {
                AudioTrackKind::System => (
                    audio_settings.tracks.system.volume as f32,
                    audio_settings.tracks.system.muted,
                ),
                AudioTrackKind::Mic => (
                    audio_settings.tracks.mic.volume as f32,
                    audio_settings.tracks.mic.muted,
                ),
            };
            if muted || !volume.is_finite() || volume <= 0.0 {
                continue;
            }
            let track_path = recording_dir.join(&meta.file);
            if !track_path.is_file() {
                continue;
            }
            let decoded = decode_audio_file_48k(&track_path)?;
            if decoded.samples.is_empty() {
                continue;
            }
            inputs.push(AudioMixTrackInput {
                kind: meta.kind,
                start_us: meta.start_us,
                channels: decoded.channels,
                samples_48k: decoded.samples,
                volume,
                muted: false,
                drift_ppm: resolve_export_drift_ppm(meta),
            });
        }

        if inputs.is_empty() {
            return Ok(None);
        }

        let mixed = mix_audio_tracks_with_speed(
            &inputs,
            spans,
            total_output_frames,
            audio_settings.tracks.mic.denoise_rnnoise,
        );
        if mixed.active_tracks == 0 {
            Ok(None)
        } else {
            Ok(Some(mixed))
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub use unix_decode::{
    decode_audio_file_48k, prepare_export_audio, prepare_export_audio_with_speed,
};

#[cfg(test)]
mod tests {
    use super::*;
    use telemetry_format::AudioDriftDiagnostics;

    fn rms(samples: &[f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum_sq: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
        (sum_sq / samples.len() as f64).sqrt() as f32
    }

    fn dbfs(v: f32) -> f32 {
        20.0 * v.max(1e-9).log10()
    }

    #[test]
    fn resolve_export_drift_ppm_avoids_double_compensating_captured_tracks() {
        let captured = AudioTrackMetadata {
            kind: AudioTrackKind::System,
            file: "audio_system.opus".into(),
            sample_rate: 48_000,
            channels: 2,
            start_us: 0,
            drift_diagnostics: Some(AudioDriftDiagnostics {
                device_name: "Speakers".into(),
                device_sample_rate: 48_000,
                device_channels: 2,
                estimated_drift_ppm: 120.0,
                max_abs_offset_us: 1_200,
                silence_frames_inserted: 0,
                dropped_frames: 0,
                discontinuities: 0,
                qpc_fallbacks: 0,
                total_output_frames: 480_000,
            }),
        };
        assert_eq!(resolve_export_drift_ppm(&captured), 0.0);

        let mut uncompensated = captured;
        uncompensated
            .drift_diagnostics
            .as_mut()
            .unwrap()
            .total_output_frames = 0;
        assert!((resolve_export_drift_ppm(&uncompensated) - 120.0).abs() < 1e-6);
    }

    #[test]
    fn drift_compensated_resampler_corrects_clock_drift_sub_millisecond() {
        let drift_ppm = 150.0f64;
        let actual_rate: f64 = 48_000.0 * (1.0 + drift_ppm / 1_000_000.0);
        let in_frames = (10.0 * actual_rate).round() as usize;
        let click_src_idx = (8.0 * actual_rate).round() as usize;

        let mut pcm = vec![0.0f32; in_frames];

        for offset in -4isize..=4 {
            let idx = (click_src_idx as isize + offset) as usize;
            let x = offset as f32;
            pcm[idx] = (-0.5 * (x / 1.5) * (x / 1.5)).exp() * 0.8;
        }

        let corrected = resample_pcm_drift_compensated(&pcm, 1, 48_000, 48_000, drift_ppm);
        assert_eq!(corrected.len(), 480_000);

        let (peak_idx, _) = corrected
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .unwrap();
        let peak_time_s = peak_idx as f64 / 48_000.0;
        let err_ms = (peak_time_s - 8.0).abs() * 1_000.0;
        assert!(
            err_ms < 0.1,
            "expected drift-corrected click within 0.1 ms of 8.000 s, got {peak_time_s:.6} s (err={err_ms:.3} ms)"
        );

        let neg_drift = -120.0f64;
        let neg_rate: f64 = 48_000.0 * (1.0 + neg_drift / 1_000_000.0);
        let neg_frames = (10.0 * neg_rate).round() as usize;
        let neg_click = (8.0 * neg_rate).round() as usize;
        let mut neg_pcm = vec![0.0f32; neg_frames];
        neg_pcm[neg_click] = 0.8;
        let neg_corr = resample_pcm_drift_compensated(&neg_pcm, 1, 48_000, 48_000, neg_drift);
        let (neg_peak, _) = neg_corr
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .unwrap();
        let neg_err_ms = (neg_peak as f64 / 48_000.0 - 8.0).abs() * 1_000.0;
        assert!(
            neg_err_ms < 0.1,
            "negative drift error {neg_err_ms:.3} ms exceeds 0.1 ms"
        );
    }

    #[test]
    fn mix_audio_tracks_respects_volume_mute_qpc_start_us_and_soft_limits() {
        let frames = 4_800;
        let sys = AudioMixTrackInput {
            kind: AudioTrackKind::System,
            start_us: 0,
            channels: 2,
            samples_48k: vec![0.4f32; frames * 2],
            volume: 0.5,
            muted: false,
            drift_ppm: 0.0,
        };
        let mic = AudioMixTrackInput {
            kind: AudioTrackKind::Mic,
            start_us: 50_000,
            channels: 1,
            samples_48k: vec![0.5f32; frames],
            volume: 0.6,
            muted: false,
            drift_ppm: 0.0,
        };
        let edits = [EditRange {
            src_in_us: 0,
            src_out_us: 100_000,
        }];
        let mixed = mix_audio_tracks(&[sys.clone(), mic.clone()], &edits, frames, false);
        assert_eq!(mixed.active_tracks, 2);
        assert!(!mixed.rnnoise_applied);

        assert!((mixed.samples[1000 * 2] - 0.2).abs() < 1e-5);

        assert!((mixed.samples[3000 * 2] - 0.5).abs() < 1e-5);
        assert!((mixed.samples[3000 * 2 + 1] - 0.5).abs() < 1e-5);

        let mut muted_mic = mic.clone();
        muted_mic.muted = true;
        let mixed_muted = mix_audio_tracks(&[sys, muted_mic], &edits, frames, false);
        assert_eq!(mixed_muted.active_tracks, 1);
        assert!((mixed_muted.samples[3000 * 2] - 0.2).abs() < 1e-5);

        let loud_a = AudioMixTrackInput {
            kind: AudioTrackKind::System,
            start_us: 0,
            channels: 1,
            samples_48k: vec![0.9f32; frames],
            volume: 1.0,
            muted: false,
            drift_ppm: 0.0,
        };
        let loud_b = AudioMixTrackInput {
            kind: AudioTrackKind::Mic,
            start_us: 0,
            channels: 1,
            samples_48k: vec![0.9f32; frames],
            volume: 1.0,
            muted: false,
            drift_ppm: 0.0,
        };
        let limited = mix_audio_tracks(&[loud_a, loud_b], &edits, frames, false);
        let peak = limited
            .samples
            .iter()
            .fold(0.0f32, |acc, &s| acc.max(s.abs()));
        assert!(
            peak > 0.95 && peak <= 1.0,
            "soft limiter must smoothly bound peak into (0.95, 1.0], got {peak}"
        );
        assert!(
            soft_limit(1.0) > 0.98 && soft_limit(1.0) < 1.0,
            "soft_limit(1.0) should smoothly compress inside (0.98, 1.0)"
        );
    }

    #[test]
    fn edit_list_cuts_align_exact_timestamps_without_clicks_or_pops() {
        let total_src = us_to_samples_48k(2_500_000);
        let cut_a = us_to_samples_48k(900_000);
        let cut_b = us_to_samples_48k(1_400_000);
        let mut src = vec![0.0f32; total_src];
        for (i, sample) in src.iter_mut().enumerate() {
            if i < cut_a {
                *sample = 0.6;
            } else if i < cut_b {
                let t = i as f32 / 48_000.0;
                *sample = (2.0 * std::f32::consts::PI * 2_000.0 * t).sin() * 0.8;
            } else {
                *sample = -0.6;
            }
        }

        let track = AudioMixTrackInput {
            kind: AudioTrackKind::System,
            start_us: 0,
            channels: 1,
            samples_48k: src,
            volume: 1.0,
            muted: false,
            drift_ppm: 0.0,
        };
        let edits = [
            EditRange {
                src_in_us: 200_000,
                src_out_us: 900_000,
            },
            EditRange {
                src_in_us: 1_400_000,
                src_out_us: 2_200_000,
            },
        ];
        let total_out_frames = us_to_samples_48k(1_500_000);
        let mixed = mix_audio_tracks(&[track], &edits, total_out_frames, false);
        assert_eq!(mixed.frame_count(), 72_000);

        let cut_frame = us_to_samples_48k(700_000);
        let mut max_step = 0.0f32;
        for f in (cut_frame - 500)..(cut_frame + 500) {
            let prev = mixed.samples[(f - 1) * 2];
            let cur = mixed.samples[f * 2];
            max_step = max_step.max((cur - prev).abs());
        }
        assert!(
            max_step < 0.02,
            "cut boundary step discontinuity {max_step:.4} indicates click/pop"
        );

        let mid_before = mixed.samples[us_to_samples_48k(350_000) * 2];
        let mid_after = mixed.samples[us_to_samples_48k(1_100_000) * 2];
        assert!((mid_before - 0.6).abs() < 1e-4);
        assert!((mid_after - (-0.6)).abs() < 1e-4);
    }

    #[test]
    fn rnnoise_reduces_stationary_noise_preserves_speech_and_keeps_zero_latency_alignment() {
        let total_frames = 48_000 * 2 + 24_000;
        let speech_start = 48_000;
        let speech_end = 48_000 + 38_400;

        let mut seed: u64 = 0x5EED_CAFE_BABE_1234;
        let mut next_noise = || -> f32 {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let u = ((seed >> 33) as f32) / (u32::MAX as f32) - 0.5;
            u * 0.14
        };

        let mut noisy = vec![0.0f32; total_frames];
        for (i, slot) in noisy.iter_mut().enumerate() {
            let n = next_noise();
            let speech = if (speech_start..speech_end).contains(&i) {
                let t = (i - speech_start) as f32 / 48_000.0;

                let f0 = 155.0 + 12.0 * (2.0 * std::f32::consts::PI * 2.5 * t).sin();
                let env = (t / 0.02).min(1.0) * (((0.8 - t) / 0.02).clamp(0.0, 1.0));
                let voiced = 0.22 * (2.0 * std::f32::consts::PI * f0 * t).sin()
                    + 0.16 * (2.0 * std::f32::consts::PI * 2.0 * f0 * t).sin()
                    + 0.12 * (2.0 * std::f32::consts::PI * 3.0 * f0 * t).sin()
                    + 0.08 * (2.0 * std::f32::consts::PI * 4.0 * f0 * t).sin()
                    + 0.05 * (2.0 * std::f32::consts::PI * 5.0 * f0 * t).sin();
                voiced * env
            } else {
                0.0
            };
            *slot = (speech + n).clamp(-1.0, 1.0);
        }

        let denoised = denoise_mic_rnnoise_48k(&noisy, 1);
        assert_eq!(denoised.len(), noisy.len());

        let n1_a = us_to_samples_48k(300_000);
        let n1_b = us_to_samples_48k(900_000);
        let n2_a = us_to_samples_48k(1_900_000);
        let n2_b = us_to_samples_48k(2_400_000);
        let s_a = us_to_samples_48k(1_050_000);
        let s_b = us_to_samples_48k(1_750_000);

        let noisy_noise_rms = 0.5 * (rms(&noisy[n1_a..n1_b]) + rms(&noisy[n2_a..n2_b]));
        let clean_noise_rms = 0.5 * (rms(&denoised[n1_a..n1_b]) + rms(&denoised[n2_a..n2_b]));
        let noisy_speech_rms = rms(&noisy[s_a..s_b]);
        let clean_speech_rms = rms(&denoised[s_a..s_b]);

        let noise_reduction_db = dbfs(noisy_noise_rms) - dbfs(clean_noise_rms);
        let snr_before_db = dbfs(noisy_speech_rms) - dbfs(noisy_noise_rms);
        let snr_after_db = dbfs(clean_speech_rms) - dbfs(clean_noise_rms);
        let snr_gain_db = snr_after_db - snr_before_db;

        eprintln!(
            "[M4.3 RNNoise unit] noise_reduction={noise_reduction_db:.1} dB, \
             SNR before={snr_before_db:.1} dB -> after={snr_after_db:.1} dB (gain={snr_gain_db:+.1} dB), \
             speech_rms={noisy_speech_rms:.3}->{clean_speech_rms:.3}"
        );

        assert!(
            noise_reduction_db >= 10.0,
            "RNNoise must reduce stationary noise by >= 10 dB, got {noise_reduction_db:.1} dB"
        );
        assert!(
            snr_gain_db >= 8.0,
            "RNNoise must improve SNR by >= 8 dB, got {snr_gain_db:+.1} dB"
        );
        assert!(
            clean_speech_rms >= noisy_speech_rms * 0.5,
            "RNNoise must preserve voiced speech energy ({clean_speech_rms:.3} vs {noisy_speech_rms:.3})"
        );

        let search_start = us_to_samples_48k(990_000);
        let search_end = us_to_samples_48k(1_100_000);
        let raw_onset_frame = (search_start..search_end)
            .find(|&f| noisy[f].abs() > 0.12)
            .expect("raw speech onset should be present");
        let denoised_onset_frame = (search_start..search_end)
            .find(|&f| denoised[f].abs() > 0.10)
            .expect("voiced speech onset should be present");
        let raw_onset_ms = (raw_onset_frame as f64 / 48_000.0) * 1_000.0;
        let denoised_onset_ms = (denoised_onset_frame as f64 / 48_000.0) * 1_000.0;
        assert!(
            (denoised_onset_ms - raw_onset_ms).abs() <= 2.5,
            "denoised speech onset ({denoised_onset_ms:.2} ms) drifted from raw onset ({raw_onset_ms:.2} ms)"
        );
    }

    #[test]
    fn compute_waveform_peaks_clamps_and_captures_loud_buckets() {
        let mut samples = vec![0.0f32; 48_000];
        for sample in &mut samples[24_000..26_000] {
            *sample = 0.75;
        }
        let wf = compute_waveform_peaks(&samples, 1, AudioTrackKind::Mic, 100_000, 10);
        assert_eq!(wf.bucket_count, 16);
        assert_eq!(wf.peaks.len(), 16);
        assert_eq!(wf.start_us, 100_000);
        assert_eq!(wf.duration_us, 1_000_000);
        assert!((wf.peaks[8] - 0.75).abs() < 1e-5);
        assert!(wf.peaks[0] < 1e-5);
    }

    #[test]
    fn detect_silence_ranges_finds_and_pads_quiet_gaps() {
        let total = 48_000 * 3;
        let mut pcm = vec![0.0f32; total];
        for (i, slot) in pcm.iter_mut().enumerate() {
            let in_speech = !(48_000..48_000 * 2).contains(&i);
            if in_speech {
                let t = i as f32 / 48_000.0;
                *slot = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.4;
            }
        }
        let silences = detect_silence_ranges(&pcm, 1, 0, -38.0, 600, 80);
        assert_eq!(silences.len(), 1);
        assert!((silences[0].start_us as i64 - 1_080_000).abs() <= 20_000);
        assert!((silences[0].end_us as i64 - 1_920_000).abs() <= 20_000);
    }

    #[test]
    fn mix_audio_tracks_with_speed_resamples_at_double_speed() {
        let src_frames = 48_000;
        let mut src = vec![0.0f32; src_frames];
        for (i, slot) in src.iter_mut().enumerate() {
            let t = i as f32 / 48_000.0;
            *slot = (2.0 * std::f32::consts::PI * 500.0 * t).sin() * 0.5;
        }
        let track = AudioMixTrackInput {
            kind: AudioTrackKind::System,
            start_us: 0,
            channels: 1,
            samples_48k: src,
            volume: 1.0,
            muted: false,
            drift_ppm: 0.0,
        };
        let span = TimedEditSpan {
            src_in_us: 0,
            src_out_us: 1_000_000,
            rate: 2.0,
            out_duration_us: 500_000,
        };
        let mixed = mix_audio_tracks_with_speed(&[track], &[span], 24_000, false);
        assert_eq!(mixed.frame_count(), 24_000);
        let peak = mixed.samples.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
        assert!(peak > 0.4 && peak <= 0.6);
    }
}
