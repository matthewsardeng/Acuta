use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use telemetry_format::{CursorShapeDef, SystemCursorKind};

#[cfg(target_os = "windows")]
const MAX_CURSOR_DIM: u32 = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorBitmap {
    pub width: u32,
    pub height: u32,
    pub hotspot_x: i32,
    pub hotspot_y: i32,

    pub rgba: Vec<u8>,
    pub system_kind: Option<SystemCursorKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorHandleState {
    pub handle: usize,

    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorChange {
    pub shape_def: Option<CursorShapeDef>,

    pub png_written: bool,

    pub shape_id: u32,

    pub visible: bool,
}

pub trait CursorSnapshotProvider: Send + Sync {
    fn poll_state(&self) -> Option<CursorHandleState>;

    fn is_shared_system_handle(&self, handle: usize) -> bool;

    fn extract_bitmap(&self, handle: usize) -> Option<CursorBitmap>;
}

pub const fn map_win32_cursor_id(resource_id: usize) -> Option<SystemCursorKind> {
    match resource_id {
        32512 => Some(SystemCursorKind::Arrow),
        32513 => Some(SystemCursorKind::Ibeam),
        32514 => Some(SystemCursorKind::Wait),
        32515 => Some(SystemCursorKind::Crosshair),
        32642 => Some(SystemCursorKind::ResizeNwse),
        32643 => Some(SystemCursorKind::ResizeNesw),
        32644 => Some(SystemCursorKind::ResizeEw),
        32645 => Some(SystemCursorKind::ResizeNs),
        32646 => Some(SystemCursorKind::Move),
        32648 => Some(SystemCursorKind::NotAllowed),
        32649 => Some(SystemCursorKind::Hand),
        32650 => Some(SystemCursorKind::Wait),
        _ => None,
    }
}

pub fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> io::Result<Vec<u8>> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "cursor dimensions overflow"))?;
    if width == 0 || height == 0 || rgba.len() != expected {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "invalid RGBA buffer for {width}x{height} cursor (got {} bytes, expected {expected})",
                rgba.len()
            ),
        ));
    }

    let mut out = Vec::with_capacity(rgba.len() / 2 + 128);
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| io::Error::other(format!("png header write failed: {e}")))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| io::Error::other(format!("png image write failed: {e}")))?;
    }
    Ok(out)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

pub fn compose_color_cursor_rgba(
    width: u32,
    height: u32,
    color_bgra: &[u8],
    mask_bgra: Option<&[u8]>,
) -> Option<Vec<u8>> {
    let pixel_count = (width as usize).checked_mul(height as usize)?;
    let byte_len = pixel_count.checked_mul(4)?;
    if width == 0 || height == 0 || color_bgra.len() != byte_len {
        return None;
    }

    let has_alpha = color_bgra.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    let mut rgba = vec![0u8; byte_len];

    if has_alpha {
        for (src, dst) in color_bgra
            .as_chunks::<4>()
            .0
            .iter()
            .zip(rgba.as_chunks_mut::<4>().0.iter_mut())
        {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }
        return Some(rgba);
    }

    let valid_mask = mask_bgra.filter(|m| m.len() == byte_len);
    for i in 0..pixel_count {
        let o = i * 4;
        let b = color_bgra[o];
        let g = color_bgra[o + 1];
        let r = color_bgra[o + 2];
        let and_transparent =
            valid_mask.is_some_and(|m| m[o] != 0 || m[o + 1] != 0 || m[o + 2] != 0);
        if !and_transparent || r != 0 || g != 0 || b != 0 {
            rgba[o] = r;
            rgba[o + 1] = g;
            rgba[o + 2] = b;
            rgba[o + 3] = 255;
        }
    }
    Some(rgba)
}

pub fn compose_monochrome_cursor_rgba(
    width: u32,
    height: u32,
    double_mask_bgra: &[u8],
) -> Option<Vec<u8>> {
    let pixel_count = (width as usize).checked_mul(height as usize)?;
    let half_bytes = pixel_count.checked_mul(4)?;
    let full_bytes = half_bytes.checked_mul(2)?;
    if width == 0 || height == 0 || double_mask_bgra.len() != full_bytes {
        return None;
    }

    let and_plane = &double_mask_bgra[..half_bytes];
    let xor_plane = &double_mask_bgra[half_bytes..];
    let mut rgba = vec![0u8; half_bytes];

    for i in 0..pixel_count {
        let o = i * 4;
        let and_bit = and_plane[o] != 0 || and_plane[o + 1] != 0 || and_plane[o + 2] != 0;
        let xor_bit = xor_plane[o] != 0 || xor_plane[o + 1] != 0 || xor_plane[o + 2] != 0;
        let pixel = match (and_bit, xor_bit) {
            (false, false) => [0, 0, 0, 255],
            (false, true) => [255, 255, 255, 255],
            (true, false) => [0, 0, 0, 0],
            (true, true) => [0, 0, 0, 255],
        };
        rgba[o..o + 4].copy_from_slice(&pixel);
    }
    Some(rgba)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ShapeKey {
    hash: String,
    hotspot_x: i32,
    hotspot_y: i32,
    system_kind: Option<SystemCursorKind>,
}

pub struct CursorShapeTracker {
    cursors_dir: PathBuf,
    cursors_dir_created: bool,
    last_state: Option<CursorHandleState>,
    last_shape_id: u32,
    next_shape_id: u32,
    shape_by_key: HashMap<ShapeKey, u32>,
    written_hashes: HashSet<String>,
    system_handle_cache: HashMap<usize, u32>,
}

impl CursorShapeTracker {
    pub fn new(cursors_dir: impl Into<PathBuf>) -> Self {
        Self {
            cursors_dir: cursors_dir.into(),
            cursors_dir_created: false,
            last_state: None,
            last_shape_id: 0,
            next_shape_id: 1,
            shape_by_key: HashMap::new(),
            written_hashes: HashSet::new(),
            system_handle_cache: HashMap::new(),
        }
    }

    pub fn cursors_dir(&self) -> &Path {
        &self.cursors_dir
    }

    pub fn unique_shapes_count(&self) -> usize {
        self.shape_by_key.len()
    }

    pub fn unique_pngs_count(&self) -> usize {
        self.written_hashes.len()
    }

    pub fn poll(
        &mut self,
        provider: &dyn CursorSnapshotProvider,
    ) -> io::Result<Option<CursorChange>> {
        let Some(state) = provider.poll_state() else {
            return Ok(None);
        };
        self.observe_state(state, provider)
    }

    pub fn observe_state(
        &mut self,
        state: CursorHandleState,
        provider: &dyn CursorSnapshotProvider,
    ) -> io::Result<Option<CursorChange>> {
        if self.last_state == Some(state) {
            return Ok(None);
        }

        if !state.visible || state.handle == 0 {
            let normalized = CursorHandleState {
                handle: state.handle,
                visible: false,
            };
            if self.last_state == Some(normalized) {
                return Ok(None);
            }
            self.last_state = Some(normalized);
            return Ok(Some(CursorChange {
                shape_def: None,
                png_written: false,
                shape_id: self.last_shape_id,
                visible: false,
            }));
        }

        if let Some(&cached_id) = self.system_handle_cache.get(&state.handle) {
            self.last_state = Some(state);
            self.last_shape_id = cached_id;
            return Ok(Some(CursorChange {
                shape_def: None,
                png_written: false,
                shape_id: cached_id,
                visible: true,
            }));
        }

        let Some(bitmap) = provider.extract_bitmap(state.handle) else {
            return Ok(None);
        };

        let png_bytes = encode_rgba_png(bitmap.width, bitmap.height, &bitmap.rgba)?;
        let hash = sha256_hex(&png_bytes);
        let key = ShapeKey {
            hash: hash.clone(),
            hotspot_x: bitmap.hotspot_x,
            hotspot_y: bitmap.hotspot_y,
            system_kind: bitmap.system_kind,
        };

        let is_shared = provider.is_shared_system_handle(state.handle);
        if let Some(&existing_id) = self.shape_by_key.get(&key) {
            if is_shared {
                self.system_handle_cache.insert(state.handle, existing_id);
            }
            self.last_state = Some(state);
            self.last_shape_id = existing_id;
            return Ok(Some(CursorChange {
                shape_def: None,
                png_written: false,
                shape_id: existing_id,
                visible: true,
            }));
        }

        let png_written = self.write_png_dedup(&hash, &png_bytes)?;
        let shape_id = self.next_shape_id;
        self.next_shape_id = self.next_shape_id.saturating_add(1);

        let def = CursorShapeDef {
            id: shape_id,
            hash: hash.clone(),
            hotspot_x: bitmap.hotspot_x,
            hotspot_y: bitmap.hotspot_y,
            w: bitmap.width,
            h: bitmap.height,
            system_kind: bitmap.system_kind,
            png_file: Some(format!("cursors/{hash}.png")),
        };

        self.shape_by_key.insert(key, shape_id);
        if is_shared {
            self.system_handle_cache.insert(state.handle, shape_id);
        }
        self.last_state = Some(state);
        self.last_shape_id = shape_id;

        Ok(Some(CursorChange {
            shape_def: Some(def),
            png_written,
            shape_id,
            visible: true,
        }))
    }

    fn write_png_dedup(&mut self, hash: &str, png_bytes: &[u8]) -> io::Result<bool> {
        if self.written_hashes.contains(hash) {
            return Ok(false);
        }
        if !self.cursors_dir_created {
            std::fs::create_dir_all(&self.cursors_dir)?;
            self.cursors_dir_created = true;
        }
        let target = self.cursors_dir.join(format!("{hash}.png"));
        if target.exists() {
            self.written_hashes.insert(hash.to_string());
            return Ok(false);
        }
        let tmp = self.cursors_dir.join(format!("{hash}.png.tmp"));
        std::fs::write(&tmp, png_bytes)?;
        if let Err(err) = std::fs::rename(&tmp, &target) {
            let _ = std::fs::remove_file(&tmp);
            if !target.exists() {
                return Err(err);
            }
        }
        self.written_hashes.insert(hash.to_string());
        Ok(true)
    }
}

#[cfg(target_os = "windows")]
mod win32_cursor {
    use super::{
        compose_color_cursor_rgba, compose_monochrome_cursor_rgba, encode_rgba_png, sha256_hex,
        CursorBitmap, CursorHandleState, CursorSnapshotProvider, MAX_CURSOR_DIM,
    };
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::mem::size_of;
    use telemetry_format::SystemCursorKind;
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorInfo, GetIconInfo, LoadCursorW, CURSORINFO, CURSOR_SHOWING, HCURSOR, HICON,
        ICONINFO, IDC_APPSTARTING, IDC_ARROW, IDC_CROSS, IDC_HAND, IDC_IBEAM, IDC_NO, IDC_SIZEALL,
        IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IDC_WAIT,
    };

    struct GdiObjectGuard(HGDIOBJ);
    impl Drop for GdiObjectGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = DeleteObject(self.0);
                }
            }
        }
    }

    struct DcGuard(HDC);
    impl Drop for DcGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = DeleteDC(self.0);
                }
            }
        }
    }

    const STANDARD_WIN32_CURSORS: [(PCWSTR, SystemCursorKind); 12] = [
        (IDC_ARROW, SystemCursorKind::Arrow),
        (IDC_IBEAM, SystemCursorKind::Ibeam),
        (IDC_HAND, SystemCursorKind::Hand),
        (IDC_WAIT, SystemCursorKind::Wait),
        (IDC_APPSTARTING, SystemCursorKind::Wait),
        (IDC_SIZENS, SystemCursorKind::ResizeNs),
        (IDC_SIZEWE, SystemCursorKind::ResizeEw),
        (IDC_SIZENESW, SystemCursorKind::ResizeNesw),
        (IDC_SIZENWSE, SystemCursorKind::ResizeNwse),
        (IDC_CROSS, SystemCursorKind::Crosshair),
        (IDC_NO, SystemCursorKind::NotAllowed),
        (IDC_SIZEALL, SystemCursorKind::Move),
    ];

    pub fn query_win32_cursor_state() -> Option<CursorHandleState> {
        let mut ci = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };

        let ok = unsafe { GetCursorInfo(&mut ci).is_ok() };
        if !ok {
            return None;
        }
        let handle = ci.hCursor.0 as usize;
        let visible = (ci.flags.0 & CURSOR_SHOWING.0) != 0 && handle != 0;
        Some(CursorHandleState { handle, visible })
    }

    pub fn extract_win32_hcursor(
        handle: usize,
        system_kind: Option<SystemCursorKind>,
    ) -> Option<CursorBitmap> {
        if handle == 0 {
            return None;
        }
        let mut info = ICONINFO::default();

        unsafe {
            GetIconInfo(HICON(handle as *mut c_void), &mut info).ok()?;
        }
        let _mask_guard = GdiObjectGuard(HGDIOBJ(info.hbmMask.0));
        let _color_guard = GdiObjectGuard(HGDIOBJ(info.hbmColor.0));

        let hdc = unsafe { CreateCompatibleDC(None) };
        if hdc.is_invalid() {
            return None;
        }
        let _dc_guard = DcGuard(hdc);

        let hotspot_x = info.xHotspot as i32;
        let hotspot_y = info.yHotspot as i32;

        if !info.hbmColor.is_invalid() {
            let (w, h, color_bgra) = read_bitmap_bgra32(hdc, info.hbmColor)?;
            let mask_bgra = if !info.hbmMask.is_invalid() {
                read_bitmap_bgra32(hdc, info.hbmMask)
                    .filter(|(mw, mh, _)| *mw == w && *mh == h)
                    .map(|(_, _, buf)| buf)
            } else {
                None
            };
            let rgba = compose_color_cursor_rgba(w, h, &color_bgra, mask_bgra.as_deref())?;
            return Some(CursorBitmap {
                width: w,
                height: h,
                hotspot_x,
                hotspot_y,
                rgba,
                system_kind,
            });
        }

        if !info.hbmMask.is_invalid() {
            let (w, mask_h, mask_bgra) = read_bitmap_bgra32(hdc, info.hbmMask)?;
            if mask_h < 2 || mask_h % 2 != 0 {
                return None;
            }
            let h = mask_h / 2;
            let rgba = compose_monochrome_cursor_rgba(w, h, &mask_bgra)?;
            return Some(CursorBitmap {
                width: w,
                height: h,
                hotspot_x,
                hotspot_y,
                rgba,
                system_kind,
            });
        }

        None
    }

    fn read_bitmap_bgra32(hdc: HDC, hbm: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
        let mut bm = BITMAP::default();

        let got = unsafe {
            GetObjectW(
                HGDIOBJ(hbm.0),
                size_of::<BITMAP>() as i32,
                Some((&mut bm as *mut BITMAP).cast::<c_void>()),
            )
        };
        if got == 0 {
            return None;
        }
        let w = u32::try_from(bm.bmWidth).ok()?;
        let h = bm.bmHeight.unsigned_abs();
        if w == 0 || h == 0 || w > MAX_CURSOR_DIM || h > MAX_CURSOR_DIM {
            return None;
        }

        let byte_len = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
        let mut bgra = vec![0u8; byte_len];
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let lines = unsafe {
            GetDIBits(
                hdc,
                hbm,
                0,
                h,
                Some(bgra.as_mut_ptr().cast::<c_void>()),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        };
        if lines == 0 {
            return None;
        }
        Some((w, h, bgra))
    }

    pub struct WinCursorProvider {
        handle_to_kind: HashMap<usize, SystemCursorKind>,
        signature_to_kind: HashMap<(String, i32, i32), SystemCursorKind>,
    }

    impl WinCursorProvider {
        pub fn new() -> Self {
            let mut handle_to_kind = HashMap::with_capacity(STANDARD_WIN32_CURSORS.len());
            let mut signature_to_kind = HashMap::with_capacity(STANDARD_WIN32_CURSORS.len());

            for (idc, kind) in STANDARD_WIN32_CURSORS {
                let Ok(hcursor) = (unsafe { LoadCursorW(None, idc) }) else {
                    continue;
                };
                let raw = hcursor.0 as usize;
                if raw == 0 {
                    continue;
                }
                handle_to_kind.entry(raw).or_insert(kind);
                if let Some(bmp) = extract_win32_hcursor(raw, Some(kind)) {
                    if let Ok(png) = encode_rgba_png(bmp.width, bmp.height, &bmp.rgba) {
                        let hash = sha256_hex(&png);
                        signature_to_kind
                            .entry((hash, bmp.hotspot_x, bmp.hotspot_y))
                            .or_insert(kind);
                    }
                }
            }

            Self {
                handle_to_kind,
                signature_to_kind,
            }
        }

        pub fn lookup_system_handle(&self, handle: usize) -> Option<SystemCursorKind> {
            self.handle_to_kind.get(&handle).copied()
        }

        pub fn standard_handle_for(&self, kind: SystemCursorKind) -> Option<HCURSOR> {
            self.handle_to_kind
                .iter()
                .find_map(|(&h, &k)| (k == kind).then_some(HCURSOR(h as *mut c_void)))
        }
    }

    impl Default for WinCursorProvider {
        fn default() -> Self {
            Self::new()
        }
    }

    impl CursorSnapshotProvider for WinCursorProvider {
        fn poll_state(&self) -> Option<CursorHandleState> {
            query_win32_cursor_state()
        }

        fn is_shared_system_handle(&self, handle: usize) -> bool {
            self.handle_to_kind.contains_key(&handle)
        }

        fn extract_bitmap(&self, handle: usize) -> Option<CursorBitmap> {
            let direct_kind = self.lookup_system_handle(handle);
            let mut bmp = extract_win32_hcursor(handle, direct_kind)?;
            if bmp.system_kind.is_none() {
                if let Ok(png) = encode_rgba_png(bmp.width, bmp.height, &bmp.rgba) {
                    let hash = sha256_hex(&png);
                    bmp.system_kind = self
                        .signature_to_kind
                        .get(&(hash, bmp.hotspot_x, bmp.hotspot_y))
                        .copied();
                }
            }
            Some(bmp)
        }
    }
}

#[cfg(target_os = "windows")]
pub use win32_cursor::{extract_win32_hcursor, query_win32_cursor_state, WinCursorProvider};

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct FakeProvider {
        state: Mutex<Option<CursorHandleState>>,
        bitmaps: HashMap<usize, CursorBitmap>,
        shared_handles: HashSet<usize>,
        extract_calls: std::sync::atomic::AtomicUsize,
    }

    impl FakeProvider {
        fn new() -> Self {
            Self {
                state: Mutex::new(None),
                bitmaps: HashMap::new(),
                shared_handles: HashSet::new(),
                extract_calls: std::sync::atomic::AtomicUsize::new(0),
            }
        }

        fn set_state(&self, state: Option<CursorHandleState>) {
            *self.state.lock().unwrap() = state;
        }

        fn extract_calls(&self) -> usize {
            self.extract_calls
                .load(std::sync::atomic::Ordering::Relaxed)
        }
    }

    impl CursorSnapshotProvider for FakeProvider {
        fn poll_state(&self) -> Option<CursorHandleState> {
            *self.state.lock().unwrap()
        }

        fn is_shared_system_handle(&self, handle: usize) -> bool {
            self.shared_handles.contains(&handle)
        }

        fn extract_bitmap(&self, handle: usize) -> Option<CursorBitmap> {
            self.extract_calls
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.bitmaps.get(&handle).cloned()
        }
    }

    fn solid_bitmap(
        rgba_px: [u8; 4],
        hotspot: (i32, i32),
        kind: Option<SystemCursorKind>,
    ) -> CursorBitmap {
        let mut rgba = Vec::with_capacity(4 * 4 * 4);
        for _ in 0..16 {
            rgba.extend_from_slice(&rgba_px);
        }
        CursorBitmap {
            width: 4,
            height: 4,
            hotspot_x: hotspot.0,
            hotspot_y: hotspot.1,
            rgba,
            system_kind: kind,
        }
    }

    fn temp_cursors_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "recorder_m2_3_{tag}_{}_{}",
            std::process::id(),
            nanos
        ))
    }

    #[test]
    fn win32_cursor_id_mapping_covers_all_standard_kinds() {
        assert_eq!(map_win32_cursor_id(32512), Some(SystemCursorKind::Arrow));
        assert_eq!(map_win32_cursor_id(32513), Some(SystemCursorKind::Ibeam));
        assert_eq!(map_win32_cursor_id(32514), Some(SystemCursorKind::Wait));
        assert_eq!(
            map_win32_cursor_id(32515),
            Some(SystemCursorKind::Crosshair)
        );
        assert_eq!(
            map_win32_cursor_id(32642),
            Some(SystemCursorKind::ResizeNwse)
        );
        assert_eq!(
            map_win32_cursor_id(32643),
            Some(SystemCursorKind::ResizeNesw)
        );
        assert_eq!(map_win32_cursor_id(32644), Some(SystemCursorKind::ResizeEw));
        assert_eq!(map_win32_cursor_id(32645), Some(SystemCursorKind::ResizeNs));
        assert_eq!(map_win32_cursor_id(32646), Some(SystemCursorKind::Move));
        assert_eq!(
            map_win32_cursor_id(32648),
            Some(SystemCursorKind::NotAllowed)
        );
        assert_eq!(map_win32_cursor_id(32649), Some(SystemCursorKind::Hand));
        assert_eq!(map_win32_cursor_id(32650), Some(SystemCursorKind::Wait));
        assert_eq!(map_win32_cursor_id(99999), None);
    }

    #[test]
    fn monochrome_and_color_cursor_compositing_handles_all_cases() {
        let mut mono = vec![0u8; 2 * 2 * 4];

        mono[0..4].copy_from_slice(&[255, 255, 255, 0]);
        mono[4..8].copy_from_slice(&[255, 255, 255, 0]);

        mono[8..12].copy_from_slice(&[0, 0, 0, 0]);
        mono[12..16].copy_from_slice(&[255, 255, 255, 0]);
        let rgba = compose_monochrome_cursor_rgba(2, 1, &mono).unwrap();
        assert_eq!(&rgba[0..4], &[0, 0, 0, 0]);
        assert_eq!(&rgba[4..8], &[0, 0, 0, 255]);

        let color_alpha = [10, 20, 30, 200, 0, 0, 0, 0];
        let rgba2 = compose_color_cursor_rgba(2, 1, &color_alpha, None).unwrap();
        assert_eq!(&rgba2[0..4], &[30, 20, 10, 200]);
        assert_eq!(&rgba2[4..8], &[0, 0, 0, 0]);

        let color_legacy = [5, 15, 25, 0, 0, 0, 0, 0];
        let mask = [0, 0, 0, 0, 255, 255, 255, 0];
        let rgba3 = compose_color_cursor_rgba(2, 1, &color_legacy, Some(&mask)).unwrap();
        assert_eq!(&rgba3[0..4], &[25, 15, 5, 255]);
        assert_eq!(&rgba3[4..8], &[0, 0, 0, 0]);
    }

    #[test]
    fn tracker_deduplicates_pngs_and_shape_defs_across_transitions() {
        let dir = temp_cursors_dir("dedup");
        let mut provider = FakeProvider::new();
        provider.bitmaps.insert(
            101,
            solid_bitmap([10, 10, 10, 255], (0, 0), Some(SystemCursorKind::Arrow)),
        );
        provider.bitmaps.insert(
            102,
            solid_bitmap([20, 20, 20, 255], (2, 2), Some(SystemCursorKind::Ibeam)),
        );
        provider.bitmaps.insert(
            103,
            solid_bitmap([30, 30, 30, 255], (1, 0), Some(SystemCursorKind::Hand)),
        );

        provider.bitmaps.insert(
            201,
            solid_bitmap([10, 10, 10, 255], (0, 0), Some(SystemCursorKind::Arrow)),
        );

        provider
            .bitmaps
            .insert(202, solid_bitmap([30, 30, 30, 255], (3, 3), None));
        provider.shared_handles.extend([101, 102, 103]);

        let mut tracker = CursorShapeTracker::new(&dir);

        provider.set_state(Some(CursorHandleState {
            handle: 101,
            visible: true,
        }));
        let c1 = tracker.poll(&provider).unwrap().unwrap();
        assert_eq!(c1.shape_id, 1);
        assert!(c1.visible);
        assert!(c1.png_written);
        assert_eq!(
            c1.shape_def.as_ref().unwrap().system_kind,
            Some(SystemCursorKind::Arrow)
        );

        assert!(tracker.poll(&provider).unwrap().is_none());

        provider.set_state(Some(CursorHandleState {
            handle: 102,
            visible: true,
        }));
        let c2 = tracker.poll(&provider).unwrap().unwrap();
        assert_eq!(c2.shape_id, 2);
        assert!(c2.png_written);
        assert_eq!(
            c2.shape_def.as_ref().unwrap().system_kind,
            Some(SystemCursorKind::Ibeam)
        );

        provider.set_state(Some(CursorHandleState {
            handle: 103,
            visible: true,
        }));
        let c3 = tracker.poll(&provider).unwrap().unwrap();
        assert_eq!(c3.shape_id, 3);
        assert!(c3.png_written);
        assert_eq!(
            c3.shape_def.as_ref().unwrap().system_kind,
            Some(SystemCursorKind::Hand)
        );

        let calls_before = provider.extract_calls();
        provider.set_state(Some(CursorHandleState {
            handle: 101,
            visible: true,
        }));
        let c4 = tracker.poll(&provider).unwrap().unwrap();
        assert_eq!(c4.shape_id, 1);
        assert!(c4.shape_def.is_none());
        assert!(!c4.png_written);
        assert_eq!(provider.extract_calls(), calls_before);

        provider.set_state(Some(CursorHandleState {
            handle: 201,
            visible: true,
        }));
        let c5 = tracker.poll(&provider).unwrap().unwrap();
        assert_eq!(c5.shape_id, 1);
        assert!(c5.shape_def.is_none());
        assert!(!c5.png_written);

        provider.set_state(Some(CursorHandleState {
            handle: 202,
            visible: true,
        }));
        let c6 = tracker.poll(&provider).unwrap().unwrap();
        assert_eq!(c6.shape_id, 4);
        assert!(c6.shape_def.is_some());
        assert!(!c6.png_written);
        assert_eq!(
            c6.shape_def.as_ref().unwrap().hash,
            c3.shape_def.as_ref().unwrap().hash
        );

        provider.set_state(Some(CursorHandleState {
            handle: 202,
            visible: false,
        }));
        let c7 = tracker.poll(&provider).unwrap().unwrap();
        assert_eq!(c7.shape_id, 4);
        assert!(!c7.visible);
        assert!(c7.shape_def.is_none());

        let entries: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        assert_eq!(entries.len(), 3);
        for entry in entries {
            let name = entry.file_name().to_string_lossy().to_string();
            let stem = name.strip_suffix(".png").unwrap();
            let bytes = std::fs::read(entry.path()).unwrap();
            assert_eq!(sha256_hex(&bytes), stem);

            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn win32_extracts_all_standard_system_cursors_cleanly() {
        let provider = WinCursorProvider::new();
        for kind in SystemCursorKind::STANDARD_KINDS {
            let hcursor = provider
                .standard_handle_for(kind)
                .unwrap_or_else(|| panic!("expected standard Win32 cursor for {kind:?}"));
            let bmp = provider
                .extract_bitmap(hcursor.0 as usize)
                .unwrap_or_else(|| panic!("failed to extract Win32 cursor bitmap for {kind:?}"));
            assert!(bmp.width > 0 && bmp.height > 0);
            assert_eq!(bmp.rgba.len(), (bmp.width * bmp.height * 4) as usize);
            assert_eq!(bmp.system_kind, Some(kind));

            assert!(
                bmp.rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0),
                "extracted bitmap for {kind:?} had zero opaque pixels"
            );
            let png = encode_rgba_png(bmp.width, bmp.height, &bmp.rgba).unwrap();
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        }
    }
}
