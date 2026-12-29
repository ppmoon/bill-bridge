use bill_domain::{
    empty_report, evaluate_reconciliation, AnchorSource, BalanceAnchors, CashflowDirection,
    CategoryTag, CurrencyCode, DocumentId, DuplicateFlag, LocalDate, MoneyMinor, MoneyTotal,
    RowAuditStatus, RowOrigin, SourceAnchor, StatementLedger, StatementMetadata, TransactionRow,
    VerificationStatus,
};
use uuid::Uuid;

pub fn date(iso: &str) -> LocalDate {
    LocalDate::parse(iso).expect("valid fixture date")
}

pub fn money(amount: i64, currency: CurrencyCode) -> MoneyMinor {
    MoneyMinor::new(amount, currency).expect("non-negative")
}

#[allow(clippy::too_many_arguments)]
pub fn row(
    statement: u128,
    id: u128,
    seq: u32,
    iso_date: &str,
    amount: i64,
    currency: CurrencyCode,
    direction: CashflowDirection,
    merchant: &str,
) -> TransactionRow {
    TransactionRow {
        id: Uuid::from_u128(id),
        statement_id: Uuid::from_u128(statement),
        sequence_no: seq,
        booking_date: date(iso_date),
        value_date: None,
        counterparty: merchant.into(),
        description: merchant.into(),
        amount: money(amount, currency),
        direction,
        printed_balance: None,
        external_ref_id: None,
        category: CategoryTag::uncategorized(),
        notes: String::new(),
        origin: RowOrigin::Extracted,
        audit_status: RowAuditStatus::Active,
        duplicate_flag: DuplicateFlag::None,
        source_anchor: SourceAnchor::ManualEntry,
    }
}

pub fn ledger(
    statement: u128,
    currency: CurrencyCode,
    account: &str,
    rows: Vec<TransactionRow>,
    status: VerificationStatus,
) -> StatementLedger {
    let id = Uuid::from_u128(statement);
    let mut report = empty_report(id, currency);
    report.status = status;
    let mut ledger = StatementLedger {
        id,
        session_id: Uuid::from_u128(7),
        revision: 1,
        metadata: StatementMetadata {
            display_name: format!("stmt-{statement}"),
            account_label: account.into(),
            currency,
            period: None,
            has_printed_balance_column: status != VerificationStatus::Unverifiable,
            source_document_id: DocumentId::from_u128(9),
        },
        balance_anchors: BalanceAnchors {
            opening_balance: if status == VerificationStatus::Unverifiable {
                None
            } else {
                Some(MoneyTotal::new(0, currency))
            },
            closing_balance: if status == VerificationStatus::Unverifiable {
                None
            } else {
                Some(MoneyTotal::new(0, currency))
            },
            anchor_source: if status == VerificationStatus::Unverifiable {
                AnchorSource::None
            } else {
                AnchorSource::Printed
            },
        },
        rows,
        report,
    };
    if status != VerificationStatus::Unverifiable {
        ledger.report = evaluate_reconciliation(&ledger).expect("reconcile fixture");
        // Keep the caller-requested lamp when the synthetic balances cannot verify.
        if status == VerificationStatus::Mismatch {
            ledger.report.status = VerificationStatus::Mismatch;
        }
    }
    ledger
}
