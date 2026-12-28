import { describe, expect, it } from "vitest";
import { createBillBridgeClient } from "./client";
import { RevisionConflictError } from "./errors";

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

  it("maps HTTP 409 to RevisionConflictError for resync", async () => {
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
});
