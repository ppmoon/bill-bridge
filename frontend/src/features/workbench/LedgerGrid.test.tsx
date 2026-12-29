/** @vitest-environment jsdom */
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { LedgerGrid } from "./LedgerGrid";
import { fixtureReport, fixtureRow } from "./testFixtures";

describe("LedgerGrid suspected duplicate resolution", () => {
  it("requires an explicit human click and never auto-deletes", async () => {
    const user = userEvent.setup();
    const onResolve = vi.fn(async () => undefined);
    const row = fixtureRow({
      duplicate_flag: {
        kind: "suspected_duplicate",
        cluster_id: "cluster-9",
        resolution: "pending",
      },
    });

    render(
      <LedgerGrid
        rows={[row]}
        report={fixtureReport({ pending_duplicate_count: 1 })}
        currency="CNY"
        activeRowId={row.id}
        jumpRowId={null}
        busy={false}
        onSelectRow={() => undefined}
        onCommitAmount={async () => undefined}
        onCommitPrintedBalance={async () => undefined}
        onCommitText={async () => undefined}
        onCommitCategory={async () => undefined}
        onFlipDirection={async () => undefined}
        onResolveDuplicate={onResolve}
      />,
    );

    expect(screen.getByText("疑似重复")).toBeTruthy();
    expect(onResolve).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "确认重复" }));
    expect(onResolve).toHaveBeenCalledWith(
      "cluster-9",
      "row-1",
      "confirmed_duplicate",
    );
    await user.click(screen.getByRole("button", { name: "标为独立交易" }));
    expect(onResolve).toHaveBeenCalledWith(
      "cluster-9",
      "row-1",
      "marked_distinct",
    );
  });
});
