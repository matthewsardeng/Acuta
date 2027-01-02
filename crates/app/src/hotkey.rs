use crate::session::StartTargetRequest;
use encode::QualityMode;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[cfg(target_os = "macos")]
pub const DEFAULT_HOTKEY: &str = "Cmd+Shift+R";
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_HOTKEY: &str = "Ctrl+Shift+R";
#[cfg(target_os = "macos")]
pub const DEFAULT_PAUSE_HOTKEY: &str = "Cmd+Shift+P";
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_PAUSE_HOTKEY: &str = "Ctrl+Shift+P";
#[cfg(target_os = "macos")]
pub const DEFAULT_ZOOM_MARK_HOTKEY: &str = "Cmd+Option+Z";
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_ZOOM_MARK_HOTKEY: &str = "Ctrl+Alt+Z";
pub const DEFAULT_COUNTDOWN_SECONDS: u8 = 0;

fn default_pause_hotkey() -> String {
    DEFAULT_PAUSE_HOTKEY.to_string()
}

fn default_zoom_mark_hotkey() -> String {
    DEFAULT_ZOOM_MARK_HOTKEY.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    System,
    Dark,
    Light,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CapturePreferences {
    #[serde(default)]
    pub target: Option<StartTargetRequest>,
    #[serde(default)]
    pub fps_cap: Option<f64>,
    #[serde(default = "default_true")]
    pub record_mic: bool,
    #[serde(default = "default_true")]
    pub record_system: bool,
    #[serde(default)]
    pub quality_mode: QualityMode,
}

impl Default for CapturePreferences {
    fn default() -> Self {
        Self {
            target: None,
            fps_cap: None,
            record_mic: true,
            record_system: true,
            quality_mode: QualityMode::Standard,
        }
    }
}

pub fn normalize_device_id(id: Option<String>) -> Option<String> {
    id.and_then(|raw| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppSettings {
    pub global_hotkey: String,
    #[serde(default = "default_pause_hotkey")]
    pub pause_hotkey: String,
    #[serde(default = "default_zoom_mark_hotkey")]
    pub zoom_mark_hotkey: String,
    #[serde(default)]
    pub theme: ThemePreference,
    pub countdown_seconds: u8,
    pub recordings_dir: String,
    #[serde(default)]
    pub show_debug_stats: bool,
    #[serde(default)]
    pub first_run_completed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mic_device_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_device_id: Option<String>,
    #[serde(default)]
    pub capture_prefs: CapturePreferences,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            global_hotkey: DEFAULT_HOTKEY.to_string(),
            pause_hotkey: DEFAULT_PAUSE_HOTKEY.to_string(),
            zoom_mark_hotkey: DEFAULT_ZOOM_MARK_HOTKEY.to_string(),
            theme: ThemePreference::System,
            countdown_seconds: DEFAULT_COUNTDOWN_SECONDS,
            recordings_dir: default_recordings_dir().to_string_lossy().into_owned(),
            show_debug_stats: false,
            first_run_completed: false,
            mic_device_id: None,
            system_device_id: None,
            capture_prefs: CapturePreferences::default(),
        }
    }
}

impl AppSettings {
    pub fn sanitize(mut self) -> Result<Self, String> {
        let parsed_record = parse_hotkey(&self.global_hotkey)?;
        self.global_hotkey = parsed_record.canonical();

        if self.pause_hotkey.trim().is_empty() {
            self.pause_hotkey = DEFAULT_PAUSE_HOTKEY.to_string();
        }
        let parsed_pause = parse_hotkey(&self.pause_hotkey)?;
        if parsed_record == parsed_pause {
            return Err(format!(
                "Start/Stop and Pause/Resume hotkeys cannot both be '{}'",
                parsed_record.canonical()
            ));
        }
        self.pause_hotkey = parsed_pause.canonical();

        if self.zoom_mark_hotkey.trim().is_empty() {
            self.zoom_mark_hotkey = DEFAULT_ZOOM_MARK_HOTKEY.to_string();
        }
        let parsed_zoom_mark = parse_hotkey(&self.zoom_mark_hotkey)?;
        if parsed_zoom_mark == parsed_record || parsed_zoom_mark == parsed_pause {
            return Err(format!(
                "Mark Zoom hotkey '{}' conflicts with another recording hotkey",
                parsed_zoom_mark.canonical()
            ));
        }
        self.zoom_mark_hotkey = parsed_zoom_mark.canonical();

        self.countdown_seconds = match self.countdown_seconds {
            0 | 3 | 5 => self.countdown_seconds,
            other => {
                return Err(format!(
                    "unsupported countdown value {other}s (allowed: 0, 3, 5)"
                ))
            }
        };
        if self.recordings_dir.trim().is_empty() {
            self.recordings_dir = default_recordings_dir().to_string_lossy().into_owned();
        }
        if let Some(fps) = self.capture_prefs.fps_cap {
            if !fps.is_finite() || fps <= 0.0 {
                self.capture_prefs.fps_cap = None;
            }
        }
        self.mic_device_id = normalize_device_id(self.mic_device_id);
        self.system_device_id = normalize_device_id(self.system_device_id);
        Ok(self)
    }

    pub fn hotkey_bindings(&self) -> Result<HotkeyBindings, String> {
        Ok(HotkeyBindings {
            toggle_record: parse_hotkey(&self.global_hotkey)?,
            toggle_pause: parse_hotkey(&self.pause_hotkey)?,
            mark_zoom: parse_hotkey(&self.zoom_mark_hotkey)?,
        })
    }

    pub fn load(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str::<Self>(&raw)
            .ok()
            .and_then(|s| s.sanitize().ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("create settings dir failed: {e}"))?;
            }
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("serialize settings failed: {e}"))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| format!("write temp settings failed: {e}"))?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("commit settings failed: {e}")
        })
    }
}

pub fn default_settings_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local_app_data)
            .join("Acuta")
            .join("settings.json");
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("Acuta")
            .join("settings.json");
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join("acuta").join("settings.json");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("acuta")
                .join("settings.json");
        }
    }
    std::env::temp_dir().join("acuta_settings.json")
}

pub fn default_recordings_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(user_profile) = std::env::var("USERPROFILE") {
            return PathBuf::from(user_profile).join("Videos").join("Acuta");
        } else if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local_app_data)
                .join("Acuta")
                .join("Recordings");
        }
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join("Movies").join("Acuta");
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(xdg_videos) = std::env::var("XDG_VIDEOS_DIR") {
            if !xdg_videos.trim().is_empty() {
                return PathBuf::from(xdg_videos).join("Acuta");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join("Videos").join("Acuta");
        }
    }
    std::env::temp_dir().join("Acuta")
}

pub const MOD_ALT_BIT: u32 = 0x0001;
pub const MOD_CONTROL_BIT: u32 = 0x0002;
pub const MOD_SHIFT_BIT: u32 = 0x0004;
pub const MOD_WIN_BIT: u32 = 0x0008;
pub const MOD_NOREPEAT_BIT: u32 = 0x4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    ToggleRecord,
    TogglePause,
    MarkZoom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeySpec {
    pub modifiers: u32,
    pub vk: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeyBindings {
    pub toggle_record: HotkeySpec,
    pub toggle_pause: HotkeySpec,
    pub mark_zoom: HotkeySpec,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HotkeyRegistrationReport {
    pub toggle_record_error: Option<String>,
    pub toggle_pause_error: Option<String>,
    pub mark_zoom_error: Option<String>,
}

impl HotkeyRegistrationReport {
    pub fn combined_error(&self) -> Option<String> {
        let errs: Vec<&str> = [
            self.toggle_record_error.as_deref(),
            self.toggle_pause_error.as_deref(),
            self.mark_zoom_error.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect();
        if errs.is_empty() {
            None
        } else {
            Some(errs.join("; "))
        }
    }
}

impl HotkeySpec {
    pub fn canonical(self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(5);
        if (self.modifiers & MOD_CONTROL_BIT) != 0 {
            parts.push("Ctrl".to_string());
        }
        if (self.modifiers & MOD_ALT_BIT) != 0 {
            parts.push("Alt".to_string());
        }
        if (self.modifiers & MOD_SHIFT_BIT) != 0 {
            parts.push("Shift".to_string());
        }
        if (self.modifiers & MOD_WIN_BIT) != 0 {
            #[cfg(target_os = "macos")]
            parts.push("Cmd".to_string());
            #[cfg(target_os = "linux")]
            parts.push("Super".to_string());
            #[cfg(not(any(target_os = "macos", target_os = "linux")))]
            parts.push("Win".to_string());
        }
        parts.push(vk_to_name(self.vk));
        parts.join("+")
    }
}

pub fn parse_hotkey(input: &str) -> Result<HotkeySpec, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("hotkey cannot be empty".to_string());
    }

    let mut modifiers = 0u32;
    let mut key: Option<u32> = None;

    for raw_part in trimmed.split('+') {
        let part = raw_part.trim();
        if part.is_empty() {
            return Err(format!("invalid hotkey syntax: '{input}'"));
        }
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => modifiers |= MOD_CONTROL_BIT,
            "alt" | "option" | "opt" => modifiers |= MOD_ALT_BIT,
            "shift" => modifiers |= MOD_SHIFT_BIT,
            "win" | "super" | "meta" | "cmd" | "command" => modifiers |= MOD_WIN_BIT,
            other => {
                if key.is_some() {
                    return Err(format!("hotkey '{input}' specifies more than one key"));
                }
                key = Some(name_to_vk(other)?);
            }
        }
    }

    let vk = key.ok_or_else(|| format!("hotkey '{input}' is missing a main key"))?;
    if modifiers == 0 {
        return Err(
            "global hotkey must include at least one modifier (Ctrl, Alt, Shift, or Win)"
                .to_string(),
        );
    }

    Ok(HotkeySpec { modifiers, vk })
}

fn name_to_vk(name: &str) -> Result<u32, String> {
    if name.len() == 1 {
        let ch = name.as_bytes()[0].to_ascii_uppercase();
        if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
            return Ok(u32::from(ch));
        }
    }
    if let Some(rest) = name.strip_prefix('f') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=12).contains(&n) {
                return Ok(0x70 + (n - 1));
            }
        }
    }
    match name {
        "space" => Ok(0x20),
        _ => Err(format!(
            "unsupported hotkey key '{name}' (use A-Z, 0-9, F1-F12, or Space)"
        )),
    }
}

fn vk_to_name(vk: u32) -> String {
    if (0x41..=0x5A).contains(&vk) || (0x30..=0x39).contains(&vk) {
        return ((vk as u8) as char).to_string();
    }
    if (0x70..=0x7B).contains(&vk) {
        return format!("F{}", vk - 0x70 + 1);
    }
    if vk == 0x20 {
        return "Space".to_string();
    }
    format!("0x{vk:02X}")
}

pub struct GlobalHotkeyManager {
    #[cfg(target_os = "windows")]
    inner: win_impl::WinHotkeyHandle,
}

impl GlobalHotkeyManager {
    pub fn start<F>(
        initial: HotkeyBindings,
        on_action: F,
    ) -> Result<(Self, HotkeyRegistrationReport), String>
    where
        F: Fn(HotkeyAction) + Send + 'static,
    {
        #[cfg(target_os = "windows")]
        {
            let (inner, report) = win_impl::WinHotkeyHandle::start(initial, on_action)?;
            Ok((Self { inner }, report))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (initial, on_action);
            Ok((Self {}, HotkeyRegistrationReport::default()))
        }
    }

    pub fn rebind(&self, bindings: HotkeyBindings) -> Result<(), String> {
        if bindings.toggle_record == bindings.toggle_pause {
            return Err(format!(
                "Start/Stop and Pause/Resume hotkeys cannot both be '{}'",
                bindings.toggle_record.canonical()
            ));
        }
        if bindings.mark_zoom == bindings.toggle_record
            || bindings.mark_zoom == bindings.toggle_pause
        {
            return Err(format!(
                "Mark Zoom hotkey '{}' conflicts with another recording hotkey",
                bindings.mark_zoom.canonical()
            ));
        }
        #[cfg(target_os = "windows")]
        {
            self.inner.rebind(bindings)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = bindings;
            Ok(())
        }
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::{
        HotkeyAction, HotkeyBindings, HotkeyRegistrationReport, HotkeySpec, MOD_NOREPEAT_BIT,
    };
    use std::sync::mpsc;
    use std::sync::Mutex;
    use std::thread::{self, JoinHandle};
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY, WM_QUIT,
    };

    const HOTKEY_ID_TOGGLE_RECORD: i32 = 0x5245;
    const HOTKEY_ID_TOGGLE_PAUSE: i32 = 0x5246;
    const HOTKEY_ID_MARK_ZOOM: i32 = 0x5247;
    const WM_REBIND_HOTKEY: u32 = WM_APP + 1;

    struct RebindCommand {
        bindings: HotkeyBindings,
        reply: mpsc::Sender<Result<(), String>>,
    }

    pub struct WinHotkeyHandle {
        thread_id: u32,
        rebind_slot: std::sync::Arc<Mutex<Option<RebindCommand>>>,
        join: Option<JoinHandle<()>>,
    }

    impl WinHotkeyHandle {
        pub fn start<F>(
            initial: HotkeyBindings,
            on_action: F,
        ) -> Result<(Self, HotkeyRegistrationReport), String>
        where
            F: Fn(HotkeyAction) + Send + 'static,
        {
            let (ready_tx, ready_rx) = mpsc::channel::<(u32, HotkeyRegistrationReport)>();
            let rebind_slot: std::sync::Arc<Mutex<Option<RebindCommand>>> =
                std::sync::Arc::new(Mutex::new(None));
            let rebind_clone = std::sync::Arc::clone(&rebind_slot);

            let join = thread::Builder::new()
                .name("recorder-hotkey".to_string())
                .spawn(move || {
                    let tid = unsafe { GetCurrentThreadId() };

                    let mut msg = MSG::default();
                    unsafe {
                        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                    }

                    let mut record_registered = false;
                    let mut pause_registered = false;
                    let mut zoom_mark_registered = false;
                    let mut report = HotkeyRegistrationReport::default();

                    match register_spec(
                        HOTKEY_ID_TOGGLE_RECORD,
                        "Start/Stop",
                        initial.toggle_record,
                    ) {
                        Ok(()) => record_registered = true,
                        Err(err) => report.toggle_record_error = Some(err),
                    }

                    match register_spec(
                        HOTKEY_ID_TOGGLE_PAUSE,
                        "Pause/Resume",
                        initial.toggle_pause,
                    ) {
                        Ok(()) => pause_registered = true,
                        Err(err) => report.toggle_pause_error = Some(err),
                    }

                    match register_spec(HOTKEY_ID_MARK_ZOOM, "Mark Zoom", initial.mark_zoom) {
                        Ok(()) => zoom_mark_registered = true,
                        Err(err) => report.mark_zoom_error = Some(err),
                    }

                    let _ = ready_tx.send((tid, report));

                    let mut current = initial;
                    loop {
                        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
                        if ret.0 <= 0 {
                            break;
                        }
                        match msg.message {
                            WM_HOTKEY => {
                                let id = msg.wParam.0 as i32;
                                if id == HOTKEY_ID_TOGGLE_RECORD {
                                    on_action(HotkeyAction::ToggleRecord);
                                } else if id == HOTKEY_ID_TOGGLE_PAUSE {
                                    on_action(HotkeyAction::TogglePause);
                                } else if id == HOTKEY_ID_MARK_ZOOM {
                                    on_action(HotkeyAction::MarkZoom);
                                }
                            }
                            WM_REBIND_HOTKEY => {
                                let cmd = rebind_clone.lock().ok().and_then(|mut g| g.take());
                                if let Some(cmd) = cmd {
                                    let prev_record = record_registered;
                                    let prev_pause = pause_registered;
                                    let prev_zoom = zoom_mark_registered;

                                    unregister_if(&mut record_registered, HOTKEY_ID_TOGGLE_RECORD);
                                    unregister_if(&mut pause_registered, HOTKEY_ID_TOGGLE_PAUSE);
                                    unregister_if(&mut zoom_mark_registered, HOTKEY_ID_MARK_ZOOM);

                                    let rec_res = register_spec(
                                        HOTKEY_ID_TOGGLE_RECORD,
                                        "Start/Stop",
                                        cmd.bindings.toggle_record,
                                    );
                                    record_registered = rec_res.is_ok();
                                    let pause_res = register_spec(
                                        HOTKEY_ID_TOGGLE_PAUSE,
                                        "Pause/Resume",
                                        cmd.bindings.toggle_pause,
                                    );
                                    pause_registered = pause_res.is_ok();
                                    let zoom_res = register_spec(
                                        HOTKEY_ID_MARK_ZOOM,
                                        "Mark Zoom",
                                        cmd.bindings.mark_zoom,
                                    );
                                    zoom_mark_registered = zoom_res.is_ok();

                                    if rec_res.is_ok() && pause_res.is_ok() && zoom_res.is_ok() {
                                        current = cmd.bindings;
                                        let _ = cmd.reply.send(Ok(()));
                                    } else {
                                        unregister_if(
                                            &mut record_registered,
                                            HOTKEY_ID_TOGGLE_RECORD,
                                        );
                                        unregister_if(
                                            &mut pause_registered,
                                            HOTKEY_ID_TOGGLE_PAUSE,
                                        );
                                        unregister_if(
                                            &mut zoom_mark_registered,
                                            HOTKEY_ID_MARK_ZOOM,
                                        );
                                        if prev_record {
                                            record_registered = register_spec(
                                                HOTKEY_ID_TOGGLE_RECORD,
                                                "Start/Stop",
                                                current.toggle_record,
                                            )
                                            .is_ok();
                                        }
                                        if prev_pause {
                                            pause_registered = register_spec(
                                                HOTKEY_ID_TOGGLE_PAUSE,
                                                "Pause/Resume",
                                                current.toggle_pause,
                                            )
                                            .is_ok();
                                        }
                                        if prev_zoom {
                                            zoom_mark_registered = register_spec(
                                                HOTKEY_ID_MARK_ZOOM,
                                                "Mark Zoom",
                                                current.mark_zoom,
                                            )
                                            .is_ok();
                                        }
                                        let err = [rec_res.err(), pause_res.err(), zoom_res.err()]
                                            .into_iter()
                                            .flatten()
                                            .collect::<Vec<_>>()
                                            .join("; ");
                                        let _ = cmd.reply.send(Err(err));
                                    }
                                }
                            }
                            _ => {}
                        }
                    }

                    unregister_if(&mut record_registered, HOTKEY_ID_TOGGLE_RECORD);
                    unregister_if(&mut pause_registered, HOTKEY_ID_TOGGLE_PAUSE);
                    unregister_if(&mut zoom_mark_registered, HOTKEY_ID_MARK_ZOOM);
                })
                .map_err(|e| format!("failed to spawn hotkey thread: {e}"))?;

            let (thread_id, report) = ready_rx
                .recv()
                .map_err(|_| "hotkey thread exited unexpectedly".to_string())?;

            Ok((
                Self {
                    thread_id,
                    rebind_slot,
                    join: Some(join),
                },
                report,
            ))
        }

        pub fn rebind(&self, bindings: HotkeyBindings) -> Result<(), String> {
            let (tx, rx) = mpsc::channel();
            {
                let mut slot = self
                    .rebind_slot
                    .lock()
                    .map_err(|_| "hotkey lock poisoned".to_string())?;
                *slot = Some(RebindCommand {
                    bindings,
                    reply: tx,
                });
            }
            unsafe {
                PostThreadMessageW(self.thread_id, WM_REBIND_HOTKEY, WPARAM(0), LPARAM(0))
                    .map_err(|e| format!("PostThreadMessageW(rebind) failed: {e}"))?;
            }
            rx.recv()
                .map_err(|_| "hotkey thread did not answer rebind".to_string())?
        }
    }

    impl Drop for WinHotkeyHandle {
        fn drop(&mut self) {
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
    }

    fn unregister_if(registered: &mut bool, id: i32) {
        if *registered {
            unsafe {
                let _ = UnregisterHotKey(None, id);
            }
            *registered = false;
        }
    }

    fn register_spec(id: i32, label: &str, spec: HotkeySpec) -> Result<(), String> {
        let mods = HOT_KEY_MODIFIERS(spec.modifiers | MOD_NOREPEAT_BIT);
        unsafe { RegisterHotKey(None, id, mods, spec.vk) }.map_err(|e| {
            format!(
                "failed to register {label} hotkey '{}': {e} (already in use by another app)",
                spec.canonical()
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hotkey_accepts_modifiers_letters_digits_function_keys_and_canonicalizes() {
        let spec = parse_hotkey("shift + ctrl + r").expect("parse Ctrl+Shift+R");
        assert_eq!(spec.modifiers, MOD_CONTROL_BIT | MOD_SHIFT_BIT);
        assert_eq!(spec.vk, u32::from(b'R'));
        assert_eq!(spec.canonical(), "Ctrl+Shift+R");

        let f9 = parse_hotkey("Alt+F9").expect("parse Alt+F9");
        assert_eq!(f9.modifiers, MOD_ALT_BIT);
        assert_eq!(f9.vk, 0x78);
        assert_eq!(f9.canonical(), "Alt+F9");

        let space = parse_hotkey("Ctrl+Alt+Space").expect("parse Space");
        assert_eq!(space.vk, 0x20);
        assert_eq!(space.canonical(), "Ctrl+Alt+Space");

        let opt = parse_hotkey("Cmd+Option+Z").expect("parse Cmd+Option+Z");
        assert_eq!(opt.modifiers, MOD_WIN_BIT | MOD_ALT_BIT);
        assert_eq!(opt.vk, u32::from(b'Z'));
    }

    #[test]
    fn parse_hotkey_rejects_unmodified_empty_or_invalid_specs() {
        assert!(parse_hotkey("").is_err());
        assert!(parse_hotkey("R").is_err());
        assert!(parse_hotkey("Ctrl+").is_err());
        assert!(parse_hotkey("Ctrl+A+B").is_err());
        assert!(parse_hotkey("Ctrl+F13").is_err());
    }

    #[test]
    fn settings_round_trip_sanitize_and_reject_duplicate_hotkeys() {
        let tmp = std::env::temp_dir().join(format!(
            "recorder_settings_test_{}.json",
            std::process::id()
        ));
        let settings = AppSettings {
            global_hotkey: "shift+ctrl+f10".to_string(),
            pause_hotkey: "shift+ctrl+f9".to_string(),
            zoom_mark_hotkey: "alt+ctrl+z".to_string(),
            theme: ThemePreference::Light,
            countdown_seconds: 3,
            recordings_dir: tmp.parent().unwrap().to_string_lossy().into_owned(),
            show_debug_stats: true,
            first_run_completed: true,
            mic_device_id: Some("  {0.0.1.00000000}.{mic-guid}  ".to_string()),
            system_device_id: Some("   ".to_string()),
            capture_prefs: CapturePreferences {
                target: Some(StartTargetRequest::Display {
                    display_id: "\\\\.\\DISPLAY1".to_string(),
                }),
                fps_cap: Some(60.0),
                record_mic: false,
                record_system: true,
                quality_mode: QualityMode::Standard,
            },
        }
        .sanitize()
        .expect("sanitize settings");
        assert_eq!(settings.global_hotkey, "Ctrl+Shift+F10");
        assert_eq!(settings.pause_hotkey, "Ctrl+Shift+F9");
        assert_eq!(settings.zoom_mark_hotkey, "Ctrl+Alt+Z");
        assert_eq!(settings.theme, ThemePreference::Light);
        assert_eq!(
            settings.mic_device_id.as_deref(),
            Some("{0.0.1.00000000}.{mic-guid}")
        );
        assert_eq!(settings.system_device_id, None);

        settings.save(&tmp).expect("save settings");
        let loaded = AppSettings::load(&tmp);
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(loaded, settings);

        let legacy_json = r#"{
            "global_hotkey": "Ctrl+Shift+R",
            "countdown_seconds": 0,
            "recordings_dir": "C:\\Recordings"
        }"#;
        let legacy = serde_json::from_str::<AppSettings>(legacy_json)
            .expect("deserialize legacy settings")
            .sanitize()
            .expect("sanitize legacy settings");
        assert_eq!(legacy.mic_device_id, None);
        assert_eq!(legacy.system_device_id, None);
        assert_eq!(legacy.zoom_mark_hotkey, DEFAULT_ZOOM_MARK_HOTKEY);
        assert_eq!(legacy.theme, ThemePreference::System);

        let dup = AppSettings {
            global_hotkey: "Ctrl+Shift+F10".to_string(),
            pause_hotkey: "shift+ctrl+f10".to_string(),
            ..AppSettings::default()
        };
        assert!(dup.sanitize().is_err());

        let dup_zoom = AppSettings {
            global_hotkey: "Ctrl+Shift+F10".to_string(),
            pause_hotkey: "Ctrl+Shift+F9".to_string(),
            zoom_mark_hotkey: "ctrl+shift+f10".to_string(),
            ..AppSettings::default()
        };
        assert!(dup_zoom.sanitize().is_err());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn global_hotkey_manager_starts_rebinds_detects_conflicts_and_stops_cleanly() {
        let initial = HotkeyBindings {
            toggle_record: parse_hotkey("Ctrl+Alt+Shift+F11").expect("initial record hotkey"),
            toggle_pause: parse_hotkey("Ctrl+Alt+Shift+F10").expect("initial pause hotkey"),
            mark_zoom: parse_hotkey("Ctrl+Alt+Shift+F8").expect("initial zoom mark hotkey"),
        };
        let (mgr1, report1) =
            GlobalHotkeyManager::start(initial, |_| {}).expect("start first hotkey manager");
        if report1.combined_error().is_none() {
            // A second manager trying to claim the same hotkeys must report conflicts without crashing.
            let (_mgr2, report2) =
                GlobalHotkeyManager::start(initial, |_| {}).expect("start conflicting manager");
            assert!(
                report2.combined_error().is_some(),
                "expected conflict error when hotkeys are already registered"
            );

            let next = HotkeyBindings {
                toggle_record: parse_hotkey("Ctrl+Alt+Shift+F12").expect("rebind record hotkey"),
                toggle_pause: parse_hotkey("Ctrl+Alt+Shift+F9").expect("rebind pause hotkey"),
                mark_zoom: parse_hotkey("Ctrl+Alt+Shift+F7").expect("rebind zoom mark hotkey"),
            };
            mgr1.rebind(next).expect("rebind should succeed");
        }
    }
}
