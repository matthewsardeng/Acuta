# Acuta User Guide

This guide walks you through installing, recording, editing, and exporting videos with **Acuta** on Windows, macOS, and Linux.

- Want keyboard shortcuts? See [Keyboard Shortcuts](./KEYBOARD_SHORTCUTS.md).
- Running into an issue? See [Troubleshooting](./TROUBLESHOOTING.md).

---

## 1. Installing & Updating Acuta

Download the latest release for your operating system from [GitHub Releases](https://github.com/matthewsardeng/acuta/releases/latest):

- **Windows (x64):** **`.exe` installer (recommended)** for a quick per-user install, or **`.msi` installer** for standard Windows Installer deployment. Both bundle FFmpeg and install the Microsoft WebView2 runtime if your PC does not have it yet.
- **macOS (Apple Silicon):** **`.dmg` disk image**. Drag **Acuta** to Applications, install FFmpeg (`brew install ffmpeg`), and grant **Screen Recording** and **Microphone** permissions in System Settings.
- **Linux (x64):** **`.deb`** (Debian/Ubuntu), **`.rpm`** (Fedora/openSUSE), or portable **`.AppImage`**. Install `ffmpeg` and `pulseaudio-utils` (declared as package dependencies on `.deb` and `.rpm`). Wayland capture also uses `grim`.

### First-Time Setup

The first time you open Acuta, a short setup banner appears below the floating bar:

- **Windows:** Shows how many microphones are detected (with a quick **Mic Settings** button) and notes that tracking mouse clicks inside Administrator apps requires running Acuta as Administrator.
- **macOS:** Shows microphone status and whether **Screen Recording** permission is granted in System Settings.
- **Linux:** Shows microphone status (PipeWire/PulseAudio) and whether `ffmpeg` is available for local capture and export.
- **Privacy:** Confirms that Acuta works completely offline on your computer.

Click **Got it** to dismiss the banner.

### Checking for Updates

Right-click the Acuta icon in your system tray (Windows/Linux) or menu bar (macOS) and click **Check for Updates...**.

---

## 2. Recording Your Screen

### Moving the Floating Bar

You can drag the Acuta bar anywhere on your screen:

- Grab the **6-dot handle** on the left side of the bar,
- Drag from the **resolution/disk info pill** underneath the bar, or
- Click and drag anywhere on the bar (moving more than a few pixels drags the window instead of clicking a button).

### Choosing What to Record

1. **Display:** Records your entire monitor. Click **Display** to pick which screen to record if you have multiple monitors.
2. **Window:** Records one specific app window. Click **Window** to choose from your open apps.
3. **Region:** Lets you draw a box over any part of your screen. You can drag the edges or corners to resize it, move it around, and click **Confirm** (or press `Enter`).

### Audio Settings

- **Microphone icon:** Click to mute/unmute your mic. Click the small down-arrow next to it to pick which microphone to use.
- **Speaker icon:** Click to mute/unmute your computer sound (music, app sounds, calls). Click the small down-arrow next to it to pick which playback device to record.

Your microphone and computer sound are saved as separate tracks, so you can adjust their volume or mute either one later in the editor.

### Frame Rate & Settings

- **FPS button (e.g., `60 Hz`, `144 Hz`, `165 Hz`):** Defaults to your monitor's refresh rate. If your PC's graphics card cannot keep up at a very high resolution and refresh rate, Acuta shows a small warning dot and suggests a smoother frame rate cap.
- **Settings gear (`⚙`):** Opens a small menu where you can change:
  - **Countdown:** `0s`, `3s`, or `5s` before recording starts.
  - **Quality:** **Standard** (fast, small files, works everywhere) or **Pristine** (extra-sharp text for close-up tutorials).
  - **Keyboard Shortcuts:** Click either shortcut button and press your preferred key combo to change your Start/Stop (`Ctrl+Shift+R` / `Cmd+Shift+R`) or Pause/Resume hotkey.

### While Recording

When you click **Record** (or press `Ctrl+Shift+R` / `Cmd+Shift+R`), the bar shrinks into a compact **Recording Pill**:

- **Hidden from your video:** Acuta hides the Recording Pill from your captured video automatically on Windows and macOS, so it stays out of your recording.
- **Pause / Resume:** Pause whenever you need a break and resume into the same recording.
- **Stats (`Ctrl+Shift+D` / `Cmd+Shift+D`):** Optional live counter showing frame rate and dropped frames.
- **Stop:** Saves your recording safely and lets you open it right away in the editor.

### System Tray / Menu Bar Quick Menu

- **Left-click** the Acuta tray icon to show or hide the Capture Bar.
- **Right-click** the tray icon to Start/Stop, Pause/Resume, toggle Stats, check for updates, or quit Acuta.

---

## 3. Editing Your Recording

Click **Open in Editor** after recording (or click **Editor** on the Capture Bar anytime) to edit your video.

**Your original recording is never overwritten.** Every trim, cut, zoom, and audio change is saved separately in a project file, autosaves automatically, and supports full Undo (`Ctrl+Z` / `Cmd+Z`) and Redo (`Ctrl+Y` / `Cmd+Shift+Z`).

### Trimming & Cutting Mistakes

- **Trim the start or end:** Drag the left or right handle on the timeline (or press `[` and `]` at the playhead).
- **Cut out pauses or mistakes in the middle:** Click **Cut** (or press `X`), drag over the part you want to remove, and click **Delete Cut**. Acuta skips right over that section during playback and export.
- **Change your mind?** Click **Restore** on any cut section, or click **Reset trim & cuts** in the right panel.
- **Snap (`S`):** Keeps your playhead and cuts snapping cleanly to clicks and zoom edges.

### Smoothing Your Mouse Cursor

Select **Cursor** in the timeline bar to customize how your mouse looks:

- **Smoothness slider:** Removes shaky hand jitter so your mouse glides smoothly from click to click without lagging behind your video.
- **Size & style:** Resize your cursor, hide it automatically when it sits still, or add subtle click ripples whenever you click.

### Zooming In Without Blur

Select **Clip** in the timeline bar to turn **Auto-Zoom** on or off, or click **+ Zoom** (press `Z`) to add a zoom moment anywhere:

- **Auto-Zoom:** Automatically zooms in when you click or type. You can adjust any zoom block on the timeline, change how far it zooms in, or delete it.
- **Follow cursor or Fixed area:** Choose whether the camera gently follows your mouse or stays locked on one area of the screen.

#### Why Acuta Zoom Stays Sharp

Most screen recorders zoom in by stretching a 1080p video, which makes text look fuzzy. Acuta zooms directly into your full-resolution recording before exporting:

| Your Monitor | Export Size | Sharp Zoom Limit |
|---|---|---|
| 4K (`3840x2160`) | 1080p (`1920x1080`) | Sharp up to **2.00x** |
| 1440p (`2560x1440`) | 1080p (`1920x1080`) | Sharp up to **1.33x** |
| 1080p (`1920x1080`) | 1080p (`1920x1080`) | Sharp at **1.00x** |

By default, Acuta keeps auto-zoom within your screen's sharp limit. If you want to zoom in even closer, turn on **Allow upscaling beyond sharp limit** in the Clip panel.

### Framing & Backgrounds

Select **Frame** in the timeline bar to polish the look of your video:

- Add a solid color, gradient, or custom image background.
- Adjust padding around the screen, rounded corners, and drop shadow.

### Cleaning Up Audio

Select **Audio** in the timeline bar to:

- Adjust the volume or mute **System Audio** and **Microphone** separately.
- Turn on **Denoise mic** to automatically remove background fan noise, room hum, and static from your microphone when you export.

---

## 4. Exporting Your Video

Click **Export** (or press `Ctrl+E` / `Cmd+E`) to save your finished video.

| Preset | Best For |
|---|---|
| **Web MP4** | Sharing anywhere (YouTube, Discord, Slack, browsers, phones) |
| **High MP4** | Smaller file size with high detail (HEVC / AV1) |
| **Pristine 4:4:4** | Maximum text sharpness for code and UI tutorials |
| **WebM (VP9 / AV1)** | Lightweight web embeds |
| **Web Loop (MP4 / WebM)** | Smooth, crisp looping clips (better quality than GIF, no sound) |
| **GIF** | Websites or chats that only accept `.gif` files |

- **Recommended resolution:** Acuta highlights the best resolution to keep your zooms sharp.
- **Keep working while exporting:** Exports run in the background, so you can close the export window and keep editing.
- **Find your file:** Click **Open Folder** when the export finishes to jump straight to your saved video.

---

## 5. Where Your Files Are Saved

By default, Acuta saves everything in your user videos folder:

- **Windows:** `%USERPROFILE%\Videos\Acuta\`
- **macOS:** `~/Movies/Acuta/`
- **Linux:** `~/Videos/Acuta/` (or `$XDG_VIDEOS_DIR/Acuta/`)

Inside that folder:

- `rec_YYYY-MM-DD_HHMMSS/` - Your original untouched recordings
- `projects/` - Your saved edits
- `exports/` - Your finished videos and GIFs

If your computer ever crashes or loses power during a recording, Acuta saves video in short chunks every second so your recording up to that moment stays recoverable.

---

## 6. Privacy

- **100% offline:** Acuta does not send analytics, usage data, or recordings to any server.
- **No keylogger:** Acuta never records the words or keys you type.
- **Optional updates only:** The only time Acuta connects to the internet is if you click **Check for Updates...**.
