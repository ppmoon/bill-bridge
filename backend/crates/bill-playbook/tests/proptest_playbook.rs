mod common;

use std::collections::BTreeSet;

use bill_domain::{CashflowDirection, CurrencyCode, VerificationStatus};
use bill_playbook::{
    detect_internal_transfers, merge_statements, run_playbook1, run_playbook2, run_playbook3,
    AnalysisScope,
};
use common::{ledger, row};
use proptest::prelude::*;
use uuid::Uuid;

fn currency_strategy() -> impl Strategy<Value = CurrencyCode> {
    prop_oneof![
        Just(CurrencyCode::CNY),
        Just(CurrencyCode::USD),
        Just(CurrencyCode::JPY),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn merge_rollups_stay_inside_one_currency(
        cny_amt in 0i64..50_000,
        usd_amt in 0i64..50_000,
        jpy_amt in 0i64..50_000,
    ) {
        let cny = ledger(1, CurrencyCode::CNY, "cny", vec![row(1, 11, 0, "2026-01-01", cny_amt, CurrencyCode::CNY, CashflowDirection::Outflow, "a")], VerificationStatus::Verified);
        let usd = ledger(2, CurrencyCode::USD, "usd", vec![row(2, 21, 0, "2026-01-01", usd_amt, CurrencyCode::USD, CashflowDirection::Outflow, "b")], VerificationStatus::Verified);
        let jpy = ledger(3, CurrencyCode::JPY, "jpy", vec![row(3, 31, 0, "2026-01-01", jpy_amt, CurrencyCode::JPY, CashflowDirection::Outflow, "c")], VerificationStatus::Verified);
        let view = merge_statements(&[&cny, &usd, &jpy], &AnalysisScope::default()).expect("merge");
        prop_assert_eq!(view.rollups_by_currency[&CurrencyCode::CNY].outflow_total.amount_minor, i128::from(cny_amt));
        prop_assert_eq!(view.rollups_by_currency[&CurrencyCode::USD].outflow_total.amount_minor, i128::from(usd_amt));
        prop_assert_eq!(view.rollups_by_currency[&CurrencyCode::JPY].outflow_total.amount_minor, i128::from(jpy_amt));
        for (currency, rollup) in &view.rollups_by_currency {
            prop_assert_eq!(rollup.outflow_total.currency, *currency);
            prop_assert_eq!(rollup.inflow_total.currency, *currency);
        }
    }

    #[test]
    fn transfer_matching_is_one_to_one_and_deterministic(
        amount in 1i64..10_000,
        gap in 0i32..5,
        copies in 1usize..4,
    ) {
        let day = 1 + gap;
        let inflow_date = format!("2026-04-{day:02}");
        let mut out_rows = Vec::new();
        let mut in_rows = Vec::new();
        for i in 0..copies {
            out_rows.push(row(1, 100 + i as u128, i as u32, "2026-04-01", amount, CurrencyCode::CNY, CashflowDirection::Outflow, "转账"));
            in_rows.push(row(2, 200 + i as u128, i as u32, &inflow_date, amount, CurrencyCode::CNY, CashflowDirection::Inflow, "充值"));
        }
        let left = ledger(1, CurrencyCode::CNY, "a", out_rows, VerificationStatus::Verified);
        let right = ledger(2, CurrencyCode::CNY, "b", in_rows, VerificationStatus::Verified);
        let first = detect_internal_transfers(&[&left, &right], &AnalysisScope::default());
        let second = detect_internal_transfers(&[&left, &right], &AnalysisScope::default());
        prop_assert_eq!(&first, &second);
        if gap > 2 {
            prop_assert!(first.is_empty());
        } else {
            prop_assert_eq!(first.len(), copies);
        }
        let mut seen = BTreeSet::new();
        for pair in &first {
            prop_assert!(seen.insert(pair.outflow_row_id));
            prop_assert!(seen.insert(pair.inflow_row_id));
            prop_assert_ne!(pair.outflow_statement_id, pair.inflow_statement_id);
            prop_assert!(pair.date_gap_days <= 2);
        }
    }

    #[test]
    fn playbooks_never_panic_on_random_small_ledgers(
        amounts in prop::collection::vec(0i64..20_000, 0..12),
        currency in currency_strategy(),
        inflow_flags in prop::collection::vec(any::<bool>(), 0..12),
    ) {
        let mut rows = Vec::new();
        for (idx, amount) in amounts.iter().enumerate() {
            let direction = if inflow_flags.get(idx).copied().unwrap_or(false) {
                CashflowDirection::Inflow
            } else {
                CashflowDirection::Outflow
            };
            let day = 1 + (idx % 27);
            rows.push(row(
                1,
                10 + idx as u128,
                idx as u32,
                &format!("2026-05-{day:02}"),
                *amount,
                currency,
                direction,
                "merchant",
            ));
        }
        let stmt = ledger(1, currency, "acct", rows, VerificationStatus::Unverifiable);
        let scope = AnalysisScope::default();
        let pb1 = run_playbook1(&[&stmt], &scope).expect("pb1");
        let pb2 = run_playbook2(&[&stmt], &scope, &[]).expect("pb2");
        let pb3 = run_playbook3(&[&stmt], &scope).expect("pb3");
        if let Some(bucket) = pb2.results_by_currency.get(&currency) {
            if bucket.total_inflow.amount_minor == 0 {
                prop_assert!(bucket.savings_rate_bps.is_none());
            }
            prop_assert_eq!(bucket.total_inflow.currency, currency);
            prop_assert_eq!(bucket.total_outflow.currency, currency);
        }
        prop_assert_eq!(pb1.trust, bill_playbook::DataTrustSummary::ContainsUnverifiable);
        prop_assert_eq!(pb3.trust, bill_playbook::DataTrustSummary::ContainsUnverifiable);
        let _ = Uuid::from_u128(1);
    }
}
