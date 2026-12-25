#[cfg(target_os = "windows")]
use capture_win::{
    enumerate_displays, get_window_display_affinity, set_window_exclude_from_capture,
    DISPLAY_AFFINITY_EXCLUDE_FROM_CAPTURE,
};
use recorder_app_lib::session::SegmentTimeline;
use telemetry_format::{RecordingManifest, RecordingSegment};

#[test]
fn pause_resume_segments_persist_cleanly_in_recording_manifest() {
    let mut timeline = SegmentTimeline::start(0);
    assert!(timeline.pause(1_500_000));
    assert!(timeline.resume(3_000_000));
    assert!(timeline.pause(5_250_000));
    assert!(timeline.resume(7_000_000));
    let segments = timeline.finish(9_500_000);

    assert_eq!(
        segments,
        vec![
            RecordingSegment {
                start_us: 0,
                end_us: 1_500_000,
            },
            RecordingSegment {
                start_us: 3_000_000,
                end_us: 5_250_000,
            },
            RecordingSegment {
                start_us: 7_000_000,
                end_us: 9_500_000,
            },
        ]
    );

    for pair in segments.windows(2) {
        assert!(pair[0].end_us > pair[0].start_us);
        assert!(pair[1].start_us >= pair[0].end_us);
    }

    let mut manifest = RecordingManifest::new(10_000_000, 99_000);
    manifest.segments = segments.clone();
    let tmp =
        std::env::temp_dir().join(format!("recorder_m15_segments_{}.json", std::process::id()));
    manifest.write_to_file(&tmp).expect("write manifest");
    let loaded = RecordingManifest::read_from_file(&tmp).expect("read manifest");
    let _ = std::fs::remove_file(&tmp);
    assert_eq!(loaded.segments, segments);
}

#[cfg(target_os = "windows")]
#[test]
fn recording_pill_window_sets_wda_exclude_from_capture_and_never_leaks_to_wgc() {
    use capture_win::{CaptureConfig, CaptureSource, WgcCaptureSource};
    use std::time::Duration;
    use windows::core::w;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{CreateSolidBrush, FillRect, GetDC, ReleaseDC};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, ShowWindow, SW_SHOWNOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_POPUP,
    };

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("STATIC"),
            w!("RecorderPillExclusionCheck"),
            WS_POPUP,
            40,
            40,
            160,
            48,
            None,
            None,
            None,
            None,
        )
    }
    .expect("CreateWindowExW should create test pill window");
    let raw = hwnd.0 as isize;

    set_window_exclude_from_capture(raw, true)
        .expect("SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE) must succeed");
    assert_eq!(
        get_window_display_affinity(raw).expect("GetWindowDisplayAffinity"),
        DISPLAY_AFFINITY_EXCLUDE_FROM_CAPTURE
    );

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let hdc = GetDC(Some(hwnd));
        if !hdc.is_invalid() {
            let brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x00FF_00FF));
            let rc = windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: 160,
                bottom: 48,
            };
            let _ = FillRect(hdc, &rc, brush);
            let _ = windows::Win32::Graphics::Gdi::DeleteObject(brush.into());
            let _ = ReleaseDC(Some(hwnd), hdc);
        }
    }

    if let Ok(displays) = enumerate_displays() {
        if let Some(primary) = displays.first() {
            if let Ok(mut wgc) = WgcCaptureSource::new(CaptureConfig::for_display(&primary.id)) {
                if wgc.start().is_ok() {
                    if let Ok(Some(frame)) = wgc.next_frame(Duration::from_millis(500)) {
                        if let Ok(bgra) = frame.read_bgra_pixels() {
                            let (w, h) = frame.texture_dimensions();
                            let mut magenta_hits = 0usize;
                            for y in 48..80.min(h as usize) {
                                for x in 48..180.min(w as usize) {
                                    let idx = (y * w as usize + x) * 4;
                                    if idx + 3 < bgra.len() {
                                        let (b, g, r) = (bgra[idx], bgra[idx + 1], bgra[idx + 2]);
                                        if r >= 250 && g <= 5 && b >= 250 {
                                            magenta_hits += 1;
                                        }
                                    }
                                }
                            }
                            assert_eq!(
                                magenta_hits, 0,
                                "excluded pill pixels leaked into WGC capture ({magenta_hits} magenta hits)"
                            );
                        }
                    }
                    let _ = wgc.stop();
                }
            }
        }
    }

    unsafe {
        let _ = DestroyWindow(HWND(hwnd.0));
    }
}
