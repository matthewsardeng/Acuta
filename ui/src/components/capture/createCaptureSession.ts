import {
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  onMount,
} from "solid-js";
import {
  PREVIEW_FALLBACK_SOURCES,
  invokeCommand,
  isTauriRuntime,
  listenEvent,
} from "../../ipc";
import type {
  AppSettings,
  CaptureSourcesSnapshot,
  CompletedRecording,
  DisplayInfo,
  EncoderProfileSummary,
  FirstRunGuidance,
  PreflightReport,
  RecordingStatusPayload,
  RectPx,
  SettingsResponse,
  StartTargetRequest,
  UpdateCheckResult,
  WindowInfo,
} from "../../ipc";
import { applyThemePreference } from "../../styles/theme";
import {
  buildFpsOptions,
  formatHz,
  rateToHz,
  resolveAudioDeviceLabel,
} from "../../recordingModel";

export type TargetKind = "display" | "window" | "region";
export type ActivePopover =
  | "none"
  | "display"
  | "window"
  | "mic"
  | "speaker"
  | "fps"
  | "settings";
export type QualityMode = "standard" | "pristine";
export type EditingHotkeySlot = "none" | "record" | "pause" | "zoom_mark";

export function createCaptureSession() {
  const tauri = isTauriRuntime();

  const [sources, setSources] = createSignal<CaptureSourcesSnapshot>(
    PREVIEW_FALLBACK_SOURCES,
  );
  const [targetKind, setTargetKind] = createSignal<TargetKind>("display");
  const [selectedDisplayId, setSelectedDisplayId] = createSignal<string>(
    PREVIEW_FALLBACK_SOURCES.displays[0].id,
  );
  const [selectedWindowHwnd, setSelectedWindowHwnd] = createSignal<
    number | null
  >(PREVIEW_FALLBACK_SOURCES.windows[0]?.hwnd ?? null);
  const [selectedRegion, setSelectedRegion] = createSignal<RectPx | null>(null);

  const [micEnabled, setMicEnabled] = createSignal(true);
  const [systemEnabled, setSystemEnabled] = createSignal(true);
  const [qualityMode, setQualityMode] = createSignal<QualityMode>("standard");
  const [fpsCap, setFpsCap] = createSignal<number | null>(null);

  const [settings, setSettings] = createSignal<AppSettings>({
    global_hotkey: "Ctrl+Shift+R",
    pause_hotkey: "Ctrl+Shift+P",
    zoom_mark_hotkey: "Ctrl+Alt+Z",
    theme: "system",
    countdown_seconds: 0,
    recordings_dir: "",
    show_debug_stats: false,
    first_run_completed: !tauri,
    mic_device_id: null,
    system_device_id: null,
  });
  const [settingsLoaded, setSettingsLoaded] = createSignal(!tauri);
  const [firstRunGuidance, setFirstRunGuidance] =
    createSignal<FirstRunGuidance | null>(null);
  const [updateNotice, setUpdateNotice] = createSignal<string | null>(null);
  const [hotkeyError, setHotkeyError] = createSignal<string | null>(null);
  const [editingHotkey, setEditingHotkey] =
    createSignal<EditingHotkeySlot>("none");

  const [encoderProfile, setEncoderProfile] =
    createSignal<EncoderProfileSummary | null>(null);
  const [preflight, setPreflight] = createSignal<PreflightReport | null>(null);
  const [activePopover, setActivePopover] = createSignal<ActivePopover>("none");
  const [countdownRemaining, setCountdownRemaining] = createSignal<
    number | null
  >(null);
  const [errorMsg, setErrorMsg] = createSignal<string | null>(null);
  const [lastCompleted, setLastCompleted] =
    createSignal<CompletedRecording | null>(null);
  const [starting, setStarting] = createSignal(false);

  const [previewOverlayOpen, setPreviewOverlayOpen] = createSignal(false);
  const [previewRecording, setPreviewRecording] =
    createSignal<RecordingStatusPayload | null>(null);

  let previewTimerId: ReturnType<typeof setInterval> | undefined;
  let countdownTimerId: ReturnType<typeof setInterval> | undefined;
  let prevNonRegionTargetKind: Exclude<TargetKind, "region"> = "display";

  const selectedMicDeviceId = createMemo<string | null>(
    () => settings().mic_device_id ?? null,
  );
  const selectedSystemDeviceId = createMemo<string | null>(
    () => settings().system_device_id ?? null,
  );

  const selectedDisplay = createMemo<DisplayInfo | undefined>(() => {
    const list = sources().displays;
    return list.find((d) => d.id === selectedDisplayId()) ?? list[0];
  });

  const selectedWindow = createMemo<WindowInfo | undefined>(() => {
    const hwnd = selectedWindowHwnd();
    const list = sources().windows;
    return list.find((w) => w.hwnd === hwnd) ?? list[0];
  });

  const nativeHz = createMemo<number>(() => {
    const d = selectedDisplay();
    return d ? rateToHz(d.refresh_hz) : 60;
  });

  const fpsOptions = createMemo(() => buildFpsOptions(selectedDisplay()));

  const activeDimensions = createMemo<{ width: number; height: number }>(() => {
    const kind = targetKind();
    if (kind === "window") {
      const w = selectedWindow();
      if (w) {
        return { width: w.bounds_px.width, height: w.bounds_px.height };
      }
    } else if (kind === "region") {
      const r = selectedRegion();
      if (r) {
        return { width: r.width, height: r.height };
      }
    }
    const d = selectedDisplay();
    return d
      ? { width: d.bounds_px.width, height: d.bounds_px.height }
      : { width: 1920, height: 1080 };
  });

  const currentTargetRequest = createMemo<StartTargetRequest | null>(() => {
    const kind = targetKind();
    if (kind === "display") {
      const d = selectedDisplay();
      return d ? { kind: "display", display_id: d.id } : null;
    }
    if (kind === "window") {
      const w = selectedWindow();
      return w ? { kind: "window", hwnd: w.hwnd } : null;
    }
    const r = selectedRegion();
    return r ? { kind: "region", rect_px: r } : null;
  });

  const currentCapturePrefs = createMemo(() => ({
    target: currentTargetRequest(),
    fps_cap: fpsCap(),
    record_mic: micEnabled(),
    record_system: systemEnabled(),
    quality_mode: qualityMode(),
  }));

  const activeMicLabel = createMemo(() =>
    resolveAudioDeviceLabel(sources().mic_devices, selectedMicDeviceId()),
  );

  const activeSystemLabel = createMemo(() =>
    resolveAudioDeviceLabel(sources().system_devices, selectedSystemDeviceId()),
  );

  const micDeviceDisconnected = createMemo(() => {
    const id = selectedMicDeviceId();
    return Boolean(id) && !sources().mic_devices.some((d) => d.id === id);
  });

  const systemDeviceDisconnected = createMemo(() => {
    const id = selectedSystemDeviceId();
    return Boolean(id) && !sources().system_devices.some((d) => d.id === id);
  });

  const micAttention = createMemo(
    () =>
      micEnabled() &&
      (micDeviceDisconnected() || sources().mic_devices.length === 0),
  );

  const systemAttention = createMemo(
    () =>
      systemEnabled() &&
      (systemDeviceDisconnected() || sources().system_devices.length === 0),
  );

  const pristineDisabled = createMemo(
    () =>
      Boolean(encoderProfile()?.ready) && !encoderProfile()?.pristine_available,
  );

  const throughputWarning = createMemo(
    () => preflight()?.throughput && !preflight()?.throughput?.sustainable,
  );

  const displayedFpsLabel = createMemo(() => {
    const cap = fpsCap();
    return cap !== null ? formatHz(cap) : formatHz(nativeHz());
  });

  const togglePopover = (next: Exclude<ActivePopover, "none">) => {
    setEditingHotkey("none");
    setActivePopover((curr) => (curr === next ? "none" : next));
  };

  const refreshSources = async () => {
    if (!tauri) {
      return;
    }
    try {
      const snap = await invokeCommand<CaptureSourcesSnapshot>(
        "list_capture_sources",
      );
      setSources(snap);
      if (
        snap.displays.length > 0 &&
        !snap.displays.some((d) => d.id === selectedDisplayId())
      ) {
        setSelectedDisplayId(snap.displays[0].id);
      }
      if (snap.windows.length === 0) {
        setSelectedWindowHwnd(null);
      } else if (!snap.windows.some((w) => w.hwnd === selectedWindowHwnd())) {
        setSelectedWindowHwnd(snap.windows[0].hwnd);
      }
    } catch (error) {
      setErrorMsg(String(error));
    }
  };

  const refreshPreflight = async () => {
    if (!tauri) {
      return;
    }
    const target = currentTargetRequest();
    if (!target) {
      setPreflight(null);
      return;
    }
    try {
      const report = await invokeCommand<PreflightReport>("check_preflight", {
        req: {
          target,
          fps_cap: fpsCap(),
          record_mic: micEnabled(),
          record_system: systemEnabled(),
          quality_mode: qualityMode(),
        },
      });
      setPreflight(report);
    } catch {
      /* preflight check is advisory */
    }
  };

  const cancelCountdown = () => {
    if (countdownTimerId !== undefined) {
      clearInterval(countdownTimerId);
      countdownTimerId = undefined;
    }
    setCountdownRemaining(null);
  };

  const launchRegionOverlay = async () => {
    const currKind = targetKind();
    if (currKind !== "region") {
      prevNonRegionTargetKind = currKind;
    }
    setTargetKind("region");
    setEditingHotkey("none");
    setActivePopover("none");
    if (!tauri) {
      setPreviewOverlayOpen(true);
      return;
    }
    try {
      await invokeCommand("open_region_overlay", {
        displayId: selectedDisplay()?.id ?? null,
        initialRectPx: selectedRegion(),
      });
    } catch (error) {
      if (!selectedRegion()) {
        setTargetKind(prevNonRegionTargetKind);
      }
      setErrorMsg(String(error));
    }
  };

  const completePreviewRegion = (rect: RectPx | null) => {
    setPreviewOverlayOpen(false);
    if (rect) {
      setSelectedRegion(rect);
    } else if (!selectedRegion()) {
      setTargetKind(prevNonRegionTargetKind);
    }
  };

  const togglePreviewPause = () => {
    setPreviewRecording((curr) =>
      curr
        ? {
            ...curr,
            phase: curr.phase === "paused" ? "recording" : "paused",
            segment_count:
              curr.phase === "paused"
                ? curr.segment_count + 1
                : curr.segment_count,
          }
        : curr,
    );
  };

  const stopPreviewRecording = () => {
    if (previewTimerId !== undefined) {
      clearInterval(previewTimerId);
      previewTimerId = undefined;
    }
    setPreviewRecording(null);
  };

  const executeStartRecording = async () => {
    let target = currentTargetRequest();
    if (!target) {
      if (targetKind() === "region") {
        void launchRegionOverlay();
        return;
      }
      if (targetKind() === "window") {
        await refreshSources();
        target = currentTargetRequest();
        if (!target) {
          setErrorMsg(
            "No capturable window is open. Open an app window or switch to Display.",
          );
          return;
        }
      } else {
        return;
      }
    }
    setErrorMsg(null);
    setEditingHotkey("none");
    setActivePopover("none");

    if (!tauri) {
      const targetFps = fpsCap() ?? nativeHz();
      setPreviewRecording({
        phase: "recording",
        elapsed_ms: 0,
        segment_count: 1,
        diagnostics: {
          delivered_fps: targetFps,
          target_fps: targetFps,
          encode_latency_ms: 1.6,
          avg_encode_latency_ms: 1.6,
          p95_encode_latency_ms: 2.3,
          max_encode_latency_ms: 2.8,
          frames_received: 0,
          frames_encoded: 0,
          capture_dropped_frames: 0,
          encoder_dropped_frames: 0,
          total_dropped_frames: 0,
          fragments_flushed: 0,
          bytes_written: 0,
          backend: "hevc_nvenc",
          zero_copy_d3d11: true,
        },
      });
      previewTimerId = setInterval(() => {
        setPreviewRecording((curr) => {
          if (!curr || curr.phase !== "recording") {
            return curr;
          }
          const elapsed_ms = curr.elapsed_ms + 250;
          const prev = curr.diagnostics;
          const stepFrames = Math.max(1, Math.round(targetFps * 0.25));
          const encoded = (prev?.frames_encoded ?? 0) + stepFrames;
          return {
            ...curr,
            elapsed_ms,
            diagnostics: prev
              ? {
                  ...prev,
                  frames_received: encoded,
                  frames_encoded: encoded,
                  fragments_flushed: Math.floor(elapsed_ms / 500),
                }
              : prev,
          };
        });
      }, 250);
      return;
    }

    setStarting(true);
    try {
      await invokeCommand("start_recording", {
        req: {
          target,
          fps_cap: fpsCap(),
          record_mic: micEnabled(),
          record_system: systemEnabled(),
          mic_device_id: selectedMicDeviceId(),
          system_device_id: selectedSystemDeviceId(),
          quality_mode: qualityMode(),
        },
      });
      setLastCompleted(null);
    } catch (error) {
      setErrorMsg(String(error));
      if (target.kind === "window") {
        void refreshSources();
        void refreshPreflight();
      }
    } finally {
      setStarting(false);
    }
  };

  const triggerRecord = () => {
    if (starting() || preflight()?.can_start === false) {
      return;
    }
    if (countdownRemaining() !== null) {
      cancelCountdown();
      return;
    }
    if (targetKind() === "region" && !selectedRegion()) {
      void launchRegionOverlay();
      return;
    }

    const secs = settings().countdown_seconds;
    if (secs <= 0) {
      void executeStartRecording();
      return;
    }

    setEditingHotkey("none");
    setActivePopover("none");
    setCountdownRemaining(secs);
    countdownTimerId = setInterval(() => {
      const next = (countdownRemaining() ?? 1) - 1;
      if (next <= 0) {
        cancelCountdown();
        void executeStartRecording();
      } else {
        setCountdownRemaining(next);
      }
    }, 1000);
  };

  createEffect(() => {
    applyThemePreference(settings().theme ?? "system");
  });

  const saveSettings = async (patch: Partial<AppSettings>) => {
    const next: AppSettings = {
      ...settings(),
      capture_prefs: currentCapturePrefs(),
      ...patch,
    };
    setSettings(next);
    if (!tauri) {
      return;
    }
    try {
      const resp = await invokeCommand<SettingsResponse>("update_settings", {
        next,
      });
      setSettings(resp.settings);
      setHotkeyError(resp.hotkey_error ?? null);
    } catch (error) {
      setHotkeyError(String(error));
    }
  };

  const selectMicDevice = (deviceId: string | null) => {
    setMicEnabled(true);
    void saveSettings({ mic_device_id: deviceId });
  };

  const selectSystemDevice = (deviceId: string | null) => {
    setSystemEnabled(true);
    void saveSettings({ system_device_id: deviceId });
  };

  const openRecordingFolder = async (folder: string) => {
    if (!tauri) {
      return;
    }
    await invokeCommand("reveal_recording_folder", { path: folder }).catch(
      (error: unknown) => setErrorMsg(String(error)),
    );
  };

  const openDebugViewer = async (folder?: string) => {
    if (!tauri) {
      window.open("/?view=debug-viewer", "_blank", "noopener");
      return;
    }
    await invokeCommand("open_telemetry_debug_viewer", {
      folder: folder ?? null,
    }).catch((error: unknown) => setErrorMsg(String(error)));
  };

  const openEditor = async (folder?: string) => {
    if (!tauri) {
      window.open("/?view=editor", "_blank", "noopener");
      return;
    }
    await invokeCommand("open_editor_window", {
      recordingFolder: folder ?? null,
    }).catch((error: unknown) => setErrorMsg(String(error)));
  };

  const openWindowsMicSettings = () => {
    if (!tauri) {
      return;
    }
    void invokeCommand("open_windows_mic_settings").catch((error: unknown) =>
      setErrorMsg(String(error)),
    );
  };

  const dismissFirstRunGuidance = () => {
    setSettings((curr) => ({ ...curr, first_run_completed: true }));
    if (tauri) {
      void invokeCommand("dismiss_first_run_guidance").catch(() => {
        /* best-effort persistence */
      });
    }
  };

  const minimizeWindow = () => {
    if (tauri) {
      void invokeCommand("minimize_capture_window").catch(() => {
        /* ignore window minimize failures */
      });
    }
  };

  const closeCaptureBar = () => {
    if (tauri) {
      void invokeCommand("close_capture_window").catch(() => {
        /* ignore close command failures */
      });
    }
  };

  const quitApp = () => {
    if (tauri) {
      void invokeCommand("quit_app").catch(() => {
        /* ignore quit command failures */
      });
    }
  };

  createEffect(() => {
    if (!tauri || !settingsLoaded()) {
      return;
    }
    const prefs = currentCapturePrefs();
    void invokeCommand("update_capture_preferences", { prefs }).catch(() => {
      /* preferences persist best-effort */
    });
  });

  createEffect(() => {
    void targetKind();
    void selectedDisplayId();
    void selectedWindowHwnd();
    void selectedRegion();
    void fpsCap();
    void micEnabled();
    void systemEnabled();
    void qualityMode();
    void encoderProfile();
    void refreshPreflight();
  });

  onMount(() => {
    if (tauri) {
      let disposed = false;
      const unlisteners: Array<() => void> = [];
      const registerListener = <T>(
        event: string,
        handler: (payload: T) => void,
      ) => {
        void listenEvent<T>(event, handler).then((fn) => {
          if (disposed) {
            fn();
          } else {
            unlisteners.push(fn);
          }
        });
      };

      void refreshSources();
      void invokeCommand<SettingsResponse>("get_settings")
        .then((res) => {
          setSettings(res.settings);
          setHotkeyError(res.hotkey_error ?? null);
          const prefs = res.settings.capture_prefs;
          if (prefs) {
            setMicEnabled(prefs.record_mic);
            setSystemEnabled(prefs.record_system);
            setFpsCap(prefs.fps_cap ?? null);
            setQualityMode(prefs.quality_mode ?? "standard");
            if (prefs.target) {
              if (prefs.target.kind === "display") {
                setTargetKind("display");
                setSelectedDisplayId(prefs.target.display_id);
              } else if (prefs.target.kind === "window") {
                setTargetKind("window");
                setSelectedWindowHwnd(prefs.target.hwnd);
              } else if (prefs.target.kind === "region") {
                setTargetKind("region");
                setSelectedRegion(prefs.target.rect_px);
              }
            }
          }
          setSettingsLoaded(true);
        })
        .catch(() => {
          setSettingsLoaded(true);
        });
      void invokeCommand<EncoderProfileSummary>("get_encoder_profile")
        .then((p) => setEncoderProfile(p))
        .catch(() => {
          /* profile may still be probing */
        });
      void invokeCommand<FirstRunGuidance>("get_first_run_guidance")
        .then((g) => setFirstRunGuidance(g))
        .catch(() => {
          /* optional guidance */
        });

      registerListener<RectPx | null>("recorder://region-selected", (rect) => {
        if (rect) {
          setSelectedRegion(rect);
          setTargetKind("region");
        } else if (!selectedRegion()) {
          setTargetKind(prevNonRegionTargetKind);
        }
      });

      registerListener<CompletedRecording>(
        "recorder://recording-completed",
        (completed) => {
          setLastCompleted(completed);
          void refreshPreflight();
        },
      );

      registerListener<string>("recorder://recording-error", (err) => {
        setErrorMsg(err);
      });

      registerListener("recorder://encoder-profile-ready", () => {
        void invokeCommand<EncoderProfileSummary>("get_encoder_profile")
          .then((p) => setEncoderProfile(p))
          .catch(() => {
            /* ignore transient probe error */
          });
      });

      registerListener<boolean>("recorder://debug-stats-changed", (visible) => {
        setSettings((curr) => ({
          ...curr,
          show_debug_stats: Boolean(visible),
        }));
      });

      registerListener("recorder://toggle-debug-stats", () => {
        const next = !settings().show_debug_stats;
        void invokeCommand<boolean>("set_debug_stats_overlay", {
          visible: next,
        })
          .then((v) =>
            setSettings((curr) => ({ ...curr, show_debug_stats: Boolean(v) })),
          )
          .catch(() => {
            /* ignore toggle error */
          });
      });

      registerListener("recorder://check-updates", () => {
        void (async () => {
          try {
            const res =
              await invokeCommand<UpdateCheckResult>("check_for_updates");
            setUpdateNotice(res.message);
          } catch (error) {
            setErrorMsg(String(error));
          }
        })();
      });

      const onWindowFocus = () => {
        if (targetKind() === "window" && !starting()) {
          void refreshPreflight();
        }
      };
      window.addEventListener("focus", onWindowFocus);

      onCleanup(() => {
        disposed = true;
        window.removeEventListener("focus", onWindowFocus);
        for (const unlisten of unlisteners) {
          unlisten();
        }
      });
    }

    onCleanup(() => {
      cancelCountdown();
      if (previewTimerId !== undefined) {
        clearInterval(previewTimerId);
      }
    });
  });

  return {
    tauri,
    sources,
    targetKind,
    setTargetKind,
    selectedDisplay,
    setSelectedDisplayId,
    selectedWindow,
    setSelectedWindowHwnd,
    selectedRegion,
    micEnabled,
    setMicEnabled,
    systemEnabled,
    setSystemEnabled,
    selectedMicDeviceId,
    selectedSystemDeviceId,
    qualityMode,
    setQualityMode,
    fpsCap,
    setFpsCap,
    settings,
    firstRunGuidance,
    updateNotice,
    setUpdateNotice,
    hotkeyError,
    editingHotkey,
    setEditingHotkey,
    preflight,
    activePopover,
    setActivePopover,
    togglePopover,
    countdownRemaining,
    errorMsg,
    lastCompleted,
    starting,
    previewOverlayOpen,
    previewRecording,
    nativeHz,
    fpsOptions,
    activeDimensions,
    activeMicLabel,
    activeSystemLabel,
    micDeviceDisconnected,
    systemDeviceDisconnected,
    micAttention,
    systemAttention,
    pristineDisabled,
    throughputWarning,
    displayedFpsLabel,
    refreshSources,
    cancelCountdown,
    triggerRecord,
    launchRegionOverlay,
    completePreviewRegion,
    togglePreviewPause,
    stopPreviewRecording,
    saveSettings,
    selectMicDevice,
    selectSystemDevice,
    openRecordingFolder,
    openDebugViewer,
    openEditor,
    openWindowsMicSettings,
    dismissFirstRunGuidance,
    minimizeWindow,
    closeCaptureBar,
    quitApp,
  };
}
