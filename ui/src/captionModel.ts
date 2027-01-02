import type {
  CaptionPosition,
  CaptionSegment,
  CaptionSettings,
  CaptionStyle,
  CaptionWord,
} from "./ipc";

export const DEFAULT_CAPTION_SETTINGS: CaptionSettings = {
  enabled: false,
  style: "highlight_word",
  position: "bottom",
  font_size_px: 26,
  max_words_per_line: 6,
  model_id: "tiny.en",
  segments: [],
};

export interface CaptionBurnInInput {
  words: ReadonlyArray<string>;
  activeWordIndex: number | null;
  x: number;
  y: number;
  maxWidth: number;
  fontSizePx: number;
  style: "minimal" | "highlight_word" | "boxed";
}

export interface ActiveCaptionState {
  segment: CaptionSegment;
  words: Array<string>;
  activeWordIndex: number | null;
}

export function normalizeCaptionStyle(
  style: CaptionStyle | undefined,
): "minimal" | "highlight_word" | "boxed" {
  if (style === "minimal" || style === "boxed") {
    return style;
  }
  return "highlight_word";
}

export function resolveCaptionPositionY(
  position: CaptionPosition | undefined,
  canvasHeight: number,
): number {
  const h = Math.max(1, canvasHeight);
  switch (position) {
    case "top":
      return h * 0.12;
    case "center":
      return h * 0.5;
    default:
      return h * 0.84;
  }
}

export function syncSegmentWordsFromText(
  text: string,
  startUs: number,
  endUs: number,
): Array<CaptionWord> {
  const rawWords = text.trim().split(/\s+/).filter(Boolean);
  if (rawWords.length === 0) {
    return [];
  }
  const safeStart = Math.max(0, Math.round(startUs));
  const span = Math.max(rawWords.length, Math.round(endUs) - safeStart);
  const totalChars = rawWords.reduce(
    (sum, word) => sum + Math.max(1, word.length),
    0,
  );
  let cursor = safeStart;
  const out: Array<CaptionWord> = [];
  for (let i = 0; i < rawWords.length; i += 1) {
    const word = rawWords[i];
    const wEnd =
      i + 1 === rawWords.length
        ? safeStart + span
        : cursor +
          Math.max(
            1,
            Math.floor((span * Math.max(1, word.length)) / totalChars),
          );
    const clampedEnd = Math.max(cursor + 1, wEnd);
    out.push({
      start_us: cursor,
      end_us: clampedEnd,
      text: word,
    });
    cursor = clampedEnd;
  }
  return out;
}

export function createDefaultCaptionSegment(
  id: string,
  startUs: number,
  durationUs = 2_000_000,
): CaptionSegment {
  const start = Math.max(0, Math.round(startUs));
  const end = start + Math.max(500_000, Math.round(durationUs));
  const text = "New caption";
  return {
    id,
    start_us: start,
    end_us: end,
    text,
    words: syncSegmentWordsFromText(text, start, end),
  };
}

export function activeCaptionAtUs(
  settings: CaptionSettings | undefined,
  tUs: number,
): ActiveCaptionState | null {
  if (!settings?.enabled) {
    return null;
  }
  const seg = settings.segments.find(
    (s) => s.start_us <= tUs && tUs <= s.end_us && s.text.trim().length > 0,
  );
  if (!seg) {
    return null;
  }
  if (seg.words.length > 0) {
    const activeIdx = seg.words.findIndex(
      (w) => w.start_us <= tUs && tUs <= w.end_us,
    );
    return {
      segment: seg,
      words: seg.words.map((w) => w.text),
      activeWordIndex: activeIdx >= 0 ? activeIdx : null,
    };
  }
  return {
    segment: seg,
    words: seg.text.trim().split(/\s+/).filter(Boolean),
    activeWordIndex: null,
  };
}

function formatTimestamp(us: number, sep: "," | "."): string {
  const totalMs = Math.max(0, Math.floor(us / 1000));
  const ms = totalMs % 1000;
  const totalS = Math.floor(totalMs / 1000);
  const s = totalS % 60;
  const totalM = Math.floor(totalS / 60);
  const m = totalM % 60;
  const h = Math.floor(totalM / 60);
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}${sep}${String(ms).padStart(3, "0")}`;
}

export function formatCaptionsSrt(
  segments: ReadonlyArray<CaptionSegment>,
): string {
  const sorted = [...segments]
    .filter((s) => s.text.trim().length > 0)
    .sort((a, b) => a.start_us - b.start_us || a.end_us - b.end_us);
  return sorted
    .map((seg, i) => {
      const endUs = Math.max(seg.start_us + 1000, seg.end_us);
      return `${i + 1}\n${formatTimestamp(seg.start_us, ",")} --> ${formatTimestamp(endUs, ",")}\n${seg.text.trim()}\n`;
    })
    .join("\n");
}

export function formatCaptionsVtt(
  segments: ReadonlyArray<CaptionSegment>,
): string {
  const sorted = [...segments]
    .filter((s) => s.text.trim().length > 0)
    .sort((a, b) => a.start_us - b.start_us || a.end_us - b.end_us);
  const body = sorted
    .map((seg) => {
      const endUs = Math.max(seg.start_us + 1000, seg.end_us);
      return `${formatTimestamp(seg.start_us, ".")} --> ${formatTimestamp(endUs, ".")}\n${seg.text.trim()}\n`;
    })
    .join("\n");
  return `WEBVTT\n\n${body}`;
}

function parseTimestampUs(raw: string): number | null {
  const token = raw.trim().split(/\s+/)[0];
  if (!token) {
    return null;
  }
  const normalized = token.replace(",", ".");
  const dotIdx = normalized.indexOf(".");
  if (dotIdx < 0) {
    return null;
  }
  const hms = normalized.slice(0, dotIdx);
  const msRaw = normalized.slice(dotIdx + 1, dotIdx + 4);
  const msParsed = Number.parseInt(msRaw, 10);
  if (Number.isNaN(msParsed)) {
    return null;
  }
  const ms =
    msRaw.length === 1
      ? msParsed * 100
      : msRaw.length === 2
        ? msParsed * 10
        : msParsed;
  const parts = hms.split(":").map((p) => Number.parseInt(p, 10));
  if (parts.some((n) => Number.isNaN(n))) {
    return null;
  }
  let h: number;
  let m: number;
  let s: number;
  if (parts.length === 2) {
    h = 0;
    [m, s] = parts;
  } else if (parts.length === 3) {
    [h, m, s] = parts;
  } else {
    return null;
  }
  return (((h * 60 + m) * 60 + s) * 1000 + ms) * 1000;
}

export function parseSrtOrVtt(content: string): Array<CaptionSegment> {
  const blocks = content.replaceAll("\r\n", "\n").split(/\n\n+/);
  const segments: Array<CaptionSegment> = [];
  let idx = 1;
  for (const block of blocks) {
    const lines = block
      .split("\n")
      .map((l) => l.trim())
      .filter(Boolean);
    if (
      lines.length === 0 ||
      lines[0].startsWith("WEBVTT") ||
      lines[0].startsWith("NOTE")
    ) {
      continue;
    }
    const arrowIdx = lines.findIndex((l) => l.includes("-->"));
    if (arrowIdx < 0) {
      continue;
    }
    const [lhs, rhs] = lines[arrowIdx].split("-->");
    if (!lhs || !rhs) {
      continue;
    }
    const startUs = parseTimestampUs(lhs);
    const endUs = parseTimestampUs(rhs);
    if (startUs === null || endUs === null) {
      continue;
    }
    const text = lines
      .slice(arrowIdx + 1)
      .map((l) => l.replaceAll(/<[^>]*>/g, "").trim())
      .filter(Boolean)
      .join(" ");
    if (!text) {
      continue;
    }
    const safeEnd = Math.max(startUs + 100_000, endUs);
    segments.push({
      id: `cap-${idx}`,
      start_us: startUs,
      end_us: safeEnd,
      text,
      words: syncSegmentWordsFromText(text, startUs, safeEnd),
    });
    idx += 1;
  }
  return segments;
}
