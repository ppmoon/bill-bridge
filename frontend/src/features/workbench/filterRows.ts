import type {
  ReconciliationReportDto,
  TransactionRowDto,
} from "../../shared/types/generated";

export type LedgerStatusFilter = "all" | "divergence" | "suspected_duplicate";

export function isPendingDuplicate(row: TransactionRowDto): boolean {
  const flag = row.duplicate_flag;
  if (flag.kind === "none") {
    return false;
  }
  return flag.resolution === "pending";
}

export function rowMatchesSearch(row: TransactionRowDto, query: string): boolean {
  const needle = query.trim().toLowerCase();
  if (needle.length === 0) {
    return true;
  }
  const haystack = [
    row.booking_date,
    row.counterparty,
    row.description,
    row.category.primary,
    row.category.sub ?? "",
    row.amount.amount_minor,
    row.printed_balance?.amount_minor ?? "",
    String(row.sequence_no + 1),
  ]
    .join(" ")
    .toLowerCase();
  return haystack.includes(needle);
}

export function filterLedgerRows(
  rows: TransactionRowDto[],
  report: ReconciliationReportDto,
  query: string,
  statusFilter: LedgerStatusFilter,
): TransactionRowDto[] {
  return rows.filter((row) => {
    if (!rowMatchesSearch(row, query)) {
      return false;
    }
    if (statusFilter === "divergence") {
      return report.first_divergence?.row_id === row.id;
    }
    if (statusFilter === "suspected_duplicate") {
      return isPendingDuplicate(row);
    }
    return true;
  });
}
