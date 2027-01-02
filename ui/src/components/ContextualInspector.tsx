import { For, Match, Show, Switch, createMemo, createSignal } from "solid-js";
import {
  DEFAULT_CAPTION_SETTINGS,
  createDefaultCaptionSegment,
} from "../captionModel";
import {
  addCaptionSegmentCommand,
  addShortcutCapCommand,
  removeAnnotationCommand,
  removeCaptionSegmentCommand,
  removePrivacyMaskCommand,
  removeShortcutCapCommand,
  removeSpeedSegmentCommand,
  removeZoomSegmentCommand,
  resolveInspectorPanel,
  updateAnnotationCommand,
  updateAudioCommand,
  updateCaptionSegmentCommand,
  updateCaptionsCommand,
  updateCursorCommand,
  updateEditsCommand,
  updateFrameCommand,
  updatePrivacyMaskCommand,
  updateShortcutHudCommand,
  updateSpeedSegmentCommand,
  updateWebcamCommand,
  updateZoomSegmentCommand,
} from "../editorModel";
import type {
  EditorCommand,
  EditorSelection,
  InspectorPanelKind,
} from "../editorModel";
import {
  ASPECT_RATIO_PRESETS,
  DEVICE_FRAME_OPTIONS,
  STUDIO_WALLPAPER_PRESETS,
  wallpaperPresetToBackground,
} from "../framingPresets";
import type {
  AnnotationItem,
  AutoZoomSettings,
  CaptionModelsResponse,
  CaptionSegment,
  ClickEffectStyle,
  DeviceFrameKind,
  EasingCurve,
  FrameBackground,
  OfflineTranscriptionResult,
  PaddingSides,
  PrivacyMask,
  ProjectFile,
  SilenceRange,
  SourceCrop,
  SpeedSegment,
  ZoomSegment,
} from "../ipc";
import {
  CURSOR_MOTION_PRESETS,
  smoothnessToSpring,
  springToSmoothness,
} from "../motionCoreWasm";
import type { BakedMotionTracks } from "../motionCoreWasm";
import {
  computeDeletedRanges,
  getClipTrimBounds,
  trimEndEdit,
  trimStartEdit,
} from "../timelineModel";
import {
  computeCroppedLosslessZoomLimit,
  computeCroppedSourceRect,
  exceedsLosslessZoom,
  formatLosslessZoom,
} from "../zoom";
import {
  DEFAULT_SHORTCUT_HUD_SETTINGS,
  DEFAULT_WEBCAM_SETTINGS,
  createDefaultShortcutCap,
} from "../webcamShortcutModel";
import { MicIcon, SpeakerIcon, TrimIcon, ZoomInIcon } from "./icons/Icons";
import { AnnotationInspectorSection } from "./inspector/AnnotationInspectorSection";
import { CaptionsInspectorSection } from "./inspector/CaptionsInspectorSection";
import { PrivacyMaskInspectorSection } from "./inspector/PrivacyMaskInspectorSection";
import { ShortcutHudInspectorSection } from "./inspector/ShortcutHudInspectorSection";
import { SilenceTrimSection } from "./inspector/SilenceTrimSection";
import { SpeedInspectorSection } from "./inspector/SpeedInspectorSection";
import { WebcamInspectorSection } from "./inspector/WebcamInspectorSection";

const CLICK_EFFECT_SWATCHES = [
  "#FFFFFF",
  "#111214",
  "#D92626",
  "#2563EB",
  "#059669",
] as const;

export { resolveInspectorPanel, type InspectorPanelKind };

export const NEUTRAL_BG_SWATCHES = [
  "#0c0c0e",
  "#141416",
  "#1c1c1f",
  "#252529",
  "#36363b",
] as const;

export const DEFAULT_GRADIENT_BG: Extract<
  FrameBackground,
  { kind: "gradient" }
> = {
  kind: "gradient",
  angle_deg: 135,
  stops: [
    { offset: 0, color: "#121316" },
    { offset: 1, color: "#27282e" },
  ],
};

export interface ContextualInspectorProps {
  project: ProjectFile | null;
  selection: EditorSelection;
  durationUs: number;
  sourceDims: { width: number; height: number };
  exportDims: { width: number; height: number };
  losslessZoomLimit: number;
  bakedTracks: BakedMotionTracks | null;
  onDispatch: (cmd: EditorCommand) => void;
  onApplyAutoZoom: (
    patch: Partial<AutoZoomSettings>,
    label: string,
    mergeKey?: string,
  ) => void;
  onSelect: (sel: EditorSelection) => void;
  cropEditMode?: boolean;
  onToggleCropEditMode?: () => void;
  onUseDesktopWallpaper?: () => void;
  wallpaperNotice?: string | null;
  onDetectSilences?: (options: {
    thresholdDb: number;
    minSilenceMs: number;
    paddingMs: number;
  }) => Promise<Array<SilenceRange>>;
  onCutSilences?: (ranges: ReadonlyArray<SilenceRange>) => void;
  hasWebcamVideo?: boolean;
  onAttachWebcamFile?: (file: File) => void;
  onClearWebcamVideo?: () => void;
  onSeek?: (timeUs: number) => void;
  currentTimeUs?: number;
  captionModels?: CaptionModelsResponse | null;
  captionBusyAction?: string | null;
  captionStatusNote?: string | null;
  onDownloadCaptionModel?: (modelId: string) => Promise<void>;
  onTranscribeCaptions?: (
    modelId: string,
  ) => Promise<OfflineTranscriptionResult | null>;
  onExportCaptions?: (format: "srt" | "vtt") => Promise<void>;
  onRefreshCaptionModels?: () => Promise<void>;
  onCutCaptionPhrase?: (seg: CaptionSegment) => void;
}

export function ContextualInspector(props: ContextualInspectorProps) {
  const [showAdvancedSpring, setShowAdvancedSpring] = createSignal(false);
  const [showPerSidePadding, setShowPerSidePadding] = createSignal(false);

  const activePanel = createMemo<InspectorPanelKind>(() =>
    resolveInspectorPanel(
      props.selection,
      props.project?.zoom.segments ?? [],
      props.project?.speed_segments ?? [],
      props.project?.privacy_masks ?? [],
      props.project?.annotations ?? [],
    ),
  );

  const selectedSpeedSegment = createMemo<SpeedSegment | null>(() => {
    const sel = props.selection;
    const p = props.project;
    if (sel.kind !== "speed_segment" || !p) {
      return null;
    }
    return (p.speed_segments ?? []).find((s) => s.id === sel.id) ?? null;
  });

  const selectedPrivacyMask = createMemo<PrivacyMask | null>(() => {
    const sel = props.selection;
    const p = props.project;
    if (sel.kind !== "privacy_mask" || !p) {
      return null;
    }
    return (p.privacy_masks ?? []).find((m) => m.id === sel.id) ?? null;
  });

  const selectedAnnotation = createMemo<AnnotationItem | null>(() => {
    const sel = props.selection;
    const p = props.project;
    if (sel.kind !== "annotation" || !p) {
      return null;
    }
    return (p.annotations ?? []).find((a) => a.id === sel.id) ?? null;
  });

  const selectedZoomSegment = createMemo<ZoomSegment | null>(() => {
    const sel = props.selection;
    const p = props.project;
    if (sel.kind !== "zoom_segment" || !p) {
      return null;
    }
    return p.zoom.segments.find((s) => s.id === sel.id) ?? null;
  });

  const clipTrimBounds = createMemo(() =>
    getClipTrimBounds(props.project?.edits ?? [], props.durationUs),
  );

  const hasCutsOrTrim = createMemo(
    () =>
      computeDeletedRanges(props.project?.edits ?? [], props.durationUs)
        .length > 0,
  );

  const activeFrameBgColor = createMemo(() => {
    const bg = props.project?.frame.background;
    return bg?.kind === "solid" ? bg.color : "#141416";
  });

  return (
    <aside
      class="editor-inspector glass-surface"
      aria-label="Contextual inspector"
      data-inspector-panel={activePanel()}
    >
      <Show when={props.project}>
        {(p) => (
          <Switch>
            <Match when={activePanel() === "clip"}>
              <div class="inspector-section" data-panel="clip">
                <div class="inspector-header">
                  <TrimIcon size={20} />
                  <h2 class="inspector-section__title">Clip</h2>
                </div>
                <div class="inspector-field-grid">
                  <label class="inspector-field">
                    <span>Trim In (ms)</span>
                    <input
                      type="number"
                      class="tabular-nums"
                      min={0}
                      max={Math.round(props.durationUs / 1000)}
                      value={Math.round(clipTrimBounds().trimInUs / 1000)}
                      onInput={(e) => {
                        const inUs = Math.max(
                          0,
                          Number(e.currentTarget.value) * 1000,
                        );
                        const next = trimStartEdit(
                          p().edits,
                          inUs,
                          props.durationUs,
                        );
                        props.onDispatch(
                          updateEditsCommand("Trim in", next, "clip.trim_in"),
                        );
                      }}
                    />
                  </label>
                  <label class="inspector-field">
                    <span>Trim Out (ms)</span>
                    <input
                      type="number"
                      class="tabular-nums"
                      min={1}
                      max={Math.round(props.durationUs / 1000)}
                      value={Math.round(clipTrimBounds().trimOutUs / 1000)}
                      onInput={(e) => {
                        const outUs = Math.max(
                          1000,
                          Number(e.currentTarget.value) * 1000,
                        );
                        const next = trimEndEdit(
                          p().edits,
                          outUs,
                          props.durationUs,
                        );
                        props.onDispatch(
                          updateEditsCommand("Trim out", next, "clip.trim_out"),
                        );
                      }}
                    />
                  </label>
                </div>
                <p class="inspector-section__note tabular-nums">
                  {p().edits.length} kept{" "}
                  {p().edits.length === 1 ? "range" : "ranges"} &middot;{" "}
                  {p().zoom.segments.length} zoom{" "}
                  {p().zoom.segments.length === 1 ? "segment" : "segments"}
                </p>
                <Show when={hasCutsOrTrim()}>
                  <button
                    type="button"
                    class="bar-chip"
                    onClick={() =>
                      props.onDispatch(
                        updateEditsCommand("Reset cuts & trim", [
                          { src_in_us: 0, src_out_us: props.durationUs },
                        ]),
                      )
                    }
                  >
                    Reset trim &amp; cuts
                  </button>
                </Show>

                <div class="inspector-subgroup">
                  <div class="inspector-header">
                    <ZoomInIcon size={20} />
                    <h2 class="inspector-section__title">Auto-Zoom</h2>
                  </div>
                  <p class="inspector-section__note tabular-nums">
                    {formatLosslessZoom(
                      props.sourceDims.width,
                      props.sourceDims.height,
                      props.exportDims.width,
                      props.exportDims.height,
                    )}
                  </p>
                  <label class="inspector-checkbox">
                    <input
                      type="checkbox"
                      checked={p().zoom.auto.enabled}
                      onChange={(e) =>
                        props.onApplyAutoZoom(
                          { enabled: e.currentTarget.checked },
                          "Toggle auto-zoom",
                        )
                      }
                    />
                    <span>Enable auto-zoom</span>
                  </label>
                  <Show when={p().zoom.auto.enabled}>
                    <label class="inspector-checkbox">
                      <input
                        type="checkbox"
                        checked={p().zoom.auto.triggers.click}
                        onChange={(e) =>
                          props.onApplyAutoZoom(
                            {
                              triggers: {
                                ...p().zoom.auto.triggers,
                                click: e.currentTarget.checked,
                              },
                            },
                            "Auto-zoom click trigger",
                          )
                        }
                      />
                      <span>Trigger on clicks</span>
                    </label>
                    <label class="inspector-checkbox">
                      <input
                        type="checkbox"
                        checked={p().zoom.auto.triggers.focus}
                        onChange={(e) =>
                          props.onApplyAutoZoom(
                            {
                              triggers: {
                                ...p().zoom.auto.triggers,
                                focus: e.currentTarget.checked,
                              },
                            },
                            "Auto-zoom focus trigger",
                          )
                        }
                      />
                      <span>Trigger on UI focus</span>
                    </label>
                    <label class="inspector-checkbox">
                      <input
                        type="checkbox"
                        checked={p().zoom.auto.triggers.caret}
                        onChange={(e) =>
                          props.onApplyAutoZoom(
                            {
                              triggers: {
                                ...p().zoom.auto.triggers,
                                caret: e.currentTarget.checked,
                              },
                            },
                            "Auto-zoom caret trigger",
                          )
                        }
                      />
                      <span>Trigger on text caret</span>
                    </label>
                    <label class="inspector-checkbox">
                      <input
                        type="checkbox"
                        checked={p().zoom.auto.triggers.zoom_mark !== false}
                        onChange={(e) =>
                          props.onApplyAutoZoom(
                            {
                              triggers: {
                                ...p().zoom.auto.triggers,
                                zoom_mark: e.currentTarget.checked,
                              },
                            },
                            "Auto-zoom mark trigger",
                          )
                        }
                      />
                      <span>Trigger on zoom marks (Ctrl+Alt+Z)</span>
                    </label>
                    <label class="inspector-field">
                      <span class="tabular-nums">
                        Scale ({p().zoom.auto.scale.toFixed(2)}x
                        <Show
                          when={
                            !p().zoom.auto.allow_upscaling &&
                            exceedsLosslessZoom(
                              p().zoom.auto.scale,
                              props.losslessZoomLimit,
                            )
                          }
                        >
                          {" "}
                          &rarr;{" "}
                          {Math.max(1, props.losslessZoomLimit).toFixed(2)}x
                          sharp
                        </Show>
                        )
                      </span>
                      <input
                        type="range"
                        min={1.0}
                        max={3.0}
                        step={0.05}
                        value={p().zoom.auto.scale}
                        onInput={(e) =>
                          props.onApplyAutoZoom(
                            { scale: Number(e.currentTarget.value) },
                            "Auto-zoom scale",
                            "zoom.auto.scale",
                          )
                        }
                      />
                    </label>
                    <label class="inspector-checkbox">
                      <input
                        type="checkbox"
                        checked={p().zoom.auto.allow_upscaling}
                        onChange={(e) =>
                          props.onApplyAutoZoom(
                            { allow_upscaling: e.currentTarget.checked },
                            "Allow upscaling",
                          )
                        }
                      />
                      <span>Allow upscaling beyond sharp limit</span>
                    </label>
                    <Show when={p().zoom.auto.allow_upscaling}>
                      <p class="inspector-section__note tabular-nums">
                        FSR 1 EASU + RCAS active above{" "}
                        {props.losslessZoomLimit.toFixed(2)}x
                      </p>
                    </Show>
                    <div class="inspector-field-grid">
                      <label class="inspector-field">
                        <span>Hold (ms)</span>
                        <input
                          type="number"
                          min={100}
                          max={10_000}
                          step={50}
                          value={p().zoom.auto.hold_ms}
                          onInput={(e) =>
                            props.onApplyAutoZoom(
                              {
                                hold_ms: Math.max(
                                  100,
                                  Number(e.currentTarget.value) || 100,
                                ),
                              },
                              "Auto-zoom hold",
                              "zoom.auto.hold_ms",
                            )
                          }
                        />
                      </label>
                      <label class="inspector-field">
                        <span>Min gap (ms)</span>
                        <input
                          type="number"
                          min={0}
                          max={5000}
                          step={50}
                          value={p().zoom.auto.min_gap_ms}
                          onInput={(e) =>
                            props.onApplyAutoZoom(
                              {
                                min_gap_ms: Math.max(
                                  0,
                                  Number(e.currentTarget.value) || 0,
                                ),
                              },
                              "Auto-zoom min gap",
                              "zoom.auto.min_gap_ms",
                            )
                          }
                        />
                      </label>
                    </div>
                    <div class="inspector-field-grid">
                      <label class="inspector-field">
                        <span>Default Ease In</span>
                        <select
                          value={p().zoom.auto.ease_in.curve}
                          onChange={(e) =>
                            props.onApplyAutoZoom(
                              {
                                ease_in: {
                                  ...p().zoom.auto.ease_in,
                                  curve: e.currentTarget.value as EasingCurve,
                                },
                              },
                              "Auto-zoom ease-in curve",
                            )
                          }
                        >
                          <option value="ease_in_out">Ease In-Out</option>
                          <option value="spring">Spring</option>
                          <option value="cubic_out">Cubic Out</option>
                          <option value="ease_in">Ease In</option>
                          <option value="ease_out">Ease Out</option>
                          <option value="linear">Linear</option>
                        </select>
                      </label>
                      <label class="inspector-field">
                        <span>In (ms)</span>
                        <input
                          type="number"
                          min={0}
                          max={2000}
                          step={25}
                          value={p().zoom.auto.ease_in.duration_ms}
                          onInput={(e) =>
                            props.onApplyAutoZoom(
                              {
                                ease_in: {
                                  ...p().zoom.auto.ease_in,
                                  duration_ms: Math.max(
                                    0,
                                    Number(e.currentTarget.value) || 0,
                                  ),
                                },
                              },
                              "Auto-zoom ease-in speed",
                              "zoom.auto.ease_in_ms",
                            )
                          }
                        />
                      </label>
                      <label class="inspector-field">
                        <span>Default Ease Out</span>
                        <select
                          value={p().zoom.auto.ease_out.curve}
                          onChange={(e) =>
                            props.onApplyAutoZoom(
                              {
                                ease_out: {
                                  ...p().zoom.auto.ease_out,
                                  curve: e.currentTarget.value as EasingCurve,
                                },
                              },
                              "Auto-zoom ease-out curve",
                            )
                          }
                        >
                          <option value="ease_in_out">Ease In-Out</option>
                          <option value="spring">Spring</option>
                          <option value="cubic_out">Cubic Out</option>
                          <option value="ease_in">Ease In</option>
                          <option value="ease_out">Ease Out</option>
                          <option value="linear">Linear</option>
                        </select>
                      </label>
                      <label class="inspector-field">
                        <span>Out (ms)</span>
                        <input
                          type="number"
                          min={0}
                          max={2000}
                          step={25}
                          value={p().zoom.auto.ease_out.duration_ms}
                          onInput={(e) =>
                            props.onApplyAutoZoom(
                              {
                                ease_out: {
                                  ...p().zoom.auto.ease_out,
                                  duration_ms: Math.max(
                                    0,
                                    Number(e.currentTarget.value) || 0,
                                  ),
                                },
                              },
                              "Auto-zoom ease-out speed",
                              "zoom.auto.ease_out_ms",
                            )
                          }
                        />
                      </label>
                    </div>
                    <button
                      type="button"
                      class="bar-chip"
                      onClick={() =>
                        props.onApplyAutoZoom({}, "Regenerate auto-zoom")
                      }
                    >
                      Regenerate untouched auto
                    </button>
                  </Show>
                </div>
              </div>
            </Match>

            <Match when={activePanel() === "zoom_segment"}>
              <Show when={selectedZoomSegment()}>
                {(seg) => (
                  <div class="inspector-section" data-panel="zoom_segment">
                    <div class="inspector-header">
                      <ZoomInIcon size={20} active />
                      <h2 class="inspector-section__title">Zoom Segment</h2>
                    </div>
                    <p class="inspector-section__note tabular-nums">
                      {formatLosslessZoom(
                        props.sourceDims.width,
                        props.sourceDims.height,
                        props.exportDims.width,
                        props.exportDims.height,
                      )}{" "}
                      &middot; {seg().origin}
                      {seg().edited ? " (edited)" : ""}
                    </p>
                    <label class="inspector-field">
                      <span class="tabular-nums">
                        Scale ({seg().scale.toFixed(2)}x)
                      </span>
                      <input
                        type="range"
                        min={1.0}
                        max={3.0}
                        step={0.05}
                        value={seg().scale}
                        onInput={(e) =>
                          props.onDispatch(
                            updateZoomSegmentCommand(
                              seg().id,
                              { scale: Number(e.currentTarget.value) },
                              "Zoom scale",
                              `zoom.${seg().id}.scale`,
                            ),
                          )
                        }
                      />
                    </label>
                    <Show
                      when={exceedsLosslessZoom(
                        seg().scale,
                        props.losslessZoomLimit,
                      )}
                    >
                      <p class="inspector-section__note tabular-nums">
                        Exceeds {props.losslessZoomLimit.toFixed(2)}x sharp
                        limit &middot;{" "}
                        {p().zoom.auto.allow_upscaling
                          ? "FSR 1 EASU + RCAS"
                          : "Catmull-Rom upscale"}
                      </p>
                      <button
                        type="button"
                        class="bar-chip"
                        onClick={() =>
                          props.onDispatch(
                            updateZoomSegmentCommand(
                              seg().id,
                              {
                                scale:
                                  Math.round(
                                    Math.max(1.0, props.losslessZoomLimit) *
                                      100,
                                  ) / 100,
                              },
                              "Snap zoom to sharp limit",
                            ),
                          )
                        }
                      >
                        Snap to{" "}
                        {Math.max(1.0, props.losslessZoomLimit).toFixed(2)}x
                      </button>
                    </Show>
                    <label class="inspector-field">
                      <span>Camera Target</span>
                      <select
                        value={seg().target.kind}
                        onChange={(e) => {
                          const kind = e.currentTarget.value;
                          const target =
                            kind === "fixed_rect"
                              ? ({
                                  kind: "fixed_rect",
                                  rect: {
                                    x: Math.round(
                                      props.sourceDims.width * 0.25,
                                    ),
                                    y: Math.round(
                                      props.sourceDims.height * 0.25,
                                    ),
                                    width: Math.round(
                                      props.sourceDims.width * 0.5,
                                    ),
                                    height: Math.round(
                                      props.sourceDims.height * 0.5,
                                    ),
                                  },
                                } as const)
                              : ({
                                  kind: "follow_cursor",
                                  dead_zone: 48,
                                } as const);
                          props.onDispatch(
                            updateZoomSegmentCommand(
                              seg().id,
                              { target },
                              "Zoom target",
                            ),
                          );
                        }}
                      >
                        <option value="follow_cursor">Follow Cursor</option>
                        <option value="fixed_rect">Fixed Rect</option>
                      </select>
                    </label>
                    <Show when={seg().target.kind === "follow_cursor"}>
                      <label class="inspector-field">
                        <span class="tabular-nums">
                          Dead zone (
                          {seg().target.kind === "follow_cursor"
                            ? Math.round(
                                (
                                  seg().target as {
                                    kind: "follow_cursor";
                                    dead_zone: number;
                                  }
                                ).dead_zone,
                              )
                            : 48}{" "}
                          px)
                        </span>
                        <input
                          type="range"
                          min={0}
                          max={200}
                          step={4}
                          value={
                            seg().target.kind === "follow_cursor"
                              ? (
                                  seg().target as {
                                    kind: "follow_cursor";
                                    dead_zone: number;
                                  }
                                ).dead_zone
                              : 48
                          }
                          onInput={(e) =>
                            props.onDispatch(
                              updateZoomSegmentCommand(
                                seg().id,
                                {
                                  target: {
                                    kind: "follow_cursor",
                                    dead_zone: Number(e.currentTarget.value),
                                  },
                                },
                                "Zoom dead zone",
                                `zoom.${seg().id}.dead_zone`,
                              ),
                            )
                          }
                        />
                      </label>
                    </Show>
                    <Show when={seg().target.kind === "fixed_rect"}>
                      {(() => {
                        const rect = () =>
                          seg().target.kind === "fixed_rect"
                            ? (
                                seg().target as {
                                  kind: "fixed_rect";
                                  rect: {
                                    x: number;
                                    y: number;
                                    width: number;
                                    height: number;
                                  };
                                }
                              ).rect
                            : {
                                x: 0,
                                y: 0,
                                width: props.sourceDims.width,
                                height: props.sourceDims.height,
                              };
                        const updateRect = (
                          field: "x" | "y" | "width" | "height",
                          rawVal: string,
                        ) => {
                          const minVal =
                            field === "width" || field === "height" ? 16 : 0;
                          const val = Math.max(
                            minVal,
                            Math.round(Number(rawVal) || minVal),
                          );
                          props.onDispatch(
                            updateZoomSegmentCommand(
                              seg().id,
                              {
                                target: {
                                  kind: "fixed_rect",
                                  rect: { ...rect(), [field]: val },
                                },
                              },
                              `Zoom rect ${field}`,
                              `zoom.${seg().id}.rect.${field}`,
                            ),
                          );
                        };
                        return (
                          <div class="inspector-field-grid">
                            <label class="inspector-field">
                              <span>X (px)</span>
                              <input
                                type="number"
                                min={0}
                                max={props.sourceDims.width}
                                value={rect().x}
                                onInput={(e) =>
                                  updateRect("x", e.currentTarget.value)
                                }
                              />
                            </label>
                            <label class="inspector-field">
                              <span>Y (px)</span>
                              <input
                                type="number"
                                min={0}
                                max={props.sourceDims.height}
                                value={rect().y}
                                onInput={(e) =>
                                  updateRect("y", e.currentTarget.value)
                                }
                              />
                            </label>
                            <label class="inspector-field">
                              <span>Width (px)</span>
                              <input
                                type="number"
                                min={16}
                                max={props.sourceDims.width}
                                value={rect().width}
                                onInput={(e) =>
                                  updateRect("width", e.currentTarget.value)
                                }
                              />
                            </label>
                            <label class="inspector-field">
                              <span>Height (px)</span>
                              <input
                                type="number"
                                min={16}
                                max={props.sourceDims.height}
                                value={rect().height}
                                onInput={(e) =>
                                  updateRect("height", e.currentTarget.value)
                                }
                              />
                            </label>
                          </div>
                        );
                      })()}
                    </Show>
                    <div class="inspector-field-grid">
                      <label class="inspector-field">
                        <span>Ease In</span>
                        <select
                          value={seg().ease_in.curve}
                          onChange={(e) =>
                            props.onDispatch(
                              updateZoomSegmentCommand(
                                seg().id,
                                {
                                  ease_in: {
                                    ...seg().ease_in,
                                    curve: e.currentTarget.value as EasingCurve,
                                  },
                                },
                                "Zoom ease-in curve",
                              ),
                            )
                          }
                        >
                          <option value="ease_in_out">Ease In-Out</option>
                          <option value="spring">Spring</option>
                          <option value="cubic_out">Cubic Out</option>
                          <option value="ease_in">Ease In</option>
                          <option value="ease_out">Ease Out</option>
                          <option value="linear">Linear</option>
                        </select>
                      </label>
                      <label class="inspector-field">
                        <span>In (ms)</span>
                        <input
                          type="number"
                          min={0}
                          max={2000}
                          step={25}
                          value={seg().ease_in.duration_ms}
                          onInput={(e) =>
                            props.onDispatch(
                              updateZoomSegmentCommand(
                                seg().id,
                                {
                                  ease_in: {
                                    ...seg().ease_in,
                                    duration_ms: Math.max(
                                      0,
                                      Number(e.currentTarget.value) || 0,
                                    ),
                                  },
                                },
                                "Zoom ease-in speed",
                                `zoom.${seg().id}.ease_in_ms`,
                              ),
                            )
                          }
                        />
                      </label>
                      <label class="inspector-field">
                        <span>Ease Out</span>
                        <select
                          value={seg().ease_out.curve}
                          onChange={(e) =>
                            props.onDispatch(
                              updateZoomSegmentCommand(
                                seg().id,
                                {
                                  ease_out: {
                                    ...seg().ease_out,
                                    curve: e.currentTarget.value as EasingCurve,
                                  },
                                },
                                "Zoom ease-out curve",
                              ),
                            )
                          }
                        >
                          <option value="ease_in_out">Ease In-Out</option>
                          <option value="spring">Spring</option>
                          <option value="cubic_out">Cubic Out</option>
                          <option value="ease_in">Ease In</option>
                          <option value="ease_out">Ease Out</option>
                          <option value="linear">Linear</option>
                        </select>
                      </label>
                      <label class="inspector-field">
                        <span>Out (ms)</span>
                        <input
                          type="number"
                          min={0}
                          max={2000}
                          step={25}
                          value={seg().ease_out.duration_ms}
                          onInput={(e) =>
                            props.onDispatch(
                              updateZoomSegmentCommand(
                                seg().id,
                                {
                                  ease_out: {
                                    ...seg().ease_out,
                                    duration_ms: Math.max(
                                      0,
                                      Number(e.currentTarget.value) || 0,
                                    ),
                                  },
                                },
                                "Zoom ease-out speed",
                                `zoom.${seg().id}.ease_out_ms`,
                              ),
                            )
                          }
                        />
                      </label>
                    </div>
                    <button
                      type="button"
                      class="bar-chip bar-chip--warn"
                      onClick={() => {
                        const id = seg().id;
                        props.onDispatch(removeZoomSegmentCommand(id));
                        props.onSelect({ kind: "clip" });
                      }}
                    >
                      Delete segment
                    </button>
                  </div>
                )}
              </Show>
            </Match>

            <Match when={activePanel() === "cursor"}>
              <div class="inspector-section" data-panel="cursor">
                <h2 class="inspector-section__title">Cursor</h2>
                <fieldset
                  class="settings-segment"
                  aria-label="Cursor motion preset"
                >
                  <For each={CURSOR_MOTION_PRESETS}>
                    {(preset) => {
                      const active = () =>
                        Math.round(p().cursor.spring.stiffness) ===
                          preset.stiffness &&
                        Math.abs(
                          (p().cursor.sway_strength ?? 0) - preset.swayStrength,
                        ) < 0.02;
                      return (
                        <button
                          type="button"
                          class="settings-segment__btn"
                          aria-pressed={active()}
                          onClick={() =>
                            props.onDispatch(
                              updateCursorCommand(
                                {
                                  spring: {
                                    stiffness: preset.stiffness,
                                    damping: preset.damping,
                                  },
                                  sway_strength: preset.swayStrength,
                                  click_bounce_strength:
                                    preset.clickBounceStrength,
                                  motion_blur_strength:
                                    preset.motionBlurStrength,
                                },
                                `Cursor preset: ${preset.label}`,
                              ),
                            )
                          }
                        >
                          {preset.label}
                        </button>
                      );
                    }}
                  </For>
                </fieldset>
                <label class="inspector-field">
                  <span>Renderer</span>
                  <select
                    value={p().cursor.renderer}
                    onChange={(e) =>
                      props.onDispatch(
                        updateCursorCommand({
                          renderer: e.currentTarget.value as
                            | "vector"
                            | "bitmap",
                        }),
                      )
                    }
                  >
                    <option value="vector">Vector SVG</option>
                    <option value="bitmap">Captured Bitmap</option>
                  </select>
                </label>
                <label class="inspector-field">
                  <span class="tabular-nums">
                    Size ({p().cursor.size.toFixed(2)}x)
                  </span>
                  <input
                    type="range"
                    min={0.5}
                    max={2.5}
                    step={0.05}
                    value={p().cursor.size}
                    onInput={(e) =>
                      props.onDispatch(
                        updateCursorCommand(
                          { size: Number(e.currentTarget.value) },
                          "Cursor size",
                          "cursor.size",
                        ),
                      )
                    }
                  />
                </label>
                <label class="inspector-field">
                  <span class="tabular-nums">
                    Smoothness (
                    {Math.round(
                      springToSmoothness(p().cursor.spring.stiffness) * 100,
                    )}
                    %)
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={1}
                    step={0.02}
                    value={springToSmoothness(p().cursor.spring.stiffness)}
                    onInput={(e) => {
                      const spring = smoothnessToSpring(
                        Number(e.currentTarget.value),
                      );
                      props.onDispatch(
                        updateCursorCommand(
                          { spring },
                          "Cursor smoothness",
                          "cursor.spring",
                        ),
                      );
                    }}
                  />
                </label>
                <label class="inspector-checkbox">
                  <input
                    type="checkbox"
                    checked={p().cursor.keep_size_constant_on_zoom !== false}
                    onChange={(e) =>
                      props.onDispatch(
                        updateCursorCommand(
                          {
                            keep_size_constant_on_zoom: e.currentTarget.checked,
                          },
                          "Constant cursor size on zoom",
                        ),
                      )
                    }
                  />
                  <span>Keep size constant on zoom</span>
                </label>
                <label class="inspector-checkbox">
                  <input
                    type="checkbox"
                    checked={Boolean(p().cursor.loop_cursor)}
                    onChange={(e) =>
                      props.onDispatch(
                        updateCursorCommand(
                          { loop_cursor: e.currentTarget.checked },
                          "Loop cursor return",
                        ),
                      )
                    }
                  />
                  <span>Loop cursor for GIF / loop</span>
                </label>
                <label class="inspector-field">
                  <span class="tabular-nums">
                    Sway ({Math.round((p().cursor.sway_strength ?? 0) * 100)}%)
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={1}
                    step={0.05}
                    value={p().cursor.sway_strength ?? 0}
                    onInput={(e) =>
                      props.onDispatch(
                        updateCursorCommand(
                          { sway_strength: Number(e.currentTarget.value) },
                          "Cursor sway",
                          "cursor.sway",
                        ),
                      )
                    }
                  />
                </label>
                <label class="inspector-field">
                  <span class="tabular-nums">
                    Click bounce (
                    {Math.round(
                      (p().cursor.click_bounce_strength ?? 0.12) * 100,
                    )}
                    %)
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={0.5}
                    step={0.02}
                    value={p().cursor.click_bounce_strength ?? 0.12}
                    onInput={(e) =>
                      props.onDispatch(
                        updateCursorCommand(
                          {
                            click_bounce_strength: Number(
                              e.currentTarget.value,
                            ),
                          },
                          "Click bounce",
                          "cursor.click_bounce",
                        ),
                      )
                    }
                  />
                </label>
                <label class="inspector-field">
                  <span class="tabular-nums">
                    Motion blur (
                    {Math.round((p().cursor.motion_blur_strength ?? 0) * 100)}%)
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={1}
                    step={0.05}
                    value={p().cursor.motion_blur_strength ?? 0}
                    onInput={(e) =>
                      props.onDispatch(
                        updateCursorCommand(
                          {
                            motion_blur_strength: Number(e.currentTarget.value),
                          },
                          "Cursor motion blur",
                          "cursor.motion_blur",
                        ),
                      )
                    }
                  />
                </label>
                <button
                  type="button"
                  class="bar-chip"
                  aria-expanded={showAdvancedSpring()}
                  onClick={() => setShowAdvancedSpring((v) => !v)}
                >
                  {showAdvancedSpring()
                    ? "Hide spring params"
                    : "Advanced spring…"}
                </button>
                <Show when={showAdvancedSpring()}>
                  <div class="inspector-field-grid">
                    <label class="inspector-field">
                      <span class="tabular-nums">
                        Stiffness ({Math.round(p().cursor.spring.stiffness)})
                      </span>
                      <input
                        type="number"
                        min={0}
                        max={4000}
                        step={10}
                        value={p().cursor.spring.stiffness}
                        onInput={(e) => {
                          const val = Math.max(
                            0,
                            Number(e.currentTarget.value) || 0,
                          );
                          props.onDispatch(
                            updateCursorCommand(
                              {
                                spring: {
                                  ...p().cursor.spring,
                                  stiffness: val,
                                },
                              },
                              "Cursor stiffness",
                              "cursor.spring.stiffness",
                            ),
                          );
                        }}
                      />
                    </label>
                    <label class="inspector-field">
                      <span class="tabular-nums">
                        Damping ({Math.round(p().cursor.spring.damping)})
                      </span>
                      <input
                        type="number"
                        min={0}
                        max={400}
                        step={1}
                        value={p().cursor.spring.damping}
                        onInput={(e) => {
                          const val = Math.max(
                            0,
                            Number(e.currentTarget.value) || 0,
                          );
                          props.onDispatch(
                            updateCursorCommand(
                              {
                                spring: { ...p().cursor.spring, damping: val },
                              },
                              "Cursor damping",
                              "cursor.spring.damping",
                            ),
                          );
                        }}
                      />
                    </label>
                  </div>
                </Show>
                <Show when={props.bakedTracks}>
                  {(tracks) => (
                    <p class="inspector-section__note tabular-nums">
                      1 kHz baked ({tracks().durationMs} ms &middot;{" "}
                      {tracks().bakeMs.toFixed(1)} ms)
                    </p>
                  )}
                </Show>
                <div class="inspector-subgroup">
                  <label class="inspector-checkbox">
                    <input
                      type="checkbox"
                      checked={p().cursor.idle_hide.enabled}
                      onChange={(e) =>
                        props.onDispatch(
                          updateCursorCommand({
                            idle_hide: {
                              ...p().cursor.idle_hide,
                              enabled: e.currentTarget.checked,
                            },
                          }),
                        )
                      }
                    />
                    <span>Hide cursor when idle</span>
                  </label>
                  <Show when={p().cursor.idle_hide.enabled}>
                    <div class="inspector-field-grid">
                      <label class="inspector-field">
                        <span>After (ms)</span>
                        <input
                          type="number"
                          min={200}
                          max={30_000}
                          step={100}
                          value={p().cursor.idle_hide.after_ms}
                          onInput={(e) =>
                            props.onDispatch(
                              updateCursorCommand(
                                {
                                  idle_hide: {
                                    ...p().cursor.idle_hide,
                                    after_ms: Math.max(
                                      200,
                                      Number(e.currentTarget.value) || 200,
                                    ),
                                  },
                                },
                                "Idle hide delay",
                                "cursor.idle_after",
                              ),
                            )
                          }
                        />
                      </label>
                      <label class="inspector-field">
                        <span>Fade (ms)</span>
                        <input
                          type="number"
                          min={50}
                          max={2000}
                          step={50}
                          value={p().cursor.idle_hide.fade_ms}
                          onInput={(e) =>
                            props.onDispatch(
                              updateCursorCommand(
                                {
                                  idle_hide: {
                                    ...p().cursor.idle_hide,
                                    fade_ms: Math.max(
                                      50,
                                      Number(e.currentTarget.value) || 50,
                                    ),
                                  },
                                },
                                "Idle hide fade",
                                "cursor.idle_fade",
                              ),
                            )
                          }
                        />
                      </label>
                    </div>
                  </Show>
                  <div class="inspector-subgroup">
                    <label class="inspector-checkbox">
                      <input
                        type="checkbox"
                        checked={p().cursor.ripple.enabled}
                        onChange={(e) =>
                          props.onDispatch(
                            updateCursorCommand({
                              ripple: {
                                ...p().cursor.ripple,
                                enabled: e.currentTarget.checked,
                              },
                            }),
                          )
                        }
                      />
                      <span>Show click effect</span>
                    </label>
                    <Show when={p().cursor.ripple.enabled}>
                      <label class="inspector-field">
                        <span>Style</span>
                        <select
                          value={p().cursor.ripple.style ?? "ripple"}
                          onChange={(e) =>
                            props.onDispatch(
                              updateCursorCommand(
                                {
                                  ripple: {
                                    ...p().cursor.ripple,
                                    style: e.currentTarget
                                      .value as ClickEffectStyle,
                                  },
                                },
                                "Click effect style",
                              ),
                            )
                          }
                        >
                          <option value="ripple">Ripple</option>
                          <option value="double_ring">Double Ring</option>
                          <option value="spotlight">Spotlight</option>
                          <option value="burst">Burst</option>
                        </select>
                      </label>
                      <div
                        class="inspector-swatches"
                        role="group"
                        aria-label="Click effect color"
                      >
                        <For each={CLICK_EFFECT_SWATCHES}>
                          {(hex) => (
                            <button
                              type="button"
                              class="inspector-swatch"
                              aria-label={`Click effect color ${hex}`}
                              aria-pressed={
                                (
                                  p().cursor.ripple.color ?? "#FFFFFF"
                                ).toUpperCase() === hex.toUpperCase()
                              }
                              style={{ background: hex }}
                              onClick={() =>
                                props.onDispatch(
                                  updateCursorCommand(
                                    {
                                      ripple: {
                                        ...p().cursor.ripple,
                                        color: hex,
                                      },
                                    },
                                    "Click effect color",
                                  ),
                                )
                              }
                            />
                          )}
                        </For>
                        <input
                          type="color"
                          class="inspector-swatch-picker"
                          aria-label="Custom click effect color"
                          value={p().cursor.ripple.color ?? "#FFFFFF"}
                          onInput={(e) =>
                            props.onDispatch(
                              updateCursorCommand(
                                {
                                  ripple: {
                                    ...p().cursor.ripple,
                                    color: e.currentTarget.value,
                                  },
                                },
                                "Click effect color",
                                "cursor.ripple.color",
                              ),
                            )
                          }
                        />
                      </div>
                      <div class="inspector-field-grid">
                        <label class="inspector-field">
                          <span>Radius (px)</span>
                          <input
                            type="number"
                            min={8}
                            max={96}
                            step={2}
                            value={Math.round(p().cursor.ripple.radius)}
                            onInput={(e) =>
                              props.onDispatch(
                                updateCursorCommand(
                                  {
                                    ripple: {
                                      ...p().cursor.ripple,
                                      radius: Math.max(
                                        8,
                                        Number(e.currentTarget.value) || 8,
                                      ),
                                    },
                                  },
                                  "Ripple radius",
                                  "cursor.ripple.radius",
                                ),
                              )
                            }
                          />
                        </label>
                        <label class="inspector-field">
                          <span>Duration (ms)</span>
                          <input
                            type="number"
                            min={80}
                            max={1200}
                            step={20}
                            value={p().cursor.ripple.duration_ms}
                            onInput={(e) =>
                              props.onDispatch(
                                updateCursorCommand(
                                  {
                                    ripple: {
                                      ...p().cursor.ripple,
                                      duration_ms: Math.max(
                                        80,
                                        Number(e.currentTarget.value) || 80,
                                      ),
                                    },
                                  },
                                  "Ripple duration",
                                  "cursor.ripple.duration",
                                ),
                              )
                            }
                          />
                        </label>
                      </div>
                      <label class="inspector-field">
                        <span class="tabular-nums">
                          Ripple Opacity (
                          {Math.round(p().cursor.ripple.opacity * 100)}
                          %)
                        </span>
                        <input
                          type="range"
                          min={0.05}
                          max={1}
                          step={0.05}
                          value={p().cursor.ripple.opacity}
                          onInput={(e) =>
                            props.onDispatch(
                              updateCursorCommand(
                                {
                                  ripple: {
                                    ...p().cursor.ripple,
                                    opacity: Number(e.currentTarget.value),
                                  },
                                },
                                "Ripple opacity",
                                "cursor.ripple.opacity",
                              ),
                            )
                          }
                        />
                      </label>
                    </Show>
                  </div>
                </div>
              </div>
            </Match>

            <Match when={activePanel() === "frame"}>
              <div class="inspector-section" data-panel="frame">
                <h2 class="inspector-section__title">Frame</h2>
                <div class="inspector-field">
                  <span>Aspect Ratio</span>
                  <fieldset
                    class="settings-segment settings-segment--wrap"
                    aria-label="Output aspect ratio"
                  >
                    <For each={ASPECT_RATIO_PRESETS}>
                      {(opt) => (
                        <button
                          type="button"
                          class="settings-segment__btn tabular-nums"
                          aria-pressed={
                            (p().frame.aspect_ratio ?? "auto") === opt.id
                          }
                          onClick={() =>
                            props.onDispatch(
                              updateFrameCommand(
                                {
                                  aspect_ratio: opt.id,
                                },
                                `Aspect ratio: ${opt.label}`,
                              ),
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
                  <span>Device Frame</span>
                  <select
                    value={p().frame.device_frame ?? "none"}
                    onChange={(e) =>
                      props.onDispatch(
                        updateFrameCommand(
                          {
                            device_frame: e.currentTarget
                              .value as DeviceFrameKind,
                          },
                          "Device frame",
                        ),
                      )
                    }
                  >
                    <For each={DEVICE_FRAME_OPTIONS}>
                      {(opt) => <option value={opt.id}>{opt.label}</option>}
                    </For>
                  </select>
                </label>
                <div class="inspector-field">
                  <span>Studio Wallpapers</span>
                  <div
                    class="wallpaper-grid"
                    role="group"
                    aria-label="Studio wallpaper presets"
                  >
                    <For each={STUDIO_WALLPAPER_PRESETS}>
                      {(wp) => (
                        <button
                          type="button"
                          class="wallpaper-swatch"
                          title={wp.label}
                          aria-label={wp.label}
                          onClick={() =>
                            props.onDispatch(
                              updateFrameCommand(
                                {
                                  background: wallpaperPresetToBackground(wp),
                                },
                                `Wallpaper: ${wp.label}`,
                              ),
                            )
                          }
                        >
                          <span
                            class="wallpaper-swatch__half"
                            style={{ background: wp.startColor }}
                          />
                          <span
                            class="wallpaper-swatch__half"
                            style={{ background: wp.endColor }}
                          />
                        </button>
                      )}
                    </For>
                  </div>
                  <Show when={props.onUseDesktopWallpaper}>
                    <button
                      type="button"
                      class="bar-chip"
                      onClick={() => props.onUseDesktopWallpaper?.()}
                    >
                      Use Desktop Wallpaper
                    </button>
                  </Show>
                  <Show when={props.wallpaperNotice}>
                    {(note) => <p class="inspector-section__note">{note()}</p>}
                  </Show>
                </div>
                <label class="inspector-field">
                  <span>Background</span>
                  <select
                    value={p().frame.background.kind}
                    onChange={(e) => {
                      const kind = e.currentTarget.value;
                      const nextBg: FrameBackground =
                        kind === "gradient"
                          ? structuredClone(DEFAULT_GRADIENT_BG)
                          : kind === "image"
                            ? { kind: "image", path: "" }
                            : {
                                kind: "solid",
                                color: activeFrameBgColor(),
                              };
                      props.onDispatch(
                        updateFrameCommand(
                          { background: nextBg },
                          "Background type",
                        ),
                      );
                    }}
                  >
                    <option value="solid">Solid</option>
                    <option value="gradient">Gradient</option>
                    <option value="image">Image</option>
                  </select>
                </label>
                <Show when={p().frame.background.kind === "solid"}>
                  <fieldset
                    class="inspector-swatches"
                    aria-label="Background color"
                  >
                    <For each={NEUTRAL_BG_SWATCHES}>
                      {(hex) => (
                        <button
                          type="button"
                          class="inspector-swatch"
                          style={{ "background-color": hex }}
                          aria-label={`Background ${hex}`}
                          aria-pressed={activeFrameBgColor() === hex}
                          onClick={() =>
                            props.onDispatch(
                              updateFrameCommand(
                                { background: { kind: "solid", color: hex } },
                                "Background color",
                              ),
                            )
                          }
                        />
                      )}
                    </For>
                  </fieldset>
                </Show>
                <Show when={p().frame.background.kind === "gradient"}>
                  {(() => {
                    const grad = () =>
                      p().frame.background.kind === "gradient"
                        ? (p().frame.background as Extract<
                            FrameBackground,
                            { kind: "gradient" }
                          >)
                        : DEFAULT_GRADIENT_BG;
                    return (
                      <>
                        <label class="inspector-field">
                          <span class="tabular-nums">
                            Angle ({Math.round(grad().angle_deg)}&deg;)
                          </span>
                          <input
                            type="range"
                            min={0}
                            max={360}
                            step={5}
                            value={grad().angle_deg}
                            onInput={(e) =>
                              props.onDispatch(
                                updateFrameCommand(
                                  {
                                    background: {
                                      ...grad(),
                                      angle_deg: Number(e.currentTarget.value),
                                    },
                                  },
                                  "Gradient angle",
                                  "frame.grad.angle",
                                ),
                              )
                            }
                          />
                        </label>
                        <div class="inspector-field-grid">
                          <label class="inspector-field">
                            <span>Start</span>
                            <input
                              type="color"
                              value={grad().stops[0]?.color ?? "#121316"}
                              onInput={(e) => {
                                const stops = [
                                  ...(grad().stops.length >= 2
                                    ? grad().stops
                                    : DEFAULT_GRADIENT_BG.stops),
                                ];
                                stops[0] = {
                                  ...stops[0],
                                  color: e.currentTarget.value,
                                };
                                props.onDispatch(
                                  updateFrameCommand(
                                    { background: { ...grad(), stops } },
                                    "Gradient start color",
                                    "frame.grad.c0",
                                  ),
                                );
                              }}
                            />
                          </label>
                          <label class="inspector-field">
                            <span>End</span>
                            <input
                              type="color"
                              value={grad().stops[1]?.color ?? "#27282e"}
                              onInput={(e) => {
                                const stops = [
                                  ...(grad().stops.length >= 2
                                    ? grad().stops
                                    : DEFAULT_GRADIENT_BG.stops),
                                ];
                                stops[1] = {
                                  ...stops[1],
                                  color: e.currentTarget.value,
                                };
                                props.onDispatch(
                                  updateFrameCommand(
                                    { background: { ...grad(), stops } },
                                    "Gradient end color",
                                    "frame.grad.c1",
                                  ),
                                );
                              }}
                            />
                          </label>
                        </div>
                      </>
                    );
                  })()}
                </Show>
                <Show when={p().frame.background.kind === "image"}>
                  <label class="inspector-field">
                    <span>Image File</span>
                    <input
                      type="file"
                      accept="image/png,image/jpeg,image/webp"
                      onChange={(e) => {
                        const file = e.currentTarget.files?.[0];
                        if (!file) {
                          return;
                        }
                        const reader = new FileReader();
                        reader.onload = () => {
                          if (typeof reader.result === "string") {
                            props.onDispatch(
                              updateFrameCommand(
                                {
                                  background: {
                                    kind: "image",
                                    path: reader.result,
                                  },
                                },
                                "Background image",
                              ),
                            );
                          }
                        };
                        reader.readAsDataURL(file);
                      }}
                    />
                  </label>
                </Show>
                <label class="inspector-field">
                  <span class="tabular-nums">
                    Padding ({p().frame.padding_px} px)
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={128}
                    step={4}
                    value={p().frame.padding_px}
                    onInput={(e) =>
                      props.onDispatch(
                        updateFrameCommand(
                          {
                            padding_px: Number(e.currentTarget.value),
                            padding_sides: null,
                          },
                          "Frame padding",
                          "frame.padding",
                        ),
                      )
                    }
                  />
                </label>
                <button
                  type="button"
                  class="bar-chip"
                  aria-expanded={showPerSidePadding()}
                  onClick={() => {
                    const next = !showPerSidePadding();
                    setShowPerSidePadding(next);
                    if (next && !p().frame.padding_sides) {
                      const pad = p().frame.padding_px;
                      props.onDispatch(
                        updateFrameCommand(
                          {
                            padding_sides: {
                              top: pad,
                              right: pad,
                              bottom: pad,
                              left: pad,
                            },
                          },
                          "Enable per-side padding",
                        ),
                      );
                    }
                  }}
                >
                  {showPerSidePadding()
                    ? "Hide per-side padding"
                    : "Per-side padding…"}
                </button>
                <Show when={showPerSidePadding()}>
                  {(() => {
                    const sides = (): PaddingSides =>
                      p().frame.padding_sides ?? {
                        top: p().frame.padding_px,
                        right: p().frame.padding_px,
                        bottom: p().frame.padding_px,
                        left: p().frame.padding_px,
                      };
                    const setSide = (side: keyof PaddingSides, val: number) => {
                      const clamped = Math.max(0, Math.min(256, val || 0));
                      props.onDispatch(
                        updateFrameCommand(
                          {
                            padding_sides: { ...sides(), [side]: clamped },
                          },
                          `Padding ${side}`,
                          `frame.padding.${side}`,
                        ),
                      );
                    };
                    return (
                      <div class="inspector-field-grid">
                        <label class="inspector-field">
                          <span>Top (px)</span>
                          <input
                            type="number"
                            min={0}
                            max={256}
                            step={4}
                            value={sides().top}
                            onInput={(e) =>
                              setSide("top", Number(e.currentTarget.value))
                            }
                          />
                        </label>
                        <label class="inspector-field">
                          <span>Right (px)</span>
                          <input
                            type="number"
                            min={0}
                            max={256}
                            step={4}
                            value={sides().right}
                            onInput={(e) =>
                              setSide("right", Number(e.currentTarget.value))
                            }
                          />
                        </label>
                        <label class="inspector-field">
                          <span>Bottom (px)</span>
                          <input
                            type="number"
                            min={0}
                            max={256}
                            step={4}
                            value={sides().bottom}
                            onInput={(e) =>
                              setSide("bottom", Number(e.currentTarget.value))
                            }
                          />
                        </label>
                        <label class="inspector-field">
                          <span>Left (px)</span>
                          <input
                            type="number"
                            min={0}
                            max={256}
                            step={4}
                            value={sides().left}
                            onInput={(e) =>
                              setSide("left", Number(e.currentTarget.value))
                            }
                          />
                        </label>
                      </div>
                    );
                  })()}
                </Show>
                <div class="inspector-subgroup">
                  {(() => {
                    const crop = (): SourceCrop =>
                      p().frame.crop ?? {
                        left: 0,
                        top: 0,
                        right: 0,
                        bottom: 0,
                      };
                    const effRect = () =>
                      computeCroppedSourceRect(
                        props.sourceDims.width,
                        props.sourceDims.height,
                        crop(),
                      );
                    const effZMax = () =>
                      computeCroppedLosslessZoomLimit(
                        props.sourceDims.width,
                        props.sourceDims.height,
                        crop(),
                        props.exportDims.width,
                        props.exportDims.height,
                      );
                    const setEdge = (edge: keyof SourceCrop, pct: number) => {
                      const next = Math.max(
                        0,
                        Math.min(0.45, (pct || 0) / 100),
                      );
                      props.onDispatch(
                        updateFrameCommand(
                          { crop: { ...crop(), [edge]: next } },
                          `Crop ${edge}`,
                          `frame.crop.${edge}`,
                        ),
                      );
                    };
                    return (
                      <>
                        <div class="inspector-header">
                          <span class="inspector-section__note tabular-nums">
                            Crop: {effRect().width}&times;{effRect().height} px
                            &middot; Sharp up to {effZMax().toFixed(2)}x
                          </span>
                        </div>
                        <div class="inspector-field-grid">
                          <Show when={props.onToggleCropEditMode}>
                            <button
                              type="button"
                              class="bar-chip"
                              aria-pressed={Boolean(props.cropEditMode)}
                              onClick={() => props.onToggleCropEditMode?.()}
                            >
                              {props.cropEditMode
                                ? "Done Cropping"
                                : "Edit Crop"}
                            </button>
                          </Show>
                          <button
                            type="button"
                            class="bar-chip"
                            onClick={() =>
                              props.onDispatch(
                                updateFrameCommand(
                                  {
                                    crop: {
                                      left: 0,
                                      top: 0,
                                      right: 0,
                                      bottom: 0,
                                    },
                                  },
                                  "Reset crop",
                                ),
                              )
                            }
                          >
                            Reset Crop
                          </button>
                        </div>
                        <div class="inspector-field-grid">
                          <label class="inspector-field">
                            <span class="tabular-nums">
                              Left ({Math.round(crop().left * 100)}%)
                            </span>
                            <input
                              type="range"
                              min={0}
                              max={45}
                              step={1}
                              value={Math.round(crop().left * 100)}
                              onInput={(e) =>
                                setEdge("left", Number(e.currentTarget.value))
                              }
                            />
                          </label>
                          <label class="inspector-field">
                            <span class="tabular-nums">
                              Top ({Math.round(crop().top * 100)}%)
                            </span>
                            <input
                              type="range"
                              min={0}
                              max={45}
                              step={1}
                              value={Math.round(crop().top * 100)}
                              onInput={(e) =>
                                setEdge("top", Number(e.currentTarget.value))
                              }
                            />
                          </label>
                          <label class="inspector-field">
                            <span class="tabular-nums">
                              Right ({Math.round(crop().right * 100)}%)
                            </span>
                            <input
                              type="range"
                              min={0}
                              max={45}
                              step={1}
                              value={Math.round(crop().right * 100)}
                              onInput={(e) =>
                                setEdge("right", Number(e.currentTarget.value))
                              }
                            />
                          </label>
                          <label class="inspector-field">
                            <span class="tabular-nums">
                              Bottom ({Math.round(crop().bottom * 100)}%)
                            </span>
                            <input
                              type="range"
                              min={0}
                              max={45}
                              step={1}
                              value={Math.round(crop().bottom * 100)}
                              onInput={(e) =>
                                setEdge("bottom", Number(e.currentTarget.value))
                              }
                            />
                          </label>
                        </div>
                      </>
                    );
                  })()}
                </div>
                <label class="inspector-field">
                  <span class="tabular-nums">
                    Corner Radius ({p().frame.corner_radius_px} px)
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={32}
                    step={2}
                    value={p().frame.corner_radius_px}
                    onInput={(e) =>
                      props.onDispatch(
                        updateFrameCommand(
                          { corner_radius_px: Number(e.currentTarget.value) },
                          "Corner radius",
                          "frame.radius",
                        ),
                      )
                    }
                  />
                </label>
                <label class="inspector-field">
                  <span class="tabular-nums">
                    Shadow Blur ({Math.round(p().frame.shadow.blur)} px)
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={64}
                    step={2}
                    value={p().frame.shadow.blur}
                    onInput={(e) =>
                      props.onDispatch(
                        updateFrameCommand(
                          {
                            shadow: {
                              ...p().frame.shadow,
                              blur: Number(e.currentTarget.value),
                            },
                          },
                          "Shadow blur",
                          "frame.shadow.blur",
                        ),
                      )
                    }
                  />
                </label>
                <label class="inspector-field">
                  <span class="tabular-nums">
                    Shadow Opacity ({Math.round(p().frame.shadow.opacity * 100)}
                    %)
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={1}
                    step={0.05}
                    value={p().frame.shadow.opacity}
                    onInput={(e) =>
                      props.onDispatch(
                        updateFrameCommand(
                          {
                            shadow: {
                              ...p().frame.shadow,
                              opacity: Number(e.currentTarget.value),
                            },
                          },
                          "Shadow opacity",
                          "frame.shadow.opacity",
                        ),
                      )
                    }
                  />
                </label>
                <label class="inspector-field">
                  <span class="tabular-nums">
                    Shadow Offset Y ({Math.round(p().frame.shadow.offset_y)} px)
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={40}
                    step={2}
                    value={p().frame.shadow.offset_y}
                    onInput={(e) =>
                      props.onDispatch(
                        updateFrameCommand(
                          {
                            shadow: {
                              ...p().frame.shadow,
                              offset_y: Number(e.currentTarget.value),
                            },
                          },
                          "Shadow offset",
                          "frame.shadow.offset_y",
                        ),
                      )
                    }
                  />
                </label>
              </div>
            </Match>

            <Match when={activePanel() === "speed_segment"}>
              <Show when={selectedSpeedSegment()}>
                {(seg) => (
                  <SpeedInspectorSection
                    segment={seg()}
                    durationUs={props.durationUs}
                    onUpdate={(patch, label, mergeKey) =>
                      props.onDispatch(
                        updateSpeedSegmentCommand(
                          seg().id,
                          patch,
                          label,
                          mergeKey,
                        ),
                      )
                    }
                    onDelete={() => {
                      props.onDispatch(removeSpeedSegmentCommand(seg().id));
                      props.onSelect({ kind: "clip" });
                    }}
                  />
                )}
              </Show>
            </Match>

            <Match when={activePanel() === "privacy_mask"}>
              <Show when={selectedPrivacyMask()}>
                {(mask) => (
                  <PrivacyMaskInspectorSection
                    mask={mask()}
                    durationUs={props.durationUs}
                    onUpdate={(patch, label, mergeKey) =>
                      props.onDispatch(
                        updatePrivacyMaskCommand(
                          mask().id,
                          patch,
                          label,
                          mergeKey,
                        ),
                      )
                    }
                    onDelete={() => {
                      props.onDispatch(removePrivacyMaskCommand(mask().id));
                      props.onSelect({ kind: "clip" });
                    }}
                  />
                )}
              </Show>
            </Match>

            <Match when={activePanel() === "annotation"}>
              <Show when={selectedAnnotation()}>
                {(annot) => (
                  <AnnotationInspectorSection
                    annotation={annot()}
                    durationUs={props.durationUs}
                    onUpdate={(patch, label, mergeKey) =>
                      props.onDispatch(
                        updateAnnotationCommand(
                          annot().id,
                          patch,
                          label,
                          mergeKey,
                        ),
                      )
                    }
                    onDelete={() => {
                      props.onDispatch(removeAnnotationCommand(annot().id));
                      props.onSelect({ kind: "clip" });
                    }}
                  />
                )}
              </Show>
            </Match>

            <Match when={activePanel() === "webcam"}>
              <WebcamInspectorSection
                webcam={{
                  ...DEFAULT_WEBCAM_SETTINGS,
                  ...p().webcam,
                }}
                hasVideo={Boolean(props.hasWebcamVideo)}
                onUpdate={(patch, label, mergeKey) =>
                  props.onDispatch(updateWebcamCommand(patch, label, mergeKey))
                }
                onAttachFile={(file) => props.onAttachWebcamFile?.(file)}
                onClearVideo={() => props.onClearWebcamVideo?.()}
              />
            </Match>

            <Match when={activePanel() === "shortcuts"}>
              <ShortcutHudInspectorSection
                hud={{
                  ...DEFAULT_SHORTCUT_HUD_SETTINGS,
                  ...p().shortcut_hud,
                }}
                onUpdate={(patch, label, mergeKey) =>
                  props.onDispatch(
                    updateShortcutHudCommand(patch, label, mergeKey),
                  )
                }
                onAddCap={(label) =>
                  props.onDispatch(
                    addShortcutCapCommand(
                      createDefaultShortcutCap(
                        `sc-${Date.now()}`,
                        props.currentTimeUs ?? 0,
                        label,
                        p().shortcut_hud?.hold_ms ?? 1400,
                      ),
                    ),
                  )
                }
                onDeleteCap={(id) =>
                  props.onDispatch(removeShortcutCapCommand(id))
                }
                onSeek={(timeUs) => props.onSeek?.(timeUs)}
              />
            </Match>

            <Match when={activePanel() === "captions"}>
              <CaptionsInspectorSection
                captions={{
                  ...DEFAULT_CAPTION_SETTINGS,
                  ...p().captions,
                }}
                modelsInfo={props.captionModels ?? null}
                busyAction={props.captionBusyAction ?? null}
                statusNote={props.captionStatusNote ?? null}
                onUpdate={(patch, label, mergeKey) =>
                  props.onDispatch(
                    updateCaptionsCommand(patch, label, mergeKey),
                  )
                }
                onAddSegment={() => {
                  const id = `cap-${Date.now()}`;
                  props.onDispatch(
                    addCaptionSegmentCommand(
                      createDefaultCaptionSegment(id, props.currentTimeUs ?? 0),
                    ),
                  );
                }}
                onUpdateSegment={(id, patch, label, mergeKey) =>
                  props.onDispatch(
                    updateCaptionSegmentCommand(id, patch, label, mergeKey),
                  )
                }
                onDeleteSegment={(id) =>
                  props.onDispatch(removeCaptionSegmentCommand(id))
                }
                onCutPhrase={(seg) => props.onCutCaptionPhrase?.(seg)}
                onSeek={(timeUs) => props.onSeek?.(timeUs)}
                onDownloadModel={(modelId) =>
                  props.onDownloadCaptionModel?.(modelId) ?? Promise.resolve()
                }
                onTranscribe={(modelId) =>
                  props.onTranscribeCaptions?.(modelId) ?? Promise.resolve(null)
                }
                onExportFile={(format) =>
                  props.onExportCaptions?.(format) ?? Promise.resolve()
                }
                onRefreshModels={() =>
                  props.onRefreshCaptionModels?.() ?? Promise.resolve()
                }
              />
            </Match>

            <Match when={activePanel() === "audio"}>
              <div class="inspector-section" data-panel="audio">
                <div class="inspector-header">
                  <SpeakerIcon
                    size={20}
                    muted={p().audio.tracks.system.muted}
                  />
                  <h2 class="inspector-section__title">Audio</h2>
                </div>
                <label class="inspector-field">
                  <span class="inspector-label-row tabular-nums">
                    <SpeakerIcon
                      size={20}
                      muted={p().audio.tracks.system.muted}
                    />
                    System Volume (
                    {Math.round(p().audio.tracks.system.volume * 100)}%)
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={1.5}
                    step={0.05}
                    value={p().audio.tracks.system.volume}
                    onInput={(e) => {
                      const v = Number(e.currentTarget.value);
                      props.onDispatch(
                        updateAudioCommand(
                          (a) => {
                            a.tracks.system.volume = v;
                          },
                          "System volume",
                          "audio.sys.vol",
                        ),
                      );
                    }}
                  />
                </label>
                <label class="inspector-checkbox">
                  <input
                    type="checkbox"
                    checked={p().audio.tracks.system.muted}
                    onChange={(e) => {
                      const muted = e.currentTarget.checked;
                      props.onDispatch(
                        updateAudioCommand((a) => {
                          a.tracks.system.muted = muted;
                        }, "Mute system audio"),
                      );
                    }}
                  />
                  <span>Mute system audio</span>
                </label>
                <div class="inspector-subgroup">
                  <label class="inspector-field">
                    <span class="inspector-label-row tabular-nums">
                      <MicIcon size={20} muted={p().audio.tracks.mic.muted} />
                      Mic Volume (
                      {Math.round(p().audio.tracks.mic.volume * 100)}
                      %)
                    </span>
                    <input
                      type="range"
                      min={0}
                      max={1.5}
                      step={0.05}
                      value={p().audio.tracks.mic.volume}
                      onInput={(e) => {
                        const v = Number(e.currentTarget.value);
                        props.onDispatch(
                          updateAudioCommand(
                            (a) => {
                              a.tracks.mic.volume = v;
                            },
                            "Mic volume",
                            "audio.mic.vol",
                          ),
                        );
                      }}
                    />
                  </label>
                  <label class="inspector-checkbox">
                    <input
                      type="checkbox"
                      checked={p().audio.tracks.mic.muted}
                      onChange={(e) => {
                        const muted = e.currentTarget.checked;
                        props.onDispatch(
                          updateAudioCommand((a) => {
                            a.tracks.mic.muted = muted;
                          }, "Mute microphone"),
                        );
                      }}
                    />
                    <span>Mute microphone</span>
                  </label>
                  <label class="inspector-checkbox">
                    <input
                      type="checkbox"
                      checked={p().audio.tracks.mic.denoise_rnnoise}
                      onChange={(e) => {
                        const enabled = e.currentTarget.checked;
                        props.onDispatch(
                          updateAudioCommand((a) => {
                            a.tracks.mic.denoise_rnnoise = enabled;
                          }, "Toggle RNNoise"),
                        );
                      }}
                    />
                    <span>Denoise mic (RNNoise)</span>
                  </label>
                </div>
                <Show when={props.onDetectSilences && props.onCutSilences}>
                  <SilenceTrimSection
                    onDetectSilences={(opts) =>
                      props.onDetectSilences?.(opts) ?? Promise.resolve([])
                    }
                    onCutSilences={(ranges) => props.onCutSilences?.(ranges)}
                  />
                </Show>
              </div>
            </Match>
          </Switch>
        )}
      </Show>
    </aside>
  );
}
