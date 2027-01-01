import { For, Show } from "solid-js";
import {
  ANNOTATION_COLOR_SWATCHES,
  MIN_OVERLAY_DURATION_US,
} from "../../annotationModel";
import type { AnnotationItem, AnnotationKind } from "../../ipc";

export interface AnnotationInspectorSectionProps {
  annotation: AnnotationItem;
  durationUs: number;
  onUpdate: (
    patch: Partial<AnnotationItem>,
    label: string,
    mergeKey?: string,
  ) => void;
  onDelete: () => void;
}

const ANNOTATION_KINDS: ReadonlyArray<{ id: AnnotationKind; label: string }> = [
  { id: "arrow", label: "Arrow" },
  { id: "box", label: "Box" },
  { id: "callout", label: "Callout" },
];

export function AnnotationInspectorSection(
  props: AnnotationInspectorSectionProps,
) {
  const a = () => props.annotation;
  const maxMs = () => Math.max(250, Math.round(props.durationUs / 1000));

  return (
    <div class="inspector-section" data-panel="annotation">
      <div class="inspector-header">
        <h2 class="inspector-section__title">Annotation</h2>
      </div>
      <div class="inspector-field">
        <span>Type</span>
        <fieldset class="settings-segment" aria-label="Annotation type">
          <For each={ANNOTATION_KINDS}>
            {(opt) => (
              <button
                type="button"
                class="settings-segment__btn"
                aria-pressed={a().kind === opt.id}
                onClick={() =>
                  props.onUpdate(
                    { kind: opt.id },
                    `Annotation type: ${opt.label}`,
                  )
                }
              >
                {opt.label}
              </button>
            )}
          </For>
        </fieldset>
      </div>
      <Show when={a().kind === "callout"}>
        <label class="inspector-field">
          <span>Callout Text</span>
          <input
            type="text"
            value={a().text}
            placeholder="Label or note"
            onInput={(e) =>
              props.onUpdate(
                { text: e.currentTarget.value },
                "Callout text",
                `annot.${a().id}.text`,
              )
            }
          />
        </label>
        <label class="inspector-field">
          <span class="tabular-nums">
            Font Size ({Math.round(a().font_size_px)} px)
          </span>
          <input
            type="range"
            min={12}
            max={48}
            step={1}
            value={a().font_size_px}
            onInput={(e) =>
              props.onUpdate(
                { font_size_px: Number(e.currentTarget.value) },
                "Callout font size",
                `annot.${a().id}.font`,
              )
            }
          />
        </label>
      </Show>
      <Show when={a().kind !== "callout"}>
        <label class="inspector-field">
          <span class="tabular-nums">
            Stroke Width ({Math.round(a().stroke_width_px)} px)
          </span>
          <input
            type="range"
            min={2}
            max={12}
            step={1}
            value={a().stroke_width_px}
            onInput={(e) =>
              props.onUpdate(
                { stroke_width_px: Number(e.currentTarget.value) },
                "Annotation stroke",
                `annot.${a().id}.stroke`,
              )
            }
          />
        </label>
      </Show>
      <div class="inspector-field">
        <span>Color</span>
        <div
          class="inspector-swatches"
          role="group"
          aria-label="Annotation color"
        >
          <For each={ANNOTATION_COLOR_SWATCHES}>
            {(hex) => (
              <button
                type="button"
                class="inspector-swatch"
                style={{ "background-color": hex }}
                aria-label={`Color ${hex}`}
                aria-pressed={a().color.toUpperCase() === hex}
                onClick={() =>
                  props.onUpdate({ color: hex }, "Annotation color")
                }
              />
            )}
          </For>
          <input
            type="color"
            class="inspector-swatch-picker"
            aria-label="Custom annotation color"
            value={a().color}
            onInput={(e) =>
              props.onUpdate(
                { color: e.currentTarget.value },
                "Annotation color",
                `annot.${a().id}.color`,
              )
            }
          />
        </div>
      </div>
      <div class="inspector-field-grid">
        <label class="inspector-field">
          <span>Start (ms)</span>
          <input
            type="number"
            class="tabular-nums"
            min={0}
            max={maxMs()}
            value={Math.round(a().start_us / 1000)}
            onInput={(e) => {
              const nextStartUs = Math.max(
                0,
                Math.min(
                  a().end_us - MIN_OVERLAY_DURATION_US,
                  Math.round(Number(e.currentTarget.value) * 1000),
                ),
              );
              props.onUpdate(
                { start_us: nextStartUs },
                "Annotation start",
                `annot.${a().id}.start`,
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
            value={Math.round(a().end_us / 1000)}
            onInput={(e) => {
              const nextEndUs = Math.min(
                props.durationUs,
                Math.max(
                  a().start_us + MIN_OVERLAY_DURATION_US,
                  Math.round(Number(e.currentTarget.value) * 1000),
                ),
              );
              props.onUpdate(
                { end_us: nextEndUs },
                "Annotation end",
                `annot.${a().id}.end`,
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
        Delete Annotation
      </button>
    </div>
  );
}
