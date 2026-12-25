import type {
  AudioDeviceInfo,
  DisplayInfo,
  DisplayRefreshRate,
  RectPx,
} from "./ipc";

export const COUNTDOWN_OPTIONS = [0, 3, 5] as const;

export function rateToHz(rate: DisplayRefreshRate): number {
  if (rate.den <= 0) {
    return 60;
  }
  return rate.num / rate.den;
}

export function formatHz(hz: number): string {
  if (!Number.isFinite(hz) || hz <= 0) {
    return "60 Hz";
  }
  if (Math.abs(hz - Math.round(hz)) < 0.005) {
    return `${Math.round(hz)} Hz`;
  }
  return `${hz.toFixed(2)} Hz`;
}

export function buildFpsOptions(
  display: DisplayInfo | undefined,
): Array<number> {
  if (!display) {
    return [60];
  }
  const nativeHz = Math.round(rateToHz(display.refresh_hz));
  const set = new Set<number>([nativeHz > 0 ? nativeHz : 60]);
  for (const r of display.supported_hz) {
    const rounded = Math.round(rateToHz(r));
    if (rounded >= 24 && rounded <= nativeHz) {
      set.add(rounded);
    }
  }
  for (const standard of [60, 120, 144, 165, 240]) {
    if (standard <= nativeHz) {
      set.add(standard);
    }
  }
  return [...set].sort((a, b) => b - a);
}

export function formatElapsedMs(ms: number): string {
  const totalSeconds = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(totalSeconds / 3600);
  const mins = Math.floor((totalSeconds % 3600) / 60);
  const secs = totalSeconds % 60;
  const mm = mins.toString().padStart(2, "0");
  const ss = secs.toString().padStart(2, "0");
  return hours > 0 ? `${hours}:${mm}:${ss}` : `${mm}:${ss}`;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) {
    return "0 B";
  }
  const gib = 1024 * 1024 * 1024;
  const mib = 1024 * 1024;
  if (bytes >= gib) {
    return `${(bytes / gib).toFixed(1)} GiB`;
  }
  return `${Math.round(bytes / mib)} MiB`;
}

export function formatDeliveredFps(fps: number): string {
  if (!Number.isFinite(fps) || fps < 0) {
    return "0.0 fps";
  }
  return `${fps.toFixed(1)} fps`;
}

export function formatLatencyMs(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) {
    return "0.0 ms";
  }
  return `${ms.toFixed(1)} ms`;
}

export function formatDropsLabel(drops: number): string {
  const safe = Number.isFinite(drops) && drops > 0 ? Math.floor(drops) : 0;
  return safe === 1 ? "1 drop" : `${safe} drops`;
}

export function formatDisplayName(
  display: Pick<DisplayInfo, "friendly_name" | "is_primary">,
): string {
  const trimmed = display.friendly_name.trim();
  const winDisplayMatch = trimmed.match(/^\\\\\.\\DISPLAY(\d+)$/i);
  if (winDisplayMatch) {
    return `Display ${winDisplayMatch[1]}`;
  }
  return trimmed || "Display";
}

export function resolveAudioDeviceLabel(
  devices: Array<AudioDeviceInfo>,
  selectedId: string | null,
): string {
  if (selectedId) {
    const matched = devices.find((d) => d.id === selectedId);
    return matched ? matched.name : "Disconnected device";
  }
  const defaultDev = devices.find((d) => d.is_default);
  return defaultDev ? `System Default (${defaultDev.name})` : "System Default";
}

export function normalizeRegionSelection(
  startCssX: number,
  startCssY: number,
  endCssX: number,
  endCssY: number,
  displayBounds: RectPx,
  dpiScale: number,
): RectPx | null {
  const scale = Number.isFinite(dpiScale) && dpiScale > 0 ? dpiScale : 1;
  const minCssX = Math.min(startCssX, endCssX);
  const maxCssX = Math.max(startCssX, endCssX);
  const minCssY = Math.min(startCssY, endCssY);
  const maxCssY = Math.max(startCssY, endCssY);

  const relLeft = Math.max(
    0,
    Math.min(displayBounds.width, Math.round(minCssX * scale)),
  );
  const relTop = Math.max(
    0,
    Math.min(displayBounds.height, Math.round(minCssY * scale)),
  );
  const relRight = Math.max(
    0,
    Math.min(displayBounds.width, Math.round(maxCssX * scale)),
  );
  const relBottom = Math.max(
    0,
    Math.min(displayBounds.height, Math.round(maxCssY * scale)),
  );

  let width = relRight - relLeft;
  let height = relBottom - relTop;

  width -= width % 2;
  height -= height % 2;

  if (width < 16 || height < 16) {
    return null;
  }

  return {
    x: displayBounds.x + relLeft,
    y: displayBounds.y + relTop,
    width,
    height,
  };
}

export function keyboardEventToHotkey(ev: {
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
  key: string;
  code?: string;
}): string | null {
  const mods: Array<string> = [];
  if (ev.ctrlKey) {
    mods.push("Ctrl");
  }
  if (ev.altKey) {
    mods.push("Alt");
  }
  if (ev.shiftKey) {
    mods.push("Shift");
  }
  if (ev.metaKey) {
    const plat =
      typeof navigator !== "undefined"
        ? `${navigator.platform ?? ""} ${navigator.userAgent ?? ""}`.toLowerCase()
        : "";
    if (plat.includes("mac")) {
      mods.push("Cmd");
    } else if (plat.includes("linux")) {
      mods.push("Super");
    } else {
      mods.push("Win");
    }
  }
  if (mods.length === 0) {
    return null;
  }

  const rawKey = ev.key;
  if (
    rawKey === "Control" ||
    rawKey === "Alt" ||
    rawKey === "Shift" ||
    rawKey === "Meta"
  ) {
    return null;
  }

  let main: string | null = null;
  if (ev.code?.startsWith("Key") && ev.code.length === 4) {
    main = ev.code.slice(3).toUpperCase();
  } else if (ev.code?.startsWith("Digit") && ev.code.length === 6) {
    main = ev.code.slice(5);
  } else if (rawKey === " " || ev.code === "Space") {
    main = "Space";
  } else if (/^F([1-9]|1[0-2])$/i.test(rawKey)) {
    main = rawKey.toUpperCase();
  } else if (/^[a-z0-9]$/i.test(rawKey)) {
    main = rawKey.toUpperCase();
  }

  if (!main) {
    return null;
  }
  return [...mods, main].join("+");
}

export interface CssRegionBox {
  left: number;
  top: number;
  width: number;
  height: number;
}

export type RegionResizeHandle =
  | "nw"
  | "n"
  | "ne"
  | "e"
  | "se"
  | "s"
  | "sw"
  | "w";

export function physicalRectToCssBox(
  rect: RectPx | null | undefined,
  displayBounds: RectPx,
  dpiScale: number,
): CssRegionBox | null {
  if (!rect || rect.width < 16 || rect.height < 16) {
    return null;
  }
  const relLeft = rect.x - displayBounds.x;
  const relTop = rect.y - displayBounds.y;
  if (
    relLeft < 0 ||
    relTop < 0 ||
    relLeft + rect.width > displayBounds.width ||
    relTop + rect.height > displayBounds.height
  ) {
    return null;
  }
  const scale = Number.isFinite(dpiScale) && dpiScale > 0 ? dpiScale : 1;
  return {
    left: relLeft / scale,
    top: relTop / scale,
    width: rect.width / scale,
    height: rect.height / scale,
  };
}

export function clampRegionBox(
  box: CssRegionBox,
  viewportW: number,
  viewportH: number,
  minSizeCss = 16,
): CssRegionBox {
  const maxW = Math.max(minSizeCss, viewportW);
  const maxH = Math.max(minSizeCss, viewportH);
  const width = Math.max(minSizeCss, Math.min(maxW, box.width));
  const height = Math.max(minSizeCss, Math.min(maxH, box.height));
  const left = Math.max(0, Math.min(maxW - width, box.left));
  const top = Math.max(0, Math.min(maxH - height, box.top));
  return { left, top, width, height };
}

export function moveRegionBox(
  origin: CssRegionBox,
  dx: number,
  dy: number,
  viewportW: number,
  viewportH: number,
): CssRegionBox {
  const maxW = Math.max(16, viewportW);
  const maxH = Math.max(16, viewportH);
  const width = Math.min(origin.width, maxW);
  const height = Math.min(origin.height, maxH);
  return {
    left: Math.max(0, Math.min(maxW - width, origin.left + dx)),
    top: Math.max(0, Math.min(maxH - height, origin.top + dy)),
    width,
    height,
  };
}

export function resizeRegionBox(
  origin: CssRegionBox,
  handle: RegionResizeHandle,
  dx: number,
  dy: number,
  viewportW: number,
  viewportH: number,
  minSizeCss = 16,
): CssRegionBox {
  const maxW = Math.max(minSizeCss, viewportW);
  const maxH = Math.max(minSizeCss, viewportH);
  let left = origin.left;
  let top = origin.top;
  let right = origin.left + origin.width;
  let bottom = origin.top + origin.height;

  if (handle.includes("w")) {
    left = Math.max(0, Math.min(right - minSizeCss, origin.left + dx));
  }
  if (handle.includes("e")) {
    right = Math.min(maxW, Math.max(left + minSizeCss, right + dx));
  }
  if (handle.includes("n")) {
    top = Math.max(0, Math.min(bottom - minSizeCss, origin.top + dy));
  }
  if (handle.includes("s")) {
    bottom = Math.min(maxH, Math.max(top + minSizeCss, bottom + dy));
  }

  return {
    left,
    top,
    width: right - left,
    height: bottom - top,
  };
}

export function computeRegionDimsPosition(
  box: CssRegionBox,
  viewportW: number,
  viewportH: number,
  badgeW = 112,
  badgeH = 26,
): { left: number; top: number } {
  const margin = 8;
  const gap = 8;
  const maxLeft = Math.max(margin, viewportW - badgeW - margin);
  const left = Math.max(margin, Math.min(maxLeft, Math.round(box.left)));

  if (box.top >= badgeH + gap + 6) {
    return { left, top: Math.round(box.top - badgeH - gap) };
  }
  if (box.width >= badgeW + 24 && box.height >= badgeH + 24) {
    return {
      left: Math.max(margin, Math.min(maxLeft, Math.round(box.left + 8))),
      top: Math.round(box.top + 8),
    };
  }
  const belowTop = Math.min(
    Math.max(margin, viewportH - badgeH - margin),
    Math.round(box.top + box.height + gap),
  );
  return { left, top: belowTop };
}

export function computeRegionToolbarPosition(
  box: CssRegionBox,
  viewportW: number,
  viewportH: number,
  toolbarW = 196,
  toolbarH = 36,
): { left: number; top: number } {
  const margin = 12;
  const gap = 10;
  const maxLeft = Math.max(margin, viewportW - toolbarW - margin);
  const centeredLeft = box.left + box.width / 2 - toolbarW / 2;
  const left = Math.max(margin, Math.min(maxLeft, Math.round(centeredLeft)));

  const belowTop = box.top + box.height + gap;
  const aboveTop = box.top - toolbarH - gap;
  let top: number;
  if (belowTop + toolbarH <= viewportH - margin) {
    top = belowTop;
  } else if (aboveTop >= margin) {
    top = aboveTop;
  } else {
    top = Math.max(margin, box.top + box.height - toolbarH - gap);
  }
  return { left, top: Math.round(top) };
}

export function adjustRegionBoxByKey(
  current: CssRegionBox | null,
  ev: { key: string; shiftKey?: boolean; altKey?: boolean },
  viewportCssW: number,
  viewportCssH: number,
): CssRegionBox | null {
  if (
    ev.key !== "ArrowLeft" &&
    ev.key !== "ArrowRight" &&
    ev.key !== "ArrowUp" &&
    ev.key !== "ArrowDown"
  ) {
    return null;
  }

  const maxW = Math.max(32, Math.round(viewportCssW));
  const maxH = Math.max(32, Math.round(viewportCssH));

  if (!current) {
    const width = Math.max(64, Math.min(Math.round(maxW * 0.6), maxW));
    const height = Math.max(64, Math.min(Math.round(maxH * 0.6), maxH));
    return {
      left: Math.round((maxW - width) / 2),
      top: Math.round((maxH - height) / 2),
      width,
      height,
    };
  }

  const step = ev.shiftKey ? 64 : 16;
  const dx =
    ev.key === "ArrowLeft" ? -step : ev.key === "ArrowRight" ? step : 0;
  const dy = ev.key === "ArrowUp" ? -step : ev.key === "ArrowDown" ? step : 0;

  let { left, top, width, height } = current;
  left = Math.max(0, Math.min(maxW - 32, Math.round(left)));
  top = Math.max(0, Math.min(maxH - 32, Math.round(top)));
  width = Math.max(32, Math.min(maxW - left, Math.round(width)));
  height = Math.max(32, Math.min(maxH - top, Math.round(height)));

  if (ev.altKey) {
    width = Math.max(32, Math.min(maxW - left, width + dx));
    height = Math.max(32, Math.min(maxH - top, height + dy));
  } else {
    left = Math.max(0, Math.min(maxW - width, left + dx));
    top = Math.max(0, Math.min(maxH - height, top + dy));
  }

  return { left, top, width, height };
}
