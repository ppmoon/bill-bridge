/** @vitest-environment jsdom */
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ExportGatePanel } from "./ExportGatePanel";
import { deriveExportGate } from "./exportGateState";

const mismatched = [
  {
    statement_id: "stmt-1",
    display_name: "招行信用卡_12月",
    ledger_revision: 7,
    summary_discrepancy: { amount_minor: "-25600", currency: "CNY" as const },
  },
];

afterEach(() => {
  cleanup();
});

describe("ExportGate lock and ForceExportAcknowledgment modal", () => {
  it("locks the regular export button when any ledger is mismatched", () => {
    expect(
      deriveExportGate([
        {
          id: "stmt-1",
          display_name: "招行",
          revision: 7,
          status: "mismatch",
          currency: "CNY",
        },
      ]),
    ).toBe("blocked_by_mismatch");

    render(
      <ExportGatePanel
        ledgers={[
          {
            id: "stmt-1",
            display_name: "招行",
            revision: 7,
            status: "mismatch",
            currency: "CNY",
          },
        ]}
        gate="blocked_by_mismatch"
        mismatched={mismatched}
        busy={false}
        lastWarning={null}
        onExport={async () => undefined}
        onForceExport={async () => undefined}
        onReturnToFix={() => undefined}
      />,
    );

    expect(screen.getByText("常规导出已锁定")).toBeTruthy();
    expect(screen.getByRole("button", { name: "导出文件" })).toHaveProperty(
      "disabled",
      true,
    );
  });

  it("requires the acknowledgment checkbox before force export", async () => {
    const user = userEvent.setup();
    const onForceExport = vi.fn(async () => undefined);
    render(
      <ExportGatePanel
        ledgers={[
          {
            id: "stmt-1",
            display_name: "招行",
            revision: 7,
            status: "mismatch",
            currency: "CNY",
          },
        ]}
        gate="blocked_by_mismatch"
        mismatched={mismatched}
        busy={false}
        lastWarning={null}
        onExport={async () => undefined}
        onForceExport={onForceExport}
        onReturnToFix={() => undefined}
      />,
    );

    await user.click(screen.getByRole("button", { name: "查看差额并强制导出" }));
    expect(screen.getByRole("alertdialog").textContent).toContain("-¥256.00");
    expect(screen.getByRole("alertdialog").textContent).toContain("版本");
    expect(screen.getByRole("alertdialog").textContent).toContain("7");
    const confirm = screen.getByRole("button", { name: "强制导出（附差额警告）" });
    expect(confirm).toHaveProperty("disabled", true);
    await user.click(
      screen.getByLabelText(
        "我已知晓上述精确差额风险，仍确认提交 ForceExportAcknowledgment。",
      ),
    );
    expect(confirm).toHaveProperty("disabled", false);
    await user.click(confirm);
    expect(onForceExport).toHaveBeenCalledWith("standard_csv");
  });
});
