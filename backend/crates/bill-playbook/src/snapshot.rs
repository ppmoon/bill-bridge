use std::collections::{BTreeMap, BTreeSet};

use bill_domain::{
    CashflowDirection, CurrencyCode, DateRange, MoneyTotal, StatementLedger, TransactionRow,
};

use crate::error::PlaybookError;
use crate::integer::checked_add;
use crate::types::{
    AnalysisScope, CurrencyRollup, InternalTransferPair, MergedLedgerView, MergedViewRow, RowRef,
    TransferPairStatus,
};

/// Read-only merged row borrowed from a ledger snapshot.
#[derive(Debug, Clone, Copy)]
pub struct SnapshotRow<'a> {
    pub ledger: &'a StatementLedger,
    pub row: &'a TransactionRow,
}

impl SnapshotRow<'_> {
    pub fn row_ref(&self) -> RowRef {
        RowRef {
            statement_id: self.ledger.id,
            transaction_id: self.row.id,
        }
    }
}

pub fn date_gap_days(left: &bill_domain::LocalDate, right: &bill_domain::LocalDate) -> i32 {
    (left.epoch_days() - right.epoch_days()).abs()
}

pub fn in_scope(row: &TransactionRow, scope: &AnalysisScope) -> bool {
    if let Some(range) = scope.date_range.as_ref() {
        date_in_range(&row.booking_date, range)
    } else {
        true
    }
}

fn date_in_range(date: &bill_domain::LocalDate, range: &DateRange) -> bool {
    date >= &range.start && date <= &range.end
}

pub fn selected_ledgers<'a>(
    ledgers: &'a [&'a StatementLedger],
    scope: &AnalysisScope,
) -> Vec<&'a StatementLedger> {
    if scope.statement_ids.is_empty() {
        ledgers.to_vec()
    } else {
        let wanted: BTreeSet<_> = scope.statement_ids.iter().copied().collect();
        ledgers
            .iter()
            .copied()
            .filter(|ledger| wanted.contains(&ledger.id))
            .collect()
    }
}

pub fn collect_rows<'a>(
    ledgers: &'a [&'a StatementLedger],
    scope: &AnalysisScope,
) -> Vec<SnapshotRow<'a>> {
    let mut rows = Vec::new();
    for ledger in selected_ledgers(ledgers, scope) {
        for row in &ledger.rows {
            if in_scope(row, scope) {
                rows.push(SnapshotRow { ledger, row });
            }
        }
    }
    rows.sort_by(|left, right| {
        left.row
            .booking_date
            .cmp(&right.row.booking_date)
            .then(left.ledger.id.cmp(&right.ledger.id))
            .then(left.row.sequence_no.cmp(&right.row.sequence_no))
            .then(left.row.id.cmp(&right.row.id))
    });
    rows
}

pub fn confirmed_transfer_row_ids(
    pairs: &[InternalTransferPair],
) -> BTreeSet<(bill_domain::StatementId, bill_domain::TransactionId)> {
    let mut ids = BTreeSet::new();
    for pair in pairs {
        if pair.status == TransferPairStatus::Confirmed {
            ids.insert((pair.outflow_statement_id, pair.outflow_row_id));
            ids.insert((pair.inflow_statement_id, pair.inflow_row_id));
        }
    }
    ids
}

/// Logical merge view. Totals stay isolated in `BTreeMap<CurrencyCode, _>`.
pub fn merge_statements(
    ledgers: &[&StatementLedger],
    scope: &AnalysisScope,
) -> Result<MergedLedgerView, PlaybookError> {
    let snapshot_rows = collect_rows(ledgers, scope);
    let mut rows = Vec::new();
    let mut rollups: BTreeMap<CurrencyCode, CurrencyRollup> = BTreeMap::new();

    for item in snapshot_rows {
        let currency = item.row.amount.currency;
        rows.push(MergedViewRow {
            row: item.row_ref(),
            booking_date: item.row.booking_date.clone(),
            currency,
            amount: item.row.amount,
        });
        if !item.row.is_active() {
            continue;
        }
        let entry = rollups.entry(currency).or_insert_with(|| CurrencyRollup {
            inflow_total: MoneyTotal::new(0, currency),
            outflow_total: MoneyTotal::new(0, currency),
            active_row_count: 0,
        });
        if entry.inflow_total.currency != currency || entry.outflow_total.currency != currency {
            return Err(PlaybookError::CurrencyMismatch);
        }
        let amount = i128::from(item.row.amount.amount_minor);
        match item.row.direction {
            CashflowDirection::Inflow => {
                entry.inflow_total.amount_minor =
                    checked_add(entry.inflow_total.amount_minor, amount)?;
            }
            CashflowDirection::Outflow => {
                entry.outflow_total.amount_minor =
                    checked_add(entry.outflow_total.amount_minor, amount)?;
            }
        }
        entry.active_row_count = entry
            .active_row_count
            .checked_add(1)
            .ok_or(PlaybookError::IntegerOverflow)?;
    }

    Ok(MergedLedgerView {
        rows,
        rollups_by_currency: rollups,
    })
}

pub fn currencies_in_scope(
    ledgers: &[&StatementLedger],
    scope: &AnalysisScope,
) -> BTreeSet<CurrencyCode> {
    let mut currencies = BTreeSet::new();
    for ledger in selected_ledgers(ledgers, scope) {
        currencies.insert(ledger.metadata.currency);
        for row in &ledger.rows {
            if in_scope(row, scope) {
                currencies.insert(row.amount.currency);
            }
        }
    }
    currencies
}
