import type {
  AnnotationItem,
  AudioProjectSettings,
  AutoZoomSettings,
  CaptionSegment,
  CaptionSettings,
  CursorSettings,
  EditRange,
  EditorProjectWorkspace,
  FrameSettings,
  PrivacyMask,
  ProjectFile,
  ShortcutCapEvent,
  ShortcutHudSettings,
  SpeedSegment,
  WebcamSettings,
  ZoomSegment,
} from "./ipc";
import {
  DEFAULT_CAPTION_SETTINGS,
  syncSegmentWordsFromText,
} from "./captionModel";
import {
  DEFAULT_SHORTCUT_HUD_SETTINGS,
  DEFAULT_WEBCAM_SETTINGS,
} from "./webcamShortcutModel";

export const DEFAULT_HISTORY_MAX_DEPTH = 100;
export const DEFAULT_MERGE_WINDOW_MS = 400;
export const DEFAULT_AUTOSAVE_DELAY_MS = 600;

export type EditorSelection =
  | { kind: "clip" }
  | { kind: "zoom_segment"; id: string }
  | { kind: "speed_segment"; id: string }
  | { kind: "privacy_mask"; id: string }
  | { kind: "annotation"; id: string }
  | { kind: "webcam" }
  | { kind: "shortcuts" }
  | { kind: "captions" }
  | { kind: "cursor" }
  | { kind: "frame" }
  | { kind: "audio" };

export type InspectorPanelKind = EditorSelection["kind"];

export function resolveInspectorPanel(
  selection: EditorSelection,
  zoomSegments: ReadonlyArray<ZoomSegment>,
  speedSegments?: ReadonlyArray<SpeedSegment>,
  privacyMasks?: ReadonlyArray<PrivacyMask>,
  annotations?: ReadonlyArray<AnnotationItem>,
): InspectorPanelKind {
  if (selection.kind === "zoom_segment") {
    return zoomSegments.some((s) => s.id === selection.id)
      ? "zoom_segment"
      : "clip";
  }
  if (selection.kind === "speed_segment") {
    return (speedSegments ?? []).some((s) => s.id === selection.id)
      ? "speed_segment"
      : "clip";
  }
  if (selection.kind === "privacy_mask") {
    return (privacyMasks ?? []).some((m) => m.id === selection.id)
      ? "privacy_mask"
      : "clip";
  }
  if (selection.kind === "annotation") {
    return (annotations ?? []).some((a) => a.id === selection.id)
      ? "annotation"
      : "clip";
  }
  return selection.kind;
}

export type AutosaveStatus = "saved" | "dirty" | "saving" | "error";

export interface EditorCommand {
  readonly label: string;
  readonly mergeKey?: string;
  execute(state: ProjectFile): ProjectFile;
  undo(state: ProjectFile): ProjectFile;
}

export function cloneProject(project: ProjectFile): ProjectFile {
  return structuredClone(project);
}

export function createPatchProjectCommand(
  label: string,
  applyFn: (draft: ProjectFile) => void,
  mergeKey?: string,
): EditorCommand {
  let beforeSnapshot: ProjectFile | null = null;
  let afterSnapshot: ProjectFile | null = null;

  return {
    label,
    mergeKey,
    execute(state: ProjectFile): ProjectFile {
      if (beforeSnapshot === null) {
        beforeSnapshot = cloneProject(state);
      }
      if (afterSnapshot === null) {
        const next = cloneProject(state);
        applyFn(next);
        afterSnapshot = next;
      }
      return cloneProject(afterSnapshot);
    },
    undo(_state: ProjectFile): ProjectFile {
      if (beforeSnapshot === null) {
        throw new Error(`Cannot undo command '${label}' before executing it`);
      }
      return cloneProject(beforeSnapshot);
    },
  };
}

export function updateEditsCommand(
  label: string,
  edits: ReadonlyArray<EditRange>,
  mergeKey?: string,
): EditorCommand {
  const normalized = edits
    .flatMap((e) =>
      e.src_out_us > e.src_in_us
        ? [
            {
              src_in_us: Math.max(0, Math.round(e.src_in_us)),
              src_out_us: Math.max(1, Math.round(e.src_out_us)),
            },
          ]
        : [],
    )
    .sort((a, b) => a.src_in_us - b.src_in_us);

  return createPatchProjectCommand(
    label,
    (draft) => {
      draft.edits = normalized;
    },
    mergeKey,
  );
}

export function addZoomSegmentCommand(segment: ZoomSegment): EditorCommand {
  const copy = structuredClone(segment);
  return createPatchProjectCommand("Add zoom segment", (draft) => {
    draft.zoom.segments.push(structuredClone(copy));
    draft.zoom.segments.sort(
      (a, b) => a.start_us - b.start_us || a.end_us - b.end_us,
    );
  });
}

export function updateZoomSegmentCommand(
  id: string,
  patch: Partial<ZoomSegment>,
  label = "Update zoom segment",
  mergeKey?: string,
): EditorCommand {
  const patchCopy = structuredClone(patch);
  return createPatchProjectCommand(
    label,
    (draft) => {
      const idx = draft.zoom.segments.findIndex((s) => s.id === id);
      if (idx === -1) {
        return;
      }
      draft.zoom.segments[idx] = {
        ...draft.zoom.segments[idx],
        ...structuredClone(patchCopy),
        edited: true,
      };
      draft.zoom.segments.sort(
        (a, b) => a.start_us - b.start_us || a.end_us - b.end_us,
      );
    },
    mergeKey,
  );
}

export function removeZoomSegmentCommand(id: string): EditorCommand {
  return createPatchProjectCommand("Delete zoom segment", (draft) => {
    draft.zoom.segments = draft.zoom.segments.filter((s) => s.id !== id);
  });
}

export function addSpeedSegmentCommand(segment: SpeedSegment): EditorCommand {
  const copy = structuredClone(segment);
  return createPatchProjectCommand("Add speed ramp", (draft) => {
    const next = [...(draft.speed_segments ?? []), structuredClone(copy)];
    next.sort((a, b) => a.start_us - b.start_us || a.end_us - b.end_us);
    draft.speed_segments = next;
  });
}

export function updateSpeedSegmentCommand(
  id: string,
  patch: Partial<SpeedSegment>,
  label = "Update speed ramp",
  mergeKey?: string,
): EditorCommand {
  const patchCopy = structuredClone(patch);
  return createPatchProjectCommand(
    label,
    (draft) => {
      const list = draft.speed_segments ?? [];
      const idx = list.findIndex((s) => s.id === id);
      if (idx === -1) {
        return;
      }
      list[idx] = { ...list[idx], ...structuredClone(patchCopy) };
      list.sort((a, b) => a.start_us - b.start_us || a.end_us - b.end_us);
      draft.speed_segments = list;
    },
    mergeKey,
  );
}

export function removeSpeedSegmentCommand(id: string): EditorCommand {
  return createPatchProjectCommand("Delete speed ramp", (draft) => {
    draft.speed_segments = (draft.speed_segments ?? []).filter(
      (s) => s.id !== id,
    );
  });
}

export function addPrivacyMaskCommand(mask: PrivacyMask): EditorCommand {
  const copy = structuredClone(mask);
  return createPatchProjectCommand("Add privacy mask", (draft) => {
    const next = [...(draft.privacy_masks ?? []), structuredClone(copy)];
    next.sort((a, b) => a.start_us - b.start_us || a.end_us - b.end_us);
    draft.privacy_masks = next;
  });
}

export function updatePrivacyMaskCommand(
  id: string,
  patch: Partial<PrivacyMask>,
  label = "Update privacy mask",
  mergeKey?: string,
): EditorCommand {
  const patchCopy = structuredClone(patch);
  return createPatchProjectCommand(
    label,
    (draft) => {
      const list = draft.privacy_masks ?? [];
      const idx = list.findIndex((m) => m.id === id);
      if (idx === -1) {
        return;
      }
      list[idx] = { ...list[idx], ...structuredClone(patchCopy) };
      list.sort((a, b) => a.start_us - b.start_us || a.end_us - b.end_us);
      draft.privacy_masks = list;
    },
    mergeKey,
  );
}

export function removePrivacyMaskCommand(id: string): EditorCommand {
  return createPatchProjectCommand("Delete privacy mask", (draft) => {
    draft.privacy_masks = (draft.privacy_masks ?? []).filter(
      (m) => m.id !== id,
    );
  });
}

export function addAnnotationCommand(item: AnnotationItem): EditorCommand {
  const copy = structuredClone(item);
  return createPatchProjectCommand("Add annotation", (draft) => {
    const next = [...(draft.annotations ?? []), structuredClone(copy)];
    next.sort((a, b) => a.start_us - b.start_us || a.end_us - b.end_us);
    draft.annotations = next;
  });
}

export function updateAnnotationCommand(
  id: string,
  patch: Partial<AnnotationItem>,
  label = "Update annotation",
  mergeKey?: string,
): EditorCommand {
  const patchCopy = structuredClone(patch);
  return createPatchProjectCommand(
    label,
    (draft) => {
      const list = draft.annotations ?? [];
      const idx = list.findIndex((a) => a.id === id);
      if (idx === -1) {
        return;
      }
      list[idx] = { ...list[idx], ...structuredClone(patchCopy) };
      list.sort((a, b) => a.start_us - b.start_us || a.end_us - b.end_us);
      draft.annotations = list;
    },
    mergeKey,
  );
}

export function removeAnnotationCommand(id: string): EditorCommand {
  return createPatchProjectCommand("Delete annotation", (draft) => {
    draft.annotations = (draft.annotations ?? []).filter((a) => a.id !== id);
  });
}

export function updateWebcamCommand(
  patch: Partial<WebcamSettings>,
  label = "Update webcam",
  mergeKey?: string,
): EditorCommand {
  const copy = structuredClone(patch);
  return createPatchProjectCommand(
    label,
    (draft) => {
      draft.webcam = {
        ...DEFAULT_WEBCAM_SETTINGS,
        ...draft.webcam,
        ...structuredClone(copy),
      };
    },
    mergeKey,
  );
}

export function updateShortcutHudCommand(
  patch: Partial<ShortcutHudSettings>,
  label = "Update shortcut HUD",
  mergeKey?: string,
): EditorCommand {
  const copy = structuredClone(patch);
  return createPatchProjectCommand(
    label,
    (draft) => {
      draft.shortcut_hud = {
        ...DEFAULT_SHORTCUT_HUD_SETTINGS,
        ...draft.shortcut_hud,
        ...structuredClone(copy),
      };
    },
    mergeKey,
  );
}

export function addShortcutCapCommand(event: ShortcutCapEvent): EditorCommand {
  const copy = structuredClone(event);
  return createPatchProjectCommand("Add shortcut cap", (draft) => {
    const hud = {
      ...DEFAULT_SHORTCUT_HUD_SETTINGS,
      ...draft.shortcut_hud,
    };
    const next = [...hud.events, structuredClone(copy)];
    next.sort((a, b) => a.t_us - b.t_us);
    hud.events = next;
    draft.shortcut_hud = hud;
  });
}

export function removeShortcutCapCommand(id: string): EditorCommand {
  return createPatchProjectCommand("Delete shortcut cap", (draft) => {
    const hud = {
      ...DEFAULT_SHORTCUT_HUD_SETTINGS,
      ...draft.shortcut_hud,
    };
    hud.events = hud.events.filter((e) => e.id !== id);
    draft.shortcut_hud = hud;
  });
}

export function updateCaptionsCommand(
  patch: Partial<CaptionSettings>,
  label = "Update captions",
  mergeKey?: string,
): EditorCommand {
  const copy = structuredClone(patch);
  return createPatchProjectCommand(
    label,
    (draft) => {
      draft.captions = {
        ...DEFAULT_CAPTION_SETTINGS,
        ...draft.captions,
        ...structuredClone(copy),
      };
    },
    mergeKey,
  );
}

export function addCaptionSegmentCommand(
  segment: CaptionSegment,
): EditorCommand {
  const copy = structuredClone(segment);
  return createPatchProjectCommand("Add caption", (draft) => {
    const captions = {
      ...DEFAULT_CAPTION_SETTINGS,
      ...draft.captions,
    };
    const next = [...captions.segments, structuredClone(copy)];
    next.sort((a, b) => a.start_us - b.start_us || a.end_us - b.end_us);
    captions.segments = next;
    captions.enabled = true;
    draft.captions = captions;
  });
}

export function updateCaptionSegmentCommand(
  id: string,
  patch: Partial<CaptionSegment>,
  label = "Edit caption",
  mergeKey?: string,
): EditorCommand {
  const copy = structuredClone(patch);
  return createPatchProjectCommand(
    label,
    (draft) => {
      const captions = {
        ...DEFAULT_CAPTION_SETTINGS,
        ...draft.captions,
      };
      captions.segments = captions.segments
        .map((seg) =>
          seg.id === id ? { ...seg, ...structuredClone(copy) } : seg,
        )
        .sort((a, b) => a.start_us - b.start_us || a.end_us - b.end_us);
      draft.captions = captions;
    },
    mergeKey,
  );
}

export function removeCaptionSegmentCommand(id: string): EditorCommand {
  return createPatchProjectCommand("Delete caption", (draft) => {
    const captions = {
      ...DEFAULT_CAPTION_SETTINGS,
      ...draft.captions,
    };
    captions.segments = captions.segments.filter((s) => s.id !== id);
    draft.captions = captions;
  });
}

export function updateCursorCommand(
  patch: Partial<CursorSettings>,
  label = "Update cursor",
  mergeKey?: string,
): EditorCommand {
  const copy = structuredClone(patch);
  return createPatchProjectCommand(
    label,
    (draft) => {
      draft.cursor = { ...draft.cursor, ...structuredClone(copy) };
    },
    mergeKey,
  );
}

export function updateFrameCommand(
  patch: Partial<FrameSettings>,
  label = "Update frame",
  mergeKey?: string,
): EditorCommand {
  const copy = structuredClone(patch);
  return createPatchProjectCommand(
    label,
    (draft) => {
      draft.frame = { ...draft.frame, ...structuredClone(copy) };
    },
    mergeKey,
  );
}

export function updateAudioCommand(
  patch: (audio: AudioProjectSettings) => void,
  label = "Update audio",
  mergeKey?: string,
): EditorCommand {
  return createPatchProjectCommand(
    label,
    (draft) => {
      patch(draft.audio);
    },
    mergeKey,
  );
}

export function updateAutoZoomCommand(
  patch: Partial<AutoZoomSettings>,
  label = "Update auto-zoom",
  mergeKey?: string,
): EditorCommand {
  const copy = structuredClone(patch);
  return createPatchProjectCommand(
    label,
    (draft) => {
      draft.zoom.auto = { ...draft.zoom.auto, ...structuredClone(copy) };
    },
    mergeKey,
  );
}

export function updateExportCommand(
  patch: Partial<ProjectFile["export"]>,
  label = "Update export settings",
  mergeKey?: string,
): EditorCommand {
  const copy = structuredClone(patch);
  return createPatchProjectCommand(
    label,
    (draft) => {
      draft.export = { ...draft.export, ...structuredClone(copy) };
    },
    mergeKey,
  );
}

export function mergeRegeneratedAutoSegments(
  existing: ReadonlyArray<ZoomSegment>,
  generatedAuto: ReadonlyArray<ZoomSegment>,
): Array<ZoomSegment> {
  const preserved = existing.flatMap((s) =>
    s.origin === "auto" && !s.edited ? [] : [structuredClone(s)],
  );
  const merged = [
    ...preserved,
    ...generatedAuto.map((s) => structuredClone(s)),
  ];
  merged.sort(
    (a, b) =>
      a.start_us - b.start_us ||
      a.end_us - b.end_us ||
      a.id.localeCompare(b.id),
  );
  return merged;
}

export function regenerateAutoZoomCommand(
  autoPatch: Partial<AutoZoomSettings>,
  generatedAuto: ReadonlyArray<ZoomSegment>,
  label = "Regenerate auto-zoom",
  mergeKey?: string,
): EditorCommand {
  const patchCopy = structuredClone(autoPatch);
  const generatedCopy = generatedAuto.map((s) => structuredClone(s));
  return createPatchProjectCommand(
    label,
    (draft) => {
      draft.zoom.auto = { ...draft.zoom.auto, ...structuredClone(patchCopy) };
      draft.zoom.segments = mergeRegeneratedAutoSegments(
        draft.zoom.segments,
        generatedCopy,
      );
    },
    mergeKey,
  );
}

interface HistoryEntry {
  command: EditorCommand;
  timestampMs: number;
  revisionBefore: number;
  revisionAfter: number;
}

export class CommandStack {
  private past: Array<HistoryEntry> = [];
  private future: Array<HistoryEntry> = [];
  private revision = 0;
  private savedRevision = 0;
  private nextRevisionId = 1;

  constructor(
    private readonly maxDepth = DEFAULT_HISTORY_MAX_DEPTH,
    private readonly mergeWindowMs = DEFAULT_MERGE_WINDOW_MS,
  ) {}

  execute(
    current: ProjectFile,
    command: EditorCommand,
    nowMs = Date.now(),
  ): ProjectFile {
    const next = command.execute(current);
    const top = this.past.at(-1);

    if (
      top &&
      command.mergeKey &&
      top.command.mergeKey === command.mergeKey &&
      nowMs - top.timestampMs <= this.mergeWindowMs
    ) {
      const mergedRevAfter = this.nextRevisionId++;
      const originalCmd = top.command;
      const latestNext = cloneProject(next);
      top.command = {
        label: command.label,
        mergeKey: command.mergeKey,
        execute: () => cloneProject(latestNext),
        undo: (s) => originalCmd.undo(s),
      };
      top.timestampMs = nowMs;
      top.revisionAfter = mergedRevAfter;
      this.revision = mergedRevAfter;
      this.future = [];
      return next;
    }

    const revBefore = this.revision;
    const revAfter = this.nextRevisionId++;
    this.past.push({
      command,
      timestampMs: nowMs,
      revisionBefore: revBefore,
      revisionAfter: revAfter,
    });
    if (this.past.length > this.maxDepth) {
      this.past.shift();
    }
    this.revision = revAfter;
    this.future = [];
    return next;
  }

  undo(current: ProjectFile): ProjectFile | null {
    const entry = this.past.pop();
    if (!entry) {
      return null;
    }
    const prev = entry.command.undo(current);
    this.future.push(entry);
    this.revision = entry.revisionBefore;
    return prev;
  }

  redo(current: ProjectFile): ProjectFile | null {
    const entry = this.future.pop();
    if (!entry) {
      return null;
    }
    const next = entry.command.execute(current);
    this.past.push(entry);
    this.revision = entry.revisionAfter;
    return next;
  }

  canUndo(): boolean {
    return this.past.length > 0;
  }

  canRedo(): boolean {
    return this.future.length > 0;
  }

  undoLabel(): string | null {
    return this.past.at(-1)?.command.label ?? null;
  }

  redoLabel(): string | null {
    return this.future.at(-1)?.command.label ?? null;
  }

  depth(): number {
    return this.past.length;
  }

  markSaved(): void {
    this.savedRevision = this.revision;
  }

  isDirty(): boolean {
    return this.revision !== this.savedRevision;
  }

  reset(): void {
    this.past = [];
    this.future = [];
    this.revision = 0;
    this.savedRevision = 0;
    this.nextRevisionId = 1;
  }
}

export interface TimerAdapter {
  setTimeout: (cb: () => void, ms: number) => ReturnType<typeof setTimeout>;
  clearTimeout: (handle: ReturnType<typeof setTimeout>) => void;
}

const DEFAULT_TIMER: TimerAdapter = {
  setTimeout: (cb, ms) => globalThis.setTimeout(cb, ms),
  clearTimeout: (h) => globalThis.clearTimeout(h),
};

export class DebouncedAutosaver {
  private timer: ReturnType<typeof setTimeout> | null = null;
  private pending: ProjectFile | null = null;
  private inFlight = false;
  private status: AutosaveStatus = "saved";
  private lastError: string | null = null;

  constructor(
    private readonly saveFn: (project: ProjectFile) => Promise<void>,
    private readonly delayMs = DEFAULT_AUTOSAVE_DELAY_MS,
    private readonly onStatusChange?: (
      status: AutosaveStatus,
      error: string | null,
    ) => void,
    private readonly timerAdapter: TimerAdapter = DEFAULT_TIMER,
  ) {}

  getStatus(): AutosaveStatus {
    return this.status;
  }

  getLastError(): string | null {
    return this.lastError;
  }

  schedule(project: ProjectFile): void {
    this.pending = cloneProject(project);
    this.clearTimer();
    if (!this.inFlight) {
      this.setStatus("dirty", null);
    }
    this.timer = this.timerAdapter.setTimeout(() => {
      this.timer = null;
      void this.runSaveLoop();
    }, this.delayMs);
  }

  async flushNow(project?: ProjectFile): Promise<void> {
    if (project) {
      this.pending = cloneProject(project);
    }
    this.clearTimer();
    if (!this.pending && !this.inFlight) {
      return;
    }
    await this.runSaveLoop();
  }

  cancel(): void {
    this.clearTimer();
    this.pending = null;
  }

  private clearTimer(): void {
    if (this.timer !== null) {
      this.timerAdapter.clearTimeout(this.timer);
      this.timer = null;
    }
  }

  private setStatus(status: AutosaveStatus, error: string | null): void {
    this.status = status;
    this.lastError = error;
    this.onStatusChange?.(status, error);
  }

  private async runSaveLoop(): Promise<void> {
    if (this.inFlight) {
      return;
    }
    this.inFlight = true;
    try {
      while (this.pending !== null) {
        const snapshot = this.pending;
        this.pending = null;
        this.setStatus("saving", null);
        try {
          await this.saveFn(snapshot);
          if (this.pending === null) {
            this.setStatus("saved", null);
          }
        } catch (error) {
          this.setStatus("error", String(error));
          break;
        }
      }
    } finally {
      this.inFlight = false;
    }
  }
}

export function totalKeptDurationUs(edits: ReadonlyArray<EditRange>): number {
  return edits.reduce(
    (sum, range) => sum + Math.max(0, range.src_out_us - range.src_in_us),
    0,
  );
}

export function createSyntheticEditorWorkspace(): EditorProjectWorkspace {
  const durationUs = 15_000_000;
  return {
    project_path: "synthetic://projects/rec_demo.project.json",
    recording_folder: "synthetic://rec_2026-12-05_demo",
    media_url: null,
    frame_rate_hint: 60,
    duration_us: durationUs,
    click_timestamps_us: [
      1_500_000, 3_000_000, 6_500_000, 9_200_000, 12_400_000,
    ],
    created_new: false,
    manifest: {
      schema_version: 1,
      qpc_freq: 10_000_000,
      t0_qpc: 1_000_000,
      segments: [{ start_us: 0, end_us: durationUs }],
      target: {
        kind: "display",
        output_size_px: { width: 2560, height: 1440 },
      },
      video: {
        file: "screen.mp4",
        codec: "hevc",
        chroma: "4:2:0",
        width: 2560,
        height: 1440,
        fps_cap: 60,
        vfr: true,
        color_space: "bt709_limited",
        dropped_frames: 0,
      },
    },
    project: {
      schema_version: 1,
      recording_path: "synthetic://rec_2026-12-05_demo",
      edits: [{ src_in_us: 0, src_out_us: durationUs }],
      speed_segments: [],
      privacy_masks: [],
      annotations: [],
      webcam: structuredClone(DEFAULT_WEBCAM_SETTINGS),
      shortcut_hud: {
        ...structuredClone(DEFAULT_SHORTCUT_HUD_SETTINGS),
        events: [
          {
            id: "sc-demo-1",
            t_us: 2_000_000,
            duration_ms: 1400,
            label: "Ctrl+K",
          },
        ],
      },
      captions: {
        ...structuredClone(DEFAULT_CAPTION_SETTINGS),
        enabled: true,
        segments: [
          {
            id: "cap-demo-1",
            start_us: 500_000,
            end_us: 3_500_000,
            text: "Local offline captions stay on device",
            words: syncSegmentWordsFromText(
              "Local offline captions stay on device",
              500_000,
              3_500_000,
            ),
          },
          {
            id: "cap-demo-2",
            start_us: 4_000_000,
            end_us: 7_200_000,
            text: "Click any phrase to edit or cut",
            words: syncSegmentWordsFromText(
              "Click any phrase to edit or cut",
              4_000_000,
              7_200_000,
            ),
          },
        ],
      },
      cursor: {
        renderer: "vector",
        size: 1.0,
        keep_size_constant_on_zoom: true,
        sway_strength: 0,
        click_bounce_strength: 0.12,
        motion_blur_strength: 0,
        loop_cursor: false,
        spring: { stiffness: 676, damping: 52 },
        idle_hide: { enabled: true, after_ms: 3000, fade_ms: 400 },
        ripple: {
          enabled: true,
          style: "ripple",
          color: "#FFFFFF",
          radius: 28,
          duration_ms: 320,
          opacity: 0.45,
        },
      },
      zoom: {
        auto: {
          enabled: true,
          triggers: { click: true, focus: true, caret: true, zoom_mark: true },
          scale: 1.33,
          hold_ms: 1200,
          min_gap_ms: 600,
          ease_in: { duration_ms: 550, curve: "ease_in_out" },
          ease_out: { duration_ms: 550, curve: "ease_in_out" },
          allow_upscaling: false,
        },
        segments: [
          {
            id: "seg-auto-1",
            origin: "auto",
            edited: false,
            start_us: 3_000_000,
            end_us: 6_500_000,
            scale: 1.33,
            target: { kind: "follow_cursor", dead_zone: 48 },
            ease_in: { duration_ms: 550, curve: "ease_in_out" },
            ease_out: { duration_ms: 550, curve: "ease_in_out" },
          },
        ],
      },
      frame: {
        background: { kind: "solid", color: "#141416" },
        padding_px: 48,
        padding_sides: null,
        corner_radius_px: 12,
        shadow: { blur: 32, opacity: 0.45, offset_y: 12 },
        aspect_ratio: "auto",
        crop: { left: 0, top: 0, right: 0, bottom: 0 },
        device_frame: "none",
      },
      audio: {
        tracks: {
          system: { volume: 1.0, muted: false },
          mic: { volume: 1.0, muted: false, denoise_rnnoise: false },
        },
      },
      export: {
        preset: "web",
        resolution: { width: 1920, height: 1080 },
        fps: 60,
        codec: "h264",
        quality: 18,
      },
    },
  };
}
