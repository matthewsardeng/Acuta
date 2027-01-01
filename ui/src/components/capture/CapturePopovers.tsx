import { For, Show } from "solid-js";
import type { JSX } from "solid-js";
import type {
  AppSettings,
  AudioDeviceInfo,
  CaptureSourcesSnapshot,
  DisplayInfo,
  PreflightReport,
  ThemePreference,
  WindowInfo,
} from "../../ipc";
import {
  COUNTDOWN_OPTIONS,
  formatDisplayName,
  formatHz,
  rateToHz,
} from "../../recordingModel";
import type {
  ActivePopover,
  EditingHotkeySlot,
  QualityMode,
} from "./createCaptureSession";

export function handleRovingFocus(
  ev: KeyboardEvent,
  container: HTMLElement | undefined,
  selector: string,
  orientation: "vertical" | "horizontal",
) {
  const prevKey = orientation === "vertical" ? "ArrowUp" : "ArrowLeft";
  const nextKey = orientation === "vertical" ? "ArrowDown" : "ArrowRight";
  if (
    ev.key !== prevKey &&
    ev.key !== nextKey &&
    ev.key !== "Home" &&
    ev.key !== "End"
  ) {
    return;
  }
  const items = Array.from(
    container?.querySelectorAll<HTMLButtonElement>(selector) ?? [],
  );
  if (items.length === 0) {
    return;
  }
  ev.preventDefault();
  const idx = items.indexOf(document.activeElement as HTMLButtonElement);
  if (ev.key === "Home") {
    items[0].focus();
  } else if (ev.key === "End") {
    items.at(-1)?.focus();
  } else if (ev.key === nextKey) {
    items[(idx + 1 + items.length) % items.length].focus();
  } else {
    items[(idx - 1 + items.length) % items.length].focus();
  }
}

interface AudioDevicePopoverProps {
  ariaLabel: string;
  titlePrefix: string;
  devices: Array<AudioDeviceInfo>;
  selectedId: string | null;
  disconnected: boolean;
  emptyFallback: JSX.Element;
  onRefresh: () => void;
  onSelect: (deviceId: string | null) => void;
  onKeyDown: (ev: KeyboardEvent) => void;
  setPopoverRef: (el: HTMLElement) => void;
}

function AudioDevicePopover(props: AudioDevicePopoverProps) {
  return (
    <section
      ref={props.setPopoverRef}
      class="bar-popover glass-surface"
      aria-label={props.ariaLabel}
      onKeyDown={(ev) => props.onKeyDown(ev)}
    >
      <div class="popover-header">
        <span class="popover-header__title tabular-nums">
          {props.titlePrefix} &middot; {props.devices.length}
        </span>
        <button
          type="button"
          class="popover-header__refresh"
          onClick={() => props.onRefresh()}
        >
          Refresh
        </button>
      </div>
      <Show when={props.disconnected}>
        <p class="popover-note">
          Selected device disconnected &mdash; choose another or System Default.
        </p>
      </Show>
      <Show when={props.devices.length > 0} fallback={props.emptyFallback}>
        <button
          type="button"
          aria-pressed={props.selectedId === null}
          class="popover-item"
          onClick={() => props.onSelect(null)}
        >
          <span class="popover-item__title">System Default</span>
          <span class="popover-item__meta">Auto</span>
        </button>
        <For each={props.devices}>
          {(dev) => (
            <button
              type="button"
              aria-pressed={props.selectedId === dev.id}
              class="popover-item"
              data-device-id={dev.id}
              title={dev.name}
              onClick={() => props.onSelect(dev.id)}
            >
              <span class="popover-item__title">
                <bdi>{dev.name}</bdi>
              </span>
              <Show when={dev.is_default}>
                <span class="popover-item__meta">Default</span>
              </Show>
            </button>
          )}
        </For>
      </Show>
    </section>
  );
}

interface HotkeyRowProps {
  label: string;
  ariaLabel: string;
  hotkey: string;
  editing: boolean;
  onToggleEdit: () => void;
}

function HotkeyRow(props: HotkeyRowProps) {
  return (
    <div class="settings-row">
      <span class="settings-row__label">{props.label}</span>
      <button
        type="button"
        class={
          props.editing
            ? "settings-hotkey-btn settings-hotkey-btn--active"
            : "settings-hotkey-btn"
        }
        aria-label={props.ariaLabel}
        aria-pressed={props.editing}
        onClick={() => props.onToggleEdit()}
      >
        {props.editing ? "Press keys…" : props.hotkey}
      </button>
    </div>
  );
}

export interface CapturePopoversProps {
  activePopover: ActivePopover;
  sources: CaptureSourcesSnapshot;
  selectedDisplay: DisplayInfo | undefined;
  selectedWindow: WindowInfo | undefined;
  selectedMicDeviceId: string | null;
  selectedSystemDeviceId: string | null;
  micDeviceDisconnected: boolean;
  systemDeviceDisconnected: boolean;
  fpsCap: number | null;
  nativeHz: number;
  fpsOptions: Array<number>;
  preflight: PreflightReport | null;
  settings: AppSettings;
  qualityMode: QualityMode;
  pristineDisabled: boolean;
  editingHotkey: EditingHotkeySlot;
  setPopoverRef: (el: HTMLElement) => void;
  onPopoverKeyDown: (ev: KeyboardEvent) => void;
  onSegmentGroupKeyDown: (ev: KeyboardEvent) => void;
  onRefreshSources: () => void;
  onSelectDisplay: (id: string) => void;
  onSelectWindow: (hwnd: number) => void;
  onSelectMicDevice: (id: string | null) => void;
  onSelectSystemDevice: (id: string | null) => void;
  onOpenWindowsMicSettings: () => void;
  onSelectFpsCap: (hz: number | null) => void;
  onSelectCountdown: (secs: number) => void;
  onSelectQuality: (mode: QualityMode) => void;
  onSelectTheme: (theme: ThemePreference) => void;
  onToggleEditingHotkey: (slot: Exclude<EditingHotkeySlot, "none">) => void;
}

export function CapturePopovers(props: CapturePopoversProps) {
  return (
    <>
      <Show when={props.activePopover === "display"}>
        <section
          ref={props.setPopoverRef}
          class="bar-popover glass-surface"
          aria-label="Select display"
          onKeyDown={(ev) => props.onPopoverKeyDown(ev)}
        >
          <div class="popover-header">
            <span class="popover-header__title tabular-nums">
              Displays &middot; {props.sources.displays.length}
            </span>
          </div>
          <For each={props.sources.displays}>
            {(d) => (
              <button
                type="button"
                aria-pressed={props.selectedDisplay?.id === d.id}
                class="popover-item"
                title={d.friendly_name}
                onClick={() => props.onSelectDisplay(d.id)}
              >
                <span class="popover-item__title">
                  <bdi>{formatDisplayName(d)}</bdi>
                  {d.hdr_active ? " · HDR" : ""}
                </span>
                <span class="popover-item__meta tabular-nums">
                  {d.is_primary && props.sources.displays.length > 1
                    ? "Primary · "
                    : ""}
                  {d.bounds_px.width}&times;{d.bounds_px.height} &middot;{" "}
                  {formatHz(rateToHz(d.refresh_hz))}
                </span>
              </button>
            )}
          </For>
        </section>
      </Show>

      <Show when={props.activePopover === "window"}>
        <section
          ref={props.setPopoverRef}
          class="bar-popover glass-surface"
          aria-label="Select window"
          onKeyDown={(ev) => props.onPopoverKeyDown(ev)}
        >
          <div class="popover-header">
            <span class="popover-header__title tabular-nums">
              Open windows &middot; {props.sources.windows.length}
            </span>
            <button
              type="button"
              class="popover-header__refresh"
              onClick={() => props.onRefreshSources()}
            >
              Refresh
            </button>
          </div>
          <Show
            when={props.sources.windows.length > 0}
            fallback={
              <p class="popover-empty">
                No capturable windows open. Open an application window, then
                select Refresh.
              </p>
            }
          >
            <For each={props.sources.windows}>
              {(w) => (
                <button
                  type="button"
                  aria-pressed={props.selectedWindow?.hwnd === w.hwnd}
                  class="popover-item"
                  data-window-hwnd={w.hwnd}
                  title={`${w.title} (${w.process_name || "Window"})`}
                  onClick={() => props.onSelectWindow(w.hwnd)}
                >
                  <span class="popover-item__title">
                    <bdi>{w.title}</bdi>
                  </span>
                  <span class="popover-item__meta tabular-nums">
                    {w.process_name || "Window"} &middot; {w.bounds_px.width}
                    &times;{w.bounds_px.height}
                  </span>
                </button>
              )}
            </For>
          </Show>
        </section>
      </Show>

      <Show when={props.activePopover === "mic"}>
        <AudioDevicePopover
          ariaLabel="Select microphone"
          titlePrefix="Microphone"
          devices={props.sources.mic_devices}
          selectedId={props.selectedMicDeviceId}
          disconnected={props.micDeviceDisconnected}
          onRefresh={props.onRefreshSources}
          onSelect={props.onSelectMicDevice}
          onKeyDown={props.onPopoverKeyDown}
          setPopoverRef={props.setPopoverRef}
          emptyFallback={
            <div class="popover-empty">
              <span>
                No active microphones detected. Check your system microphone
                privacy and input settings.
              </span>
              <button
                type="button"
                class="notice-row__action"
                onClick={() => props.onOpenWindowsMicSettings()}
              >
                Mic Settings
              </button>
            </div>
          }
        />
      </Show>

      <Show when={props.activePopover === "speaker"}>
        <AudioDevicePopover
          ariaLabel="Select speaker"
          titlePrefix="System audio"
          devices={props.sources.system_devices}
          selectedId={props.selectedSystemDeviceId}
          disconnected={props.systemDeviceDisconnected}
          onRefresh={props.onRefreshSources}
          onSelect={props.onSelectSystemDevice}
          onKeyDown={props.onPopoverKeyDown}
          setPopoverRef={props.setPopoverRef}
          emptyFallback={
            <p class="popover-empty">
              No active audio output devices detected.
            </p>
          }
        />
      </Show>

      <Show when={props.activePopover === "fps"}>
        <section
          ref={props.setPopoverRef}
          class="bar-popover bar-popover--compact glass-surface"
          aria-label="Select frame rate"
          onKeyDown={(ev) => props.onPopoverKeyDown(ev)}
        >
          <button
            type="button"
            aria-pressed={props.fpsCap === null}
            class="popover-item"
            onClick={() => props.onSelectFpsCap(null)}
          >
            <span class="popover-item__title">
              Native ({formatHz(props.nativeHz)})
            </span>
            <span class="popover-item__meta">Default</span>
          </button>
          <For each={props.fpsOptions}>
            {(hz) => (
              <button
                type="button"
                aria-pressed={props.fpsCap === hz}
                class="popover-item"
                onClick={() => props.onSelectFpsCap(hz)}
              >
                <span class="popover-item__title tabular-nums">{hz} Hz</span>
                <span class="popover-item__meta">
                  {hz === props.preflight?.throughput?.suggested_fps_cap
                    ? "Recommended cap"
                    : "Cap"}
                </span>
              </button>
            )}
          </For>
        </section>
      </Show>

      <Show when={props.activePopover === "settings"}>
        <section
          ref={props.setPopoverRef}
          class="bar-popover bar-popover--settings glass-surface"
          aria-label="Capture settings"
        >
          <div class="settings-row">
            <span class="settings-row__label">Countdown</span>
            <fieldset
              class="settings-segment"
              aria-label="Pre-record countdown"
              onKeyDown={(ev) => props.onSegmentGroupKeyDown(ev)}
            >
              <For each={COUNTDOWN_OPTIONS}>
                {(secs) => (
                  <button
                    type="button"
                    class="settings-segment__btn tabular-nums"
                    aria-label={`Countdown ${secs}s`}
                    aria-pressed={props.settings.countdown_seconds === secs}
                    tabIndex={
                      props.settings.countdown_seconds === secs ? 0 : -1
                    }
                    onClick={() => props.onSelectCountdown(secs)}
                  >
                    {secs}s
                  </button>
                )}
              </For>
            </fieldset>
          </div>

          <div class="settings-row">
            <span class="settings-row__label">Quality</span>
            <fieldset
              class="settings-segment"
              aria-label="Capture quality"
              onKeyDown={(ev) => props.onSegmentGroupKeyDown(ev)}
            >
              <button
                type="button"
                class="settings-segment__btn"
                aria-pressed={props.qualityMode === "standard"}
                tabIndex={props.qualityMode === "standard" ? 0 : -1}
                onClick={() => props.onSelectQuality("standard")}
              >
                Standard
              </button>
              <button
                type="button"
                class="settings-segment__btn"
                aria-pressed={props.qualityMode === "pristine"}
                tabIndex={props.qualityMode === "pristine" ? 0 : -1}
                disabled={props.pristineDisabled}
                title={
                  props.pristineDisabled
                    ? "Pristine 4:4:4 hardware encoder unavailable on this GPU"
                    : "4:4:4 chroma capture"
                }
                onClick={() => props.onSelectQuality("pristine")}
              >
                Pristine
              </button>
            </fieldset>
          </div>

          <HotkeyRow
            label="Start / Stop"
            ariaLabel="Configure start/stop hotkey"
            hotkey={props.settings.global_hotkey}
            editing={props.editingHotkey === "record"}
            onToggleEdit={() => props.onToggleEditingHotkey("record")}
          />

          <HotkeyRow
            label="Pause / Resume"
            ariaLabel="Configure pause/resume hotkey"
            hotkey={props.settings.pause_hotkey}
            editing={props.editingHotkey === "pause"}
            onToggleEdit={() => props.onToggleEditingHotkey("pause")}
          />

          <HotkeyRow
            label="Mark Zoom"
            ariaLabel="Configure mark zoom hotkey"
            hotkey={props.settings.zoom_mark_hotkey ?? "Ctrl+Alt+Z"}
            editing={props.editingHotkey === "zoom_mark"}
            onToggleEdit={() => props.onToggleEditingHotkey("zoom_mark")}
          />

          <div class="settings-row">
            <span class="settings-row__label">Appearance</span>
            <fieldset
              class="settings-segment"
              aria-label="Appearance theme"
              onKeyDown={(ev) => props.onSegmentGroupKeyDown(ev)}
            >
              <For each={["system", "dark", "light"] as const}>
                {(mode) => (
                  <button
                    type="button"
                    class="settings-segment__btn"
                    aria-pressed={(props.settings.theme ?? "system") === mode}
                    tabIndex={
                      (props.settings.theme ?? "system") === mode ? 0 : -1
                    }
                    onClick={() => props.onSelectTheme(mode)}
                  >
                    {mode === "system"
                      ? "Auto"
                      : mode === "dark"
                        ? "Dark"
                        : "Light"}
                  </button>
                )}
              </For>
            </fieldset>
          </div>
        </section>
      </Show>
    </>
  );
}
