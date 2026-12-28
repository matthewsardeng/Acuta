<p align="center">
  <img src="./docs/media/acuta-banner.png" width="100%" alt="Acuta: Sharp screen recording, lossless when you zoom" />
</p>

<p align="center">
  <a href="https://github.com/matthewsardeng/acuta/releases/latest"><img src="https://img.shields.io/badge/Download-DC2626?style=flat&logo=github&logoColor=white" alt="Download Acuta" /></a>
  <a href="./docs/USER_GUIDE.md"><img src="https://img.shields.io/badge/User%20Guide-161616?style=flat&logo=readthedocs&logoColor=white" alt="User Guide" /></a>
  <a href="./docs/KEYBOARD_SHORTCUTS.md"><img src="https://img.shields.io/badge/Shortcuts-30363D?style=flat&logo=keyboard&logoColor=white" alt="Keyboard Shortcuts" /></a>
  <a href="./docs/ARCHITECTURE.md"><img src="https://img.shields.io/badge/Architecture-475569?style=flat&logo=rust&logoColor=white" alt="Architecture" /></a>
  <a href="./THIRD_PARTY_NOTICES.md"><img src="https://img.shields.io/badge/Notices-595854?style=flat&logo=opensourceinitiative&logoColor=white" alt="Third-Party Notices" /></a>
</p>

## Demo

https://github.com/user-attachments/assets/172478ef-04f1-4e86-82fc-1bd6ea194813

## What Acuta Does

- **Smooth desktop screen recording**: Record your full screen, a single app window, or any custom area on Windows, macOS, and Linux at up to your monitor's full refresh rate, with separate system audio and microphone tracks.
- **Crisp zoom without blur**: Automatically zoom in on your clicks and typing, or add your own zoom moments. Acuta zooms into your full-resolution capture so text stays sharp instead of looking stretched or fuzzy.
- **Smooth mouse and easy editing**: Clean up shaky mouse movements, trim the start or end, cut out pauses or mistakes, and add clean backgrounds without ever overwriting your original recording.
- **Clean audio and fast export**: Remove background microphone noise with one toggle and export ready-to-share MP4, WebM, looping clips, or GIFs.
- **100% free, open-source, and offline**: No watermarks, no accounts, no cloud uploads, and no keystroke logging.

## Download & Install

Go to [GitHub Releases](https://github.com/matthewsardeng/acuta/releases/latest) and download the package for your system (`v1.1.0`):

- **Windows (x64):** Download **`Acuta_1.1.0_x64-setup.exe`** (recommended per-user installer) or **`Acuta_1.1.0_x64_en-US.msi`**. FFmpeg and Microsoft Edge WebView2 are bundled or installed automatically.
- **macOS (Apple Silicon):** Download **`Acuta_1.1.0_aarch64.dmg`**, drag **Acuta** to Applications, install FFmpeg (`brew install ffmpeg`), and grant **Screen Recording** and **Microphone** permissions in System Settings.
- **Linux (x64):** Download the Debian/Ubuntu (`.deb`), Fedora/openSUSE (`.rpm`), or portable `.AppImage` package. Acuta requires `ffmpeg` and `pulseaudio-utils` (declared as dependencies on `.deb` and `.rpm`); Wayland capture also uses `grim`.

*(Verification checksums are provided in `SHA256SUMS.txt` on the release page.)*

## Requirements

- **Windows:** Windows 10 (version 2004 or later) or Windows 11 (64-bit), a modern GPU (NVIDIA, Intel, or AMD recommended; automatic CPU fallback included), and Microsoft Edge WebView2 (installed automatically if absent).
- **macOS:** macOS 13 (Ventura) or later on Apple Silicon (`arm64`), FFmpeg via Homebrew (`brew install ffmpeg`), and Screen Recording and Microphone permissions.
- **Linux:** 64-bit Linux on X11 or Wayland, `ffmpeg`, PipeWire or PulseAudio with `pulseaudio-utils`, WebKitGTK 4.1 (`libwebkit2gtk-4.1`), and `grim` on Wayland sessions.

## Guides & Docs

- [User Guide](./docs/USER_GUIDE.md): Step-by-step walkthrough for recording, editing, and exporting.
- [Keyboard Shortcuts](./docs/KEYBOARD_SHORTCUTS.md): Quick reference for recording and timeline controls.
- [Troubleshooting](./docs/TROUBLESHOOTING.md): Simple fixes for common Windows, macOS, and Linux audio, HDR, and capture questions.
- [How It Works (Architecture)](./docs/ARCHITECTURE.md): Plain-English overview plus technical reference for developers.
- [Changelog](./CHANGELOG.md): Full list of updates in each release.
- [Contributing](./CONTRIBUTING.md) & [Third-Party Notices](./THIRD_PARTY_NOTICES.md)

## Building from Source

Shared prerequisites: Rust (with the `wasm32-unknown-unknown` target), Node.js 22+, and `pnpm` 10+.

**Windows (MSVC Build Tools):**

```powershell
powershell -File tools/vendor-ffmpeg.ps1
cargo build -p motion-core --lib --target wasm32-unknown-unknown --release
cargo build -p render --lib --target wasm32-unknown-unknown --release
pnpm --dir ui install --frozen-lockfile
pnpm --dir ui build
Push-Location crates/app; pnpm dlx @tauri-apps/cli@2 build --bundles nsis msi; Pop-Location
```

**macOS (Apple Silicon):**

```bash
brew install ffmpeg
cargo build -p motion-core --lib --target wasm32-unknown-unknown --release
cargo build -p render --lib --target wasm32-unknown-unknown --release
pnpm --dir ui install --frozen-lockfile
pnpm --dir ui build
(cd crates/app && pnpm dlx @tauri-apps/cli@2 build --config tauri.macos.conf.json --bundles dmg app)
```

**Linux (Debian / Ubuntu):**

```bash
sudo apt-get install -y --no-install-recommends \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev patchelf ffmpeg pulseaudio-utils
cargo build -p motion-core --lib --target wasm32-unknown-unknown --release
cargo build -p render --lib --target wasm32-unknown-unknown --release
pnpm --dir ui install --frozen-lockfile
pnpm --dir ui build
(cd crates/app && NO_STRIP=true APPIMAGE_EXTRACT_AND_RUN=1 pnpm dlx @tauri-apps/cli@2 build --config tauri.linux.conf.json --bundles deb appimage rpm)
```

## License

Licensed under the GNU General Public License v3.0 (`GPL-3.0-only`). See [LICENSE](./LICENSE) and [SOURCE_OFFER.txt](./SOURCE_OFFER.txt).
