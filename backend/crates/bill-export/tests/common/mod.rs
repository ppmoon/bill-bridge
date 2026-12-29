use bill_domain::{
    empty_report, evaluate_reconciliation, AnchorSource, BalanceAnchors, CashflowDirection,
    CategoryTag, CurrencyCode, DocumentId, DuplicateFlag, LocalDate, MoneyMinor, MoneyTotal,
    RowAuditStatus, RowOrigin, SourceAnchor, StatementLedger, StatementMetadata, TransactionRow,
};
use uuid::Uuid;

pub fn date(iso: &str) -> LocalDate {
    LocalDate::parse(iso).expect("valid fixture date")
}

pub fn money(amount: i64) -> MoneyMinor {
    MoneyMinor::new(amount, CurrencyCode::CNY).expect("non-negative")
}

pub fn total(amount: i128) -> MoneyTotal {
    MoneyTotal::new(amount, CurrencyCode::CNY)
}

pub fn row(
    seq: u32,
    amount: i64,
    direction: CashflowDirection,
    printed: Option<i128>,
    merchant: &str,
) -> TransactionRow {
    TransactionRow {
        id: Uuid::from_u128(u128::from(seq) + 1),
        statement_id: Uuid::from_u128(100),
        sequence_no: seq,
        booking_date: date("2026-01-15"),
        value_date: None,
        counterparty: merchant.into(),
        description: merchant.into(),
        amount: money(amount),
        direction,
        printed_balance: printed.map(total),
        external_ref_id: None,
        category: CategoryTag::uncategorized(),
        notes: String::new(),
        origin: RowOrigin::Extracted,
        audit_status: RowAuditStatus::Active,
        duplicate_flag: DuplicateFlag::None,
        source_anchor: SourceAnchor::ManualEntry,
    }
}

pub fn ledger_with(
    rows: Vec<TransactionRow>,
    opening: Option<i128>,
    closing: Option<i128>,
    has_printed: bool,
    display_name: &str,
) -> StatementLedger {
    let id = Uuid::from_u128(100);
    let mut ledger = StatementLedger {
        id,
        session_id: Uuid::from_u128(7),
        revision: 3,
        metadata: StatementMetadata {
            display_name: display_name.into(),
            account_label: "checking".into(),
            currency: CurrencyCode::CNY,
            period: None,
            has_printed_balance_column: has_printed,
            source_document_id: DocumentId::from_u128(9),
        },
        balance_anchors: BalanceAnchors {
            opening_balance: opening.map(total),
            closing_balance: closing.map(total),
            anchor_source: if opening.is_some() || closing.is_some() {
                AnchorSource::Printed
            } else {
                AnchorSource::None
            },
        },
        rows,
        report: empty_report(id, CurrencyCode::CNY),
    };
    ledger.report = evaluate_reconciliation(&ledger).expect("reconcile fixture");
    ledger.report.ledger_revision = ledger.revision;
    ledger
}

pub fn verified_ledger() -> StatementLedger {
    ledger_with(
        vec![row(0, 1000, CashflowDirection::Outflow, Some(9000), "shop")],
        Some(10_000),
        Some(9_000),
        true,
        "verified-stmt",
    )
}

pub fn mismatch_ledger() -> StatementLedger {
    ledger_with(
        vec![row(0, 1000, CashflowDirection::Outflow, Some(8000), "shop")],
        Some(10_000),
        Some(8_000),
        true,
        "mismatch-stmt",
    )
}

pub fn unverifiable_ledger() -> StatementLedger {
    ledger_with(
        vec![row(0, 1000, CashflowDirection::Outflow, None, "wechat")],
        None,
        None,
        false,
        "unverifiable-stmt",
    )
}
