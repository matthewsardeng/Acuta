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
