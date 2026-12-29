use std::collections::{BTreeMap, BTreeSet};

use bill_domain::{deterministic_uuid, CashflowDirection, StatementLedger, TransactionRow};

use crate::snapshot::{collect_rows, date_gap_days, SnapshotRow};
use crate::types::{AnalysisScope, InternalTransferPair, TransferPairStatus};

const TRANSFER_KEYWORDS: &[&str] = &[
    "转账",
    "提现",
    "充值",
    "零钱",
    "信用卡还款",
    "财付通",
    "支付宝",
    "微信支付",
    "银联入账",
];

#[derive(Debug, Clone)]
struct Candidate {
    score: i32,
    gap: i32,
    outflow: RowKey,
    inflow: RowKey,
    amount: bill_domain::MoneyMinor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct RowKey {
    statement_id: bill_domain::StatementId,
    row_id: bill_domain::TransactionId,
}

/// Deterministic ±2-day 1-to-1 bipartite matching of internal transfers.
/// Opposite direction, exact same `MoneyMinor` and `CurrencyCode`, different statements.
pub fn detect_internal_transfers(
    ledgers: &[&StatementLedger],
    scope: &AnalysisScope,
) -> Vec<InternalTransferPair> {
    let rows = collect_rows(ledgers, scope);
    let mut buckets: BTreeMap<(bill_domain::CurrencyCode, i64), Vec<SnapshotRow<'_>>> =
        BTreeMap::new();
    for item in rows {
        if !item.row.is_active() {
            continue;
        }
        buckets
            .entry((item.row.amount.currency, item.row.amount.amount_minor))
            .or_default()
            .push(item);
    }

    let mut candidates = Vec::new();
    for bucket in buckets.values() {
        let outflows: Vec<_> = bucket
            .iter()
            .copied()
            .filter(|item| item.row.direction == CashflowDirection::Outflow)
            .collect();
        let inflows: Vec<_> = bucket
            .iter()
            .copied()
            .filter(|item| item.row.direction == CashflowDirection::Inflow)
            .collect();
        for outflow in &outflows {
            for inflow in &inflows {
                if outflow.ledger.id == inflow.ledger.id {
                    continue;
                }
                if outflow.row.amount != inflow.row.amount {
                    continue;
                }
                let gap = date_gap_days(&outflow.row.booking_date, &inflow.row.booking_date);
                if gap > 2 {
                    continue;
                }
                candidates.push(Candidate {
                    score: score_candidate(outflow, inflow, gap),
                    gap,
                    outflow: RowKey {
                        statement_id: outflow.ledger.id,
                        row_id: outflow.row.id,
                    },
                    inflow: RowKey {
                        statement_id: inflow.ledger.id,
                        row_id: inflow.row.id,
                    },
                    amount: outflow.row.amount,
                });
            }
        }
    }

    candidates.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then(left.gap.cmp(&right.gap))
            .then(left.outflow.row_id.cmp(&right.outflow.row_id))
            .then(left.inflow.row_id.cmp(&right.inflow.row_id))
            .then(left.outflow.statement_id.cmp(&right.outflow.statement_id))
            .then(left.inflow.statement_id.cmp(&right.inflow.statement_id))
    });

    let mut used_out = BTreeSet::new();
    let mut used_in = BTreeSet::new();
    let mut pairs = Vec::new();
    for candidate in candidates {
        if used_out.contains(&candidate.outflow) || used_in.contains(&candidate.inflow) {
            continue;
        }
        used_out.insert(candidate.outflow);
        used_in.insert(candidate.inflow);
        let gap_u8 = u8::try_from(candidate.gap).unwrap_or(2);
        pairs.push(InternalTransferPair {
            id: pair_id(candidate.outflow.row_id, candidate.inflow.row_id),
            outflow_statement_id: candidate.outflow.statement_id,
            outflow_row_id: candidate.outflow.row_id,
            inflow_statement_id: candidate.inflow.statement_id,
            inflow_row_id: candidate.inflow.row_id,
            amount: candidate.amount,
            date_gap_days: gap_u8,
            status: TransferPairStatus::Suggested,
        });
    }

    pairs.sort_by(|left, right| {
        left.outflow_statement_id
            .cmp(&right.outflow_statement_id)
            .then(left.outflow_row_id.cmp(&right.outflow_row_id))
            .then(left.inflow_statement_id.cmp(&right.inflow_statement_id))
            .then(left.inflow_row_id.cmp(&right.inflow_row_id))
    });
    pairs
}

fn score_candidate(outflow: &SnapshotRow<'_>, inflow: &SnapshotRow<'_>, gap: i32) -> i32 {
    let mut score = match gap {
        0 => 40,
        1 => 25,
        2 => 10,
        _ => 0,
    };
    let out_hit = keyword_hit(outflow.row);
    let in_hit = keyword_hit(inflow.row);
    score += match (out_hit, in_hit) {
        (true, true) => 40,
        (true, false) | (false, true) => 20,
        (false, false) => 0,
    };
    if alias_cross_mention(outflow, inflow) {
        score += 20;
    }
    score
}

fn keyword_hit(row: &TransactionRow) -> bool {
    let blob = format!("{} {}", row.counterparty, row.description);
    TRANSFER_KEYWORDS
        .iter()
        .any(|keyword| blob.contains(keyword))
}

fn alias_cross_mention(outflow: &SnapshotRow<'_>, inflow: &SnapshotRow<'_>) -> bool {
    mentions_account(outflow.row, &inflow.ledger.metadata.account_label)
        || mentions_account(inflow.row, &outflow.ledger.metadata.account_label)
}

fn mentions_account(row: &TransactionRow, account_label: &str) -> bool {
    let label = account_label.trim();
    if label.is_empty() {
        return false;
    }
    let blob = format!("{} {}", row.counterparty, row.description);
    if blob.contains(label) {
        return true;
    }
    let digits: String = label.chars().filter(|ch| ch.is_ascii_digit()).collect();
    digits.len() >= 4 && blob.contains(&digits[digits.len() - 4..])
}

fn pair_id(
    outflow_row_id: bill_domain::TransactionId,
    inflow_row_id: bill_domain::TransactionId,
) -> bill_domain::TransferPairId {
    deterministic_uuid(
        "internal-transfer",
        &[outflow_row_id.as_bytes(), inflow_row_id.as_bytes()],
    )
}
