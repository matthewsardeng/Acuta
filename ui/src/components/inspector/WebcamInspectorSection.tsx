import { For, Show } from "solid-js";
import { ANNOTATION_COLOR_SWATCHES } from "../../annotationModel";
import type {
  WebcamSettings,
  WebcamShape,
  WebcamZoomBehavior,
} from "../../ipc";

export interface WebcamInspectorSectionProps {
  webcam: WebcamSettings;
  hasVideo: boolean;
  onUpdate: (
    patch: Partial<WebcamSettings>,
    label: string,
    mergeKey?: string,
  ) => void;
  onAttachFile: (file: File) => void;
  onClearVideo: () => void;
}

const SHAPES: ReadonlyArray<{ id: WebcamShape; label: string }> = [
  { id: "circle", label: "Circle" },
  { id: "rounded_rect", label: "Rounded" },
  { id: "square", label: "Square" },
];

const BEHAVIORS: ReadonlyArray<{ id: WebcamZoomBehavior; label: string }> = [
  { id: "keep", label: "Keep" },
  { id: "shrink", label: "Shrink" },
  { id: "dodge", label: "Dodge" },
];

export function WebcamInspectorSection(props: WebcamInspectorSectionProps) {
  const wc = () => props.webcam;

  return (
    <div class="inspector-section" data-panel="webcam">
      <div class="inspector-header">
        <h2 class="inspector-section__title">Webcam PiP</h2>
      </div>
      <label class="inspector-checkbox">
        <input
          type="checkbox"
          checked={wc().enabled}
          onChange={(e) =>
            props.onUpdate(
              { enabled: e.currentTarget.checked },
              "Toggle webcam PiP",
            )
          }
        />
        <span>Enable webcam overlay</span>
      </label>
      <div class="inspector-field">
        <span>Camera Track</span>
        <input
          type="file"
          accept="video/mp4,video/webm,video/quicktime"
          onChange={(e) => {
            const file = e.currentTarget.files?.[0];
            if (file) {
              props.onAttachFile(file);
            }
          }}
        />
        <Show when={props.hasVideo}>
          <button
            type="button"
            class="bar-chip bar-chip--warn"
            onClick={props.onClearVideo}
          >
            Remove Webcam Track
          </button>
        </Show>
      </div>
      <div class="inspector-field">
        <span>Shape</span>
        <fieldset class="settings-segment" aria-label="Webcam mask shape">
          <For each={SHAPES}>
            {(opt) => (
              <button
                type="button"
                class="settings-segment__btn"
                aria-pressed={wc().shape === opt.id}
                onClick={() =>
                  props.onUpdate(
                    { shape: opt.id },
                    `Webcam shape: ${opt.label}`,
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
          Size ({Math.round(wc().size_ratio * 100)}%)
        </span>
        <input
          type="range"
          min={10}
          max={45}
          step={1}
          value={Math.round(wc().size_ratio * 100)}
          onInput={(e) =>
            props.onUpdate(
              { size_ratio: Number(e.currentTarget.value) / 100 },
              "Webcam size",
              "webcam.size",
            )
          }
        />
      </label>
      <Show when={wc().shape === "rounded_rect"}>
        <label class="inspector-field">
          <span class="tabular-nums">
            Corner Radius ({Math.round(wc().corner_radius_px)} px)
          </span>
          <input
            type="range"
            min={0}
            max={48}
            step={2}
            value={wc().corner_radius_px}
            onInput={(e) =>
              props.onUpdate(
                { corner_radius_px: Number(e.currentTarget.value) },
                "Webcam radius",
                "webcam.radius",
              )
            }
          />
        </label>
      </Show>
      <label class="inspector-checkbox">
        <input
          type="checkbox"
          checked={wc().mirror_x}
          onChange={(e) =>
            props.onUpdate(
              { mirror_x: e.currentTarget.checked },
              "Mirror webcam",
            )
          }
        />
        <span>Mirror horizontally</span>
      </label>
      <label class="inspector-field">
        <span class="tabular-nums">
          Crop Zoom ({wc().crop_zoom.toFixed(2)}x)
        </span>
        <input
          type="range"
          min={1}
          max={2.5}
          step={0.05}
          value={wc().crop_zoom}
          onInput={(e) =>
            props.onUpdate(
              { crop_zoom: Number(e.currentTarget.value) },
              "Webcam crop zoom",
              "webcam.crop",
            )
          }
        />
      </label>
      <div class="inspector-field">
        <span>On Screen Zoom</span>
        <fieldset class="settings-segment" aria-label="Webcam zoom behavior">
          <For each={BEHAVIORS}>
            {(opt) => (
              <button
                type="button"
                class="settings-segment__btn"
                aria-pressed={wc().zoom_behavior === opt.id}
                onClick={() =>
                  props.onUpdate(
                    { zoom_behavior: opt.id },
                    `Webcam zoom: ${opt.label}`,
                  )
                }
              >
                {opt.label}
              </button>
            )}
          </For>
        </fieldset>
      </div>
      <Show when={wc().zoom_behavior === "shrink"}>
        <label class="inspector-field">
          <span class="tabular-nums">
            Shrink Scale ({Math.round(wc().shrink_scale * 100)}%)
          </span>
          <input
            type="range"
            min={35}
            max={100}
            step={5}
            value={Math.round(wc().shrink_scale * 100)}
            onInput={(e) =>
              props.onUpdate(
                { shrink_scale: Number(e.currentTarget.value) / 100 },
                "Webcam shrink scale",
                "webcam.shrink",
              )
            }
          />
        </label>
      </Show>
      <div class="inspector-field-grid">
        <label class="inspector-field">
          <span class="tabular-nums">
            Pos X ({Math.round(wc().pos_x * 100)}%)
          </span>
          <input
            type="range"
            min={5}
            max={95}
            step={1}
            value={Math.round(wc().pos_x * 100)}
            onInput={(e) =>
              props.onUpdate(
                { pos_x: Number(e.currentTarget.value) / 100 },
                "Webcam X",
                "webcam.x",
              )
            }
          />
        </label>
        <label class="inspector-field">
          <span class="tabular-nums">
            Pos Y ({Math.round(wc().pos_y * 100)}%)
          </span>
          <input
            type="range"
            min={5}
            max={95}
            step={1}
            value={Math.round(wc().pos_y * 100)}
            onInput={(e) =>
              props.onUpdate(
                { pos_y: Number(e.currentTarget.value) / 100 },
                "Webcam Y",
                "webcam.y",
              )
            }
          />
        </label>
      </div>
      <label class="inspector-field">
        <span class="tabular-nums">
          Border ({wc().border_width_px.toFixed(1)} px)
        </span>
        <input
          type="range"
          min={0}
          max={8}
          step={0.5}
          value={wc().border_width_px}
          onInput={(e) =>
            props.onUpdate(
              { border_width_px: Number(e.currentTarget.value) },
              "Webcam border width",
              "webcam.border_w",
            )
          }
        />
      </label>
      <div class="inspector-swatches" role="group" aria-label="Border color">
        <For each={ANNOTATION_COLOR_SWATCHES}>
          {(hex) => (
            <button
              type="button"
              class="inspector-swatch"
              style={{ "background-color": hex }}
              aria-label={`Border ${hex}`}
              aria-pressed={wc().border_color.toUpperCase() === hex}
              onClick={() =>
                props.onUpdate({ border_color: hex }, "Webcam border color")
              }
            />
          )}
        </For>
      </div>
      <label class="inspector-field">
        <span class="tabular-nums">
          Sync Offset ({wc().start_offset_ms} ms)
        </span>
        <input
          type="number"
          class="tabular-nums"
          min={-5000}
          max={5000}
          step={10}
          value={wc().start_offset_ms}
          onInput={(e) =>
            props.onUpdate(
              {
                start_offset_ms: Math.round(Number(e.currentTarget.value) || 0),
              },
              "Webcam sync offset",
              "webcam.offset",
            )
          }
        />
      </label>
    </div>
  );
}
