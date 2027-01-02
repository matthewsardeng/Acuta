import {
  COMPOSITOR_WGSL,
  MIP_DOWNSAMPLE_WGSL,
  PRELUDE_WEB_WGSL,
} from "virtual:recorder-shaders";
import { VECTOR_CURSOR_VIEWBOX_PX } from "./cursorAtlas";
import type {
  AnnotationItem,
  DeviceFrameKind,
  FrameBackground,
  PaddingSides,
  PrivacyMask,
  SourceCrop,
  WebcamSettings,
} from "./ipc";
import { computeWebcamPipRect } from "./webcamShortcutModel";
import type { BakedMotionTracks } from "./motionCoreWasm";
import { computeCroppedSourceRect } from "./zoom";

interface GpuTextureViewLike {
  readonly label?: string;
}
interface GpuTextureLike {
  createView(desc?: {
    baseMipLevel?: number;
    mipLevelCount?: number;
  }): GpuTextureViewLike;
  destroy(): void;
}
interface GpuBufferLike {
  destroy(): void;
}
interface GpuPipelineLike {
  getBindGroupLayout(index: number): unknown;
}
interface GpuRenderPassLike {
  setPipeline(p: GpuPipelineLike): void;
  setBindGroup(idx: number, bg: unknown): void;
  draw(vertexCount: number): void;
  end(): void;
}
interface GpuCommandEncoderLike {
  beginRenderPass(desc: {
    colorAttachments: Array<{
      view: GpuTextureViewLike;
      loadOp: "clear" | "load";
      storeOp: "store";
    }>;
  }): GpuRenderPassLike;
  finish(): unknown;
}
interface GpuDeviceLike {
  createShaderModule(desc: { code: string }): {
    getCompilationInfo(): Promise<{
      messages: Array<{ type: string; message: string }>;
    }>;
  };
  createRenderPipeline(desc: unknown): GpuPipelineLike;
  createSampler(desc: unknown): unknown;
  createTexture(desc: unknown): GpuTextureLike;
  createBuffer(desc: { size: number; usage: number }): GpuBufferLike;
  createBindGroup(desc: {
    layout: unknown;
    entries: Array<{ binding: number; resource: unknown }>;
  }): unknown;
  importExternalTexture(desc: { source: VideoFrame }): unknown;
  createCommandEncoder(): GpuCommandEncoderLike;
  queue: {
    writeBuffer(
      buf: GpuBufferLike,
      offset: number,
      data: ArrayBufferView,
    ): void;
    writeTexture(
      destination: { texture: GpuTextureLike; mipLevel?: number },
      data: ArrayBufferView,
      dataLayout: { bytesPerRow: number; rowsPerImage?: number },
      size: [number, number],
    ): void;
    submit(cmds: Array<unknown>): void;
  };
}
interface GpuCanvasContextLike {
  configure(desc: {
    device: GpuDeviceLike;
    format: string;
    colorSpace?: string;
    alphaMode?: string;
  }): void;
  getCurrentTexture(): GpuTextureLike;
}
interface NavigatorGpuLike {
  requestAdapter(opts?: { powerPreference?: string }): Promise<{
    requestDevice(): Promise<GpuDeviceLike>;
  } | null>;
  getPreferredCanvasFormat(): string;
}

const GPU_TEX_COPY_DST = 0x02;
const GPU_TEX_TEXTURE_BINDING = 0x04;
const GPU_TEX_RENDER_ATTACHMENT = 0x10;
const GPU_BUF_UNIFORM = 0x40;
const GPU_BUF_COPY_DST = 0x08;

export const COMPOSITOR_UNIFORMS_BYTE_SIZE = 752;
export const DEFAULT_RCAS_SHARPNESS = 0.35;
export const ONE_TO_ONE_EPSILON = 1e-4;
export const MAX_COMPOSITOR_MASKS = 4;
export const MAX_COMPOSITOR_ANNOTATIONS = 4;

import type { CaptionBurnInInput } from "./captionModel";

export type { CaptionBurnInInput };

export interface CalloutOverlayPlacement {
  x: number;
  y: number;
  width: number;
  height: number;
  fontSizePx: number;
  color: string;
  text: string;
}

export interface ShortcutHudBadgeInput {
  label: string;
  x: number;
  y: number;
  fontSizePx: number;
  opacity: number;
}

export function webcamShapeToFloat(
  shape: WebcamSettings["shape"] | undefined,
): number {
  switch (shape) {
    case "circle":
      return 1.0;
    case "rounded_rect":
      return 2.0;
    case "square":
      return 3.0;
    default:
      return 0.0;
  }
}

export function privacyMaskKindToFloat(
  kind: PrivacyMask["kind"] | undefined,
): number {
  switch (kind) {
    case "pixelate":
      return 1.0;
    case "blur":
      return 2.0;
    case "solid":
      return 3.0;
    default:
      return 0.0;
  }
}

export function annotationKindToFloat(
  kind: AnnotationItem["kind"] | undefined,
): number {
  switch (kind) {
    case "arrow":
      return 1.0;
    case "box":
      return 2.0;
    case "callout":
      return 3.0;
    default:
      return 0.0;
  }
}

export function rasterizeCalloutOverlayCanvas(
  outW: number,
  outH: number,
  contentRect: readonly [number, number, number, number],
  placements: ReadonlyArray<CalloutOverlayPlacement>,
  shortcutBadges: ReadonlyArray<ShortcutHudBadgeInput> = [],
  caption: CaptionBurnInInput | null = null,
): Uint8Array | null {
  const w = Math.max(1, Math.round(outW));
  const h = Math.max(1, Math.round(outH));
  const active = placements.filter(
    (p) => p.text.trim().length > 0 && p.width > 4 && p.height > 4,
  );
  const activeBadges = shortcutBadges.filter(
    (b) => b.label.trim().length > 0 && b.opacity > 0.01,
  );
  const hasCaption =
    caption !== null && caption.words.some((word) => word.trim().length > 0);
  if (active.length === 0 && activeBadges.length === 0 && !hasCaption) {
    return null;
  }
  const canvas =
    typeof OffscreenCanvas !== "undefined"
      ? new OffscreenCanvas(w, h)
      : typeof document !== "undefined"
        ? Object.assign(document.createElement("canvas"), {
            width: w,
            height: h,
          })
        : null;
  if (!canvas) {
    return null;
  }
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    return null;
  }
  ctx.clearRect(0, 0, w, h);
  ctx.save();
  ctx.beginPath();
  ctx.rect(
    contentRect[0],
    contentRect[1],
    Math.max(0, contentRect[2]),
    Math.max(0, contentRect[3]),
  );
  ctx.clip();
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";

  for (const p of active) {
    const fontPx = Math.min(54, Math.max(10, Math.round(p.fontSizePx)));
    const padX = Math.min(12, p.width * 0.14);
    const maxW = Math.max(12, p.width - padX * 2);
    ctx.font = `600 ${fontPx}px ui-sans-serif, system-ui, -apple-system, sans-serif`;
    ctx.fillStyle = p.color || "#FFFFFF";

    const words = p.text.trim().split(/\s+/);
    const lines: Array<string> = [];
    let cur = "";
    for (const word of words) {
      const candidate = cur ? `${cur} ${word}` : word;
      if (ctx.measureText(candidate).width <= maxW || !cur) {
        cur = candidate;
      } else {
        lines.push(cur);
        cur = word;
      }
    }
    if (cur) {
      lines.push(cur);
    }
    const lineH = fontPx * 1.24;
    const maxLines = Math.max(1, Math.floor((p.height - 8) / lineH));
    const shown = lines.slice(0, maxLines);
    const startY = p.y + p.height / 2 - ((shown.length - 1) * lineH) / 2;
    for (let i = 0; i < shown.length; i += 1) {
      ctx.fillText(shown[i], p.x + p.width / 2, startY + i * lineH, maxW);
    }
  }
  ctx.restore();

  for (const b of activeBadges) {
    const tokens = b.label
      .split("+")
      .map((s) => s.trim())
      .filter(Boolean);
    if (tokens.length === 0) {
      continue;
    }
    const fontPx = Math.min(36, Math.max(12, Math.round(b.fontSizePx)));
    const keyH = fontPx * 1.9;
    const keyPadX = fontPx * 0.62;
    const keyGap = fontPx * 0.45;
    const capPadX = fontPx * 0.5;
    const capPadY = fontPx * 0.35;
    ctx.save();
    ctx.globalAlpha = Math.min(1, Math.max(0, b.opacity));
    ctx.font = `600 ${fontPx}px ui-monospace, SFMono-Regular, Consolas, monospace`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    const keyWidths = tokens.map((t) =>
      Math.max(keyH, ctx.measureText(t).width + keyPadX * 2),
    );
    const totalW =
      keyWidths.reduce((s, kw) => s + kw, 0) +
      keyGap * Math.max(0, tokens.length - 1);
    const capW = totalW + capPadX * 2;
    const capH = keyH + capPadY * 2;
    const cx = Math.min(
      Math.max(capW / 2, w - capW / 2 - 8),
      Math.max(capW / 2 + 8, b.x),
    );
    const cy = Math.min(
      Math.max(capH / 2, h - capH / 2 - 8),
      Math.max(capH / 2 + 8, b.y),
    );
    const capX = cx - capW / 2;
    const capY = cy - capH / 2;
    ctx.fillStyle = "rgba(17, 18, 20, 0.9)";
    ctx.strokeStyle = "rgba(255, 255, 255, 0.32)";
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    ctx.roundRect(capX, capY, capW, capH, capH * 0.28);
    ctx.fill();
    ctx.stroke();

    let curX = capX + capPadX;
    const keyY = capY + capPadY;
    for (let i = 0; i < tokens.length; i += 1) {
      const kw = keyWidths[i];
      ctx.fillStyle = "#202126";
      ctx.strokeStyle = "rgba(255, 255, 255, 0.68)";
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      ctx.roundRect(curX, keyY, kw, keyH, keyH * 0.22);
      ctx.fill();
      ctx.stroke();
      ctx.fillStyle = "#FFFFFF";
      ctx.fillText(tokens[i], curX + kw / 2, keyY + keyH / 2);
      curX += kw + keyGap;
    }
    ctx.restore();
  }

  if (caption && hasCaption) {
    drawCaptionBurnIn(ctx, caption, w, h);
  }

  const img = ctx.getImageData(0, 0, w, h);
  const data = img.data;
  const premul = new Uint8Array(data.length);
  for (let i = 0; i < data.length; i += 4) {
    const a = data[i + 3];
    if (a === 255) {
      premul[i] = data[i];
      premul[i + 1] = data[i + 1];
      premul[i + 2] = data[i + 2];
      premul[i + 3] = 255;
    } else if (a > 0) {
      const f = a / 255;
      premul[i] = Math.round(data[i] * f);
      premul[i + 1] = Math.round(data[i + 1] * f);
      premul[i + 2] = Math.round(data[i + 2] * f);
      premul[i + 3] = a;
    }
  }
  return premul;
}

function drawCaptionBurnIn(
  ctx: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D,
  cap: CaptionBurnInInput,
  w: number,
  h: number,
): void {
  const fontPx = Math.min(54, Math.max(12, Math.round(cap.fontSizePx)));
  const wordGap = Math.max(fontPx * 0.34, 8);
  const pillPadX = fontPx * 0.28;
  const pillPadY = fontPx * 0.16;
  const padX = fontPx * 0.82;
  const padY = fontPx * 0.48;
  const lineH = fontPx * 1.48;
  const maxInnerW = Math.max(80, Math.min(cap.maxWidth - padX * 2, w - 32));

  ctx.save();
  ctx.font = `600 ${fontPx}px ui-sans-serif, system-ui, -apple-system, sans-serif`;
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";

  const lines: Array<Array<{ idx: number; text: string; width: number }>> = [];
  let cur: Array<{ idx: number; text: string; width: number }> = [];
  let curW = 0;
  for (let i = 0; i < cap.words.length; i += 1) {
    const text = cap.words[i].trim();
    if (!text) {
      continue;
    }
    const width = ctx.measureText(text).width;
    const extra = cur.length === 0 ? width : wordGap + width;
    if (cur.length > 0 && curW + extra > maxInnerW) {
      lines.push(cur);
      cur = [{ idx: i, text, width }];
      curW = width;
    } else {
      cur.push({ idx: i, text, width });
      curW += extra;
    }
  }
  if (cur.length > 0) {
    lines.push(cur);
  }
  if (lines.length === 0) {
    ctx.restore();
    return;
  }

  const lineWidths = lines.map(
    (line) =>
      line.reduce((s, item) => s + item.width, 0) +
      wordGap * Math.max(0, line.length - 1),
  );
  const boxW = Math.max(...lineWidths) + padX * 2;
  const boxH = lines.length * lineH - (lineH - fontPx) + padY * 2;
  const cx = Math.min(
    Math.max(boxW / 2, w - boxW / 2 - 12),
    Math.max(boxW / 2 + 12, cap.x),
  );
  const cy = Math.min(
    Math.max(boxH / 2, h - boxH / 2 - 12),
    Math.max(boxH / 2 + 12, cap.y),
  );
  const boxX = cx - boxW / 2;
  const boxY = cy - boxH / 2;

  ctx.beginPath();
  ctx.roundRect(
    boxX,
    boxY,
    boxW,
    boxH,
    cap.style === "boxed" ? fontPx * 0.24 : fontPx * 0.42,
  );
  if (cap.style === "minimal") {
    ctx.fillStyle = "rgba(17, 18, 20, 0.78)";
    ctx.fill();
  } else if (cap.style === "boxed") {
    ctx.fillStyle = "rgba(17, 18, 20, 0.94)";
    ctx.fill();
    ctx.strokeStyle = "rgba(255, 255, 255, 0.92)";
    ctx.lineWidth = 1.8;
    ctx.stroke();
  } else {
    ctx.fillStyle = "rgba(17, 18, 20, 0.86)";
    ctx.fill();
    ctx.strokeStyle = "rgba(255, 255, 255, 0.24)";
    ctx.lineWidth = 1.2;
    ctx.stroke();
  }

  for (let li = 0; li < lines.length; li += 1) {
    const line = lines[li];
    let wx = cx - lineWidths[li] / 2;
    const wy = boxY + padY + li * lineH + fontPx / 2;
    for (const word of line) {
      const isActive = cap.activeWordIndex === word.idx;
      if (cap.style === "highlight_word" && isActive) {
        ctx.fillStyle = "#FFFFFF";
        ctx.beginPath();
        ctx.roundRect(
          wx - pillPadX,
          wy - fontPx / 2 - pillPadY,
          word.width + pillPadX * 2,
          fontPx + pillPadY * 2,
          fontPx * 0.22,
        );
        ctx.fill();
        ctx.fillStyle = "#111214";
      } else if (cap.style === "highlight_word") {
        ctx.fillStyle = "rgba(255, 255, 255, 0.82)";
      } else {
        ctx.fillStyle = "#FFFFFF";
      }
      ctx.fillText(word.text, wx, wy);
      if (cap.style === "boxed" && isActive) {
        ctx.strokeStyle = "#FFFFFF";
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.moveTo(wx, wy + fontPx / 2 + 2);
        ctx.lineTo(wx + word.width, wy + fontPx / 2 + 2);
        ctx.stroke();
      }
      wx += word.width + wordGap;
    }
  }
  ctx.restore();
}

export function deviceFrameKindToFloat(
  kind: DeviceFrameKind | undefined,
): number {
  switch (kind) {
    case "window_dark":
      return 1.0;
    case "window_light":
      return 2.0;
    case "browser":
      return 3.0;
    case "phone":
      return 4.0;
    default:
      return 0.0;
  }
}

export type ClickEffectStyle =
  | "ripple"
  | "double_ring"
  | "spotlight"
  | "burst"
  | "unknown";

export function clickEffectStyleToFloat(
  style: ClickEffectStyle | undefined,
): number {
  switch (style) {
    case "double_ring":
      return 1.0;
    case "spotlight":
      return 2.0;
    case "burst":
      return 3.0;
    default:
      return 0.0;
  }
}

export type UpscaleMode = "catmull_rom" | "fsr1_easu" | "fsr1_easu_rcas";

export type ResamplingRegime =
  | "downscale_mip_catmull_rom"
  | "static_one_to_one_point"
  | "upscale_catmull_rom"
  | "upscale_fsr1_easu"
  | "upscale_fsr1_easu_rcas";

export interface CompositorShadowInput {
  blur: number;
  opacity: number;
  offsetY: number;
}

export interface CompositorCursorInput {
  srcX: number;
  srcY: number;
  baseSizeSrcPx?: number;
  scale: number;
  alpha: number;
  hotspotNormX: number;
  hotspotNormY: number;
  uvRect: readonly [number, number, number, number];
  isPremultiplied?: boolean;
  keepSizeConstantOnZoom?: boolean;
  swayRad?: number;
  velSrcX?: number;
  velSrcY?: number;
  motionBlurStrength?: number;

  textureKey?: string;
  textureWidth?: number;
  textureHeight?: number;
  textureRgba?: Uint8Array;
}

export interface CompositorRippleInput {
  srcX: number;
  srcY: number;
  radiusSrcPx: number;
  alpha: number;
  style?: ClickEffectStyle;
  color?: string;
  progress?: number;
}

export interface CompositorFrameParams {
  zoomScale?: number;
  centerNormX?: number;
  centerNormY?: number;
  paddingPx?: number;
  paddingSides?: PaddingSides | null;
  crop?: SourceCrop;
  deviceFrame?: DeviceFrameKind;
  cornerRadiusPx?: number;
  shadow?: CompositorShadowInput;
  background?: FrameBackground;
  bgImageDims?: { width: number; height: number; maxMip: number };
  cursor?: CompositorCursorInput;
  ripple?: CompositorRippleInput;
  privacyMasks?: ReadonlyArray<PrivacyMask>;
  annotations?: ReadonlyArray<AnnotationItem>;
  hasCalloutOverlayTex?: boolean;
  webcam?: WebcamSettings;
  isStatic?: boolean;
  upscaleMode?: UpscaleMode;
  rcasSharpness?: number;
}

export interface VideoFrameColorSpaceInfo {
  primaries: string | null;
  transfer: string | null;
  matrix: string | null;
  fullRange: boolean | null;
}

export function shouldCompensateBt709ExternalTransfer(
  cs: VideoFrameColorSpaceInfo | null | undefined,
): boolean {
  if (!cs || cs.matrix !== "bt709") {
    return false;
  }
  return cs.transfer !== "srgb" && cs.transfer !== "iec61966-2-1";
}

export function srgbToLinearChannel(c: number): number {
  const x = Math.min(1, Math.max(0, c));
  return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4;
}

export function parseHexColorLinear(hex: string): [number, number, number] {
  const s = hex.trim().replace(/^#/, "");
  let r: number;
  let g: number;
  let b: number;
  if (s.length === 6) {
    r = Number.parseInt(s.slice(0, 2), 16);
    g = Number.parseInt(s.slice(2, 4), 16);
    b = Number.parseInt(s.slice(4, 6), 16);
  } else if (s.length === 3) {
    r = Number.parseInt(s[0], 16) * 17;
    g = Number.parseInt(s[1], 16) * 17;
    b = Number.parseInt(s[2], 16) * 17;
  } else {
    return [0, 0, 0];
  }
  if (!Number.isFinite(r) || !Number.isFinite(g) || !Number.isFinite(b)) {
    return [0, 0, 0];
  }
  return [
    srgbToLinearChannel(r / 255),
    srgbToLinearChannel(g / 255),
    srgbToLinearChannel(b / 255),
  ];
}

export function upscaleModeToFloat(mode: UpscaleMode): number {
  if (mode === "fsr1_easu_rcas") {
    return 2.0;
  }
  if (mode === "fsr1_easu") {
    return 1.0;
  }
  return 0.0;
}

export function classifyResamplingRegime(
  sx: number,
  sy: number,
  isStatic: boolean,
  upscaleMode: UpscaleMode,
  rcasSharpness = DEFAULT_RCAS_SHARPNESS,
): ResamplingRegime {
  const isOneToOne =
    Math.abs(sx - 1.0) < ONE_TO_ONE_EPSILON &&
    Math.abs(sy - 1.0) < ONE_TO_ONE_EPSILON;
  if (isStatic && isOneToOne) {
    return "static_one_to_one_point";
  }
  if (Math.min(sx, sy) < 1.0 - ONE_TO_ONE_EPSILON) {
    if (upscaleMode === "fsr1_easu_rcas" && rcasSharpness > 1e-4) {
      return "upscale_fsr1_easu_rcas";
    }
    if (upscaleMode === "fsr1_easu" || upscaleMode === "fsr1_easu_rcas") {
      return "upscale_fsr1_easu";
    }
    return "upscale_catmull_rom";
  }
  return "downscale_mip_catmull_rom";
}

export function isCameraStaticHold(
  tracks: Pick<BakedMotionTracks, "durationMs" | "camCx" | "camCy" | "camZoom">,
  timeUs: number,
): boolean {
  const len = Math.min(
    tracks.durationMs,
    tracks.camCx.length,
    tracks.camCy.length,
    tracks.camZoom.length,
  );
  if (len <= 1) {
    return true;
  }
  const idx = Math.min(len - 1, Math.max(0, Math.floor(timeUs / 1000)));
  const prev = Math.max(0, idx - 1);
  const next = Math.min(len - 1, idx + 1);
  const dz = Math.max(
    Math.abs(tracks.camZoom[idx] - tracks.camZoom[prev]),
    Math.abs(tracks.camZoom[next] - tracks.camZoom[idx]),
  );
  const dcx = Math.max(
    Math.abs(tracks.camCx[idx] - tracks.camCx[prev]),
    Math.abs(tracks.camCx[next] - tracks.camCx[idx]),
  );
  const dcy = Math.max(
    Math.abs(tracks.camCy[idx] - tracks.camCy[prev]),
    Math.abs(tracks.camCy[next] - tracks.camCy[idx]),
  );
  return dz < 1e-5 && dcx < 1e-3 && dcy < 1e-3;
}

export function computeEffectiveCursorPx(
  srcW: number,
  srcH: number,
  outW: number,
  outH: number,
  zoomScale = 1.0,
  paddingPx = 0,
  baseSizeSrcPx = VECTOR_CURSOR_VIEWBOX_PX,
  cursorScale = 1.0,
  keepSizeConstantOnZoom = true,
): number {
  const safeSrcW = Math.max(1, srcW);
  const safeSrcH = Math.max(1, srcH);
  const safeOutW = Math.max(1, outW);
  const safeOutH = Math.max(1, outH);
  const maxPad = Math.max(0, (Math.min(safeOutW, safeOutH) - 2) * 0.5);
  const pad = Math.min(maxPad, Math.max(0, paddingPx));
  const availW = Math.max(1, safeOutW - 2 * pad);
  const availH = Math.max(1, safeOutH - 2 * pad);
  const fitScale = Math.min(availW / safeSrcW, availH / safeSrcH);
  const contentW = Math.min(
    safeOutW,
    Math.max(1, Math.round(safeSrcW * fitScale)),
  );
  const contentH = Math.min(
    safeOutH,
    Math.max(1, Math.round(safeSrcH * fitScale)),
  );
  const safeZoom = Number.isFinite(zoomScale) ? Math.max(1.0, zoomScale) : 1.0;
  const effZoom = keepSizeConstantOnZoom ? 1.0 : safeZoom;
  const sx = safeSrcW / effZoom / contentW;
  const sy = safeSrcH / effZoom / contentH;
  const srcSize = Math.max(0, baseSizeSrcPx) * Math.max(0, cursorScale);
  return Math.max(srcSize / Math.max(1e-6, sx), srcSize / Math.max(1e-6, sy));
}

export function computeCompositorUniforms(
  srcW: number,
  srcH: number,
  outW: number,
  outH: number,
  zoomScale = 1.0,
  centerNormX = 0.5,
  centerNormY = 0.5,
  isStatic = true,
  maxMip = 0,
  paddingPx = 0,
  upscaleMode: UpscaleMode = "catmull_rom",
  rcasSharpness = DEFAULT_RCAS_SHARPNESS,
  extras?: Pick<
    CompositorFrameParams,
    | "cornerRadiusPx"
    | "paddingSides"
    | "crop"
    | "deviceFrame"
    | "shadow"
    | "background"
    | "bgImageDims"
    | "cursor"
    | "ripple"
    | "privacyMasks"
    | "annotations"
    | "hasCalloutOverlayTex"
    | "webcam"
  >,
  outBuf?: Float32Array,
): Float32Array {
  const safeSrcW = Math.max(1, srcW);
  const safeSrcH = Math.max(1, srcH);
  const safeOutW = Math.max(1, outW);
  const safeOutH = Math.max(1, outH);

  const effCrop = computeCroppedSourceRect(safeSrcW, safeSrcH, extras?.crop);
  const cropX0 = effCrop.x;
  const cropY0 = effCrop.y;
  const effW = effCrop.width;
  const effH = effCrop.height;

  let padL = Math.max(0, extras?.paddingSides?.left ?? paddingPx);
  let padR = Math.max(0, extras?.paddingSides?.right ?? paddingPx);
  let padT = Math.max(0, extras?.paddingSides?.top ?? paddingPx);
  let padB = Math.max(0, extras?.paddingSides?.bottom ?? paddingPx);

  const maxPadX = Math.max(0, safeOutW - 16);
  if (padL + padR > maxPadX && padL + padR > 1e-5) {
    const s = maxPadX / (padL + padR);
    padL *= s;
    padR *= s;
  }
  const maxPadY = Math.max(0, safeOutH - 16);
  if (padT + padB > maxPadY && padT + padB > 1e-5) {
    const s = maxPadY / (padT + padB);
    padT *= s;
    padB *= s;
  }

  const boxW = Math.max(16, safeOutW - padL - padR);
  const boxH = Math.max(16, safeOutH - padT - padB);

  const frameKind = extras?.deviceFrame ?? "none";
  let chromeBarPx = 0;
  let bezelPx = 0;
  if (frameKind === "window_dark" || frameKind === "window_light") {
    chromeBarPx = Math.round(Math.min(44, Math.max(24, boxH * 0.038)));
    bezelPx = 1;
  } else if (frameKind === "browser") {
    chromeBarPx = Math.round(Math.min(52, Math.max(30, boxH * 0.046)));
    bezelPx = 1;
  } else if (frameKind === "phone") {
    bezelPx = Math.round(
      Math.min(24, Math.max(10, Math.min(boxW, boxH) * 0.028)),
    );
  }

  const availW = Math.max(1, boxW - 2 * bezelPx);
  const availH = Math.max(1, boxH - chromeBarPx - 2 * bezelPx);

  const fitScale = Math.min(availW / effW, availH / effH);
  const contentW = Math.min(safeOutW, Math.max(1, Math.round(effW * fitScale)));
  const contentH = Math.min(safeOutH, Math.max(1, Math.round(effH * fitScale)));
  const frameW = contentW + 2 * bezelPx;
  const frameH = contentH + chromeBarPx + 2 * bezelPx;
  const frameX = Math.floor(padL + (boxW - frameW) * 0.5);
  const frameY = Math.floor(padT + (boxH - frameH) * 0.5);
  const contentX = frameX + bezelPx;
  const contentY = frameY + bezelPx + chromeBarPx;

  const safeZoom = Number.isFinite(zoomScale) ? Math.max(1.0, zoomScale) : 1.0;
  const visibleW = effW / safeZoom;
  const visibleH = effH / safeZoom;
  const sx = visibleW / contentW;
  const sy = visibleH / contentH;

  const cx = Math.min(1, Math.max(0, centerNormX)) * safeSrcW;
  const cy = Math.min(1, Math.max(0, centerNormY)) * safeSrcH;
  const maxRelX = Math.max(0, effW - visibleW);
  const maxRelY = Math.max(0, effH - visibleH);
  const rawRelX = Math.min(maxRelX, Math.max(0, cx - cropX0 - visibleW * 0.5));
  const rawRelY = Math.min(maxRelY, Math.max(0, cy - cropY0 - visibleH * 0.5));

  const snapAxis = (raw: number, s: number, maxC: number): number => {
    if (Math.abs(s - 1.0) < ONE_TO_ONE_EPSILON) {
      return Math.min(Math.floor(maxC), Math.max(0, Math.round(raw)));
    }
    return Math.min(maxC, Math.max(0, Math.round(raw / s) * s));
  };

  const relX = isStatic ? snapAxis(rawRelX, sx, maxRelX) : rawRelX;
  const relY = isStatic ? snapAxis(rawRelY, sy, maxRelY) : rawRelY;

  const viewX = cropX0 + relX;
  const viewY = cropY0 + relY;
  const tx = viewX - contentX * sx;
  const ty = viewY - contentY * sy;
  const safeSharp = Number.isFinite(rcasSharpness)
    ? Math.min(1.0, Math.max(0.0, rcasSharpness))
    : DEFAULT_RCAS_SHARPNESS;

  const cornerRadius = Math.min(
    Math.min(contentW, contentH) * 0.5,
    Math.max(0, extras?.cornerRadiusPx ?? 0),
  );
  const shadowBlur = Math.max(0, extras?.shadow?.blur ?? 0);
  const shadowOpacity = Math.min(1, Math.max(0, extras?.shadow?.opacity ?? 0));
  const shadowOffsetY = Number.isFinite(extras?.shadow?.offsetY)
    ? (extras?.shadow?.offsetY ?? 0)
    : 0;

  let bgKind = 0;
  let bgAngleRad = (135 * Math.PI) / 180;
  let bgStopCount = 1;
  const bgStops: Array<[number, number, number, number]> = [
    [0, 0, 0, 0],
    [0, 0, 0, 1],
    [0, 0, 0, 1],
    [0, 0, 0, 1],
  ];
  const bg = extras?.background;
  if (bg?.kind === "solid") {
    bgKind = 0;
    const [r, g, b] = parseHexColorLinear(bg.color);
    bgStops[0] = [r, g, b, 0];
  } else if (bg?.kind === "gradient") {
    bgKind = 1;
    bgAngleRad = ((bg.angle_deg ?? 135) * Math.PI) / 180;
    const sorted = [...(bg.stops ?? [])]
      .sort((a, b) => a.offset - b.offset)
      .slice(0, 4);
    bgStopCount = Math.max(1, sorted.length);
    for (let i = 0; i < sorted.length; i += 1) {
      const [r, g, b] = parseHexColorLinear(sorted[i].color);
      const off = Math.min(1, Math.max(0, sorted[i].offset));
      bgStops[i] = [r, g, b, off];
    }
    if (sorted.length === 1) {
      bgStops[1] = [bgStops[0][0], bgStops[0][1], bgStops[0][2], 1];
      bgStopCount = 2;
    }
  } else if (bg?.kind === "image") {
    bgKind = extras?.bgImageDims ? 2 : 0;
    bgStops[0] = [0.007, 0.007, 0.008, 0];
  }

  const bgImgW = Math.max(1, extras?.bgImageDims?.width ?? 1);
  const bgImgH = Math.max(1, extras?.bgImageDims?.height ?? 1);
  const bgMaxMip = Math.max(0, extras?.bgImageDims?.maxMip ?? 0);

  const invSx = 1 / Math.max(1e-6, sx);
  const invSy = 1 / Math.max(1e-6, sy);
  let cursorDrawX = 0;
  let cursorDrawY = 0;
  let cursorDrawW = 0;
  let cursorDrawH = 0;
  let cursorUv: readonly [number, number, number, number] = [0, 0, 1, 1];
  let cursorAlpha = 0;
  let cursorPremul = 1;
  let cursorSway = 0;
  let cursorBlur = 0;
  let cursorVelOutX = 0;
  let cursorVelOutY = 0;
  if (extras?.cursor && extras.cursor.alpha > 1e-4) {
    const c = extras.cursor;
    const outX = (c.srcX - tx) * invSx;
    const outY = (c.srcY - ty) * invSy;
    const basePx = Math.max(0, c.baseSizeSrcPx ?? VECTOR_CURSOR_VIEWBOX_PX);
    const sizeSrc = basePx * Math.max(0, c.scale);
    const constantOnZoom = c.keepSizeConstantOnZoom !== false;
    cursorDrawW = constantOnZoom
      ? sizeSrc * (contentW / effW)
      : sizeSrc * invSx;
    cursorDrawH = constantOnZoom
      ? sizeSrc * (contentH / effH)
      : sizeSrc * invSy;
    cursorDrawX = outX - c.hotspotNormX * cursorDrawW;
    cursorDrawY = outY - c.hotspotNormY * cursorDrawH;
    cursorUv = c.uvRect;
    cursorAlpha = Math.min(1, Math.max(0, c.alpha));
    cursorPremul = c.isPremultiplied === false ? 0 : 1;
    cursorSway = Math.max(-0.5, Math.min(0.5, c.swayRad ?? 0));
    cursorBlur = Math.max(0, Math.min(1, c.motionBlurStrength ?? 0));
    cursorVelOutX = (c.velSrcX ?? 0) * invSx;
    cursorVelOutY = (c.velSrcY ?? 0) * invSy;
  }

  let rippleOutX = 0;
  let rippleOutY = 0;
  let rippleRadiusOut = 0;
  let rippleAlpha = 0;
  let rippleColorLin: [number, number, number] = [1, 1, 1];
  let rippleStyle = 0;
  let rippleProgress = 0;
  if (extras?.ripple && extras.ripple.alpha > 1e-4) {
    rippleOutX = (extras.ripple.srcX - tx) * invSx;
    rippleOutY = (extras.ripple.srcY - ty) * invSy;
    rippleRadiusOut =
      Math.max(0, extras.ripple.radiusSrcPx) * 0.5 * (invSx + invSy);
    rippleAlpha = Math.min(1, Math.max(0, extras.ripple.alpha));
    rippleColorLin = extras.ripple.color
      ? parseHexColorLinear(extras.ripple.color)
      : [1, 1, 1];
    rippleStyle = clickEffectStyleToFloat(extras.ripple.style);
    rippleProgress = Math.max(0, Math.min(1, extras.ripple.progress ?? 0));
  }

  const out = outBuf && outBuf.length >= 188 ? outBuf : new Float32Array(188);
  out.fill(0);
  out[0] = safeSrcW;
  out[1] = safeSrcH;
  out[2] = safeOutW;
  out[3] = safeOutH;

  out[4] = contentX;
  out[5] = contentY;
  out[6] = contentW;
  out[7] = contentH;

  out[8] = sx;
  out[9] = 0.0;
  out[10] = tx;
  out[11] = sx;

  out[12] = 0.0;
  out[13] = sy;
  out[14] = ty;
  out[15] = sy;

  out[16] = isStatic ? 1.0 : 0.0;
  out[17] = Math.max(0, maxMip);
  out[18] = upscaleModeToFloat(upscaleMode);
  out[19] = safeSharp;

  out[20] = cornerRadius;
  out[21] = shadowBlur;
  out[22] = shadowOpacity;
  out[23] = shadowOffsetY;

  out[24] = bgKind;
  out[25] = bgAngleRad;
  out[26] = bgStopCount;
  out[27] = bgMaxMip;

  out[28] = bgImgW;
  out[29] = bgImgH;
  out[30] = 0.0;
  out[31] = 0.0;

  out[32] = bgStops[0][0];
  out[33] = bgStops[0][1];
  out[34] = bgStops[0][2];
  out[35] = bgStops[0][3];
  out[36] = bgStops[1][0];
  out[37] = bgStops[1][1];
  out[38] = bgStops[1][2];
  out[39] = bgStops[1][3];
  out[40] = bgStops[2][0];
  out[41] = bgStops[2][1];
  out[42] = bgStops[2][2];
  out[43] = bgStops[2][3];
  out[44] = bgStops[3][0];
  out[45] = bgStops[3][1];
  out[46] = bgStops[3][2];
  out[47] = bgStops[3][3];

  out[48] = cursorDrawX;
  out[49] = cursorDrawY;
  out[50] = cursorDrawW;
  out[51] = cursorDrawH;

  out[52] = cursorUv[0];
  out[53] = cursorUv[1];
  out[54] = cursorUv[2];
  out[55] = cursorUv[3];

  out[56] = cursorAlpha;
  out[57] = cursorPremul;
  out[58] = cursorSway;
  out[59] = cursorBlur;

  out[60] = rippleOutX;
  out[61] = rippleOutY;
  out[62] = rippleRadiusOut;
  out[63] = rippleAlpha;

  out[64] = rippleColorLin[0];
  out[65] = rippleColorLin[1];
  out[66] = rippleColorLin[2];
  out[67] = rippleStyle;

  out[68] = cursorVelOutX;
  out[69] = cursorVelOutY;
  out[70] = rippleProgress;
  out[71] = 0.0;

  out[72] = deviceFrameKindToFloat(frameKind);
  out[73] = chromeBarPx;
  out[74] = bezelPx;
  out[75] = 0.0;

  const masks = (extras?.privacyMasks ?? []).slice(0, MAX_COMPOSITOR_MASKS);
  const annots = (extras?.annotations ?? []).slice(
    0,
    MAX_COMPOSITOR_ANNOTATIONS,
  );
  out[76] = masks.length;
  out[77] = annots.length;
  out[78] = extras?.hasCalloutOverlayTex ? 1.0 : 0.0;
  out[79] = 0.0;

  for (let i = 0; i < masks.length; i += 1) {
    const m = masks[i];
    const mx = Math.min(1, Math.max(0, m.x));
    const my = Math.min(1, Math.max(0, m.y));
    const mw = Math.min(1 - mx, Math.max(0, m.width));
    const mh = Math.min(1 - my, Math.max(0, m.height));
    const rBase = 80 + i * 4;
    out[rBase] = mx * safeSrcW;
    out[rBase + 1] = my * safeSrcH;
    out[rBase + 2] = (mx + mw) * safeSrcW;
    out[rBase + 3] = (my + mh) * safeSrcH;

    const sBase = 96 + i * 4;
    out[sBase] = privacyMaskKindToFloat(m.kind);
    out[sBase + 1] = Math.min(64, Math.max(2, m.strength || 18));
    out[sBase + 2] = Math.min(64, Math.max(0, m.corner_radius_px || 0));
    out[sBase + 3] = 0.0;

    const [mr, mg, mb] = parseHexColorLinear(m.color || "#111214");
    const cBase = 112 + i * 4;
    out[cBase] = mr;
    out[cBase + 1] = mg;
    out[cBase + 2] = mb;
    out[cBase + 3] = 1.0;
  }

  const strokeScale = 0.5 * (contentW / effW + contentH / effH);
  for (let i = 0; i < annots.length; i += 1) {
    const a = annots[i];
    const sx0 = Math.min(1, Math.max(0, a.x)) * safeSrcW;
    const sy0 = Math.min(1, Math.max(0, a.y)) * safeSrcH;
    const sx1 = Math.min(1, Math.max(0, a.x2)) * safeSrcW;
    const sy1 = Math.min(1, Math.max(0, a.y2)) * safeSrcH;
    const gBase = 128 + i * 4;
    out[gBase] = (sx0 - tx) * invSx;
    out[gBase + 1] = (sy0 - ty) * invSy;
    out[gBase + 2] = (sx1 - tx) * invSx;
    out[gBase + 3] = (sy1 - ty) * invSy;

    const sBase = 144 + i * 4;
    out[sBase] = annotationKindToFloat(a.kind);
    out[sBase + 1] = Math.max(
      2.0,
      Math.max(1.0, a.stroke_width_px || 4) * strokeScale,
    );
    out[sBase + 2] = a.kind === "callout" ? 10.0 : a.kind === "box" ? 8.0 : 0.0;
    out[sBase + 3] = 0.0;

    const [ar, ag, ab] = parseHexColorLinear(a.color || "#FFFFFF");
    const cBase = 160 + i * 4;
    out[cBase] = ar;
    out[cBase + 1] = ag;
    out[cBase + 2] = ab;
    out[cBase + 3] = 1.0;
  }

  const wc = extras?.webcam;
  if (wc?.enabled) {
    const pip = computeWebcamPipRect(
      wc,
      safeOutW,
      safeOutH,
      safeZoom,
      centerNormX,
      centerNormY,
    );
    if (pip) {
      out[79] = Math.min(1, Math.max(0, wc.shadow_opacity ?? 0.45));
      out[176] = pip.x;
      out[177] = pip.y;
      out[178] = pip.width;
      out[179] = pip.height;
      out[180] = webcamShapeToFloat(wc.shape);
      out[181] = pip.radiusPx;
      out[182] = wc.mirror_x ? 1.0 : 0.0;
      out[183] = Math.min(2.5, Math.max(1.0, wc.crop_zoom || 1.0));
      const [br, bg, bb] = parseHexColorLinear(wc.border_color || "#FFFFFF");
      out[184] = br;
      out[185] = bg;
      out[186] = bb;
      out[187] = Math.min(12, Math.max(0, wc.border_width_px ?? 2));
    }
  }
  return out;
}

export function isWebGpuAvailable(): boolean {
  return (
    typeof navigator !== "undefined" &&
    Boolean((navigator as unknown as { gpu?: NavigatorGpuLike }).gpu)
  );
}

export class WebGpuPreviewRenderer {
  private device: GpuDeviceLike;
  private context: GpuCanvasContextLike;
  private pass0Pipe: GpuPipelineLike;
  private pass0Bt709Pipe: GpuPipelineLike;
  private mipPipe: GpuPipelineLike;
  private compPipe: GpuPipelineLike;
  private compLinearPipe: GpuPipelineLike;
  private rcasPipe: GpuPipelineLike;
  private linearSampler: unknown;
  private uniformBuf: GpuBufferLike;

  private uniformScratch = new Float32Array(188);
  private workingTex: GpuTextureLike | null = null;
  private workingFullView: GpuTextureViewLike | null = null;
  private workingMipViews: Array<GpuTextureViewLike> = [];
  private mipBindGroups: Array<unknown> = [];
  private workingW = 0;
  private workingH = 0;
  private mipCount = 1;
  private lastUploadedFrame: VideoFrame | null = null;
  private lastUploadedTimestamp: number | null = null;
  private generatedMipCount = 0;

  private rcasTex: GpuTextureLike | null = null;
  private rcasView: GpuTextureViewLike | null = null;
  private rcasW = 0;
  private rcasH = 0;

  private defaultBgTex: GpuTextureLike;
  private defaultBgView: GpuTextureViewLike;
  private bgImageTex: GpuTextureLike | null = null;
  private bgImageView: GpuTextureViewLike | null = null;
  private bgImageW = 0;
  private bgImageH = 0;
  private bgImageMipCount = 1;
  private bgImageKey: string | null = null;

  private defaultCursorTex: GpuTextureLike;
  private defaultCursorView: GpuTextureViewLike;
  private defaultOverlayTex: GpuTextureLike;
  private defaultOverlayView: GpuTextureViewLike;
  private overlayTex: GpuTextureLike | null = null;
  private overlayView: GpuTextureViewLike | null = null;
  private overlayW = 0;
  private overlayH = 0;
  private overlayKey: string | null = null;
  private defaultWebcamTex: GpuTextureLike;
  private defaultWebcamView: GpuTextureViewLike;
  private webcamTex: GpuTextureLike | null = null;
  private webcamView: GpuTextureViewLike | null = null;
  private webcamW = 0;
  private webcamH = 0;
  private cursorTexCache = new Map<
    string,
    { tex: GpuTextureLike; view: GpuTextureViewLike }
  >();
  private readonly maxCursorTexCache = 16;
  private activeCursorKey: string | null = null;

  private compBindGroup: unknown = null;
  private compBindGroupKey = "";
  private compLinearBindGroup: unknown = null;
  private compLinearBindGroupKey = "";
  private rcasBindGroup: unknown = null;
  private rcasBindGroupKey = "";

  public lastColorSpace: VideoFrameColorSpaceInfo | null = null;
  public missingTransferFlagged = false;

  private constructor(
    device: GpuDeviceLike,
    context: GpuCanvasContextLike,
    pass0Pipe: GpuPipelineLike,
    pass0Bt709Pipe: GpuPipelineLike,
    mipPipe: GpuPipelineLike,
    compPipe: GpuPipelineLike,
    compLinearPipe: GpuPipelineLike,
    rcasPipe: GpuPipelineLike,
    linearSampler: unknown,
    uniformBuf: GpuBufferLike,
    defaultBgTex: GpuTextureLike,
    defaultCursorTex: GpuTextureLike,
    defaultOverlayTex: GpuTextureLike,
    defaultWebcamTex: GpuTextureLike,
  ) {
    this.device = device;
    this.context = context;
    this.pass0Pipe = pass0Pipe;
    this.pass0Bt709Pipe = pass0Bt709Pipe;
    this.mipPipe = mipPipe;
    this.compPipe = compPipe;
    this.compLinearPipe = compLinearPipe;
    this.rcasPipe = rcasPipe;
    this.linearSampler = linearSampler;
    this.uniformBuf = uniformBuf;
    this.defaultBgTex = defaultBgTex;
    this.defaultBgView = defaultBgTex.createView();
    this.defaultCursorTex = defaultCursorTex;
    this.defaultCursorView = defaultCursorTex.createView();
    this.defaultOverlayTex = defaultOverlayTex;
    this.defaultOverlayView = defaultOverlayTex.createView();
    this.defaultWebcamTex = defaultWebcamTex;
    this.defaultWebcamView = defaultWebcamTex.createView();
  }

  static async create(
    canvas: HTMLCanvasElement,
  ): Promise<WebGpuPreviewRenderer> {
    const gpu = (navigator as unknown as { gpu?: NavigatorGpuLike }).gpu;
    if (!gpu) {
      throw new Error("WebGPU is not available in this browser");
    }
    const adapter = await gpu.requestAdapter({
      powerPreference: "high-performance",
    });
    if (!adapter) {
      throw new Error("Failed to acquire WebGPU adapter");
    }
    const device = await adapter.requestDevice();
    const context = canvas.getContext(
      "webgpu",
    ) as unknown as GpuCanvasContextLike | null;
    if (!context) {
      throw new Error("Failed to create WebGPU canvas context");
    }

    const canvasFormat = gpu.getPreferredCanvasFormat();
    context.configure({
      device,
      format: canvasFormat,
      colorSpace: "srgb",
      alphaMode: "opaque",
    });

    const pass0Mod = device.createShaderModule({ code: PRELUDE_WEB_WGSL });
    const mipMod = device.createShaderModule({ code: MIP_DOWNSAMPLE_WGSL });
    const compMod = device.createShaderModule({ code: COMPOSITOR_WGSL });

    for (const [label, mod] of [
      ["prelude_web.wgsl", pass0Mod],
      ["mip_downsample", mipMod],
      ["compositor.wgsl", compMod],
    ] as const) {
      const info = await mod.getCompilationInfo();
      const errs = info.messages.filter((m) => m.type === "error");
      if (errs.length > 0) {
        throw new Error(
          `${label} WGSL error: ${errs.map((e) => e.message).join("; ")}`,
        );
      }
    }

    const pass0Pipe = device.createRenderPipeline({
      layout: "auto",
      vertex: { module: pass0Mod, entryPoint: "vs_fullscreen" },
      fragment: {
        module: pass0Mod,
        entryPoint: "fs_pass0_web",
        targets: [{ format: "rgba16float" }],
      },
    });

    const pass0Bt709Pipe = device.createRenderPipeline({
      layout: "auto",
      vertex: { module: pass0Mod, entryPoint: "vs_fullscreen" },
      fragment: {
        module: pass0Mod,
        entryPoint: "fs_pass0_web_bt709",
        targets: [{ format: "rgba16float" }],
      },
    });

    const mipPipe = device.createRenderPipeline({
      layout: "auto",
      vertex: { module: mipMod, entryPoint: "vs_mip" },
      fragment: {
        module: mipMod,
        entryPoint: "fs_mip",
        targets: [{ format: "rgba16float" }],
      },
    });

    const compPipe = device.createRenderPipeline({
      layout: "auto",
      vertex: { module: compMod, entryPoint: "vs_compositor" },
      fragment: {
        module: compMod,
        entryPoint: "fs_compositor",
        targets: [{ format: canvasFormat }],
      },
    });

    const compLinearPipe = device.createRenderPipeline({
      layout: "auto",
      vertex: { module: compMod, entryPoint: "vs_compositor" },
      fragment: {
        module: compMod,
        entryPoint: "fs_compositor_linear",
        targets: [{ format: "rgba16float" }],
      },
    });

    const rcasPipe = device.createRenderPipeline({
      layout: "auto",
      vertex: { module: compMod, entryPoint: "vs_compositor" },
      fragment: {
        module: compMod,
        entryPoint: "fs_rcas",
        targets: [{ format: canvasFormat }],
      },
    });

    const linearSampler = device.createSampler({
      magFilter: "linear",
      minFilter: "linear",
      mipmapFilter: "linear",
      addressModeU: "clamp-to-edge",
      addressModeV: "clamp-to-edge",
    });

    const uniformBuf = device.createBuffer({
      size: COMPOSITOR_UNIFORMS_BYTE_SIZE,
      usage: GPU_BUF_UNIFORM | GPU_BUF_COPY_DST,
    });

    const defaultBgTex = device.createTexture({
      size: [1, 1],
      mipLevelCount: 1,
      format: "rgba16float",
      usage: GPU_TEX_TEXTURE_BINDING | GPU_TEX_COPY_DST,
    });
    device.queue.writeTexture(
      { texture: defaultBgTex },
      new Uint16Array([0, 0, 0, 0x3c_00]),
      { bytesPerRow: 8, rowsPerImage: 1 },
      [1, 1],
    );

    const defaultCursorTex = device.createTexture({
      size: [1, 1],
      mipLevelCount: 1,
      format: "rgba8unorm",
      usage: GPU_TEX_TEXTURE_BINDING | GPU_TEX_COPY_DST,
    });
    device.queue.writeTexture(
      { texture: defaultCursorTex },
      new Uint8Array([0, 0, 0, 0]),
      { bytesPerRow: 4, rowsPerImage: 1 },
      [1, 1],
    );

    const defaultOverlayTex = device.createTexture({
      size: [1, 1],
      mipLevelCount: 1,
      format: "rgba8unorm",
      usage: GPU_TEX_TEXTURE_BINDING | GPU_TEX_COPY_DST,
    });
    device.queue.writeTexture(
      { texture: defaultOverlayTex },
      new Uint8Array([0, 0, 0, 0]),
      { bytesPerRow: 4, rowsPerImage: 1 },
      [1, 1],
    );

    const defaultWebcamTex = device.createTexture({
      size: [1, 1],
      mipLevelCount: 1,
      format: "rgba8unorm",
      usage: GPU_TEX_TEXTURE_BINDING | GPU_TEX_COPY_DST,
    });
    device.queue.writeTexture(
      { texture: defaultWebcamTex },
      new Uint8Array([0, 0, 0, 0]),
      { bytesPerRow: 4, rowsPerImage: 1 },
      [1, 1],
    );

    return new WebGpuPreviewRenderer(
      device,
      context,
      pass0Pipe,
      pass0Bt709Pipe,
      mipPipe,
      compPipe,
      compLinearPipe,
      rcasPipe,
      linearSampler,
      uniformBuf,
      defaultBgTex,
      defaultCursorTex,
      defaultOverlayTex,
      defaultWebcamTex,
    );
  }

  setBackgroundImage(
    key: string,
    width: number,
    height: number,
    rgbaSrgb: Uint8Array,
  ): void {
    if (this.bgImageKey === key && this.bgImageTex) {
      return;
    }
    const w = Math.max(1, Math.floor(width));
    const h = Math.max(1, Math.floor(height));
    const staging = this.device.createTexture({
      size: [w, h],
      mipLevelCount: 1,
      format: "rgba8unorm-srgb",
      usage: GPU_TEX_TEXTURE_BINDING | GPU_TEX_COPY_DST,
    });
    this.device.queue.writeTexture(
      { texture: staging },
      rgbaSrgb,
      { bytesPerRow: w * 4, rowsPerImage: h },
      [w, h],
    );

    this.bgImageTex?.destroy();
    const mips = Math.floor(Math.log2(Math.max(w, h))) + 1;
    const target = this.device.createTexture({
      size: [w, h],
      mipLevelCount: mips,
      format: "rgba16float",
      usage: GPU_TEX_RENDER_ATTACHMENT | GPU_TEX_TEXTURE_BINDING,
    });

    const enc = this.device.createCommandEncoder();

    {
      const bg0 = this.device.createBindGroup({
        layout: this.mipPipe.getBindGroupLayout(0),
        entries: [
          { binding: 0, resource: staging.createView() },
          { binding: 1, resource: this.linearSampler },
        ],
      });
      const p = enc.beginRenderPass({
        colorAttachments: [
          {
            view: target.createView({ baseMipLevel: 0, mipLevelCount: 1 }),
            loadOp: "clear",
            storeOp: "store",
          },
        ],
      });
      p.setPipeline(this.mipPipe);
      p.setBindGroup(0, bg0);
      p.draw(3);
      p.end();
    }

    for (let lvl = 1; lvl < mips; lvl += 1) {
      const bgm = this.device.createBindGroup({
        layout: this.mipPipe.getBindGroupLayout(0),
        entries: [
          {
            binding: 0,
            resource: target.createView({
              baseMipLevel: lvl - 1,
              mipLevelCount: 1,
            }),
          },
          { binding: 1, resource: this.linearSampler },
        ],
      });
      const pm = enc.beginRenderPass({
        colorAttachments: [
          {
            view: target.createView({ baseMipLevel: lvl, mipLevelCount: 1 }),
            loadOp: "clear",
            storeOp: "store",
          },
        ],
      });
      pm.setPipeline(this.mipPipe);
      pm.setBindGroup(0, bgm);
      pm.draw(3);
      pm.end();
    }
    this.device.queue.submit([enc.finish()]);
    staging.destroy();

    this.bgImageTex = target;
    this.bgImageView = target.createView();
    this.bgImageW = w;
    this.bgImageH = h;
    this.bgImageMipCount = mips;
    this.bgImageKey = key;
    this.compBindGroup = null;
    this.rcasBindGroup = null;
  }

  clearBackgroundImage(): void {
    this.bgImageTex?.destroy();
    this.bgImageTex = null;
    this.bgImageView = null;
    this.bgImageW = 0;
    this.bgImageH = 0;
    this.bgImageMipCount = 1;
    this.bgImageKey = null;
    this.compBindGroup = null;
    this.rcasBindGroup = null;
  }

  setOverlayRgba(
    key: string,
    width: number,
    height: number,
    rgbaPremul: Uint8Array,
  ): void {
    if (this.overlayKey === key && this.overlayTex) {
      return;
    }
    const w = Math.max(1, Math.floor(width));
    const h = Math.max(1, Math.floor(height));
    if (!this.overlayTex || this.overlayW !== w || this.overlayH !== h) {
      this.overlayTex?.destroy();
      this.overlayTex = this.device.createTexture({
        size: [w, h],
        mipLevelCount: 1,
        format: "rgba8unorm",
        usage: GPU_TEX_TEXTURE_BINDING | GPU_TEX_COPY_DST,
      });
      this.overlayView = this.overlayTex.createView();
      this.overlayW = w;
      this.overlayH = h;
      this.compBindGroup = null;
      this.rcasBindGroup = null;
    }
    this.device.queue.writeTexture(
      { texture: this.overlayTex },
      rgbaPremul,
      { bytesPerRow: w * 4, rowsPerImage: h },
      [w, h],
    );
    this.overlayKey = key;
  }

  clearOverlay(): void {
    if (this.overlayKey === null && !this.overlayTex) {
      return;
    }
    this.overlayTex?.destroy();
    this.overlayTex = null;
    this.overlayView = null;
    this.overlayW = 0;
    this.overlayH = 0;
    this.overlayKey = null;
    this.compBindGroup = null;
    this.rcasBindGroup = null;
  }

  uploadWebcamSource(source: HTMLVideoElement): void {
    if (
      source.readyState < 2 ||
      source.videoWidth === 0 ||
      source.videoHeight === 0
    ) {
      return;
    }
    const maxEdge = 480;
    const fit = Math.min(
      1,
      maxEdge / Math.max(source.videoWidth, source.videoHeight),
    );
    const w = Math.max(16, Math.round(source.videoWidth * fit));
    const h = Math.max(16, Math.round(source.videoHeight * fit));
    const scratch =
      typeof OffscreenCanvas !== "undefined"
        ? new OffscreenCanvas(w, h)
        : Object.assign(document.createElement("canvas"), {
            width: w,
            height: h,
          });
    const ctx = scratch.getContext("2d");
    if (!ctx) {
      return;
    }
    ctx.drawImage(source, 0, 0, w, h);
    const img = ctx.getImageData(0, 0, w, h);
    if (!this.webcamTex || this.webcamW !== w || this.webcamH !== h) {
      this.webcamTex?.destroy();
      this.webcamTex = this.device.createTexture({
        size: [w, h],
        mipLevelCount: 1,
        format: "rgba8unorm",
        usage: GPU_TEX_TEXTURE_BINDING | GPU_TEX_COPY_DST,
      });
      this.webcamView = this.webcamTex.createView();
      this.webcamW = w;
      this.webcamH = h;
      this.compBindGroup = null;
      this.rcasBindGroup = null;
    }
    this.device.queue.writeTexture(
      { texture: this.webcamTex },
      img.data,
      { bytesPerRow: w * 4, rowsPerImage: h },
      [w, h],
    );
  }

  clearWebcam(): void {
    if (!this.webcamTex) {
      return;
    }
    this.webcamTex.destroy();
    this.webcamTex = null;
    this.webcamView = null;
    this.webcamW = 0;
    this.webcamH = 0;
    this.compBindGroup = null;
    this.rcasBindGroup = null;
  }

  private ensureCursorTexture(
    key: string,
    width: number,
    height: number,
    rgba: Uint8Array,
  ): void {
    this.activeCursorKey = key;
    if (this.cursorTexCache.has(key)) {
      return;
    }
    const w = Math.max(1, Math.floor(width));
    const h = Math.max(1, Math.floor(height));
    const tex = this.device.createTexture({
      size: [w, h],
      mipLevelCount: 1,
      format: "rgba8unorm",
      usage: GPU_TEX_TEXTURE_BINDING | GPU_TEX_COPY_DST,
    });
    this.device.queue.writeTexture(
      { texture: tex },
      rgba,
      { bytesPerRow: w * 4, rowsPerImage: h },
      [w, h],
    );
    const view = tex.createView();
    this.cursorTexCache.set(key, { tex, view });
    while (this.cursorTexCache.size > this.maxCursorTexCache) {
      const oldestKey = this.cursorTexCache.keys().next().value;
      if (oldestKey === undefined || oldestKey === key) {
        break;
      }
      const entry = this.cursorTexCache.get(oldestKey);
      this.cursorTexCache.delete(oldestKey);
      entry?.tex.destroy();
    }
  }

  private ensureWorkingTexture(width: number, height: number): void {
    if (
      this.workingTex &&
      this.workingW === width &&
      this.workingH === height
    ) {
      return;
    }
    this.workingTex?.destroy();
    this.workingW = width;
    this.workingH = height;
    this.mipCount = Math.floor(Math.log2(Math.max(width, height))) + 1;
    const tex = this.device.createTexture({
      size: [width, height],
      mipLevelCount: this.mipCount,
      format: "rgba16float",
      usage: GPU_TEX_RENDER_ATTACHMENT | GPU_TEX_TEXTURE_BINDING,
    });
    this.workingTex = tex;
    this.workingFullView = tex.createView();
    this.workingMipViews = [];
    for (let lvl = 0; lvl < this.mipCount; lvl += 1) {
      this.workingMipViews.push(
        tex.createView({ baseMipLevel: lvl, mipLevelCount: 1 }),
      );
    }
    this.mipBindGroups = [];
    const mipLayout = this.mipPipe.getBindGroupLayout(0);
    for (let lvl = 1; lvl < this.mipCount; lvl += 1) {
      this.mipBindGroups.push(
        this.device.createBindGroup({
          layout: mipLayout,
          entries: [
            { binding: 0, resource: this.workingMipViews[lvl - 1] },
            { binding: 1, resource: this.linearSampler },
          ],
        }),
      );
    }
    this.lastUploadedFrame = null;
    this.lastUploadedTimestamp = null;
    this.generatedMipCount = 0;
    this.compBindGroup = null;
    this.compLinearBindGroup = null;
  }

  private ensureRcasTexture(width: number, height: number): GpuTextureLike {
    if (this.rcasTex && this.rcasW === width && this.rcasH === height) {
      return this.rcasTex;
    }
    this.rcasTex?.destroy();
    this.rcasW = width;
    this.rcasH = height;
    this.rcasTex = this.device.createTexture({
      size: [width, height],
      mipLevelCount: 1,
      format: "rgba16float",
      usage: GPU_TEX_RENDER_ATTACHMENT | GPU_TEX_TEXTURE_BINDING,
    });
    this.rcasView = this.rcasTex.createView();
    this.rcasBindGroup = null;
    return this.rcasTex;
  }

  resetUploadedFrame(): void {
    this.lastUploadedFrame = null;
    this.lastUploadedTimestamp = null;
    this.generatedMipCount = 0;
  }

  renderVideoFrame(
    frame: VideoFrame,
    outWidth: number,
    outHeight: number,
    params: CompositorFrameParams = {},
  ): void {
    if (frame.codedWidth === 0 || frame.codedHeight === 0) {
      return;
    }
    const srcW = Math.max(1, frame.displayWidth || frame.codedWidth);
    const srcH = Math.max(1, frame.displayHeight || frame.codedHeight);
    this.ensureWorkingTexture(srcW, srcH);

    const cs = frame.colorSpace;
    if (cs) {
      this.lastColorSpace = {
        primaries: cs.primaries ?? null,
        transfer: cs.transfer ?? null,
        matrix: cs.matrix ?? null,
        fullRange: cs.fullRange ?? null,
      };
      if (cs.transfer === null) {
        this.missingTransferFlagged = true;
      }
    }

    if (
      params.cursor?.textureKey &&
      params.cursor.textureRgba &&
      params.cursor.textureWidth &&
      params.cursor.textureHeight
    ) {
      this.ensureCursorTexture(
        params.cursor.textureKey,
        params.cursor.textureWidth,
        params.cursor.textureHeight,
        params.cursor.textureRgba,
      );
    } else {
      this.activeCursorKey = null;
    }

    const bgImageDims =
      this.bgImageTex && this.bgImageW > 0 && this.bgImageH > 0
        ? {
            width: this.bgImageW,
            height: this.bgImageH,
            maxMip: Math.max(0, this.bgImageMipCount - 1),
          }
        : params.bgImageDims;

    const isStatic = params.isStatic ?? true;
    const requestedUpscaleMode: UpscaleMode =
      params.upscaleMode ?? "catmull_rom";
    // During active playback/motion, downgrade 2-pass FSR1+RCAS to single-pass 9-tap Catmull-Rom;
    // snap back to full FSR1+RCAS on paused frames.
    const upscaleMode: UpscaleMode =
      !isStatic && requestedUpscaleMode === "fsr1_easu_rcas"
        ? "catmull_rom"
        : requestedUpscaleMode;
    const rcasSharpness = params.rcasSharpness ?? DEFAULT_RCAS_SHARPNESS;
    const uniforms = computeCompositorUniforms(
      srcW,
      srcH,
      outWidth,
      outHeight,
      params.zoomScale ?? 1.0,
      params.centerNormX ?? 0.5,
      params.centerNormY ?? 0.5,
      isStatic,
      this.mipCount - 1,
      params.paddingPx ?? 0,
      upscaleMode,
      rcasSharpness,
      {
        cornerRadiusPx: params.cornerRadiusPx,
        paddingSides: params.paddingSides,
        crop: params.crop,
        deviceFrame: params.deviceFrame,
        shadow: params.shadow,
        background: params.background,
        bgImageDims,
        cursor: params.cursor,
        ripple: params.ripple,
        privacyMasks: params.privacyMasks,
        annotations: params.annotations,
        hasCalloutOverlayTex: Boolean(
          params.hasCalloutOverlayTex && this.overlayView,
        ),
        webcam:
          params.webcam?.enabled && this.webcamView ? params.webcam : undefined,
      },
      this.uniformScratch,
    );
    this.device.queue.writeBuffer(this.uniformBuf, 0, uniforms);

    const workingTex = this.workingTex;
    const workingFullView = this.workingFullView;
    if (!workingTex || !workingFullView) {
      return;
    }

    const enc = this.device.createCommandEncoder();

    const frameChanged =
      frame !== this.lastUploadedFrame ||
      frame.timestamp !== this.lastUploadedTimestamp;

    if (frameChanged) {
      const activePass0Pipe = shouldCompensateBt709ExternalTransfer(
        this.lastColorSpace,
      )
        ? this.pass0Bt709Pipe
        : this.pass0Pipe;
      const extTex = this.device.importExternalTexture({ source: frame });
      const bg0 = this.device.createBindGroup({
        layout: activePass0Pipe.getBindGroupLayout(0),
        entries: [
          { binding: 0, resource: extTex },
          { binding: 1, resource: this.linearSampler },
        ],
      });
      const p0 = enc.beginRenderPass({
        colorAttachments: [
          {
            view: this.workingMipViews[0],
            loadOp: "clear",
            storeOp: "store",
          },
        ],
      });
      p0.setPipeline(activePass0Pipe);
      p0.setBindGroup(0, bg0);
      p0.draw(3);
      p0.end();

      this.lastUploadedFrame = frame;
      this.lastUploadedTimestamp = frame.timestamp;
      this.generatedMipCount = 1;
    }

    const sx = uniforms[11];
    const sy = uniforms[15];
    const maxRatio = Math.max(sx, sy);
    if (maxRatio > 1.0 + ONE_TO_ONE_EPSILON) {
      const neededMips = Math.min(
        this.mipCount,
        Math.max(1, Math.floor(Math.log2(maxRatio)) + 2),
      );
      if (neededMips > this.generatedMipCount) {
        const startLvl = Math.max(1, this.generatedMipCount);
        for (let level = startLvl; level < neededMips; level += 1) {
          const pm = enc.beginRenderPass({
            colorAttachments: [
              {
                view: this.workingMipViews[level],
                loadOp: "clear",
                storeOp: "store",
              },
            ],
          });
          pm.setPipeline(this.mipPipe);
          pm.setBindGroup(0, this.mipBindGroups[level - 1]);
          pm.draw(3);
          pm.end();
        }
        this.generatedMipCount = neededMips;
      }
    }

    const activeBgView = this.bgImageView ?? this.defaultBgView;
    const activeBgKey = this.bgImageKey ?? "__default_bg__";
    const cachedCursor = this.activeCursorKey
      ? this.cursorTexCache.get(this.activeCursorKey)
      : undefined;
    const activeCursorView = cachedCursor?.view ?? this.defaultCursorView;
    const activeCursorKey = cachedCursor
      ? (this.activeCursorKey ?? "__default_cur__")
      : "__default_cur__";
    const activeOverlayView = this.overlayView ?? this.defaultOverlayView;
    const activeOverlayKey = this.overlayView
      ? `${this.overlayW}x${this.overlayH}`
      : "__default_ovl__";
    const activeWebcamView = this.webcamView ?? this.defaultWebcamView;
    const activeWebcamKey = this.webcamView
      ? `${this.webcamW}x${this.webcamH}`
      : "__default_wc__";

    const regime = classifyResamplingRegime(
      sx,
      sy,
      isStatic,
      upscaleMode,
      rcasSharpness,
    );

    if (regime === "upscale_fsr1_easu_rcas") {
      this.ensureRcasTexture(Math.max(1, outWidth), Math.max(1, outHeight));
      const rcasView = this.rcasView;
      if (!rcasView) {
        return;
      }
      const linKey = `${this.workingW}x${this.workingH}`;
      if (!this.compLinearBindGroup || this.compLinearBindGroupKey !== linKey) {
        this.compLinearBindGroup = this.device.createBindGroup({
          layout: this.compLinearPipe.getBindGroupLayout(0),
          entries: [
            { binding: 0, resource: workingFullView },
            { binding: 1, resource: this.linearSampler },
            { binding: 2, resource: { buffer: this.uniformBuf } },
          ],
        });
        this.compLinearBindGroupKey = linKey;
      }
      const pc = enc.beginRenderPass({
        colorAttachments: [
          {
            view: rcasView,
            loadOp: "clear",
            storeOp: "store",
          },
        ],
      });
      pc.setPipeline(this.compLinearPipe);
      pc.setBindGroup(0, this.compLinearBindGroup);
      pc.draw(3);
      pc.end();

      const rcasKey = `${this.rcasW}x${this.rcasH}|${activeBgKey}|${activeCursorKey}|${activeOverlayKey}|${activeWebcamKey}`;
      if (!this.rcasBindGroup || this.rcasBindGroupKey !== rcasKey) {
        this.rcasBindGroup = this.device.createBindGroup({
          layout: this.rcasPipe.getBindGroupLayout(0),
          entries: [
            { binding: 0, resource: rcasView },
            { binding: 1, resource: this.linearSampler },
            { binding: 2, resource: { buffer: this.uniformBuf } },
            { binding: 3, resource: activeBgView },
            { binding: 4, resource: activeCursorView },
            { binding: 5, resource: activeOverlayView },
            { binding: 6, resource: activeWebcamView },
          ],
        });
        this.rcasBindGroupKey = rcasKey;
      }
      const pr = enc.beginRenderPass({
        colorAttachments: [
          {
            view: this.context.getCurrentTexture().createView(),
            loadOp: "clear",
            storeOp: "store",
          },
        ],
      });
      pr.setPipeline(this.rcasPipe);
      pr.setBindGroup(0, this.rcasBindGroup);
      pr.draw(3);
      pr.end();
    } else {
      const compKey = `${this.workingW}x${this.workingH}|${activeBgKey}|${activeCursorKey}|${activeOverlayKey}|${activeWebcamKey}`;
      if (!this.compBindGroup || this.compBindGroupKey !== compKey) {
        this.compBindGroup = this.device.createBindGroup({
          layout: this.compPipe.getBindGroupLayout(0),
          entries: [
            { binding: 0, resource: workingFullView },
            { binding: 1, resource: this.linearSampler },
            { binding: 2, resource: { buffer: this.uniformBuf } },
            { binding: 3, resource: activeBgView },
            { binding: 4, resource: activeCursorView },
            { binding: 5, resource: activeOverlayView },
            { binding: 6, resource: activeWebcamView },
          ],
        });
        this.compBindGroupKey = compKey;
      }
      const pc = enc.beginRenderPass({
        colorAttachments: [
          {
            view: this.context.getCurrentTexture().createView(),
            loadOp: "clear",
            storeOp: "store",
          },
        ],
      });
      pc.setPipeline(this.compPipe);
      pc.setBindGroup(0, this.compBindGroup);
      pc.draw(3);
      pc.end();
    }

    this.device.queue.submit([enc.finish()]);
  }

  destroy(): void {
    this.workingTex?.destroy();
    this.workingTex = null;
    this.workingFullView = null;
    this.workingMipViews = [];
    this.mipBindGroups = [];
    this.lastUploadedFrame = null;
    this.lastUploadedTimestamp = null;
    this.generatedMipCount = 0;
    this.rcasTex?.destroy();
    this.rcasTex = null;
    this.rcasView = null;
    this.bgImageTex?.destroy();
    this.bgImageTex = null;
    this.bgImageView = null;
    this.defaultBgTex.destroy();
    for (const entry of this.cursorTexCache.values()) {
      entry.tex.destroy();
    }
    this.cursorTexCache.clear();
    this.activeCursorKey = null;
    this.defaultCursorTex.destroy();
    this.overlayTex?.destroy();
    this.overlayTex = null;
    this.overlayView = null;
    this.overlayKey = null;
    this.defaultOverlayTex.destroy();
    this.webcamTex?.destroy();
    this.webcamTex = null;
    this.webcamView = null;
    this.defaultWebcamTex.destroy();
    this.compBindGroup = null;
    this.compLinearBindGroup = null;
    this.rcasBindGroup = null;
    this.uniformBuf.destroy();
  }
}
