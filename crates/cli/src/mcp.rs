use crate::ops::{
    add_zoom_mark_segment, default_recordings_dir, init_project_for_recording, inspect_project,
    list_projects, list_recordings, regenerate_auto_zoom, render_project_headless, update_framing,
    AutoZoomTuneOptions, FramingPatch, HeadlessRenderOptions,
};
use export::UpscaleMode;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

fn tool_definitions() -> Value {
    json!([
        {
            "name": "list_recordings",
            "description": "List Acuta recording folders with dimensions, duration, and telemetry status.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "dir": { "type": "string", "description": "Optional recordings root directory." }
                }
            }
        },
        {
            "name": "list_projects",
            "description": "List Acuta project files under the recordings root.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "dir": { "type": "string", "description": "Optional recordings root directory." }
                }
            }
        },
        {
            "name": "inspect_project",
            "description": "Inspect a project JSON file, its source/export dimensions, Z_max limit, counts, and telemetry summary.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" }
                },
                "required": ["project_path"]
            }
        },
        {
            "name": "init_project",
            "description": "Initialize a new .project.json file for an existing recording folder.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "recording_dir": { "type": "string" },
                    "project_path": { "type": "string" }
                },
                "required": ["recording_dir", "project_path"]
            }
        },
        {
            "name": "configure_framing",
            "description": "Update aspect ratio, padding, corner radius, device frame, solid background color, or lossless crop.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "aspect_ratio": { "type": "string" },
                    "padding_px": { "type": "integer" },
                    "corner_radius_px": { "type": "integer" },
                    "device_frame": { "type": "string" },
                    "background_color": { "type": "string" },
                    "crop_left": { "type": "number" },
                    "crop_top": { "type": "number" },
                    "crop_right": { "type": "number" },
                    "crop_bottom": { "type": "number" }
                },
                "required": ["project_path"]
            }
        },
        {
            "name": "add_zoom_mark",
            "description": "Add a manual follow-cursor zoom segment to a project at the specified timestamp.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "at_ms": { "type": "integer" },
                    "duration_ms": { "type": "integer" },
                    "scale": { "type": "number" }
                },
                "required": ["project_path", "at_ms"]
            }
        },
        {
            "name": "tune_auto_zoom",
            "description": "Tune auto-zoom parameters and deterministically regenerate untouched auto zoom segments from telemetry.bin.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "scale": { "type": "number" },
                    "hold_ms": { "type": "integer" },
                    "min_gap_ms": { "type": "integer" },
                    "allow_upscaling": { "type": "boolean" }
                },
                "required": ["project_path"]
            }
        },
        {
            "name": "render_project",
            "description": "Render an Acuta project headlessly via pure Rust wgpu without booting a GUI or browser.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_path": { "type": "string" },
                    "output_path": { "type": "string" },
                    "recording_dir": { "type": "string" },
                    "preset": { "type": "string" },
                    "width": { "type": "integer" },
                    "height": { "type": "integer" },
                    "fps": { "type": "integer" },
                    "cq": { "type": "integer" },
                    "upscale": { "type": "string" }
                },
                "required": ["project_path", "output_path"]
            }
        }
    ])
}

fn req_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("missing required string argument '{key}'"))
}

fn call_tool(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "list_recordings" => {
            let dir = args
                .get("dir")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .unwrap_or_else(default_recordings_dir);
            serde_json::to_value(list_recordings(&dir)).map_err(|e| e.to_string())
        }
        "list_projects" => {
            let dir = args
                .get("dir")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .unwrap_or_else(default_recordings_dir);
            serde_json::to_value(list_projects(&dir)).map_err(|e| e.to_string())
        }
        "inspect_project" => {
            let path = req_str(args, "project_path")?;
            serde_json::to_value(inspect_project(Path::new(path))?).map_err(|e| e.to_string())
        }
        "init_project" => {
            let rec = req_str(args, "recording_dir")?;
            let proj = req_str(args, "project_path")?;
            serde_json::to_value(init_project_for_recording(Path::new(rec), Path::new(proj))?)
                .map_err(|e| e.to_string())
        }
        "configure_framing" => {
            let path = req_str(args, "project_path")?;
            let patch = FramingPatch {
                aspect_ratio: args
                    .get("aspect_ratio")
                    .and_then(Value::as_str)
                    .map(ToString::to_string),
                padding_px: args
                    .get("padding_px")
                    .and_then(Value::as_u64)
                    .map(|v| v as u32),
                corner_radius_px: args
                    .get("corner_radius_px")
                    .and_then(Value::as_u64)
                    .map(|v| v as u32),
                device_frame: args
                    .get("device_frame")
                    .and_then(Value::as_str)
                    .map(ToString::to_string),
                background_color: args
                    .get("background_color")
                    .and_then(Value::as_str)
                    .map(ToString::to_string),
                crop_left: args.get("crop_left").and_then(Value::as_f64),
                crop_top: args.get("crop_top").and_then(Value::as_f64),
                crop_right: args.get("crop_right").and_then(Value::as_f64),
                crop_bottom: args.get("crop_bottom").and_then(Value::as_f64),
            };
            serde_json::to_value(update_framing(Path::new(path), &patch)?)
                .map_err(|e| e.to_string())
        }
        "add_zoom_mark" => {
            let path = req_str(args, "project_path")?;
            let at_ms = args
                .get("at_ms")
                .and_then(Value::as_u64)
                .ok_or_else(|| "missing required integer argument 'at_ms'".to_string())?;
            let duration_ms = args
                .get("duration_ms")
                .and_then(Value::as_u64)
                .map_or(1_500u32, |v| v as u32);
            let scale = args.get("scale").and_then(Value::as_f64).unwrap_or(1.5);
            serde_json::to_value(add_zoom_mark_segment(
                Path::new(path),
                at_ms,
                duration_ms,
                scale,
            )?)
            .map_err(|e| e.to_string())
        }
        "tune_auto_zoom" => {
            let path = req_str(args, "project_path")?;
            let opts = AutoZoomTuneOptions {
                scale: args.get("scale").and_then(Value::as_f64),
                hold_ms: args
                    .get("hold_ms")
                    .and_then(Value::as_u64)
                    .map(|v| v as u32),
                min_gap_ms: args
                    .get("min_gap_ms")
                    .and_then(Value::as_u64)
                    .map(|v| v as u32),
                allow_upscaling: args.get("allow_upscaling").and_then(Value::as_bool),
            };
            let generated = regenerate_auto_zoom(Path::new(path), opts)?;
            Ok(json!({ "generated_segments": generated }))
        }
        "render_project" => {
            let project_path = PathBuf::from(req_str(args, "project_path")?);
            let output_path = PathBuf::from(req_str(args, "output_path")?);
            let upscale_mode = args.get("upscale").and_then(Value::as_str).map(|s| {
                match s.trim().to_ascii_lowercase().as_str() {
                    "fsr1" | "fsr1_easu_rcas" => UpscaleMode::Fsr1EasuRcas,
                    "fsr1_easu" => UpscaleMode::Fsr1Easu,
                    _ => UpscaleMode::CatmullRom,
                }
            });
            let report = render_project_headless(
                &HeadlessRenderOptions {
                    project_path,
                    output_path,
                    recording_dir: args
                        .get("recording_dir")
                        .and_then(Value::as_str)
                        .map(PathBuf::from),
                    preset: args
                        .get("preset")
                        .and_then(Value::as_str)
                        .map(ToString::to_string),
                    width: args.get("width").and_then(Value::as_u64).map(|v| v as u32),
                    height: args.get("height").and_then(Value::as_u64).map(|v| v as u32),
                    fps: args.get("fps").and_then(Value::as_u64).map(|v| v as u32),
                    cq: args.get("cq").and_then(Value::as_u64).map(|v| v as u32),
                    gif_max_width: None,
                    upscale_mode,
                },
                |_| {},
            )?;
            serde_json::to_value(report).map_err(|e| e.to_string())
        }
        other => Err(format!("unknown tool '{other}'")),
    }
}

fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
}

fn jsonrpc_err(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
        },
    })
}

pub fn handle_message(msg: &Value) -> Option<Value> {
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let id = msg.get("id").cloned();

    if method == "notifications/initialized" || id.is_none() {
        return None;
    }
    let id_val = id.unwrap_or(Value::Null);

    let reply = match method {
        "initialize" => jsonrpc_ok(
            id_val,
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "acuta-mcp",
                    "version": env!("CARGO_PKG_VERSION"),
                }
            }),
        ),
        "ping" => jsonrpc_ok(id_val, json!({})),
        "tools/list" => jsonrpc_ok(id_val, json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let params = msg.get("params").cloned().unwrap_or(Value::Null);
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call_tool(name, &args) {
                Ok(val) => jsonrpc_ok(
                    id_val,
                    json!({
                        "content": [{ "type": "text", "text": serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string()) }],
                        "isError": false,
                    }),
                ),
                Err(err) => jsonrpc_ok(
                    id_val,
                    json!({
                        "content": [{ "type": "text", "text": err }],
                        "isError": true,
                    }),
                ),
            }
        }
        other => jsonrpc_err(id_val, -32601, format!("method not found: {other}")),
    };
    Some(reply)
}

pub fn run_stdio_loop<R: BufRead, W: Write>(reader: R, mut writer: W) -> std::io::Result<()> {
    for line_res in reader.lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(trimmed) {
            Ok(msg) => handle_message(&msg),
            Err(err) => Some(jsonrpc_err(
                Value::Null,
                -32700,
                format!("parse error: {err}"),
            )),
        };
        if let Some(resp) = response {
            writeln!(
                writer,
                "{}",
                serde_json::to_string(&resp).unwrap_or_default()
            )?;
            writer.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use telemetry_format::{RecordingManifest, RecordingSegment, VideoTrackMetadata};

    #[test]
    fn mcp_stdio_session_lists_and_calls_tools() {
        let root = std::env::temp_dir().join(format!("acuta_mcp_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let rec = root.join("rec_1");
        std::fs::create_dir_all(&rec).unwrap();
        let mut manifest = RecordingManifest::new(10_000_000, 0);
        manifest.segments.push(RecordingSegment {
            start_us: 0,
            end_us: 6_000_000,
        });
        manifest.video = Some(VideoTrackMetadata {
            file: "screen.mp4".to_string(),
            codec: "h264".to_string(),
            chroma: "4:2:0".to_string(),
            width: 1920,
            height: 1080,
            fps_cap: Some(60.0),
            vfr: false,
            color_space: "bt709_limited".to_string(),
            dropped_frames: 0,
            encoder_telemetry: None,
        });
        manifest.write_to_file(&rec.join("recording.json")).unwrap();
        let proj = root.join("demo.project.json");

        let requests = [
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"init_project","arguments":{"recording_dir":rec,"project_path":proj}}}),
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"configure_framing","arguments":{"project_path":proj,"aspect_ratio":"16:9","padding_px":48}}}),
            json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"add_zoom_mark","arguments":{"project_path":proj,"at_ms":1000,"scale":1.4}}}),
            json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"inspect_project","arguments":{"project_path":proj}}}),
            json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"does_not_exist","arguments":{}}}),
        ];
        let input: String = requests
            .iter()
            .map(|r| format!("{}\n", serde_json::to_string(r).unwrap()))
            .collect();
        let mut out = Vec::new();
        run_stdio_loop(Cursor::new(input), &mut out).expect("stdio loop");

        let lines: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 7);
        assert_eq!(lines[0]["result"]["serverInfo"]["name"], "acuta-mcp");
        assert_eq!(lines[1]["result"]["tools"].as_array().unwrap().len(), 8);
        assert_eq!(lines[2]["result"]["isError"], false);
        assert_eq!(lines[3]["result"]["isError"], false);
        assert_eq!(lines[4]["result"]["isError"], false);
        assert_eq!(lines[5]["result"]["isError"], false);
        let inspect_text = lines[5]["result"]["content"][0]["text"].as_str().unwrap();
        let inspect_val: Value = serde_json::from_str(inspect_text).unwrap();
        assert_eq!(inspect_val["zoom_segment_count"], 1);
        assert_eq!(lines[6]["result"]["isError"], true);

        let _ = std::fs::remove_dir_all(&root);
    }
}
