use crate::{InputRecorder, InputRecorderConfig, InputRecorderError, InputRecorderStats};
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::BufWriter;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use telemetry_format::{ButtonAction, Marker, MouseButton, TelemetryPayload, TelemetryWriter};

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

const K_CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE: i32 = 1;
const K_CG_MOUSE_BUTTON_LEFT: u32 = 0;
const K_CG_MOUSE_BUTTON_RIGHT: u32 = 1;
const K_CG_MOUSE_BUTTON_CENTER: u32 = 2;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *const c_void) -> CGPoint;
    fn CGEventSourceButtonState(state_id: i32, button: u32) -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const c_void);
}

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
    let ev = unsafe { CGEventCreate(ptr::null()) };
    if ev.is_null() {
        return None;
    }
    let pt = unsafe { CGEventGetLocation(ev) };
    unsafe { CFRelease(ev) };
    Some((pt.x.round() as i32, pt.y.round() as i32))
}

fn query_button_states() -> [bool; 3] {
    unsafe {
        [
            CGEventSourceButtonState(
                K_CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE,
                K_CG_MOUSE_BUTTON_LEFT,
            ),
            CGEventSourceButtonState(
                K_CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE,
                K_CG_MOUSE_BUTTON_RIGHT,
            ),
            CGEventSourceButtonState(
                K_CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE,
                K_CG_MOUSE_BUTTON_CENTER,
            ),
        ]
    }
}

pub struct MacOsInputRecorder {
    config: InputRecorderConfig,
    running: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    stats: Arc<Mutex<InputRecorderStats>>,
    writer: Arc<Mutex<Option<TelemetryWriter<BufWriter<File>>>>>,
    worker: Option<JoinHandle<()>>,
}

impl MacOsInputRecorder {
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

impl InputRecorder for MacOsInputRecorder {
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

        let worker = thread::Builder::new()
            .name("acuta-macos-telemetry".to_string())
            .spawn(move || {
                let mut last_pos: Option<(i32, i32)> = None;
                let mut last_btns = [false; 3];
                let mut last_hb = Instant::now();
                let mut hb_seq = 0u32;
                let btn_kinds = [MouseButton::Left, MouseButton::Right, MouseButton::Middle];

                while !stop_flag.load(Ordering::Acquire) {
                    let t_us = elapsed_us(t0_qpc, qpc_freq);
                    let pos = query_pointer_pos();
                    if let Some(p) = pos {
                        if last_pos != Some(p) {
                            last_pos = Some(p);
                            if let Ok(mut guard) = writer_slot.lock() {
                                if let Some(ref mut w) = *guard {
                                    if w.write_record(
                                        t_us,
                                        &TelemetryPayload::Move { x: p.0, y: p.1 },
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

                    let btns = query_button_states();
                    let (bx, by) = pos.or(last_pos).unwrap_or((0, 0));
                    for i in 0..3 {
                        if btns[i] != last_btns[i] {
                            last_btns[i] = btns[i];
                            let action = if btns[i] {
                                ButtonAction::Down
                            } else {
                                ButtonAction::Up
                            };
                            if let Ok(mut guard) = writer_slot.lock() {
                                if let Some(ref mut w) = *guard {
                                    if w.write_record(
                                        t_us,
                                        &TelemetryPayload::Button {
                                            x: bx,
                                            y: by,
                                            button: btn_kinds[i],
                                            action,
                                        },
                                    )
                                    .is_ok()
                                    {
                                        if let Ok(mut st) = stats.lock() {
                                            st.button_records_written += 1;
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

                    thread::sleep(Duration::from_millis(8));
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

impl Drop for MacOsInputRecorder {
    fn drop(&mut self) {
        if self.running.load(Ordering::Acquire) {
            let _ = self.stop();
        }
    }
}
