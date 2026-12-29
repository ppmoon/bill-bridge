import { describe, expect, it } from "vitest";
import { computeVirtualWindow, scrollTopForIndex } from "./virtualWindow";

describe("virtualWindow", () => {
  it("windows a 5000-row ledger without rendering every row", () => {
    const window = computeVirtualWindow(36 * 100, 360, 5000, 36, 8);
    expect(window.start).toBe(92);
    expect(window.end).toBeGreaterThan(window.start);
    expect(window.end - window.start).toBeLessThan(40);
    expect(window.totalHeight).toBe(5000 * 36);
    expect(scrollTopForIndex(14)).toBe(14 * 36);
  });
});
