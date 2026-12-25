use crate::{InputRecorder, InputRecorderConfig, InputRecorderError, InputRecorderStats};
use std::fs::{self, File};
use std::io::BufWriter;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use telemetry_format::{
    Marker, RectPxManifest, TelemetryPayload, TelemetryWriter, WindowBounds, WindowState,
};

fn monotonic_epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

pub fn qpc_freq() -> u64 {
    1_000_000_000
}

pub fn qpc_now() -> i64 {
    monotonic_epoch().elapsed().as_nanos().min(i64::MAX as u128) as i64
}

fn elapsed_us(t0_qpc: u64, freq: u64) -> u64 {
    let now = qpc_now().max(0) as u64;
    let delta = now.saturating_sub(t0_qpc);
    if freq == 0 {
        0
    } else {
        ((u128::from(delta) * 1_000_000) / u128::from(freq)) as u64
    }
}

fn query_pointer_pos() -> Option<(i32, i32)> {
    if let Ok(out) = Command::new("hyprctl")
        .arg("cursorpos")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some((xs, ys)) = text.trim().split_once(',') {
                if let (Ok(x), Ok(y)) = (xs.trim().parse::<i32>(), ys.trim().parse::<i32>()) {
                    return Some((x, y));
                }
            }
        }
    }
    if let Ok(out) = Command::new("xdotool")
        .args(["getmouselocation", "--shell"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut x = None;
            let mut y = None;
            for line in text.lines() {
                if let Some(v) = line.strip_prefix("X=") {
                    x = v.trim().parse::<i32>().ok();
                } else if let Some(v) = line.strip_prefix("Y=") {
                    y = v.trim().parse::<i32>().ok();
                }
            }
            if let (Some(xv), Some(yv)) = (x, y) {
                return Some((xv, yv));
            }
        }
    }
    None
}

fn query_active_window_bounds() -> Option<WindowBounds> {
    let out = Command::new("hyprctl")
        .args(["activewindow", "-j"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let addr = val.get("address").and_then(|v| v.as_str())?;
    let trimmed = addr
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X");
    let window_id = u64::from_str_radix(trimmed, 16).ok()?;
    if window_id == 0 {
        return None;
    }
    let at = val.get("at").and_then(|v| v.as_array())?;
    let size = val.get("size").and_then(|v| v.as_array())?;
    if at.len() != 2 || size.len() != 2 {
        return None;
    }
    Some(WindowBounds {
        window_id,
        rect_px: RectPxManifest {
            x: at[0].as_i64().unwrap_or(0) as i32,
            y: at[1].as_i64().unwrap_or(0) as i32,
            width: size[0].as_u64().unwrap_or(0) as u32,
            height: size[1].as_u64().unwrap_or(0) as u32,
        },
        is_foreground: true,
        state: WindowState::Normal,
    })
}

pub struct LinuxInputRecorder {
    config: InputRecorderConfig,
    running: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    stats: Arc<Mutex<InputRecorderStats>>,
    writer: Arc<Mutex<Option<TelemetryWriter<BufWriter<File>>>>>,
    worker: Option<JoinHandle<()>>,
}

impl LinuxInputRecorder {
    pub fn new(config: InputRecorderConfig) -> Self {
        Self {
            config,
            running: Arc::new(AtomicBool::new(false)),
            stop_flag: Arc::new(AtomicBool::new(false)),
            stats: Arc::new(Mutex::new(InputRecorderStats::default())),
            writer: Arc::new(Mutex::new(None)),
            worker: None,
        }
    }
}

impl InputRecorder for LinuxInputRecorder {
    fn start(&mut self) -> Result<(), InputRecorderError> {
        if self.running.load(Ordering::Acquire) {
            return Err(InputRecorderError::AlreadyRunning);
        }
        if let Some(parent) = self.config.output_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let file = File::create(&self.config.output_path)?;
        let writer = TelemetryWriter::create(
            BufWriter::new(file),
            self.config.qpc_freq,
            self.config.t0_qpc,
        )?;
        *self.writer.lock().unwrap_or_else(|e| e.into_inner()) = Some(writer);
        self.stop_flag.store(false, Ordering::Release);
        self.running.store(true, Ordering::Release);

        let stop_flag = Arc::clone(&self.stop_flag);
        let stats = Arc::clone(&self.stats);
        let writer_slot = Arc::clone(&self.writer);
        let t0_qpc = self.config.t0_qpc;
        let qpc_freq = self.config.qpc_freq;
        let hb_interval = self
            .config
            .heartbeat_interval
            .max(Duration::from_millis(250));
        let poll_interval = self
            .config
            .cursor_poll_interval
            .max(Duration::from_millis(16));
        let focus_enabled = self.config.enable_focus_telemetry;

        let worker = thread::Builder::new()
            .name("acuta-linux-telemetry".to_string())
            .spawn(move || {
                let mut last_pos: Option<(i32, i32)> = None;
                let mut last_bounds: Option<WindowBounds> = None;
                let mut last_hb = Instant::now();
                let mut last_win = Instant::now();
                let mut hb_seq = 0u32;

                while !stop_flag.load(Ordering::Acquire) {
                    let t_us = elapsed_us(t0_qpc, qpc_freq);

                    if let Some(pos) = query_pointer_pos() {
                        if last_pos != Some(pos) {
                            last_pos = Some(pos);
                            if let Ok(mut guard) = writer_slot.lock() {
                                if let Some(ref mut w) = *guard {
                                    if w.write_record(
                                        t_us,
                                        &TelemetryPayload::Move { x: pos.0, y: pos.1 },
                                    )
                                    .is_ok()
                                    {
                                        if let Ok(mut st) = stats.lock() {
                                            st.move_records_written += 1;
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if focus_enabled && last_win.elapsed() >= Duration::from_millis(120) {
                        last_win = Instant::now();
                        if let Some(bounds) = query_active_window_bounds() {
                            if last_bounds != Some(bounds) {
                                last_bounds = Some(bounds);
                                if let Ok(mut guard) = writer_slot.lock() {
                                    if let Some(ref mut w) = *guard {
                                        if w.write_record(
                                            t_us,
                                            &TelemetryPayload::WindowBounds(bounds),
                                        )
                                        .is_ok()
                                        {
                                            if let Ok(mut st) = stats.lock() {
                                                st.window_bounds_written += 1;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if last_hb.elapsed() >= hb_interval {
                        last_hb = Instant::now();
                        if let Ok(mut guard) = writer_slot.lock() {
                            if let Some(ref mut w) = *guard {
                                if w.write_heartbeat(t_us, hb_seq).is_ok() {
                                    hb_seq = hb_seq.wrapping_add(1);
                                    if let Ok(mut st) = stats.lock() {
                                        st.heartbeats_written += 1;
                                    }
                                }
                            }
                        }
                    }

                    thread::sleep(poll_interval);
                }
            })
            .map_err(|e| InputRecorderError::Platform(e.to_string()))?;

        self.worker = Some(worker);
        Ok(())
    }

    fn stop(&mut self) -> Result<InputRecorderStats, InputRecorderError> {
        if !self.running.load(Ordering::Acquire) {
            return Err(InputRecorderError::NotRunning);
        }
        self.stop_flag.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        if let Ok(mut guard) = self.writer.lock() {
            if let Some(mut w) = guard.take() {
                let _ = w.flush();
            }
        }
        self.running.store(false, Ordering::Release);
        Ok(self.stats())
    }

    fn emit_marker(&self, marker: Marker) -> Result<(), InputRecorderError> {
        if !self.running.load(Ordering::Acquire) {
            return Err(InputRecorderError::NotRunning);
        }
        let t_us = elapsed_us(self.config.t0_qpc, self.config.qpc_freq);
        let mut guard = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ref mut w) = *guard else {
            return Err(InputRecorderError::NotRunning);
        };
        w.write_record(t_us, &TelemetryPayload::Marker(marker))?;
        if let Ok(mut st) = self.stats.lock() {
            st.markers_written += 1;
        }
        Ok(())
    }

    fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    fn stats(&self) -> InputRecorderStats {
        self.stats.lock().map(|s| *s).unwrap_or_default()
    }
}

impl Drop for LinuxInputRecorder {
    fn drop(&mut self) {
        if self.running.load(Ordering::Acquire) {
            let _ = self.stop();
        }
    }
}
