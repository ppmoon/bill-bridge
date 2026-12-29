use std::collections::BTreeMap;

use bill_domain::{CashflowDirection, CurrencyCode, MoneyMinor, MoneyTotal, StatementLedger};

use crate::error::PlaybookError;
use crate::integer::{abs_diff, checked_mul, integer_median};
use crate::merchant::merchant_key;
use crate::snapshot::{collect_rows, currencies_in_scope, date_gap_days, SnapshotRow};
use crate::trust::summarize_trust;
use crate::types::{
    AnalysisScope, Playbook1CurrencyResult, Playbook1Result, RecurringCadence,
    RecurringSubscriptionItem,
};

const STABILITY_BPS: i128 = 500;
const HIT_RATE_BPS: i128 = 7_500;

/// Playbook 1: hidden subscriptions and recurring charges, isolated by currency.
pub fn run_playbook1(
    ledgers: &[&StatementLedger],
    scope: &AnalysisScope,
) -> Result<Playbook1Result, PlaybookError> {
    let selected = crate::snapshot::selected_ledgers(ledgers, scope);
    let trust = summarize_trust(&selected);
    let rows = collect_rows(ledgers, scope);
    let mut results = BTreeMap::new();
    for currency in currencies_in_scope(ledgers, scope) {
        results.insert(currency, detect_subscriptions(&rows, currency)?);
    }
    Ok(Playbook1Result {
        trust,
        results_by_currency: results,
    })
}

fn detect_subscriptions(
    rows: &[SnapshotRow<'_>],
    currency: CurrencyCode,
) -> Result<Playbook1CurrencyResult, PlaybookError> {
    let mut groups: BTreeMap<String, Vec<SnapshotRow<'_>>> = BTreeMap::new();
    for item in rows {
        if !item.row.is_active() || item.row.direction != CashflowDirection::Outflow {
            continue;
        }
        if item.row.amount.currency != currency {
            continue;
        }
        groups
            .entry(merchant_key(item.row))
            .or_default()
            .push(*item);
    }

    let mut subscriptions = Vec::new();
    for (merchant, mut group) in groups {
        if merchant.is_empty() || group.len() < 2 {
            continue;
        }
        let amounts: Vec<i128> = group
            .iter()
            .map(|item| i128::from(item.row.amount.amount_minor))
            .collect();
        let Some(median) = integer_median(&amounts) else {
            continue;
        };
        if median <= 0 {
            continue;
        }
        group.retain(|item| amount_within_tolerance(item.row.amount.amount_minor, median));
        if group.len() < 2 {
            continue;
        }
        group.sort_by(|left, right| {
            left.row
                .booking_date
                .cmp(&right.row.booking_date)
                .then(left.row.id.cmp(&right.row.id))
        });
        let Some(cadence) = infer_cadence(&group) else {
            continue;
        };
        let typical = MoneyMinor::new(
            i64::try_from(median).map_err(|_| PlaybookError::IntegerOverflow)?,
            currency,
        )
        .map_err(|_| PlaybookError::IntegerOverflow)?;
        let annualized = checked_mul(median, cadence.multiplier())?;
        subscriptions.push(RecurringSubscriptionItem {
            normalized_merchant: merchant,
            inferred_cadence: cadence,
            typical_amount: typical,
            annualized_cost: MoneyTotal::new(annualized, currency),
            occurrence_row_ids: group.iter().map(SnapshotRow::row_ref).collect(),
        });
    }
    subscriptions.sort_by(|left, right| {
        left.normalized_merchant
            .cmp(&right.normalized_merchant)
            .then(left.inferred_cadence.cmp(&right.inferred_cadence))
    });
    Ok(Playbook1CurrencyResult { subscriptions })
}

fn amount_within_tolerance(amount_minor: i64, median: i128) -> bool {
    let amount = i128::from(amount_minor);
    let Ok(delta) = abs_diff(amount, median) else {
        return false;
    };
    let Some(left) = delta.checked_mul(10_000) else {
        return false;
    };
    let Some(right) = median.checked_mul(STABILITY_BPS) else {
        return false;
    };
    left <= right
}

fn infer_cadence(rows: &[SnapshotRow<'_>]) -> Option<RecurringCadence> {
    if rows.len() < 2 {
        return None;
    }
    let mut intervals = Vec::new();
    for window in rows.windows(2) {
        intervals.push(date_gap_days(
            &window[0].row.booking_date,
            &window[1].row.booking_date,
        ));
    }
    if intervals.is_empty() {
        return None;
    }
    let span = date_gap_days(
        &rows[0].row.booking_date,
        &rows[rows.len() - 1].row.booking_date,
    );
    let total = i128::try_from(intervals.len()).ok()?;
    let mut best: Option<(RecurringCadence, i128)> = None;
    for cadence in [
        RecurringCadence::Weekly,
        RecurringCadence::Biweekly,
        RecurringCadence::Monthly,
        RecurringCadence::Quarterly,
        RecurringCadence::Yearly,
    ] {
        let hits = intervals
            .iter()
            .filter(|gap| cadence_contains(cadence, **gap))
            .count();
        let hits_i = i128::try_from(hits).ok()?;
        if hits_i.checked_mul(10_000)? < total.checked_mul(HIT_RATE_BPS)? {
            continue;
        }
        if span < cadence.min_span_days() {
            continue;
        }
        match best {
            Some((_, best_hits)) if hits_i < best_hits => {}
            Some((best_cadence, best_hits)) if hits_i == best_hits => {
                if cadence.min_span_days() < best_cadence.min_span_days() {
                    best = Some((cadence, hits_i));
                }
            }
            _ => best = Some((cadence, hits_i)),
        }
    }
    best.map(|(cadence, _)| cadence)
}

fn cadence_contains(cadence: RecurringCadence, gap: i32) -> bool {
    match cadence {
        RecurringCadence::Weekly => (6..=8).contains(&gap),
        RecurringCadence::Biweekly => (13..=15).contains(&gap),
        RecurringCadence::Monthly => (27..=33).contains(&gap),
        RecurringCadence::Quarterly => (85..=96).contains(&gap),
        RecurringCadence::Yearly => (355..=375).contains(&gap),
    }
}
