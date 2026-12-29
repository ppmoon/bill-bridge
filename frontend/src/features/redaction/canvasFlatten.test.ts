import { describe, expect, it } from "vitest";
import {
  bboxNormToPixelRect,
  flattenBlackRects,
  normalizeDragRect,
  pixelRectToBboxNorm,
  rectsAreOpaqueBlack,
} from "./canvasFlatten";

function solidPixels(width: number, height: number, rgba: [number, number, number, number]) {
  const pixels = new Uint8ClampedArray(width * height * 4);
  for (let i = 0; i < pixels.length; i += 4) {
    pixels[i] = rgba[0];
    pixels[i + 1] = rgba[1];
    pixels[i + 2] = rgba[2];
    pixels[i + 3] = rgba[3];
  }
  return pixels;
}

describe("canvas physical black-box flattening", () => {
  it("normalizes drag rectangles and rejects empty boxes", () => {
    expect(normalizeDragRect(8, 9, 2, 3, 20, 20)).toEqual({ x: 2, y: 3, w: 6, h: 6 });
    expect(normalizeDragRect(4, 4, 4, 10, 20, 20)).toBeNull();
  });

  it("overwrites selected pixels with opaque black and leaves others intact", () => {
    const width = 6;
    const height = 4;
    const pixels = solidPixels(width, height, [9, 8, 7, 255]);
    const rect = { x: 1, y: 1, w: 3, h: 2 };
    flattenBlackRects(pixels, width, height, [rect]);
    expect(rectsAreOpaqueBlack(pixels, width, height, [rect])).toBe(true);
    expect(pixels[0]).toBe(9);
    const inside = ((1 * width + 1) * 4);
    expect(Array.from(pixels.slice(inside, inside + 4))).toEqual([0, 0, 0, 255]);
  });

  it("round-trips bbox_norm so backend verification covers the painted rect", () => {
    const width = 200;
    const height = 100;
    const rect = { x: 10, y: 5, w: 40, h: 12 };
    const bbox = pixelRectToBboxNorm(rect, width, height);
    const snapped = bboxNormToPixelRect(bbox, width, height);
    expect(snapped.x).toBeLessThanOrEqual(rect.x);
    expect(snapped.y).toBeLessThanOrEqual(rect.y);
    expect(snapped.x + snapped.w).toBeGreaterThanOrEqual(rect.x + rect.w);
    expect(snapped.y + snapped.h).toBeGreaterThanOrEqual(rect.y + rect.h);
  });
});
