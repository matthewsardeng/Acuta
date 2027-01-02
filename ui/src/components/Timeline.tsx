import {
  For,
  Show,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  onMount,
} from "solid-js";
import { buildTimelineContextMenuItems } from "../annotationModel";
import type { TimelineContextTarget } from "../annotationModel";
import { totalKeptDurationUs } from "../editorModel";
import type { EditorSelection } from "../editorModel";
import type {
  AnnotationItem,
  AudioWaveformPeaks,
  EditRange,
  PrivacyMask,
  SpeedSegment,
  ZoomSegment,
} from "../ipc";
import { TimelineContextMenu } from "./TimelineContextMenu";
import { formatTimecodeUs } from "../telemetryDebugModel";
import {
  DEFAULT_SNAP_THRESHOLD_PX,
  MAX_TIMELINE_ZOOM,
  MIN_TIMELINE_ZOOM,
  clampUs,
  collectSnapTargets,
  computeDeletedRanges,
  computeRulerTicks,
  cutRangeFromEdits,
  effectiveEdits,
  getClipTrimBounds,
  moveZoomSegment,
  resizeZoomSegmentEnd,
  resizeZoomSegmentStart,
  resolveTimelineKeyAction,
  restoreDeletedRange,
  isSourceTimeKept,
  shouldIgnoreTimelineGlobalKey,
  snapTimeUs,
  sourceToEditedTimeUs,
  trimEndEdit,
  trimStartEdit,
} from "../timelineModel";
import type { SnapTarget } from "../timelineModel";
import { exceedsLosslessZoom } from "../zoom";
import {
  CutIcon,
  MagnetIcon,
  PauseIcon,
  PlayIcon,
  SpeakerIcon,
  TrimIcon,
  ZoomInIcon,
  ZoomOutIcon,
} from "./icons/Icons";

export interface TimelineProps {
  durationUs: number;
  frameRateHint: number;
  currentTimeUs: number;
  isPlaying: boolean;
  edits: ReadonlyArray<EditRange>;
  zoomSegments: ReadonlyArray<ZoomSegment>;
  speedSegments?: ReadonlyArray<SpeedSegment>;
  privacyMasks?: ReadonlyArray<PrivacyMask>;
  annotations?: ReadonlyArray<AnnotationItem>;
  waveforms?: ReadonlyArray<AudioWaveformPeaks>;
  clickTimestampsUs: ReadonlyArray<number>;
  zoomMarkTimestampsUs?: ReadonlyArray<number>;
  shortcutCapTimestampsUs?: ReadonlyArray<number>;
  captionRanges?: ReadonlyArray<{ start_us: number; end_us: number }>;
  losslessZoomLimit: number;
  selection: EditorSelection;
  onSelect: (sel: EditorSelection) => void;
  onTogglePlay: () => void;
  onSeek: (sourceUs: number) => void;
  onCommitEdits: (
    label: string,
    edits: Array<EditRange>,
    mergeKey?: string,
  ) => void;
  onAddZoomAtPlayhead: () => void;
  onDuplicateZoomSegment?: (id: string) => void;
  onAddSpeedAtPlayhead?: () => void;
  onUpdateSpeedSegment?: (
    id: string,
    patch: Partial<SpeedSegment>,
    label: string,
  ) => void;
  onSplitAtPlayhead?: () => void;
  onDeleteSpeedSegment?: (id: string) => void;
  onAddPrivacyMaskAtPlayhead?: () => void;
  onUpdatePrivacyMask?: (
    id: string,
    patch: Partial<PrivacyMask>,
    label: string,
  ) => void;
  onDeletePrivacyMask?: (id: string) => void;
  onAddAnnotationAtPlayhead?: () => void;
  onDuplicateAnnotation?: (id: string) => void;
  onDeleteAnnotation?: (id: string) => void;
  onUpdateZoomSegment: (
    id: string,
    patch: Partial<ZoomSegment>,
    label: string,
    mergeKey?: string,
  ) => void;
  onDeleteZoomSegment: (id: string) => void;
  keyboardDisabled?: boolean;
}

const RULER_HEIGHT_PX = 24;
const TRACK_HEIGHT_PX = 64;
const CANVAS_HEIGHT_PX = RULER_HEIGHT_PX + TRACK_HEIGHT_PX;

type DragMode =
  | { kind: "scrub" }
  | { kind: "cut_range"; anchorUs: number }
  | { kind: "trim_in" }
  | { kind: "trim_out" }
  | {
      kind: "zoom_move";
      id: string;
      offsetUs: number;
      segment: ZoomSegment;
    }
  | { kind: "zoom_start"; id: string; segment: ZoomSegment }
  | { kind: "zoom_end"; id: string; segment: ZoomSegment };

export function Timeline(props: TimelineProps) {
  const [viewportWidth, setViewportWidth] = createSignal(720);
  const [timelineZoom, setTimelineZoom] = createSignal(1);
  const [snapEnabled, setSnapEnabled] = createSignal(true);
  const [cutMode, setCutMode] = createSignal(false);
  const [cutMarkInUs, setCutMarkInUs] = createSignal<number | null>(null);
  const [cutMarkOutUs, setCutMarkOutUs] = createSignal<number | null>(null);
  const [activeSnap, setActiveSnap] = createSignal<SnapTarget | null>(null);
  const [contextMenu, setContextMenu] = createSignal<{
    x: number;
    y: number;
    target: TimelineContextTarget;
  } | null>(null);

  const openContextMenuAt = (
    x: number,
    y: number,
    target: TimelineContextTarget,
  ) => {
    setContextMenu({ x, y, target });
  };

  const openContextMenuForElement = (
    el: HTMLElement,
    target: TimelineContextTarget,
  ) => {
    const r = el.getBoundingClientRect();
    openContextMenuAt(r.left + Math.min(24, r.width / 2), r.bottom + 4, target);
  };

  const handleContextMenuAction = (actionId: string) => {
    const menu = contextMenu();
    if (!menu) {
      return;
    }
    const t = menu.target;
    if (t.kind === "zoom_segment") {
      if (actionId === "select") {
        props.onSelect({ kind: "zoom_segment", id: t.id });
      } else if (actionId === "duplicate") {
        props.onDuplicateZoomSegment?.(t.id);
      } else if (actionId === "delete") {
        props.onDeleteZoomSegment(t.id);
      }
      return;
    }
    if (t.kind === "speed_segment") {
      if (actionId === "select") {
        props.onSelect({ kind: "speed_segment", id: t.id });
      } else if (actionId === "speed_1x") {
        props.onUpdateSpeedSegment?.(t.id, { rate: 1.0 }, "Speed 1.0x");
      } else if (actionId === "speed_2x") {
        props.onUpdateSpeedSegment?.(t.id, { rate: 2.0 }, "Speed 2.0x");
      } else if (actionId === "delete") {
        props.onDeleteSpeedSegment?.(t.id);
      }
      return;
    }
    if (t.kind === "privacy_mask") {
      if (actionId === "select") {
        props.onSelect({ kind: "privacy_mask", id: t.id });
      } else if (actionId === "mask_pixelate") {
        props.onUpdatePrivacyMask?.(
          t.id,
          { kind: "pixelate" },
          "Mask mode: Pixelate",
        );
      } else if (actionId === "mask_blur") {
        props.onUpdatePrivacyMask?.(t.id, { kind: "blur" }, "Mask mode: Blur");
      } else if (actionId === "mask_solid") {
        props.onUpdatePrivacyMask?.(
          t.id,
          { kind: "solid" },
          "Mask mode: Solid",
        );
      } else if (actionId === "delete") {
        props.onDeletePrivacyMask?.(t.id);
      }
      return;
    }
    if (t.kind === "annotation") {
      if (actionId === "select") {
        props.onSelect({ kind: "annotation", id: t.id });
      } else if (actionId === "duplicate") {
        props.onDuplicateAnnotation?.(t.id);
      } else if (actionId === "delete") {
        props.onDeleteAnnotation?.(t.id);
      }
      return;
    }
    if (actionId === "add_zoom") {
      props.onSeek(t.timeUs);
      props.onAddZoomAtPlayhead();
    } else if (actionId === "add_speed") {
      props.onSeek(t.timeUs);
      props.onAddSpeedAtPlayhead?.();
    } else if (actionId === "add_mask") {
      props.onSeek(t.timeUs);
      props.onAddPrivacyMaskAtPlayhead?.();
    } else if (actionId === "add_annotation") {
      props.onSeek(t.timeUs);
      props.onAddAnnotationAtPlayhead?.();
    } else if (actionId === "split") {
      props.onSeek(t.timeUs);
      props.onSplitAtPlayhead?.();
    }
  };

  let scrollRef: HTMLDivElement | undefined;
  let trackRef: HTMLDivElement | undefined;
  let canvasRef: HTMLCanvasElement | undefined;
  let playheadRef: HTMLDivElement | undefined;

  let activeDrag: DragMode | null = null;
  let pendingClientX: number | null = null;
  let dragRafId: number | null = null;

  const safeDurationUs = createMemo(() => Math.max(1, props.durationUs));
  const frameDurationUs = createMemo(() =>
    Math.max(1000, Math.round(1_000_000 / Math.max(1, props.frameRateHint))),
  );
  const trackWidthPx = createMemo(() =>
    Math.max(240, Math.round(viewportWidth() * timelineZoom())),
  );
  const pxPerUs = createMemo(() => trackWidthPx() / safeDurationUs());

  const effEdits = createMemo(
    () => effectiveEdits(props.edits, safeDurationUs()),
    undefined,
    {
      equals: (a, b) =>
        a.length === b.length &&
        a.every(
          (r, i) =>
            r.src_in_us === b[i].src_in_us && r.src_out_us === b[i].src_out_us,
        ),
    },
  );
  const trimBounds = createMemo(() =>
    getClipTrimBounds(effEdits(), safeDurationUs()),
  );
  const deletedRanges = createMemo(() =>
    computeDeletedRanges(effEdits(), safeDurationUs()),
  );
  const keptDurationUs = createMemo(() => totalKeptDurationUs(effEdits()));
  const editedTimeUs = createMemo(() =>
    sourceToEditedTimeUs(effEdits(), props.currentTimeUs, safeDurationUs()),
  );
  const hasCutsOrTrim = createMemo(() => deletedRanges().length > 0);
  const [settledAriaTimeUs, setSettledAriaTimeUs] = createSignal(
    props.currentTimeUs,
  );
  createEffect(() => {
    const t = props.currentTimeUs;
    if (!props.isPlaying) {
      setSettledAriaTimeUs(t);
    }
  });

  const selectedZoomId = createMemo(() =>
    props.selection.kind === "zoom_segment" ? props.selection.id : null,
  );

  const activeCutSelection = createMemo<{
    startUs: number;
    endUs: number;
  } | null>(() => {
    const a = cutMarkInUs();
    const b = cutMarkOutUs();
    if (a === null || b === null) {
      return null;
    }
    const startUs = Math.min(a, b);
    const endUs = Math.max(a, b);
    return endUs > startUs ? { startUs, endUs } : null;
  });

  const usToPx = (us: number) => clampUs(us, 0, safeDurationUs()) * pxPerUs();

  const clientXToRawUs = (clientX: number): number => {
    if (!trackRef) {
      return props.currentTimeUs;
    }
    const rect = trackRef.getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, clientX - rect.left));
    return clampUs(x / pxPerUs(), 0, safeDurationUs());
  };

  const snapWithOptions = (
    rawUs: number,
    opts?: { excludePlayhead?: boolean; excludeZoomId?: string },
  ) => {
    const targets = collectSnapTargets({
      durationUs: safeDurationUs(),
      edits: effEdits(),
      zoomSegments: props.zoomSegments,
      clickTimestampsUs: props.clickTimestampsUs,
      playheadUs: props.currentTimeUs,
      excludePlayhead: opts?.excludePlayhead,
      excludeZoomId: opts?.excludeZoomId,
    });
    return snapTimeUs(
      rawUs,
      targets,
      pxPerUs(),
      snapEnabled(),
      DEFAULT_SNAP_THRESHOLD_PX,
    );
  };

  const updatePlayheadVisual = (timeUs: number) => {
    if (!playheadRef) {
      return;
    }
    const x = Math.round(usToPx(timeUs) * 100) / 100;
    playheadRef.style.transform = `translate3d(${x}px, 0, 0)`;
  };

  const clearCutMarks = () => {
    setCutMarkInUs(null);
    setCutMarkOutUs(null);
    setCutMode(false);
  };

  const applyMarkedCut = () => {
    const sel = activeCutSelection();
    if (!sel) {
      return;
    }
    const next = cutRangeFromEdits(
      props.edits,
      sel.startUs,
      sel.endUs,
      safeDurationUs(),
    );
    if (next) {
      props.onCommitEdits("Cut range", next);
      setCutMarkInUs(null);
      setCutMarkOutUs(null);
      setCutMode(false);
    }
  };

  const applyTrimIn = (targetUs: number, mergeKey?: string) => {
    const next = trimStartEdit(props.edits, targetUs, safeDurationUs());
    props.onCommitEdits("Trim in", next, mergeKey);
  };

  const applyTrimOut = (targetUs: number, mergeKey?: string) => {
    const next = trimEndEdit(props.edits, targetUs, safeDurationUs());
    props.onCommitEdits("Trim out", next, mergeKey);
  };

  const adjustTimelineZoom = (factor: number) => {
    setTimelineZoom((prev) =>
      Math.max(
        MIN_TIMELINE_ZOOM,
        Math.min(MAX_TIMELINE_ZOOM, Math.round(prev * factor * 100) / 100),
      ),
    );
  };

  const processDragAtClientX = (clientX: number) => {
    const drag = activeDrag;
    if (!drag) {
      return;
    }
    const rawUs = clientXToRawUs(clientX);

    if (drag.kind === "scrub") {
      const snapped = snapWithOptions(rawUs, { excludePlayhead: true });
      setActiveSnap(snapped.snappedTo);
      updatePlayheadVisual(snapped.timeUs);
      props.onSeek(snapped.timeUs);
      return;
    }

    if (drag.kind === "cut_range") {
      const snapped = snapWithOptions(rawUs);
      setActiveSnap(snapped.snappedTo);
      setCutMarkInUs(drag.anchorUs);
      setCutMarkOutUs(snapped.timeUs);
      return;
    }

    if (drag.kind === "trim_in") {
      const snapped = snapWithOptions(rawUs);
      setActiveSnap(snapped.snappedTo);
      applyTrimIn(snapped.timeUs, "clip.trim_in");
      return;
    }

    if (drag.kind === "trim_out") {
      const snapped = snapWithOptions(rawUs);
      setActiveSnap(snapped.snappedTo);
      applyTrimOut(snapped.timeUs, "clip.trim_out");
      return;
    }

    if (drag.kind === "zoom_move") {
      const dur = safeDurationUs();
      const segLen = drag.segment.end_us - drag.segment.start_us;
      const proposedStart = rawUs - drag.offsetUs;
      const snapStart = snapWithOptions(proposedStart, {
        excludeZoomId: drag.id,
      });
      const snapEnd = snapWithOptions(proposedStart + segLen, {
        excludeZoomId: drag.id,
      });

      let chosenStart = proposedStart;
      let snappedTarget: SnapTarget | null = null;
      if (snapStart.snappedTo && snapEnd.snappedTo) {
        const dStart = Math.abs(snapStart.timeUs - proposedStart);
        const dEnd = Math.abs(snapEnd.timeUs - (proposedStart + segLen));
        if (dStart <= dEnd) {
          chosenStart = snapStart.timeUs;
          snappedTarget = snapStart.snappedTo;
        } else {
          chosenStart = snapEnd.timeUs - segLen;
          snappedTarget = snapEnd.snappedTo;
        }
      } else if (snapStart.snappedTo) {
        chosenStart = snapStart.timeUs;
        snappedTarget = snapStart.snappedTo;
      } else if (snapEnd.snappedTo) {
        chosenStart = snapEnd.timeUs - segLen;
        snappedTarget = snapEnd.snappedTo;
      }

      setActiveSnap(snappedTarget);
      const moved = moveZoomSegment(drag.segment, chosenStart, dur);
      props.onUpdateZoomSegment(
        drag.id,
        moved,
        "Move zoom segment",
        `zoom.${drag.id}.move`,
      );
      return;
    }

    if (drag.kind === "zoom_start") {
      const snapped = snapWithOptions(rawUs, { excludeZoomId: drag.id });
      setActiveSnap(snapped.snappedTo);
      const resized = resizeZoomSegmentStart(drag.segment, snapped.timeUs);
      props.onUpdateZoomSegment(
        drag.id,
        resized,
        "Resize zoom start",
        `zoom.${drag.id}.start`,
      );
      return;
    }

    if (drag.kind === "zoom_end") {
      const snapped = snapWithOptions(rawUs, { excludeZoomId: drag.id });
      setActiveSnap(snapped.snappedTo);
      const resized = resizeZoomSegmentEnd(
        drag.segment,
        snapped.timeUs,
        safeDurationUs(),
      );
      props.onUpdateZoomSegment(
        drag.id,
        resized,
        "Resize zoom end",
        `zoom.${drag.id}.end`,
      );
    }
  };

  const scheduleDragProcess = (clientX: number) => {
    pendingClientX = clientX;
    if (dragRafId !== null) {
      return;
    }
    dragRafId = requestAnimationFrame(() => {
      dragRafId = null;
      if (pendingClientX !== null) {
        const x = pendingClientX;
        pendingClientX = null;
        processDragAtClientX(x);
      }
    });
  };

  const beginDrag = (e: PointerEvent, mode: DragMode) => {
    if (e.button !== 0) {
      return;
    }
    if (
      document.activeElement instanceof HTMLElement &&
      ["INPUT", "SELECT", "TEXTAREA"].includes(document.activeElement.tagName)
    ) {
      document.activeElement.blur();
    }
    e.preventDefault();
    e.stopPropagation();
    activeDrag = mode;
    const target = e.currentTarget as HTMLElement | null;
    target?.setPointerCapture?.(e.pointerId);
    processDragAtClientX(e.clientX);
  };

  const onDragPointerMove = (e: PointerEvent) => {
    if (!activeDrag) {
      return;
    }
    scheduleDragProcess(e.clientX);
  };

  const endDrag = (e: PointerEvent) => {
    if (!activeDrag) {
      return;
    }
    if (dragRafId !== null) {
      cancelAnimationFrame(dragRafId);
      dragRafId = null;
    }
    if (pendingClientX !== null) {
      const x = pendingClientX;
      pendingClientX = null;
      processDragAtClientX(x);
    }
    const finished = activeDrag;
    activeDrag = null;
    setActiveSnap(null);
    const target = e.currentTarget as HTMLElement | null;
    if (target?.hasPointerCapture?.(e.pointerId)) {
      target.releasePointerCapture(e.pointerId);
    }
    if (finished.kind === "cut_range" && activeCutSelection()) {
      applyMarkedCut();
    }
  };

  const executeKeyboardEvent = (e: KeyboardEvent): boolean => {
    const action = resolveTimelineKeyAction(
      {
        key: e.key,
        code: e.code,
        shiftKey: e.shiftKey,
        altKey: e.altKey,
        ctrlKey: e.ctrlKey,
        metaKey: e.metaKey,
      },
      {
        durationUs: safeDurationUs(),
        frameDurationUs: frameDurationUs(),
        currentTimeUs: props.currentTimeUs,
        edits: effEdits(),
        zoomSegments: props.zoomSegments,
        clickTimestampsUs: props.clickTimestampsUs,
        selectedZoomId: selectedZoomId(),
        cutMarkInUs: cutMarkInUs(),
        cutMarkOutUs: cutMarkOutUs(),
      },
    );
    if (!action) {
      return false;
    }

    e.preventDefault();
    switch (action.type) {
      case "toggle_play":
        props.onTogglePlay();
        break;
      case "seek":
        props.onSeek(action.timeUs);
        break;
      case "trim_in_to_playhead":
        applyTrimIn(props.currentTimeUs);
        break;
      case "trim_out_to_playhead":
        applyTrimOut(props.currentTimeUs);
        break;
      case "mark_cut_in":
        setCutMarkInUs(props.currentTimeUs);
        if (cutMarkOutUs() === null) {
          setCutMode(true);
        }
        break;
      case "mark_cut_out":
        setCutMarkOutUs(props.currentTimeUs);
        if (cutMarkInUs() === null) {
          setCutMarkInUs(trimBounds().trimInUs);
        }
        break;
      case "apply_cut":
        applyMarkedCut();
        break;
      case "toggle_cut_mode":
        setCutMode((v) => !v);
        break;
      case "clear_marks_or_selection":
        if (cutMarkInUs() !== null || cutMarkOutUs() !== null || cutMode()) {
          clearCutMarks();
        } else if (props.selection.kind === "zoom_segment") {
          props.onSelect({ kind: "clip" });
        }
        break;
      case "add_zoom":
        props.onAddZoomAtPlayhead();
        break;
      case "delete_selected_zoom":
        props.onDeleteZoomSegment(action.id);
        break;
      case "nudge_zoom": {
        const seg = props.zoomSegments.find((s) => s.id === action.id);
        if (seg) {
          const moved = moveZoomSegment(
            seg,
            seg.start_us + action.deltaUs,
            safeDurationUs(),
          );
          props.onUpdateZoomSegment(
            seg.id,
            moved,
            "Nudge zoom segment",
            `zoom.${seg.id}.nudge`,
          );
        }
        break;
      }
      case "trim_zoom_start_to_playhead": {
        const seg = props.zoomSegments.find((s) => s.id === action.id);
        if (seg) {
          const resized = resizeZoomSegmentStart(seg, props.currentTimeUs);
          props.onUpdateZoomSegment(seg.id, resized, "Resize zoom start");
        }
        break;
      }
      case "trim_zoom_end_to_playhead": {
        const seg = props.zoomSegments.find((s) => s.id === action.id);
        if (seg) {
          const resized = resizeZoomSegmentEnd(
            seg,
            props.currentTimeUs,
            safeDurationUs(),
          );
          props.onUpdateZoomSegment(seg.id, resized, "Resize zoom end");
        }
        break;
      }
      case "select_zoom":
        props.onSelect({ kind: "zoom_segment", id: action.id });
        props.onSeek(action.seekUs);
        break;
      case "toggle_snap":
        setSnapEnabled((v) => !v);
        break;
      case "timeline_zoom_in":
        adjustTimelineZoom(1.5);
        break;
      case "timeline_zoom_out":
        adjustTimelineZoom(1 / 1.5);
        break;
      case "timeline_zoom_reset":
        setTimelineZoom(1);
        break;
    }
    return true;
  };

  createEffect(() => {
    void trackWidthPx();
    void safeDurationUs();
    updatePlayheadVisual(props.currentTimeUs);
  });

  createEffect(() => {
    const canvas = canvasRef;
    if (!canvas) {
      return;
    }
    const width = trackWidthPx();
    const height = CANVAS_HEIGHT_PX;
    const dpr = Math.max(1, window.devicePixelRatio || 1);

    const targetW = Math.round(width * dpr);
    const targetH = Math.round(height * dpr);
    if (canvas.width !== targetW || canvas.height !== targetH) {
      canvas.width = targetW;
      canvas.height = targetH;
    }

    const ctx = canvas.getContext("2d");
    if (!ctx) {
      return;
    }

    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, width, height);

    const dur = safeDurationUs();
    const scale = width / dur;
    const kept = effEdits();
    const deleted = deletedRanges();
    const clicks = props.clickTimestampsUs;
    const cutSel = activeCutSelection();
    const snap = activeSnap();

    ctx.fillStyle = "rgba(12, 12, 14, 0.55)";
    ctx.fillRect(0, 0, width, RULER_HEIGHT_PX);
    ctx.fillStyle = "rgba(255, 255, 255, 0.08)";
    ctx.fillRect(0, RULER_HEIGHT_PX - 1, width, 1);

    const ruler = computeRulerTicks(dur, width);
    ctx.font =
      '500 10px "Cascadia Mono", ui-monospace, SFMono-Regular, Consolas, monospace';
    ctx.textBaseline = "top";
    for (const tick of ruler.ticks) {
      const x = Math.round(tick.timeUs * scale) + 0.5;
      ctx.strokeStyle = tick.major
        ? "rgba(255, 255, 255, 0.22)"
        : "rgba(255, 255, 255, 0.09)";
      ctx.beginPath();
      ctx.moveTo(x, tick.major ? 12 : 17);
      ctx.lineTo(x, RULER_HEIGHT_PX - 1);
      ctx.stroke();

      if (tick.major && x < width - 28) {
        ctx.fillStyle = "#b4b4bc";
        ctx.fillText(tick.label, x + 4, 3);
      }
    }

    ctx.fillStyle = "rgba(244, 244, 246, 0.7)";
    for (const clickUs of clicks) {
      const x = Math.round(clickUs * scale);
      ctx.fillRect(x - 1, RULER_HEIGHT_PX - 5, 2, 4);
    }

    const shortcutTicks = props.shortcutCapTimestampsUs ?? [];
    if (shortcutTicks.length > 0) {
      ctx.fillStyle = "rgba(255, 255, 255, 0.92)";
      for (const scUs of shortcutTicks) {
        const x = Math.round(scUs * scale);
        ctx.fillRect(x - 1, 2, 2, 5);
      }
    }

    const capRanges = props.captionRanges ?? [];
    if (capRanges.length > 0) {
      ctx.fillStyle = "rgba(255, 255, 255, 0.42)";
      for (const range of capRanges) {
        const x1 = Math.round(range.start_us * scale);
        const x2 = Math.max(x1 + 2, Math.round(range.end_us * scale));
        ctx.fillRect(x1, RULER_HEIGHT_PX - 2, x2 - x1, 2);
      }
    }

    ctx.fillStyle = "#141416";
    ctx.fillRect(0, RULER_HEIGHT_PX, width, TRACK_HEIGHT_PX);

    for (const r of kept) {
      const x1 = r.src_in_us * scale;
      const x2 = r.src_out_us * scale;
      const w = Math.max(1, x2 - x1);
      ctx.fillStyle = "rgba(255, 255, 255, 0.065)";
      ctx.fillRect(x1, RULER_HEIGHT_PX + 2, w, TRACK_HEIGHT_PX - 4);
      ctx.strokeStyle = "rgba(255, 255, 255, 0.14)";
      ctx.strokeRect(
        Math.round(x1) + 0.5,
        RULER_HEIGHT_PX + 2.5,
        Math.max(1, Math.round(w) - 1),
        TRACK_HEIGHT_PX - 5,
      );
    }

    const wfList = props.waveforms ?? [];
    if (wfList.length > 0) {
      const midY = RULER_HEIGHT_PX + TRACK_HEIGHT_PX / 2;
      const maxBarHalfH = (TRACK_HEIGHT_PX - 14) / 2;
      const wf = wfList.find((w) => w.kind === "mic") ?? wfList[0];
      const bucketCount = wf.peaks.length;
      if (bucketCount > 0 && wf.duration_us > 0) {
        const barStepPx = (wf.duration_us * scale) / bucketCount;
        const barW = Math.max(1, Math.min(3, barStepPx * 0.72));
        for (let i = 0; i < bucketCount; i += 1) {
          const peak = wf.peaks[i];
          if (peak <= 0.005) {
            continue;
          }
          const tUs = wf.start_us + (i / bucketCount) * wf.duration_us;
          const x = tUs * scale;
          if (x < -barW || x > width + barW) {
            continue;
          }
          const halfH = Math.max(1, peak * maxBarHalfH);
          const keptBar = isSourceTimeKept(kept, tUs, dur);
          ctx.fillStyle = keptBar
            ? "rgba(244, 244, 246, 0.34)"
            : "rgba(244, 244, 246, 0.1)";
          ctx.fillRect(x, midY - halfH, barW, halfH * 2);
        }
      }
    }

    for (const gap of deleted) {
      const x1 = gap.start_us * scale;
      const x2 = gap.end_us * scale;
      const w = Math.max(1, x2 - x1);
      ctx.save();
      ctx.beginPath();
      ctx.rect(x1, RULER_HEIGHT_PX + 2, w, TRACK_HEIGHT_PX - 4);
      ctx.clip();

      ctx.fillStyle = "rgba(12, 12, 14, 0.82)";
      ctx.fillRect(x1, RULER_HEIGHT_PX + 2, w, TRACK_HEIGHT_PX - 4);

      ctx.strokeStyle = "rgba(255, 255, 255, 0.08)";
      ctx.lineWidth = 1;
      for (let hx = x1 - TRACK_HEIGHT_PX; hx < x2 + TRACK_HEIGHT_PX; hx += 8) {
        ctx.beginPath();
        ctx.moveTo(hx, RULER_HEIGHT_PX + TRACK_HEIGHT_PX);
        ctx.lineTo(hx + TRACK_HEIGHT_PX, RULER_HEIGHT_PX);
        ctx.stroke();
      }
      ctx.restore();
    }

    if (cutSel) {
      const x1 = cutSel.startUs * scale;
      const x2 = cutSel.endUs * scale;
      ctx.fillStyle = "rgba(217, 38, 38, 0.22)";
      ctx.fillRect(x1, RULER_HEIGHT_PX, Math.max(2, x2 - x1), TRACK_HEIGHT_PX);
      ctx.strokeStyle = "rgba(242, 97, 97, 0.72)";
      ctx.strokeRect(
        Math.round(x1) + 0.5,
        RULER_HEIGHT_PX + 0.5,
        Math.max(2, Math.round(x2 - x1) - 1),
        TRACK_HEIGHT_PX - 1,
      );
    } else if (cutMarkInUs() !== null) {
      const x = Math.round((cutMarkInUs() as number) * scale) + 0.5;
      ctx.strokeStyle = "#f26161";
      ctx.beginPath();
      ctx.moveTo(x, RULER_HEIGHT_PX);
      ctx.lineTo(x, height);
      ctx.stroke();
    }

    if (snap) {
      const sx = Math.round(snap.timeUs * scale) + 0.5;
      ctx.strokeStyle = "#f4f4f6";
      ctx.lineWidth = 1;
      ctx.setLineDash([3, 3]);
      ctx.beginPath();
      ctx.moveTo(sx, 0);
      ctx.lineTo(sx, height);
      ctx.stroke();
      ctx.setLineDash([]);
    }

    ctx.restore();
  });

  onMount(() => {
    const updateWidth = () => {
      if (scrollRef) {
        setViewportWidth(Math.max(240, scrollRef.clientWidth - 16));
      }
    };
    updateWidth();
    const ro =
      typeof ResizeObserver !== "undefined"
        ? new ResizeObserver(updateWidth)
        : null;
    if (scrollRef && ro) {
      ro.observe(scrollRef);
    }

    const onGlobalKeyDown = (e: KeyboardEvent) => {
      const target = e.target instanceof HTMLElement ? e.target : null;
      if (
        shouldIgnoreTimelineGlobalKey({
          keyboardDisabled: props.keyboardDisabled,
          key: e.key,
          code: e.code,
          targetTag: target?.tagName,
          targetRole: target?.getAttribute("role"),
          isContentEditable: target?.isContentEditable,
          timelineControl: target?.dataset?.timelineControl,
        })
      ) {
        return;
      }
      executeKeyboardEvent(e);
    };

    window.addEventListener("keydown", onGlobalKeyDown);
    onCleanup(() => {
      if (dragRafId !== null) {
        cancelAnimationFrame(dragRafId);
        dragRafId = null;
      }
      ro?.disconnect();
      window.removeEventListener("keydown", onGlobalKeyDown);
    });
  });

  return (
    <section
      class="editor-timeline glass-surface"
      aria-label="Single-row timeline"
    >
      <div class="editor-timeline__top">
        <div class="editor-timeline__transport">
          <button
            type="button"
            class="bar-chip timeline-chip"
            onClick={() => props.onTogglePlay()}
            aria-label={props.isPlaying ? "Pause (Space)" : "Play (Space)"}
            title="Play / Pause (Space or K)"
          >
            <Show
              when={props.isPlaying}
              fallback={<PlayIcon size={20} active={false} />}
            >
              <PauseIcon size={20} active />
            </Show>
            <span>{props.isPlaying ? "Pause" : "Play"}</span>
          </button>

          <span
            class="debug-viewer__time tabular-nums"
            title={
              hasCutsOrTrim()
                ? `Edited time / Kept duration (Source: ${formatTimecodeUs(props.currentTimeUs)})`
                : "Playhead / Duration"
            }
          >
            {formatTimecodeUs(editedTimeUs())} /{" "}
            {formatTimecodeUs(keptDurationUs())}
          </span>

          <Show when={hasCutsOrTrim()}>
            <span class="timeline-meta-chip tabular-nums">
              Src {formatTimecodeUs(props.currentTimeUs)}
            </span>
          </Show>

          <span class="timeline-divider" aria-hidden="true" />

          <button
            type="button"
            class="bar-chip timeline-chip"
            aria-pressed={cutMode()}
            title="Cut range mode: drag on track or press I / O then X"
            onClick={() => setCutMode((v) => !v)}
          >
            <CutIcon size={20} active={cutMode()} />
            <span>Cut</span>
          </button>

          <Show when={cutMode() || cutMarkInUs() !== null}>
            <button
              type="button"
              class="bar-chip timeline-chip"
              title="Mark cut start at playhead (I)"
              onClick={() => setCutMarkInUs(props.currentTimeUs)}
            >
              In
            </button>
            <button
              type="button"
              class="bar-chip timeline-chip"
              title="Mark cut end at playhead (O)"
              onClick={() => {
                if (cutMarkInUs() === null) {
                  setCutMarkInUs(trimBounds().trimInUs);
                }
                setCutMarkOutUs(props.currentTimeUs);
              }}
            >
              Out
            </button>
          </Show>

          <Show when={activeCutSelection()}>
            <button
              type="button"
              class="bar-chip timeline-chip bar-chip--warn"
              title="Delete marked range (X or Delete)"
              onClick={applyMarkedCut}
            >
              Delete Cut
            </button>
            <button
              type="button"
              class="bar-chip timeline-chip"
              title="Clear cut marks (Esc)"
              onClick={clearCutMarks}
            >
              Cancel
            </button>
          </Show>

          <button
            type="button"
            class="bar-chip timeline-chip"
            aria-pressed={snapEnabled()}
            title="Toggle magnetic snapping to clicks, edges & playhead (S)"
            onClick={() => setSnapEnabled((v) => !v)}
          >
            <MagnetIcon size={20} active={snapEnabled()} />
            <span>Snap</span>
          </button>

          <Show when={activeSnap()}>
            {(snap) => (
              <span class="timeline-snap-badge tabular-nums">
                {snap().label}
              </span>
            )}
          </Show>

          <div class="timeline-zoom-controls" aria-label="Timeline zoom">
            <button
              type="button"
              class="bar-chip timeline-chip bar-chip--icon"
              aria-label="Zoom out timeline"
              title="Zoom out timeline (-)"
              disabled={timelineZoom() <= MIN_TIMELINE_ZOOM}
              onClick={() => adjustTimelineZoom(1 / 1.5)}
            >
              <ZoomOutIcon size={20} />
            </button>
            <button
              type="button"
              class="bar-chip timeline-chip tabular-nums"
              title="Reset timeline zoom (0)"
              onClick={() => setTimelineZoom(1)}
            >
              {timelineZoom().toFixed(timelineZoom() % 1 === 0 ? 0 : 1)}x
            </button>
            <button
              type="button"
              class="bar-chip timeline-chip bar-chip--icon"
              aria-label="Zoom in timeline"
              title="Zoom in timeline (+)"
              disabled={timelineZoom() >= MAX_TIMELINE_ZOOM}
              onClick={() => adjustTimelineZoom(1.5)}
            >
              <ZoomInIcon size={20} />
            </button>
          </div>
        </div>

        <div class="editor-timeline__transport">
          <fieldset
            class="editor-timeline__selectors"
            aria-label="Inspector target"
          >
            <button
              type="button"
              class="bar-chip timeline-chip"
              aria-pressed={props.selection.kind === "clip"}
              onClick={() => props.onSelect({ kind: "clip" })}
            >
              <TrimIcon size={20} active={props.selection.kind === "clip"} />
              <span>Clip</span>
            </button>
            <button
              type="button"
              class="bar-chip timeline-chip"
              aria-pressed={props.selection.kind === "cursor"}
              onClick={() => props.onSelect({ kind: "cursor" })}
            >
              Cursor
            </button>
            <button
              type="button"
              class="bar-chip timeline-chip"
              aria-pressed={props.selection.kind === "frame"}
              onClick={() => props.onSelect({ kind: "frame" })}
            >
              Frame
            </button>
            <button
              type="button"
              class="bar-chip timeline-chip"
              aria-pressed={props.selection.kind === "audio"}
              onClick={() => props.onSelect({ kind: "audio" })}
            >
              <SpeakerIcon
                size={20}
                active={props.selection.kind === "audio"}
              />
              <span>Audio</span>
            </button>
            <button
              type="button"
              class="bar-chip timeline-chip"
              aria-pressed={props.selection.kind === "webcam"}
              onClick={() => props.onSelect({ kind: "webcam" })}
            >
              Webcam
            </button>
            <button
              type="button"
              class="bar-chip timeline-chip"
              aria-pressed={props.selection.kind === "shortcuts"}
              onClick={() => props.onSelect({ kind: "shortcuts" })}
            >
              Keys
            </button>
            <button
              type="button"
              class="bar-chip timeline-chip"
              aria-pressed={props.selection.kind === "captions"}
              onClick={() => props.onSelect({ kind: "captions" })}
            >
              Captions
            </button>
          </fieldset>
          <button
            type="button"
            class="bar-chip timeline-chip"
            title="Add manual zoom segment at playhead (Z)"
            onClick={() => props.onAddZoomAtPlayhead()}
          >
            <ZoomInIcon size={20} />
            <span>Zoom</span>
          </button>
          <Show when={props.onSplitAtPlayhead}>
            <button
              type="button"
              class="bar-chip timeline-chip"
              title="Split clip at playhead"
              onClick={() => props.onSplitAtPlayhead?.()}
            >
              Split
            </button>
          </Show>
          <Show when={props.onAddSpeedAtPlayhead}>
            <button
              type="button"
              class="bar-chip timeline-chip"
              title="Add speed ramp segment at playhead"
              onClick={() => props.onAddSpeedAtPlayhead?.()}
            >
              + Speed
            </button>
          </Show>
          <Show when={props.onAddPrivacyMaskAtPlayhead}>
            <button
              type="button"
              class="bar-chip timeline-chip"
              title="Add privacy redaction mask at playhead"
              onClick={() => props.onAddPrivacyMaskAtPlayhead?.()}
            >
              + Mask
            </button>
          </Show>
          <Show when={props.onAddAnnotationAtPlayhead}>
            <button
              type="button"
              class="bar-chip timeline-chip"
              title="Add vector annotation or callout at playhead"
              onClick={() => props.onAddAnnotationAtPlayhead?.()}
            >
              + Annotate
            </button>
          </Show>
        </div>
      </div>

      <div
        ref={scrollRef}
        class="timeline-viewport"
        onWheel={(e) => {
          if (e.ctrlKey || e.metaKey || e.altKey) {
            e.preventDefault();
            adjustTimelineZoom(e.deltaY < 0 ? 1.25 : 0.8);
          }
        }}
      >
        <div
          ref={trackRef}
          class="timeline-surface"
          classList={{ "timeline-surface--cut": cutMode() }}
          style={{
            width: `${trackWidthPx()}px`,
            height: `${CANVAS_HEIGHT_PX}px`,
          }}
          aria-label="Timeline track"
          onContextMenu={(e) => {
            e.preventDefault();
            openContextMenuAt(e.clientX, e.clientY, {
              kind: "track",
              timeUs: clientXToRawUs(e.clientX),
            });
          }}
          onPointerDown={(e) => {
            const rect = trackRef?.getBoundingClientRect();
            const localY = rect ? e.clientY - rect.top : 0;
            const inClipBand = localY >= RULER_HEIGHT_PX;
            if ((cutMode() || e.shiftKey) && inClipBand) {
              const anchor = snapWithOptions(clientXToRawUs(e.clientX)).timeUs;
              beginDrag(e, { kind: "cut_range", anchorUs: anchor });
              return;
            }
            beginDrag(e, { kind: "scrub" });
          }}
          onPointerMove={onDragPointerMove}
          onPointerUp={endDrag}
          onPointerCancel={endDrag}
        >
          <canvas
            ref={canvasRef}
            class="timeline-canvas"
            style={{
              width: `${trackWidthPx()}px`,
              height: `${CANVAS_HEIGHT_PX}px`,
            }}
          />

          <For each={deletedRanges().filter((g) => g.kind === "cut")}>
            {(gap) => {
              const leftPx = () => usToPx(gap.start_us);
              const widthPx = () => Math.max(20, usToPx(gap.end_us) - leftPx());
              return (
                <button
                  type="button"
                  class="timeline-cut-restore"
                  style={{
                    left: `${leftPx()}px`,
                    width: `${widthPx()}px`,
                  }}
                  title={`Restore cut ${formatTimecodeUs(gap.start_us)}–${formatTimecodeUs(gap.end_us)}`}
                  aria-label={`Restore cut range ${formatTimecodeUs(gap.start_us)} to ${formatTimecodeUs(gap.end_us)}`}
                  onPointerDown={(e) => e.stopPropagation()}
                  onClick={(e) => {
                    e.stopPropagation();
                    const restored = restoreDeletedRange(
                      props.edits,
                      gap.start_us,
                      gap.end_us,
                      safeDurationUs(),
                    );
                    props.onCommitEdits("Restore cut", restored);
                  }}
                >
                  <Show when={widthPx() >= 48} fallback="+">
                    Restore
                  </Show>
                </button>
              );
            }}
          </For>

          <div class="timeline-zoom-lane" aria-label="Zoom segments">
            <For each={props.zoomMarkTimestampsUs ?? []}>
              {(markUs) => (
                <button
                  type="button"
                  class="timeline-zoom-mark-tick"
                  style={{ left: `${usToPx(markUs)}px` }}
                  aria-label={`Jump to zoom mark at ${formatTimecodeUs(markUs)}`}
                  title={`Zoom mark · ${formatTimecodeUs(markUs)}`}
                  onPointerDown={(e) => e.stopPropagation()}
                  onClick={(e) => {
                    e.stopPropagation();
                    props.onSeek(markUs);
                  }}
                />
              )}
            </For>
            <For each={props.zoomSegments}>
              {(seg) => {
                const leftPx = () => usToPx(seg.start_us);
                const widthPx = () =>
                  Math.max(18, usToPx(seg.end_us) - leftPx());
                const isSelected = () => selectedZoomId() === seg.id;
                const exceedsZMax = () =>
                  exceedsLosslessZoom(seg.scale, props.losslessZoomLimit);

                return (
                  <div
                    class="timeline-zoom-seg"
                    classList={{
                      "timeline-zoom-seg--selected": isSelected(),
                      "timeline-zoom-seg--auto": seg.origin === "auto",
                      "timeline-zoom-seg--upscale": exceedsZMax(),
                    }}
                    style={{
                      left: `${leftPx()}px`,
                      width: `${widthPx()}px`,
                    }}
                  >
                    <button
                      type="button"
                      class="timeline-zoom-seg__handle timeline-zoom-seg__handle--left"
                      data-timeline-control="handle"
                      aria-label={`Resize zoom ${seg.scale.toFixed(2)}x start`}
                      title="Drag or use Arrow keys to adjust zoom start"
                      onPointerDown={(e) => {
                        props.onSelect({ kind: "zoom_segment", id: seg.id });
                        beginDrag(e, {
                          kind: "zoom_start",
                          id: seg.id,
                          segment: seg,
                        });
                      }}
                      onPointerMove={onDragPointerMove}
                      onPointerUp={endDrag}
                      onPointerCancel={endDrag}
                      onKeyDown={(e) => {
                        if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") {
                          return;
                        }
                        e.preventDefault();
                        e.stopPropagation();
                        const delta =
                          (e.key === "ArrowLeft" ? -1 : 1) *
                          (e.shiftKey ? 500_000 : 100_000);
                        const resized = resizeZoomSegmentStart(
                          seg,
                          seg.start_us + delta,
                        );
                        props.onUpdateZoomSegment(
                          seg.id,
                          resized,
                          "Resize zoom start",
                          `zoom.${seg.id}.start`,
                        );
                      }}
                    />

                    <button
                      type="button"
                      class="timeline-zoom-seg__body tabular-nums"
                      data-timeline-control="zoom-segment"
                      aria-pressed={isSelected()}
                      aria-label={`Zoom ${seg.scale.toFixed(2)}x (${seg.origin}), ${formatTimecodeUs(seg.start_us)} to ${formatTimecodeUs(seg.end_us)}${exceedsZMax() ? ", exceeds sharp limit" : ""}`}
                      title={
                        exceedsZMax()
                          ? `${seg.scale.toFixed(2)}x (${seg.origin}) · Exceeds Sharp up to ${props.losslessZoomLimit.toFixed(2)}x`
                          : `${seg.scale.toFixed(2)}x (${seg.origin}) · ${formatTimecodeUs(seg.start_us)}–${formatTimecodeUs(seg.end_us)}`
                      }
                      onPointerDown={(e) => {
                        props.onSelect({ kind: "zoom_segment", id: seg.id });
                        const clickUs = clientXToRawUs(e.clientX);
                        beginDrag(e, {
                          kind: "zoom_move",
                          id: seg.id,
                          offsetUs: clickUs - seg.start_us,
                          segment: seg,
                        });
                      }}
                      onPointerMove={onDragPointerMove}
                      onPointerUp={endDrag}
                      onPointerCancel={endDrag}
                      onClick={(e) => {
                        e.stopPropagation();
                        props.onSelect({ kind: "zoom_segment", id: seg.id });
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        props.onSelect({ kind: "zoom_segment", id: seg.id });
                        openContextMenuAt(e.clientX, e.clientY, {
                          kind: "zoom_segment",
                          id: seg.id,
                        });
                      }}
                      onKeyDown={(e) => {
                        if (
                          e.key === "ContextMenu" ||
                          (e.shiftKey && e.key === "F10")
                        ) {
                          e.preventDefault();
                          e.stopPropagation();
                          openContextMenuForElement(e.currentTarget, {
                            kind: "zoom_segment",
                            id: seg.id,
                          });
                          return;
                        }
                        if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
                          e.preventDefault();
                          e.stopPropagation();
                          const delta =
                            (e.key === "ArrowLeft" ? -1 : 1) *
                            (e.shiftKey ? 500_000 : 100_000);
                          const moved = moveZoomSegment(
                            seg,
                            seg.start_us + delta,
                            safeDurationUs(),
                          );
                          props.onUpdateZoomSegment(
                            seg.id,
                            moved,
                            "Nudge zoom segment",
                            `zoom.${seg.id}.nudge`,
                          );
                          return;
                        }
                        if (e.key === "Delete" || e.key === "Backspace") {
                          e.preventDefault();
                          e.stopPropagation();
                          props.onDeleteZoomSegment(seg.id);
                        }
                      }}
                    >
                      <Show when={exceedsZMax()}>
                        <span
                          class="timeline-zoom-seg__zmax-dot"
                          aria-hidden="true"
                        />
                      </Show>
                      <span class="timeline-zoom-seg__label">
                        {seg.scale.toFixed(2)}x
                      </span>
                    </button>

                    <button
                      type="button"
                      class="timeline-zoom-seg__handle timeline-zoom-seg__handle--right"
                      data-timeline-control="handle"
                      aria-label={`Resize zoom ${seg.scale.toFixed(2)}x end`}
                      title="Drag or use Arrow keys to adjust zoom end"
                      onPointerDown={(e) => {
                        props.onSelect({ kind: "zoom_segment", id: seg.id });
                        beginDrag(e, {
                          kind: "zoom_end",
                          id: seg.id,
                          segment: seg,
                        });
                      }}
                      onPointerMove={onDragPointerMove}
                      onPointerUp={endDrag}
                      onPointerCancel={endDrag}
                      onKeyDown={(e) => {
                        if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") {
                          return;
                        }
                        e.preventDefault();
                        e.stopPropagation();
                        const delta =
                          (e.key === "ArrowLeft" ? -1 : 1) *
                          (e.shiftKey ? 500_000 : 100_000);
                        const resized = resizeZoomSegmentEnd(
                          seg,
                          seg.end_us + delta,
                          safeDurationUs(),
                        );
                        props.onUpdateZoomSegment(
                          seg.id,
                          resized,
                          "Resize zoom end",
                          `zoom.${seg.id}.end`,
                        );
                      }}
                    />
                  </div>
                );
              }}
            </For>
          </div>

          <Show when={(props.speedSegments?.length ?? 0) > 0}>
            <div class="timeline-speed-lane" aria-label="Speed ramps">
              <For each={props.speedSegments ?? []}>
                {(seg) => {
                  const leftPx = () => usToPx(seg.start_us);
                  const widthPx = () =>
                    Math.max(30, usToPx(seg.end_us) - leftPx());
                  const isSelected = () =>
                    props.selection.kind === "speed_segment" &&
                    props.selection.id === seg.id;
                  return (
                    <button
                      type="button"
                      class="timeline-speed-chip tabular-nums"
                      classList={{
                        "timeline-speed-chip--selected": isSelected(),
                      }}
                      style={{
                        left: `${leftPx()}px`,
                        width: `${widthPx()}px`,
                      }}
                      aria-pressed={isSelected()}
                      title={`Speed ramp ${seg.rate.toFixed(2)}x (${formatTimecodeUs(seg.start_us)} to ${formatTimecodeUs(seg.end_us)})`}
                      onPointerDown={(e) => e.stopPropagation()}
                      onClick={(e) => {
                        e.stopPropagation();
                        props.onSelect({ kind: "speed_segment", id: seg.id });
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        props.onSelect({ kind: "speed_segment", id: seg.id });
                        openContextMenuAt(e.clientX, e.clientY, {
                          kind: "speed_segment",
                          id: seg.id,
                        });
                      }}
                      onKeyDown={(e) => {
                        if (
                          e.key === "ContextMenu" ||
                          (e.shiftKey && e.key === "F10")
                        ) {
                          e.preventDefault();
                          e.stopPropagation();
                          openContextMenuForElement(e.currentTarget, {
                            kind: "speed_segment",
                            id: seg.id,
                          });
                          return;
                        }
                        if (
                          (e.key === "Delete" || e.key === "Backspace") &&
                          props.onDeleteSpeedSegment
                        ) {
                          e.preventDefault();
                          e.stopPropagation();
                          props.onDeleteSpeedSegment(seg.id);
                        }
                      }}
                    >
                      {seg.rate.toFixed(seg.rate % 1 === 0 ? 0 : 2)}x
                    </button>
                  );
                }}
              </For>
            </div>
          </Show>

          <Show
            when={
              (props.privacyMasks?.length ?? 0) > 0 ||
              (props.annotations?.length ?? 0) > 0
            }
          >
            <div
              class="timeline-overlay-lane"
              aria-label="Masks and annotations"
            >
              <For each={props.privacyMasks ?? []}>
                {(mask) => {
                  const leftPx = () => usToPx(mask.start_us);
                  const widthPx = () =>
                    Math.max(40, usToPx(mask.end_us) - leftPx());
                  const isSelected = () =>
                    props.selection.kind === "privacy_mask" &&
                    props.selection.id === mask.id;
                  return (
                    <button
                      type="button"
                      class="timeline-overlay-chip timeline-overlay-chip--mask"
                      classList={{
                        "timeline-overlay-chip--selected": isSelected(),
                      }}
                      style={{
                        left: `${leftPx()}px`,
                        width: `${widthPx()}px`,
                      }}
                      aria-pressed={isSelected()}
                      title={`Privacy mask (${mask.kind}) ${formatTimecodeUs(mask.start_us)} to ${formatTimecodeUs(mask.end_us)}`}
                      onPointerDown={(e) => e.stopPropagation()}
                      onClick={(e) => {
                        e.stopPropagation();
                        props.onSelect({ kind: "privacy_mask", id: mask.id });
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        props.onSelect({ kind: "privacy_mask", id: mask.id });
                        openContextMenuAt(e.clientX, e.clientY, {
                          kind: "privacy_mask",
                          id: mask.id,
                        });
                      }}
                      onKeyDown={(e) => {
                        if (
                          e.key === "ContextMenu" ||
                          (e.shiftKey && e.key === "F10")
                        ) {
                          e.preventDefault();
                          e.stopPropagation();
                          openContextMenuForElement(e.currentTarget, {
                            kind: "privacy_mask",
                            id: mask.id,
                          });
                          return;
                        }
                        if (
                          (e.key === "Delete" || e.key === "Backspace") &&
                          props.onDeletePrivacyMask
                        ) {
                          e.preventDefault();
                          e.stopPropagation();
                          props.onDeletePrivacyMask(mask.id);
                        }
                      }}
                    >
                      Mask
                    </button>
                  );
                }}
              </For>
              <For each={props.annotations ?? []}>
                {(annot) => {
                  const leftPx = () => usToPx(annot.start_us);
                  const widthPx = () =>
                    Math.max(40, usToPx(annot.end_us) - leftPx());
                  const isSelected = () =>
                    props.selection.kind === "annotation" &&
                    props.selection.id === annot.id;
                  const label = () =>
                    annot.kind === "callout"
                      ? annot.text.trim() || "Callout"
                      : annot.kind === "box"
                        ? "Box"
                        : "Arrow";
                  return (
                    <button
                      type="button"
                      class="timeline-overlay-chip timeline-overlay-chip--annot"
                      classList={{
                        "timeline-overlay-chip--selected": isSelected(),
                      }}
                      style={{
                        left: `${leftPx()}px`,
                        width: `${widthPx()}px`,
                      }}
                      aria-pressed={isSelected()}
                      title={`Annotation (${annot.kind}) ${formatTimecodeUs(annot.start_us)} to ${formatTimecodeUs(annot.end_us)}`}
                      onPointerDown={(e) => e.stopPropagation()}
                      onClick={(e) => {
                        e.stopPropagation();
                        props.onSelect({ kind: "annotation", id: annot.id });
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        props.onSelect({ kind: "annotation", id: annot.id });
                        openContextMenuAt(e.clientX, e.clientY, {
                          kind: "annotation",
                          id: annot.id,
                        });
                      }}
                      onKeyDown={(e) => {
                        if (
                          e.key === "ContextMenu" ||
                          (e.shiftKey && e.key === "F10")
                        ) {
                          e.preventDefault();
                          e.stopPropagation();
                          openContextMenuForElement(e.currentTarget, {
                            kind: "annotation",
                            id: annot.id,
                          });
                          return;
                        }
                        if (
                          (e.key === "Delete" || e.key === "Backspace") &&
                          props.onDeleteAnnotation
                        ) {
                          e.preventDefault();
                          e.stopPropagation();
                          props.onDeleteAnnotation(annot.id);
                        }
                      }}
                    >
                      {label()}
                    </button>
                  );
                }}
              </For>
            </div>
          </Show>

          <button
            type="button"
            role="slider"
            class="timeline-trim-handle timeline-trim-handle--in"
            data-timeline-control="handle"
            aria-label="Trim clip start"
            aria-valuemin={0}
            aria-valuemax={trimBounds().trimOutUs}
            aria-valuenow={trimBounds().trimInUs}
            aria-valuetext={formatTimecodeUs(trimBounds().trimInUs)}
            title="Drag or use Arrow keys to trim start ([ sets to playhead)"
            style={{ left: `${usToPx(trimBounds().trimInUs)}px` }}
            onPointerDown={(e) => beginDrag(e, { kind: "trim_in" })}
            onPointerMove={onDragPointerMove}
            onPointerUp={endDrag}
            onPointerCancel={endDrag}
            onKeyDown={(e) => {
              if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") {
                return;
              }
              e.preventDefault();
              e.stopPropagation();
              const step = e.shiftKey ? 1_000_000 : 100_000;
              const delta = e.key === "ArrowLeft" ? -step : step;
              applyTrimIn(trimBounds().trimInUs + delta, "clip.trim_in");
            }}
          />

          <button
            type="button"
            role="slider"
            class="timeline-trim-handle timeline-trim-handle--out"
            data-timeline-control="handle"
            aria-label="Trim clip end"
            aria-valuemin={trimBounds().trimInUs}
            aria-valuemax={safeDurationUs()}
            aria-valuenow={trimBounds().trimOutUs}
            aria-valuetext={formatTimecodeUs(trimBounds().trimOutUs)}
            title="Drag or use Arrow keys to trim end (] sets to playhead)"
            style={{ left: `${usToPx(trimBounds().trimOutUs)}px` }}
            onPointerDown={(e) => beginDrag(e, { kind: "trim_out" })}
            onPointerMove={onDragPointerMove}
            onPointerUp={endDrag}
            onPointerCancel={endDrag}
            onKeyDown={(e) => {
              if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") {
                return;
              }
              e.preventDefault();
              e.stopPropagation();
              const step = e.shiftKey ? 1_000_000 : 100_000;
              const delta = e.key === "ArrowLeft" ? -step : step;
              applyTrimOut(trimBounds().trimOutUs + delta, "clip.trim_out");
            }}
          />

          <div ref={playheadRef} class="timeline-playhead">
            <button
              type="button"
              role="slider"
              class="timeline-playhead__head"
              aria-label="Playhead position"
              aria-valuemin={0}
              aria-valuemax={safeDurationUs()}
              aria-valuenow={settledAriaTimeUs()}
              aria-valuetext={formatTimecodeUs(settledAriaTimeUs())}
              title="Playhead: drag or use Arrow keys (Shift: 1s, Alt: snap targets)"
              onPointerDown={(e) => beginDrag(e, { kind: "scrub" })}
              onPointerMove={onDragPointerMove}
              onPointerUp={endDrag}
              onPointerCancel={endDrag}
            />
            <div class="timeline-playhead__line" aria-hidden="true" />
          </div>
        </div>
      </div>
      <Show when={contextMenu()}>
        {(menu) => (
          <TimelineContextMenu
            x={menu().x}
            y={menu().y}
            items={buildTimelineContextMenuItems(menu().target)}
            onAction={handleContextMenuAction}
            onClose={() => setContextMenu(null)}
          />
        )}
      </Show>
    </section>
  );
}
