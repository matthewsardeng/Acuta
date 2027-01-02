use crate::ops::{AutoZoomTuneOptions, FramingPatch, HeadlessRenderOptions};
use export::UpscaleMode;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub enum CliCommand {
    Help,
    Version,
    Render {
        opts: HeadlessRenderOptions,
        json: bool,
    },
    Inspect {
        project_path: PathBuf,
        json: bool,
    },
    Projects {
        dir: Option<PathBuf>,
        json: bool,
    },
    Recordings {
        dir: Option<PathBuf>,
        json: bool,
    },
    Init {
        recording_dir: PathBuf,
        output_path: PathBuf,
        json: bool,
    },
    Frame {
        project_path: PathBuf,
        patch: FramingPatch,
        json: bool,
    },
    ZoomMark {
        project_path: PathBuf,
        at_ms: u64,
        duration_ms: u32,
        scale: f64,
        json: bool,
    },
    AutoZoom {
        project_path: PathBuf,
        opts: AutoZoomTuneOptions,
        json: bool,
    },
    Captions {
        project_path: PathBuf,
        format: String,
        output_path: PathBuf,
    },
}

pub fn usage_text() -> &'static str {
    "Acuta headless CLI (pure Rust wgpu)\n\
\n\
USAGE:\n\
  acuta-cli render <project.json> -o <output> [--recording <dir>] [--preset <id>] [--width W] [--height H] [--fps N] [--cq N] [--gif-max-width W] [--upscale off|catmull_rom|fsr1] [--json]\n\
  acuta-cli inspect <project.json> [--json]\n\
  acuta-cli projects [--dir <recordings_dir>] [--json]\n\
  acuta-cli recordings [--dir <recordings_dir>] [--json]\n\
  acuta-cli init <recording_dir> -o <project.json> [--json]\n\
  acuta-cli frame <project.json> [--aspect <preset>] [--padding N] [--radius N] [--device <kind>] [--bg #HEX] [--crop L,T,R,B] [--json]\n\
  acuta-cli zoom-mark <project.json> --at-ms <ms> [--duration-ms 1500] [--scale 1.5] [--json]\n\
  acuta-cli auto-zoom <project.json> [--scale 1.5] [--hold-ms 1200] [--min-gap-ms 600] [--allow-upscaling] [--json]\n\
  acuta-cli captions <project.json> --format srt|vtt -o <out>\n\
  acuta-cli --help | --version\n"
}

fn next_val<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str, String> {
    *i += 1;
    args.get(*i)
        .map(String::as_str)
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn parse_upscale_mode(raw: &str) -> Result<UpscaleMode, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "off" | "catmull_rom" | "catmull-rom" => Ok(UpscaleMode::CatmullRom),
        "fsr1" | "fsr1_easu_rcas" => Ok(UpscaleMode::Fsr1EasuRcas),
        "fsr1_easu" => Ok(UpscaleMode::Fsr1Easu),
        other => Err(format!("unknown upscale mode '{other}'")),
    }
}

fn parse_crop(raw: &str) -> Result<(f64, f64, f64, f64), String> {
    let parts: Vec<&str> = raw.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        return Err("--crop expects L,T,R,B (four comma-separated decimals)".to_string());
    }
    let parse_one = |s: &str| {
        s.parse::<f64>()
            .map_err(|_| format!("invalid crop value '{s}'"))
    };
    Ok((
        parse_one(parts[0])?,
        parse_one(parts[1])?,
        parse_one(parts[2])?,
        parse_one(parts[3])?,
    ))
}

pub fn parse_args(args: &[String]) -> Result<CliCommand, String> {
    let Some(first) = args.first().map(String::as_str) else {
        return Ok(CliCommand::Help);
    };
    match first {
        "-h" | "--help" | "help" => return Ok(CliCommand::Help),
        "-V" | "--version" | "version" => return Ok(CliCommand::Version),
        _ => {}
    }

    let rest = &args[1..];
    match first {
        "render" => {
            let mut project_path: Option<PathBuf> = None;
            let mut output_path: Option<PathBuf> = None;
            let mut recording_dir: Option<PathBuf> = None;
            let mut preset: Option<String> = None;
            let mut width: Option<u32> = None;
            let mut height: Option<u32> = None;
            let mut fps: Option<u32> = None;
            let mut cq: Option<u32> = None;
            let mut gif_max_width: Option<u32> = None;
            let mut upscale_mode: Option<UpscaleMode> = None;
            let mut json = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "-o" | "--output" => {
                        output_path = Some(PathBuf::from(next_val(rest, &mut i, "-o")?))
                    }
                    "--recording" => {
                        recording_dir = Some(PathBuf::from(next_val(rest, &mut i, "--recording")?))
                    }
                    "--preset" => preset = Some(next_val(rest, &mut i, "--preset")?.to_string()),
                    "--width" => {
                        width = Some(
                            next_val(rest, &mut i, "--width")?
                                .parse::<u32>()
                                .map_err(|_| "invalid --width")?,
                        )
                    }
                    "--height" => {
                        height = Some(
                            next_val(rest, &mut i, "--height")?
                                .parse::<u32>()
                                .map_err(|_| "invalid --height")?,
                        )
                    }
                    "--fps" => {
                        fps = Some(
                            next_val(rest, &mut i, "--fps")?
                                .parse::<u32>()
                                .map_err(|_| "invalid --fps")?,
                        )
                    }
                    "--cq" => {
                        cq = Some(
                            next_val(rest, &mut i, "--cq")?
                                .parse::<u32>()
                                .map_err(|_| "invalid --cq")?,
                        )
                    }
                    "--gif-max-width" => {
                        gif_max_width = Some(
                            next_val(rest, &mut i, "--gif-max-width")?
                                .parse::<u32>()
                                .map_err(|_| "invalid --gif-max-width")?,
                        )
                    }
                    "--upscale" => {
                        upscale_mode =
                            Some(parse_upscale_mode(next_val(rest, &mut i, "--upscale")?)?)
                    }
                    "--json" => json = true,
                    other if other.starts_with('-') => {
                        return Err(format!("unknown flag '{other}' for render"))
                    }
                    pos if project_path.is_none() => project_path = Some(PathBuf::from(pos)),
                    pos => return Err(format!("unexpected argument '{pos}' for render")),
                }
                i += 1;
            }
            Ok(CliCommand::Render {
                opts: HeadlessRenderOptions {
                    project_path: project_path
                        .ok_or_else(|| "render requires <project.json>".to_string())?,
                    output_path: output_path
                        .ok_or_else(|| "render requires -o <output>".to_string())?,
                    recording_dir,
                    preset,
                    width,
                    height,
                    fps,
                    cq,
                    gif_max_width,
                    upscale_mode,
                },
                json,
            })
        }
        "inspect" => {
            let mut project_path: Option<PathBuf> = None;
            let mut json = false;
            for arg in rest {
                match arg.as_str() {
                    "--json" => json = true,
                    other if other.starts_with('-') => {
                        return Err(format!("unknown flag '{other}' for inspect"))
                    }
                    pos if project_path.is_none() => project_path = Some(PathBuf::from(pos)),
                    pos => return Err(format!("unexpected argument '{pos}' for inspect")),
                }
            }
            Ok(CliCommand::Inspect {
                project_path: project_path
                    .ok_or_else(|| "inspect requires <project.json>".to_string())?,
                json,
            })
        }
        "projects" | "recordings" => {
            let mut dir: Option<PathBuf> = None;
            let mut json = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--dir" => dir = Some(PathBuf::from(next_val(rest, &mut i, "--dir")?)),
                    "--json" => json = true,
                    other => return Err(format!("unknown flag '{other}' for {first}")),
                }
                i += 1;
            }
            if first == "projects" {
                Ok(CliCommand::Projects { dir, json })
            } else {
                Ok(CliCommand::Recordings { dir, json })
            }
        }
        "init" => {
            let mut recording_dir: Option<PathBuf> = None;
            let mut output_path: Option<PathBuf> = None;
            let mut json = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "-o" | "--output" => {
                        output_path = Some(PathBuf::from(next_val(rest, &mut i, "-o")?))
                    }
                    "--json" => json = true,
                    other if other.starts_with('-') => {
                        return Err(format!("unknown flag '{other}' for init"))
                    }
                    pos if recording_dir.is_none() => recording_dir = Some(PathBuf::from(pos)),
                    pos => return Err(format!("unexpected argument '{pos}' for init")),
                }
                i += 1;
            }
            Ok(CliCommand::Init {
                recording_dir: recording_dir
                    .ok_or_else(|| "init requires <recording_dir>".to_string())?,
                output_path: output_path
                    .ok_or_else(|| "init requires -o <project.json>".to_string())?,
                json,
            })
        }
        "frame" => {
            let mut project_path: Option<PathBuf> = None;
            let mut patch = FramingPatch::default();
            let mut json = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--aspect" => {
                        patch.aspect_ratio = Some(next_val(rest, &mut i, "--aspect")?.to_string())
                    }
                    "--padding" => {
                        patch.padding_px = Some(
                            next_val(rest, &mut i, "--padding")?
                                .parse::<u32>()
                                .map_err(|_| "invalid --padding")?,
                        )
                    }
                    "--radius" => {
                        patch.corner_radius_px = Some(
                            next_val(rest, &mut i, "--radius")?
                                .parse::<u32>()
                                .map_err(|_| "invalid --radius")?,
                        )
                    }
                    "--device" => {
                        patch.device_frame = Some(next_val(rest, &mut i, "--device")?.to_string())
                    }
                    "--bg" => {
                        patch.background_color = Some(next_val(rest, &mut i, "--bg")?.to_string())
                    }
                    "--crop" => {
                        let (l, t, r, b) = parse_crop(next_val(rest, &mut i, "--crop")?)?;
                        patch.crop_left = Some(l);
                        patch.crop_top = Some(t);
                        patch.crop_right = Some(r);
                        patch.crop_bottom = Some(b);
                    }
                    "--json" => json = true,
                    other if other.starts_with('-') => {
                        return Err(format!("unknown flag '{other}' for frame"))
                    }
                    pos if project_path.is_none() => project_path = Some(PathBuf::from(pos)),
                    pos => return Err(format!("unexpected argument '{pos}' for frame")),
                }
                i += 1;
            }
            Ok(CliCommand::Frame {
                project_path: project_path
                    .ok_or_else(|| "frame requires <project.json>".to_string())?,
                patch,
                json,
            })
        }
        "zoom-mark" => {
            let mut project_path: Option<PathBuf> = None;
            let mut at_ms: Option<u64> = None;
            let mut duration_ms = 1_500u32;
            let mut scale = 1.5f64;
            let mut json = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--at-ms" => {
                        at_ms = Some(
                            next_val(rest, &mut i, "--at-ms")?
                                .parse::<u64>()
                                .map_err(|_| "invalid --at-ms")?,
                        )
                    }
                    "--duration-ms" => {
                        duration_ms = next_val(rest, &mut i, "--duration-ms")?
                            .parse::<u32>()
                            .map_err(|_| "invalid --duration-ms")?
                    }
                    "--scale" => {
                        scale = next_val(rest, &mut i, "--scale")?
                            .parse::<f64>()
                            .map_err(|_| "invalid --scale")?
                    }
                    "--json" => json = true,
                    other if other.starts_with('-') => {
                        return Err(format!("unknown flag '{other}' for zoom-mark"))
                    }
                    pos if project_path.is_none() => project_path = Some(PathBuf::from(pos)),
                    pos => return Err(format!("unexpected argument '{pos}' for zoom-mark")),
                }
                i += 1;
            }
            Ok(CliCommand::ZoomMark {
                project_path: project_path
                    .ok_or_else(|| "zoom-mark requires <project.json>".to_string())?,
                at_ms: at_ms.ok_or_else(|| "zoom-mark requires --at-ms <ms>".to_string())?,
                duration_ms,
                scale,
                json,
            })
        }
        "auto-zoom" => {
            let mut project_path: Option<PathBuf> = None;
            let mut opts = AutoZoomTuneOptions::default();
            let mut json = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--scale" => {
                        opts.scale = Some(
                            next_val(rest, &mut i, "--scale")?
                                .parse::<f64>()
                                .map_err(|_| "invalid --scale")?,
                        )
                    }
                    "--hold-ms" => {
                        opts.hold_ms = Some(
                            next_val(rest, &mut i, "--hold-ms")?
                                .parse::<u32>()
                                .map_err(|_| "invalid --hold-ms")?,
                        )
                    }
                    "--min-gap-ms" => {
                        opts.min_gap_ms = Some(
                            next_val(rest, &mut i, "--min-gap-ms")?
                                .parse::<u32>()
                                .map_err(|_| "invalid --min-gap-ms")?,
                        )
                    }
                    "--allow-upscaling" => opts.allow_upscaling = Some(true),
                    "--json" => json = true,
                    other if other.starts_with('-') => {
                        return Err(format!("unknown flag '{other}' for auto-zoom"))
                    }
                    pos if project_path.is_none() => project_path = Some(PathBuf::from(pos)),
                    pos => return Err(format!("unexpected argument '{pos}' for auto-zoom")),
                }
                i += 1;
            }
            Ok(CliCommand::AutoZoom {
                project_path: project_path
                    .ok_or_else(|| "auto-zoom requires <project.json>".to_string())?,
                opts,
                json,
            })
        }
        "captions" => {
            let mut project_path: Option<PathBuf> = None;
            let mut format = "srt".to_string();
            let mut output_path: Option<PathBuf> = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--format" => format = next_val(rest, &mut i, "--format")?.to_string(),
                    "-o" | "--output" => {
                        output_path = Some(PathBuf::from(next_val(rest, &mut i, "-o")?))
                    }
                    other if other.starts_with('-') => {
                        return Err(format!("unknown flag '{other}' for captions"))
                    }
                    pos if project_path.is_none() => project_path = Some(PathBuf::from(pos)),
                    pos => return Err(format!("unexpected argument '{pos}' for captions")),
                }
                i += 1;
            }
            Ok(CliCommand::Captions {
                project_path: project_path
                    .ok_or_else(|| "captions requires <project.json>".to_string())?,
                format,
                output_path: output_path.ok_or_else(|| "captions requires -o <out>".to_string())?,
            })
        }
        other => Err(format!(
            "unknown command '{other}' (run `acuta-cli --help`)"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parses_all_subcommands_and_flags() {
        assert_eq!(parse_args(&[]).unwrap(), CliCommand::Help);
        assert_eq!(
            parse_args(&sv(&["--version"])).unwrap(),
            CliCommand::Version
        );

        let render = parse_args(&sv(&[
            "render",
            "demo.project.json",
            "-o",
            "out.mp4",
            "--preset",
            "high",
            "--width",
            "1920",
            "--height",
            "1080",
            "--fps",
            "60",
            "--upscale",
            "fsr1",
            "--json",
        ]))
        .expect("parse render");
        assert!(matches!(render, CliCommand::Render { json: true, .. }));

        let frame = parse_args(&sv(&[
            "frame",
            "demo.project.json",
            "--aspect",
            "9:16",
            "--padding",
            "40",
            "--crop",
            "0.1,0.05,0.1,0.05",
            "--bg",
            "#111214",
        ]))
        .expect("parse frame");
        assert!(matches!(frame, CliCommand::Frame { .. }));

        let zm = parse_args(&sv(&[
            "zoom-mark",
            "demo.project.json",
            "--at-ms",
            "2500",
            "--duration-ms",
            "1200",
            "--scale",
            "1.7",
        ]))
        .expect("parse zoom-mark");
        assert!(matches!(zm, CliCommand::ZoomMark { at_ms: 2500, .. }));

        let az = parse_args(&sv(&[
            "auto-zoom",
            "demo.project.json",
            "--scale",
            "1.5",
            "--hold-ms",
            "900",
            "--allow-upscaling",
        ]))
        .expect("parse auto-zoom");
        assert!(matches!(az, CliCommand::AutoZoom { .. }));

        let cap = parse_args(&sv(&[
            "captions",
            "demo.project.json",
            "--format",
            "vtt",
            "-o",
            "out.vtt",
        ]))
        .expect("parse captions");
        assert!(matches!(cap, CliCommand::Captions { .. }));

        assert!(parse_args(&sv(&["render", "demo.project.json"])).is_err());
        assert!(parse_args(&sv(&["unknown-cmd"])).is_err());
    }
}
