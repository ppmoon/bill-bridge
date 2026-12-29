export type PixelRect = {
  x: number;
  y: number;
  w: number;
  h: number;
};

export type BboxNorm = [number, number, number, number];

export const BLACK_RGBA = [0, 0, 0, 255] as const;

export function clampInt(value: number, min: number, max: number): number {
  if (value < min) {
    return min;
  }
  if (value > max) {
    return max;
  }
  return value;
}

export function normalizeDragRect(
  x0: number,
  y0: number,
  x1: number,
  y1: number,
  width: number,
  height: number,
): PixelRect | null {
  const left = clampInt(Math.min(x0, x1), 0, width);
  const top = clampInt(Math.min(y0, y1), 0, height);
  const right = clampInt(Math.max(x0, x1), 0, width);
  const bottom = clampInt(Math.max(y0, y1), 0, height);
  const w = right - left;
  const h = bottom - top;
  if (w < 1 || h < 1) {
    return null;
  }
  return { x: left, y: top, w, h };
}

/** Convert a pixel rectangle into backend `bbox_norm` (0..=10000), expanding to survive integer round-trip. */
export function pixelRectToBboxNorm(
  rect: PixelRect,
  width: number,
  height: number,
): BboxNorm {
  if (width <= 0 || height <= 0) {
    throw new Error("page dimensions must be non-zero");
  }
  const x0 = clampInt(Math.floor((rect.x * 10000) / width), 0, 10000);
  const y0 = clampInt(Math.floor((rect.y * 10000) / height), 0, 10000);
  const x1 = clampInt(Math.ceil(((rect.x + rect.w) * 10000) / width), 0, 10000);
  const y1 = clampInt(Math.ceil(((rect.y + rect.h) * 10000) / height), 0, 10000);
  return [x0, y0, Math.max(x0, x1), Math.max(y0, y1)];
}

/** Match `bill-redaction` integer conversion from `bbox_norm` back to pixels. */
export function bboxNormToPixelRect(
  bbox: BboxNorm,
  width: number,
  height: number,
): PixelRect {
  const [nx0, ny0, nx1, ny1] = bbox;
  const x0 = Math.floor((nx0 * width) / 10000);
  const y0 = Math.floor((ny0 * height) / 10000);
  const x1 = Math.floor((nx1 * width) / 10000);
  const y1 = Math.floor((ny1 * height) / 10000);
  return {
    x: x0,
    y: y0,
    w: Math.max(0, x1 - x0),
    h: Math.max(0, y1 - y0),
  };
}

export function headerPresetRect(width: number, height: number): PixelRect {
  const h = Math.max(1, Math.floor(height * 0.12));
  return { x: 0, y: 0, w: width, h };
}

export function footerPresetRect(width: number, height: number): PixelRect {
  const h = Math.max(1, Math.floor(height * 0.08));
  return { x: 0, y: Math.max(0, height - h), w: width, h };
}

/** Physically overwrite rectangle pixels with opaque black. Mutates `pixels` in place. */
export function flattenBlackRects(
  pixels: Uint8ClampedArray,
  width: number,
  height: number,
  rects: readonly PixelRect[],
): void {
  for (const rect of rects) {
    const x0 = clampInt(rect.x, 0, width);
    const y0 = clampInt(rect.y, 0, height);
    const x1 = clampInt(rect.x + rect.w, 0, width);
    const y1 = clampInt(rect.y + rect.h, 0, height);
    for (let y = y0; y < y1; y += 1) {
      for (let x = x0; x < x1; x += 1) {
        const i = (y * width + x) * 4;
        pixels[i] = 0;
        pixels[i + 1] = 0;
        pixels[i + 2] = 0;
        pixels[i + 3] = 255;
      }
    }
  }
}

export function rectsAreOpaqueBlack(
  pixels: Uint8ClampedArray,
  width: number,
  height: number,
  rects: readonly PixelRect[],
): boolean {
  for (const rect of rects) {
    const x0 = clampInt(rect.x, 0, width);
    const y0 = clampInt(rect.y, 0, height);
    const x1 = clampInt(rect.x + rect.w, 0, width);
    const y1 = clampInt(rect.y + rect.h, 0, height);
    for (let y = y0; y < y1; y += 1) {
      for (let x = x0; x < x1; x += 1) {
        const i = (y * width + x) * 4;
        if (
          pixels[i] !== 0 ||
          pixels[i + 1] !== 0 ||
          pixels[i + 2] !== 0 ||
          pixels[i + 3] !== 255
        ) {
          return false;
        }
      }
    }
  }
  return true;
}

export function bytesToBase64(bytes: Uint8Array): string {
  const chunkSize = 0x2000;
  let binary = "";
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const chunk = bytes.subarray(i, i + chunkSize);
    binary += String.fromCharCode(...chunk);
  }
  return btoa(binary);
}

export async function blobToBase64(blob: Blob): Promise<string> {
  const buffer = await blob.arrayBuffer();
  return bytesToBase64(new Uint8Array(buffer));
}

export function canvasToPngBlob(canvas: HTMLCanvasElement): Promise<Blob> {
  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => {
      if (blob === null) {
        reject(new Error("无法导出脱敏 PNG"));
        return;
      }
      resolve(blob);
    }, "image/png");
  });
}
