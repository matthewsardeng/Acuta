use crate::debug_viewer::{infer_frame_rate_hint, register_recording_video, MediaRegistry};
use crate::validate_reveal_folder_path;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::BufReader;
use std::path::{Component, Path, PathBuf};
use telemetry_format::{
    derive_pointer_gestures, read_recovering, EditRange, PointerGestureKind, ProjectFile,
    RecordingManifest, TelemetryPayload, TimedButton, SCHEMA_VERSION,
};

const PROJECT_FILE_SUFFIX: &str = ".project.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub project_path: String,
    pub recording_path: String,
    pub name: String,
    pub edit_count: usize,
    pub zoom_segment_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditorProjectWorkspace {
    pub project_path: String,
    pub recording_folder: String,
    pub media_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webcam_url: Option<String>,
    pub frame_rate_hint: f64,
    pub duration_us: u64,
    #[serde(default)]
    pub click_timestamps_us: Vec<u64>,
    pub manifest: RecordingManifest,
    pub project: ProjectFile,
    pub created_new: bool,
}

pub fn projects_root(recordings_root: &Path) -> PathBuf {
    recordings_root.join("projects")
}

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('.');
    if trimmed.is_empty() {
        "recording".to_string()
    } else {
        trimmed.to_string()
    }
}

fn short_path_hash(path: &Path) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:08x}", (hash >> 32) ^ (hash & 0xffff_ffff))
}

pub fn project_path_for_recording(
    recording_dir: &Path,
    recordings_root: &Path,
) -> Result<PathBuf, String> {
    let valid_dir = validate_reveal_folder_path(recording_dir, recordings_root)?;
    let raw_name = valid_dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "recording".to_string());
    let slug = sanitize_slug(&raw_name);

    let inside_root = recordings_root
        .canonicalize()
        .map(|root| valid_dir.parent() == Some(root.as_path()))
        .unwrap_or(false);

    let filename = if inside_root {
        format!("{slug}{PROJECT_FILE_SUFFIX}")
    } else {
        format!(
            "{slug}_{}{PROJECT_FILE_SUFFIX}",
            short_path_hash(&valid_dir)
        )
    };

    Ok(projects_root(recordings_root).join(filename))
}

pub fn default_edits_from_manifest(
    manifest: &RecordingManifest,
    duration_us: u64,
) -> Vec<EditRange> {
    let from_segments: Vec<EditRange> = manifest
        .segments
        .iter()
        .filter(|s| s.end_us > s.start_us)
        .map(|s| EditRange {
            src_in_us: s.start_us,
            src_out_us: s.end_us,
        })
        .collect();

    if !from_segments.is_empty() {
        return from_segments;
    }
    if duration_us > 0 {
        return vec![EditRange {
            src_in_us: 0,
            src_out_us: duration_us,
        }];
    }
    Vec::new()
}

fn read_telemetry_summary(recording_dir: &Path) -> (u64, Vec<u64>) {
    let telemetry_path = recording_dir.join("telemetry.bin");
    let Ok(file) = File::open(&telemetry_path) else {
        return (0, Vec::new());
    };
    let Ok(recovered) = read_recovering(BufReader::new(file)) else {
        return (0, Vec::new());
    };

    let mut max_t_us = 0u64;
    let mut buttons = Vec::new();
    for rec in &recovered.records {
        max_t_us = max_t_us.max(rec.t_us);
        if let TelemetryPayload::Button {
            x,
            y,
            button,
            action,
        } = rec.payload
        {
            buttons.push(TimedButton {
                t_us: rec.t_us,
                x,
                y,
                button,
                action,
            });
        }
    }

    let mut clicks: Vec<u64> = derive_pointer_gestures(&buttons)
        .into_iter()
        .filter(|g| g.kind == PointerGestureKind::Click)
        .map(|g| g.down_t_us)
        .collect();
    clicks.sort_unstable();
    clicks.dedup();

    (max_t_us, clicks)
}

fn infer_recording_duration_us(manifest: &RecordingManifest, telemetry_max_us: u64) -> u64 {
    let seg_max = manifest
        .segments
        .iter()
        .map(|s| s.end_us)
        .max()
        .unwrap_or(0);
    if seg_max > 0 {
        return seg_max;
    }
    telemetry_max_us
}

pub fn open_or_create_project(
    recording_dir: &Path,
    recordings_root: &Path,
    registry: &MediaRegistry,
) -> Result<EditorProjectWorkspace, String> {
    let valid_dir = validate_reveal_folder_path(recording_dir, recordings_root)?;
    let manifest_path = valid_dir.join("recording.json");
    let manifest = RecordingManifest::read_from_file(&manifest_path)
        .map_err(|e| format!("failed to read recording.json: {e}"))?;

    let (telemetry_max_us, click_timestamps_us) = read_telemetry_summary(&valid_dir);
    let duration_us = infer_recording_duration_us(&manifest, telemetry_max_us);
    let media_url = register_recording_video(&valid_dir, &manifest, registry)?;
    let frame_rate_hint = infer_frame_rate_hint(&manifest);

    let display_dir = crate::export_manager::format_path_for_explorer(&valid_dir);
    let project_path = project_path_for_recording(&valid_dir, recordings_root)?;
    let (project, created_new) = if project_path.is_file() {
        let loaded = ProjectFile::read_from_file(&project_path)
            .map_err(|e| format!("failed to read project.json: {e}"))?;
        (loaded, false)
    } else {
        let mut fresh = ProjectFile::new(display_dir.clone());
        fresh.edits = default_edits_from_manifest(&manifest, duration_us);
        save_project_file(&project_path, &fresh, recordings_root)?;
        (fresh, true)
    };

    let webcam_url = project
        .webcam
        .video_path
        .as_deref()
        .map(Path::new)
        .filter(|p| p.is_file())
        .and_then(|p| p.canonicalize().ok())
        .or_else(|| {
            manifest.webcam.as_ref().and_then(|wc| {
                let candidate = valid_dir.join(&wc.file);
                candidate
                    .canonicalize()
                    .ok()
                    .filter(|c| c.starts_with(&valid_dir) && c.is_file())
            })
        })
        .map(|canon| {
            let tok = registry.register_video(canon);
            crate::debug_viewer::media_url_for_token(&tok)
        });

    Ok(EditorProjectWorkspace {
        project_path: project_path.to_string_lossy().into_owned(),
        recording_folder: display_dir,
        media_url,
        webcam_url,
        frame_rate_hint,
        duration_us,
        click_timestamps_us,
        manifest,
        project,
        created_new,
    })
}

pub fn save_project_file(
    project_path: &Path,
    project: &ProjectFile,
    recordings_root: &Path,
) -> Result<(), String> {
    if project_path.as_os_str().is_empty() {
        return Err("project path cannot be empty".to_string());
    }
    if project_path
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("refusing to save project with parent directory traversal".to_string());
    }

    let file_name = project_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "invalid project filename".to_string())?;
    if !file_name.ends_with(PROJECT_FILE_SUFFIX) {
        return Err(format!(
            "project filename must end with '{PROJECT_FILE_SUFFIX}'"
        ));
    }

    if project.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "unsupported project schema_version {} (expected {SCHEMA_VERSION})",
            project.schema_version
        ));
    }
    if project.recording_path.trim().is_empty() {
        return Err("project.recording_path cannot be empty".to_string());
    }

    let root = projects_root(recordings_root);
    std::fs::create_dir_all(&root).map_err(|e| format!("create projects dir failed: {e}"))?;
    let canonical_root = root
        .canonicalize()
        .map_err(|e| format!("canonicalize projects dir failed: {e}"))?;

    let parent = project_path
        .parent()
        .ok_or_else(|| "project path missing parent directory".to_string())?;
    if !parent.is_dir() {
        return Err("refusing to save project outside projects directory".to_string());
    }
    let canonical_parent = parent
        .canonicalize()
        .map_err(|e| format!("invalid project parent directory: {e}"))?;
    if canonical_parent != canonical_root {
        return Err("refusing to save project outside projects directory".to_string());
    }

    if let Ok(canonical_rec) = Path::new(&project.recording_path).canonicalize() {
        if canonical_parent.starts_with(&canonical_rec) {
            return Err("refusing to write project inside immutable recording folder".to_string());
        }
    }

    let target = canonical_root.join(file_name);
    project
        .write_to_file(&target)
        .map_err(|e| format!("failed to write project file: {e}"))
}

pub fn list_projects(recordings_root: &Path, limit: usize) -> Vec<ProjectSummary> {
    let root = projects_root(recordings_root);
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(PROJECT_FILE_SUFFIX) {
            continue;
        }
        let Ok(project) = ProjectFile::read_from_file(&path) else {
            continue;
        };
        let display_name = name
            .strip_suffix(PROJECT_FILE_SUFFIX)
            .unwrap_or(&name)
            .to_string();
        out.push(ProjectSummary {
            project_path: path.to_string_lossy().into_owned(),
            recording_path: project.recording_path,
            name: display_name,
            edit_count: project.edits.len(),
            zoom_segment_count: project.zoom.segments.len(),
        });
    }

    out.sort_by(|a, b| b.name.cmp(&a.name));
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use telemetry_format::{
        CursorRenderer, FrameBackground, RecordingSegment, VideoTrackMetadata, ZoomEase,
        ZoomSegment, ZoomSegmentOrigin, ZoomTarget,
    };

    fn create_sample_recording(root: &Path, folder_name: &str) -> PathBuf {
        let rec = root.join(folder_name);
        std::fs::create_dir_all(&rec).unwrap();

        let mut manifest = RecordingManifest::new(10_000_000, 500);
        manifest.segments.push(RecordingSegment {
            start_us: 0,
            end_us: 12_000_000,
        });
        manifest.video = Some(VideoTrackMetadata {
            file: "screen.mp4".to_string(),
            codec: "hevc".to_string(),
            chroma: "4:2:0".to_string(),
            width: 2560,
            height: 1440,
            fps_cap: Some(60.0),
            vfr: true,
            color_space: "bt709_limited".to_string(),
            dropped_frames: 0,
            encoder_telemetry: None,
        });
        manifest.write_to_file(&rec.join("recording.json")).unwrap();
        std::fs::write(rec.join("screen.mp4"), b"0000ftypisom0000").unwrap();
        rec
    }

    fn snapshot_dir_contents(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut entries: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let bytes = std::fs::read(e.path()).unwrap_or_default();
                (name, bytes)
            })
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        entries
    }

    #[test]
    fn open_or_create_project_persists_outside_recording_folder_and_never_mutates_recording_dir() {
        let root = std::env::temp_dir().join(format!("recorder_m31_immut_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let rec = create_sample_recording(&root, "rec_2026-12-05_090000");
        let before = snapshot_dir_contents(&rec);

        let registry = MediaRegistry::default();
        let ws = open_or_create_project(&rec, &root, &registry).expect("create project");
        assert!(ws.created_new);
        assert_eq!(ws.duration_us, 12_000_000);
        assert_eq!(
            ws.project.edits,
            vec![EditRange {
                src_in_us: 0,
                src_out_us: 12_000_000
            }]
        );
        assert!(ws.media_url.is_some());

        let project_path = PathBuf::from(&ws.project_path);
        assert!(project_path.is_file());
        assert!(!project_path.starts_with(&rec));
        assert_eq!(snapshot_dir_contents(&rec), before);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn project_edits_round_trip_across_restart_without_losing_fields() {
        let root =
            std::env::temp_dir().join(format!("recorder_m31_roundtrip_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let rec = create_sample_recording(&root, "rec_2026-12-05_091500");

        let registry = MediaRegistry::default();
        let mut ws = open_or_create_project(&rec, &root, &registry).expect("create project");
        assert!(ws.created_new);

        ws.project.edits = vec![
            EditRange {
                src_in_us: 1_000_000,
                src_out_us: 5_000_000,
            },
            EditRange {
                src_in_us: 7_000_000,
                src_out_us: 11_000_000,
            },
        ];
        ws.project.cursor.renderer = CursorRenderer::Bitmap;
        ws.project.cursor.size = 1.4;
        ws.project.frame.padding_px = 64;
        ws.project.frame.corner_radius_px = 16;
        ws.project.frame.background = FrameBackground::Solid {
            color: "#18181b".to_string(),
        };
        ws.project.audio.tracks.mic.denoise_rnnoise = true;
        ws.project.audio.tracks.system.volume = 0.75;
        ws.project.zoom.segments.push(ZoomSegment {
            id: "seg-1".to_string(),
            origin: ZoomSegmentOrigin::Manual,
            edited: true,
            start_us: 2_000_000,
            end_us: 4_000_000,
            scale: 1.33,
            target: ZoomTarget::FollowCursor { dead_zone: 36.0 },
            ease_in: ZoomEase::default(),
            ease_out: ZoomEase::default(),
        });

        save_project_file(Path::new(&ws.project_path), &ws.project, &root)
            .expect("save edited project");

        let fresh_registry = MediaRegistry::default();
        let reopened =
            open_or_create_project(&rec, &root, &fresh_registry).expect("reopen project");
        assert!(!reopened.created_new);
        assert_eq!(reopened.project, ws.project);

        let listed = list_projects(&root, 10);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].edit_count, 2);
        assert_eq!(listed[0].zoom_segment_count, 1);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn save_project_file_blocks_path_traversal_and_writes_inside_recording_folder() {
        let root = std::env::temp_dir().join(format!("recorder_m31_sec_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let rec = create_sample_recording(&root, "rec_2026-12-05_093000");

        let project = ProjectFile::new(rec.to_string_lossy().into_owned());

        let traversal = projects_root(&root).join("..").join("escape.project.json");
        assert!(save_project_file(&traversal, &project, &root).is_err());

        let inside_rec = rec.join("rec.project.json");
        assert!(save_project_file(&inside_rec, &project, &root).is_err());

        let wrong_ext = projects_root(&root).join("rec.json");
        assert!(save_project_file(&wrong_ext, &project, &root).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn open_or_create_project_extracts_click_timestamps_for_timeline_snapping() {
        use telemetry_format::{ButtonAction, MouseButton, TelemetryWriter};

        let root = std::env::temp_dir().join(format!("recorder_m33_clicks_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let rec = create_sample_recording(&root, "rec_2026-12-05_100000");

        let telemetry_path = rec.join("telemetry.bin");
        let file = File::create(&telemetry_path).unwrap();
        let mut writer = TelemetryWriter::create(file, 10_000_000, 500).unwrap();

        writer
            .write_record(
                1_500_000,
                &TelemetryPayload::Button {
                    x: 400,
                    y: 300,
                    button: MouseButton::Left,
                    action: ButtonAction::Down,
                },
            )
            .unwrap();
        writer
            .write_record(
                1_580_000,
                &TelemetryPayload::Button {
                    x: 401,
                    y: 300,
                    button: MouseButton::Left,
                    action: ButtonAction::Up,
                },
            )
            .unwrap();

        writer
            .write_record(
                4_000_000,
                &TelemetryPayload::Button {
                    x: 400,
                    y: 300,
                    button: MouseButton::Left,
                    action: ButtonAction::Down,
                },
            )
            .unwrap();
        writer
            .write_record(
                4_300_000,
                &TelemetryPayload::Button {
                    x: 600,
                    y: 300,
                    button: MouseButton::Left,
                    action: ButtonAction::Up,
                },
            )
            .unwrap();

        writer
            .write_record(
                7_250_000,
                &TelemetryPayload::Button {
                    x: 800,
                    y: 500,
                    button: MouseButton::Left,
                    action: ButtonAction::Down,
                },
            )
            .unwrap();
        writer
            .write_record(
                7_310_000,
                &TelemetryPayload::Button {
                    x: 800,
                    y: 501,
                    button: MouseButton::Left,
                    action: ButtonAction::Up,
                },
            )
            .unwrap();
        writer.flush().unwrap();

        let registry = MediaRegistry::default();
        let ws = open_or_create_project(&rec, &root, &registry).expect("open with clicks");
        assert_eq!(ws.click_timestamps_us, vec![1_500_000, 7_250_000]);

        let listed = crate::debug_viewer::list_recent_recordings(&root, 10);
        assert_eq!(listed.len(), 1);
        assert_eq!(ws.recording_folder, listed[0].folder);

        let _ = std::fs::remove_dir_all(&root);
    }
}
