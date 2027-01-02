import { describe, expect, it } from "vitest";
import appCss from "../App.css?raw";
import captureBarSrc from "../components/CaptureBar.tsx?raw";
import captureNoticesSrc from "../components/capture/CaptureNotices.tsx?raw";
import capturePopoversSrc from "../components/capture/CapturePopovers.tsx?raw";
import captureSessionSrc from "../components/capture/createCaptureSession.ts?raw";
import contextualInspectorSrc from "../components/ContextualInspector.tsx?raw";
import editorShellSrc from "../components/EditorShell.tsx?raw";
import exportDialogSrc from "../components/ExportDialog.tsx?raw";
import recordingPillSrc from "../components/RecordingPill.tsx?raw";
import regionOverlaySrc from "../components/RegionOverlay.tsx?raw";
import telemetryDebugSrc from "../components/TelemetryDebugViewer.tsx?raw";
import timelineSrc from "../components/Timeline.tsx?raw";
import { ICON_NAMES } from "../components/icons/Icons";
import iconsCss from "../components/icons/icons.css?raw";
import tokensCss from "./tokens.css?raw";

interface Rgba {
  r: number;
  g: number;
  b: number;
  a: number;
}

function parseBlockTokens(
  css: string,
  selectorRegex: RegExp,
): Map<string, string> {
  const map = new Map<string, string>();
  const match = css.match(selectorRegex);
  if (!match) {
    return map;
  }
  for (const entry of match[1].matchAll(/(--[a-z0-9-]+)\s*:\s*([^;]+);/gi)) {
    map.set(entry[1].trim(), entry[2].trim());
  }
  return map;
}

function parseTokens(css: string): Map<string, string> {
  return parseBlockTokens(css, /:root\s*\{([^}]*)\}/);
}

function parseColor(value: string): Rgba {
  const hex = value.match(/^#([0-9a-f]{6})$/i);
  if (hex) {
    const n = Number.parseInt(hex[1], 16);
    return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255, a: 1 };
  }
  const rgba = value.match(
    /^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*([0-9.]+)\s*)?\)$/i,
  );
  if (rgba) {
    return {
      r: Number(rgba[1]),
      g: Number(rgba[2]),
      b: Number(rgba[3]),
      a: rgba[4] !== undefined ? Number(rgba[4]) : 1,
    };
  }
  throw new Error(`Unsupported color token format: ${value}`);
}

function compositeOver(fg: Rgba, bg: Rgba): Rgba {
  const a = fg.a;
  return {
    r: fg.r * a + bg.r * (1 - a),
    g: fg.g * a + bg.g * (1 - a),
    b: fg.b * a + bg.b * (1 - a),
    a: 1,
  };
}

function relativeLuminance(c: Rgba): number {
  const linear = [c.r, c.g, c.b].map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2];
}

function contrastRatio(fg: Rgba, bg: Rgba): number {
  const l1 = relativeLuminance(fg);
  const l2 = relativeLuminance(bg);
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
}

describe("Design System Tokens & WCAG AA Contrast Audit", () => {
  const tokens = parseTokens(tokensCss);

  it("defines Segoe UI Variable and strict 4/8 px spacing grid", () => {
    expect(tokens.get("--font-sans")).toContain("Segoe UI Variable");
    expect(tokens.get("--space-1")).toBe("4px");
    expect(tokens.get("--space-2")).toBe("8px");
    expect(tokens.get("--space-3")).toBe("12px");
    expect(tokens.get("--space-4")).toBe("16px");
    expect(tokens.get("--space-5")).toBe("20px");
    expect(tokens.get("--space-6")).toBe("24px");
    expect(tokens.get("--space-8")).toBe("32px");
  });

  it("meets WCAG 2.1 AA contrast (>= 4.5:1) on all text/surface pairs", () => {
    const fallbackBg = parseColor(tokens.get("--surface-fallback") ?? "");
    const micaWorstBg = parseColor("#222226");
    const whiteWallpaperBg = parseColor("#ffffff");
    const darkBackdrops = [fallbackBg, micaWorstBg];
    const backdrops = [fallbackBg, micaWorstBg, whiteWallpaperBg];

    const glass = parseColor(tokens.get("--surface-glass") ?? "");
    const glassElevated = parseColor(
      tokens.get("--surface-glass-elevated") ?? "",
    );
    const controlHover = parseColor(
      tokens.get("--surface-control-hover") ?? "",
    );
    const controlActive = parseColor(
      tokens.get("--surface-control-active") ?? "",
    );

    const textPrimary = parseColor(tokens.get("--text-primary") ?? "");
    const textSecondary = parseColor(tokens.get("--text-secondary") ?? "");
    const textMuted = parseColor(tokens.get("--text-muted") ?? "");
    const textOnAccent = parseColor(tokens.get("--text-on-accent") ?? "");
    const accentFg = parseColor(tokens.get("--accent-record-fg") ?? "");

    for (const backdrop of darkBackdrops) {
      expect(contrastRatio(textPrimary, backdrop)).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(textSecondary, backdrop)).toBeGreaterThanOrEqual(
        4.5,
      );
      expect(contrastRatio(textMuted, backdrop)).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(accentFg, backdrop)).toBeGreaterThanOrEqual(4.5);
    }

    for (const backdrop of backdrops) {
      const glassSurface = compositeOver(glass, backdrop);
      const elevatedSurface = compositeOver(glassElevated, backdrop);
      const hoverSurface = compositeOver(controlHover, glassSurface);
      const activeSurface = compositeOver(controlActive, glassSurface);

      for (const surface of [
        glassSurface,
        elevatedSurface,
        hoverSurface,
        activeSurface,
      ]) {
        expect(contrastRatio(textPrimary, surface)).toBeGreaterThanOrEqual(4.5);
        expect(contrastRatio(textSecondary, surface)).toBeGreaterThanOrEqual(
          4.5,
        );
      }

      expect(contrastRatio(textMuted, glassSurface)).toBeGreaterThanOrEqual(
        4.5,
      );

      expect(contrastRatio(accentFg, glassSurface)).toBeGreaterThanOrEqual(4.5);
    }

    for (const accentToken of [
      "--accent-record",
      "--accent-record-hover",
      "--accent-record-active",
    ]) {
      const fill = parseColor(tokens.get(accentToken) ?? "");
      expect(contrastRatio(textOnAccent, fill)).toBeGreaterThanOrEqual(4.5);
    }

    const recordFill = parseColor(tokens.get("--accent-record") ?? "");
    expect(contrastRatio(recordFill, fallbackBg)).toBeGreaterThanOrEqual(3.0);
    expect(
      contrastRatio(recordFill, compositeOver(glass, fallbackBg)),
    ).toBeGreaterThanOrEqual(3.0);

    const grey50 = parseColor(tokens.get("--grey-50") ?? "");
    const grey100 = parseColor(tokens.get("--grey-100") ?? "");
    const grey950 = parseColor(tokens.get("--grey-950") ?? "");
    expect(contrastRatio(grey950, grey100)).toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(grey950, grey50)).toBeGreaterThanOrEqual(4.5);

    const accentSubtle = parseColor(tokens.get("--accent-record-subtle") ?? "");
    const grey800 = parseColor(tokens.get("--grey-800") ?? "");
    const grey850 = parseColor(tokens.get("--grey-850") ?? "");
    const grey900 = parseColor(tokens.get("--grey-900") ?? "");
    for (const surface of [grey800, grey850, grey900]) {
      expect(contrastRatio(textPrimary, surface)).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(textSecondary, surface)).toBeGreaterThanOrEqual(4.5);
    }
    for (const backdrop of backdrops) {
      const glassSurface = compositeOver(glass, backdrop);
      const elevatedSurface = compositeOver(glassElevated, backdrop);
      const hoverSurface = compositeOver(controlHover, glassSurface);
      const accentOverGlass = compositeOver(accentSubtle, glassSurface);
      const accentOverElevated = compositeOver(accentSubtle, elevatedSurface);
      const activeOverElevated = compositeOver(controlActive, elevatedSurface);

      expect(
        contrastRatio(textPrimary, accentOverGlass),
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrastRatio(textSecondary, accentOverGlass),
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrastRatio(textPrimary, accentOverElevated),
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrastRatio(textSecondary, accentOverElevated),
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrastRatio(textPrimary, activeOverElevated),
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrastRatio(textSecondary, activeOverElevated),
      ).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(accentFg, elevatedSurface)).toBeGreaterThanOrEqual(
        4.5,
      );
      expect(contrastRatio(textMuted, elevatedSurface)).toBeGreaterThanOrEqual(
        4.5,
      );
      expect(contrastRatio(textMuted, hoverSurface)).toBeGreaterThanOrEqual(
        4.5,
      );
    }
  });

  it("meets WCAG 2.1 AA contrast (>= 4.5:1) on light theme text/surface pairs", () => {
    const light = parseBlockTokens(
      tokensCss,
      /:root\[data-theme="light"\]\s*\{([^}]*)\}/,
    );
    expect(light.get("color-scheme")).toBeUndefined();
    const fallbackBg = parseColor(light.get("--surface-fallback") ?? "");
    const glass = parseColor(light.get("--surface-glass") ?? "");
    const glassElevated = parseColor(
      light.get("--surface-glass-elevated") ?? "",
    );
    const controlHover = parseColor(light.get("--surface-control-hover") ?? "");
    const controlActive = parseColor(
      light.get("--surface-control-active") ?? "",
    );
    const textPrimary = parseColor(light.get("--text-primary") ?? "");
    const textSecondary = parseColor(light.get("--text-secondary") ?? "");
    const textMuted = parseColor(light.get("--text-muted") ?? "");
    const textOnAccent = parseColor(light.get("--text-on-accent") ?? "");
    const accentFg = parseColor(light.get("--accent-record-fg") ?? "");

    for (const backdrop of [fallbackBg, parseColor("#ffffff")]) {
      const glassSurface = compositeOver(glass, backdrop);
      const elevatedSurface = compositeOver(glassElevated, backdrop);
      const hoverSurface = compositeOver(controlHover, glassSurface);
      const activeSurface = compositeOver(controlActive, glassSurface);
      for (const surface of [
        glassSurface,
        elevatedSurface,
        hoverSurface,
        activeSurface,
      ]) {
        expect(contrastRatio(textPrimary, surface)).toBeGreaterThanOrEqual(4.5);
        expect(contrastRatio(textSecondary, surface)).toBeGreaterThanOrEqual(
          4.5,
        );
      }
      expect(contrastRatio(textMuted, glassSurface)).toBeGreaterThanOrEqual(
        4.5,
      );
      expect(contrastRatio(accentFg, glassSurface)).toBeGreaterThanOrEqual(4.5);
    }

    for (const accentToken of [
      "--accent-record",
      "--accent-record-hover",
      "--accent-record-active",
    ]) {
      const fill = parseColor(light.get(accentToken) ?? "");
      expect(contrastRatio(textOnAccent, fill)).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("keeps all CSS transition/animation durations <= 180 ms and respects prefers-reduced-motion", () => {
    for (const css of [tokensCss, iconsCss, appCss]) {
      for (const match of css.matchAll(/(\d+(?:\.\d+)?)(ms|s)\b/g)) {
        const value = Number(match[1]);
        const unit = match[2];
        const ms = unit === "s" ? value * 1000 : value;
        expect(ms).toBeLessThanOrEqual(180);
      }
    }
    expect(tokensCss).toContain("@media (prefers-reduced-motion: reduce)");
    expect(tokensCss).toContain("scroll-behavior: auto !important;");
    expect(iconsCss).toContain("@media (prefers-reduced-motion: reduce)");
  });

  it("enforces high-contrast focus rings and zero unstyled inputs (M5.3)", () => {
    expect(tokensCss).toContain("outline: 2px solid transparent;");
    expect(tokensCss).toContain("box-shadow: var(--focus-ring);");
    expect(tokensCss).toContain(".sr-only");
    expect(exportDialogSrc).not.toContain("inspector-select");
    expect(appCss).toMatch(
      /\.export-filename-input\s*\{[^}]*background:\s*var\(--grey-900\)/,
    );
    expect(appCss).toContain('input[type="file"]::file-selector-button');
    expect(appCss).not.toContain("accent-color: var(--accent-record)");
    expect(appCss).toContain('.bar-chip[aria-pressed="true"]');
    expect(appCss).toContain(".bar-chip--export");
    expect(appCss).toContain("overscroll-behavior: contain");
    expect(appCss).toMatch(/\.export-dialog\s*\{[\s\S]*@starting-style/);
  });

  it("passes M5.3 keyboard workflow and ARIA invariants across all UI surfaces", () => {
    expect(recordingPillSrc).toContain('role="timer"');
    expect(recordingPillSrc).toContain('aria-live="off"');
    expect(recordingPillSrc).toContain('<output class="sr-only"');

    expect(exportDialogSrc).toContain('e.key === "Tab"');
    expect(exportDialogSrc).toContain("prevFocus.focus()");
    expect(exportDialogSrc).toContain("<output");

    expect(editorShellSrc).toMatch(/keyboardDisabled=\{showExportDialog\(\)/);
    expect(editorShellSrc).toContain('key === "e"');
    expect(editorShellSrc).toContain('<h1 class="editor-toolbar__title">');
    expect(editorShellSrc).toContain('role="alert"');
    expect(editorShellSrc).toContain("<output");

    const captureSurfaceSrc = [
      captureBarSrc,
      captureSessionSrc,
      capturePopoversSrc,
      captureNoticesSrc,
    ].join("\n");
    expect(captureSurfaceSrc).toContain("onPopoverKeyDown");
    expect(captureSurfaceSrc).toContain("closePopover(true)");
    expect(captureSurfaceSrc).toContain('aria-haspopup="listbox"');
    expect(captureSurfaceSrc).toContain('<h1 class="sr-only">');
    expect(captureSurfaceSrc).toContain("open_windows_mic_settings");
    expect(captureSurfaceSrc).toContain("dismiss_first_run_guidance");

    expect(regionOverlaySrc).toContain("adjustRegionBoxByKey");
    expect(regionOverlaySrc).toContain(
      "!(ev.target instanceof HTMLButtonElement)",
    );

    expect(timelineSrc).toContain("shouldIgnoreTimelineGlobalKey");
    expect(timelineSrc).toContain("aria-label={`Zoom ");

    expect(contextualInspectorSrc).toContain(
      "aria-expanded={showAdvancedSpring()}",
    );
    expect(telemetryDebugSrc).toContain('<h1 class="debug-viewer__title">');
    expect(telemetryDebugSrc).toContain(
      "aria-pressed={playbackRate() === rate}",
    );
    expect(telemetryDebugSrc).toContain('tag === "BUTTON"');
    expect(captureBarSrc).toContain("regionBtnRef?.focus()");
  });

  it("enforces visual restraint rules (zero gradients or decorative drop shadows)", () => {
    for (const css of [tokensCss, appCss]) {
      expect(css).not.toMatch(
        /linear-gradient|radial-gradient|conic-gradient/i,
      );
      expect(css).not.toMatch(/drop-shadow\(/i);
    }
  });
});

describe("Micro-Animated Inline SVG Icons", () => {
  it("exports all 17 M0.2 + M3.8 icons with matching CSS micro-animations", () => {
    const expected = [
      "cut",
      "display",
      "export",
      "magnet",
      "mic",
      "pause",
      "play",
      "record",
      "redo",
      "region",
      "speaker",
      "stop",
      "trim",
      "undo",
      "window",
      "zoom-in",
      "zoom-out",
    ];
    expect([...ICON_NAMES].sort()).toEqual(expected);
    for (const name of expected) {
      expect(iconsCss).toContain(`.rec-icon--${name}`);
    }
  });
});
