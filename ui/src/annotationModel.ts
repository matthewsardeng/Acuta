import type { AnnotationItem, PrivacyMask } from "./ipc";

export const MAX_PRIVACY_MASKS = 4;
export const MAX_ANNOTATIONS = 4;
export const MIN_OVERLAY_DURATION_US = 250_000;

export const ANNOTATION_COLOR_SWATCHES = [
  "#FFFFFF",
  "#111214",
  "#D92626",
  "#2563EB",
  "#059669",
] as const;

export function activePrivacyMasksAtUs(
  masks: ReadonlyArray<PrivacyMask> | undefined,
  timeUs: number,
): Array<PrivacyMask> {
  if (!masks || masks.length === 0) {
    return [];
  }
  const active: Array<PrivacyMask> = [];
  for (const m of masks) {
    if (m.end_us > m.start_us && m.start_us <= timeUs && timeUs <= m.end_us) {
      active.push(m);
      if (active.length >= MAX_PRIVACY_MASKS) {
        break;
      }
    }
  }
  return active;
}

export function activeAnnotationsAtUs(
  annotations: ReadonlyArray<AnnotationItem> | undefined,
  timeUs: number,
): Array<AnnotationItem> {
  if (!annotations || annotations.length === 0) {
    return [];
  }
  const active: Array<AnnotationItem> = [];
  for (const a of annotations) {
    if (a.end_us > a.start_us && a.start_us <= timeUs && timeUs <= a.end_us) {
      active.push(a);
      if (active.length >= MAX_ANNOTATIONS) {
        break;
      }
    }
  }
  return active;
}

export function createDefaultPrivacyMask(
  id: string,
  playheadUs: number,
  durationUs: number,
): PrivacyMask {
  const safeDur = Math.max(MIN_OVERLAY_DURATION_US, Math.round(durationUs));
  const startUs = Math.max(
    0,
    Math.min(Math.round(playheadUs), safeDur - MIN_OVERLAY_DURATION_US),
  );
  const endUs = Math.min(safeDur, startUs + 3_000_000);
  return {
    id,
    start_us: startUs,
    end_us: Math.max(startUs + MIN_OVERLAY_DURATION_US, endUs),
    kind: "pixelate",
    x: 0.35,
    y: 0.35,
    width: 0.25,
    height: 0.14,
    strength: 18,
    corner_radius_px: 8,
    color: "#111214",
  };
}

export function createDefaultAnnotation(
  id: string,
  playheadUs: number,
  durationUs: number,
): AnnotationItem {
  const safeDur = Math.max(MIN_OVERLAY_DURATION_US, Math.round(durationUs));
  const startUs = Math.max(
    0,
    Math.min(Math.round(playheadUs), safeDur - MIN_OVERLAY_DURATION_US),
  );
  const endUs = Math.min(safeDur, startUs + 3_000_000);
  return {
    id,
    start_us: startUs,
    end_us: Math.max(startUs + MIN_OVERLAY_DURATION_US, endUs),
    kind: "arrow",
    x: 0.3,
    y: 0.35,
    x2: 0.56,
    y2: 0.5,
    color: "#FFFFFF",
    stroke_width_px: 4,
    text: "Note",
    font_size_px: 22,
  };
}

export type TimelineContextTarget =
  | { kind: "track"; timeUs: number }
  | { kind: "zoom_segment"; id: string }
  | { kind: "speed_segment"; id: string }
  | { kind: "privacy_mask"; id: string }
  | { kind: "annotation"; id: string };

export interface TimelineContextMenuItem {
  id: string;
  label: string;
  destructive?: boolean;
}

export function buildTimelineContextMenuItems(
  target: TimelineContextTarget,
): Array<TimelineContextMenuItem> {
  switch (target.kind) {
    case "zoom_segment":
      return [
        { id: "select", label: "Edit Zoom" },
        { id: "duplicate", label: "Duplicate Zoom" },
        { id: "delete", label: "Delete Zoom", destructive: true },
      ];
    case "speed_segment":
      return [
        { id: "select", label: "Edit Speed Ramp" },
        { id: "speed_1x", label: "Set 1.0x" },
        { id: "speed_2x", label: "Set 2.0x" },
        { id: "delete", label: "Delete Speed Ramp", destructive: true },
      ];
    case "privacy_mask":
      return [
        { id: "select", label: "Edit Mask" },
        { id: "mask_pixelate", label: "Switch to Pixelate" },
        { id: "mask_blur", label: "Switch to Blur" },
        { id: "mask_solid", label: "Switch to Solid" },
        { id: "delete", label: "Delete Mask", destructive: true },
      ];
    case "annotation":
      return [
        { id: "select", label: "Edit Annotation" },
        { id: "duplicate", label: "Duplicate Annotation" },
        { id: "delete", label: "Delete Annotation", destructive: true },
      ];
    case "track":
      return [
        { id: "add_zoom", label: "Add Zoom at Playhead" },
        { id: "add_speed", label: "Add Speed Ramp" },
        { id: "add_mask", label: "Add Privacy Mask" },
        { id: "add_annotation", label: "Add Annotation" },
        { id: "split", label: "Split Clip at Playhead" },
      ];
  }
}
