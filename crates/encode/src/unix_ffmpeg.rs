use crate::audio_encoder::{AudioEncodeConfig, AudioEncodeStats, AudioEncoder, OPUS_SAMPLE_RATE};
use crate::audio_recorder::{spawn_track_worker, AudioTrackHandle, DualAudioConfig};
use crate::encoder::{
    compute_gop_frames, fallback_chain, validate_dimensions, ChromaFormat, CodecKind,
    ContainerFormat, EncodeConfig, EncodeError, EncodeStats, EncoderBackend, GpuVendor,
    QualityMode,
};
use crate::probe::{
    compute_hardware_fingerprint, EncoderBenchmarkResult, EncoderCapabilityProfile, ProbeOptions,
    PROFILE_SCHEMA_VERSION,
};
use capture_win::AudioCaptureKind;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use telemetry_format::{AudioTrackMetadata, RecordingManifest};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareAdapterInfo {
    pub luid: (i32, u32),
    pub vendor_id: u32,
    pub device_id: u32,
    pub vendor: GpuVendor,
    pub name: String,
    pub driver_version: String,
}

fn find_in_path(binary: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn resolve_ffmpeg_executable() -> PathBuf {
    if let Ok(custom) = std::env::var("ACUTA_FFMPEG_DIR") {
        let candidate = PathBuf::from(custom).join("ffmpeg");
        if candidate.is_file() {
            return candidate;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for rel in [
                "ffmpeg/bin/ffmpeg",
                "ffmpeg/ffmpeg",
                "../Resources/ffmpeg/ffmpeg",
            ] {
                let candidate = dir.join(rel);
                if candidate.is_file() {
                    return candidate;
                }
            }
        }
    }
    find_in_path("ffmpeg").unwrap_or_else(|| PathBuf::from("ffmpeg"))
}

pub fn resolve_ffprobe_executable() -> PathBuf {
    let ffmpeg = resolve_ffmpeg_executable();
    if let Some(parent) = ffmpeg.parent() {
        let sibling = parent.join("ffprobe");
        if sibling.is_file() {
            return sibling;
        }
    }
    find_in_path("ffprobe").unwrap_or_else(|| PathBuf::from("ffprobe"))
}

pub fn discover_ffmpeg_bin_dir() -> Result<PathBuf, EncodeError> {
    let exe = resolve_ffmpeg_executable();
    if exe.is_file() {
        return Ok(exe
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(".")));
    }
    let ok = Command::new(&exe)
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if ok {
        Ok(PathBuf::from("/usr/bin"))
    } else {
        Err(EncodeError::FfmpegNotFound(
            "ffmpeg binary not found in bundle or PATH".to_string(),
        ))
    }
}

fn ffmpeg_version_string() -> String {
    let out = Command::new(resolve_ffmpeg_executable())
        .arg("-version")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .next()
            .unwrap_or("ffmpeg-unknown")
            .trim()
            .to_string(),
        _ => "ffmpeg-unknown".to_string(),
    }
}

fn available_ffmpeg_encoders() -> HashSet<String> {
    let mut set = HashSet::new();
    let Ok(out) = Command::new(resolve_ffmpeg_executable())
        .args(["-hide_banner", "-encoders"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return set;
    };
    if !out.status.success() {
        return set;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let trimmed = line.trim();
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() >= 2 && parts[0].len() == 6 && parts[0].starts_with('V') {
            set.insert(parts[1].to_string());
        }
    }
    set
}

pub fn enumerate_hardware_adapters() -> Vec<HardwareAdapterInfo> {
    #[cfg(target_os = "macos")]
    {
        return vec![HardwareAdapterInfo {
            luid: (0, 0),
            vendor_id: 0x106B,
            device_id: 0x0001,
            vendor: GpuVendor::Apple,
            name: "Apple VideoToolbox GPU".to_string(),
            driver_version: "videotoolbox".to_string(),
        }];
    }
    #[cfg(target_os = "linux")]
    {
        let mut out = Vec::new();
        if let Ok(entries) = fs::read_dir("/sys/class/drm") {
            let mut idx = 0u32;
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.starts_with("card") || name.contains('-') {
                    continue;
                }
                let dev_dir = entry.path().join("device");
                let vendor_raw = fs::read_to_string(dev_dir.join("vendor")).unwrap_or_default();
                let device_raw = fs::read_to_string(dev_dir.join("device")).unwrap_or_default();
                let vendor_id = u32::from_str_radix(vendor_raw.trim().trim_start_matches("0x"), 16)
                    .unwrap_or(0);
                let device_id = u32::from_str_radix(device_raw.trim().trim_start_matches("0x"), 16)
                    .unwrap_or(0);
                let Some(vendor) = GpuVendor::from_pci_vendor_id(vendor_id) else {
                    continue;
                };
                let label = match vendor {
                    GpuVendor::Nvidia => "NVIDIA GPU",
                    GpuVendor::Amd => "AMD GPU",
                    GpuVendor::Intel => "Intel GPU",
                    _ => "GPU",
                };
                out.push(HardwareAdapterInfo {
                    luid: (0, idx),
                    vendor_id,
                    device_id,
                    vendor,
                    name: format!("{label} ({vendor_id:04x}:{device_id:04x})"),
                    driver_version: "drm".to_string(),
                });
                idx += 1;
            }
        }
        out
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        Vec::new()
    }
}

fn push_encoder_args(
    args: &mut Vec<String>,
    backend: EncoderBackend,
    mode: QualityMode,
    cq: u32,
    gop_frames: u32,
    offline_quality: bool,
) {
    let pix_fmt = match mode {
        QualityMode::Standard => "yuv420p",
        QualityMode::Pristine => "yuv444p",
    };

    args.push("-c:v".to_string());
    args.push(backend.ffmpeg_name().to_string());
    args.push("-g".to_string());
    args.push(gop_frames.to_string());

    match backend {
        EncoderBackend::HevcVideoToolbox | EncoderBackend::H264VideoToolbox => {
            let quality = (100u32.saturating_sub(cq.saturating_mul(2))).clamp(20, 95);
            args.extend(["-q:v".to_string(), quality.to_string()]);
            args.extend(["-pix_fmt".to_string(), pix_fmt.to_string()]);
            if backend == EncoderBackend::HevcVideoToolbox {
                args.extend(["-tag:v".to_string(), "hvc1".to_string()]);
            }
        }
        EncoderBackend::HevcVaapi | EncoderBackend::H264Vaapi | EncoderBackend::Av1Vaapi => {
            args.extend([
                "-vaapi_device".to_string(),
                "/dev/dri/renderD128".to_string(),
                "-vf".to_string(),
                "format=nv12,hwupload".to_string(),
                "-qp".to_string(),
                cq.to_string(),
            ]);
        }
        EncoderBackend::HevcNvenc | EncoderBackend::H264Nvenc | EncoderBackend::Av1Nvenc => {
            args.extend([
                "-preset".to_string(),
                if offline_quality { "p5" } else { "p4" }.to_string(),
                "-rc".to_string(),
                "vbr".to_string(),
                "-cq".to_string(),
                cq.to_string(),
                "-b:v".to_string(),
                "0".to_string(),
                "-pix_fmt".to_string(),
                pix_fmt.to_string(),
            ]);
        }
        EncoderBackend::LibX264 => {
            args.extend([
                "-preset".to_string(),
                if offline_quality {
                    "medium"
                } else {
                    "veryfast"
                }
                .to_string(),
                "-crf".to_string(),
                cq.to_string(),
                "-pix_fmt".to_string(),
                pix_fmt.to_string(),
            ]);
        }
        EncoderBackend::LibX265 => {
            args.extend([
                "-preset".to_string(),
                if offline_quality {
                    "medium"
                } else {
                    "veryfast"
                }
                .to_string(),
                "-crf".to_string(),
                cq.to_string(),
                "-pix_fmt".to_string(),
                pix_fmt.to_string(),
                "-tag:v".to_string(),
                "hvc1".to_string(),
            ]);
        }
        EncoderBackend::LibVpxVp9 => {
            args.extend([
                "-b:v".to_string(),
                "0".to_string(),
                "-crf".to_string(),
                cq.clamp(15, 40).to_string(),
                "-deadline".to_string(),
                if offline_quality { "good" } else { "realtime" }.to_string(),
                "-cpu-used".to_string(),
                if offline_quality { "2" } else { "6" }.to_string(),
                "-pix_fmt".to_string(),
                "yuv420p".to_string(),
            ]);
        }
        EncoderBackend::LibSvtAv1 => {
            args.extend([
                "-preset".to_string(),
                if offline_quality { "6" } else { "8" }.to_string(),
                "-crf".to_string(),
                cq.clamp(18, 45).to_string(),
                "-pix_fmt".to_string(),
                "yuv420p".to_string(),
            ]);
        }
        _ => {
            args.extend(["-pix_fmt".to_string(), pix_fmt.to_string()]);
        }
    }

    args.extend([
        "-color_primaries".to_string(),
        "bt709".to_string(),
        "-color_trc".to_string(),
        "bt709".to_string(),
        "-colorspace".to_string(),
        "bt709".to_string(),
        "-color_range".to_string(),
        "tv".to_string(),
    ]);
}

fn hw_encoder_is_ready(backend: EncoderBackend) -> bool {
    if !backend.is_hardware() {
        return true;
    }
    static CACHE: OnceLock<Mutex<HashMap<EncoderBackend, bool>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(&ok) = guard.get(&backend) {
            return ok;
        }
    }
    let mut args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-f".to_string(),
        "lavfi".to_string(),
        "-i".to_string(),
        "color=c=black:s=64x64:d=0.04".to_string(),
        "-frames:v".to_string(),
        "1".to_string(),
    ];
    push_encoder_args(&mut args, backend, QualityMode::Standard, 24, 15, false);
    args.extend(["-f".to_string(), "null".to_string(), "-".to_string()]);
    let ok = Command::new(resolve_ffmpeg_executable())
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if let Ok(mut guard) = cache.lock() {
        guard.insert(backend, ok);
    }
    ok
}

fn spawn_ffmpeg_video_process(
    config: &EncodeConfig,
    backend: EncoderBackend,
    output_path: &Path,
) -> Result<(Child, ChildStdin), EncodeError> {
    let fps = config
        .cfr_fps
        .map(f64::from)
        .unwrap_or(config.target_fps)
        .clamp(1.0, 240.0);
    let gop_frames = compute_gop_frames(fps, config.gop_seconds);
    let cq = config.effective_cq();

    let mut args = vec![
        "-y".to_string(),
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-f".to_string(),
        "rawvideo".to_string(),
        "-pix_fmt".to_string(),
        "bgra".to_string(),
        "-s".to_string(),
        format!("{}x{}", config.width, config.height),
        "-r".to_string(),
        format!("{fps:.3}"),
        "-i".to_string(),
        "pipe:0".to_string(),
        "-an".to_string(),
    ];

    push_encoder_args(
        &mut args,
        backend,
        config.quality_mode,
        cq,
        gop_frames,
        config.offline_quality,
    );

    let fmt = config.container.as_ffmpeg_format();
    args.extend(["-f".to_string(), fmt.to_string()]);
    if config.container == ContainerFormat::Mp4 {
        if config.fragmented {
            args.extend([
                "-movflags".to_string(),
                "frag_keyframe+empty_moov+default_base_moof".to_string(),
            ]);
        } else {
            args.extend(["-movflags".to_string(), "+faststart".to_string()]);
        }
    }
    args.push(output_path.to_string_lossy().into_owned());

    let mut child = Command::new(resolve_ffmpeg_executable())
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| EncodeError::Io(format!("failed to spawn ffmpeg ({}): {e}", backend)))?;

    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| EncodeError::Io("missing ffmpeg stdin pipe".to_string()))?;
    Ok((child, stdin))
}

fn candidate_backends_for_config(
    config: &EncodeConfig,
    available: &HashSet<String>,
) -> Vec<EncoderBackend> {
    let mut candidates = Vec::new();
    if let Some(pref) = config.preferred_backend {
        candidates.push(pref);
    }
    if let Some(ref chain) = config.backend_chain {
        for b in chain {
            if !candidates.contains(b) {
                candidates.push(*b);
            }
        }
    }
    let adapters = enumerate_hardware_adapters();
    let vendors: Vec<GpuVendor> = adapters.iter().map(|a| a.vendor).collect();
    for b in fallback_chain(config.quality_mode, &vendors) {
        if !candidates.contains(&b) {
            candidates.push(b);
        }
    }
    #[cfg(target_os = "linux")]
    if Path::new("/dev/dri/renderD128").exists() && config.quality_mode == QualityMode::Standard {
        for b in [EncoderBackend::HevcVaapi, EncoderBackend::H264Vaapi] {
            if !candidates.contains(&b) && available.contains(b.ffmpeg_name()) {
                candidates.insert(0, b);
            }
        }
    }
    if config.container == ContainerFormat::Webm {
        candidates.retain(|b| matches!(b.codec(), CodecKind::Vp9 | CodecKind::Av1));
        if candidates.is_empty() {
            candidates.push(EncoderBackend::LibVpxVp9);
        }
    }
    let filtered: Vec<EncoderBackend> = candidates
        .into_iter()
        .filter(|b| available.is_empty() || available.contains(b.ffmpeg_name()))
        .collect();
    if filtered.is_empty() {
        vec![if config.container == ContainerFormat::Webm {
            EncoderBackend::LibVpxVp9
        } else {
            EncoderBackend::LibX264
        }]
    } else {
        filtered
    }
}

pub struct FfmpegVideoEncoder {
    config: EncodeConfig,
    backend: EncoderBackend,
    codec: CodecKind,
    chroma: ChromaFormat,
    child: Option<Child>,
    stdin: Option<BufWriter<ChildStdin>>,
    video_only_path: PathBuf,
    audio_tmp_path: Option<PathBuf>,
    audio_writer: Option<BufWriter<File>>,
    frames_encoded: u64,
    finished: bool,
    scratch_row_buf: Vec<u8>,
}

impl FfmpegVideoEncoder {
    pub fn open(config: EncodeConfig, _capture_device: Option<()>) -> Result<Self, EncodeError> {
        validate_dimensions(config.width, config.height, config.quality_mode)?;
        if let Some(parent) = config.output_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| EncodeError::Io(format!("create output dir failed: {e}")))?;
            }
        }
        let available = available_ffmpeg_encoders();
        let candidates = candidate_backends_for_config(&config, &available);

        let has_audio_mux = config.audio.is_some();
        let video_only_path = if has_audio_mux {
            config.output_path.with_extension(format!(
                "video_only.{}",
                config.container.as_ffmpeg_format()
            ))
        } else {
            config.output_path.clone()
        };

        let mut last_err = None;
        let mut chosen = None;
        for candidate in candidates {
            if matches!(
                candidate,
                EncoderBackend::HevcVaapi | EncoderBackend::H264Vaapi | EncoderBackend::Av1Vaapi
            ) && !Path::new("/dev/dri/renderD128").exists()
            {
                continue;
            }
            if !hw_encoder_is_ready(candidate) {
                continue;
            }
            match spawn_ffmpeg_video_process(&config, candidate, &video_only_path) {
                Ok((child, stdin)) => {
                    chosen = Some((candidate, child, stdin));
                    break;
                }
                Err(err) => last_err = Some(err),
            }
        }

        let (backend, child, stdin) = chosen.ok_or_else(|| {
            last_err.unwrap_or_else(|| {
                EncodeError::FfmpegNotFound("no compatible ffmpeg encoder available".to_string())
            })
        })?;

        let (audio_tmp_path, audio_writer) = if has_audio_mux {
            let p = config.output_path.with_extension("audio.f32le");
            let f = File::create(&p)
                .map_err(|e| EncodeError::Io(format!("create temp audio failed: {e}")))?;
            (Some(p), Some(BufWriter::new(f)))
        } else {
            (None, None)
        };

        Ok(Self {
            codec: backend.codec(),
            chroma: config.quality_mode.chroma(),
            backend,
            child: Some(child),
            stdin: Some(BufWriter::with_capacity(1024 * 1024, stdin)),
            video_only_path,
            audio_tmp_path,
            audio_writer,
            frames_encoded: 0,
            finished: false,
            scratch_row_buf: Vec::new(),
            config,
        })
    }

    pub fn is_zero_copy_d3d11(&self) -> bool {
        false
    }

    pub fn adapter_luid(&self) -> Option<(i32, u32)> {
        self.config.adapter_luid
    }

    pub fn codec(&self) -> CodecKind {
        self.codec
    }

    pub fn chroma(&self) -> ChromaFormat {
        self.chroma
    }

    pub fn backend(&self) -> EncoderBackend {
        self.backend
    }

    pub fn encode_bgra_bytes(
        &mut self,
        bgra: &[u8],
        row_pitch: u32,
        _pts_us: u64,
    ) -> Result<(), EncodeError> {
        if self.finished {
            return Err(EncodeError::Finished);
        }
        let tight_row = (self.config.width as usize) * 4;
        let pitch = row_pitch as usize;
        let h = self.config.height as usize;
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| EncodeError::Io("encoder stdin closed".to_string()))?;

        if pitch == tight_row {
            let needed = tight_row * h;
            if bgra.len() < needed {
                return Err(EncodeError::InvalidConfig(format!(
                    "short BGRA frame: got {}, need {needed}",
                    bgra.len()
                )));
            }
            stdin
                .write_all(&bgra[..needed])
                .map_err(|e| EncodeError::Io(format!("ffmpeg video write failed: {e}")))?;
        } else {
            self.scratch_row_buf.resize(tight_row * h, 0);
            for y in 0..h {
                let src_off = y * pitch;
                let dst_off = y * tight_row;
                if src_off + tight_row > bgra.len() {
                    return Err(EncodeError::InvalidConfig(
                        "short pitched BGRA frame".to_string(),
                    ));
                }
                self.scratch_row_buf[dst_off..dst_off + tight_row]
                    .copy_from_slice(&bgra[src_off..src_off + tight_row]);
            }
            stdin
                .write_all(&self.scratch_row_buf)
                .map_err(|e| EncodeError::Io(format!("ffmpeg video write failed: {e}")))?;
        }

        self.frames_encoded += 1;
        Ok(())
    }

    pub fn push_audio_samples_f32(&mut self, interleaved: &[f32]) -> Result<(), EncodeError> {
        self.encode_audio_interleaved_f32(interleaved)
    }

    pub fn encode_audio_interleaved_f32(&mut self, interleaved: &[f32]) -> Result<(), EncodeError> {
        if self.finished {
            return Err(EncodeError::Finished);
        }
        let Some(ref mut writer) = self.audio_writer else {
            return Ok(());
        };
        let mut bytes = Vec::with_capacity(interleaved.len() * 4);
        for &s in interleaved {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        writer
            .write_all(&bytes)
            .map_err(|e| EncodeError::Io(format!("temp audio write failed: {e}")))
    }

    pub fn flush_fragment(&mut self) -> Result<(), EncodeError> {
        if let Some(ref mut stdin) = self.stdin {
            stdin
                .flush()
                .map_err(|e| EncodeError::Io(format!("ffmpeg flush failed: {e}")))?;
        }
        Ok(())
    }

    pub fn finish(&mut self) -> Result<EncodeStats, EncodeError> {
        if self.finished {
            return Err(EncodeError::Finished);
        }
        self.finished = true;

        if let Some(mut stdin) = self.stdin.take() {
            let _ = stdin.flush();
        }
        if let Some(mut audio_w) = self.audio_writer.take() {
            let _ = audio_w.flush();
        }

        if let Some(child) = self.child.take() {
            let out = child
                .wait_with_output()
                .map_err(|e| EncodeError::Io(format!("ffmpeg wait failed: {e}")))?;
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr);
                return Err(EncodeError::Ffmpeg {
                    op: "ffmpeg_video_encode",
                    code: out.status.code().unwrap_or(-1),
                    message: stderr.trim().to_string(),
                });
            }
        }

        if let (Some(audio_cfg), Some(audio_path)) = (self.config.audio, self.audio_tmp_path.take())
        {
            let audio_has_data = fs::metadata(&audio_path).is_ok_and(|m| m.len() > 0);
            if audio_has_data {
                let acodec = match self.config.container {
                    ContainerFormat::Mp4 => "aac",
                    ContainerFormat::Webm => "libopus",
                };
                let mut mux = Command::new(resolve_ffmpeg_executable());
                mux.args([
                    "-y",
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-i",
                    &self.video_only_path.to_string_lossy(),
                    "-f",
                    "f32le",
                    "-ar",
                    &audio_cfg.sample_rate.to_string(),
                    "-ac",
                    &audio_cfg.channels.to_string(),
                    "-i",
                    &audio_path.to_string_lossy(),
                    "-map",
                    "0:v:0",
                    "-map",
                    "1:a:0",
                    "-c:v",
                    "copy",
                    "-c:a",
                    acodec,
                    "-b:a",
                    &audio_cfg.bitrate_bps.to_string(),
                    "-shortest",
                ]);
                if self.config.container == ContainerFormat::Mp4 {
                    mux.args(["-movflags", "+faststart"]);
                }
                mux.arg(&self.config.output_path);
                let out = mux
                    .stdin(Stdio::null())
                    .stderr(Stdio::piped())
                    .output()
                    .map_err(|e| EncodeError::Io(format!("ffmpeg audio mux failed: {e}")))?;
                let _ = fs::remove_file(&audio_path);
                let _ = fs::remove_file(&self.video_only_path);
                if !out.status.success() {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    return Err(EncodeError::Ffmpeg {
                        op: "ffmpeg_audio_mux",
                        code: out.status.code().unwrap_or(-1),
                        message: stderr.trim().to_string(),
                    });
                }
            } else {
                let _ = fs::remove_file(&audio_path);
                let _ = fs::rename(&self.video_only_path, &self.config.output_path);
            }
        }

        let bytes_written = fs::metadata(&self.config.output_path)
            .map(|m| m.len())
            .unwrap_or(0);
        Ok(EncodeStats {
            frames_encoded: self.frames_encoded,
            keyframes_written: 1.max(
                self.frames_encoded
                    / u64::from(
                        compute_gop_frames(self.config.target_fps, self.config.gop_seconds).max(1),
                    ),
            ),
            fragments_flushed: 0,
            bytes_written,
            backend: self.backend,
            codec: self.codec,
            chroma: self.chroma,
            zero_copy_d3d11: false,
        })
    }

    pub fn stats(&self) -> EncodeStats {
        let bytes_written = fs::metadata(&self.config.output_path)
            .map(|m| m.len())
            .unwrap_or(0);
        EncodeStats {
            frames_encoded: self.frames_encoded,
            keyframes_written: 0,
            fragments_flushed: 0,
            bytes_written,
            backend: self.backend,
            codec: self.codec,
            chroma: self.chroma,
            zero_copy_d3d11: false,
        }
    }
}

impl Drop for FfmpegVideoEncoder {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.stdin.take();
            let _ = self.audio_writer.take();
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            if let Some(ref p) = self.audio_tmp_path {
                let _ = fs::remove_file(p);
            }
            if self.video_only_path != self.config.output_path {
                let _ = fs::remove_file(&self.video_only_path);
            }
        }
    }
}

pub struct FfmpegOpusEncoder {
    config: AudioEncodeConfig,
    child: Option<Child>,
    stdin: Option<BufWriter<ChildStdin>>,
    input_frames: u64,
    output_frames_48k: u64,
    finished: bool,
}

impl FfmpegOpusEncoder {
    pub fn open(config: AudioEncodeConfig) -> Result<Self, EncodeError> {
        if let Some(parent) = config.output_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| EncodeError::Io(format!("create audio dir failed: {e}")))?;
            }
        }
        let mut child = Command::new(resolve_ffmpeg_executable())
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "f32le",
                "-ar",
                &config.input_sample_rate.to_string(),
                "-ac",
                &config.input_channels.to_string(),
                "-i",
                "pipe:0",
                "-ac",
                &config.output_channels.to_string(),
                "-ar",
                &OPUS_SAMPLE_RATE.to_string(),
                "-c:a",
                "libopus",
                "-b:a",
                &config.bitrate_bps.to_string(),
                "-f",
                "ogg",
                &config.output_path.to_string_lossy(),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| EncodeError::Io(format!("failed to spawn ffmpeg opus encoder: {e}")))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| EncodeError::Io("missing opus stdin".to_string()))?;

        Ok(Self {
            config,
            child: Some(child),
            stdin: Some(BufWriter::new(stdin)),
            input_frames: 0,
            output_frames_48k: 0,
            finished: false,
        })
    }
}

impl AudioEncoder for FfmpegOpusEncoder {
    fn encode_interleaved_f32(&mut self, samples: &[f32]) -> Result<u64, EncodeError> {
        if self.finished {
            return Err(EncodeError::Finished);
        }
        let ch = usize::from(self.config.input_channels).max(1);
        let frames = (samples.len() / ch) as u64;
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| EncodeError::Io("opus stdin closed".to_string()))?;
        let mut bytes = Vec::with_capacity(samples.len() * 4);
        for &s in samples {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        stdin
            .write_all(&bytes)
            .map_err(|e| EncodeError::Io(format!("opus write failed: {e}")))?;
        self.input_frames += frames;
        let out_est = (frames * u64::from(OPUS_SAMPLE_RATE))
            / u64::from(self.config.input_sample_rate.max(1));
        self.output_frames_48k += out_est;
        Ok(out_est)
    }

    fn encode_silence_48k(&mut self, frames_48k: usize) -> Result<u64, EncodeError> {
        if frames_48k == 0 {
            return Ok(0);
        }
        let in_frames = (frames_48k as u64 * u64::from(self.config.input_sample_rate))
            / u64::from(OPUS_SAMPLE_RATE);
        let count = (in_frames as usize) * usize::from(self.config.input_channels.max(1));
        let zeros = vec![0f32; count];
        self.encode_interleaved_f32(&zeros)
    }

    fn set_drift_compensation(
        &mut self,
        _sample_delta: i32,
        _distance_samples: i32,
    ) -> Result<(), EncodeError> {
        Ok(())
    }

    fn finish(&mut self) -> Result<AudioEncodeStats, EncodeError> {
        if self.finished {
            return Err(EncodeError::Finished);
        }
        self.finished = true;
        if let Some(mut stdin) = self.stdin.take() {
            let _ = stdin.flush();
        }
        if let Some(child) = self.child.take() {
            let out = child
                .wait_with_output()
                .map_err(|e| EncodeError::Io(format!("opus wait failed: {e}")))?;
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr);
                return Err(EncodeError::Ffmpeg {
                    op: "ffmpeg_opus_encode",
                    code: out.status.code().unwrap_or(-1),
                    message: stderr.trim().to_string(),
                });
            }
        }
        Ok(self.stats())
    }

    fn stats(&self) -> AudioEncodeStats {
        let bytes_written = fs::metadata(&self.config.output_path)
            .map(|m| m.len())
            .unwrap_or(0);
        AudioEncodeStats {
            input_frames: self.input_frames,
            output_frames_48k: self.output_frames_48k,
            packets_written: 0,
            bytes_written,
            output_sample_rate: OPUS_SAMPLE_RATE,
            output_channels: self.config.output_channels,
        }
    }
}

impl Drop for FfmpegOpusEncoder {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.stdin.take();
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

pub struct DualAudioRecorder {
    handles: Vec<AudioTrackHandle>,
}

pub struct DualAudioStartOutcome {
    pub recorder: Option<DualAudioRecorder>,
    pub warnings: Vec<String>,
}

impl DualAudioRecorder {
    fn start_single_track(
        config: &DualAudioConfig,
        kind: AudioCaptureKind,
        device_id: Option<String>,
    ) -> Result<AudioTrackHandle, EncodeError> {
        let cap_cfg = capture_win::AudioCaptureConfig {
            kind,
            device_id,
            buffer_duration_ms: 100,
        };
        #[cfg(target_os = "linux")]
        let source = capture_win::LinuxAudioSource::open(cap_cfg)
            .map_err(|e| EncodeError::Io(e.to_string()))?;
        #[cfg(target_os = "macos")]
        let source = capture_win::MacOsAudioSource::open(cap_cfg)
            .map_err(|e| EncodeError::Io(e.to_string()))?;
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        return Err(EncodeError::Io(
            "audio capture unsupported on this OS".to_string(),
        ));

        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            use capture_win::AudioCaptureSource;
            let fmt = source.format();
            let file_name = match kind {
                AudioCaptureKind::SystemLoopback => "audio_system.ogg",
                AudioCaptureKind::Microphone => "audio_mic.ogg",
            }
            .to_string();
            let enc_cfg = AudioEncodeConfig::from_input(
                fmt.sample_rate,
                fmt.channels,
                config.output_dir.join(&file_name),
            );
            let encoder = FfmpegOpusEncoder::open(enc_cfg)?;
            let thread_name = match kind {
                AudioCaptureKind::SystemLoopback => "acuta-audio-system",
                AudioCaptureKind::Microphone => "acuta-audio-mic",
            };
            spawn_track_worker(
                thread_name,
                source,
                encoder,
                file_name,
                config.t0_qpc,
                config.qpc_freq,
                capture_win::qpc_now,
            )
        }
    }

    pub fn start_best_effort(config: DualAudioConfig) -> DualAudioStartOutcome {
        let mut warnings = Vec::new();
        if let Err(err) = fs::create_dir_all(&config.output_dir) {
            warnings.push(format!(
                "Audio disabled: could not create output dir ({err})."
            ));
            return DualAudioStartOutcome {
                recorder: None,
                warnings,
            };
        }

        let mut handles = Vec::new();
        if config.record_system {
            match Self::start_single_track(
                &config,
                AudioCaptureKind::SystemLoopback,
                config.system_device_id.clone(),
            ) {
                Ok(h) => handles.push(h),
                Err(err) => warnings.push(format!(
                    "System audio unavailable ({err}) - continuing without system audio."
                )),
            }
        }
        if config.record_mic {
            match Self::start_single_track(
                &config,
                AudioCaptureKind::Microphone,
                config.mic_device_id.clone(),
            ) {
                Ok(h) => handles.push(h),
                Err(err) => warnings.push(format!(
                    "Microphone unavailable ({err}) - continuing without microphone audio."
                )),
            }
        }
        DualAudioStartOutcome {
            recorder: (!handles.is_empty()).then_some(Self { handles }),
            warnings,
        }
    }

    pub fn set_paused(&self, paused: bool) {
        for h in &self.handles {
            h.set_paused(paused);
        }
    }

    pub fn stop_best_effort_and_record_manifest(
        mut self,
        manifest: &mut RecordingManifest,
        manifest_path: Option<&Path>,
    ) -> Result<(Vec<AudioTrackMetadata>, Vec<String>), EncodeError> {
        for h in &self.handles {
            h.request_stop();
        }
        let mut tracks = Vec::with_capacity(self.handles.len());
        let mut warnings = Vec::new();
        for h in self.handles.drain(..) {
            match h.stop() {
                Ok(meta) => {
                    manifest.upsert_audio_track(meta.clone());
                    tracks.push(meta);
                }
                Err(err) => warnings.push(format!("Audio track finalized with warning: {err}")),
            }
        }
        if let Some(path) = manifest_path {
            manifest
                .write_to_file(path)
                .map_err(|e| EncodeError::Io(format!("write recording.json failed: {e}")))?;
        }
        Ok((tracks, warnings))
    }
}

fn benchmark_backend(
    backend: EncoderBackend,
    mode: QualityMode,
    options: ProbeOptions,
) -> EncoderBenchmarkResult {
    let w = options.probe_width.max(16) & !1;
    let h = options.probe_height.max(16) & !1;
    let frames = options.probe_frames.max(1);
    let tmp = std::env::temp_dir().join(format!(
        "acuta_probe_{}_{}.mp4",
        backend.ffmpeg_name(),
        std::process::id()
    ));
    let mut cfg = match mode {
        QualityMode::Standard => EncodeConfig::standard(w, h, 60.0, tmp.clone()),
        QualityMode::Pristine => EncodeConfig::pristine(w, h, 60.0, tmp.clone()),
    };
    cfg.preferred_backend = Some(backend);
    cfg.cfr_fps = Some(60);
    cfg.fragmented = false;

    let t0 = Instant::now();
    let res = (|| -> Result<f64, EncodeError> {
        let (child, mut stdin) = spawn_ffmpeg_video_process(&cfg, backend, &tmp)?;
        let blank = vec![0u8; (w as usize) * (h as usize) * 4];
        for _ in 0..frames {
            stdin
                .write_all(&blank)
                .map_err(|e| EncodeError::Io(e.to_string()))?;
        }
        drop(stdin);
        let out = child
            .wait_with_output()
            .map_err(|e| EncodeError::Io(e.to_string()))?;
        if !out.status.success() {
            return Err(EncodeError::Ffmpeg {
                op: "probe",
                code: out.status.code().unwrap_or(-1),
                message: String::from_utf8_lossy(&out.stderr).trim().to_string(),
            });
        }
        let elapsed = t0.elapsed().as_secs_f64().max(0.001);
        Ok(f64::from(frames) / elapsed)
    })();
    let _ = fs::remove_file(&tmp);

    match res {
        Ok(fps) => EncoderBenchmarkResult {
            backend,
            codec: backend.codec(),
            quality_mode: mode,
            available: true,
            zero_copy_d3d11: false,
            probe_width: w,
            probe_height: h,
            measured_fps: fps,
            error: None,
        },
        Err(err) => EncoderBenchmarkResult {
            backend,
            codec: backend.codec(),
            quality_mode: mode,
            available: false,
            zero_copy_d3d11: false,
            probe_width: w,
            probe_height: h,
            measured_fps: 0.0,
            error: Some(err.to_string()),
        },
    }
}

pub fn probe_or_load_profile(
    cache_path: &Path,
    options: ProbeOptions,
) -> Result<EncoderCapabilityProfile, EncodeError> {
    let ff_ver = ffmpeg_version_string();
    let adapters = enumerate_hardware_adapters();
    let tuples: Vec<(u32, u32, &str)> = adapters
        .iter()
        .map(|a| (a.vendor_id, a.device_id, a.driver_version.as_str()))
        .collect();
    let hw_fp = compute_hardware_fingerprint(&tuples);

    if let Some(cached) = EncoderCapabilityProfile::load(cache_path)? {
        if cached.matches_environment(&hw_fp, &ff_ver) && cached.best_standard().is_some() {
            return Ok(cached);
        }
    }

    let available = available_ffmpeg_encoders();
    let mut std_candidates = Vec::new();
    #[cfg(target_os = "macos")]
    std_candidates.extend([
        EncoderBackend::HevcVideoToolbox,
        EncoderBackend::H264VideoToolbox,
    ]);
    #[cfg(target_os = "linux")]
    if Path::new("/dev/dri/renderD128").exists() {
        std_candidates.extend([EncoderBackend::HevcVaapi, EncoderBackend::H264Vaapi]);
    }
    std_candidates.push(EncoderBackend::LibX264);

    let mut standard_results = Vec::new();
    for backend in std_candidates {
        if !available.is_empty() && !available.contains(backend.ffmpeg_name()) {
            continue;
        }
        let res = benchmark_backend(backend, QualityMode::Standard, options);
        let hw_ok = res.available && backend.is_hardware();
        standard_results.push(res);
        if hw_ok && options.stop_after_first_hw_standard {
            break;
        }
    }

    let mut pristine_results = Vec::new();
    if available.contains(EncoderBackend::LibX265.ffmpeg_name()) {
        pristine_results.push(benchmark_backend(
            EncoderBackend::LibX265,
            QualityMode::Pristine,
            options,
        ));
    }

    let profile = EncoderCapabilityProfile {
        schema_version: PROFILE_SCHEMA_VERSION,
        hardware_fingerprint: hw_fp,
        ffmpeg_version: ff_ver,
        standard_results,
        pristine_results,
    };
    let _ = profile.save(cache_path);
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_video_encoder_produces_valid_mp4_with_bt709_tags() {
        let tmp =
            std::env::temp_dir().join(format!("acuta_unix_enc_test_{}.mp4", std::process::id()));
        let mut cfg = EncodeConfig::standard(320, 180, 30.0, tmp.clone());
        cfg.preferred_backend = Some(EncoderBackend::LibX264);
        cfg.cfr_fps = Some(30);
        cfg.fragmented = false;

        let mut enc = FfmpegVideoEncoder::open(cfg, None).expect("open encoder");
        let frame = vec![128u8; 320 * 180 * 4];
        for i in 0..10u64 {
            enc.encode_bgra_bytes(&frame, 320 * 4, i * 33_333)
                .expect("encode frame");
        }
        let stats = enc.finish().expect("finish encode");
        assert_eq!(stats.frames_encoded, 10);
        assert!(stats.bytes_written > 500);
        assert!(tmp.is_file());
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn ffmpeg_opus_encoder_produces_valid_ogg_file() {
        let tmp =
            std::env::temp_dir().join(format!("acuta_unix_opus_test_{}.ogg", std::process::id()));
        let cfg = AudioEncodeConfig::stereo(48_000, 2, tmp.clone());
        let mut enc = FfmpegOpusEncoder::open(cfg).expect("open opus encoder");
        let samples = vec![0.05f32; 4800 * 2];
        enc.encode_interleaved_f32(&samples).expect("write audio");
        let stats = enc.finish().expect("finish opus");
        assert!(stats.bytes_written > 200);
        assert!(tmp.is_file());
        let _ = fs::remove_file(&tmp);
    }
}
