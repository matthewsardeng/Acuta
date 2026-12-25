use crate::dpi::{PointPx, RectPx};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DisplayRefreshRate {
    pub num: u32,
    pub den: u32,
}

impl DisplayRefreshRate {
    pub fn is_valid(self) -> bool {
        self.num > 0 && self.den > 0
    }

    pub fn as_hz(self) -> f64 {
        if self.den == 0 {
            0.0
        } else {
            f64::from(self.num) / f64::from(self.den)
        }
    }

    pub fn rounded_hz(self) -> u32 {
        self.as_hz().round().max(0.0) as u32
    }
}

impl fmt::Display for DisplayRefreshRate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hz = self.as_hz();
        if (hz - hz.round()).abs() < 0.005 {
            write!(f, "{} Hz", hz.round() as u32)
        } else {
            write!(f, "{hz:.2} Hz")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub id: String,

    pub friendly_name: String,

    pub hmonitor: isize,

    pub adapter_luid: (i32, u32),
    pub is_primary: bool,

    pub bounds_px: RectPx,

    pub work_area_px: RectPx,

    pub dpi: u32,

    pub dpi_scale: f64,

    pub refresh_hz: DisplayRefreshRate,

    pub supported_hz: Vec<DisplayRefreshRate>,

    #[serde(default)]
    pub hdr_active: bool,
}

impl DisplayInfo {
    pub fn supported_hz_rounded(&self) -> Vec<u32> {
        let mut rates: Vec<u32> = self
            .supported_hz
            .iter()
            .filter(|r| r.is_valid())
            .map(|r| r.rounded_hz())
            .filter(|&hz| hz > 0)
            .collect();
        rates.sort_unstable();
        rates.dedup();
        rates
    }
}

pub fn monitor_containing_point(displays: &[DisplayInfo], point: PointPx) -> Option<&DisplayInfo> {
    displays.iter().find(|d| d.bounds_px.contains_point(point))
}

pub fn monitor_for_single_monitor_region(
    displays: &[DisplayInfo],
    region: RectPx,
) -> Option<&DisplayInfo> {
    if region.is_empty() {
        return None;
    }
    displays.iter().find(|d| d.bounds_px.contains_rect(region))
}

const HZ_DEDUP_EPSILON: f64 = 0.05;

fn gdi_hz_matches_rate(gdi_hz: u32, rate: DisplayRefreshRate) -> bool {
    let hz = rate.as_hz();
    hz.floor() as u32 == gdi_hz || hz.round() as u32 == gdi_hz
}

pub fn merge_supported_refresh_rates(
    gdi_hz: &[u32],
    dxgi_rates: &[DisplayRefreshRate],
    current: DisplayRefreshRate,
) -> Vec<DisplayRefreshRate> {
    let mut merged: Vec<DisplayRefreshRate> = Vec::new();

    for &rate in dxgi_rates {
        if !rate.is_valid() {
            continue;
        }
        let hz = rate.as_hz();
        if let Some(existing) = merged
            .iter_mut()
            .find(|r| (r.as_hz() - hz).abs() < HZ_DEDUP_EPSILON)
        {
            if existing.den == 1 && rate.den > 1 {
                *existing = rate;
            }
        } else {
            merged.push(rate);
        }
    }

    for &g in gdi_hz {
        if g == 0 {
            continue;
        }
        if !merged.iter().any(|&r| gdi_hz_matches_rate(g, r)) {
            merged.push(DisplayRefreshRate { num: g, den: 1 });
        }
    }

    if current.is_valid() {
        let cur_hz = current.as_hz();
        if let Some(existing) = merged.iter_mut().find(|r| {
            let diff = (r.as_hz() - cur_hz).abs();
            diff < 0.5 || (r.den == 1 && gdi_hz_matches_rate(r.num, current))
        }) {
            if existing.den == 1 && current.den > 1 {
                *existing = current;
            }
        } else {
            merged.push(current);
        }
    }

    merged.sort_by(|a, b| {
        a.as_hz()
            .total_cmp(&b.as_hz())
            .then_with(|| a.num.cmp(&b.num))
            .then_with(|| a.den.cmp(&b.den))
    });
    merged
}

#[cfg(target_os = "windows")]
#[cfg(target_os = "windows")]
pub fn enumerate_displays() -> Result<Vec<DisplayInfo>, String> {
    win_impl::enumerate_displays()
}

#[cfg(target_os = "linux")]
pub fn enumerate_displays() -> Result<Vec<DisplayInfo>, String> {
    crate::linux::enumerate_displays()
}

#[cfg(target_os = "macos")]
pub fn enumerate_displays() -> Result<Vec<DisplayInfo>, String> {
    crate::macos::enumerate_displays()
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
pub fn enumerate_displays() -> Result<Vec<DisplayInfo>, String> {
    Ok(Vec::new())
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::dpi::{dpi_scale_from_dpi, ensure_per_monitor_dpi_aware_v2, STANDARD_DPI};
    use std::collections::HashMap;
    use std::mem::size_of;
    use windows::core::{BOOL, PCWSTR};
    use windows::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
        DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
        DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_TARGET, DISPLAYCONFIG_PATH_INFO,
        DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
    };
    use windows::Win32::Foundation::{
        ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, LPARAM, LUID, RECT,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_DESC};
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ENUM_MODES};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, EnumDisplaySettingsExW, GetMonitorInfoW, DEVMODEW,
        ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_FLAGS, ENUM_DISPLAY_SETTINGS_MODE, HDC,
        HMONITOR, MONITORINFOEXW,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

    const MODE_IDX_INVALID: u32 = u32::MAX;

    struct DisplayConfigMeta {
        friendly_name: String,
        adapter_luid: (i32, u32),
        refresh_hz: DisplayRefreshRate,
        hdr_active: bool,
    }

    struct DxgiOutputMeta {
        adapter_luid: (i32, u32),
        modes: Vec<(u32, u32, DisplayRefreshRate)>,
    }

    struct RawMonitor {
        hmonitor: HMONITOR,
        device_name: String,
        device_wide: [u16; 32],
        is_primary: bool,
        bounds_px: RectPx,
        work_area_px: RectPx,
    }

    fn utf16_slice_to_string(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    fn rect_from_win(r: RECT) -> RectPx {
        RectPx::from_ltrb(r.left, r.top, r.right, r.bottom)
    }

    fn query_display_config_map() -> HashMap<String, DisplayConfigMeta> {
        let mut map = HashMap::new();
        let mut paths = Vec::new();
        let mut modes = Vec::new();

        for _ in 0..4 {
            let mut path_count = 0u32;
            let mut mode_count = 0u32;
            let err = unsafe {
                GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
            };
            if err != ERROR_SUCCESS {
                return map;
            }
            paths.resize(path_count as usize, DISPLAYCONFIG_PATH_INFO::default());
            modes.resize(mode_count as usize, DISPLAYCONFIG_MODE_INFO::default());
            let qerr = unsafe {
                QueryDisplayConfig(
                    QDC_ONLY_ACTIVE_PATHS,
                    &mut path_count,
                    paths.as_mut_ptr(),
                    &mut mode_count,
                    modes.as_mut_ptr(),
                    None,
                )
            };
            if qerr == ERROR_SUCCESS {
                paths.truncate(path_count as usize);
                modes.truncate(mode_count as usize);
                break;
            }
            if qerr != ERROR_INSUFFICIENT_BUFFER {
                return map;
            }
        }

        for path in &paths {
            let mut src_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            if unsafe { DisplayConfigGetDeviceInfo(&mut src_name.header) } != 0 {
                continue;
            }
            let gdi_name = utf16_slice_to_string(&src_name.viewGdiDeviceName);
            if gdi_name.is_empty() {
                continue;
            }

            let mut target_name = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            let friendly_name =
                if unsafe { DisplayConfigGetDeviceInfo(&mut target_name.header) } == 0 {
                    let parsed = utf16_slice_to_string(&target_name.monitorFriendlyDeviceName);
                    if parsed.is_empty() {
                        gdi_name.clone()
                    } else {
                        parsed
                    }
                } else {
                    gdi_name.clone()
                };

            let target_mode_idx = unsafe { path.targetInfo.Anonymous.modeInfoIdx };
            let vsync_rate = if target_mode_idx != MODE_IDX_INVALID {
                modes.get(target_mode_idx as usize).and_then(|mode| {
                    if mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_TARGET {
                        let r =
                            unsafe { mode.Anonymous.targetMode.targetVideoSignalInfo.vSyncFreq };
                        let rate = DisplayRefreshRate {
                            num: r.Numerator,
                            den: r.Denominator,
                        };
                        rate.is_valid().then_some(rate)
                    } else {
                        None
                    }
                })
            } else {
                None
            };

            let path_rate = DisplayRefreshRate {
                num: path.targetInfo.refreshRate.Numerator,
                den: path.targetInfo.refreshRate.Denominator,
            };
            let refresh_hz = vsync_rate.unwrap_or(path_rate);
            let LUID { HighPart, LowPart } = path.sourceInfo.adapterId;

            let mut color_info = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                    size: size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            let hdr_active = if unsafe { DisplayConfigGetDeviceInfo(&mut color_info.header) } == 0 {
                (unsafe { color_info.Anonymous.value } & 0x2) != 0
            } else {
                false
            };

            map.entry(gdi_name).or_insert(DisplayConfigMeta {
                friendly_name,
                adapter_luid: (HighPart, LowPart),
                refresh_hz,
                hdr_active,
            });
        }

        map
    }

    fn query_dxgi_output_map() -> HashMap<String, DxgiOutputMeta> {
        let mut map = HashMap::new();
        let factory: IDXGIFactory1 = match unsafe { CreateDXGIFactory1() } {
            Ok(f) => f,
            Err(_) => return map,
        };

        let mut adapter_idx = 0u32;
        while let Ok(adapter) = unsafe { factory.EnumAdapters1(adapter_idx) } {
            adapter_idx += 1;
            let adapter_luid = unsafe { adapter.GetDesc1() }
                .map(|d| (d.AdapterLuid.HighPart, d.AdapterLuid.LowPart))
                .unwrap_or((0, 0));

            let mut output_idx = 0u32;
            while let Ok(output) = unsafe { adapter.EnumOutputs(output_idx) } {
                output_idx += 1;
                let desc = match unsafe { output.GetDesc() } {
                    Ok(d) => d,
                    Err(_) => continue,
                };
                let device_name = utf16_slice_to_string(&desc.DeviceName);
                if device_name.is_empty() {
                    continue;
                }

                let mut num_modes = 0u32;
                if unsafe {
                    output.GetDisplayModeList(
                        DXGI_FORMAT_B8G8R8A8_UNORM,
                        DXGI_ENUM_MODES(0),
                        &mut num_modes,
                        None,
                    )
                }
                .is_err()
                    || num_modes == 0
                {
                    map.entry(device_name).or_insert(DxgiOutputMeta {
                        adapter_luid,
                        modes: Vec::new(),
                    });
                    continue;
                }

                let mut raw_modes = vec![DXGI_MODE_DESC::default(); num_modes as usize];
                if unsafe {
                    output.GetDisplayModeList(
                        DXGI_FORMAT_B8G8R8A8_UNORM,
                        DXGI_ENUM_MODES(0),
                        &mut num_modes,
                        Some(raw_modes.as_mut_ptr()),
                    )
                }
                .is_ok()
                {
                    raw_modes.truncate(num_modes as usize);
                    let modes = raw_modes
                        .into_iter()
                        .map(|m| {
                            (
                                m.Width,
                                m.Height,
                                DisplayRefreshRate {
                                    num: m.RefreshRate.Numerator,
                                    den: m.RefreshRate.Denominator,
                                },
                            )
                        })
                        .collect();
                    map.insert(
                        device_name,
                        DxgiOutputMeta {
                            adapter_luid,
                            modes,
                        },
                    );
                }
            }
        }

        map
    }

    unsafe extern "system" fn enum_monitors_proc(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let list = &mut *(lparam.0 as *mut Vec<RawMonitor>);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmonitor, &mut info.monitorInfo as *mut _ as *mut _).as_bool() {
            let device_name = utf16_slice_to_string(&info.szDevice);
            list.push(RawMonitor {
                hmonitor,
                device_name,
                device_wide: info.szDevice,
                is_primary: (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
                bounds_px: rect_from_win(info.monitorInfo.rcMonitor),
                work_area_px: rect_from_win(info.monitorInfo.rcWork),
            });
        }
        BOOL(1)
    }

    fn query_gdi_modes(device_wide: &[u16; 32], target_w: u32, target_h: u32) -> (u32, Vec<u32>) {
        let device_ptr = PCWSTR(device_wide.as_ptr());
        let mut cur_dm = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let current_hz = if unsafe {
            EnumDisplaySettingsExW(
                device_ptr,
                ENUM_CURRENT_SETTINGS,
                &mut cur_dm,
                ENUM_DISPLAY_SETTINGS_FLAGS(0),
            )
            .as_bool()
        } {
            cur_dm.dmDisplayFrequency
        } else {
            0
        };

        let match_w = if cur_dm.dmPelsWidth > 0 {
            cur_dm.dmPelsWidth
        } else {
            target_w
        };
        let match_h = if cur_dm.dmPelsHeight > 0 {
            cur_dm.dmPelsHeight
        } else {
            target_h
        };

        let mut hz_32bpp = Vec::new();
        let mut hz_any_bpp = Vec::new();
        let mut mode_idx = 0u32;
        loop {
            let mut dm = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            let ok = unsafe {
                EnumDisplaySettingsExW(
                    device_ptr,
                    ENUM_DISPLAY_SETTINGS_MODE(mode_idx),
                    &mut dm,
                    ENUM_DISPLAY_SETTINGS_FLAGS(0),
                )
                .as_bool()
            };
            if !ok {
                break;
            }
            mode_idx += 1;
            if dm.dmPelsWidth == match_w && dm.dmPelsHeight == match_h && dm.dmDisplayFrequency > 0
            {
                if dm.dmBitsPerPel >= 32 {
                    hz_32bpp.push(dm.dmDisplayFrequency);
                }
                hz_any_bpp.push(dm.dmDisplayFrequency);
            }
        }

        let supported = if hz_32bpp.is_empty() {
            hz_any_bpp
        } else {
            hz_32bpp
        };
        (current_hz, supported)
    }

    pub fn enumerate_displays() -> Result<Vec<DisplayInfo>, String> {
        let _ = ensure_per_monitor_dpi_aware_v2();

        let config_map = query_display_config_map();
        let dxgi_map = query_dxgi_output_map();

        let mut raw_monitors: Vec<RawMonitor> = Vec::new();
        let enum_ok = unsafe {
            EnumDisplayMonitors(
                None,
                None,
                Some(enum_monitors_proc),
                LPARAM((&mut raw_monitors as *mut Vec<RawMonitor>) as isize),
            )
            .as_bool()
        };
        if !enum_ok && raw_monitors.is_empty() {
            return Err("EnumDisplayMonitors failed".to_string());
        }

        let mut displays = Vec::with_capacity(raw_monitors.len());
        for mon in raw_monitors {
            let mut dpi_x = STANDARD_DPI;
            let mut dpi_y = STANDARD_DPI;
            let dpi = if unsafe {
                GetDpiForMonitor(mon.hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y)
            }
            .is_ok()
                && dpi_x > 0
            {
                dpi_x
            } else {
                STANDARD_DPI
            };

            let (gdi_current_hz, gdi_supported_hz) =
                query_gdi_modes(&mon.device_wide, mon.bounds_px.width, mon.bounds_px.height);

            let cfg = config_map.get(&mon.device_name);
            let dxgi = dxgi_map.get(&mon.device_name);

            let refresh_hz = cfg
                .map(|c| c.refresh_hz)
                .filter(|r| r.is_valid())
                .unwrap_or(DisplayRefreshRate {
                    num: gdi_current_hz.max(60),
                    den: 1,
                });

            let dxgi_rates: Vec<DisplayRefreshRate> = dxgi
                .map(|d| {
                    d.modes
                        .iter()
                        .filter(|&&(w, h, _)| w == mon.bounds_px.width && h == mon.bounds_px.height)
                        .map(|&(_, _, rate)| rate)
                        .collect()
                })
                .unwrap_or_default();

            let supported_hz =
                merge_supported_refresh_rates(&gdi_supported_hz, &dxgi_rates, refresh_hz);

            let friendly_name = cfg
                .map(|c| c.friendly_name.clone())
                .unwrap_or_else(|| mon.device_name.clone());

            let adapter_luid = cfg
                .map(|c| c.adapter_luid)
                .or_else(|| dxgi.map(|d| d.adapter_luid))
                .unwrap_or((0, 0));

            let hdr_active = cfg.map(|c| c.hdr_active).unwrap_or(false);

            displays.push(DisplayInfo {
                id: mon.device_name,
                friendly_name,
                hmonitor: mon.hmonitor.0 as isize,
                adapter_luid,
                is_primary: mon.is_primary,
                bounds_px: mon.bounds_px,
                work_area_px: mon.work_area_px,
                dpi,
                dpi_scale: dpi_scale_from_dpi(dpi),
                refresh_hz,
                supported_hz,
                hdr_active,
            });
        }

        displays.sort_by(|a, b| {
            b.is_primary
                .cmp(&a.is_primary)
                .then_with(|| a.bounds_px.x.cmp(&b.bounds_px.x))
                .then_with(|| a.bounds_px.y.cmp(&b.bounds_px.y))
                .then_with(|| a.id.cmp(&b.id))
        });

        Ok(displays)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_display(
        id: &str,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        dpi: u32,
        refresh_hz: DisplayRefreshRate,
    ) -> DisplayInfo {
        DisplayInfo {
            id: id.to_string(),
            friendly_name: id.to_string(),
            hmonitor: 1,
            adapter_luid: (0, 1),
            is_primary: x == 0 && y == 0,
            bounds_px: RectPx {
                x,
                y,
                width,
                height,
            },
            work_area_px: RectPx {
                x,
                y,
                width,
                height,
            },
            dpi,
            dpi_scale: f64::from(dpi) / 96.0,
            refresh_hz,
            supported_hz: vec![refresh_hz],
            hdr_active: false,
        }
    }

    #[test]
    fn refresh_rate_computes_exact_rational_hz_and_formats_cleanly() {
        let r144 = DisplayRefreshRate {
            num: 143_980,
            den: 1_000,
        };
        assert!(r144.is_valid());
        assert!((r144.as_hz() - 143.98).abs() < 1e-6);
        assert_eq!(r144.rounded_hz(), 144);
        assert_eq!(r144.to_string(), "143.98 Hz");

        let r60 = DisplayRefreshRate {
            num: 60_000,
            den: 1_000,
        };
        assert_eq!(r60.to_string(), "60 Hz");

        let zero = DisplayRefreshRate { num: 60, den: 0 };
        assert!(!zero.is_valid());
        assert_eq!(zero.as_hz(), 0.0);
    }

    #[test]
    fn merge_supported_refresh_rates_cross_checks_gdi_and_dxgi_without_duplicates() {
        let gdi = [59, 60, 120, 143, 165];
        let dxgi = [
            DisplayRefreshRate {
                num: 143_980,
                den: 1_000,
            },
            DisplayRefreshRate {
                num: 143_981,
                den: 1_000,
            },
            DisplayRefreshRate {
                num: 59_940,
                den: 1_000,
            },
            DisplayRefreshRate {
                num: 120_000,
                den: 1_000,
            },
            DisplayRefreshRate { num: 0, den: 1 },
        ];
        let current = DisplayRefreshRate {
            num: 143_980,
            den: 1_000,
        };

        let merged = merge_supported_refresh_rates(&gdi, &dxgi, current);
        let hz: Vec<f64> = merged.iter().map(|r| r.as_hz()).collect();

        assert_eq!(merged.len(), 4, "merged rates: {merged:?}");
        assert!((hz[0] - 59.94).abs() < 1e-3);
        assert!((hz[1] - 120.0).abs() < 1e-3);
        assert!((hz[2] - 143.98).abs() < 1e-3);
        assert!((hz[3] - 165.0).abs() < 1e-3);
    }

    #[test]
    fn merge_supported_refresh_rates_upgrades_gdi_integer_to_exact_current_rational() {
        let gdi = [60, 143];
        let dxgi = [];
        let current = DisplayRefreshRate {
            num: 143_980,
            den: 1_000,
        };

        let merged = merge_supported_refresh_rates(&gdi, &dxgi, current);
        assert_eq!(
            merged,
            vec![
                DisplayRefreshRate { num: 60, den: 1 },
                DisplayRefreshRate {
                    num: 143_980,
                    den: 1_000
                },
            ]
        );
    }

    #[test]
    fn multi_monitor_mixed_dpi_lookup_and_single_monitor_region_constraint() {
        let displays = vec![
            sample_display(
                r"\\.\DISPLAY1",
                0,
                0,
                3840,
                2160,
                144,
                DisplayRefreshRate {
                    num: 143_980,
                    den: 1_000,
                },
            ),
            sample_display(
                r"\\.\DISPLAY2",
                -2560,
                0,
                2560,
                1440,
                96,
                DisplayRefreshRate {
                    num: 165_000,
                    den: 1_000,
                },
            ),
            sample_display(
                r"\\.\DISPLAY3",
                3840,
                200,
                1920,
                1080,
                120,
                DisplayRefreshRate {
                    num: 59_940,
                    den: 1_000,
                },
            ),
        ];

        assert_eq!(
            monitor_containing_point(&displays, PointPx { x: -100, y: 500 }).map(|d| d.id.as_str()),
            Some(r"\\.\DISPLAY2")
        );
        assert_eq!(
            monitor_containing_point(&displays, PointPx { x: 4000, y: 300 }).map(|d| d.id.as_str()),
            Some(r"\\.\DISPLAY3")
        );
        assert_eq!(
            monitor_containing_point(&displays, PointPx { x: 4000, y: 50 }),
            None
        );

        let single_region = RectPx {
            x: 100,
            y: 100,
            width: 1920,
            height: 1080,
        };
        assert_eq!(
            monitor_for_single_monitor_region(&displays, single_region).map(|d| d.id.as_str()),
            Some(r"\\.\DISPLAY1")
        );

        let spanning = RectPx {
            x: -200,
            y: 100,
            width: 800,
            height: 600,
        };
        assert_eq!(monitor_for_single_monitor_region(&displays, spanning), None);

        assert_eq!(
            monitor_for_single_monitor_region(&displays, RectPx::default()),
            None
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn enumerate_displays_returns_valid_primary_monitor() {
        let displays = enumerate_displays().expect("enumerate_displays should succeed");
        assert!(
            !displays.is_empty(),
            "expected at least one active display on Windows"
        );
        assert!(
            displays.iter().any(|d| d.is_primary),
            "expected a primary display"
        );
        for d in &displays {
            assert!(!d.id.is_empty());
            assert!(d.bounds_px.width > 0 && d.bounds_px.height > 0);
            assert!(d.dpi >= 96);
            assert!(d.dpi_scale >= 1.0);
            assert!(d.refresh_hz.is_valid() && d.refresh_hz.as_hz() > 0.0);
            assert!(
                !d.supported_hz.is_empty(),
                "display {} should report supported refresh rates",
                d.id
            );
            for pair in d.supported_hz.windows(2) {
                assert!(pair[0].as_hz() <= pair[1].as_hz());
            }
        }
    }
}
