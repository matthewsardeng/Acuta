<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./docs/media/acuta-banner-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="./docs/media/acuta-banner-light.svg" />
    <img src="./docs/media/acuta-banner-light.svg" width="100%" alt="Acuta: Sharp screen recording, lossless when you zoom" />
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

## What Acuta Does

- **Smooth Windows screen recording**: Record your full screen, a single app window, or any custom area at up to your monitor's full refresh rate, with separate computer audio and microphone tracks.
- **Crisp zoom without blur**: Automatically zoom in on your clicks and typing, or add your own zoom moments. Acuta zooms into your full-resolution capture so text stays sharp instead of looking stretched or fuzzy.
- **Smooth mouse and easy editing**: Clean up shaky mouse movements, trim the start or end, cut out pauses or mistakes, and add clean backgrounds without ever overwriting your original recording.
- **Clean audio and fast export**: Remove background microphone noise with one toggle and export ready-to-share MP4, WebM, looping clips, or GIFs.
- **100% free, open-source, and offline**: No watermarks, no accounts, no cloud uploads, and no keystroke logging.

## Download & Install

1. Go to [GitHub Releases](https://github.com/matthewsardeng/acuta/releases/latest).
2. Download **`Acuta_1.0.1_x64-setup.exe`** (quick per-user installer) or **`Acuta_1.0.1_x64_en-US.msi`**.
3. Run the installer and launch **Acuta**. Everything needed to record and export is bundled.

*(Verification checksums are provided in `SHA256SUMS.txt` on the release page.)*

## Requirements

- Windows 10 (version 2004 or later) or Windows 11 (64-bit)
- Any modern graphics card (NVIDIA, Intel, or AMD recommended; automatic CPU fallback included)
- Microsoft Edge WebView2 (installed automatically if your PC does not have it yet)

## Guides & Docs

- [User Guide](./docs/USER_GUIDE.md): Step-by-step walkthrough for recording, editing, and exporting.
- [Keyboard Shortcuts](./docs/KEYBOARD_SHORTCUTS.md): Quick reference for recording and timeline controls.
- [Troubleshooting](./docs/TROUBLESHOOTING.md): Simple fixes for common Windows audio, HDR, and capture questions.
- [How It Works (Architecture)](./docs/ARCHITECTURE.md): Plain-English overview plus technical reference for developers.
- [Changelog](./CHANGELOG.md): Full list of updates in each release.
- [Contributing](./CONTRIBUTING.md) & [Third-Party Notices](./THIRD_PARTY_NOTICES.md)

## Building from Source

For developers who want to compile Acuta locally, you will need Rust (with the `wasm32-unknown-unknown` target), MSVC Build Tools, Node.js 22+, and `pnpm` 10+:

```powershell
powershell -File tools/vendor-ffmpeg.ps1
cargo build -p motion-core --lib --target wasm32-unknown-unknown --release
cargo build -p render --lib --target wasm32-unknown-unknown --release
pnpm --dir ui install
pnpm --dir ui build
Push-Location crates/app; pnpm dlx @tauri-apps/cli@2 build --bundles nsis msi; Pop-Location
```

## License

Licensed under the GNU General Public License v3.0 (`GPL-3.0-only`). See [LICENSE](./LICENSE) and [SOURCE_OFFER.txt](./SOURCE_OFFER.txt).
