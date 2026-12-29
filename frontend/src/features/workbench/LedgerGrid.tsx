import { useEffect, useMemo, useRef, useState } from "react";
import type {
  CurrencyCode,
  ReconciliationReportDto,
  TransactionRowDto,
} from "../../shared/types/generated";
import { CURRENCY_SCALE_MAP } from "../../shared/types/generated";
import {
  formatMinorAmount,
  formatMoneyDto,
  parseAmountMinor,
  parsePrintedBalanceMinor,
} from "../../shared/money";
import { isPendingDuplicate } from "./filterRows";
import {
  computeVirtualWindow,
  LEDGER_ROW_HEIGHT,
  scrollTopForIndex,
} from "./virtualWindow";

type EditableField =
  | "booking_date"
  | "description"
  | "amount"
  | "printed_balance"
  | "category";

type LedgerGridProps = {
  rows: TransactionRowDto[];
  report: ReconciliationReportDto;
  currency: CurrencyCode;
  activeRowId: string | null;
  jumpRowId: string | null;
  busy: boolean;
  onSelectRow: (rowId: string) => void;
  onCommitAmount: (rowId: string, amountMinor: string) => Promise<void>;
  onCommitPrintedBalance: (
    rowId: string,
    printedMinor: string | null,
  ) => Promise<void>;
  onCommitText: (
    row: TransactionRowDto,
    patch: { booking_date?: string; description?: string },
  ) => Promise<void>;
  onCommitCategory: (rowId: string, primary: string) => Promise<void>;
  onFlipDirection: (rowId: string) => Promise<void>;
  onResolveDuplicate: (
    clusterId: string,
    rowId: string,
    resolution: "confirmed_duplicate" | "marked_distinct",
  ) => Promise<void>;
};

function displayAmount(row: TransactionRowDto): string {
  return formatMinorAmount(row.amount.amount_minor, row.amount.currency);
}

function displayPrinted(row: TransactionRowDto): string {
  if (row.printed_balance === null) {
    return "";
  }
  return formatMinorAmount(
    row.printed_balance.amount_minor,
    row.printed_balance.currency,
  );
}

export function LedgerGrid({
  rows,
  report,
  currency,
  activeRowId,
  jumpRowId,
  busy,
  onSelectRow,
  onCommitAmount,
  onCommitPrintedBalance,
  onCommitText,
  onCommitCategory,
  onFlipDirection,
  onResolveDuplicate,
}: LedgerGridProps) {
  const scrollerRef = useRef<HTMLDivElement | null>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewportHeight, setViewportHeight] = useState(480);
  const [editing, setEditing] = useState<{
    rowId: string;
    field: EditableField;
    draft: string;
  } | null>(null);
  const [editError, setEditError] = useState<string | null>(null);

  const windowRange = useMemo(
    () => computeVirtualWindow(scrollTop, viewportHeight, rows.length),
    [scrollTop, viewportHeight, rows.length],
  );
  const visibleRows = rows.slice(windowRange.start, windowRange.end);

  useEffect(() => {
    const node = scrollerRef.current;
    if (node === null) {
      return;
    }
    const update = () => setViewportHeight(node.clientHeight || 480);
    update();
    if (typeof ResizeObserver === "undefined") {
      return;
    }
    const observer = new ResizeObserver(update);
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (jumpRowId === null) {
      return;
    }
    const index = rows.findIndex((row) => row.id === jumpRowId);
    const node = scrollerRef.current;
    if (index < 0 || node === null) {
      return;
    }
    node.scrollTop = scrollTopForIndex(index);
    setScrollTop(node.scrollTop);
  }, [jumpRowId, rows]);

  async function commitEdit(row: TransactionRowDto) {
    if (editing === null || editing.rowId !== row.id) {
      return;
    }
    setEditError(null);
    try {
      if (editing.field === "amount") {
        const minor = parseAmountMinor(editing.draft, currency);
        await onCommitAmount(row.id, minor);
      } else if (editing.field === "printed_balance") {
        const minor = parsePrintedBalanceMinor(editing.draft, currency);
        await onCommitPrintedBalance(row.id, minor);
      } else if (editing.field === "category") {
        await onCommitCategory(row.id, editing.draft.trim() || "uncategorized");
      } else if (editing.field === "booking_date") {
        await onCommitText(row, { booking_date: editing.draft.trim() });
      } else {
        await onCommitText(row, { description: editing.draft });
      }
      setEditing(null);
    } catch (error) {
      setEditError(error instanceof Error ? error.message : "输入无效");
    }
  }

  function startEdit(row: TransactionRowDto, field: EditableField) {
    const draft =
      field === "booking_date"
        ? row.booking_date
        : field === "description"
          ? row.description
          : field === "amount"
            ? displayAmount(row)
            : field === "printed_balance"
              ? displayPrinted(row)
              : row.category.primary;
    setEditError(null);
    setEditing({ rowId: row.id, field, draft });
  }

  return (
    <div className="bb-ledger-grid" role="grid" aria-label="交易明细">
      <div className="bb-ledger-head" role="row">
        <span>#</span>
        <span>日期</span>
        <span>商户/摘要</span>
        <span>方向</span>
        <span>金额</span>
        <span>印刷余额</span>
        <span>分类</span>
        <span>状态</span>
      </div>
      <div
        className="bb-ledger-body"
        ref={scrollerRef}
        onScroll={(event) => setScrollTop(event.currentTarget.scrollTop)}
      >
        {rows.length === 0 ? (
          <p className="bb-muted">当前筛选条件下无交易行。</p>
        ) : (
          <div style={{ height: windowRange.totalHeight, position: "relative" }}>
            <div style={{ transform: `translateY(${windowRange.offsetY}px)` }}>
              {visibleRows.map((row) => {
                const selected = row.id === activeRowId;
                const diverged = report.first_divergence?.row_id === row.id;
                const signFlip = report.sign_flip_candidates.some(
                  (item) => item.row_id === row.id,
                );
                const pendingDup = isPendingDuplicate(row);
                return (
                    <div
                      key={row.id}
                      role="row"
                      className={[
                        "bb-ledger-row",
                        selected ? "bb-ledger-row-active" : "",
                        diverged ? "bb-ledger-row-break" : "",
                        row.audit_status === "excluded" ? "bb-ledger-row-excluded" : "",
                      ]
                        .filter((item) => item.length > 0)
                        .join(" ")}
                      style={{ height: LEDGER_ROW_HEIGHT }}
                      onClick={() => onSelectRow(row.id)}
                    >
                      <span>{row.sequence_no + 1}</span>
                      <EditableCell
                        value={row.booking_date}
                        editing={editing?.rowId === row.id && editing.field === "booking_date"}
                        draft={editing?.draft ?? ""}
                        onDraft={(draft) =>
                          setEditing((prev) =>
                            prev === null ? prev : { ...prev, draft },
                          )
                        }
                        onStart={() => startEdit(row, "booking_date")}
                        onCommit={() => void commitEdit(row)}
                        onCancel={() => setEditing(null)}
                      />
                      <EditableCell
                        value={`${row.counterparty} ${row.description}`.trim()}
                        editing={editing?.rowId === row.id && editing.field === "description"}
                        draft={editing?.draft ?? ""}
                        onDraft={(draft) =>
                          setEditing((prev) =>
                            prev === null ? prev : { ...prev, draft },
                          )
                        }
                        onStart={() => startEdit(row, "description")}
                        onCommit={() => void commitEdit(row)}
                        onCancel={() => setEditing(null)}
                      />
                      <button
                        type="button"
                        className={
                          row.direction === "inflow"
                            ? "bb-dir bb-dir-in"
                            : "bb-dir bb-dir-out"
                        }
                        disabled={busy}
                        onClick={(event) => {
                          event.stopPropagation();
                          void onFlipDirection(row.id);
                        }}
                      >
                        {row.direction === "inflow" ? "流入" : "流出"}
                      </button>
                      <EditableCell
                        align="right"
                        value={displayAmount(row)}
                        editing={editing?.rowId === row.id && editing.field === "amount"}
                        draft={editing?.draft ?? ""}
                        onDraft={(draft) =>
                          setEditing((prev) =>
                            prev === null ? prev : { ...prev, draft },
                          )
                        }
                        onStart={() => startEdit(row, "amount")}
                        onCommit={() => void commitEdit(row)}
                        onCancel={() => setEditing(null)}
                      />
                      <EditableCell
                        align="right"
                        value={
                          row.printed_balance === null
                            ? "—"
                            : formatMoneyDto(row.printed_balance)
                        }
                        editing={
                          editing?.rowId === row.id && editing.field === "printed_balance"
                        }
                        draft={editing?.draft ?? ""}
                        onDraft={(draft) =>
                          setEditing((prev) =>
                            prev === null ? prev : { ...prev, draft },
                          )
                        }
                        onStart={() => startEdit(row, "printed_balance")}
                        onCommit={() => void commitEdit(row)}
                        onCancel={() => setEditing(null)}
                      />
                      <EditableCell
                        value={row.category.primary}
                        editing={editing?.rowId === row.id && editing.field === "category"}
                        draft={editing?.draft ?? ""}
                        onDraft={(draft) =>
                          setEditing((prev) =>
                            prev === null ? prev : { ...prev, draft },
                          )
                        }
                        onStart={() => startEdit(row, "category")}
                        onCommit={() => void commitEdit(row)}
                        onCancel={() => setEditing(null)}
                      />
                      <span className="bb-row-flags">
                        {diverged ? <em className="bb-flag-break">断裂</em> : null}
                        {signFlip ? <em className="bb-flag-flip">反号嫌疑</em> : null}
                        {pendingDup ? <em className="bb-flag-dup">疑似重复</em> : null}
                      </span>
                    </div>
                );
              })}
            </div>
          </div>
        )}
      </div>
      {(() => {
        const active = rows.find((row) => row.id === activeRowId) ?? null;
        if (
          active === null ||
          !isPendingDuplicate(active) ||
          active.duplicate_flag.kind === "none"
        ) {
          return null;
        }
        const clusterId = active.duplicate_flag.cluster_id;
        return (
          <div className="bb-dup-bar">
            <span>疑似重复 · 簇 {clusterId} · 绝不自动删除</span>
            <button
              type="button"
              className="bb-btn"
              disabled={busy}
              onClick={() =>
                void onResolveDuplicate(clusterId, active.id, "confirmed_duplicate")
              }
            >
              确认重复
            </button>
            <button
              type="button"
              className="bb-btn"
              disabled={busy}
              onClick={() =>
                void onResolveDuplicate(clusterId, active.id, "marked_distinct")
              }
            >
              标为独立交易
            </button>
          </div>
        );
      })()}
      {editError !== null ? (
        <p className="bb-inline-error" role="alert">
          {editError}
        </p>
      ) : null}
      <p className="bb-muted">
        共 {rows.length} 行 · 币种 {currency} · 小数位 {CURRENCY_SCALE_MAP[currency]}
      </p>
    </div>
  );
}

function EditableCell({
  value,
  editing,
  draft,
  align,
  onDraft,
  onStart,
  onCommit,
  onCancel,
}: {
  value: string;
  editing: boolean;
  draft: string;
  align?: "right";
  onDraft: (draft: string) => void;
  onStart: () => void;
  onCommit: () => void;
  onCancel: () => void;
}) {
  if (editing) {
    return (
      <input
        className={align === "right" ? "bb-cell-input bb-num" : "bb-cell-input"}
        value={draft}
        autoFocus
        onChange={(event) => onDraft(event.target.value)}
        onBlur={onCommit}
        onClick={(event) => event.stopPropagation()}
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            onCommit();
          }
          if (event.key === "Escape") {
            event.preventDefault();
            onCancel();
          }
        }}
      />
    );
  }
  return (
    <button
      type="button"
      className={align === "right" ? "bb-cell bb-num" : "bb-cell"}
      onDoubleClick={(event) => {
        event.stopPropagation();
        onStart();
      }}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === "F2") {
          event.preventDefault();
          onStart();
        }
      }}
    >
      {value}
    </button>
  );
}
