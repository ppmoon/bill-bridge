import type {
  ReconciliationReportDto,
  StatementLedgerDto,
  TransactionRowDto,
} from "../../shared/types/generated";

export function fixtureRow(
  overrides: Partial<TransactionRowDto> = {},
): TransactionRowDto {
  return {
    id: "row-1",
    statement_id: "stmt-1",
    sequence_no: 0,
    booking_date: "2026-12-08",
    value_date: null,
    counterparty: "航空",
    description: "退票",
    amount: { amount_minor: "12800", currency: "CNY" },
    direction: "outflow",
    printed_balance: { amount_minor: "2261750", currency: "CNY" },
    external_ref_id: null,
    category: { primary: "travel", sub: null, is_fixed_expense: false },
    notes: "",
    origin: { kind: "extracted" },
    audit_status: "active",
    duplicate_flag: { kind: "none" },
    source_anchor: {
      kind: "csv_line_ref",
      line_number: 14,
      sanitized_preview: "2026-12-08,退票,128.00",
    },
    ...overrides,
  };
}

export function fixtureReport(
  overrides: Partial<ReconciliationReportDto> = {},
): ReconciliationReportDto {
  return {
    statement_id: "stmt-1",
    ledger_revision: 1,
    status: "mismatch",
    active_row_count: 1,
    excluded_row_count: 0,
    pending_duplicate_count: 0,
    inflow_total: { amount_minor: "0", currency: "CNY" },
    outflow_total: { amount_minor: "12800", currency: "CNY" },
    expected_closing_balance: { amount_minor: "987200", currency: "CNY" },
    summary_discrepancy: { amount_minor: "-25600", currency: "CNY" },
    first_divergence: {
      row_id: "row-1",
      sequence_no: 0,
      expected_running_balance: { amount_minor: "987200", currency: "CNY" },
      printed_balance: { amount_minor: "1012800", currency: "CNY" },
      step_discrepancy: { amount_minor: "-25600", currency: "CNY" },
    },
    sign_flip_candidates: [
      {
        row_id: "row-1",
        sequence_no: 0,
        current_direction: "outflow",
        amount: { amount_minor: "12800", currency: "CNY" },
        flip_effect: { amount_minor: "25600", currency: "CNY" },
      },
    ],
    ...overrides,
  };
}

export function fixtureLedger(
  overrides: Partial<StatementLedgerDto> = {},
): StatementLedgerDto {
  const report = overrides.report ?? fixtureReport();
  return {
    id: "stmt-1",
    session_id: "sess-1",
    revision: 1,
    metadata: {
      display_name: "招行信用卡_12月",
      account_label: "credit",
      currency: "CNY",
      period: null,
      has_printed_balance_column: true,
      source_document_id: "doc-1",
    },
    balance_anchors: {
      opening_balance: { amount_minor: "1000000", currency: "CNY" },
      closing_balance: { amount_minor: "1012800", currency: "CNY" },
      anchor_source: "printed",
    },
    rows: [fixtureRow()],
    report,
    ...overrides,
  };
}
