import {
  BillBridgeApiError,
  RevisionConflictError,
  type ApiErrorBody,
} from "./errors";

export const BILLBRIDGE_TOKEN_HEADER = "X-BillBridge-Token";
export const API_BASE_PATH = "/api/v1";

export type BillBridgeClientOptions = {
  getToken: () => string;
  fetchImpl?: typeof fetch;
  basePath?: string;
};

export type JsonRequest = {
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  path: string;
  body?: unknown;
  headers?: Record<string, string>;
};

function isApiErrorBody(value: unknown): value is ApiErrorBody {
  if (typeof value !== "object" || value === null || !("error" in value)) {
    return false;
  }
  const error = (value as { error: unknown }).error;
  return (
    typeof error === "object" &&
    error !== null &&
    "code" in error &&
    "message" in error &&
    typeof (error as { code: unknown }).code === "string" &&
    typeof (error as { message: unknown }).message === "string"
  );
}

function readLatestSnapshot(payload: unknown): unknown {
  if (typeof payload !== "object" || payload === null) {
    return payload;
  }
  if ("ledger" in payload) {
    return (payload as { ledger: unknown }).ledger;
  }
  if ("snapshot" in payload) {
    return (payload as { snapshot: unknown }).snapshot;
  }
  if (isApiErrorBody(payload) && payload.error.details !== undefined) {
    return payload.error.details;
  }
  return payload;
}

export function createBillBridgeClient(options: BillBridgeClientOptions) {
  const fetchImpl = options.fetchImpl ?? fetch;
  const basePath = options.basePath ?? API_BASE_PATH;

  async function requestJson<T>(request: JsonRequest): Promise<T> {
    const headers: Record<string, string> = {
      Accept: "application/json",
      [BILLBRIDGE_TOKEN_HEADER]: options.getToken(),
      ...request.headers,
    };

    const init: RequestInit = {
      method: request.method ?? "GET",
      headers,
    };

    if (request.body !== undefined) {
      headers["Content-Type"] = "application/json";
      init.body = JSON.stringify(request.body);
    }

    const response = await fetchImpl(`${basePath}${request.path}`, init);
    const text = await response.text();
    const payload: unknown = text.length === 0 ? null : JSON.parse(text);

    if (response.status === 409) {
      const message = isApiErrorBody(payload)
        ? payload.error.message
        : "REVISION_CONFLICT";
      const details = isApiErrorBody(payload) ? payload.error.details : payload;
      throw new RevisionConflictError(
        message,
        readLatestSnapshot(payload),
        details,
      );
    }

    if (!response.ok) {
      if (isApiErrorBody(payload)) {
        throw new BillBridgeApiError(
          response.status,
          payload.error.code,
          payload.error.message,
          payload.error.details,
        );
      }
      throw new BillBridgeApiError(
        response.status,
        "HTTP_ERROR",
        `Request failed with status ${response.status}`,
      );
    }

    return payload as T;
  }

  return { requestJson };
}

export type BillBridgeClient = ReturnType<typeof createBillBridgeClient>;
