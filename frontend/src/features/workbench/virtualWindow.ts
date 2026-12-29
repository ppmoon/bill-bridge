export const LEDGER_ROW_HEIGHT = 36;
export const LEDGER_OVERSCAN = 8;

export type VirtualWindow = {
  start: number;
  end: number;
  offsetY: number;
  totalHeight: number;
};

export function computeVirtualWindow(
  scrollTop: number,
  viewportHeight: number,
  rowCount: number,
  rowHeight: number = LEDGER_ROW_HEIGHT,
  overscan: number = LEDGER_OVERSCAN,
): VirtualWindow {
  const safeCount = rowCount < 0 ? 0 : rowCount;
  const totalHeight = safeCount * rowHeight;
  if (safeCount === 0) {
    return { start: 0, end: 0, offsetY: 0, totalHeight };
  }
  const height = viewportHeight <= 0 ? rowHeight * 12 : viewportHeight;
  const firstVisible = Math.floor(scrollTop / rowHeight);
  const visibleCount = Math.ceil(height / rowHeight);
  const start = Math.max(0, firstVisible - overscan);
  const end = Math.min(safeCount, firstVisible + visibleCount + overscan);
  return {
    start,
    end,
    offsetY: start * rowHeight,
    totalHeight,
  };
}

export function scrollTopForIndex(
  index: number,
  rowHeight: number = LEDGER_ROW_HEIGHT,
): number {
  if (index <= 0) {
    return 0;
  }
  return index * rowHeight;
}
