import type { StatementLedgerDto } from "../../shared/types/generated";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function isStatementLedgerDto(value: unknown): value is StatementLedgerDto {
  if (!isRecord(value)) {
    return false;
  }
  return (
    typeof value.id === "string" &&
    typeof value.revision === "number" &&
    Array.isArray(value.rows) &&
    isRecord(value.report) &&
    isRecord(value.metadata)
  );
}

/** Accept a ledger snapshot from GET, command responses, or 409 conflict details. */
export function extractLedgerSnapshot(value: unknown): StatementLedgerDto | null {
  if (isStatementLedgerDto(value)) {
    return value;
  }
  if (!isRecord(value)) {
    return null;
  }
  if (isStatementLedgerDto(value.ledger)) {
    return value.ledger;
  }
  if (isRecord(value.details) && isStatementLedgerDto(value.details.ledger)) {
    return value.details.ledger;
  }
  if (isRecord(value.error) && isRecord(value.error.details)) {
    if (isStatementLedgerDto(value.error.details.ledger)) {
      return value.error.details.ledger;
    }
  }
  return null;
}
