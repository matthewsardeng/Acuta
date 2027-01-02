import type {
  ShortcutCapEvent,
  ShortcutHudPosition,
  ShortcutHudSettings,
  WebcamSettings,
} from "./ipc";

export const DEFAULT_WEBCAM_SETTINGS: WebcamSettings = {
  enabled: true,
  video_path: null,
  start_offset_ms: 0,
  shape: "circle",
  pos_x: 0.88,
  pos_y: 0.84,
  size_ratio: 0.22,
  corner_radius_px: 18,
  mirror_x: true,
  crop_zoom: 1.0,
  border_width_px: 2,
  border_color: "#FFFFFF",
  shadow_opacity: 0.45,
  zoom_behavior: "shrink",
  shrink_scale: 0.65,
};

export const DEFAULT_SHORTCUT_HUD_SETTINGS: ShortcutHudSettings = {
  enabled: true,
  position: "bottom_center",
  font_size_px: 18,
  hold_ms: 1400,
  events: [],
};

export function formatModifierShortcut(input: {
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
  key: string;
}): string | null {
  const trimmed = input.key.trim();
  if (!trimmed) {
    return null;
  }
  const upper = trimmed.toUpperCase();
  if (
    upper === "CONTROL" ||
    upper === "CTRL" ||
    upper === "SHIFT" ||
    upper === "ALT" ||
    upper === "OPTION" ||
    upper === "META" ||
    upper === "SUPER" ||
    upper === "COMMAND" ||
    upper === "CMD"
  ) {
    return null;
  }
  const isEscape = upper === "ESCAPE" || upper === "ESC";
  const isFnKey =
    upper.startsWith("F") &&
    upper.length <= 3 &&
    /^\d+$/.test(upper.slice(1)) &&
    Number(upper.slice(1)) >= 1 &&
    Number(upper.slice(1)) <= 12;
  const hasPrimaryMod = input.ctrlKey || input.altKey || input.metaKey;
  if (!hasPrimaryMod && !isEscape && !isFnKey) {
    return null;
  }

  let displayKey = upper;
  if (isEscape) {
    displayKey = "Esc";
  } else if (isFnKey) {
    displayKey = upper;
  } else if (upper === " " || upper === "SPACE" || upper === "SPACEBAR") {
    displayKey = "Space";
  } else if (upper === "ENTER" || upper === "RETURN") {
    displayKey = "Enter";
  } else if (upper === "TAB") {
    displayKey = "Tab";
  } else if (upper === "BACKSPACE") {
    displayKey = "Backspace";
  } else if (upper === "DELETE") {
    displayKey = "Del";
  } else if (upper === "ARROWUP" || upper === "UP") {
    displayKey = "Up";
  } else if (upper === "ARROWDOWN" || upper === "DOWN") {
    displayKey = "Down";
  } else if (upper === "ARROWLEFT" || upper === "LEFT") {
    displayKey = "Left";
  } else if (upper === "ARROWRIGHT" || upper === "RIGHT") {
    displayKey = "Right";
  } else if (trimmed.length > 1) {
    displayKey = trimmed[0].toUpperCase() + trimmed.slice(1);
  }

  const parts: Array<string> = [];
  if (input.ctrlKey) {
    parts.push("Ctrl");
  }
  if (input.altKey) {
    parts.push("Alt");
  }
  if (input.metaKey) {
    parts.push("Meta");
  }
  if (input.shiftKey) {
    parts.push("Shift");
  }
  parts.push(displayKey);
  return parts.join("+");
}

export interface WebcamPipRect {
  x: number;
  y: number;
  width: number;
  height: number;
  radiusPx: number;
}

export function computeWebcamPipRect(
  webcam: WebcamSettings,
  outW: number,
  outH: number,
  zoomScale: number,
  centerNormX: number,
  centerNormY: number,
): WebcamPipRect | null {
  if (!webcam.enabled) {
    return null;
  }
  const safeW = Math.max(1, outW);
  const safeH = Math.max(1, outH);
  const shortEdge = Math.min(safeW, safeH);
  let diam =
    shortEdge * Math.min(0.45, Math.max(0.1, webcam.size_ratio || 0.22));
  let pxNorm = Math.min(1, Math.max(0, webcam.pos_x));
  const pyNorm = Math.min(1, Math.max(0, webcam.pos_y));
  const zoomT = Math.min(1, Math.max(0, (Math.max(1, zoomScale) - 1) / 0.5));

  if (webcam.zoom_behavior === "shrink") {
    const s = Math.min(1, Math.max(0.35, webcam.shrink_scale || 0.65));
    diam *= 1 + (s - 1) * zoomT;
  } else if (webcam.zoom_behavior === "dodge") {
    if (
      zoomT > 0.05 &&
      Math.abs(pxNorm - Math.min(1, Math.max(0, centerNormX))) < 0.35 &&
      Math.abs(pyNorm - Math.min(1, Math.max(0, centerNormY))) < 0.35
    ) {
      const targetX = 1 - pxNorm;
      pxNorm += (targetX - pxNorm) * zoomT;
    }
  }

  const pipH = Math.max(16, diam);
  const pipW =
    webcam.shape === "rounded_rect"
      ? Math.max(16, Math.min(safeW - 24, pipH * (4 / 3)))
      : pipH;
  const margin = Math.min(12, Math.min(safeW, safeH) * 0.05);
  const x = Math.min(
    Math.max(margin, safeW - pipW - margin),
    Math.max(margin, pxNorm * safeW - pipW * 0.5),
  );
  const y = Math.min(
    Math.max(margin, safeH - pipH - margin),
    Math.max(margin, pyNorm * safeH - pipH * 0.5),
  );
  const radiusPx =
    webcam.shape === "circle"
      ? Math.min(pipW, pipH) * 0.5
      : webcam.shape === "rounded_rect"
        ? Math.min(
            Math.min(pipW, pipH) * 0.5,
            Math.max(0, webcam.corner_radius_px),
          )
        : Math.min(6, Math.min(pipW, pipH) * 0.2);

  return { x, y, width: pipW, height: pipH, radiusPx };
}

export function activeShortcutCapsAtUs(
  hud: ShortcutHudSettings | undefined,
  timeUs: number,
): Array<{ event: ShortcutCapEvent; opacity: number }> {
  if (!hud?.enabled || hud.events.length === 0) {
    return [];
  }
  const active: Array<{ event: ShortcutCapEvent; opacity: number }> = [];
  for (const ev of hud.events) {
    if (!ev.label.trim()) {
      continue;
    }
    const durUs = Math.max(200, ev.duration_ms || hud.hold_ms || 1400) * 1000;
    const endUs = ev.t_us + durUs;
    if (ev.t_us <= timeUs && timeUs <= endUs) {
      const fadeIn = Math.min(1, Math.max(0, (timeUs - ev.t_us) / 120_000));
      const fadeOut = Math.min(1, Math.max(0, (endUs - timeUs) / 180_000));
      active.push({ event: ev, opacity: Math.min(fadeIn, fadeOut) });
    }
  }
  return active.slice(-1);
}

export function resolveShortcutBadgePositions(
  position: ShortcutHudPosition,
  outW: number,
  outH: number,
): { x: number; y: number } {
  switch (position) {
    case "bottom_left":
      return { x: outW * 0.16, y: outH * 0.9 };
    case "bottom_right":
      return { x: outW * 0.84, y: outH * 0.9 };
    case "top_center":
      return { x: outW * 0.5, y: outH * 0.1 };
    default:
      return { x: outW * 0.5, y: outH * 0.9 };
  }
}

export function createDefaultShortcutCap(
  id: string,
  playheadUs: number,
  label: string,
  durationMs = 1400,
): ShortcutCapEvent {
  return {
    id,
    t_us: Math.max(0, Math.round(playheadUs)),
    duration_ms: Math.max(250, Math.round(durationMs)),
    label: label.trim(),
  };
}
