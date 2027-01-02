import { Show, createMemo, createSignal } from "solid-js";
import type { SilenceRange } from "../../ipc";

export interface SilenceTrimSectionProps {
  onDetectSilences: (options: {
    thresholdDb: number;
    minSilenceMs: number;
    paddingMs: number;
  }) => Promise<Array<SilenceRange>>;
  onCutSilences: (ranges: ReadonlyArray<SilenceRange>) => void;
}

export function SilenceTrimSection(props: SilenceTrimSectionProps) {
  const [thresholdDb, setThresholdDb] = createSignal(-38);
  const [minSilenceMs, setMinSilenceMs] = createSignal(600);
  const [paddingMs] = createSignal(80);
  const [detecting, setDetecting] = createSignal(false);
  const [detected, setDetected] = createSignal<Array<SilenceRange> | null>(
    null,
  );
  const [errorMsg, setErrorMsg] = createSignal<string | null>(null);

  const savedSec = createMemo(() => {
    const list = detected();
    if (!list || list.length === 0) {
      return 0;
    }
    const us = list.reduce(
      (sum, r) => sum + Math.max(0, r.end_us - r.start_us),
      0,
    );
    return us / 1_000_000;
  });

  const handleDetect = async () => {
    setErrorMsg(null);
    setDetecting(true);
    try {
      const ranges = await props.onDetectSilences({
        thresholdDb: thresholdDb(),
        minSilenceMs: minSilenceMs(),
        paddingMs: paddingMs(),
      });
      setDetected(ranges);
    } catch (error) {
      setErrorMsg(
        error instanceof Error ? error.message : "Silence detection failed.",
      );
    } finally {
      setDetecting(false);
    }
  };

  return (
    <div class="inspector-subgroup silence-trim">
      <div class="inspector-header">
        <h2 class="inspector-section__title">Silence Removal</h2>
      </div>
      <label class="inspector-field">
        <span class="tabular-nums">Threshold ({thresholdDb()} dB)</span>
        <input
          type="range"
          min={-50}
          max={-20}
          step={1}
          value={thresholdDb()}
          onInput={(e) => setThresholdDb(Number(e.currentTarget.value))}
        />
      </label>
      <label class="inspector-field">
        <span class="tabular-nums">Min Pause ({minSilenceMs()} ms)</span>
        <input
          type="range"
          min={300}
          max={2500}
          step={50}
          value={minSilenceMs()}
          onInput={(e) => setMinSilenceMs(Number(e.currentTarget.value))}
        />
      </label>
      <div class="silence-trim__actions">
        <button
          type="button"
          class="bar-chip"
          disabled={detecting()}
          onClick={() => void handleDetect()}
        >
          {detecting() ? "Scanning…" : "Detect Silences"}
        </button>
        <Show when={(detected()?.length ?? 0) > 0}>
          <button
            type="button"
            class="bar-chip bar-chip--warn"
            onClick={() => {
              const list = detected();
              if (list && list.length > 0) {
                props.onCutSilences(list);
                setDetected(null);
              }
            }}
          >
            Cut Silences
          </button>
        </Show>
      </div>
      <Show when={detected()}>
        {(list) => (
          <p class="inspector-section__note tabular-nums">
            {list().length === 0
              ? "No silent gaps found above minimum duration."
              : `${list().length} ${list().length === 1 ? "gap" : "gaps"} found · saves ${savedSec().toFixed(1)}s`}
          </p>
        )}
      </Show>
      <Show when={errorMsg()}>
        {(msg) => <p class="inspector-section__note">{msg()}</p>}
      </Show>
    </div>
  );
}
