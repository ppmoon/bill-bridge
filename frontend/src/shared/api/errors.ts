export type ApiErrorBody = {
  error: {
    code: string;
    message: string;
    details?: unknown;
  };
};

export class BillBridgeApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly details: unknown;

  constructor(status: number, code: string, message: string, details?: unknown) {
    super(message);
    this.name = "BillBridgeApiError";
    this.status = status;
    this.code = code;
    this.details = details;
  }
}

/** HTTP 409 REVISION_CONFLICT — caller should resync from the latest ledger snapshot. */
export class RevisionConflictError extends BillBridgeApiError {
  readonly latestSnapshot: unknown;

  constructor(message: string, latestSnapshot: unknown, details?: unknown) {
    super(409, "REVISION_CONFLICT", message, details);
    this.name = "RevisionConflictError";
    this.latestSnapshot = latestSnapshot;
  }
}

export function isRevisionConflictError(
  error: unknown,
): error is RevisionConflictError {
  return error instanceof RevisionConflictError;
}
