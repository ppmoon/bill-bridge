use bill_domain::{
    empty_report, AnchorSource, BalanceAnchors, CashflowDirection, CategoryTag, CurrencyCode,
    DocumentId, DuplicateFlag, LocalDate, MoneyMinor, MoneyTotal, RowAuditStatus, RowOrigin,
    SourceAnchor, StatementLedger, StatementMetadata, TransactionRow,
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
) -> StatementLedger {
    let id = Uuid::from_u128(100);
    StatementLedger {
        id,
        session_id: Uuid::from_u128(7),
        revision: 0,
        metadata: StatementMetadata {
            display_name: "fixture".into(),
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
    }
}

pub fn balanced_chain(n: u32) -> StatementLedger {
    let mut rows = Vec::new();
    let mut balance: i128 = 10_000;
    for i in 0..n {
        let amount = i64::from((i % 17) + 1) * 10;
        let direction = if i % 2 == 0 {
            CashflowDirection::Outflow
        } else {
            CashflowDirection::Inflow
        };
        let delta = money(amount).signed_delta(direction);
        balance += delta;
        rows.push(row(i, amount, direction, Some(balance), "shop"));
    }
    ledger_with(rows, Some(10_000), Some(balance), true)
}
