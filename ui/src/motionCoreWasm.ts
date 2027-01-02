import { MOTION_CORE_WASM_BASE64 } from "virtual:motion-core-wasm";
import type {
  AutoZoomSettings,
  CursorSettings,
  EasingCurve,
  TelemetryTimelineData,
  ZoomSegment,
} from "./ipc";

export type AutoZoomTriggerKind = "click" | "focus" | "caret" | "zoom_mark";

export interface AutoZoomTriggerEvent {
  tUs: number;
  kind: AutoZoomTriggerKind;
  x: number;
  y: number;
  rectX?: number;
  rectY?: number;
  rectW?: number;
  rectH?: number;
}

export function easingCurveToCode(curve: EasingCurve): number {
  switch (curve) {
    case "linear":
      return 0;
    case "ease_in":
      return 1;
    case "ease_out":
      return 2;
    case "ease_in_out":
      return 3;
    case "cubic_out":
      return 4;
    case "spring":
      return 5;
    default:
      return 3;
  }
}

export function triggerKindToCode(kind: AutoZoomTriggerKind): number {
  switch (kind) {
    case "click":
      return 0;
    case "focus":
      return 1;
    case "caret":
      return 2;
    case "zoom_mark":
      return 3;
  }
}

function interpolateMoveAtUs(
  timeline: TelemetryTimelineData,
  tUs: number,
  sourceDims: { width: number; height: number },
): { x: number; y: number } {
  const count = Math.min(
    timeline.move_t_us.length,
    timeline.move_x.length,
    timeline.move_y.length,
  );
  if (count === 0) {
    return { x: sourceDims.width * 0.5, y: sourceDims.height * 0.5 };
  }
  let idx = 0;
  for (let i = 0; i < count; i += 1) {
    if (timeline.move_t_us[i] <= tUs) {
      idx = i;
    } else {
      break;
    }
  }
  return { x: timeline.move_x[idx], y: timeline.move_y[idx] };
}

export function extractAutoZoomTriggersFromTimeline(
  timeline: TelemetryTimelineData | null,
  durationUs: number,
  clickTimestampsUs: ReadonlyArray<number>,
  sourceDims: { width: number; height: number },
): Array<AutoZoomTriggerEvent> {
  const out: Array<AutoZoomTriggerEvent> = [];
  if (timeline) {
    for (const btn of timeline.buttons) {
      if (btn.action === "down") {
        out.push({
          tUs: Math.max(0, Math.round(btn.t_us)),
          kind: "click",
          x: btn.x,
          y: btn.y,
        });
      }
    }
    for (const f of timeline.focus_rects) {
      const r = f.focus.rect_px;
      if (r.width > 0 && r.height > 0) {
        out.push({
          tUs: Math.max(0, Math.round(f.t_us)),
          kind: "focus",
          x: r.x + r.width * 0.5,
          y: r.y + r.height * 0.5,
          rectX: r.x,
          rectY: r.y,
          rectW: r.width,
          rectH: r.height,
        });
      }
    }
    for (const c of timeline.caret_rects) {
      const r = c.caret.rect_px;
      if (r.width > 0 && r.height > 0) {
        out.push({
          tUs: Math.max(0, Math.round(c.t_us)),
          kind: "caret",
          x: r.x + r.width * 0.5,
          y: r.y + r.height * 0.5,
          rectX: r.x,
          rectY: r.y,
          rectW: r.width,
          rectH: r.height,
        });
      }
    }
    for (const m of timeline.markers) {
      if (m.marker.kind === "zoom_mark") {
        const meta = m.marker.metadata ?? {};
        const hasCoords =
          typeof meta.x === "number" && typeof meta.y === "number";
        const pt = hasCoords
          ? { x: meta.x as number, y: meta.y as number }
          : interpolateMoveAtUs(timeline, m.t_us, sourceDims);
        out.push({
          tUs: Math.max(0, Math.round(m.t_us)),
          kind: "zoom_mark",
          x: pt.x,
          y: pt.y,
        });
      }
    }
    return out;
  }

  const dur = Math.max(1, durationUs);
  for (const tUs of clickTimestampsUs) {
    const frac = Math.min(1, Math.max(0, tUs / dur));
    out.push({
      tUs: Math.max(0, Math.round(tUs)),
      kind: "click",
      x: sourceDims.width * (0.2 + 0.6 * frac),
      y: sourceDims.height * (0.5 + 0.15 * Math.sin(frac * Math.PI * 2)),
    });
  }
  return out;
}

export interface CursorBakeConfig {
  cursorStiffness: number;
  cursorDamping: number;
  cameraOmega: number;
  deadZonePx: number;
  targetZoom: number;
  idleHideEnabled: boolean;
  idleAfterMs: number;
  idleFadeMs: number;
  cursorScale: number;
  clickScaleDip: number;
  rippleEnabled: boolean;
  rippleDurationMs: number;
  rippleOpacity: number;
  swayStrength: number;
  loopCursor: boolean;
  loopBlendMs: number;
}

export interface CursorBakeInput {
  moveTUs: BigUint64Array;
  moveX: Float32Array;
  moveY: Float32Array;
  gapStartUs: BigUint64Array;
  gapEndUs: BigUint64Array;
  clickTUs: BigUint64Array;
  clickX: Float32Array;
  clickY: Float32Array;
  durationMs: number;
  config: CursorBakeConfig;

  zoomSegments?: ReadonlyArray<ZoomSegment>;
  sourceWidth?: number;
  sourceHeight?: number;
}

export interface BakedMotionTracks {
  durationMs: number;
  bitHashHex: string;
  cameraBitHashHex?: string;
  bakeMs: number;
  cursorX: Float32Array;
  cursorY: Float32Array;
  cursorAlpha: Float32Array;
  cursorScale: Float32Array;
  camCx: Float32Array;
  camCy: Float32Array;
  camZoom: Float32Array;
  rippleProgress: Float32Array;
  rippleAlpha: Float32Array;
  rippleX: Float32Array;
  rippleY: Float32Array;
  cursorSwayRad: Float32Array;
  cursorVelX: Float32Array;
  cursorVelY: Float32Array;
}

export interface BakedMotionSample {
  cursorX: number;
  cursorY: number;
  cursorAlpha: number;
  cursorScale: number;
  camCx: number;
  camCy: number;
  camZoom: number;
  rippleProgress: number;
  rippleAlpha: number;
  rippleX: number;
  rippleY: number;
  cursorSwayRad: number;
  cursorVelX: number;
  cursorVelY: number;
}

export interface HookGapSpan {
  startUs: bigint;
  endUs: bigint;
}

export const DEFAULT_CURSOR_BAKE_CONFIG: CursorBakeConfig = {
  cursorStiffness: 676.0,
  cursorDamping: 52.0,
  cameraOmega: 10.0,
  deadZonePx: 48.0,
  targetZoom: 1.0,
  idleHideEnabled: true,
  idleAfterMs: 2500,
  idleFadeMs: 250,
  cursorScale: 1.0,
  clickScaleDip: 0.12,
  rippleEnabled: true,
  rippleDurationMs: 320,
  rippleOpacity: 0.45,
  swayStrength: 0.0,
  loopCursor: false,
  loopBlendMs: 450,
};

export type CursorMotionPresetId = "rapid" | "smooth" | "gentle" | "off";

export interface CursorMotionPreset {
  id: CursorMotionPresetId;
  label: string;
  stiffness: number;
  damping: number;
  swayStrength: number;
  clickBounceStrength: number;
  motionBlurStrength: number;
}

export const CURSOR_MOTION_PRESETS: ReadonlyArray<CursorMotionPreset> = [
  {
    id: "rapid",
    label: "Rapid",
    stiffness: 1225,
    damping: 70,
    swayStrength: 0.25,
    clickBounceStrength: 0.14,
    motionBlurStrength: 0.25,
  },
  {
    id: "smooth",
    label: "Smooth",
    stiffness: 676,
    damping: 52,
    swayStrength: 0.45,
    clickBounceStrength: 0.12,
    motionBlurStrength: 0.35,
  },
  {
    id: "gentle",
    label: "Gentle",
    stiffness: 289,
    damping: 34,
    swayStrength: 0.65,
    clickBounceStrength: 0.18,
    motionBlurStrength: 0.45,
  },
  {
    id: "off",
    label: "Off",
    stiffness: 0,
    damping: 0,
    swayStrength: 0.0,
    clickBounceStrength: 0.0,
    motionBlurStrength: 0.0,
  },
];

export function smoothnessToSpring(smoothness: number): {
  stiffness: number;
  damping: number;
} {
  const s = Math.max(0, Math.min(1, smoothness));
  const omega = 45.0 - s * 35.0;
  return {
    stiffness: Math.round(omega * omega * 100) / 100,
    damping: Math.round(2.0 * omega * 100) / 100,
  };
}

export function springToSmoothness(stiffness: number): number {
  if (!Number.isFinite(stiffness) || stiffness <= 0) {
    return 0;
  }
  const omega = Math.sqrt(stiffness);
  return Math.max(0, Math.min(1, (45.0 - omega) / 35.0));
}

export function cursorSettingsToBakeConfig(
  cursor: CursorSettings,
): CursorBakeConfig {
  return {
    ...DEFAULT_CURSOR_BAKE_CONFIG,
    cursorStiffness: cursor.spring.stiffness,
    cursorDamping: cursor.spring.damping,
    idleHideEnabled: cursor.idle_hide.enabled,
    idleAfterMs: Math.max(0, Math.round(cursor.idle_hide.after_ms)),
    idleFadeMs: Math.max(0, Math.round(cursor.idle_hide.fade_ms)),
    cursorScale: cursor.size,
    clickScaleDip: Math.max(
      0,
      Math.min(0.5, cursor.click_bounce_strength ?? 0.12),
    ),
    rippleEnabled: cursor.ripple.enabled,
    rippleDurationMs: Math.max(1, Math.round(cursor.ripple.duration_ms)),
    rippleOpacity: cursor.ripple.opacity,
    swayStrength: Math.max(0, Math.min(1, cursor.sway_strength ?? 0)),
    loopCursor: Boolean(cursor.loop_cursor),
    loopBlendMs: 450,
  };
}

export function extractHookGapSpans(
  events: ReadonlyArray<{
    kind?: string;
    t_us: number;
    duration_ms?: number;
  }>,
): { gapStartUs: BigUint64Array; gapEndUs: BigUint64Array } {
  const spans: Array<HookGapSpan> = [];
  for (const ev of events) {
    if (ev.kind === "hook_gap" && typeof ev.duration_ms === "number") {
      const startUs = BigInt(Math.max(0, Math.round(ev.t_us)));
      const endUs =
        startUs + BigInt(Math.max(0, Math.round(ev.duration_ms))) * 1000n;
      if (endUs > startUs) {
        spans.push({ startUs, endUs });
      }
    }
  }
  const gapStartUs = new BigUint64Array(spans.length);
  const gapEndUs = new BigUint64Array(spans.length);
  for (let i = 0; i < spans.length; i += 1) {
    gapStartUs[i] = spans[i].startUs;
    gapEndUs[i] = spans[i].endUs;
  }
  return { gapStartUs, gapEndUs };
}

export function sampleBakedMotionAtUs(
  tracks: BakedMotionTracks,
  tUs: number,
): BakedMotionSample {
  const len = tracks.durationMs;
  if (len <= 0) {
    return {
      cursorX: 0,
      cursorY: 0,
      cursorAlpha: 1,
      cursorScale: 1,
      camCx: 0,
      camCy: 0,
      camZoom: 1,
      rippleProgress: 0,
      rippleAlpha: 0,
      rippleX: 0,
      rippleY: 0,
      cursorSwayRad: 0,
      cursorVelX: 0,
      cursorVelY: 0,
    };
  }
  const clampedUs = Math.max(0, tUs);
  const idx = Math.floor(clampedUs / 1000);
  if (idx >= len - 1) {
    const last = len - 1;
    return {
      cursorX: tracks.cursorX[last],
      cursorY: tracks.cursorY[last],
      cursorAlpha: tracks.cursorAlpha[last],
      cursorScale: tracks.cursorScale[last],
      camCx: tracks.camCx[last],
      camCy: tracks.camCy[last],
      camZoom: tracks.camZoom[last],
      rippleProgress: tracks.rippleProgress[last],
      rippleAlpha: tracks.rippleAlpha[last],
      rippleX: tracks.rippleX[last],
      rippleY: tracks.rippleY[last],
      cursorSwayRad: tracks.cursorSwayRad[last],
      cursorVelX: tracks.cursorVelX[last],
      cursorVelY: tracks.cursorVelY[last],
    };
  }
  const frac = (clampedUs - idx * 1000) / 1000;
  const lerp = (arr: Float32Array) =>
    arr[idx] + (arr[idx + 1] - arr[idx]) * frac;
  return {
    cursorX: lerp(tracks.cursorX),
    cursorY: lerp(tracks.cursorY),
    cursorAlpha: lerp(tracks.cursorAlpha),
    cursorScale: lerp(tracks.cursorScale),
    camCx: lerp(tracks.camCx),
    camCy: lerp(tracks.camCy),
    camZoom: lerp(tracks.camZoom),
    rippleProgress: lerp(tracks.rippleProgress),
    rippleAlpha: lerp(tracks.rippleAlpha),
    rippleX: lerp(tracks.rippleX),
    rippleY: lerp(tracks.rippleY),
    cursorSwayRad: lerp(tracks.cursorSwayRad),
    cursorVelX: lerp(tracks.cursorVelX),
    cursorVelY: lerp(tracks.cursorVelY),
  };
}

interface MotionCoreWasmExports {
  memory: WebAssembly.Memory;
  wasm_alloc_f32(len: number): number;
  wasm_free_f32(ptr: number, len: number): void;
  wasm_alloc_u64(len: number): number;
  wasm_free_u64(ptr: number, len: number): void;
  wasm_alloc_u32(len: number): number;
  wasm_free_u32(ptr: number, len: number): void;
  wasm_alloc_u8(len: number): number;
  wasm_free_u8(ptr: number, len: number): void;
  wasm_generate_auto_zoom(
    trigTUs: number,
    trigKind: number,
    trigX: number,
    trigY: number,
    trigRx: number,
    trigRy: number,
    trigRw: number,
    trigRh: number,
    trigLen: number,
    keptStartUs: number,
    keptEndUs: number,
    keptLen: number,
    durationUs: bigint,
    enabled: number,
    trigClick: number,
    trigFocus: number,
    trigCaret: number,
    trigZoomMark: number,
    scale: number,
    holdMs: number,
    minGapMs: number,
    easeInMs: number,
    easeInCurve: number,
    easeOutMs: number,
    easeOutCurve: number,
    allowUpscaling: number,
    sourceWidth: number,
    sourceHeight: number,
    exportWidth: number,
    exportHeight: number,
    defaultDeadZonePx: number,
    maxOut: number,
    outStartUs: number,
    outEndUs: number,
    outScale: number,
    outTargetKind: number,
    outTargetP0: number,
    outTargetP1: number,
    outTargetP2: number,
    outTargetP3: number,
  ): number;
  wasm_bake_camera_tracks(
    cursorX: number,
    cursorY: number,
    durationMs: number,
    segStartUs: number,
    segEndUs: number,
    segScale: number,
    segTargetKind: number,
    segTargetP0: number,
    segTargetP1: number,
    segTargetP2: number,
    segTargetP3: number,
    segEaseInMs: number,
    segEaseInCurve: number,
    segEaseOutMs: number,
    segEaseOutCurve: number,
    segLen: number,
    sourceWidth: number,
    sourceHeight: number,
    cameraOmega: number,
    outCamCx: number,
    outCamCy: number,
    outCamZoom: number,
  ): bigint;
  wasm_bake_cursor_motion(
    moveTUs: number,
    moveX: number,
    moveY: number,
    moveLen: number,
    gapStartUs: number,
    gapEndUs: number,
    gapLen: number,
    clickTUs: number,
    clickX: number,
    clickY: number,
    clickLen: number,
    durationMs: number,
    cursorStiffness: number,
    cursorDamping: number,
    cameraOmega: number,
    deadZonePx: number,
    targetZoom: number,
    idleHideEnabled: number,
    idleAfterMs: number,
    idleFadeMs: number,
    cursorScale: number,
    clickScaleDip: number,
    rippleEnabled: number,
    rippleDurationMs: number,
    rippleOpacity: number,
    swayStrength: number,
    loopCursor: number,
    loopBlendMs: number,
    scratchRawX: number,
    scratchRawY: number,
    scratchInGap: number,
    outCursorX: number,
    outCursorY: number,
    outCursorAlpha: number,
    outCursorScale: number,
    outCamCx: number,
    outCamCy: number,
    outCamZoom: number,
    outRippleProgress: number,
    outRippleAlpha: number,
    outRippleX: number,
    outRippleY: number,
    outCursorSwayRad: number,
    outCursorVelX: number,
    outCursorVelY: number,
  ): bigint;
}

function decodeBase64ToBytes(base64: string): Uint8Array<ArrayBuffer> {
  const binary = atob(base64);
  const bytes = new Uint8Array(new ArrayBuffer(binary.length));
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes;
}

function formatHashHex(raw: bigint): string {
  const unsigned = BigInt.asUintN(64, raw);
  return `0x${unsigned.toString(16).padStart(16, "0")}`;
}

interface OutputPool {
  capacity: number;
  scratchX: number;
  scratchY: number;
  scratchGap: number;
  channels: Array<number>;
}

export class MotionCoreWasm {
  private readonly exports: MotionCoreWasmExports;
  private outputPool: OutputPool | null = null;

  private constructor(exports: MotionCoreWasmExports) {
    this.exports = exports;
  }

  static async instantiate(): Promise<MotionCoreWasm> {
    const bytes = decodeBase64ToBytes(MOTION_CORE_WASM_BASE64);
    const { instance } = await WebAssembly.instantiate(bytes, {});
    return new MotionCoreWasm(
      instance.exports as unknown as MotionCoreWasmExports,
    );
  }

  private ensureOutputPool(durationMs: number): OutputPool {
    const needed = Math.max(1, durationMs);
    if (this.outputPool && this.outputPool.capacity >= needed) {
      return this.outputPool;
    }
    this.freeOutputPool();
    const e = this.exports;
    const channels: Array<number> = [];
    for (let i = 0; i < 14; i += 1) {
      channels.push(e.wasm_alloc_f32(needed));
    }
    this.outputPool = {
      capacity: needed,
      scratchX: e.wasm_alloc_f32(needed),
      scratchY: e.wasm_alloc_f32(needed),
      scratchGap: e.wasm_alloc_u8(needed),
      channels,
    };
    return this.outputPool;
  }

  private freeOutputPool(): void {
    if (!this.outputPool) {
      return;
    }
    const e = this.exports;
    const { capacity, scratchX, scratchY, scratchGap, channels } =
      this.outputPool;
    e.wasm_free_f32(scratchX, capacity);
    e.wasm_free_f32(scratchY, capacity);
    e.wasm_free_u8(scratchGap, capacity);
    for (const ptr of channels) {
      e.wasm_free_f32(ptr, capacity);
    }
    this.outputPool = null;
  }

  bakeCursorMotion(input: CursorBakeInput): BakedMotionTracks {
    const t0 = performance.now();
    const durationMs = Math.max(0, Math.floor(input.durationMs));
    const moveLen = Math.min(
      input.moveTUs.length,
      input.moveX.length,
      input.moveY.length,
    );
    const gapLen = Math.min(input.gapStartUs.length, input.gapEndUs.length);
    const clickLen = Math.min(
      input.clickTUs.length,
      input.clickX.length,
      input.clickY.length,
    );

    const e = this.exports;
    const pool = this.ensureOutputPool(durationMs);

    const moveTPtr = moveLen > 0 ? e.wasm_alloc_u64(moveLen) : 0;
    const moveXPtr = moveLen > 0 ? e.wasm_alloc_f32(moveLen) : 0;
    const moveYPtr = moveLen > 0 ? e.wasm_alloc_f32(moveLen) : 0;
    const gapSPtr = gapLen > 0 ? e.wasm_alloc_u64(gapLen) : 0;
    const gapEPtr = gapLen > 0 ? e.wasm_alloc_u64(gapLen) : 0;
    const clickTPtr = clickLen > 0 ? e.wasm_alloc_u64(clickLen) : 0;
    const clickXPtr = clickLen > 0 ? e.wasm_alloc_f32(clickLen) : 0;
    const clickYPtr = clickLen > 0 ? e.wasm_alloc_f32(clickLen) : 0;

    try {
      const mem = e.memory.buffer;
      if (moveLen > 0) {
        new BigUint64Array(mem, moveTPtr, moveLen).set(
          input.moveTUs.subarray(0, moveLen),
        );
        new Float32Array(mem, moveXPtr, moveLen).set(
          input.moveX.subarray(0, moveLen),
        );
        new Float32Array(mem, moveYPtr, moveLen).set(
          input.moveY.subarray(0, moveLen),
        );
      }
      if (gapLen > 0) {
        new BigUint64Array(mem, gapSPtr, gapLen).set(
          input.gapStartUs.subarray(0, gapLen),
        );
        new BigUint64Array(mem, gapEPtr, gapLen).set(
          input.gapEndUs.subarray(0, gapLen),
        );
      }
      if (clickLen > 0) {
        new BigUint64Array(mem, clickTPtr, clickLen).set(
          input.clickTUs.subarray(0, clickLen),
        );
        new Float32Array(mem, clickXPtr, clickLen).set(
          input.clickX.subarray(0, clickLen),
        );
        new Float32Array(mem, clickYPtr, clickLen).set(
          input.clickY.subarray(0, clickLen),
        );
      }

      const cfg = input.config;
      const hash = e.wasm_bake_cursor_motion(
        moveTPtr,
        moveXPtr,
        moveYPtr,
        moveLen,
        gapSPtr,
        gapEPtr,
        gapLen,
        clickTPtr,
        clickXPtr,
        clickYPtr,
        clickLen,
        durationMs,
        cfg.cursorStiffness,
        cfg.cursorDamping,
        cfg.cameraOmega,
        cfg.deadZonePx,
        cfg.targetZoom,
        cfg.idleHideEnabled ? 1 : 0,
        cfg.idleAfterMs >>> 0,
        cfg.idleFadeMs >>> 0,
        cfg.cursorScale,
        cfg.clickScaleDip,
        cfg.rippleEnabled ? 1 : 0,
        cfg.rippleDurationMs >>> 0,
        cfg.rippleOpacity,
        cfg.swayStrength,
        cfg.loopCursor ? 1 : 0,
        cfg.loopBlendMs >>> 0,
        pool.scratchX,
        pool.scratchY,
        pool.scratchGap,
        pool.channels[0],
        pool.channels[1],
        pool.channels[2],
        pool.channels[3],
        pool.channels[4],
        pool.channels[5],
        pool.channels[6],
        pool.channels[7],
        pool.channels[8],
        pool.channels[9],
        pool.channels[10],
        pool.channels[11],
        pool.channels[12],
        pool.channels[13],
      );

      let cameraBitHashHex: string | undefined;
      if (input.zoomSegments !== undefined) {
        const camHash = this.runCameraBakeInPool(
          pool,
          durationMs,
          input.zoomSegments,
          input.sourceWidth ?? 1920,
          input.sourceHeight ?? 1080,
          cfg.cameraOmega,
        );
        cameraBitHashHex = formatHashHex(camHash);
      }

      const outMem = e.memory.buffer;
      const copyChannel = (idx: number): Float32Array =>
        durationMs === 0
          ? new Float32Array(0)
          : new Float32Array(outMem, pool.channels[idx], durationMs).slice();

      return {
        durationMs,
        bitHashHex: formatHashHex(hash),
        cameraBitHashHex,
        bakeMs: performance.now() - t0,
        cursorX: copyChannel(0),
        cursorY: copyChannel(1),
        cursorAlpha: copyChannel(2),
        cursorScale: copyChannel(3),
        camCx: copyChannel(4),
        camCy: copyChannel(5),
        camZoom: copyChannel(6),
        rippleProgress: copyChannel(7),
        rippleAlpha: copyChannel(8),
        rippleX: copyChannel(9),
        rippleY: copyChannel(10),
        cursorSwayRad: copyChannel(11),
        cursorVelX: copyChannel(12),
        cursorVelY: copyChannel(13),
      };
    } finally {
      if (moveLen > 0) {
        e.wasm_free_u64(moveTPtr, moveLen);
        e.wasm_free_f32(moveXPtr, moveLen);
        e.wasm_free_f32(moveYPtr, moveLen);
      }
      if (gapLen > 0) {
        e.wasm_free_u64(gapSPtr, gapLen);
        e.wasm_free_u64(gapEPtr, gapLen);
      }
      if (clickLen > 0) {
        e.wasm_free_u64(clickTPtr, clickLen);
        e.wasm_free_f32(clickXPtr, clickLen);
        e.wasm_free_f32(clickYPtr, clickLen);
      }
    }
  }

  private runCameraBakeInPool(
    pool: OutputPool,
    durationMs: number,
    segments: ReadonlyArray<ZoomSegment>,
    sourceWidth: number,
    sourceHeight: number,
    cameraOmega: number,
  ): bigint {
    const e = this.exports;
    const segLen = segments.length;
    const ssPtr = segLen > 0 ? e.wasm_alloc_u64(segLen) : 0;
    const sePtr = segLen > 0 ? e.wasm_alloc_u64(segLen) : 0;
    const sscPtr = segLen > 0 ? e.wasm_alloc_f32(segLen) : 0;
    const stkPtr = segLen > 0 ? e.wasm_alloc_u8(segLen) : 0;
    const sp0Ptr = segLen > 0 ? e.wasm_alloc_f32(segLen) : 0;
    const sp1Ptr = segLen > 0 ? e.wasm_alloc_f32(segLen) : 0;
    const sp2Ptr = segLen > 0 ? e.wasm_alloc_f32(segLen) : 0;
    const sp3Ptr = segLen > 0 ? e.wasm_alloc_f32(segLen) : 0;
    const simPtr = segLen > 0 ? e.wasm_alloc_u32(segLen) : 0;
    const sicPtr = segLen > 0 ? e.wasm_alloc_u8(segLen) : 0;
    const somPtr = segLen > 0 ? e.wasm_alloc_u32(segLen) : 0;
    const socPtr = segLen > 0 ? e.wasm_alloc_u8(segLen) : 0;

    try {
      if (segLen > 0) {
        const mem = e.memory.buffer;
        const ss = new BigUint64Array(mem, ssPtr, segLen);
        const se = new BigUint64Array(mem, sePtr, segLen);
        const ssc = new Float32Array(mem, sscPtr, segLen);
        const stk = new Uint8Array(mem, stkPtr, segLen);
        const sp0 = new Float32Array(mem, sp0Ptr, segLen);
        const sp1 = new Float32Array(mem, sp1Ptr, segLen);
        const sp2 = new Float32Array(mem, sp2Ptr, segLen);
        const sp3 = new Float32Array(mem, sp3Ptr, segLen);
        const sim = new Uint32Array(mem, simPtr, segLen);
        const sic = new Uint8Array(mem, sicPtr, segLen);
        const som = new Uint32Array(mem, somPtr, segLen);
        const soc = new Uint8Array(mem, socPtr, segLen);

        for (let i = 0; i < segLen; i += 1) {
          const s = segments[i];
          ss[i] = BigInt(Math.max(0, Math.round(s.start_us)));
          se[i] = BigInt(Math.max(0, Math.round(s.end_us)));
          ssc[i] = s.scale;
          if (s.target.kind === "fixed_rect") {
            stk[i] = 1;
            sp0[i] = s.target.rect.x;
            sp1[i] = s.target.rect.y;
            sp2[i] = s.target.rect.width;
            sp3[i] = s.target.rect.height;
          } else {
            stk[i] = 0;
            sp0[i] = s.target.dead_zone;
            sp1[i] = 0;
            sp2[i] = 0;
            sp3[i] = 0;
          }
          sim[i] = Math.max(0, Math.round(s.ease_in.duration_ms)) >>> 0;
          sic[i] = easingCurveToCode(s.ease_in.curve);
          som[i] = Math.max(0, Math.round(s.ease_out.duration_ms)) >>> 0;
          soc[i] = easingCurveToCode(s.ease_out.curve);
        }
      }

      return e.wasm_bake_camera_tracks(
        pool.channels[0],
        pool.channels[1],
        durationMs,
        ssPtr,
        sePtr,
        sscPtr,
        stkPtr,
        sp0Ptr,
        sp1Ptr,
        sp2Ptr,
        sp3Ptr,
        simPtr,
        sicPtr,
        somPtr,
        socPtr,
        segLen,
        sourceWidth,
        sourceHeight,
        cameraOmega,
        pool.channels[4],
        pool.channels[5],
        pool.channels[6],
      );
    } finally {
      if (segLen > 0) {
        e.wasm_free_u64(ssPtr, segLen);
        e.wasm_free_u64(sePtr, segLen);
        e.wasm_free_f32(sscPtr, segLen);
        e.wasm_free_u8(stkPtr, segLen);
        e.wasm_free_f32(sp0Ptr, segLen);
        e.wasm_free_f32(sp1Ptr, segLen);
        e.wasm_free_f32(sp2Ptr, segLen);
        e.wasm_free_f32(sp3Ptr, segLen);
        e.wasm_free_u32(simPtr, segLen);
        e.wasm_free_u8(sicPtr, segLen);
        e.wasm_free_u32(somPtr, segLen);
        e.wasm_free_u8(socPtr, segLen);
      }
    }
  }

  bakeCameraTracks(
    cursorX: Float32Array,
    cursorY: Float32Array,
    segments: ReadonlyArray<ZoomSegment>,
    sourceWidth: number,
    sourceHeight: number,
    cameraOmega = 10.0,
  ): {
    camCx: Float32Array;
    camCy: Float32Array;
    camZoom: Float32Array;
    camHashHex: string;
  } {
    const durationMs = Math.min(cursorX.length, cursorY.length);
    const pool = this.ensureOutputPool(durationMs);
    if (durationMs > 0) {
      const mem = this.exports.memory.buffer;
      new Float32Array(mem, pool.channels[0], durationMs).set(
        cursorX.subarray(0, durationMs),
      );
      new Float32Array(mem, pool.channels[1], durationMs).set(
        cursorY.subarray(0, durationMs),
      );
    }
    const hash = this.runCameraBakeInPool(
      pool,
      durationMs,
      segments,
      sourceWidth,
      sourceHeight,
      cameraOmega,
    );
    const outMem = this.exports.memory.buffer;
    const copy = (idx: number) =>
      durationMs === 0
        ? new Float32Array(0)
        : new Float32Array(outMem, pool.channels[idx], durationMs).slice();
    return {
      camCx: copy(4),
      camCy: copy(5),
      camZoom: copy(6),
      camHashHex: formatHashHex(hash),
    };
  }

  generateAutoZoomSegments(
    triggers: ReadonlyArray<AutoZoomTriggerEvent>,
    keptSegments: ReadonlyArray<ZoomSegment>,
    durationUs: number,
    auto: AutoZoomSettings,
    sourceDims: { width: number; height: number },
    exportDims: { width: number; height: number },
    defaultDeadZonePx = 48.0,
  ): Array<ZoomSegment> {
    const e = this.exports;
    const trigLen = triggers.length;
    const kept = keptSegments.filter(
      (s) => !(s.origin === "auto" && !s.edited),
    );
    const keptLen = kept.length;
    const maxOut = Math.max(1, trigLen + keptLen * 2 + 1);

    const ttPtr = trigLen > 0 ? e.wasm_alloc_u64(trigLen) : 0;
    const tkPtr = trigLen > 0 ? e.wasm_alloc_u8(trigLen) : 0;
    const txPtr = trigLen > 0 ? e.wasm_alloc_f32(trigLen) : 0;
    const tyPtr = trigLen > 0 ? e.wasm_alloc_f32(trigLen) : 0;
    const trxPtr = trigLen > 0 ? e.wasm_alloc_f32(trigLen) : 0;
    const tryPtr = trigLen > 0 ? e.wasm_alloc_f32(trigLen) : 0;
    const trwPtr = trigLen > 0 ? e.wasm_alloc_f32(trigLen) : 0;
    const trhPtr = trigLen > 0 ? e.wasm_alloc_f32(trigLen) : 0;

    const ksPtr = keptLen > 0 ? e.wasm_alloc_u64(keptLen) : 0;
    const kePtr = keptLen > 0 ? e.wasm_alloc_u64(keptLen) : 0;

    const osPtr = e.wasm_alloc_u64(maxOut);
    const oePtr = e.wasm_alloc_u64(maxOut);
    const oscPtr = e.wasm_alloc_f32(maxOut);
    const otkPtr = e.wasm_alloc_u8(maxOut);
    const op0Ptr = e.wasm_alloc_f32(maxOut);
    const op1Ptr = e.wasm_alloc_f32(maxOut);
    const op2Ptr = e.wasm_alloc_f32(maxOut);
    const op3Ptr = e.wasm_alloc_f32(maxOut);

    try {
      const mem = e.memory.buffer;
      if (trigLen > 0) {
        const tt = new BigUint64Array(mem, ttPtr, trigLen);
        const tk = new Uint8Array(mem, tkPtr, trigLen);
        const tx = new Float32Array(mem, txPtr, trigLen);
        const ty = new Float32Array(mem, tyPtr, trigLen);
        const trx = new Float32Array(mem, trxPtr, trigLen);
        const try_ = new Float32Array(mem, tryPtr, trigLen);
        const trw = new Float32Array(mem, trwPtr, trigLen);
        const trh = new Float32Array(mem, trhPtr, trigLen);
        for (let i = 0; i < trigLen; i += 1) {
          const ev = triggers[i];
          tt[i] = BigInt(Math.max(0, Math.round(ev.tUs)));
          tk[i] = triggerKindToCode(ev.kind);
          tx[i] = ev.x;
          ty[i] = ev.y;
          trx[i] = ev.rectX ?? 0;
          try_[i] = ev.rectY ?? 0;
          trw[i] = ev.rectW ?? 0;
          trh[i] = ev.rectH ?? 0;
        }
      }
      if (keptLen > 0) {
        const ks = new BigUint64Array(mem, ksPtr, keptLen);
        const ke = new BigUint64Array(mem, kePtr, keptLen);
        for (let i = 0; i < keptLen; i += 1) {
          ks[i] = BigInt(Math.max(0, Math.round(kept[i].start_us)));
          ke[i] = BigInt(Math.max(0, Math.round(kept[i].end_us)));
        }
      }

      const count = e.wasm_generate_auto_zoom(
        ttPtr,
        tkPtr,
        txPtr,
        tyPtr,
        trxPtr,
        tryPtr,
        trwPtr,
        trhPtr,
        trigLen,
        ksPtr,
        kePtr,
        keptLen,
        BigInt(Math.max(0, Math.round(durationUs))),
        auto.enabled ? 1 : 0,
        auto.triggers.click ? 1 : 0,
        auto.triggers.focus ? 1 : 0,
        auto.triggers.caret ? 1 : 0,
        auto.triggers.zoom_mark !== false ? 1 : 0,
        auto.scale,
        Math.max(0, Math.round(auto.hold_ms)) >>> 0,
        Math.max(0, Math.round(auto.min_gap_ms)) >>> 0,
        Math.max(0, Math.round(auto.ease_in.duration_ms)) >>> 0,
        easingCurveToCode(auto.ease_in.curve),
        Math.max(0, Math.round(auto.ease_out.duration_ms)) >>> 0,
        easingCurveToCode(auto.ease_out.curve),
        auto.allow_upscaling ? 1 : 0,
        Math.max(1, Math.round(sourceDims.width)) >>> 0,
        Math.max(1, Math.round(sourceDims.height)) >>> 0,
        Math.max(1, Math.round(exportDims.width)) >>> 0,
        Math.max(1, Math.round(exportDims.height)) >>> 0,
        defaultDeadZonePx,
        maxOut,
        osPtr,
        oePtr,
        oscPtr,
        otkPtr,
        op0Ptr,
        op1Ptr,
        op2Ptr,
        op3Ptr,
      );

      const outMem = e.memory.buffer;
      const os = new BigUint64Array(outMem, osPtr, count);
      const oe = new BigUint64Array(outMem, oePtr, count);
      const osc = new Float32Array(outMem, oscPtr, count);
      const otk = new Uint8Array(outMem, otkPtr, count);
      const op0 = new Float32Array(outMem, op0Ptr, count);
      const op1 = new Float32Array(outMem, op1Ptr, count);
      const op2 = new Float32Array(outMem, op2Ptr, count);
      const op3 = new Float32Array(outMem, op3Ptr, count);

      const result: Array<ZoomSegment> = [];
      for (let i = 0; i < count; i += 1) {
        const startUs = Number(os[i]);
        const endUs = Number(oe[i]);
        const target =
          otk[i] === 1
            ? ({
                kind: "fixed_rect",
                rect: { x: op0[i], y: op1[i], width: op2[i], height: op3[i] },
              } as const)
            : ({
                kind: "follow_cursor",
                dead_zone: op0[i],
              } as const);
        result.push({
          id: `auto_${startUs}_${endUs}`,
          origin: "auto",
          edited: false,
          start_us: startUs,
          end_us: endUs,
          scale: osc[i],
          target,
          ease_in: { ...auto.ease_in },
          ease_out: { ...auto.ease_out },
        });
      }
      return result;
    } finally {
      if (trigLen > 0) {
        e.wasm_free_u64(ttPtr, trigLen);
        e.wasm_free_u8(tkPtr, trigLen);
        e.wasm_free_f32(txPtr, trigLen);
        e.wasm_free_f32(tyPtr, trigLen);
        e.wasm_free_f32(trxPtr, trigLen);
        e.wasm_free_f32(tryPtr, trigLen);
        e.wasm_free_f32(trwPtr, trigLen);
        e.wasm_free_f32(trhPtr, trigLen);
      }
      if (keptLen > 0) {
        e.wasm_free_u64(ksPtr, keptLen);
        e.wasm_free_u64(kePtr, keptLen);
      }
      e.wasm_free_u64(osPtr, maxOut);
      e.wasm_free_u64(oePtr, maxOut);
      e.wasm_free_f32(oscPtr, maxOut);
      e.wasm_free_u8(otkPtr, maxOut);
      e.wasm_free_f32(op0Ptr, maxOut);
      e.wasm_free_f32(op1Ptr, maxOut);
      e.wasm_free_f32(op2Ptr, maxOut);
      e.wasm_free_f32(op3Ptr, maxOut);
    }
  }

  dispose(): void {
    this.freeOutputPool();
  }
}
