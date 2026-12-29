import type {
  AnalysisScopeDto,
  ConsentTokenRequestDto,
  CsvColumnMapDto,
  CsvDialectDto,
  ExportArtifactDto,
  ExportRequestDto,
  ExtractModeDto,
  ExtractRequestDto,
  ExtractResponseDto,
  ForceExportAcknowledgment,
  LedgerCommand,
  LedgerCommandRequestDto,
  LedgerCommandResponseDto,
  LedgerListDto,
  PlaybookRunRequestDto,
  PlaybookRunResponseDto,
  ProviderConsentTokenDto,
  RedactionConfirmRequestDto,
  RedactionConfirmResponseDto,
  RedactionPreviewDto,
  RedactionPreviewRequestDto,
  SessionCreatedDto,
  SessionOverviewDto,
  SourceDocumentDto,
  StatementLedgerDto,
  TextRedactionPolicyDto,
  UndoRedoRequestDto,
} from "../types/generated";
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

export type UploadDocumentOptions = {
  filename: string;
  bytes: ArrayBuffer | Uint8Array;
  flow?: string;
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

function parsePayload(text: string): unknown {
  if (text.length === 0) {
    return null;
  }
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return text;
  }
}

export function createBillBridgeClient(options: BillBridgeClientOptions) {
  const fetchImpl = options.fetchImpl ?? fetch;
  const basePath = options.basePath ?? API_BASE_PATH;

  async function send(
    path: string,
    init: RequestInit,
  ): Promise<{ response: Response; payload: unknown }> {
    let response: Response;
    try {
      response = await fetchImpl(`${basePath}${path}`, init);
    } catch (error) {
      throw new BillBridgeApiError(
        0,
        "NETWORK_ERROR",
        error instanceof Error ? error.message : "network error",
      );
    }
    const text = await response.text();
    return { response, payload: parsePayload(text) };
  }

  function throwForStatus(response: Response, payload: unknown): void {
    if (response.status === 409) {
      const code = isApiErrorBody(payload) ? payload.error.code : "HTTP_ERROR";
      if (code === "REVISION_CONFLICT") {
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
      const fallbackCode =
        response.status === 413
          ? "PAYLOAD_TOO_LARGE"
          : response.status === 429
            ? "VISION_RATE_LIMITED"
            : response.status === 502
              ? "VISION_SCHEMA_INVALID"
              : response.status === 504
                ? "VISION_PROVIDER_TIMEOUT"
                : "HTTP_ERROR";
      throw new BillBridgeApiError(
        response.status,
        fallbackCode,
        `Request failed with status ${response.status}`,
      );
    }
  }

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

    const { response, payload } = await send(request.path, init);
    throwForStatus(response, payload);
    return payload as T;
  }

  async function requestBinary<T>(
    path: string,
    bytes: ArrayBuffer | Uint8Array,
    extraHeaders: Record<string, string>,
  ): Promise<T> {
    const headers: Record<string, string> = {
      Accept: "application/json",
      "Content-Type": "application/octet-stream",
      [BILLBRIDGE_TOKEN_HEADER]: options.getToken(),
      ...extraHeaders,
    };
    const body = new Uint8Array(bytes.byteLength);
    if (bytes instanceof Uint8Array) {
      body.set(bytes);
    } else {
      body.set(new Uint8Array(bytes));
    }
    const { response, payload } = await send(path, {
      method: "POST",
      headers,
      body: body.buffer,
    });
    throwForStatus(response, payload);
    return payload as T;
  }

  return {
    requestJson,
    createSession(): Promise<SessionCreatedDto> {
      return requestJson<SessionCreatedDto>({
        method: "POST",
        path: "/sessions",
        body: {},
      });
    },
    getSession(sessionId: string): Promise<SessionOverviewDto> {
      return requestJson<SessionOverviewDto>({
        path: `/sessions/${sessionId}`,
      });
    },
    async deleteSession(sessionId: string): Promise<void> {
      await requestJson<null>({
        method: "DELETE",
        path: `/sessions/${sessionId}`,
      });
    },
    listLedgers(sessionId: string): Promise<LedgerListDto> {
      return requestJson<LedgerListDto>({
        path: `/sessions/${sessionId}/ledgers`,
      });
    },
    getLedger(sessionId: string, ledgerId: string): Promise<StatementLedgerDto> {
      return requestJson<StatementLedgerDto>({
        path: `/sessions/${sessionId}/ledgers/${ledgerId}`,
      });
    },
    applyLedgerCommand(
      sessionId: string,
      ledgerId: string,
      expectedRevision: number,
      command: LedgerCommand,
    ): Promise<LedgerCommandResponseDto> {
      const body: LedgerCommandRequestDto = {
        expected_revision: expectedRevision,
        command,
      };
      return requestJson<LedgerCommandResponseDto>({
        method: "POST",
        path: `/sessions/${sessionId}/ledgers/${ledgerId}/commands`,
        body,
      });
    },
    undoLedger(
      sessionId: string,
      ledgerId: string,
      expectedRevision: number,
    ): Promise<LedgerCommandResponseDto> {
      const body: UndoRedoRequestDto = { expected_revision: expectedRevision };
      return requestJson<LedgerCommandResponseDto>({
        method: "POST",
        path: `/sessions/${sessionId}/ledgers/${ledgerId}/undo`,
        body,
      });
    },
    redoLedger(
      sessionId: string,
      ledgerId: string,
      expectedRevision: number,
    ): Promise<LedgerCommandResponseDto> {
      const body: UndoRedoRequestDto = { expected_revision: expectedRevision };
      return requestJson<LedgerCommandResponseDto>({
        method: "POST",
        path: `/sessions/${sessionId}/ledgers/${ledgerId}/redo`,
        body,
      });
    },
    runPlaybooks(
      sessionId: string,
      scope: AnalysisScopeDto | null = null,
    ): Promise<PlaybookRunResponseDto> {
      const body: PlaybookRunRequestDto = { scope };
      return requestJson<PlaybookRunResponseDto>({
        method: "POST",
        path: `/sessions/${sessionId}/playbooks/run`,
        body,
      });
    },
    exportLedgers(
      sessionId: string,
      request: ExportRequestDto,
      forceExportAcknowledgment?: ForceExportAcknowledgment | null,
    ): Promise<ExportArtifactDto> {
      const body: ExportRequestDto = {
        ...request,
        force_export_acknowledgment:
          forceExportAcknowledgment === undefined
            ? request.force_export_acknowledgment
            : forceExportAcknowledgment,
      };
      return requestJson<ExportArtifactDto>({
        method: "POST",
        path: `/sessions/${sessionId}/exports`,
        body,
      });
    },
    uploadDocument(
      sessionId: string,
      upload: UploadDocumentOptions,
    ): Promise<SourceDocumentDto> {
      const params = new URLSearchParams();
      params.set("filename", upload.filename);
      if (upload.flow !== undefined && upload.flow.length > 0) {
        params.set("flow", upload.flow);
      }
      return requestBinary<SourceDocumentDto>(
        `/sessions/${sessionId}/documents?${params.toString()}`,
        upload.bytes,
        { "X-Filename": upload.filename },
      );
    },
    previewRedaction(
      sessionId: string,
      documentId: string,
      policy: TextRedactionPolicyDto | null,
    ): Promise<RedactionPreviewDto> {
      const body: RedactionPreviewRequestDto = { policy };
      return requestJson<RedactionPreviewDto>({
        method: "POST",
        path: `/sessions/${sessionId}/documents/${documentId}/redaction/preview`,
        body,
      });
    },
    confirmRedaction(
      sessionId: string,
      documentId: string,
      body: RedactionConfirmRequestDto,
    ): Promise<RedactionConfirmResponseDto> {
      return requestJson<RedactionConfirmResponseDto>({
        method: "POST",
        path: `/sessions/${sessionId}/documents/${documentId}/redaction/confirm`,
        body,
      });
    },
    issueConsentToken(
      sessionId: string,
      documentId: string,
      body: ConsentTokenRequestDto,
    ): Promise<ProviderConsentTokenDto> {
      return requestJson<ProviderConsentTokenDto>({
        method: "POST",
        path: `/sessions/${sessionId}/documents/${documentId}/consent-tokens`,
        body,
      });
    },
    extractDocument(
      sessionId: string,
      documentId: string,
      body: ExtractRequestDto,
    ): Promise<ExtractResponseDto> {
      return requestJson<ExtractResponseDto>({
        method: "POST",
        path: `/sessions/${sessionId}/documents/${documentId}/extract`,
        body,
      });
    },
  };
}

export type BillBridgeClient = ReturnType<typeof createBillBridgeClient>;

export type DeterministicExtractInput = {
  mode: ExtractModeDto;
  csvDialect: CsvDialectDto | null;
  csvColumnMap: CsvColumnMapDto | null;
};
