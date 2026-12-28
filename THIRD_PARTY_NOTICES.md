# Third-Party Software Notices & GPL-3.0 Compliance

Acuta is distributed under the **GNU General Public License, Version 3 (`GPL-3.0-only`)**: see [LICENSE](./LICENSE) and [SOURCE_OFFER.txt](./SOURCE_OFFER.txt).

This file documents the third-party binaries, direct and notable transitive libraries, algorithms, and GPL-3.0 compliance details for Acuta's Windows x64, macOS Apple Silicon (`.dmg`), and Linux x64 (`.deb`, `.AppImage`, `.rpm`) distributions.

---

## 1. Bundled & External GPL-3.0 Runtime Binaries

### FFmpeg 8.0.1 (Bundled on Windows x64; System-Installed on macOS & Linux)
- **Windows x64:** Bundles unmodified FFmpeg 8.0.1 shared DLLs (`ffmpeg/bin/`) along with `licenses/FFMPEG-LICENSE.txt` and `licenses/FFMPEG-README.txt`.
- **macOS & Linux:** Invokes system-installed `ffmpeg` (via Homebrew on macOS or OS packages on Linux); FFmpeg binaries are not bundled in `.dmg`, `.deb`, `.AppImage`, or `.rpm` packages.
- **License:** GNU General Public License, Version 3 (`GPL-3.0-or-later`)
- **Distribution Source:** Gyan.dev (`codexffmpeg`) release `8.0.1` (`ffmpeg-8.0.1-full_build-shared.zip`)
- **Pinned Archive SHA-256:** `e4a40b46e3a3f3e5f2ed28352bd1fd6c733ae3808a8743682ef7f0d4e20c7d51`
- **Upstream Source:** <https://ffmpeg.org/releases/ffmpeg-8.0.1.tar.xz> (commit <https://github.com/FFmpeg/FFmpeg/commit/894da5ca7d>)
- **Build Manifest & Flags:** Bundled at `licenses/FFMPEG-README.txt`
- **License Text:** Bundled at `licenses/FFMPEG-LICENSE.txt` and `licenses/LICENSE-GPL-3.0.txt`
- **Bundled Files (`ffmpeg/bin/`):**
  - `avcodec-62.dll`
  - `avdevice-62.dll`
  - `avfilter-11.dll`
  - `avformat-62.dll`
  - `avutil-60.dll`
  - `swresample-6.dll`
  - `swscale-9.dll`
  - `ffmpeg.exe`
- **Notable Compiled-In Libraries Used by Acuta:** `libx264` (GPL), `libx265` (GPL), `libvpx` (BSD), `libaom` / `libsvtav1` (BSD), `libopus` (BSD), `libvmaf` (BSD-2-Clause-Patent), and Windows hardware acceleration bindings (`nvenc`, `amf`, `libvpl`, `d3d11va`). See `licenses/FFMPEG-README.txt` for the complete build library manifest.
- **Corresponding Source Offer:** See [SOURCE_OFFER.txt](./SOURCE_OFFER.txt) (`licenses/SOURCE_OFFER.txt`).

---

## 2. Rust Workspace Dependencies

### Direct Workspace Crates (Locked Versions)

| Crate | Version | Scope | License | Repository |
|---|---|---|---|---|
| `ciborium` | `0.2.2` | Runtime | `Apache-2.0` | <https://github.com/enarx/ciborium> |
| `gifski` | `1.34.0` | Runtime | `AGPL-3.0-or-later` | <https://github.com/ImageOptim/gifski> |
| `imgref` | `1.12.3` | Runtime | `CC0-1.0 OR Apache-2.0` | <https://github.com/kornelski/imgref> |
| `nnnoiseless` | `0.5.2` | Runtime | `BSD-3-Clause` | <https://github.com/jneem/nnnoiseless> |
| `png` | `0.18.1` | Runtime | `MIT OR Apache-2.0` | <https://github.com/image-rs/image-png> |
| `resvg` | `0.50.0` | Runtime (Native + WASM) | `Apache-2.0 OR MIT` | <https://github.com/linebender/resvg> |
| `rgb` | `0.8.53` | Runtime | `MIT` | <https://github.com/kornelski/rust-rgb> |
| `serde` | `1.0.229` | Runtime | `MIT OR Apache-2.0` | <https://github.com/serde-rs/serde> |
| `serde_json` | `1.0.157` | Runtime | `MIT OR Apache-2.0` | <https://github.com/serde-rs/json> |
| `sha2` | `0.11.3` | Runtime | `MIT OR Apache-2.0` | <https://github.com/RustCrypto/hashes> |
| `tauri` | `2.13.0` | Runtime | `Apache-2.0 OR MIT` | <https://github.com/tauri-apps/tauri> |
| `tauri-build` | `2.8.0` | Build | `Apache-2.0 OR MIT` | <https://github.com/tauri-apps/tauri> |
| `tauri-plugin-updater` | `2.14.1` | Runtime | `Apache-2.0 OR MIT` | <https://github.com/tauri-apps/plugins-workspace> |
| `wgpu` | `30.0.2` | Runtime | `MIT OR Apache-2.0` | <https://github.com/gfx-rs/wgpu> |
| `window-vibrancy` | `0.8.1` | Runtime | `Apache-2.0 OR MIT` | <https://github.com/tauri-apps/tauri-plugin-vibrancy> |
| `windows` | `0.62.2` | Runtime | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows-core` | `0.62.2` | Runtime | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |

### Notable Copyleft & Weak-Copyleft Transitive Rust Crates (`x86_64-pc-windows-msvc`)

Audited across all 382 third-party crates in `Cargo.lock` for the Windows x64 target:

| Crate | Version | License | Pulled In By |
|---|---|---|---|
| `imagequant` | `4.4.1` | `GPL-3.0-or-later` | `gifski` |
| `cssparser` | `0.38.0` | `MPL-2.0` | `resvg` / `tauri` stack |
| `cssparser-macros` | `0.7.1` | `MPL-2.0` | `cssparser` |
| `dtoa-short` | `0.3.5` | `MPL-2.0` | `cssparser` |
| `option-ext` | `0.2.0` | `MPL-2.0` | Tauri / `dirs` stack |
| `selectors` | `0.41.0` | `MPL-2.0` | `resvg` / `tauri` stack |

All remaining 375 transitive Windows x64 crates (including `bytemuck`, `rayon`, `ring`, `rustls`, and `icu_*`) are licensed under GPL-3.0-compatible permissive licenses (`MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `Unicode-3.0`, `CC0-1.0`, `0BSD`, `Unlicense`, or `BlueOak-1.0.0`).

---

## 3. Frontend & Shader Components

| Component | Version | License | Notes |
|---|---|---|---|
| `@tauri-apps/api` | `2.13.0` | `Apache-2.0 OR MIT` | Official Tauri v2 frontend IPC/event/window API bindings |
| `solid-js` | `1.9.20` | `MIT` | Reactive UI runtime (<https://github.com/solidjs/solid>); runtime transitive packages: `csstype` (`3.2.4`, `MIT`), `seroval` (`1.6.12`, `MIT`), `seroval-plugins` (`1.6.12`, `MIT`) |
| `resvg` (WASM) | `0.50.0` | `Apache-2.0 OR MIT` | Compiled to `wasm32` for preview vector cursor atlas parity with native `crates/render` |
| AMD FidelityFX FSR 1 (EASU / RCAS concepts) | `1.0` | `MIT` | Opt-in edge-adaptive upscaling pass in `shaders/common/compositor.wgsl` when the user enables upscaling beyond `Z_max` |
| RNNoise (via `nnnoiseless`) | `0.5.2` | `BSD-3-Clause` | Pure-Rust port of Xiph.Org RNNoise recurrent neural network denoiser |

---

## 4. GPL-3.0 Compliance Notes & Redistribution Obligations

### License Compatibility Summary
All audited Windows x64 Rust crates, all UI runtime packages, and the FFmpeg 8.0.1 binaries bundled on Windows are compatible with **GPL-3.0-only**:

- **Permissive dependencies** (`MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `Unicode-3.0`, `CC0-1.0`, `0BSD`, `Unlicense`, `BlueOak-1.0.0`) are combined into the GPL-3.0 binary.
- **Strong copyleft (`GPL-3.0-or-later`):** FFmpeg 8.0.1 and `imagequant` (`4.4.1`) are distributed under GPL-3.0 terms with full Corresponding Source availability per GPL-3.0 §6.
- **AGPL-3.0 combination (`gifski 1.34.0`, `AGPL-3.0-or-later`):** Under **GPL-3.0 §13** and **AGPL-3.0 §13**, a GPL-3.0 work may be linked and combined with an AGPL-3.0 work into a single combined work; the GPL-3.0 terms continue to apply to Acuta and AGPL-3.0 §13 network-interaction terms apply to the combination if anyone modifies it and makes it available to users over a network. Acuta itself is a strictly local desktop application with no network server.
- **Weak file-level copyleft (`MPL-2.0`):** `cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext`, and `selectors` are combined into a GPL-3.0 Larger Work as permitted by **MPL-2.0 §3.3**.

### Bundled Compliance Artifacts
All platform packages include the following verbatim compliance files under the application's `licenses/` directory (configured in `crates/app/tauri.conf.json`, `tauri.windows.conf.json`, `tauri.macos.conf.json`, and `tauri.linux.conf.json`):

1. `licenses/LICENSE-GPL-3.0.txt` - Verbatim GNU GPL v3.0 license text.
2. `licenses/THIRD_PARTY_NOTICES.md` - This notices and compliance document.
3. `licenses/SOURCE_OFFER.txt` - Written offer for Corresponding Source (GPL-3.0 §6(b) & §6(d), valid >= 3 years).
4. `licenses/FFMPEG-LICENSE.txt` - Verbatim FFmpeg GPL-3.0 license text from the pinned release (Windows installers).
5. `licenses/FFMPEG-README.txt` - Complete FFmpeg 8.0.1 build configuration and enabled library manifest (Windows installers).

### Corresponding Source & Reproducibility (GPL-3.0 §6)
To reproduce an equivalent binary distribution from Corresponding Source:

1. Check out the matching release tag from <https://github.com/matthewsardeng/acuta>.
2. **Windows:** Run `powershell -File tools/vendor-ffmpeg.ps1 -Version 8.0.1` (verifies SHA-256 `e4a40b46e3a3f3e5f2ed28352bd1fd6c733ae3808a8743682ef7f0d4e20c7d51`), build WASM/UI (`pnpm --dir ui install --frozen-lockfile && pnpm --dir ui build`), and run `Push-Location crates/app; pnpm dlx @tauri-apps/cli@2 build --bundles nsis msi; Pop-Location`.
3. **macOS:** Run `brew install ffmpeg`, build WASM/UI, and run `(cd crates/app && pnpm dlx @tauri-apps/cli@2 build --config tauri.macos.conf.json --bundles dmg app)`.
4. **Linux:** Install WebKitGTK 4.1, GTK 3, `libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf`, `ffmpeg`, and `pulseaudio-utils`; build WASM/UI; and run `(cd crates/app && NO_STRIP=true APPIMAGE_EXTRACT_AND_RUN=1 pnpm dlx @tauri-apps/cli@2 build --config tauri.linux.conf.json --bundles deb appimage rpm)`.

### Redistribution Checklist
Anyone redistributing Acuta binaries (unmodified or modified) must:

- Retain the `licenses/` directory intact alongside the executable and `ffmpeg/bin/` DLLs.
- Preserve all copyright notices, GPL-3.0 notices, and prominent change notices on any modified files (GPL-3.0 §5(a)).
- Provide Corresponding Source (or a valid written offer under GPL-3.0 §6) for Acuta and all bundled GPL/AGPL components (`FFmpeg`, `gifski`, `imagequant`).
