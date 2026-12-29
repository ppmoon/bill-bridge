import type { LedgerStatusFilter } from "./filterRows";

type LedgerToolbarProps = {
  query: string;
  statusFilter: LedgerStatusFilter;
  canUndo: boolean;
  canRedo: boolean;
  busy: boolean;
  onQueryChange: (query: string) => void;
  onStatusFilterChange: (filter: LedgerStatusFilter) => void;
  onUndo: () => void;
  onRedo: () => void;
};

export function LedgerToolbar({
  query,
  statusFilter,
  canUndo,
  canRedo,
  busy,
  onQueryChange,
  onStatusFilterChange,
  onUndo,
  onRedo,
}: LedgerToolbarProps) {
  return (
    <div className="bb-ledger-toolbar">
      <label className="bb-toolbar-field">
        搜索
        <input
          type="search"
          value={query}
          onChange={(event) => onQueryChange(event.target.value)}
          placeholder="商户 / 摘要 / 金额 / 日期"
        />
      </label>
      <label className="bb-toolbar-field">
        状态
        <select
          value={statusFilter}
          onChange={(event) =>
            onStatusFilterChange(event.target.value as LedgerStatusFilter)
          }
        >
          <option value="all">全部</option>
          <option value="divergence">断点行</option>
          <option value="suspected_duplicate">疑似重复</option>
        </select>
      </label>
      <button
        type="button"
        className="bb-btn"
        disabled={!canUndo || busy}
        onClick={onUndo}
      >
        撤销
      </button>
      <button
        type="button"
        className="bb-btn"
        disabled={!canRedo || busy}
        onClick={onRedo}
      >
        重做
      </button>
    </div>
  );
}
