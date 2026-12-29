use std::collections::{BTreeMap, BTreeSet};

use bill_domain::{
    CashflowDirection, ClusterId, CurrencyCode, DuplicateFlag, DuplicateResolution, StatementId,
    StatementLedger, TransactionId,
};

use crate::error::PlaybookError;
use crate::integer::{checked_mul, integer_mad, integer_median};
use crate::merchant::{merchant_key, merchant_tokens, text_has_refund_keyword, tokens_intersect};
use crate::snapshot::{
    collect_rows, currencies_in_scope, date_gap_days, selected_ledgers, SnapshotRow,
};
use crate::transfer::detect_internal_transfers;
use crate::trust::summarize_trust;
use crate::types::{
    AnalysisScope, AnomalyFinding, AnomalyKind, PendingDuplicateCluster, Playbook3CurrencyResult,
    Playbook3Result, RefundKind, RefundPair, RowRef,
};

/// Playbook 3: MAD outliers, pending suspected duplicates, 30-day refunds, transfer audit.
pub fn run_playbook3(
    ledgers: &[&StatementLedger],
    scope: &AnalysisScope,
) -> Result<Playbook3Result, PlaybookError> {
    let selected = selected_ledgers(ledgers, scope);
    let trust = summarize_trust(&selected);
    let rows = collect_rows(ledgers, scope);
    let transfers = detect_internal_transfers(ledgers, scope);
    let mut results = BTreeMap::new();
    for currency in currencies_in_scope(ledgers, scope) {
        let currency_rows: Vec<_> = rows
            .iter()
            .copied()
            .filter(|item| item.row.amount.currency == currency)
            .collect();
        results.insert(
            currency,
            Playbook3CurrencyResult {
                anomalies: detect_anomalies(&currency_rows, currency)?,
                pending_suspected_duplicates: pending_duplicates(&currency_rows),
                refund_pairs: pair_refunds_for_currency(&currency_rows, currency)?,
                transfer_candidates: transfers
                    .iter()
                    .filter(|pair| pair.amount.currency == currency)
                    .cloned()
                    .collect(),
                excluded_rows: currency_rows
                    .iter()
                    .filter(|item| !item.row.is_active())
                    .map(SnapshotRow::row_ref)
                    .collect(),
            },
        );
    }
    Ok(Playbook3Result {
        trust,
        results_by_currency: results,
    })
}

pub fn pair_refunds_for_currency(
    rows: &[SnapshotRow<'_>],
    currency: CurrencyCode,
) -> Result<Vec<RefundPair>, PlaybookError> {
    let mut outflows: Vec<SnapshotRow<'_>> = rows
        .iter()
        .copied()
        .filter(|item| {
            item.row.is_active()
                && item.row.amount.currency == currency
                && item.row.direction == CashflowDirection::Outflow
        })
        .collect();
    let mut inflows: Vec<SnapshotRow<'_>> = rows
        .iter()
        .copied()
        .filter(|item| {
            item.row.is_active()
                && item.row.amount.currency == currency
                && item.row.direction == CashflowDirection::Inflow
        })
        .collect();
    outflows.sort_by(|left, right| {
        left.row
            .booking_date
            .cmp(&right.row.booking_date)
            .then(left.row.id.cmp(&right.row.id))
    });
    inflows.sort_by(|left, right| {
        left.row
            .booking_date
            .cmp(&right.row.booking_date)
            .then(left.row.id.cmp(&right.row.id))
    });

    let mut used_in: BTreeSet<(StatementId, TransactionId)> = BTreeSet::new();
    let mut pairs = Vec::new();
    for outflow in &outflows {
        let mut best: Option<(i32, SnapshotRow<'_>)> = None;
        for inflow in &inflows {
            if used_in.contains(&(inflow.ledger.id, inflow.row.id)) {
                continue;
            }
            if inflow.row.booking_date < outflow.row.booking_date {
                continue;
            }
            let gap = date_gap_days(&outflow.row.booking_date, &inflow.row.booking_date);
            if gap > 30 {
                continue;
            }
            if inflow.row.amount.amount_minor > outflow.row.amount.amount_minor {
                continue;
            }
            if !refund_merchants_match(outflow.row, inflow.row) {
                continue;
            }
            match best {
                Some((best_gap, best_row))
                    if gap > best_gap || (gap == best_gap && inflow.row.id >= best_row.row.id) => {}
                _ => best = Some((gap, *inflow)),
            }
        }
        if let Some((gap, inflow)) = best {
            used_in.insert((inflow.ledger.id, inflow.row.id));
            let kind = if inflow.row.amount.amount_minor == outflow.row.amount.amount_minor {
                RefundKind::FullRefund
            } else {
                RefundKind::PartialRefund
            };
            pairs.push(RefundPair {
                outflow: outflow.row_ref(),
                inflow: inflow.row_ref(),
                outflow_amount: outflow.row.amount,
                inflow_amount: inflow.row.amount,
                kind,
                date_gap_days: u8::try_from(gap).unwrap_or(30),
            });
        }
    }
    Ok(pairs)
}

fn refund_merchants_match(
    outflow: &bill_domain::TransactionRow,
    inflow: &bill_domain::TransactionRow,
) -> bool {
    let out_key = merchant_key(outflow);
    let in_key = merchant_key(inflow);
    if !out_key.is_empty() && out_key == in_key {
        return true;
    }
    (text_has_refund_keyword(outflow) || text_has_refund_keyword(inflow))
        && tokens_intersect(&merchant_tokens(outflow), &merchant_tokens(inflow))
}

fn detect_anomalies(
    rows: &[SnapshotRow<'_>],
    currency: CurrencyCode,
) -> Result<Vec<AnomalyFinding>, PlaybookError> {
    let outflows: Vec<SnapshotRow<'_>> = rows
        .iter()
        .copied()
        .filter(|item| {
            item.row.is_active()
                && item.row.amount.currency == currency
                && item.row.direction == CashflowDirection::Outflow
        })
        .collect();
    if outflows.is_empty() {
        return Ok(Vec::new());
    }

    let global_amounts: Vec<i128> = outflows
        .iter()
        .map(|item| i128::from(item.row.amount.amount_minor))
        .collect();
    let mut by_category: BTreeMap<String, Vec<SnapshotRow<'_>>> = BTreeMap::new();
    for item in &outflows {
        let category = if item.row.category.primary.trim().is_empty() {
            "uncategorized".to_string()
        } else {
            item.row.category.primary.clone()
        };
        by_category.entry(category).or_default().push(*item);
    }

    let mut findings = Vec::new();
    for item in &outflows {
        let category = if item.row.category.primary.trim().is_empty() {
            "uncategorized".to_string()
        } else {
            item.row.category.primary.clone()
        };
        let sample = by_category
            .get(&category)
            .filter(|group| group.len() >= 5)
            .map(|group| {
                group
                    .iter()
                    .map(|row| i128::from(row.row.amount.amount_minor))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_else(|| global_amounts.clone());
        let Some(median) = integer_median(&sample) else {
            continue;
        };
        let mad = integer_mad(&sample, median)?;
        let amount = i128::from(item.row.amount.amount_minor);
        if amount <= median {
            continue;
        }
        let delta = amount
            .checked_sub(median)
            .ok_or(PlaybookError::IntegerOverflow)?;
        let left = checked_mul(delta, 100)?;
        let mad_term = checked_mul(mad, 350)?;
        let median_term = checked_mul(median, 200)?;
        let threshold = mad_term.max(median_term);
        if left >= threshold {
            findings.push(AnomalyFinding {
                row: item.row_ref(),
                kind: AnomalyKind::LargeOutlier,
                amount: item.row.amount,
                category,
                median_minor: median.to_string(),
                mad_minor: mad.to_string(),
            });
        }
    }
    findings.sort_by(|left, right| {
        left.row
            .statement_id
            .cmp(&right.row.statement_id)
            .then(left.row.transaction_id.cmp(&right.row.transaction_id))
    });
    Ok(findings)
}

fn pending_duplicates(rows: &[SnapshotRow<'_>]) -> Vec<PendingDuplicateCluster> {
    let mut clusters: BTreeMap<(StatementId, ClusterId), Vec<RowRef>> = BTreeMap::new();
    for item in rows {
        if let DuplicateFlag::SuspectedDuplicate {
            cluster_id,
            resolution: DuplicateResolution::Pending,
        } = item.row.duplicate_flag
        {
            clusters
                .entry((item.ledger.id, cluster_id))
                .or_default()
                .push(item.row_ref());
        }
    }
    let mut out = Vec::new();
    for ((statement_id, cluster_id), mut row_ids) in clusters {
        row_ids.sort_by_key(|left| left.transaction_id);
        out.push(PendingDuplicateCluster {
            cluster_id,
            statement_id,
            row_ids,
        });
    }
    out
}
