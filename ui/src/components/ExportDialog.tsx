import {
  For,
  Show,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
} from "solid-js";
import {
  DEFAULT_GIF_MAX_WIDTH,
  EXPORT_PRESETS,
  buildDefaultExportFilename,
  estimateExportFileSizeBytes,
  formatElapsedDuration,
  formatEtaMs,
  formatFileSize,
  getAvailableFpsOptions,
  getExportPreset,
  isExportActive,
  normalizeExportPresetId,
  resolveEffectiveOutputDimensions,
  sanitizeExportFilenameStem,
  snapGifFps,
} from "../exportModel";
import type { ExportPresetId } from "../exportModel";
import type { ExportJobStatus, ProjectFile } from "../ipc";
import { computeSpeedAdjustedDurationUs } from "../speedModel";
import { formatTimecodeUs } from "../telemetryDebugModel";
import {
  assessExportResolutionPresets,
  computeCroppedLosslessZoomLimit,
  exceedsLosslessZoom,
  getMaxProjectZoomScale,
  resolveAspectDimensions,
} from "../zoom";
import { ExportIcon, StopIcon } from "./icons/Icons";

export interface ExportDialogProps {
  open: boolean;
  project: ProjectFile;
  recordingFolder: string;
  sourceDims: { width: number; height: number };
  durationUs: number;
  frameRateHint: number;
  exportStatus: ExportJobStatus;
  onClose: () => void;
  onUpdateExportSettings: (
    patch: Partial<ProjectFile["export"]>,
    label: string,
  ) => void;
  onStartExport: (options: {
    preset: ExportPresetId;
    width: number;
    height: number;
    fps: number;
    quality: number;
    gifMaxWidth?: number;
    fileName: string;
  }) => Promise<void> | void;
  onCancelExport: () => Promise<void> | void;
  onRevealOutput: (outputPath: string) => Promise<void> | void;
  onResetStatus: () => void;
}

export function ExportDialog(props: ExportDialogProps) {
  const [fileNameStem, setFileNameStem] = createSignal("");
  const [userEditedName, setUserEditedName] = createSignal(false);
  const [starting, setStarting] = createSignal(false);
  const [localError, setLocalError] = createSignal<string | null>(null);
  let dialogRef: HTMLDialogElement | undefined;

  const selectedPreset = createMemo(() =>
    getExportPreset(props.project.export.preset),
  );

  const keptDurationUs = createMemo(() => {
    const kept = computeSpeedAdjustedDurationUs(
      props.project.edits,
      props.project.speed_segments,
      props.durationUs,
    );
    return kept > 0 ? kept : props.durationUs;
  });

  const maxProjectZoom = createMemo(() =>
    getMaxProjectZoomScale(props.project.zoom.segments),
  );

  const resolutionOptions = createMemo(() =>
    assessExportResolutionPresets(
      props.sourceDims.width,
      props.sourceDims.height,
      maxProjectZoom(),
    ),
  );

  const recommendedResolution = createMemo(
    () =>
      resolutionOptions().find((opt) => opt.recommended) ??
      resolutionOptions()[0],
  );

  const effectiveDims = createMemo(() => {
    const aspectDims = resolveAspectDimensions(
      props.project.frame.aspect_ratio,
      props.project.export.resolution.width,
      props.project.export.resolution.height,
    );
    return resolveEffectiveOutputDimensions(
      selectedPreset().id,
      aspectDims.width,
      aspectDims.height,
      selectedPreset().gifMaxWidth ?? DEFAULT_GIF_MAX_WIDTH,
    );
  });

  const fpsOptions = createMemo(() =>
    getAvailableFpsOptions(selectedPreset().id, props.frameRateHint),
  );

  const effectiveFps = createMemo(() => {
    const preset = selectedPreset();
    const raw = Math.max(1, Math.round(props.project.export.fps || 60));
    if (preset.id === "gif") {
      return snapGifFps(raw);
    }
    return raw;
  });

  const effectiveZMax = createMemo(() =>
    computeCroppedLosslessZoomLimit(
      props.sourceDims.width,
      props.sourceDims.height,
      props.project.frame.crop,
      effectiveDims().width,
      effectiveDims().height,
    ),
  );

  const exceedsZMax = createMemo(() =>
    exceedsLosslessZoom(maxProjectZoom(), effectiveZMax()),
  );

  const hasEnabledAudio = createMemo(() => {
    if (selectedPreset().muted) {
      return false;
    }
    const tracks = props.project.audio.tracks;
    return !tracks.system.muted || !tracks.mic.muted;
  });

  const estimatedBytes = createMemo(() =>
    estimateExportFileSizeBytes({
      presetId: selectedPreset().id,
      width: effectiveDims().width,
      height: effectiveDims().height,
      fps: effectiveFps(),
      durationUs: keptDurationUs(),
      quality: props.project.export.quality,
      hasAudio: hasEnabledAudio(),
      gifMaxWidth: selectedPreset().gifMaxWidth,
    }),
  );

  const activeJob = createMemo(() => isExportActive(props.exportStatus.phase));

  createEffect(() => {
    void props.recordingFolder;
    setUserEditedName(false);
  });

  createEffect(() => {
    const folder = props.recordingFolder;
    const presetId = selectedPreset().id;
    if (!props.open) {
      setUserEditedName(false);
      return;
    }
    if (!userEditedName()) {
      setFileNameStem(buildDefaultExportFilename(folder, presetId));
    }
  });

  createEffect(() => {
    if (!props.open) {
      return;
    }
    setLocalError(null);
    const prevFocus =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;

    const getFocusable = (): Array<HTMLElement> =>
      Array.from(
        dialogRef?.querySelectorAll<HTMLElement>(
          'button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])',
        ) ?? [],
      );

    queueMicrotask(() => {
      const focusable = getFocusable();
      if (focusable.length > 0) {
        focusable[0].focus();
      } else {
        dialogRef?.focus();
      }
    });

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        props.onClose();
        return;
      }
      if (e.key === "Tab") {
        const focusable = getFocusable();
        if (focusable.length === 0) {
          e.preventDefault();
          return;
        }
        const first = focusable[0];
        const last = focusable.at(-1);
        if (!last) {
          return;
        }
        const active = document.activeElement as HTMLElement | null;
        if (!active || !dialogRef?.contains(active)) {
          e.preventDefault();
          (e.shiftKey ? last : first).focus();
        } else if (e.shiftKey && active === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && active === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    onCleanup(() => {
      window.removeEventListener("keydown", onKeyDown);
      if (prevFocus?.isConnected) {
        prevFocus.focus();
      }
    });
  });

  const handleSelectPreset = (presetId: ExportPresetId) => {
    const spec = getExportPreset(presetId);
    const nextFps =
      spec.id === "gif"
        ? snapGifFps(props.project.export.fps)
        : props.project.export.fps;
    props.onUpdateExportSettings(
      {
        preset: spec.id,
        codec: spec.codec,
        quality: spec.defaultQuality,
        fps: nextFps,
      },
      `Set export preset ${spec.shortLabel}`,
    );
  };

  const handleStart = async () => {
    setLocalError(null);
    setStarting(true);
    try {
      const preset = selectedPreset();
      const dims = effectiveDims();
      const stem = sanitizeExportFilenameStem(
        fileNameStem() ||
          buildDefaultExportFilename(props.recordingFolder, preset.id),
      );
      await props.onStartExport({
        preset: normalizeExportPresetId(preset.id),
        width: dims.width,
        height: dims.height,
        fps: effectiveFps(),
        quality: props.project.export.quality || preset.defaultQuality,
        gifMaxWidth: preset.gifMaxWidth,
        fileName: stem,
      });
    } catch (error) {
      setLocalError(String(error));
    } finally {
      setStarting(false);
    }
  };

  const audioSummaryLabel = createMemo(() => {
    const preset = selectedPreset();
    if (preset.muted) {
      return "Muted loop";
    }
    const tracks = props.project.audio.tracks;
    const parts: Array<string> = [];
    if (!tracks.system.muted) {
      parts.push("System");
    }
    if (!tracks.mic.muted) {
      parts.push(tracks.mic.denoise_rnnoise ? "Mic + RNNoise" : "Mic");
    }
    return parts.length > 0 ? parts.join(" + ") : "Audio muted";
  });

  return (
    <Show when={props.open}>
      <div class="export-backdrop">
        <button
          type="button"
          class="export-backdrop__scrim"
          aria-label="Close export dialog"
          tabIndex={-1}
          onClick={props.onClose}
        />
        <dialog
          ref={dialogRef}
          tabIndex={-1}
          open
          class="export-dialog glass-surface"
          aria-modal="true"
          aria-labelledby="export-dialog-title"
        >
          <header class="export-dialog__header">
            <div class="export-dialog__title-group">
              <ExportIcon size={20} active={activeJob()} />
              <div>
                <h2 id="export-dialog-title" class="export-dialog__title">
                  Export Video
                </h2>
                <p class="export-dialog__subtitle tabular-nums">
                  Source {props.sourceDims.width}×{props.sourceDims.height} ·
                  Kept {formatTimecodeUs(keptDurationUs())} · Max zoom{" "}
                  {maxProjectZoom().toFixed(2)}x
                </p>
              </div>
            </div>
            <button
              type="button"
              class="bar-chip"
              onClick={props.onClose}
              title={
                activeJob()
                  ? "Close dialog and continue export in background (Esc)"
                  : "Close export dialog (Esc)"
              }
            >
              {activeJob() ? "Background" : "Close"}
            </button>
          </header>

          <Show
            when={activeJob()}
            fallback={
              <div class="export-dialog__body">
                <Show when={props.exportStatus.phase === "completed"}>
                  <output class="export-banner export-banner--done">
                    <div class="export-banner__copy">
                      <strong>Export complete</strong>
                      <span class="tabular-nums">
                        {props.exportStatus.file_name} ·{" "}
                        {props.exportStatus.width}×{props.exportStatus.height} @{" "}
                        {props.exportStatus.fps} fps ·{" "}
                        {formatFileSize(props.exportStatus.bytes_written ?? 0)}{" "}
                        in{" "}
                        {formatElapsedDuration(props.exportStatus.elapsed_ms)}
                        {props.exportStatus.audio_rnnoise_applied
                          ? " · RNNoise"
                          : ""}
                      </span>
                    </div>
                    <div class="export-banner__actions">
                      <button
                        type="button"
                        class="bar-chip bar-chip--export"
                        onClick={() =>
                          void props.onRevealOutput(
                            props.exportStatus.output_path,
                          )
                        }
                      >
                        Open Folder
                      </button>
                      <button
                        type="button"
                        class="bar-chip"
                        onClick={props.onResetStatus}
                      >
                        Dismiss
                      </button>
                    </div>
                  </output>
                </Show>

                <Show when={props.exportStatus.phase === "cancelled"}>
                  <output class="export-banner export-banner--muted">
                    <div class="export-banner__copy">
                      <strong>Export cancelled</strong>
                      <span>
                        Stopped cleanly and removed partial output file.
                      </span>
                    </div>
                    <button
                      type="button"
                      class="bar-chip"
                      onClick={props.onResetStatus}
                    >
                      Dismiss
                    </button>
                  </output>
                </Show>

                <Show
                  when={props.exportStatus.phase === "failed" || localError()}
                >
                  <div class="export-banner export-banner--error" role="alert">
                    <div class="export-banner__copy">
                      <strong>Export failed</strong>
                      <span>
                        {localError() ??
                          props.exportStatus.error ??
                          "Unknown export error"}
                      </span>
                    </div>
                    <button
                      type="button"
                      class="bar-chip"
                      onClick={() => {
                        setLocalError(null);
                        props.onResetStatus();
                      }}
                    >
                      Dismiss
                    </button>
                  </div>
                </Show>

                <section class="export-section" aria-label="Delivery preset">
                  <div class="export-section__head">
                    <span class="export-section__label">Preset</span>
                    <span class="export-section__meta">
                      {selectedPreset().detail}
                    </span>
                  </div>
                  <div class="export-preset-grid">
                    <For each={EXPORT_PRESETS}>
                      {(preset) => {
                        const isSelected = () =>
                          selectedPreset().id === preset.id;
                        return (
                          <button
                            type="button"
                            class="export-option"
                            classList={{
                              "export-option--selected": isSelected(),
                            }}
                            aria-pressed={isSelected()}
                            onClick={() => handleSelectPreset(preset.id)}
                          >
                            <span class="export-option__title">
                              {preset.shortLabel}
                            </span>
                            <span class="export-option__sub">
                              .{preset.containerExt}
                              {preset.looping ? " · Loop" : ""}
                            </span>
                          </button>
                        );
                      }}
                    </For>
                  </div>
                </section>

                <section
                  class="export-section"
                  aria-label="Output resolution and lossless zoom limit"
                >
                  <div class="export-section__head">
                    <span class="export-section__label">
                      Resolution &amp; Lossless Zoom Limit (Z_max)
                    </span>
                    <span class="export-section__meta tabular-nums">
                      Sharp up to {effectiveZMax().toFixed(2)}x
                    </span>
                  </div>
                  <div class="export-res-grid">
                    <For each={resolutionOptions()}>
                      {(opt) => {
                        const isSelected = () =>
                          props.project.export.resolution.width === opt.width &&
                          props.project.export.resolution.height === opt.height;
                        return (
                          <button
                            type="button"
                            class="export-option tabular-nums"
                            classList={{
                              "export-option--selected": isSelected(),
                            }}
                            aria-pressed={isSelected()}
                            onClick={() =>
                              props.onUpdateExportSettings(
                                {
                                  resolution: {
                                    width: opt.width,
                                    height: opt.height,
                                  },
                                },
                                `Set export resolution ${opt.label}`,
                              )
                            }
                          >
                            <span class="export-option__row">
                              <span class="export-option__title">
                                {opt.label}
                              </span>
                              <Show when={opt.recommended}>
                                <span class="export-badge export-badge--rec">
                                  Recommended
                                </span>
                              </Show>
                            </span>
                            <span class="export-option__sub">
                              {opt.width}×{opt.height} · Z_max{" "}
                              {opt.zMax.toFixed(2)}x
                              {opt.keepsZoomLossless ? " · Lossless" : ""}
                            </span>
                          </button>
                        );
                      }}
                    </For>
                  </div>

                  <Show when={selectedPreset().id === "gif"}>
                    <p class="export-hint tabular-nums">
                      GIF output clamps width to{" "}
                      {selectedPreset().gifMaxWidth ?? DEFAULT_GIF_MAX_WIDTH} px
                      ({effectiveDims().width}×{effectiveDims().height} · Sharp
                      up to {effectiveZMax().toFixed(2)}x) with centisecond
                      frame cadence (50 / 33 / 25 fps).
                    </p>
                  </Show>

                  <Show when={exceedsZMax() && recommendedResolution()}>
                    {(rec) => (
                      <div class="export-zmax-note tabular-nums">
                        <span>
                          Zoom reaches {maxProjectZoom().toFixed(2)}x, exceeding{" "}
                          {effectiveZMax().toFixed(2)}x lossless limit at{" "}
                          {effectiveDims().width}×{effectiveDims().height}.
                        </span>
                        <Show
                          when={
                            rec().width !==
                              props.project.export.resolution.width ||
                            rec().height !==
                              props.project.export.resolution.height
                          }
                        >
                          <button
                            type="button"
                            class="bar-chip"
                            onClick={() =>
                              props.onUpdateExportSettings(
                                {
                                  resolution: {
                                    width: rec().width,
                                    height: rec().height,
                                  },
                                },
                                `Use recommended ${rec().label}`,
                              )
                            }
                          >
                            Use {rec().label} ({rec().zMax.toFixed(2)}x)
                          </button>
                        </Show>
                      </div>
                    )}
                  </Show>
                </section>

                <section class="export-section export-row-split">
                  <div class="export-field">
                    <span class="export-section__label">Frame Rate</span>
                    <div class="export-fps-row">
                      <For each={fpsOptions()}>
                        {(fps) => {
                          const isSelected = () => effectiveFps() === fps;
                          return (
                            <button
                              type="button"
                              class="bar-chip tabular-nums"
                              aria-pressed={isSelected()}
                              onClick={() =>
                                props.onUpdateExportSettings(
                                  { fps },
                                  `Set export FPS ${fps}`,
                                )
                              }
                            >
                              {fps} fps
                            </button>
                          );
                        }}
                      </For>
                    </div>
                  </div>

                  <label class="export-field">
                    <span class="export-section__label">Output File</span>
                    <div class="export-filename-wrap">
                      <input
                        type="text"
                        class="export-filename-input"
                        value={fileNameStem()}
                        aria-label="Export filename"
                        maxLength={96}
                        onInput={(e) => {
                          setUserEditedName(true);
                          setFileNameStem(e.currentTarget.value);
                        }}
                      />
                      <span class="export-filename-ext tabular-nums">
                        .{selectedPreset().containerExt}
                      </span>
                    </div>
                  </label>
                </section>

                <footer class="export-dialog__footer">
                  <div class="export-estimate tabular-nums">
                    <span class="export-estimate__size">
                      Est. {formatFileSize(estimatedBytes())}
                    </span>
                    <span class="export-estimate__meta">
                      {effectiveDims().width}×{effectiveDims().height} @{" "}
                      {effectiveFps()} fps · {audioSummaryLabel()}
                    </span>
                  </div>
                  <div class="export-dialog__actions">
                    <button
                      type="button"
                      class="bar-chip"
                      onClick={props.onClose}
                    >
                      Cancel
                    </button>
                    <button
                      type="button"
                      class="bar-chip bar-chip--export"
                      disabled={starting()}
                      onClick={() => void handleStart()}
                    >
                      <ExportIcon size={20} active={starting()} />
                      <span>{starting() ? "Starting…" : "Start Export"}</span>
                    </button>
                  </div>
                </footer>
              </div>
            }
          >
            <div class="export-progress-view">
              <div class="export-progress-meta">
                <span class="export-progress-meta__file">
                  {props.exportStatus.file_name || "Exporting…"}
                </span>
                <span class="export-progress-meta__spec tabular-nums">
                  {props.exportStatus.preset_label} · {props.exportStatus.width}
                  ×{props.exportStatus.height} @ {props.exportStatus.fps} fps
                </span>
              </div>

              <progress
                class="export-progress-bar"
                aria-label="Export progress"
                max={100}
                value={Math.min(
                  100,
                  Math.max(0, Math.round(props.exportStatus.progress_pct)),
                )}
              />

              <div class="export-progress-stats tabular-nums">
                <span>
                  {Math.round(props.exportStatus.progress_pct)}%
                  <Show when={props.exportStatus.total_frames > 0}>
                    {" "}
                    ({props.exportStatus.frames_encoded}/
                    {props.exportStatus.total_frames} frames)
                  </Show>
                </span>
                <span>
                  {props.exportStatus.phase === "cancelling"
                    ? "Cancelling & removing partial file…"
                    : `${formatElapsedDuration(props.exportStatus.elapsed_ms)} · ${formatEtaMs(props.exportStatus.eta_ms)}`}
                </span>
              </div>

              <p class="export-hint">
                You can continue editing while this export finishes in the
                background.
              </p>

              <footer class="export-dialog__footer">
                <button
                  type="button"
                  class="bar-chip"
                  disabled={props.exportStatus.phase === "cancelling"}
                  onClick={() => void props.onCancelExport()}
                >
                  <StopIcon size={20} />
                  <span>
                    {props.exportStatus.phase === "cancelling"
                      ? "Cancelling…"
                      : "Cancel Export"}
                  </span>
                </button>
                <button
                  type="button"
                  class="bar-chip bar-chip--export"
                  onClick={props.onClose}
                >
                  Continue in Background
                </button>
              </footer>
            </div>
          </Show>
        </dialog>
      </div>
    </Show>
  );
}
