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
  cursor?: {
    xNorm: number;
    yNorm: number;
    visible: boolean;
    scale: number;
  };
  ripple?: {
    xNorm: number;
    yNorm: number;
    radiusPx: number;
    alpha: number;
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

  const pad = Math.max(0, params.paddingPx);
  const availW = Math.max(16, cw - pad * 2);
  const availH = Math.max(16, ch - pad * 2);
  const aspect = video.videoWidth / video.videoHeight;
  let drawW = availW;
  let drawH = drawW / aspect;
  if (drawH > availH) {
    drawH = availH;
    drawW = drawH * aspect;
  }
  const drawX = (cw - drawW) / 2;
  const drawY = (ch - drawH) / 2;

  ctx.save();
  ctx.shadowColor = `rgba(0, 0, 0, ${Math.max(0, Math.min(1, params.shadowOpacity))})`;
  ctx.shadowBlur = Math.max(0, params.shadowBlurPx);
  ctx.shadowOffsetX = 0;
  ctx.shadowOffsetY = params.shadowOffsetYPx;
  drawRoundedRectPath(ctx, drawX, drawY, drawW, drawH, params.cornerRadiusPx);
  ctx.fillStyle = "#000000";
  ctx.fill();
  ctx.restore();

  ctx.save();
  drawRoundedRectPath(ctx, drawX, drawY, drawW, drawH, params.cornerRadiusPx);
  ctx.clip();

  const zoom = Math.max(1, params.zoomScale);
  const cropW = video.videoWidth / zoom;
  const cropH = video.videoHeight / zoom;
  const cx = Math.max(0, Math.min(1, params.centerNormX)) * video.videoWidth;
  const cy = Math.max(0, Math.min(1, params.centerNormY)) * video.videoHeight;
  const sx = Math.max(0, Math.min(video.videoWidth - cropW, cx - cropW / 2));
  const sy = Math.max(0, Math.min(video.videoHeight - cropH, cy - cropH / 2));

  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(video, sx, sy, cropW, cropH, drawX, drawY, drawW, drawH);

  if (params.ripple && params.ripple.alpha > 0.005) {
    const rx =
      drawX + ((params.ripple.xNorm * video.videoWidth - sx) / cropW) * drawW;
    const ry =
      drawY + ((params.ripple.yNorm * video.videoHeight - sy) / cropH) * drawH;
    ctx.beginPath();
    ctx.arc(rx, ry, Math.max(1, params.ripple.radiusPx), 0, Math.PI * 2);
    ctx.strokeStyle = `rgba(242, 97, 97, ${Math.min(1, params.ripple.alpha)})`;
    ctx.lineWidth = 2.5;
    ctx.stroke();
  }

  if (params.cursor?.visible) {
    const px =
      drawX + ((params.cursor.xNorm * video.videoWidth - sx) / cropW) * drawW;
    const py =
      drawY + ((params.cursor.yNorm * video.videoHeight - sy) / cropH) * drawH;
    const s = Math.max(0.5, params.cursor.scale);
    ctx.save();
    ctx.translate(px, py);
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
