<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./docs/media/acuta-banner-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="./docs/media/acuta-banner-light.svg" />
    <img src="./docs/media/acuta-banner-light.svg" width="100%" alt="Acuta: Sharp screen recording, lossless when you zoom for Windows, macOS, and Linux" />
  </picture>
</p>

<p align="center">
  <a href="https://github.com/matthewsardeng/acuta/releases/latest"><img src="https://img.shields.io/badge/Download-DC2626?style=flat&logo=github&logoColor=white" alt="Download Acuta" /></a>
  <a href="./docs/USER_GUIDE.md"><img src="https://img.shields.io/badge/User%20Guide-161616?style=flat&logo=readthedocs&logoColor=white" alt="User Guide" /></a>
  <a href="./docs/KEYBOARD_SHORTCUTS.md"><img src="https://img.shields.io/badge/Shortcuts-30363D?style=flat&logo=keyboard&logoColor=white" alt="Keyboard Shortcuts" /></a>
  <a href="./docs/ARCHITECTURE.md"><img src="https://img.shields.io/badge/Architecture-475569?style=flat&logo=rust&logoColor=white" alt="Architecture" /></a>
  <a href="./THIRD_PARTY_NOTICES.md"><img src="https://img.shields.io/badge/Notices-595854?style=flat&logo=opensourceinitiative&logoColor=white" alt="Third-Party Notices" /></a>
</p>

## Demo

https://github.com/user-attachments/assets/f3b56698-538d-4edd-aa56-728ff371dac7

## What Acuta does

- **Cross-platform screen recording:** Record your full screen, a single app window, or any custom region on Windows, macOS, and Linux with separate system audio and microphone tracks.
- **Crisp zoom without blur:** Zoom into your clicks and typing automatically, or place custom zoom moments. Acuta renders directly from your full-resolution capture so text stays sharp instead of looking stretched.
- **Smooth mouse and easy editing:** Soften shaky mouse movements, trim the start or end, cut dead pauses, and add clean backgrounds without overwriting your original recording.
- **Clean audio and fast export:** Remove background microphone noise with one toggle and export watermark-free MP4, WebM, looping clips, or GIFs.
- **Free, open-source, and offline:** No watermarks, no accounts, no cloud uploads, and no keystroke logging.

## Download and install

Visit [GitHub Releases](https://github.com/matthewsardeng/acuta/releases/latest) and pick the installer for your system:

- **Windows (x64):** `Acuta_*_x64-setup.exe` (recommended per-user installer) or `Acuta_*_x64_en-US.msi`.
- **macOS (Apple Silicon):** `Acuta_*_aarch64.dmg`. Drag **Acuta** to Applications, then grant Screen Recording and Microphone permission when prompted.
- **Linux (x64):** `acuta_*_amd64.deb`, `acuta_*.AppImage`, or `acuta-*.rpm`. Install `ffmpeg` and `pulseaudio-utils` (bundled dependencies in `.deb`/`.rpm`).

Checksums for every release artifact are published in `SHA256SUMS.txt`.

## Requirements

- **Windows:** Windows 10 (build 19041+) or Windows 11 (64-bit), modern GPU with CPU fallback, WebView2 Runtime (auto-installed).
- **macOS:** macOS 13 (Ventura) or later, FFmpeg (`brew install ffmpeg` when running from source).
- **Linux:** Modern X11 or Wayland desktop (Hyprland, Sway, GNOME, KDE), WebKitGTK 4.1, FFmpeg, PipeWire or PulseAudio (`pactl`, `parecord`), and `grim` on wlroots Wayland compositors.

## Guides and docs

- [User Guide](./docs/USER_GUIDE.md): Step-by-step walkthrough for recording, editing, and exporting.
- [Keyboard Shortcuts](./docs/KEYBOARD_SHORTCUTS.md): Quick reference for Windows, macOS, and Linux controls.
- [Troubleshooting](./docs/TROUBLESHOOTING.md): Practical fixes for audio, permissions, HDR, and capture issues.
- [Architecture](./docs/ARCHITECTURE.md): Plain-English overview plus technical reference for contributors.
- [Changelog](./CHANGELOG.md): Release history and updates.
- [Contributing](./CONTRIBUTING.md) and [Third-Party Notices](./THIRD_PARTY_NOTICES.md).

## Building from source

Install Rust (with the `wasm32-unknown-unknown` target), Node.js 22+, and `pnpm` 10+, then build for your platform:

**Windows (PowerShell):**
```powershell
powershell -File tools/vendor-ffmpeg.ps1
cargo build -p motion-core --lib --target wasm32-unknown-unknown --release
cargo build -p render --lib --target wasm32-unknown-unknown --release
pnpm --dir ui install && pnpm --dir ui build
Push-Location crates/app; pnpm dlx @tauri-apps/cli@2 build --bundles nsis msi; Pop-Location
```

**macOS:**
```bash
brew install ffmpeg
cargo build -p motion-core --lib --target wasm32-unknown-unknown --release
cargo build -p render --lib --target wasm32-unknown-unknown --release
pnpm --dir ui install && pnpm --dir ui build
(cd crates/app && pnpm dlx @tauri-apps/cli@2 build --config tauri.macos.conf.json --bundles dmg app)
```

**Linux (Debian / Ubuntu):**
```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf ffmpeg pulseaudio-utils
cargo build -p motion-core --lib --target wasm32-unknown-unknown --release
cargo build -p render --lib --target wasm32-unknown-unknown --release
pnpm --dir ui install && pnpm --dir ui build
(cd crates/app && pnpm dlx @tauri-apps/cli@2 build --config tauri.linux.conf.json --bundles deb appimage rpm)
```

## License

Licensed under the GNU General Public License v3.0 (`GPL-3.0-only`). See [LICENSE](./LICENSE) and [SOURCE_OFFER.txt](./SOURCE_OFFER.txt).
