import { For, Show, createSignal } from "solid-js";
import type { ShortcutHudPosition, ShortcutHudSettings } from "../../ipc";
import { formatTimecodeUs } from "../../telemetryDebugModel";
import { formatModifierShortcut } from "../../webcamShortcutModel";

export interface ShortcutHudInspectorSectionProps {
  hud: ShortcutHudSettings;
  onUpdate: (
    patch: Partial<ShortcutHudSettings>,
    label: string,
    mergeKey?: string,
  ) => void;
  onAddCap: (label: string) => void;
  onDeleteCap: (id: string) => void;
  onSeek: (timeUs: number) => void;
}

const POSITIONS: ReadonlyArray<{ id: ShortcutHudPosition; label: string }> = [
  { id: "bottom_center", label: "Bottom" },
  { id: "bottom_left", label: "Left" },
  { id: "bottom_right", label: "Right" },
  { id: "top_center", label: "Top" },
];

export function ShortcutHudInspectorSection(
  props: ShortcutHudInspectorSectionProps,
) {
  const [captured, setCaptured] = createSignal("");
  const [captureHint, setCaptureHint] = createSignal<string | null>(null);
  const hud = () => props.hud;

  return (
    <div class="inspector-section" data-panel="shortcuts">
      <div class="inspector-header">
        <h2 class="inspector-section__title">Shortcut Caps</h2>
      </div>
      <p class="inspector-section__note">
        Modifier combinations and Esc/F-keys only. Plain typed text is never
        captured or stored.
      </p>
      <label class="inspector-checkbox">
        <input
          type="checkbox"
          checked={hud().enabled}
          onChange={(e) =>
            props.onUpdate(
              { enabled: e.currentTarget.checked },
              "Toggle shortcut HUD",
            )
          }
        />
        <span>Show shortcut cap HUD</span>
      </label>
      <div class="inspector-field">
        <span>Position</span>
        <fieldset class="settings-segment" aria-label="Shortcut HUD position">
          <For each={POSITIONS}>
            {(opt) => (
              <button
                type="button"
                class="settings-segment__btn"
                aria-pressed={hud().position === opt.id}
                onClick={() =>
                  props.onUpdate(
                    { position: opt.id },
                    `HUD position: ${opt.label}`,
                  )
                }
              >
                {opt.label}
              </button>
            )}
          </For>
        </fieldset>
      </div>
      <label class="inspector-field">
        <span class="tabular-nums">
          Font Size ({Math.round(hud().font_size_px)} px)
        </span>
        <input
          type="range"
          min={12}
          max={32}
          step={1}
          value={hud().font_size_px}
          onInput={(e) =>
            props.onUpdate(
              { font_size_px: Number(e.currentTarget.value) },
              "HUD font size",
              "hud.font",
            )
          }
        />
      </label>
      <label class="inspector-field">
        <span class="tabular-nums">Hold Duration ({hud().hold_ms} ms)</span>
        <input
          type="range"
          min={400}
          max={4000}
          step={100}
          value={hud().hold_ms}
          onInput={(e) =>
            props.onUpdate(
              { hold_ms: Number(e.currentTarget.value) },
              "HUD hold duration",
              "hud.hold",
            )
          }
        />
      </label>
      <div class="inspector-subgroup">
        <label class="inspector-field">
          <span>Add Shortcut at Playhead</span>
          <input
            type="text"
            readonly
            class="shortcut-capture-input tabular-nums"
            placeholder="Press e.g. Ctrl+K"
            value={captured()}
            onKeyDown={(e) => {
              e.preventDefault();
              e.stopPropagation();
              const formatted = formatModifierShortcut({
                ctrlKey: e.ctrlKey,
                altKey: e.altKey,
                shiftKey: e.shiftKey,
                metaKey: e.metaKey,
                key: e.key,
              });
              if (formatted) {
                setCaptured(formatted);
                setCaptureHint(null);
              } else {
                setCaptureHint("Use Ctrl/Alt/Meta + key, or Esc/F1-F12.");
              }
            }}
          />
        </label>
        <Show when={captureHint()}>
          {(msg) => <p class="inspector-section__note">{msg()}</p>}
        </Show>
        <button
          type="button"
          class="bar-chip"
          disabled={!captured()}
          onClick={() => {
            if (captured()) {
              props.onAddCap(captured());
              setCaptured("");
              setCaptureHint(null);
            }
          }}
        >
          + Add at Playhead
        </button>
      </div>
      <Show when={hud().events.length > 0}>
        <div
          class="shortcut-event-list"
          role="list"
          aria-label="Shortcut events"
        >
          <For each={hud().events}>
            {(ev) => (
              <div class="shortcut-event-row" role="listitem">
                <button
                  type="button"
                  class="shortcut-event-row__jump tabular-nums"
                  onClick={() => props.onSeek(ev.t_us)}
                >
                  <span>{ev.label}</span>
                  <span class="shortcut-event-row__time">
                    {formatTimecodeUs(ev.t_us)}
                  </span>
                </button>
                <button
                  type="button"
                  class="bar-chip bar-chip--warn"
                  aria-label={`Delete ${ev.label}`}
                  onClick={() => props.onDeleteCap(ev.id)}
                >
                  Del
                </button>
              </div>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
