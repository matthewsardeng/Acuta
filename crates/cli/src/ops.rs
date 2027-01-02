use export::{
    export_project, format_captions_srt, format_captions_vtt, ExportPresetId, ExportProgress,
    ExportRequest, UpscaleMode,
};
use motion_core::{
    generate_auto_zoom_segments, lossless_zoom_limit, AutoZoomConfig, AutoZoomTriggerEvent,
    AutoZoomTriggerKind, AutoZoomTriggersSpec, CameraZoomOrigin, CameraZoomSegment,
    CameraZoomTarget, EasingCurve as MotionEasingCurve, ZoomEaseSpec,
};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use telemetry_format::{
    derive_pointer_gestures, read_recovering, AspectRatioPreset, DeviceFrameKind, EasingCurve,
    EditRange, FrameBackground, MarkerKind, PointerGestureKind, ProjectFile, RecordingManifest,
    RectPxManifest, TelemetryTimeline, ZoomEase, ZoomSegment, ZoomSegmentOrigin, ZoomTarget,
};

const PROJECT_SUFFIX: &str = ".project.json";
const RESERVED_DIRS: &[&str] = &["projects", "proxies", "thumbnails", "exports"];

fn settings_file_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        if !local_app_data.trim().is_empty() {
            return PathBuf::from(local_app_data)
                .join("Acuta")
                .join("settings.json");
        }
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Acuta")
                .join("settings.json");
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join("acuta").join("settings.json");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home)
                    .join(".config")
                    .join("acuta")
                    .join("settings.json");
            }
        }
    }
    std::env::temp_dir().join("acuta_settings.json")
}

pub fn default_recordings_dir() -> PathBuf {
    if let Ok(explicit) = std::env::var("ACUTA_RECORDINGS_DIR") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }

    let settings_path = settings_file_path();
    if let Ok(raw) = std::fs::read_to_string(&settings_path) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(dir) = val
                .get("recordings_dir")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return PathBuf::from(dir);
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(user_profile) = std::env::var("USERPROFILE") {
            if !user_profile.trim().is_empty() {
                return PathBuf::from(user_profile).join("Videos").join("Acuta");
            }
        }
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            if !local_app_data.trim().is_empty() {
                return PathBuf::from(local_app_data)
                    .join("Acuta")
                    .join("Recordings");
            }
        }
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join("Movies").join("Acuta");
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(xdg_videos) = std::env::var("XDG_VIDEOS_DIR") {
            if !xdg_videos.trim().is_empty() {
                return PathBuf::from(xdg_videos).join("Acuta");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home).join("Videos").join("Acuta");
            }
        }
    }
    std::env::temp_dir().join("acuta_recordings")
}

pub fn resolve_recording_dir(
    project_path: &Path,
    project: &ProjectFile,
    explicit: Option<&Path>,
) -> PathBuf {
    if let Some(dir) = explicit {
        return dir.to_path_buf();
    }
    let raw = Path::new(&project.recording_path);
    if raw.is_absolute() {
        raw.to_path_buf()
    } else if let Some(parent) = project_path.parent() {
        parent.join(raw)
    } else {
        raw.to_path_buf()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliRecordingInfo {
    pub folder: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub duration_us: u64,
    pub has_video: bool,
    pub has_telemetry: bool,
}

pub fn list_recordings(recordings_dir: &Path) -> Vec<CliRecordingInfo> {
    let Ok(entries) = std::fs::read_dir(recordings_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if RESERVED_DIRS.contains(&name.as_str()) {
            continue;
        }
        let manifest_path = dir.join("recording.json");
        let Ok(manifest) = RecordingManifest::read_from_file(&manifest_path) else {
            continue;
        };
        let (width, height, has_video) = if let Some(ref v) = manifest.video {
            (v.width, v.height, dir.join(&v.file).is_file())
        } else if let Some(ref t) = manifest.target {
            (t.output_size_px.width, t.output_size_px.height, false)
        } else {
            (0, 0, false)
        };
        let duration_us = manifest
            .segments
            .iter()
            .map(|s| s.end_us)
            .max()
            .unwrap_or(0);
        out.push(CliRecordingInfo {
            folder: dir.to_string_lossy().into_owned(),
            name,
            width,
            height,
            duration_us,
            has_video,
            has_telemetry: dir.join("telemetry.bin").is_file(),
        });
    }
    out.sort_by(|a, b| b.name.cmp(&a.name));
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliProjectInfo {
    pub project_path: String,
    pub recording_path: String,
    pub name: String,
    pub edit_count: usize,
    pub zoom_segment_count: usize,
    pub caption_count: usize,
    pub recording_missing: bool,
}

pub fn list_projects(recordings_dir: &Path) -> Vec<CliProjectInfo> {
    let projects_dir = recordings_dir.join("projects");
    let Ok(entries) = std::fs::read_dir(projects_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().into_owned();
        if !fname.ends_with(PROJECT_SUFFIX) {
            continue;
        }
        let Ok(project) = ProjectFile::read_from_file(&path) else {
            continue;
        };
        let rec_dir = resolve_recording_dir(&path, &project, None);
        let recording_missing = !rec_dir.join("recording.json").is_file();
        let name = fname
            .strip_suffix(PROJECT_SUFFIX)
            .unwrap_or(&fname)
            .to_string();
        out.push(CliProjectInfo {
            project_path: path.to_string_lossy().into_owned(),
            recording_path: project.recording_path,
            name,
            edit_count: project.edits.len(),
            zoom_segment_count: project.zoom.segments.len(),
            caption_count: project.captions.segments.len(),
            recording_missing,
        });
    }
    out.sort_by(|a, b| b.name.cmp(&a.name));
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectInspection {
    pub project_path: String,
    pub recording_dir: String,
    pub recording_missing: bool,
    pub source_width: u32,
    pub source_height: u32,
    pub export_width: u32,
    pub export_height: u32,
    pub lossless_zoom_limit: f64,
    pub duration_us: u64,
    pub edit_count: usize,
    pub zoom_segment_count: usize,
    pub speed_segment_count: usize,
    pub privacy_mask_count: usize,
    pub annotation_count: usize,
    pub caption_count: usize,
    pub telemetry_moves: usize,
    pub telemetry_clicks: usize,
    pub telemetry_zoom_marks: usize,
}

fn load_telemetry_timeline(recording_dir: &Path) -> Option<TelemetryTimeline> {
    let path = recording_dir.join("telemetry.bin");
    if !path.is_file() {
        return None;
    }
    let file = File::open(path).ok()?;
    let recovered = read_recovering(BufReader::new(file)).ok()?;
    Some(TelemetryTimeline::from_recovered(&recovered))
}

fn infer_duration_us(
    manifest: Option<&RecordingManifest>,
    timeline: Option<&TelemetryTimeline>,
) -> u64 {
    let seg_dur = manifest
        .map(|m| m.segments.iter().map(|s| s.end_us).max().unwrap_or(0))
        .unwrap_or(0);
    seg_dur.max(timeline.map_or(0, |t| t.duration_us))
}

pub fn inspect_project(project_path: &Path) -> Result<ProjectInspection, String> {
    let project = ProjectFile::read_from_file(project_path)
        .map_err(|e| format!("failed to read project file: {e}"))?;
    let rec_dir = resolve_recording_dir(project_path, &project, None);
    let manifest = RecordingManifest::read_from_file(&rec_dir.join("recording.json")).ok();
    let timeline = load_telemetry_timeline(&rec_dir);
    let recording_missing = manifest.is_none();

    let (source_width, source_height) = manifest
        .as_ref()
        .and_then(|m| {
            m.video.as_ref().map(|v| (v.width, v.height)).or_else(|| {
                m.target
                    .as_ref()
                    .map(|t| (t.output_size_px.width, t.output_size_px.height))
            })
        })
        .unwrap_or((0, 0));

    let export_width = project.export.resolution.width;
    let export_height = project.export.resolution.height;
    let z_max = if source_width > 0 && source_height > 0 {
        lossless_zoom_limit(source_width, source_height, export_width, export_height)
    } else {
        1.0
    };
    let duration_us = infer_duration_us(manifest.as_ref(), timeline.as_ref());

    let (telemetry_moves, telemetry_clicks, telemetry_zoom_marks) = if let Some(ref tl) = timeline {
        let clicks = derive_pointer_gestures(&tl.buttons)
            .into_iter()
            .filter(|g| g.kind == PointerGestureKind::Click)
            .count();
        let zoom_marks = tl
            .markers
            .iter()
            .filter(|m| m.marker.kind == MarkerKind::ZoomMark)
            .count();
        (tl.move_t_us.len(), clicks, zoom_marks)
    } else {
        (0, 0, 0)
    };

    Ok(ProjectInspection {
        project_path: project_path.to_string_lossy().into_owned(),
        recording_dir: rec_dir.to_string_lossy().into_owned(),
        recording_missing,
        source_width,
        source_height,
        export_width,
        export_height,
        lossless_zoom_limit: z_max,
        duration_us,
        edit_count: project.edits.len(),
        zoom_segment_count: project.zoom.segments.len(),
        speed_segment_count: project.speed_segments.len(),
        privacy_mask_count: project.privacy_masks.len(),
        annotation_count: project.annotations.len(),
        caption_count: project.captions.segments.len(),
        telemetry_moves,
        telemetry_clicks,
        telemetry_zoom_marks,
    })
}

pub fn init_project_for_recording(
    recording_dir: &Path,
    project_path: &Path,
) -> Result<ProjectInspection, String> {
    let manifest_path = recording_dir.join("recording.json");
    let manifest = RecordingManifest::read_from_file(&manifest_path)
        .map_err(|e| format!("failed to read recording.json: {e}"))?;
    let timeline = load_telemetry_timeline(recording_dir);
    let duration_us = infer_duration_us(Some(&manifest), timeline.as_ref());

    let canonical_rec = recording_dir
        .canonicalize()
        .unwrap_or_else(|_| recording_dir.to_path_buf());
    let mut project = ProjectFile::new(canonical_rec.to_string_lossy().into_owned());
    let mut edits: Vec<EditRange> = manifest
        .segments
        .iter()
        .filter(|s| s.end_us > s.start_us)
        .map(|s| EditRange {
            src_in_us: s.start_us,
            src_out_us: s.end_us,
        })
        .collect();
    if edits.is_empty() && duration_us > 0 {
        edits.push(EditRange {
            src_in_us: 0,
            src_out_us: duration_us,
        });
    }
    project.edits = edits;
    project
        .write_to_file(project_path)
        .map_err(|e| format!("failed to write project file: {e}"))?;
    inspect_project(project_path)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FramingPatch {
    pub aspect_ratio: Option<String>,
    pub padding_px: Option<u32>,
    pub corner_radius_px: Option<u32>,
    pub device_frame: Option<String>,
    pub background_color: Option<String>,
    pub crop_left: Option<f64>,
    pub crop_top: Option<f64>,
    pub crop_right: Option<f64>,
    pub crop_bottom: Option<f64>,
}

fn parse_aspect_ratio(raw: &str) -> Result<AspectRatioPreset, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "auto" => Ok(AspectRatioPreset::Auto),
        "16:9" | "16x9" | "ratio_16x9" => Ok(AspectRatioPreset::Ratio16x9),
        "9:16" | "9x16" | "ratio_9x16" => Ok(AspectRatioPreset::Ratio9x16),
        "1:1" | "1x1" | "ratio_1x1" => Ok(AspectRatioPreset::Ratio1x1),
        "4:5" | "4x5" | "ratio_4x5" => Ok(AspectRatioPreset::Ratio4x5),
        "4:3" | "4x3" | "ratio_4x3" => Ok(AspectRatioPreset::Ratio4x3),
        other => Err(format!("unknown aspect ratio preset '{other}'")),
    }
}

fn parse_device_frame(raw: &str) -> Result<DeviceFrameKind, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "none" => Ok(DeviceFrameKind::None),
        "window_dark" | "window-dark" | "dark" => Ok(DeviceFrameKind::WindowDark),
        "window_light" | "window-light" | "light" => Ok(DeviceFrameKind::WindowLight),
        "browser" => Ok(DeviceFrameKind::Browser),
        "phone" => Ok(DeviceFrameKind::Phone),
        other => Err(format!("unknown device frame '{other}'")),
    }
}

pub fn update_framing(
    project_path: &Path,
    patch: &FramingPatch,
) -> Result<ProjectInspection, String> {
    let mut project = ProjectFile::read_from_file(project_path)
        .map_err(|e| format!("failed to read project file: {e}"))?;

    if let Some(ref raw_aspect) = patch.aspect_ratio {
        project.frame.aspect_ratio = parse_aspect_ratio(raw_aspect)?;
    }
    if let Some(pad) = patch.padding_px {
        project.frame.padding_px = pad.min(320);
        project.frame.padding_sides = None;
    }
    if let Some(radius) = patch.corner_radius_px {
        project.frame.corner_radius_px = radius.min(96);
    }
    if let Some(ref raw_device) = patch.device_frame {
        project.frame.device_frame = parse_device_frame(raw_device)?;
    }
    if let Some(ref color) = patch.background_color {
        let trimmed = color.trim();
        if !trimmed.starts_with('#')
            || (trimmed.len() != 4 && trimmed.len() != 7)
            || !trimmed[1..].bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(format!("invalid hex background color '{trimmed}'"));
        }
        project.frame.background = FrameBackground::Solid {
            color: trimmed.to_string(),
        };
    }
    if let Some(v) = patch.crop_left {
        project.frame.crop.left = v.clamp(0.0, 0.45);
    }
    if let Some(v) = patch.crop_top {
        project.frame.crop.top = v.clamp(0.0, 0.45);
    }
    if let Some(v) = patch.crop_right {
        project.frame.crop.right = v.clamp(0.0, 0.45);
    }
    if let Some(v) = patch.crop_bottom {
        project.frame.crop.bottom = v.clamp(0.0, 0.45);
    }

    project
        .write_to_file(project_path)
        .map_err(|e| format!("failed to write project file: {e}"))?;
    inspect_project(project_path)
}

pub fn add_zoom_mark_segment(
    project_path: &Path,
    at_ms: u64,
    duration_ms: u32,
    scale: f64,
) -> Result<ZoomSegment, String> {
    let mut project = ProjectFile::read_from_file(project_path)
        .map_err(|e| format!("failed to read project file: {e}"))?;
    let rec_dir = resolve_recording_dir(project_path, &project, None);
    let manifest = RecordingManifest::read_from_file(&rec_dir.join("recording.json")).ok();
    let timeline = load_telemetry_timeline(&rec_dir);
    let duration_us = infer_duration_us(manifest.as_ref(), timeline.as_ref());

    let start_us = at_ms.saturating_mul(1_000);
    let raw_end = start_us.saturating_add(u64::from(duration_ms.max(200)) * 1_000);
    let end_us = if duration_us > 0 {
        raw_end.min(duration_us).max(start_us.saturating_add(1_000))
    } else {
        raw_end
    };

    let seg = ZoomSegment {
        id: format!("zm-cli-{}", start_us / 1_000),
        origin: ZoomSegmentOrigin::Manual,
        edited: true,
        start_us,
        end_us,
        scale: scale.clamp(1.05, 4.0),
        target: ZoomTarget::FollowCursor { dead_zone: 48.0 },
        ease_in: ZoomEase::default(),
        ease_out: ZoomEase::default(),
    };
    project.zoom.segments.push(seg.clone());
    project
        .zoom
        .segments
        .sort_by_key(|s| (s.start_us, s.end_us));
    project
        .write_to_file(project_path)
        .map_err(|e| format!("failed to write project file: {e}"))?;
    Ok(seg)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AutoZoomTuneOptions {
    pub scale: Option<f64>,
    pub hold_ms: Option<u32>,
    pub min_gap_ms: Option<u32>,
    pub allow_upscaling: Option<bool>,
}

fn to_motion_curve(curve: EasingCurve) -> MotionEasingCurve {
    match curve {
        EasingCurve::Linear => MotionEasingCurve::Linear,
        EasingCurve::EaseIn => MotionEasingCurve::EaseIn,
        EasingCurve::EaseOut => MotionEasingCurve::EaseOut,
        EasingCurve::EaseInOut | EasingCurve::Unknown => MotionEasingCurve::EaseInOut,
        EasingCurve::CubicOut => MotionEasingCurve::CubicOut,
        EasingCurve::Spring => MotionEasingCurve::Spring,
    }
}

fn from_motion_curve(curve: MotionEasingCurve) -> EasingCurve {
    match curve {
        MotionEasingCurve::Linear => EasingCurve::Linear,
        MotionEasingCurve::EaseIn => EasingCurve::EaseIn,
        MotionEasingCurve::EaseOut => EasingCurve::EaseOut,
        MotionEasingCurve::EaseInOut => EasingCurve::EaseInOut,
        MotionEasingCurve::CubicOut => EasingCurve::CubicOut,
        MotionEasingCurve::Spring => EasingCurve::Spring,
    }
}

fn convert_motion_segment(seg: CameraZoomSegment) -> ZoomSegment {
    let origin = match seg.origin {
        CameraZoomOrigin::Auto => ZoomSegmentOrigin::Auto,
        CameraZoomOrigin::Manual => ZoomSegmentOrigin::Manual,
    };
    let target = match seg.target {
        CameraZoomTarget::FollowCursor { dead_zone_px } => ZoomTarget::FollowCursor {
            dead_zone: f64::from(dead_zone_px),
        },
        CameraZoomTarget::FixedRect { x, y, w, h } => ZoomTarget::FixedRect {
            rect: RectPxManifest {
                x: x.round() as i32,
                y: y.round() as i32,
                width: w.max(1.0).round() as u32,
                height: h.max(1.0).round() as u32,
            },
        },
    };
    ZoomSegment {
        id: seg.id,
        origin,
        edited: seg.edited,
        start_us: seg.start_us,
        end_us: seg.end_us,
        scale: f64::from(seg.scale),
        target,
        ease_in: ZoomEase {
            duration_ms: seg.ease_in.duration_ms,
            curve: from_motion_curve(seg.ease_in.curve),
        },
        ease_out: ZoomEase {
            duration_ms: seg.ease_out.duration_ms,
            curve: from_motion_curve(seg.ease_out.curve),
        },
    }
}

pub fn regenerate_auto_zoom(
    project_path: &Path,
    opts: AutoZoomTuneOptions,
) -> Result<usize, String> {
    let mut project = ProjectFile::read_from_file(project_path)
        .map_err(|e| format!("failed to read project file: {e}"))?;
    if let Some(scale) = opts.scale {
        project.zoom.auto.scale = scale.clamp(1.05, 4.0);
    }
    if let Some(hold_ms) = opts.hold_ms {
        project.zoom.auto.hold_ms = hold_ms.clamp(200, 10_000);
    }
    if let Some(min_gap_ms) = opts.min_gap_ms {
        project.zoom.auto.min_gap_ms = min_gap_ms.clamp(0, 10_000);
    }
    if let Some(allow) = opts.allow_upscaling {
        project.zoom.auto.allow_upscaling = allow;
    }
    project.zoom.auto.enabled = true;

    let rec_dir = resolve_recording_dir(project_path, &project, None);
    let manifest = RecordingManifest::read_from_file(&rec_dir.join("recording.json")).ok();
    let timeline = load_telemetry_timeline(&rec_dir);
    let duration_us = infer_duration_us(manifest.as_ref(), timeline.as_ref());

    let (src_w, src_h) = manifest
        .as_ref()
        .and_then(|m| {
            m.video.as_ref().map(|v| (v.width, v.height)).or_else(|| {
                m.target
                    .as_ref()
                    .map(|t| (t.output_size_px.width, t.output_size_px.height))
            })
        })
        .unwrap_or((1920, 1080));

    let mut triggers = Vec::new();
    if let Some(ref tl) = timeline {
        for g in derive_pointer_gestures(&tl.buttons) {
            if g.kind == PointerGestureKind::Click {
                triggers.push(AutoZoomTriggerEvent::click(
                    g.down_t_us,
                    f32::from(g.down_x as i16),
                    f32::from(g.down_y as i16),
                ));
            }
        }
        for f in &tl.focus_rects {
            triggers.push(AutoZoomTriggerEvent {
                t_us: f.t_us,
                kind: AutoZoomTriggerKind::Focus,
                x: f.focus.rect_px.x as f32 + f.focus.rect_px.width as f32 * 0.5,
                y: f.focus.rect_px.y as f32 + f.focus.rect_px.height as f32 * 0.5,
                rect_x: f.focus.rect_px.x as f32,
                rect_y: f.focus.rect_px.y as f32,
                rect_w: f.focus.rect_px.width as f32,
                rect_h: f.focus.rect_px.height as f32,
            });
        }
        for c in &tl.caret_rects {
            triggers.push(AutoZoomTriggerEvent {
                t_us: c.t_us,
                kind: AutoZoomTriggerKind::Caret,
                x: c.caret.rect_px.x as f32 + c.caret.rect_px.width as f32 * 0.5,
                y: c.caret.rect_px.y as f32 + c.caret.rect_px.height as f32 * 0.5,
                rect_x: c.caret.rect_px.x as f32,
                rect_y: c.caret.rect_px.y as f32,
                rect_w: c.caret.rect_px.width as f32,
                rect_h: c.caret.rect_px.height as f32,
            });
        }
        for m in &tl.markers {
            if m.marker.kind == MarkerKind::ZoomMark {
                triggers.push(AutoZoomTriggerEvent::zoom_mark(
                    m.t_us,
                    src_w as f32 * 0.5,
                    src_h as f32 * 0.5,
                ));
            }
        }
    }

    let cfg = AutoZoomConfig {
        enabled: project.zoom.auto.enabled,
        triggers: AutoZoomTriggersSpec {
            click: project.zoom.auto.triggers.click,
            focus: project.zoom.auto.triggers.focus,
            caret: project.zoom.auto.triggers.caret,
            zoom_mark: project.zoom.auto.triggers.zoom_mark,
        },
        scale: project.zoom.auto.scale as f32,
        hold_ms: project.zoom.auto.hold_ms,
        min_gap_ms: project.zoom.auto.min_gap_ms,
        ease_in: ZoomEaseSpec {
            duration_ms: project.zoom.auto.ease_in.duration_ms,
            curve: to_motion_curve(project.zoom.auto.ease_in.curve),
        },
        ease_out: ZoomEaseSpec {
            duration_ms: project.zoom.auto.ease_out.duration_ms,
            curve: to_motion_curve(project.zoom.auto.ease_out.curve),
        },
        allow_upscaling: project.zoom.auto.allow_upscaling,
        source_width: src_w,
        source_height: src_h,
        export_width: project.export.resolution.width,
        export_height: project.export.resolution.height,
        default_dead_zone_px: 48.0,
    };

    let generated: Vec<ZoomSegment> = generate_auto_zoom_segments(&triggers, duration_us, cfg)
        .into_iter()
        .map(convert_motion_segment)
        .collect();
    let count = generated.len();
    project.zoom.replace_untouched_auto_segments(generated);
    project
        .write_to_file(project_path)
        .map_err(|e| format!("failed to write project file: {e}"))?;
    Ok(count)
}

pub fn export_captions(
    project_path: &Path,
    format: &str,
    out_path: &Path,
) -> Result<usize, String> {
    let project = ProjectFile::read_from_file(project_path)
        .map_err(|e| format!("failed to read project file: {e}"))?;
    let content = match format.trim().to_ascii_lowercase().as_str() {
        "vtt" | "webvtt" => format_captions_vtt(&project.captions.segments),
        "srt" => format_captions_srt(&project.captions.segments),
        other => {
            return Err(format!(
                "unsupported caption format '{other}' (expected srt or vtt)"
            ))
        }
    };
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create output directory: {e}"))?;
        }
    }
    std::fs::write(out_path, content).map_err(|e| format!("failed to write captions: {e}"))?;
    Ok(project.captions.segments.len())
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeadlessRenderOptions {
    pub project_path: PathBuf,
    pub output_path: PathBuf,
    pub recording_dir: Option<PathBuf>,
    pub preset: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<u32>,
    pub cq: Option<u32>,
    pub gif_max_width: Option<u32>,
    pub upscale_mode: Option<UpscaleMode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeadlessRenderReport {
    pub output_path: String,
    pub preset: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub total_frames: u64,
    pub frames_encoded: u64,
    pub bytes_written: u64,
    pub has_audio: bool,
    pub elapsed_ms: u64,
}

pub fn render_project_headless(
    opts: &HeadlessRenderOptions,
    on_progress: impl FnMut(ExportProgress),
) -> Result<HeadlessRenderReport, String> {
    let project = ProjectFile::read_from_file(&opts.project_path)
        .map_err(|e| format!("failed to read project file: {e}"))?;
    let rec_dir =
        resolve_recording_dir(&opts.project_path, &project, opts.recording_dir.as_deref());
    let mut req = ExportRequest::new(rec_dir, project, opts.output_path.clone());
    if let Some(ref p) = opts.preset {
        req.preset = ExportPresetId::from_str_id(p);
    }
    req.output_width = opts.width;
    req.output_height = opts.height;
    req.fps = opts.fps;
    req.cq = opts.cq;
    req.gif_max_width = opts.gif_max_width;
    if let Some(mode) = opts.upscale_mode {
        req.upscale_mode = mode;
    }

    let stats = export_project(&req, on_progress).map_err(|e| e.to_string())?;
    Ok(HeadlessRenderReport {
        output_path: stats.output_path.to_string_lossy().into_owned(),
        preset: stats.preset.as_str().to_string(),
        width: stats.width,
        height: stats.height,
        fps: stats.fps,
        total_frames: stats.total_frames,
        frames_encoded: stats.frames_encoded,
        bytes_written: stats.bytes_written,
        has_audio: stats.has_audio,
        elapsed_ms: stats.elapsed_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use telemetry_format::{
        ButtonAction, CaptionSegment, Marker, MouseButton, RecordingSegment, SizePxManifest,
        TelemetryPayload, TelemetryWriter, VideoTrackMetadata,
    };

    fn setup_fixture(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("acuta_cli_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let rec = root.join("rec_demo");
        let projects = root.join("projects");
        std::fs::create_dir_all(&rec).unwrap();
        std::fs::create_dir_all(&projects).unwrap();

        let mut manifest = RecordingManifest::new(10_000_000, 100);
        manifest.segments.push(RecordingSegment {
            start_us: 0,
            end_us: 10_000_000,
        });
        manifest.video = Some(VideoTrackMetadata {
            file: "screen.mp4".to_string(),
            codec: "h264".to_string(),
            chroma: "4:2:0".to_string(),
            width: 2560,
            height: 1440,
            fps_cap: Some(60.0),
            vfr: false,
            color_space: "bt709_limited".to_string(),
            dropped_frames: 0,
            encoder_telemetry: None,
        });
        manifest.write_to_file(&rec.join("recording.json")).unwrap();
        std::fs::write(rec.join("screen.mp4"), b"dummy").unwrap();

        let file = File::create(rec.join("telemetry.bin")).unwrap();
        let mut writer = TelemetryWriter::create(file, 10_000_000, 100).unwrap();
        writer
            .write_record(
                1_000_000,
                &TelemetryPayload::Button {
                    x: 640,
                    y: 400,
                    button: MouseButton::Left,
                    action: ButtonAction::Down,
                },
            )
            .unwrap();
        writer
            .write_record(
                1_080_000,
                &TelemetryPayload::Button {
                    x: 640,
                    y: 400,
                    button: MouseButton::Left,
                    action: ButtonAction::Up,
                },
            )
            .unwrap();
        writer
            .write_record(
                5_000_000,
                &TelemetryPayload::Marker(Marker {
                    kind: MarkerKind::ZoomMark,
                    metadata: Default::default(),
                }),
            )
            .unwrap();
        writer.flush().unwrap();

        let proj_path = projects.join("rec_demo.project.json");
        (root, rec, proj_path)
    }

    #[test]
    fn ops_init_frame_zoom_auto_zoom_inspect_and_captions() {
        let (root, rec, proj_path) = setup_fixture("ops");
        let init = init_project_for_recording(&rec, &proj_path).expect("init project");
        assert_eq!(init.source_width, 2560);
        assert_eq!(init.telemetry_clicks, 1);
        assert_eq!(init.telemetry_zoom_marks, 1);

        let recs = list_recordings(&root);
        assert_eq!(recs.len(), 1);
        let projs = list_projects(&root);
        assert_eq!(projs.len(), 1);

        let framed = update_framing(
            &proj_path,
            &FramingPatch {
                aspect_ratio: Some("9:16".to_string()),
                padding_px: Some(64),
                corner_radius_px: Some(16),
                device_frame: Some("browser".to_string()),
                background_color: Some("#111214".to_string()),
                crop_left: Some(0.05),
                crop_top: Some(0.0),
                crop_right: Some(0.05),
                crop_bottom: Some(0.0),
            },
        )
        .expect("update framing");
        assert_eq!(framed.edit_count, 1);

        let seg = add_zoom_mark_segment(&proj_path, 3_000, 1_500, 1.4).expect("add zoom mark");
        assert_eq!(seg.start_us, 3_000_000);
        assert_eq!(seg.end_us, 4_500_000);

        let generated = regenerate_auto_zoom(
            &proj_path,
            AutoZoomTuneOptions {
                scale: Some(1.33),
                hold_ms: Some(1_000),
                min_gap_ms: Some(500),
                allow_upscaling: Some(false),
            },
        )
        .expect("auto-zoom");
        assert!(generated >= 2);

        let mut p = ProjectFile::read_from_file(&proj_path).expect("read proj");
        p.export.resolution = SizePxManifest {
            width: 1920,
            height: 1080,
        };
        p.captions.segments.push(CaptionSegment {
            id: "cap-1".to_string(),
            start_us: 0,
            end_us: 2_000_000,
            text: "Headless export ready".to_string(),
            words: Vec::new(),
        });
        p.write_to_file(&proj_path).expect("write proj");

        let srt_out = root.join("out.srt");
        let count = export_captions(&proj_path, "srt", &srt_out).expect("export captions");
        assert_eq!(count, 1);
        let srt_body = std::fs::read_to_string(&srt_out).expect("read srt");
        assert!(srt_body.contains("Headless export ready"));

        let _ = std::fs::remove_dir_all(&root);
    }
}
