use std::collections::{BTreeMap, BTreeSet};

use bill_domain::{
    BasisPoints, CashflowDirection, CurrencyCode, MoneyTotal, StatementId, StatementLedger,
    TransactionId,
};

use crate::error::PlaybookError;
use crate::integer::{checked_add, checked_sub, div_round_half_away_bps};
use crate::playbook1::run_playbook1;
use crate::playbook3::pair_refunds_for_currency;
use crate::snapshot::{
    collect_rows, confirmed_transfer_row_ids, currencies_in_scope, selected_ledgers, SnapshotRow,
};
use crate::trust::summarize_trust;
use crate::types::{
    AnalysisScope, CategoryMetric, InternalTransferPair, Playbook2CurrencyResult, Playbook2Result,
};

/// Playbook 2: cashflow structure, fixed vs discretionary, integer savings rate.
pub fn run_playbook2(
    ledgers: &[&StatementLedger],
    scope: &AnalysisScope,
    confirmed_transfers: &[InternalTransferPair],
) -> Result<Playbook2Result, PlaybookError> {
    let selected = selected_ledgers(ledgers, scope);
    let trust = summarize_trust(&selected);
    let rows = collect_rows(ledgers, scope);
    let subscriptions = run_playbook1(ledgers, scope)?;
    let mut subscription_rows: BTreeSet<(StatementId, TransactionId)> = BTreeSet::new();
    for result in subscriptions.results_by_currency.values() {
        for item in &result.subscriptions {
            for row in &item.occurrence_row_ids {
                subscription_rows.insert((row.statement_id, row.transaction_id));
            }
        }
    }
    let excluded_transfers = if scope.exclude_confirmed_internal_transfers {
        confirmed_transfer_row_ids(confirmed_transfers)
    } else {
        BTreeSet::new()
    };

    let mut results = BTreeMap::new();
    for currency in currencies_in_scope(ledgers, scope) {
        results.insert(
            currency,
            analyze_currency(&rows, currency, &excluded_transfers, &subscription_rows)?,
        );
    }
    Ok(Playbook2Result {
        trust,
        results_by_currency: results,
    })
}

fn analyze_currency(
    rows: &[SnapshotRow<'_>],
    currency: CurrencyCode,
    excluded_transfers: &BTreeSet<(StatementId, TransactionId)>,
    subscription_rows: &BTreeSet<(StatementId, TransactionId)>,
) -> Result<Playbook2CurrencyResult, PlaybookError> {
    let scoped: Vec<SnapshotRow<'_>> = rows
        .iter()
        .copied()
        .filter(|item| item.row.is_active() && item.row.amount.currency == currency)
        .filter(|item| !excluded_transfers.contains(&(item.ledger.id, item.row.id)))
        .collect();

    let refunds = pair_refunds_for_currency(&scoped, currency)?;
    let mut refund_by_outflow: BTreeMap<(StatementId, TransactionId), i128> = BTreeMap::new();
    let mut refund_inflows: BTreeSet<(StatementId, TransactionId)> = BTreeSet::new();
    for pair in &refunds {
        refund_by_outflow.insert(
            (pair.outflow.statement_id, pair.outflow.transaction_id),
            i128::from(pair.inflow_amount.amount_minor),
        );
        refund_inflows.insert((pair.inflow.statement_id, pair.inflow.transaction_id));
    }

    let mut total_inflow = 0_i128;
    let mut total_outflow = 0_i128;
    let mut fixed_outflow = 0_i128;
    let mut discretionary_outflow = 0_i128;
    let mut categories: BTreeMap<String, (i128, u32)> = BTreeMap::new();

    for item in &scoped {
        let key = (item.ledger.id, item.row.id);
        let amount = i128::from(item.row.amount.amount_minor);
        match item.row.direction {
            CashflowDirection::Inflow => {
                if refund_inflows.contains(&key) {
                    continue;
                }
                total_inflow = checked_add(total_inflow, amount)?;
            }
            CashflowDirection::Outflow => {
                let refunded = refund_by_outflow.get(&key).copied().unwrap_or(0);
                let net = checked_sub(amount, refunded)?;
                if net <= 0 {
                    continue;
                }
                total_outflow = checked_add(total_outflow, net)?;
                let category = category_name(item);
                let entry = categories.entry(category).or_insert((0, 0));
                entry.0 = checked_add(entry.0, net)?;
                entry.1 = entry
                    .1
                    .checked_add(1)
                    .ok_or(PlaybookError::IntegerOverflow)?;
                if is_fixed(item, subscription_rows) {
                    fixed_outflow = checked_add(fixed_outflow, net)?;
                } else {
                    discretionary_outflow = checked_add(discretionary_outflow, net)?;
                }
            }
        }
    }

    let net_savings = checked_sub(total_inflow, total_outflow)?;
    let savings_rate_bps = if total_inflow > 0 {
        div_round_half_away_bps(net_savings, total_inflow)?
    } else {
        None
    };

    let mut category_breakdown = Vec::new();
    for (category, (amount, row_count)) in categories {
        let share = if total_outflow == 0 {
            BasisPoints { bps: 0 }
        } else {
            div_round_half_away_bps(amount, total_outflow)?.unwrap_or(BasisPoints { bps: 0 })
        };
        category_breakdown.push(CategoryMetric {
            category,
            total_outflow: MoneyTotal::new(amount, currency),
            share_bps: share,
            row_count,
        });
    }
    category_breakdown.sort_by(|left, right| {
        right
            .total_outflow
            .amount_minor
            .cmp(&left.total_outflow.amount_minor)
            .then(left.category.cmp(&right.category))
    });

    let (fixed_share_bps, discretionary_share_bps) = if total_outflow == 0 {
        (BasisPoints { bps: 0 }, BasisPoints { bps: 0 })
    } else {
        (
            div_round_half_away_bps(fixed_outflow, total_outflow)?
                .unwrap_or(BasisPoints { bps: 0 }),
            div_round_half_away_bps(discretionary_outflow, total_outflow)?
                .unwrap_or(BasisPoints { bps: 0 }),
        )
    };

    Ok(Playbook2CurrencyResult {
        total_inflow: MoneyTotal::new(total_inflow, currency),
        total_outflow: MoneyTotal::new(total_outflow, currency),
        net_savings: MoneyTotal::new(net_savings, currency),
        savings_rate_bps,
        fixed_outflow: MoneyTotal::new(fixed_outflow, currency),
        discretionary_outflow: MoneyTotal::new(discretionary_outflow, currency),
        fixed_share_bps,
        discretionary_share_bps,
        category_breakdown,
    })
}

fn category_name(item: &SnapshotRow<'_>) -> String {
    if item.row.category.primary.trim().is_empty() {
        "uncategorized".to_string()
    } else {
        item.row.category.primary.clone()
    }
}

fn is_fixed(
    item: &SnapshotRow<'_>,
    subscription_rows: &BTreeSet<(StatementId, TransactionId)>,
) -> bool {
    item.row.category.is_fixed_expense == Some(true)
        || subscription_rows.contains(&(item.ledger.id, item.row.id))
}
