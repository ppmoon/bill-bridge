import { useCallback, useEffect, useMemo, useState } from "react";
import type { BillBridgeClient } from "../../shared/api";
import {
  isRevisionConflictError,
  userFacingErrorMessage,
} from "../../shared/api";
import type {
  DuplicateResolution,
  LedgerCommand,
  StatementLedgerDto,
  TransactionRowDto,
} from "../../shared/types/generated";
import { filterLedgerRows, type LedgerStatusFilter } from "./filterRows";
import { LedgerGrid } from "./LedgerGrid";
import { LedgerToolbar } from "./LedgerToolbar";
import { extractLedgerSnapshot } from "./ledgerSnapshot";
import { ReconciliationBanner } from "./ReconciliationBanner";
import { SourceAnchorDrawer } from "./SourceAnchorDrawer";

type ReconciliationWorkbenchProps = {
  client: BillBridgeClient;
  sessionId: string;
  ledgerId: string;
  csvPreview: string | null;
  pageImages: Record<number, string>;
  drawerOpen: boolean;
  onDrawerOpenChange: (open: boolean) => void;
  onLedgerChange?: (ledger: StatementLedgerDto) => void;
  jumpToRowId?: string | null;
};

export function ReconciliationWorkbench({
  client,
  sessionId,
  ledgerId,
  csvPreview,
  pageImages,
  drawerOpen,
  onDrawerOpenChange,
  onLedgerChange,
  jumpToRowId = null,
}: ReconciliationWorkbenchProps) {
  const [ledger, setLedger] = useState<StatementLedgerDto | null>(null);
  const [busy, setBusy] = useState(false);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [resyncPrompt, setResyncPrompt] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [statusFilter, setStatusFilter] = useState<LedgerStatusFilter>("all");
  const [activeRowId, setActiveRowId] = useState<string | null>(jumpToRowId);
  const [jumpRowId, setJumpRowId] = useState<string | null>(jumpToRowId);
  const [canUndo, setCanUndo] = useState(false);
  const [canRedo, setCanRedo] = useState(false);

  const applyLedger = useCallback(
    (next: StatementLedgerDto) => {
      setLedger(next);
      onLedgerChange?.(next);
    },
    [onLedgerChange],
  );

  const loadLedger = useCallback(async () => {
    try {
      const snapshot = await client.getLedger(sessionId, ledgerId);
      applyLedger(snapshot);
      setErrorMessage(null);
    } catch (error) {
      setErrorMessage(userFacingErrorMessage(error));
    }
  }, [applyLedger, client, ledgerId, sessionId]);

  useEffect(() => {
    let cancelled = false;
    void client.getLedger(sessionId, ledgerId).then(
      (snapshot) => {
        if (!cancelled) {
          applyLedger(snapshot);
          setErrorMessage(null);
        }
      },
      (error: unknown) => {
        if (!cancelled) {
          setErrorMessage(userFacingErrorMessage(error));
        }
      },
    );
    return () => {
      cancelled = true;
    };
  }, [applyLedger, client, ledgerId, sessionId]);

  const visibleRows = useMemo(() => {
    if (ledger === null) {
      return [];
    }
    return filterLedgerRows(ledger.rows, ledger.report, query, statusFilter);
  }, [ledger, query, statusFilter]);

  const activeRow =
    ledger?.rows.find((row) => row.id === activeRowId) ?? null;

  async function mutate(
    runner: (current: StatementLedgerDto) => Promise<StatementLedgerDto>,
    undoRedo: "command" | "undo" | "redo" = "command",
  ) {
    if (ledger === null) {
      return;
    }
    setBusy(true);
    setErrorMessage(null);
    try {
      const next = await runner(ledger);
      applyLedger(next);
      if (undoRedo === "command") {
        setCanUndo(true);
        setCanRedo(false);
      } else if (undoRedo === "undo") {
        setCanRedo(true);
      } else {
        setCanUndo(true);
      }
      setResyncPrompt(null);
    } catch (error) {
      if (isRevisionConflictError(error)) {
        const snapshot = extractLedgerSnapshot(error.latestSnapshot);
        if (snapshot !== null) {
          applyLedger(snapshot);
        } else {
          await loadLedger();
        }
        setResyncPrompt(
          "账单版本已变化，已按最新快照重新同步，请核对后再提交。",
        );
      } else {
        setErrorMessage(userFacingErrorMessage(error));
      }
    } finally {
      setBusy(false);
    }
  }

  async function applyCommand(command: LedgerCommand) {
    await mutate(async (current) => {
      const response = await client.applyLedgerCommand(
        sessionId,
        ledgerId,
        current.revision,
        command,
      );
      return response.ledger;
    });
  }

  async function undo() {
    await mutate(async (current) => {
      const response = await client.undoLedger(
        sessionId,
        ledgerId,
        current.revision,
      );
      return response.ledger;
    }, "undo");
  }

  async function redo() {
    await mutate(async (current) => {
      const response = await client.redoLedger(
        sessionId,
        ledgerId,
        current.revision,
      );
      return response.ledger;
    }, "redo");
  }

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      const key = event.key.toLowerCase();
      if ((event.ctrlKey || event.metaKey) && key === "z") {
        event.preventDefault();
        if (event.shiftKey) {
          void redo();
        } else {
          void undo();
        }
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  async function flipAll() {
    if (ledger === null) {
      return;
    }
    setBusy(true);
    setErrorMessage(null);
    try {
      let current = ledger;
      for (const row of current.rows) {
        if (row.audit_status !== "active") {
          continue;
        }
        const response = await client.applyLedgerCommand(
          sessionId,
          ledgerId,
          current.revision,
          { kind: "flip_direction", row_id: row.id },
        );
        current = response.ledger;
      }
      applyLedger(current);
      setCanUndo(true);
      setCanRedo(false);
    } catch (error) {
      if (isRevisionConflictError(error)) {
        const snapshot = extractLedgerSnapshot(error.latestSnapshot);
        if (snapshot !== null) {
          applyLedger(snapshot);
        }
        setResyncPrompt(
          "账单版本已变化，已按最新快照重新同步，请核对后再提交。",
        );
      } else {
        setErrorMessage(userFacingErrorMessage(error));
      }
    } finally {
      setBusy(false);
    }
  }

  function selectRow(rowId: string) {
    setActiveRowId(rowId);
    onDrawerOpenChange(true);
  }

  function jumpToDivergence(rowId: string) {
    setStatusFilter("all");
    setQuery("");
    setActiveRowId(rowId);
    setJumpRowId(rowId);
    onDrawerOpenChange(true);
  }

  if (ledger === null) {
    return (
      <section className="bb-stage">
        <h2>对账工作台</h2>
        <p>{busy ? "正在加载账单快照…" : (errorMessage ?? "尚未加载账单。")}</p>
      </section>
    );
  }

  return (
    <div className={drawerOpen ? "bb-workbench" : "bb-workbench bb-workbench-drawer-closed"}>
      {resyncPrompt !== null ? (
        <div className="bb-resync-banner" role="status">
          <span>{resyncPrompt}</span>
          <button
            type="button"
            className="bb-btn"
            onClick={() => {
              setResyncPrompt(null);
              void loadLedger();
            }}
          >
            重新同步
          </button>
        </div>
      ) : null}
      {errorMessage !== null ? (
        <div className="bb-inline-error" role="alert">
          {errorMessage}
        </div>
      ) : null}
      <ReconciliationBanner
        report={ledger.report}
        anchors={ledger.balance_anchors}
        busy={busy}
        onJumpToDivergence={jumpToDivergence}
        onFlipRow={(rowId) => {
          void applyCommand({ kind: "flip_direction", row_id: rowId });
        }}
        onFlipAll={() => {
          void flipAll();
        }}
      />
      <LedgerToolbar
        query={query}
        statusFilter={statusFilter}
        canUndo={canUndo}
        canRedo={canRedo}
        busy={busy}
        onQueryChange={setQuery}
        onStatusFilterChange={setStatusFilter}
        onUndo={() => {
          void undo();
        }}
        onRedo={() => {
          void redo();
        }}
      />
      <LedgerGrid
        rows={visibleRows}
        report={ledger.report}
        currency={ledger.metadata.currency}
        activeRowId={activeRowId}
        jumpRowId={jumpRowId}
        busy={busy}
        onSelectRow={selectRow}
        onCommitAmount={async (rowId, amountMinor) => {
          const row = ledger.rows.find((item) => item.id === rowId);
          if (row === undefined) {
            return;
          }
          await applyCommand({
            kind: "update_amount",
            row_id: rowId,
            new_amount: { amount_minor: amountMinor, currency: row.amount.currency },
          });
        }}
        onCommitPrintedBalance={async (rowId, printedMinor) => {
          await applyCommand({
            kind: "update_printed_balance",
            row_id: rowId,
            new_printed_balance:
              printedMinor === null
                ? null
                : {
                    amount_minor: printedMinor,
                    currency: ledger.metadata.currency,
                  },
          });
        }}
        onCommitText={async (row: TransactionRowDto, patch) => {
          await applyCommand({
            kind: "edit_text_fields",
            row_id: row.id,
            booking_date: patch.booking_date ?? row.booking_date,
            counterparty: row.counterparty,
            description: patch.description ?? row.description,
            notes: row.notes,
          });
        }}
        onCommitCategory={async (rowId, primary) => {
          const row = ledger.rows.find((item) => item.id === rowId);
          await applyCommand({
            kind: "batch_set_category",
            row_ids: [rowId],
            category: {
              primary,
              sub: row?.category.sub ?? null,
              is_fixed_expense: row?.category.is_fixed_expense ?? null,
            },
          });
        }}
        onFlipDirection={async (rowId) => {
          await applyCommand({ kind: "flip_direction", row_id: rowId });
        }}
        onResolveDuplicate={async (clusterId, rowId, resolution: DuplicateResolution) => {
          if (resolution === "pending") {
            return;
          }
          await applyCommand({
            kind: "resolve_duplicate",
            cluster_id: clusterId,
            target_row_id: rowId,
            resolution,
          });
        }}
      />
      <SourceAnchorDrawer
        open={drawerOpen}
        row={activeRow}
        pageImages={pageImages}
        csvPreview={csvPreview}
        onClose={() => onDrawerOpenChange(false)}
      />
    </div>
  );
}
