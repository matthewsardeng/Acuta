import type { AspectRatioPreset, SourceCrop } from "./ipc";

function alignEvenMin16(v: number): number {
  const rounded = Math.round(Math.max(16, v));
  return Math.max(16, rounded & ~1);
}

export function resolveAspectDimensions(
  preset: AspectRatioPreset | undefined,
  baseW: number,
  baseH: number,
): { width: number; height: number } {
  const w = Math.max(16, baseW);
  const h = Math.max(16, baseH);
  const refShort = Math.min(w, h);
  switch (preset) {
    case "ratio_16x9":
      return {
        width: alignEvenMin16((refShort * 16) / 9),
        height: alignEvenMin16(refShort),
      };
    case "ratio_9x16":
      return {
        width: alignEvenMin16(refShort),
        height: alignEvenMin16((refShort * 16) / 9),
      };
    case "ratio_1x1":
      return {
        width: alignEvenMin16(refShort),
        height: alignEvenMin16(refShort),
      };
    case "ratio_4x5":
      return {
        width: alignEvenMin16(refShort),
        height: alignEvenMin16((refShort * 5) / 4),
      };
    case "ratio_4x3":
      return {
        width: alignEvenMin16((refShort * 4) / 3),
        height: alignEvenMin16(refShort),
      };
    default:
      return {
        width: Math.max(16, Math.round(w) & ~1),
        height: Math.max(16, Math.round(h) & ~1),
      };
  }
}

export function computeCroppedSourceRect(
  srcW: number,
  srcH: number,
  crop: SourceCrop | undefined,
): { x: number; y: number; width: number; height: number } {
  const w = Math.max(16, srcW);
  const h = Math.max(16, srcH);
  const clampEdge = (val: number | undefined): number =>
    val !== undefined && Number.isFinite(val)
      ? Math.min(0.9, Math.max(0, val))
      : 0;
  let left = clampEdge(crop?.left);
  let right = clampEdge(crop?.right);
  let top = clampEdge(crop?.top);
  let bottom = clampEdge(crop?.bottom);

  const maxSumX = Math.min(0.99, Math.max(0, 1 - 16 / w));
  if (left + right > maxSumX && left + right > 1e-6) {
    const scale = maxSumX / (left + right);
    left *= scale;
    right *= scale;
  }
  const maxSumY = Math.min(0.99, Math.max(0, 1 - 16 / h));
  if (top + bottom > maxSumY && top + bottom > 1e-6) {
    const scale = maxSumY / (top + bottom);
    top *= scale;
    bottom *= scale;
  }

  const x = Math.min(w - 16, Math.max(0, Math.round(left * w)));
  const y = Math.min(h - 16, Math.max(0, Math.round(top * h)));
  const cw = Math.min(w - x, Math.max(16, w - x - Math.round(right * w)));
  const ch = Math.min(h - y, Math.max(16, h - y - Math.round(bottom * h)));
  return { x, y, width: cw, height: ch };
}

export function computeCroppedLosslessZoomLimit(
  captureW: number,
  captureH: number,
  crop: SourceCrop | undefined,
  outputW: number,
  outputH: number,
): number {
  if (outputW <= 0 || outputH <= 0) {
    return 1;
  }
  const eff = computeCroppedSourceRect(captureW, captureH, crop);
  return Math.max(0, Math.min(eff.width / outputW, eff.height / outputH));
}

export function computeLosslessZoomLimit(
  captureW: number,
  captureH: number,
  outputW: number,
  outputH: number,
): number {
  if (outputW <= 0 || outputH <= 0) {
    return 1;
  }
  return Math.max(0, Math.min(captureW / outputW, captureH / outputH));
}

export function formatLosslessZoom(
  captureW: number,
  captureH: number,
  outputW: number,
  outputH: number,
): string {
  const limit = computeLosslessZoomLimit(captureW, captureH, outputW, outputH);
  return `Sharp up to ${limit.toFixed(2)}x`;
}

export function exceedsLosslessZoom(scale: number, zMax: number): boolean {
  return scale > zMax + 0.005;
}

export function clampZoomScaleToLossless(
  scale: number,
  zMax: number,
  allowUpscaling: boolean,
): number {
  const safeScale = Number.isFinite(scale) ? Math.max(1.0, scale) : 1.0;
  if (allowUpscaling) {
    return safeScale;
  }
  const ceiling = Number.isFinite(zMax) ? Math.max(1.0, zMax) : 1.0;
  return Math.min(safeScale, ceiling);
}

export interface ExportResolutionPreset {
  id: string;
  label: string;
  width: number;
  height: number;
}

export interface ResolutionZoomAssessment extends ExportResolutionPreset {
  zMax: number;
  keepsZoomLossless: boolean;
  recommended: boolean;
}

export const DEFAULT_EXPORT_RESOLUTIONS: ReadonlyArray<ExportResolutionPreset> =
  [
    { id: "720p", label: "720p", width: 1280, height: 720 },
    { id: "1080p", label: "1080p", width: 1920, height: 1080 },
    { id: "1440p", label: "1440p", width: 2560, height: 1440 },
    { id: "4k", label: "4K", width: 3840, height: 2160 },
  ];

export function getMaxProjectZoomScale(
  segments: ReadonlyArray<{ scale: number }>,
): number {
  let maxScale = 1.0;
  for (const seg of segments) {
    if (Number.isFinite(seg.scale) && seg.scale > maxScale) {
      maxScale = seg.scale;
    }
  }
  return maxScale;
}

export function assessExportResolutionPresets(
  captureW: number,
  captureH: number,
  maxProjectZoom: number,
): Array<ResolutionZoomAssessment> {
  const targetZoom = Number.isFinite(maxProjectZoom)
    ? Math.max(1.0, maxProjectZoom)
    : 1.0;

  const items: Array<ResolutionZoomAssessment> =
    DEFAULT_EXPORT_RESOLUTIONS.flatMap((p) => {
      if (p.width > captureW || p.height > captureH) {
        return [];
      }
      const zMax = computeLosslessZoomLimit(
        captureW,
        captureH,
        p.width,
        p.height,
      );
      return [
        {
          ...p,
          zMax,
          keepsZoomLossless: !exceedsLosslessZoom(targetZoom, zMax),
          recommended: false,
        },
      ];
    });

  if (items.length === 0 && captureW >= 16 && captureH >= 16) {
    items.push({
      id: "source",
      label: "Source",
      width: captureW,
      height: captureH,
      zMax: 1.0,
      keepsZoomLossless: !exceedsLosslessZoom(targetZoom, 1.0),
      recommended: false,
    });
  }

  let recommendedIdx = -1;
  for (let i = items.length - 1; i >= 0; i--) {
    if (items[i].keepsZoomLossless) {
      recommendedIdx = i;
      break;
    }
  }
  if (recommendedIdx >= 0) {
    items[recommendedIdx].recommended = true;
  } else if (items.length > 0) {
    items[0].recommended = true;
  }

  return items;
}
