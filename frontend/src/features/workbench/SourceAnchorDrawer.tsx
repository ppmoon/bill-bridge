import type { TransactionRowDto } from "../../shared/types/generated";

type SourceAnchorDrawerProps = {
  open: boolean;
  row: TransactionRowDto | null;
  pageImages: Record<number, string>;
  csvPreview: string | null;
  onClose: () => void;
};

function bboxStyle(bbox: [number, number, number, number]): {
  left: string;
  top: string;
  width: string;
  height: string;
} {
  const [x0, y0, x1, y1] = bbox;
  return {
    left: `${x0 / 100}%`,
    top: `${y0 / 100}%`,
    width: `${Math.max(0, x1 - x0) / 100}%`,
    height: `${Math.max(0, y1 - y0) / 100}%`,
  };
}

export function SourceAnchorDrawer({
  open,
  row,
  pageImages,
  csvPreview,
  onClose,
}: SourceAnchorDrawerProps) {
  if (!open) {
    return null;
  }

  return (
    <aside className="bb-anchor-drawer" aria-label="来源锚点对照">
      <div className="bb-anchor-header">
        <h2>来源锚点</h2>
        <button type="button" className="bb-btn" onClick={onClose}>
          收起抽屉
        </button>
      </div>
      {row === null ? (
        <p className="bb-muted">点击左侧任意交易行，在此对照脱敏原图或 CSV 原始行。</p>
      ) : (
        <AnchorBody row={row} pageImages={pageImages} csvPreview={csvPreview} />
      )}
    </aside>
  );
}

function AnchorBody({
  row,
  pageImages,
  csvPreview,
}: {
  row: TransactionRowDto;
  pageImages: Record<number, string>;
  csvPreview: string | null;
}) {
  const anchor = row.source_anchor;
  if (anchor.kind === "manual_entry") {
    return <p>此行为用户手工补录，无原始文档锚点。</p>;
  }
  if (anchor.kind === "csv_line_ref") {
    const lines = (csvPreview ?? "").split(/\r?\n/);
    const index = anchor.line_number - 1;
    const start = Math.max(0, index - 3);
    const end = Math.min(lines.length, index + 4);
    const context =
      lines.length > 0
        ? lines.slice(start, end).map((line, offset) => ({
            lineNumber: start + offset + 1,
            text: line,
            active: start + offset === index,
          }))
        : [
            {
              lineNumber: anchor.line_number,
              text: anchor.sanitized_preview,
              active: true,
            },
          ];
    return (
      <div>
        <p>
          CSV 第 {anchor.line_number} 行 · 选中 #{row.sequence_no + 1}
        </p>
        <pre className="bb-preview">
          {context.map((item) => (
            <div
              key={item.lineNumber}
              className={item.active ? "bb-csv-line-active" : undefined}
            >
              L{item.lineNumber}: {item.text}
            </div>
          ))}
        </pre>
        <p className="bb-muted">原始文本: {anchor.sanitized_preview}</p>
      </div>
    );
  }

  const imageUrl = pageImages[anchor.page_index];
  return (
    <div>
      <p>
        第 {anchor.page_index + 1} 页 · 选中 #{row.sequence_no + 1}
      </p>
      <div className="bb-anchor-canvas">
        {imageUrl !== undefined ? (
          <img src={imageUrl} alt={`脱敏第 ${anchor.page_index + 1} 页`} />
        ) : (
          <div className="bb-anchor-fallback">本地脱敏页预览暂不可用，已按归一化坐标标出高亮框。</div>
        )}
        <div className="bb-anchor-bbox" style={bboxStyle(anchor.bbox_norm)} />
      </div>
      <p className="bb-muted">
        高亮框 [{anchor.bbox_norm.join(", ")}]（万分比）
      </p>
    </div>
  );
}
