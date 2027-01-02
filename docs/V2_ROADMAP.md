# Acuta 2.0 Master Roadmap

Acuta 2.0 closes every feature gap with Recordly 2.0 while amplifying what makes Acuta structurally superior: native Rust + Tauri 2 + SolidJS footprint, mathematically lossless no-blur zoom (`Z_max`), bit-exact preview/export parity via shared `motion-core` and WGSL shaders, strict monochrome precision-instrument design, and 100% free offline GPL-3.0 operation with zero accounts, zero paywalls, and zero plain keystroke logging.

## Core Advantages to Preserve

- **Native performance:** Rust + Tauri 2 + SolidJS instead of Electron + React, keeping idle RAM low and timeline scrubbing smooth.
- **No-Blur Zoom (`Z_max`):** Single composed WGSL transform matrix with regime-based Catmull-Rom downsampling, 1:1 point sampling, and opt-in FSR 1 EASU/RCAS upscaling.
- **Bit-exact parity:** Identical 1 kHz baked `motion-core` tracks (native + WASM) and shared WGSL compositor passes across WebGPU preview and native `wgpu` export.
- **Privacy and licensing:** Offline-first, GPL-3.0, zero telemetry, zero cloud lock-in, and zero keystroke text capture.

## Execution Waves

### Wave 1: Studio Core

#### [x] M1: Pro Cursor Physics, Multi-Style SDF Click Effects, Live Zoom Markers, Monochrome Light Theme
- [x] **Motion presets:** Rapid, Smooth, Gentle, and Off cursor motion presets built on Acuta's zero-phase forward-backward spring solver.
- [x] **Cursor dynamics:** Velocity-coupled directional sway, configurable click bounce, loop-cursor return blend for looping clips/GIFs, constant-size cursor on zoom toggle, and directional velocity-based motion blur rendered identically in WebGPU preview and native `wgpu` export.
- [x] **Multi-style analytic SDF click effects:** Ripple, Double Ring, Spotlight, and Burst with custom color swatches and color picker.
- [x] **Live zoom markers:** Global hotkey (`Ctrl+Alt+Z` on Windows/Linux, `Cmd+Option+Z` on macOS) and Recording Pill button emitting `MarkerKind::ZoomMark` into `telemetry.bin`, consumed deterministically by auto-zoom and shown on the timeline.
- [x] **Monochrome Light Theme:** Pure high-contrast `:root[data-theme="light"]` token set alongside dark mode and System preference, backed by automated WCAG 2.1 AA contrast tests.

#### [x] M2: Framing and Canvas Superpowers
- [x] **Aspect-ratio presets:** 16:9, 9:16, 1:1, 4:5, and 4:3 output presets.
- [x] **Pixel-exact interactive crop:** Fold crop bounds directly into the single WGSL source-to-output transform matrix so `Z_max` remains mathematically lossless without double resampling.
- [x] **Per-side padding:** Independent top, right, bottom, and left padding controls.
- [x] **Wallpapers:** Curated monochrome/studio wallpaper presets and OS desktop wallpaper import.
- [x] **Analytic device frames:** Window, minimal browser chrome, and device frame overlays evaluated analytically in WGSL.

#### [x] M3: Timeline and Audio Intelligence
- [x] **Real peak waveforms:** Rust-computed audio peak envelopes rendered directly on timeline tracks for mic and system audio.
- [x] **Silence detection and auto-cut:** One-click pause/silence detection from separate mic/system tracks producing non-destructive `edits[]` cuts.
- [x] **Per-range speed ramps:** Non-destructive speed ranges with synchronized telemetry and audio cubic time-remapping.
- [x] **Multi-clip groundwork and modularization:** Split-clip primitives and modular inspector sections (`SpeedInspectorSection.tsx`, `SilenceTrimSection.tsx`, `speedModel.ts`).

#### [x] M4: GPU Annotations and Privacy Redaction
- [x] **Analytic privacy masks:** WGSL pixelate, blur, and solid redaction regions pinned in source coordinates so masks track zooms cleanly.
- [x] **Vector callouts:** Arrows, highlight boxes, and callout text boxes rendered consistently in WebGPU preview and native `wgpu` export.
- [x] **Timeline context menus:** Right-click and `Shift+F10` keyboard-accessible context menus for timeline items.

### Wave 2: Webcam PiP and Shortcut Caps

#### [x] M5: Synchronized Webcam PiP and Modifier-Only Shortcut Cap HUD
- [x] **Hardware webcam overlay:** Synchronized PiP track supporting circle, rounded-rect, and square masks, horizontal mirror, crop zoom, draggable position, and auto-shrink or auto-dodge during zoom segments composited in `compositor.wgsl`.
- [x] **Privacy-safe shortcut cap HUD:** Displays modifier key combinations (such as `Ctrl+K` or `Ctrl+Shift+P`) and `Esc`/`F1`-`F12` only, structurally rejecting plain typed text.

### Wave 3: Offline Captions and Project Library Hub

#### [x] M6: On-Device Offline Captions
- [x] **Local speech-to-text:** Download-on-demand local transcription model running offline (`whisper-cli` integration with RMS energy VAD draft fallback and 16 kHz PCM16 WAV exporter).
- [x] **Editable captions:** Word-level timing editing, animated burn-in styles (`minimal`, `highlight_word`, `boxed`) rendered in WebGPU preview and native `wgpu` export, `.srt`/`.vtt` import & export, and non-destructive transcript-assisted cut ranges (`Cut Phrase`).

#### [x] M7: Native Project Library Hub
- [x] **Project browser:** Thumbnail grid with cached FFmpeg thumbnails, search, filter (`All`, `Recordings`, `Imported`, `Missing`), sort, duplicate, inline rename, delete (preserving source recordings), and relink missing recordings.
- [x] **External import:** Open existing MP4/MOV/M4V/MKV/WebM videos directly in the editor via file picker or local path import with automatic `ffprobe` metadata extraction and optional Opus audio extraction.

### Wave 4: Headless Rust `wgpu` CLI and Local MCP Server

#### [x] M8: Headless CLI and MCP Automation
- [x] **Headless renderer (`acuta-cli render`):** Pure Rust `wgpu` export directly from `project.json` without booting a GUI or browser, plus `inspect`, `projects`, `recordings`, `init`, `frame`, `zoom-mark`, `auto-zoom`, and `captions` subcommands with `--json` output.
- [x] **Local MCP server (`acuta-mcp`):** Newline-delimited stdio JSON-RPC 2.0 server exposing 8 tools (`list_recordings`, `list_projects`, `inspect_project`, `init_project`, `configure_framing`, `add_zoom_mark`, `tune_auto_zoom`, `render_project`).
