<p align="center">
  <img src="./docs/media/acuta-banner.png" width="100%" alt="Acuta: sharp screen recording, lossless when you zoom" />
</p>

<p align="center">
  <a href="https://github.com/matthewsardeng/acuta/releases/latest"><img src="https://img.shields.io/badge/Download-DC2626?style=flat&logo=github&logoColor=white" alt="Download Acuta" /></a>
  <a href="./docs/USER_GUIDE.md"><img src="https://img.shields.io/badge/User%20Guide-161616?style=flat&logo=readthedocs&logoColor=white" alt="User Guide" /></a>
  <a href="./docs/KEYBOARD_SHORTCUTS.md"><img src="https://img.shields.io/badge/Shortcuts-30363D?style=flat" alt="Keyboard Shortcuts" /></a>
  <a href="./docs/ARCHITECTURE.md"><img src="https://img.shields.io/badge/Architecture-475569?style=flat&logo=rust&logoColor=white" alt="Architecture" /></a>
  <a href="./THIRD_PARTY_NOTICES.md"><img src="https://img.shields.io/badge/Notices-595854?style=flat&logo=opensourceinitiative&logoColor=white" alt="Third-Party Notices" /></a>
</p>

## Preview

https://github.com/user-attachments/assets/172478ef-04f1-4e86-82fc-1bd6ea194813

## What Acuta does

- **Smooth screen recording:** Capture your full screen, one window, or a custom area on Windows, macOS, and Linux at full refresh rate with separate system and mic tracks.
- **Crisp zoom without blur:** Zoom into clicks and typing automatically (or add custom zooms) against the full-resolution capture so text stays sharp.
- **Easy editing:** Smooth shaky mouse paths, trim pauses or mistakes, and add clean backgrounds without overwriting your original recording.
- **Clean audio and export:** Remove mic background noise in one toggle and export MP4, WebM, looping clips, or GIFs.
- **Free and offline:** No watermarks, no accounts, no cloud uploads, and no keystroke logging.

## Download and install

Grab `v2.0.0` from [GitHub Releases](https://github.com/matthewsardeng/acuta/releases/latest) (checksums in `SHA256SUMS.txt`):

<table>
  <thead>
    <tr>
      <th width="240" align="left">Platform</th>
      <th width="360" align="left">Packages</th>
      <th width="660" align="left">Notes</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>Windows (x64)</strong></td>
      <td><code>Acuta_2.0.0_x64-setup.exe</code>, <code>.msi</code></td>
      <td>FFmpeg and WebView2 bundled or auto-installed</td>
    </tr>
    <tr>
      <td><strong>macOS (Apple Silicon)</strong></td>
      <td><code>Acuta_2.0.0_aarch64.dmg</code></td>
      <td>Run <code>brew install ffmpeg</code>; grant Screen Recording and Mic</td>
    </tr>
    <tr>
      <td><strong>Linux (x64)</strong></td>
      <td><code>.deb</code>, <code>.rpm</code>, <code>.AppImage</code></td>
      <td>Requires <code>ffmpeg</code>, <code>pulseaudio-utils</code>, and <code>grim</code> (Wayland)</td>
    </tr>
  </tbody>
</table>

## Requirements

- **Windows:** Windows 10 (2004+) or Windows 11 (64-bit), modern GPU (CPU fallback included), WebView2.
- **macOS:** macOS 13+ on Apple Silicon (`arm64`), FFmpeg via Homebrew, Screen Recording and Microphone permissions.
- **Linux:** 64-bit X11 or Wayland, `ffmpeg`, PipeWire or PulseAudio with `pulseaudio-utils`, WebKitGTK 4.1, and `grim` on Wayland.

## Guides

- **User guide:** Recording, editing, and exporting walkthrough ([docs/USER_GUIDE.md](./docs/USER_GUIDE.md)).
- **Keyboard shortcuts:** Quick reference for controls ([docs/KEYBOARD_SHORTCUTS.md](./docs/KEYBOARD_SHORTCUTS.md)).
- **Troubleshooting:** Common audio, HDR, and capture fixes ([docs/TROUBLESHOOTING.md](./docs/TROUBLESHOOTING.md)).
- **Architecture:** Plain-English overview and technical reference ([docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)).
- **Project files:** [CHANGELOG.md](./CHANGELOG.md), [CONTRIBUTING.md](./CONTRIBUTING.md), [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md).

<details>
<summary>Building from source (Windows, macOS, Linux)</summary>

Shared prerequisites: Rust (with `wasm32-unknown-unknown`), Node.js 22+, and `pnpm` 10+.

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

</details>

## License

Licensed under `GPL-3.0-or-later`. See [LICENSE](./LICENSE).
