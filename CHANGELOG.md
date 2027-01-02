# Changelog

All notable changes to **Acuta** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [2.0.0] - 2027-01-02

Major Studio 2.0 release completing all four waves (M1 through M8) of `docs/V2_ROADMAP.md` while keeping Acuta's native Rust + Tauri 2 + SolidJS footprint, lossless single-matrix `Z_max` zoom, offline GPL-3.0 operation, and zero plain keystroke logging.

### Added
- **Wave 1: Studio Core (M1-M4):**
  - Pro cursor physics (14-channel `motion-core`, sway, click bounce, loop-cursor blend, directional motion blur, constant size on zoom), multi-style SDF click effects (`ripple`, `double_ring`, `spotlight`, `burst`), live zoom markers (`Ctrl+Alt+Z` / `Alt+Cmd+Z`), and monochrome Light Theme (`:root[data-theme="light"]`).
  - Aspect-ratio presets (`auto`, `16:9`, `9:16`, `1:1`, `4:5`, `4:3`), lossless WGSL source crop folded into the single matrix, per-side padding, studio wallpapers with OS desktop wallpaper import, and analytic WGSL device frames (`window_dark`, `window_light`, `browser`, `phone`).
  - Per-range speed ramps with cubic Catmull-Rom audio time-remapping, real peak waveforms, RMS dBFS silence detection and auto-cut, and clip splitting.
  - Source-pinned WGSL privacy masks (`pixelate`, `blur`, `solid`), vector callouts (`arrow`, `box`, `callout`) with SVG stroke-glyph overlay rasterization, and accessible timeline context menus (right-click and `Shift+F10`).
- **Wave 2: Webcam PiP & Shortcut Caps (M5):**
  - Synchronized WGSL webcam PiP overlay (circle, rounded-rect, square, mirror flip, crop zoom, auto-shrink/auto-dodge on zoom).
  - Privacy-safe modifier-only shortcut cap HUD accepting modifier combinations and `Esc`/`F1`-`F12` only.
- **Wave 3: Offline Captions & Project Library Hub (M6-M7):**
  - On-device offline captions (`whisper-cli` integration with RMS energy VAD draft fallback and 16 kHz PCM16 WAV exporter), word-level burn-in styles (`minimal`, `highlight_word`, `boxed`), `.srt`/`.vtt` import/export, word seek chips, and non-destructive `Cut Phrase`.
  - Native Project Library Hub (`Ctrl+O`) with cached FFmpeg thumbnails, search/filter/sort, duplicate, inline rename, delete (preserving source recordings), relink missing recordings, and external `.mp4`/`.mov`/`.m4v`/`.mkv`/`.webm` import.
- **Wave 4: Headless Rust `wgpu` CLI & Local MCP Server (M8):**
  - Pure Rust headless CLI (`acuta-cli`) supporting `render`, `inspect`, `projects`, `recordings`, `init`, `frame`, `zoom-mark`, `auto-zoom`, and `captions` with `--json` output.
  - Local stdio JSON-RPC 2.0 MCP server (`acuta-mcp`) exposing 8 tools for agent automation without booting a GUI or browser.

### Fixed
- **Cross-Platform CI & Packaging:** Accepted `option`/`opt` hotkey modifier aliases and canonicalized macOS `DEFAULT_ZOOM_MARK_HOTKEY` (`Alt+Cmd+Z`), canonicalized `project_path` formatting across macOS `/var` vs `/private/var` symlinks, renamed the headless CLI binary to `acuta-cli` to avoid colliding with `recorder-app`'s `acuta`, and removed the broken runner-image `packages.microsoft.com` apt source in CI and Release workflows.

## [1.1.0] - 2026-12-28

Cross-platform release adding macOS (Apple Silicon) and Linux (X11 and Wayland/Hyprland) support alongside Windows.

### Added
- **macOS Backend & Packaging:** Added CoreGraphics display/window enumeration and screen capture permission checks, FFmpeg `avfoundation` video/audio capture, VideoToolbox hardware encoding (with software fallback), CoreGraphics pointer/button telemetry (`crates/capture-win/src/macos.rs`, `crates/telemetry-win/src/macos.rs`), `NSWindow` `setSharingType:` capture exclusion, and Tauri macOS bundle config (`crates/app/tauri.macos.conf.json`, `crates/app/Info.plist`, `crates/app/icons/icon.icns`).
- **Linux Backend & Packaging:** Added Hyprland (`hyprctl`) and X11 (`xrandr`) display enumeration, `ffmpeg` `x11grab` (X11) and `grim` (Wayland) capture, PipeWire/PulseAudio (`pactl` / `parecord`) audio capture, VAAPI/NVENC/software FFmpeg encoding, `hyprctl` / `xdotool` pointer telemetry (`crates/capture-win/src/linux.rs`, `crates/telemetry-win/src/linux.rs`), and Tauri Linux bundle config (`crates/app/tauri.linux.conf.json`).
- **Unix FFmpeg Export & Preview Fallback:** Added `crates/encode/src/unix_ffmpeg.rs`, `crates/export/src/decoder_unix.rs` for `wgpu` Metal/Vulkan export, and `ui/src/canvasFallbackPreview.ts` for environments without WebGPU/WebCodecs preview support.
- **Cross-Platform CI & Release Workflows:** Expanded `.github/workflows/ci.yml` and `.github/workflows/release.yml` to build and publish macOS `.dmg` and Linux `.deb`, `.AppImage`, and `.rpm` artifacts alongside Windows `.exe` and `.msi` installers with a unified `SHA256SUMS.txt`.

### Changed
- **Windows Bundle Isolation:** Moved Windows-specific FFmpeg DLL bundle resources into `crates/app/tauri.windows.conf.json` so macOS and Linux packages build without Windows binaries.
- **Linux AppImage Packaging:** Added `NO_STRIP=true` and `APPIMAGE_EXTRACT_AND_RUN=1` to the Ubuntu 24.04 AppImage build step in `.github/workflows/release.yml` to avoid `linuxdeploy` `strip` failures on `.relr.dyn` ELF sections.
- **README Media:** Updated the README banner to the Luminous Mist Diagonal design, added the Open Graph preview image (`docs/media/acuta-og-preview.png`), and updated the embedded 60 fps demo video.

### Documentation
- Updated `README.md`, `docs/USER_GUIDE.md`, `docs/TROUBLESHOOTING.md`, `docs/ARCHITECTURE.md`, `THIRD_PARTY_NOTICES.md`, `SOURCE_OFFER.txt`, and `CONTRIBUTING.md` to document Windows, macOS, and Linux support, requirements, shortcuts, file paths, and build instructions.

## [1.0.3] - 2026-12-08

Critical Editor playback, recording-switch, and Capture Bar window-dragging bug-fix release.

### Fixed
- **Frozen Editor Playback on Hardware HEVC Recordings:** Fixed Windows D3D11 / Media Foundation hardware `VideoDecoder` surface-pool starvation in `WebCodecsPreviewController` (which previously deadlocked after ~10 frames while the cursor kept moving). Bounded cached live `VideoFrame`s to 3 (`decodeLookahead = 2`, `maxDecodeQueueSize = 4`), pruned and closed passed frames on every tick, prevented closing an in-use `activeFrame`, added automatic `VideoDecoder` error recovery, fixed false cache hits on evicted frames, drained queued paused seeks after `pause()`, and guarded `WebGpuPreviewRenderer` against closed frames.
- **Black Screen When Switching Saved Recordings:** Recreated `WebGpuPreviewRenderer` whenever SolidJS remounts the preview `<canvas>` on recording switches instead of rendering into the detached previous canvas context. Added async `loadGeneration` guards to prevent rapid-switch races, cleared stale baked motion tracks immediately on switch, scaled non-16:9 preview canvases proportionally, and refreshed the Editor and Telemetry Viewer recording lists automatically on `recorder://recording-completed`.
- **Stuck / Undraggable Capture Bar After Opening from Editor:** Bypassed `tao`'s Win32 `drag_window()` latch and WebView2 cross-process `WM_NCLBUTTONDOWN` capture conflicts by removing `data-tauri-drag-region` from the Capture Bar and Recording Pill and implementing explicit cursor-tracked dragging (`start_window_drag` via `GetCursorPos` + `set_position`, respecting `SM_SWAPBUTTON`) with a pointer-delta `move_window_by` fallback and reliable `always_on_top` + focus restoration in `show_and_focus_window`.

## [1.0.2] - 2026-12-08

Editor performance, smooth zoom easing, and independent window lifecycle release.

### Fixed & Improved
- **Smooth Quintic Zoom-In / Zoom-Out Easing:** Upgraded `EasingCurve::EaseInOut` in `crates/motion-core` to C2-continuous quintic easing with 550 ms default ease-in and ease-out durations, switched camera baking to viewport/crop-rect interpolation (eliminating uneven optical speed and edge-clamping kinks near screen borders), and added smooth cross-blending and follow-spring continuity across overlapping and adjacent zoom segments.
- **Auto-Zoom Defaults & Controls:** Set auto-zoom to opt-in (`enabled: false`) on newly recorded projects so fresh clips stay clean unless enabled, and exposed global Default Ease In and Ease Out curve/duration controls in the Contextual Inspector.
- **Smooth, Lag-Free Editor Zoom Playback:** Fixed the `WebCodecsPreviewController` permanent GOP re-decode and `decoder.flush()` loop, added decode-ahead pipelining with background sample prefetching, and decoupled rendering to the continuous display clock (`currentTimeUs`) so zoom and cursor animate smoothly at display refresh rate across VFR frames (verified at 165 FPS, p95 6.2 ms frame pacing on real hardware).
- **WebGPU & Editor Performance Optimizations:** Added exact bilinear-accelerated 9-tap Catmull-Rom sampling in `shaders/common/compositor.wgsl` for active playback (keeping full 16-tap Catmull-Rom and FSR 1 EASU+RCAS on paused frames and exports), cached Pass 0 and mipmaps per `VideoFrame`, cached GPU texture views/bind groups and cursor atlas textures across zoom buckets, pre-warmed common vector cursor buckets off the hot path, added worker-cached camera-only WASM re-baking (`bakeCameraOnly`), eliminated 60 fps Timeline playhead DOM/ARIA churn, and added 60 fps CSS-transform zoom preview for the HTML5 fallback.
- **Timeline Focus & Shortcut Recovery:** Blurred focused Inspector inputs/selects on timeline pointerdown so `Space`, `Z`, and timeline shortcuts immediately work again after adjusting sliders or fields.
- **Independent Capture Bar & Editor Window Lifecycle:** Stopped auto-opening the Editor when a recording ends (leaving the Capture Bar's "Open in Editor" notice and manual Editor button in control), updated Capture Bar Close (`X`) and `WM_CLOSE` to hide only the Capture Bar when the Editor, Telemetry Viewer, or an active recording/export is running, added a **Recorder** button to the Editor toolbar to restore the Capture Bar, and ensured closing the last remaining window exits `acuta.exe` cleanly.

## [1.0.1] - 2026-12-08

Bug-fix and polish release improving Windows installer/binary icon embedding, Capture Bar window dragging, and Editor preview responsiveness.

### Fixed & Improved
- **Windows Installer & Executable Icons:** Regenerated `crates/app/icons/icon.ico` with Win32/NSIS-compliant uncompressed 32-bit BGRA DIB entries (`16x16` through `64x64`) plus `256x256` PNG, added obsidian NSIS header/sidebar bitmaps, configured explicit `nsis.installerIcon`, and wired `window_icon_path` + `rerun-if-changed` in `crates/app/build.rs`.
- **Non-Selectable UI Chrome & Window Dragging:** Disabled accidental text selection app-wide (preserving text selection in inputs/textareas), added a 6-dot drag grip handle to the Capture Bar and Recording Pill, made the resolution/disk info pill and dividers draggable, and added a `>6px` click-drag threshold across bar controls so the floating bar can be dragged from anywhere without triggering accidental clicks.
- **Editor Play/Pause Sync:** Added `onPlayStateChange` synchronization to `WebCodecsPreviewController` and end-of-clip rewind handling so the Play/Pause button always reflects live playback state.
- **Zero-Lag Preview Cursor:** Upgraded `crates/motion-core` cursor smoothing to zero-phase forward-backward critically damped spring smoothing (0 ms phase delay), locked preview cursor/camera sampling to the exact decoded `VideoFrame` PTS (`activeFrame.timestamp`), and added sliding compressed-sample batch caching in `WebCodecsPreviewController`.
- **Documentation & Demo Media:** Added a pure-black README banner (`docs/media/acuta-banner.png`), replaced the large repo MP4 link with an inline GitHub video embed of the updated v8 demo, and removed em dashes across documentation and UI copy.

## [1.0.0] - 2026-12-08

Production-hardened Windows x64 release of **Acuta** (`acuta.exe`), verified end-to-end on real Windows hardware via `tools/verify-acuta.mjs` against compiled release binaries and Windows NSIS/WiX MSI installers.

### Changed & Hardened

#### Binary Identity, Transparent Capture HUD & Lifecycle (P1.1)
- **Native Binary Name (`acuta.exe`):** Renamed the desktop binary target to `acuta` (`acuta.exe`) across `crates/app/Cargo.toml`, bundle/updater configs, CI workflows, scripts, and tests.
- **Zero-Box Frameless Capture HUD:** Removed DWM vibrancy (`apply_window_vibrancy`) from frameless `main` and `recording-pill` windows to eliminate opaque grey backdrop boxes, retaining native Mica on framed `editor` and `debug-viewer` windows.
- **Dynamic Sizing & Explicit Window Controls:** Added tight idle window sizing (`<= 140px` logical height) that expands only when popovers or notices open, added explicit Editor, Minimize, and Close buttons to `CaptureBar.tsx`, and removed `WindowEvent::CloseRequested` `api.prevent_close()` so Taskbar "Close window" (`WM_CLOSE`), Alt+F4, and the Close button cleanly stop any active recording and exit with code 0.

#### Recording Pipeline, IPC Hardening & Rust Global Shortcuts (P1.2 / P1.2b)
- **Hardened Tauri v2 IPC:** Migrated `ui/src/ipc.ts` to `@tauri-apps/api` and scoped window permissions in `crates/app/capabilities/default.json`.
- **Rust-Backed Global Shortcuts:** Moved Start/Stop and Pause/Resume global hotkey handling directly into Rust (`crates/app/src/hotkey.rs`) using persisted capture/audio preferences so hotkeys work reliably when the Capture Bar is unfocused, minimized, or hidden, with registration conflicts surfaced clearly.
- **Graceful Audio Degradation & Region Lifecycle:** Hardened `crates/app/src/session.rs` so unavailable or denied mic/speaker devices degrade gracefully with a clear notice instead of aborting video capture. Replaced async region-overlay closing with immediate `overlay.destroy()` teardown to eliminate the `region-overlay` duplicate-label race, reverted `targetKind` on cancel when no region is selected, and hardened `.notice-row--critical` contrast on transparent surfaces.

#### Split Audio Device Pickers, Window Filtering & Interactive Region Overlay (P1.3 / P1.4)
- **Per-Device WASAPI Selection:** Added persisted `mic_device_id` and `system_device_id` fields across `StartRecordingRequest`, `AppSettings` (`settings.json`), and `DualAudioConfig`, paired with split quick-mute + chevron WASAPI device pickers with default badges and live refresh.
- **Compact Capture Bar & Settings Popover:** Organized the Capture Bar into `[Display | Window | Region] | [Mic ▾] [Speaker ▾] | [FPS ▾] [Record] | [⚙] [Editor] [-] [×]` with Countdown (`0s/3s/5s`), Start/Stop & Pause/Resume hotkey editors, and Quality mode consolidated into the `⚙` Settings popover.
- **Window Capture Filtering & Interactive Region Overlay:** Filtered Acuta's own windows, zero-size/cloaked UWP ghosts, and uncapturable tool windows in `crates/capture-win/src/window.rs` with live picker refresh, and upgraded `ui/src/components/RegionOverlay.tsx` with draggable corner/edge resize handles, re-drag adjustment, multi-DPI coordinate support, and explicit Confirm/Cancel controls.

#### Anti-Slop Linting, Monochrome UI Redesign & Architecture Deepening (P2.1 / P3.1 / P3.2 / P4.1)
- **Strict UI Linting (`@cloudflare/oxlint-config`):** Migrated `ui/` linting to `oxlint` + `@cloudflare/oxlint-config` (keeping Biome strictly for formatting) and enabled anti-slop rules across TypeScript and SolidJS code.
- **Monochrome Precision-Instrument Design System:** Redesigned Capture Bar, Popovers, Region Overlay, Recording Pill, Editor Workspace, Timeline, Contextual Inspector, Export Dialog, and Telemetry Debug Viewer with calibrated obsidian surfaces, 1px specular borders, high-contrast keyboard focus rings, and `prefers-reduced-motion`-aware transitions; verified end-to-end record → Editor preview/scrub → trim/cut/zoom/undo-redo → Web MP4 & GIF export on real hardware.
- **Modular Architecture:** Decomposed `crates/app/src/lib.rs`, `crates/app/src/session.rs`, and `ui/src/components/CaptureBar.tsx` into focused, clean-seam modules.

#### Release Packaging & Security Sign-Off (P5.1)
- **Windows Installers & Installed-Binary Verification:** Built release NSIS (`Acuta_1.0.0_x64-setup.exe`) and WiX MSI (`Acuta_1.0.0_x64_en-US.msi`) installers bundling `acuta.exe`, GPL-3.0 FFmpeg 8.0.1 shared DLLs (`ffmpeg/bin/`), and compliance notices (`licenses/`), verified full `verify-acuta --all` on `target\release\acuta.exe`, and smoke-tested the extracted MSI payload.
- **Security Remediations & Audits:** Upgraded `serde_json` (`1.0.154 -> 1.0.157`) in `Cargo.lock` to remediate `RUSTSEC-2026-0649` and `RUSTSEC-2026-0650`; verified `gitleaks` (`0` leaks), `cargo audit` (`0` vulnerabilities), and `pnpm audit` (`0` vulnerabilities).

## [1.0.0-rc.1] - 2026-12-06 (Pre-release)

Official Windows x64 pre-release of **Acuta**: a lightweight, high-FPS Windows desktop screen recorder and non-destructive video editor with no-blur zoom, distributed under **GPL-3.0-only**.

### Pre-release Highlights (`1.0.0-rc.1`)
- **Official Rebrand to Acuta:** Updated product name, Tauri bundle identifier (`dev.acuta.desktop`), NSIS/WiX Windows installers (`Acuta_1.0.0_x64-setup.exe`, `Acuta_1.0.0_x64_en-US.msi`), window titles, system tray tooltips/menus, default paths (`%LOCALAPPDATA%\Acuta\`, `%USERPROFILE%\Videos\Acuta\`), and GPL-3.0 compliance notices (`SOURCE_OFFER.txt`, `THIRD_PARTY_NOTICES.md`).
- **Pre-release Media & Documentation:** Added high-DPI screenshots of all 6 core UI surfaces, an interactive walkthrough demo video (`docs/media/acuta-demo.mp4`) and inline README preview GIF (`docs/media/acuta-demo.gif`), plus a complete software package manifest in `README.md`.
- **Automated Pre-release Publishing & E2E UX Suite:** Added Playwright UX/UI E2E test suite (`ui/e2e/`) in CI and updated `.github/workflows/release.yml` to automatically flag SemVer pre-release tags (`--prerelease`) and attach the demo video alongside installers and `SHA256SUMS.txt`.

### Added

#### Capture Engine & Recording UX
- **Display, Window & Region Capture (`capture-win`):** Per-Monitor DPI Aware v2 enumeration with exact rational refresh rates (`QueryDisplayConfig`), supported Hz listing (`EnumDisplaySettingsEx` + DXGI cross-check), Windows Graphics Capture (Win11 borderless, cursor excluded), DXGI Desktop Duplication (Win10 borderless full-display capture), and GPU-side single-monitor region crop (`CopySubresourceRegion`) behind a portable `CaptureSource` trait.
- **Zero-Copy Hardware Encoding (`encode`):** `VideoEncoder` trait backed by vendored GPL-3.0 FFmpeg 8.0.1 DLLs, D3D11 VideoProcessor BGRA8 -> NV12 / YUV444 conversion with explicit BT.709 limited-range VUI tags, LUID-bound startup capability probing with fallback chain (`HEVC HW -> AV1 HW -> H.264 HW -> libx264`), Standard (4:2:0) and Pristine (HEVC 4:4:4) modes, ~0.5 s short GOP, and crash-safe VFR fragmented MP4 (`frag_keyframe+empty_moov`) output.
- **Dual-Track QPC-Anchored Audio:** Dedicated WASAPI loopback (system audio) and WASAPI shared-mode (microphone) capture threads writing separate 48 kHz Ogg Opus tracks anchored to the shared QPC clock (`pu64QPCPosition`).
- **Recording UX & Diagnostics:** System tray icon, configurable global hotkey, floating dark liquid glass capture bar (Windows 11 Mica/Acrylic via `window-vibrancy`), full-screen dim region overlay with live physical-pixel readout and keyboard controls, `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`-excluded recording pill with pause/resume segments, pre-flight disk-space/HDR/UIPI/DRM notices, and toggleable live debug stats overlay.

#### Telemetry & Motion Engine
- **`"CTLM"` Crash-Safe Binary Telemetry (`telemetry-format`, `telemetry-win`):** Append-only binary log with 12-byte record headers, CBOR payload framing, 1 Hz `Heartbeat` truncation bounds, forward-compatible unknown-record skipping, and fuzz-verified corrupt-log recovery.
- **1 kHz Resilient Input & Focus Capture:** Dedicated `THREAD_PRIORITY_TIME_CRITICAL` `WH_MOUSE_LL` hook thread + lock-free SPSC ring + 10 Hz `GetCursorPos` watchdog with auto-reinstall and Raw Input (`RIDEV_INPUTSINK`) backup; SHA-256 deduplicated cursor bitmaps + 11 bundled vector SVG cursors (`assets/cursors/`); isolated COM MTA UIA/WinEvent/MSAA/caret thread recording bounding rectangles and control types only (zero keystrokes, element names, labels, or clipboard text).
- **Deterministic Motion & Auto-Zoom (`motion-core`):** Pure-Rust crate compiled natively and to `wasm32` (Web Worker) with critically-damped cursor spring smoothing, idle hide/fade, click ripples, `hook_gap` interpolation, deterministic auto-zoom segment generation from clicks/focus/caret, `origin: auto | manual` + `edited` ownership preservation, and bit-identical native vs. WASM 1 kHz track baking (`32/32` cursor + `4/4` camera parity vectors).
- **Telemetry Debug Viewer:** Built-in alignment verification overlay drawing raw cursor positions, clicks, window bounds, focus rects, and caret rects over recorded video.

#### Non-Destructive Editor & Preview/Export Parity
- **Editor Workspace & Timeline (`ui/`, `crates/app`):** Non-destructive `project.json` persistence in `<recordings_root>/projects/` (keeping recording folders strictly immutable), debounced autosave, undo/redo command stack, single-row timeline with playhead, trim handles, interior cut/delete ranges (`edits[]`) that never shift zoom source timestamps, magnetic snapping, and 5 contextual inspector panels (`Clip`, `Zoom Segment`, `Cursor`, `Frame`, `Audio`) plus 17 micro-animated inline SVG icons respecting `prefers-reduced-motion`.
- **WebCodecs + WebGPU Preview:** Rust fMP4 demuxer over token-scoped `recorder-media` custom URI scheme, hardware WebCodecs `VideoDecoder`, `prelude_web.wgsl` BT.709 dark-toe compensation, synchronized Web Audio multi-track playback, and automatic background H.264 preview proxy generation for recordings unsupported by WebView2 WebCodecs (including Pristine HEVC 4:4:4).
- **No-Blur Zoom & Framing (`render`, `shaders/`):** Single composed source-to-output transform matrix and regime-based shared WGSL resampling (`s > 1` mip + 16-tap Catmull-Rom, `s == 1` pixel-snapped static point sample, static hold grid-snap, opt-in `s < 1` AMD FidelityFX FSR 1 EASU + RCAS), dynamic `Z_max = capture_px / output_px` guardrails (`"Sharp up to N.Nx"`), analytic solid/gradient and mipmapped image backgrounds, rounded-corner SDF mask + analytic rounded-box shadow, and `resvg 0.50` native+WASM `sqrt(2)` bucketed vector cursor atlases (`9/9` parity).

#### Native GPU Export, Packaging & Documentation
- **Native `wgpu 30` DX12 Exporter (`export`):** Zero-copy D3D11 <-> D3D12 shared NT-handle decode/render/encode interop with automatic 3-deep pipelined CPU-hop fallback, CFR output holding last source frame while evaluating `motion-core` every output frame across `edits[]`.
- **Delivery Presets & Audio Mixdown:** MP4 (`Web` H.264 High 4:2:0, `High` HEVC/AV1, `Archive/Pristine` 4:4:4), WebM (`VP9`/`AV1`), muted full-FPS `Web Loop`, and `gifski` GIF (50 / 33 / 25 fps, timestamp-based frame accumulation, max width 1280); multi-track audio mixdown with QPC drift-compensated resampling and optional `nnnoiseless` RNNoise microphone denoising; export dialog with `Z_max` resolution recommendation, ETA, background execution, clean cancel/partial-file cleanup, and `Open Folder`.
- **Installers, Auto-Updater & Compliance:** Tauri 2 Windows NSIS & WiX MSI installer configuration, `tauri-plugin-updater` (`requireSignedVersion: true`), Authenticode signing hook (`tools/sign-windows.ps1`), first-run microphone/elevation/GPL guidance, bundled GPL-3.0 FFmpeg 8.0.1 DLLs and `licenses/` compliance artifacts (`LICENSE`, `THIRD_PARTY_NOTICES.md`, `SOURCE_OFFER.txt`, `FFMPEG-LICENSE.txt`, `FFMPEG-README.txt`).
- **End-User Documentation:** `README.md`, `docs/USER_GUIDE.md`, `docs/KEYBOARD_SHORTCUTS.md`, and `docs/TROUBLESHOOTING.md`.

### Verified Quality, Performance & Security (v1.0.0 Preflight)
- **Performance Budgets (`docs/perf/M5.1_BENCHMARKS.md`):** `1.28%` CPU and `117.1 MB` peak RAM @ 1440p@144 zero-copy capture; `43.56 MB` WS idle app RAM; `p99 = 0.50 us` `WH_MOUSE_LL` hook callback under 100% 12-core load; `72.5 fps` 1440p editor scrub; `3.34 ms/min` native / `0.58 ms/min` WASM `motion-core` rebake; `1.46x–1.83x` realtime 1080p60 export; `0.0000 ms` A/V drift over 60-minute soak (`+0.35 MB` post-warmup Private Bytes in `docs/qa/M5.2_COMPATIBILITY_REPORT.md`).
- **Colour Parity & Zoom Fidelity:** Preview vs. export max `Delta E 2000 = 0.6802` (`< 1.0` target); 4K -> 1080p 2.0x zoom pre-encode `PSNR = 46.78 dB` vs. 4K RGB (bit-exact `Infinity` vs. 1:1 crop), post-encode `SSIM = 0.9971`, `VMAF = 95.653`.
- **Accessibility & Interface Design Review (`docs/qa/M5.3_ACCESSIBILITY_POLISH_AUDIT.md`):** Full keyboard-only workflow (`record -> edit -> trim/cut -> zoom -> export`), WCAG 2.1 AA contrast, Windows High Contrast focus rings, and `prefers-reduced-motion` verified with zero critical/major defects.
- **Security & Secret-Leak Preflight (M5.6):**
  - `gitleaks detect` passed with `0` leaks across repository history.
  - `cargo audit` passed with `0` vulnerabilities across 563 workspace crate dependencies (and `0` across 125 spike dependencies; 1 non-Windows informational `unmaintained` warning on transitive `chrono 0.4.45`).
  - Upgraded UI devDependency `vitest` (`3.2.7 -> 4.1.12`) to remediate 5 advisories (`tinypool` / `@vitest/mocker`), bringing `pnpm audit` to `0` vulnerabilities.

### Known Release Notes
- **Signing & Updater Keys:** Official signed stable builds require populating `ACUTA_SIGN_*` (or legacy `RECORDER_SIGN_*`) Authenticode certificate and `TAURI_SIGNING_PRIVATE_KEY` updater signing secrets in GitHub Actions before publishing final stable installer binaries.
- **Hardware Matrix Follow-Ups:** Interactive fresh Windows VM install/uninstall smoke test, live native DWM Mica check, Windows 10 2004+ DXGI DD, multi-monitor mixed-DPI, and physical AMD AMF GPU runs are tracked for interactive hardware sign-off.
