#[cfg(not(target_os = "windows"))]
#[test]
fn unix_wgpu_export_pipeline_produces_valid_mp4_and_gif() {
    use export::{export_project, ExportPresetId, ExportRequest};
    use std::fs;
    use std::process::Command;
    use telemetry_format::{
        CaptureTargetKind, CaptureTargetManifest, ProjectFile, RecordingManifest, RecordingSegment,
        SizePxManifest, VideoTrackMetadata,
    };

    let tmp_dir =
        std::env::temp_dir().join(format!("acuta_unix_export_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).expect("create temp recording dir");

    let src_video = tmp_dir.join("screen.mp4");
    let gen_status = Command::new("ffmpeg")
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=0.4:size=320x180:rate=30",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-colorspace",
            "bt709",
            "-color_range",
            "tv",
            &src_video.to_string_lossy(),
        ])
        .status()
        .expect("run ffmpeg testsrc");
    assert!(gen_status.success(), "ffmpeg testsrc failed");

    let mut manifest = RecordingManifest::new(1_000_000_000, 0);
    manifest.segments = vec![RecordingSegment {
        start_us: 0,
        end_us: 400_000,
    }];
    manifest.target = Some(CaptureTargetManifest {
        kind: CaptureTargetKind::Display,
        monitor: None,
        window: None,
        crop_rect_px: None,
        output_size_px: SizePxManifest {
            width: 320,
            height: 180,
        },
    });
    manifest.video = Some(VideoTrackMetadata {
        file: "screen.mp4".to_string(),
        codec: "h264".to_string(),
        chroma: "4:2:0".to_string(),
        width: 320,
        height: 180,
        fps_cap: Some(30.0),
        vfr: false,
        color_space: "bt709_limited".to_string(),
        dropped_frames: 0,
        encoder_telemetry: None,
    });
    manifest
        .write_to_file(&tmp_dir.join("recording.json"))
        .expect("write manifest");

    let mut project = ProjectFile::new("screen.mp4");
    project.edits = vec![telemetry_format::EditRange {
        src_in_us: 0,
        src_out_us: 400_000,
    }];
    project.export.fps = 30;
    project.export.resolution = SizePxManifest {
        width: 320,
        height: 180,
    };

    let out_mp4 = tmp_dir.join("out.mp4");
    let req_mp4 = ExportRequest::with_preset(
        tmp_dir.clone(),
        project.clone(),
        out_mp4.clone(),
        ExportPresetId::Mp4Web,
    );
    let stats_mp4 = export_project(&req_mp4, |_| {}).expect("export mp4 via wgpu");
    assert!(stats_mp4.frames_encoded >= 10);
    assert!(stats_mp4.bytes_written > 1000);
    assert!(out_mp4.is_file());

    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,width,height",
            "-of",
            "default=noprint_wrappers=1",
            &out_mp4.to_string_lossy(),
        ])
        .output()
        .expect("ffprobe output");
    assert!(probe.status.success());
    let probe_text = String::from_utf8_lossy(&probe.stdout);
    assert!(probe_text.contains("width=320"));
    assert!(probe_text.contains("height=180"));

    let out_gif = tmp_dir.join("out.gif");
    let req_gif = ExportRequest::with_preset(
        tmp_dir.clone(),
        project,
        out_gif.clone(),
        ExportPresetId::Gif,
    );
    let stats_gif = export_project(&req_gif, |_| {}).expect("export gif via wgpu");
    assert!(stats_gif.bytes_written > 500);
    assert!(out_gif.is_file());

    let _ = fs::remove_dir_all(&tmp_dir);
}
