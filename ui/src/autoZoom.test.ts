import { NATIVE_CAMERA_PARITY } from "virtual:motion-core-camera-parity";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import {
  CommandStack,
  createSyntheticEditorWorkspace,
  mergeRegeneratedAutoSegments,
  regenerateAutoZoomCommand,
  updateZoomSegmentCommand,
} from "./editorModel";
import type { AutoZoomSettings, ZoomSegment } from "./ipc";
import { DEFAULT_CURSOR_BAKE_CONFIG, MotionCoreWasm } from "./motionCoreWasm";
import type { AutoZoomTriggerEvent, CursorBakeInput } from "./motionCoreWasm";

function buildGoldenFixture() {
  const durationMs = 12_000;
  const sourceDims = { width: 2560, height: 1440 };
  const exportDims = { width: 1920, height: 1080 };
  const cursorX = new Float32Array(durationMs);
  const cursorY = new Float32Array(durationMs);
  for (let ms = 0; ms < durationMs; ms += 1) {
    const t = Math.fround(ms * Math.fround(0.001));
    cursorX[ms] =
      ms < 3500
        ? Math.fround(420.0 + Math.fround(ms * Math.fround(0.08)))
        : ms < 7500
          ? Math.fround(1840.0 + Math.fround(Math.fround(t - 3.5) * 40.0))
          : Math.fround(2480.0 - Math.fround(Math.fround(t - 7.5) * 60.0));
    cursorY[ms] =
      ms < 3500
        ? Math.fround(300.0 + Math.fround(ms * Math.fround(0.03)))
        : ms < 7500
          ? 920.0
          : 1380.0;
  }

  const triggers: Array<AutoZoomTriggerEvent> = [
    { tUs: 1_000_000, kind: "click", x: 500, y: 330 },
    { tUs: 1_600_000, kind: "click", x: 560, y: 350 },
    {
      tUs: 5_000_000,
      kind: "focus",
      x: 1870,
      y: 902,
      rectX: 1760,
      rectY: 880,
      rectW: 220,
      rectH: 44,
    },
    {
      tUs: 8_500_000,
      kind: "caret",
      x: 2422,
      y: 1351,
      rectX: 2420,
      rectY: 1340,
      rectW: 4,
      rectH: 22,
    },
    {
      tUs: 9_100_000,
      kind: "caret",
      x: 2438,
      y: 1351,
      rectX: 2436,
      rectY: 1340,
      rectW: 4,
      rectH: 22,
    },
  ];

  const existingSegments: Array<ZoomSegment> = [
    {
      id: "auto_old_stale",
      origin: "auto",
      edited: false,
      start_us: 500_000,
      end_us: 2_000_000,
      scale: 1.2,
      target: { kind: "follow_cursor", dead_zone: 48 },
      ease_in: { duration_ms: 350, curve: "ease_in_out" },
      ease_out: { duration_ms: 350, curve: "ease_in_out" },
    },
    {
      id: "auto_edited_keep",
      origin: "auto",
      edited: true,
      start_us: 4_800_000,
      end_us: 6_200_000,
      scale: 1.75,
      target: {
        kind: "fixed_rect",
        rect: { x: 1700, y: 850, width: 240, height: 60 },
      },
      ease_in: { duration_ms: 250, curve: "spring" },
      ease_out: { duration_ms: 400, curve: "cubic_out" },
    },
    {
      id: "manual_hero",
      origin: "manual",
      edited: false,
      start_us: 10_200_000,
      end_us: 11_600_000,
      scale: 2.0,
      target: { kind: "follow_cursor", dead_zone: 32 },
      ease_in: { duration_ms: 300, curve: "ease_in_out" },
      ease_out: { duration_ms: 300, curve: "ease_out" },
    },
  ];

  return {
    durationMs,
    durationUs: durationMs * 1000,
    sourceDims,
    exportDims,
    cursorX,
    cursorY,
    triggers,
    existingSegments,
  };
}

describe("M3.5 Auto-Zoom & Camera Engine (native == WASM parity & ownership)", () => {
  let wasm: MotionCoreWasm;

  beforeAll(async () => {
    wasm = await MotionCoreWasm.instantiate();
  });

  afterAll(() => {
    wasm.dispose();
  });

  it("matches native x86_64 Rust bit-for-bit across all 4 golden auto-zoom & camera scenarios", () => {
    const fixture = buildGoldenFixture();
    const scenarios: Array<{ name: string; auto: AutoZoomSettings }> = [
      {
        name: "golden_1440p_clamped_ease_in_out",
        auto: {
          enabled: true,
          triggers: { click: true, focus: true, caret: true },
          scale: 1.8,
          hold_ms: 1200,
          min_gap_ms: 600,
          ease_in: { duration_ms: 350, curve: "ease_in_out" },
          ease_out: { duration_ms: 350, curve: "ease_in_out" },
          allow_upscaling: false,
        },
      },
      {
        name: "golden_1440p_upscale_spring",
        auto: {
          enabled: true,
          triggers: { click: true, focus: true, caret: true },
          scale: 1.8,
          hold_ms: 900,
          min_gap_ms: 400,
          ease_in: { duration_ms: 300, curve: "spring" },
          ease_out: { duration_ms: 400, curve: "cubic_out" },
          allow_upscaling: true,
        },
      },
      {
        name: "golden_linear_ease_in_ease_out",
        auto: {
          enabled: true,
          triggers: { click: true, focus: true, caret: true },
          scale: 1.5,
          hold_ms: 1200,
          min_gap_ms: 600,
          ease_in: { duration_ms: 250, curve: "ease_in" },
          ease_out: { duration_ms: 250, curve: "ease_out" },
          allow_upscaling: true,
        },
      },
      {
        name: "golden_clicks_only_linear",
        auto: {
          enabled: true,
          triggers: { click: true, focus: false, caret: false },
          scale: 1.6,
          hold_ms: 1200,
          min_gap_ms: 600,
          ease_in: { duration_ms: 200, curve: "linear" },
          ease_out: { duration_ms: 200, curve: "linear" },
          allow_upscaling: true,
        },
      },
    ];

    expect(NATIVE_CAMERA_PARITY).toHaveLength(scenarios.length);

    for (let i = 0; i < scenarios.length; i += 1) {
      const scenario = scenarios[i];
      const native = NATIVE_CAMERA_PARITY[i];
      expect(native.name).toBe(scenario.name);

      const generatedAuto = wasm.generateAutoZoomSegments(
        fixture.triggers,
        fixture.existingSegments,
        fixture.durationUs,
        scenario.auto,
        fixture.sourceDims,
        fixture.exportDims,
      );
      const merged = mergeRegeneratedAutoSegments(
        fixture.existingSegments,
        generatedAuto,
      );

      expect(merged.length, `${scenario.name} segment count`).toBe(
        native.segments.length,
      );
      for (let s = 0; s < merged.length; s += 1) {
        expect(merged[s].id).toBe(native.segments[s].id);
        expect(merged[s].origin).toBe(native.segments[s].origin);
        expect(merged[s].edited).toBe(native.segments[s].edited);
        expect(merged[s].start_us).toBe(native.segments[s].start_us);
        expect(merged[s].end_us).toBe(native.segments[s].end_us);
        expect(merged[s].scale).toBeCloseTo(native.segments[s].scale, 5);
        expect(merged[s].target.kind).toBe(native.segments[s].target_kind);
      }

      const baked = wasm.bakeCameraTracks(
        fixture.cursorX,
        fixture.cursorY,
        merged,
        fixture.sourceDims.width,
        fixture.sourceDims.height,
        10.0,
      );
      expect(baked.camHashHex, `${scenario.name} camera bit-hash`).toBe(
        native.cam_hash_hex,
      );
    }
  });

  it("preserves manual and user-edited segments across CommandStack regeneration + undo/redo", () => {
    const ws = createSyntheticEditorWorkspace();
    const stack = new CommandStack();
    let project = ws.project;

    const fixture = buildGoldenFixture();

    const initialAuto = wasm.generateAutoZoomSegments(
      fixture.triggers,
      project.zoom.segments,
      ws.duration_us,
      project.zoom.auto,
      fixture.sourceDims,
      fixture.exportDims,
    );
    project = stack.execute(
      project,
      regenerateAutoZoomCommand({}, initialAuto, "Generate initial auto-zoom"),
      1000,
    );
    const firstAuto = project.zoom.segments.find(
      (s) => s.origin === "auto" && !s.edited,
    );
    expect(firstAuto).toBeDefined();
    if (!firstAuto) {
      return;
    }

    project = stack.execute(
      project,
      updateZoomSegmentCommand(firstAuto.id, { scale: 2.25 }, "Edit scale"),
      2000,
    );
    expect(
      project.zoom.segments.find((s) => s.id === firstAuto.id)?.edited,
    ).toBe(true);

    const nextAutoSettings: AutoZoomSettings = {
      ...project.zoom.auto,
      scale: 1.9,
      allow_upscaling: true,
    };
    const regenAuto = wasm.generateAutoZoomSegments(
      fixture.triggers,
      project.zoom.segments,
      ws.duration_us,
      nextAutoSettings,
      fixture.sourceDims,
      fixture.exportDims,
    );
    const afterRegen = stack.execute(
      project,
      regenerateAutoZoomCommand(
        { scale: 1.9, allow_upscaling: true },
        regenAuto,
        "Update auto-zoom scale",
      ),
      3000,
    );

    const keptEdited = afterRegen.zoom.segments.find(
      (s) => s.id === firstAuto.id,
    );
    expect(keptEdited?.scale).toBe(2.25);
    expect(keptEdited?.edited).toBe(true);

    const untouchedAuto = afterRegen.zoom.segments.filter(
      (s) => s.origin === "auto" && !s.edited,
    );
    expect(untouchedAuto.length).toBeGreaterThan(0);
    for (const seg of untouchedAuto) {
      expect(seg.scale).toBeCloseTo(1.9, 5);
    }

    const undone = stack.undo(afterRegen);
    expect(undone).not.toBeNull();
    expect(undone?.zoom.auto.allow_upscaling).toBe(false);
  });

  it("rebakes 1 minute (60,000 samples) of combined cursor + multi-segment camera tracks under 16 ms", () => {
    const durationMs = 60_000;
    const moveCount = 1200;
    const moveTUs = new BigUint64Array(moveCount);
    const moveX = new Float32Array(moveCount);
    const moveY = new Float32Array(moveCount);
    for (let i = 0; i < moveCount; i += 1) {
      moveTUs[i] = BigInt(i * 50_000);
      moveX[i] = 1280 + Math.sin(i * 0.05) * 600;
      moveY[i] = 720 + Math.cos(i * 0.04) * 350;
    }

    const segments: Array<ZoomSegment> = [];
    for (let i = 0; i < 10; i += 1) {
      segments.push({
        id: `seg_${i}`,
        origin: "auto",
        edited: false,
        start_us: i * 5_500_000 + 500_000,
        end_us: i * 5_500_000 + 3_500_000,
        scale: 1.5,
        target:
          i % 2 === 0
            ? { kind: "follow_cursor", dead_zone: 48 }
            : {
                kind: "fixed_rect",
                rect: { x: 800, y: 400, width: 300, height: 120 },
              },
        ease_in: { duration_ms: 350, curve: "spring" },
        ease_out: { duration_ms: 350, curve: "ease_in_out" },
      });
    }

    const input: CursorBakeInput = {
      moveTUs,
      moveX,
      moveY,
      gapStartUs: new BigUint64Array(0),
      gapEndUs: new BigUint64Array(0),
      clickTUs: new BigUint64Array([10_000_000n, 30_000_000n]),
      clickX: new Float32Array([1280, 1400]),
      clickY: new Float32Array([720, 800]),
      durationMs,
      config: DEFAULT_CURSOR_BAKE_CONFIG,
      zoomSegments: segments,
      sourceWidth: 2560,
      sourceHeight: 1440,
    };

    wasm.bakeCursorMotion(input);

    const timings: Array<number> = [];
    for (let i = 0; i < 5; i += 1) {
      const res = wasm.bakeCursorMotion(input);
      expect(res.cameraBitHashHex).toBeDefined();
      timings.push(res.bakeMs);
    }
    timings.sort((a, b) => a - b);
    const medianMs = timings[2];
    expect(medianMs).toBeLessThan(16.0);
    console.info(
      `[motion-core M3.5 WASM bench] 1-min cursor+camera (10 segments) median=${medianMs.toFixed(2)}ms`,
    );
  });

  it("generates auto-zoom segments from zoom_mark triggers independently of clicks", () => {
    const auto: AutoZoomSettings = {
      enabled: true,
      triggers: { click: false, focus: false, caret: false, zoom_mark: true },
      scale: 1.5,
      hold_ms: 1000,
      min_gap_ms: 400,
      ease_in: { duration_ms: 350, curve: "ease_in_out" },
      ease_out: { duration_ms: 350, curve: "ease_in_out" },
      allow_upscaling: true,
    };
    const segs = wasm.generateAutoZoomSegments(
      [{ tUs: 2_000_000, kind: "zoom_mark", x: 640, y: 360 }],
      [],
      8_000_000,
      auto,
      { width: 1920, height: 1080 },
      { width: 1920, height: 1080 },
    );
    expect(segs).toHaveLength(1);
    expect(segs[0].origin).toBe("auto");
    expect(segs[0].target.kind).toBe("follow_cursor");
  });
});
