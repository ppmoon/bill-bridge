mod common;

use bill_domain::{
    CashflowDirection, CategoryTag, CurrencyCode, DuplicateFlag, DuplicateResolution,
    VerificationStatus,
};
use bill_playbook::{
    run_playbook1, run_playbook2, run_playbook3, summarize_trust, AnalysisScope, DataTrustSummary,
    InternalTransferPair, RecurringCadence, RefundKind, TransferPairStatus,
};
use common::{ledger, row};
use uuid::Uuid;

#[test]
fn playbook1_detects_monthly_subscription_with_tolerance() {
    let mut rows = Vec::new();
    for (idx, day) in ["2026-01-05", "2026-02-04", "2026-03-06", "2026-04-05"]
        .iter()
        .enumerate()
    {
        let amount = if idx == 2 { 10_400 } else { 10_000 };
        rows.push(row(
            1,
            100 + idx as u128,
            idx as u32,
            day,
            amount,
            CurrencyCode::CNY,
            CashflowDirection::Outflow,
            "支付宝-Netflix",
        ));
    }
    let stmt = ledger(
        1,
        CurrencyCode::CNY,
        "card",
        rows,
        VerificationStatus::Verified,
    );
    let result = run_playbook1(&[&stmt], &AnalysisScope::default()).expect("pb1");
    let items = &result.results_by_currency[&CurrencyCode::CNY].subscriptions;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].normalized_merchant, "netflix");
    assert_eq!(items[0].inferred_cadence, RecurringCadence::Monthly);
    assert_eq!(items[0].typical_amount.amount_minor, 10_000);
    assert_eq!(items[0].annualized_cost.amount_minor, 120_000);
}

#[test]
fn playbook1_rejects_unstable_amounts() {
    let stmt = ledger(
        1,
        CurrencyCode::CNY,
        "card",
        vec![
            row(
                1,
                1,
                0,
                "2026-01-05",
                10_000,
                CurrencyCode::CNY,
                CashflowDirection::Outflow,
                "Netflix",
            ),
            row(
                1,
                2,
                1,
                "2026-02-05",
                20_000,
                CurrencyCode::CNY,
                CashflowDirection::Outflow,
                "Netflix",
            ),
        ],
        VerificationStatus::Verified,
    );
    let result = run_playbook1(&[&stmt], &AnalysisScope::default()).expect("pb1");
    assert!(result.results_by_currency[&CurrencyCode::CNY]
        .subscriptions
        .is_empty());
}

#[test]
fn playbook2_savings_rate_and_zero_inflow() {
    let stmt = ledger(
        1,
        CurrencyCode::CNY,
        "card",
        vec![
            row(
                1,
                1,
                0,
                "2026-01-01",
                10_000,
                CurrencyCode::CNY,
                CashflowDirection::Inflow,
                "salary",
            ),
            row(
                1,
                2,
                1,
                "2026-01-02",
                2_500,
                CurrencyCode::CNY,
                CashflowDirection::Outflow,
                "rent",
            ),
        ],
        VerificationStatus::Verified,
    );
    let result = run_playbook2(&[&stmt], &AnalysisScope::default(), &[]).expect("pb2");
    let bucket = &result.results_by_currency[&CurrencyCode::CNY];
    assert_eq!(bucket.total_inflow.amount_minor, 10_000);
    assert_eq!(bucket.total_outflow.amount_minor, 2_500);
    assert_eq!(bucket.net_savings.amount_minor, 7_500);
    assert_eq!(bucket.savings_rate_bps.expect("rate").bps, 7_500);

    let empty = ledger(
        2,
        CurrencyCode::CNY,
        "card",
        vec![row(
            2,
            3,
            0,
            "2026-01-02",
            100,
            CurrencyCode::CNY,
            CashflowDirection::Outflow,
            "snack",
        )],
        VerificationStatus::Verified,
    );
    let zero = run_playbook2(&[&empty], &AnalysisScope::default(), &[]).expect("pb2");
    assert!(zero.results_by_currency[&CurrencyCode::CNY]
        .savings_rate_bps
        .is_none());
}

#[test]
fn playbook2_excludes_confirmed_internal_transfers() {
    let bank = ledger(
        1,
        CurrencyCode::CNY,
        "bank",
        vec![
            row(
                1,
                11,
                0,
                "2026-01-01",
                8_000,
                CurrencyCode::CNY,
                CashflowDirection::Inflow,
                "salary",
            ),
            row(
                1,
                12,
                1,
                "2026-01-02",
                3_000,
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
        "wallet",
        vec![row(
            2,
            21,
            0,
            "2026-01-02",
            3_000,
            CurrencyCode::CNY,
            CashflowDirection::Inflow,
            "充值",
        )],
        VerificationStatus::Verified,
    );
    let confirmed = InternalTransferPair {
        id: Uuid::from_u128(99),
        outflow_statement_id: Uuid::from_u128(1),
        outflow_row_id: Uuid::from_u128(12),
        inflow_statement_id: Uuid::from_u128(2),
        inflow_row_id: Uuid::from_u128(21),
        amount: bill_domain::MoneyMinor::new(3_000, CurrencyCode::CNY).expect("amt"),
        date_gap_days: 0,
        status: TransferPairStatus::Confirmed,
    };
    let result =
        run_playbook2(&[&bank, &wallet], &AnalysisScope::default(), &[confirmed]).expect("pb2");
    let bucket = &result.results_by_currency[&CurrencyCode::CNY];
    assert_eq!(bucket.total_inflow.amount_minor, 8_000);
    assert_eq!(bucket.total_outflow.amount_minor, 0);
}

#[test]
fn playbook2_fixed_vs_discretionary_and_refund_netting() {
    let mut rent = row(
        1,
        1,
        0,
        "2026-01-01",
        5_000,
        CurrencyCode::CNY,
        CashflowDirection::Outflow,
        "landlord",
    );
    rent.category = CategoryTag {
        primary: "housing".into(),
        sub: None,
        is_fixed_expense: Some(true),
    };
    let coffee = row(
        1,
        2,
        1,
        "2026-01-02",
        2_000,
        CurrencyCode::CNY,
        CashflowDirection::Outflow,
        "cafe",
    );
    let refund = row(
        1,
        3,
        2,
        "2026-01-10",
        2_000,
        CurrencyCode::CNY,
        CashflowDirection::Inflow,
        "cafe",
    );
    let income = row(
        1,
        4,
        3,
        "2026-01-01",
        20_000,
        CurrencyCode::CNY,
        CashflowDirection::Inflow,
        "salary",
    );
    let stmt = ledger(
        1,
        CurrencyCode::CNY,
        "card",
        vec![income, rent, coffee, refund],
        VerificationStatus::Verified,
    );
    let result = run_playbook2(&[&stmt], &AnalysisScope::default(), &[]).expect("pb2");
    let bucket = &result.results_by_currency[&CurrencyCode::CNY];
    assert_eq!(bucket.total_outflow.amount_minor, 5_000);
    assert_eq!(bucket.total_inflow.amount_minor, 20_000);
    assert_eq!(bucket.fixed_outflow.amount_minor, 5_000);
    assert_eq!(bucket.discretionary_outflow.amount_minor, 0);
}

#[test]
fn playbook3_mad_zero_fallback_and_refunds() {
    let mut rows = Vec::new();
    for i in 0..6 {
        rows.push(row(
            1,
            10 + i,
            i as u32,
            "2026-01-01",
            1_000,
            CurrencyCode::CNY,
            CashflowDirection::Outflow,
            "shop",
        ));
    }
    rows.push(row(
        1,
        30,
        6,
        "2026-01-02",
        4_000,
        CurrencyCode::CNY,
        CashflowDirection::Outflow,
        "shop",
    ));
    rows.push(row(
        1,
        31,
        7,
        "2026-01-03",
        1_500,
        CurrencyCode::CNY,
        CashflowDirection::Outflow,
        "gadget",
    ));
    rows.push(row(
        1,
        32,
        8,
        "2026-01-20",
        1_000,
        CurrencyCode::CNY,
        CashflowDirection::Inflow,
        "gadget 退款",
    ));
    let mut pending = row(
        1,
        40,
        9,
        "2026-01-04",
        200,
        CurrencyCode::CNY,
        CashflowDirection::Outflow,
        "dup-a",
    );
    pending.duplicate_flag = DuplicateFlag::SuspectedDuplicate {
        cluster_id: Uuid::from_u128(77),
        resolution: DuplicateResolution::Pending,
    };
    let mut pending_b = pending.clone();
    pending_b.id = Uuid::from_u128(41);
    pending_b.sequence_no = 10;
    rows.push(pending);
    rows.push(pending_b);

    let stmt = ledger(
        1,
        CurrencyCode::CNY,
        "card",
        rows,
        VerificationStatus::Unverifiable,
    );
    let result = run_playbook3(&[&stmt], &AnalysisScope::default()).expect("pb3");
    assert_eq!(result.trust, DataTrustSummary::ContainsUnverifiable);
    let bucket = &result.results_by_currency[&CurrencyCode::CNY];
    assert!(bucket
        .anomalies
        .iter()
        .any(|finding| finding.amount.amount_minor == 4_000));
    assert_eq!(bucket.refund_pairs.len(), 1);
    assert_eq!(bucket.refund_pairs[0].kind, RefundKind::PartialRefund);
    assert_eq!(bucket.pending_suspected_duplicates.len(), 1);
}

#[test]
fn trust_never_upgrades_unverifiable() {
    let verified = ledger(
        1,
        CurrencyCode::CNY,
        "a",
        Vec::new(),
        VerificationStatus::Verified,
    );
    let unverifiable = ledger(
        2,
        CurrencyCode::USD,
        "b",
        Vec::new(),
        VerificationStatus::Unverifiable,
    );
    assert_eq!(
        summarize_trust(&[&verified, &unverifiable]),
        DataTrustSummary::ContainsUnverifiable
    );
    let pb1 = run_playbook1(&[&verified, &unverifiable], &AnalysisScope::default()).expect("pb1");
    assert_eq!(pb1.trust, DataTrustSummary::ContainsUnverifiable);
}

#[test]
fn empty_ledgers_do_not_panic() {
    let scope = AnalysisScope::default();
    let pb1 = run_playbook1(&[], &scope).expect("pb1");
    let pb2 = run_playbook2(&[], &scope, &[]).expect("pb2");
    let pb3 = run_playbook3(&[], &scope).expect("pb3");
    assert!(pb1.results_by_currency.is_empty());
    assert!(pb2.results_by_currency.is_empty());
    assert!(pb3.results_by_currency.is_empty());
}

#[test]
fn playbooks_isolate_jpy_and_cny() {
    let cny = ledger(
        1,
        CurrencyCode::CNY,
        "cny",
        vec![row(
            1,
            1,
            0,
            "2026-01-01",
            100,
            CurrencyCode::CNY,
            CashflowDirection::Outflow,
            "shop",
        )],
        VerificationStatus::Verified,
    );
    let jpy = ledger(
        2,
        CurrencyCode::JPY,
        "jpy",
        vec![row(
            2,
            2,
            0,
            "2026-01-01",
            100,
            CurrencyCode::JPY,
            CashflowDirection::Outflow,
            "shop",
        )],
        VerificationStatus::Verified,
    );
    let pb2 = run_playbook2(&[&cny, &jpy], &AnalysisScope::default(), &[]).expect("pb2");
    assert_eq!(
        pb2.results_by_currency[&CurrencyCode::CNY]
            .total_outflow
            .amount_minor,
        100
    );
    assert_eq!(
        pb2.results_by_currency[&CurrencyCode::JPY]
            .total_outflow
            .amount_minor,
        100
    );
    assert_eq!(
        pb2.results_by_currency[&CurrencyCode::JPY]
            .total_outflow
            .currency,
        CurrencyCode::JPY
    );
}
