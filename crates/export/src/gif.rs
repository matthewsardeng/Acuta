use crate::presets::GifFps;
use crate::renderer::RenderedFrame;
use crate::schedule::{build_timed_spans, normalize_edits, TimedEditSpan};
use gifski::{progress::NoProgress, Repeat, Settings};
use imgref::ImgVec;
use rgb::RGBA8;
use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use telemetry_format::{EditRange, SpeedSegment};

#[derive(Debug, Clone, PartialEq)]
pub struct GifFrameSchedule {
    pub fps: GifFps,
    pub spans: Vec<EditRange>,
    pub timed_spans: Vec<TimedEditSpan>,
    pub total_duration_us: u64,
    pub total_frames: u64,
}

impl GifFrameSchedule {
    pub fn from_edits(
        edits: &[EditRange],
        fallback_duration_us: u64,
        fps: GifFps,
    ) -> Result<Self, String> {
        Self::from_edits_and_speed(edits, &[], fallback_duration_us, fps)
    }

    pub fn from_edits_and_speed(
        edits: &[EditRange],
        speed_segments: &[SpeedSegment],
        fallback_duration_us: u64,
        fps: GifFps,
    ) -> Result<Self, String> {
        let spans = normalize_edits(edits, fallback_duration_us);
        if spans.is_empty() {
            return Err("GIF export has zero kept duration after applying edits[]".to_string());
        }
        let timed_spans = build_timed_spans(&spans, speed_segments, fallback_duration_us);
        let total_duration_us: u64 = timed_spans.iter().map(|s| s.out_duration_us).sum();
        if total_duration_us == 0 {
            return Err("GIF export total duration is zero".to_string());
        }
        let dt_us = fps.frame_duration_us();

        let total_frames = ((total_duration_us + dt_us / 2) / dt_us).max(1);
        Ok(Self {
            fps,
            spans,
            timed_spans,
            total_duration_us,
            total_frames,
        })
    }

    pub fn output_time_us_for_frame(&self, frame_idx: u64) -> u64 {
        frame_idx.saturating_mul(self.fps.frame_duration_us())
    }

    pub fn pts_seconds_for_frame(&self, frame_idx: u64) -> f64 {
        (frame_idx as f64) * f64::from(self.fps.centiseconds()) / 100.0
    }

    pub fn source_time_us_for_frame(&self, frame_idx: u64) -> u64 {
        let mut remaining = self.output_time_us_for_frame(frame_idx);
        for (i, span) in self.timed_spans.iter().enumerate() {
            let out_len = span.out_duration_us;
            let is_last = i + 1 == self.timed_spans.len();
            if remaining < out_len || is_last {
                let src_len = span.src_out_us.saturating_sub(span.src_in_us);
                let src_offset = if (span.rate - 1.0).abs() < 1e-6 {
                    remaining
                } else {
                    ((remaining as f64) * span.rate).round() as u64
                };
                let offset = src_offset.min(src_len.saturating_sub(1));
                return span.src_in_us.saturating_add(offset);
            }
            remaining = remaining.saturating_sub(out_len);
        }
        self.timed_spans
            .last()
            .map_or(0, |s| s.src_out_us.saturating_sub(1))
    }

    pub fn max_source_time_us(&self) -> u64 {
        self.spans.last().map_or(0, |s| s.src_out_us)
    }
}

#[derive(Debug, Clone)]
pub struct GifEncodeConfig {
    pub width: u32,
    pub height: u32,
    pub fps: GifFps,
    pub quality: u8,
    pub output_path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GifEncodeResult {
    pub frames_encoded: u64,
    pub bytes_written: u64,
}

fn bgra_to_rgba8_img(bgra: &[u8], row_pitch: u32, width: u32, height: u32) -> ImgVec<RGBA8> {
    let w = width as usize;
    let h = height as usize;
    let pitch = row_pitch as usize;
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = &bgra[y * pitch..y * pitch + w * 4];
        for px in row.as_chunks::<4>().0 {
            pixels.push(RGBA8::new(px[2], px[1], px[0], 255));
        }
    }
    ImgVec::new(pixels, w, h)
}

pub fn run_gif_encoder(
    cfg: GifEncodeConfig,
    rx: mpsc::Receiver<RenderedFrame>,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<GifEncodeResult, String> {
    if let Some(parent) = cfg.output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create GIF output dir: {e}"))?;
        }
    }

    let settings = Settings {
        width: Some(cfg.width),
        height: Some(cfg.height),
        quality: cfg.quality.clamp(1, 100),
        fast: false,
        repeat: Repeat::Infinite,
    };
    let (collector, writer) =
        gifski::new(settings).map_err(|e| format!("gifski::new failed: {e}"))?;

    let out_path = cfg.output_path.clone();
    let writer_handle = thread::spawn(move || -> Result<(), String> {
        let file = File::create(&out_path)
            .map_err(|e| format!("failed to create GIF {}: {e}", out_path.display()))?;
        let mut buf_writer = BufWriter::new(file);
        let mut progress = NoProgress {};
        writer
            .write(&mut buf_writer, &mut progress)
            .map_err(|e| format!("gifski write failed: {e}"))
    });

    let mut frames_encoded = 0u64;
    let cs_sec = f64::from(cfg.fps.centiseconds()) / 100.0;
    let mut feed_err: Option<String> = None;

    while let Ok(frame) = rx.recv() {
        if cancel.as_ref().is_some_and(|f| f.load(Ordering::Relaxed)) {
            feed_err = Some("cancelled".to_string());
            break;
        }
        let img = bgra_to_rgba8_img(&frame.bgra, frame.row_pitch, cfg.width, cfg.height);
        let pts_sec = (frame.frame_idx as f64) * cs_sec;
        if let Err(e) = collector.add_frame_rgba(frame.frame_idx as usize, img, pts_sec) {
            feed_err = Some(format!("gifski add_frame_rgba failed: {e}"));
            break;
        }
        frames_encoded += 1;
    }

    drop(collector);

    let write_res = writer_handle
        .join()
        .map_err(|_| "gifski writer thread panicked".to_string())?;

    if let Some(err) = feed_err {
        return Err(err);
    }
    write_res?;

    let bytes_written = std::fs::metadata(&cfg.output_path)
        .map(|m| m.len())
        .unwrap_or(0);
    Ok(GifEncodeResult {
        frames_encoded,
        bytes_written,
    })
}

pub fn parse_gif_frame_delays_cs(bytes: &[u8]) -> Result<Vec<u16>, String> {
    if bytes.len() < 13 || (&bytes[0..6] != b"GIF89a" && &bytes[0..6] != b"GIF87a") {
        return Err("not a valid GIF header".to_string());
    }
    let packed = bytes[10];
    let mut pos = 13usize;
    if (packed & 0x80) != 0 {
        let gct_size = 3 * (1usize << ((packed & 0x07) + 1));
        pos = pos.saturating_add(gct_size);
    }

    let mut delays = Vec::new();
    let mut pending_delay: Option<u16> = None;

    while pos < bytes.len() {
        match bytes[pos] {
            0x3B => break,
            0x21 => {
                if pos + 2 >= bytes.len() {
                    break;
                }
                let label = bytes[pos + 1];
                pos += 2;
                if label == 0xF9 && pos + 5 <= bytes.len() && bytes[pos] == 4 {
                    let delay = u16::from_le_bytes([bytes[pos + 2], bytes[pos + 3]]);
                    pending_delay = Some(delay);
                }

                while pos < bytes.len() {
                    let sub_len = bytes[pos] as usize;
                    pos += 1;
                    if sub_len == 0 {
                        break;
                    }
                    pos = pos.saturating_add(sub_len);
                }
            }
            0x2C => {
                if pos + 10 > bytes.len() {
                    break;
                }
                let img_packed = bytes[pos + 9];
                pos += 10;
                if (img_packed & 0x80) != 0 {
                    let lct_size = 3 * (1usize << ((img_packed & 0x07) + 1));
                    pos = pos.saturating_add(lct_size);
                }

                if pos >= bytes.len() {
                    break;
                }
                pos += 1;
                while pos < bytes.len() {
                    let sub_len = bytes[pos] as usize;
                    pos += 1;
                    if sub_len == 0 {
                        break;
                    }
                    pos = pos.saturating_add(sub_len);
                }
                delays.push(pending_delay.take().unwrap_or(0));
            }
            other => {
                return Err(format!(
                    "unexpected GIF block marker 0x{other:02X} at {pos}"
                ));
            }
        }
    }

    Ok(delays)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gif_schedule_accumulates_centisecond_timestamps_within_one_frame() {
        let edits = vec![
            EditRange {
                src_in_us: 100_000,
                src_out_us: 600_000,
            },
            EditRange {
                src_in_us: 1_000_000,
                src_out_us: 1_500_000,
            },
        ];

        for fps in GifFps::ALL {
            let sched = GifFrameSchedule::from_edits(&edits, 2_000_000, fps).unwrap();
            let gif_dur_us = sched.total_frames * fps.frame_duration_us();
            let diff_us = gif_dur_us.abs_diff(sched.total_duration_us);
            assert!(
                diff_us <= fps.frame_duration_us(),
                "fps={fps:?} diff_us={diff_us} exceeded 1 frame ({})",
                fps.frame_duration_us()
            );
            assert_eq!(sched.source_time_us_for_frame(0), 100_000);
        }

        assert_eq!(
            GifFrameSchedule::from_edits(&edits, 2_000_000, GifFps::Fps50)
                .unwrap()
                .total_frames,
            50
        );
        assert_eq!(
            GifFrameSchedule::from_edits(&edits, 2_000_000, GifFps::Fps33)
                .unwrap()
                .total_frames,
            33
        );
        assert_eq!(
            GifFrameSchedule::from_edits(&edits, 2_000_000, GifFps::Fps25)
                .unwrap()
                .total_frames,
            25
        );
    }

    #[test]
    fn parse_gif_frame_delays_reads_gce_centiseconds() {
        let mut gif = Vec::new();
        gif.extend_from_slice(b"GIF89a");
        gif.extend_from_slice(&[1, 0, 1, 0, 0x00, 0, 0]);
        for delay_cs in [3u16, 4u16] {
            gif.extend_from_slice(&[0x21, 0xF9, 4, 0x00]);
            gif.extend_from_slice(&delay_cs.to_le_bytes());
            gif.extend_from_slice(&[0, 0]);

            gif.extend_from_slice(&[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0x00, 2, 0]);
        }
        gif.push(0x3B);
        assert_eq!(parse_gif_frame_delays_cs(&gif).unwrap(), vec![3, 4]);
    }
}
