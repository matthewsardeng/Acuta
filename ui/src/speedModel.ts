import type {
  AudioWaveformPeaks,
  EditRange,
  SilenceRange,
  SpeedSegment,
} from "./ipc";
import {
  MIN_KEPT_CLIP_DURATION_US,
  clampUs,
  cutRangeFromEdits,
  effectiveEdits,
} from "./timelineModel";

export const SPEED_RATE_PRESETS = [
  0.5, 0.75, 1.25, 1.5, 2.0, 3.0, 4.0,
] as const;

export const MIN_SPEED_SEGMENT_DURATION_US = 250_000;

export function clampSpeedRate(rate: number): number {
  if (!Number.isFinite(rate) || rate <= 0) {
    return 1.0;
  }
  return Math.max(0.25, Math.min(4.0, Math.round(rate * 100) / 100));
}

export function normalizeSpeedSegments(
  segments: ReadonlyArray<SpeedSegment>,
  durationUs: number,
): Array<SpeedSegment> {
  const safeDur = Math.max(1, Math.round(durationUs));
  const out: Array<SpeedSegment> = [];
  for (const seg of segments) {
    const startUs = clampUs(seg.start_us, 0, safeDur);
    const endUs = clampUs(seg.end_us, 0, safeDur);
    if (endUs > startUs) {
      out.push({
        id: seg.id,
        start_us: startUs,
        end_us: endUs,
        rate: clampSpeedRate(seg.rate),
      });
    }
  }
  out.sort((a, b) => a.start_us - b.start_us || a.end_us - b.end_us);
  return out;
}

export function effectiveSpeedRateAtUs(
  segments: ReadonlyArray<SpeedSegment>,
  timeUs: number,
): number {
  let rate = 1.0;
  for (const seg of segments) {
    if (timeUs >= seg.start_us && timeUs < seg.end_us) {
      rate = clampSpeedRate(seg.rate);
    }
  }
  return rate;
}

export function computeSpeedAdjustedDurationUs(
  edits: ReadonlyArray<EditRange>,
  speedSegments: ReadonlyArray<SpeedSegment> | undefined,
  fallbackDurationUs: number,
): number {
  const eff = effectiveEdits(edits, fallbackDurationUs);
  const speeds = normalizeSpeedSegments(
    speedSegments ?? [],
    Math.max(fallbackDurationUs, eff.at(-1)?.src_out_us ?? 1),
  );
  if (speeds.length === 0) {
    return eff.reduce(
      (sum, e) => sum + Math.max(0, e.src_out_us - e.src_in_us),
      0,
    );
  }

  let totalUs = 0;
  for (const edit of eff) {
    const points: Array<number> = [edit.src_in_us, edit.src_out_us];
    for (const s of speeds) {
      if (s.start_us > edit.src_in_us && s.start_us < edit.src_out_us) {
        points.push(s.start_us);
      }
      if (s.end_us > edit.src_in_us && s.end_us < edit.src_out_us) {
        points.push(s.end_us);
      }
    }
    points.sort((a, b) => a - b);

    for (let i = 0; i < points.length - 1; i += 1) {
      const subIn = points[i];
      const subOut = points[i + 1];
      const len = subOut - subIn;
      if (len <= 0) {
        continue;
      }
      const rate = effectiveSpeedRateAtUs(speeds, subIn + len / 2);
      totalUs +=
        Math.abs(rate - 1.0) < 1e-6 ? len : Math.max(1, Math.round(len / rate));
    }
  }
  return totalUs;
}

export function splitEditAtPlayhead(
  edits: ReadonlyArray<EditRange>,
  playheadUs: number,
  durationUs: number,
  minKeptUs = MIN_KEPT_CLIP_DURATION_US,
): Array<EditRange> | null {
  const safeDur = Math.max(1, Math.round(durationUs));
  const minPart = Math.max(1, Math.round(minKeptUs));
  const targetUs = clampUs(playheadUs, 0, safeDur);
  const base =
    edits.length > 0
      ? edits.map((e) => ({
          src_in_us: clampUs(e.src_in_us, 0, safeDur),
          src_out_us: clampUs(e.src_out_us, 0, safeDur),
        }))
      : [{ src_in_us: 0, src_out_us: safeDur }];

  let splitPerformed = false;
  const out: Array<EditRange> = [];
  for (const r of base) {
    if (
      !splitPerformed &&
      targetUs - r.src_in_us >= minPart &&
      r.src_out_us - targetUs >= minPart
    ) {
      out.push(
        { src_in_us: r.src_in_us, src_out_us: targetUs },
        { src_in_us: targetUs, src_out_us: r.src_out_us },
      );
      splitPerformed = true;
    } else if (r.src_out_us > r.src_in_us) {
      out.push(r);
    }
  }
  return splitPerformed ? out : null;
}

export function cutSilencesFromEdits(
  edits: ReadonlyArray<EditRange>,
  silences: ReadonlyArray<SilenceRange>,
  durationUs: number,
  minKeptUs = MIN_KEPT_CLIP_DURATION_US,
): Array<EditRange> | null {
  if (silences.length === 0) {
    return null;
  }
  let current = effectiveEdits(edits, durationUs);
  let changed = false;
  for (const s of silences) {
    if (s.end_us <= s.start_us) {
      continue;
    }
    const next = cutRangeFromEdits(
      current,
      s.start_us,
      s.end_us,
      durationUs,
      minKeptUs,
    );
    if (next) {
      current = next;
      changed = true;
    }
  }
  return changed ? current : null;
}

export function synthesizeFallbackWaveform(
  durationUs: number,
  bucketCount = 120,
): AudioWaveformPeaks {
  const safeBuckets = Math.max(16, Math.min(2048, Math.round(bucketCount)));
  const peaks: Array<number> = [];
  for (let i = 0; i < safeBuckets; i += 1) {
    const t = i / Math.max(1, safeBuckets - 1);
    const phrase = Math.sin(t * Math.PI * 6) * 0.5 + 0.5;
    const detail = Math.abs(Math.sin(i * 1.7 + 0.4));
    const pauseDip = t > 0.42 && t < 0.52 ? 0.04 : 1.0;
    peaks.push(Math.min(1, Math.max(0.02, phrase * detail * 0.85 * pauseDip)));
  }
  return {
    kind: "mic",
    start_us: 0,
    duration_us: Math.max(1, Math.round(durationUs)),
    bucket_count: safeBuckets,
    peaks,
  };
}
