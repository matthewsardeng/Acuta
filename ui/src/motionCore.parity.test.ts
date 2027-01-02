import { NATIVE_MOTION_PARITY } from "virtual:motion-core-native-parity";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import type { CursorSettings } from "./ipc";
import { MotionWorkerClient } from "./motionClient";
import {
  DEFAULT_CURSOR_BAKE_CONFIG,
  MotionCoreWasm,
  cursorSettingsToBakeConfig,
  extractHookGapSpans,
  sampleBakedMotionAtUs,
  smoothnessToSpring,
  springToSmoothness,
} from "./motionCoreWasm";
import type { CursorBakeConfig, CursorBakeInput } from "./motionCoreWasm";

function generateFuzzCase(seed: number): CursorBakeInput {
  let state = (Math.imul(seed >>> 0, 0x9e_37_79_b9) ^ 0xa5_a5_5a_5a) >>> 0;
  const nextU32 = (): number => {
    state = (Math.imul(state, 1_664_525) + 1_013_904_223) >>> 0;
    return state;
  };

  const durationMs = 2000 + ((nextU32() >>> 16) % 6000);
  const moveCount = 64 + ((nextU32() >>> 16) % 192);

  const moveTUs = new BigUint64Array(moveCount);
  const moveX = new Float32Array(moveCount);
  const moveY = new Float32Array(moveCount);
  let curT = 0n;
  const maxT = BigInt(durationMs) * 1000n;
  let curX = Math.fround((nextU32() >>> 16) % 1920);
  let curY = Math.fround((nextU32() >>> 16) % 1080);

  for (let i = 0; i < moveCount; i += 1) {
    if (i > 0) {
      const step = BigInt(4000 + ((nextU32() >>> 16) % 60_000));
      curT = curT + step;
      if (curT > maxT) {
        curT = maxT;
      }
      if (Math.floor(i / 12) % 3 !== 2) {
        curX = Math.fround((nextU32() >>> 16) % 2560);
        curY = Math.fround((nextU32() >>> 16) % 1440);
      }
    }
    moveTUs[i] = curT;
    moveX[i] = curX;
    moveY[i] = curY;
  }

  const gapCount = (nextU32() >>> 16) % 3;
  const gapStartUs = new BigUint64Array(gapCount);
  const gapEndUs = new BigUint64Array(gapCount);
  for (let g = 0; g < gapCount; g += 1) {
    const base = (BigInt(g + 1) * maxT) / BigInt(gapCount + 2);
    const span = BigInt(80_000 + ((nextU32() >>> 16) % 250_000));
    gapStartUs[g] = base;
    gapEndUs[g] = base + span > maxT ? maxT : base + span;
  }

  const clickCount = 1 + ((nextU32() >>> 16) % 6);
  const clickTUs = new BigUint64Array(clickCount);
  const clickX = new Float32Array(clickCount);
  const clickY = new Float32Array(clickCount);
  for (let c = 0; c < clickCount; c += 1) {
    clickTUs[c] = (BigInt(c + 1) * maxT) / BigInt(clickCount + 1);
    clickX[c] = Math.fround((nextU32() >>> 16) % 2560);
    clickY[c] = Math.fround((nextU32() >>> 16) % 1440);
  }

  const regime = (seed >>> 0) % 4;
  const omega = Math.fround(12.0 + ((nextU32() >>> 16) % 30));
  let cursorStiffness = 0;
  let cursorDamping = 0;
  if (regime === 0) {
    cursorStiffness = Math.fround(omega * omega);
    cursorDamping = Math.fround(2.0 * omega);
  } else if (regime === 1) {
    cursorStiffness = Math.fround(omega * omega);
    cursorDamping = Math.fround(Math.fround(1.2) * omega);
  } else if (regime === 2) {
    cursorStiffness = Math.fround(omega * omega);
    cursorDamping = Math.fround(3.0 * omega);
  }

  const idleHideEnabled = (nextU32() & 1) === 0;
  const idleAfterMs = 200 + ((nextU32() >>> 16) % 1500);
  const idleFadeMs = 50 + ((nextU32() >>> 16) % 350);
  const cursorScale = Math.fround(
    Math.fround(0.75) +
      Math.fround(Math.fround((nextU32() >>> 16) % 100) * Math.fround(0.01)),
  );
  const rippleEnabled = (nextU32() & 1) === 0;

  const config: CursorBakeConfig = {
    cursorStiffness,
    cursorDamping,
    cameraOmega: Math.fround(10.0),
    deadZonePx: Math.fround(48.0),
    targetZoom: Math.fround(1.25),
    idleHideEnabled,
    idleAfterMs,
    idleFadeMs,
    cursorScale,
    clickScaleDip: Math.fround(0.12),
    rippleEnabled,
    rippleDurationMs: 320,
    rippleOpacity: Math.fround(0.45),
    swayStrength: (seed & 1) === 0 ? Math.fround(0.4) : 0.0,
    loopCursor: seed % 5 === 0,
    loopBlendMs: 450,
  };

  return {
    moveTUs,
    moveX,
    moveY,
    gapStartUs,
    gapEndUs,
    clickTUs,
    clickX,
    clickY,
    durationMs,
    config,
  };
}

describe("motion-core native == WASM bit-identical parity & performance", () => {
  let wasm: MotionCoreWasm;

  beforeAll(async () => {
    wasm = await MotionCoreWasm.instantiate();
  });

  afterAll(() => {
    wasm.dispose();
  });

  it("matches native x86_64 Rust bit-for-bit across all 32 fuzz seeds", () => {
    expect(NATIVE_MOTION_PARITY).toHaveLength(32);

    for (const native of NATIVE_MOTION_PARITY) {
      const fuzzCase = generateFuzzCase(native.seed);
      expect(fuzzCase.durationMs).toBe(native.duration_ms);
      const baked = wasm.bakeCursorMotion(fuzzCase);
      expect(baked.bitHashHex, `seed ${native.seed} hash mismatch`).toBe(
        native.bit_hash_hex,
      );
    }
  });

  it("rebakes 1 minute (60,000 samples) in WASM under the 16 ms budget", () => {
    const durationMs = 60_000;
    const moveCount = 1200;
    const moveTUs = new BigUint64Array(moveCount);
    const moveX = new Float32Array(moveCount);
    const moveY = new Float32Array(moveCount);
    for (let i = 0; i < moveCount; i += 1) {
      moveTUs[i] = BigInt(i * 50_000);
      moveX[i] = 960 + Math.sin(i * 0.05) * 400;
      moveY[i] = 540 + Math.cos(i * 0.04) * 250;
    }

    const input: CursorBakeInput = {
      moveTUs,
      moveX,
      moveY,
      gapStartUs: new BigUint64Array([15_000_000n]),
      gapEndUs: new BigUint64Array([15_250_000n]),
      clickTUs: new BigUint64Array([10_000_000n, 30_000_000n, 45_000_000n]),
      clickX: new Float32Array([960, 1100, 820]),
      clickY: new Float32Array([540, 620, 480]),
      durationMs,
      config: DEFAULT_CURSOR_BAKE_CONFIG,
    };

    wasm.bakeCursorMotion(input);

    const timings: Array<number> = [];
    for (let i = 0; i < 5; i += 1) {
      timings.push(wasm.bakeCursorMotion(input).bakeMs);
    }
    timings.sort((a, b) => a - b);
    const median1MinMs = timings[2];
    expect(median1MinMs).toBeLessThan(16.0);

    const tenMinInput: CursorBakeInput = {
      ...input,
      durationMs: 600_000,
    };
    const tenMinResult = wasm.bakeCursorMotion(tenMinInput);
    expect(tenMinResult.cursorX.length).toBe(600_000);
    expect(tenMinResult.bakeMs).toBeLessThan(200.0);
    console.info(
      `[motion-core WASM bench] 1-min median=${median1MinMs.toFixed(2)}ms, 10-min=${tenMinResult.bakeMs.toFixed(2)}ms`,
    );
  });

  it("maps smoothness <-> spring, extracts hook_gap spans, samples at arbitrary timestamps, and runs via MotionWorkerClient", async () => {
    const spring = smoothnessToSpring(0.5);
    expect(spring.stiffness).toBeCloseTo(756.25, 1);
    expect(spring.damping).toBeCloseTo(55.0, 1);
    expect(springToSmoothness(spring.stiffness)).toBeCloseTo(0.5, 2);

    const sampleCursor: CursorSettings = {
      renderer: "vector",
      size: 1.5,
      spring: { stiffness: 0, damping: 0 },
      idle_hide: { enabled: true, after_ms: 1500, fade_ms: 200 },
      ripple: { enabled: true, radius: 24, duration_ms: 300, opacity: 0.5 },
    };
    const cfg = cursorSettingsToBakeConfig(sampleCursor);
    expect(cfg.cursorStiffness).toBe(0);
    expect(cfg.cursorDamping).toBe(0);
    expect(cfg.cursorScale).toBe(1.5);
    expect(cfg.idleAfterMs).toBe(1500);
    expect(cfg.idleFadeMs).toBe(200);
    expect(cfg.rippleDurationMs).toBe(300);

    const { gapStartUs, gapEndUs } = extractHookGapSpans([
      { kind: "mouse_move", t_us: 1000 },
      { kind: "hook_gap", t_us: 200_000, duration_ms: 150 },
    ]);
    expect(gapStartUs).toEqual(new BigUint64Array([200_000n]));
    expect(gapEndUs).toEqual(new BigUint64Array([350_000n]));

    const client = new MotionWorkerClient(false);
    try {
      const tracks = await client.bake(generateFuzzCase(1));
      expect(tracks).not.toBeNull();
      if (tracks) {
        const sample = sampleBakedMotionAtUs(tracks, 123_500);
        expect(Number.isFinite(sample.cursorX)).toBe(true);
        expect(Number.isFinite(sample.cursorY)).toBe(true);
        expect(sample.cursorAlpha).toBeGreaterThanOrEqual(0);
        expect(sample.cursorAlpha).toBeLessThanOrEqual(1);
      }
    } finally {
      client.dispose();
    }
  });
});
