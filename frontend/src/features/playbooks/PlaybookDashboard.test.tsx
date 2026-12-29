/** @vitest-environment jsdom */
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type {
  CurrencyCode,
  Playbook1CurrencyResultDto,
  Playbook2CurrencyResultDto,
  Playbook3CurrencyResultDto,
  PlaybookRunResponseDto,
} from "../../shared/types/generated";
import { DataTrustBanner } from "./DataTrustBanner";
import { PlaybookDashboard } from "./PlaybookDashboard";

const result: PlaybookRunResponseDto = {
  trust: "contains_mismatch",
  playbook1: {
    trust: "contains_mismatch",
    results_by_currency: {
      CNY: {
        subscriptions: [
          {
            normalized_merchant: "netflix",
            inferred_cadence: "monthly",
            typical_amount: { amount_minor: "1500", currency: "CNY" },
            annualized_cost: { amount_minor: "18000", currency: "CNY" },
            occurrence_row_ids: [
              { statement_id: "stmt-cny", transaction_id: "row-cny" },
            ],
          },
        ],
      },
      USD: { subscriptions: [] },
    } as unknown as Record<CurrencyCode, Playbook1CurrencyResultDto>,
  },
  playbook2: {
    trust: "contains_mismatch",
    results_by_currency: {
      CNY: {
        total_inflow: { amount_minor: "100000", currency: "CNY" },
        total_outflow: { amount_minor: "40000", currency: "CNY" },
        net_savings: { amount_minor: "60000", currency: "CNY" },
        savings_rate_bps: { bps: 6000 },
        fixed_outflow: { amount_minor: "10000", currency: "CNY" },
        discretionary_outflow: { amount_minor: "30000", currency: "CNY" },
        fixed_share_bps: { bps: 2500 },
        discretionary_share_bps: { bps: 7500 },
        category_breakdown: [],
      },
      USD: {
        total_inflow: { amount_minor: "20000", currency: "USD" },
        total_outflow: { amount_minor: "5000", currency: "USD" },
        net_savings: { amount_minor: "15000", currency: "USD" },
        savings_rate_bps: { bps: 7500 },
        fixed_outflow: { amount_minor: "0", currency: "USD" },
        discretionary_outflow: { amount_minor: "5000", currency: "USD" },
        fixed_share_bps: { bps: 0 },
        discretionary_share_bps: { bps: 10000 },
        category_breakdown: [],
      },
    } as unknown as Record<CurrencyCode, Playbook2CurrencyResultDto>,
  },
  playbook3: {
    trust: "contains_mismatch",
    results_by_currency: {
      CNY: {
        anomalies: [],
        pending_suspected_duplicates: [],
        refund_pairs: [],
        transfer_candidates: [],
        excluded_rows: [],
      },
      USD: {
        anomalies: [],
        pending_suspected_duplicates: [],
        refund_pairs: [],
        transfer_candidates: [],
        excluded_rows: [],
      },
    } as unknown as Record<CurrencyCode, Playbook3CurrencyResultDto>,
  },
  internal_transfers: [
    {
      id: "pair-1",
      outflow_statement_id: "stmt-cny",
      outflow_row_id: "out-1",
      inflow_statement_id: "stmt-cny-2",
      inflow_row_id: "in-1",
      amount: { amount_minor: "50000", currency: "CNY" },
      date_gap_days: 1,
      status: "suggested",
    },
  ],
};

describe("Playbook multi-currency rendering", () => {
  it("keeps CNY and USD isolated and never sums across currencies", async () => {
    const user = userEvent.setup();
    render(
      <>
        <DataTrustBanner
          trust="contains_mismatch"
          unverifiableCount={0}
          mismatchCount={1}
        />
        <PlaybookDashboard result={result} onJumpToRow={() => undefined} />
      </>,
    );

    expect(screen.getByText("✕ 警告：所选范围含未对平账单")).toBeTruthy();
    expect(screen.getByRole("button", { name: "CNY" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "USD" })).toBeTruthy();
    expect(screen.getByText("netflix")).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Playbook 2 · 收支与储蓄率" }));
    expect(screen.getByText("¥1000.00")).toBeTruthy();
    expect(screen.queryByText("$200.00")).toBeNull();

    await user.click(screen.getByRole("button", { name: "USD" }));
    expect(screen.getByText("$200.00")).toBeTruthy();
    expect(screen.queryByText("¥1000.00")).toBeNull();
    expect(screen.getByText("内部转账配对")).toBeTruthy();
    expect(screen.getByText("¥500.00")).toBeTruthy();
  });
});
