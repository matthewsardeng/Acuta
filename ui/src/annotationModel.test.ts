import { describe, expect, it } from "vitest";
import {
  MAX_ANNOTATIONS,
  MAX_PRIVACY_MASKS,
  activeAnnotationsAtUs,
  activePrivacyMasksAtUs,
  buildTimelineContextMenuItems,
  createDefaultAnnotation,
  createDefaultPrivacyMask,
} from "./annotationModel";

describe("annotationModel", () => {
  it("filters and caps active privacy masks by timestamp", () => {
    const masks = Array.from({ length: 6 }, (_, i) => ({
      ...createDefaultPrivacyMask(`m-${i}`, 0, 10_000_000),
      start_us: 1_000_000,
      end_us: 4_000_000,
    }));
    expect(activePrivacyMasksAtUs(masks, 500_000)).toEqual([]);
    const active = activePrivacyMasksAtUs(masks, 2_000_000);
    expect(active.length).toBe(MAX_PRIVACY_MASKS);
  });

  it("filters and caps active annotations by timestamp", () => {
    const annots = Array.from({ length: 5 }, (_, i) => ({
      ...createDefaultAnnotation(`a-${i}`, 0, 10_000_000),
      start_us: 2_000_000,
      end_us: 5_000_000,
    }));
    expect(activeAnnotationsAtUs(annots, 1_000_000)).toEqual([]);
    expect(activeAnnotationsAtUs(annots, 3_000_000).length).toBe(
      MAX_ANNOTATIONS,
    );
  });

  it("clamps default overlays within clip duration", () => {
    const mask = createDefaultPrivacyMask("m1", 9_900_000, 10_000_000);
    expect(mask.end_us).toBeLessThanOrEqual(10_000_000);
    expect(mask.end_us).toBeGreaterThan(mask.start_us);

    const annot = createDefaultAnnotation("a1", 9_900_000, 10_000_000);
    expect(annot.end_us).toBeLessThanOrEqual(10_000_000);
    expect(annot.end_us).toBeGreaterThan(annot.start_us);
  });

  it("builds context menu actions for every timeline item kind", () => {
    expect(
      buildTimelineContextMenuItems({ kind: "track", timeUs: 0 }).map(
        (i) => i.id,
      ),
    ).toContain("add_mask");
    expect(
      buildTimelineContextMenuItems({ kind: "zoom_segment", id: "z1" }).some(
        (i) => i.destructive,
      ),
    ).toBe(true);
    expect(
      buildTimelineContextMenuItems({ kind: "speed_segment", id: "s1" }).some(
        (i) => i.id === "speed_2x",
      ),
    ).toBe(true);
    expect(
      buildTimelineContextMenuItems({ kind: "privacy_mask", id: "m1" }).some(
        (i) => i.id === "mask_blur",
      ),
    ).toBe(true);
    expect(
      buildTimelineContextMenuItems({ kind: "annotation", id: "a1" }).some(
        (i) => i.id === "duplicate",
      ),
    ).toBe(true);
  });
});
