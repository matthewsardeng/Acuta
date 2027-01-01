import { For } from "solid-js";
import type { SpeedSegment } from "../../ipc";
import {
  MIN_SPEED_SEGMENT_DURATION_US,
  SPEED_RATE_PRESETS,
  clampSpeedRate,
} from "../../speedModel";

export interface SpeedInspectorSectionProps {
  segment: SpeedSegment;
  durationUs: number;
  onUpdate: (
    patch: Partial<SpeedSegment>,
    label: string,
    mergeKey?: string,
  ) => void;
  onDelete: () => void;
}

export function SpeedInspectorSection(props: SpeedInspectorSectionProps) {
  const seg = () => props.segment;
  const maxMs = () => Math.max(250, Math.round(props.durationUs / 1000));

  return (
    <div class="inspector-section" data-panel="speed_segment">
      <div class="inspector-header">
        <h2 class="inspector-section__title">Speed Ramp</h2>
      </div>
      <div class="inspector-field">
        <span>Rate Presets</span>
        <div
          class="speed-preset-grid"
          role="group"
          aria-label="Speed rate presets"
        >
          <For each={SPEED_RATE_PRESETS}>
            {(rate) => (
              <button
                type="button"
                class="settings-segment__btn tabular-nums"
                aria-pressed={Math.abs(seg().rate - rate) < 0.01}
                onClick={() => props.onUpdate({ rate }, `Speed ${rate}x`)}
              >
                {rate}x
              </button>
            )}
          </For>
        </div>
      </div>
      <label class="inspector-field">
        <span class="tabular-nums">Speed ({seg().rate.toFixed(2)}x)</span>
        <input
          type="range"
          min={0.25}
          max={4.0}
          step={0.05}
          value={seg().rate}
          onInput={(e) =>
            props.onUpdate(
              { rate: clampSpeedRate(Number(e.currentTarget.value)) },
              "Speed rate",
              `speed.${seg().id}.rate`,
            )
          }
        />
      </label>
      <div class="inspector-field-grid">
        <label class="inspector-field">
          <span>Start (ms)</span>
          <input
            type="number"
            class="tabular-nums"
            min={0}
            max={maxMs()}
            value={Math.round(seg().start_us / 1000)}
            onInput={(e) => {
              const nextStartUs = Math.max(
                0,
                Math.min(
                  seg().end_us - MIN_SPEED_SEGMENT_DURATION_US,
                  Math.round(Number(e.currentTarget.value) * 1000),
                ),
              );
              props.onUpdate(
                { start_us: nextStartUs },
                "Speed start",
                `speed.${seg().id}.start`,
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
            value={Math.round(seg().end_us / 1000)}
            onInput={(e) => {
              const nextEndUs = Math.min(
                props.durationUs,
                Math.max(
                  seg().start_us + MIN_SPEED_SEGMENT_DURATION_US,
                  Math.round(Number(e.currentTarget.value) * 1000),
                ),
              );
              props.onUpdate(
                { end_us: nextEndUs },
                "Speed end",
                `speed.${seg().id}.end`,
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
        Delete Speed Ramp
      </button>
    </div>
  );
}
