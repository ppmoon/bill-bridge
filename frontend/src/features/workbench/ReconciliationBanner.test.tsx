/** @vitest-environment jsdom */
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ReconciliationBanner } from "./ReconciliationBanner";
import { fixtureReport } from "./testFixtures";

const anchors = {
  opening_balance: { amount_minor: "1000000", currency: "CNY" as const },
  closing_balance: { amount_minor: "1012800", currency: "CNY" as const },
  anchor_source: "printed" as const,
};

describe("ReconciliationBanner three-state diagnosis", () => {
  it("renders verified, mismatch, and unverifiable lamps with distinct copy", () => {
    const { rerender } = render(
      <ReconciliationBanner
        report={fixtureReport({
          status: "verified",
          summary_discrepancy: { amount_minor: "0", currency: "CNY" },
          first_divergence: null,
          sign_flip_candidates: [],
        })}
        anchors={anchors}
        busy={false}
        onJumpToDivergence={() => undefined}
        onFlipRow={() => undefined}
        onFlipAll={() => undefined}
      />,
    );
    expect(screen.getByText("已对平 (Verified)")).toBeTruthy();

    rerender(
      <ReconciliationBanner
        report={fixtureReport()}
        anchors={anchors}
        busy={false}
        onJumpToDivergence={() => undefined}
        onFlipRow={() => undefined}
        onFlipAll={() => undefined}
      />,
    );
    expect(screen.getByText("未对平 (Mismatch)")).toBeTruthy();
    expect(screen.getByText("差额 -¥256.00")).toBeTruthy();

    rerender(
      <ReconciliationBanner
        report={fixtureReport({
          status: "unverifiable",
          summary_discrepancy: null,
          first_divergence: null,
          sign_flip_candidates: [],
          expected_closing_balance: null,
        })}
        anchors={{
          opening_balance: null,
          closing_balance: null,
          anchor_source: "none",
        }}
        busy={false}
        onJumpToDivergence={() => undefined}
        onFlipRow={() => undefined}
        onFlipAll={() => undefined}
      />,
    );
    expect(screen.getByText("无法验证 (Unverifiable)")).toBeTruthy();
    expect(screen.queryByText("已对平 (Verified)")).toBeNull();
  });

  it("dispatches first-divergence jump and one-click sign-flip actions", async () => {
    const user = userEvent.setup();
    const onJump = vi.fn();
    const onFlipRow = vi.fn();
    const onFlipAll = vi.fn();
    render(
      <ReconciliationBanner
        report={fixtureReport()}
        anchors={anchors}
        busy={false}
        onJumpToDivergence={onJump}
        onFlipRow={onFlipRow}
        onFlipAll={onFlipAll}
      />,
    );

    await user.click(screen.getByRole("button", { name: "定位首次断裂点 #1" }));
    await user.click(screen.getByRole("button", { name: "翻转该行方向" }));
    await user.click(screen.getByRole("button", { name: "整表翻转方向" }));
    expect(onJump).toHaveBeenCalledWith("row-1");
    expect(onFlipRow).toHaveBeenCalledWith("row-1");
    expect(onFlipAll).toHaveBeenCalledTimes(1);
  });
});
