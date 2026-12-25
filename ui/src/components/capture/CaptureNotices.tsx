import { For, Show } from "solid-js";
import type {
  CompletedRecording,
  FirstRunGuidance,
  PreflightReport,
} from "../../ipc";
import { formatElapsedMs } from "../../recordingModel";

export interface CaptureNoticesProps {
  firstRunCompleted: boolean | undefined;
  firstRunGuidance: FirstRunGuidance | null;
  updateNotice: string | null;
  preflight: PreflightReport | null;
  hotkeyError: string | null;
  errorMsg: string | null;
  lastCompleted: CompletedRecording | null;
  onOpenWindowsMicSettings: () => void;
  onDismissFirstRun: () => void;
  onDismissUpdateNotice: () => void;
  onApplySuggestedFpsCap: (cap: number) => void;
  onOpenEditor: (folder: string) => void;
  onOpenDebugViewer: (folder: string) => void;
  onOpenRecordingFolder: (folder: string) => void;
}

export function CaptureNotices(props: CaptureNoticesProps) {
  return (
    <Show
      when={
        (props.preflight?.notices.length ?? 0) > 0 ||
        props.hotkeyError ||
        props.errorMsg ||
        props.updateNotice ||
        (!props.firstRunCompleted && props.firstRunGuidance) ||
        props.lastCompleted
      }
    >
      <div class="notice-stack" aria-live="polite">
        <Show when={!props.firstRunCompleted && props.firstRunGuidance}>
          {(guide) => (
            <section
              class="notice-row glass-surface notice-row--info"
              aria-label="First-run permissions and licensing guidance"
            >
              <span>
                {guide().mic_device_count > 0
                  ? `Microphone ready (${guide().mic_device_count} detected).`
                  : guide().platform === "macos"
                    ? "No microphone detected - check macOS System Settings -> Microphone."
                    : guide().platform === "linux"
                      ? "No microphone detected - check PipeWire/PulseAudio input settings."
                      : "No microphone detected - check Windows Microphone privacy."}{" "}
                {guide().platform === "macos"
                  ? guide().screen_recording_permitted === false
                    ? "Screen Recording permission required in System Settings."
                    : "Screen Recording permission ready."
                  : guide().platform === "linux"
                    ? guide().ffmpeg_ready
                      ? "FFmpeg ready for local capture and export."
                      : "FFmpeg not found - install ffmpeg to record and export."
                    : guide().is_elevated
                      ? "Running as Administrator (elevated apps supported)."
                      : "Elevated apps require Run as Administrator for input capture."}{" "}
                Local-only &middot; {guide().license_spdx}.
              </span>
              <div class="notice-row__actions">
                <button
                  type="button"
                  class="notice-row__action"
                  onClick={() => props.onOpenWindowsMicSettings()}
                >
                  Mic Settings
                </button>
                <button
                  type="button"
                  class="notice-row__action"
                  onClick={() => props.onDismissFirstRun()}
                >
                  Got it
                </button>
              </div>
            </section>
          )}
        </Show>

        <Show when={props.updateNotice}>
          {(msg) => (
            <output class="notice-row glass-surface notice-row--info">
              <span>{msg()}</span>
              <button
                type="button"
                class="notice-row__action"
                onClick={() => props.onDismissUpdateNotice()}
              >
                Dismiss
              </button>
            </output>
          )}
        </Show>

        <For each={props.preflight?.notices ?? []}>
          {(notice) => (
            <div
              class={`notice-row glass-surface notice-row--${notice.severity}`}
            >
              <span>{notice.message}</span>
              <Show
                when={
                  notice.kind === "throughput_exceeded" &&
                  props.preflight?.throughput?.suggested_fps_cap
                }
              >
                {(cap) => (
                  <button
                    type="button"
                    class="notice-row__action"
                    onClick={() => props.onApplySuggestedFpsCap(cap())}
                  >
                    Cap to {cap()} Hz
                  </button>
                )}
              </Show>
              <Show
                when={
                  notice.kind !== "throughput_exceeded" && notice.action_hint
                }
              >
                <span class="notice-row__hint">{notice.action_hint}</span>
              </Show>
            </div>
          )}
        </For>

        <Show when={props.hotkeyError}>
          {(err) => (
            <div class="notice-row glass-surface notice-row--warning">
              <span>{err()}</span>
            </div>
          )}
        </Show>

        <Show when={props.errorMsg}>
          {(err) => (
            <div
              class="notice-row glass-surface notice-row--critical"
              role="alert"
            >
              <span>{err()}</span>
            </div>
          )}
        </Show>

        <Show when={props.lastCompleted}>
          {(done) => (
            <>
              <For each={done().warnings ?? []}>
                {(warn) => (
                  <div class="notice-row glass-surface notice-row--warning">
                    <span>{warn}</span>
                  </div>
                )}
              </For>
              <div class="notice-row glass-surface notice-row--info">
                <span class="tabular-nums">
                  Saved ({formatElapsedMs(done().active_duration_ms)},{" "}
                  {done().segments.length}{" "}
                  {done().segments.length === 1 ? "segment" : "segments"}
                  {done().dropped_frames > 0
                    ? `, ${done().dropped_frames} dropped`
                    : ""}
                  ){done().stop_reason ? ` - ${done().stop_reason}` : ""}
                </span>
                <div class="notice-row__actions">
                  <button
                    type="button"
                    class="notice-row__action"
                    onClick={() => props.onOpenEditor(done().folder)}
                  >
                    Open in Editor
                  </button>
                  <button
                    type="button"
                    class="notice-row__action"
                    onClick={() => props.onOpenDebugViewer(done().folder)}
                  >
                    Inspect telemetry
                  </button>
                  <button
                    type="button"
                    class="notice-row__action"
                    onClick={() => props.onOpenRecordingFolder(done().folder)}
                  >
                    Open folder
                  </button>
                </div>
              </div>
            </>
          )}
        </Show>
      </div>
    </Show>
  );
}
