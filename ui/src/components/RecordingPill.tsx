import { Show, createSignal, onCleanup, onMount } from "solid-js";
import { invokeCommand, isTauriRuntime, listenEvent } from "../ipc";
import type { RecordingStatusPayload, SettingsResponse } from "../ipc";
import {
  formatDeliveredFps,
  formatDropsLabel,
  formatElapsedMs,
  formatLatencyMs,
} from "../recordingModel";
import { handleBarPointerDownForDrag } from "../windowDrag";
import { PauseIcon, StopIcon } from "./icons/Icons";

export interface RecordingPillProps {
  previewStatus?: RecordingStatusPayload;
  initialShowStats?: boolean;
  onPreviewTogglePause?: () => void;
  onPreviewStop?: () => void;
}

export function RecordingPill(props: RecordingPillProps) {
  const [status, setStatus] = createSignal<RecordingStatusPayload>(
    props.previewStatus ?? {
      phase: "recording",
      elapsed_ms: 0,
      segment_count: 1,
    },
  );
  const [busy, setBusy] = createSignal(false);
  const [showStats, setShowStats] = createSignal(
    props.initialShowStats ?? false,
  );
  const [zoomMarkedFlash, setZoomMarkedFlash] = createSignal(false);
  let zoomFlashTimer: ReturnType<typeof setTimeout> | undefined;

  const triggerZoomFlash = () => {
    setZoomMarkedFlash(true);
    if (zoomFlashTimer) {
      clearTimeout(zoomFlashTimer);
    }
    zoomFlashTimer = setTimeout(() => setZoomMarkedFlash(false), 1200);
  };

  const markZoom = async () => {
    if (isPaused()) {
      return;
    }
    if (!isTauriRuntime() || props.previewStatus) {
      triggerZoomFlash();
      return;
    }
    try {
      await invokeCommand<number>("mark_zoom_moment");
      triggerZoomFlash();
    } catch {
      /* best-effort zoom marker */
    }
  };

  const effectiveStatus = () => props.previewStatus ?? status();

  const applyShowStats = async (next: boolean) => {
    setShowStats(next);
    if (!isTauriRuntime() || props.previewStatus) {
      return;
    }
    try {
      await invokeCommand<boolean>("set_debug_stats_overlay", {
        visible: next,
      });
    } catch {
      /* best-effort overlay toggle */
    }
  };

  const toggleStats = () => {
    void applyShowStats(!showStats());
  };

  const togglePause = async () => {
    if (props.onPreviewTogglePause) {
      props.onPreviewTogglePause();
      return;
    }
    if (busy() || !isTauriRuntime()) {
      return;
    }
    setBusy(true);
    try {
      const cmd =
        effectiveStatus().phase === "paused"
          ? "resume_recording"
          : "pause_recording";
      const next = await invokeCommand<RecordingStatusPayload>(cmd);
      setStatus(next);
    } finally {
      setBusy(false);
    }
  };

  const stopRecording = async () => {
    if (props.onPreviewStop) {
      props.onPreviewStop();
      return;
    }
    if (busy() || !isTauriRuntime()) {
      return;
    }
    setBusy(true);
    try {
      await invokeCommand("stop_recording");
    } finally {
      setBusy(false);
    }
  };

  onMount(() => {
    const onKeyDown = (ev: KeyboardEvent) => {
      if (ev.ctrlKey && ev.shiftKey && ev.key.toLowerCase() === "d") {
        ev.preventDefault();
        toggleStats();
      }
    };
    window.addEventListener("keydown", onKeyDown);

    if (!isTauriRuntime() || props.previewStatus) {
      onCleanup(() => window.removeEventListener("keydown", onKeyDown));
      return;
    }

    void invokeCommand<SettingsResponse>("get_settings")
      .then((res) => setShowStats(Boolean(res.settings.show_debug_stats)))
      .catch(() => {});

    const refresh = async () => {
      try {
        const next = await invokeCommand<RecordingStatusPayload>(
          "get_recording_status",
        );
        setStatus(next);
        if (next.auto_stop_reason && next.phase !== "idle" && !busy()) {
          void stopRecording();
        }
      } catch {
        /* best-effort status poll */
      }
    };

    void refresh();
    const timer = setInterval(() => void refresh(), 250);

    let disposed = false;
    const unlisteners: Array<() => void> = [];
    const registerListener = <T,>(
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

    registerListener<RecordingStatusPayload>(
      "recorder://state-changed",
      (payload) => setStatus(payload),
    );

    registerListener("recorder://toggle-debug-stats", () => {
      toggleStats();
    });

    registerListener<boolean>("recorder://debug-stats-changed", (visible) => {
      setShowStats(Boolean(visible));
    });

    registerListener<{ elapsed_ms: number }>("recording-zoom-marked", () => {
      triggerZoomFlash();
    });

    onCleanup(() => {
      disposed = true;
      window.removeEventListener("keydown", onKeyDown);
      clearInterval(timer);
      if (zoomFlashTimer) {
        clearTimeout(zoomFlashTimer);
      }
      for (const unlisten of unlisteners) {
        unlisten();
      }
    });
  });

  const isPaused = () => effectiveStatus().phase === "paused";
  const diagnostics = () => effectiveStatus().diagnostics;

  return (
    <div
      class="pill-shell"
      onPointerDown={(ev) => handleBarPointerDownForDrag(ev)}
    >
      <section
        class="capture-bar glass-surface"
        aria-label="Recording controls"
      >
        <span
          class="bar-drag-grip"
          title="Drag to move recording controls"
          aria-hidden="true"
        >
          <svg
            width="10"
            height="16"
            viewBox="0 0 10 16"
            fill="currentColor"
            aria-hidden="true"
          >
            <circle cx="3" cy="3.5" r="1.2" />
            <circle cx="7" cy="3.5" r="1.2" />
            <circle cx="3" cy="8" r="1.2" />
            <circle cx="7" cy="8" r="1.2" />
            <circle cx="3" cy="12.5" r="1.2" />
            <circle cx="7" cy="12.5" r="1.2" />
          </svg>
        </span>
        <span class="pill-timer tabular-nums" role="timer" aria-live="off">
          <span
            class={
              isPaused()
                ? "pill-timer__dot pill-timer__dot--paused"
                : "pill-timer__dot"
            }
            aria-hidden="true"
          />
          {formatElapsedMs(effectiveStatus().elapsed_ms)}
          <Show when={isPaused()}>
            <span class="pill-status-badge">Paused</span>
          </Show>
          <Show when={effectiveStatus().segment_count > 1}>
            <span class="pill-segment-badge">
              Seg {effectiveStatus().segment_count}
            </span>
          </Show>
        </span>
        <output class="sr-only" aria-live="polite">
          {zoomMarkedFlash()
            ? "Zoom marked"
            : isPaused()
              ? "Recording paused"
              : "Recording active"}
          {(effectiveStatus().warnings?.length ?? 0) > 0
            ? ` - ${effectiveStatus().warnings?.join(" ")}`
            : ""}
        </output>

        <span class="capture-bar__divider" aria-hidden="true" />

        <button
          type="button"
          class="bar-btn bar-btn--stats"
          aria-label="Mark zoom moment"
          title="Mark zoom moment (Ctrl+Alt+Z)"
          disabled={isPaused() || busy()}
          onClick={() => void markZoom()}
        >
          <span>{zoomMarkedFlash() ? "Marked" : "Mark"}</span>
        </button>

        <button
          type="button"
          class="bar-btn bar-btn--stats"
          aria-label="Toggle debug stats overlay"
          aria-pressed={showStats()}
          title="Toggle live capture/encode stats (Ctrl+Shift+D)"
          onClick={toggleStats}
        >
          <span>Stats</span>
        </button>

        <button
          type="button"
          class="bar-btn"
          aria-label={isPaused() ? "Resume recording" : "Pause recording"}
          aria-pressed={isPaused()}
          disabled={busy()}
          onClick={() => void togglePause()}
        >
          <PauseIcon active={isPaused()} />
          <span>{isPaused() ? "Resume" : "Pause"}</span>
        </button>

        <button
          type="button"
          class="bar-btn bar-btn--stop"
          aria-label="Stop recording"
          disabled={busy()}
          onClick={() => void stopRecording()}
        >
          <StopIcon />
          <span>Stop</span>
        </button>
      </section>

      <Show when={showStats()}>
        <aside
          class="debug-stats glass-surface tabular-nums"
          aria-label="Live recording diagnostics"
        >
          <Show
            when={diagnostics()}
            fallback={
              <span class="debug-stats__item">Waiting for frames…</span>
            }
          >
            {(diag) => (
              <>
                <span
                  class="debug-stats__item"
                  title="Delivered VFR frame rate"
                >
                  {formatDeliveredFps(diag().delivered_fps)}
                </span>
                <span class="debug-stats__sep" aria-hidden="true">
                  &middot;
                </span>
                <span
                  class="debug-stats__item"
                  title={`Average ${formatLatencyMs(diag().avg_encode_latency_ms)}, max ${formatLatencyMs(diag().max_encode_latency_ms)}`}
                >
                  enc {formatLatencyMs(diag().encode_latency_ms)} (p95{" "}
                  {formatLatencyMs(diag().p95_encode_latency_ms)})
                </span>
                <span class="debug-stats__sep" aria-hidden="true">
                  &middot;
                </span>
                <span
                  class={
                    diag().total_dropped_frames > 0
                      ? "debug-stats__item debug-stats__item--warn"
                      : "debug-stats__item"
                  }
                  title={`Capture drops: ${diag().capture_dropped_frames}, Encoder drops: ${diag().encoder_dropped_frames}`}
                >
                  {formatDropsLabel(diag().total_dropped_frames)}
                </span>
                <span class="debug-stats__sep" aria-hidden="true">
                  &middot;
                </span>
                <span
                  class="debug-stats__item debug-stats__item--muted"
                  title={`${diag().backend}${diag().zero_copy_d3d11 ? " (D3D11 zero-copy)" : ""}`}
                >
                  {diag().backend} &middot; {diag().fragments_flushed}f
                </span>
              </>
            )}
          </Show>
        </aside>
      </Show>
    </div>
  );
}
