use bill_domain::{
    detect_duplicates, empty_report, evaluate_reconciliation, AnchorSource, BalanceAnchors,
    CashflowDirection, CategoryTag, CurrencyCode, DocumentId, DuplicateFlag, MoneyTotal,
    RowAuditStatus, RowOrigin, SessionId, StatementId, StatementLedger, StatementMetadata,
    TransactionRow,
};

use crate::csv::direction_from_hint;
use crate::dates::parse_statement_date;
use crate::draft::ExtractedStatementDraft;
use crate::error::ParseError;
use crate::money::{parse_money_minor, parse_money_total};

/// Convert a parser draft into a reconciled [`StatementLedger`].
pub fn materialize_ledger(
    draft: &ExtractedStatementDraft,
    session_id: SessionId,
    statement_id: StatementId,
    document_id: DocumentId,
) -> Result<StatementLedger, ParseError> {
    let currency = draft.detected_currency;
    let mut rows = Vec::new();
    for raw in &draft.rows {
        if let Ok(row) = materialize_row(raw, statement_id, currency, rows.len()) {
            rows.push(row);
        }
    }
    if rows.is_empty() {
        return Err(ParseError::NoTransactionRows);
    }

    detect_duplicates(&mut rows);

    let mut opening = parse_optional_total(draft.opening_balance_raw.as_deref(), currency)?;
    let mut closing = parse_optional_total(draft.closing_balance_raw.as_deref(), currency)?;
    if closing.is_none() {
        closing = rows.iter().rev().find_map(|r| r.printed_balance);
    }
    if opening.is_none() {
        opening = infer_opening(&rows, currency);
    }

    let mut ledger = StatementLedger {
        id: statement_id,
        session_id,
        revision: 0,
        metadata: StatementMetadata {
            display_name: draft
                .detected_institution
                .clone()
                .unwrap_or_else(|| "statement".into()),
            account_label: draft
                .detected_institution
                .clone()
                .unwrap_or_else(|| "account".into()),
            currency,
            period: None,
            has_printed_balance_column: draft.has_printed_balance_column,
            source_document_id: document_id,
        },
        balance_anchors: BalanceAnchors {
            opening_balance: opening,
            closing_balance: closing,
            anchor_source: if opening.is_some() || closing.is_some() {
                AnchorSource::Printed
            } else {
                AnchorSource::None
            },
        },
        rows,
        report: empty_report(statement_id, currency),
    };
    ledger.resequence();
    ledger.report = evaluate_reconciliation(&ledger).map_err(|_| ParseError::IntegerOverflow)?;
    Ok(ledger)
}

fn materialize_row(
    raw: &crate::draft::ExtractedRawRow,
    statement_id: StatementId,
    currency: CurrencyCode,
    index: usize,
) -> Result<TransactionRow, ParseError> {
    raw.source_anchor
        .validate()
        .map_err(|_| ParseError::InvalidSourceAnchor)?;
    let booking_date = parse_statement_date(&raw.raw_date)?;
    let (amount, money_hint) = parse_money_minor(&raw.raw_amount, currency)?;
    let direction = direction_from_hint(raw.raw_direction_hint.as_deref())
        .or(money_hint)
        .unwrap_or(CashflowDirection::Outflow);
    let printed_balance = match raw.raw_printed_balance.as_deref() {
        Some(text) if !text.trim().is_empty() => Some(parse_money_total(text, currency)?),
        _ => None,
    };
    let id = bill_domain::deterministic_uuid(
        "bill-parser-row",
        &[statement_id.as_bytes(), &(index as u64).to_le_bytes()],
    );
    Ok(TransactionRow {
        id,
        statement_id,
        sequence_no: u32::try_from(index).unwrap_or(u32::MAX),
        booking_date,
        value_date: None,
        counterparty: raw.raw_counterparty.clone(),
        description: raw.raw_description.clone(),
        amount,
        direction,
        printed_balance,
        external_ref_id: raw.raw_external_ref_id.clone(),
        category: CategoryTag::uncategorized(),
        notes: raw.notes.clone(),
        origin: RowOrigin::Extracted,
        audit_status: if raw.exclude_from_totals {
            RowAuditStatus::Excluded
        } else {
            RowAuditStatus::Active
        },
        duplicate_flag: DuplicateFlag::None,
        source_anchor: raw.source_anchor.clone(),
    })
}

fn parse_optional_total(
    raw: Option<&str>,
    currency: CurrencyCode,
) -> Result<Option<MoneyTotal>, ParseError> {
    match raw {
        Some(text) if !text.trim().is_empty() => Ok(Some(parse_money_total(text, currency)?)),
        _ => Ok(None),
    }
}

fn infer_opening(rows: &[TransactionRow], currency: CurrencyCode) -> Option<MoneyTotal> {
    let first = rows.iter().find(|r| r.printed_balance.is_some())?;
    let printed = first.printed_balance?;
    let opening = printed
        .amount_minor
        .checked_sub(first.amount.signed_delta(first.direction))?;
    Some(MoneyTotal::new(opening, currency))
}
