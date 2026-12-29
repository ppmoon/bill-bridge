mod common;

use bill_domain::{CashflowDirection, CurrencyCode, VerificationStatus};
use bill_playbook::{detect_internal_transfers, merge_statements, AnalysisScope};
use common::{ledger, row};

#[test]
fn merge_never_sums_across_currencies() {
    let cny = ledger(
        1,
        CurrencyCode::CNY,
        "cny-acct",
        vec![row(
            1,
            11,
            0,
            "2026-01-01",
            1000,
            CurrencyCode::CNY,
            CashflowDirection::Outflow,
            "shop",
        )],
        VerificationStatus::Verified,
    );
    let usd = ledger(
        2,
        CurrencyCode::USD,
        "usd-acct",
        vec![row(
            2,
            21,
            0,
            "2026-01-01",
            1000,
            CurrencyCode::USD,
            CashflowDirection::Outflow,
            "shop",
        )],
        VerificationStatus::Verified,
    );
    let view = merge_statements(&[&cny, &usd], &AnalysisScope::default()).expect("merge");
    assert_eq!(view.rollups_by_currency.len(), 2);
    assert_eq!(
        view.rollups_by_currency[&CurrencyCode::CNY]
            .outflow_total
            .amount_minor,
        1000
    );
    assert_eq!(
        view.rollups_by_currency[&CurrencyCode::USD]
            .outflow_total
            .amount_minor,
        1000
    );
    assert_eq!(
        view.rollups_by_currency[&CurrencyCode::CNY]
            .outflow_total
            .currency,
        CurrencyCode::CNY
    );
}

#[test]
fn matches_opposite_rows_within_two_days() {
    let bank = ledger(
        1,
        CurrencyCode::CNY,
        "checking-1234",
        vec![row(
            1,
            11,
            0,
            "2026-03-01",
            5000,
            CurrencyCode::CNY,
            CashflowDirection::Outflow,
            "转账",
        )],
        VerificationStatus::Verified,
    );
    let wallet = ledger(
        2,
        CurrencyCode::CNY,
        "wallet",
        vec![row(
            2,
            21,
            0,
            "2026-03-03",
            5000,
            CurrencyCode::CNY,
            CashflowDirection::Inflow,
            "充值",
        )],
        VerificationStatus::Verified,
    );
    let pairs = detect_internal_transfers(&[&bank, &wallet], &AnalysisScope::default());
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].date_gap_days, 2);
    assert_eq!(pairs[0].amount.amount_minor, 5000);
}

#[test]
fn rejects_gap_beyond_two_days() {
    let bank = ledger(
        1,
        CurrencyCode::CNY,
        "a",
        vec![row(
            1,
            11,
            0,
            "2026-03-01",
            5000,
            CurrencyCode::CNY,
            CashflowDirection::Outflow,
            "转账",
        )],
        VerificationStatus::Verified,
    );
    let wallet = ledger(
        2,
        CurrencyCode::CNY,
        "b",
        vec![row(
            2,
            21,
            0,
            "2026-03-04",
            5000,
            CurrencyCode::CNY,
            CashflowDirection::Inflow,
            "充值",
        )],
        VerificationStatus::Verified,
    );
    let pairs = detect_internal_transfers(&[&bank, &wallet], &AnalysisScope::default());
    assert!(pairs.is_empty());
}

#[test]
fn rejects_same_statement_pairs() {
    let bank = ledger(
        1,
        CurrencyCode::CNY,
        "a",
        vec![
            row(
                1,
                11,
                0,
                "2026-03-01",
                5000,
                CurrencyCode::CNY,
                CashflowDirection::Outflow,
                "转账",
            ),
            row(
                1,
                12,
                1,
                "2026-03-01",
                5000,
                CurrencyCode::CNY,
                CashflowDirection::Inflow,
                "充值",
            ),
        ],
        VerificationStatus::Verified,
    );
    let pairs = detect_internal_transfers(&[&bank], &AnalysisScope::default());
    assert!(pairs.is_empty());
}

#[test]
fn identical_amounts_are_matched_one_to_one() {
    let bank = ledger(
        1,
        CurrencyCode::CNY,
        "a",
        vec![
            row(
                1,
                11,
                0,
                "2026-03-01",
                2000,
                CurrencyCode::CNY,
                CashflowDirection::Outflow,
                "转账",
            ),
            row(
                1,
                12,
                1,
                "2026-03-01",
                2000,
                CurrencyCode::CNY,
                CashflowDirection::Outflow,
                "转账",
            ),
        ],
        VerificationStatus::Verified,
    );
    let wallet = ledger(
        2,
        CurrencyCode::CNY,
        "b",
        vec![
            row(
                2,
                21,
                0,
                "2026-03-01",
                2000,
                CurrencyCode::CNY,
                CashflowDirection::Inflow,
                "充值",
            ),
            row(
                2,
                22,
                1,
                "2026-03-02",
                2000,
                CurrencyCode::CNY,
                CashflowDirection::Inflow,
                "充值",
            ),
        ],
        VerificationStatus::Verified,
    );
    let pairs = detect_internal_transfers(&[&bank, &wallet], &AnalysisScope::default());
    assert_eq!(pairs.len(), 2);
    let mut outflow_ids: Vec<_> = pairs.iter().map(|p| p.outflow_row_id).collect();
    let mut inflow_ids: Vec<_> = pairs.iter().map(|p| p.inflow_row_id).collect();
    outflow_ids.sort();
    inflow_ids.sort();
    outflow_ids.dedup();
    inflow_ids.dedup();
    assert_eq!(outflow_ids.len(), 2);
    assert_eq!(inflow_ids.len(), 2);
}

#[test]
fn different_currencies_never_pair() {
    let cny = ledger(
        1,
        CurrencyCode::CNY,
        "a",
        vec![row(
            1,
            11,
            0,
            "2026-03-01",
            5000,
            CurrencyCode::CNY,
            CashflowDirection::Outflow,
            "转账",
        )],
        VerificationStatus::Verified,
    );
    let usd = ledger(
        2,
        CurrencyCode::USD,
        "b",
        vec![row(
            2,
            21,
            0,
            "2026-03-01",
            5000,
            CurrencyCode::USD,
            CashflowDirection::Inflow,
            "充值",
        )],
        VerificationStatus::Verified,
    );
    let pairs = detect_internal_transfers(&[&cny, &usd], &AnalysisScope::default());
    assert!(pairs.is_empty());
}

#[test]
fn empty_ledgers_are_safe() {
    let view = merge_statements(&[], &AnalysisScope::default()).expect("empty merge");
    assert!(view.rows.is_empty());
    assert!(view.rollups_by_currency.is_empty());
    assert!(detect_internal_transfers(&[], &AnalysisScope::default()).is_empty());
}
