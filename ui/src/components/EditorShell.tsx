import {
  For,
  Show,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  onMount,
} from "solid-js";
import {
  activeAnnotationsAtUs,
  activePrivacyMasksAtUs,
  createDefaultAnnotation,
  createDefaultPrivacyMask,
} from "../annotationModel";
import {
  DEFAULT_CAPTION_SETTINGS,
  activeCaptionAtUs,
  normalizeCaptionStyle,
  resolveCaptionPositionY,
} from "../captionModel";
import { AudioPlaybackEngine } from "../audioPlayback";
import {
  RenderCursorAtlasWasm,
  VECTOR_CURSOR_VIEWBOX_PX,
  premultiplyStraightRgba,
  resolveActiveCursorShape,
} from "../cursorAtlas";
import type { DecodedCursorBitmap } from "../cursorAtlas";
import {
  CommandStack,
  DebouncedAutosaver,
  addAnnotationCommand,
  addPrivacyMaskCommand,
  addSpeedSegmentCommand,
  addZoomSegmentCommand,
  createSyntheticEditorWorkspace,
  regenerateAutoZoomCommand,
  removeAnnotationCommand,
  removePrivacyMaskCommand,
  removeSpeedSegmentCommand,
  removeZoomSegmentCommand,
  updateAnnotationCommand,
  updateCaptionsCommand,
  updateEditsCommand,
  updateExportCommand,
  updateFrameCommand,
  updatePrivacyMaskCommand,
  updateSpeedSegmentCommand,
  updateWebcamCommand,
  updateZoomSegmentCommand,
} from "../editorModel";
import type {
  AutosaveStatus,
  EditorCommand,
  EditorSelection,
} from "../editorModel";
import {
  computeExportEtaMs,
  createIdleExportStatus,
  estimateExportFileSizeBytes,
  formatEtaMs,
  getExportPreset,
  isExportActive,
} from "../exportModel";
import type { ExportPresetId } from "../exportModel";
import { invokeCommand, isTauriRuntime, listenEvent } from "../ipc";
import type {
  AudioWaveformPeaks,
  AutoZoomSettings,
  CaptionModelsResponse,
  CaptionSegment,
  DesktopWallpaperInfo,
  EditorProjectWorkspace,
  ExportJobStatus,
  OfflineTranscriptionResult,
  PreviewIndexPayload,
  ProjectFile,
  ProjectSummary,
  ProxyStatusEvent,
  RecordingFolderSummary,
  SettingsResponse,
  SilenceRange,
  SourceCrop,
  TelemetryDebugSession,
  TelemetryTimelineData,
  ThemePreference,
  WebcamAssetInfo,
} from "../ipc";
import {
  applyThemePreference,
  cycleThemePreference,
  formatThemeLabel,
} from "../styles/theme";
import { MotionWorkerClient } from "../motionClient";
import {
  MotionCoreWasm,
  cursorSettingsToBakeConfig,
  extractAutoZoomTriggersFromTimeline,
  sampleBakedMotionAtUs,
} from "../motionCoreWasm";
import type { BakedMotionTracks, CursorBakeInput } from "../motionCoreWasm";
import {
  WebCodecsPreviewController,
  checkWebCodecsSupport,
  decodeBase64ToBytes,
} from "../previewPlayback";
import {
  cutSilencesFromEdits,
  effectiveSpeedRateAtUs,
  splitEditAtPlayhead,
  synthesizeFallbackWaveform,
} from "../speedModel";
import { formatTimecodeUs } from "../telemetryDebugModel";
import {
  cutRangeFromEdits,
  getClipTrimBounds,
  resolvePlaybackSourceTime,
} from "../timelineModel";
import {
  DEFAULT_SHORTCUT_HUD_SETTINGS,
  DEFAULT_WEBCAM_SETTINGS,
  activeShortcutCapsAtUs,
  resolveShortcutBadgePositions,
} from "../webcamShortcutModel";
import {
  WebGpuPreviewRenderer,
  computeCompositorUniforms,
  computeEffectiveCursorPx,
  isCameraStaticHold,
  isWebGpuAvailable,
  rasterizeCalloutOverlayCanvas,
} from "../webgpuPreview";
import type {
  CalloutOverlayPlacement,
  CaptionBurnInInput,
  CompositorCursorInput,
  CompositorRippleInput,
  ShortcutHudBadgeInput,
} from "../webgpuPreview";
import {
  clampZoomScaleToLossless,
  computeCroppedLosslessZoomLimit,
  computeCroppedSourceRect,
  formatLosslessZoom,
  resolveAspectDimensions,
} from "../zoom";
import { createSyntheticLibraryProjects } from "../libraryModel";
import { ContextualInspector } from "./ContextualInspector";
import { ExportDialog } from "./ExportDialog";
import { ProjectLibraryModal } from "./ProjectLibraryModal";
import { Timeline } from "./Timeline";
import { ExportIcon, RedoIcon, UndoIcon } from "./icons/Icons";

async function decodeImageUrlToRgba(
  url: string,
  premultiply: boolean,
): Promise<{ width: number; height: number; rgba: Uint8Array }> {
  const resp = await fetch(url);
  if (!resp.ok) {
    throw new Error(`Failed to fetch image (${resp.status})`);
  }
  const blob = await resp.blob();
  const bitmap = await createImageBitmap(blob);
  try {
    const w = Math.max(1, bitmap.width);
    const h = Math.max(1, bitmap.height);
    const canvas =
      typeof OffscreenCanvas !== "undefined"
        ? new OffscreenCanvas(w, h)
        : Object.assign(document.createElement("canvas"), {
            width: w,
            height: h,
          });
    const ctx = canvas.getContext("2d");
    if (!ctx) {
      throw new Error("2D canvas context unavailable for image decode");
    }
    ctx.clearRect(0, 0, w, h);
    ctx.drawImage(bitmap, 0, 0, w, h);
    const imgData = ctx.getImageData(0, 0, w, h);
    const rgba = premultiply
      ? premultiplyStraightRgba(imgData.data)
      : new Uint8Array(imgData.data.buffer.slice(0));
    return { width: w, height: h, rgba };
  } finally {
    bitmap.close();
  }
}

export function EditorShell() {
  const tauri = isTauriRuntime();

  const [recordings, setRecordings] = createSignal<
    Array<RecordingFolderSummary>
  >([]);
  const [workspace, setWorkspace] = createSignal<EditorProjectWorkspace | null>(
    null,
  );
  const [project, setProject] = createSignal<ProjectFile | null>(null);
  const [selection, setSelection] = createSignal<EditorSelection>({
    kind: "clip",
  });

  const [loading, setLoading] = createSignal(false);
  const [errorMsg, setErrorMsg] = createSignal<string | null>(null);
  const [saveStatus, setSaveStatus] = createSignal<AutosaveStatus>("saved");
  const [saveError, setSaveError] = createSignal<string | null>(null);

  const [historyTick, setHistoryTick] = createSignal(0);
  const [currentTimeUs, setCurrentTimeUs] = createSignal(0);
  const [isPlaying, setIsPlaying] = createSignal(false);
  const [pipelineBadge, setPipelineBadge] = createSignal<string>("Synthetic");
  const [proxyNotice, setProxyNotice] = createSignal<string | null>(null);
  const [useWebGpuCanvas, setUseWebGpuCanvas] = createSignal(false);
  const [telemetryTimeline, setTelemetryTimeline] =
    createSignal<TelemetryTimelineData | null>(null);
  const [cursorBitmapUrls, setCursorBitmapUrls] = createSignal<
    Record<string, string>
  >({});
  const [cursorAtlasReady, setCursorAtlasReady] = createSignal(false);
  const [waveforms, setWaveforms] = createSignal<Array<AudioWaveformPeaks>>([]);
  const [webcamUrl, setWebcamUrl] = createSignal<string | null>(null);
  const [captionModels, setCaptionModels] =
    createSignal<CaptionModelsResponse | null>(null);
  const [captionBusyAction, setCaptionBusyAction] = createSignal<string | null>(
    null,
  );
  const [captionStatusNote, setCaptionStatusNote] = createSignal<string | null>(
    null,
  );
  const [bgImageReadyTick, setBgImageReadyTick] = createSignal(0);
  const [gpuRendererTick, setGpuRendererTick] = createSignal(0);
  const [bakedTracks, setBakedTracks] = createSignal<BakedMotionTracks | null>(
    null,
  );
  const [showExportDialog, setShowExportDialog] = createSignal(false);
  const [showLibraryModal, setShowLibraryModal] = createSignal(false);
  const [libraryProjects, setLibraryProjects] = createSignal<
    Array<ProjectSummary>
  >([]);
  const [libraryBusy, setLibraryBusy] = createSignal(false);
  const [libraryNotice, setLibraryNotice] = createSignal<string | null>(null);
  const [exportStatus, setExportStatus] = createSignal<ExportJobStatus>(
    createIdleExportStatus(),
  );
  const [exportToast, setExportToast] = createSignal<string | null>(null);

  const history = new CommandStack();
  const audioEngine = new AudioPlaybackEngine();
  const motionClient = new MotionWorkerClient();
  let autoZoomWasmPromise: Promise<MotionCoreWasm> | null = null;
  let cursorAtlasWasm: RenderCursorAtlasWasm | null = null;
  let cursorPrewarmTimer: ReturnType<typeof setTimeout> | null = null;
  const decodedCursorBitmaps = new Map<string, DecodedCursorBitmap>();
  const pendingCursorBitmapFetches = new Set<string>();
  let loadedBgImageUrl: string | null = null;
  let videoRef: HTMLVideoElement | undefined;
  let webcamVideoRef: HTMLVideoElement | undefined;
  let webgpuCanvasRef: HTMLCanvasElement | undefined;
  let webcamObjectUrl: string | null = null;
  let gpuRenderer: WebGpuPreviewRenderer | null = null;
  let gpuRendererCanvas: HTMLCanvasElement | null = null;
  let previewController: WebCodecsPreviewController | null = null;
  let loadGeneration = 0;
  let syntheticPlayRafId: number | null = null;
  let html5PlayRafId: number | null = null;
  let syntheticLastPerfMs = 0;
  let syntheticExportTimer: ReturnType<typeof setInterval> | null = null;
  let syntheticExportJobId = 1;
  let lastFullBakeKey = "";

  const forceProxyMode =
    typeof window !== "undefined" &&
    new URLSearchParams(window.location.search).get("forceProxy") === "1";

  const autosaver = new DebouncedAutosaver(
    async (nextProject) => {
      const ws = workspace();
      if (!ws) {
        return;
      }
      if (tauri) {
        await invokeCommand("save_editor_project", {
          projectPath: ws.project_path,
          project: nextProject,
        });
      }
      history.markSaved();
      setHistoryTick((t) => t + 1);
    },
    600,
    (status, err) => {
      setSaveStatus(status);
      setSaveError(err);
    },
  );

  const canUndo = createMemo(() => {
    void historyTick();
    return history.canUndo();
  });
  const canRedo = createMemo(() => {
    void historyTick();
    return history.canRedo();
  });
  const undoLabel = createMemo(() => {
    void historyTick();
    return history.undoLabel();
  });
  const redoLabel = createMemo(() => {
    void historyTick();
    return history.redoLabel();
  });

  const sourceDims = createMemo(() => {
    const ws = workspace();
    const w =
      ws?.manifest.video?.width ??
      ws?.manifest.target?.output_size_px.width ??
      1920;
    const h =
      ws?.manifest.video?.height ??
      ws?.manifest.target?.output_size_px.height ??
      1080;
    return { width: Math.max(1, w), height: Math.max(1, h) };
  });

  const exportDims = createMemo(() => {
    const p = project();
    return resolveAspectDimensions(
      p?.frame.aspect_ratio,
      Math.max(1, p?.export.resolution.width ?? 1920),
      Math.max(1, p?.export.resolution.height ?? 1080),
    );
  });

  const durationUs = createMemo(() =>
    Math.max(1, workspace()?.duration_us ?? 1),
  );

  const losslessZoomLimit = createMemo(() =>
    computeCroppedLosslessZoomLimit(
      sourceDims().width,
      sourceDims().height,
      project()?.frame.crop,
      exportDims().width,
      exportDims().height,
    ),
  );
  const [cropEditMode, setCropEditMode] = createSignal(false);
  const [wallpaperNotice, setWallpaperNotice] = createSignal<string | null>(
    null,
  );
  let cropOverlayRef: HTMLDivElement | undefined;
  let overlayHandleRef: HTMLDivElement | undefined;
  let webcamDragRef: HTMLDivElement | undefined;

  const attachWebcamFile = (file: File) => {
    const fileWithPath = file as File & { path?: string };
    if (tauri && fileWithPath.path) {
      void invokeCommand<WebcamAssetInfo>("register_webcam_video", {
        path: fileWithPath.path,
      })
        .then((info) => {
          setWebcamUrl(info.media_url);
          dispatchCommand(
            updateWebcamCommand(
              { enabled: true, video_path: info.path },
              "Attach webcam video",
            ),
          );
        })
        .catch((error: unknown) => setErrorMsg(String(error)));
      return;
    }
    if (webcamObjectUrl) {
      URL.revokeObjectURL(webcamObjectUrl);
    }
    webcamObjectUrl = URL.createObjectURL(file);
    setWebcamUrl(webcamObjectUrl);
    dispatchCommand(
      updateWebcamCommand(
        { enabled: true, video_path: file.name },
        "Attach webcam video",
      ),
    );
  };

  const clearWebcamVideo = () => {
    if (webcamObjectUrl) {
      URL.revokeObjectURL(webcamObjectUrl);
      webcamObjectUrl = null;
    }
    setWebcamUrl(null);
    gpuRenderer?.clearWebcam();
    dispatchCommand(
      updateWebcamCommand({ video_path: null }, "Remove webcam video"),
    );
  };

  const beginWebcamDrag = (ev: PointerEvent) => {
    const box = webcamDragRef?.getBoundingClientRect();
    if (!box || box.width <= 0 || box.height <= 0) {
      return;
    }
    ev.preventDefault();
    ev.stopPropagation();
    const move = (m: PointerEvent) => {
      const nx = Math.max(
        0.05,
        Math.min(0.95, (m.clientX - box.left) / box.width),
      );
      const ny = Math.max(
        0.05,
        Math.min(0.95, (m.clientY - box.top) / box.height),
      );
      dispatchCommand(
        updateWebcamCommand(
          { pos_x: nx, pos_y: ny },
          "Move webcam PiP",
          "webcam.drag",
        ),
      );
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  const beginPrivacyMaskDrag = (
    maskId: string,
    mode: "move" | "resize",
    ev: PointerEvent,
  ) => {
    const p = project();
    const mask = (p?.privacy_masks ?? []).find((m) => m.id === maskId);
    const box = overlayHandleRef?.getBoundingClientRect();
    if (!mask || !box || box.width <= 0 || box.height <= 0) {
      return;
    }
    ev.preventDefault();
    ev.stopPropagation();
    const startX = ev.clientX;
    const startY = ev.clientY;
    const start = { ...mask };
    const onMove = (m: PointerEvent) => {
      const dx = (m.clientX - startX) / box.width;
      const dy = (m.clientY - startY) / box.height;
      if (mode === "move") {
        const nx = Math.max(0, Math.min(1 - start.width, start.x + dx));
        const ny = Math.max(0, Math.min(1 - start.height, start.y + dy));
        dispatchCommand(
          updatePrivacyMaskCommand(
            maskId,
            { x: nx, y: ny },
            "Move privacy mask",
            `mask.${maskId}.move`,
          ),
        );
      } else {
        const nw = Math.max(0.03, Math.min(1 - start.x, start.width + dx));
        const nh = Math.max(0.03, Math.min(1 - start.y, start.height + dy));
        dispatchCommand(
          updatePrivacyMaskCommand(
            maskId,
            { width: nw, height: nh },
            "Resize privacy mask",
            `mask.${maskId}.resize`,
          ),
        );
      }
    };
    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

  const beginAnnotationPointDrag = (
    annotId: string,
    point: "p0" | "p1",
    ev: PointerEvent,
  ) => {
    const p = project();
    const annot = (p?.annotations ?? []).find((a) => a.id === annotId);
    const box = overlayHandleRef?.getBoundingClientRect();
    if (!annot || !box || box.width <= 0 || box.height <= 0) {
      return;
    }
    ev.preventDefault();
    ev.stopPropagation();
    const startX = ev.clientX;
    const startY = ev.clientY;
    const base = { x: annot.x, y: annot.y, x2: annot.x2, y2: annot.y2 };
    const onMove = (m: PointerEvent) => {
      const dx = (m.clientX - startX) / box.width;
      const dy = (m.clientY - startY) / box.height;
      if (point === "p0") {
        dispatchCommand(
          updateAnnotationCommand(
            annotId,
            {
              x: Math.max(0, Math.min(1, base.x + dx)),
              y: Math.max(0, Math.min(1, base.y + dy)),
            },
            "Move annotation start",
            `annot.${annotId}.p0`,
          ),
        );
      } else {
        dispatchCommand(
          updateAnnotationCommand(
            annotId,
            {
              x2: Math.max(0, Math.min(1, base.x2 + dx)),
              y2: Math.max(0, Math.min(1, base.y2 + dy)),
            },
            "Move annotation end",
            `annot.${annotId}.p1`,
          ),
        );
      }
    };
    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

  const useDesktopWallpaper = async () => {
    if (!isTauriRuntime()) {
      setWallpaperNotice("Desktop wallpaper requires the native app.");
      return;
    }
    try {
      const info = await invokeCommand<DesktopWallpaperInfo>(
        "get_desktop_wallpaper",
      );
      dispatchCommand(
        updateFrameCommand(
          { background: { kind: "image", path: info.path } },
          "Use desktop wallpaper",
        ),
      );
      setWallpaperNotice("Applied current desktop wallpaper.");
    } catch (error) {
      setWallpaperNotice(
        error instanceof Error ? error.message : "Could not load wallpaper.",
      );
    }
  };

  const beginCropEdgeDrag = (edge: keyof SourceCrop, ev: PointerEvent) => {
    const p = project();
    const box = cropOverlayRef?.getBoundingClientRect();
    if (!p || !box || box.width <= 0 || box.height <= 0) {
      return;
    }
    ev.preventDefault();
    const startX = ev.clientX;
    const startY = ev.clientY;
    const startCrop: SourceCrop = {
      left: p.frame.crop?.left ?? 0,
      top: p.frame.crop?.top ?? 0,
      right: p.frame.crop?.right ?? 0,
      bottom: p.frame.crop?.bottom ?? 0,
    };
    const onMove = (m: PointerEvent) => {
      const dx = (m.clientX - startX) / box.width;
      const dy = (m.clientY - startY) / box.height;
      let nextVal = startCrop[edge];
      if (edge === "left") {
        nextVal = startCrop.left + dx;
      } else if (edge === "right") {
        nextVal = startCrop.right - dx;
      } else if (edge === "top") {
        nextVal = startCrop.top + dy;
      } else if (edge === "bottom") {
        nextVal = startCrop.bottom - dy;
      }
      const clamped = Math.max(
        0,
        Math.min(0.45, Math.round(nextVal * 100) / 100),
      );
      dispatchCommand(
        updateFrameCommand(
          { crop: { ...startCrop, [edge]: clamped } },
          `Crop ${edge}`,
          `frame.crop.${edge}`,
        ),
      );
    };
    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

  createEffect(() => {
    const p = project();
    if (!useWebGpuCanvas() || !webgpuCanvasRef || !p) {
      return;
    }
    const base = resolveAspectDimensions(
      p.frame.aspect_ratio,
      sourceDims().width,
      sourceDims().height,
    );
    const maxEdge = 1920;
    const fit = Math.min(1, maxEdge / Math.max(1, base.width, base.height));
    const nextW = Math.max(16, Math.round(base.width * fit));
    const nextH = Math.max(16, Math.round(base.height * fit));
    if (webgpuCanvasRef.width !== nextW || webgpuCanvasRef.height !== nextH) {
      webgpuCanvasRef.width = nextW;
      webgpuCanvasRef.height = nextH;
      if (previewController) {
        void previewController.seekToUs(currentTimeUs());
      }
    }
  });

  const activeFrameBgColor = createMemo(() => {
    const bg = project()?.frame.background;
    if (bg?.kind === "solid") {
      return bg.color;
    }
    return "#141416";
  });

  const fallbackFrameBgStyle = createMemo((): Record<string, string> => {
    const p = project();
    if (!p || useWebGpuCanvas()) {
      return { padding: "0px", background: "transparent" };
    }
    const pad = Math.round((p.frame.padding_px ?? 48) * 0.4);
    const bg = p.frame.background;
    if (bg.kind === "gradient") {
      const stops = (bg.stops ?? [])
        .map((s) => `${s.color} ${Math.round(s.offset * 100)}%`)
        .join(", ");
      return {
        padding: `${pad}px`,
        background: `linear-gradient(${bg.angle_deg}deg, ${stops || "#121316 0%, #27282e 100%"})`,
      };
    }
    if (bg.kind === "image" && bg.path) {
      return {
        padding: `${pad}px`,
        "background-color": "#141416",
        "background-image": `url("${bg.path.replaceAll('"', String.raw`\"`)}")`,
        "background-size": "cover",
        "background-position": "center",
      };
    }
    return {
      padding: `${pad}px`,
      "background-color": activeFrameBgColor(),
    };
  });

  const ensureBitmapCursorLoaded = (
    pngFile: string,
    hotspotX: number,
    hotspotY: number,
  ): DecodedCursorBitmap | null => {
    const existing = decodedCursorBitmaps.get(pngFile);
    if (existing) {
      return existing;
    }
    const url = cursorBitmapUrls()[pngFile];
    if (!url || pendingCursorBitmapFetches.has(pngFile)) {
      return null;
    }
    pendingCursorBitmapFetches.add(pngFile);
    void decodeImageUrlToRgba(url, true)
      .then(({ width, height, rgba }) => {
        decodedCursorBitmaps.set(pngFile, {
          key: `bmp:${pngFile}`,
          width,
          height,
          hotspotNormX: hotspotX / Math.max(1, width),
          hotspotNormY: hotspotY / Math.max(1, height),
          rgbaPremul: rgba,
        });
        setBgImageReadyTick((n) => n + 1);
      })
      .catch(() => {})
      .finally(() => {
        pendingCursorBitmapFetches.delete(pngFile);
      });
    return null;
  };

  const getAutoZoomWasm = (): Promise<MotionCoreWasm> => {
    if (!autoZoomWasmPromise) {
      autoZoomWasmPromise = MotionCoreWasm.instantiate();
    }
    return autoZoomWasmPromise;
  };

  const applyAutoZoomChange = (
    patch: Partial<AutoZoomSettings>,
    label: string,
    mergeKey?: string,
  ) => {
    const cur = project();
    const ws = workspace();
    if (!cur || !ws) {
      return;
    }
    const nextAuto: AutoZoomSettings = { ...cur.zoom.auto, ...patch };
    const triggers = extractAutoZoomTriggersFromTimeline(
      telemetryTimeline(),
      durationUs(),
      ws.click_timestamps_us ?? [],
      sourceDims(),
    );
    void getAutoZoomWasm().then((wasm) => {
      const latest = project();
      if (!latest) {
        return;
      }
      const generated = wasm.generateAutoZoomSegments(
        triggers,
        latest.zoom.segments,
        durationUs(),
        nextAuto,
        sourceDims(),
        exportDims(),
      );
      dispatchCommand(
        regenerateAutoZoomCommand(patch, generated, label, mergeKey),
      );
    });
  };

  const dispatchCommand = (cmd: EditorCommand) => {
    const cur = project();
    if (!cur) {
      return;
    }
    const next = history.execute(cur, cmd);
    setProject(next);
    setHistoryTick((t) => t + 1);
    autosaver.schedule(next);
  };

  const performUndo = () => {
    const cur = project();
    if (!cur) {
      return;
    }
    const prev = history.undo(cur);
    if (!prev) {
      return;
    }
    setProject(prev);
    setHistoryTick((t) => t + 1);
    autosaver.schedule(prev);
  };

  const performRedo = () => {
    const cur = project();
    if (!cur) {
      return;
    }
    const next = history.redo(cur);
    if (!next) {
      return;
    }
    setProject(next);
    setHistoryTick((t) => t + 1);
    autosaver.schedule(next);
  };

  const flushSave = async () => {
    const cur = project();
    if (!cur) {
      return;
    }
    await autosaver.flushNow(cur);
  };

  const stopSyntheticPlayback = () => {
    if (syntheticPlayRafId !== null) {
      cancelAnimationFrame(syntheticPlayRafId);
      syntheticPlayRafId = null;
    }
    if (html5PlayRafId !== null) {
      cancelAnimationFrame(html5PlayRafId);
      html5PlayRafId = null;
    }
  };

  const disposeGpuRenderer = () => {
    gpuRenderer?.destroy();
    gpuRenderer = null;
    gpuRendererCanvas = null;
    loadedBgImageUrl = null;
  };

  const disposePreviewEngine = () => {
    stopSyntheticPlayback();
    previewController?.dispose();
    previewController = null;
    audioEngine.pause();
    disposeGpuRenderer();
  };

  const attachWebCodecsPipeline = async (
    recordingFolder: string,
    preferProxy: boolean,
    gen: number,
  ) => {
    disposePreviewEngine();
    setUseWebGpuCanvas(false);
    setProxyNotice(null);

    if (!tauri || !isWebGpuAvailable() || typeof VideoDecoder === "undefined") {
      setPipelineBadge(tauri ? "Canvas 2D" : "Synthetic");
      return;
    }

    try {
      const idx = await invokeCommand<PreviewIndexPayload>(
        "load_preview_index",
        {
          recordingFolder,
          useProxy: preferProxy,
        },
      );
      if (gen !== loadGeneration) {
        return;
      }
      const support = await checkWebCodecsSupport(
        {
          codec: idx.codec,
          codedWidth: idx.width,
          codedHeight: idx.height,
          description: decodeBase64ToBytes(idx.description_b64),
        },
        !preferProxy && forceProxyMode,
      );
      if (gen !== loadGeneration) {
        return;
      }

      if (!support.supported && support.needsProxy && !preferProxy) {
        if (idx.proxy_status.state === "ready") {
          await attachWebCodecsPipeline(recordingFolder, true, gen);
          return;
        }
        setProxyNotice(
          "Codec unsupported by WebCodecs - generating H.264 preview proxy in background…",
        );
        setPipelineBadge("Generating Proxy…");
        const status = await invokeCommand<{ state: string }>(
          "ensure_preview_proxy",
          { recordingFolder },
        );
        if (gen !== loadGeneration) {
          return;
        }
        if (status.state === "ready") {
          await attachWebCodecsPipeline(recordingFolder, true, gen);
        }
        return;
      }

      if (!support.supported) {
        setPipelineBadge("Canvas 2D");
        return;
      }

      setUseWebGpuCanvas(true);
      await Promise.resolve();
      if (gen !== loadGeneration) {
        return;
      }
      const canvas = webgpuCanvasRef;
      if (!canvas) {
        return;
      }
      const fit = Math.min(
        1,
        1920 / Math.max(1, idx.width),
        1080 / Math.max(1, idx.height),
      );
      canvas.width = Math.max(1, Math.round(idx.width * fit));
      canvas.height = Math.max(1, Math.round(idx.height * fit));

      if (!gpuRenderer || gpuRendererCanvas !== canvas) {
        disposeGpuRenderer();
        const created = await WebGpuPreviewRenderer.create(canvas);
        if (gen !== loadGeneration) {
          created.destroy();
          return;
        }
        gpuRenderer = created;
        gpuRendererCanvas = canvas;
        setGpuRendererTick((n) => n + 1);
      } else {
        gpuRenderer.resetUploadedFrame();
      }
      await audioEngine.loadTracks(idx.audio_tracks, project()?.audio ?? null);
      if (gen !== loadGeneration) {
        return;
      }

      const ctrl = new WebCodecsPreviewController(
        idx,
        gpuRenderer,
        canvas,
        audioEngine,
        (tUs) => setCurrentTimeUs(tUs),
        (framePtsUs) => {
          const dims = sourceDims();
          const p = project();
          const tracks = bakedTracks();
          const tUs = framePtsUs;
          const allowUpscale = Boolean(p?.zoom.auto.allow_upscaling);
          const upscaleMode = allowUpscale ? "fsr1_easu_rcas" : "catmull_rom";
          const frameCfg = p?.frame;
          const paddingPx = frameCfg?.padding_px ?? 0;
          const paddingSides = frameCfg?.padding_sides ?? null;
          const crop = frameCfg?.crop;
          const deviceFrame = frameCfg?.device_frame ?? "none";
          const cornerRadiusPx = frameCfg?.corner_radius_px ?? 0;
          const shadow = frameCfg
            ? {
                blur: frameCfg.shadow.blur,
                opacity: frameCfg.shadow.opacity,
                offsetY: frameCfg.shadow.offset_y,
              }
            : undefined;
          const background = frameCfg?.background;
          const activeMasks = activePrivacyMasksAtUs(p?.privacy_masks, tUs);
          const activeAnnots = activeAnnotationsAtUs(p?.annotations, tUs);
          const activeCallouts = activeAnnots.filter(
            (a) => a.kind === "callout" && a.text.trim().length > 0,
          );
          const hudCfg = {
            ...DEFAULT_SHORTCUT_HUD_SETTINGS,
            ...p?.shortcut_hud,
          };
          const activeCaps = activeShortcutCapsAtUs(hudCfg, tUs);
          const captionCfg = {
            ...DEFAULT_CAPTION_SETTINGS,
            ...p?.captions,
          };
          const activeCaptionState = activeCaptionAtUs(captionCfg, tUs);
          const activeCaptionInput: CaptionBurnInInput | null =
            activeCaptionState
              ? {
                  words: activeCaptionState.words,
                  activeWordIndex: activeCaptionState.activeWordIndex,
                  x: canvas.width * 0.5,
                  y: resolveCaptionPositionY(
                    captionCfg.position,
                    canvas.height,
                  ),
                  maxWidth: canvas.width * 0.8,
                  fontSizePx: Math.min(
                    54,
                    Math.max(
                      14,
                      captionCfg.font_size_px * (canvas.height / 720),
                    ),
                  ),
                  style: normalizeCaptionStyle(captionCfg.style),
                }
              : null;
          const wcCfg = {
            ...DEFAULT_WEBCAM_SETTINGS,
            ...p?.webcam,
          };
          if (
            gpuRenderer &&
            wcCfg.enabled &&
            webcamVideoRef &&
            webcamUrl() &&
            webcamVideoRef.readyState >= 2
          ) {
            const targetSec = Math.max(
              0,
              tUs / 1_000_000 + (wcCfg.start_offset_ms || 0) / 1000,
            );
            if (Math.abs(webcamVideoRef.currentTime - targetSec) > 0.08) {
              webcamVideoRef.currentTime = targetSec;
            }
            gpuRenderer.uploadWebcamSource(webcamVideoRef);
          }
          const hasCalloutTex =
            activeCallouts.length > 0 ||
            activeCaps.length > 0 ||
            activeCaptionInput !== null;
          if (gpuRenderer) {
            if (!hasCalloutTex) {
              gpuRenderer.clearOverlay();
            } else {
              const sampleForOverlay =
                tracks && tracks.durationMs > 0
                  ? sampleBakedMotionAtUs(tracks, tUs)
                  : null;
              const oZoom = sampleForOverlay
                ? Math.max(1.0, sampleForOverlay.camZoom)
                : 1.0;
              const oCx = sampleForOverlay
                ? sampleForOverlay.camCx / Math.max(1, dims.width)
                : 0.5;
              const oCy = sampleForOverlay
                ? sampleForOverlay.camCy / Math.max(1, dims.height)
                : 0.5;
              const oU = computeCompositorUniforms(
                dims.width,
                dims.height,
                Math.max(1, canvas.width),
                Math.max(1, canvas.height),
                oZoom,
                oCx,
                oCy,
                true,
                0,
                paddingPx,
                "catmull_rom",
                0,
                {
                  paddingSides,
                  crop,
                  deviceFrame,
                },
              );
              const invSx = 1 / Math.max(1e-6, oU[8]);
              const invSy = 1 / Math.max(1e-6, oU[13]);
              const tx = oU[10];
              const ty = oU[14];
              const effCrop = computeCroppedSourceRect(
                dims.width,
                dims.height,
                crop,
              );
              const fontScale =
                0.5 *
                (oU[6] / Math.max(1, effCrop.width) +
                  oU[7] / Math.max(1, effCrop.height));
              const placements: Array<CalloutOverlayPlacement> =
                activeCallouts.map((a) => {
                  const p0x = (a.x * dims.width - tx) * invSx;
                  const p0y = (a.y * dims.height - ty) * invSy;
                  const p1x = (a.x2 * dims.width - tx) * invSx;
                  const p1y = (a.y2 * dims.height - ty) * invSy;
                  return {
                    x: Math.min(p0x, p1x),
                    y: Math.min(p0y, p1y),
                    width: Math.abs(p1x - p0x),
                    height: Math.abs(p1y - p0y),
                    fontSizePx: (a.font_size_px || 22) * fontScale,
                    color: a.color || "#FFFFFF",
                    text: a.text,
                  };
                });
              const badgePos = resolveShortcutBadgePositions(
                hudCfg.position,
                canvas.width,
                canvas.height,
              );
              const badges: Array<ShortcutHudBadgeInput> = activeCaps.map(
                (c) => ({
                  label: c.event.label,
                  x: badgePos.x,
                  y: badgePos.y,
                  fontSizePx: hudCfg.font_size_px,
                  opacity: c.opacity,
                }),
              );
              const ovlKey = `${canvas.width}x${canvas.height}|${JSON.stringify(placements)}|${JSON.stringify(badges)}|${JSON.stringify(activeCaptionInput)}`;
              const rgba = rasterizeCalloutOverlayCanvas(
                canvas.width,
                canvas.height,
                [oU[4], oU[5], oU[6], oU[7]],
                placements,
                badges,
                activeCaptionInput,
              );
              if (rgba) {
                gpuRenderer.setOverlayRgba(
                  ovlKey,
                  canvas.width,
                  canvas.height,
                  rgba,
                );
              }
            }
          }

          if (!tracks || tracks.durationMs <= 0) {
            return {
              zoomScale: 1.0,
              centerNormX: 0.5,
              centerNormY: 0.5,
              paddingPx,
              paddingSides,
              crop,
              deviceFrame,
              cornerRadiusPx,
              shadow,
              background,
              privacyMasks: activeMasks,
              annotations: activeAnnots,
              hasCalloutOverlayTex: hasCalloutTex,
              webcam: wcCfg,
              isStatic: true,
              upscaleMode,
            };
          }
          const sample = sampleBakedMotionAtUs(tracks, tUs);
          const staticHold = !isPlaying() || isCameraStaticHold(tracks, tUs);
          const zoomScale = Math.max(1.0, sample.camZoom);

          let cursor: CompositorCursorInput | undefined;
          const activeShape = resolveActiveCursorShape(
            telemetryTimeline(),
            tUs,
          );
          if (activeShape.visible && sample.cursorAlpha > 1e-4) {
            const wantBitmap = p?.cursor.renderer === "bitmap";
            const bmp =
              wantBitmap && activeShape.shapeDef?.png_file
                ? ensureBitmapCursorLoaded(
                    activeShape.shapeDef.png_file,
                    activeShape.shapeDef.hotspot_x,
                    activeShape.shapeDef.hotspot_y,
                  )
                : null;
            if (bmp) {
              cursor = {
                srcX: sample.cursorX,
                srcY: sample.cursorY,
                baseSizeSrcPx: Math.max(bmp.width, bmp.height),
                scale: sample.cursorScale,
                alpha: sample.cursorAlpha,
                hotspotNormX: bmp.hotspotNormX,
                hotspotNormY: bmp.hotspotNormY,
                uvRect: [0, 0, 1, 1],
                isPremultiplied: true,
                keepSizeConstantOnZoom:
                  p?.cursor.keep_size_constant_on_zoom !== false,
                swayRad: sample.cursorSwayRad,
                velSrcX: sample.cursorVelX,
                velSrcY: sample.cursorVelY,
                motionBlurStrength: p?.cursor.motion_blur_strength ?? 0,
                textureKey: bmp.key,
                textureWidth: bmp.width,
                textureHeight: bmp.height,
                textureRgba: bmp.rgbaPremul,
              };
            } else if (cursorAtlasWasm) {
              const effPx = computeEffectiveCursorPx(
                dims.width,
                dims.height,
                Math.max(1, canvas.width),
                Math.max(1, canvas.height),
                zoomScale,
                paddingPx,
                VECTOR_CURSOR_VIEWBOX_PX,
                sample.cursorScale,
                p?.cursor.keep_size_constant_on_zoom !== false,
              );
              const atlas = cursorAtlasWasm.getOrRasterizeAtlas(effPx);
              const slot = atlas.slots[activeShape.vectorKind];
              cursor = {
                srcX: sample.cursorX,
                srcY: sample.cursorY,
                baseSizeSrcPx: VECTOR_CURSOR_VIEWBOX_PX,
                scale: sample.cursorScale,
                alpha: sample.cursorAlpha,
                hotspotNormX: slot.hotspotNormX,
                hotspotNormY: slot.hotspotNormY,
                uvRect: slot.uvRect,
                isPremultiplied: true,
                keepSizeConstantOnZoom:
                  p?.cursor.keep_size_constant_on_zoom !== false,
                swayRad: sample.cursorSwayRad,
                velSrcX: sample.cursorVelX,
                velSrcY: sample.cursorVelY,
                motionBlurStrength: p?.cursor.motion_blur_strength ?? 0,
                textureKey: `vec:${atlas.bucketPx}`,
                textureWidth: atlas.width,
                textureHeight: atlas.height,
                textureRgba: atlas.rgbaPremul,
              };
            }
          }

          let ripple: CompositorRippleInput | undefined;
          if (p?.cursor.ripple.enabled && sample.rippleAlpha > 1e-4) {
            ripple = {
              srcX: sample.rippleX,
              srcY: sample.rippleY,
              radiusSrcPx: Math.max(
                1,
                p.cursor.ripple.radius * sample.rippleProgress,
              ),
              alpha: sample.rippleAlpha,
              style: p.cursor.ripple.style ?? "ripple",
              color: p.cursor.ripple.color ?? "#FFFFFF",
              progress: sample.rippleProgress,
            };
          }

          return {
            zoomScale,
            centerNormX: sample.camCx / Math.max(1, dims.width),
            centerNormY: sample.camCy / Math.max(1, dims.height),
            paddingPx,
            paddingSides,
            crop,
            deviceFrame,
            cornerRadiusPx,
            shadow,
            background,
            cursor,
            ripple,
            privacyMasks: activeMasks,
            annotations: activeAnnots,
            hasCalloutOverlayTex: hasCalloutTex,
            webcam: wcCfg,
            isStatic: staticHold,
            upscaleMode,
          };
        },
        () => project()?.edits ?? [],
        (playing) => setIsPlaying(playing),
      );
      await ctrl.init(support.hardware ? "prefer-hardware" : "prefer-software");
      if (gen !== loadGeneration) {
        ctrl.dispose();
        return;
      }
      previewController = ctrl;
      setPipelineBadge(
        idx.is_proxy
          ? "WebGPU · H.264 Proxy"
          : `WebGPU · ${support.hardware ? "HW" : "SW"} ${idx.codec.split(".")[0]}`,
      );
      await ctrl.seekToUs(0);
    } catch {
      if (gen !== loadGeneration) {
        return;
      }
      disposeGpuRenderer();
      setUseWebGpuCanvas(false);
      setPipelineBadge("Canvas 2D");
    }
  };

  const applyLoadedWorkspace = async (
    ws: EditorProjectWorkspace,
    gen: number,
  ) => {
    history.reset();
    history.markSaved();
    setWorkspace(ws);
    setProject(ws.project);
    setTelemetryTimeline(null);
    setWaveforms([]);
    setWebcamUrl(ws.webcam_url ?? null);
    setCursorBitmapUrls({});
    decodedCursorBitmaps.clear();
    setSelection({ kind: "clip" });
    setSaveStatus("saved");
    setSaveError(null);
    setHistoryTick((t) => t + 1);
    if (tauri) {
      void invokeCommand<TelemetryDebugSession>(
        "load_telemetry_debug_session",
        { folder: ws.recording_folder },
      )
        .then((session) => {
          if (
            gen === loadGeneration &&
            workspace()?.recording_folder === ws.recording_folder
          ) {
            setTelemetryTimeline(session.timeline ?? null);
            setCursorBitmapUrls(session.cursor_bitmap_urls ?? {});
          }
        })
        .catch(() => {});
      void invokeCommand<Array<AudioWaveformPeaks>>("load_audio_waveforms", {
        recordingFolder: ws.recording_folder,
        bucketCount: 600,
      })
        .then((peaks) => {
          if (
            gen === loadGeneration &&
            workspace()?.recording_folder === ws.recording_folder
          ) {
            setWaveforms(peaks);
          }
        })
        .catch(() => {});
      await attachWebCodecsPipeline(ws.recording_folder, false, gen);
    }
  };

  const loadRecordingProject = async (recordingFolder: string) => {
    const gen = ++loadGeneration;
    await autosaver.flushNow();
    if (gen !== loadGeneration) {
      return;
    }
    disposePreviewEngine();
    setLoading(true);
    setErrorMsg(null);
    setIsPlaying(false);
    setCurrentTimeUs(0);
    lastFullBakeKey = "";
    setBakedTracks(null);

    try {
      const ws = await invokeCommand<EditorProjectWorkspace>(
        "load_editor_project",
        { recordingFolder },
      );
      if (gen !== loadGeneration) {
        return;
      }
      await applyLoadedWorkspace(ws, gen);
    } catch (error) {
      if (gen === loadGeneration) {
        setErrorMsg(String(error));
      }
    } finally {
      if (gen === loadGeneration) {
        setLoading(false);
      }
    }
  };

  const refreshLibraryProjects = async () => {
    if (!tauri) {
      setLibraryProjects((prev) =>
        prev.length > 0 ? prev : createSyntheticLibraryProjects(),
      );
      return;
    }
    setLibraryBusy(true);
    try {
      const [items, recs] = await Promise.all([
        invokeCommand<Array<ProjectSummary>>("list_library_projects"),
        invokeCommand<Array<RecordingFolderSummary>>("list_recordings"),
      ]);
      setLibraryProjects(items);
      setRecordings(recs);
    } catch (error) {
      setLibraryNotice(String(error));
    } finally {
      setLibraryBusy(false);
    }
  };

  const openLibraryModal = () => {
    setLibraryNotice(null);
    setShowLibraryModal(true);
    void refreshLibraryProjects();
  };

  const openLibraryItem = async (item: ProjectSummary) => {
    if (item.recording_missing) {
      setLibraryNotice(
        "Relink this project to a valid recording folder first.",
      );
      return;
    }
    if (!tauri) {
      setShowLibraryModal(false);
      setLibraryNotice(null);
      return;
    }
    const gen = ++loadGeneration;
    await autosaver.flushNow();
    if (gen !== loadGeneration) {
      return;
    }
    disposePreviewEngine();
    setLoading(true);
    setLibraryBusy(true);
    setErrorMsg(null);
    setIsPlaying(false);
    setCurrentTimeUs(0);
    lastFullBakeKey = "";
    setBakedTracks(null);
    try {
      const ws = item.project_path
        ? await invokeCommand<EditorProjectWorkspace>("load_project_by_path", {
            projectPath: item.project_path,
          })
        : await invokeCommand<EditorProjectWorkspace>("load_editor_project", {
            recordingFolder: item.recording_path,
          });
      if (gen !== loadGeneration) {
        return;
      }
      await applyLoadedWorkspace(ws, gen);
      setShowLibraryModal(false);
      setLibraryNotice(null);
    } catch (error) {
      setLibraryNotice(String(error));
    } finally {
      setLibraryBusy(false);
      if (gen === loadGeneration) {
        setLoading(false);
      }
    }
  };

  const duplicateLibraryProject = async (item: ProjectSummary) => {
    if (!tauri) {
      const copy: ProjectSummary = {
        ...item,
        project_path: `${item.project_path}.copy.${Date.now()}`,
        name: `${item.name}_copy`,
        modified_ms: Date.now(),
      };
      setLibraryProjects((prev) => [copy, ...prev]);
      setLibraryNotice(`Duplicated ${item.name} (preview).`);
      return;
    }
    setLibraryBusy(true);
    try {
      const created = await invokeCommand<ProjectSummary>(
        "duplicate_editor_project",
        { projectPath: item.project_path },
      );
      setLibraryNotice(`Duplicated as ${created.name}.`);
      await refreshLibraryProjects();
    } catch (error) {
      setLibraryNotice(String(error));
    } finally {
      setLibraryBusy(false);
    }
  };

  const renameLibraryProject = async (
    item: ProjectSummary,
    newName: string,
  ) => {
    if (!tauri) {
      setLibraryProjects((prev) =>
        prev.map((p) =>
          p.project_path === item.project_path
            ? { ...p, name: newName, modified_ms: Date.now() }
            : p,
        ),
      );
      setLibraryNotice(`Renamed to ${newName} (preview).`);
      return;
    }
    setLibraryBusy(true);
    try {
      const renamed = await invokeCommand<ProjectSummary>(
        "rename_editor_project",
        { projectPath: item.project_path, newName },
      );
      const curWs = workspace();
      if (curWs && curWs.project_path === item.project_path) {
        setWorkspace({ ...curWs, project_path: renamed.project_path });
      }
      setLibraryNotice(`Renamed to ${renamed.name}.`);
      await refreshLibraryProjects();
    } catch (error) {
      setLibraryNotice(String(error));
    } finally {
      setLibraryBusy(false);
    }
  };

  const deleteLibraryProject = async (item: ProjectSummary) => {
    if (!tauri) {
      setLibraryProjects((prev) =>
        prev.filter((p) => p.project_path !== item.project_path),
      );
      setLibraryNotice(`Deleted project ${item.name} (preview).`);
      return;
    }
    setLibraryBusy(true);
    try {
      await invokeCommand("delete_editor_project", {
        projectPath: item.project_path,
      });
      setLibraryNotice(`Deleted project ${item.name}. Recording preserved.`);
      await refreshLibraryProjects();
    } catch (error) {
      setLibraryNotice(String(error));
    } finally {
      setLibraryBusy(false);
    }
  };

  const relinkLibraryProject = async (
    item: ProjectSummary,
    recordingFolder: string,
  ) => {
    if (!tauri) {
      setLibraryProjects((prev) =>
        prev.map((p) =>
          p.project_path === item.project_path
            ? {
                ...p,
                recording_path: recordingFolder,
                recording_missing: false,
              }
            : p,
        ),
      );
      setLibraryNotice(`Relinked ${item.name} (preview).`);
      return;
    }
    setLibraryBusy(true);
    try {
      await invokeCommand("relink_editor_project", {
        projectPath: item.project_path,
        recordingFolder,
      });
      setLibraryNotice(`Relinked ${item.name}.`);
      await refreshLibraryProjects();
    } catch (error) {
      setLibraryNotice(String(error));
    } finally {
      setLibraryBusy(false);
    }
  };

  const importExternalVideoFile = async (file: File) => {
    if (!tauri) {
      const stem = file.name.replace(/\.[^.]+$/, "") || "imported_clip";
      setLibraryProjects((prev) => [
        {
          project_path: `synthetic://projects/imp_${Date.now()}.project.json`,
          recording_path: `synthetic://imp_${stem}`,
          name: stem,
          edit_count: 1,
          zoom_segment_count: 0,
          modified_ms: Date.now(),
          duration_us: 30_000_000,
          width: 1920,
          height: 1080,
          recording_missing: false,
          imported: true,
          thumbnail_url: null,
        },
        ...prev,
      ]);
      setLibraryNotice(`Imported ${file.name} (preview).`);
      return;
    }
    const gen = ++loadGeneration;
    setLibraryBusy(true);
    setLibraryNotice(`Importing ${file.name}...`);
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      const ws = await invokeCommand<EditorProjectWorkspace>(
        "import_external_video_bytes",
        { fileName: file.name, bytes },
      );
      if (gen !== loadGeneration) {
        return;
      }
      await applyLoadedWorkspace(ws, gen);
      setShowLibraryModal(false);
      setLibraryNotice(null);
      await refreshLibraryProjects();
    } catch (error) {
      setLibraryNotice(String(error));
    } finally {
      setLibraryBusy(false);
    }
  };

  const importExternalVideoPath = async (sourcePath: string) => {
    if (!tauri) {
      setLibraryNotice("Path import requires the desktop app runtime.");
      return;
    }
    const gen = ++loadGeneration;
    setLibraryBusy(true);
    setLibraryNotice("Importing video...");
    try {
      const ws = await invokeCommand<EditorProjectWorkspace>(
        "import_external_video",
        { sourcePath },
      );
      if (gen !== loadGeneration) {
        return;
      }
      await applyLoadedWorkspace(ws, gen);
      setShowLibraryModal(false);
      setLibraryNotice(null);
      await refreshLibraryProjects();
    } catch (error) {
      setLibraryNotice(String(error));
    } finally {
      setLibraryBusy(false);
    }
  };

  const initializeWorkspace = async (initialFolder: string | null) => {
    if (!tauri) {
      const demo = createSyntheticEditorWorkspace();
      history.reset();
      history.markSaved();
      setWorkspace(demo);
      setProject(demo.project);
      setWaveforms([synthesizeFallbackWaveform(demo.duration_us, 120)]);
      setRecordings([
        {
          folder: demo.recording_folder,
          name: "rec_2026-12-05_demo (synthetic)",
          active_duration_ms: Math.round(demo.duration_us / 1000),
          has_video: false,
          has_telemetry: true,
          target_kind: "display",
          width: 2560,
          height: 1440,
        },
      ]);
      setHistoryTick((t) => t + 1);
      return;
    }

    try {
      const list =
        await invokeCommand<Array<RecordingFolderSummary>>("list_recordings");
      setRecordings(list);
      const target = initialFolder?.trim() || list[0]?.folder;
      if (target) {
        await loadRecordingProject(target);
      }
    } catch (error) {
      setErrorMsg(String(error));
    }
  };

  const telemetryBakeBase = createMemo(() => {
    const ws = workspace();
    if (!ws) {
      return null;
    }
    const timeline = telemetryTimeline();
    const dims = sourceDims();
    const durationMs = Math.max(
      1,
      Math.min(600_000, Math.round(durationUs() / 1000)),
    );

    if (timeline && timeline.move_t_us.length > 0) {
      const moveLen = Math.min(
        timeline.move_t_us.length,
        timeline.move_x.length,
        timeline.move_y.length,
      );
      const moveTUs = new BigUint64Array(moveLen);
      const moveX = new Float32Array(moveLen);
      const moveY = new Float32Array(moveLen);
      for (let i = 0; i < moveLen; i += 1) {
        moveTUs[i] = BigInt(Math.max(0, Math.round(timeline.move_t_us[i])));
        moveX[i] = timeline.move_x[i];
        moveY[i] = timeline.move_y[i];
      }

      const gaps: Array<{ startUs: bigint; endUs: bigint }> = [];
      for (const m of timeline.markers) {
        if (m.marker.kind === "hook_gap") {
          const durMs = Number(m.marker.metadata?.duration_ms ?? 0);
          if (Number.isFinite(durMs) && durMs > 0) {
            const startUs = BigInt(Math.max(0, Math.round(m.t_us)));
            gaps.push({
              startUs,
              endUs: startUs + BigInt(Math.round(durMs)) * 1000n,
            });
          }
        }
      }
      const gapStartUs = new BigUint64Array(gaps.length);
      const gapEndUs = new BigUint64Array(gaps.length);
      for (let i = 0; i < gaps.length; i += 1) {
        gapStartUs[i] = gaps[i].startUs;
        gapEndUs[i] = gaps[i].endUs;
      }

      const downs = timeline.buttons.filter((b) => b.action === "down");
      const clickTUs = new BigUint64Array(downs.length);
      const clickX = new Float32Array(downs.length);
      const clickY = new Float32Array(downs.length);
      for (let i = 0; i < downs.length; i += 1) {
        clickTUs[i] = BigInt(Math.max(0, Math.round(downs[i].t_us)));
        clickX[i] = downs[i].x;
        clickY[i] = downs[i].y;
      }

      return {
        key: `${ws.recording_folder}|real|${durationMs}|${dims.width}x${dims.height}`,
        moveTUs,
        moveX,
        moveY,
        gapStartUs,
        gapEndUs,
        clickTUs,
        clickX,
        clickY,
        durationMs,
        sourceWidth: dims.width,
        sourceHeight: dims.height,
      };
    }

    const steps = Math.max(2, Math.min(240, Math.ceil(durationMs / 250)));
    const moveTUs = new BigUint64Array(steps);
    const moveX = new Float32Array(steps);
    const moveY = new Float32Array(steps);
    for (let i = 0; i < steps; i += 1) {
      const frac = i / (steps - 1);
      moveTUs[i] = BigInt(Math.round(frac * durationMs * 1000));
      moveX[i] = dims.width * (0.2 + 0.6 * frac);
      moveY[i] = dims.height * (0.5 + 0.15 * Math.sin(frac * Math.PI * 2));
    }
    const clicks = ws.click_timestamps_us ?? [];
    const clickTUs = new BigUint64Array(clicks.length);
    const clickX = new Float32Array(clicks.length);
    const clickY = new Float32Array(clicks.length);
    for (let i = 0; i < clicks.length; i += 1) {
      const frac = Math.min(
        1,
        Math.max(0, clicks[i] / Math.max(1, durationMs * 1000)),
      );
      clickTUs[i] = BigInt(Math.max(0, Math.round(clicks[i])));
      clickX[i] = dims.width * (0.2 + 0.6 * frac);
      clickY[i] = dims.height * (0.5 + 0.15 * Math.sin(frac * Math.PI * 2));
    }
    return {
      key: `${ws.recording_folder}|synth|${durationMs}|${dims.width}x${dims.height}`,
      moveTUs,
      moveX,
      moveY,
      gapStartUs: new BigUint64Array(0),
      gapEndUs: new BigUint64Array(0),
      clickTUs,
      clickX,
      clickY,
      durationMs,
      sourceWidth: dims.width,
      sourceHeight: dims.height,
    };
  });

  const cursorSettingsKey = createMemo(() =>
    JSON.stringify(project()?.cursor ?? null),
  );
  const zoomSegmentsKey = createMemo(() =>
    JSON.stringify(project()?.zoom.segments ?? []),
  );

  createEffect(() => {
    const base = telemetryBakeBase();
    const curKey = cursorSettingsKey();
    void zoomSegmentsKey();
    const p = project();
    if (!base || !p) {
      return;
    }

    const fullKey = `${base.key}|${curKey}`;
    const existing = bakedTracks();
    if (
      fullKey === lastFullBakeKey &&
      existing &&
      existing.durationMs === base.durationMs
    ) {
      void motionClient
        .bakeCameraOnly(
          p.zoom.segments,
          base.sourceWidth,
          base.sourceHeight,
          10.0,
        )
        .then((cam) => {
          if (!cam) {
            return;
          }
          setBakedTracks((prev) =>
            prev && prev.durationMs === cam.camZoom.length
              ? {
                  ...prev,
                  camCx: cam.camCx,
                  camCy: cam.camCy,
                  camZoom: cam.camZoom,
                  cameraBitHashHex: cam.cameraBitHashHex,
                }
              : prev,
          );
        })
        .catch(() => {});
      return;
    }

    lastFullBakeKey = fullKey;
    const config = cursorSettingsToBakeConfig(p.cursor);
    const input: CursorBakeInput = {
      moveTUs: base.moveTUs,
      moveX: base.moveX,
      moveY: base.moveY,
      gapStartUs: base.gapStartUs,
      gapEndUs: base.gapEndUs,
      clickTUs: base.clickTUs,
      clickX: base.clickX,
      clickY: base.clickY,
      durationMs: base.durationMs,
      config,
      zoomSegments: p.zoom.segments,
      sourceWidth: base.sourceWidth,
      sourceHeight: base.sourceHeight,
    };

    void motionClient.bake(input).then((tracks) => {
      if (tracks) {
        setBakedTracks(tracks);
      }
    });
  });

  const fallbackVideoTransform = createMemo(() => {
    if (useWebGpuCanvas()) {
      return undefined;
    }
    const tracks = bakedTracks();
    if (!tracks || tracks.durationMs <= 0) {
      return undefined;
    }
    const sample = sampleBakedMotionAtUs(tracks, currentTimeUs());
    const z = Math.max(1.0, sample.camZoom);
    if (z <= 1.0005) {
      return undefined;
    }
    const dims = sourceDims();
    const normX = Math.min(
      1,
      Math.max(0, sample.camCx / Math.max(1, dims.width)),
    );
    const normY = Math.min(
      1,
      Math.max(0, sample.camCy / Math.max(1, dims.height)),
    );
    const txPct = (0.5 - normX) * 100;
    const tyPct = (0.5 - normY) * 100;
    return `scale(${z.toFixed(4)}) translate3d(${txPct.toFixed(3)}%, ${tyPct.toFixed(3)}%, 0)`;
  });

  createEffect(() => {
    if (useWebGpuCanvas() || !isPlaying() || !videoRef) {
      if (html5PlayRafId !== null) {
        cancelAnimationFrame(html5PlayRafId);
        html5PlayRafId = null;
      }
      return;
    }
    const tick = () => {
      if (!videoRef || videoRef.paused || videoRef.ended || useWebGpuCanvas()) {
        html5PlayRafId = null;
        return;
      }
      setCurrentTimeUs(Math.round(videoRef.currentTime * 1_000_000));
      html5PlayRafId = requestAnimationFrame(tick);
    };
    html5PlayRafId = requestAnimationFrame(tick);
  });

  const startSyntheticPlayback = () => {
    stopSyntheticPlayback();
    const edits = project()?.edits ?? [];
    const dur = durationUs();
    const startRes = resolvePlaybackSourceTime(edits, currentTimeUs(), dur);
    if (startRes.status === "end") {
      setCurrentTimeUs(getClipTrimBounds(edits, dur).trimInUs);
    } else if (startRes.status === "skip") {
      setCurrentTimeUs(startRes.sourceUs);
    }
    setIsPlaying(true);
    syntheticLastPerfMs = performance.now();

    const tick = (nowMs: number) => {
      const rate = effectiveSpeedRateAtUs(
        project()?.speed_segments ?? [],
        currentTimeUs(),
      );
      const dtUs = Math.max(
        0,
        Math.round((nowMs - syntheticLastPerfMs) * 1000 * rate),
      );
      syntheticLastPerfMs = nowMs;
      const curEdits = project()?.edits ?? [];
      const res = resolvePlaybackSourceTime(
        curEdits,
        currentTimeUs() + dtUs,
        durationUs(),
      );
      if (res.status === "end") {
        setCurrentTimeUs(res.sourceUs);
        setIsPlaying(false);
        syntheticPlayRafId = null;
        return;
      }
      setCurrentTimeUs(res.sourceUs);
      syntheticPlayRafId = requestAnimationFrame(tick);
    };
    syntheticPlayRafId = requestAnimationFrame(tick);
  };

  const togglePlay = () => {
    if (previewController) {
      if (previewController.isPlaying()) {
        previewController.pause();
      } else {
        void previewController.play();
      }
      return;
    }
    if (videoRef && workspace()?.media_url) {
      if (videoRef.paused || videoRef.ended) {
        const edits = project()?.edits ?? [];
        const dur = durationUs();
        const res = resolvePlaybackSourceTime(edits, currentTimeUs(), dur);
        const startUs =
          res.status === "end"
            ? getClipTrimBounds(edits, dur).trimInUs
            : videoRef.ended || currentTimeUs() >= dur - 5000
              ? 0
              : res.sourceUs;
        if (Math.abs(startUs - currentTimeUs()) > 1000 || videoRef.ended) {
          videoRef.currentTime = startUs / 1_000_000;
          setCurrentTimeUs(startUs);
        }
        setIsPlaying(true);
        void videoRef.play().catch(() => setIsPlaying(false));
      } else {
        videoRef.pause();
        setIsPlaying(false);
      }
    } else if (isPlaying()) {
      stopSyntheticPlayback();
      setIsPlaying(false);
    } else {
      startSyntheticPlayback();
    }
  };

  const seekToUs = (nextUs: number) => {
    const clamped = Math.max(0, Math.min(durationUs(), Math.round(nextUs)));
    setCurrentTimeUs(clamped);
    if (previewController) {
      void previewController.seekToUs(clamped);
      if (previewController.isPlaying() && audioEngine.hasTracks()) {
        void audioEngine.playFrom(clamped);
      }
      return;
    }
    if (videoRef && workspace()?.media_url) {
      videoRef.currentTime = clamped / 1_000_000;
    }
  };

  const addManualZoomAtPlayhead = () => {
    const p = project();
    if (!p) {
      return;
    }
    const total = durationUs();
    const startUs = Math.min(currentTimeUs(), Math.max(0, total - 1_500_000));
    const endUs = Math.min(total, startUs + 2_000_000);
    const id = `seg-manual-${Date.now()}`;
    const initialScale = clampZoomScaleToLossless(
      p.zoom.auto.scale,
      losslessZoomLimit(),
      p.zoom.auto.allow_upscaling,
    );
    dispatchCommand(
      addZoomSegmentCommand({
        id,
        origin: "manual",
        edited: true,
        start_us: startUs,
        end_us: Math.max(startUs + 250_000, endUs),
        scale: initialScale,
        target: { kind: "follow_cursor", dead_zone: 48 },
        ease_in: { ...p.zoom.auto.ease_in },
        ease_out: { ...p.zoom.auto.ease_out },
      }),
    );
    setSelection({ kind: "zoom_segment", id });
  };

  const addSpeedSegmentAtPlayhead = () => {
    const total = durationUs();
    const startUs = Math.min(currentTimeUs(), Math.max(0, total - 1_000_000));
    const endUs = Math.min(total, startUs + 2_000_000);
    const id = `spd-${Date.now()}`;
    dispatchCommand(
      addSpeedSegmentCommand({
        id,
        start_us: startUs,
        end_us: Math.max(startUs + 250_000, endUs),
        rate: 2.0,
      }),
    );
    setSelection({ kind: "speed_segment", id });
  };

  const splitAtPlayhead = () => {
    const p = project();
    if (!p) {
      return;
    }
    const next = splitEditAtPlayhead(p.edits, currentTimeUs(), durationUs());
    if (next) {
      dispatchCommand(updateEditsCommand("Split clip", next));
    }
  };

  const detectAudioSilences = async (options: {
    thresholdDb: number;
    minSilenceMs: number;
    paddingMs: number;
  }): Promise<Array<SilenceRange>> => {
    const ws = workspace();
    if (!ws) {
      return [];
    }
    if (!tauri) {
      const dur = durationUs();
      return [
        {
          start_us: Math.round(dur * 0.42),
          end_us: Math.round(dur * 0.52),
        },
      ];
    }
    return invokeCommand<Array<SilenceRange>>("detect_audio_silences", {
      recordingFolder: ws.recording_folder,
      thresholdDb: options.thresholdDb,
      minSilenceMs: options.minSilenceMs,
      paddingMs: options.paddingMs,
    });
  };

  const applySilenceCuts = (ranges: ReadonlyArray<SilenceRange>) => {
    const p = project();
    if (!p) {
      return;
    }
    const next = cutSilencesFromEdits(p.edits, ranges, durationUs());
    if (next) {
      dispatchCommand(updateEditsCommand("Remove silences", next));
    }
  };

  const refreshCaptionModels = async () => {
    if (!tauri) {
      return;
    }
    try {
      const res = await invokeCommand<CaptionModelsResponse>(
        "list_caption_models",
      );
      setCaptionModels(res);
    } catch {
      /* optional offline lookup */
    }
  };

  const downloadCaptionModel = async (modelId: string) => {
    if (!tauri) {
      setCaptionStatusNote("Model download requires the desktop app runtime.");
      return;
    }
    setCaptionBusyAction("download");
    setCaptionStatusNote(`Downloading ${modelId}...`);
    try {
      const res = await invokeCommand<CaptionModelsResponse>(
        "download_caption_model",
        { modelId },
      );
      setCaptionModels(res);
      setCaptionStatusNote(`Model ${modelId} is ready locally.`);
    } catch (error) {
      setCaptionStatusNote(String(error));
    } finally {
      setCaptionBusyAction(null);
    }
  };

  const transcribeCaptions = async (
    modelId: string,
  ): Promise<OfflineTranscriptionResult | null> => {
    const ws = workspace();
    if (!ws) {
      return null;
    }
    if (!tauri) {
      setCaptionStatusNote(
        "Browser preview loaded sample word-level captions.",
      );
      return null;
    }
    setCaptionBusyAction("transcribe");
    setCaptionStatusNote("Transcribing audio locally...");
    try {
      const res = await invokeCommand<OfflineTranscriptionResult>(
        "transcribe_recording_captions",
        {
          recordingFolder: ws.recording_folder,
          modelId,
        },
      );
      dispatchCommand(
        updateCaptionsCommand(
          {
            enabled: res.segments.length > 0,
            model_id: modelId,
            segments: res.segments,
          },
          "Transcribe captions",
        ),
      );
      setCaptionStatusNote(
        res.note ??
          `Transcribed ${res.segments.length} cues via ${res.engine}.`,
      );
      return res;
    } catch (error) {
      setCaptionStatusNote(String(error));
      return null;
    } finally {
      setCaptionBusyAction(null);
    }
  };

  const exportCaptionsFile = async (format: "srt" | "vtt") => {
    const ws = workspace();
    const p = project();
    if (!ws || !p) {
      return;
    }
    if (!tauri) {
      throw new Error("desktop export unavailable");
    }
    const path = await invokeCommand<string>("export_captions_file", {
      recordingFolder: ws.recording_folder,
      format,
      segments: p.captions?.segments ?? [],
    });
    setCaptionStatusNote(`Saved ${path}`);
  };

  const cutCaptionPhrase = (seg: CaptionSegment) => {
    const p = project();
    if (!p) {
      return;
    }
    const next = cutRangeFromEdits(
      p.edits,
      seg.start_us,
      seg.end_us,
      durationUs(),
    );
    if (next) {
      dispatchCommand(updateEditsCommand("Cut caption phrase", next));
    }
  };

  const addPrivacyMaskAtPlayhead = () => {
    const id = `msk-${Date.now()}`;
    const mask = createDefaultPrivacyMask(id, currentTimeUs(), durationUs());
    dispatchCommand(addPrivacyMaskCommand(mask));
    setSelection({ kind: "privacy_mask", id });
  };

  const addAnnotationAtPlayhead = () => {
    const id = `ann-${Date.now()}`;
    const annot = createDefaultAnnotation(id, currentTimeUs(), durationUs());
    dispatchCommand(addAnnotationCommand(annot));
    setSelection({ kind: "annotation", id });
  };

  const duplicateZoomSegment = (id: string) => {
    const p = project();
    const seg = p?.zoom.segments.find((s) => s.id === id);
    if (!seg) {
      return;
    }
    const dur = Math.max(250_000, seg.end_us - seg.start_us);
    const startUs = Math.min(
      seg.end_us + 100_000,
      Math.max(0, durationUs() - dur),
    );
    const nextId = `seg-manual-${Date.now()}`;
    dispatchCommand(
      addZoomSegmentCommand({
        ...structuredClone(seg),
        id: nextId,
        origin: "manual",
        edited: true,
        start_us: startUs,
        end_us: Math.min(durationUs(), startUs + dur),
      }),
    );
    setSelection({ kind: "zoom_segment", id: nextId });
  };

  const duplicateAnnotation = (id: string) => {
    const p = project();
    const annot = (p?.annotations ?? []).find((a) => a.id === id);
    if (!annot) {
      return;
    }
    const dur = Math.max(250_000, annot.end_us - annot.start_us);
    const startUs = Math.min(
      annot.end_us + 100_000,
      Math.max(0, durationUs() - dur),
    );
    const nextId = `ann-${Date.now()}`;
    dispatchCommand(
      addAnnotationCommand({
        ...structuredClone(annot),
        id: nextId,
        start_us: startUs,
        end_us: Math.min(durationUs(), startUs + dur),
      }),
    );
    setSelection({ kind: "annotation", id: nextId });
  };

  const stopSyntheticExport = () => {
    if (syntheticExportTimer !== null) {
      clearInterval(syntheticExportTimer);
      syntheticExportTimer = null;
    }
  };

  const startExportJob = async (options: {
    preset: ExportPresetId;
    width: number;
    height: number;
    fps: number;
    quality: number;
    gifMaxWidth?: number;
    fileName: string;
  }) => {
    const ws = workspace();
    const curProject = project();
    if (!ws || !curProject) {
      return;
    }
    setExportToast(null);
    await flushSave();

    if (tauri) {
      const status = await invokeCommand<ExportJobStatus>("start_export", {
        req: {
          recording_folder: ws.recording_folder,
          project: curProject,
          preset: options.preset,
          output_width: options.width,
          output_height: options.height,
          fps: options.fps,
          quality: options.quality,
          gif_max_width: options.gifMaxWidth,
          file_name: options.fileName,
        },
      });
      setExportStatus(status);
      return;
    }

    stopSyntheticExport();
    const spec = getExportPreset(options.preset);
    const jobId = syntheticExportJobId++;
    const totalFrames = Math.max(
      30,
      Math.round((durationUs() / 1_000_000) * options.fps),
    );
    const estBytes = estimateExportFileSizeBytes({
      presetId: options.preset,
      width: options.width,
      height: options.height,
      fps: options.fps,
      durationUs: durationUs(),
      quality: options.quality,
      hasAudio: !spec.muted,
      gifMaxWidth: options.gifMaxWidth,
    });
    const outName = `${options.fileName}.${spec.containerExt}`;
    const startMs = Date.now();
    const baseStatus: ExportJobStatus = {
      job_id: jobId,
      phase: "running",
      recording_folder: ws.recording_folder,
      output_path: `synthetic://exports/${outName}`,
      output_dir: "synthetic://exports",
      file_name: outName,
      preset: spec.id,
      preset_label: spec.label,
      width: options.width,
      height: options.height,
      fps: options.fps,
      frames_rendered: 0,
      frames_encoded: 0,
      total_frames: totalFrames,
      progress_pct: 0,
      elapsed_ms: 0,
      eta_ms: null,
      bytes_written: null,
      has_audio: !spec.muted,
      audio_rnnoise_applied:
        !spec.muted &&
        !curProject.audio.tracks.mic.muted &&
        curProject.audio.tracks.mic.denoise_rnnoise,
    };
    setExportStatus(baseStatus);

    let step = 0;
    const totalSteps = 24;
    syntheticExportTimer = setInterval(() => {
      step += 1;
      const elapsedMs = Date.now() - startMs;
      if (step >= totalSteps) {
        stopSyntheticExport();
        setExportStatus((prev) => ({
          ...prev,
          phase: "completed",
          frames_rendered: totalFrames,
          frames_encoded: totalFrames,
          progress_pct: 100,
          elapsed_ms: elapsedMs,
          eta_ms: 0,
          bytes_written: estBytes,
        }));
        return;
      }
      const framesDone = Math.round((totalFrames * step) / totalSteps);
      const pct = (framesDone / totalFrames) * 100;
      setExportStatus((prev) => ({
        ...prev,
        frames_rendered: Math.min(totalFrames, framesDone + 2),
        frames_encoded: framesDone,
        progress_pct: pct,
        elapsed_ms: elapsedMs,
        eta_ms: computeExportEtaMs(framesDone, totalFrames, elapsedMs),
      }));
    }, 120);
  };

  const cancelExportJob = async () => {
    if (tauri) {
      try {
        const status = await invokeCommand<ExportJobStatus>("cancel_export");
        setExportStatus(status);
      } catch (error) {
        setErrorMsg(String(error));
      }
      return;
    }
    stopSyntheticExport();
    setExportStatus((prev) => ({
      ...prev,
      phase: "cancelled",
      eta_ms: null,
      bytes_written: null,
      error: undefined,
    }));
  };

  const revealExportOutput = async (outputPath: string) => {
    if (!outputPath) {
      return;
    }
    if (tauri) {
      await invokeCommand("reveal_export_output", { path: outputPath }).catch(
        (error: unknown) => setErrorMsg(String(error)),
      );
      return;
    }
    setExportToast(`Export saved to ${outputPath}`);
  };

  const openCaptureBar = () => {
    if (!tauri) {
      return;
    }
    void invokeCommand("show_capture_bar").catch((error: unknown) =>
      setErrorMsg(String(error)),
    );
  };

  const openDebugViewer = async () => {
    const folder = workspace()?.recording_folder;
    if (!tauri) {
      window.open("/?view=debug-viewer", "_blank", "noopener");
      return;
    }
    if (folder) {
      await invokeCommand("open_telemetry_debug_viewer", { folder }).catch(
        (error: unknown) => setErrorMsg(String(error)),
      );
    }
  };

  const saveStatusLabel = createMemo(() => {
    const s = saveStatus();
    if (s === "saving") {
      return "Saving…";
    }
    if (s === "dirty") {
      return "Unsaved";
    }
    if (s === "error") {
      return "Save failed";
    }
    return "Saved";
  });

  createEffect(() => {
    const mix = project()?.audio;
    if (mix) {
      audioEngine.applyMix(mix);
    }
  });

  createEffect(() => {
    const rate = effectiveSpeedRateAtUs(
      project()?.speed_segments ?? [],
      currentTimeUs(),
    );
    if (videoRef && Math.abs(videoRef.playbackRate - rate) > 0.01) {
      videoRef.playbackRate = rate;
    }
    audioEngine.setPlaybackRate(rate);
  });

  createEffect(() => {
    void gpuRendererTick();
    const bg = project()?.frame.background;
    if (!gpuRenderer) {
      return;
    }
    if (bg?.kind !== "image" || !bg.path.trim()) {
      if (loadedBgImageUrl !== null) {
        loadedBgImageUrl = null;
        gpuRenderer.clearBackgroundImage();
        setBgImageReadyTick((n) => n + 1);
      }
      return;
    }
    const rawPath = bg.path.trim();
    if (rawPath === loadedBgImageUrl) {
      return;
    }
    loadedBgImageUrl = rawPath;
    void (async () => {
      try {
        const fetchUrl =
          rawPath.startsWith("data:") ||
          rawPath.startsWith("blob:") ||
          rawPath.startsWith("http://") ||
          rawPath.startsWith("https://")
            ? rawPath
            : tauri
              ? await invokeCommand<string>("register_background_image", {
                  path: rawPath,
                })
              : rawPath;
        const { width, height, rgba } = await decodeImageUrlToRgba(
          fetchUrl,
          false,
        );
        if (loadedBgImageUrl === rawPath && gpuRenderer) {
          gpuRenderer.setBackgroundImage(rawPath, width, height, rgba);
          setBgImageReadyTick((n) => n + 1);
        }
      } catch (error) {
        if (loadedBgImageUrl === rawPath) {
          setErrorMsg(String(error));
        }
      }
    })();
  });

  const visualRerenderKey = createMemo(() => {
    const p = project();
    return JSON.stringify({
      allowUp: p?.zoom.auto.allow_upscaling ?? false,
      frame: p?.frame ?? null,
      cursor: p?.cursor ?? null,
      masks: p?.privacy_masks ?? [],
      annots: p?.annotations ?? [],
      webcam: p?.webcam ?? null,
      hud: p?.shortcut_hud ?? null,
      captions: p?.captions ?? null,
    });
  });

  createEffect(() => {
    void bakedTracks();
    void visualRerenderKey();
    void cursorAtlasReady();
    void bgImageReadyTick();
    if (previewController && !previewController.isPlaying()) {
      previewController.rerender(true);
    }
  });

  onMount(() => {
    let prewarmCancelled = false;
    void RenderCursorAtlasWasm.instantiate()
      .then((wasm) => {
        if (prewarmCancelled) {
          return;
        }
        cursorAtlasWasm = wasm;
        setCursorAtlasReady(true);
        // Pre-warm common cursor buckets across zoom levels off the hot path
        const buckets = [23, 32, 45, 64, 91, 128];
        let idx = 0;
        const warmNext = () => {
          if (prewarmCancelled || !cursorAtlasWasm || idx >= buckets.length) {
            cursorPrewarmTimer = null;
            return;
          }
          try {
            cursorAtlasWasm.getOrRasterizeAtlas(buckets[idx]);
          } catch {
            /* best-effort prewarm */
          }
          idx += 1;
          cursorPrewarmTimer = setTimeout(warmNext, 16);
        };
        cursorPrewarmTimer = setTimeout(warmNext, 60);
      })
      .catch(() => {});

    const params = new URLSearchParams(window.location.search);
    void initializeWorkspace(params.get("folder"));
    void refreshCaptionModels();

    const unlisteners: Array<() => void> = [];
    if (tauri) {
      void listenEvent<string>("recorder://editor-open-recording", (folder) => {
        void invokeCommand<Array<RecordingFolderSummary>>("list_recordings")
          .then((list) => setRecordings(list))
          .catch(() => {});
        void loadRecordingProject(folder);
      }).then((fn) => unlisteners.push(fn));

      void listenEvent<ProxyStatusEvent>("recorder://proxy-status", (ev) => {
        const ws = workspace();
        if (!ws || ev.recording_folder !== ws.recording_folder) {
          return;
        }
        if (ev.status.state === "ready") {
          setProxyNotice(null);
          const gen = ++loadGeneration;
          void attachWebCodecsPipeline(ws.recording_folder, true, gen);
        } else if (ev.status.state === "failed") {
          setProxyNotice(`Preview proxy failed: ${ev.status.error}`);
        }
      }).then((fn) => unlisteners.push(fn));

      void listenEvent("recorder://recording-completed", () => {
        void invokeCommand<Array<RecordingFolderSummary>>("list_recordings")
          .then((list) => setRecordings(list))
          .catch(() => {});
      }).then((fn) => unlisteners.push(fn));

      void listenEvent<ExportJobStatus>("recorder://export-status", (ev) => {
        setExportStatus(ev);
      }).then((fn) => unlisteners.push(fn));

      void invokeCommand<ExportJobStatus>("get_export_status")
        .then((status) => {
          if (status.phase !== "idle") {
            setExportStatus(status);
          }
        })
        .catch(() => {});
    }

    const onKeyDown = (e: KeyboardEvent) => {
      if (showExportDialog() || showLibraryModal()) {
        return;
      }
      const mod = e.ctrlKey || e.metaKey;
      if (!mod) {
        return;
      }
      const target = e.target instanceof HTMLElement ? e.target : null;
      const tag = target?.tagName;
      const isTextField =
        tag === "TEXTAREA" ||
        target?.isContentEditable ||
        (tag === "INPUT" &&
          ["text", "number", "search", "url"].includes(
            (target as HTMLInputElement).type.toLowerCase(),
          ));
      const key = e.key.toLowerCase();
      if (!isTextField && key === "z" && !e.shiftKey) {
        e.preventDefault();
        performUndo();
        return;
      }
      if (!isTextField && (key === "y" || (e.shiftKey && key === "z"))) {
        e.preventDefault();
        performRedo();
        return;
      }
      if (key === "s") {
        e.preventDefault();
        void flushSave();
        return;
      }
      if (key === "e" && project()) {
        e.preventDefault();
        setShowExportDialog(true);
        return;
      }
      if (key === "o") {
        e.preventDefault();
        openLibraryModal();
        return;
      }
    };

    const onBeforeUnload = () => {
      void flushSave();
    };

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("beforeunload", onBeforeUnload);

    onCleanup(() => {
      prewarmCancelled = true;
      if (cursorPrewarmTimer !== null) {
        clearTimeout(cursorPrewarmTimer);
        cursorPrewarmTimer = null;
      }
      void flushSave();
      autosaver.cancel();
      if (webcamObjectUrl) {
        URL.revokeObjectURL(webcamObjectUrl);
        webcamObjectUrl = null;
      }
      stopSyntheticExport();
      disposePreviewEngine();
      audioEngine.dispose();
      motionClient.dispose();
      if (autoZoomWasmPromise) {
        void autoZoomWasmPromise.then((w) => w.dispose());
        autoZoomWasmPromise = null;
      }
      for (const fn of unlisteners) {
        fn();
      }
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("beforeunload", onBeforeUnload);
    });
  });

  const [themePref, setThemePref] = createSignal<ThemePreference>("system");
  const zoomMarkTimestampsUs = createMemo(() => {
    const tl = telemetryTimeline();
    if (!tl) {
      return [];
    }
    return tl.markers
      .filter((m) => m.marker.kind === "zoom_mark")
      .map((m) => m.t_us);
  });

  const cycleTheme = async () => {
    const next = cycleThemePreference(themePref());
    setThemePref(next);
    applyThemePreference(next);
    if (!isTauriRuntime()) {
      return;
    }
    try {
      const current = await invokeCommand<SettingsResponse>("get_settings");
      await invokeCommand("update_settings", {
        next: { ...current.settings, theme: next },
      });
    } catch {
      /* best-effort theme persist */
    }
  };

  onMount(() => {
    if (isTauriRuntime()) {
      void invokeCommand<SettingsResponse>("get_settings")
        .then((res) => {
          const pref = res.settings.theme ?? "system";
          setThemePref(pref);
          applyThemePreference(pref);
        })
        .catch(() => {});
    }
  });

  return (
    <main class="editor-shell">
      <header class="editor-toolbar glass-surface">
        <div class="editor-toolbar__left">
          <h1 class="editor-toolbar__title">Acuta</h1>
          <button
            type="button"
            class="bar-chip"
            title="Open Project Library (Ctrl+O)"
            onClick={openLibraryModal}
          >
            Library
          </button>
          <Show when={recordings().length > 0}>
            <select
              class="debug-viewer__select"
              aria-label="Open recording project"
              value={workspace()?.recording_folder ?? ""}
              onChange={(e) => {
                const folder = e.currentTarget.value;
                if (folder && tauri) {
                  void loadRecordingProject(folder);
                }
              }}
            >
              <For each={recordings()}>
                {(rec) => (
                  <option value={rec.folder}>
                    {rec.name} ({rec.width}×{rec.height})
                  </option>
                )}
              </For>
            </select>
          </Show>
          <Show when={workspace()}>
            <span class="editor-toolbar__meta tabular-nums">
              {sourceDims().width}×{sourceDims().height} &middot;{" "}
              {formatLosslessZoom(
                sourceDims().width,
                sourceDims().height,
                exportDims().width,
                exportDims().height,
              )}{" "}
              &middot; {pipelineBadge()}
            </span>
          </Show>
        </div>

        <div class="editor-toolbar__right">
          <div class="editor-toolbar__history">
            <button
              type="button"
              class="bar-chip"
              disabled={!canUndo()}
              title={
                undoLabel() ? `Undo ${undoLabel()} (Ctrl+Z)` : "Undo (Ctrl+Z)"
              }
              onClick={performUndo}
            >
              <UndoIcon size={20} />
              <span>Undo</span>
            </button>
            <button
              type="button"
              class="bar-chip"
              disabled={!canRedo()}
              title={
                redoLabel() ? `Redo ${redoLabel()} (Ctrl+Y)` : "Redo (Ctrl+Y)"
              }
              onClick={performRedo}
            >
              <RedoIcon size={20} />
              <span>Redo</span>
            </button>
          </div>
          <button
            type="button"
            class="bar-chip"
            title="Save project now (Ctrl+S)"
            onClick={() => void flushSave()}
          >
            {saveStatusLabel()}
          </button>
          <button
            type="button"
            class="bar-chip"
            title="Show Acuta Capture Bar"
            onClick={openCaptureBar}
          >
            Recorder
          </button>
          <button
            type="button"
            class="bar-chip"
            title="Cycle theme (System / Dark / Light)"
            aria-label={`Theme: ${formatThemeLabel(themePref())}`}
            onClick={() => void cycleTheme()}
          >
            {formatThemeLabel(themePref())}
          </button>
          <button
            type="button"
            class="bar-chip"
            onClick={() => void openDebugViewer()}
          >
            Telemetry
          </button>
          <Show
            when={!showExportDialog() && isExportActive(exportStatus().phase)}
          >
            <button
              type="button"
              class="bar-chip bar-chip--bg-export tabular-nums"
              title="Background export running - click to view progress"
              onClick={() => setShowExportDialog(true)}
            >
              <ExportIcon size={20} active />
              <span>
                {exportStatus().phase === "cancelling"
                  ? "Cancelling…"
                  : `Exporting ${Math.round(exportStatus().progress_pct)}% · ${formatEtaMs(exportStatus().eta_ms)}`}
              </span>
            </button>
          </Show>
          <Show
            when={!showExportDialog() && exportStatus().phase === "completed"}
          >
            <button
              type="button"
              class="bar-chip"
              title={`Open ${exportStatus().file_name} in Explorer`}
              onClick={() =>
                void revealExportOutput(exportStatus().output_path)
              }
            >
              Open Folder
            </button>
          </Show>
          <button
            type="button"
            class="bar-chip bar-chip--export"
            aria-pressed={showExportDialog()}
            disabled={!project()}
            title="Open export dialog (Ctrl+E)"
            onClick={() => setShowExportDialog(true)}
          >
            <ExportIcon
              size={20}
              active={
                showExportDialog() || isExportActive(exportStatus().phase)
              }
            />
            <span>Export</span>
          </button>
        </div>
      </header>

      <Show when={exportToast()}>
        {(msg) => (
          <output class="notice-row glass-surface notice-row--info">
            <span>{msg()}</span>
            <button
              type="button"
              class="notice-row__action"
              onClick={() => setExportToast(null)}
            >
              Dismiss
            </button>
          </output>
        )}
      </Show>

      <Show when={errorMsg() || saveError()}>
        <div class="notice-row glass-surface notice-row--critical" role="alert">
          <span>{errorMsg() ?? saveError()}</span>
        </div>
      </Show>

      <Show when={proxyNotice()}>
        {(msg) => (
          <output class="notice-row glass-surface notice-row--info">
            <span>{msg()}</span>
          </output>
        )}
      </Show>

      <div class="editor-body">
        <div class="editor-main">
          <section class="editor-preview" aria-label="Video preview">
            <Show
              when={workspace() && project()}
              fallback={
                <p class="debug-viewer__empty">
                  {loading()
                    ? "Loading project workspace…"
                    : "No recordings found yet. Record a clip to open the editor."}
                </p>
              }
            >
              <div class="editor-preview__frame" style={fallbackFrameBgStyle()}>
                <div
                  class="editor-preview__content"
                  classList={{
                    "editor-preview__content--webgpu": useWebGpuCanvas(),
                  }}
                  style={
                    useWebGpuCanvas()
                      ? { "border-radius": "0px", "box-shadow": "none" }
                      : {
                          "border-radius": `${project()?.frame.corner_radius_px ?? 12}px`,
                          "box-shadow": `0 ${project()?.frame.shadow.offset_y ?? 12}px ${project()?.frame.shadow.blur ?? 32}px rgba(0, 0, 0, ${project()?.frame.shadow.opacity ?? 0.45})`,
                        }
                  }
                >
                  <Show
                    when={useWebGpuCanvas()}
                    fallback={
                      <Show
                        when={workspace()?.media_url}
                        fallback={
                          <div class="editor-preview__placeholder tabular-nums">
                            <span>
                              {sourceDims().width} × {sourceDims().height}{" "}
                              Source
                            </span>
                            <span class="editor-preview__placeholder-sub">
                              Non-destructive preview ·{" "}
                              {formatTimecodeUs(currentTimeUs())}
                            </span>
                          </div>
                        }
                      >
                        {(url) => (
                          <video
                            ref={videoRef}
                            class="editor-preview__video"
                            style={
                              fallbackVideoTransform()
                                ? {
                                    transform: fallbackVideoTransform(),
                                    "will-change": "transform",
                                  }
                                : undefined
                            }
                            src={url()}
                            preload="auto"
                            muted
                            playsinline
                            onTimeUpdate={(e) => {
                              const rawUs = Math.round(
                                e.currentTarget.currentTime * 1_000_000,
                              );
                              if (!e.currentTarget.paused) {
                                const res = resolvePlaybackSourceTime(
                                  project()?.edits ?? [],
                                  rawUs,
                                  durationUs(),
                                );
                                if (res.status === "end") {
                                  e.currentTarget.pause();
                                  e.currentTarget.currentTime =
                                    res.sourceUs / 1_000_000;
                                  setCurrentTimeUs(res.sourceUs);
                                  setIsPlaying(false);
                                  return;
                                }
                                if (res.status === "skip") {
                                  e.currentTarget.currentTime =
                                    res.sourceUs / 1_000_000;
                                  setCurrentTimeUs(res.sourceUs);
                                  return;
                                }
                              }
                              setCurrentTimeUs(rawUs);
                            }}
                            onPlay={() => setIsPlaying(true)}
                            onPause={() => setIsPlaying(false)}
                            onEnded={() => setIsPlaying(false)}
                          />
                        )}
                      </Show>
                    }
                  >
                    <canvas
                      ref={webgpuCanvasRef}
                      class="editor-preview__video"
                      aria-label="WebGPU compositor preview canvas"
                    />
                  </Show>
                  <Show when={webcamUrl()}>
                    {(url) => (
                      <video
                        ref={webcamVideoRef}
                        src={url()}
                        class="hidden-webcam-source"
                        muted
                        playsinline
                        preload="auto"
                      />
                    )}
                  </Show>
                  <Show when={selection().kind === "webcam" && project()}>
                    {(p) => {
                      const wc = () => ({
                        ...DEFAULT_WEBCAM_SETTINGS,
                        ...p().webcam,
                      });
                      return (
                        <div
                          ref={webcamDragRef}
                          class="preview-overlay-handles"
                          aria-label="Webcam position handle"
                        >
                          <button
                            type="button"
                            class="preview-webcam-handle"
                            aria-label="Drag webcam PiP position"
                            style={{
                              left: `${wc().pos_x * 100}%`,
                              top: `${wc().pos_y * 100}%`,
                            }}
                            onPointerDown={beginWebcamDrag}
                          >
                            PiP
                          </button>
                        </div>
                      );
                    }}
                  </Show>
                  <Show when={cropEditMode() && project()}>
                    {(p) => {
                      const crop = () =>
                        p().frame.crop ?? {
                          left: 0,
                          top: 0,
                          right: 0,
                          bottom: 0,
                        };
                      const rect = () =>
                        computeCroppedSourceRect(
                          sourceDims().width,
                          sourceDims().height,
                          crop(),
                        );
                      return (
                        <div
                          ref={cropOverlayRef}
                          class="crop-overlay"
                          aria-label="Interactive source crop overlay"
                        >
                          <div
                            class="crop-overlay__box"
                            style={{
                              left: `${crop().left * 100}%`,
                              top: `${crop().top * 100}%`,
                              right: `${crop().right * 100}%`,
                              bottom: `${crop().bottom * 100}%`,
                            }}
                          >
                            <span class="crop-overlay__badge tabular-nums">
                              {rect().width}&times;{rect().height} px
                            </span>
                            <button
                              type="button"
                              class="crop-overlay__handle crop-overlay__handle--left"
                              aria-label="Adjust crop left edge"
                              onPointerDown={(e) =>
                                beginCropEdgeDrag("left", e)
                              }
                            />
                            <button
                              type="button"
                              class="crop-overlay__handle crop-overlay__handle--right"
                              aria-label="Adjust crop right edge"
                              onPointerDown={(e) =>
                                beginCropEdgeDrag("right", e)
                              }
                            />
                            <button
                              type="button"
                              class="crop-overlay__handle crop-overlay__handle--top"
                              aria-label="Adjust crop top edge"
                              onPointerDown={(e) => beginCropEdgeDrag("top", e)}
                            />
                            <button
                              type="button"
                              class="crop-overlay__handle crop-overlay__handle--bottom"
                              aria-label="Adjust crop bottom edge"
                              onPointerDown={(e) =>
                                beginCropEdgeDrag("bottom", e)
                              }
                            />
                          </div>
                        </div>
                      );
                    }}
                  </Show>
                  <Show
                    when={
                      !cropEditMode() &&
                      project() &&
                      (selection().kind === "privacy_mask" ||
                        selection().kind === "annotation")
                    }
                  >
                    <div
                      ref={overlayHandleRef}
                      class="preview-overlay-handles"
                      aria-label="Interactive overlay editor"
                    >
                      <Show when={selection().kind === "privacy_mask"}>
                        {(() => {
                          const id = () =>
                            (
                              selection() as {
                                kind: "privacy_mask";
                                id: string;
                              }
                            ).id;
                          const mask = () =>
                            (project()?.privacy_masks ?? []).find(
                              (m) => m.id === id(),
                            );
                          return (
                            <Show when={mask()}>
                              {(m) => (
                                <div
                                  class="preview-mask-handle"
                                  style={{
                                    left: `${m().x * 100}%`,
                                    top: `${m().y * 100}%`,
                                    width: `${m().width * 100}%`,
                                    height: `${m().height * 100}%`,
                                  }}
                                  onPointerDown={(e) =>
                                    beginPrivacyMaskDrag(m().id, "move", e)
                                  }
                                >
                                  <button
                                    type="button"
                                    class="preview-mask-handle__corner"
                                    aria-label="Resize privacy mask"
                                    onPointerDown={(e) =>
                                      beginPrivacyMaskDrag(m().id, "resize", e)
                                    }
                                  />
                                </div>
                              )}
                            </Show>
                          );
                        })()}
                      </Show>
                      <Show when={selection().kind === "annotation"}>
                        {(() => {
                          const id = () =>
                            (selection() as { kind: "annotation"; id: string })
                              .id;
                          const annot = () =>
                            (project()?.annotations ?? []).find(
                              (a) => a.id === id(),
                            );
                          return (
                            <Show when={annot()}>
                              {(a) => (
                                <>
                                  <button
                                    type="button"
                                    class="preview-annot-point"
                                    aria-label="Move annotation start point"
                                    style={{
                                      left: `${a().x * 100}%`,
                                      top: `${a().y * 100}%`,
                                    }}
                                    onPointerDown={(e) =>
                                      beginAnnotationPointDrag(a().id, "p0", e)
                                    }
                                  />
                                  <button
                                    type="button"
                                    class="preview-annot-point"
                                    aria-label="Move annotation end point"
                                    style={{
                                      left: `${a().x2 * 100}%`,
                                      top: `${a().y2 * 100}%`,
                                    }}
                                    onPointerDown={(e) =>
                                      beginAnnotationPointDrag(a().id, "p1", e)
                                    }
                                  />
                                </>
                              )}
                            </Show>
                          );
                        })()}
                      </Show>
                    </div>
                  </Show>
                </div>
              </div>
            </Show>
          </section>

          <Timeline
            keyboardDisabled={showExportDialog() || showLibraryModal()}
            durationUs={durationUs()}
            frameRateHint={workspace()?.frame_rate_hint ?? 60}
            currentTimeUs={currentTimeUs()}
            isPlaying={isPlaying()}
            edits={project()?.edits ?? []}
            zoomSegments={project()?.zoom.segments ?? []}
            speedSegments={project()?.speed_segments ?? []}
            privacyMasks={project()?.privacy_masks ?? []}
            annotations={project()?.annotations ?? []}
            waveforms={waveforms()}
            clickTimestampsUs={workspace()?.click_timestamps_us ?? []}
            zoomMarkTimestampsUs={zoomMarkTimestampsUs()}
            shortcutCapTimestampsUs={(
              project()?.shortcut_hud?.events ?? []
            ).map((ev) => ev.t_us)}
            captionRanges={
              project()?.captions?.enabled
                ? (project()?.captions?.segments ?? []).map((seg) => ({
                    start_us: seg.start_us,
                    end_us: seg.end_us,
                  }))
                : []
            }
            losslessZoomLimit={losslessZoomLimit()}
            selection={selection()}
            onSelect={setSelection}
            onTogglePlay={togglePlay}
            onSeek={seekToUs}
            onCommitEdits={(label, edits, mergeKey) =>
              dispatchCommand(updateEditsCommand(label, edits, mergeKey))
            }
            onAddZoomAtPlayhead={addManualZoomAtPlayhead}
            onDuplicateZoomSegment={duplicateZoomSegment}
            onAddSpeedAtPlayhead={addSpeedSegmentAtPlayhead}
            onUpdateSpeedSegment={(id, patch, label) =>
              dispatchCommand(updateSpeedSegmentCommand(id, patch, label))
            }
            onSplitAtPlayhead={splitAtPlayhead}
            onDeleteSpeedSegment={(id) => {
              dispatchCommand(removeSpeedSegmentCommand(id));
              if (
                selection().kind === "speed_segment" &&
                (selection() as { kind: "speed_segment"; id: string }).id === id
              ) {
                setSelection({ kind: "clip" });
              }
            }}
            onAddPrivacyMaskAtPlayhead={addPrivacyMaskAtPlayhead}
            onUpdatePrivacyMask={(id, patch, label) =>
              dispatchCommand(updatePrivacyMaskCommand(id, patch, label))
            }
            onDeletePrivacyMask={(id) => {
              dispatchCommand(removePrivacyMaskCommand(id));
              if (
                selection().kind === "privacy_mask" &&
                (selection() as { kind: "privacy_mask"; id: string }).id === id
              ) {
                setSelection({ kind: "clip" });
              }
            }}
            onAddAnnotationAtPlayhead={addAnnotationAtPlayhead}
            onDuplicateAnnotation={duplicateAnnotation}
            onDeleteAnnotation={(id) => {
              dispatchCommand(removeAnnotationCommand(id));
              if (
                selection().kind === "annotation" &&
                (selection() as { kind: "annotation"; id: string }).id === id
              ) {
                setSelection({ kind: "clip" });
              }
            }}
            onUpdateZoomSegment={(id, patch, label, mergeKey) =>
              dispatchCommand(
                updateZoomSegmentCommand(id, patch, label, mergeKey),
              )
            }
            onDeleteZoomSegment={(id) => {
              dispatchCommand(removeZoomSegmentCommand(id));
              if (
                selection().kind === "zoom_segment" &&
                (selection() as { kind: "zoom_segment"; id: string }).id === id
              ) {
                setSelection({ kind: "clip" });
              }
            }}
          />
        </div>

        <ContextualInspector
          project={project()}
          selection={selection()}
          durationUs={durationUs()}
          sourceDims={sourceDims()}
          exportDims={exportDims()}
          losslessZoomLimit={losslessZoomLimit()}
          bakedTracks={bakedTracks()}
          onDispatch={dispatchCommand}
          onApplyAutoZoom={applyAutoZoomChange}
          onSelect={setSelection}
          cropEditMode={cropEditMode()}
          onToggleCropEditMode={() => setCropEditMode((v) => !v)}
          onUseDesktopWallpaper={() => void useDesktopWallpaper()}
          wallpaperNotice={wallpaperNotice()}
          onDetectSilences={detectAudioSilences}
          onCutSilences={applySilenceCuts}
          hasWebcamVideo={Boolean(webcamUrl())}
          onAttachWebcamFile={attachWebcamFile}
          onClearWebcamVideo={clearWebcamVideo}
          onSeek={seekToUs}
          currentTimeUs={currentTimeUs()}
          captionModels={captionModels()}
          captionBusyAction={captionBusyAction()}
          captionStatusNote={captionStatusNote()}
          onDownloadCaptionModel={downloadCaptionModel}
          onTranscribeCaptions={transcribeCaptions}
          onExportCaptions={exportCaptionsFile}
          onRefreshCaptionModels={refreshCaptionModels}
          onCutCaptionPhrase={cutCaptionPhrase}
        />
      </div>

      <Show when={project() && workspace()}>
        <ExportDialog
          open={showExportDialog()}
          project={project() as ProjectFile}
          recordingFolder={workspace()?.recording_folder ?? ""}
          sourceDims={sourceDims()}
          durationUs={durationUs()}
          frameRateHint={workspace()?.frame_rate_hint ?? 60}
          exportStatus={exportStatus()}
          onClose={() => setShowExportDialog(false)}
          onUpdateExportSettings={(patch, label) =>
            dispatchCommand(updateExportCommand(patch, label))
          }
          onStartExport={startExportJob}
          onCancelExport={cancelExportJob}
          onRevealOutput={revealExportOutput}
          onResetStatus={() => setExportStatus(createIdleExportStatus())}
        />
      </Show>

      <ProjectLibraryModal
        open={showLibraryModal()}
        items={libraryProjects()}
        recordings={recordings()}
        activeProjectPath={workspace()?.project_path ?? null}
        busy={libraryBusy()}
        notice={libraryNotice()}
        onClose={() => setShowLibraryModal(false)}
        onRefresh={refreshLibraryProjects}
        onOpenItem={openLibraryItem}
        onDuplicate={duplicateLibraryProject}
        onRename={renameLibraryProject}
        onDelete={deleteLibraryProject}
        onRelink={relinkLibraryProject}
        onImportFile={importExternalVideoFile}
        onImportPath={importExternalVideoPath}
      />
    </main>
  );
}
