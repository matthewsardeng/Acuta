import { describe, expect, it } from "vitest";
import {
  DEFAULT_SHORTCUT_HUD_SETTINGS,
  DEFAULT_WEBCAM_SETTINGS,
  activeShortcutCapsAtUs,
  computeWebcamPipRect,
  formatModifierShortcut,
  resolveShortcutBadgePositions,
} from "./webcamShortcutModel";

describe("webcamShortcutModel", () => {
  it("blocks plain typing and bare shift characters while formatting shortcuts", () => {
    expect(
      formatModifierShortcut({
        ctrlKey: false,
        altKey: false,
        shiftKey: false,
        metaKey: false,
        key: "a",
      }),
    ).toBeNull();
    expect(
      formatModifierShortcut({
        ctrlKey: false,
        altKey: false,
        shiftKey: true,
        metaKey: false,
        key: "A",
      }),
    ).toBeNull();
    expect(
      formatModifierShortcut({
        ctrlKey: true,
        altKey: false,
        shiftKey: false,
        metaKey: false,
        key: "Control",
      }),
    ).toBeNull();
    expect(
      formatModifierShortcut({
        ctrlKey: true,
        altKey: false,
        shiftKey: true,
        metaKey: false,
        key: "p",
      }),
    ).toBe("Ctrl+Shift+P");
    expect(
      formatModifierShortcut({
        ctrlKey: false,
        altKey: false,
        shiftKey: false,
        metaKey: true,
        key: "k",
      }),
    ).toBe("Meta+K");
    expect(
      formatModifierShortcut({
        ctrlKey: false,
        altKey: false,
        shiftKey: false,
        metaKey: false,
        key: "Escape",
      }),
    ).toBe("Esc");
    expect(
      formatModifierShortcut({
        ctrlKey: false,
        altKey: false,
        shiftKey: false,
        metaKey: false,
        key: "F10",
      }),
    ).toBe("F10");
  });

  it("shrinks and dodges webcam PiP rect when zooming", () => {
    const r1 = computeWebcamPipRect(
      DEFAULT_WEBCAM_SETTINGS,
      1920,
      1080,
      1.0,
      0.5,
      0.5,
    );
    const r2 = computeWebcamPipRect(
      DEFAULT_WEBCAM_SETTINGS,
      1920,
      1080,
      2.0,
      0.5,
      0.5,
    );
    expect(r1).not.toBeNull();
    expect(r2).not.toBeNull();
    if (r1 && r2) {
      expect(r2.width).toBeLessThan(r1.width * 0.7);
    }

    const rDodge = computeWebcamPipRect(
      { ...DEFAULT_WEBCAM_SETTINGS, zoom_behavior: "dodge" },
      1920,
      1080,
      2.0,
      0.86,
      0.82,
    );
    expect(rDodge).not.toBeNull();
    if (rDodge) {
      expect(rDodge.x).toBeLessThan(400);
    }
  });

  it("fades and positions active shortcut cap badges", () => {
    const hud = {
      ...DEFAULT_SHORTCUT_HUD_SETTINGS,
      events: [
        { id: "sc1", t_us: 1_000_000, duration_ms: 1400, label: "Ctrl+K" },
      ],
    };
    expect(activeShortcutCapsAtUs(hud, 500_000)).toEqual([]);
    const mid = activeShortcutCapsAtUs(hud, 1_500_000);
    expect(mid.length).toBe(1);
    expect(mid[0].opacity).toBeCloseTo(1.0, 4);
    const edge = activeShortcutCapsAtUs(hud, 1_030_000);
    expect(edge[0].opacity).toBeLessThan(0.5);

    expect(resolveShortcutBadgePositions("top_center", 1000, 500).y).toBe(50);
    expect(resolveShortcutBadgePositions("bottom_left", 1000, 500).x).toBe(160);
  });
});
