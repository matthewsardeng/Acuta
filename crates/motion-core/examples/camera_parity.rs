use motion_core::camera::{
    bake_camera_tracks, camera_tracks_bit_hash, golden_auto_zoom_fixture,
    regenerate_auto_zoom_segments, AutoZoomConfig, CameraZoomTarget, EasingCurve, ZoomEaseSpec,
};

fn main() {
    let fixture = golden_auto_zoom_fixture();
    let duration_us = (fixture.duration_ms as u64) * 1_000;

    let scenarios: &[(&str, AutoZoomConfig)] = &[
        (
            "golden_1440p_clamped_ease_in_out",
            AutoZoomConfig {
                scale: 1.8,
                allow_upscaling: false,
                ease_in: ZoomEaseSpec {
                    duration_ms: 350,
                    curve: EasingCurve::EaseInOut,
                },
                ease_out: ZoomEaseSpec {
                    duration_ms: 350,
                    curve: EasingCurve::EaseInOut,
                },
                ..AutoZoomConfig::default()
            },
        ),
        (
            "golden_1440p_upscale_spring",
            AutoZoomConfig {
                scale: 1.8,
                allow_upscaling: true,
                hold_ms: 900,
                min_gap_ms: 400,
                ease_in: ZoomEaseSpec {
                    duration_ms: 300,
                    curve: EasingCurve::Spring,
                },
                ease_out: ZoomEaseSpec {
                    duration_ms: 400,
                    curve: EasingCurve::CubicOut,
                },
                ..AutoZoomConfig::default()
            },
        ),
        (
            "golden_linear_ease_in_ease_out",
            AutoZoomConfig {
                scale: 1.5,
                allow_upscaling: true,
                ease_in: ZoomEaseSpec {
                    duration_ms: 250,
                    curve: EasingCurve::EaseIn,
                },
                ease_out: ZoomEaseSpec {
                    duration_ms: 250,
                    curve: EasingCurve::EaseOut,
                },
                ..AutoZoomConfig::default()
            },
        ),
        (
            "golden_clicks_only_linear",
            AutoZoomConfig {
                scale: 1.6,
                allow_upscaling: true,
                triggers: motion_core::camera::AutoZoomTriggersSpec {
                    click: true,
                    focus: false,
                    caret: false,
                    zoom_mark: true,
                },
                ease_in: ZoomEaseSpec {
                    duration_ms: 200,
                    curve: EasingCurve::Linear,
                },
                ease_out: ZoomEaseSpec {
                    duration_ms: 200,
                    curve: EasingCurve::Linear,
                },
                ..AutoZoomConfig::default()
            },
        ),
    ];

    print!("[");
    for (idx, (name, cfg)) in scenarios.iter().enumerate() {
        if idx > 0 {
            print!(",");
        }
        let segments = regenerate_auto_zoom_segments(
            &fixture.existing_segments,
            &fixture.triggers,
            duration_us,
            *cfg,
        );
        let (cx, cy, zoom) = bake_camera_tracks(
            &fixture.cursor_x,
            &fixture.cursor_y,
            &segments,
            fixture.source_width as f32,
            fixture.source_height as f32,
            10.0,
        );
        let cam_hash = camera_tracks_bit_hash(&cx, &cy, &zoom);

        print!("{{\"name\":\"{name}\",\"segments\":[");
        for (sidx, seg) in segments.iter().enumerate() {
            if sidx > 0 {
                print!(",");
            }
            let origin = match seg.origin {
                motion_core::camera::CameraZoomOrigin::Auto => "auto",
                motion_core::camera::CameraZoomOrigin::Manual => "manual",
            };
            let target_kind = match seg.target {
                CameraZoomTarget::FollowCursor { .. } => "follow_cursor",
                CameraZoomTarget::FixedRect { .. } => "fixed_rect",
            };
            print!(
                "{{\"id\":\"{}\",\"origin\":\"{}\",\"edited\":{},\"start_us\":{},\"end_us\":{},\"scale\":{:.6},\"target_kind\":\"{}\"}}",
                seg.id, origin, seg.edited, seg.start_us, seg.end_us, seg.scale, target_kind
            );
        }
        print!("],\"cam_hash_hex\":\"0x{cam_hash:016x}\"}}");
    }
    println!("]");
}
