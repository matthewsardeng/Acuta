import { describe, expect, it } from "vitest";
import {
  assessExportResolutionPresets,
  clampZoomScaleToLossless,
  computeCroppedLosslessZoomLimit,
  computeLosslessZoomLimit,
  exceedsLosslessZoom,
  formatLosslessZoom,
  getMaxProjectZoomScale,
  resolveAspectDimensions,
} from "./zoom";

describe("lossless zoom limit", () => {
  it("computes Z_max along the limiting axis", () => {
    expect(computeLosslessZoomLimit(3840, 2160, 1920, 1080)).toBeCloseTo(2.0);
    expect(computeLosslessZoomLimit(2560, 1440, 1920, 1080)).toBeCloseTo(4 / 3);
    expect(computeLosslessZoomLimit(1920, 1080, 1920, 1080)).toBeCloseTo(1.0);
  });

  it("formats inspector label cleanly", () => {
    expect(formatLosslessZoom(3840, 2160, 1920, 1080)).toBe(
      "Sharp up to 2.00x",
    );
    expect(formatLosslessZoom(2560, 1440, 1920, 1080)).toBe(
      "Sharp up to 1.33x",
    );
  });

  it("flags segments exceeding Z_max and clamps default zoom unless upscaling is opted in", () => {
    const zMax1440p = computeLosslessZoomLimit(2560, 1440, 1920, 1080);
    expect(exceedsLosslessZoom(1.33, zMax1440p)).toBe(false);
    expect(exceedsLosslessZoom(1.5, zMax1440p)).toBe(true);

    expect(clampZoomScaleToLossless(1.75, zMax1440p, false)).toBeCloseTo(
      zMax1440p,
    );
    expect(clampZoomScaleToLossless(1.75, zMax1440p, true)).toBeCloseTo(1.75);
    expect(clampZoomScaleToLossless(0.5, zMax1440p, false)).toBe(1.0);
  });

  it("assesses Z_max per output resolution preset and recommends the highest lossless size", () => {
    expect(getMaxProjectZoomScale([])).toBe(1.0);
    expect(getMaxProjectZoomScale([{ scale: 1.4 }, { scale: 1.8 }])).toBe(1.8);

    const from4k = assessExportResolutionPresets(3840, 2160, 1.8);
    expect(from4k.map((p) => p.id)).toEqual(["720p", "1080p", "1440p", "4k"]);
    const rec4k = from4k.find((p) => p.recommended);
    expect(rec4k?.id).toBe("1080p");
    expect(rec4k?.zMax).toBeCloseTo(2.0);
    expect(rec4k?.keepsZoomLossless).toBe(true);

    const from4kNoZoom = assessExportResolutionPresets(3840, 2160, 1.0);
    expect(from4kNoZoom.find((p) => p.recommended)?.id).toBe("4k");

    const from1440 = assessExportResolutionPresets(2560, 1440, 1.3);
    expect(from1440.find((p) => p.recommended)?.id).toBe("1080p");

    const from1440HighZoom = assessExportResolutionPresets(2560, 1440, 1.8);
    expect(from1440HighZoom.find((p) => p.recommended)?.id).toBe("720p");
  });

  it("resolves aspect ratio presets and scales Z_max for source crop", () => {
    expect(resolveAspectDimensions("auto", 1920, 1080)).toEqual({
      width: 1920,
      height: 1080,
    });
    expect(resolveAspectDimensions("ratio_16x9", 1920, 1080)).toEqual({
      width: 1920,
      height: 1080,
    });
    expect(resolveAspectDimensions("ratio_9x16", 1920, 1080)).toEqual({
      width: 1080,
      height: 1920,
    });
    expect(resolveAspectDimensions("ratio_1x1", 1920, 1080)).toEqual({
      width: 1080,
      height: 1080,
    });
    expect(resolveAspectDimensions("ratio_4x5", 1920, 1080)).toEqual({
      width: 1080,
      height: 1350,
    });
    expect(resolveAspectDimensions("ratio_4x3", 1920, 1080)).toEqual({
      width: 1440,
      height: 1080,
    });

    const zCrop = computeCroppedLosslessZoomLimit(
      3840,
      2160,
      { left: 0.25, top: 0.1, right: 0.25, bottom: 0.1 },
      1920,
      1080,
    );
    expect(zCrop).toBeCloseTo(1.0, 4);
  });
});
