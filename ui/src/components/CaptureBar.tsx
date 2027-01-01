import { Show, createEffect, onCleanup, onMount } from "solid-js";
import type { JSX } from "solid-js";
import { invokeCommand } from "../ipc";
import { formatBytes, keyboardEventToHotkey } from "../recordingModel";
import { handleBarPointerDownForDrag } from "../windowDrag";
import { formatLosslessZoom } from "../zoom";
import { RecordingPill } from "./RecordingPill";
import { RegionOverlay } from "./RegionOverlay";
import { CaptureNotices } from "./capture/CaptureNotices";
import { CapturePopovers, handleRovingFocus } from "./capture/CapturePopovers";
import { createCaptureSession } from "./capture/createCaptureSession";
import type { ActivePopover } from "./capture/createCaptureSession";
import {
  DisplayIcon,
  MicIcon,
  RecordIcon,
  RegionIcon,
  SpeakerIcon,
  WindowIcon,
} from "./icons/Icons";

function ChevronDownIcon() {
  return (
    <svg
      class="bar-chevron"
      width="10"
      height="10"
      viewBox="0 0 10 10"
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
    >
      <path d="M2.5 3.75L5 6.25L7.5 3.75" />
    </svg>
  );
}

function SettingsGearIcon() {
  return (
    <svg
      width="18"
      height="18"
      viewBox="0 0 20 20"
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
    >
      <path d="M3.5 6h5.5M13 6h3.5" />
      <circle cx="11" cy="6" r="2" />
      <path d="M3.5 10h2.5M10 10h6.5" />
      <circle cx="8" cy="10" r="2" />
      <path d="M3.5 14h7.5M15 14h1.5" />
      <circle cx="13" cy="14" r="2" />
    </svg>
  );
}

interface AudioSplitControlProps {
  enabled: boolean;
  expanded: boolean;
  attention: boolean;
  toggleLabel: string;
  toggleTitle: string;
  pickerLabel: string;
  pickerTitle: string;
  icon: JSX.Element;
  setPickerRef: (el: HTMLButtonElement) => void;
  onToggle: () => void;
  onOpenPicker: () => void;
}

function AudioSplitControl(props: AudioSplitControlProps) {
  return (
    <div class="bar-split">
      <button
        type="button"
        class={
          !props.enabled
            ? "bar-btn bar-split__main bar-btn--muted"
            : "bar-btn bar-split__main"
        }
        aria-label={props.toggleLabel}
        aria-pressed={props.enabled}
        title={props.toggleTitle}
        onClick={() => props.onToggle()}
      >
        {props.icon}
      </button>
      <button
        ref={props.setPickerRef}
        type="button"
        class="bar-btn bar-split__chevron"
        aria-label={props.pickerLabel}
        aria-haspopup="listbox"
        aria-expanded={props.expanded}
        title={props.pickerTitle}
        onClick={() => props.onOpenPicker()}
      >
        <Show when={props.attention}>
          <span class="bar-split__warn-dot" aria-hidden="true" />
        </Show>
        <ChevronDownIcon />
      </button>
    </div>
  );
}

export function CaptureBar() {
  const session = createCaptureSession();

  let lastWindowHeight = 0;
  let shellRef: HTMLElement | undefined;
  let displayBtnRef: HTMLButtonElement | undefined;
  let windowBtnRef: HTMLButtonElement | undefined;
  let regionBtnRef: HTMLButtonElement | undefined;
  let micPickerBtnRef: HTMLButtonElement | undefined;
  let speakerPickerBtnRef: HTMLButtonElement | undefined;
  let fpsBtnRef: HTMLButtonElement | undefined;
  let settingsBtnRef: HTMLButtonElement | undefined;
  let recordBtnRef: HTMLButtonElement | undefined;
  let popoverRef: HTMLElement | undefined;

  const popoverTriggers: Record<
    Exclude<ActivePopover, "none">,
    () => HTMLButtonElement | undefined
  > = {
    display: () => displayBtnRef,
    window: () => windowBtnRef,
    mic: () => micPickerBtnRef,
    speaker: () => speakerPickerBtnRef,
    fps: () => fpsBtnRef,
    settings: () => settingsBtnRef,
  };

  const closePopover = (restoreFocus: boolean) => {
    const prev = session.activePopover();
    if (prev === "none") {
      return;
    }
    session.setEditingHotkey("none");
    session.setActivePopover("none");
    if (restoreFocus) {
      const trigger = popoverTriggers[prev]();
      queueMicrotask(() => trigger?.focus());
    }
  };

  const onPopoverKeyDown = (ev: KeyboardEvent) => {
    handleRovingFocus(
      ev,
      popoverRef,
      ".popover-item:not(:disabled)",
      "vertical",
    );
  };

  const onSegmentGroupKeyDown = (ev: KeyboardEvent) => {
    const group = ev.currentTarget;
    if (group instanceof HTMLElement) {
      handleRovingFocus(ev, group, "button:not(:disabled)", "horizontal");
    }
  };

  const syncCaptureWindowHeight = () => {
    if (!session.tauri || !shellRef) {
      return;
    }
    const measured = Math.ceil(shellRef.getBoundingClientRect().height) + 4;
    if (measured < 64 || Math.abs(measured - lastWindowHeight) < 2) {
      return;
    }
    lastWindowHeight = measured;
    void invokeCommand("resize_capture_window", { height: measured }).catch(
      () => {
        /* ignore resize race during close */
      },
    );
  };

  createEffect(() => {
    if (session.activePopover() === "none") {
      return;
    }
    queueMicrotask(() => {
      const target =
        popoverRef?.querySelector<HTMLButtonElement>(
          '.popover-item[aria-pressed="true"]',
        ) ??
        popoverRef?.querySelector<HTMLButtonElement>(".popover-item") ??
        popoverRef?.querySelector<HTMLButtonElement>(
          'button[aria-pressed="true"]:not(:disabled)',
        ) ??
        popoverRef?.querySelector<HTMLButtonElement>("button:not(:disabled)");
      target?.focus();
    });
  });

  createEffect(() => {
    void session.activePopover();
    void session.preflight();
    void session.errorMsg();
    void session.hotkeyError();
    void session.updateNotice();
    void session.firstRunGuidance();
    void session.settings().first_run_completed;
    void session.lastCompleted();
    requestAnimationFrame(() => syncCaptureWindowHeight());
  });

  onMount(() => {
    if (session.tauri) {
      if (shellRef && typeof ResizeObserver !== "undefined") {
        const ro = new ResizeObserver(() => syncCaptureWindowHeight());
        ro.observe(shellRef);
        onCleanup(() => ro.disconnect());
      }
      requestAnimationFrame(() => syncCaptureWindowHeight());
    }

    const onKeyDown = (ev: KeyboardEvent) => {
      const slot = session.editingHotkey();
      if (slot !== "none") {
        ev.preventDefault();
        if (ev.key === "Escape") {
          session.setEditingHotkey("none");
          return;
        }
        const parsed = keyboardEventToHotkey(ev);
        if (parsed) {
          session.setEditingHotkey("none");
          if (slot === "record") {
            void session.saveSettings({ global_hotkey: parsed });
          } else if (slot === "pause") {
            void session.saveSettings({ pause_hotkey: parsed });
          } else {
            void session.saveSettings({ zoom_mark_hotkey: parsed });
          }
        }
        return;
      }
      if (ev.key === "Escape") {
        if (session.countdownRemaining() !== null) {
          session.cancelCountdown();
        } else if (session.activePopover() !== "none") {
          closePopover(true);
        }
      }
    };

    const onDocPointerDown = (ev: PointerEvent) => {
      if (session.activePopover() === "none") {
        return;
      }
      const target = ev.target;
      if (!(target instanceof Node) || popoverRef?.contains(target)) {
        return;
      }
      if (
        target instanceof Element &&
        target.closest("button[aria-expanded]")
      ) {
        return;
      }
      closePopover(false);
    };

    window.addEventListener("keydown", onKeyDown);
    document.addEventListener("pointerdown", onDocPointerDown);
    onCleanup(() => {
      window.removeEventListener("keydown", onKeyDown);
      document.removeEventListener("pointerdown", onDocPointerDown);
    });
  });

  return (
    <main ref={shellRef} class="shell">
      <h1 class="sr-only">Acuta Capture Bar</h1>
      <Show when={session.previewOverlayOpen()}>
        <RegionOverlay
          displayBounds={session.selectedDisplay()?.bounds_px}
          dpiScale={session.selectedDisplay()?.dpi_scale}
          initialRect={session.selectedRegion()}
          onComplete={(rect) => {
            session.completePreviewRegion(rect);
            queueMicrotask(() => regionBtnRef?.focus());
          }}
        />
      </Show>

      <Show
        when={!session.previewRecording()}
        fallback={
          <RecordingPill
            previewStatus={session.previewRecording() ?? undefined}
            initialShowStats={session.settings().show_debug_stats}
            onPreviewTogglePause={session.togglePreviewPause}
            onPreviewStop={session.stopPreviewRecording}
          />
        }
      >
        <div class="shell__stack">
          <section
            class="capture-bar glass-surface"
            aria-label="Capture bar"
            onPointerDown={(ev) => handleBarPointerDownForDrag(ev)}
          >
            <span
              class="bar-drag-grip"
              title="Drag to move Acuta"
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
            <fieldset
              class="capture-bar__group"
              aria-label="Capture source"
              onKeyDown={onSegmentGroupKeyDown}
            >
              <button
                ref={displayBtnRef}
                type="button"
                class="bar-btn"
                aria-label="Capture display"
                aria-haspopup="listbox"
                aria-pressed={session.targetKind() === "display"}
                aria-expanded={session.activePopover() === "display"}
                tabIndex={session.targetKind() === "display" ? 0 : -1}
                onClick={() => {
                  session.setTargetKind("display");
                  void session.refreshSources();
                  session.togglePopover("display");
                }}
              >
                <DisplayIcon active={session.targetKind() === "display"} />
                <span>Display</span>
              </button>

              <button
                ref={windowBtnRef}
                type="button"
                class="bar-btn"
                aria-label="Capture window"
                aria-haspopup="listbox"
                aria-pressed={session.targetKind() === "window"}
                aria-expanded={session.activePopover() === "window"}
                tabIndex={session.targetKind() === "window" ? 0 : -1}
                onClick={() => {
                  session.setTargetKind("window");
                  void session.refreshSources();
                  session.togglePopover("window");
                }}
              >
                <WindowIcon active={session.targetKind() === "window"} />
                <span>Window</span>
              </button>

              <button
                ref={regionBtnRef}
                type="button"
                class="bar-btn"
                aria-label="Capture region"
                aria-pressed={session.targetKind() === "region"}
                tabIndex={session.targetKind() === "region" ? 0 : -1}
                onClick={() => void session.launchRegionOverlay()}
              >
                <RegionIcon active={session.targetKind() === "region"} />
                <span
                  class={
                    session.selectedRegion() &&
                    session.targetKind() === "region"
                      ? "tabular-nums"
                      : undefined
                  }
                >
                  {session.selectedRegion() && session.targetKind() === "region"
                    ? `${session.selectedRegion()?.width}×${session.selectedRegion()?.height}`
                    : "Region"}
                </span>
              </button>
            </fieldset>

            <span class="capture-bar__divider" aria-hidden="true" />

            <fieldset class="capture-bar__group" aria-label="Audio sources">
              <AudioSplitControl
                enabled={session.micEnabled()}
                expanded={session.activePopover() === "mic"}
                attention={session.micAttention()}
                toggleLabel={
                  session.micEnabled() ? "Mute microphone" : "Enable microphone"
                }
                toggleTitle={`Microphone: ${session.activeMicLabel()}`}
                pickerLabel="Select microphone"
                pickerTitle={
                  session.micAttention()
                    ? "Microphone unavailable or disconnected - choose a device"
                    : "Choose microphone device"
                }
                icon={<MicIcon muted={!session.micEnabled()} />}
                setPickerRef={(el) => {
                  micPickerBtnRef = el;
                }}
                onToggle={() => session.setMicEnabled((v) => !v)}
                onOpenPicker={() => {
                  void session.refreshSources();
                  session.togglePopover("mic");
                }}
              />

              <AudioSplitControl
                enabled={session.systemEnabled()}
                expanded={session.activePopover() === "speaker"}
                attention={session.systemAttention()}
                toggleLabel={
                  session.systemEnabled()
                    ? "Mute system audio"
                    : "Enable system audio"
                }
                toggleTitle={`System audio: ${session.activeSystemLabel()}`}
                pickerLabel="Select speaker"
                pickerTitle={
                  session.systemAttention()
                    ? "System audio unavailable or disconnected - choose a device"
                    : "Choose system audio device"
                }
                icon={<SpeakerIcon muted={!session.systemEnabled()} />}
                setPickerRef={(el) => {
                  speakerPickerBtnRef = el;
                }}
                onToggle={() => session.setSystemEnabled((v) => !v)}
                onOpenPicker={() => {
                  void session.refreshSources();
                  session.togglePopover("speaker");
                }}
              />
            </fieldset>

            <span class="capture-bar__divider" aria-hidden="true" />

            <button
              ref={fpsBtnRef}
              type="button"
              class={
                session.throughputWarning()
                  ? "bar-chip bar-chip--warn tabular-nums"
                  : "bar-chip tabular-nums"
              }
              aria-label="Frame rate cap"
              aria-haspopup="listbox"
              aria-expanded={session.activePopover() === "fps"}
              onClick={() => session.togglePopover("fps")}
            >
              <span>{session.displayedFpsLabel()}</span>
              <Show when={session.throughputWarning()}>
                <span class="bar-chip__warn-dot" aria-hidden="true" />
              </Show>
              <ChevronDownIcon />
            </button>

            <button
              ref={recordBtnRef}
              type="button"
              class="bar-btn bar-btn--record"
              aria-label={
                session.countdownRemaining() !== null
                  ? "Cancel countdown"
                  : "Start recording"
              }
              disabled={
                session.starting() || session.preflight()?.can_start === false
              }
              onClick={session.triggerRecord}
            >
              <RecordIcon active={session.countdownRemaining() !== null} />
              <span class="tabular-nums">
                {session.countdownRemaining() !== null
                  ? `In ${session.countdownRemaining()}s`
                  : "Record"}
              </span>
            </button>

            <span class="capture-bar__divider" aria-hidden="true" />

            <fieldset class="capture-bar__group" aria-label="Window controls">
              <button
                ref={settingsBtnRef}
                type="button"
                class="bar-btn bar-btn--window"
                aria-label="Capture settings"
                aria-haspopup="dialog"
                aria-expanded={session.activePopover() === "settings"}
                aria-pressed={session.activePopover() === "settings"}
                title="Capture settings"
                onClick={() => session.togglePopover("settings")}
              >
                <SettingsGearIcon />
              </button>

              <button
                type="button"
                class="bar-btn bar-btn--editor"
                aria-label="Open Editor"
                title="Open Editor"
                onClick={() => void session.openEditor()}
              >
                <span>Editor</span>
              </button>

              <button
                type="button"
                class="bar-btn bar-btn--window"
                aria-label="Minimize Acuta"
                title="Minimize"
                onClick={session.minimizeWindow}
              >
                <svg
                  width="14"
                  height="14"
                  viewBox="0 0 14 14"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="1.5"
                  stroke-linecap="round"
                  aria-hidden="true"
                >
                  <path d="M3 7.5h8" />
                </svg>
              </button>

              <button
                type="button"
                class="bar-btn bar-btn--window bar-btn--close"
                aria-label="Close Capture Bar"
                title="Close Capture Bar"
                onClick={session.closeCaptureBar}
              >
                <svg
                  width="14"
                  height="14"
                  viewBox="0 0 14 14"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="1.5"
                  stroke-linecap="round"
                  aria-hidden="true"
                >
                  <path d="M3.5 3.5l7 7M10.5 3.5l-7 7" />
                </svg>
              </button>
            </fieldset>
          </section>

          <CapturePopovers
            activePopover={session.activePopover()}
            sources={session.sources()}
            selectedDisplay={session.selectedDisplay()}
            selectedWindow={session.selectedWindow()}
            selectedMicDeviceId={session.selectedMicDeviceId()}
            selectedSystemDeviceId={session.selectedSystemDeviceId()}
            micDeviceDisconnected={session.micDeviceDisconnected()}
            systemDeviceDisconnected={session.systemDeviceDisconnected()}
            fpsCap={session.fpsCap()}
            nativeHz={session.nativeHz()}
            fpsOptions={session.fpsOptions()}
            preflight={session.preflight()}
            settings={session.settings()}
            qualityMode={session.qualityMode()}
            pristineDisabled={session.pristineDisabled()}
            editingHotkey={session.editingHotkey()}
            setPopoverRef={(el) => {
              popoverRef = el;
            }}
            onPopoverKeyDown={onPopoverKeyDown}
            onSegmentGroupKeyDown={onSegmentGroupKeyDown}
            onRefreshSources={() => void session.refreshSources()}
            onSelectDisplay={(id) => {
              session.setSelectedDisplayId(id);
              session.setFpsCap(null);
              closePopover(true);
            }}
            onSelectWindow={(hwnd) => {
              session.setSelectedWindowHwnd(hwnd);
              closePopover(true);
            }}
            onSelectMicDevice={(id) => {
              session.selectMicDevice(id);
              closePopover(true);
            }}
            onSelectSystemDevice={(id) => {
              session.selectSystemDevice(id);
              closePopover(true);
            }}
            onOpenWindowsMicSettings={session.openWindowsMicSettings}
            onSelectFpsCap={(hz) => {
              session.setFpsCap(hz);
              closePopover(true);
            }}
            onSelectCountdown={(secs) =>
              void session.saveSettings({ countdown_seconds: secs })
            }
            onSelectQuality={session.setQualityMode}
            onSelectTheme={(theme) => void session.saveSettings({ theme })}
            onToggleEditingHotkey={(slot) =>
              session.setEditingHotkey((curr) =>
                curr === slot ? "none" : slot,
              )
            }
          />

          <p
            class="shell__meta tabular-nums"
            onPointerDown={(ev) => handleBarPointerDownForDrag(ev)}
          >
            {session.activeDimensions().width} &times;{" "}
            {session.activeDimensions().height} &middot;{" "}
            {formatLosslessZoom(
              session.activeDimensions().width,
              session.activeDimensions().height,
              1920,
              1080,
            )}{" "}
            at 1080p
            <Show when={session.preflight()?.disk}>
              {(disk) => <> &middot; {formatBytes(disk().free_bytes)} free</>}
            </Show>
          </p>

          <CaptureNotices
            firstRunCompleted={session.settings().first_run_completed}
            firstRunGuidance={session.firstRunGuidance()}
            updateNotice={session.updateNotice()}
            preflight={session.preflight()}
            hotkeyError={session.hotkeyError()}
            errorMsg={session.errorMsg()}
            lastCompleted={session.lastCompleted()}
            onOpenWindowsMicSettings={session.openWindowsMicSettings}
            onDismissFirstRun={() => {
              session.dismissFirstRunGuidance();
              queueMicrotask(() => recordBtnRef?.focus());
            }}
            onDismissUpdateNotice={() => session.setUpdateNotice(null)}
            onApplySuggestedFpsCap={(cap) => session.setFpsCap(cap)}
            onOpenEditor={(folder) => void session.openEditor(folder)}
            onOpenDebugViewer={(folder) => void session.openDebugViewer(folder)}
            onOpenRecordingFolder={(folder) =>
              void session.openRecordingFolder(folder)
            }
          />
        </div>
      </Show>
    </main>
  );
}
