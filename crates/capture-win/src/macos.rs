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
use std::ffi::{c_char, c_void, CStr};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

type CFTypeRef = *const c_void;
type CFArrayRef = *const c_void;
type CFDictionaryRef = *const c_void;
type CFStringRef = *const c_void;
type CFNumberRef = *const c_void;
type CGDirectDisplayID = u32;
type CGDisplayModeRef = *const c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_CF_NUMBER_SINT64_TYPE: isize = 4;
const K_CF_NUMBER_FLOAT64_TYPE: isize = 6;
const K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY: u32 = 1 << 0;
const K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS: u32 = 1 << 4;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGMainDisplayID() -> CGDirectDisplayID;
    fn CGGetActiveDisplayList(
        max_displays: u32,
        active_displays: *mut CGDirectDisplayID,
        display_count: *mut u32,
    ) -> i32;
    fn CGDisplayBounds(display: CGDirectDisplayID) -> CGRect;
    fn CGDisplayCopyDisplayMode(display: CGDirectDisplayID) -> CGDisplayModeRef;
    fn CGDisplayModeGetPixelWidth(mode: CGDisplayModeRef) -> usize;
    fn CGDisplayModeGetPixelHeight(mode: CGDisplayModeRef) -> usize;
    fn CGDisplayModeGetRefreshRate(mode: CGDisplayModeRef) -> f64;
    fn CGDisplayModeRelease(mode: CGDisplayModeRef);
    fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> CFArrayRef;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: CFTypeRef);
    fn CFArrayGetCount(array: CFArrayRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CFArrayRef, idx: isize) -> *const c_void;
    fn CFDictionaryGetValue(dict: CFDictionaryRef, key: *const c_void) -> *const c_void;
    fn CFStringCreateWithCString(
        alloc: CFTypeRef,
        c_str: *const c_char,
        encoding: u32,
    ) -> CFStringRef;
    fn CFStringGetCString(
        the_string: CFStringRef,
        buffer: *mut c_char,
        buffer_size: isize,
        encoding: u32,
    ) -> bool;
    fn CFNumberGetValue(number: CFNumberRef, the_type: isize, value_ptr: *mut c_void) -> bool;
    fn CGRectMakeWithDictionaryRepresentation(dict: CFDictionaryRef, rect: *mut CGRect) -> bool;
}

struct OwnedCf(CFTypeRef);

impl Drop for OwnedCf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn cf_str(key: &std::ffi::CStr) -> Option<OwnedCf> {
    let raw =
        unsafe { CFStringCreateWithCString(ptr::null(), key.as_ptr(), K_CF_STRING_ENCODING_UTF8) };
    if raw.is_null() {
        None
    } else {
        Some(OwnedCf(raw))
    }
}

fn dict_get_string(dict: CFDictionaryRef, key: &CStr) -> Option<String> {
    let k = cf_str(key)?;
    let val = unsafe { CFDictionaryGetValue(dict, k.0) };
    if val.is_null() {
        return None;
    }
    let mut buf = vec![0u8; 512];
    let ok = unsafe {
        CFStringGetCString(
            val,
            buf.as_mut_ptr().cast::<c_char>(),
            buf.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
        )
    };
    if !ok {
        return None;
    }
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    Some(String::from_utf8_lossy(&buf[..len]).into_owned())
}

fn dict_get_i64(dict: CFDictionaryRef, key: &CStr) -> Option<i64> {
    let k = cf_str(key)?;
    let val = unsafe { CFDictionaryGetValue(dict, k.0) };
    if val.is_null() {
        return None;
    }
    let mut out = 0i64;
    let ok =
        unsafe { CFNumberGetValue(val, K_CF_NUMBER_SINT64_TYPE, (&mut out as *mut i64).cast()) };
    ok.then_some(out)
}

fn dict_get_f64(dict: CFDictionaryRef, key: &CStr) -> Option<f64> {
    let k = cf_str(key)?;
    let val = unsafe { CFDictionaryGetValue(dict, k.0) };
    if val.is_null() {
        return None;
    }
    let mut out = 0f64;
    let ok =
        unsafe { CFNumberGetValue(val, K_CF_NUMBER_FLOAT64_TYPE, (&mut out as *mut f64).cast()) };
    ok.then_some(out)
}

fn dict_get_rect(dict: CFDictionaryRef, key: &CStr) -> Option<CGRect> {
    let k = cf_str(key)?;
    let val = unsafe { CFDictionaryGetValue(dict, k.0) };
    if val.is_null() {
        return None;
    }
    let mut rect = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: 0.0,
            height: 0.0,
        },
    };
    let ok = unsafe { CGRectMakeWithDictionaryRepresentation(val, &mut rect) };
    ok.then_some(rect)
}

pub fn has_screen_capture_permission() -> bool {
    unsafe { CGPreflightScreenCaptureAccess() }
}

pub fn request_screen_capture_permission() -> bool {
    unsafe { CGRequestScreenCaptureAccess() }
}

pub fn enumerate_displays() -> Result<Vec<DisplayInfo>, String> {
    let mut ids = [0u32; 16];
    let mut count = 0u32;
    let err = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
    if err != 0 || count == 0 {
        return Err(format!(
            "CGGetActiveDisplayList failed (err={err}, count={count})"
        ));
    }
    let main_id = unsafe { CGMainDisplayID() };
    let mut out = Vec::with_capacity(count as usize);

    for (idx, &disp_id) in ids[..count as usize].iter().enumerate() {
        let bounds = unsafe { CGDisplayBounds(disp_id) };
        let mode = unsafe { CGDisplayCopyDisplayMode(disp_id) };
        let (px_w, px_h, hz) = if !mode.is_null() {
            let w = unsafe { CGDisplayModeGetPixelWidth(mode) } as u32;
            let h = unsafe { CGDisplayModeGetPixelHeight(mode) } as u32;
            let r = unsafe { CGDisplayModeGetRefreshRate(mode) };
            unsafe { CGDisplayModeRelease(mode) };
            (
                w.max(bounds.size.width.max(1.0) as u32),
                h.max(bounds.size.height.max(1.0) as u32),
                if r.is_finite() && r > 1.0 { r } else { 60.0 },
            )
        } else {
            (
                bounds.size.width.max(1.0) as u32,
                bounds.size.height.max(1.0) as u32,
                60.0,
            )
        };

        let scale = if bounds.size.width > 0.0 {
            (f64::from(px_w) / bounds.size.width).max(1.0)
        } else {
            1.0
        };
        let refresh = DisplayRefreshRate {
            num: (hz * 1000.0).round().max(1000.0) as u32,
            den: 1000,
        };
        let bounds_px = RectPx {
            x: bounds.origin.x.round() as i32,
            y: bounds.origin.y.round() as i32,
            width: px_w,
            height: px_h,
        };
        let is_primary = disp_id == main_id;

        out.push(DisplayInfo {
            id: format!("display-{disp_id}"),
            friendly_name: if is_primary {
                format!("Main Display ({})", idx + 1)
            } else {
                format!("Display {}", idx + 1)
            },
            hmonitor: disp_id as isize,
            adapter_luid: (0, disp_id),
            is_primary,
            bounds_px,
            work_area_px: bounds_px,
            dpi: (f64::from(STANDARD_DPI) * scale).round() as u32,
            dpi_scale: scale,
            refresh_hz: refresh,
            supported_hz: vec![refresh],
            hdr_active: false,
        });
    }

    Ok(out)
}

pub fn enumerate_windows() -> Result<Vec<WindowInfo>, String> {
    let raw_arr = unsafe {
        CGWindowListCopyWindowInfo(
            K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY | K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS,
            0,
        )
    };
    if raw_arr.is_null() {
        return Ok(Vec::new());
    }
    let _arr = OwnedCf(raw_arr);
    let count = unsafe { CFArrayGetCount(raw_arr) };
    let mut out = Vec::new();

    for i in 0..count {
        let dict = unsafe { CFArrayGetValueAtIndex(raw_arr, i) };
        if dict.is_null() {
            continue;
        }
        let layer = dict_get_i64(dict, c"kCGWindowLayer").unwrap_or(-1);
        if layer != 0 {
            continue;
        }
        let alpha = dict_get_f64(dict, c"kCGWindowAlpha").unwrap_or(1.0);
        if alpha <= 0.05 {
            continue;
        }
        let Some(win_id) = dict_get_i64(dict, c"kCGWindowNumber") else {
            continue;
        };
        let Some(rect) = dict_get_rect(dict, c"kCGWindowBounds") else {
            continue;
        };
        if rect.size.width < 32.0 || rect.size.height < 32.0 {
            continue;
        }
        let owner = dict_get_string(dict, c"kCGWindowOwnerName").unwrap_or_default();
        let name = dict_get_string(dict, c"kCGWindowName").unwrap_or_default();
        let title = if name.trim().is_empty() {
            owner.clone()
        } else {
            name
        };
        if title.trim().is_empty() {
            continue;
        }
        let pid = dict_get_i64(dict, c"kCGWindowOwnerPID").unwrap_or(0) as u32;
        out.push(WindowInfo {
            hwnd: win_id as isize,
            title,
            process_name: owner,
            pid,
            bounds_px: RectPx {
                x: rect.origin.x.round() as i32,
                y: rect.origin.y.round() as i32,
                width: rect.size.width.round() as u32,
                height: rect.size.height.round() as u32,
            },
            monitor_id: None,
            is_minimized: false,
            thumbnail: None,
        });
    }

    Ok(out)
}

pub fn inspect_window_availability(hwnd: isize) -> WindowAvailability {
    match enumerate_windows() {
        Ok(list) => {
            if list.iter().any(|w| w.hwnd == hwnd) {
                WindowAvailability::Capturable
            } else {
                WindowAvailability::Closed
            }
        }
        Err(_) => WindowAvailability::Capturable,
    }
}

fn parse_avfoundation_devices(stderr_text: &str, video: bool) -> Vec<(String, String)> {
    let mut in_section = false;
    let mut out = Vec::new();
    for line in stderr_text.lines() {
        if line.contains("AVFoundation video devices:") {
            in_section = video;
            continue;
        }
        if line.contains("AVFoundation audio devices:") {
            in_section = !video;
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some(idx_start) = line.rfind('[') {
            if let Some(idx_end) = line[idx_start + 1..].find(']') {
                let raw_id = line[idx_start + 1..idx_start + 1 + idx_end].trim();
                if raw_id.chars().all(|c| c.is_ascii_digit()) && !raw_id.is_empty() {
                    let name = line[idx_start + 1 + idx_end + 1..].trim().to_string();
                    out.push((raw_id.to_string(), name));
                }
            }
        }
    }
    out
}

pub fn enumerate_audio_devices(kind: AudioCaptureKind) -> Result<Vec<AudioDeviceInfo>, String> {
    let output = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-f",
            "avfoundation",
            "-list_devices",
            "true",
            "-i",
            "",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
        .map_err(|e| format!("failed to query avfoundation audio devices: {e}"))?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let parsed = parse_avfoundation_devices(&stderr, false);
    let mut out: Vec<AudioDeviceInfo> = parsed
        .into_iter()
        .filter(|(_, name)| {
            let lower = name.to_lowercase();
            let looks_loopback = lower.contains("blackhole")
                || lower.contains("loopback")
                || lower.contains("soundflower");
            match kind {
                AudioCaptureKind::SystemLoopback => looks_loopback,
                AudioCaptureKind::Microphone => !looks_loopback,
            }
        })
        .enumerate()
        .map(|(idx, (id, name))| AudioDeviceInfo {
            id,
            name,
            kind,
            is_default: idx == 0,
        })
        .collect();
    if kind == AudioCaptureKind::SystemLoopback && out.is_empty() {
        out.push(AudioDeviceInfo {
            id: "sck-system".to_string(),
            name: "System Audio (ScreenCaptureKit / Virtual Loopback)".to_string(),
            kind,
            is_default: true,
        });
    }
    Ok(out)
}

pub struct MacOsAudioSource {
    config: AudioCaptureConfig,
    device_name: String,
    format: AudioStreamFormat,
    stop_flag: Arc<AtomicBool>,
    child: Option<Child>,
    reader: Option<JoinHandle<()>>,
    rx: Option<mpsc::Receiver<AudioPacket>>,
}

impl MacOsAudioSource {
    pub fn open(config: AudioCaptureConfig) -> Result<Self, AudioCaptureError> {
        if config.kind == AudioCaptureKind::SystemLoopback
            && config.device_id.as_deref() == Some("sck-system")
        {
            return Err(AudioCaptureError::UnsupportedFormat(
                "install a virtual audio device (e.g., BlackHole) or enable ScreenCaptureKit helper for macOS system audio".to_string(),
            ));
        }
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
        let Some(dev) = chosen else {
            return Err(AudioCaptureError::DeviceNotFound(
                config.device_id.unwrap_or_else(|| "default".to_string()),
            ));
        };
        let mut updated = config;
        updated.device_id = Some(dev.id);
        Ok(Self {
            config: updated,
            device_name: dev.name,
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

impl AudioCaptureSource for MacOsAudioSource {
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
        let dev_id = self
            .config
            .device_id
            .clone()
            .unwrap_or_else(|| "0".to_string());
        let mut child = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "avfoundation",
                "-i",
                &format!(":{dev_id}"),
                "-f",
                "f32le",
                "-ar",
                &AUDIO_OUTPUT_SAMPLE_RATE.to_string(),
                "-ac",
                "2",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| {
                AudioCaptureError::Platform(format!("failed to spawn ffmpeg audio: {e}"))
            })?;
        let mut stdout = child.stdout.take().ok_or_else(|| {
            AudioCaptureError::Platform("missing ffmpeg audio stdout".to_string())
        })?;

        let (tx, rx) = mpsc::sync_channel::<AudioPacket>(64);
        let stop_flag = Arc::clone(&self.stop_flag);
        stop_flag.store(false, Ordering::Release);

        let reader = thread::Builder::new()
            .name("acuta-macos-audio".to_string())
            .spawn(move || {
                const FRAMES_PER_CHUNK: usize = 960;
                const CHANNELS: usize = 2;
                let mut buf = vec![0u8; FRAMES_PER_CHUNK * CHANNELS * 4];
                while !stop_flag.load(Ordering::Acquire) {
                    if stdout.read_exact(&mut buf).is_err() {
                        break;
                    }
                    let mut samples = Vec::with_capacity(FRAMES_PER_CHUNK * CHANNELS);
                    for c in buf.as_chunks::<4>().0 {
                        samples.push(f32::from_le_bytes(*c));
                    }
                    let pkt = AudioPacket {
                        samples_f32: samples,
                        frames: FRAMES_PER_CHUNK as u32,
                        qpc_pos_100ns: (qpc_now().max(0) / 100) as u64,
                        silent: false,
                        discontinuity: false,
                        timestamp_error: false,
                    };
                    if tx.try_send(pkt).is_err() && stop_flag.load(Ordering::Acquire) {
                        break;
                    }
                }
            })
            .map_err(|e| AudioCaptureError::Platform(e.to_string()))?;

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

impl Drop for MacOsAudioSource {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

pub struct MacOsCaptureSource {
    config: CaptureConfig,
    metadata: CaptureMetadata,
    screen_index: String,
    crop_filter: Option<String>,
    stop_flag: Arc<AtomicBool>,
    frames_captured: Arc<AtomicU64>,
    frames_dropped: Arc<AtomicU64>,
    child: Option<Child>,
    worker: Option<JoinHandle<()>>,
    rx: Option<mpsc::Receiver<CapturedFrame>>,
}

impl MacOsCaptureSource {
    pub fn new(config: CaptureConfig) -> Result<Self, CaptureError> {
        let displays = enumerate_displays().map_err(CaptureError::Platform)?;
        let (target_display, crop_rect) = match &config.target {
            CaptureTarget::Display { display_id } => {
                let d = displays
                    .iter()
                    .find(|d| d.id.eq_ignore_ascii_case(display_id))
                    .or_else(|| displays.first())
                    .ok_or_else(|| CaptureError::DisplayNotFound(display_id.clone()))?;
                (d, None)
            }
            CaptureTarget::Window { hwnd } => {
                let wins = enumerate_windows().unwrap_or_default();
                let w = wins
                    .iter()
                    .find(|w| w.hwnd == *hwnd)
                    .ok_or(CaptureError::InvalidWindow(*hwnd))?;
                let d = displays
                    .first()
                    .ok_or_else(|| CaptureError::DisplayNotFound("default".to_string()))?;
                (d, Some(w.bounds_px))
            }
            CaptureTarget::Region { rect_px } => {
                let d = displays
                    .iter()
                    .find(|d| d.bounds_px.contains_rect(*rect_px))
                    .or_else(|| displays.first())
                    .ok_or_else(|| CaptureError::DisplayNotFound("default".to_string()))?;
                (d, Some(*rect_px))
            }
        };

        let out_rect = crop_rect.unwrap_or(target_display.bounds_px);
        let w = out_rect.width.max(16) & !1;
        let h = out_rect.height.max(16) & !1;
        let crop_filter = crop_rect.map(|r| {
            let rx = (r.x - target_display.bounds_px.x).max(0);
            let ry = (r.y - target_display.bounds_px.y).max(0);
            format!("crop={w}:{h}:{rx}:{ry}")
        });

        let list_out = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-f",
                "avfoundation",
                "-list_devices",
                "true",
                "-i",
                "",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .output()
            .map_err(|e| CaptureError::BackendUnavailable {
                backend: ResolvedBackend::AvFoundation,
                reason: format!("ffmpeg unavailable: {e}"),
            })?;
        let stderr = String::from_utf8_lossy(&list_out.stderr);
        let screens: Vec<(String, String)> = parse_avfoundation_devices(&stderr, true)
            .into_iter()
            .filter(|(_, name)| name.to_lowercase().contains("capture screen"))
            .collect();
        let screen_index = screens
            .first()
            .map(|(id, _)| id.clone())
            .unwrap_or_else(|| "1".to_string());

        Ok(Self {
            metadata: CaptureMetadata {
                backend: ResolvedBackend::AvFoundation,
                output_width: w,
                output_height: h,
                origin_px: PointPx {
                    x: out_rect.x,
                    y: out_rect.y,
                },
                refresh_hz: Some(target_display.refresh_hz),
                qpc_freq: qpc_freq(),
                t0_qpc: qpc_now().max(0) as u64,
                cursor_excluded: config.exclude_cursor,
                borderless: config.borderless,
            },
            config,
            screen_index,
            crop_filter,
            stop_flag: Arc::new(AtomicBool::new(false)),
            frames_captured: Arc::new(AtomicU64::new(0)),
            frames_dropped: Arc::new(AtomicU64::new(0)),
            child: None,
            worker: None,
            rx: None,
        })
    }
}

impl CaptureSource for MacOsCaptureSource {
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
            .unwrap_or(60.0)
            .clamp(1.0, 120.0);

        let mut args = vec![
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "error".to_string(),
            "-f".to_string(),
            "avfoundation".to_string(),
            "-capture_cursor".to_string(),
            if self.config.exclude_cursor { "0" } else { "1" }.to_string(),
            "-framerate".to_string(),
            format!("{fps:.2}"),
            "-i".to_string(),
            format!("{}:none", self.screen_index),
        ];
        if let Some(ref vf) = self.crop_filter {
            args.push("-vf".to_string());
            args.push(vf.clone());
        }
        args.extend([
            "-pix_fmt".to_string(),
            "bgra".to_string(),
            "-f".to_string(),
            "rawvideo".to_string(),
            "pipe:1".to_string(),
        ]);

        let mut child = Command::new("ffmpeg")
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| CaptureError::BackendUnavailable {
                backend: ResolvedBackend::AvFoundation,
                reason: format!("failed to launch ffmpeg avfoundation: {e}"),
            })?;

        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| CaptureError::Platform("missing avfoundation stdout".to_string()))?;
        let (tx, rx) = mpsc::sync_channel::<CapturedFrame>(4);
        let stop_flag = Arc::clone(&self.stop_flag);
        stop_flag.store(false, Ordering::Release);
        let captured = Arc::clone(&self.frames_captured);
        let dropped = Arc::clone(&self.frames_dropped);
        let frame_bytes = (w as usize) * (h as usize) * 4;

        let worker = thread::Builder::new()
            .name("acuta-macos-capture".to_string())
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

impl Drop for MacOsCaptureSource {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

pub fn create_capture_source(config: CaptureConfig) -> Result<MacOsCaptureSource, CaptureError> {
    MacOsCaptureSource::new(config)
}
