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

  it("packs 752-byte framing, crop, device-frame, gradient, shadow, ripple, cursor, mask, annotation, and webcam uniforms cleanly", () => {
    const linearWhite = parseHexColorLinear("#ffffff");
    expect(linearWhite[0]).toBeCloseTo(1.0, 6);

    const u = computeCompositorUniforms(
      3840,
      2160,
      1920,
      1080,
      1.0,
      0.5,
      0.5,
      true,
      10,
      48,
      "catmull_rom",
      0.35,
      {
        cornerRadiusPx: 16,
        paddingSides: { top: 20, right: 40, bottom: 80, left: 100 },
        crop: { left: 0.25, top: 0.1, right: 0.25, bottom: 0.1 },
        deviceFrame: "browser",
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
          srcX: 1920,
          srcY: 1080,
          baseSizeSrcPx: 32,
          scale: 1.0,
          alpha: 1.0,
          hotspotNormX: 6 / 32,
          hotspotNormY: 4 / 32,
          uvRect: [0.01, 0.02, 0.2, 0.3],
          isPremultiplied: true,
        },
        ripple: {
          srcX: 1920,
          srcY: 1080,
          radiusSrcPx: 24,
          alpha: 0.4,
        },
      },
    );

    expect(u.byteLength).toBe(COMPOSITOR_UNIFORMS_BYTE_SIZE);
    expect(u.byteLength).toBe(752);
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
    expect(u[72]).toBe(3.0);
    expect(u[73]).toBeGreaterThanOrEqual(30);
    expect(u[4]).toBeGreaterThanOrEqual(100);
    expect(u[5]).toBeGreaterThanOrEqual(20 + u[73]);
    expect(u[76]).toBe(0);
    expect(u[77]).toBe(0);
    expect(u[78]).toBe(0);
    const sx0 = u[8] * (u[4] + 0.5) + u[10];
    const sy0 = u[13] * (u[5] + 0.5) + u[14];
    expect(Math.abs(sx0 - 960.5)).toBeLessThan(1.5);
    expect(Math.abs(sy0 - 216.5)).toBeLessThan(1.5);

    const uOverlays = computeCompositorUniforms(
      1920,
      1080,
      1920,
      1080,
      2.0,
      0.5,
      0.5,
      true,
      0,
      0,
      "catmull_rom",
      0.35,
      {
        privacyMasks: [
          {
            id: "m1",
            start_us: 0,
            end_us: 1_000_000,
            kind: "pixelate",
            x: 0.25,
            y: 0.25,
            width: 0.25,
            height: 0.25,
            strength: 20,
            corner_radius_px: 8,
            color: "#111214",
          },
        ],
        annotations: [
          {
            id: "a1",
            start_us: 0,
            end_us: 1_000_000,
            kind: "arrow",
            x: 0.5,
            y: 0.5,
            x2: 0.6,
            y2: 0.6,
            color: "#FFFFFF",
            stroke_width_px: 4,
            text: "",
            font_size_px: 22,
          },
        ],
        hasCalloutOverlayTex: true,
      },
    );
    expect(uOverlays[76]).toBe(1);
    expect(uOverlays[77]).toBe(1);
    expect(uOverlays[78]).toBe(1);
    expect(uOverlays[80]).toBe(480);
    expect(uOverlays[81]).toBe(270);
    expect(uOverlays[82]).toBe(960);
    expect(uOverlays[83]).toBe(540);
    expect(Math.abs(uOverlays[128] - 960)).toBeLessThan(1.5);
    expect(Math.abs(uOverlays[129] - 540)).toBeLessThan(1.5);
    expect(Math.abs(uOverlays[130] - 1344)).toBeLessThan(2.0);
    expect(Math.abs(uOverlays[131] - 756)).toBeLessThan(2.0);

    const wcBase = {
      enabled: true,
      video_path: null,
      start_offset_ms: 0,
      shape: "circle" as const,
      pos_x: 0.88,
      pos_y: 0.84,
      size_ratio: 0.22,
      corner_radius_px: 18,
      mirror_x: true,
      crop_zoom: 1.0,
      border_width_px: 2,
      border_color: "#FFFFFF",
      shadow_opacity: 0.45,
      zoom_behavior: "shrink" as const,
      shrink_scale: 0.65,
    };
    const uWc1 = computeCompositorUniforms(
      1920,
      1080,
      1920,
      1080,
      1.0,
      0.5,
      0.5,
      true,
      0,
      0,
      "catmull_rom",
      0.35,
      { webcam: wcBase },
    );
    const uWc2 = computeCompositorUniforms(
      1920,
      1080,
      1920,
      1080,
      2.0,
      0.5,
      0.5,
      true,
      0,
      0,
      "catmull_rom",
      0.35,
      { webcam: wcBase },
    );
    expect(uWc2[178]).toBeLessThan(uWc1[178] * 0.7);
    expect(uWc2[180]).toBe(1.0);
    const uDodge = computeCompositorUniforms(
      1920,
      1080,
      1920,
      1080,
      2.0,
      0.86,
      0.82,
      true,
      0,
      0,
      "catmull_rom",
      0.35,
      { webcam: { ...wcBase, zoom_behavior: "dodge" } },
    );
    expect(uDodge[176]).toBeLessThan(400);
  });
});
