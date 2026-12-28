# Acuta Troubleshooting & Common Questions

Quick, plain-English answers for common Windows, macOS, and Linux recording issues.

---

## 1. Colors look washed out or too bright on an HDR monitor

**Why it happens:** Acuta currently records in standard color (SDR). When HDR is turned on, your OS automatically tone-maps HDR to SDR during recording, which can make colors look slightly brighter or flatter.

**How to fix it (Windows):**
- Open **Windows Settings > System > Display > HDR** and adjust the **SDR content brightness** slider (around 30% to 50% usually looks best).
- For exact colors in tutorials or demos, you can quickly turn HDR off before recording with `Win+Alt+B`.

---

## 2. A browser tab or video app records as a black screen

**Why it happens:** Streaming services (like Netflix, Disney+, or Prime Video) and some protected apps use Windows copy protection (DRM) that blocks all screen recorders from capturing them. Acuta respects these Windows rules and cannot bypass them.

*(Note: Acuta also uses OS capture exclusion, Windows `WDA_EXCLUDEFROMCAPTURE` and macOS `NSWindow` sharing type, on its own **Recording Pill** so your timer and Stop button stay hidden from your video.)*

**How to fix it:**
- If a regular browser window shows up black because you have a streaming tab open in the same window, drag the tab you want to record into a separate browser window.

---

## 3. Mouse clicks stop tracking over Administrator apps (Windows)

**Why it happens:** Windows blocks regular apps from reading mouse clicks inside programs running as Administrator (such as Task Manager, Registry Editor, or an elevated terminal). Your video still records normally, but smooth cursor and auto-zoom cannot see clicks inside that window.

**How to fix it:**
- Quit Acuta from the system tray, then right-click **Acuta** and choose **Run as administrator** when you need to record Administrator windows.
- Note: Windows security popups (UAC prompts that dim the whole screen) cannot be recorded by any standard app; recording continues automatically once you close the popup.

---

## 4. My microphone is missing or permissions are blocked

**How to fix it:**
1. Click the small down-arrow next to the **Microphone** icon on the Capture Bar and make sure the right microphone is selected (and not muted).
2. **Windows:** Open **Settings > Privacy & security > Microphone** (or click **Mic Settings** in Acuta's setup banner) and turn on **Microphone access** and **Let desktop apps access your microphone**.
   **macOS:** Open **System Settings > Privacy & Security > Microphone** and **Screen Recording** and enable **Acuta**. Also confirm FFmpeg is installed (`brew install ffmpeg`).
   **Linux:** Confirm `ffmpeg` and `pulseaudio-utils` are installed, and verify your PipeWire or PulseAudio input is unmuted (`pactl list short sources`). On Wayland sessions, install `grim` for screen capture.
3. **Windows exclusive mode:** If another audio app (like a DAW or voice chat app) has locked your microphone in "exclusive mode", open Windows **Sound Settings > More sound settings > Recording > Properties > Advanced** and uncheck **Allow applications to take exclusive control of this device**.

---

## 5. Recording feels choppy or shows a frame-rate warning

**Why it happens:** Recording at very high resolutions and refresh rates (like 4K at 165 Hz or 240 Hz) can overload your graphics card's video encoder.

**How to fix it:**
- Click the **Cap to N Hz** suggestion on the Capture Bar warning, or click the **FPS** button and pick `60 Hz` or `120 Hz`.
- Press `Ctrl+Shift+D` while recording to check if any frames are being dropped.
- If you recently updated your graphics drivers and want Acuta to re-test your GPU, delete `%LOCALAPPDATA%\Acuta\encoder_profile.json` (Windows), `~/Library/Caches/Acuta/encoder_profile.json` (macOS), or `~/.cache/acuta/encoder_profile.json` (Linux) and restart Acuta.

---

## 6. Why does a "Generating preview proxy" message appear?

If you record in **Pristine (4:4:4)** quality or a format your PC's browser engine cannot decode directly for live scrubbing, Acuta automatically creates a lightweight preview copy in the background so the editor stays smooth at 60 fps.

**Your final export always uses the original full-quality recording**, never the preview copy.

---

## 7. Why is there a yellow border when recording a Window on Windows 10?

- On **Windows 11**, all recording modes (Display, Window, and Region) are completely borderless.
- On **Windows 10**, **Display** and **Region** recording have no border, but Windows 10 itself forces a yellow border around single **Window** captures.

**Workaround on Windows 10:** Use **Display** or **Region** capture instead of **Window** capture to avoid the yellow border.

---

## 8. My recording shortcut (`Ctrl+Shift+R` / `Cmd+Shift+R`) doesn't work

Another app on your computer is likely already using `Ctrl+Shift+R` (`Cmd+Shift+R` on macOS). Open the **Settings (`⚙`)** menu on the Capture Bar, click the **Start / Stop** shortcut button, and press a different key combination (for example `Ctrl+Alt+R`).

---

## 9. Low disk space or recovering after a crash

- Acuta warns you when your drive has less than **2 GB** (or ~10 minutes) of free space left, and stops safely if space drops below **512 MB** so your recording never gets corrupted.
- If your computer ever loses power mid-recording, open your recordings folder (`%USERPROFILE%\Videos\Acuta\` on Windows, `~/Movies/Acuta/` on macOS, or `~/Videos/Acuta/` on Linux) and look for the latest `rec_*` folder. Acuta saves video in crash-safe chunks every second, so you can open that recording right in the Acuta editor and recover what was captured.
