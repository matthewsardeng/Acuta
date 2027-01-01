import { NATIVE_CURSOR_ATLAS_PARITY } from "virtual:render-cursor-parity";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import {
  ATLAS_GUTTER_PX,
  CURSOR_BUCKET_SIZES,
  RenderCursorAtlasWasm,
  VECTOR_CURSOR_KINDS,
  premultiplyStraightRgba,
  resolveActiveCursorShape,
  selectCursorBucketPx,
} from "./cursorAtlas";
import type { TelemetryTimelineData } from "./ipc";
import {
  COMPOSITOR_UNIFORMS_BYTE_SIZE,
  computeCompositorUniforms,
  computeEffectiveCursorPx,
  parseHexColorLinear,
} from "./webgpuPreview";

describe("M3.7 resvg vector cursor atlas native == WASM parity & framing uniforms", () => {
  let atlasWasm: RenderCursorAtlasWasm;

  beforeAll(async () => {
    atlasWasm = await RenderCursorAtlasWasm.instantiate();
  });

  afterAll(() => {
    atlasWasm.clearCache();
  });

  it("matches native x86_64 Rust resvg atlases bit-for-bit across all 9 sqrt(2) size buckets", () => {
    expect(NATIVE_CURSOR_ATLAS_PARITY).toHaveLength(CURSOR_BUCKET_SIZES.length);

    for (const native of NATIVE_CURSOR_ATLAS_PARITY) {
      const wasmAtlas = atlasWasm.getOrRasterizeAtlas(native.bucket_px);
      expect(wasmAtlas.bucketPx).toBe(native.bucket_px);
      expect(wasmAtlas.width).toBe(native.width);
      expect(wasmAtlas.height).toBe(native.height);
      expect(wasmAtlas.rgbaPremul.byteLength).toBe(native.byte_len);
      expect(
        wasmAtlas.bitHashHex,
        `bucket ${native.bucket_px}px native vs WASM hash mismatch`,
      ).toBe(native.bit_hash_hex);
    }
  });

  it("selects sqrt(2) size buckets cleanly across 1x, 2x, and 3x zoom and caches results", () => {
    const px1x = computeEffectiveCursorPx(
      1920,
      1080,
      1920,
      1080,
      1.0,
      0,
      32,
      1.0,
      false,
    );
    const px2x = computeEffectiveCursorPx(
      1920,
      1080,
      1920,
      1080,
      2.0,
      0,
      32,
      1.0,
      false,
    );
    const px3x = computeEffectiveCursorPx(
      1920,
      1080,
      1920,
      1080,
      3.0,
      0,
      32,
      1.0,
      false,
    );
    expect(selectCursorBucketPx(px1x)).toBe(32);
    expect(selectCursorBucketPx(px2x)).toBe(64);
    expect(selectCursorBucketPx(px3x)).toBe(128);
    expect(atlasWasm.selectBucketPx(px3x)).toBe(128);

    const const2x = computeEffectiveCursorPx(
      1920,
      1080,
      1920,
      1080,
      2.0,
      0,
      32,
      1.0,
      true,
    );
    const const3x = computeEffectiveCursorPx(
      1920,
      1080,
      1920,
      1080,
      3.0,
      0,
      32,
      1.0,
      true,
    );
    expect(selectCursorBucketPx(const2x)).toBe(32);
    expect(selectCursorBucketPx(const3x)).toBe(32);

    const a1 = atlasWasm.getOrRasterizeAtlas(96);
    const a2 = atlasWasm.getOrRasterizeAtlas(100);
    expect(a1).toBe(a2);
    expect(a1.bucketPx).toBe(128);

    for (const kind of VECTOR_CURSOR_KINDS) {
      const slot = a1.slots[kind];
      expect(slot.uvRect[2]).toBeGreaterThan(0);
      expect(slot.uvRect[3]).toBeGreaterThan(0);
      expect(ATLAS_GUTTER_PX).toBe(2);
      const topBorderAlpha =
        a1.rgbaPremul[((slot.pxY - 1) * a1.width + slot.pxX) * 4 + 3];
      expect(topBorderAlpha).toBe(0);
    }
  });

  it("resolves active telemetry cursor shapes and premultiplies captured bitmaps cleanly", () => {
    const timeline: TelemetryTimelineData = {
      qpc_freq: 10_000_000,
      t0_qpc: 0,
      duration_us: 3_000_000,
      move_t_us: [],
      move_x: [],
      move_y: [],
      buttons: [],
      derived_gestures: [],
      cursor_shapes: [
        { t_us: 0, shape_id: 1, visible: true },
        { t_us: 1_000_000, shape_id: 2, visible: true },
        { t_us: 2_000_000, shape_id: 2, visible: false },
      ],
      cursor_shape_defs: {
        "1": {
          id: 1,
          hash: "aaa",
          hotspot_x: 0,
          hotspot_y: 0,
          w: 32,
          h: 32,
          system_kind: "arrow",
          png_file: "cursors/aaa.png",
        },
        "2": {
          id: 2,
          hash: "bbb",
          hotspot_x: 16,
          hotspot_y: 16,
          w: 32,
          h: 32,
          system_kind: "ibeam",
          png_file: "cursors/bbb.png",
        },
      },
      window_bounds: [],
      focus_rects: [],
      caret_rects: [],
      markers: [],
      heartbeats_count: 3,
      unknown_records_skipped: 0,
      recovered_cleanly: true,
    };

    const s0 = resolveActiveCursorShape(timeline, 500_000);
    expect(s0.visible).toBe(true);
    expect(s0.vectorKind).toBe("arrow");
    expect(s0.shapeDef?.png_file).toBe("cursors/aaa.png");

    const s1 = resolveActiveCursorShape(timeline, 1_500_000);
    expect(s1.visible).toBe(true);
    expect(s1.vectorKind).toBe("ibeam");

    const s2 = resolveActiveCursorShape(timeline, 2_500_000);
    expect(s2.visible).toBe(false);

    const straight = new Uint8Array([255, 128, 0, 128, 200, 200, 200, 0]);
    const premul = premultiplyStraightRgba(straight);
    expect([...premul]).toEqual([128, 64, 0, 128, 0, 0, 0, 0]);
  });

  it("packs 256-byte framing, gradient, shadow, ripple, and cursor uniforms cleanly", () => {
    const linearWhite = parseHexColorLinear("#ffffff");
    expect(linearWhite[0]).toBeCloseTo(1.0, 6);

    const u = computeCompositorUniforms(
      1920,
      1080,
      1920,
      1080,
      2.0,
      0.5,
      0.5,
      true,
      10,
      48,
      "catmull_rom",
      0.35,
      {
        cornerRadiusPx: 16,
        shadow: { blur: 32, opacity: 0.45, offsetY: 12 },
        background: {
          kind: "gradient",
          angle_deg: 135,
          stops: [
            { offset: 0, color: "#121316" },
            { offset: 1, color: "#ffffff" },
          ],
        },
        cursor: {
          srcX: 960,
          srcY: 540,
          baseSizeSrcPx: 32,
          scale: 1.0,
          alpha: 1.0,
          hotspotNormX: 6 / 32,
          hotspotNormY: 4 / 32,
          uvRect: [0.01, 0.02, 0.2, 0.3],
          isPremultiplied: true,
        },
        ripple: {
          srcX: 960,
          srcY: 540,
          radiusSrcPx: 24,
          alpha: 0.4,
        },
      },
    );

    expect(u.byteLength).toBe(COMPOSITOR_UNIFORMS_BYTE_SIZE);
    expect(u[20]).toBe(16);
    expect(u[21]).toBe(32);
    expect(u[22]).toBeCloseTo(0.45, 5);
    expect(u[23]).toBe(12);
    expect(u[24]).toBe(1);
    expect(u[26]).toBe(2);
    expect(u[36]).toBeCloseTo(1.0, 5);
    expect(u[56]).toBe(1.0);
    expect(u[57]).toBe(1.0);
    expect(u[63]).toBeCloseTo(0.4, 5);
  });
});
