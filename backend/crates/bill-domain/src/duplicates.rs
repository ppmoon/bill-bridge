use std::collections::{BTreeMap, BTreeSet};

use crate::ids::{deterministic_uuid, ClusterId};
use crate::ledger::{DuplicateFlag, RowAuditStatus, StatementLedger, TransactionRow};
use crate::state::DuplicateResolution;

const JACCARD_THRESHOLD_BPS: i32 = 5_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateCluster {
    pub cluster_id: ClusterId,
    pub row_ids: Vec<crate::ids::TransactionId>,
    pub tier: DuplicateTier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuplicateTier {
    ExactRef,
    Suspected,
}

/// Mark suspected / exact-ref duplicates. Never deletes rows or changes `audit_status`.
pub fn detect_duplicates(rows: &mut [TransactionRow]) -> Vec<DuplicateCluster> {
    let preserved: Vec<(crate::ids::TransactionId, DuplicateFlag, RowAuditStatus)> = rows
        .iter()
        .map(|row| (row.id, row.duplicate_flag.clone(), row.audit_status))
        .collect();

    for row in rows.iter_mut() {
        if !matches!(
            row.duplicate_flag.resolution(),
            Some(DuplicateResolution::ConfirmedDuplicate | DuplicateResolution::MarkedDistinct)
        ) {
            row.duplicate_flag = DuplicateFlag::None;
        }
    }

    let mut clusters = Vec::new();
    clusters.extend(detect_exact_ref(rows));
    clusters.extend(detect_suspected(rows));

    // Restore user resolutions and original audit status (INV-07).
    for row in rows.iter_mut() {
        if let Some((_, flag, audit)) = preserved.iter().find(|(id, _, _)| *id == row.id) {
            row.audit_status = *audit;
            if matches!(
                flag.resolution(),
                Some(DuplicateResolution::ConfirmedDuplicate | DuplicateResolution::MarkedDistinct)
            ) {
                row.duplicate_flag = flag.clone();
            }
        }
    }
    clusters
}

pub fn detect_duplicates_on_ledger(ledger: &mut StatementLedger) -> Vec<DuplicateCluster> {
    detect_duplicates(&mut ledger.rows)
}

fn detect_exact_ref(rows: &mut [TransactionRow]) -> Vec<DuplicateCluster> {
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, row) in rows.iter().enumerate() {
        if let Some(ref_id) = row.external_ref_id.as_ref() {
            if !ref_id.is_empty() {
                groups.entry(ref_id.clone()).or_default().push(idx);
            }
        }
    }
    let mut clusters = Vec::new();
    for (ref_id, indices) in groups {
        if indices.len() < 2 {
            continue;
        }
        let mut ids: Vec<_> = indices.iter().map(|i| rows[*i].id).collect();
        ids.sort();
        let cluster_id = cluster_uuid("exact", &ids);
        for idx in &indices {
            if rows[*idx].duplicate_flag.resolution().is_none()
                || rows[*idx].duplicate_flag.resolution() == Some(DuplicateResolution::Pending)
            {
                rows[*idx].duplicate_flag = DuplicateFlag::ExactRefDuplicate {
                    external_ref_id: ref_id.clone(),
                    cluster_id,
                    resolution: DuplicateResolution::Pending,
                };
            }
        }
        clusters.push(DuplicateCluster {
            cluster_id,
            row_ids: ids,
            tier: DuplicateTier::ExactRef,
        });
    }
    clusters
}

fn detect_suspected(rows: &mut [TransactionRow]) -> Vec<DuplicateCluster> {
    let mut buckets: BTreeMap<
        (
            String,
            crate::currency::CurrencyCode,
            i64,
            crate::money::CashflowDirection,
        ),
        Vec<usize>,
    > = BTreeMap::new();
    for (idx, row) in rows.iter().enumerate() {
        if row.external_ref_id.as_ref().is_some_and(|s| !s.is_empty()) {
            continue;
        }
        if row.duplicate_flag.cluster_id().is_some()
            && matches!(row.duplicate_flag, DuplicateFlag::ExactRefDuplicate { .. })
        {
            continue;
        }
        buckets
            .entry((
                row.booking_date.as_str().to_string(),
                row.amount.currency,
                row.amount.amount_minor,
                row.direction,
            ))
            .or_default()
            .push(idx);
    }

    let mut clusters = Vec::new();
    for ((_date, _ccy, _amt, _dir), indices) in buckets {
        if indices.len() < 2 {
            continue;
        }
        let mut assigned: BTreeSet<usize> = BTreeSet::new();
        for i in 0..indices.len() {
            if assigned.contains(&indices[i]) {
                continue;
            }
            let mut members = vec![indices[i]];
            for j in (i + 1)..indices.len() {
                if assigned.contains(&indices[j]) {
                    continue;
                }
                let sim = jaccard_bps(
                    &merchant_tokens(&rows[indices[i]]),
                    &merchant_tokens(&rows[indices[j]]),
                );
                if sim >= JACCARD_THRESHOLD_BPS {
                    members.push(indices[j]);
                }
            }
            if members.len() < 2 {
                continue;
            }
            let mut ids: Vec<_> = members.iter().map(|idx| rows[*idx].id).collect();
            ids.sort();
            let cluster_id = cluster_uuid("suspect", &ids);
            for idx in &members {
                assigned.insert(*idx);
                if rows[*idx].duplicate_flag.resolution().is_none()
                    || rows[*idx].duplicate_flag.resolution() == Some(DuplicateResolution::Pending)
                {
                    rows[*idx].duplicate_flag = DuplicateFlag::SuspectedDuplicate {
                        cluster_id,
                        resolution: DuplicateResolution::Pending,
                    };
                }
            }
            clusters.push(DuplicateCluster {
                cluster_id,
                row_ids: ids,
                tier: DuplicateTier::Suspected,
            });
        }
    }
    clusters
}

fn merchant_tokens(row: &TransactionRow) -> BTreeSet<String> {
    let mut tokens = BTreeSet::new();
    for raw in [&row.counterparty, &row.description] {
        let mut current = String::new();
        for ch in raw.chars() {
            if ch.is_alphanumeric() {
                current.extend(ch.to_lowercase());
            } else if !current.is_empty() {
                tokens.insert(std::mem::take(&mut current));
            }
        }
        if !current.is_empty() {
            tokens.insert(current);
        }
    }
    tokens
}

fn jaccard_bps(a: &BTreeSet<String>, b: &BTreeSet<String>) -> i32 {
    if a.is_empty() && b.is_empty() {
        return 10_000;
    }
    let intersection = a.intersection(b).count();
    let union = a.union(b).count();
    if union == 0 {
        return 10_000;
    }
    let num = i32::try_from(intersection).unwrap_or(i32::MAX);
    let den = i32::try_from(union).unwrap_or(i32::MAX);
    num.saturating_mul(10_000) / den
}

fn cluster_uuid(kind: &str, ids: &[crate::ids::TransactionId]) -> ClusterId {
    let bytes: Vec<[u8; 16]> = ids.iter().map(|id| *id.as_bytes()).collect();
    let parts: Vec<&[u8]> = bytes.iter().map(|b| b.as_slice()).collect();
    deterministic_uuid(kind, &parts)
}
