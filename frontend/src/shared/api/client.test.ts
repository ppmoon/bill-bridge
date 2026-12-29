import { describe, expect, it } from "vitest";
import { createBillBridgeClient } from "./client";
import { BillBridgeApiError, RevisionConflictError, userFacingErrorMessage } from "./errors";

describe("createBillBridgeClient", () => {
  it("injects the X-BillBridge-Token header", async () => {
    let capturedInit: RequestInit | undefined;
    const fetchImpl: typeof fetch = async (_input, init) => {
      capturedInit = init;
      return new Response(JSON.stringify({ ok: true }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      });
    };

    const client = createBillBridgeClient({
      getToken: () => "test-token",
      fetchImpl,
    });

    await expect(client.requestJson({ path: "/sessions" })).resolves.toEqual({
      ok: true,
    });

    expect(capturedInit).toBeDefined();
    const headers = capturedInit?.headers as Record<string, string>;
    expect(headers["X-BillBridge-Token"]).toBe("test-token");
  });

  it("maps HTTP 409 REVISION_CONFLICT to RevisionConflictError for resync", async () => {
    const latest = { statement_id: "abc", revision: 6 };
    const fetchImpl: typeof fetch = async () => {
      return new Response(
        JSON.stringify({
          error: {
            code: "REVISION_CONFLICT",
            message: "ledger revision conflict",
            details: latest,
          },
          ledger: latest,
        }),
        {
          status: 409,
          headers: { "Content-Type": "application/json" },
        },
      );
    };

    const client = createBillBridgeClient({
      getToken: () => "test-token",
      fetchImpl,
    });

    await expect(
      client.requestJson({
        method: "POST",
        path: "/ledgers/abc/commands",
        body: { expected_revision: 5 },
      }),
    ).rejects.toSatisfy((error: unknown) => {
      expect(error).toBeInstanceOf(RevisionConflictError);
      const conflict = error as RevisionConflictError;
      expect(conflict.status).toBe(409);
      expect(conflict.code).toBe("REVISION_CONFLICT");
      expect(conflict.latestSnapshot).toEqual(latest);
      return true;
    });
  });

  it("creates a session and uploads a document with token and filename", async () => {
    const calls: Array<{ url: string; init: RequestInit | undefined }> = [];
    const fetchImpl: typeof fetch = async (input, init) => {
      calls.push({ url: String(input), init });
      if (String(input).endsWith("/sessions")) {
        return new Response(
          JSON.stringify({ session_id: "sid-1", session_revision: 1 }),
          { status: 201, headers: { "Content-Type": "application/json" } },
        );
      }
      return new Response(
        JSON.stringify({
          document_id: "doc-1",
          session_id: "sid-1",
          original_filename: "bank.csv",
          detected_format: "csv_bank_generic",
          encoding: "utf8",
          status: "redacting",
          raw_bytes_present: true,
          text_policy: null,
          pages: [],
          artifact_id: null,
          sanitized_hash: null,
          preview: { masked_text: "ok", audit: {
            bank_cards_masked: 0,
            id_numbers_masked: 0,
            phones_masked: 0,
            emails_masked: 0,
            keywords_masked: 0,
          } },
        }),
        { status: 201, headers: { "Content-Type": "application/json" } },
      );
    };

    const client = createBillBridgeClient({
      getToken: () => "tok",
      fetchImpl,
    });
    await expect(client.createSession()).resolves.toEqual({
      session_id: "sid-1",
      session_revision: 1,
    });
    await client.uploadDocument("sid-1", {
      filename: "bank.csv",
      bytes: new Uint8Array([1, 2, 3]),
      flow: "csv",
    });
    expect(calls[1]?.url).toContain("/sessions/sid-1/documents?");
    expect(calls[1]?.url).toContain("filename=bank.csv");
    const headers = calls[1]?.init?.headers as Record<string, string>;
    expect(headers["X-BillBridge-Token"]).toBe("tok");
    expect(headers["X-Filename"]).toBe("bank.csv");
    expect(headers["Content-Type"]).toBe("application/octet-stream");
  });

  it("maps encrypted PDF, payload, and vision failures to Chinese messages", async () => {
    const cases: Array<{ status: number; code: string; snippet: string }> = [
      { status: 422, code: "PDF_ENCRYPTED_UNSUPPORTED", snippet: "密码保护" },
      { status: 413, code: "PAYLOAD_TOO_LARGE", snippet: "文件过大" },
      { status: 504, code: "VISION_PROVIDER_TIMEOUT", snippet: "超时" },
      { status: 502, code: "VISION_SCHEMA_INVALID", snippet: "无法识别" },
      { status: 429, code: "VISION_RATE_LIMITED", snippet: "频繁" },
    ];

    for (const item of cases) {
      const fetchImpl: typeof fetch = async () =>
        new Response(
          JSON.stringify({ error: { code: item.code, message: item.code } }),
          { status: item.status, headers: { "Content-Type": "application/json" } },
        );
      const client = createBillBridgeClient({ getToken: () => "tok", fetchImpl });
      await expect(client.createSession()).rejects.toSatisfy((error: unknown) => {
        expect(error).toBeInstanceOf(BillBridgeApiError);
        expect(userFacingErrorMessage(error)).toContain(item.snippet);
        return true;
      });
    }
  });

  it("calls Stage 3/4 ledger, playbook, and export endpoints", async () => {
    const calls: string[] = [];
    const fetchImpl: typeof fetch = async (input, init) => {
      calls.push(`${init?.method ?? "GET"} ${String(input)}`);
      return new Response(JSON.stringify({ ok: true }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      });
    };
    const client = createBillBridgeClient({ getToken: () => "tok", fetchImpl });
    await client.getLedger("sid", "lid");
    await client.applyLedgerCommand("sid", "lid", 3, {
      kind: "flip_direction",
      row_id: "row-1",
    });
    await client.undoLedger("sid", "lid", 4);
    await client.redoLedger("sid", "lid", 5);
    await client.runPlaybooks("sid", null);
    await client.exportLedgers("sid", {
      statement_ids: ["lid"],
      target_format: "standard_csv",
      force_export_acknowledgment: null,
      beancount_mapping: null,
    });
    expect(calls).toEqual([
      "GET /api/v1/sessions/sid/ledgers/lid",
      "POST /api/v1/sessions/sid/ledgers/lid/commands",
      "POST /api/v1/sessions/sid/ledgers/lid/undo",
      "POST /api/v1/sessions/sid/ledgers/lid/redo",
      "POST /api/v1/sessions/sid/playbooks/run",
      "POST /api/v1/sessions/sid/exports",
    ]);
  });

  it("surfaces applyLedgerCommand 409 as RevisionConflictError", async () => {
    const latest = { id: "lid", revision: 9, rows: [], report: {}, metadata: {} };
    const fetchImpl: typeof fetch = async () =>
      new Response(
        JSON.stringify({
          error: {
            code: "REVISION_CONFLICT",
            message: "optimistic revision conflict",
            details: { expected_revision: 8, actual_revision: 9, ledger: latest },
          },
        }),
        { status: 409, headers: { "Content-Type": "application/json" } },
      );
    const client = createBillBridgeClient({ getToken: () => "tok", fetchImpl });
    await expect(
      client.applyLedgerCommand("sid", "lid", 8, {
        kind: "flip_direction",
        row_id: "row-1",
      }),
    ).rejects.toBeInstanceOf(RevisionConflictError);
  });

  it("keeps non-revision 409 responses as BillBridgeApiError", async () => {
    const fetchImpl: typeof fetch = async () =>
      new Response(
        JSON.stringify({
          error: { code: "RAW_BYTES_ALREADY_RELEASED", message: "released" },
        }),
        { status: 409, headers: { "Content-Type": "application/json" } },
      );
    const client = createBillBridgeClient({ getToken: () => "tok", fetchImpl });
    await expect(client.previewRedaction("s", "d", null)).rejects.toSatisfy(
      (error: unknown) => {
        expect(error).toBeInstanceOf(BillBridgeApiError);
        expect(error).not.toBeInstanceOf(RevisionConflictError);
        expect((error as BillBridgeApiError).code).toBe("RAW_BYTES_ALREADY_RELEASED");
        return true;
      },
    );
  });
});
