import type { AnnotationItem, PrivacyMask } from "./ipc";

export interface CanvasFallbackFrameParams {
  canvas: HTMLCanvasElement;
  video: HTMLVideoElement;
  bgColor: string;
  cornerRadiusPx: number;
  shadowBlurPx: number;
  shadowOffsetYPx: number;
  shadowOpacity: number;
  zoomScale: number;
  centerNormX: number;
  centerNormY: number;
  paddingPx: number;
  paddingSides?: {
    top: number;
    right: number;
    bottom: number;
    left: number;
  } | null;
  crop?: { left: number; top: number; right: number; bottom: number };
  deviceFrame?:
    | "none"
    | "window_dark"
    | "window_light"
    | "browser"
    | "phone"
    | "unknown";
  cursor?: {
    xNorm: number;
    yNorm: number;
    visible: boolean;
    scale: number;
    swayRad?: number;
    keepSizeConstantOnZoom?: boolean;
  };
  ripple?: {
    xNorm: number;
    yNorm: number;
    radiusPx: number;
    alpha: number;
    color?: string;
    style?: "ripple" | "double_ring" | "spotlight" | "burst" | "unknown";
    progress?: number;
  };
  privacyMasks?: ReadonlyArray<PrivacyMask>;
  annotations?: ReadonlyArray<AnnotationItem>;
}

function drawRoundedRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  const radius = Math.max(0, Math.min(r, w / 2, h / 2));
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.arcTo(x + w, y, x + w, y + h, radius);
  ctx.arcTo(x + w, y + h, x, y + h, radius);
  ctx.arcTo(x, y + h, x, y, radius);
  ctx.arcTo(x, y, x + w, y, radius);
  ctx.closePath();
}

export function renderCanvasFallbackFrame(
  params: CanvasFallbackFrameParams,
): boolean {
  const { canvas, video } = params;
  if (
    video.readyState < 2 ||
    video.videoWidth === 0 ||
    video.videoHeight === 0
  ) {
    return false;
  }
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    return false;
  }
  const cw = canvas.width;
  const ch = canvas.height;
  if (cw <= 0 || ch <= 0) {
    return false;
  }

  ctx.save();
  ctx.fillStyle = params.bgColor || "#121214";
  ctx.fillRect(0, 0, cw, ch);

  const padL = Math.max(0, params.paddingSides?.left ?? params.paddingPx);
  const padR = Math.max(0, params.paddingSides?.right ?? params.paddingPx);
  const padT = Math.max(0, params.paddingSides?.top ?? params.paddingPx);
  const padB = Math.max(0, params.paddingSides?.bottom ?? params.paddingPx);
  const chromeH =
    params.deviceFrame === "browser"
      ? 36
      : params.deviceFrame === "window_dark" ||
          params.deviceFrame === "window_light"
        ? 28
        : 0;
  const bezel = params.deviceFrame === "phone" ? 14 : 0;
  const availW = Math.max(16, cw - padL - padR - bezel * 2);
  const availH = Math.max(16, ch - padT - padB - chromeH - bezel * 2);
  const cropL = Math.min(0.45, Math.max(0, params.crop?.left ?? 0));
  const cropR = Math.min(0.45, Math.max(0, params.crop?.right ?? 0));
  const cropT = Math.min(0.45, Math.max(0, params.crop?.top ?? 0));
  const cropB = Math.min(0.45, Math.max(0, params.crop?.bottom ?? 0));
  const effX = cropL * video.videoWidth;
  const effY = cropT * video.videoHeight;
  const effW = Math.max(16, video.videoWidth * (1 - cropL - cropR));
  const effH = Math.max(16, video.videoHeight * (1 - cropT - cropB));
  const aspect = effW / effH;
  let drawW = availW;
  let drawH = drawW / aspect;
  if (drawH > availH) {
    drawH = availH;
    drawW = drawH * aspect;
  }
  const drawX = padL + bezel + (availW - drawW) / 2;
  const drawY = padT + bezel + chromeH + (availH - drawH) / 2;

  const frameX = drawX - bezel;
  const frameY = drawY - chromeH - bezel;
  const frameW = drawW + bezel * 2;
  const frameH = drawH + chromeH + bezel * 2;

  ctx.save();
  ctx.shadowColor = `rgba(0, 0, 0, ${Math.max(0, Math.min(1, params.shadowOpacity))})`;
  ctx.shadowBlur = Math.max(0, params.shadowBlurPx);
  ctx.shadowOffsetX = 0;
  ctx.shadowOffsetY = params.shadowOffsetYPx;
  drawRoundedRectPath(
    ctx,
    frameX,
    frameY,
    frameW,
    frameH,
    params.cornerRadiusPx,
  );
  ctx.fillStyle = params.deviceFrame === "window_light" ? "#e8e8ee" : "#16161b";
  ctx.fill();
  ctx.restore();

  ctx.save();
  drawRoundedRectPath(ctx, drawX, drawY, drawW, drawH, params.cornerRadiusPx);
  ctx.clip();

  const zoom = Math.max(1, params.zoomScale);
  const cropW = effW / zoom;
  const cropH = effH / zoom;
  const cx = Math.max(0, Math.min(1, params.centerNormX)) * video.videoWidth;
  const cy = Math.max(0, Math.min(1, params.centerNormY)) * video.videoHeight;
  const sx = Math.max(effX, Math.min(effX + effW - cropW, cx - cropW / 2));
  const sy = Math.max(effY, Math.min(effY + effH - cropH, cy - cropH / 2));

  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(video, sx, sy, cropW, cropH, drawX, drawY, drawW, drawH);

  const mapNormToCanvas = (nx: number, ny: number): [number, number] => [
    drawX + ((nx * video.videoWidth - sx) / cropW) * drawW,
    drawY + ((ny * video.videoHeight - sy) / cropH) * drawH,
  ];

  for (const m of (params.privacyMasks ?? []).slice(0, 4)) {
    const [mx0, my0] = mapNormToCanvas(m.x, m.y);
    const [mx1, my1] = mapNormToCanvas(m.x + m.width, m.y + m.height);
    const mw = Math.max(0, mx1 - mx0);
    const mh = Math.max(0, my1 - my0);
    if (mw < 2 || mh < 2) {
      continue;
    }
    ctx.save();
    drawRoundedRectPath(ctx, mx0, my0, mw, mh, m.corner_radius_px || 8);
    ctx.clip();
    if (m.kind === "solid") {
      ctx.fillStyle = m.color || "#111214";
      ctx.fillRect(mx0, my0, mw, mh);
    } else if (m.kind === "blur") {
      ctx.filter = `blur(${Math.max(4, Math.round(m.strength * 0.5))}px)`;
      ctx.drawImage(video, sx, sy, cropW, cropH, drawX, drawY, drawW, drawH);
      ctx.filter = "none";
    } else {
      const cell = Math.max(6, Math.round(m.strength || 16));
      const cols = Math.max(1, Math.round(mw / cell));
      const rows = Math.max(1, Math.round(mh / cell));
      const tmp = document.createElement("canvas");
      tmp.width = cols;
      tmp.height = rows;
      const tctx = tmp.getContext("2d");
      if (tctx) {
        tctx.drawImage(
          video,
          m.x * video.videoWidth,
          m.y * video.videoHeight,
          Math.max(1, m.width * video.videoWidth),
          Math.max(1, m.height * video.videoHeight),
          0,
          0,
          cols,
          rows,
        );
        ctx.imageSmoothingEnabled = false;
        ctx.drawImage(tmp, 0, 0, cols, rows, mx0, my0, mw, mh);
        ctx.imageSmoothingEnabled = true;
      } else {
        ctx.fillStyle = "#18181c";
        ctx.fillRect(mx0, my0, mw, mh);
      }
    }
    ctx.restore();
  }

  for (const a of (params.annotations ?? []).slice(0, 4)) {
    const [x0, y0] = mapNormToCanvas(a.x, a.y);
    const [x1, y1] = mapNormToCanvas(a.x2, a.y2);
    const stroke = Math.max(2, a.stroke_width_px || 4);
    ctx.save();
    if (a.kind === "arrow") {
      const dx = x1 - x0;
      const dy = y1 - y0;
      const len = Math.hypot(dx, dy);
      if (len >= 2) {
        const angle = Math.atan2(dy, dx);
        const headLen = Math.min(36, Math.max(12, stroke * 4.2));
        ctx.strokeStyle = a.color || "#FFFFFF";
        ctx.fillStyle = a.color || "#FFFFFF";
        ctx.lineWidth = stroke;
        ctx.lineCap = "round";
        ctx.beginPath();
        ctx.moveTo(x0, y0);
        ctx.lineTo(
          x1 - Math.cos(angle) * headLen * 0.7,
          y1 - Math.sin(angle) * headLen * 0.7,
        );
        ctx.stroke();
        ctx.beginPath();
        ctx.moveTo(x1, y1);
        ctx.lineTo(
          x1 - Math.cos(angle - 0.52) * headLen,
          y1 - Math.sin(angle - 0.52) * headLen,
        );
        ctx.lineTo(
          x1 - Math.cos(angle + 0.52) * headLen,
          y1 - Math.sin(angle + 0.52) * headLen,
        );
        ctx.closePath();
        ctx.fill();
      }
    } else if (a.kind === "box") {
      const bx = Math.min(x0, x1);
      const by = Math.min(y0, y1);
      const bw = Math.abs(x1 - x0);
      const bh = Math.abs(y1 - y0);
      if (bw >= 2 && bh >= 2) {
        drawRoundedRectPath(ctx, bx, by, bw, bh, 8);
        ctx.globalAlpha = 0.12;
        ctx.fillStyle = a.color || "#FFFFFF";
        ctx.fill();
        ctx.globalAlpha = 1;
        ctx.strokeStyle = a.color || "#FFFFFF";
        ctx.lineWidth = stroke;
        ctx.stroke();
      }
    } else if (a.kind === "callout") {
      const bx = Math.min(x0, x1);
      const by = Math.min(y0, y1);
      const bw = Math.abs(x1 - x0);
      const bh = Math.abs(y1 - y0);
      if (bw >= 4 && bh >= 4) {
        drawRoundedRectPath(ctx, bx, by, bw, bh, 10);
        ctx.fillStyle = "rgba(18, 18, 22, 0.9)";
        ctx.fill();
        ctx.strokeStyle = a.color || "#FFFFFF";
        ctx.lineWidth = 1.5;
        ctx.stroke();
        if (a.text.trim()) {
          const fontPx = Math.min(48, Math.max(11, a.font_size_px || 20));
          ctx.fillStyle = a.color || "#FFFFFF";
          ctx.font = `600 ${fontPx}px ui-sans-serif, system-ui, sans-serif`;
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText(
            a.text.trim(),
            bx + bw / 2,
            by + bh / 2,
            Math.max(12, bw - 16),
          );
        }
      }
    }
    ctx.restore();
  }

  if (params.ripple && params.ripple.alpha > 0.005) {
    const rx =
      drawX + ((params.ripple.xNorm * video.videoWidth - sx) / cropW) * drawW;
    const ry =
      drawY + ((params.ripple.yNorm * video.videoHeight - sy) / cropH) * drawH;
    const radius = Math.max(1, params.ripple.radiusPx);
    const alpha = Math.min(1, params.ripple.alpha);
    const baseColor = params.ripple.color || "#FFFFFF";
    const style = params.ripple.style ?? "ripple";
    ctx.save();
    ctx.globalAlpha = alpha;
    if (style === "spotlight") {
      ctx.beginPath();
      ctx.arc(rx, ry, radius, 0, Math.PI * 2);
      ctx.fillStyle = baseColor;
      ctx.globalAlpha = alpha * 0.35;
      ctx.fill();
      ctx.globalAlpha = alpha;
      ctx.strokeStyle = baseColor;
      ctx.lineWidth = 2;
      ctx.stroke();
    } else if (style === "burst") {
      ctx.strokeStyle = baseColor;
      ctx.lineWidth = 2.4;
      ctx.lineCap = "round";
      for (let i = 0; i < 8; i += 1) {
        const a = (i * Math.PI) / 4;
        ctx.beginPath();
        ctx.moveTo(
          rx + Math.cos(a) * radius * 0.45,
          ry + Math.sin(a) * radius * 0.45,
        );
        ctx.lineTo(
          rx + Math.cos(a) * radius * 1.05,
          ry + Math.sin(a) * radius * 1.05,
        );
        ctx.stroke();
      }
    } else {
      ctx.beginPath();
      ctx.arc(rx, ry, radius, 0, Math.PI * 2);
      ctx.strokeStyle = baseColor;
      ctx.lineWidth = 2.5;
      ctx.stroke();
      if (style === "double_ring") {
        ctx.globalAlpha =
          alpha * 0.7 * Math.min(1, (params.ripple.progress ?? 1) * 1.4);
        ctx.beginPath();
        ctx.arc(rx, ry, radius * 0.62, 0, Math.PI * 2);
        ctx.lineWidth = 2;
        ctx.stroke();
      }
    }
    ctx.restore();
  }

  if (params.cursor?.visible) {
    const px =
      drawX + ((params.cursor.xNorm * video.videoWidth - sx) / cropW) * drawW;
    const py =
      drawY + ((params.cursor.yNorm * video.videoHeight - sy) / cropH) * drawH;
    const zoomScale = params.cursor.keepSizeConstantOnZoom === false ? zoom : 1;
    const s = Math.max(0.5, params.cursor.scale) * zoomScale;
    ctx.save();
    ctx.translate(px, py);
    if (params.cursor.swayRad) {
      ctx.rotate(params.cursor.swayRad);
    }
    ctx.scale(s, s);
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.lineTo(0, 20);
    ctx.lineTo(5.5, 15.2);
    ctx.lineTo(9.5, 23);
    ctx.lineTo(12.8, 21.3);
    ctx.lineTo(8.8, 13.6);
    ctx.lineTo(15.2, 13.2);
    ctx.closePath();
    ctx.fillStyle = "#ffffff";
    ctx.strokeStyle = "#111216";
    ctx.lineWidth = 1.6;
    ctx.fill();
    ctx.stroke();
    ctx.restore();
  }

  ctx.restore();
  ctx.restore();
  return true;
}
