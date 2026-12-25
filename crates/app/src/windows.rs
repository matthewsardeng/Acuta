use crate::app_state::AppState;
use crate::export_manager::ExportJobPhase;
use crate::session::RecordingPhase;
#[cfg(target_os = "windows")]
use capture_win::{
    enumerate_displays, get_window_display_affinity, set_window_exclude_from_capture, RectPx,
    DISPLAY_AFFINITY_EXCLUDE_FROM_CAPTURE,
};
#[cfg(not(target_os = "windows"))]
use capture_win::{enumerate_displays, RectPx};
use serde::Serialize;
#[cfg(target_os = "windows")]
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

#[cfg(target_os = "windows")]
const ACRYLIC_DARK_TINT: (u8, u8, u8, u8) = (18, 18, 20, 215);

pub const MAIN_WINDOW_LABEL: &str = "main";
pub const REGION_OVERLAY_LABEL: &str = "region-overlay";
pub const RECORDING_PILL_LABEL: &str = "recording-pill";
pub const DEBUG_VIEWER_LABEL: &str = "debug-viewer";
pub const EDITOR_WINDOW_LABEL: &str = "editor";

pub const CAPTURE_WINDOW_WIDTH: f64 = 852.0;
pub const CAPTURE_WINDOW_MIN_HEIGHT: f64 = 84.0;
pub const CAPTURE_WINDOW_DEFAULT_HEIGHT: f64 = 104.0;
pub const CAPTURE_WINDOW_MAX_HEIGHT: f64 = 520.0;

const PILL_WIDTH_COLLAPSED: f64 = 476.0;
const PILL_HEIGHT_COLLAPSED: f64 = 64.0;
const PILL_WIDTH_DEBUG: f64 = 500.0;
const PILL_HEIGHT_DEBUG: f64 = 104.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VibrancyMode {
    Mica,
    Acrylic,
    Vibrancy,
    None,
}

pub fn clamp_capture_window_height(height: f64) -> f64 {
    if !height.is_finite() {
        return CAPTURE_WINDOW_DEFAULT_HEIGHT;
    }
    height.clamp(CAPTURE_WINDOW_MIN_HEIGHT, CAPTURE_WINDOW_MAX_HEIGHT)
}

#[cfg(any(target_os = "windows", test))]
fn select_vibrancy<E1, E2>(
    try_mica: impl FnOnce() -> Result<(), E1>,
    try_acrylic: impl FnOnce() -> Result<(), E2>,
) -> VibrancyMode {
    if try_mica().is_ok() {
        VibrancyMode::Mica
    } else if try_acrylic().is_ok() {
        VibrancyMode::Acrylic
    } else {
        VibrancyMode::None
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn apply_window_vibrancy(window: &WebviewWindow) -> VibrancyMode {
    select_vibrancy(
        || window_vibrancy::apply_mica(window, Some(true)),
        || window_vibrancy::apply_acrylic(window, Some(ACRYLIC_DARK_TINT)),
    )
}

#[cfg(target_os = "macos")]
pub(crate) fn apply_window_vibrancy(window: &WebviewWindow) -> VibrancyMode {
    match window_vibrancy::apply_vibrancy(
        window,
        window_vibrancy::NSVisualEffectMaterial::HudWindow,
        None,
        None,
    ) {
        Ok(()) => VibrancyMode::Vibrancy,
        Err(_) => VibrancyMode::None,
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(crate) fn apply_window_vibrancy(_window: &WebviewWindow) -> VibrancyMode {
    VibrancyMode::None
}

#[cfg(target_os = "windows")]
pub(crate) fn apply_capture_exclusion(window: &WebviewWindow) -> Result<(), String> {
    let hwnd = window
        .hwnd()
        .map_err(|e| format!("failed to read window HWND: {e}"))?;
    let raw = hwnd.0 as isize;
    set_window_exclude_from_capture(raw, true)?;
    let actual = get_window_display_affinity(raw)?;
    if actual != DISPLAY_AFFINITY_EXCLUDE_FROM_CAPTURE {
        return Err(format!(
            "WDA_EXCLUDEFROMCAPTURE verification mismatch: got 0x{actual:X}"
        ));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub(crate) fn apply_capture_exclusion(window: &WebviewWindow) -> Result<(), String> {
    if let Ok(ns_window) = window.ns_window() {
        #[link(name = "objc")]
        extern "C" {
            fn sel_registerName(name: *const std::ffi::c_char) -> *mut std::ffi::c_void;
            fn objc_msgSend(
                receiver: *mut std::ffi::c_void,
                sel: *mut std::ffi::c_void,
                arg: usize,
            );
        }
        if !ns_window.is_null() {
            unsafe {
                let sel = sel_registerName(c"setSharingType:".as_ptr());
                objc_msgSend(ns_window, sel, 0);
            }
        }
    }
    Ok(())
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(crate) fn apply_capture_exclusion(_window: &WebviewWindow) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "windows")]
static DRAG_ACTIVE: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "windows")]
struct DragActiveGuard;

#[cfg(target_os = "windows")]
impl Drop for DragActiveGuard {
    fn drop(&mut self) {
        DRAG_ACTIVE.store(false, Ordering::Release);
    }
}

#[cfg(any(target_os = "windows", test))]
pub fn compute_drag_window_position(
    cursor_x: i32,
    cursor_y: i32,
    offset_x: i32,
    offset_y: i32,
) -> (i32, i32) {
    (
        cursor_x.saturating_sub(offset_x),
        cursor_y.saturating_sub(offset_y),
    )
}

#[cfg(target_os = "windows")]
pub(crate) fn begin_native_window_drag(window: &WebviewWindow) -> Result<bool, String> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, SM_SWAPBUTTON};

    let primary_vk = unsafe {
        if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            i32::from(VK_RBUTTON.0)
        } else {
            i32::from(VK_LBUTTON.0)
        }
    };
    let is_pressed = move || (unsafe { GetAsyncKeyState(primary_vk) } as u16 & 0x8000) != 0;
    if !is_pressed() {
        return Ok(false);
    }

    if DRAG_ACTIVE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Ok(true);
    }
    let guard = DragActiveGuard;

    let mut start_pt = POINT::default();
    unsafe { GetCursorPos(&mut start_pt) }
        .map_err(|e| format!("failed to read cursor position: {e}"))?;
    let start_pos = window
        .outer_position()
        .map_err(|e| format!("failed to read window outer position: {e}"))?;
    let offset_x = start_pt.x.saturating_sub(start_pos.x);
    let offset_y = start_pt.y.saturating_sub(start_pos.y);

    let _ = window.set_focus();
    let win = window.clone();
    std::thread::Builder::new()
        .name("acuta-window-drag".to_string())
        .spawn(move || {
            let _guard = guard;
            let mut last_x = start_pt.x;
            let mut last_y = start_pt.y;
            loop {
                std::thread::sleep(std::time::Duration::from_millis(4));
                if !is_pressed() || !win.is_visible().unwrap_or(false) || win.hwnd().is_err() {
                    break;
                }
                let mut pt = POINT::default();
                if unsafe { GetCursorPos(&mut pt) }.is_err() {
                    break;
                }
                if pt.x != last_x || pt.y != last_y {
                    last_x = pt.x;
                    last_y = pt.y;
                    let (nx, ny) = compute_drag_window_position(pt.x, pt.y, offset_x, offset_y);
                    let _ = win.set_position(PhysicalPosition::new(nx, ny));
                }
            }
        })
        .map_err(|e| format!("failed to spawn window drag thread: {e}"))?;

    Ok(true)
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn begin_native_window_drag(window: &WebviewWindow) -> Result<bool, String> {
    window
        .start_dragging()
        .map_err(|e| format!("failed to start window drag: {e}"))?;
    Ok(true)
}

pub(crate) fn move_window_by_delta(
    window: &WebviewWindow,
    dx_logical: f64,
    dy_logical: f64,
) -> Result<(), String> {
    if !dx_logical.is_finite() || !dy_logical.is_finite() {
        return Ok(());
    }
    let pos = window
        .outer_position()
        .map_err(|e| format!("failed to read window position: {e}"))?;
    let scale = window.scale_factor().unwrap_or(1.0);
    let dx_px = (dx_logical * scale).round() as i32;
    let dy_px = (dy_logical * scale).round() as i32;
    if dx_px == 0 && dy_px == 0 {
        return Ok(());
    }
    window
        .set_position(PhysicalPosition::new(
            pos.x.saturating_add(dx_px),
            pos.y.saturating_add(dy_px),
        ))
        .map_err(|e| format!("failed to move window: {e}"))
}

pub(crate) fn show_and_focus_window(window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    #[cfg(target_os = "windows")]
    if window.label() == MAIN_WINDOW_LABEL {
        let _ = window.set_always_on_top(true);
    }
    let _ = window.set_focus();
}

pub fn should_exit_when_window_closes(
    other_visible_windows: bool,
    recording_active: bool,
    export_active: bool,
) -> bool {
    !other_visible_windows && !recording_active && !export_active
}

pub(crate) fn has_other_open_windows_or_activity(app: &AppHandle, excluding_label: &str) -> bool {
    const TRACKED_WINDOWS: [&str; 4] = [
        MAIN_WINDOW_LABEL,
        EDITOR_WINDOW_LABEL,
        DEBUG_VIEWER_LABEL,
        RECORDING_PILL_LABEL,
    ];
    let other_visible = TRACKED_WINDOWS.iter().any(|&label| {
        label != excluding_label
            && app
                .get_webview_window(label)
                .is_some_and(|w| w.is_visible().unwrap_or(false))
    });
    let (recording_active, export_active) = app
        .try_state::<AppState>()
        .map(|st| {
            let rec = st.recorder.phase() != RecordingPhase::Idle;
            let exp = matches!(
                st.export_manager.status().phase,
                ExportJobPhase::Running | ExportJobPhase::Cancelling
            );
            (rec, exp)
        })
        .unwrap_or((false, false));
    !should_exit_when_window_closes(other_visible, recording_active, export_active)
}

pub(crate) fn handle_capture_bar_close(app: &AppHandle) {
    if has_other_open_windows_or_activity(app, MAIN_WINDOW_LABEL) {
        if let Some(main_win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
            let _ = main_win.hide();
        }
        return;
    }
    if let Some(st) = app.try_state::<AppState>() {
        st.stop_recording_if_active();
    }
    app.exit(0);
}

pub(crate) fn restore_main_window(app: &AppHandle) {
    if let Some(main_win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        show_and_focus_window(&main_win);
    }
}

fn pill_logical_dimensions(show_debug_stats: bool) -> (f64, f64) {
    if show_debug_stats {
        (PILL_WIDTH_DEBUG, PILL_HEIGHT_DEBUG)
    } else {
        (PILL_WIDTH_COLLAPSED, PILL_HEIGHT_COLLAPSED)
    }
}

pub(crate) fn layout_recording_pill(pill: &WebviewWindow, show_debug_stats: bool) {
    let (logical_w, logical_h) = pill_logical_dimensions(show_debug_stats);
    if let Ok(displays) = enumerate_displays() {
        if let Some(primary) = displays.first() {
            let pill_w = (logical_w * primary.dpi_scale).round() as u32;
            let pill_h = (logical_h * primary.dpi_scale).round() as u32;
            let margin = (24.0 * primary.dpi_scale).round() as i32;
            let x =
                primary.work_area_px.x + ((primary.work_area_px.width as i32 - pill_w as i32) / 2);
            let y = primary.work_area_px.y + primary.work_area_px.height as i32
                - pill_h as i32
                - margin;
            let _ = pill.set_size(PhysicalSize::new(pill_w, pill_h));
            let _ = pill.set_position(PhysicalPosition::new(x, y));
            return;
        }
    }
    let _ = pill.set_size(tauri::LogicalSize::new(logical_w, logical_h));
}

pub(crate) fn show_recording_pill(app: &AppHandle, show_debug_stats: bool) -> Result<(), String> {
    if let Some(main_win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = main_win.hide();
    }

    if let Some(existing) = app.get_webview_window(RECORDING_PILL_LABEL) {
        layout_recording_pill(&existing, show_debug_stats);
        apply_capture_exclusion(&existing)?;
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let (init_w, init_h) = pill_logical_dimensions(show_debug_stats);
    let pill = WebviewWindowBuilder::new(
        app,
        RECORDING_PILL_LABEL,
        WebviewUrl::App("index.html?view=pill".into()),
    )
    .title("Acuta — Recording")
    .inner_size(init_w, init_h)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .visible(false)
    .build()
    .map_err(|e| format!("failed to create recording pill window: {e}"))?;

    layout_recording_pill(&pill, show_debug_stats);
    apply_capture_exclusion(&pill)?;
    let _ = pill.show();
    Ok(())
}

pub(crate) fn hide_recording_pill_and_restore_bar(app: &AppHandle) {
    if let Some(pill) = app.get_webview_window(RECORDING_PILL_LABEL) {
        let _ = pill.close();
    }
    restore_main_window(app);
}

pub(crate) fn open_region_overlay_blocking(
    app: &AppHandle,
    display_id: Option<String>,
    initial_rect_px: Option<RectPx>,
) -> Result<(), String> {
    let displays = enumerate_displays()?;
    let display = display_id
        .as_deref()
        .and_then(|id| displays.iter().find(|d| d.id.eq_ignore_ascii_case(id)))
        .or_else(|| displays.first())
        .ok_or_else(|| "no active display found for region selection".to_string())?;

    if let Some(existing) = app.get_webview_window(REGION_OVERLAY_LABEL) {
        let _ = existing.destroy();
        for _ in 0..40 {
            if app.get_webview_window(REGION_OVERLAY_LABEL).is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    }
    if let Some(main_win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = main_win.hide();
    }

    let b = display.bounds_px;
    let mut url = format!(
        "index.html?view=region&x={}&y={}&w={}&h={}&dpi={:.4}",
        b.x, b.y, b.width, b.height, display.dpi_scale
    );
    if let Some(r) = initial_rect_px.filter(|r| !r.is_empty() && b.contains_rect(*r)) {
        use std::fmt::Write;
        let _ = write!(
            &mut url,
            "&rx={}&ry={}&rw={}&rh={}",
            r.x - b.x,
            r.y - b.y,
            r.width,
            r.height
        );
    }

    let overlay = WebviewWindowBuilder::new(app, REGION_OVERLAY_LABEL, WebviewUrl::App(url.into()))
        .title("Select Capture Region")
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .visible(false)
        .build()
        .map_err(|e| format!("failed to open region overlay: {e}"))?;

    let _ = overlay.set_position(PhysicalPosition::new(b.x, b.y));
    let _ = overlay.set_size(PhysicalSize::new(b.width, b.height));
    // Re-apply after monitor move so any WM_DPICHANGED resize settles to exact physical bounds.
    let _ = overlay.set_position(PhysicalPosition::new(b.x, b.y));
    let _ = overlay.set_size(PhysicalSize::new(b.width, b.height));
    let _ = apply_capture_exclusion(&overlay);
    let _ = overlay.show();
    let _ = overlay.set_focus();
    Ok(())
}

pub(crate) fn finish_region_selection(app: &AppHandle, rect_px: Option<RectPx>) {
    if let Some(overlay) = app.get_webview_window(REGION_OVERLAY_LABEL) {
        let _ = overlay.destroy();
    }
    restore_main_window(app);
    let _ = app.emit("recorder://region-selected", rect_px);
}

fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut out, "%{byte:02X}");
        }
    }
    out
}

struct FramedWindowSpec {
    label: &'static str,
    view: &'static str,
    title: &'static str,
    open_event: &'static str,
    inner_size: (f64, f64),
    min_inner_size: (f64, f64),
    error_context: &'static str,
}

const EDITOR_WINDOW_SPEC: FramedWindowSpec = FramedWindowSpec {
    label: EDITOR_WINDOW_LABEL,
    view: "editor",
    title: "Acuta — Editor",
    open_event: "recorder://editor-open-recording",
    inner_size: (1280.0, 820.0),
    min_inner_size: (960.0, 640.0),
    error_context: "failed to open editor window",
};

const DEBUG_VIEWER_SPEC: FramedWindowSpec = FramedWindowSpec {
    label: DEBUG_VIEWER_LABEL,
    view: "debug-viewer",
    title: "Acuta — Telemetry Debug Viewer",
    open_event: "recorder://debug-viewer-open-folder",
    inner_size: (1160.0, 760.0),
    min_inner_size: (820.0, 560.0),
    error_context: "failed to open telemetry debug viewer",
};

fn open_framed_window_blocking(
    app: &AppHandle,
    spec: &FramedWindowSpec,
    folder: Option<String>,
) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window(spec.label) {
        show_and_focus_window(&existing);
        if let Some(path) = folder {
            let _ = app.emit(spec.open_event, path);
        }
        return Ok(());
    }

    let url = match folder {
        Some(path) if !path.trim().is_empty() => format!(
            "index.html?view={}&folder={}",
            spec.view,
            percent_encode_query(path.trim())
        ),
        _ => format!("index.html?view={}", spec.view),
    };

    let window = WebviewWindowBuilder::new(app, spec.label, WebviewUrl::App(url.into()))
        .title(spec.title)
        .inner_size(spec.inner_size.0, spec.inner_size.1)
        .min_inner_size(spec.min_inner_size.0, spec.min_inner_size.1)
        .center()
        .decorations(true)
        .resizable(true)
        .visible(true)
        .build()
        .map_err(|e| format!("{}: {e}", spec.error_context))?;

    let mode = apply_window_vibrancy(&window);
    if let Some(st) = app.try_state::<AppState>() {
        st.set_framed_vibrancy(mode);
    }
    let app_handle = app.clone();
    let label = spec.label;
    window.on_window_event(move |event| {
        if let WindowEvent::Destroyed = event {
            if !has_other_open_windows_or_activity(&app_handle, label) {
                app_handle.exit(0);
            }
        }
    });
    let _ = window.set_focus();
    Ok(())
}

pub(crate) fn open_editor_window_blocking(
    app: &AppHandle,
    recording_folder: Option<String>,
) -> Result<(), String> {
    open_framed_window_blocking(app, &EDITOR_WINDOW_SPEC, recording_folder)
}

pub(crate) fn open_telemetry_debug_viewer_blocking(
    app: &AppHandle,
    folder: Option<String>,
) -> Result<(), String> {
    open_framed_window_blocking(app, &DEBUG_VIEWER_SPEC, folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vibrancy_prefers_mica_then_acrylic_then_none() {
        assert_eq!(
            select_vibrancy(|| Ok::<(), &str>(()), || Ok::<(), &str>(())),
            VibrancyMode::Mica
        );
        assert_eq!(
            select_vibrancy(|| Err("win10"), || Ok::<(), &str>(())),
            VibrancyMode::Acrylic
        );
        assert_eq!(
            select_vibrancy(|| Err("win10"), || Err("unsupported")),
            VibrancyMode::None
        );
    }

    #[test]
    fn capture_window_height_clamp_and_transparent_config_invariants() {
        assert_eq!(clamp_capture_window_height(10.0), CAPTURE_WINDOW_MIN_HEIGHT);
        assert_eq!(
            clamp_capture_window_height(999.0),
            CAPTURE_WINDOW_MAX_HEIGHT
        );
        assert_eq!(
            clamp_capture_window_height(f64::NAN),
            CAPTURE_WINDOW_DEFAULT_HEIGHT
        );
        assert_eq!(
            clamp_capture_window_height(f64::INFINITY),
            CAPTURE_WINDOW_DEFAULT_HEIGHT
        );
        assert_eq!(clamp_capture_window_height(180.0), 180.0);

        let raw = include_str!("../tauri.conf.json");
        let cfg: serde_json::Value = serde_json::from_str(raw).expect("parse tauri.conf.json");
        let main = cfg.pointer("/app/windows/0").expect("main window config");
        assert_eq!(
            main.get("transparent").and_then(|v| v.as_bool()),
            Some(true)
        );
        let h = main.get("height").and_then(|v| v.as_u64()).unwrap_or(999);
        assert!(
            h <= 120,
            "main window initial height should hug capture bar, got {h}"
        );
    }

    #[test]
    fn window_close_exits_only_when_no_other_windows_or_background_activity() {
        assert!(should_exit_when_window_closes(false, false, false));
        assert!(!should_exit_when_window_closes(true, false, false));
        assert!(!should_exit_when_window_closes(false, true, false));
        assert!(!should_exit_when_window_closes(false, false, true));
        assert!(!should_exit_when_window_closes(true, true, true));
    }

    #[test]
    fn compute_drag_window_position_handles_positive_and_negative_monitors() {
        assert_eq!(compute_drag_window_position(654, 524, 25, 30), (629, 494));
        assert_eq!(
            compute_drag_window_position(-1200, -180, 40, 20),
            (-1240, -200)
        );
    }
}
