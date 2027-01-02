import { describe, expect, it } from "vitest";
import {
  DEFAULT_CAPTION_SETTINGS,
  activeCaptionAtUs,
  createDefaultCaptionSegment,
  formatCaptionsSrt,
  formatCaptionsVtt,
  parseSrtOrVtt,
  resolveCaptionPositionY,
  syncSegmentWordsFromText,
} from "./captionModel";

describe("captionModel", () => {
  it("resolves active caption and word highlight index over time", () => {
    const words = syncSegmentWordsFromText(
      "Hello Acuta world",
      1_000_000,
      4_000_000,
    );
    expect(words).toHaveLength(3);
    const settings = {
      ...DEFAULT_CAPTION_SETTINGS,
      enabled: true,
      segments: [
        {
          id: "cap-1",
          start_us: 1_000_000,
          end_us: 4_000_000,
          text: "Hello Acuta world",
          words,
        },
      ],
    };

    expect(activeCaptionAtUs(settings, 500_000)).toBeNull();
    const first = activeCaptionAtUs(settings, words[0].start_us + 10);
    expect(first?.activeWordIndex).toBe(0);
    expect(first?.words).toEqual(["Hello", "Acuta", "world"]);
    const second = activeCaptionAtUs(settings, words[1].start_us + 10);
    expect(second?.activeWordIndex).toBe(1);
    const disabled = activeCaptionAtUs(
      { ...settings, enabled: false },
      2_000_000,
    );
    expect(disabled).toBeNull();
  });

  it("maps vertical positions and creates default segments", () => {
    expect(resolveCaptionPositionY("top", 1000)).toBeCloseTo(120, 4);
    expect(resolveCaptionPositionY("center", 1000)).toBeCloseTo(500, 4);
    expect(resolveCaptionPositionY("bottom", 1000)).toBeCloseTo(840, 4);
    const seg = createDefaultCaptionSegment("cap-new", 2_000_000, 1_500_000);
    expect(seg.end_us).toBe(3_500_000);
    expect(seg.words.length).toBeGreaterThanOrEqual(2);
  });

  it("round-trips SRT and VTT exports and imports", () => {
    const segs = [
      {
        id: "cap-1",
        start_us: 1_250_000,
        end_us: 3_500_000,
        text: "First caption line",
        words: [],
      },
      {
        id: "cap-2",
        start_us: 4_000_000,
        end_us: 6_120_000,
        text: "Second line",
        words: [],
      },
    ];
    const srt = formatCaptionsSrt(segs);
    expect(srt).toContain("00:00:01,250 --> 00:00:03,500");
    const parsedSrt = parseSrtOrVtt(srt);
    expect(parsedSrt).toHaveLength(2);
    expect(parsedSrt[0].text).toBe("First caption line");
    expect(parsedSrt[1].start_us).toBe(4_000_000);

    const vtt = formatCaptionsVtt(segs);
    expect(vtt.startsWith("WEBVTT\n\n")).toBe(true);
    expect(vtt).toContain("00:00:04.000 --> 00:00:06.120");
    const parsedVtt = parseSrtOrVtt(vtt);
    expect(parsedVtt).toHaveLength(2);
    expect(parsedVtt[1].text).toBe("Second line");
    expect(parsedVtt[0].words.length).toBeGreaterThan(0);
  });
});
