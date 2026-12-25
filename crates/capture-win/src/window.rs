use crate::dpi::RectPx;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowThumbnail {
    pub width: u32,
    pub height: u32,

    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub title: String,

    pub process_name: String,
    pub pid: u32,

    pub bounds_px: RectPx,

    pub monitor_id: Option<String>,
    pub is_minimized: bool,
    pub thumbnail: Option<WindowThumbnail>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowEnumOptions {
    pub include_own_process: bool,

    pub thumbnail_max_size: Option<(u32, u32)>,
}

pub const MIN_CAPTURABLE_WINDOW_PX: u32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowAvailability {
    Capturable,
    Closed,
    Minimized,
    HiddenOrCloaked,
}

pub fn classify_window_availability(
    exists: bool,
    visible: bool,
    minimized: bool,
    cloaked: bool,
    bounds_px: RectPx,
) -> WindowAvailability {
    if !exists {
        return WindowAvailability::Closed;
    }
    if minimized {
        return WindowAvailability::Minimized;
    }
    if !visible
        || cloaked
        || bounds_px.width < MIN_CAPTURABLE_WINDOW_PX
        || bounds_px.height < MIN_CAPTURABLE_WINDOW_PX
    {
        return WindowAvailability::HiddenOrCloaked;
    }
    WindowAvailability::Capturable
}

#[derive(Debug, Clone, Copy)]
pub struct WindowFilterCandidate<'a> {
    pub visible: bool,
    pub minimized: bool,
    pub cloaked: bool,
    pub is_tool_window: bool,
    pub is_root_window: bool,
    pub is_child_style: bool,
    pub is_no_activate_overlay: bool,
    pub is_click_through_layered: bool,
    pub has_visible_owner: bool,
    pub title: &'a str,
    pub class_name: &'a str,
    pub bounds_px: RectPx,
    pub pid: u32,
    pub own_pid: u32,
    pub include_own_process: bool,
}

const EXCLUDED_SHELL_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "ApplicationManager_ImmersiveShellWindow",
    "MultitaskingViewFrame",
    "ForegroundStaging",
    "Windows.UI.Composition.DesktopWindowContentBridge",
    "Xaml_WindowedPopupClass",
    "PopupHost",
    "Shell_InputSwitchTopLevelWindow",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "TaskListThumbnailWnd",
    "EdgeUiInputTopWndClass",
    "DummyDWMListenerWindow",
];

pub fn is_capturable_window_candidate(c: &WindowFilterCandidate<'_>) -> bool {
    if !c.visible
        || c.minimized
        || c.cloaked
        || c.is_tool_window
        || !c.is_root_window
        || c.is_child_style
        || c.is_no_activate_overlay
        || c.is_click_through_layered
        || c.has_visible_owner
    {
        return false;
    }
    if c.bounds_px.width < MIN_CAPTURABLE_WINDOW_PX || c.bounds_px.height < MIN_CAPTURABLE_WINDOW_PX
    {
        return false;
    }
    if c.title.trim().is_empty() {
        return false;
    }
    if c.pid == 0 || (!c.include_own_process && c.pid == c.own_pid) {
        return false;
    }
    if EXCLUDED_SHELL_CLASSES.contains(&c.class_name) {
        return false;
    }
    true
}

pub fn fit_thumbnail_dimensions(
    src_w: u32,
    src_h: u32,
    max_w: u32,
    max_h: u32,
) -> Option<(u32, u32)> {
    if src_w == 0 || src_h == 0 || max_w == 0 || max_h == 0 {
        return None;
    }
    if src_w <= max_w && src_h <= max_h {
        return Some((src_w, src_h));
    }
    let scale = (f64::from(max_w) / f64::from(src_w)).min(f64::from(max_h) / f64::from(src_h));
    let out_w = ((f64::from(src_w) * scale).round() as u32).clamp(1, max_w);
    let out_h = ((f64::from(src_h) * scale).round() as u32).clamp(1, max_h);
    Some((out_w, out_h))
}

pub fn bgra_to_opaque_rgba(bgra: &[u8]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(bgra.len());
    for px in bgra.as_chunks::<4>().0 {
        rgba.push(px[2]);
        rgba.push(px[1]);
        rgba.push(px[0]);
        rgba.push(255);
    }
    rgba
}

pub fn enumerate_windows() -> Result<Vec<WindowInfo>, String> {
    enumerate_windows_with_options(&WindowEnumOptions::default())
}

pub fn enumerate_windows_with_thumbnails(
    max_width: u32,
    max_height: u32,
) -> Result<Vec<WindowInfo>, String> {
    enumerate_windows_with_options(&WindowEnumOptions {
        include_own_process: false,
        thumbnail_max_size: Some((max_width, max_height)),
    })
}

#[cfg(target_os = "windows")]
pub fn enumerate_windows_with_options(
    options: &WindowEnumOptions,
) -> Result<Vec<WindowInfo>, String> {
    win_impl::enumerate_windows_with_options(options)
}

#[cfg(target_os = "linux")]
pub fn enumerate_windows_with_options(
    _options: &WindowEnumOptions,
) -> Result<Vec<WindowInfo>, String> {
    crate::linux::enumerate_windows()
}

#[cfg(target_os = "macos")]
pub fn enumerate_windows_with_options(
    _options: &WindowEnumOptions,
) -> Result<Vec<WindowInfo>, String> {
    crate::macos::enumerate_windows()
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
pub fn enumerate_windows_with_options(
    _options: &WindowEnumOptions,
) -> Result<Vec<WindowInfo>, String> {
    Ok(Vec::new())
}

#[cfg(target_os = "windows")]
pub fn capture_window_thumbnail(
    hwnd: isize,
    max_width: u32,
    max_height: u32,
) -> Option<WindowThumbnail> {
    win_impl::capture_window_thumbnail(hwnd, max_width, max_height)
}

#[cfg(not(target_os = "windows"))]
pub fn capture_window_thumbnail(
    _hwnd: isize,
    _max_width: u32,
    _max_height: u32,
) -> Option<WindowThumbnail> {
    None
}

pub const DISPLAY_AFFINITY_NONE: u32 = 0x0000_0000;
pub const DISPLAY_AFFINITY_MONITOR: u32 = 0x0000_0001;
pub const DISPLAY_AFFINITY_EXCLUDE_FROM_CAPTURE: u32 = 0x0000_0011;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WindowSecurityStatus {
    pub is_elevated: bool,

    pub is_self_elevated: bool,

    pub display_affinity: u32,

    pub is_protected: bool,
}

#[cfg(target_os = "windows")]
pub fn set_window_exclude_from_capture(hwnd: isize, exclude: bool) -> Result<(), String> {
    win_impl::set_window_exclude_from_capture(hwnd, exclude)
}

#[cfg(not(target_os = "windows"))]
pub fn set_window_exclude_from_capture(_hwnd: isize, _exclude: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn get_window_display_affinity(hwnd: isize) -> Result<u32, String> {
    win_impl::get_window_display_affinity(hwnd)
}

#[cfg(not(target_os = "windows"))]
pub fn get_window_display_affinity(_hwnd: isize) -> Result<u32, String> {
    Ok(DISPLAY_AFFINITY_NONE)
}

#[cfg(target_os = "windows")]
pub fn is_current_process_elevated() -> bool {
    win_impl::is_current_process_elevated()
}

#[cfg(not(target_os = "windows"))]
pub fn is_current_process_elevated() -> bool {
    false
}

#[cfg(target_os = "windows")]
pub fn inspect_window_availability(hwnd: isize) -> WindowAvailability {
    win_impl::inspect_window_availability(hwnd)
}

#[cfg(target_os = "linux")]
pub fn inspect_window_availability(hwnd: isize) -> WindowAvailability {
    crate::linux::inspect_window_availability(hwnd)
}

#[cfg(target_os = "macos")]
pub fn inspect_window_availability(hwnd: isize) -> WindowAvailability {
    crate::macos::inspect_window_availability(hwnd)
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
pub fn inspect_window_availability(_hwnd: isize) -> WindowAvailability {
    WindowAvailability::Capturable
}

#[cfg(target_os = "windows")]
pub fn inspect_window_security(hwnd: isize) -> WindowSecurityStatus {
    win_impl::inspect_window_security(hwnd)
}

#[cfg(not(target_os = "windows"))]
pub fn inspect_window_security(_hwnd: isize) -> WindowSecurityStatus {
    WindowSecurityStatus::default()
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::dpi::ensure_per_monitor_dpi_aware_v2;
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, SetLastError, ERROR_ACCESS_DENIED, ERROR_SUCCESS, HANDLE, HWND,
        LPARAM, RECT,
    };
    use windows::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    };
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetMonitorInfoW,
        MonitorFromWindow, SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HALFTONE, HBITMAP, HDC, HGDIOBJ, MONITORINFOEXW,
        MONITOR_DEFAULTTONEAREST, SRCCOPY,
    };
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
        PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetAncestor, GetClassNameW, GetWindow, GetWindowDisplayAffinity,
        GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindow, IsWindowVisible,
        SetWindowDisplayAffinity, GA_ROOT, GWL_EXSTYLE, GWL_STYLE, GW_OWNER,
        WINDOW_DISPLAY_AFFINITY, WS_CHILD, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };

    const PW_RENDERFULLCONTENT: u32 = 2;

    struct OwnedHandle(HANDLE);
    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    struct OwnedDc(HDC);
    impl Drop for OwnedDc {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = DeleteDC(self.0);
                }
            }
        }
    }

    struct OwnedBitmap(HBITMAP);
    impl Drop for OwnedBitmap {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = DeleteObject(self.0.into());
                }
            }
        }
    }

    struct SelectedObject {
        dc: HDC,
        prev: HGDIOBJ,
    }
    impl Drop for SelectedObject {
        fn drop(&mut self) {
            if !self.dc.is_invalid() && !self.prev.is_invalid() {
                unsafe {
                    let _ = SelectObject(self.dc, self.prev);
                }
            }
        }
    }

    struct EnumCtx {
        options: WindowEnumOptions,
        own_pid: u32,
        results: Vec<WindowInfo>,
    }

    fn utf16_slice_to_string(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    fn window_title(hwnd: HWND) -> String {
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let written = unsafe { GetWindowTextW(hwnd, &mut buf) };
        if written <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..written as usize])
    }

    fn window_class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let written = unsafe { GetClassNameW(hwnd, &mut buf) };
        if written <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..written as usize])
    }

    fn window_is_cloaked(hwnd: HWND) -> bool {
        let mut cloaked: u32 = 0;
        let ok = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32).cast::<c_void>(),
                size_of::<u32>() as u32,
            )
        }
        .is_ok();
        ok && cloaked != 0
    }

    fn window_bounds_px(hwnd: HWND) -> RectPx {
        let mut rect = RECT::default();
        let dwm_ok = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut rect as *mut RECT).cast::<c_void>(),
                size_of::<RECT>() as u32,
            )
        }
        .is_ok();
        if !dwm_ok && unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
            return RectPx::default();
        }
        RectPx::from_ltrb(rect.left, rect.top, rect.right, rect.bottom)
    }

    fn process_basename(pid: u32) -> String {
        if pid == 0 {
            return String::new();
        }
        let handle = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
            Ok(h) => OwnedHandle(h),
            Err(_) => return String::new(),
        };
        let mut buf = vec![0u16; 512];
        let mut len = buf.len() as u32;
        if unsafe {
            QueryFullProcessImageNameW(
                handle.0,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
        }
        .is_err()
            || len == 0
        {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        full.rsplit(['\\', '/']).next().unwrap_or("").to_string()
    }

    fn monitor_id_for_window(hwnd: HWND) -> Option<String> {
        let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        if hmon.is_invalid() {
            return None;
        }
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(hmon, &mut info.monitorInfo as *mut _ as *mut _).as_bool() } {
            let id = utf16_slice_to_string(&info.szDevice);
            (!id.is_empty()).then_some(id)
        } else {
            None
        }
    }

    unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut EnumCtx);

        let visible = IsWindowVisible(hwnd).as_bool();
        if !visible {
            return BOOL(1);
        }
        let minimized = IsIconic(hwnd).as_bool();
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let is_tool_window = (ex_style & WS_EX_TOOLWINDOW.0) != 0;
        let is_app_window = (ex_style & WS_EX_APPWINDOW.0) != 0;
        let is_root_window = GetAncestor(hwnd, GA_ROOT) == hwnd;
        let is_child_style = (style & WS_CHILD.0) != 0;
        let is_no_activate_overlay = (ex_style & WS_EX_NOACTIVATE.0) != 0 && !is_app_window;
        let is_click_through_layered = (ex_style & WS_EX_LAYERED.0) != 0
            && (ex_style & WS_EX_TRANSPARENT.0) != 0
            && !is_app_window;
        let has_visible_owner = !is_app_window
            && GetWindow(hwnd, GW_OWNER)
                .ok()
                .is_some_and(|owner| !owner.is_invalid() && IsWindowVisible(owner).as_bool());
        let cloaked = window_is_cloaked(hwnd);
        let title = window_title(hwnd);
        let class_name = window_class_name(hwnd);
        let bounds_px = window_bounds_px(hwnd);

        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));

        let candidate = WindowFilterCandidate {
            visible,
            minimized,
            cloaked,
            is_tool_window,
            is_root_window,
            is_child_style,
            is_no_activate_overlay,
            is_click_through_layered,
            has_visible_owner,
            title: &title,
            class_name: &class_name,
            bounds_px,
            pid,
            own_pid: ctx.own_pid,
            include_own_process: ctx.options.include_own_process,
        };

        if !is_capturable_window_candidate(&candidate) {
            return BOOL(1);
        }

        let hwnd_raw = hwnd.0 as isize;
        let thumbnail = ctx
            .options
            .thumbnail_max_size
            .and_then(|(mw, mh)| capture_window_thumbnail(hwnd_raw, mw, mh));

        ctx.results.push(WindowInfo {
            hwnd: hwnd_raw,
            title,
            process_name: process_basename(pid),
            pid,
            bounds_px,
            monitor_id: monitor_id_for_window(hwnd),
            is_minimized: minimized,
            thumbnail,
        });

        BOOL(1)
    }

    pub fn enumerate_windows_with_options(
        options: &WindowEnumOptions,
    ) -> Result<Vec<WindowInfo>, String> {
        let _ = ensure_per_monitor_dpi_aware_v2();

        let mut ctx = EnumCtx {
            options: *options,
            own_pid: std::process::id(),
            results: Vec::new(),
        };

        unsafe {
            SetLastError(ERROR_SUCCESS);
            if let Err(e) = EnumWindows(
                Some(enum_windows_proc),
                LPARAM((&mut ctx as *mut EnumCtx) as isize),
            ) {
                if e.code().0 != 0 {
                    return Err(format!("EnumWindows failed: {e}"));
                }
            }
        }

        Ok(ctx.results)
    }

    fn create_top_down_dib(dc: HDC, width: u32, height: u32) -> Option<(OwnedBitmap, *mut u8)> {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: i32::try_from(width).ok()?,
                biHeight: -i32::try_from(height).ok()?,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bmp =
            unsafe { CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
        if bits.is_null() {
            let _ = OwnedBitmap(bmp);
            return None;
        }
        Some((OwnedBitmap(bmp), bits.cast::<u8>()))
    }

    pub fn capture_window_thumbnail(
        hwnd_raw: isize,
        max_width: u32,
        max_height: u32,
    ) -> Option<WindowThumbnail> {
        if hwnd_raw == 0 {
            return None;
        }
        let hwnd = HWND(hwnd_raw as *mut c_void);
        unsafe {
            if IsIconic(hwnd).as_bool() || IsHungAppWindow(hwnd).as_bool() {
                return None;
            }
        }

        let mut rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
            return None;
        }
        let full = RectPx::from_ltrb(rect.left, rect.top, rect.right, rect.bottom);
        let (thumb_w, thumb_h) =
            fit_thumbnail_dimensions(full.width, full.height, max_width, max_height)?;

        let src_dc = OwnedDc(unsafe { CreateCompatibleDC(None) });
        if src_dc.0.is_invalid() {
            return None;
        }
        let (src_bmp, src_bits) = create_top_down_dib(src_dc.0, full.width, full.height)?;
        let _src_sel = SelectedObject {
            dc: src_dc.0,
            prev: unsafe { SelectObject(src_dc.0, src_bmp.0.into()) },
        };

        let printed = unsafe {
            PrintWindow(hwnd, src_dc.0, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool()
                || PrintWindow(hwnd, src_dc.0, PRINT_WINDOW_FLAGS(0)).as_bool()
        };
        if !printed {
            return None;
        }

        if (thumb_w, thumb_h) == (full.width, full.height) {
            unsafe {
                let _ = GdiFlush();
            }
            let byte_len = (thumb_w as usize)
                .checked_mul(thumb_h as usize)?
                .checked_mul(4)?;
            let bgra = unsafe { std::slice::from_raw_parts(src_bits, byte_len) };
            return Some(WindowThumbnail {
                width: thumb_w,
                height: thumb_h,
                rgba: bgra_to_opaque_rgba(bgra),
            });
        }

        let dst_dc = OwnedDc(unsafe { CreateCompatibleDC(None) });
        if dst_dc.0.is_invalid() {
            return None;
        }
        let (dst_bmp, dst_bits) = create_top_down_dib(dst_dc.0, thumb_w, thumb_h)?;
        let _dst_sel = SelectedObject {
            dc: dst_dc.0,
            prev: unsafe { SelectObject(dst_dc.0, dst_bmp.0.into()) },
        };

        let blt_ok = unsafe {
            let _ = SetStretchBltMode(dst_dc.0, HALFTONE);
            let _ = SetBrushOrgEx(dst_dc.0, 0, 0, None);
            StretchBlt(
                dst_dc.0,
                0,
                0,
                thumb_w as i32,
                thumb_h as i32,
                Some(src_dc.0),
                0,
                0,
                full.width as i32,
                full.height as i32,
                SRCCOPY,
            )
            .as_bool()
        };
        if !blt_ok {
            return None;
        }

        unsafe {
            let _ = GdiFlush();
        }
        let byte_len = (thumb_w as usize)
            .checked_mul(thumb_h as usize)?
            .checked_mul(4)?;
        let bgra = unsafe { std::slice::from_raw_parts(dst_bits, byte_len) };
        Some(WindowThumbnail {
            width: thumb_w,
            height: thumb_h,
            rgba: bgra_to_opaque_rgba(bgra),
        })
    }

    pub fn set_window_exclude_from_capture(hwnd: isize, exclude: bool) -> Result<(), String> {
        if hwnd == 0 {
            return Err("cannot set display affinity on null HWND".to_string());
        }
        let affinity = if exclude {
            WINDOW_DISPLAY_AFFINITY(DISPLAY_AFFINITY_EXCLUDE_FROM_CAPTURE)
        } else {
            WINDOW_DISPLAY_AFFINITY(DISPLAY_AFFINITY_NONE)
        };
        unsafe { SetWindowDisplayAffinity(HWND(hwnd as *mut c_void), affinity) }
            .map_err(|e| format!("SetWindowDisplayAffinity failed: {e}"))
    }

    pub fn get_window_display_affinity(hwnd: isize) -> Result<u32, String> {
        if hwnd == 0 {
            return Err("cannot query display affinity on null HWND".to_string());
        }
        let mut affinity = 0u32;
        unsafe { GetWindowDisplayAffinity(HWND(hwnd as *mut c_void), &mut affinity) }
            .map_err(|e| format!("GetWindowDisplayAffinity failed: {e}"))?;
        Ok(affinity)
    }

    fn process_handle_is_elevated(process: HANDLE) -> Option<bool> {
        let mut token = HANDLE::default();
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.is_err() {
            return None;
        }
        let _token_guard = OwnedHandle(token);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenElevation,
                Some((&mut elevation as *mut TOKEN_ELEVATION).cast::<c_void>()),
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret_len,
            )
        };
        ok.ok().map(|()| elevation.TokenIsElevated != 0)
    }

    pub fn is_current_process_elevated() -> bool {
        let current = unsafe { GetCurrentProcess() };
        process_handle_is_elevated(current).unwrap_or(false)
    }

    pub fn inspect_window_availability(hwnd_raw: isize) -> WindowAvailability {
        if hwnd_raw == 0 {
            return WindowAvailability::Closed;
        }
        let hwnd = HWND(hwnd_raw as *mut c_void);
        let exists = unsafe { IsWindow(Some(hwnd)).as_bool() };
        if !exists {
            return WindowAvailability::Closed;
        }
        let minimized = unsafe { IsIconic(hwnd).as_bool() };
        let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
        let cloaked = window_is_cloaked(hwnd);
        let bounds_px = window_bounds_px(hwnd);
        classify_window_availability(exists, visible, minimized, cloaked, bounds_px)
    }

    pub fn inspect_window_security(hwnd: isize) -> WindowSecurityStatus {
        let is_self_elevated = is_current_process_elevated();
        if hwnd == 0 {
            return WindowSecurityStatus {
                is_self_elevated,
                ..Default::default()
            };
        }

        let display_affinity = get_window_display_affinity(hwnd).unwrap_or(DISPLAY_AFFINITY_NONE);
        let is_protected = display_affinity != DISPLAY_AFFINITY_NONE;

        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(HWND(hwnd as *mut c_void), Some(&mut pid));
        }
        let target_elevated = if pid == 0 {
            false
        } else if pid == std::process::id() {
            is_self_elevated
        } else {
            match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
                Ok(proc_handle) => {
                    let _proc_guard = OwnedHandle(proc_handle);
                    match process_handle_is_elevated(proc_handle) {
                        Some(elev) => elev,
                        None => {
                            !is_self_elevated && unsafe { GetLastError() } == ERROR_ACCESS_DENIED
                        }
                    }
                }
                Err(_) => !is_self_elevated && unsafe { GetLastError() } == ERROR_ACCESS_DENIED,
            }
        };

        WindowSecurityStatus {
            is_elevated: target_elevated && !is_self_elevated,
            is_self_elevated,
            display_affinity,
            is_protected,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_candidate<'a>() -> WindowFilterCandidate<'a> {
        WindowFilterCandidate {
            visible: true,
            minimized: false,
            cloaked: false,
            is_tool_window: false,
            is_root_window: true,
            is_child_style: false,
            is_no_activate_overlay: false,
            is_click_through_layered: false,
            has_visible_owner: false,
            title: "Recorder — Visual Studio Code",
            class_name: "Chrome_WidgetWin_1",
            bounds_px: RectPx {
                x: 100,
                y: 100,
                width: 1280,
                height: 720,
            },
            pid: 4242,
            own_pid: 1000,
            include_own_process: false,
        }
    }

    #[test]
    fn capturable_window_filter_accepts_normal_windows_and_rejects_noise() {
        assert!(is_capturable_window_candidate(&valid_candidate()));

        let mut c = valid_candidate();
        c.visible = false;
        assert!(!is_capturable_window_candidate(&c));

        let mut c = valid_candidate();
        c.minimized = true;
        assert!(!is_capturable_window_candidate(&c));

        let mut c = valid_candidate();
        c.cloaked = true;
        assert!(!is_capturable_window_candidate(&c));

        let mut c = valid_candidate();
        c.is_tool_window = true;
        assert!(!is_capturable_window_candidate(&c));

        let mut c = valid_candidate();
        c.is_root_window = false;
        assert!(!is_capturable_window_candidate(&c));

        let mut c = valid_candidate();
        c.is_child_style = true;
        assert!(!is_capturable_window_candidate(&c));

        let mut c = valid_candidate();
        c.is_no_activate_overlay = true;
        assert!(!is_capturable_window_candidate(&c));

        let mut c = valid_candidate();
        c.is_click_through_layered = true;
        assert!(!is_capturable_window_candidate(&c));

        let mut c = valid_candidate();
        c.has_visible_owner = true;
        assert!(!is_capturable_window_candidate(&c));

        let mut c = valid_candidate();
        c.title = "   ";
        assert!(!is_capturable_window_candidate(&c));

        let mut c = valid_candidate();
        c.bounds_px = RectPx {
            x: 0,
            y: 0,
            width: 0,
            height: 500,
        };
        assert!(!is_capturable_window_candidate(&c));

        let mut c = valid_candidate();
        c.bounds_px = RectPx {
            x: 0,
            y: 0,
            width: 24,
            height: 500,
        };
        assert!(!is_capturable_window_candidate(&c));

        for shell in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "Windows.UI.Core.CoreWindow",
            "ApplicationManager_ImmersiveShellWindow",
            "MultitaskingViewFrame",
            "ForegroundStaging",
            "Windows.UI.Composition.DesktopWindowContentBridge",
            "Xaml_WindowedPopupClass",
            "PopupHost",
            "Shell_InputSwitchTopLevelWindow",
            "NotifyIconOverflowWindow",
            "TopLevelWindowForOverflowXamlIsland",
            "TaskListThumbnailWnd",
            "EdgeUiInputTopWndClass",
            "DummyDWMListenerWindow",
        ] {
            let mut c = valid_candidate();
            c.class_name = shell;
            assert!(!is_capturable_window_candidate(&c), "shell class {shell}");
        }

        let mut zero_pid = valid_candidate();
        zero_pid.pid = 0;
        assert!(!is_capturable_window_candidate(&zero_pid));

        let mut own = valid_candidate();
        own.pid = own.own_pid;
        assert!(!is_capturable_window_candidate(&own));
        own.include_own_process = true;
        assert!(is_capturable_window_candidate(&own));
    }

    #[test]
    fn classify_window_availability_distinguishes_closed_minimized_hidden_and_capturable() {
        let normal = RectPx {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };
        assert_eq!(
            classify_window_availability(false, true, false, false, normal),
            WindowAvailability::Closed
        );
        assert_eq!(
            classify_window_availability(true, true, true, false, normal),
            WindowAvailability::Minimized
        );
        assert_eq!(
            classify_window_availability(true, false, false, false, normal),
            WindowAvailability::HiddenOrCloaked
        );
        assert_eq!(
            classify_window_availability(true, true, false, true, normal),
            WindowAvailability::HiddenOrCloaked
        );
        assert_eq!(
            classify_window_availability(
                true,
                true,
                false,
                false,
                RectPx {
                    x: 0,
                    y: 0,
                    width: 16,
                    height: 600
                }
            ),
            WindowAvailability::HiddenOrCloaked
        );
        assert_eq!(
            classify_window_availability(true, true, false, false, normal),
            WindowAvailability::Capturable
        );
    }

    #[test]
    fn fit_thumbnail_dimensions_preserves_aspect_without_upscaling() {
        assert_eq!(fit_thumbnail_dimensions(0, 100, 320, 180), None);
        assert_eq!(fit_thumbnail_dimensions(1920, 1080, 0, 180), None);

        assert_eq!(
            fit_thumbnail_dimensions(200, 100, 320, 180),
            Some((200, 100))
        );

        assert_eq!(
            fit_thumbnail_dimensions(1920, 1080, 320, 180),
            Some((320, 180))
        );

        assert_eq!(
            fit_thumbnail_dimensions(600, 1200, 320, 180),
            Some((90, 180))
        );

        assert_eq!(fit_thumbnail_dimensions(4000, 2, 200, 200), Some((200, 1)));
    }

    #[test]
    fn bgra_to_opaque_rgba_swizzles_channels_and_sets_alpha() {
        let bgra = [10u8, 20, 30, 0, 40, 50, 60, 128];
        assert_eq!(
            bgra_to_opaque_rgba(&bgra),
            vec![30, 20, 10, 255, 60, 50, 40, 255]
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn enumerate_windows_runs_without_error() {
        let windows = enumerate_windows().expect("enumerate_windows should succeed");
        for w in &windows {
            assert_ne!(w.hwnd, 0);
            assert!(!w.title.trim().is_empty());
            assert!(!w.bounds_px.is_empty());
            assert!(!w.is_minimized);
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn set_window_exclude_from_capture_applies_wda_excludefromcapture_and_clears() {
        use windows::core::w;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WS_EX_TOOLWINDOW, WS_POPUP,
        };

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("RecorderWdaTestPill"),
                WS_POPUP,
                0,
                0,
                200,
                48,
                None,
                None,
                None,
                None,
            )
        }
        .expect("CreateWindowExW should create a test top-level window");

        let raw = hwnd.0 as isize;
        set_window_exclude_from_capture(raw, true)
            .expect("SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE) should succeed");
        assert_eq!(
            get_window_display_affinity(raw).expect("GetWindowDisplayAffinity"),
            DISPLAY_AFFINITY_EXCLUDE_FROM_CAPTURE
        );

        let sec_excluded = inspect_window_security(raw);
        assert!(sec_excluded.is_protected);
        assert_eq!(
            sec_excluded.display_affinity,
            DISPLAY_AFFINITY_EXCLUDE_FROM_CAPTURE
        );
        assert!(!sec_excluded.is_elevated);

        set_window_exclude_from_capture(raw, false)
            .expect("SetWindowDisplayAffinity(WDA_NONE) should succeed");
        assert_eq!(
            get_window_display_affinity(raw).expect("GetWindowDisplayAffinity"),
            DISPLAY_AFFINITY_NONE
        );
        assert!(!inspect_window_security(raw).is_protected);

        unsafe {
            let _ = DestroyWindow(HWND(hwnd.0));
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn inspect_window_availability_tracks_closed_and_minimized_windows() {
        use windows::core::w;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, ShowWindow, SW_MINIMIZE, SW_RESTORE,
            WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };

        assert_eq!(inspect_window_availability(0), WindowAvailability::Closed);

        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!("AcutaAvailabilityTest"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                100,
                100,
                320,
                240,
                None,
                None,
                None,
                None,
            )
        }
        .expect("CreateWindowExW should succeed");
        let raw = hwnd.0 as isize;
        assert_eq!(
            inspect_window_availability(raw),
            WindowAvailability::Capturable
        );

        unsafe {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        }
        assert_eq!(
            inspect_window_availability(raw),
            WindowAvailability::Minimized
        );

        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = DestroyWindow(HWND(hwnd.0));
        }
        assert_eq!(inspect_window_availability(raw), WindowAvailability::Closed);
    }
}
