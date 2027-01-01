import { describe, expect, it } from "vitest";
import {
  clampSpeedRate,
  computeSpeedAdjustedDurationUs,
  cutSilencesFromEdits,
  effectiveSpeedRateAtUs,
  normalizeSpeedSegments,
  splitEditAtPlayhead,
  synthesizeFallbackWaveform,
} from "./speedModel";

describe("speedModel", () => {
  it("clamps speed rates and normalizes speed segments", () => {
    expect(clampSpeedRate(0.1)).toBe(0.25);
    expect(clampSpeedRate(10)).toBe(4.0);
    expect(clampSpeedRate(Number.NaN)).toBe(1.0);
    expect(clampSpeedRate(1.5)).toBe(1.5);

    const norm = normalizeSpeedSegments(
      [
        { id: "b", start_us: 4_000_000, end_us: 6_000_000, rate: 2.0 },
        { id: "bad", start_us: 2_000_000, end_us: 2_000_000, rate: 1.5 },
        { id: "a", start_us: 500_000, end_us: 1_500_000, rate: 0.5 },
      ],
      10_000_000,
    );
    expect(norm.map((s) => s.id)).toEqual(["a", "b"]);
    expect(effectiveSpeedRateAtUs(norm, 0)).toBe(1.0);
    expect(effectiveSpeedRateAtUs(norm, 1_000_000)).toBe(0.5);
    expect(effectiveSpeedRateAtUs(norm, 5_000_000)).toBe(2.0);
  });

  it("computes speed-adjusted duration across mixed cuts and ramps", () => {
    const edits = [
      { src_in_us: 0, src_out_us: 2_000_000 },
      { src_in_us: 3_000_000, src_out_us: 5_000_000 },
    ];
    const speeds = [
      { id: "fast", start_us: 500_000, end_us: 1_500_000, rate: 2.0 },
      { id: "slow", start_us: 3_500_000, end_us: 4_500_000, rate: 0.5 },
    ];
    expect(computeSpeedAdjustedDurationUs(edits, speeds, 5_000_000)).toBe(
      4_500_000,
    );
    expect(computeSpeedAdjustedDurationUs(edits, [], 5_000_000)).toBe(
      4_000_000,
    );
  });

  it("splits edits at playhead while preserving minimum part length", () => {
    const edits = [{ src_in_us: 0, src_out_us: 4_000_000 }];
    expect(splitEditAtPlayhead(edits, 50_000, 4_000_000)).toBeNull();
    const split = splitEditAtPlayhead(edits, 2_000_000, 4_000_000);
    expect(split).toEqual([
      { src_in_us: 0, src_out_us: 2_000_000 },
      { src_in_us: 2_000_000, src_out_us: 4_000_000 },
    ]);
  });

  it("cuts silences safely without emptying clip", () => {
    const edits = [{ src_in_us: 0, src_out_us: 5_000_000 }];
    const silences = [
      { start_us: 1_000_000, end_us: 2_000_000 },
      { start_us: 3_500_000, end_us: 4_200_000 },
    ];
    const cut = cutSilencesFromEdits(edits, silences, 5_000_000);
    expect(cut).toEqual([
      { src_in_us: 0, src_out_us: 1_000_000 },
      { src_in_us: 2_000_000, src_out_us: 3_500_000 },
      { src_in_us: 4_200_000, src_out_us: 5_000_000 },
    ]);

    expect(
      cutSilencesFromEdits(
        edits,
        [{ start_us: 0, end_us: 4_950_000 }],
        5_000_000,
      ),
    ).toBeNull();
  });

  it("synthesizes deterministic fallback waveform", () => {
    const wf = synthesizeFallbackWaveform(10_000_000, 64);
    expect(wf.bucket_count).toBe(64);
    expect(wf.peaks.length).toBe(64);
    expect(wf.peaks.every((p) => p >= 0 && p <= 1)).toBe(true);
  });
});
