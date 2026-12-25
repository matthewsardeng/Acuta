#[cfg(target_os = "windows")]
use crate::encoder::{
    evaluate_throughput_budget, fallback_chain, CodecKind, EncodeConfig, EncodeError,
    EncoderBackend, GpuVendor, QualityMode, ThroughputAdvisory, VideoEncoder,
};
#[cfg(not(target_os = "windows"))]
use crate::encoder::{
    evaluate_throughput_budget, CodecKind, EncodeError, EncoderBackend, QualityMode,
    ThroughputAdvisory,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;
#[cfg(target_os = "windows")]
use std::time::Instant;

pub const PROFILE_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_PROBE_TIMEOUT_MS: u64 = 5_000;
pub const DEFAULT_PROBE_WIDTH: u32 = 1920;
pub const DEFAULT_PROBE_HEIGHT: u32 = 1080;
pub const DEFAULT_PROBE_FRAMES: u32 = 15;

#[derive(Debug, Clone, Copy)]
pub struct ProbeOptions {
    pub probe_width: u32,
    pub probe_height: u32,
    pub probe_frames: u32,
    pub per_encoder_timeout: Duration,

    pub stop_after_first_hw_standard: bool,
}

impl Default for ProbeOptions {
    fn default() -> Self {
        Self {
            probe_width: DEFAULT_PROBE_WIDTH,
            probe_height: DEFAULT_PROBE_HEIGHT,
            probe_frames: DEFAULT_PROBE_FRAMES,
            per_encoder_timeout: Duration::from_millis(DEFAULT_PROBE_TIMEOUT_MS),
            stop_after_first_hw_standard: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EncoderBenchmarkResult {
    pub backend: EncoderBackend,
    pub codec: CodecKind,
    pub quality_mode: QualityMode,
    pub available: bool,
    pub zero_copy_d3d11: bool,
    pub probe_width: u32,
    pub probe_height: u32,
    pub measured_fps: f64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EncoderCapabilityProfile {
    pub schema_version: u32,
    pub hardware_fingerprint: String,
    pub ffmpeg_version: String,
    pub standard_results: Vec<EncoderBenchmarkResult>,
    pub pristine_results: Vec<EncoderBenchmarkResult>,
}

impl EncoderCapabilityProfile {
    pub fn best_standard(&self) -> Option<&EncoderBenchmarkResult> {
        self.standard_results.iter().find(|r| r.available)
    }

    pub fn best_pristine(&self) -> Option<&EncoderBenchmarkResult> {
        self.pristine_results.iter().find(|r| r.available)
    }

    pub fn check_budget(
        &self,
        mode: QualityMode,
        width: u32,
        height: u32,
        target_fps: f64,
    ) -> Option<ThroughputAdvisory> {
        let best = match mode {
            QualityMode::Standard => self.best_standard()?,
            QualityMode::Pristine => self.best_pristine()?,
        };
        Some(evaluate_throughput_budget(
            best.probe_width,
            best.probe_height,
            best.measured_fps,
            width,
            height,
            target_fps,
        ))
    }

    pub fn matches_environment(&self, hardware_fingerprint: &str, ffmpeg_version: &str) -> bool {
        self.schema_version == PROFILE_SCHEMA_VERSION
            && self.hardware_fingerprint == hardware_fingerprint
            && self.ffmpeg_version == ffmpeg_version
    }

    pub fn save(&self, path: &Path) -> Result<(), EncodeError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| EncodeError::Io(format!("create profile dir failed: {e}")))?;
            }
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| EncodeError::Io(format!("serialize encoder profile failed: {e}")))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)
            .map_err(|e| EncodeError::Io(format!("write temp profile failed: {e}")))?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            EncodeError::Io(format!("rename profile cache failed: {e}"))
        })
    }

    pub fn load(path: &Path) -> Result<Option<Self>, EncodeError> {
        if !path.is_file() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(path)
            .map_err(|e| EncodeError::Io(format!("read encoder profile failed: {e}")))?;
        match serde_json::from_str::<Self>(&text) {
            Ok(profile) => Ok(Some(profile)),
            Err(_) => Ok(None),
        }
    }
}

pub fn default_profile_cache_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local_app_data)
            .join("Acuta")
            .join("encoder_profile.json");
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Caches")
            .join("Acuta")
            .join("encoder_profile.json");
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg)
                    .join("acuta")
                    .join("encoder_profile.json");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".cache")
                .join("acuta")
                .join("encoder_profile.json");
        }
    }
    std::env::temp_dir().join("acuta_encoder_profile.json")
}

pub fn compute_hardware_fingerprint(adapters: &[(u32, u32, &str)]) -> String {
    let mut entries: Vec<String> = adapters
        .iter()
        .map(|(v, d, drv)| format!("{v:04x}:{d:04x}:{drv}"))
        .collect();
    entries.sort();
    if entries.is_empty() {
        "software-only".to_string()
    } else {
        entries.join("|")
    }
}

#[cfg(target_os = "windows")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareEnvironment {
    pub fingerprint: String,
    pub vendors: Vec<GpuVendor>,
    pub vendor_luids: Vec<(GpuVendor, (i32, u32))>,
}

#[cfg(target_os = "windows")]
pub fn current_hardware_fingerprint() -> HardwareEnvironment {
    let adapters = crate::video_processor::enumerate_hardware_adapters();
    let tuples: Vec<(u32, u32, &str)> = adapters
        .iter()
        .map(|a| (a.vendor_id, a.device_id, a.driver_version.as_str()))
        .collect();
    let fingerprint = compute_hardware_fingerprint(&tuples);

    let mut vendors = Vec::new();
    let mut vendor_luids = Vec::new();
    for a in &adapters {
        if !vendors.contains(&a.vendor) {
            vendors.push(a.vendor);
            vendor_luids.push((a.vendor, a.luid));
        }
    }
    HardwareEnvironment {
        fingerprint,
        vendors,
        vendor_luids,
    }
}

#[cfg(target_os = "windows")]
pub fn probe_or_load_profile(
    cache_path: &Path,
    options: ProbeOptions,
) -> Result<EncoderCapabilityProfile, EncodeError> {
    let ff = crate::ffmpeg_ffi::FfmpegLib::load()?;
    let hw = current_hardware_fingerprint();

    if let Some(cached) = EncoderCapabilityProfile::load(cache_path)? {
        if cached.matches_environment(&hw.fingerprint, &ff.version_info)
            && cached.best_standard().is_some()
        {
            return Ok(cached);
        }
    }

    let profile = run_capability_probe(
        &hw.fingerprint,
        &ff.version_info,
        &hw.vendors,
        &hw.vendor_luids,
        options,
    );
    let _ = profile.save(cache_path);
    Ok(profile)
}

#[cfg(target_os = "windows")]
fn run_capability_probe(
    hw_fp: &str,
    ffmpeg_version: &str,
    vendors: &[GpuVendor],
    vendor_luids: &[(GpuVendor, (i32, u32))],
    options: ProbeOptions,
) -> EncoderCapabilityProfile {
    let mut standard_results = Vec::new();
    for backend in fallback_chain(QualityMode::Standard, vendors) {
        let luid = vendor_luids
            .iter()
            .find(|(v, _)| *v == backend.vendor())
            .map(|(_, l)| *l);
        let res = probe_single_backend_bounded(backend, QualityMode::Standard, luid, options);
        let succeeded_hw = res.available && backend.is_hardware();
        standard_results.push(res);
        if succeeded_hw && options.stop_after_first_hw_standard {
            break;
        }
    }

    let mut pristine_results = Vec::new();
    for backend in fallback_chain(QualityMode::Pristine, vendors) {
        if !backend.is_hardware() {
            continue;
        }
        let luid = vendor_luids
            .iter()
            .find(|(v, _)| *v == backend.vendor())
            .map(|(_, l)| *l);
        let res = probe_single_backend_bounded(backend, QualityMode::Pristine, luid, options);
        pristine_results.push(res);
    }

    EncoderCapabilityProfile {
        schema_version: PROFILE_SCHEMA_VERSION,
        hardware_fingerprint: hw_fp.to_string(),
        ffmpeg_version: ffmpeg_version.to_string(),
        standard_results,
        pristine_results,
    }
}

#[cfg(target_os = "windows")]
fn probe_single_backend_bounded(
    backend: EncoderBackend,
    mode: QualityMode,
    adapter_luid: Option<(i32, u32)>,
    options: ProbeOptions,
) -> EncoderBenchmarkResult {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let res = probe_single_backend_sync(backend, mode, adapter_luid, options);
        let _ = tx.send(res);
    });

    match rx.recv_timeout(options.per_encoder_timeout) {
        Ok(res) => res,
        Err(_) => EncoderBenchmarkResult {
            backend,
            codec: backend.codec(),
            quality_mode: mode,
            available: false,
            zero_copy_d3d11: false,
            probe_width: options.probe_width,
            probe_height: options.probe_height,
            measured_fps: 0.0,
            error: Some(
                EncodeError::ProbeTimeout {
                    backend,
                    timeout_ms: options.per_encoder_timeout.as_millis() as u64,
                }
                .to_string(),
            ),
        },
    }
}

#[cfg(target_os = "windows")]
fn probe_single_backend_sync(
    backend: EncoderBackend,
    mode: QualityMode,
    adapter_luid: Option<(i32, u32)>,
    options: ProbeOptions,
) -> EncoderBenchmarkResult {
    use windows::Win32::Graphics::Direct3D11::{
        ID3D11Texture2D, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
        D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

    let tmp_file = std::env::temp_dir().join(format!(
        "recorder_probe_{}_{}_{}.mp4",
        backend.ffmpeg_name(),
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));

    let mut cfg = match mode {
        QualityMode::Standard => EncodeConfig::standard(
            options.probe_width,
            options.probe_height,
            60.0,
            tmp_file.clone(),
        ),
        QualityMode::Pristine => EncodeConfig::pristine(
            options.probe_width,
            options.probe_height,
            60.0,
            tmp_file.clone(),
        ),
    };
    cfg.adapter_luid = adapter_luid;
    cfg.preferred_backend = Some(backend);

    let result = (|| -> Result<(f64, bool), EncodeError> {
        let mut enc = crate::ffmpeg_encoder::FfmpegVideoEncoder::open(cfg, None)?;
        let tex_desc = D3D11_TEXTURE2D_DESC {
            Width: options.probe_width,
            Height: options.probe_height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut tex: Option<ID3D11Texture2D> = None;
        unsafe {
            enc.device()
                .CreateTexture2D(&tex_desc, None, Some(&mut tex))
        }
        .map_err(|e| EncodeError::D3d11(format!("probe CreateTexture2D failed: {e}")))?;
        let tex = tex.ok_or_else(|| EncodeError::D3d11("null probe texture".into()))?;

        let frame_step_us = 16_667u64;
        let t0 = Instant::now();
        for i in 0..u64::from(options.probe_frames.max(1)) {
            enc.encode_frame(&tex, i * frame_step_us)?;
        }
        let stats = enc.finish()?;
        let elapsed = t0.elapsed().as_secs_f64().max(1e-6);
        let fps = (((stats.frames_encoded as f64) / elapsed) * 100.0).round() / 100.0;
        Ok((fps, stats.zero_copy_d3d11))
    })();

    let _ = std::fs::remove_file(&tmp_file);

    match result {
        Ok((measured_fps, zero_copy_d3d11)) => EncoderBenchmarkResult {
            backend,
            codec: backend.codec(),
            quality_mode: mode,
            available: true,
            zero_copy_d3d11,
            probe_width: options.probe_width,
            probe_height: options.probe_height,
            measured_fps,
            error: None,
        },
        Err(err) => EncoderBenchmarkResult {
            backend,
            codec: backend.codec(),
            quality_mode: mode,
            available: false,
            zero_copy_d3d11: false,
            probe_width: options.probe_width,
            probe_height: options.probe_height,
            measured_fps: 0.0,
            error: Some(err.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_fingerprint_is_order_independent_and_detects_driver_change() {
        let fp_a = compute_hardware_fingerprint(&[
            (0x10DE, 0x28A1, "32.0.16.1742"),
            (0x8086, 0xA7A0, "32.0.101.6733"),
        ]);
        let fp_b = compute_hardware_fingerprint(&[
            (0x8086, 0xA7A0, "32.0.101.6733"),
            (0x10DE, 0x28A1, "32.0.16.1742"),
        ]);
        let fp_updated_driver = compute_hardware_fingerprint(&[
            (0x10DE, 0x28A1, "32.0.16.9999"),
            (0x8086, 0xA7A0, "32.0.101.6733"),
        ]);
        assert_eq!(fp_a, fp_b);
        assert_ne!(fp_a, fp_updated_driver);
    }

    #[test]
    fn capability_profile_cache_round_trips_and_validates_environment() {
        let tmp = std::env::temp_dir().join(format!(
            "recorder_probe_cache_test_{}.json",
            std::process::id()
        ));
        let profile = EncoderCapabilityProfile {
            schema_version: PROFILE_SCHEMA_VERSION,
            hardware_fingerprint: "10de:28a1:32.0.16.1742".to_string(),
            ffmpeg_version: "8.0.1".to_string(),
            standard_results: vec![EncoderBenchmarkResult {
                backend: EncoderBackend::HevcNvenc,
                codec: CodecKind::Hevc,
                quality_mode: QualityMode::Standard,
                available: true,
                zero_copy_d3d11: true,
                probe_width: 2560,
                probe_height: 1440,
                measured_fps: 221.6,
                error: None,
            }],
            pristine_results: vec![EncoderBenchmarkResult {
                backend: EncoderBackend::HevcNvenc,
                codec: CodecKind::Hevc,
                quality_mode: QualityMode::Pristine,
                available: true,
                zero_copy_d3d11: false,
                probe_width: 2560,
                probe_height: 1440,
                measured_fps: 197.8,
                error: None,
            }],
        };

        profile.save(&tmp).expect("save profile");
        let loaded = EncoderCapabilityProfile::load(&tmp)
            .expect("load profile")
            .expect("profile should exist");
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(loaded, profile);
        assert!(loaded.matches_environment("10de:28a1:32.0.16.1742", "8.0.1"));
        assert!(!loaded.matches_environment("10de:28a1:32.0.16.9999", "8.0.1"));
        assert!(!loaded.matches_environment("10de:28a1:32.0.16.1742", "8.1.0"));

        let advisory_ok = loaded
            .check_budget(QualityMode::Standard, 2560, 1440, 144.0)
            .expect("advisory");
        assert!(advisory_ok.sustainable);

        let advisory_warn = loaded
            .check_budget(QualityMode::Standard, 3840, 2160, 240.0)
            .expect("advisory");
        assert!(!advisory_warn.sustainable);
        assert_eq!(advisory_warn.suggested_fps_cap, Some(60));
    }
}
