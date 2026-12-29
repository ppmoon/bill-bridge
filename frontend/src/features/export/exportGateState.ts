import type {
  ExportGate,
  LedgerSummaryDto,
  MismatchedStatementSummary,
  StatementLedgerDto,
} from "../../shared/types/generated";

export function deriveExportGate(ledgers: LedgerSummaryDto[]): ExportGate {
  if (ledgers.some((ledger) => ledger.status === "mismatch")) {
    return "blocked_by_mismatch";
  }
  if (ledgers.some((ledger) => ledger.status === "unverifiable")) {
    return "allowed_with_warning";
  }
  return "allowed";
}

export function mismatchedSummariesFromLedgers(
  ledgers: StatementLedgerDto[],
): MismatchedStatementSummary[] {
  return ledgers
    .filter((ledger) => ledger.report.status === "mismatch")
    .map((ledger) => ({
      statement_id: ledger.id,
      display_name: ledger.metadata.display_name,
      ledger_revision: ledger.revision,
      summary_discrepancy: ledger.report.summary_discrepancy ?? {
        amount_minor: "0",
        currency: ledger.metadata.currency,
      },
    }));
}

export function canSubmitForceExport(acknowledged: boolean): boolean {
  return acknowledged;
}
