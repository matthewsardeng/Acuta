# Acuta - System Architecture

**Status:** v1.1 (cross-platform Windows, macOS, and Linux support added 2026-12-25)  
**Official Name:** Acuta  
**License:** GPL-3.0

## How Acuta Works (Quick Overview)

If you just want the simple picture of how Acuta stays fast and sharp, it works in four steps:

1. **Capture:** Records your full-resolution screen directly from your graphics card, along with separate system sound and microphone tracks.
2. **Mouse Tracking:** Records where your mouse moves and clicks (never what you type) in a tiny sidecar file next to the video.
3. **Editing:** Never touches your original recording. Trims, cuts, smooth cursor movement, zoom moments, backgrounds, and mic noise removal are saved in a lightweight project file and previewed live on your GPU.
4. **Export:** Renders your final video directly from the original full-resolution recording in one pass, so zoomed-in text stays crisp instead of looking stretched or blurry.

---

*The rest of this document is the technical engineering reference for contributors.*

Acuta is a cross-platform (Windows, macOS, and Linux) lightweight, high-refresh-rate desktop screen recorder and non-destructive video editor built on Tauri 2 and Rust. It captures full-resolution screen footage alongside input telemetry, renders smooth spring-driven cursor and camera motion identically in a WebGPU preview and a native `wgpu` export pipeline, and guarantees sharp, no-blur zoomed exports directly from native source pixels.

## Table of Contents

1. [Decisions Log](#1-decisions-log)
2. [System Overview](#2-system-overview)
3. [Repository Layout](#3-repository-layout)
4. [Capture Engine](#4-capture-engine)
5. [Telemetry Format](#5-telemetry-format)
6. [Rendering Pipeline (Preview & Export Parity)](#6-rendering-pipeline-preview--export-parity)
7. [Zoom Fidelity - No-Blur Zoom](#7-zoom-fidelity--no-blur-zoom)
8. [Risks & Mitigations](#8-risks--mitigations)
9. [UI & Design System](#9-ui--design-system)
10. [Performance Budgets](#10-performance-budgets)
11. [Testing Strategy](#11-testing-strategy)
12. [Security & Privacy](#12-security--privacy)

---

## 1. Decisions Log

| Decision | Choice | Rationale |
|---|---|---|
| Platform scope | Windows, macOS, and Linux desktop builds behind shared Rust traits (`CaptureSource`, `VideoEncoder`, `InputRecorder`) | Native Windows D3D11/WGC/WASAPI backend stays zero-copy while macOS and Linux ship dedicated backends without lowest-common-denominator compromises. |
| Application & rendering stack | Tauri 2 + SolidJS/TypeScript/Vite UI; WebCodecs + WebGPU preview; Rust `wgpu` export; shared WGSL shaders; shared `motion-core` crate (native + WASM) | Small footprint compared to Electron, hardware-accelerated preview in WebView2, native GPU export, and bit-identical motion/shader logic across preview and export. |
| Recording intermediate format | HEVC hardware encode (H.264 fallback), short GOP (~0.5 s), high quality, fragmented MP4, VFR | Edit-friendly scrubbing and crash safety without massive all-intra files; export re-encodes to final delivery presets. |
| Cursor capture & rendering | Excluded from video capture (WGC `IsCursorCaptureEnabled = false`; DXGI never composites cursor); re-rendered from telemetry. Capture hash-deduped bitmaps AND map known system cursor kinds to bundled vector SVGs (vector default, bitmap optional) | Prevents baked-in blurry or jittery cursors; vector cursors stay razor-sharp at any zoom level while custom app cursors remain faithful. |
| Telemetry sampling & storage | Raw hook events at native input rate (up to 1 kHz), QPC-timestamped in the same clock as frames; append-only crash-safe binary log + JSON manifest; editor loads into columnar typed arrays | Preserves sub-frame cursor dynamics for spring smoothing, stays compact and crash-safe, and loads fast into typed arrays for O(1) lookup. |
| Extra telemetry | Foreground window bounds, focused-element bounds (WinEvent + UI Automation), and text caret rect (`GetGUIThreadInfo`). No scroll, keyboard, or drag records (drags are derived from button down/up pairs) | Enables smart auto-zoom on active controls and text inputs without keylogger-like privacy or AV risks. |
| Zoom model | Deterministic auto-zoom generator produces editable timeline segments tagged `auto`; regenerating replaces only untouched `auto` segments; inside a segment, camera follows cursor via dead-zone + spring | Combines zero-effort auto-zoom with full manual control and non-destructive re-tuning. |
| MVP timeline operations | Trim start/end and cut/delete ranges via non-destructive edit list over source time | Covers essential editing without complicating telemetry time-remapping (speed ramps, multi-clip, webcam, text deferred post-1.0). |
| Audio capture & processing | Separate system and mic tracks (WASAPI loopback/mic on Windows, `avfoundation` on macOS, PipeWire/PulseAudio `parecord` on Linux), timestamp-anchored; per-track volume/mute; optional RNNoise on mic at export | Keeps voice and system audio independently mixable and clean without real-time CPU overhead during capture. |
| License | GPL-3.0 | Permits bundling `gifski` for high-quality GIFs and a GPL FFmpeg build with `x264`/`x265` software fallbacks and `libvmaf`. |
| Visual theme | Dark-first liquid glass (Windows 11 Mica/Acrylic via Tauri `window-vibrancy`), neutral greys, single restrained accent reserved for record/active states; monochrome light theme later as a token swap | Video reads best on neutral dark surfaces; native OS vibrancy avoids synthetic glassmorphism bloat. |
| Frontend framework & icons | SolidJS + TypeScript + Vite; hand-tuned inline SVGs animated with CSS/WAAPI (`jiggicons.com`-inspired), no animation library | Fine-grained reactivity keeps a 60+ fps playhead/timeline free of virtual-DOM churn with minimal bundle size. |
| Minimum OS versions | Windows 10 2004 (build 19041)+ (Win11: WGC borderless; Win10: DXGI DD for displays, WGC for windows); macOS 13.0+ (Apple Silicon); 64-bit Linux (X11 or Wayland with WebKitGTK 4.1) | Broad desktop reach while using native capture and packaging on each OS. |
| Frame timing | VFR recording (encode only changed frames, capped at target FPS, exact QPC timestamps); CFR export holding last source frame while computing cursor/camera every output frame | Minimizes encoder and disk load on static screens while producing silky high-FPS zooms and cursor motion at export. |
| Recording UX flow | Tray-resident + global hotkey -> floating capture bar (display/window/region, mic, system audio, FPS chip defaulting to native Hz, record) -> region via full-screen dim drag overlay -> collapses to tiny pill (timer/pause/stop) excluded via `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` -> stop opens editor | Keeps the UI out of the user's way before and during capture, transitioning straight into editing. |
| Cursor smoothing | Critically-damped spring physics (single "Smoothness" slider + Advanced stiffness/damping); `motion-core` pre-bakes cursor and camera tracks at fixed 1 kHz into typed arrays on parameter change | Natural feel with O(1) timeline seeking and bit-identical preview/export parity. |

---

## 2. System Overview

```mermaid
flowchart LR
  subgraph Record["Record Pipeline"]
    WGC["WGC / DXGI Frames (D3D11 BGRA8)"] --> VP["D3D11 VideoProcessor (BGRA to NV12 / YUV444)"]
    VP --> ENC["HW HEVC / H.264 (VFR fMP4)"]
    HOOK["Mouse Hook + Cursor + WinEvent / UIA / Caret"] --> RING["Lock-Free SPSC Ring"]
    RING --> LOG["telemetry.bin + cursors/"]
    WAS["WASAPI Loopback + Mic"] --> AUD["Separate Audio Tracks (Opus)"]
  end

  subgraph Edit["Preview Pipeline (WebView2)"]
    ENC --> DEMUX["Rust fMP4 Demux"]
    DEMUX --> WC["WebCodecs VideoDecoder (HW)"]
    WC --> P0W["Pass 0 Web: ExternalTexture to rgba16float + Mips"]
    P0W --> WGPU_W["Shared WGSL Compositor (WebGPU)"]
    LOG --> MCW["motion-core WASM (1 kHz Baked Tracks)"]
    MCW --> WGPU_W
  end

  subgraph Export["Export Pipeline (Rust Native)"]
    ENC --> DEC["FFmpeg Decode (d3d11va)"]
    DEC --> P0N["Pass 0 Native: NV12/YUV444 to rgba16float + Mips"]
    P0N --> WGPU_N["Shared WGSL Compositor (wgpu)"]
    LOG --> MCN["motion-core Native (1 kHz Baked Tracks)"]
    MCN --> WGPU_N
    WGPU_N --> OUT["MP4 / WebM / GIF (gifski)"]
  end
```

### Process and Thread Model

- **Tauri Main / UI Process:** Owns window management, system tray, global hotkey registration, IPC commands, and the WebView2 frontend (SolidJS + WebGPU preview). Runs with Per-Monitor DPI Aware v2 manifest.
- **Capture Thread:** Runs at MMCSS `"Capture"` high priority. Owns the WGC `Direct3D11CaptureFramePool` or DXGI Desktop Duplication loop, stamps frames with QPC, crops via GPU copy, and hands D3D11 textures to the encoder queue.
- **Encoder Thread:** Owns D3D11 VideoProcessor colour conversion and FFmpeg hardware encoder session, writing fragmented MP4 output.
- **Hook Thread:** Dedicated thread at `THREAD_PRIORITY_TIME_CRITICAL` running only a Win32 `GetMessage` loop for `WH_MOUSE_LL`. Callback does zero allocations, locks, or I/O-only QPC read and SPSC ring push.
- **Telemetry Writer Thread:** Drains the lock-free SPSC ring, writes `telemetry.bin`, emits 1 Hz `Heartbeat` records, polls `GetCursorInfo` on change, hashes/deduplicates cursor bitmaps, and runs the hook watchdog.
- **UIA / Focus Thread:** Dedicated thread with its own COM apartment running WinEvent hooks, `IUIAutomation` focus listener (throttled, bounded, timed-out), and `GetGUIThreadInfo` caret polling. Never blocks capture.
- **Audio Threads:** Dedicated WASAPI loopback and microphone capture threads writing QPC-anchored Opus streams.
- **Motion Worker (Editor):** Web Worker running `motion-core` compiled to WASM so 1 kHz track rebaking never stalls the UI thread.

---

## 3. Repository Layout

```text
recorder/
├── Cargo.toml                  # Cargo workspace root
├── LICENSE                     # GPL-3.0
├── crates/
│   ├── capture-win/            # CaptureSource trait + Windows (WGC/DXGI/WASAPI), macOS (macos.rs), Linux (linux.rs)
│   ├── encode/                 # VideoEncoder trait + Windows FFmpeg D3D11 DLLs & Unix FFmpeg CLI (unix_ffmpeg.rs)
│   ├── telemetry-win/          # InputRecorder trait + Windows hooks/UIA, macOS (macos.rs), Linux (linux.rs)
│   ├── telemetry-format/       # Binary log reader/writer, CBOR framing, recording.json & project.json schemas
│   ├── motion-core/            # Pure Rust (no OS deps): springs, auto-zoom, 1 kHz baker; native + wasm32
│   ├── render/                 # wgpu native compositor, shader build-time assembly, resvg cursor atlas
│   ├── export/                 # Export pipeline: Windows D3D11 & Unix FFmpeg decode (decoder_unix.rs), wgpu render, encode, gifski, RNNoise
│   └── app/                    # Tauri 2 backend, platform configs (tauri.{windows,macos,linux}.conf.json, Info.plist)
├── ui/                         # SolidJS + TypeScript + Vite frontend (including canvasFallbackPreview.ts)
├── shaders/
│   ├── common/                 # Shared WGSL: resampling, FSR1 EASU/RCAS, SDFs, compositor passes
│   ├── prelude_web.wgsl        # Pass 0: WebGPU texture_external -> linear rgba16float + mip chain
│   └── prelude_native.wgsl     # Pass 0: NV12 / YUV444 planes (BT.709 limited) -> linear rgba16float + mip chain
├── assets/
│   └── cursors/                # Bundled high-res vector SVG cursor set
├── tools/                      # FFmpeg GPL vendoring/build script, test-pattern generator app
└── docs/
    ├── ARCHITECTURE.md
    ├── ROADMAP.md
    └── spikes/
```

---

## 4. Capture Engine

### Display Enumeration & Dynamic Refresh Rate Detection

- **Exact Current Refresh Rate:** Query `QueryDisplayConfig` (`QDC_ONLY_ACTIVE_PATHS`) to retrieve `DISPLAYCONFIG_RATIONAL` (`vSyncFreq.Numerator / Denominator`, e.g., `143980 / 1000` -> 143.98 Hz).
- **Supported Refresh Rates:** Enumerate `EnumDisplaySettingsEx` with `ENUM_ALL` filtered to the monitor's current physical resolution to populate the FPS chip options (60, 120, 144, 165, 240 Hz, etc.), cross-checked against DXGI `IDXGIOutput::GetDisplayModeList`.
- **DPI & Default FPS:** The process declares Per-Monitor DPI Aware v2. Default recording FPS matches the native refresh rate of the target monitor. In MVP, custom crop regions are constrained to a single monitor (multi-monitor spanning regions are post-1.0); if extended later, the target rate uses the maximum Hz of covered monitors.

### Capture Backends (`CaptureSource` Trait)

- **Windows 11:** Windows Graphics Capture (WGC) with a free-threaded `Direct3D11CaptureFramePool` (BGRA8), `IsCursorCaptureEnabled = false`, and `IsBorderRequired = false` (borderless).
- **Windows 10 (2004 / 19041+):** Full-display capture uses DXGI Desktop Duplication (avoiding WGC's yellow border); window capture uses WGC (with the OS-enforced yellow border).
- **Full Physical Resolution:** Frames are always captured at the display/window's native physical resolution-never downscaled at capture time-to preserve maximum detail for post-recording zoom (see [§7](#7-zoom-fidelity--no-blur-zoom)). Region crops are performed on the GPU via `ID3D11DeviceContext::CopySubresourceRegion`.

### Colour Conversion & Hardware Encoding (`VideoEncoder` Trait)

- **GPU Colour Conversion:** `ID3D11VideoProcessor` converts BGRA8 sRGB full-range to NV12 (Standard mode) or YUV444 (Pristine mode) in BT.709 limited range with explicit input/output colour space attributes (see [§8, Risk 3](#risk-3-colour-mismatch-between-preview-and-export)).
- **FFmpeg Integration:** GPL-3.0 FFmpeg DLLs (dynamically loaded, vendored via `tools/`) consume D3D11 hardware frames zero-copy via `hevc_nvenc`, `hevc_amf`, or `hevc_qsv`.
- **Encoder Fallback Chain:** HEVC HW -> AV1 HW -> H.264 HW -> `x264` software fallback.
- **Rate Control & Container:** Constant-quality mode (target CQ ~18–20, tuned in Phase 0) with a bitrate ceiling scaled by `pixels * fps`; short GOP (~0.5 s) for responsive scrubbing; fragmented MP4 (`frag_keyframe+empty_moov`) so a crash or power loss leaves all flushed fragments playable.
- **Quality Modes:**
  - **Standard (4:2:0 8-bit):** Default, broadest hardware decode support.
  - **Pristine (HEVC 4:4:4):** Offered when hardware 4:4:4 encode succeeds; preserves ClearType subpixel colour fringes and coloured syntax-highlighted text. *Phase 0 S3 ratified fallback:* Edge/WebView2 WebCodecs does not decode HEVC Rext 4:4:4 (`hw: false, sw: false`), so Pristine recordings automatically use the background H.264 4:2:0 preview proxy in the editor while native `wgpu` export reads the original Pristine 4:4:4 source directly (see [docs/spikes/RESULTS.md](./spikes/RESULTS.md)).
- **Startup Capability Probing:** At first launch (and after GPU driver changes), short synthetic test encodes bound to each encoder's owning DXGI adapter LUID-with a strict per-encoder probe timeout (e.g., 3 s, avoiding Optimus/QSV stalls seen in Spike S1)-measure sustainable throughput per codec/resolution/FPS and cache results. If a user selects a configuration exceeding measured throughput (e.g., 4K@240 on a single NVENC engine), the FPS chip displays a warning and suggests a sustainable cap.

### macOS & Linux Backends

Non-Windows targets reuse `telemetry-format`, `motion-core`, `render`, `export` (`wgpu` on Metal/Vulkan), and the SolidJS UI, swapping only platform capture, telemetry, and FFmpeg process seams:

- **macOS (`crates/capture-win/src/macos.rs`, `crates/telemetry-win/src/macos.rs`):** CoreGraphics display and window enumeration with permission checks (`CGPreflightScreenCaptureAccess`), FFmpeg `avfoundation` video and audio capture, VideoToolbox hardware encoding via `crates/encode/src/unix_ffmpeg.rs` (with software fallback), CoreGraphics pointer and button telemetry, and `NSWindow` `setSharingType:` capture exclusion for the Recording Pill. Packaged with `crates/app/tauri.macos.conf.json` and `crates/app/Info.plist`.
- **Linux (`crates/capture-win/src/linux.rs`, `crates/telemetry-win/src/linux.rs`):** Hyprland (`hyprctl`) and X11 (`xrandr`) display enumeration, `ffmpeg` `x11grab` (X11) and `grim` (Wayland) capture, PipeWire/PulseAudio (`pactl` / `parecord`) audio capture, VAAPI/NVENC/software FFmpeg encoding via `crates/encode/src/unix_ffmpeg.rs`, and `hyprctl` / `xdotool` pointer telemetry. Packaged with `crates/app/tauri.linux.conf.json`.
- **Unix Export & Preview Fallback:** `crates/export/src/decoder_unix.rs` decodes source video through the system `ffmpeg` binary into `wgpu` on Metal/Vulkan, and `ui/src/canvasFallbackPreview.ts` provides canvas preview playback when WebGPU/WebCodecs is unavailable in the system webview.

### Pause/Resume, Audio, and OS Edge Cases

- **Pause/Resume:** Appends ranges to `segments[]` in `recording.json` while QPC timestamps remain monotonic.
- **Audio:** WASAPI loopback (system) and WASAPI shared mode (microphone) capture into separate Opus (or lossless FLAC) tracks, anchored to QPC via `IAudioCaptureClient::GetBuffer`'s `pu64QPCPosition`.
- **HDR Displays:** MVP requests BGRA8 SDR (Windows DWM tone-maps HDR to SDR) and displays a non-intrusive notice in the capture bar. Native HDR capture is post-1.0.
- **Protected / Elevated Windows:** DRM-protected windows render black per OS policy; elevated (Administrator) windows block unprivileged hooks (UIPI). Both states emit a `Marker` record and surface a clear UI hint.

---

## 5. Telemetry Format

Every recording is stored as an **immutable folder**. Non-destructive edits live in a separate `project.json` referencing the recording, so raw media and telemetry are never mutated.

```text
rec_2026-12-03_2215/
├── recording.json        # Immutable recording manifest
├── screen.mp4            # HEVC/H.264 VFR fragmented MP4
├── audio_system.opus     # Optional system audio track
├── audio_mic.opus        # Optional microphone track
├── telemetry.bin         # Append-only binary telemetry log
└── cursors/
    └── <sha256>.png      # Deduplicated raw cursor bitmaps

project.json              # Non-destructive edit state referencing the recording folder
```

### `recording.json` Manifest

- **Schema & Clock:** `schema_version`, `qpc_freq`, `t0_qpc`, `segments[]` (`[{start_us, end_us}]` for pause/resume).
- **Capture Target:** `kind` (`display` | `window` | `region`), `monitor` (`id`, `bounds_px`, `dpi_scale`, `refresh_hz` rational `{num, den}`, `supported_hz[]`), `window` (`hwnd_token`, `title`, `process`), `crop_rect_px`, `output_size_px`.
- **Media & Environment:** Video (`codec`, `chroma`, `width`, `height`, `fps_cap`, `vfr: true`, `color_space`, `dropped_frames`), audio tracks (`[{kind, file, sample_rate, channels, start_us}]`), environment (`encoder_used`, `gpu_name`, `os_build`).

### `telemetry.bin` Binary Log

File header: magic `"CTLM"` (4 bytes), `version: u16`, `reserved: u16`, `qpc_freq: u64`, `t0_qpc: u64`.

Each subsequent record begins with a 12-byte header:
`type: u8`, `flags: u8`, `len: u16`, `t_us: u64` (microseconds since `t0_qpc`), followed by `len` payload bytes. Readers skip unknown `type` values using `len` for forward compatibility.

| Type | Payload | Encoding |
|---|---|---|
| `Move` | `x: i32, y: i32` (virtual desktop physical px, Per-Monitor DPI Aware v2) | Fixed-size |
| `Button` | `x: i32, y: i32, button: u8` (L/R/M/X1/X2), `action: u8` (down/up) | Fixed-size |
| `CursorShape` | `shape_id: u32, visible: u8` | Fixed-size |
| `CursorShapeDef` | `id`, `hash`, `hotspot_x/y`, `w`, `h`, `system_kind` (`arrow`, `ibeam`, `hand`, ...), `png_file` | CBOR |
| `WindowBounds` | `window_id`, `rect_px`, `is_foreground`, `state` (normal/minimized/maximized) | CBOR |
| `FocusRect` | `rect_px`, `uia_control_type` (**no element names, labels, or text**) | CBOR |
| `CaretRect` | `rect_px` (from `GetGUIThreadInfo` `rcCaret`, low-cost text-input target) | CBOR |
| `Marker` | `kind` (`pause`, `resume`, `dpi_change`, `monitor_change`, `hook_gap`, `uipi_elevated`, `drm_protected`), metadata | CBOR |
| `Heartbeat` | `seq: u32` (written every 1 s to bound crash-recovery truncation) | Fixed-size |

### Derived Data & In-Memory Representation

- **Clicks and Drags:** Derived at load time from paired `Button` down/up records (distance + duration threshold separates clicks from drags).
- **Capture-Space Coordinates:** For display/region capture, subtract a static origin offset. For window capture, subtract the time-interpolated `WindowBounds` origin.
- **Columnar Loading & 1 kHz Baking:** `telemetry-format` loads `telemetry.bin` into columnar typed arrays (`Float64Array`/`Vec<i64>` timestamps, `Int32Array` coordinates). `motion-core` integrates the critically-damped cursor spring, idle fade, and camera dead-zone + spring into **baked 1 kHz tracks** (`cursor_x`, `cursor_y`, `cursor_alpha`, `cursor_scale`, `cam_cx`, `cam_cy`, `cam_zoom`). Seeking is O(1) array indexing, and preview (WASM) and export (native) read identical values.

### `project.json` Schema (All Times in Source Time)

Storing timestamps in source time ensures trim/cut edits never shift zoom segments.

- `schema_version`, `recording_path`
- `edits`: `[{src_in_us, src_out_us}]` (ordered kept ranges representing trim and cuts)
- `cursor`: `renderer` (`vector` | `bitmap`), `size`, `spring: {stiffness, damping}`, `idle_hide: {enabled, after_ms, fade_ms}`, `ripple: {enabled, radius, duration_ms, opacity}`
- `zoom`:
  - `auto`: `{enabled, triggers: {click, focus, caret}, scale, hold_ms, min_gap_ms, ease_in, ease_out, allow_upscaling}`
  - `segments[]`: `[{id, origin: "auto" | "manual", edited: bool, start_us, end_us, scale, target: {kind: "follow_cursor", dead_zone} | {kind: "fixed_rect", rect}, ease_in, ease_out}]`
  - Regenerating auto-zoom replaces only segments where `origin == "auto" && edited == false`.
- `frame`: `background` (solid/gradient/image), `padding_px`, `corner_radius_px`, `shadow: {blur, opacity, offset_y}`
- `audio`: `tracks: {system: {volume, muted}, mic: {volume, muted, denoise_rnnoise}}`
- `export`: last-used preset, resolution, FPS, codec, quality.

---

## 6. Rendering Pipeline (Preview & Export Parity)

To eliminate visual drift between preview and export, both pipelines share the exact same `motion-core` crate and the exact same WGSL compositor passes, separated only by a small **Pass 0 prelude** that normalizes decoded video into a standard linear `rgba16float` working texture with a mipmap chain.

### Pass 0 - Source Normalization (Platform Prelude)

- **Preview (WebView2 / WebGPU):** Rust demuxes `screen.mp4` and serves compressed samples over a Tauri custom URI scheme / binary IPC channel. WebCodecs `VideoDecoder` decodes hardware frames. `prelude_web.wgsl` imports the `VideoFrame` via `importExternalTexture`, converts it into a linear `rgba16float` `texture_2d`, and generates its mipmap chain.
- **Export (Rust / `wgpu`):** FFmpeg decodes frames via `d3d11va`. `prelude_native.wgsl` samples the NV12 (or YUV444) planes with an explicit BT.709 limited-to-full matrix and sRGB-to-linear transfer into the identical `rgba16float` `texture_2d`, and generates its mipmap chain.
- **Single Source of Truth:** `build.rs` (native) and a Vite plugin (web) concatenate the appropriate prelude with `shaders/common/*.wgsl` at build time. The shared compositor never touches external textures or YUV planes directly.

### Shared Compositor Passes (Linear `rgba16float`)

1. **Background Pass:** Renders analytic solid/gradient backgrounds or mipmapped background images.
2. **Content Pass:** Applies the single composed source-to-output transform matrix (camera zoom/pan + framing scale/padding), executes regime-based resampling (see [§7](#7-zoom-fidelity--no-blur-zoom)), and clips with an analytic rounded-rectangle SDF mask.
3. **Shadow Pass:** Analytic rounded-box Gaussian shadow approximation behind the content rect (zero multi-pass blur cost).
4. **Cursor Pass:** Samples the resolution-independent cursor atlas (`resvg` vector rasterization or captured bitmap) at the baked 1 kHz cursor position, scale, and opacity.
5. **Click Ripple Pass:** Renders active click ripples as analytic SDF rings.
6. **Output Encode:** Converts linear `rgba16float` to sRGB (`colorSpace: 'srgb'` canvas in preview; BT.709 limited NV12/YUV444 in export).

---

## 7. Zoom Fidelity - No-Blur Zoom

Zoomed footage must look crisp in the final exported video-never like an upscaled blurry preview.

### Core Invariants

1. **Direct-from-Source Export:** Export always renders zoomed regions directly from the full-resolution source frames in `screen.mp4`. It never upscales a preview buffer or a pre-rendered output-resolution frame.
2. **Single Resample Pass:** Camera zoom, pan, framing padding, and output scaling are composed into a **single transformation matrix** per frame. Source pixels are resampled exactly once into output pixels-no chained resampling.
3. **Full-Resolution Capture:** Capture never downscales the source display or window. On high-DPI displays (e.g., 4K / 1440p), every physical pixel is recorded; Pristine mode (HEVC 4:4:4) further preserves ClearType subpixel colour edges on small UI text.

### Physics of Lossless Zoom

Define the sampling ratio `s` in the zoomed region as:

```text
s = source_pixels_per_output_pixel
```

Along the limiting axis (width or height), the **lossless zoom limit** is:

```text
Z_max = capture_px / output_px
```

| Capture Resolution | Export Resolution | Lossless Zoom Limit (`Z_max`) |
|---|---|---|
| 3840x2160 (4K) | 1920x1080 (1080p) | **2.00x** |
| 2560x1440 (1440p) | 1920x1080 (1080p) | **1.33x** |
| 1920x1080 (1080p) | 1920x1080 (1080p) | **1.00x** |

Whenever zoom `<= Z_max` (`s >= 1`), every output pixel is backed by at least one real captured source pixel-eliminating upscale blur.

### Regime-Based Resampling (Shared WGSL)

- **`s > 1` (Downscale - framed view or partial zoom on hi-DPI source):** Select mip level from `log2(s)` and sample with a 16-tap Catmull-Rom bicubic filter. Prevents aliasing and text shimmer during animated zoom transitions.
- **`s == 1` and Static Hold:** Snap camera translation to the exact source pixel grid and use point sampling for bit-exact 1:1 source pixels.
- **Static Holds at Any Scale:** Snap camera translation to the output pixel grid to avoid half-pixel phase softness.
- **`s < 1` (Upscaling beyond `Z_max`, opt-in only):** Apply AMD FidelityFX FSR 1 EASU (edge-adaptive spatial upscaling, MIT license) with optional RCAS sharpening, falling back to Catmull-Rom. *Honest constraint:* pixels never captured cannot be invented; EASU/RCAS minimizes perceptual softness on UI edges without hallucinating detail.

### UX Guardrails

- The **capture bar** displays the native physical capture resolution.
- The **zoom inspector** displays `"Sharp up to N.Nx"` computed dynamically from `capture_px / export_px`.
- **Auto-zoom** clamps its default zoom scale to `Z_max` unless the user explicitly enables `"Allow upscaling"`.
- Any timeline zoom segment exceeding `Z_max` shows a subtle threshold marker.
- The **export dialog** displays the lossless zoom limit for each resolution preset and recommends the output resolution that keeps all project zoom segments lossless.

### Resolution-Independent Overlays & Export Encoding

- **Vector Cursors:** Bundled SVG cursors are rasterized with `resvg` (MPL-2.0, GPL-3.0 compatible; compiled native and WASM for parity) into a texture atlas at the effective on-screen pixel size, re-rasterized in size buckets stepped by `sqrt(2)`.
- **Analytic Elements:** Click ripples, rounded window corners, shadows, and gradient backgrounds are evaluated analytically in WGSL at output resolution.
- **Export Quality:** Because export is offline, it uses quality-based rate control with lookahead/multipass and a bitrate ceiling scaled by `resolution * fps * motion`:
  - **Web:** H.264 High 4:2:0
  - **High:** HEVC or AV1
  - **Archive / Pristine:** `x264` High 4:4:4 or HEVC 4:4:4 (slow preset) for razor-sharp UI text.

### Zoom Fidelity Acceptance Tests

A dedicated test-pattern application (1 px grid lines, 9 pt ClearType text, coloured syntax text, 1 px checkerboards) is recorded on a 4K display and exported to 1080p at `2.0x` zoom:

1. **Render Path (Pre-Encode) vs. Ground-Truth WGC Crop:** Target PSNR >= 45 dB (and bit-exact when static at `s == 1`).
2. **Final Exported Video:** Target SSIM >= 0.98 and VMAF >= 95 (measured via `libvmaf` in GPL FFmpeg).
3. **Animated Zoom Shimmer:** Frame-to-frame temporal diff over a static text region during a smooth zoom-in stays below a defined shimmer threshold.

---

## 8. Risks & Mitigations

### Risk 1: GIF Cannot Be High-FPS
- **Risk:** GIF frame delays are stored in integer centiseconds (10 ms steps), capping practical frame rates at 50 / 33.3 / 25 fps.
- **Impact:** Users expecting 120–144 fps GIFs get uneven cadence or broken playback in browsers.
- **Mitigation:** Restrict GIF preset options to 50 / 33 / 25 fps; use timestamp-based frame accumulation (never "every Nth frame") for even motion; encode with `gifski` per-frame palettes; default max width 1280 px with a live file-size estimate.
- **Fallback:** Provide a first-class **"Web Loop"** preset (muted, looping MP4/WebM at full native FPS-what social platforms convert GIFs into). APNG/animated WebP are post-1.0.
- **Verification:** Automated test verifying GIF frame delay headers match the selected FPS and total duration stays within one frame of source.
- **Phase:** Phase 4 (M4.2).

### Risk 2: Zero-Copy Export Interop (FFmpeg D3D11 <-> `wgpu` D3D12)
- **Risk:** Sharing D3D11 decoded textures directly into `wgpu`'s D3D12 backend without a CPU copy requires low-level HAL handles and cross-API fence synchronization.
- **Impact:** Naive synchronous copies can bottleneck 4K/high-FPS export speed.
- **Mitigation:** MVP ships a **pipelined 3-deep ring** (`d3d11va` decode -> staging copy -> NV12 plane upload to `wgpu` -> render -> readback -> encode) so stages overlap concurrently. Evaluate shared NT-handle textures (`D3D11_RESOURCE_MISC_SHARED_NTHANDLE` -> `ID3D12Device::OpenSharedHandle`, wrapped via `wgpu-hal` `texture_from_raw` + shared fences) and FFmpeg `d3d12va` in Phase 0 Spike S6.
- **Fallback:** Keep the pipelined CPU-hop path permanently as a reliable fallback if shared-handle interop fails on any driver. (The recording path is already D3D11 zero-copy.)
- **Verification:** Spike S6 benchmark; Phase 4 export throughput benchmark against the >= realtime 1080p60 target.
- **Phase:** Phase 0 (S6), Phase 4 (M4.1), Phase 5 (M5.1 optimization).

### Risk 3: Colour Mismatch Between Preview and Export
- **Risk:** Divergent YUV matrices, range flags (limited vs. full), or gamma/sRGB handling cause visible brightness or hue shifts between the editor preview and exported file.
- **Impact:** Users cannot trust what they see in the editor.
- **Mitigation:** Enforce an explicit **Colour Contract**: source BGRA8 sRGB full-range -> encode BT.709 limited-range with explicit bitstream VUI tags (`color_primaries=1`, `color_trc=1`, `colorspace=1`, `color_range=tv`, stamped via `AVCodecContext` + bitstream metadata filters where HW encoders omit VUI fields, per Spike S1). Native Pass 0 applies the exact BT.709 limited matrix into linear `rgba16float`; Web Pass 0 relies on `VideoFrame.colorSpace` into linear `rgba16float` (verifying `transfer` on MediaFoundation-decoded HEVC frames, which reported `null` in Spike S3); preview canvas uses `colorSpace: 'srgb'`; export encoder writes identical VUI tags.
- **Fallback:** Allow toggling an explicit shader-side BT.709 conversion path in WebGPU if a driver ignores `VideoFrame.colorSpace`.
- **Verification:** Golden-frame parity test (colour bars, greyscale ramp, UI text) comparing preview canvas readback against decoded export frames; target max `Delta E 2000 < 1.0`.
- **Phase:** Phase 1 (M1.3), Phase 3 (M3.2), Phase 4 (M4.5).

### Risk 4: Mouse Hook Removed Silently on Timeout
- **Risk:** Windows silently unhooks `WH_MOUSE_LL` if the callback exceeds `LowLevelHooksTimeout` under heavy CPU load.
- **Impact:** Frozen or missing cursor telemetry for the remainder of the recording.
- **Mitigation:** Dedicated `THREAD_PRIORITY_TIME_CRITICAL` hook thread running only `GetMessage`; callback only reads QPC, pushes a fixed-size record to a preallocated lock-free SPSC ring, and calls `CallNextHookEx` (zero allocations, locks, I/O, or logging). A 10 Hz watchdog on the writer thread compares `GetCursorPos` against the last hook event; if the cursor moves with no hook events for >500 ms, it reinstalls the hook and logs a `hook_gap` `Marker`.
- **Fallback:** Raw Input (`RIDEV_INPUTSINK`) backup captures button transitions while `GetCursorPos` provides position; `motion-core` smoothly interpolates across `hook_gap` markers.
- **Verification:** Spike S7 stress test under synthetic 100% CPU load with a 1 kHz mouse; target zero hook gaps.
- **Phase:** Phase 0 (S7), Phase 2 (M2.2).

### Risk 5: UI Automation Stalls
- **Risk:** Cross-process `IUIAutomation` calls can hang on unresponsive or massive accessibility trees (e.g., large Electron or Office windows).
- **Impact:** Could stall telemetry or degrade capture frame pacing.
- **Mitigation:** Isolate UIA on its own thread with its own COM initialization; register a focus-changed handler using `CacheRequest` (bounding rect + control type only); set ~100–200 ms connection/transaction timeouts via `IUIAutomation2`; stamp `t_us` at callback entry; throttle to 10 Hz; use a bounded drop-oldest queue; trip a per-process circuit breaker after repeated timeouts; skip Recorder's own process. Capture never waits on UIA.
- **Fallback:** Fall back to WinEvent `EVENT_OBJECT_FOCUS` + MSAA location and `GetGUIThreadInfo` caret rect.
- **Verification:** Measure capture frame-time variance with UIA enabled vs. disabled against heavy Electron/Office apps.
- **Phase:** Phase 2 (M2.4).

### Risk 6: HEVC (and 4:4:4) Decode Support Varies in WebView2
- **Risk:** Hardware HEVC or HEVC Rext 4:4:4 decode in WebCodecs depends on installed Windows codecs and GPU hardware.
- **Impact:** Recordings might fail to play back in the editor or when opened on another PC.
- **Mitigation:** Probe `VideoDecoder.isConfigSupported` at startup for HEVC Main, HEVC Rext 4:4:4, AV1, and H.264 High at target resolutions/FPS and cache results. Record-time codec selection requires **both** hardware encode and WebCodecs decode support.
- **Fallback:** If an existing or Pristine (HEVC 4:4:4) recording cannot be decoded by WebCodecs on the current machine (confirmed for HEVC 4:4:4 in Spike S3 while Standard HEVC Main 4:2:0, AV1 4:2:0, and H.264 High all HW-decode natively), automatically generate a background H.264 preview proxy via FFmpeg; export always reads the original high-quality recording.
- **Verification:** Spike S3 decode matrix across available NVIDIA, AMD, and Intel GPUs.
- **Phase:** Phase 0 (S3), Phase 1 (M1.3), Phase 3 (M3.2).

### Risk 7: WGC Delivered Frame Rate at 144–240 Hz
- **Risk:** WGC frame delivery is tied to DWM composition and can vary by Windows build, VRR/G-Sync state, and full-screen optimizations.
- **Impact:** Captured FPS may fall short of the monitor's advertised refresh rate.
- **Mitigation:** Measure actual delivered FPS in Phase 0 Spike S2; expose live capture/delivery stats in a debug overlay; VFR recording avoids wasting work duplicating static frames.
- **Fallback:** Fall back to DXGI Desktop Duplication for full-display capture on configurations where WGC under-delivers.
- **Verification:** Spike S2 high-refresh test at 144/240 Hz with a 1-frame-per-refresh motion test app.
- **Phase:** Phase 0 (S2), Phase 1 (M1.2).

### Risk 8: Hardware Encoder Throughput at High Resolution x High FPS
- **Risk:** Extreme combinations (e.g., 4K@240) can exceed single-engine NVENC/AMF/QSV pixel throughput.
- **Impact:** Dropped frames and stuttery recordings.
- **Mitigation:** Startup capability probe measures sustainable encoder throughput; FPS chip warns when a selection exceeds capacity and suggests a sustainable cap; dropped frames are counted and saved in `recording.json`.
- **Fallback:** Automatic suggestion to step down FPS or switch to a faster encoder preset.
- **Verification:** Spike S1 and M1.3 probe accuracy tests.
- **Phase:** Phase 0 (S1), Phase 1 (M1.3).

### Risk 9: Disk Throughput and Free Space
- **Risk:** High-bitrate recordings on slow drives or nearly full disks can stall the muxer or lose data.
- **Impact:** Recording failure or corrupted files.
- **Mitigation:** Pre-flight free-space check using estimated MB/min from the encoder probe; warn below safety threshold; fragmented MP4 keeps all previously flushed fragments valid if disk fills up.
- **Fallback:** Graceful stop with user notification when free space drops below critical reserve.
- **Verification:** Simulated low-space and forced-kill recovery tests in M1.5/M1.6.
- **Phase:** Phase 1 (M1.5, M1.6).

### Risk 10: Elevated Windows and DRM Content
- **Risk:** Windows UIPI blocks unprivileged hooks over Administrator windows; DRM-protected windows render black in WGC/DXGI.
- **Impact:** Missing input telemetry over elevated apps or black window regions.
- **Mitigation:** Detect elevated foreground windows and log `uipi_elevated` / `drm_protected` `Marker` records; show a clear non-blocking UI hint ("Run as administrator to record input over elevated apps").
- **Fallback:** Document OS constraints in the user guide; capture continues uninterrupted.
- **Verification:** Manual test recording over an elevated terminal and a DRM-protected browser tab.
- **Phase:** Phase 1 (M1.5), Phase 5 (M5.5).

### Risk 11: Audio/Video Drift Over Long Recordings
- **Risk:** Audio hardware clocks and the system QPC clock can drift apart over 30–60+ minute sessions.
- **Impact:** Noticeable lip-sync or click-sound desynchronization late in long recordings.
- **Mitigation:** Anchor every video frame and audio buffer to the single QPC clock domain; apply gentle audio resampling drift correction during export muxing.
- **Fallback:** Drift diagnostics logged in manifest for debugging.
- **Verification:** 60-minute soak test measuring A/V sync offset at start, middle, and end; target drift < 1 frame.
- **Phase:** Phase 1 (M1.4), Phase 5 (M5.2).

---

## 9. UI & Design System

- **Surface & Theme:** Dark-first liquid glass using native Windows 11 Mica/Acrylic (`window-vibrancy`), neutral grey ramp tokens, and **one restrained accent colour** reserved strictly for recording and active states. (Monochrome light theme ships post-1.0 as a pure CSS token swap.)
- **Typography & Spacing:** `Segoe UI Variable` with tabular numerals for timers/timecodes; strict 4/8 px spacing grid.
- **Minimal Window Architecture:**
  1. **Capture Bar:** Compact floating pill (source selector: display/window/region, mic toggle, system audio toggle, FPS chip defaulting to native Hz, record button).
  2. **Region Overlay:** Full-screen dimmed overlay with crisp drag-to-select dimensions readout.
  3. **Recording Pill:** Minimal floating timer, pause, and stop control, excluded from capture via `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`.
  4. **Editor Window:** Preview canvas on top, single-row timeline at the bottom, and a contextual inspector that renders **only** the properties of the currently selected item (clip, zoom segment, cursor, or frame).
- **Iconography (`jiggicons.com`-inspired):** Hand-tuned inline SVGs on a 20/24 px grid, 1.5 px stroke, `currentColor`, with snappy CSS/WAAPI micro-animations (<= 200 ms) tied to real state transitions (record-to-stop morph, pause bars, zoom lens pulse, scissors snip on cut). Respects `prefers-reduced-motion`.
- **Accessibility:** Full keyboard navigation for timeline scrubbing, trimming, cutting, and zoom segments; visible focus rings; WCAG AA contrast ratios.
- **Visual Restraint Checklist:** Zero dashboard cards, zero bloated sidebars, zero neon/purple gradients, zero decorative drop shadows. Every control must serve a clear functional purpose.

---

## 10. Performance Budgets

All metrics below are **engineering targets** verified during Phase 0 spikes and Phase 5 hardening:

| Metric | Target |
|---|---|
| Recording CPU usage (1440p@144, HW encode) | < 5% |
| Recording RAM footprint | < 250 MB |
| Idle tray app RAM footprint | < 120 MB |
| `WH_MOUSE_LL` hook callback duration | < 50 us |
| Editor timeline scrub framerate (1440p source) | 60 fps |
| `motion-core` 1 kHz track rebake (per minute of footage) | < 16 ms |
| Export throughput (1080p60 on mid-range GPU) | >= 1.0x realtime |
| A/V sync drift over 60-minute recording | < 1 frame |

---

## 11. Testing Strategy

- **Unit & Property Tests:** `motion-core` determinism and property tests asserting bit-identical native vs. WASM output; `telemetry-format` round-trip serialization tests and fuzzing of the binary reader against truncated/corrupt inputs.
- **Golden Telemetry Fixtures:** Recorded real-world telemetry logs used for regression testing auto-zoom generation and spring smoothing.
- **Golden-Frame Parity Tests:** Automated comparison of WebGPU preview readback vs. decoded `wgpu` export frames on synthetic test patterns (target max `Delta E 2000 < 1.0`).
- **Zoom Fidelity Tests:** Automated PSNR, SSIM, VMAF, and temporal-shimmer checks per [§7](#7-zoom-fidelity--no-blur-zoom).
- **Benchmarks:** `criterion` benchmarks for `motion-core` baking and telemetry parsing.
- **Hardware-Dependent Matrix:** Because GitHub-hosted runners lack physical GPUs and high-refresh monitors, GPU/display capture and encode tests run on a self-hosted Windows runner or via a documented manual release checklist covering NVIDIA/AMD/Intel GPUs, Win10/Win11, and mixed-DPI setups.

---

## 12. Security & Privacy

- **No Keystroke Text Logging:** Plain typed characters are never captured or persisted.
- **Minimal Accessibility Metadata:** UI Automation records only bounding rectangles and control type enums-never element names, labels, window text, or clipboard data.
- **Local-First:** All recordings, telemetry, and projects remain strictly local on disk; zero telemetry/analytics phone-home.
- **Transparent Recording Indicator:** The recording pill and tray indicator remain visible whenever capture is active.
- **Safe Storage & CI Hygiene:** Recording folders inherit user-only OS ACL defaults; CI runs secret scanning (`gitleaks`) on every pull request.
