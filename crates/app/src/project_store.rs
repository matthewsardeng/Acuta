use crate::debug_viewer::{
    image_url_for_token, infer_frame_rate_hint, register_recording_video, MediaRegistry,
};
use crate::proxy::resolve_ffmpeg_exe;
use crate::validate_reveal_folder_path;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::File;
use std::io::BufReader;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use telemetry_format::{
    derive_pointer_gestures, read_recovering, AudioTrackKind, AudioTrackMetadata,
    CaptureTargetKind, CaptureTargetManifest, EditRange, PointerGestureKind, ProjectFile,
    RecordingManifest, RecordingSegment, SizePxManifest, TelemetryPayload, TimedButton,
    VideoTrackMetadata, SCHEMA_VERSION,
};

const PROJECT_FILE_SUFFIX: &str = ".project.json";
const IMPORT_FOLDER_PREFIX: &str = "imp_";
const RESERVED_RECORDING_DIRS: &[&str] = &["projects", "proxies", "thumbnails", "exports"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub project_path: String,
    pub recording_path: String,
    pub name: String,
    pub edit_count: usize,
    pub zoom_segment_count: usize,
    #[serde(default)]
    pub modified_ms: u64,
    #[serde(default)]
    pub duration_us: u64,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub recording_missing: bool,
    #[serde(default)]
    pub imported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProbedVideoInfo {
    pub width: u32,
    pub height: u32,
    pub duration_us: u64,
    pub fps: f64,
    pub codec: String,
    pub has_audio: bool,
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

pub fn thumbnails_root(recordings_root: &Path) -> PathBuf {
    recordings_root.join("thumbnails")
}

fn file_modified_ms(path: &Path) -> u64 {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

fn is_imported_recording(recording_dir: &Path) -> bool {
    recording_dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|s| s.starts_with(IMPORT_FOLDER_PREFIX))
}

fn validate_project_file_path(
    project_path: &Path,
    recordings_root: &Path,
) -> Result<PathBuf, String> {
    if project_path.as_os_str().is_empty() {
        return Err("project path cannot be empty".to_string());
    }
    if project_path
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("refusing to access project with parent directory traversal".to_string());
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

    let root = projects_root(recordings_root);
    std::fs::create_dir_all(&root).map_err(|e| format!("create projects dir failed: {e}"))?;
    let canonical_root = root
        .canonicalize()
        .map_err(|e| format!("canonicalize projects dir failed: {e}"))?;

    let parent = project_path
        .parent()
        .ok_or_else(|| "project path missing parent directory".to_string())?;
    if !parent.is_dir() {
        return Err("refusing to access project outside projects directory".to_string());
    }
    let canonical_parent = parent
        .canonicalize()
        .map_err(|e| format!("invalid project parent directory: {e}"))?;
    if canonical_parent != canonical_root {
        return Err("refusing to access project outside projects directory".to_string());
    }

    Ok(canonical_root.join(file_name))
}

fn ensure_recording_thumbnail(
    recording_dir: &Path,
    video_path: &Path,
    recordings_root: &Path,
) -> Option<PathBuf> {
    if !video_path.is_file() {
        return None;
    }
    let thumb_dir = thumbnails_root(recordings_root);
    if std::fs::create_dir_all(&thumb_dir).is_err() {
        return None;
    }
    let dst = thumb_dir.join(format!("{}.jpg", short_path_hash(recording_dir)));
    if dst.is_file() && std::fs::metadata(&dst).is_ok_and(|m| m.len() > 0) {
        return Some(dst);
    }

    let tmp = thumb_dir.join(format!("{}.tmp.jpg", short_path_hash(recording_dir)));
    let ffmpeg = resolve_ffmpeg_exe();
    for seek in ["0.5", "0"] {
        let _ = std::fs::remove_file(&tmp);
        let status = Command::new(&ffmpeg)
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-ss",
                seek,
                "-i",
            ])
            .arg(video_path)
            .args([
                "-frames:v",
                "1",
                "-vf",
                "scale=480:-2:out_range=full,format=yuvj420p",
                "-q:v",
                "4",
            ])
            .arg(&tmp)
            .status();
        if status.is_ok_and(|s| s.success())
            && tmp.is_file()
            && std::fs::metadata(&tmp).is_ok_and(|m| m.len() > 0)
        {
            if std::fs::rename(&tmp, &dst).is_ok() {
                return Some(dst);
            }
            let _ = std::fs::remove_file(&tmp);
            return None;
        }
    }
    let _ = std::fs::remove_file(&tmp);
    None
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

fn build_workspace_from_project(
    valid_dir: &Path,
    project_path: &Path,
    project: ProjectFile,
    created_new: bool,
    registry: &MediaRegistry,
) -> Result<EditorProjectWorkspace, String> {
    let manifest_path = valid_dir.join("recording.json");
    let manifest = RecordingManifest::read_from_file(&manifest_path)
        .map_err(|e| format!("failed to read recording.json: {e}"))?;

    let (telemetry_max_us, click_timestamps_us) = read_telemetry_summary(valid_dir);
    let duration_us = infer_recording_duration_us(&manifest, telemetry_max_us);
    let media_url = register_recording_video(valid_dir, &manifest, registry)?;
    let frame_rate_hint = infer_frame_rate_hint(&manifest);
    let display_dir = crate::export_manager::format_path_for_explorer(valid_dir);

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
                    .filter(|c| c.starts_with(valid_dir) && c.is_file())
            })
        })
        .map(|canon| {
            let tok = registry.register_video(canon);
            crate::debug_viewer::media_url_for_token(&tok)
        });

    let resolved_project_path = project_path
        .canonicalize()
        .unwrap_or_else(|_| project_path.to_path_buf());
    Ok(EditorProjectWorkspace {
        project_path: crate::export_manager::format_path_for_explorer(&resolved_project_path),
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

pub fn open_or_create_project(
    recording_dir: &Path,
    recordings_root: &Path,
    registry: &MediaRegistry,
) -> Result<EditorProjectWorkspace, String> {
    let valid_dir = validate_reveal_folder_path(recording_dir, recordings_root)?;
    let manifest_path = valid_dir.join("recording.json");
    let manifest = RecordingManifest::read_from_file(&manifest_path)
        .map_err(|e| format!("failed to read recording.json: {e}"))?;

    let (telemetry_max_us, _) = read_telemetry_summary(&valid_dir);
    let duration_us = infer_recording_duration_us(&manifest, telemetry_max_us);
    let display_dir = crate::export_manager::format_path_for_explorer(&valid_dir);
    let project_path = project_path_for_recording(&valid_dir, recordings_root)?;
    let (project, created_new) = if project_path.is_file() {
        let loaded = ProjectFile::read_from_file(&project_path)
            .map_err(|e| format!("failed to read project.json: {e}"))?;
        (loaded, false)
    } else {
        let mut fresh = ProjectFile::new(display_dir);
        fresh.edits = default_edits_from_manifest(&manifest, duration_us);
        save_project_file(&project_path, &fresh, recordings_root)?;
        (fresh, true)
    };

    build_workspace_from_project(&valid_dir, &project_path, project, created_new, registry)
}

pub fn open_project_by_path(
    project_path: &Path,
    recordings_root: &Path,
    registry: &MediaRegistry,
) -> Result<EditorProjectWorkspace, String> {
    let target = validate_project_file_path(project_path, recordings_root)?;
    if !target.is_file() {
        return Err("project file does not exist".to_string());
    }
    let project = ProjectFile::read_from_file(&target)
        .map_err(|e| format!("failed to read project file: {e}"))?;
    let valid_dir =
        validate_reveal_folder_path(Path::new(&project.recording_path), recordings_root)?;
    build_workspace_from_project(&valid_dir, &target, project, false, registry)
}

pub fn save_project_file(
    project_path: &Path,
    project: &ProjectFile,
    recordings_root: &Path,
) -> Result<(), String> {
    if project.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "unsupported project schema_version {} (expected {SCHEMA_VERSION})",
            project.schema_version
        ));
    }
    if project.recording_path.trim().is_empty() {
        return Err("project.recording_path cannot be empty".to_string());
    }

    let target = validate_project_file_path(project_path, recordings_root)?;
    let canonical_parent = target
        .parent()
        .ok_or_else(|| "project path missing parent directory".to_string())?;
    if let Ok(canonical_rec) = Path::new(&project.recording_path).canonicalize() {
        if canonical_parent.starts_with(&canonical_rec) {
            return Err("refusing to write project inside immutable recording folder".to_string());
        }
    }

    project
        .write_to_file(&target)
        .map_err(|e| format!("failed to write project file: {e}"))
}

fn summarize_project_file(
    project_path: &Path,
    project: &ProjectFile,
    recordings_root: &Path,
    registry: Option<&MediaRegistry>,
) -> ProjectSummary {
    let file_name = project_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("project");
    let display_name = file_name
        .strip_suffix(PROJECT_FILE_SUFFIX)
        .unwrap_or(file_name)
        .to_string();
    let rec_dir = Path::new(&project.recording_path);
    let manifest_opt = rec_dir
        .join("recording.json")
        .is_file()
        .then(|| RecordingManifest::read_from_file(&rec_dir.join("recording.json")).ok())
        .flatten();
    let (duration_us, width, height, video_path_opt) = if let Some(ref manifest) = manifest_opt {
        let seg_dur = manifest
            .segments
            .iter()
            .map(|s| s.end_us)
            .max()
            .unwrap_or(0);
        let (w, h, vp) = if let Some(ref v) = manifest.video {
            (v.width, v.height, Some(rec_dir.join(&v.file)))
        } else if let Some(ref t) = manifest.target {
            (t.output_size_px.width, t.output_size_px.height, None)
        } else {
            (0, 0, None)
        };
        (seg_dur, w, h, vp)
    } else {
        (0, 0, 0, None)
    };
    let recording_missing = match (&manifest_opt, &video_path_opt) {
        (Some(_), Some(vp)) => !vp.is_file(),
        (Some(_), None) => false,
        (None, _) => true,
    };
    let thumbnail_url = match (registry, video_path_opt.as_deref()) {
        (Some(reg), Some(vp)) if !recording_missing => {
            ensure_recording_thumbnail(rec_dir, vp, recordings_root).and_then(|thumb| {
                thumb.canonicalize().ok().map(|canon| {
                    let tok = reg.register_image(canon);
                    image_url_for_token(&tok)
                })
            })
        }
        _ => None,
    };

    let resolved_project_path = project_path
        .canonicalize()
        .unwrap_or_else(|_| project_path.to_path_buf());
    ProjectSummary {
        project_path: crate::export_manager::format_path_for_explorer(&resolved_project_path),
        recording_path: project.recording_path.clone(),
        name: display_name,
        edit_count: project.edits.len(),
        zoom_segment_count: project.zoom.segments.len(),
        modified_ms: file_modified_ms(project_path),
        duration_us,
        width,
        height,
        recording_missing,
        imported: is_imported_recording(rec_dir),
        thumbnail_url,
    }
}

pub fn list_projects(recordings_root: &Path, limit: usize) -> Vec<ProjectSummary> {
    list_library_inner(recordings_root, None, limit)
}

pub fn list_library_projects(
    recordings_root: &Path,
    registry: &MediaRegistry,
    limit: usize,
) -> Vec<ProjectSummary> {
    list_library_inner(recordings_root, Some(registry), limit)
}

fn list_library_inner(
    recordings_root: &Path,
    registry: Option<&MediaRegistry>,
    limit: usize,
) -> Vec<ProjectSummary> {
    let root = projects_root(recordings_root);
    let mut out = Vec::new();
    let mut referenced_dirs = HashSet::new();

    if let Ok(entries) = std::fs::read_dir(&root) {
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
            if let Ok(canon) = Path::new(&project.recording_path).canonicalize() {
                referenced_dirs.insert(canon);
            }
            out.push(summarize_project_file(
                &path,
                &project,
                recordings_root,
                registry,
            ));
        }
    }

    if let Ok(entries) = std::fs::read_dir(recordings_root) {
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let dir_name = entry.file_name().to_string_lossy().into_owned();
            if RESERVED_RECORDING_DIRS.contains(&dir_name.as_str()) {
                continue;
            }
            let manifest_path = dir.join("recording.json");
            if !manifest_path.is_file() {
                continue;
            }
            if let Ok(canon) = dir.canonicalize() {
                if referenced_dirs.contains(&canon) {
                    continue;
                }
            }
            let Ok(manifest) = RecordingManifest::read_from_file(&manifest_path) else {
                continue;
            };
            let video_path_opt = manifest.video.as_ref().map(|v| dir.join(&v.file));
            let recording_missing = video_path_opt.as_deref().is_some_and(|vp| !vp.is_file());
            let (width, height) = if let Some(ref v) = manifest.video {
                (v.width, v.height)
            } else if let Some(ref t) = manifest.target {
                (t.output_size_px.width, t.output_size_px.height)
            } else {
                (0, 0)
            };
            let duration_us = manifest
                .segments
                .iter()
                .map(|s| s.end_us)
                .max()
                .unwrap_or(0);
            let thumbnail_url = match (registry, video_path_opt.as_deref()) {
                (Some(reg), Some(vp)) if !recording_missing => {
                    ensure_recording_thumbnail(&dir, vp, recordings_root).and_then(|thumb| {
                        thumb.canonicalize().ok().map(|canon| {
                            let tok = reg.register_image(canon);
                            image_url_for_token(&tok)
                        })
                    })
                }
                _ => None,
            };
            out.push(ProjectSummary {
                project_path: String::new(),
                recording_path: crate::export_manager::format_path_for_explorer(&dir),
                name: dir_name,
                edit_count: manifest.segments.len().max(usize::from(duration_us > 0)),
                zoom_segment_count: 0,
                modified_ms: file_modified_ms(&manifest_path),
                duration_us,
                width,
                height,
                recording_missing,
                imported: is_imported_recording(&dir),
                thumbnail_url,
            });
        }
    }

    out.sort_by(|a, b| {
        b.modified_ms
            .cmp(&a.modified_ms)
            .then_with(|| b.name.cmp(&a.name))
    });
    out.truncate(limit);
    out
}

pub fn duplicate_project(
    project_path: &Path,
    new_name: Option<&str>,
    recordings_root: &Path,
) -> Result<ProjectSummary, String> {
    let src = validate_project_file_path(project_path, recordings_root)?;
    if !src.is_file() {
        return Err("source project file does not exist".to_string());
    }
    let project = ProjectFile::read_from_file(&src)
        .map_err(|e| format!("failed to read source project: {e}"))?;
    let root = projects_root(recordings_root);

    let base_stem = if let Some(custom) = new_name.map(str::trim).filter(|s| !s.is_empty()) {
        sanitize_slug(custom)
    } else {
        let src_stem = src
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(PROJECT_FILE_SUFFIX))
            .unwrap_or("project");
        format!("{src_stem}_copy")
    };

    let mut dst = root.join(format!("{base_stem}{PROJECT_FILE_SUFFIX}"));
    let mut counter = 2usize;
    while dst.exists() {
        dst = root.join(format!("{base_stem}_{counter}{PROJECT_FILE_SUFFIX}"));
        counter += 1;
    }

    save_project_file(&dst, &project, recordings_root)?;
    Ok(summarize_project_file(
        &dst,
        &project,
        recordings_root,
        None,
    ))
}

pub fn rename_project(
    project_path: &Path,
    new_name: &str,
    recordings_root: &Path,
) -> Result<ProjectSummary, String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err("project name cannot be empty".to_string());
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains("..") {
        return Err("project name cannot contain path separators or '..'".to_string());
    }
    let src = validate_project_file_path(project_path, recordings_root)?;
    if !src.is_file() {
        return Err("source project file does not exist".to_string());
    }
    let slug = sanitize_slug(trimmed);
    let dst = projects_root(recordings_root).join(format!("{slug}{PROJECT_FILE_SUFFIX}"));
    let canonical_src = src
        .canonicalize()
        .map_err(|e| format!("failed to resolve source project: {e}"))?;
    if dst != canonical_src && dst.exists() {
        return Err(format!("a project named '{slug}' already exists"));
    }
    if dst != canonical_src {
        std::fs::rename(&canonical_src, &dst)
            .map_err(|e| format!("failed to rename project: {e}"))?;
    }
    let project = ProjectFile::read_from_file(&dst)
        .map_err(|e| format!("failed to read renamed project: {e}"))?;
    Ok(summarize_project_file(
        &dst,
        &project,
        recordings_root,
        None,
    ))
}

pub fn delete_project(project_path: &Path, recordings_root: &Path) -> Result<(), String> {
    let target = validate_project_file_path(project_path, recordings_root)?;
    if !target.is_file() {
        return Err("project file does not exist".to_string());
    }
    std::fs::remove_file(&target).map_err(|e| format!("failed to delete project file: {e}"))
}

pub fn relink_project_recording(
    project_path: &Path,
    new_recording_folder: &Path,
    recordings_root: &Path,
) -> Result<ProjectSummary, String> {
    let target = validate_project_file_path(project_path, recordings_root)?;
    if !target.is_file() {
        return Err("project file does not exist".to_string());
    }
    let valid_dir = validate_reveal_folder_path(new_recording_folder, recordings_root)?;
    let manifest = RecordingManifest::read_from_file(&valid_dir.join("recording.json"))
        .map_err(|e| format!("target folder has invalid recording.json: {e}"))?;
    if let Some(ref v) = manifest.video {
        let video_path = valid_dir.join(&v.file);
        if !video_path.is_file() {
            return Err(format!(
                "target recording folder is missing video file '{}'",
                v.file
            ));
        }
    }

    let mut project = ProjectFile::read_from_file(&target)
        .map_err(|e| format!("failed to read project file: {e}"))?;
    project.recording_path = crate::export_manager::format_path_for_explorer(&valid_dir);
    save_project_file(&target, &project, recordings_root)?;
    Ok(summarize_project_file(
        &target,
        &project,
        recordings_root,
        None,
    ))
}

fn resolve_ffprobe_exe() -> PathBuf {
    let ffmpeg = resolve_ffmpeg_exe();
    let probe_name = if cfg!(target_os = "windows") {
        "ffprobe.exe"
    } else {
        "ffprobe"
    };
    if let Some(parent) = ffmpeg.parent() {
        if !parent.as_os_str().is_empty() {
            let sibling = parent.join(probe_name);
            if sibling.is_file() {
                return sibling;
            }
        }
    }
    PathBuf::from(probe_name)
}

fn parse_rational_fps(raw: &str) -> Option<f64> {
    let (num_s, den_s) = raw.split_once('/')?;
    let num = num_s.parse::<f64>().ok()?;
    let den = den_s.parse::<f64>().ok()?;
    if den <= 0.0 || num <= 0.0 {
        return None;
    }
    let fps = num / den;
    fps.is_finite().then_some(fps)
}

pub fn parse_ffprobe_json(json_str: &str) -> Result<ProbedVideoInfo, String> {
    let root: serde_json::Value =
        serde_json::from_str(json_str).map_err(|e| format!("invalid ffprobe JSON: {e}"))?;
    let streams = root
        .get("streams")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "ffprobe output missing streams array".to_string())?;
    let video = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(serde_json::Value::as_str) == Some("video"))
        .ok_or_else(|| "no video stream found in file".to_string())?;
    let width = video
        .get("width")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as u32;
    let height = video
        .get("height")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as u32;
    if width < 16 || height < 16 {
        return Err(format!("invalid video dimensions {width}x{height}"));
    }
    let codec = video
        .get("codec_name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("h264")
        .to_string();
    let fps = video
        .get("r_frame_rate")
        .and_then(serde_json::Value::as_str)
        .and_then(parse_rational_fps)
        .or_else(|| {
            video
                .get("avg_frame_rate")
                .and_then(serde_json::Value::as_str)
                .and_then(parse_rational_fps)
        })
        .unwrap_or(60.0);
    let dur_sec = video
        .get("duration")
        .and_then(serde_json::Value::as_str)
        .and_then(|s| s.parse::<f64>().ok())
        .or_else(|| {
            root.pointer("/format/duration")
                .and_then(serde_json::Value::as_str)
                .and_then(|s| s.parse::<f64>().ok())
        })
        .unwrap_or(0.0);
    let duration_us = (dur_sec.max(0.0) * 1_000_000.0).round() as u64;
    let has_audio = streams
        .iter()
        .any(|s| s.get("codec_type").and_then(serde_json::Value::as_str) == Some("audio"));

    Ok(ProbedVideoInfo {
        width,
        height,
        duration_us,
        fps,
        codec,
        has_audio,
    })
}

fn probe_video_file(path: &Path) -> Result<ProbedVideoInfo, String> {
    let ffprobe = resolve_ffprobe_exe();
    let out = Command::new(&ffprobe)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_streams",
            "-show_format",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("failed to run ffprobe: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("ffprobe failed: {}", stderr.trim()));
    }
    let json = String::from_utf8_lossy(&out.stdout);
    parse_ffprobe_json(&json)
}

fn validate_import_extension(path: &Path) -> Result<String, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "mp4" | "mov" | "m4v" | "mkv" | "webm") {
        return Err(format!(
            "unsupported video format '.{ext}' (expected mp4, mov, m4v, mkv, or webm)"
        ));
    }
    Ok(ext)
}

pub fn import_external_video(
    source_video_path: &Path,
    recordings_root: &Path,
    registry: &MediaRegistry,
) -> Result<EditorProjectWorkspace, String> {
    let canonical_src = source_video_path
        .canonicalize()
        .map_err(|e| format!("invalid video path: {e}"))?;
    if !canonical_src.is_file() {
        return Err("source video path is not a file".to_string());
    }
    let ext = validate_import_extension(&canonical_src)?;
    let info = probe_video_file(&canonical_src)?;

    let stem = canonical_src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");
    let slug = sanitize_slug(stem);
    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut import_dir = recordings_root.join(format!("{IMPORT_FOLDER_PREFIX}{unix_secs}_{slug}"));
    let mut n = 2usize;
    while import_dir.exists() {
        import_dir = recordings_root.join(format!("{IMPORT_FOLDER_PREFIX}{unix_secs}_{slug}_{n}"));
        n += 1;
    }
    std::fs::create_dir_all(&import_dir)
        .map_err(|e| format!("failed to create import directory: {e}"))?;

    let dst_video = import_dir.join("screen.mp4");
    if matches!(ext.as_str(), "mp4" | "m4v") {
        std::fs::copy(&canonical_src, &dst_video)
            .map_err(|e| format!("failed to copy video file: {e}"))?;
    } else {
        let ffmpeg = resolve_ffmpeg_exe();
        let copy_status = Command::new(&ffmpeg)
            .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
            .arg(&canonical_src)
            .args(["-map", "0:v:0", "-c:v", "copy", "-movflags", "+faststart"])
            .arg(&dst_video)
            .status();
        if !copy_status.is_ok_and(|s| s.success()) || !dst_video.is_file() {
            let transcode_status = Command::new(&ffmpeg)
                .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
                .arg(&canonical_src)
                .args([
                    "-map",
                    "0:v:0",
                    "-c:v",
                    "libx264",
                    "-preset",
                    "fast",
                    "-crf",
                    "18",
                    "-pix_fmt",
                    "yuv420p",
                    "-movflags",
                    "+faststart",
                ])
                .arg(&dst_video)
                .status()
                .map_err(|e| format!("failed to launch ffmpeg for import: {e}"))?;
            if !transcode_status.success() {
                let _ = std::fs::remove_dir_all(&import_dir);
                return Err("ffmpeg failed to remux or transcode imported video".to_string());
            }
        }
    }

    let mut audio_tracks = Vec::new();
    if info.has_audio {
        let audio_out = import_dir.join("system.ogg");
        let ffmpeg = resolve_ffmpeg_exe();
        let status = Command::new(&ffmpeg)
            .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
            .arg(&canonical_src)
            .args(["-vn", "-c:a", "libopus", "-b:a", "128k"])
            .arg(&audio_out)
            .status();
        if status.is_ok_and(|s| s.success()) && audio_out.is_file() {
            audio_tracks.push(AudioTrackMetadata {
                kind: AudioTrackKind::System,
                file: "system.ogg".to_string(),
                sample_rate: 48_000,
                channels: 2,
                start_us: 0,
                drift_diagnostics: None,
            });
        }
    }

    let mut manifest = RecordingManifest::new(10_000_000, 0);
    if info.duration_us > 0 {
        manifest.segments.push(RecordingSegment {
            start_us: 0,
            end_us: info.duration_us,
        });
    }
    manifest.target = Some(CaptureTargetManifest {
        kind: CaptureTargetKind::Display,
        monitor: None,
        window: None,
        crop_rect_px: None,
        output_size_px: SizePxManifest {
            width: info.width,
            height: info.height,
        },
    });
    manifest.video = Some(VideoTrackMetadata {
        file: "screen.mp4".to_string(),
        codec: info.codec,
        chroma: "4:2:0".to_string(),
        width: info.width,
        height: info.height,
        fps_cap: Some(info.fps),
        vfr: false,
        color_space: "bt709_limited".to_string(),
        dropped_frames: 0,
        encoder_telemetry: None,
    });
    manifest.audio_tracks = audio_tracks;
    manifest
        .write_to_file(&import_dir.join("recording.json"))
        .map_err(|e| format!("failed to write recording.json: {e}"))?;

    let _ = ensure_recording_thumbnail(&import_dir, &dst_video, recordings_root);
    open_or_create_project(&import_dir, recordings_root, registry)
}

pub fn import_external_video_bytes(
    file_name: &str,
    bytes: &[u8],
    recordings_root: &Path,
    registry: &MediaRegistry,
) -> Result<EditorProjectWorkspace, String> {
    let ext = validate_import_extension(Path::new(file_name))?;
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");
    let safe_stem = sanitize_slug(stem);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp_path = std::env::temp_dir().join(format!(
        "acuta_import_{}_{}_{}.{}",
        std::process::id(),
        stamp,
        safe_stem,
        ext
    ));
    std::fs::write(&tmp_path, bytes)
        .map_err(|e| format!("failed to stage imported video bytes: {e}"))?;
    let res = import_external_video(&tmp_path, recordings_root, registry);
    let _ = std::fs::remove_file(&tmp_path);
    res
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

    #[test]
    fn project_duplicate_rename_delete_and_relink_preserve_recording_immutability() {
        let root = std::env::temp_dir().join(format!("recorder_m7_ops_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let rec1 = create_sample_recording(&root, "rec_2026-12-10_090000");
        let rec2 = create_sample_recording(&root, "rec_2026-12-10_091500");
        let registry = MediaRegistry::default();

        let ws = open_or_create_project(&rec1, &root, &registry).expect("create project");
        let dup =
            duplicate_project(Path::new(&ws.project_path), None, &root).expect("duplicate project");
        assert!(dup.name.ends_with("_copy"));
        assert_ne!(dup.project_path, ws.project_path);

        let renamed = rename_project(Path::new(&dup.project_path), "launch_edit", &root)
            .expect("rename project");
        assert_eq!(renamed.name, "launch_edit");
        assert!(Path::new(&renamed.project_path).is_file());
        assert!(!Path::new(&dup.project_path).is_file());
        assert!(rename_project(Path::new(&renamed.project_path), "../escape", &root).is_err());

        // Move rec1 away by deleting screen.mp4 in a temp copy? Better: point project to missing dir.
        let mut broken =
            ProjectFile::read_from_file(Path::new(&renamed.project_path)).expect("read renamed");
        broken.recording_path = root
            .join("missing_recording")
            .to_string_lossy()
            .into_owned();
        save_project_file(Path::new(&renamed.project_path), &broken, &root).expect("save broken");
        let missing_list = list_library_projects(&root, &registry, 20);
        let found_missing = missing_list
            .iter()
            .find(|p| p.name == "launch_edit")
            .expect("missing entry");
        assert!(found_missing.recording_missing);

        let relinked = relink_project_recording(Path::new(&renamed.project_path), &rec2, &root)
            .expect("relink project");
        assert!(!relinked.recording_missing);
        let reopened = open_project_by_path(Path::new(&relinked.project_path), &root, &registry)
            .expect("reopen relinked");
        assert_eq!(reopened.project_path, relinked.project_path);

        delete_project(Path::new(&relinked.project_path), &root).expect("delete project");
        assert!(!Path::new(&relinked.project_path).is_file());
        assert!(rec2.join("screen.mp4").is_file());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_ffprobe_json_extracts_dimensions_fps_duration_and_audio() {
        let json = r#"{
            "streams": [
                {
                    "codec_type": "video",
                    "codec_name": "h264",
                    "width": 1920,
                    "height": 1080,
                    "r_frame_rate": "60/1",
                    "duration": "12.5"
                },
                {
                    "codec_type": "audio",
                    "codec_name": "aac"
                }
            ],
            "format": { "duration": "12.5" }
        }"#;
        let info = parse_ffprobe_json(json).expect("parse ffprobe");
        assert_eq!(info.width, 1920);
        assert_eq!(info.height, 1080);
        assert!((info.fps - 60.0).abs() < 1e-4);
        assert_eq!(info.duration_us, 12_500_000);
        assert_eq!(info.codec, "h264");
        assert!(info.has_audio);
    }

    #[test]
    fn import_external_video_creates_manifest_and_opens_workspace() {
        let root = std::env::temp_dir().join(format!("recorder_m7_import_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create root");
        let sample_mp4 = root.join("sample_clip.mp4");
        let status = Command::new(resolve_ffmpeg_exe())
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
            ])
            .arg(&sample_mp4)
            .status()
            .expect("generate synthetic mp4");
        assert!(status.success());

        let registry = MediaRegistry::default();
        let ws = import_external_video(&sample_mp4, &root, &registry).expect("import mp4");
        let rec_dir = Path::new(&ws.recording_folder);
        assert!(rec_dir.join("recording.json").is_file());
        assert!(rec_dir.join("screen.mp4").is_file());
        assert_eq!(ws.manifest.video.as_ref().map(|v| v.width), Some(320));
        assert_eq!(ws.manifest.video.as_ref().map(|v| v.height), Some(180));

        let listed = list_library_projects(&root, &registry, 20);
        let imported_item = listed.iter().find(|p| p.imported).expect("imported entry");
        assert!(!imported_item.recording_missing);
        assert!(imported_item.thumbnail_url.is_some());

        let reopened =
            open_project_by_path(Path::new(&imported_item.project_path), &root, &registry)
                .expect("reopen imported project");
        assert_eq!(reopened.project_path, imported_item.project_path);

        let _ = std::fs::remove_dir_all(&root);
    }
}
