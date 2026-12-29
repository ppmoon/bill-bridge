/** @vitest-environment jsdom */
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { BillBridgeClient } from "../../shared/api";
import { RevisionConflictError } from "../../shared/api";
import { ReconciliationWorkbench } from "./ReconciliationWorkbench";
import { fixtureLedger } from "./testFixtures";

function stubClient(overrides: Partial<BillBridgeClient>): BillBridgeClient {
  return {
    requestJson: vi.fn(),
    createSession: vi.fn(),
    getSession: vi.fn(),
    deleteSession: vi.fn(),
    listLedgers: vi.fn(),
    getLedger: vi.fn(),
    applyLedgerCommand: vi.fn(),
    undoLedger: vi.fn(),
    redoLedger: vi.fn(),
    runPlaybooks: vi.fn(),
    exportLedgers: vi.fn(),
    uploadDocument: vi.fn(),
    previewRedaction: vi.fn(),
    confirmRedaction: vi.fn(),
    issueConsentToken: vi.fn(),
    extractDocument: vi.fn(),
    ...overrides,
  } as BillBridgeClient;
}

describe("ReconciliationWorkbench revision conflict", () => {
  it("resyncs from the 409 latest snapshot and prompts the user", async () => {
    const user = userEvent.setup();
    const initial = fixtureLedger({ revision: 1 });
    const latest = fixtureLedger({
      revision: 4,
      report: {
        ...initial.report,
        ledger_revision: 4,
        status: "verified",
        summary_discrepancy: { amount_minor: "0", currency: "CNY" },
        first_divergence: null,
        sign_flip_candidates: [],
      },
    });
    const client = stubClient({
      getLedger: vi.fn(async () => initial),
      applyLedgerCommand: vi.fn(async () => {
        throw new RevisionConflictError("conflict", {
          expected_revision: 1,
          actual_revision: 4,
          ledger: latest,
        });
      }),
    });

    render(
      <ReconciliationWorkbench
        client={client}
        sessionId="sess-1"
        ledgerId="stmt-1"
        csvPreview={null}
        pageImages={{}}
        drawerOpen
        onDrawerOpenChange={() => undefined}
      />,
    );

    await screen.findByText("未对平 (Mismatch)");
    await user.click(screen.getByRole("button", { name: "翻转该行方向" }));
    await waitFor(() => {
      expect(
        screen.getByText("账单版本已变化，已按最新快照重新同步，请核对后再提交。"),
      ).toBeTruthy();
    });
    expect(screen.getByText("已对平 (Verified)")).toBeTruthy();
    expect(client.applyLedgerCommand).toHaveBeenCalledWith(
      "sess-1",
      "stmt-1",
      1,
      { kind: "flip_direction", row_id: "row-1" },
    );
  });
});
