use crate::audio::{
    AudioCaptureConfig, AudioCaptureError, AudioCaptureKind, AudioCaptureSource, AudioDeviceInfo,
    AudioPacket, AudioPcmFormat, AudioStreamFormat, AUDIO_OUTPUT_SAMPLE_RATE,
};
use crate::clock::{qpc_freq, qpc_now, CapturedFrame};
use crate::display::{DisplayInfo, DisplayRefreshRate};
use crate::dpi::{PointPx, RectPx, STANDARD_DPI};
use crate::source::{
    CaptureConfig, CaptureError, CaptureMetadata, CaptureSource, CaptureStats, CaptureTarget,
    FrameMetadata, ResolvedBackend,
};
use crate::window::{WindowAvailability, WindowInfo};
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

fn refresh_rate_from_hz(hz: f64) -> DisplayRefreshRate {
    let clamped = if hz.is_finite() && hz > 1.0 { hz } else { 60.0 };
    DisplayRefreshRate {
        num: (clamped * 1000.0).round().max(1000.0) as u32,
        den: 1000,
    }
}

fn parse_hex_address(raw: &str) -> isize {
    let trimmed = raw.trim().trim_start_matches("0x").trim_start_matches("0X");
    isize::from_str_radix(trimmed, 16)
        .or_else(|_| usize::from_str_radix(trimmed, 16).map(|v| v as isize))
        .unwrap_or(0)
}

fn run_command_stdout(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

fn enumerate_displays_hyprland() -> Option<Vec<DisplayInfo>> {
    let json_text = run_command_stdout("hyprctl", &["monitors", "-j"])?;
    let val: serde_json::Value = serde_json::from_str(&json_text).ok()?;
    let arr = val.as_array()?;
    let mut out = Vec::with_capacity(arr.len());

    for (idx, m) in arr.iter().enumerate() {
        let id = m
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("monitor")
            .to_string();
        let desc = m
            .get("description")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&id)
            .to_string();
        let width = m.get("width").and_then(|v| v.as_u64()).unwrap_or(1920) as u32;
        let height = m.get("height").and_then(|v| v.as_u64()).unwrap_or(1080) as u32;
        let x = m.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let y = m.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let scale = m
            .get("scale")
            .and_then(|v| v.as_f64())
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(1.0);
        let hz = m
            .get("refreshRate")
            .and_then(|v| v.as_f64())
            .unwrap_or(60.0);
        let focused = m.get("focused").and_then(|v| v.as_bool()).unwrap_or(false);
        let reserved = m.get("reserved").and_then(|v| v.as_array());
        let (rl, rt, rr, rb) = if let Some(r) = reserved.filter(|r| r.len() == 4) {
            (
                r[0].as_i64().unwrap_or(0) as i32,
                r[1].as_i64().unwrap_or(0) as i32,
                r[2].as_i64().unwrap_or(0) as i32,
                r[3].as_i64().unwrap_or(0) as i32,
            )
        } else {
            (0, 0, 0, 0)
        };
        let bounds_px = RectPx {
            x,
            y,
            width,
            height,
        };
        let work_area_px = RectPx {
            x: x.saturating_add(rl),
            y: y.saturating_add(rt),
            width: width.saturating_sub((rl.max(0) + rr.max(0)) as u32).max(1),
            height: height.saturating_sub((rt.max(0) + rb.max(0)) as u32).max(1),
        };
        let refresh = refresh_rate_from_hz(hz);
        let monitor_id = m.get("id").and_then(|v| v.as_i64()).unwrap_or(idx as i64) as isize;
        let dpi = (f64::from(STANDARD_DPI) * scale).round().max(1.0) as u32;

        let mut supported_hz = vec![refresh];
        if let Some(modes) = m.get("availableModes").and_then(|v| v.as_array()) {
            for mode in modes.iter().filter_map(|v| v.as_str()) {
                if let Some((res, rate_part)) = mode.split_once('@') {
                    if let Some((mw, mh)) = res.split_once('x') {
                        if mw.parse::<u32>().ok() == Some(width)
                            && mh.parse::<u32>().ok() == Some(height)
                        {
                            let cleaned = rate_part.trim_end_matches("Hz");
                            if let Ok(mhz) = cleaned.parse::<f64>() {
                                let r = refresh_rate_from_hz(mhz);
                                if !supported_hz
                                    .iter()
                                    .any(|e| (e.as_hz() - r.as_hz()).abs() < 0.1)
                                {
                                    supported_hz.push(r);
                                }
                            }
                        }
                    }
                }
            }
        }

        out.push(DisplayInfo {
            id,
            friendly_name: desc,
            hmonitor: monitor_id,
            adapter_luid: (0, idx as u32),
            is_primary: focused || idx == 0,
            bounds_px,
            work_area_px,
            dpi,
            dpi_scale: scale,
            refresh_hz: refresh,
            supported_hz,
            hdr_active: false,
        });
    }

    if out.is_empty() {
        return None;
    }
    if out.iter().filter(|d| d.is_primary).count() > 1 {
        let mut seen = false;
        for d in &mut out {
            if d.is_primary {
                if seen {
                    d.is_primary = false;
                } else {
                    seen = true;
                }
            }
        }
    }
    Some(out)
}

fn enumerate_displays_xrandr() -> Option<Vec<DisplayInfo>> {
    let text = run_command_stdout("xrandr", &["--query"])?;
    let mut out = Vec::new();
    let mut idx = 0usize;

    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        if line.contains(" connected ") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 {
                let name = parts[0].to_string();
                let is_primary = parts.get(2) == Some(&"primary");
                let geom_tok = parts.iter().find(|t| t.contains('x') && t.contains('+'));
                if let Some(geom) = geom_tok {
                    if let Some(bounds) = parse_xrandr_geometry(geom) {
                        let mut hz = 60.0;
                        let mut j = i + 1;
                        while j < lines.len() && lines[j].starts_with(' ') {
                            if lines[j].contains('*') {
                                for tok in lines[j].split_whitespace().skip(1) {
                                    let num = tok.trim_end_matches(['*', '+']);
                                    if let Ok(parsed) = num.parse::<f64>() {
                                        if parsed > 1.0 {
                                            hz = parsed;
                                            break;
                                        }
                                    }
                                }
                                break;
                            }
                            j += 1;
                        }
                        let refresh = refresh_rate_from_hz(hz);
                        out.push(DisplayInfo {
                            id: name.clone(),
                            friendly_name: name,
                            hmonitor: idx as isize,
                            adapter_luid: (0, idx as u32),
                            is_primary: is_primary || idx == 0,
                            bounds_px: bounds,
                            work_area_px: bounds,
                            dpi: STANDARD_DPI,
                            dpi_scale: 1.0,
                            refresh_hz: refresh,
                            supported_hz: vec![refresh],
                            hdr_active: false,
                        });
                        idx += 1;
                    }
                }
            }
        }
        i += 1;
    }

    (!out.is_empty()).then_some(out)
}

fn parse_xrandr_geometry(geom: &str) -> Option<RectPx> {
    let mut plus = geom.split('+');
    let wh = plus.next()?;
    let x_str = plus.next()?;
    let y_str = plus.next()?;
    let (w_str, h_str) = wh.split_once('x')?;
    Some(RectPx {
        x: x_str.parse().ok()?,
        y: y_str.parse().ok()?,
        width: w_str.parse().ok()?,
        height: h_str.parse().ok()?,
    })
}

pub fn enumerate_displays() -> Result<Vec<DisplayInfo>, String> {
    if let Some(list) = enumerate_displays_hyprland() {
        return Ok(list);
    }
    if let Some(list) = enumerate_displays_xrandr() {
        return Ok(list);
    }
    let fallback_bounds = RectPx {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let refresh = refresh_rate_from_hz(60.0);
    Ok(vec![DisplayInfo {
        id: "default".to_string(),
        friendly_name: "Primary Display".to_string(),
        hmonitor: 0,
        adapter_luid: (0, 0),
        is_primary: true,
        bounds_px: fallback_bounds,
        work_area_px: fallback_bounds,
        dpi: STANDARD_DPI,
        dpi_scale: 1.0,
        refresh_hz: refresh,
        supported_hz: vec![refresh],
        hdr_active: false,
    }])
}

fn enumerate_windows_hyprland() -> Option<Vec<WindowInfo>> {
    let json_text = run_command_stdout("hyprctl", &["clients", "-j"])?;
    let val: serde_json::Value = serde_json::from_str(&json_text).ok()?;
    let arr = val.as_array()?;
    let displays = enumerate_displays().unwrap_or_default();
    let mut out = Vec::new();

    for c in arr {
        let mapped = c.get("mapped").and_then(|v| v.as_bool()).unwrap_or(true);
        let hidden = c.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false);
        if !mapped || hidden {
            continue;
        }
        let addr_str = c.get("address").and_then(|v| v.as_str()).unwrap_or("0");
        let hwnd = parse_hex_address(addr_str);
        if hwnd == 0 {
            continue;
        }
        let title = c
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if title.trim().is_empty() {
            continue;
        }
        let class = c
            .get("class")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let pid = c.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let at = c.get("at").and_then(|v| v.as_array());
        let size = c.get("size").and_then(|v| v.as_array());
        let (x, y) = at
            .filter(|a| a.len() == 2)
            .map(|a| {
                (
                    a[0].as_i64().unwrap_or(0) as i32,
                    a[1].as_i64().unwrap_or(0) as i32,
                )
            })
            .unwrap_or((0, 0));
        let (width, height) = size
            .filter(|s| s.len() == 2)
            .map(|s| {
                (
                    s[0].as_u64().unwrap_or(0) as u32,
                    s[1].as_u64().unwrap_or(0) as u32,
                )
            })
            .unwrap_or((0, 0));
        if width < 32 || height < 32 {
            continue;
        }
        let mon_idx = c.get("monitor").and_then(|v| v.as_i64()).unwrap_or(0) as isize;
        let monitor_id = displays
            .iter()
            .find(|d| d.hmonitor == mon_idx)
            .map(|d| d.id.clone());

        out.push(WindowInfo {
            hwnd,
            title,
            process_name: class,
            pid,
            bounds_px: RectPx {
                x,
                y,
                width,
                height,
            },
            monitor_id,
            is_minimized: false,
            thumbnail: None,
        });
    }

    Some(out)
}

pub fn enumerate_windows() -> Result<Vec<WindowInfo>, String> {
    if let Some(list) = enumerate_windows_hyprland() {
        return Ok(list);
    }
    Ok(Vec::new())
}

pub fn inspect_window_availability(hwnd: isize) -> WindowAvailability {
    match enumerate_windows() {
        Ok(list) if !list.is_empty() => {
            if let Some(win) = list.iter().find(|w| w.hwnd == hwnd) {
                if win.is_minimized {
                    WindowAvailability::Minimized
                } else {
                    WindowAvailability::Capturable
                }
            } else {
                WindowAvailability::Closed
            }
        }
        _ => WindowAvailability::Capturable,
    }
}

pub fn enumerate_audio_devices(kind: AudioCaptureKind) -> Result<Vec<AudioDeviceInfo>, String> {
    let default_source = run_command_stdout("pactl", &["get-default-source"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let default_sink = run_command_stdout("pactl", &["get-default-sink"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let default_monitor = if default_sink.is_empty() {
        String::new()
    } else {
        format!("{default_sink}.monitor")
    };

    if let Some(json_text) = run_command_stdout("pactl", &["-f", "json", "list", "sources"]) {
        if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str(&json_text) {
            let mut out = Vec::new();
            for item in arr {
                let id = item
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if id.is_empty() {
                    continue;
                }
                let is_monitor = id.ends_with(".monitor");
                let matches = match kind {
                    AudioCaptureKind::SystemLoopback => is_monitor,
                    AudioCaptureKind::Microphone => !is_monitor,
                };
                if !matches {
                    continue;
                }
                let name = item
                    .get("description")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&id)
                    .to_string();
                let is_default = match kind {
                    AudioCaptureKind::SystemLoopback => id == default_monitor,
                    AudioCaptureKind::Microphone => id == default_source,
                };
                out.push(AudioDeviceInfo {
                    id,
                    name,
                    kind,
                    is_default,
                });
            }
            if !out.is_empty() {
                if !out.iter().any(|d| d.is_default) {
                    out[0].is_default = true;
                }
                return Ok(out);
            }
        }
    }

    if let Some(text) = run_command_stdout("pactl", &["list", "short", "sources"]) {
        let mut out = Vec::new();
        for line in text.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 2 {
                continue;
            }
            let id = cols[1].trim().to_string();
            let is_monitor = id.ends_with(".monitor");
            let matches = match kind {
                AudioCaptureKind::SystemLoopback => is_monitor,
                AudioCaptureKind::Microphone => !is_monitor,
            };
            if !matches {
                continue;
            }
            let is_default = match kind {
                AudioCaptureKind::SystemLoopback => id == default_monitor,
                AudioCaptureKind::Microphone => id == default_source,
            };
            out.push(AudioDeviceInfo {
                name: id.clone(),
                id,
                kind,
                is_default,
            });
        }
        if !out.is_empty() && !out.iter().any(|d| d.is_default) {
            out[0].is_default = true;
        }
        return Ok(out);
    }

    Ok(Vec::new())
}

pub struct LinuxAudioSource {
    config: AudioCaptureConfig,
    device_name: String,
    format: AudioStreamFormat,
    stop_flag: Arc<AtomicBool>,
    child: Option<Child>,
    reader: Option<JoinHandle<()>>,
    rx: Option<mpsc::Receiver<AudioPacket>>,
}

impl LinuxAudioSource {
    pub fn open(config: AudioCaptureConfig) -> Result<Self, AudioCaptureError> {
        let devices = enumerate_audio_devices(config.kind).unwrap_or_default();
        let chosen = if let Some(ref wanted) = config.device_id {
            devices.into_iter().find(|d| d.id == *wanted)
        } else {
            devices
                .iter()
                .find(|d| d.is_default)
                .cloned()
                .or_else(|| devices.into_iter().next())
        };
        if config.device_id.is_some() && chosen.is_none() {
            return Err(AudioCaptureError::DeviceNotFound(
                config.device_id.clone().unwrap_or_default(),
            ));
        }
        let device_name =
            chosen
                .as_ref()
                .map(|d| d.name.clone())
                .unwrap_or_else(|| match config.kind {
                    AudioCaptureKind::SystemLoopback => "Default System Audio".to_string(),
                    AudioCaptureKind::Microphone => "Default Microphone".to_string(),
                });
        let resolved_id = chosen.map(|d| d.id).or_else(|| config.device_id.clone());
        let mut updated_cfg = config;
        updated_cfg.device_id = resolved_id;

        Ok(Self {
            config: updated_cfg,
            device_name,
            format: AudioStreamFormat {
                sample_rate: AUDIO_OUTPUT_SAMPLE_RATE,
                channels: 2,
                pcm_format: AudioPcmFormat::F32,
            },
            stop_flag: Arc::new(AtomicBool::new(false)),
            child: None,
            reader: None,
            rx: None,
        })
    }
}

impl AudioCaptureSource for LinuxAudioSource {
    fn format(&self) -> AudioStreamFormat {
        self.format
    }

    fn device_name(&self) -> &str {
        &self.device_name
    }

    fn kind(&self) -> AudioCaptureKind {
        self.config.kind
    }

    fn start(&mut self) -> Result<(), AudioCaptureError> {
        let mut cmd = Command::new("parecord");
        cmd.arg("--raw")
            .arg("--format=float32le")
            .arg(format!("--rate={AUDIO_OUTPUT_SAMPLE_RATE}"))
            .arg("--channels=2")
            .arg("--latency-msec=20");
        if let Some(ref dev) = self.config.device_id {
            cmd.arg(format!("--device={dev}"));
        } else if self.config.kind == AudioCaptureKind::SystemLoopback {
            cmd.arg("--device=@DEFAULT_MONITOR@");
        }
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| AudioCaptureError::Platform(format!("failed to spawn parecord: {e}")))?;

        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| AudioCaptureError::Platform("missing parecord stdout".to_string()))?;

        let (tx, rx) = mpsc::sync_channel::<AudioPacket>(64);
        let stop_flag = Arc::clone(&self.stop_flag);
        stop_flag.store(false, Ordering::Release);

        let reader = thread::Builder::new()
            .name("acuta-linux-audio".to_string())
            .spawn(move || {
                const FRAMES_PER_CHUNK: usize = 960;
                const CHANNELS: usize = 2;
                const BYTE_LEN: usize = FRAMES_PER_CHUNK * CHANNELS * 4;
                let mut buf = vec![0u8; BYTE_LEN];
                while !stop_flag.load(Ordering::Acquire) {
                    if stdout.read_exact(&mut buf).is_err() {
                        break;
                    }
                    let mut samples = Vec::with_capacity(FRAMES_PER_CHUNK * CHANNELS);
                    for chunk in buf.as_chunks::<4>().0 {
                        samples.push(f32::from_le_bytes(*chunk));
                    }
                    let qpc_100ns = (qpc_now().max(0) / 100) as u64;
                    let pkt = AudioPacket {
                        samples_f32: samples,
                        frames: FRAMES_PER_CHUNK as u32,
                        qpc_pos_100ns: qpc_100ns,
                        silent: false,
                        discontinuity: false,
                        timestamp_error: false,
                    };
                    if tx.try_send(pkt).is_err() && stop_flag.load(Ordering::Acquire) {
                        break;
                    }
                }
            })
            .map_err(|e| AudioCaptureError::Platform(format!("audio thread spawn failed: {e}")))?;

        self.child = Some(child);
        self.reader = Some(reader);
        self.rx = Some(rx);
        Ok(())
    }

    fn stop(&mut self) -> Result<(), AudioCaptureError> {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        self.rx = None;
        Ok(())
    }

    fn next_packet(&mut self, timeout: Duration) -> Result<Option<AudioPacket>, AudioCaptureError> {
        let Some(ref rx) = self.rx else {
            return Err(AudioCaptureError::NotStarted);
        };
        match rx.recv_timeout(timeout) {
            Ok(pkt) => Ok(Some(pkt)),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(AudioCaptureError::DeviceInvalidated),
        }
    }
}

impl Drop for LinuxAudioSource {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn read_ppm_rgb_to_bgra(data: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut cursor = BufReader::new(data);
    let mut magic = String::new();
    cursor
        .read_line(&mut magic)
        .map_err(|e| format!("ppm magic read failed: {e}"))?;
    if magic.trim() != "P6" {
        return Err(format!("unsupported ppm format: {}", magic.trim()));
    }

    let mut tokens = Vec::with_capacity(3);
    let mut header_end = magic.len();
    let mut line = String::new();
    while tokens.len() < 3 {
        line.clear();
        let n = cursor
            .read_line(&mut line)
            .map_err(|e| format!("ppm header read failed: {e}"))?;
        if n == 0 {
            return Err("truncated ppm header".to_string());
        }
        header_end += n;
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        for tok in trimmed.split_whitespace() {
            tokens.push(tok.to_string());
            if tokens.len() == 3 {
                break;
            }
        }
    }

    let w: u32 = tokens[0]
        .parse()
        .map_err(|_| "invalid ppm width".to_string())?;
    let h: u32 = tokens[1]
        .parse()
        .map_err(|_| "invalid ppm height".to_string())?;
    let maxval: u32 = tokens[2]
        .parse()
        .map_err(|_| "invalid ppm maxval".to_string())?;
    if maxval != 255 {
        return Err(format!("unsupported ppm maxval: {maxval}"));
    }

    let pixels = data
        .get(header_end..)
        .ok_or_else(|| "missing ppm pixel data".to_string())?;
    let expected = (w as usize).saturating_mul(h as usize).saturating_mul(3);
    if pixels.len() < expected {
        return Err("truncated ppm pixel payload".to_string());
    }

    let mut bgra = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for rgb in pixels[..expected].as_chunks::<3>().0 {
        bgra.push(rgb[2]);
        bgra.push(rgb[1]);
        bgra.push(rgb[0]);
        bgra.push(255);
    }
    Ok((w, h, bgra))
}

fn fit_or_crop_bgra(src: Vec<u8>, src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Vec<u8> {
    if src_w == dst_w && src_h == dst_h {
        return src;
    }
    let mut dst = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    let copy_w = src_w.min(dst_w) as usize;
    let copy_h = src_h.min(dst_h) as usize;
    for y in 0..copy_h {
        let src_off = y * (src_w as usize) * 4;
        let dst_off = y * (dst_w as usize) * 4;
        dst[dst_off..dst_off + copy_w * 4].copy_from_slice(&src[src_off..src_off + copy_w * 4]);
    }
    dst
}

pub struct LinuxCaptureSource {
    config: CaptureConfig,
    metadata: CaptureMetadata,
    output_name: Option<String>,
    region: RectPx,
    use_x11: bool,
    stop_flag: Arc<AtomicBool>,
    frames_captured: Arc<AtomicU64>,
    frames_dropped: Arc<AtomicU64>,
    child: Option<Child>,
    worker: Option<JoinHandle<()>>,
    rx: Option<mpsc::Receiver<CapturedFrame>>,
}

impl LinuxCaptureSource {
    pub fn new(config: CaptureConfig) -> Result<Self, CaptureError> {
        let displays = enumerate_displays().map_err(CaptureError::Platform)?;
        let (region, output_name, refresh) = match &config.target {
            CaptureTarget::Display { display_id } => {
                let d = displays
                    .iter()
                    .find(|d| d.id.eq_ignore_ascii_case(display_id))
                    .or_else(|| displays.first())
                    .ok_or_else(|| CaptureError::DisplayNotFound(display_id.clone()))?;
                (d.bounds_px, Some(d.id.clone()), Some(d.refresh_hz))
            }
            CaptureTarget::Window { hwnd } => {
                let wins = enumerate_windows().unwrap_or_default();
                let w = wins
                    .iter()
                    .find(|w| w.hwnd == *hwnd)
                    .ok_or(CaptureError::InvalidWindow(*hwnd))?;
                let d = w
                    .monitor_id
                    .as_deref()
                    .and_then(|mid| displays.iter().find(|d| d.id.eq_ignore_ascii_case(mid)))
                    .or_else(|| displays.first());
                (w.bounds_px, None, d.map(|d| d.refresh_hz))
            }
            CaptureTarget::Region { rect_px } => {
                let d = displays
                    .iter()
                    .find(|d| d.bounds_px.contains_rect(*rect_px))
                    .or_else(|| displays.first());
                (*rect_px, None, d.map(|d| d.refresh_hz))
            }
        };

        let even_w = region.width.max(16) & !1;
        let even_h = region.height.max(16) & !1;
        let clamped_region = RectPx {
            x: region.x,
            y: region.y,
            width: even_w,
            height: even_h,
        };

        let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        let is_x11 = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
        let use_x11 = !is_wayland && is_x11;
        let backend = if use_x11 {
            ResolvedBackend::X11Grab
        } else {
            ResolvedBackend::GrimWlroots
        };

        Ok(Self {
            metadata: CaptureMetadata {
                backend,
                output_width: even_w,
                output_height: even_h,
                origin_px: PointPx {
                    x: clamped_region.x,
                    y: clamped_region.y,
                },
                refresh_hz: refresh,
                qpc_freq: qpc_freq(),
                t0_qpc: qpc_now().max(0) as u64,
                cursor_excluded: config.exclude_cursor,
                borderless: config.borderless,
            },
            config,
            output_name,
            region: clamped_region,
            use_x11,
            stop_flag: Arc::new(AtomicBool::new(false)),
            frames_captured: Arc::new(AtomicU64::new(0)),
            frames_dropped: Arc::new(AtomicU64::new(0)),
            child: None,
            worker: None,
            rx: None,
        })
    }
}

impl CaptureSource for LinuxCaptureSource {
    type Frame = CapturedFrame;

    fn start(&mut self) -> Result<(), CaptureError> {
        let t0 = qpc_now().max(0) as u64;
        self.metadata.t0_qpc = t0;
        let freq = self.metadata.qpc_freq;
        let w = self.metadata.output_width;
        let h = self.metadata.output_height;
        let fps = self
            .config
            .fps_cap
            .or_else(|| self.metadata.refresh_hz.map(|r| r.as_hz()))
            .unwrap_or(30.0)
            .clamp(1.0, 120.0);

        let (tx, rx) = mpsc::sync_channel::<CapturedFrame>(4);
        let stop_flag = Arc::clone(&self.stop_flag);
        stop_flag.store(false, Ordering::Release);
        let captured = Arc::clone(&self.frames_captured);
        let dropped = Arc::clone(&self.frames_dropped);

        if self.use_x11 {
            let display_env = std::env::var("DISPLAY").unwrap_or_else(|_| ":0.0".to_string());
            let draw_mouse = if self.config.exclude_cursor { "0" } else { "1" };
            let mut child = Command::new("ffmpeg")
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-f",
                    "x11grab",
                    "-draw_mouse",
                    draw_mouse,
                    "-framerate",
                    &format!("{fps:.2}"),
                    "-video_size",
                    &format!("{w}x{h}"),
                    "-i",
                    &format!("{display_env}+{},{}", self.region.x, self.region.y),
                    "-pix_fmt",
                    "bgra",
                    "-f",
                    "rawvideo",
                    "pipe:1",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| CaptureError::BackendUnavailable {
                    backend: ResolvedBackend::X11Grab,
                    reason: format!("failed to launch ffmpeg x11grab: {e}"),
                })?;

            let mut stdout = child
                .stdout
                .take()
                .ok_or_else(|| CaptureError::Platform("missing x11grab stdout".to_string()))?;
            let frame_bytes = (w as usize) * (h as usize) * 4;
            let worker = thread::Builder::new()
                .name("acuta-x11-capture".to_string())
                .spawn(move || {
                    let mut seq = 0u64;
                    while !stop_flag.load(Ordering::Acquire) {
                        let mut buf = vec![0u8; frame_bytes];
                        if stdout.read_exact(&mut buf).is_err() {
                            break;
                        }
                        let ticks = qpc_now();
                        let ts_us =
                            ((ticks.max(0) as u64).saturating_sub(t0)) / (freq / 1_000_000).max(1);
                        let frame = CapturedFrame::new(
                            FrameMetadata {
                                width: w,
                                height: h,
                                qpc_ticks: ticks,
                                timestamp_us: ts_us,
                                sequence: seq,
                            },
                            buf,
                            w * 4,
                        );
                        seq += 1;
                        if tx.try_send(frame).is_ok() {
                            captured.fetch_add(1, Ordering::Relaxed);
                        } else {
                            dropped.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                })
                .map_err(|e| CaptureError::Platform(e.to_string()))?;

            self.child = Some(child);
            self.worker = Some(worker);
            self.rx = Some(rx);
            return Ok(());
        }

        let region = self.region;
        let output_name = self.output_name.clone();
        let target_interval = Duration::from_secs_f64(1.0 / fps.min(30.0));
        let worker = thread::Builder::new()
            .name("acuta-wayland-capture".to_string())
            .spawn(move || {
                let mut seq = 0u64;
                while !stop_flag.load(Ordering::Acquire) {
                    let frame_start = Instant::now();
                    let mut cmd = Command::new("grim");
                    if let Some(ref out_name) = output_name {
                        cmd.args(["-o", out_name, "-t", "ppm", "-"]);
                    } else {
                        let geom = format!(
                            "{},{} {}x{}",
                            region.x, region.y, region.width, region.height
                        );
                        cmd.args(["-g", &geom, "-t", "ppm", "-"]);
                    }
                    let Ok(out) = cmd.stdin(Stdio::null()).stderr(Stdio::null()).output() else {
                        break;
                    };
                    if !out.status.success() {
                        thread::sleep(Duration::from_millis(50));
                        continue;
                    }
                    if let Ok((src_w, src_h, bgra)) = read_ppm_rgb_to_bgra(&out.stdout) {
                        let normalized = fit_or_crop_bgra(bgra, src_w, src_h, w, h);
                        let ticks = qpc_now();
                        let ts_us =
                            ((ticks.max(0) as u64).saturating_sub(t0)) / (freq / 1_000_000).max(1);
                        let frame = CapturedFrame::new(
                            FrameMetadata {
                                width: w,
                                height: h,
                                qpc_ticks: ticks,
                                timestamp_us: ts_us,
                                sequence: seq,
                            },
                            normalized,
                            w * 4,
                        );
                        seq += 1;
                        if tx.try_send(frame).is_ok() {
                            captured.fetch_add(1, Ordering::Relaxed);
                        } else {
                            dropped.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    let elapsed = frame_start.elapsed();
                    if elapsed < target_interval {
                        thread::sleep(target_interval - elapsed);
                    }
                }
            })
            .map_err(|e| CaptureError::Platform(e.to_string()))?;

        self.worker = Some(worker);
        self.rx = Some(rx);
        Ok(())
    }

    fn stop(&mut self) -> Result<(), CaptureError> {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        self.rx = None;
        Ok(())
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Self::Frame>, CaptureError> {
        let Some(ref rx) = self.rx else {
            return Err(CaptureError::NotStarted);
        };
        match rx.recv_timeout(timeout) {
            Ok(f) => Ok(Some(f)),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(CaptureError::TargetClosed),
        }
    }

    fn metadata(&self) -> &CaptureMetadata {
        &self.metadata
    }

    fn stats(&self) -> CaptureStats {
        CaptureStats {
            frames_captured: self.frames_captured.load(Ordering::Relaxed),
            frames_dropped: self.frames_dropped.load(Ordering::Relaxed),
        }
    }
}

impl Drop for LinuxCaptureSource {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

pub fn create_capture_source(config: CaptureConfig) -> Result<LinuxCaptureSource, CaptureError> {
    LinuxCaptureSource::new(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_ppm_rgb_to_bgra_converts_pixels_accurately() {
        let mut ppm = b"P6\n2 1\n255\n".to_vec();
        ppm.extend_from_slice(&[255, 0, 0, 0, 128, 255]);
        let (w, h, bgra) = read_ppm_rgb_to_bgra(&ppm).expect("decode ppm");
        assert_eq!((w, h), (2, 1));
        assert_eq!(bgra, vec![0, 0, 255, 255, 255, 128, 0, 255]);
    }

    #[test]
    fn parse_xrandr_geometry_extracts_bounds() {
        let r = parse_xrandr_geometry("2560x1440+1920+0").expect("parse geometry");
        assert_eq!(r.x, 1920);
        assert_eq!(r.y, 0);
        assert_eq!(r.width, 2560);
        assert_eq!(r.height, 1440);
    }

    #[test]
    fn enumerate_displays_returns_at_least_one_valid_display() {
        let displays = enumerate_displays().expect("enumerate displays");
        assert!(!displays.is_empty());
        assert!(displays[0].bounds_px.width > 0);
        assert!(displays[0].bounds_px.height > 0);
    }
}
