use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use telemetry_format::{CaptionSegment, CaptionWord};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptionModelSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub size_mb: u32,
    pub filename: &'static str,
    pub url: &'static str,
}

pub const CAPTION_MODEL_CATALOG: &[CaptionModelSpec] = &[
    CaptionModelSpec {
        id: "tiny.en",
        label: "Tiny (English)",
        size_mb: 75,
        filename: "ggml-tiny.en.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en.bin",
    },
    CaptionModelSpec {
        id: "base.en",
        label: "Base (English)",
        size_mb: 142,
        filename: "ggml-base.en.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin",
    },
    CaptionModelSpec {
        id: "small.en",
        label: "Small (English)",
        size_mb: 466,
        filename: "ggml-small.en.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en.bin",
    },
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptionModelInfo {
    pub id: String,
    pub label: String,
    pub size_mb: u32,
    pub filename: String,
    pub url: String,
    pub installed: bool,
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptionModelsResponse {
    pub models_dir: String,
    pub whisper_cli_path: Option<String>,
    pub models: Vec<CaptionModelInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineTranscriptionResult {
    pub engine: String,
    pub segments: Vec<CaptionSegment>,
    pub note: Option<String>,
}

pub fn find_caption_model_spec(model_id: &str) -> Option<&'static CaptionModelSpec> {
    CAPTION_MODEL_CATALOG
        .iter()
        .find(|spec| spec.id == model_id)
}

pub fn default_models_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.is_empty() {
            return PathBuf::from(local).join("Acuta").join("models");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("acuta").join("models");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("acuta")
                .join("models");
        }
    }
    std::env::temp_dir().join("acuta-models")
}

pub fn resolve_whisper_cli_bin() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("ACUTA_WHISPER_BIN") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    let names: &[&str] = if cfg!(target_os = "windows") {
        &[
            "whisper-cli.exe",
            "whisper-cpp.exe",
            "whisper-cli",
            "whisper-cpp",
        ]
    } else {
        &["whisper-cli", "whisper-cpp"]
    };

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    None
}

pub fn list_caption_models(models_dir: &Path) -> CaptionModelsResponse {
    let whisper_cli_path = resolve_whisper_cli_bin().map(|p| p.to_string_lossy().into_owned());
    let models = CAPTION_MODEL_CATALOG
        .iter()
        .map(|spec| {
            let model_path = models_dir.join(spec.filename);
            let installed = model_path.is_file();
            CaptionModelInfo {
                id: spec.id.to_string(),
                label: spec.label.to_string(),
                size_mb: spec.size_mb,
                filename: spec.filename.to_string(),
                url: spec.url.to_string(),
                installed,
                path: installed.then(|| model_path.to_string_lossy().into_owned()),
            }
        })
        .collect();
    CaptionModelsResponse {
        models_dir: models_dir.to_string_lossy().into_owned(),
        whisper_cli_path,
        models,
    }
}

/// Downsamples interleaved 48 kHz audio to 16 kHz mono PCM16 and writes a RIFF/WAVE file.
pub fn write_pcm16_16khz_wav(
    samples_48k: &[f32],
    channels: u16,
    out_path: &Path,
) -> Result<(), String> {
    let ch = usize::from(channels.max(1));
    let total_frames = samples_48k.len() / ch;
    let out_frames = total_frames / 3;
    let data_bytes = (out_frames * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);

    let mut buf = Vec::with_capacity(44 + out_frames * 2);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&16_000u32.to_le_bytes());
    buf.extend_from_slice(&(16_000u32 * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());

    let denom = (3 * ch) as f32;
    for i in 0..out_frames {
        let mut sum = 0.0f32;
        let base_frame = i * 3;
        for f in 0..3 {
            let offset = (base_frame + f) * ch;
            for c in 0..ch {
                sum += samples_48k[offset + c];
            }
        }
        let mono = (sum / denom).clamp(-1.0, 1.0);
        let sample_i16 = (mono * 32_767.0).round() as i16;
        buf.extend_from_slice(&sample_i16.to_le_bytes());
    }

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create WAV output dir: {e}"))?;
        }
    }
    std::fs::write(out_path, buf).map_err(|e| format!("failed to write WAV file: {e}"))
}

fn distribute_words(text: &str, start_us: u64, end_us: u64) -> Vec<CaptionWord> {
    let raw_words: Vec<&str> = text.split_whitespace().collect();
    if raw_words.is_empty() {
        return Vec::new();
    }
    let span = end_us.saturating_sub(start_us).max(raw_words.len() as u64);
    let total_chars: usize = raw_words.iter().map(|w| w.chars().count().max(1)).sum();
    let mut cursor = start_us;
    let mut out = Vec::with_capacity(raw_words.len());
    for (idx, word) in raw_words.iter().enumerate() {
        let w_end = if idx + 1 == raw_words.len() {
            start_us.saturating_add(span)
        } else {
            let weight = word.chars().count().max(1) as u128;
            let dur = (u128::from(span) * weight) / total_chars.max(1) as u128;
            cursor.saturating_add((dur as u64).max(1))
        };
        let clamped_end = w_end.max(cursor.saturating_add(1));
        out.push(CaptionWord {
            start_us: cursor,
            end_us: clamped_end,
            text: (*word).to_string(),
        });
        cursor = clamped_end;
    }
    out
}

/// Parses `whisper.cpp` JSON output (`-oj`) into `CaptionSegment` entries with word timings.
pub fn parse_whisper_json(
    json_str: &str,
    base_start_us: u64,
) -> Result<Vec<CaptionSegment>, String> {
    let root: serde_json::Value =
        serde_json::from_str(json_str).map_err(|e| format!("invalid whisper JSON: {e}"))?;
    let Some(items) = root
        .get("transcription")
        .and_then(serde_json::Value::as_array)
    else {
        return Ok(Vec::new());
    };

    let mut segments = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let text = item
            .get("text")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim();
        if text.is_empty() {
            continue;
        }
        let seg_from_ms = item
            .pointer("/offsets/from")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let seg_to_ms = item
            .pointer("/offsets/to")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(seg_from_ms);
        let start_us = base_start_us.saturating_add(seg_from_ms.saturating_mul(1_000));
        let end_us = base_start_us
            .saturating_add(seg_to_ms.saturating_mul(1_000))
            .max(start_us.saturating_add(100_000));

        let mut words: Vec<CaptionWord> = Vec::new();
        if let Some(tokens) = item.get("tokens").and_then(serde_json::Value::as_array) {
            for tok in tokens {
                let raw_tok = tok
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                let trimmed = raw_tok.trim();
                if trimmed.is_empty() || (trimmed.starts_with('[') && trimmed.ends_with(']')) {
                    continue;
                }
                let t_from_ms = tok
                    .pointer("/offsets/from")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(seg_from_ms);
                let t_to_ms = tok
                    .pointer("/offsets/to")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(t_from_ms);
                let w_start = base_start_us.saturating_add(t_from_ms.saturating_mul(1_000));
                let w_end = base_start_us
                    .saturating_add(t_to_ms.saturating_mul(1_000))
                    .max(w_start.saturating_add(20_000));

                let starts_new_word = raw_tok.starts_with(char::is_whitespace) || words.is_empty();
                let is_punct = trimmed.chars().all(|c| c.is_ascii_punctuation());
                if starts_new_word && !is_punct {
                    words.push(CaptionWord {
                        start_us: w_start,
                        end_us: w_end,
                        text: trimmed.to_string(),
                    });
                } else if let Some(last) = words.last_mut() {
                    last.text.push_str(trimmed);
                    last.end_us = last.end_us.max(w_end);
                } else {
                    words.push(CaptionWord {
                        start_us: w_start,
                        end_us: w_end,
                        text: trimmed.to_string(),
                    });
                }
            }
        }
        if words.is_empty() {
            words = distribute_words(text, start_us, end_us);
        }

        segments.push(CaptionSegment {
            id: format!("cap-{}", idx + 1),
            start_us,
            end_us,
            text: text.to_string(),
            words,
        });
    }

    Ok(segments)
}

/// Drafts editable speech caption blocks using RMS energy VAD when `whisper-cli` is unavailable.
pub fn draft_speech_segments_from_audio(
    samples_48k: &[f32],
    channels: u16,
    start_us: u64,
) -> Vec<CaptionSegment> {
    let ch = usize::from(channels.max(1));
    let total_frames = samples_48k.len() / ch;
    let window_frames = 2_400usize; // 50 ms at 48 kHz
    if total_frames < window_frames {
        return Vec::new();
    }

    let threshold_amp = 10.0f32.powf(-36.0 / 20.0);
    let num_windows = total_frames / window_frames;
    let mut active = Vec::with_capacity(num_windows);
    for w in 0..num_windows {
        let base = w * window_frames * ch;
        let mut sum_sq = 0.0f64;
        for f in 0..window_frames {
            let offset = base + f * ch;
            let mut mono = 0.0f32;
            for c in 0..ch {
                mono += samples_48k[offset + c];
            }
            mono /= ch as f32;
            sum_sq += f64::from(mono * mono);
        }
        let rms = (sum_sq / window_frames as f64).sqrt() as f32;
        active.push(rms >= threshold_amp);
    }

    let mut raw_spans: Vec<(usize, usize)> = Vec::new();
    let mut run_start: Option<usize> = None;
    for (idx, is_speech) in active.iter().copied().enumerate() {
        match (run_start, is_speech) {
            (None, true) => run_start = Some(idx),
            (Some(s), false) => {
                raw_spans.push((s, idx));
                run_start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = run_start {
        raw_spans.push((s, num_windows));
    }

    // Bridge brief pauses under 300 ms (6 windows).
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (s, e) in raw_spans {
        if let Some(last) = merged.last_mut() {
            if s.saturating_sub(last.1) <= 6 {
                last.1 = e;
                continue;
            }
        }
        merged.push((s, e));
    }

    // Keep speech bursts at least 250 ms (5 windows).
    let mut segments = Vec::new();
    let mut seg_num = 1usize;
    for (s, e) in merged {
        if e.saturating_sub(s) < 5 {
            continue;
        }
        let seg_start_us = start_us.saturating_add((s as u64) * 50_000);
        let seg_end_us = start_us.saturating_add((e as u64) * 50_000);
        let text = format!("Speech segment {seg_num}");
        let words = distribute_words(&text, seg_start_us, seg_end_us);
        segments.push(CaptionSegment {
            id: format!("cap-{seg_num}"),
            start_us: seg_start_us,
            end_us: seg_end_us,
            text,
            words,
        });
        seg_num += 1;
    }

    segments
}

fn format_timestamp(us: u64, decimal_sep: char) -> String {
    let total_ms = us / 1_000;
    let ms = total_ms % 1_000;
    let total_s = total_ms / 1_000;
    let s = total_s % 60;
    let total_m = total_s / 60;
    let m = total_m % 60;
    let h = total_m / 60;
    format!("{h:02}:{m:02}:{s:02}{decimal_sep}{ms:03}")
}

pub fn format_captions_srt(segments: &[CaptionSegment]) -> String {
    let mut out = String::new();
    let mut sorted: Vec<&CaptionSegment> = segments
        .iter()
        .filter(|s| !s.text.trim().is_empty())
        .collect();
    sorted.sort_by_key(|s| (s.start_us, s.end_us));
    for (i, seg) in sorted.iter().enumerate() {
        let _ = writeln!(out, "{}", i + 1);
        let _ = writeln!(
            out,
            "{} --> {}",
            format_timestamp(seg.start_us, ','),
            format_timestamp(seg.end_us.max(seg.start_us + 1_000), ',')
        );
        let _ = writeln!(out, "{}", seg.text.trim());
        out.push('\n');
    }
    out
}

pub fn format_captions_vtt(segments: &[CaptionSegment]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    let mut sorted: Vec<&CaptionSegment> = segments
        .iter()
        .filter(|s| !s.text.trim().is_empty())
        .collect();
    sorted.sort_by_key(|s| (s.start_us, s.end_us));
    for seg in sorted {
        let _ = writeln!(
            out,
            "{} --> {}",
            format_timestamp(seg.start_us, '.'),
            format_timestamp(seg.end_us.max(seg.start_us + 1_000), '.')
        );
        let _ = writeln!(out, "{}", seg.text.trim());
        out.push('\n');
    }
    out
}

fn parse_timestamp_us(raw: &str) -> Option<u64> {
    let trimmed = raw.split_whitespace().next()?;
    let normalized = trimmed.replace(',', ".");
    let (hms, ms_str) = normalized.split_once('.')?;
    let ms: u64 = ms_str.get(..3.min(ms_str.len()))?.parse().ok()?;
    let ms_scaled = match ms_str.len() {
        1 => ms * 100,
        2 => ms * 10,
        _ => ms,
    };
    let parts: Vec<&str> = hms.split(':').collect();
    let (h, m, s): (u64, u64, u64) = match parts.as_slice() {
        [mm, ss] => (0, mm.parse::<u64>().ok()?, ss.parse::<u64>().ok()?),
        [hh, mm, ss] => (
            hh.parse::<u64>().ok()?,
            mm.parse::<u64>().ok()?,
            ss.parse::<u64>().ok()?,
        ),
        _ => return None,
    };
    let total_ms = ((h * 60 + m) * 60 + s) * 1_000 + ms_scaled;
    Some(total_ms * 1_000)
}

fn strip_simple_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

pub fn parse_srt_or_vtt(content: &str) -> Vec<CaptionSegment> {
    let normalized = content.replace("\r\n", "\n");
    let mut segments = Vec::new();
    let mut idx = 1usize;

    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if lines.is_empty() || lines[0].starts_with("WEBVTT") || lines[0].starts_with("NOTE") {
            continue;
        }
        let Some(arrow_pos) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let timing_line = lines[arrow_pos];
        let Some((lhs, rhs)) = timing_line.split_once("-->") else {
            continue;
        };
        let (Some(start_us), Some(end_us)) = (parse_timestamp_us(lhs), parse_timestamp_us(rhs))
        else {
            continue;
        };
        let text_lines: Vec<String> = lines[arrow_pos + 1..]
            .iter()
            .map(|l| strip_simple_tags(l).trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if text_lines.is_empty() {
            continue;
        }
        let text = text_lines.join(" ");
        let safe_end = end_us.max(start_us.saturating_add(100_000));
        let words = distribute_words(&text, start_us, safe_end);
        segments.push(CaptionSegment {
            id: format!("cap-{idx}"),
            start_us,
            end_us: safe_end,
            text,
            words,
        });
        idx += 1;
    }

    segments
}

pub fn transcribe_audio_offline(
    samples_48k: &[f32],
    channels: u16,
    start_us: u64,
    models_dir: &Path,
    model_id: &str,
) -> Result<OfflineTranscriptionResult, String> {
    let spec = find_caption_model_spec(model_id)
        .ok_or_else(|| format!("unknown caption model '{model_id}'"))?;
    let model_path = models_dir.join(spec.filename);
    let cli_opt = resolve_whisper_cli_bin();

    if let Some(cli_bin) = cli_opt {
        if model_path.is_file() {
            let stamp = format!(
                "acuta_cap_{}_{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            );
            let tmp_dir = std::env::temp_dir();
            let wav_path = tmp_dir.join(format!("{stamp}.wav"));
            let out_prefix = tmp_dir.join(&stamp);
            let json_path = tmp_dir.join(format!("{stamp}.json"));

            write_pcm16_16khz_wav(samples_48k, channels, &wav_path)?;
            let output = Command::new(&cli_bin)
                .arg("-m")
                .arg(&model_path)
                .arg("-f")
                .arg(&wav_path)
                .arg("-oj")
                .arg("-of")
                .arg(&out_prefix)
                .arg("-l")
                .arg("en")
                .arg("-ml")
                .arg("42")
                .arg("-sow")
                .output();
            let _ = std::fs::remove_file(&wav_path);

            let out = match output {
                Ok(o) => o,
                Err(e) => {
                    let _ = std::fs::remove_file(&json_path);
                    return Err(format!("failed to run whisper-cli: {e}"));
                }
            };
            if !out.status.success() {
                let _ = std::fs::remove_file(&json_path);
                let stderr = String::from_utf8_lossy(&out.stderr);
                return Err(format!("whisper-cli failed: {}", stderr.trim()));
            }
            let json_str = std::fs::read_to_string(&json_path)
                .map_err(|e| format!("failed to read whisper JSON output: {e}"))?;
            let _ = std::fs::remove_file(&json_path);
            let segments = parse_whisper_json(&json_str, start_us)?;
            return Ok(OfflineTranscriptionResult {
                engine: "whisper-cli".to_string(),
                segments,
                note: None,
            });
        }
    }

    let segments = draft_speech_segments_from_audio(samples_48k, channels, start_us);
    let note = if resolve_whisper_cli_bin().is_none() {
        "Local whisper-cli binary not found; generated editable VAD speech segments from audio energy. Install whisper-cli (or set ACUTA_WHISPER_BIN) and download a model for full on-device transcription.".to_string()
    } else {
        format!(
            "Model '{}' is not downloaded yet; generated editable VAD speech segments. Download the model to run full on-device transcription.",
            spec.id
        )
    };
    Ok(OfflineTranscriptionResult {
        engine: "vad-draft".to_string(),
        segments,
        note: Some(note),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_pcm16_16khz_wav_writes_valid_riff_header_and_samples() {
        let samples = vec![0.25f32; 48_000 * 2]; // 1s stereo at 48kHz
        let out_path =
            std::env::temp_dir().join(format!("acuta_wav_test_{}.wav", std::process::id()));
        write_pcm16_16khz_wav(&samples, 2, &out_path).expect("write wav");
        let bytes = std::fs::read(&out_path).expect("read wav");
        let _ = std::fs::remove_file(&out_path);

        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[12..16], b"fmt ");
        let sr = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
        assert_eq!(sr, 16_000);
        let ch = u16::from_le_bytes([bytes[22], bytes[23]]);
        assert_eq!(ch, 1);
        assert_eq!(bytes.len(), 44 + 16_000 * 2);
    }

    #[test]
    fn parse_whisper_json_extracts_word_level_timings() {
        let sample = r#"{
            "transcription": [
                {
                    "offsets": { "from": 500, "to": 2100 },
                    "text": " Hello world.",
                    "tokens": [
                        { "text": "[_BEG_]", "offsets": { "from": 500, "to": 500 } },
                        { "text": " Hello", "offsets": { "from": 500, "to": 1100 } },
                        { "text": " world", "offsets": { "from": 1100, "to": 1900 } },
                        { "text": ".", "offsets": { "from": 1900, "to": 2100 } }
                    ]
                }
            ]
        }"#;
        let segs = parse_whisper_json(sample, 100_000).expect("parse whisper json");
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].start_us, 600_000);
        assert_eq!(segs[0].end_us, 2_200_000);
        assert_eq!(segs[0].words.len(), 2);
        assert_eq!(segs[0].words[0].text, "Hello");
        assert_eq!(segs[0].words[1].text, "world.");
    }

    #[test]
    fn srt_and_vtt_round_trip() {
        let segs = vec![
            CaptionSegment {
                id: "cap-1".to_string(),
                start_us: 1_250_000,
                end_us: 3_500_000,
                text: "First caption line".to_string(),
                words: Vec::new(),
            },
            CaptionSegment {
                id: "cap-2".to_string(),
                start_us: 4_000_000,
                end_us: 6_120_000,
                text: "Second line".to_string(),
                words: Vec::new(),
            },
        ];
        let srt = format_captions_srt(&segs);
        assert!(srt.contains("00:00:01,250 --> 00:00:03,500"));
        let parsed_srt = parse_srt_or_vtt(&srt);
        assert_eq!(parsed_srt.len(), 2);
        assert_eq!(parsed_srt[0].text, "First caption line");
        assert_eq!(parsed_srt[1].start_us, 4_000_000);

        let vtt = format_captions_vtt(&segs);
        assert!(vtt.starts_with("WEBVTT\n\n"));
        assert!(vtt.contains("00:00:04.000 --> 00:00:06.120"));
        let parsed_vtt = parse_srt_or_vtt(&vtt);
        assert_eq!(parsed_vtt.len(), 2);
        assert_eq!(parsed_vtt[1].text, "Second line");
        assert!(!parsed_vtt[0].words.is_empty());
    }

    #[test]
    fn draft_speech_segments_detects_energy_bursts() {
        let mut samples = vec![0.0f32; 48_000 * 3]; // 3s mono
                                                    // Burst from 0.5s to 1.2s and 1.8s to 2.4s
        for s in samples.iter_mut().take(57_600).skip(24_000) {
            *s = 0.2;
        }
        for s in samples.iter_mut().take(115_200).skip(86_400) {
            *s = 0.2;
        }
        let segs = draft_speech_segments_from_audio(&samples, 1, 0);
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].text, "Speech segment 1");
        assert_eq!(segs[1].text, "Speech segment 2");
        assert!(!segs[0].words.is_empty());
    }
}
