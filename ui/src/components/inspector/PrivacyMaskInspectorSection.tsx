import { For, Show } from "solid-js";
import {
  ANNOTATION_COLOR_SWATCHES,
  MIN_OVERLAY_DURATION_US,
} from "../../annotationModel";
import type { PrivacyMask, PrivacyMaskKind } from "../../ipc";

export interface PrivacyMaskInspectorSectionProps {
  mask: PrivacyMask;
  durationUs: number;
  onUpdate: (
    patch: Partial<PrivacyMask>,
    label: string,
    mergeKey?: string,
  ) => void;
  onDelete: () => void;
}

const MASK_KINDS: ReadonlyArray<{ id: PrivacyMaskKind; label: string }> = [
  { id: "pixelate", label: "Pixelate" },
  { id: "blur", label: "Blur" },
  { id: "solid", label: "Solid" },
];

export function PrivacyMaskInspectorSection(
  props: PrivacyMaskInspectorSectionProps,
) {
  const m = () => props.mask;
  const maxMs = () => Math.max(250, Math.round(props.durationUs / 1000));

  return (
    <div class="inspector-section" data-panel="privacy_mask">
      <div class="inspector-header">
        <h2 class="inspector-section__title">Privacy Mask</h2>
      </div>
      <div class="inspector-field">
        <span>Mode</span>
        <fieldset class="settings-segment" aria-label="Privacy mask mode">
          <For each={MASK_KINDS}>
            {(opt) => (
              <button
                type="button"
                class="settings-segment__btn"
                aria-pressed={m().kind === opt.id}
                onClick={() =>
                  props.onUpdate({ kind: opt.id }, `Mask mode: ${opt.label}`)
                }
              >
                {opt.label}
              </button>
            )}
          </For>
        </fieldset>
      </div>
      <Show when={m().kind !== "solid"}>
        <label class="inspector-field">
          <span class="tabular-nums">
            Strength ({Math.round(m().strength)} px)
          </span>
          <input
            type="range"
            min={6}
            max={48}
            step={1}
            value={m().strength}
            onInput={(e) =>
              props.onUpdate(
                { strength: Number(e.currentTarget.value) },
                "Mask strength",
                `mask.${m().id}.strength`,
              )
            }
          />
        </label>
      </Show>
      <Show when={m().kind === "solid"}>
        <div class="inspector-field">
          <span>Fill Color</span>
          <div class="inspector-swatches" role="group" aria-label="Mask color">
            <For each={ANNOTATION_COLOR_SWATCHES}>
              {(hex) => (
                <button
                  type="button"
                  class="inspector-swatch"
                  style={{ "background-color": hex }}
                  aria-label={`Mask color ${hex}`}
                  aria-pressed={m().color.toUpperCase() === hex}
                  onClick={() => props.onUpdate({ color: hex }, "Mask color")}
                />
              )}
            </For>
          </div>
        </div>
      </Show>
      <label class="inspector-field">
        <span class="tabular-nums">
          Corner Radius ({Math.round(m().corner_radius_px)} px)
        </span>
        <input
          type="range"
          min={0}
          max={32}
          step={1}
          value={m().corner_radius_px}
          onInput={(e) =>
            props.onUpdate(
              { corner_radius_px: Number(e.currentTarget.value) },
              "Mask radius",
              `mask.${m().id}.radius`,
            )
          }
        />
      </label>
      <div class="inspector-field-grid">
        <label class="inspector-field">
          <span class="tabular-nums">X ({Math.round(m().x * 100)}%)</span>
          <input
            type="range"
            min={0}
            max={95}
            step={1}
            value={Math.round(m().x * 100)}
            onInput={(e) => {
              const x = Number(e.currentTarget.value) / 100;
              props.onUpdate(
                { x, width: Math.min(m().width, Math.max(0.03, 1 - x)) },
                "Mask position",
                `mask.${m().id}.x`,
              );
            }}
          />
        </label>
        <label class="inspector-field">
          <span class="tabular-nums">Y ({Math.round(m().y * 100)}%)</span>
          <input
            type="range"
            min={0}
            max={95}
            step={1}
            value={Math.round(m().y * 100)}
            onInput={(e) => {
              const y = Number(e.currentTarget.value) / 100;
              props.onUpdate(
                { y, height: Math.min(m().height, Math.max(0.03, 1 - y)) },
                "Mask position",
                `mask.${m().id}.y`,
              );
            }}
          />
        </label>
        <label class="inspector-field">
          <span class="tabular-nums">
            Width ({Math.round(m().width * 100)}%)
          </span>
          <input
            type="range"
            min={3}
            max={100}
            step={1}
            value={Math.round(m().width * 100)}
            onInput={(e) => {
              const w = Math.min(
                1 - m().x,
                Number(e.currentTarget.value) / 100,
              );
              props.onUpdate(
                { width: Math.max(0.03, w) },
                "Mask size",
                `mask.${m().id}.w`,
              );
            }}
          />
        </label>
        <label class="inspector-field">
          <span class="tabular-nums">
            Height ({Math.round(m().height * 100)}%)
          </span>
          <input
            type="range"
            min={3}
            max={100}
            step={1}
            value={Math.round(m().height * 100)}
            onInput={(e) => {
              const h = Math.min(
                1 - m().y,
                Number(e.currentTarget.value) / 100,
              );
              props.onUpdate(
                { height: Math.max(0.03, h) },
                "Mask size",
                `mask.${m().id}.h`,
              );
            }}
          />
        </label>
      </div>
      <div class="inspector-field-grid">
        <label class="inspector-field">
          <span>Start (ms)</span>
          <input
            type="number"
            class="tabular-nums"
            min={0}
            max={maxMs()}
            value={Math.round(m().start_us / 1000)}
            onInput={(e) => {
              const nextStartUs = Math.max(
                0,
                Math.min(
                  m().end_us - MIN_OVERLAY_DURATION_US,
                  Math.round(Number(e.currentTarget.value) * 1000),
                ),
              );
              props.onUpdate(
                { start_us: nextStartUs },
                "Mask start",
                `mask.${m().id}.start`,
              );
            }}
          />
        </label>
        <label class="inspector-field">
          <span>End (ms)</span>
          <input
            type="number"
            class="tabular-nums"
            min={250}
            max={maxMs()}
            value={Math.round(m().end_us / 1000)}
            onInput={(e) => {
              const nextEndUs = Math.min(
                props.durationUs,
                Math.max(
                  m().start_us + MIN_OVERLAY_DURATION_US,
                  Math.round(Number(e.currentTarget.value) * 1000),
                ),
              );
              props.onUpdate(
                { end_us: nextEndUs },
                "Mask end",
                `mask.${m().id}.end`,
              );
            }}
          />
        </label>
      </div>
      <button
        type="button"
        class="bar-chip bar-chip--warn"
        onClick={props.onDelete}
      >
        Delete Mask
      </button>
    </div>
  );
}
