import { useEffect, useState } from "react";
import type { BillBridgeClient } from "../../shared/api";
import {
  BillBridgeApiError,
  userFacingErrorMessage,
} from "../../shared/api";
import type {
  ExportTargetFormat,
  ForceExportAcknowledgment,
  LedgerSummaryDto,
  PlaybookRunResponseDto,
  StatementLedgerDto,
} from "../../shared/types/generated";
import { downloadExportArtifact } from "../export/downloadArtifact";
import { ExportGatePanel } from "../export/ExportGatePanel";
import {
  deriveExportGate,
  mismatchedSummariesFromLedgers,
} from "../export/exportGateState";
import { DataTrustBanner } from "./DataTrustBanner";
import { PlaybookDashboard } from "./PlaybookDashboard";

type AnalyticsAndExportStageProps = {
  client: BillBridgeClient;
  sessionId: string;
  onJumpToRow: (statementId: string, transactionId: string) => void;
  onReturnToWorkbench: () => void;
};

function defaultBeancountMapping(ledgers: StatementLedgerDto[]) {
  const asset_accounts: Record<string, string> = {};
  for (const ledger of ledgers) {
    asset_accounts[ledger.id] = `Assets:${ledger.metadata.currency}`;
  }
  return {
    asset_accounts,
    expense_accounts: {},
    income_accounts: {},
    default_expense_account: "Expenses:Uncategorized",
    default_income_account: "Income:Uncategorized",
  };
}

export function AnalyticsAndExportStage({
  client,
  sessionId,
  onJumpToRow,
  onReturnToWorkbench,
}: AnalyticsAndExportStageProps) {
  const [summaries, setSummaries] = useState<LedgerSummaryDto[]>([]);
  const [ledgers, setLedgers] = useState<StatementLedgerDto[]>([]);
  const [playbooks, setPlaybooks] = useState<PlaybookRunResponseDto | null>(null);
  const [busy, setBusy] = useState(true);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [lastWarning, setLastWarning] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    async function load() {
      try {
        const listed = await client.listLedgers(sessionId);
        const snapshots = await Promise.all(
          listed.ledgers.map((item) => client.getLedger(sessionId, item.id)),
        );
        const result = await client.runPlaybooks(sessionId, {
          statement_ids: listed.ledgers.map((item) => item.id),
          date_range: null,
          exclude_confirmed_internal_transfers: true,
        });
        if (!cancelled) {
          setSummaries(listed.ledgers);
          setLedgers(snapshots);
          setPlaybooks(result);
        }
      } catch (error) {
        if (!cancelled) {
          setErrorMessage(userFacingErrorMessage(error));
        }
      } finally {
        if (!cancelled) {
          setBusy(false);
        }
      }
    }
    void load();
    return () => {
      cancelled = true;
    };
  }, [client, sessionId]);

  const gate = deriveExportGate(summaries);
  const mismatched = mismatchedSummariesFromLedgers(ledgers);
  const unverifiableCount = summaries.filter(
    (item) => item.status === "unverifiable",
  ).length;

  async function runExport(
    format: ExportTargetFormat,
    ack: ForceExportAcknowledgment | null,
  ) {
    setBusy(true);
    setErrorMessage(null);
    try {
      const artifact = await client.exportLedgers(sessionId, {
        statement_ids: summaries.map((item) => item.id),
        target_format: format,
        force_export_acknowledgment: ack,
        beancount_mapping:
          format === "beancount" ? defaultBeancountMapping(ledgers) : null,
      });
      downloadExportArtifact(artifact);
      setLastWarning(artifact.warning_header);
    } catch (error) {
      if (
        error instanceof BillBridgeApiError &&
        error.code === "EXPORT_BLOCKED_BY_MISMATCH"
      ) {
        setErrorMessage(userFacingErrorMessage(error));
      } else {
        setErrorMessage(userFacingErrorMessage(error));
      }
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="bb-analytics">
      {playbooks !== null ? (
        <DataTrustBanner
          trust={playbooks.trust}
          unverifiableCount={unverifiableCount}
          mismatchCount={mismatched.length}
        />
      ) : (
        <DataTrustBanner
          trust={
            gate === "blocked_by_mismatch"
              ? "contains_mismatch"
              : gate === "allowed_with_warning"
                ? "contains_unverifiable"
                : "verified"
          }
          unverifiableCount={unverifiableCount}
          mismatchCount={mismatched.length}
        />
      )}
      {errorMessage !== null ? (
        <div className="bb-inline-error" role="alert">
          {errorMessage}
        </div>
      ) : null}
      {busy && playbooks === null ? <p>正在运行本地 Playbook…</p> : null}
      {playbooks !== null ? (
        <PlaybookDashboard result={playbooks} onJumpToRow={onJumpToRow} />
      ) : null}
      <ExportGatePanel
        ledgers={summaries}
        gate={gate}
        mismatched={mismatched}
        busy={busy}
        lastWarning={lastWarning}
        onExport={(format) => runExport(format, null)}
        onForceExport={(format) =>
          runExport(format, {
            acknowledged_mismatches: mismatched,
            user_note: null,
            acknowledged_at_utc: new Date().toISOString(),
          })
        }
        onReturnToFix={onReturnToWorkbench}
      />
    </div>
  );
}
