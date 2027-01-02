use acuta_cli::cli_args::{parse_args, usage_text, CliCommand};
use acuta_cli::ops::{
    add_zoom_mark_segment, default_recordings_dir, export_captions, init_project_for_recording,
    inspect_project, list_projects, list_recordings, regenerate_auto_zoom, render_project_headless,
    update_framing,
};
use std::io::Write as _;

fn print_json<T: serde::Serialize>(value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    println!("{text}");
    Ok(())
}

fn run() -> Result<(), String> {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    match parse_args(&raw_args)? {
        CliCommand::Help => {
            print!("{}", usage_text());
            Ok(())
        }
        CliCommand::Version => {
            println!("acuta-cli {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        CliCommand::Render { opts, json } => {
            let mut last_pct = u64::MAX;
            let report = render_project_headless(&opts, |p| {
                if let Some(pct) = (p.frames_encoded * 100).checked_div(p.total_frames) {
                    if pct != last_pct
                        && (pct.is_multiple_of(5) || p.frames_encoded == p.total_frames)
                    {
                        last_pct = pct;
                        let _ = writeln!(
                            std::io::stderr(),
                            "rendering {}/{} ({pct}%)",
                            p.frames_encoded,
                            p.total_frames
                        );
                    }
                }
            })?;
            if json {
                print_json(&report)
            } else {
                println!(
                    "Rendered {} ({}x{} @ {} fps, {} frames, {} bytes, {} ms)",
                    report.output_path,
                    report.width,
                    report.height,
                    report.fps,
                    report.frames_encoded,
                    report.bytes_written,
                    report.elapsed_ms
                );
                Ok(())
            }
        }
        CliCommand::Inspect { project_path, json } => {
            let info = inspect_project(&project_path)?;
            if json {
                print_json(&info)
            } else {
                println!(
                    "{} -> {} ({}x{} -> {}x{}, Z_max {:.2}x, {} edits, {} zooms, {} captions)",
                    info.project_path,
                    info.recording_dir,
                    info.source_width,
                    info.source_height,
                    info.export_width,
                    info.export_height,
                    info.lossless_zoom_limit,
                    info.edit_count,
                    info.zoom_segment_count,
                    info.caption_count
                );
                Ok(())
            }
        }
        CliCommand::Projects { dir, json } => {
            let items = list_projects(&dir.unwrap_or_else(default_recordings_dir));
            if json {
                print_json(&items)
            } else {
                for p in items {
                    println!(
                        "{}  [edits={}, zooms={}, captions={}{}]",
                        p.name,
                        p.edit_count,
                        p.zoom_segment_count,
                        p.caption_count,
                        if p.recording_missing { ", missing" } else { "" }
                    );
                }
                Ok(())
            }
        }
        CliCommand::Recordings { dir, json } => {
            let items = list_recordings(&dir.unwrap_or_else(default_recordings_dir));
            if json {
                print_json(&items)
            } else {
                for r in items {
                    println!(
                        "{}  ({}x{}, {} ms{})",
                        r.name,
                        r.width,
                        r.height,
                        r.duration_us / 1_000,
                        if r.has_telemetry { ", telemetry" } else { "" }
                    );
                }
                Ok(())
            }
        }
        CliCommand::Init {
            recording_dir,
            output_path,
            json,
        } => {
            let info = init_project_for_recording(&recording_dir, &output_path)?;
            if json {
                print_json(&info)
            } else {
                println!("Initialized {}", info.project_path);
                Ok(())
            }
        }
        CliCommand::Frame {
            project_path,
            patch,
            json,
        } => {
            let info = update_framing(&project_path, &patch)?;
            if json {
                print_json(&info)
            } else {
                println!("Updated framing in {}", info.project_path);
                Ok(())
            }
        }
        CliCommand::ZoomMark {
            project_path,
            at_ms,
            duration_ms,
            scale,
            json,
        } => {
            let seg = add_zoom_mark_segment(&project_path, at_ms, duration_ms, scale)?;
            if json {
                print_json(&seg)
            } else {
                println!(
                    "Added zoom mark {} ({}..{} us, {:.2}x)",
                    seg.id, seg.start_us, seg.end_us, seg.scale
                );
                Ok(())
            }
        }
        CliCommand::AutoZoom {
            project_path,
            opts,
            json,
        } => {
            let count = regenerate_auto_zoom(&project_path, opts)?;
            if json {
                print_json(&serde_json::json!({ "generated_segments": count }))
            } else {
                println!("Generated {count} auto-zoom segments");
                Ok(())
            }
        }
        CliCommand::Captions {
            project_path,
            format,
            output_path,
        } => {
            let count = export_captions(&project_path, &format, &output_path)?;
            println!("Exported {count} caption cues to {}", output_path.display());
            Ok(())
        }
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}
